use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::models::{MacroRegion, WorldSnapshot};

pub struct SavedRawPaths {
    pub raw_json: PathBuf,
    pub raw_markdown: PathBuf,
}

pub struct SavedMissionPaths {
    pub raw_json: PathBuf,
    pub mission_file: PathBuf,
    pub latest_mission: PathBuf,
    pub target_briefing: PathBuf,
}

/// Computes the canonical briefing Markdown path for a given snapshot timestamp.
pub fn briefing_path_for(out_dir: &Path, snapshot: &WorldSnapshot) -> PathBuf {
    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    out_dir.join(format!("{stamp}_briefing.md"))
}

/// Renders a clean, human-readable raw Markdown digest (`--raw-only` mode).
pub fn render_raw_markdown(snapshot: &WorldSnapshot) -> String {
    let mut out = String::with_capacity(16 * 1024);
    let ok_sources = snapshot.statuses.iter().filter(|s| s.ok).count();
    let total_sources = snapshot.statuses.len();

    let _ = writeln!(
        out,
        "# Сырой срез мировых трендов ({} UTC)\n",
        snapshot.collected_at.format("%Y-%m-%d %H:%M")
    );
    let _ = writeln!(
        out,
        "- Источников успешно: **{ok_sources}/{total_sources}**"
    );
    let _ = writeln!(
        out,
        "- Поисковых трендов собрано: **{}**",
        snapshot.trends.len()
    );
    let _ = writeln!(
        out,
        "- Всплесков Википедии собрано: **{}** (дата: {})",
        snapshot.wiki_spikes.len(),
        snapshot.wiki_date.as_deref().unwrap_or("—")
    );
    let _ = writeln!(
        out,
        "- Polymarket: **{}** | Макро-котировок: **{}** | Землетрясений M5.5+: **{}**\n",
        snapshot.market_signals.len(),
        snapshot.macro_quotes.len(),
        snapshot.earthquakes.len()
    );

    if !snapshot.macro_quotes.is_empty() {
        let _ = writeln!(out, "## Макро-пульс");
        for q in &snapshot.macro_quotes {
            let delta = q
                .change_pct
                .map(|p| format!(" ({p:+.1}%)"))
                .unwrap_or_default();
            let _ = writeln!(out, "- **{}**: {:.2} {}{}", q.label, q.price, q.unit, delta);
        }
        let _ = writeln!(out);
    }

    if !snapshot.market_signals.is_empty() {
        let _ = writeln!(out, "## Polymarket (сдвиги за 24ч)");
        for m in &snapshot.market_signals {
            let _ = writeln!(
                out,
                "- **{}** — Да: **{:.1}%** ({:+.1} п.п., объём ${:.0}k)",
                m.question,
                m.yes_probability,
                m.day_change_pp,
                m.volume_24h / 1_000.0
            );
        }
        let _ = writeln!(out);
    }

    for region in MacroRegion::ALL_ORDERED {
        let trends: Vec<_> = snapshot
            .trends
            .iter()
            .filter(|t| t.region == region)
            .collect();
        let wiki: Vec<_> = snapshot
            .wiki_spikes
            .iter()
            .filter(|w| w.region == region)
            .collect();

        if trends.is_empty() && wiki.is_empty() {
            continue;
        }

        let _ = writeln!(out, "## {}\n", region.display_name());
        if !trends.is_empty() {
            let _ = writeln!(out, "### Поисковые тренды");
            for t in trends {
                let traffic = t.traffic_label.as_deref().unwrap_or("-");
                let _ = write!(out, "- **{}** (`{}`, {})", t.query, t.geo, traffic);
                if let Some(h) = t.context_headlines.first() {
                    let _ = write!(out, " — {}", h.title);
                }
                let _ = writeln!(out);
            }
            let _ = writeln!(out);
        }

        if !wiki.is_empty() {
            let _ = writeln!(out, "### Всплески Википедии");
            for w in wiki {
                let surge = match w.surge_ratio {
                    Some(r) => format!("{r:.1}x"),
                    None => "NEW".to_string(),
                };
                let _ = writeln!(
                    out,
                    "- **{}** (`{}.wiki`, {} просм., {})",
                    w.title, w.lang, w.views, surge
                );
            }
            let _ = writeln!(out);
        }
    }

    let failed: Vec<_> = snapshot.statuses.iter().filter(|s| !s.ok).collect();
    if !failed.is_empty() {
        let _ = writeln!(out, "## Ошибки сбора");
        for f in failed {
            let _ = writeln!(
                out,
                "- `{}`: {}",
                f.source_id,
                f.error.as_deref().unwrap_or("unknown")
            );
        }
    }

    out
}

/// Persists raw JSON + raw Markdown (`--raw-only`).
pub fn save_raw_only(
    out_dir: &Path,
    snapshot: &WorldSnapshot,
    raw_markdown_body: &str,
) -> Result<SavedRawPaths> {
    fs::create_dir_all(out_dir)
        .with_context(|| format!("failed to create output directory {}", out_dir.display()))?;

    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    let raw_json = out_dir.join(format!("{stamp}_raw.json"));
    let raw_markdown = out_dir.join(format!("{stamp}_raw.md"));

    let json_bytes = serde_json::to_string_pretty(snapshot)
        .context("failed to serialize WorldSnapshot to JSON")?;
    fs::write(&raw_json, json_bytes)
        .with_context(|| format!("failed to write {}", raw_json.display()))?;
    fs::write(&raw_markdown, raw_markdown_body)
        .with_context(|| format!("failed to write {}", raw_markdown.display()))?;

    Ok(SavedRawPaths {
        raw_json,
        raw_markdown,
    })
}

/// Persists raw JSON + agent OSINT mission packet (`*_mission.md` and `latest_mission.md`).
pub fn save_mission_files(
    out_dir: &Path,
    snapshot: &WorldSnapshot,
    mission_text: &str,
) -> Result<SavedMissionPaths> {
    fs::create_dir_all(out_dir)
        .with_context(|| format!("failed to create output directory {}", out_dir.display()))?;

    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    let raw_json = out_dir.join(format!("{stamp}_raw.json"));
    let mission_file = out_dir.join(format!("{stamp}_mission.md"));
    let latest_mission = out_dir.join("latest_mission.md");
    let target_briefing = briefing_path_for(out_dir, snapshot);

    let json_bytes = serde_json::to_string_pretty(snapshot)
        .context("failed to serialize WorldSnapshot to JSON")?;
    fs::write(&raw_json, json_bytes)
        .with_context(|| format!("failed to write {}", raw_json.display()))?;
    fs::write(&mission_file, mission_text)
        .with_context(|| format!("failed to write {}", mission_file.display()))?;
    fs::write(&latest_mission, mission_text)
        .with_context(|| format!("failed to write {}", latest_mission.display()))?;

    Ok(SavedMissionPaths {
        raw_json,
        mission_file,
        latest_mission,
        target_briefing,
    })
}
