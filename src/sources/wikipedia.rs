use std::collections::HashMap;

use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate, Utc};
use reqwest::Client;
use serde::Deserialize;

use crate::config::WikiLangConfig;
use crate::models::WikiSpike;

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

/// Fetches Wikipedia top pageviews for a language edition and computes day-over-day surges.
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

    let prev_date = target_date - Duration::days(1);
    let prev_articles = fetch_day_top(client, cfg.lang, prev_date)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();

    let spikes = compute_spikes(cfg, &current_articles, &prev_articles);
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

fn compute_spikes(
    cfg: WikiLangConfig,
    current: &[WikiArticle],
    previous: &[WikiArticle],
) -> Vec<WikiSpike> {
    let prev_map: HashMap<&str, u64> = previous
        .iter()
        .map(|a| (a.article.as_str(), a.views))
        .collect();

    let mut surging: Vec<WikiSpike> = Vec::new();
    let mut steady: Vec<WikiSpike> = Vec::new();

    for art in current {
        if is_service_or_noise_page(&art.article) {
            continue;
        }
        let prev_views = prev_map.get(art.article.as_str()).copied();
        let surge_ratio = prev_views.map(|p| art.views as f64 / p.max(1) as f64);

        let spike = WikiSpike {
            lang: cfg.lang.to_string(),
            region: cfg.region,
            title: art.article.replace('_', " "),
            views: art.views,
            prev_views,
            surge_ratio,
            rank: art.rank,
        };

        // Newly entered top list OR >=35% day-over-day surge counts as an active spike.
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

/// Filters out Wikipedia main pages, special/system namespaces, and technical artifacts.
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
        "xhamster",
        "pornhub",
        "xnxx",
    ];
    if EXACT_IGNORE.contains(&lower.as_str()) {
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
    fn filters_service_pages_across_languages() {
        assert!(is_service_or_noise_page("Main_Page"));
        assert!(is_service_or_noise_page("Special:Search"));
        assert!(is_service_or_noise_page("Заглавная_страница"));
        assert!(is_service_or_noise_page("Служебная:Поиск"));
        assert!(is_service_or_noise_page("Wikipedia:Featured_pictures"));
        assert!(!is_service_or_noise_page("Michael_Caine"));
        assert!(!is_service_or_noise_page("Землетрясение"));
    }

    #[test]
    fn prioritizes_surging_articles_over_evergreen() {
        let cfg = WikiLangConfig {
            lang: "en",
            region: MacroRegion::NorthAmerica,
            max_items: 2,
        };
        let current = vec![
            WikiArticle { article: "Main_Page".into(), views: 5_000_000, rank: 1 },
            WikiArticle { article: "YouTube".into(), views: 800_000, rank: 2 },
            WikiArticle { article: "Breaking_Event".into(), views: 300_000, rank: 3 },
            WikiArticle { article: "Surging_Topic".into(), views: 400_000, rank: 4 },
        ];
        let previous = vec![
            WikiArticle { article: "YouTube".into(), views: 790_000, rank: 2 },
            WikiArticle { article: "Surging_Topic".into(), views: 100_000, rank: 20 },
        ];

        let spikes = compute_spikes(cfg, &current, &previous);
        assert_eq!(spikes.len(), 2);
        assert_eq!(spikes[0].title, "Surging Topic");
        assert_eq!(spikes[1].title, "Breaking Event");
        assert!(spikes[0].surge_ratio.unwrap() >= 3.9);
        assert!(spikes[1].surge_ratio.is_none());
    }
}
