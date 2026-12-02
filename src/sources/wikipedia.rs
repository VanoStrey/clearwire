use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration as StdDuration;

use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate, Utc};
use reqwest::Client;
use serde::Deserialize;
use tokio::sync::Semaphore;

use crate::config::WikiLangConfig;
use crate::models::WikiSpike;

/// Dedicated polite concurrency limiter for MediaWiki `w/api.php` so Wikimedia Edge Envoy
/// does not return HTTP 429 when enriching all 17 language editions with Wikidata Q-IDs.
fn mediawiki_semaphore() -> &'static Semaphore {
    static SEM: OnceLock<Semaphore> = OnceLock::new();
    SEM.get_or_init(|| Semaphore::new(2))
}

#[derive(Debug, Deserialize)]
struct WikiTopResponse {
    items: Vec<WikiTopItem>,
}

#[derive(Debug, Deserialize)]
struct WikiTopItem {
    articles: Vec<WikiArticle>,
}

#[derive(Debug, Deserialize)]
struct WikiArticle {
    article: String,
    views: u64,
    rank: u32,
}

#[derive(Debug, Deserialize)]
struct MediaWikiQueryResponse {
    query: Option<MediaWikiQuery>,
}

#[derive(Debug, Deserialize)]
struct MediaWikiQuery {
    pages: Option<HashMap<String, MediaWikiPage>>,
}

#[derive(Debug, Deserialize)]
struct MediaWikiPage {
    title: Option<String>,
    pageprops: Option<MediaWikiPageProps>,
}

#[derive(Debug, Deserialize)]
struct MediaWikiPageProps {
    wikibase_item: Option<String>,
}

/// Fetches Wikipedia top pageviews for a language edition, computes surges against
/// both yesterday and 7-day-ago baselines, and enriches spikes with Wikidata Q-IDs.
/// Returns `(resolved_date_string, spikes)`.
pub async fn fetch_wiki_spikes(
    client: &Client,
    cfg: WikiLangConfig,
) -> Result<(String, Vec<WikiSpike>)> {
    let today = Utc::now().date_naive();
    let candidate_dates = [today - Duration::days(1), today - Duration::days(2)];

    let mut latest: Option<(NaiveDate, Vec<WikiArticle>)> = None;
    for date in candidate_dates {
        match fetch_day_top(client, cfg.lang, date).await? {
            Some(articles) => {
                latest = Some((date, articles));
                break;
            }
            None => continue,
        }
    }

    let (target_date, current_articles) = latest.with_context(|| {
        format!(
            "Wikimedia pageviews unavailable for {}.wikipedia on recent dates",
            cfg.lang
        )
    })?;

    let prev_day_date = target_date - Duration::days(1);
    let prev_week_date = target_date - Duration::days(7);

    let (prev_day_res, prev_week_res) = tokio::join!(
        fetch_day_top(client, cfg.lang, prev_day_date),
        fetch_day_top(client, cfg.lang, prev_week_date),
    );

    let prev_day_articles = prev_day_res.ok().flatten().unwrap_or_default();
    let prev_week_articles = prev_week_res.ok().flatten().unwrap_or_default();

    let mut spikes = compute_spikes(cfg, &current_articles, &prev_day_articles, &prev_week_articles);

    // Best-effort batched MediaWiki lookup for universal Wikidata Q-IDs.
    if !spikes.is_empty()
        && let Ok(qids) = fetch_wikidata_ids(client, cfg.lang, &spikes).await
    {
        for spike in &mut spikes {
            if let Some(qid) = qids.get(&spike.title) {
                spike.wikidata_id = Some(qid.clone());
            }
        }
    }

    Ok((target_date.format("%Y-%m-%d").to_string(), spikes))
}

