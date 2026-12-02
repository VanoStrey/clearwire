pub mod baidu;
pub mod google_trends;
pub mod wikipedia;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;
use reqwest::Client;
use tokio::sync::Semaphore;

use crate::config::{GOOGLE_GEOS, USER_AGENT, WIKI_LANGS};
use crate::models::{SourceStatus, TrendItem, WikiSpike, WorldSnapshot};

#[derive(Debug, Clone, Copy)]
pub struct CollectOptions {
    pub enable_google: bool,
    pub enable_baidu: bool,
    pub enable_wiki: bool,
    pub concurrency: usize,
}

/// Collects trends and Wikipedia spikes concurrently across all configured regions.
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

    let mut trends: Vec<TrendItem> = Vec::new();
    let mut wiki_spikes: Vec<WikiSpike> = Vec::new();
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

    Ok(WorldSnapshot {
        collected_at: Utc::now(),
        wiki_date,
        trends,
        wiki_spikes,
        statuses,
    })
}
