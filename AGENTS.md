# AGENTS.md — System Topology & Architectural Invariants

> **Audience**: AI Coding Agents. Read this file first to locate files, contracts, and invariants without full-repo grepping.

## 1. File-to-Feature Topology Map

| Area | File | Responsibility |
|---|---|---|
| **CLI Entrypoint** | `src/main.rs` | CLI flags (`clap`), `.env` loading, orchestration of collect -> synthesize -> save |
| **Domain Contracts** | `src/models.rs` | `WorldSnapshot`, `MacroRegion`, `TrendItem`, `WikiSpike`, `SourceStatus` |
| **Region Grid & Defaults** | `src/config.rs` | Balanced global `GOOGLE_GEOS` (27 countries, Russia priority), `WIKI_LANGS` (17 languages), `DEFAULT_GEMINI_MODEL` |
| **Concurrent Collector** | `src/sources/mod.rs` | Bounded-concurrency (`Semaphore`) orchestrator with graceful per-source error isolation |
| **Google Trends RSS** | `src/sources/google_trends.rs` | Fetches & parses `https://trends.google.com/trending/rss?geo={GEO}` via `quick-xml` |
| **Baidu Hot Search** | `src/sources/baidu.rs` | Fetches `https://top.baidu.com/board?tab=realtime` and extracts `<!--s-data:...-->` JSON |
| **Wikimedia Pageviews** | `src/sources/wikipedia.rs` | Fetches Wikimedia REST v1 top pageviews, filters service pages, computes day-over-day surge ratio |
| **Gemini & Agent Synthesis** | `src/gemini.rs` | Builds compact region-grouped prompt, calls Gemini API (with 503/429 retry), builds `--agent-mode` prompt packet, and pipes to `--agent-cmd` |
| **Report Persistence** | `src/report.rs` | Renders raw Markdown digest and writes timestamped `*_raw.json`, `*_prompt.md`, `latest_prompt.md`, `*_briefing.md` |

## 2. Sacred Architectural Invariants

1. **Zero-Propaganda & Signal Fidelity**: Synthesis prompts must strictly distinguish verified signals from ambiguous search noise, keep pop culture in its dedicated section, and maintain deeper coverage for Russia & CIS.
2. **Graceful Partial Failure**: A failing country feed or language wiki must NEVER abort a run; record it in `WorldSnapshot.statuses` and continue.
3. **Keyless & Agent Fallback**: Running without `GEMINI_API_KEY`, with `--raw-only`, `--agent-mode`, `--agent-cmd`, or when Gemini API returns 503 must always preserve collected data (`*_raw.json` + `latest_prompt.md`).
4. **Minimal Dependencies**: Idiomatic Rust only; no heavy browser automation or unnecessary crates.
5. **Security**: Pass `GEMINI_API_KEY` via `x-goog-api-key` HTTP header, never in URL query strings or committed files.

## 3. Agent Synthesis Playbook (When User Asks for a Briefing)

When the user asks an AI agent (e.g., Antigravity) to generate a world briefing directly without Gemini API:
1. Run `cargo run -- --agent-mode --no-stdout` to collect fresh signals and write `reports/latest_prompt.md`.
2. Read `reports/latest_prompt.md` and follow its embedded protocol strictly.
3. Save the synthesized Markdown briefing to the target `reports/<stamp>_briefing.md` path listed at the top of `reports/latest_prompt.md`, and present the briefing to the user.

## 4. Verification Suite

Before concluding any work turn, run:
```bash
./scripts/agent_check.sh
```
