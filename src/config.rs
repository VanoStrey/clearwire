use crate::models::MacroRegion;

#[derive(Debug, Clone, Copy)]
pub struct GoogleGeoConfig {
    pub geo: &'static str,
    pub region: MacroRegion,
    /// Max items kept from this feed for synthesis (higher for Russia focus).
    pub max_items: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct WikiLangConfig {
    pub lang: &'static str,
    pub region: MacroRegion,
    /// Max spikes kept from this language edition.
    pub max_items: usize,
}

/// Balanced global Google Trends grid with slightly deeper coverage for Russia.
pub const GOOGLE_GEOS: &[GoogleGeoConfig] = &[
    // Russia & CIS focus
    GoogleGeoConfig { geo: "RU", region: MacroRegion::RussiaAndCis, max_items: 20 },
    GoogleGeoConfig { geo: "KZ", region: MacroRegion::RussiaAndCis, max_items: 8 },
    GoogleGeoConfig { geo: "UA", region: MacroRegion::RussiaAndCis, max_items: 8 },
    // North America
    GoogleGeoConfig { geo: "US", region: MacroRegion::NorthAmerica, max_items: 12 },
    GoogleGeoConfig { geo: "CA", region: MacroRegion::NorthAmerica, max_items: 7 },
    GoogleGeoConfig { geo: "MX", region: MacroRegion::NorthAmerica, max_items: 7 },
    // Latin America
    GoogleGeoConfig { geo: "BR", region: MacroRegion::LatinAmerica, max_items: 9 },
    GoogleGeoConfig { geo: "AR", region: MacroRegion::LatinAmerica, max_items: 7 },
    GoogleGeoConfig { geo: "CO", region: MacroRegion::LatinAmerica, max_items: 6 },
    // Europe
    GoogleGeoConfig { geo: "GB", region: MacroRegion::Europe, max_items: 9 },
    GoogleGeoConfig { geo: "DE", region: MacroRegion::Europe, max_items: 9 },
    GoogleGeoConfig { geo: "FR", region: MacroRegion::Europe, max_items: 9 },
    GoogleGeoConfig { geo: "ES", region: MacroRegion::Europe, max_items: 7 },
    GoogleGeoConfig { geo: "IT", region: MacroRegion::Europe, max_items: 7 },
    GoogleGeoConfig { geo: "PL", region: MacroRegion::Europe, max_items: 7 },
    // Middle East & Africa
    GoogleGeoConfig { geo: "TR", region: MacroRegion::MiddleEastAndAfrica, max_items: 8 },
    GoogleGeoConfig { geo: "IL", region: MacroRegion::MiddleEastAndAfrica, max_items: 7 },
    GoogleGeoConfig { geo: "SA", region: MacroRegion::MiddleEastAndAfrica, max_items: 7 },
    GoogleGeoConfig { geo: "EG", region: MacroRegion::MiddleEastAndAfrica, max_items: 7 },
    GoogleGeoConfig { geo: "ZA", region: MacroRegion::MiddleEastAndAfrica, max_items: 6 },
    GoogleGeoConfig { geo: "NG", region: MacroRegion::MiddleEastAndAfrica, max_items: 6 },
    // Asia & Oceania
    GoogleGeoConfig { geo: "IN", region: MacroRegion::AsiaAndOceania, max_items: 10 },
    GoogleGeoConfig { geo: "JP", region: MacroRegion::AsiaAndOceania, max_items: 9 },
    GoogleGeoConfig { geo: "KR", region: MacroRegion::AsiaAndOceania, max_items: 8 },
    GoogleGeoConfig { geo: "ID", region: MacroRegion::AsiaAndOceania, max_items: 7 },
    GoogleGeoConfig { geo: "VN", region: MacroRegion::AsiaAndOceania, max_items: 6 },
    GoogleGeoConfig { geo: "AU", region: MacroRegion::AsiaAndOceania, max_items: 7 },
];

/// Balanced global Wikipedia language editions with priority depth for Russian.
pub const WIKI_LANGS: &[WikiLangConfig] = &[
    WikiLangConfig { lang: "ru", region: MacroRegion::RussiaAndCis, max_items: 18 },
    WikiLangConfig { lang: "uk", region: MacroRegion::RussiaAndCis, max_items: 7 },
    WikiLangConfig { lang: "en", region: MacroRegion::NorthAmerica, max_items: 14 },
    WikiLangConfig { lang: "es", region: MacroRegion::LatinAmerica, max_items: 10 },
    WikiLangConfig { lang: "pt", region: MacroRegion::LatinAmerica, max_items: 8 },
    WikiLangConfig { lang: "de", region: MacroRegion::Europe, max_items: 8 },
    WikiLangConfig { lang: "fr", region: MacroRegion::Europe, max_items: 8 },
    WikiLangConfig { lang: "it", region: MacroRegion::Europe, max_items: 6 },
    WikiLangConfig { lang: "pl", region: MacroRegion::Europe, max_items: 6 },
    WikiLangConfig { lang: "ar", region: MacroRegion::MiddleEastAndAfrica, max_items: 8 },
    WikiLangConfig { lang: "tr", region: MacroRegion::MiddleEastAndAfrica, max_items: 7 },
    WikiLangConfig { lang: "fa", region: MacroRegion::MiddleEastAndAfrica, max_items: 7 },
    WikiLangConfig { lang: "zh", region: MacroRegion::China, max_items: 10 },
    WikiLangConfig { lang: "ja", region: MacroRegion::AsiaAndOceania, max_items: 9 },
    WikiLangConfig { lang: "ko", region: MacroRegion::AsiaAndOceania, max_items: 7 },
    WikiLangConfig { lang: "hi", region: MacroRegion::AsiaAndOceania, max_items: 7 },
    WikiLangConfig { lang: "id", region: MacroRegion::AsiaAndOceania, max_items: 6 },
];

pub const BAIDU_MAX_ITEMS: usize = 20;
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";
pub const USER_AGENT: &str = "clearwire/0.1 (personal global search & wiki trend monitor)";
