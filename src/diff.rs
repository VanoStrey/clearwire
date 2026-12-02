use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::models::{MacroRegion, WorldSnapshot};

/// A topic/query appearing simultaneously across multiple countries or Wikipedia languages.
#[derive(Debug, Clone)]
pub struct CrossBorderSignal {
    pub label: String,
    pub sources: Vec<String>,
    pub total_weight: u64,
}

/// A high-magnitude spike lacking headline context — prime target for agent web search.
#[derive(Debug, Clone)]
pub struct UnexplainedAnomaly {
    pub kind: &'static str,
    pub origin: String,
    pub region: MacroRegion,
    pub label: String,
    pub metric: String,
    pub weight: u64,
}

/// A trend that persisted from the previous snapshot (potentially escalating).
#[derive(Debug, Clone)]
pub struct PersistentSignal {
    pub geo: String,
    pub query: String,
    pub prev_score: u64,
    pub current_score: u64,
}

/// Automated triage analysis comparing the current snapshot against the previous run.
#[derive(Debug, Clone)]
pub struct SnapshotAnalysis {
    pub previous_collected_at: Option<DateTime<Utc>>,
    pub cross_border: Vec<CrossBorderSignal>,
    pub unexplained_anomalies: Vec<UnexplainedAnomaly>,
    pub persistent_trends: Vec<PersistentSignal>,
    pub new_trends_count: usize,
}

/// Loads the most recent `*_raw.json` snapshot in `out_dir` older than `current_collected_at`.
pub fn load_latest_previous_snapshot(
    out_dir: &Path,
    current_collected_at: DateTime<Utc>,
) -> Option<WorldSnapshot> {
    let entries = fs::read_dir(out_dir).ok()?;
    let mut candidates: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("_raw.json"))
        })
        .collect();

    candidates.sort();
    for path in candidates.into_iter().rev() {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(snap) = serde_json::from_str::<WorldSnapshot>(&content) else {
            continue;
        };
        if snap.collected_at < current_collected_at {
            return Some(snap);
        }
    }
    None
}

/// Runs deterministic triage over the current snapshot and optional previous baseline.
pub fn analyze_snapshot(
    current: &WorldSnapshot,
    previous: Option<&WorldSnapshot>,
) -> SnapshotAnalysis {
    let cross_border = detect_cross_border(current);
    let unexplained_anomalies = detect_unexplained_anomalies(current);
    let (persistent_trends, new_trends_count) = detect_persistence(current, previous);

    SnapshotAnalysis {
        previous_collected_at: previous.map(|p| p.collected_at),
        cross_border,
        unexplained_anomalies,
        persistent_trends,
        new_trends_count,
    }
}

fn normalize_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn detect_cross_border(snapshot: &WorldSnapshot) -> Vec<CrossBorderSignal> {
    struct Bucket {
        display: String,
        sources: BTreeSet<String>,
        weight: u64,
    }

    let mut buckets: HashMap<String, Bucket> = HashMap::new();

    for t in &snapshot.trends {
        let key = normalize_key(&t.query);
        if key.chars().count() < 3 {
            continue;
        }
        let entry = buckets.entry(key).or_insert_with(|| Bucket {
            display: t.query.clone(),
            sources: BTreeSet::new(),
            weight: 0,
        });
        entry.sources.insert(t.geo.clone());
        entry.weight = entry.weight.saturating_add(t.traffic_score.max(100));
    }

    for w in &snapshot.wiki_spikes {
        let key = normalize_key(&w.title);
        if key.chars().count() < 3 {
            continue;
        }
        let entry = buckets.entry(key).or_insert_with(|| Bucket {
            display: w.title.clone(),
            sources: BTreeSet::new(),
            weight: 0,
        });
        entry.sources.insert(format!("{}.wiki", w.lang));
        entry.weight = entry.weight.saturating_add(w.views);
    }

    let mut signals: Vec<CrossBorderSignal> = buckets
        .into_values()
        .filter(|b| b.sources.len() >= 2)
        .map(|b| CrossBorderSignal {
            label: b.display,
            sources: b.sources.into_iter().collect(),
            total_weight: b.weight,
        })
        .collect();

    signals.sort_by_key(|s| std::cmp::Reverse((s.sources.len(), s.total_weight)));
    signals.truncate(15);
    signals
}

