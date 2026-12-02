---
name: clearwire-briefing
description: >-
  Executes the full clearwire global OSINT monitoring & causal briefing workflow:
  pre-flight depth selection (Quick vs Deep), running the Rust sensor/diff CLI,
  verifying anomalies and contested stories via web search, synthesizing causal chains
  without propaganda, saving the briefing, and updating local storyline memory.
  Use whenever the user asks for a world briefing, news update, or global monitoring run
  (e.g., "сделай сводку", "что в мире", "обнови clearwire", "брифинг").
---

# clearwire — Agent-Native OSINT Briefing Runbook

Follow these 4 stages strictly whenever the user requests a world monitoring briefing.

---

## Stage 1: Mandatory Pre-Flight Depth Check

Unless the user explicitly specified the depth in their prompt (e.g. «быстрая сводка» or «глубокий разбор»), **ALWAYS ask before running searches**:

- **Быстрый брифинг (Quick):** ~5–8 targeted web searches covering top cross-border clusters, priority Russia/China chains, Polymarket shifts, and the largest unexplained anomalies (~1–2 min).
- **Глубокий разбор (Deep):** ~15–20 web searches using **3–4 parallel `research` subagents** split by macro-region (`Россия и СНГ`, `Китай и Азия`, `Европа и Америки`, `Ближний Восток, Африка и Аномалии`), with full cross-verification across all 7 macro-regions and deep causal chains.

Wait for the user's choice before proceeding to Stage 3 (you may run Stage 2's fast 4-second sensor collection either after their answer or right away once they confirm).

---

## Stage 2: Sense, Diff & Triage

Run the fast keyless Rust collector (prefer the prebuilt release binary for instant startup, falling back to `cargo run`):

```bash
if [ -x ./target/release/clearwire ]; then
  ./target/release/clearwire --no-stdout
else
  cargo run -- --no-stdout
fi
```

This collects all 45 feeds (~4 seconds), diffs against the previous `reports/*_raw.json`, and generates `reports/latest_mission.md`.

Read `reports/latest_mission.md` in full (check `ByteOffset` if truncated) and note:
- Target briefing file path (`reports/<stamp>_briefing.md`)
- Active storylines from `state/storylines.md`
- Automated triage priorities: **Cross-border intersections**, **Persistent/Escalating signals**, and **Unexplained anomalies**.

---

## Stage 3: Active OSINT Investigation (Web Search & Cross-Verification)

Use native web search (`search_web` / `fetch_markdown`):

- **In Quick mode:** run 5–8 targeted `search_web` calls directly from the main agent covering top cross-border clusters (merged by Wikidata Q-ID), sharp Polymarket probability shifts, Russia/China priorities, and major unexplained anomalies.
- **In Deep mode (Parallel Subagent Fan-Out):** spawn **3–4 `research` subagents in parallel** (`Model: flash`), giving each subagent its relevant slice of `reports/latest_mission.md`:
  1. **Russia & CIS Investigator** (`RU`, `KZ`, `UA`, `ru.wiki`, `uk.wiki` + related Polymarket/macro links)
  2. **China & Asia-Oceania Investigator** (`CN/Baidu`, `zh.wiki`, `IN`, `JP`, `KR`, `ID`, `VN`, `AU` + related macro/seismic events)
  3. **Europe & Americas Investigator** (`GB`, `DE`, `FR`, `ES`, `IT`, `PL`, `US`, `CA`, `MX`, `BR`, `AR`, `CO` + Polymarket macro/political shifts)
  4. **Middle East, Africa & Anomalies Investigator** (`TR`, `IL`, `SA`, `EG`, `ZA`, `NG` + top unexplained Wikipedia/search anomalies)
  Each subagent returns concise verified facts, triggers, consequences, and 2-sided divergence notes for contested stories; the main agent then synthesizes the unified causal briefing.

1. **Resolve Unexplained Anomalies:** Verify *why* top Wikipedia spikes and headline-less search surges happened. Never write «причина неизвестна» if a quick web search resolves it.
2. **Cross-Verify Contested Events (Anti-Propaganda):** For military, geopolitical, or politically sensitive stories, check at least 2 independent/opposing perspectives (e.g. local + international sources). Report confirmed facts and neutrally note factual divergences where sides disagree.
3. **Trace Causal Chains (No Conspiracy Stretching):**
   Classify every connection strictly into one of 3 levels:
   - **Прямая подтверждённая цепочка:** `Первопричина / триггер → Событие → Непосредственные последствия → Вторичные эффекты / развилка`.
   - **Общий системный фон:** Independent events driven by a shared macro-trend (e.g., component shortages, AI regulation, inflation, climate) — explicitly label as macro-background, NOT direct causation.
   - **Изолированное событие:** No connection — state plainly without forcing links.

---

## Stage 4: Synthesize, Persist & Update Memory

1. **Write the Briefing** to the exact `reports/<stamp>_briefing.md` path from `reports/latest_mission.md`, using the exact Markdown structure defined in `ANALYST_PROTOCOL`:
   - `## 1. Главные причинно-следственные цепочки мира`
   - `## 2. Россия и ближнее пространство` *(slightly deeper coverage)*
   - `## 3. Китай (Baidu и zh.wiki)`
   - `## 4. Мир по регионам (ключевые цепочки)` *(Азия и Океания, Европа, Северная и Латинская Америка, Ближний Восток и Африка)*
   - `## 5. Поп-культура, медиа и спорт` *(always preserved, cleanly separated)*
   - `## 6. Раскрытые аномалии и «слепые зоны»`
2. **Update Local Storyline Memory (`state/storylines.md`)**:
   - Create `state/storylines.md` if it does not exist.
   - Keep entries compact (3–5 lines per active multi-day storyline): title, region tags, dated timeline of causal links, current open fork / what to watch next.
   - Archive or prune resolved one-day flashes so `state/storylines.md` stays crisp (<150 lines).
3. **Deliver to User**:
   - Output a concise executive highlight (top 3–5 causal takeaways) and clickable links to the saved `reports/<stamp>_briefing.md` and `state/storylines.md`.
