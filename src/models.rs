use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Macro-regions for balanced global coverage, with an explicit focus block for Russia & CIS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MacroRegion {
    RussiaAndCis,
    NorthAmerica,
    LatinAmerica,
    Europe,
    MiddleEastAndAfrica,
    AsiaAndOceania,
    China,
}

impl MacroRegion {
    pub fn display_name(self) -> &'static str {
        match self {
            MacroRegion::RussiaAndCis => "Россия и ближнее пространство",
            MacroRegion::NorthAmerica => "Северная Америка",
            MacroRegion::LatinAmerica => "Латинская Америка",
            MacroRegion::Europe => "Европа",
            MacroRegion::MiddleEastAndAfrica => "Ближний Восток и Африка",
            MacroRegion::AsiaAndOceania => "Азия и Океания",
            MacroRegion::China => "Китай (Baidu)",
        }
    }

    pub const ALL_ORDERED: [MacroRegion; 7] = [
        MacroRegion::RussiaAndCis,
        MacroRegion::China,
        MacroRegion::AsiaAndOceania,
        MacroRegion::Europe,
        MacroRegion::NorthAmerica,
        MacroRegion::LatinAmerica,
        MacroRegion::MiddleEastAndAfrica,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsHeadline {
    pub title: String,
    pub source: Option<String>,
}

/// A single trending search query from Google Trends or Baidu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendItem {
    pub source: String,
    pub region: MacroRegion,
    pub geo: String,
    pub query: String,
    pub traffic_label: Option<String>,
    pub traffic_score: u64,
    pub published_at: Option<String>,
    pub context_headlines: Vec<NewsHeadline>,
}

/// A Wikipedia article exhibiting notable viewership or a day-over-day/week-over-week surge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiSpike {
    pub lang: String,
    pub region: MacroRegion,
    pub title: String,
    pub views: u64,
    pub prev_views: Option<u64>,
    /// `views / baseline` where baseline = max(prev_day, prev_week); `None` if newly entered top list.
    pub surge_ratio: Option<f64>,
    pub rank: u32,
    /// Universal Wikidata Q-ID (e.g. `Q47213`) for cross-script entity clustering.
    #[serde(default)]
    pub wikidata_id: Option<String>,
}

/// Prediction market signal from Polymarket ("skin in the game" probability shifts).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSignal {
    pub question: String,
    /// Current probability of "Yes" in percentage (0.0..=100.0).
    pub yes_probability: f64,
    /// 24-hour probability change in percentage points (e.g., +12.5 or -8.0).
    pub day_change_pp: f64,
    pub volume_24h: f64,
}

/// Compact macro-economic indicator quote (commodities, FX, indices, crypto).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroQuote {
    pub label: String,
    pub symbol: String,
    pub price: f64,
    pub change_pct: Option<f64>,
    pub unit: String,
}

/// Significant seismic event from USGS (M5.5+ in past 24h).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuakeEvent {
    pub magnitude: f64,
    pub place: String,
    pub time_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceStatus {
    pub source_id: String,
    pub ok: bool,
    pub items_count: usize,
    pub error: Option<String>,
}

/// Complete snapshot of one monitoring run, persisted as JSON for history and future UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub collected_at: DateTime<Utc>,
    pub wiki_date: Option<String>,
    pub trends: Vec<TrendItem>,
    pub wiki_spikes: Vec<WikiSpike>,
    #[serde(default)]
    pub market_signals: Vec<MarketSignal>,
    #[serde(default)]
    pub macro_quotes: Vec<MacroQuote>,
    #[serde(default)]
    pub earthquakes: Vec<QuakeEvent>,
    pub statuses: Vec<SourceStatus>,
}
