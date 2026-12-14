# Architecture

Project Apply is a Tauri v2 desktop app. The UI is Vue 3 + TypeScript (Farm + Tailwind 4); the backend is Rust with a local SQLite database.

## Stack

- **Frontend:** Vue 3, TypeScript, Farm, Tailwind CSS 4.
- **Backend:** Rust, Tauri v2.
- **Database:** SQLite, created on first run.
- **Worker:** embedded in the app, with a configurable schedule.
- **Design:** "Terminal Line" — dark surfaces, hairlines, color only in text, Archivo condensed + JetBrains Mono.

## Data flow

```text
ATS boards + feeds + optional SerpAPI
        │
        ▼
normalize → dedupe → score against CV → apply filters
        │
        ▼
SQLite → live events → Vue dashboard
```

## Worker

- Fetches up to **8 sources in parallel**.
- Each source is persisted as soon as it finishes: normalize, dedupe within the pack, score, filter, insert.
- Cross-source/cross-cycle dedupe uses normalized `(company, title)` and merges missing location/salary/description.
- Emits:
  - `worker-log` — live log lines;
  - `worker-progress` — partial run summary;
  - `worker-source` — one source completion for the topbar mini log;
  - `jobs-updated` — frontend refresh (coalesced);
  - `worker-run` — final summary.
- A source that returns HTTP 429 enters a 45-minute cooldown (`meta.source_cooldown.<source>`), cleared on the next success.
- Rescore requests made while a cycle is running are queued and executed after the cycle.

## Score

```text
score = 10 × fit × stack^curve
```

- **stack**: fraction of the posting's requested skills that are on the CV. A tech lexicon reads the title and description (`Vue`, `Node.js`, `NuxtJS`, `Prisma`, `PostgreSQL`, `Kubernetes`…). Dev roles use `stack = 0.25 + 0.75 × coverage` with a confidence denominator of at least 3 requested skills.
- **fit**: weighted role/seniority/remote/recency alignment.
  - role: same area 2.5 · adjacent tech 1.8 · outside 0.5
  - seniority: equal 1.5 · one level 1.0 · two levels 0.4
  - remote: 1.0 / 0.35
  - recency: ≤3d 1.0 · ≤7d 0.85 · ≤14d 0.65 · ≤30d 0.45 · older 0.25
  - weights in Settings → 05 SCORING (default 2.5 / 1.5 / 1 / 1)
- **curve**: 0.70 soft (default) · 0.85 balanced · 1.00 strict.
- Families are inferred from the CV text + skills, not a fixed catalog.
- Avoided stacks: a matching title without the skill on the CV sets stack to 0; body-only match applies a 30% penalty.
- No resume: neutral score 5.0.

## Coverage and gaps

Each job stores in `match_data`:

- `role_skills`: skills the posting asks for;
- `matched_skills`: requested skills that are on the CV;
- `gap_skills`: requested skills that are not on the CV;
- `missing_skills`: CV skills the posting does not mention;
- `coverage` = matched / requested;
- `job_total` and `cv_total` totals.

The UI shows `72% · 7/10 MATCHED · 3 GAPS` and lists the gap names. If no skill is recognized, coverage is hidden instead of showing `0/0`.

## Filters

`filtered_out` means rejected by saved rules in Settings → 03 FILTER RULES: remote-only, allowed locations, blocked keywords/titles, or score below the minimum. The FILTERED view shows the reasons per rule.

`outside search terms` is special: jobs are dropped at ingest. The explicit **PURGE OUTSIDE TERMS** action removes stored rows while preserving `applied`, `shortlisted` and `dismissed`.

## Storage

SQLite lives in `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`.

- `jobs` — normalized postings, score, match data, status.
- `settings` — JSON settings, flags and metadata.
- `profile` — parsed CV.
- `logs` / `worker_runs` — run history and telemetry.

The SerpAPI key is stored in the Windows Credential Manager, never in SQLite.

## MCP server

`project-apply mcp` is a stdio MCP server (rmcp) that exposes the local database to external agents. It is off by default (`settings.mcp.enabled`) and write tools are gated by `settings.mcp.allow_writes`. Tools: `get_stats`, `search_jobs`, `get_job`, `get_profile_summary`, `list_sources`, `upsert_jobs`, `set_job_status`, `add_note`.

Agent-inserted jobs go through the same ingestion path as the worker (`worker::ingest_job`), so they are scored and filtered identically; jobs outside the search terms are stored as `filtered_out` instead of dropped, and the source is `agent`. See [MCP.md](MCP.md).

## Security

- Job URLs are validated in Rust: only `http(s)`, no embedded credentials.
- A restrictive CSP is set for production (`tauri.conf.json`), with a separate `devCsp` for Farm/HMR.
- PDF imports validate path, extension and size (25 MB).
- Board slugs must match `^[A-Za-z0-9][A-Za-z0-9._-]{0,119}$`.
- The frontend uses an `open_job_url` command instead of the opener plugin directly.
- Rescore is queued while the worker runs to avoid mixed-rule writes.

## UI behavior

- The topbar mini log shows the latest 3 sources; clicking one opens Logs.
- Stats, worker card and log strip use animated counters (respect `prefers-reduced-motion`).
- The list refreshes live at the top; if scrolled, counters update without jumping the list.
- An open job row stays open across refreshes.
- 50 jobs per page with infinite scroll.
- `NEWEST`/`OLDEST` use `posted_at` with `first_seen_at` fallback.

## Project structure

```text
src/                      Vue 3 + TypeScript
src/App.vue               shell: sticky topbar + views + toast + boot
src/style.css             Tailwind 4 + design tokens + component classes
src/components/           AppTopbar, TopbarSourceLog, StatsStrip, AnimatedNumber,
                          FilterBar, JobRow, MatchBreakdown, WorkerCard, LogTerminal
src/views/                JobsView, ProfileView, SettingsView, LogsView
src/lib/api.ts            invoke() wrappers
src/lib/store.ts          reactive state + Tauri events
src/lib/demo.ts           in-memory demo backend for web mode
scripts/smoke.ts          E2E via CDP
scripts/cdp.ts            dependency-free CDP driver
src-tauri/src/
  db.rs                   SQLite schema + queries
  worker/mod.rs           cycle, scheduler, logs, events
  worker/sources.rs       ATS/feed adapters
  score.rs                scoring and filters
  profile.rs              PDF/CV parsing
  skill_lexicon.rs        tech skill lexicon for postings
  text.rs                 HTML → text
  mcp/mod.rs              stdio MCP server (rmcp)
  mcp/tools.rs            MCP schemas, validation, upsert_jobs
  commands.rs             Tauri commands
```
