use anyhow::{Context, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::Client;

use crate::config::GoogleGeoConfig;
use crate::models::{NewsHeadline, TrendItem};

/// Fetches and parses the Google Trends daily RSS feed for a given country.
pub async fn fetch_google_trends(client: &Client, cfg: GoogleGeoConfig) -> Result<Vec<TrendItem>> {
    let url = format!("https://trends.google.com/trending/rss?geo={}", cfg.geo);
    let xml = client
        .get(&url)
        .send()
        .await
        .with_context(|| format!("request failed for {url}"))?
        .error_for_status()
        .with_context(|| format!("non-success HTTP status for {url}"))?
        .text()
        .await
        .with_context(|| format!("failed reading response body for {url}"))?;

    parse_google_trends_rss(&xml, cfg)
}

/// Parses Google Trends RSS XML into structured `TrendItem`s.
pub fn parse_google_trends_rss(xml: &str, cfg: GoogleGeoConfig) -> Result<Vec<TrendItem>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut items: Vec<TrendItem> = Vec::new();
    let mut in_item = false;
    let mut in_news_item = false;
    let mut current_tag = String::new();

    let mut title = String::new();
    let mut approx_traffic: Option<String> = None;
    let mut pub_date: Option<String> = None;
    let mut headlines: Vec<NewsHeadline> = Vec::new();
    let mut cur_news_title = String::new();
    let mut cur_news_source: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match tag.as_str() {
                    "item" => {
                        in_item = true;
                        title.clear();
                        approx_traffic = None;
                        pub_date = None;
                        headlines.clear();
                    }
                    "ht:news_item" if in_item => {
                        in_news_item = true;
                        cur_news_title.clear();
                        cur_news_source = None;
                    }
                    _ => {}
                }
                current_tag = tag;
            }
            Ok(Event::Text(e)) => {
                if !in_item {
                    continue;
                }
                let text = e.unescape().map(|s| s.into_owned()).unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                if in_news_item {
                    match current_tag.as_str() {
                        "ht:news_item_title" => cur_news_title.push_str(&text),
                        "ht:news_item_source" => {
                            let s = cur_news_source.get_or_insert_with(String::new);
                            s.push_str(&text);
                        }
                        _ => {}
                    }
                } else {
                    match current_tag.as_str() {
                        "title" => title.push_str(&text),
                        "ht:approx_traffic" => {
                            let s = approx_traffic.get_or_insert_with(String::new);
                            s.push_str(&text);
                        }
                        "pubDate" => {
                            let s = pub_date.get_or_insert_with(String::new);
                            s.push_str(&text);
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match tag.as_str() {
                    "ht:news_item" if in_news_item => {
                        in_news_item = false;
                        if !cur_news_title.trim().is_empty() && headlines.len() < 2 {
                            headlines.push(NewsHeadline {
                                title: cur_news_title.trim().to_string(),
                                source: cur_news_source
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(ToOwned::to_owned),
                            });
                        }
                    }
                    "item" if in_item => {
                        in_item = false;
                        let cleaned_title = title.trim().to_string();
                        if !cleaned_title.is_empty() && !is_routine_noise_query(&cleaned_title) {
                            let traffic_score = approx_traffic
                                .as_deref()
                                .map(parse_approx_traffic)
                                .unwrap_or(0);
                            items.push(TrendItem {
                                source: "google_trends".to_string(),
                                region: cfg.region,
                                geo: cfg.geo.to_string(),
                                query: cleaned_title,
                                traffic_label: approx_traffic.clone(),
                                traffic_score,
                                published_at: pub_date.clone(),
                                context_headlines: headlines.clone(),
                            });
                        }
                    }
                    _ => {}
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(anyhow::anyhow!(
                    "XML parse error in Google Trends ({}): {err}",
                    cfg.geo
                ));
            }
            _ => {}
        }
    }

    // Sort highest traffic first, preserving original feed order on ties.
    items.sort_by_key(|item| std::cmp::Reverse(item.traffic_score));
    items.truncate(cfg.max_items);
    Ok(items)
}

/// Filters routine daily weather forecasts and lottery draw queries that crowd out regional signals.
pub fn is_routine_noise_query(query: &str) -> bool {
    let lower = query.trim().to_lowercase();
    const EXACT_NOISE: &[&str] = &[
        "el tiempo",
        "clima hoy",
        "tiempo hoy",
        "clima de hoy",
        "weather",
        "погода",
        "timemania",
        "powerball",
        "mega millions",
        "lotofacil",
        "mega-sena",
    ];
    if EXACT_NOISE.contains(&lower.as_str()) {
        return true;
    }

    const CONTAINS_NOISE: &[&str] = &[
        "previsão do tempo",
        "previsao do tempo",
        "lotería nacional",
        "loteria nacional",
        "sinuano noche",
        "sinuano día",
        "sinuano dia",
        "quiniela",
        "pronóstico del tiempo",
        "pronostico del tiempo",
    ];
    CONTAINS_NOISE.iter().any(|pat| lower.contains(pat))
}

/// Converts strings like `"10,000+"`, `"500+"`, `"2M+"` into a numeric score.
pub fn parse_approx_traffic(raw: &str) -> u64 {
    let cleaned = raw
        .trim()
        .replace([',', ' ', '+'], "")
        .to_ascii_uppercase();
    if let Some(num) = cleaned.strip_suffix('K') {
        num.parse::<u64>().unwrap_or(0).saturating_mul(1_000)
    } else if let Some(num) = cleaned.strip_suffix('M') {
        num.parse::<u64>().unwrap_or(0).saturating_mul(1_000_000)
    } else {
        cleaned.parse::<u64>().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MacroRegion;

    #[test]
    fn filters_routine_weather_and_lotteries() {
        assert!(is_routine_noise_query("previsão do tempo curitiba"));
        assert!(is_routine_noise_query("Lotería Nacional Sorteo Mayor 4038"));
        assert!(is_routine_noise_query("clima hoy"));
        assert!(is_routine_noise_query("Sinuano Noche"));
        assert!(!is_routine_noise_query("granizo"));
        assert!(!is_routine_noise_query("puerto vallarta"));
        assert!(!is_routine_noise_query("аэропорт пулково"));
    }

    #[test]
    fn parses_approx_traffic_variants() {
        assert_eq!(parse_approx_traffic("500+"), 500);
        assert_eq!(parse_approx_traffic("10,000+"), 10_000);
        assert_eq!(parse_approx_traffic("2M+"), 2_000_000);
        assert_eq!(parse_approx_traffic("50K+"), 50_000);
        assert_eq!(parse_approx_traffic(""), 0);
    }

    #[test]
    fn parses_rss_xml_and_sorts_by_traffic() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss xmlns:ht="https://trends.google.com/trending/rss" version="2.0">
          <channel>
            <title>Daily Search Trends</title>
            <item>
              <title>minor query</title>
              <ht:approx_traffic>200+</ht:approx_traffic>
              <pubDate>Tue, 1 Dec 2026 23:30:00 -0800</pubDate>
              <ht:news_item>
                <ht:news_item_title>Minor Headline &amp; Details</ht:news_item_title>
                <ht:news_item_source>Example News</ht:news_item_source>
              </ht:news_item>
            </item>
            <item>
              <title>major event</title>
              <ht:approx_traffic>100,000+</ht:approx_traffic>
              <pubDate>Tue, 1 Dec 2026 23:35:00 -0800</pubDate>
              <ht:news_item>
                <ht:news_item_title>Headline 1</ht:news_item_title>
                <ht:news_item_source>Reuters</ht:news_item_source>
              </ht:news_item>
              <ht:news_item>
                <ht:news_item_title>Headline 2</ht:news_item_title>
                <ht:news_item_source>AP</ht:news_item_source>
              </ht:news_item>
              <ht:news_item>
                <ht:news_item_title>Headline 3 Ignored</ht:news_item_title>
                <ht:news_item_source>Other</ht:news_item_source>
              </ht:news_item>
            </item>
          </channel>
        </rss>"#;

        let cfg = GoogleGeoConfig {
            geo: "US",
            region: MacroRegion::NorthAmerica,
            max_items: 10,
        };
        let items = parse_google_trends_rss(xml, cfg).expect("RSS should parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].query, "major event");
        assert_eq!(items[0].traffic_score, 100_000);
        assert_eq!(items[0].context_headlines.len(), 2);
        assert_eq!(items[1].query, "minor query");
        assert_eq!(items[1].context_headlines[0].title, "Minor Headline & Details");
    }
}
