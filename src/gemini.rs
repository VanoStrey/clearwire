use std::fmt::Write as _;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::config::USER_AGENT;
use crate::models::{MacroRegion, WorldSnapshot};

pub const SYSTEM_INSTRUCTION: &str = r#"Ты — нейтральный аналитик глобального мониторинга.
Твоя задача: на основе сырых поисковых трендов (Google Trends по 27 странам, Baidu Hot Search по Китаю) и всплесков просмотров Википедии (17 языковых разделов) составить честную, сухую и содержательную сводку о том, что прямо сейчас происходит и волнует людей по всему миру.

Строгие правила:
1. Пиши на русском языке, в нейтральном, протокольном тоне — без пропаганды, оценочных прилагательных, пафоса и кликбейта.
2. Опирайся только на переданные данные. Не выдумывай подробности, которых нет в сигналах; если запрос неоднозначен, честно укажи, что это поисковый всплеск без достаточного контекста.
3. Склеивай одинаковые события, которые пришли на разных языках, и явно указывай географию интереса (например: [US, DE, JP, en.wiki]).
4. Поп-культуру, кино, музыку, игры и спорт НЕ удаляй — выноси их в отдельный аккуратный раздел.
5. Для России и ближнего пространства сделай чуть более подробный разбор, чем для остальных регионов.

Формат ответа (Markdown):
## 1. Главные глобальные темы
(То, что выстрелило синхронно в нескольких странах/языках)

## 2. Россия и ближнее пространство
(Более подробный срез по RU/KZ/UA и ru.wikipedia — события, общество, экономика, локальные инциденты)

## 3. Китай (Baidu и zh.wikipedia)
(Отдельный срез китайского инфополя, которого нет в Google)

## 4. Мир по регионам
- **Азия и Океания**
- **Европа**
- **Северная и Латинская Америка**
- **Ближний Восток и Африка**

## 5. Поп-культура, медиа и спорт
(Ключевые культурные, развлекательные и спортивные всплески по миру)

## 6. Необычные всплески и сигналы
(2–5 нестандартных или неожиданных поисковых аномалий, на которые стоит обратить внимание)"#;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerateContentRequest {
    system_instruction: Content,
    contents: Vec<Content>,
    generation_config: GenerationConfig,
}

#[derive(Debug, Serialize)]
struct Content {
    parts: Vec<Part>,
}

#[derive(Debug, Serialize)]
struct Part {
    text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationConfig {
    temperature: f32,
}

#[derive(Debug, Deserialize)]
struct GenerateContentResponse {
    candidates: Option<Vec<Candidate>>,
    error: Option<GeminiErrorBody>,
}

#[derive(Debug, Deserialize)]
struct Candidate {
    content: Option<ResponseContent>,
}

#[derive(Debug, Deserialize)]
struct ResponseContent {
    parts: Option<Vec<ResponsePart>>,
}

#[derive(Debug, Deserialize)]
struct ResponsePart {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiErrorBody {
    message: Option<String>,
}

/// Calls Gemini REST API (`generateContent`) to synthesize a Russian world briefing,
/// with automatic retry/backoff on transient errors (429, 500, 502, 503, 504).
pub async fn synthesize_briefing(
    api_key: &str,
    model: &str,
    snapshot: &WorldSnapshot,
) -> Result<String> {
    let payload_text = build_compact_prompt_input(snapshot);
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );

    let req_body = GenerateContentRequest {
        system_instruction: Content {
            parts: vec![Part {
                text: SYSTEM_INSTRUCTION.to_string(),
            }],
        },
        contents: vec![Content {
            parts: vec![Part { text: payload_text }],
        }],
        generation_config: GenerationConfig { temperature: 0.2 },
    };

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(90))
        .connect_timeout(Duration::from_secs(10))
        .build()?;

    const MAX_ATTEMPTS: usize = 3;
    let mut last_err = None;

    for attempt in 1..=MAX_ATTEMPTS {
        let resp = client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&req_body)
            .send()
            .await
            .context("failed to call Gemini API")?;

        let status = resp.status();
        let body_text = resp
            .text()
            .await
            .context("failed to read Gemini API response body")?;

        if status.is_success() {
            let parsed: GenerateContentResponse =
                serde_json::from_str(&body_text).context("failed to decode Gemini API JSON")?;

            if let Some(err) = parsed.error {
                return Err(anyhow::anyhow!(
                    "Gemini API error: {}",
                    err.message.unwrap_or_else(|| "unknown error".into())
                ));
            }

            let text = parsed
                .candidates
                .unwrap_or_default()
                .into_iter()
                .filter_map(|c| c.content)
                .flat_map(|c| c.parts.unwrap_or_default())
                .filter_map(|p| p.text)
                .collect::<Vec<_>>()
                .join("\n");

            if text.trim().is_empty() {
                return Err(anyhow::anyhow!(
                    "Gemini API returned empty text response for model={model}"
                ));
            }

            return Ok(text);
        }

        let err = anyhow::anyhow!(
            "Gemini API returned HTTP {status} (model={model}): {body_text}"
        );
        if is_retryable_status(status.as_u16()) && attempt < MAX_ATTEMPTS {
            let delay_secs = (attempt as u64) * 3;
            eprintln!(
                "Gemini API вернул HTTP {status} (попытка {attempt}/{MAX_ATTEMPTS}), повтор через {delay_secs}с..."
            );
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            last_err = Some(err);
            continue;
        }
        return Err(err);
    }

    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Gemini API request failed")))
}

