use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::models::{MacroRegion, WorldSnapshot};

pub struct SavedReportPaths {
    pub raw_json: PathBuf,
    pub markdown: PathBuf,
}

pub struct SavedAgentPaths {
    pub raw_json: PathBuf,
    pub prompt_file: PathBuf,
    pub latest_prompt: PathBuf,
    pub target_briefing: PathBuf,
}

/// Computes the canonical briefing Markdown path for a given snapshot timestamp.
pub fn briefing_path_for(out_dir: &Path, snapshot: &WorldSnapshot) -> PathBuf {
    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    out_dir.join(format!("{stamp}_briefing.md"))
}

/// Renders a clean, human-readable raw Markdown digest (used in `--raw-only` mode or without API key).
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
        "- Всплесков Википедии собрано: **{}** (дата: {})\n",
        snapshot.wiki_spikes.len(),
        snapshot.wiki_date.as_deref().unwrap_or("—")
    );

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

/// Persists both the raw JSON snapshot and the Markdown briefing/digest into `out_dir`.
pub fn save_reports(
    out_dir: &Path,
    snapshot: &WorldSnapshot,
    markdown_body: &str,
    is_synthesized: bool,
) -> Result<SavedReportPaths> {
    fs::create_dir_all(out_dir)
        .with_context(|| format!("failed to create output directory {}", out_dir.display()))?;

    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    let raw_json = out_dir.join(format!("{stamp}_raw.json"));
    let md_suffix = if is_synthesized { "briefing" } else { "raw" };
    let markdown = out_dir.join(format!("{stamp}_{md_suffix}.md"));

    let json_bytes = serde_json::to_string_pretty(snapshot)
        .context("failed to serialize WorldSnapshot to JSON")?;
    fs::write(&raw_json, json_bytes)
        .with_context(|| format!("failed to write {}", raw_json.display()))?;
    fs::write(&markdown, markdown_body)
        .with_context(|| format!("failed to write {}", markdown.display()))?;

    Ok(SavedReportPaths { raw_json, markdown })
}

/// Persists raw JSON + ready-to-execute prompt packet (`*_prompt.md` and `latest_prompt.md`)
/// for synthesis by an interactive AI agent (e.g., Antigravity).
pub fn save_agent_prompt(
    out_dir: &Path,
    snapshot: &WorldSnapshot,
    prompt_text: &str,
) -> Result<SavedAgentPaths> {
    fs::create_dir_all(out_dir)
        .with_context(|| format!("failed to create output directory {}", out_dir.display()))?;

    let stamp = snapshot.collected_at.format("%Y-%m-%d_%H-%M");
    let raw_json = out_dir.join(format!("{stamp}_raw.json"));
    let prompt_file = out_dir.join(format!("{stamp}_prompt.md"));
    let latest_prompt = out_dir.join("latest_prompt.md");
    let target_briefing = briefing_path_for(out_dir, snapshot);

    let json_bytes = serde_json::to_string_pretty(snapshot)
        .context("failed to serialize WorldSnapshot to JSON")?;
    fs::write(&raw_json, json_bytes)
        .with_context(|| format!("failed to write {}", raw_json.display()))?;
    fs::write(&prompt_file, prompt_text)
        .with_context(|| format!("failed to write {}", prompt_file.display()))?;
    fs::write(&latest_prompt, prompt_text)
        .with_context(|| format!("failed to write {}", latest_prompt.display()))?;

    Ok(SavedAgentPaths {
        raw_json,
        prompt_file,
        latest_prompt,
        target_briefing,
    })
}
