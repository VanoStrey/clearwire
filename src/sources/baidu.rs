use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::config::BAIDU_MAX_ITEMS;
use crate::models::{MacroRegion, NewsHeadline, TrendItem};

const BAIDU_REALTIME_URL: &str = "https://top.baidu.com/board?tab=realtime";
const S_DATA_PREFIX: &str = "<!--s-data:";
const S_DATA_SUFFIX: &str = "-->";

#[derive(Debug, Deserialize)]
struct BaiduEnvelope {
    data: BaiduData,
}

#[derive(Debug, Deserialize)]
struct BaiduData {
    cards: Vec<BaiduCard>,
}

#[derive(Debug, Deserialize)]
struct BaiduCard {
    component: Option<String>,
    content: Option<Vec<BaiduEntry>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BaiduEntry {
    word: Option<String>,
    query: Option<String>,
    desc: Option<String>,
    hot_score: Option<String>,
    is_top: Option<bool>,
}

/// Fetches Baidu Hot Search (China's dominant search engine) realtime rankings.
pub async fn fetch_baidu_trends(client: &Client) -> Result<Vec<TrendItem>> {
    let html = client
        .get(BAIDU_REALTIME_URL)
        .header(
            reqwest::header::USER_AGENT,
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
        )
        .send()
        .await
        .context("request failed for Baidu Hot Search")?
        .error_for_status()
        .context("non-success HTTP status for Baidu Hot Search")?
        .text()
        .await
        .context("failed reading response body for Baidu Hot Search")?;

    parse_baidu_html(&html, BAIDU_MAX_ITEMS)
}

/// Extracts the embedded `<!--s-data:{...}-->` JSON payload from Baidu's HTML.
pub fn parse_baidu_html(html: &str, max_items: usize) -> Result<Vec<TrendItem>> {
    let start = html
        .find(S_DATA_PREFIX)
        .context("Baidu HTML missing <!--s-data: marker")?
        + S_DATA_PREFIX.len();
    let rest = &html[start..];
    let end = rest
        .find(S_DATA_SUFFIX)
        .context("Baidu HTML missing closing --> marker for s-data")?;
    let json_str = &rest[..end];

    let envelope: BaiduEnvelope =
        serde_json::from_str(json_str).context("failed to parse Baidu s-data JSON")?;

    let mut items = Vec::new();
    for card in envelope.data.cards {
        if card.component.as_deref() != Some("rankList") {
            continue;
        }
        let Some(entries) = card.content else {
            continue;
        };
        for entry in entries {
            // Skip pinned official banner item (`isTop: true`) so organic realtime queries dominate.
            if entry.is_top.unwrap_or(false) {
                continue;
            }
            let title = entry
                .word
                .or(entry.query)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let score = entry
                .hot_score
                .as_deref()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let mut context_headlines = Vec::new();
            if let Some(desc) = entry.desc.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                context_headlines.push(NewsHeadline {
                    title: desc.to_string(),
                    source: Some("Baidu".to_string()),
                });
            }

            items.push(TrendItem {
                source: "baidu_hot".to_string(),
                region: MacroRegion::China,
                geo: "CN".to_string(),
                query: title,
                traffic_label: entry.hot_score,
                traffic_score: score,
                published_at: None,
                context_headlines,
            });
            if items.len() >= max_items {
                break;
            }
        }
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_baidu_embedded_json_and_skips_pinned() {
        let html = r#"<html><body>
        <!--s-data:{"data":{"cards":[{"component":"rankList","content":[
          {"word":"Pinned Official Banner","isTop":true,"hotScore":"9999999","desc":"pinned"},
          {"word":"中国航天新进展","isTop":false,"hotScore":"7904580","desc":"Launch details"},
          {"query":"股市行情","hotScore":"5123400","desc":""}
        ]}]}}-->
        </body></html>"#;

        let items = parse_baidu_html(html, 10).expect("Baidu HTML should parse");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].query, "中国航天新进展");
        assert_eq!(items[0].traffic_score, 7_904_580);
        assert_eq!(items[0].context_headlines.len(), 1);
        assert_eq!(items[1].query, "股市行情");
        assert!(items[1].context_headlines.is_empty());
    }
}