async fn fetch_day_top(
    client: &Client,
    lang: &str,
    date: NaiveDate,
) -> Result<Option<Vec<WikiArticle>>> {
    let url = format!(
        "https://wikimedia.org/api/rest_v1/metrics/pageviews/top/{lang}.wikipedia/all-access/{}",
        date.format("%Y/%m/%d")
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .with_context(|| format!("request failed for {url}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    let parsed: WikiTopResponse = resp
        .error_for_status()
        .with_context(|| format!("non-success HTTP status for {url}"))?
        .json()
        .await
        .with_context(|| format!("failed to parse Wikimedia JSON for {url}"))?;

    Ok(parsed.items.into_iter().next().map(|i| i.articles))
}

/// Fetches Wikidata Q-IDs (`wikibase_item`) in a single batched MediaWiki API call,
/// paced by a dedicated semaphore with automatic retry on HTTP 429.
async fn fetch_wikidata_ids(
    client: &Client,
    lang: &str,
    spikes: &[WikiSpike],
) -> Result<HashMap<String, String>> {
    let titles_param = spikes
        .iter()
        .map(|s| s.title.as_str())
        .collect::<Vec<_>>()
        .join("|");

    let url = format!("https://{lang}.wikipedia.org/w/api.php");

    for attempt in 0..2 {
        let _permit = mediawiki_semaphore().acquire().await.ok();
        let resp = client
            .get(&url)
            .query(&[
                ("action", "query"),
                ("prop", "pageprops"),
                ("ppprop", "wikibase_item"),
                ("format", "json"),
                ("redirects", "1"),
                ("titles", titles_param.as_str()),
            ])
            .send()
            .await
            .with_context(|| format!("MediaWiki Q-ID lookup failed for {lang}.wikipedia"))?;

        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
            let wait_secs = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(2)
                .clamp(1, 6);
            drop(_permit);
            tokio::time::sleep(StdDuration::from_secs(wait_secs)).await;
            continue;
        }

        let parsed: MediaWikiQueryResponse = resp.error_for_status()?.json().await?;
        // Small polite pause to keep burst rate below Wikimedia Edge threshold.
        tokio::time::sleep(StdDuration::from_millis(120)).await;
        return Ok(extract_wikidata_map(parsed));
    }

    Ok(HashMap::new())
}

fn extract_wikidata_map(resp: MediaWikiQueryResponse) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(pages) = resp.query.and_then(|q| q.pages) else {
        return map;
    };
    for page in pages.into_values() {
        if let (Some(title), Some(qid)) = (
            page.title,
            page.pageprops.and_then(|pp| pp.wikibase_item),
        ) && !qid.trim().is_empty()
        {
            map.insert(title, qid);
        }
    }
    map
}

fn compute_spikes(
    cfg: WikiLangConfig,
    current: &[WikiArticle],
    prev_day: &[WikiArticle],
    prev_week: &[WikiArticle],
) -> Vec<WikiSpike> {
    let mut baseline_map: HashMap<&str, u64> = HashMap::new();
    for a in prev_day {
        baseline_map.insert(a.article.as_str(), a.views);
    }
    for a in prev_week {
        baseline_map
            .entry(a.article.as_str())
            .and_modify(|v| *v = (*v).max(a.views))
            .or_insert(a.views);
    }

    let mut surging: Vec<WikiSpike> = Vec::new();
    let mut steady: Vec<WikiSpike> = Vec::new();

    for art in current {
        if is_service_or_noise_page(&art.article) {
            continue;
        }
        let baseline_views = baseline_map.get(art.article.as_str()).copied();
        let surge_ratio = baseline_views.map(|b| art.views as f64 / b.max(1) as f64);

        let spike = WikiSpike {
            lang: cfg.lang.to_string(),
            region: cfg.region,
            title: art.article.replace('_', " "),
            views: art.views,
            prev_views: baseline_views,
            surge_ratio,
            rank: art.rank,
            wikidata_id: None,
        };

        // Newly entered top list OR >=35% surge over max(prev_day, prev_week) counts as active spike.
        let is_surge = match surge_ratio {
            None => true,
            Some(ratio) => ratio >= 1.35,
        };
        if is_surge {
            surging.push(spike);
        } else {
            steady.push(spike);
        }
    }

    surging.sort_by_key(|spike| std::cmp::Reverse(spike.views));
    steady.sort_by_key(|spike| std::cmp::Reverse(spike.views));

    let mut result = surging;
    if result.len() < cfg.max_items {
        let needed = cfg.max_items - result.len();
        result.extend(steady.into_iter().take(needed));
    }
    result.truncate(cfg.max_items);
    result
}

/// Filters out Wikipedia main pages, special/system namespaces, technical artifacts,
/// and recurring evergreen NSFW/adult pages that distort signal quality.
pub fn is_service_or_noise_page(article: &str) -> bool {
    let lower = article.to_lowercase();
    if lower == "-" || lower == "404.php" || lower == "null" || lower == "undefined" {
        return true;
    }

    const EXACT_IGNORE: &[&str] = &[
        "main_page",
        "заглавная_страница",
        "головна_сторінка",
        "portada",
        "página_principal",
        "pagina_principale",
        "hauptseite",
        "strona_główna",
        "ana_sayfa",
        "halaman_utama",
        "メインページ",
        "मुखपृष्ठ",
        "الصفحة_الرئيسية",
        "صفحهٔ_اصلی",
        "wikipédia:accueil_principal",
        "wikipedia:首页",
        "위키백과:대문",
        // Evergreen NSFW / adult traffic across editions
        "xhamster",
        "pornhub",
        "xnxx",
        "xvideos",
        ".xxx",
        "زن_در_بالا",
        "شیوه_قاشقی",
        "داگی_استایل",
        "نو_سكس_فور_بن",
    ];
    if EXACT_IGNORE.contains(&lower.as_str()) {
        return true;
    }

    const CONTAINS_IGNORE: &[&str] = &[
        "روش_آمیزش_جنسی",
        "sex_position",
        "آمیزش_جنسی",
    ];
    if CONTAINS_IGNORE.iter().any(|pat| lower.contains(pat)) {
        return true;
    }

    const PREFIX_IGNORE: &[&str] = &[
        "special:",
        "wikipedia:",
        "portal:",
        "file:",
        "category:",
        "help:",
        "template:",
        "talk:",
        "user:",
        "служебная:",
        "википедия:",
        "портал:",
        "файл:",
        "категория:",
        "спеціальна:",
        "вікіпедія:",
        "especial:",
        "spécial:",
        "wikipédia:",
        "spezial:",
        "specjalna:",
        "speciale:",
        "özel:",
        "vikipedi:",
        "خاص:",
        "ويكيبيديا:",
        "ویژه:",
        "ویکی‌پدیا:",
        "特別:",
        "특수:",
        "위키백과:",
        "विशेष:",
        "istimewa:",
    ];
    PREFIX_IGNORE.iter().any(|p| lower.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MacroRegion;

    #[test]
    fn filters_service_and_nsfw_pages_across_languages() {
        assert!(is_service_or_noise_page("Main_Page"));
        assert!(is_service_or_noise_page("Special:Search"));
        assert!(is_service_or_noise_page("Заглавная_страница"));
        assert!(is_service_or_noise_page("Служебная:Поиск"));
        assert!(is_service_or_noise_page("Wikipedia:Featured_pictures"));
        assert!(is_service_or_noise_page(".xxx"));
        assert!(is_service_or_noise_page("زن_در_بالا"));
        assert!(is_service_or_noise_page("شمع‌کوب_(روش_آمیزش_جنسی)"));
        assert!(!is_service_or_noise_page("Michael_Caine"));
        assert!(!is_service_or_noise_page("Землетрясение"));
    }

    #[test]
    fn prioritizes_surging_articles_against_day_and_week_baseline() {
        let cfg = WikiLangConfig {
            lang: "en",
            region: MacroRegion::NorthAmerica,
            max_items: 2,
        };
        let current = vec![
            WikiArticle { article: "Main_Page".into(), views: 5_000_000, rank: 1 },
            WikiArticle { article: "Weekly_Recurring".into(), views: 500_000, rank: 2 },
            WikiArticle { article: "Breaking_Event".into(), views: 300_000, rank: 3 },
            WikiArticle { article: "Surging_Topic".into(), views: 400_000, rank: 4 },
        ];
        let prev_day = vec![
            WikiArticle { article: "Surging_Topic".into(), views: 100_000, rank: 20 },
        ];
        // Weekly_Recurring was huge 7 days ago, so it's NOT a real surge!
        let prev_week = vec![
            WikiArticle { article: "Weekly_Recurring".into(), views: 480_000, rank: 2 },
        ];

        let spikes = compute_spikes(cfg, &current, &prev_day, &prev_week);
        assert_eq!(spikes.len(), 2);
        assert_eq!(spikes[0].title, "Surging Topic");
        assert_eq!(spikes[1].title, "Breaking Event");
        assert!(spikes[0].surge_ratio.unwrap() >= 3.9);
        assert!(spikes[1].surge_ratio.is_none());
    }

    #[test]
    fn extracts_wikidata_ids_from_mediawiki_response() {
        let json = r#"{
          "query": {
            "pages": {
              "1": {"title": "Кейн, Майкл", "pageprops": {"wikibase_item": "Q123351"}},
              "2": {"title": "Без привязки", "pageprops": {}}
            }
          }
        }"#;
        let parsed: MediaWikiQueryResponse = serde_json::from_str(json).expect("valid JSON");
        let map = extract_wikidata_map(parsed);
        assert_eq!(map.get("Кейн, Майкл").map(String::as_str), Some("Q123351"));
        assert!(!map.contains_key("Без привязки"));
    }
}
