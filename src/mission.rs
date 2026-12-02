use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::diff::SnapshotAnalysis;
use crate::models::{MacroRegion, WorldSnapshot};

pub const ANALYST_PROTOCOL: &str = r#"Ты — автономный OSINT-аналитик системы `clearwire` в агентной среде (с доступом к веб-поиску, чтению страниц и файловой памяти).
Твоя задача: превратить сырые глобальные сигналы внимания (Google Trends 27 стран, Baidu Китай, Википедия 17 языков) в честную, сухую, причинно-следственную сводку событий мира **без пыли в глаза и пропаганды**.

### 1. Режимы глубины (ОБЯЗАТЕЛЬНО уточнить у пользователя перед запуском, если он не указал режим)
- **Быстрый брифинг (Quick):** 5–8 точечных веб-поисков по главным глобальным узлам, необъяснённым всплескам и приоритетным событиям РФ/Китая.
- **Глубокий разбор (Deep):** 15–20 веб-поисков с **параллельным запуском 3–4 субагентов-исследователей** по макрорегионам (`РФ/СНГ`, `Китай и Азия`, `Европа и Америки`, `Ближний Восток, Африка и Аномалии`), кросс-проверкой всех регионов и детальным разбором длинных цепочек.

### 2. Строгие правила анализа и анти-пропаганды
1. **Расследуй, а не гадай:** используй веб-поиск, чтобы раскрыть реальную причину необъяснённых всплесков Википедии и поисковых аномалий (не оставляй «причина неизвестна», если её можно проверить за один поиск).
2. **Кросс-проверка спорных тем:** политические, военные и конфликтные события проверяй минимум с 2 независимых/разнополярных ракурсов; если факты расходятся — сухо фиксируй позиции сторон, не выбирая «правильную».
3. **Дисциплина причинно-следственных связей (без конспирологии):**
   - **Прямая цепочка** (подтверждена фактами): `Первопричина / триггер → Событие → Непосредственные последствия → Вторичные эффекты / развилка`.
   - **Системный фон:** независимые события, питаемые одним макротрендом (инфляция, дефицит компонентов, регулирование ИИ, климат) — явно помечай как «общий фон», а не прямую причину.
   - **Изолированное событие:** если связи нет — так и пиши, не притягивай за уши.
4. **Баланс и акценты:**
   - Нейтральный, протокольный стиль на русском языке.
   - Чуть более глубокий разбор **России и ближнего пространства**.
   - **Поп-культуру, медиа и спорт НЕ удаляй** — выноси в отдельный аккуратный раздел.
5. **Память сюжетов:** после подготовки сводки обнови локальный файл памяти сюжетов (`state/storylines.md`), добавив новые звенья в существующие цепочки и открыв новые активные сюжеты (компактно, до 3–5 строк на сюжет).

### 3. Структура итоговой сводки (Markdown)
## 1. Главные причинно-следственные цепочки мира
(Крупнейшие события и кросс-региональные узлы в формате: **Триггер → Событие → Последствия / Вторичный эффект → Расхождения источников (если есть)**)

## 2. Россия и ближнее пространство
(Более подробный причинно-следственный разбор по РФ, Казахстану, Украине и `ru.wiki`: инциденты, экономика, политика, инфраструктура)

## 3. Китай (Baidu и `zh.wiki`)
(Цепочки внутри китайского инфополя и их выход на мировой рынок/технологии)

## 4. Мир по регионам (ключевые цепочки)
- **Азия и Океания**
- **Европа**
- **Северная и Латинская Америка**
- **Ближний Восток и Африка**

## 5. Поп-культура, медиа и спорт
(Главные культурные, развлекательные и спортивные события с кратким контекстом)

## 6. Раскрытые аномалии и «слепые зоны»
(Что стояло за неожиданными всплесками Википедии и поиска после проверки в вебе + какие системные макротренды проявились)"#;

