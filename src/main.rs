mod config;
mod gemini;
mod models;
mod report;
mod sources;

use std::env;
use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;

use crate::config::DEFAULT_GEMINI_MODEL;
use crate::sources::CollectOptions;

#[derive(Debug, Parser)]
#[command(
    name = "clearwire",
    version,
    about = "Личный мониторинг мировых поисковых трендов (Google Trends, Baidu) и Википедии со сводкой через Gemini API или ИИ-агента"
)]
struct Cli {
    /// Собрать только сырой срез (JSON + Markdown) без вызова Gemini API
    #[arg(long)]
    raw_only: bool,

    /// Режим ИИ-агента: собрать данные и сохранить готовый промпт-пакет (reports/latest_prompt.md)
    /// для обработки агентом (например, Antigravity) без вызова Gemini API
    #[arg(long)]
    agent_mode: bool,

    /// Передать промпт-пакет внешней CLI-команде агента через stdin (например: "ollama run qwen3" или "claude -p")
    #[arg(long)]
    agent_cmd: Option<String>,

    /// Модель Gemini API (по умолчанию GEMINI_MODEL из .env или gemini-3.8-flash)
    #[arg(long)]
    model: Option<String>,

    /// Папка для сохранения отчётов
    #[arg(long, default_value = "reports")]
    out_dir: PathBuf,

    /// Максимум одновременных HTTP-запросов
    #[arg(long, default_value_t = 8)]
    concurrency: usize,

    /// Отключить Google Trends RSS
    #[arg(long)]
    no_google: bool,

    /// Отключить Baidu Hot Search (Китай)
    #[arg(long)]
    no_baidu: bool,

    /// Отключить Wikimedia Pageviews API
    #[arg(long)]
    no_wiki: bool,

    /// Не выводить текст сводки в stdout (только сохранить в файлы)
    #[arg(long)]
    no_stdout: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    let cli = Cli::parse();

    let opts = CollectOptions {
        enable_google: !cli.no_google,
        enable_baidu: !cli.no_baidu,
        enable_wiki: !cli.no_wiki,
        concurrency: cli.concurrency,
    };

    eprintln!("Сбор мировых поисковых трендов и всплесков Википедии...");
    let snapshot = sources::collect_world_snapshot(opts).await?;

    let ok_count = snapshot.statuses.iter().filter(|s| s.ok).count();
    let total_count = snapshot.statuses.len();
    eprintln!(
        "Готово: {ok_count}/{total_count} источников, {} поисковых трендов, {} всплесков Википедии.",
        snapshot.trends.len(),
        snapshot.wiki_spikes.len()
    );

    let target_briefing = report::briefing_path_for(&cli.out_dir, &snapshot);

    if cli.agent_mode {
        let prompt_text = gemini::build_agent_prompt(&snapshot, &target_briefing);
        let saved = report::save_agent_prompt(&cli.out_dir, &snapshot, &prompt_text)?;
        eprintln!("Режим ИИ-агента: данные готовы для синтеза.");
        eprintln!("Сохранено JSON:      {}", saved.raw_json.display());
        eprintln!("Промпт-пакет:        {}", saved.prompt_file.display());
        eprintln!("Последний промпт:    {}", saved.latest_prompt.display());
        eprintln!("Целевой файл сводки: {}", saved.target_briefing.display());
        if !cli.no_stdout {
            println!("\n{prompt_text}");
        }
        return Ok(());
    }

    if let Some(cmd_line) = cli.agent_cmd.as_deref() {
        let prompt_text = gemini::build_agent_prompt(&snapshot, &target_briefing);
        eprintln!("Генерация сводки через команду агента: `{cmd_line}`...");
        let summary = gemini::synthesize_via_command(cmd_line, &prompt_text).await?;
        let header = format!(
            "# Мировая сводка по поисковым трендам и Википедии\n\n\
            > Собрано: **{} UTC** | Источников: **{ok_count}/{total_count}** | Агент: `{cmd_line}`\n\n",
            snapshot.collected_at.format("%Y-%m-%d %H:%M")
        );
        let markdown_body = format!("{header}{summary}\n");
        let saved = report::save_reports(&cli.out_dir, &snapshot, &markdown_body, true)?;
        eprintln!("Сохранено JSON: {}", saved.raw_json.display());
        eprintln!("Сохранено MD:   {}", saved.markdown.display());
        if !cli.no_stdout {
            println!("\n{markdown_body}");
        }
        return Ok(());
    }

    let api_key = env::var("GEMINI_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let model = cli
        .model
        .or_else(|| {
            env::var("GEMINI_MODEL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());

    let (markdown_body, is_synthesized) = if cli.raw_only {
        (report::render_raw_markdown(&snapshot), false)
    } else if let Some(key) = api_key {
        eprintln!("Генерация сводки через Gemini API ({model})...");
        match gemini::synthesize_briefing(&key, &model, &snapshot).await {
            Ok(summary) => {
                let header = format!(
                    "# Мировая сводка по поисковым трендам и Википедии\n\n\
                    > Собрано: **{} UTC** | Источников: **{ok_count}/{total_count}** | Модель: `{model}`\n\n",
                    snapshot.collected_at.format("%Y-%m-%d %H:%M")
                );
                (format!("{header}{summary}\n"), true)
            }
            Err(err) => {
                // Never lose collected data on API 503/errors: save prompt packet for agent fallback.
                let prompt_text = gemini::build_agent_prompt(&snapshot, &target_briefing);
                if let Ok(saved_agent) =
                    report::save_agent_prompt(&cli.out_dir, &snapshot, &prompt_text)
                {
                    eprintln!(
                        "Gemini API недоступен ({err}).\n\
                        Собранный срез НЕ потерян — промпт-пакет сохранён в {} (можно передать ИИ-агенту).",
                        saved_agent.latest_prompt.display()
                    );
                }
                return Err(err);
            }
        }
    } else {
        eprintln!(
            "GEMINI_API_KEY не задан — сохранён сырой срез. Добавьте GEMINI_API_KEY в .env или используйте --agent-mode."
        );
        (report::render_raw_markdown(&snapshot), false)
    };

    let saved = report::save_reports(&cli.out_dir, &snapshot, &markdown_body, is_synthesized)?;
    eprintln!("Сохранено JSON: {}", saved.raw_json.display());
    eprintln!("Сохранено MD:   {}", saved.markdown.display());

    if !cli.no_stdout {
        println!("\n{markdown_body}");
    }

    Ok(())
}
