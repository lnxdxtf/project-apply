# Roadmap

## Current status

| Area | Status |
| --- | --- |
| Desktop app (Tauri v2 + Vue 3) | ✅ |
| 62 ATS presets + custom boards | ✅ |
| Public remote feeds | ✅ |
| Brazil sources (Gupy, Programathor) | ✅ |
| CV import (PDF/text) | ✅ |
| Job-based score, coverage and gaps | ✅ |
| Incremental worker + live events | ✅ |
| Filters, notifications, tray, autostart | ✅ |
| Local SQLite, no account/cloud | ✅ |
| Security hardening | ✅ |
| Auto-update | ⏳ Phase 5 |
| Code signing | ⏳ certificate |

## Completed phases

### Phase 1 — Security and integrity
- `http(s)`-only job URLs, validated in Rust.
- Restrictive CSP + separate dev CSP.
- PDF path/extension/size validation.
- Board slug whitelist.
- Rescore queue while the worker runs.
- Explicit purge for `outside search terms`.
- SerpAPI error redaction.

### Phase 2 — Score and dedupe
- Minimum confidence denominator for sparse postings.
- Weak canonical terms removed (`Base`, `Farm`, `RAG`, `BFF`, `Nx`).
- Cross-cycle dedupe by normalized company/title with field merge.
- Rescore transition logs.

### Phase 3 — UI/performance (partial)
- Memoized number formatter.
- Init/listener guard.
- Open job row and scroll preservation.

### Phase 4 — Quality and docs
- Bilingual README.
- MIT license.
- Architecture, sources, development, release and roadmap docs.
- 80 Rust tests, typecheck, clippy and smoke passing.

## Phase 5 — completed

### 5A — Worker/DB performance
- ✅ Batch inserts per source in one transaction.
- ✅ Chunked rescore with keyset pagination and minimal columns.
- ✅ Local measurement: 5,135 jobs rescored in ~8s on the dev machine.

### 5B — UI performance
- ✅ `v-memo` + `content-visibility` on job rows.
- ✅ Cap animations in rows; keep stats/header animated.
- ✅ Jobs view mounts in <100 ms at 5k jobs, so virtualization is not needed yet.

### 5C — CI and dependencies
- ✅ GitHub Actions: fmt, clippy `-D warnings`, tests, `cargo audit`.
- ✅ Frontend: typecheck, build, `bun audit` critical gate.
- ⏳ Update dev-only advisories (Farm currently brings vite/zod advisories).

### 5D — Distribution
- ✅ Move the CV dialog to Rust.
- ✅ Auto-update via `tauri-plugin-updater` with GitHub Releases.
- ✅ Manual check in Settings + silent check at boot.
- ✅ Release workflow with updater artifacts and `latest.json`.
- ⏳ Code signing when a Windows certificate is available.

## Phase 6 — MCP server (read + write)

- ✅ `project-apply mcp` stdio server built on `rmcp`, using the local SQLite database.
- ✅ Read tools: `get_stats`, `search_jobs`, `get_job`, `get_profile_summary`, `list_sources`.
- ✅ Write tools: `upsert_jobs`, `set_job_status`, `add_note`, `remove_job` (hard delete).
- ✅ Agent-inserted jobs are validated, deduplicated, scored and kept as `filtered_out` instead of dropped.
- ✅ Origin provenance (`linkedin`, `gupy`, company domains) inferred from the URL and shown as `AGENT / ORIGIN`.
- ✅ Agent name captured from the MCP handshake and rendered on a reserved first source line.
- ✅ `agent_events` bridge keeps the dashboard live and triggers a toast + notification sound for inserts and applied jobs.
- ✅ Settings → Background → Agent access (MCP) with master switch, write gate, batch limit and agent notifications.
- ✅ Stdio end-to-end test and unit tests (81 Rust tests).
- ✅ OpenCode use cases (`docs/USE_CASES.md`) and private apply-agent template.
- ⏳ Apply automation (ATS recipes, approval window, allowlist) is deferred.

## Future ideas

- Multiple CV profiles.
- Full-text search over descriptions.
- Interview/application tracking.
- More ATS adapters and regional boards.
- AI-assisted applications via OpenCode Agent.
- UI internationalization.
- Plugin/source SDK.
- Optional LLM scoring with a user-provided key.