/// Builds the complete OSINT Mission Packet (`latest_mission.md`) for an AI agent.
pub fn build_mission_packet(
    snapshot: &WorldSnapshot,
    analysis: &SnapshotAnalysis,
    target_briefing_path: &Path,
    storylines_path: &Path,
) -> String {
    let mut out = String::with_capacity(28 * 1024);

    let _ = writeln!(out, "# clearwire — Досье на расследование (Agent Mission Packet)\n");
    let _ = writeln!(
        out,
        "- **Время сбора (UTC):** `{}`",
        snapshot.collected_at.format("%Y-%m-%d %H:%M")
    );
    let _ = writeln!(
        out,
        "- **Дата статистики Википедии:** `{}`",
        snapshot.wiki_date.as_deref().unwrap_or("—")
    );
    let _ = writeln!(
        out,
        "- **Целевой файл сводки:** `{}`",
        target_briefing_path.display()
    );
    let _ = writeln!(
        out,
        "- **Локальная память сюжетов:** `{}`\n",
        storylines_path.display()
    );

    let _ = writeln!(out, "## Протокол агента\n");
    let _ = writeln!(out, "{ANALYST_PROTOCOL}\n");
    let _ = writeln!(out, "---\n");

    // Active storyline memory from previous runs (if present locally).
    let _ = writeln!(out, "## Активная память сюжетов (`{}`)\n", storylines_path.display());
    match fs::read_to_string(storylines_path) {
        Ok(content) if !content.trim().is_empty() => {
            out.push_str(content.trim());
            let _ = writeln!(out, "\n");
        }
        _ => {
            let _ = writeln!(
                out,
                "*(Файл памяти сюжетов пока пуст — создай его после этого прогона, зафиксировав ключевые длящиеся цепочки.)*\n"
            );
        }
    }

    // Macro-economic & physical reality pulse (keyless objective anchors).
    if !snapshot.macro_quotes.is_empty() || !snapshot.earthquakes.is_empty() {
        let _ = writeln!(out, "---\n");
        let _ = writeln!(out, "## Макро-пульс и физическая реальность\n");
        if !snapshot.macro_quotes.is_empty() {
            let strip = snapshot
                .macro_quotes
                .iter()
                .map(|q| match q.change_pct {
                    Some(pct) => format!("**{}**: {:.2} {} ({:+.1}%)", q.label, q.price, q.unit, pct),
                    None => format!("**{}**: {:.2} {}", q.label, q.price, q.unit),
                })
                .collect::<Vec<_>>()
                .join(" | ");
            let _ = writeln!(out, "- {strip}");
        }
        if !snapshot.earthquakes.is_empty() {
            let _ = writeln!(out, "- **Сейсмика (USGS M5.5+ за 24ч):**");
            for eq in &snapshot.earthquakes {
                let _ = writeln!(
                    out,
                    "  - M{:.1} — {} ({})",
                    eq.magnitude, eq.place, eq.time_utc
                );
            }
        }
        let _ = writeln!(out);
    }

    // Polymarket prediction markets ("skin in the game" 24h probability shifts).
    if !snapshot.market_signals.is_empty() {
        let _ = writeln!(out, "## Рынки предсказаний (Polymarket — главные сдвиги за 24ч)\n");
        for m in &snapshot.market_signals {
            let _ = writeln!(
                out,
                "- **{}** — Да: **{:.1}%** ({:+.1} п.п. за 24ч, объём 24ч: ${:.0}k)",
                m.question,
                m.yes_probability,
                m.day_change_pp,
                m.volume_24h / 1_000.0
            );
        }
        let _ = writeln!(out);
    }

    // Automated deterministic triage section.
    let _ = writeln!(out, "---\n");
    let _ = writeln!(out, "## Автоматический триаж (приоритеты для веб-расследования)\n");

    if let Some(prev_at) = analysis.previous_collected_at {
        let _ = writeln!(
            out,
            "- **Сравнение с базовым срезом:** `{}` UTC | Новых поисковых трендов: **{}** | Удерживаются из базового среза: **{}**\n",
            prev_at.format("%Y-%m-%d %H:%M"),
            analysis.new_trends_count,
            analysis.persistent_trends.len()
        );
    } else {
        let _ = writeln!(
            out,
            "- **Сравнение с базовым срезом:** это первый срез в директории (база для будущего diff создана).\n"
        );
    }

    if !analysis.cross_border.is_empty() {
        let _ = writeln!(out, "### Кросс-региональные пересечения (синхронный интерес в 2+ странах/языках, включая склейку по Wikidata Q-ID)");
        for sig in &analysis.cross_border {
            let qid_tag = sig
                .wikidata_id
                .as_deref()
                .map(|q| format!(" [{q}]"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- **{}**{} — источники ({}): `{}`",
                sig.label,
                qid_tag,
                sig.sources.len(),
                sig.sources.join(", ")
            );
        }
        let _ = writeln!(out);
    }

    if !analysis.persistent_trends.is_empty() {
        let _ = writeln!(out, "### Удерживающиеся и растущие темы (длящиеся сюжеты vs прошлый срез)");
        for p in &analysis.persistent_trends {
            let arrow = if p.current_score > p.prev_score {
                "↑ РАСТЁТ"
            } else if p.current_score < p.prev_score {
                "↓ спадает"
            } else {
                "= держится"
            };
            let _ = writeln!(
                out,
                "- `[{}]` **{}** ({} → {}, {})",
                p.geo, p.query, p.prev_score, p.current_score, arrow
            );
        }
        let _ = writeln!(out);
    }

    if !analysis.unexplained_anomalies.is_empty() {
        let _ = writeln!(out, "### Необъяснённые всплески (главные цели для веб-поиска)");
        for a in &analysis.unexplained_anomalies {
            let _ = writeln!(
                out,
                "- `[{} | {}]` **{}** — {} ({})",
                a.origin,
                a.kind,
                a.label,
                a.metric,
                a.region.display_name()
            );
        }
        let _ = writeln!(out);
    }

    // Full region-grouped raw signals.
    let _ = writeln!(out, "---\n");
    let _ = writeln!(out, "## Полный срез сигналов по регионам\n");
    out.push_str(&format_region_signals(snapshot));

    out
}

/// Formats all collected trends and Wikipedia spikes grouped by macro-region.
pub fn format_region_signals(snapshot: &WorldSnapshot) -> String {
    let mut out = String::with_capacity(16 * 1024);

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
    use crate::diff::analyze_snapshot;
    use crate::models::{NewsHeadline, TrendItem, WikiSpike};

    #[test]
    fn builds_mission_packet_with_triage_and_regions() {
        let snap = WorldSnapshot {
            collected_at: Utc::now(),
            wiki_date: Some("2026-12-01".into()),
            trends: vec![TrendItem {
                source: "google_trends".into(),
                region: MacroRegion::RussiaAndCis,
                geo: "RU".into(),
                query: "тестовый сигнал".into(),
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
                title: "Неожиданное событие".into(),
                views: 120_000,
                prev_views: Some(10_000),
                surge_ratio: Some(12.0),
                rank: 2,
                wikidata_id: Some("Q999999".into()),
            }],
            market_signals: vec![],
            macro_quotes: vec![],
            earthquakes: vec![],
            statuses: vec![],
        };

        let analysis = analyze_snapshot(&snap, None);
        let packet = build_mission_packet(
            &snap,
            &analysis,
            Path::new("reports/2026-12-02_briefing.md"),
            Path::new("state/storylines.md"),
        );

        assert!(packet.contains("reports/2026-12-02_briefing.md"));
        assert!(packet.contains("state/storylines.md"));
        assert!(packet.contains("Необъяснённые всплески"));
        assert!(packet.contains("Неожиданное событие"));
        assert!(packet.contains("=== Россия и ближнее пространство ==="));
    }
}
