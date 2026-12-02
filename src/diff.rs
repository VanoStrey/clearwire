use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use chrono::{DateTime, Duration, Utc};

use crate::models::{MacroRegion, WorldSnapshot};

/// A topic/query appearing simultaneously across multiple countries or Wikipedia languages.
#[derive(Debug, Clone)]
pub struct CrossBorderSignal {
    pub label: String,
    pub wikidata_id: Option<String>,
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
    pub wikidata_id: Option<String>,
    pub metric: String,
    pub weight: u64,
}

/// A trend that persisted from the baseline snapshot (potentially escalating).
#[derive(Debug, Clone)]
pub struct PersistentSignal {
    pub geo: String,
    pub query: String,
    pub prev_score: u64,
    pub current_score: u64,
}

/// Automated triage analysis comparing the current snapshot against a ~24h baseline.
#[derive(Debug, Clone)]
pub struct SnapshotAnalysis {
    pub previous_collected_at: Option<DateTime<Utc>>,
    pub cross_border: Vec<CrossBorderSignal>,
    pub unexplained_anomalies: Vec<UnexplainedAnomaly>,
    pub persistent_trends: Vec<PersistentSignal>,
    pub new_trends_count: usize,
}

/// Loads the best historical `*_raw.json` baseline in `out_dir`:
/// 1. Prefers a snapshot closest to 24h ago within [18h, 36h].
/// 2. Else prefers the most recent snapshot at least 6h old.
/// 3. Else falls back to the latest older snapshot.
pub fn load_baseline_snapshot(
    out_dir: &Path,
    current_collected_at: DateTime<Utc>,
) -> Option<WorldSnapshot> {
    let entries = fs::read_dir(out_dir).ok()?;
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("_raw.json"))
        })
        .collect();

    paths.sort();

    // Read only the most recent 40 snapshots to keep startup instant even after months of history.
    let mut older_snapshots = Vec::new();
    for path in paths.into_iter().rev().take(40) {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(snap) = serde_json::from_str::<WorldSnapshot>(&content) else {
            continue;
        };
        if snap.collected_at < current_collected_at {
            older_snapshots.push(snap);
        }
    }

    select_best_baseline(older_snapshots, current_collected_at)
}

fn select_best_baseline(
    candidates: Vec<WorldSnapshot>,
    now: DateTime<Utc>,
) -> Option<WorldSnapshot> {
    if candidates.is_empty() {
        return None;
    }

    let target_age = Duration::hours(24);
    let min_ideal = Duration::hours(18);
    let max_ideal = Duration::hours(36);
    let min_mature = Duration::hours(6);

    // 1. Closest to 24h inside [18h, 36h]
    if let Some((idx, _)) = candidates
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let age = now - s.collected_at;
            age >= min_ideal && age <= max_ideal
        })
        .min_by_key(|(_, s)| ((now - s.collected_at) - target_age).num_seconds().abs())
    {
        return candidates.into_iter().nth(idx);
    }

    // 2. Most recent snapshot >= 6h old
    if let Some((idx, _)) = candidates
        .iter()
        .enumerate()
        .filter(|(_, s)| (now - s.collected_at) >= min_mature)
        .max_by_key(|(_, s)| s.collected_at)
    {
        return candidates.into_iter().nth(idx);
    }

    // 3. Fallback: latest older snapshot
    candidates.into_iter().max_by_key(|s| s.collected_at)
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

