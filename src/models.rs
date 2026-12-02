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

/// A Wikipedia article exhibiting notable viewership or a day-over-day surge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiSpike {
    pub lang: String,
    pub region: MacroRegion,
    pub title: String,
    pub views: u64,
    pub prev_views: Option<u64>,
    /// `views / prev_views` when previous day data is present; `None` if newly entered top list.
    pub surge_ratio: Option<f64>,
    pub rank: u32,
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
    pub statuses: Vec<SourceStatus>,
}