/// Builds a self-contained prompt packet so an AI agent (e.g., Antigravity, Claude Code, Codex, Ollama)
/// can perform the synthesis directly without calling the Gemini REST API.
pub fn build_agent_prompt(snapshot: &WorldSnapshot, target_briefing_path: &Path) -> String {
    let mut out = String::with_capacity(20 * 1024);
    let _ = writeln!(out, "# Инструкция для ИИ-агента (синтез мировой сводки)\n");
    let _ = writeln!(
        out,
        "Сохрани итоговую сводку в файл: `{}`\n",
        target_briefing_path.display()
    );
    let _ = writeln!(out, "## Протокол анализа\n");
    let _ = writeln!(out, "{SYSTEM_INSTRUCTION}\n");
    let _ = writeln!(out, "---\n");
    let _ = writeln!(out, "## Входные данные (собранный срез)\n");
    out.push_str(&build_compact_prompt_input(snapshot));
    out
}

/// Pipes the self-contained agent prompt into an external CLI command via stdin
/// and captures its stdout as the synthesized briefing.
pub async fn synthesize_via_command(cmd_line: &str, prompt: &str) -> Result<String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(cmd_line)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("failed to spawn agent command: {cmd_line}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .await
            .context("failed to write prompt to agent command stdin")?;
    }

    let output = child
        .wait_with_output()
        .await
        .with_context(|| format!("agent command failed while running: {cmd_line}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow::anyhow!(
            "agent command exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let text = String::from_utf8(output.stdout)
        .context("agent command stdout is not valid UTF-8")?;
    if text.trim().is_empty() {
        return Err(anyhow::anyhow!(
            "agent command returned empty stdout: {cmd_line}"
        ));
    }
    Ok(text)
}

fn is_retryable_status(code: u16) -> bool {
    matches!(code, 429 | 500 | 502 | 503 | 504)
}

/// Serializes `WorldSnapshot` into a compact, region-grouped text block for LLM input.
pub fn build_compact_prompt_input(snapshot: &WorldSnapshot) -> String {
    let mut out = String::with_capacity(16 * 1024);
    let _ = writeln!(
        out,
        "Время сбора (UTC): {}",
        snapshot.collected_at.format("%Y-%m-%d %H:%M")
    );
    if let Some(wiki_date) = &snapshot.wiki_date {
        let _ = writeln!(out, "Дата статистики Википедии: {wiki_date}");
    }
    let _ = writeln!(out);

    for region in MacroRegion::ALL_ORDERED {
        let region_trends: Vec<_> = snapshot
            .trends
            .iter()
            .filter(|t| t.region == region)
            .collect();
        let region_wiki: Vec<_> = snapshot
            .wiki_spikes
            .iter()
            .filter(|w| w.region == region)
            .collect();

        if region_trends.is_empty() && region_wiki.is_empty() {
            continue;
        }

        let _ = writeln!(out, "=== {} ===", region.display_name());
        if !region_trends.is_empty() {
            let _ = writeln!(out, "[Поисковые тренды]");
            for t in region_trends {
                let traffic = t.traffic_label.as_deref().unwrap_or("-");
                let _ = write!(out, "- [{} | {}] {}", t.geo, traffic, t.query);
                if let Some(h) = t.context_headlines.first() {
                    let _ = write!(out, " — контекст: {}", h.title);
                }
                let _ = writeln!(out);
            }
        }

        if !region_wiki.is_empty() {
            let _ = writeln!(out, "[Википедия — всплески]");
            for w in region_wiki {
                let surge = match w.surge_ratio {
                    Some(r) => format!("{r:.1}x"),
                    None => "NEW".to_string(),
                };
                let _ = writeln!(
                    out,
                    "- [{}.wiki | {} просм. | {}] {}",
                    w.lang, w.views, surge, w.title
                );
            }
        }
        let _ = writeln!(out);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use crate::models::{NewsHeadline, TrendItem, WikiSpike};

    #[test]
    fn builds_compact_region_grouped_prompt() {
        let snap = WorldSnapshot {
            collected_at: Utc::now(),
            wiki_date: Some("2026-12-01".into()),
            trends: vec![TrendItem {
                source: "google_trends".into(),
                region: MacroRegion::RussiaAndCis,
                geo: "RU".into(),
                query: "тестовый запрос".into(),
                traffic_label: Some("10000+".into()),
                traffic_score: 10_000,
                published_at: None,
                context_headlines: vec![NewsHeadline {
                    title: "Контекстный заголовок".into(),
                    source: None,
                }],
            }],
            wiki_spikes: vec![WikiSpike {
                lang: "ru".into(),
                region: MacroRegion::RussiaAndCis,
                title: "Событие дня".into(),
                views: 120_000,
                prev_views: Some(20_000),
                surge_ratio: Some(6.0),
                rank: 3,
            }],
            statuses: vec![],
        };

        let text = build_compact_prompt_input(&snap);
        assert!(text.contains("=== Россия и ближнее пространство ==="));
        assert!(text.contains("тестовый запрос"));
        assert!(text.contains("6.0x"));

        let agent_prompt = build_agent_prompt(&snap, Path::new("reports/2026-12-02_briefing.md"));
        assert!(agent_prompt.contains("reports/2026-12-02_briefing.md"));
        assert!(agent_prompt.contains("## Протокол анализа"));
        assert!(agent_prompt.contains("тестовый запрос"));

        assert!(is_retryable_status(503));
        assert!(is_retryable_status(429));
        assert!(!is_retryable_status(400));
        assert!(!is_retryable_status(403));
    }
}
