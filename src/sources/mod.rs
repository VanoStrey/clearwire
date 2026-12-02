pub mod baidu;
pub mod google_trends;
pub mod macro_pulse;
pub mod polymarket;
pub mod wikipedia;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;
use reqwest::Client;
use tokio::sync::Semaphore;

use crate::config::{GOOGLE_GEOS, USER_AGENT, WIKI_LANGS};
use crate::models::{
    MacroQuote, MarketSignal, QuakeEvent, SourceStatus, TrendItem, WikiSpike, WorldSnapshot,
};

#[derive(Debug, Clone, Copy)]
pub struct CollectOptions {
    pub enable_google: bool,
    pub enable_baidu: bool,
    pub enable_wiki: bool,
    pub enable_polymarket: bool,
    pub enable_macro: bool,
    pub concurrency: usize,
}

/// Collects trends, Wikipedia spikes (with Wikidata Q-IDs), Polymarket movers,
/// and macro/seismic pulse concurrently across all configured regions.
pub async fn collect_world_snapshot(opts: CollectOptions) -> Result<WorldSnapshot> {
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .build()?;

    let semaphore = Arc::new(Semaphore::new(opts.concurrency.max(1)));

    let mut trend_handles = Vec::new();
    let mut wiki_handles = Vec::new();

    if opts.enable_google {
        for &cfg in GOOGLE_GEOS {
            let client = client.clone();
            let sem = semaphore.clone();
            trend_handles.push(tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.ok();
                let source_id = format!("google_trends:{}", cfg.geo);
                match google_trends::fetch_google_trends(&client, cfg).await {
                    Ok(items) => {
                        let status = SourceStatus {
                            source_id,
                            ok: true,
                            items_count: items.len(),
                            error: None,
                        };
                        (items, status)
                    }
                    Err(err) => {
                        let status = SourceStatus {
                            source_id,
                            ok: false,
                            items_count: 0,
                            error: Some(err.to_string()),
                        };
                        (Vec::new(), status)
                    }
                }
            }));
        }
    }

    if opts.enable_baidu {
        let client = client.clone();
        let sem = semaphore.clone();
        trend_handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.ok();
            let source_id = "baidu_hot:CN".to_string();
            match baidu::fetch_baidu_trends(&client).await {
                Ok(items) => {
                    let status = SourceStatus {
                        source_id,
                        ok: true,
                        items_count: items.len(),
                        error: None,
                    };
                    (items, status)
                }
                Err(err) => {
                    let status = SourceStatus {
                        source_id,
                        ok: false,
                        items_count: 0,
                        error: Some(err.to_string()),
                    };
                    (Vec::new(), status)
                }
            }
        }));
    }

    if opts.enable_wiki {
        for &cfg in WIKI_LANGS {
            let client = client.clone();
            let sem = semaphore.clone();
            wiki_handles.push(tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.ok();
                let source_id = format!("wikipedia:{}", cfg.lang);
                match wikipedia::fetch_wiki_spikes(&client, cfg).await {
                    Ok((date_str, spikes)) => {
                        let status = SourceStatus {
                            source_id,
                            ok: true,
                            items_count: spikes.len(),
                            error: None,
                        };
                        (Some(date_str), spikes, status)
                    }
                    Err(err) => {
                        let status = SourceStatus {
                            source_id,
                            ok: false,
                            items_count: 0,
                            error: Some(err.to_string()),
                        };
                        (None, Vec::new(), status)
                    }
                }
            }));
        }
    }

    let poly_handle = if opts.enable_polymarket {
        let client = client.clone();
        Some(tokio::spawn(async move {
            let source_id = "polymarket:gamma".to_string();
            match polymarket::fetch_polymarket_signals(&client).await {
                Ok(items) => {
                    let status = SourceStatus {
                        source_id,
                        ok: true,
                        items_count: items.len(),
                        error: None,
                    };
                    (items, status)
                }
                Err(err) => {
                    let status = SourceStatus {
                        source_id,
                        ok: false,
                        items_count: 0,
                        error: Some(err.to_string()),
                    };
                    (Vec::new(), status)
                }
            }
        }))
    } else {
        None
    };

    let macro_handle = if opts.enable_macro {
        let client = client.clone();
        Some(tokio::spawn(async move {
            let (quotes, quakes_res) = tokio::join!(
                macro_pulse::fetch_macro_quotes(&client),
                macro_pulse::fetch_significant_quakes(&client),
            );
            let macro_status = SourceStatus {
                source_id: "macro:yahoo".to_string(),
                ok: !quotes.is_empty(),
                items_count: quotes.len(),
                error: if quotes.is_empty() {
                    Some("no macro quotes returned".into())
                } else {
                    None
                },
            };
            let (quakes, quake_status) = match quakes_res {
                Ok(q) => {
                    let status = SourceStatus {
                        source_id: "seismic:usgs".to_string(),
                        ok: true,
                        items_count: q.len(),
                        error: None,
                    };
                    (q, status)
                }
                Err(err) => {
                    let status = SourceStatus {
                        source_id: "seismic:usgs".to_string(),
                        ok: false,
                        items_count: 0,
                        error: Some(err.to_string()),
                    };
                    (Vec::new(), status)
                }
            };
            (quotes, quakes, macro_status, quake_status)
        }))
    } else {
        None
    };

    let mut trends: Vec<TrendItem> = Vec::new();
    let mut wiki_spikes: Vec<WikiSpike> = Vec::new();
    let mut market_signals: Vec<MarketSignal> = Vec::new();
    let mut macro_quotes: Vec<MacroQuote> = Vec::new();
    let mut earthquakes: Vec<QuakeEvent> = Vec::new();
    let mut statuses: Vec<SourceStatus> = Vec::new();
    let mut wiki_date: Option<String> = None;

    for handle in trend_handles {
        if let Ok((items, status)) = handle.await {
            trends.extend(items);
            statuses.push(status);
        }
    }

    for handle in wiki_handles {
        if let Ok((date_opt, spikes, status)) = handle.await {
            if wiki_date.is_none() {
                wiki_date = date_opt;
            }
            wiki_spikes.extend(spikes);
            statuses.push(status);
        }
    }

    if let Some(handle) = poly_handle
        && let Ok((items, status)) = handle.await
    {
        market_signals = items;
        statuses.push(status);
    }

    if let Some(handle) = macro_handle
        && let Ok((quotes, quakes, macro_status, quake_status)) = handle.await
    {
        macro_quotes = quotes;
        earthquakes = quakes;
        statuses.push(macro_status);
        statuses.push(quake_status);
    }

    Ok(WorldSnapshot {
        collected_at: Utc::now(),
        wiki_date,
        trends,
        wiki_spikes,
        market_signals,
        macro_quotes,
        earthquakes,
        statuses,
    })
}