fn detect_unexplained_anomalies(snapshot: &WorldSnapshot) -> Vec<UnexplainedAnomaly> {
    let mut anomalies = Vec::new();

    // High-traffic search queries with zero context headlines.
    for t in &snapshot.trends {
        if t.context_headlines.is_empty() && t.traffic_score >= 500 {
            anomalies.push(UnexplainedAnomaly {
                kind: "search",
                origin: t.geo.clone(),
                region: t.region,
                label: t.query.clone(),
                metric: t
                    .traffic_label
                    .clone()
                    .unwrap_or_else(|| t.traffic_score.to_string()),
                weight: t.traffic_score,
            });
        }
    }

    // Major Wikipedia spikes (always lack explanatory headlines — prime OSINT targets).
    for w in &snapshot.wiki_spikes {
        let big_surge = w.surge_ratio.is_none() || w.surge_ratio.is_some_and(|r| r >= 4.0);
        if big_surge && (w.views >= 15_000 || w.surge_ratio.is_some_and(|r| r >= 8.0)) {
            let surge_label = match w.surge_ratio {
                Some(r) => format!("{} просм. ({r:.1}x)", w.views),
                None => format!("{} просм. (NEW)", w.views),
            };
            anomalies.push(UnexplainedAnomaly {
                kind: "wiki",
                origin: format!("{}.wiki", w.lang),
                region: w.region,
                label: w.title.clone(),
                metric: surge_label,
                weight: w.views,
            });
        }
    }

    anomalies.sort_by_key(|a| std::cmp::Reverse(a.weight));

    // Keep the highest-weight entry per normalized title so one global entity
    // doesn't occupy 6 slots across different Wikipedia languages.
    let mut seen = BTreeSet::new();
    anomalies.retain(|a| seen.insert(normalize_key(&a.label)));

    anomalies.truncate(18);
    anomalies
}

fn detect_persistence(
    current: &WorldSnapshot,
    previous: Option<&WorldSnapshot>,
) -> (Vec<PersistentSignal>, usize) {
    let Some(prev) = previous else {
        return (Vec::new(), current.trends.len());
    };

    let mut prev_map: HashMap<(String, String), u64> = HashMap::new();
    for t in &prev.trends {
        prev_map.insert((t.geo.clone(), normalize_key(&t.query)), t.traffic_score);
    }

    let mut persistent = Vec::new();
    let mut new_count = 0usize;

    for t in &current.trends {
        let key = (t.geo.clone(), normalize_key(&t.query));
        if let Some(&prev_score) = prev_map.get(&key) {
            persistent.push(PersistentSignal {
                geo: t.geo.clone(),
                query: t.query.clone(),
                prev_score,
                current_score: t.traffic_score,
            });
        } else {
            new_count += 1;
        }
    }

    // Escalating trends first, then highest current score.
    persistent.sort_by_key(|p| {
        std::cmp::Reverse((p.current_score > p.prev_score, p.current_score))
    });
    persistent.truncate(20);
    (persistent, new_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{TrendItem, WikiSpike};

    fn make_trend(geo: &str, query: &str, score: u64) -> TrendItem {
        TrendItem {
            source: "google_trends".into(),
            region: MacroRegion::Europe,
            geo: geo.into(),
            query: query.into(),
            traffic_label: Some(format!("{score}+")),
            traffic_score: score,
            published_at: None,
            context_headlines: vec![],
        }
    }

    #[test]
    fn detects_cross_border_persistence_and_anomalies() {
        let prev = WorldSnapshot {
            collected_at: Utc::now() - chrono::Duration::hours(12),
            wiki_date: Some("2026-12-01".into()),
            trends: vec![make_trend("RU", "аэропорт пулково", 1_000)],
            wiki_spikes: vec![],
            statuses: vec![],
        };

        let cur = WorldSnapshot {
            collected_at: Utc::now(),
            wiki_date: Some("2026-12-01".into()),
            trends: vec![
                make_trend("RU", "аэропорт пулково", 2_000),
                make_trend("UA", "аэропорт пулково", 500),
                make_trend("US", "new event", 5_000),
            ],
            wiki_spikes: vec![
                WikiSpike {
                    lang: "en".into(),
                    region: MacroRegion::NorthAmerica,
                    title: "Michael Caine".into(),
                    views: 2_000_000,
                    prev_views: None,
                    surge_ratio: None,
                    rank: 2,
                },
                WikiSpike {
                    lang: "de".into(),
                    region: MacroRegion::Europe,
                    title: "Michael Caine".into(),
                    views: 250_000,
                    prev_views: None,
                    surge_ratio: None,
                    rank: 1,
                },
            ],
            statuses: vec![],
        };

        let analysis = analyze_snapshot(&cur, Some(&prev));
        assert_eq!(analysis.new_trends_count, 2);
        assert_eq!(analysis.persistent_trends.len(), 1);
        assert_eq!(analysis.persistent_trends[0].prev_score, 1_000);
        assert_eq!(analysis.persistent_trends[0].current_score, 2_000);
        assert_eq!(analysis.cross_border.len(), 2);
        assert!(!analysis.unexplained_anomalies.is_empty());
    }
}
