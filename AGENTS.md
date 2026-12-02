# AGENTS.md — System Topology & Agent-Native OSINT Protocol

> **Audience**: AI Coding & Research Agents (Antigravity, Claude Code, Codex, etc.).
> **Architecture**: `clearwire` is an **Agent-Native Intelligence System**. The Rust CLI is a fast, keyless sensor + diff + triage engine; the AI agent harness is the OSINT investigator & causal synthesizer (using native web search, page fetching, subagents, and local storyline memory).

## 1. File-to-Feature Topology Map

| Area | File | Responsibility |
|---|---|---|
| **Agent Runbook Skill** | `.agents/skills/clearwire-briefing/SKILL.md` | Full 4-stage OSINT briefing workflow auto-discovered in new chats |
| **Claude Code Pointer** | `CLAUDE.md` | Cross-harness pointer to `AGENTS.md` and the briefing skill |
| **CLI Entrypoint** | `src/main.rs` | CLI flags (`clap`), orchestrates collect -> diff -> mission dossier -> save |
| **Domain Contracts** | `src/models.rs` | `WorldSnapshot`, `MacroRegion`, `TrendItem`, `WikiSpike`, `SourceStatus` |
| **Region Grid & Defaults** | `src/config.rs` | Balanced global `GOOGLE_GEOS` (27 countries, Russia priority), `WIKI_LANGS` (17 languages), `USER_AGENT` |
| **Concurrent Collector** | `src/sources/mod.rs` | Bounded-concurrency (`Semaphore`) orchestrator with graceful per-source error isolation |
| **Google Trends RSS** | `src/sources/google_trends.rs` | Fetches & parses `https://trends.google.com/trending/rss?geo={GEO}` via `quick-xml`, filtering routine weather/lottery noise |
| **Baidu Hot Search** | `src/sources/baidu.rs` | Fetches `https://top.baidu.com/board?tab=realtime` and extracts `<!--s-data:...-->` JSON |
| **Wikimedia Pageviews + Q-IDs** | `src/sources/wikipedia.rs` | Fetches Wikimedia REST v1 top pageviews, filters service/NSFW pages, computes surge vs max(1d, 7d), and enriches with Wikidata Q-IDs |
| **Polymarket Prediction Markets** | `src/sources/polymarket.rs` | Fetches Polymarket Gamma API active high-volume markets with sharpest 24h probability shifts |
| **Macro & Seismic Pulse** | `src/sources/macro_pulse.rs` | Fetches Brent/Gold/S&P 500/BTC/USD-RUB/EUR-USD quotes (Yahoo Finance) and USGS M5.5+ earthquakes |
| **Diff & Triage Engine** | `src/diff.rs` | Selects ~24h baseline `*_raw.json`, clusters cross-script entities via Wikidata Q-IDs, detects persistent/escalating trends and unexplained anomalies |
| **Mission Dossier Builder** | `src/mission.rs` | Embeds `ANALYST_PROTOCOL`, local `state/storylines.md`, triage priorities, and region signals into `reports/latest_mission.md` |
| **Report Persistence** | `src/report.rs` | Writes `*_raw.json`, `*_mission.md`, `latest_mission.md`, and `--raw-only` Markdown digests |

## 2. Sacred Architectural Invariants

1. **Zero LLM API Dependency**: Never re-introduce external LLM REST API calls or API key requirements into the Rust CLI. All AI reasoning and web verification run natively inside the agent harness.
2. **Causal Discipline & Anti-Propaganda**:
   - Actively verify unexplained spikes and key events via web search before writing the briefing.
   - Cross-check contested geopolitical/military events from 2+ independent/opposing angles and report factual divergences neutrally.
   - Distinguish strictly between: **(a) Direct confirmed causal chains**, **(b) Shared systemic macro-background**, and **(c) Isolated events** (never invent forced connections).
3. **Coverage Balance**: Keep global coverage balanced, provide slightly deeper analysis for **Russia & CIS**, and preserve **pop culture, media & sports** in their dedicated section.
4. **Local-Only State**: `reports/` and `state/storylines.md` are gitignored and remain strictly local to the user's machine.
5. **Graceful Partial Failure**: A failing country feed or language wiki must NEVER abort a run; record it in `WorldSnapshot.statuses` and continue.

## 3. Mandatory Agent Briefing Playbook (When User Requests a World Briefing)

Whenever the user asks for a global briefing / update (e.g., «сделай сводку», «обнови мониторинг», «что происходит в мире»), activate and follow `.agents/skills/clearwire-briefing/SKILL.md`:

1. **Mandatory Pre-Flight Depth Check**:
   - **ALWAYS ask the user before starting** which investigation depth they want (unless they already specified it in their prompt):
     - **Быстрый брифинг (Quick):** ~5–8 targeted web searches on top cross-border clusters, unexplained anomalies, and priority Russia/China chains.
     - **Глубокий разбор (Deep):** ~15–20 web searches (can parallelize via subagents) with full cross-verification across all regions and deep causal chains.
2. **Sense & Triage**:
   - Run `./target/release/clearwire --no-stdout` (or `cargo run -- --no-stdout` if release binary is absent) to collect fresh signals across all 45 feeds, diff against the previous snapshot, and generate `reports/latest_mission.md`.
3. **Investigate (Web Search OSINT)**:
   - Read `reports/latest_mission.md`.
   - Use web search (`search_web` / `fetch_markdown` / research subagents in Deep mode) to resolve unexplained anomalies, verify triggers & consequences, and cross-check contested stories.
4. **Synthesize & Persist**:
   - Write the causal Markdown briefing following the protocol in `reports/latest_mission.md` to the exact target path `reports/<stamp>_briefing.md`.
   - Update local memory `state/storylines.md` (create `state/` if needed) with concise 3–5 line updates for active multi-day storylines.
   - Present the key takeaways and link to the saved briefing file.

## 4. Verification Suite

Before concluding any code-change work turn, run:
```bash
./scripts/agent_check.sh
```
