use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::Deserialize;

use crate::models::{MacroQuote, QuakeEvent};

const USGS_DAY_URL: &str =
    "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/4.5_day.geojson";
const MIN_SIGNIFICANT_MAG: f64 = 5.5;
const MAX_QUAKES: usize = 8;

#[derive(Debug, Clone, Copy)]
struct QuoteSpec {
    label: &'static str,
    symbol: &'static str,
    unit: &'static str,
}

const MACRO_SPECS: &[QuoteSpec] = &[
    QuoteSpec { label: "Brent", symbol: "BZ=F", unit: "USD/bbl" },
    QuoteSpec { label: "Золото", symbol: "GC=F", unit: "USD/oz" },
    QuoteSpec { label: "S&P 500", symbol: "^GSPC", unit: "pt" },
    QuoteSpec { label: "Bitcoin", symbol: "BTC-USD", unit: "USD" },
    QuoteSpec { label: "USD/RUB", symbol: "RUB=X", unit: "RUB" },
    QuoteSpec { label: "EUR/USD", symbol: "EURUSD=X", unit: "USD" },
];

#[derive(Debug, Deserialize)]
struct YahooChartResponse {
    chart: Option<YahooChart>,
}

#[derive(Debug, Deserialize)]
struct YahooChart {
    result: Option<Vec<YahooResult>>,
}

#[derive(Debug, Deserialize)]
struct YahooResult {
    meta: Option<YahooMeta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct YahooMeta {
    regular_market_price: Option<f64>,
    chart_previous_close: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct UsgsFeed {
    features: Vec<UsgsFeature>,
}

#[derive(Debug, Deserialize)]
struct UsgsFeature {
    properties: UsgsProps,
}

#[derive(Debug, Deserialize)]
struct UsgsProps {
    mag: Option<f64>,
    place: Option<String>,
    time: Option<i64>,
}

/// Fetches the compact macro-indicator strip concurrently (graceful per-symbol isolation).
pub async fn fetch_macro_quotes(client: &Client) -> Vec<MacroQuote> {
    let mut handles = Vec::new();
    for &spec in MACRO_SPECS {
        let client = client.clone();
        handles.push(tokio::spawn(async move {
            fetch_single_quote(&client, spec).await.ok()
        }));
    }

    let mut quotes = Vec::new();
    for h in handles {
        if let Ok(Some(q)) = h.await {
            quotes.push(q);
        }
    }
    quotes
}

async fn fetch_single_quote(client: &Client, spec: QuoteSpec) -> Result<MacroQuote> {
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}?range=2d&interval=1d",
        spec.symbol
    );
    let resp: YahooChartResponse = client
        .get(&url)
        .header(
            reqwest::header::USER_AGENT,
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36",
        )
        .send()
        .await
        .with_context(|| format!("failed fetching quote {}", spec.symbol))?
        .error_for_status()?
        .json()
        .await?;

    parse_yahoo_quote(spec, resp)
}

fn parse_yahoo_quote(spec: QuoteSpec, resp: YahooChartResponse) -> Result<MacroQuote> {
    let meta = resp
        .chart
        .and_then(|c| c.result)
        .and_then(|mut r| r.drain(..).next())
        .and_then(|r| r.meta)
        .with_context(|| format!("missing meta for {}", spec.symbol))?;

    let price = meta
        .regular_market_price
        .with_context(|| format!("missing regularMarketPrice for {}", spec.symbol))?;

    let change_pct = meta
        .chart_previous_close
        .filter(|&prev| prev > 0.0)
        .map(|prev| ((price - prev) / prev) * 100.0);

    Ok(MacroQuote {
        label: spec.label.to_string(),
        symbol: spec.symbol.to_string(),
        price,
        change_pct,
        unit: spec.unit.to_string(),
    })
}

/// Fetches significant global earthquakes (M5.5+ in past 24h) from USGS.
pub async fn fetch_significant_quakes(client: &Client) -> Result<Vec<QuakeEvent>> {
    let feed: UsgsFeed = client
        .get(USGS_DAY_URL)
        .send()
        .await
        .context("request failed for USGS earthquakes feed")?
        .error_for_status()
        .context("non-success HTTP status for USGS earthquakes feed")?
        .json()
        .await
        .context("failed to parse USGS GeoJSON")?;

    Ok(filter_significant_quakes(feed))
}

fn filter_significant_quakes(feed: UsgsFeed) -> Vec<QuakeEvent> {
    let mut quakes: Vec<QuakeEvent> = feed
        .features
        .into_iter()
        .filter_map(|f| {
            let mag = f.properties.mag?;
            if mag < MIN_SIGNIFICANT_MAG {
                return None;
            }
            let place = f.properties.place.unwrap_or_else(|| "Unknown".into());
            let time_utc = f
                .properties
                .time
                .and_then(DateTime::<Utc>::from_timestamp_millis)
                .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
                .unwrap_or_else(|| "—".into());
            Some(QuakeEvent {
                magnitude: mag,
                place,
                time_utc,
            })
        })
        .collect();

    quakes.sort_by(|a, b| {
        b.magnitude
            .partial_cmp(&a.magnitude)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    quakes.truncate(MAX_QUAKES);
    quakes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yahoo_quote_and_change_pct() {
        let json = r#"{"chart":{"result":[{"meta":{"regularMarketPrice":105.0,"chartPreviousClose":100.0}}]}}"#;
        let parsed: YahooChartResponse = serde_json::from_str(json).expect("valid JSON");
        let quote = parse_yahoo_quote(MACRO_SPECS[0], parsed).expect("should parse quote");
        assert!((quote.price - 105.0).abs() < 0.01);
        assert!((quote.change_pct.unwrap() - 5.0).abs() < 0.01);
    }

    #[test]
    fn filters_usgs_quakes_below_threshold_and_sorts() {
        let json = r#"{"features":[
            {"properties":{"mag":4.8,"place":"Minor tremor","time":1796194912301}},
            {"properties":{"mag":5.7,"place":"Japan Coast","time":1796194912301}},
            {"properties":{"mag":6.4,"place":"Chile","time":1796194912301}}
        ]}"#;
        let feed: UsgsFeed = serde_json::from_str(json).expect("valid JSON");
        let quakes = filter_significant_quakes(feed);
        assert_eq!(quakes.len(), 2);
        assert!((quakes[0].magnitude - 6.4).abs() < 0.01);
        assert_eq!(quakes[0].place, "Chile");
    }
}
