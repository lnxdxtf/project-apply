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
- 72 Rust tests, typecheck, clippy and smoke passing.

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

## Future ideas

- Multiple CV profiles.
- Full-text search over descriptions.
- Interview/application tracking.
- More ATS adapters and regional boards.
- AI-assisted applications via OpenCode Agent.
- UI internationalization.
- Plugin/source SDK.
- Optional LLM scoring with a user-provided key.
