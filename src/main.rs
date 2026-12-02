mod config;
mod diff;
mod mission;
mod models;
mod report;
mod sources;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;

use crate::sources::CollectOptions;

#[derive(Debug, Parser)]
#[command(
    name = "clearwire",
    version,
    about = "Агент-нативный сборщик глобальных поисковых трендов (Google Trends, Baidu), всплесков Википедии, diff-анализа и OSINT-досье"
)]
struct Cli {
    /// Сохранить только сырой срез (JSON + Markdown) без генерации агентского досье
    #[arg(long)]
    raw_only: bool,

    /// Папка для сохранения срезов, досье и сводок
    #[arg(long, default_value = "reports")]
    out_dir: PathBuf,

    /// Папка локальной памяти сюжетов (storylines.md)
    #[arg(long, default_value = "state")]
    state_dir: PathBuf,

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

    /// Отключить Polymarket (рынки предсказаний)
    #[arg(long)]
    no_polymarket: bool,

    /// Отключить макро-индикаторы (Brent, золото, валюты, BTC) и сейсмику USGS
    #[arg(long)]
    no_macro: bool,

    /// Не выводить текст досье/отчёта в stdout (только сохранить в файлы)
    #[arg(long)]
    no_stdout: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    let opts = CollectOptions {
        enable_google: !cli.no_google,
        enable_baidu: !cli.no_baidu,
        enable_wiki: !cli.no_wiki,
        enable_polymarket: !cli.no_polymarket,
        enable_macro: !cli.no_macro,
        concurrency: cli.concurrency,
    };

    eprintln!("Сбор мировых поисковых трендов, Википедии, Polymarket и макро-пульса...");
    let snapshot = sources::collect_world_snapshot(opts).await?;

    let ok_count = snapshot.statuses.iter().filter(|s| s.ok).count();
    let total_count = snapshot.statuses.len();
    eprintln!(
        "Готово: {ok_count}/{total_count} источников, {} трендов, {} всплесков Википедии, {} рынков Polymarket, {} макро-котировок, {} землетрясений M5.5+.",
        snapshot.trends.len(),
        snapshot.wiki_spikes.len(),
        snapshot.market_signals.len(),
        snapshot.macro_quotes.len(),
        snapshot.earthquakes.len()
    );

    if cli.raw_only {
        let raw_md = report::render_raw_markdown(&snapshot);
        let saved = report::save_raw_only(&cli.out_dir, &snapshot, &raw_md)?;
        eprintln!("Сохранено JSON: {}", saved.raw_json.display());
        eprintln!("Сохранено MD:   {}", saved.raw_markdown.display());
        if !cli.no_stdout {
            println!("\n{raw_md}");
        }
        return Ok(());
    }

    let previous = diff::load_baseline_snapshot(&cli.out_dir, snapshot.collected_at);
    let analysis = diff::analyze_snapshot(&snapshot, previous.as_ref());

    let target_briefing = report::briefing_path_for(&cli.out_dir, &snapshot);
    let storylines_path = cli.state_dir.join("storylines.md");

    let mission_text =
        mission::build_mission_packet(&snapshot, &analysis, &target_briefing, &storylines_path);
    let saved = report::save_mission_files(&cli.out_dir, &snapshot, &mission_text)?;

    eprintln!(
        "Триаж: кросс-региональных={}, удерживаются={}, аномалий для веб-поиска={}.",
        analysis.cross_border.len(),
        analysis.persistent_trends.len(),
        analysis.unexplained_anomalies.len()
    );
    eprintln!("Сохранено JSON:      {}", saved.raw_json.display());
    eprintln!("Досье агента:        {}", saved.mission_file.display());
    eprintln!("Последнее досье:     {}", saved.latest_mission.display());
    eprintln!("Целевой файл сводки: {}", saved.target_briefing.display());
    eprintln!("Память сюжетов:      {}", storylines_path.display());

    if !cli.no_stdout {
        println!("\n{mission_text}");
    }

    Ok(())
}
