use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::models::MarketSignal;

const POLYMARKET_URL: &str =
    "https://gamma-api.polymarket.com/markets?active=true&closed=false&limit=80&order=volume24hr&ascending=false";
const MAX_MARKET_SIGNALS: usize = 12;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GammaMarket {
    question: Option<String>,
    outcome_prices: Option<String>,
    volume24hr: Option<f64>,
    one_day_price_change: Option<f64>,
}

/// Fetches high-volume active Polymarket prediction markets with the sharpest 24h probability shifts.
pub async fn fetch_polymarket_signals(client: &Client) -> Result<Vec<MarketSignal>> {
    let raw: Vec<GammaMarket> = client
        .get(POLYMARKET_URL)
        .send()
        .await
        .context("request failed for Polymarket Gamma API")?
        .error_for_status()
        .context("non-success HTTP status for Polymarket Gamma API")?
        .json()
        .await
        .context("failed to parse Polymarket Gamma API JSON")?;

    Ok(select_top_movers(raw, MAX_MARKET_SIGNALS))
}

fn select_top_movers(markets: Vec<GammaMarket>, max_items: usize) -> Vec<MarketSignal> {
    let mut candidates: Vec<MarketSignal> = Vec::new();

    for m in markets {
        let Some(question) = m.question.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        else {
            continue;
        };
        let volume_24h = m.volume24hr.unwrap_or(0.0);
        if volume_24h < 25_000.0 {
            continue;
        }
        let Some(yes_prob) = m.outcome_prices.as_deref().and_then(parse_yes_probability) else {
            continue;
        };
        // Skip essentially resolved markets (<1.5% or >98.5%) unless huge swing occurred.
        let day_change_pp = m.one_day_price_change.unwrap_or(0.0) * 100.0;
        if !(1.5..=98.5).contains(&yes_prob) && day_change_pp.abs() < 3.0 {
            continue;
        }

        candidates.push(MarketSignal {
            question,
            yes_probability: yes_prob,
            day_change_pp,
            volume_24h,
        });
    }

    // Prioritize sharp 24h probability movers (|change| >= 2pp), then sort by |change| and volume.
    candidates.sort_by(|a, b| {
        let a_big = a.day_change_pp.abs() >= 2.0;
        let b_big = b.day_change_pp.abs() >= 2.0;
        b_big
            .cmp(&a_big)
            .then_with(|| {
                b.day_change_pp
                    .abs()
                    .partial_cmp(&a.day_change_pp.abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                b.volume_24h
                    .partial_cmp(&a.volume_24h)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    candidates.truncate(max_items);
    candidates
}

fn parse_yes_probability(outcome_prices_json: &str) -> Option<f64> {
    let prices: Vec<String> = serde_json::from_str(outcome_prices_json).ok()?;
    let first = prices.first()?;
    let val = first.parse::<f64>().ok()?;
    Some((val * 100.0).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_high_volume_movers_and_skips_low_volume() {
        let raw = vec![
            GammaMarket {
                question: Some("Low volume noise?".into()),
                outcome_prices: Some(r#"["0.50", "0.50"]"#.into()),
                volume24hr: Some(1_000.0),
                one_day_price_change: Some(0.25),
            },
            GammaMarket {
                question: Some("Big mover event?".into()),
                outcome_prices: Some(r#"["0.62", "0.38"]"#.into()),
                volume24hr: Some(250_000.0),
                one_day_price_change: Some(0.145),
            },
            GammaMarket {
                question: Some("Steady high volume?".into()),
                outcome_prices: Some(r#"["0.80", "0.20"]"#.into()),
                volume24hr: Some(1_500_000.0),
                one_day_price_change: Some(-0.005),
            },
        ];

        let selected = select_top_movers(raw, 5);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].question, "Big mover event?");
        assert!((selected[0].yes_probability - 62.0).abs() < 0.01);
        assert!((selected[0].day_change_pp - 14.5).abs() < 0.01);
        assert_eq!(selected[1].question, "Steady high volume?");
    }
}