/// Clusters cross-border signals across Google Trends, Baidu, and Wikipedia.
/// Uses universal Wikidata Q-IDs (`qid:Q...`) for Wikipedia spikes so Cyrillic, Chinese,
/// Arabic, Japanese, Korean, and Latin editions merge into a single global entity!
fn detect_cross_border(snapshot: &WorldSnapshot) -> Vec<CrossBorderSignal> {
    struct Bucket {
        display: String,
        display_priority: u8,
        wikidata_id: Option<String>,
        sources: BTreeSet<String>,
        weight: u64,
    }

    let mut buckets: HashMap<String, Bucket> = HashMap::new();
    // Map normalized title -> Wikidata bucket key so search queries matching a wiki title can also merge.
    let mut title_to_qid_key: HashMap<String, String> = HashMap::new();

    // Pass 1a: Pre-index all normalized titles that have a Wikidata Q-ID
    // so spikes missing a Q-ID (e.g. transient rate-limit) still merge by title.
    for w in &snapshot.wiki_spikes {
        if let Some(qid) = &w.wikidata_id {
            let norm_title = normalize_key(&w.title);
            if norm_title.chars().count() >= 2 {
                title_to_qid_key.insert(norm_title, format!("qid:{qid}"));
            }
        }
    }

    // Pass 1b: Wikipedia spikes (using Wikidata Q-ID or mapped title key).
    for w in &snapshot.wiki_spikes {
        let norm_title = normalize_key(&w.title);
        if norm_title.chars().count() < 2 {
            continue;
        }
        let bucket_key = match &w.wikidata_id {
            Some(qid) => format!("qid:{qid}"),
            None => title_to_qid_key
                .get(&norm_title)
                .cloned()
                .unwrap_or_else(|| format!("txt:{norm_title}")),
        };

        // Prefer Russian or English label for clean readability in Russian briefings.
        let priority = match w.lang.as_str() {
            "ru" => 3,
            "en" => 2,
            _ => 1,
        };

        let entry = buckets.entry(bucket_key).or_insert_with(|| Bucket {
            display: w.title.clone(),
            display_priority: priority,
            wikidata_id: w.wikidata_id.clone(),
            sources: BTreeSet::new(),
            weight: 0,
        });
        if priority > entry.display_priority {
            entry.display = w.title.clone();
            entry.display_priority = priority;
        }
        entry.sources.insert(format!("{}.wiki", w.lang));
        entry.weight = entry.weight.saturating_add(w.views);
    }

    // Pass 2: Search trends (merge into an existing Wikidata bucket if normalized text matches).
    for t in &snapshot.trends {
        let norm = normalize_key(&t.query);
        if norm.chars().count() < 3 {
            continue;
        }
        let bucket_key = title_to_qid_key
            .get(&norm)
            .cloned()
            .unwrap_or_else(|| format!("txt:{norm}"));

        let entry = buckets.entry(bucket_key).or_insert_with(|| Bucket {
            display: t.query.clone(),
            display_priority: 1,
            wikidata_id: None,
            sources: BTreeSet::new(),
            weight: 0,
        });
        entry.sources.insert(t.geo.clone());
        entry.weight = entry.weight.saturating_add(t.traffic_score.max(100));
    }

    let mut signals: Vec<CrossBorderSignal> = buckets
        .into_values()
        .filter(|b| b.sources.len() >= 2)
        .map(|b| CrossBorderSignal {
            label: b.display,
            wikidata_id: b.wikidata_id,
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
                wikidata_id: None,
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
                wikidata_id: w.wikidata_id.clone(),
                metric: surge_label,
                weight: w.views,
            });
        }
    }

    anomalies.sort_by_key(|a| std::cmp::Reverse(a.weight));

    // Deduplicate across scripts using Wikidata Q-ID AND normalized title
    // (so a search query "Michael Caine" and wiki spike "Michael Caine" [Q123351] merge too).
    let mut seen_qids = BTreeSet::new();
    let mut seen_titles = BTreeSet::new();
    anomalies.retain(|a| {
        let norm = normalize_key(&a.label);
        let qid_fresh = a
            .wikidata_id
            .as_ref()
            .is_none_or(|qid| seen_qids.insert(qid.clone()));
        let title_fresh = seen_titles.insert(norm);
        qid_fresh && title_fresh
    });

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

    fn empty_snapshot_at(dt: DateTime<Utc>) -> WorldSnapshot {
        WorldSnapshot {
            collected_at: dt,
            wiki_date: None,
            trends: vec![],
            wiki_spikes: vec![],
            market_signals: vec![],
            macro_quotes: vec![],
            earthquakes: vec![],
            statuses: vec![],
        }
    }

    #[test]
    fn merges_cross_script_entities_by_wikidata_qid() {
        let cur = WorldSnapshot {
            collected_at: Utc::now(),
            wiki_date: Some("2026-12-01".into()),
            trends: vec![make_trend("US", "Michael Caine", 50_000)],
            wiki_spikes: vec![
                WikiSpike {
                    lang: "en".into(),
                    region: MacroRegion::NorthAmerica,
                    title: "Michael Caine".into(),
                    views: 2_000_000,
                    prev_views: None,
                    surge_ratio: None,
                    rank: 2,
                    wikidata_id: Some("Q123351".into()),
                },
                WikiSpike {
                    lang: "ru".into(),
                    region: MacroRegion::RussiaAndCis,
                    title: "Кейн, Майкл".into(),
                    views: 108_000,
                    prev_views: None,
                    surge_ratio: None,
                    rank: 1,
                    wikidata_id: Some("Q123351".into()),
                },
                WikiSpike {
                    lang: "zh".into(),
                    region: MacroRegion::China,
                    title: "米高·肯恩".into(),
                    views: 12_500,
                    prev_views: None,
                    surge_ratio: None,
                    rank: 3,
                    wikidata_id: Some("Q123351".into()),
                },
            ],
            market_signals: vec![],
            macro_quotes: vec![],
            earthquakes: vec![],
            statuses: vec![],
        };

        let analysis = analyze_snapshot(&cur, None);
        assert_eq!(analysis.cross_border.len(), 1);
        let sig = &analysis.cross_border[0];
        assert_eq!(sig.label, "Кейн, Майкл");
        assert_eq!(sig.wikidata_id.as_deref(), Some("Q123351"));
        assert_eq!(sig.sources.len(), 4); // US, en.wiki, ru.wiki, zh.wiki
        // Anomalies should also deduplicate Q123351 to 1 entry!
        assert_eq!(analysis.unexplained_anomalies.len(), 1);
    }

    #[test]
    fn selects_24h_baseline_over_recent_run() {
        let now = Utc::now();
        let snap_20m = empty_snapshot_at(now - Duration::minutes(20));
        let snap_23h = empty_snapshot_at(now - Duration::hours(23));
        let snap_48h = empty_snapshot_at(now - Duration::hours(48));

        let chosen = select_best_baseline(vec![snap_20m, snap_48h, snap_23h.clone()], now)
            .expect("should pick 23h baseline");
        assert_eq!(chosen.collected_at, snap_23h.collected_at);
    }
}
