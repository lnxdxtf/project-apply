# Project Apply

**Local-first desktop job discovery with CV-based match scoring.**

Project Apply is a Windows desktop app that collects jobs from company ATS boards and public job feeds, scores each role against your resume, and keeps the useful ones in a local dashboard. No account, no cloud database, no telemetry.

[English](README.md) | [Português](README.pt-BR.md)

![Status](https://img.shields.io/badge/status-active%20development-bff264)
![Tauri](https://img.shields.io/badge/Tauri-v2-24c8db)
![Rust](https://img.shields.io/badge/Rust-stable-b7410e)
![Vue](https://img.shields.io/badge/Vue-3-42b883)
![License](https://img.shields.io/badge/license-MIT-blue)

## Preview

![Job detail with score breakdown, matched skills and named gaps](docs/screenshots/02-job-detail-1440.png)

| Jobs | Profile |
| --- | --- |
| [![Jobs dashboard with filters, scores and live counters](docs/screenshots/01-jobs-1440.png)](docs/screenshots/01-jobs-1440.png) | [![Profile with parsed skills and match signal](docs/screenshots/03-profile-1440.png)](docs/screenshots/03-profile-1440.png) |
| **Settings** | **Live logs** |
| [![Settings with sources and search terms](docs/screenshots/04-settings-1440.png)](docs/screenshots/04-settings-1440.png) | [![Live worker telemetry and cycle logs](docs/screenshots/05-logs-1440.png)](docs/screenshots/05-logs-1440.png) |

*Narrow layout (1024px):*

[![Jobs layout at 1024px](docs/screenshots/06-jobs-1024.png)](docs/screenshots/06-jobs-1024.png)

## Why

Job hunting usually means twenty tabs, noisy aggregators, and a spreadsheet. Project Apply keeps the pipeline in one place:

- pulls jobs from **62 preset ATS boards** plus public remote feeds;
- reads your CV and extracts the skills you actually have;
- scores the skills the **posting asks for**, not just generic keywords;
- shows the real gaps by name;
- runs incrementally, locally, with live counters and logs.

## How it works

```text
ATS boards + feeds + optional SerpAPI discovery
        │
        ▼
normalize → dedupe → score against CV → apply filters
        │
        ▼
SQLite (local) → live dashboard
```

- **Sources:** Ashby, Greenhouse, Lever, Workable, Gupy, Wellfound, RemoteOK, Remotive, We Work Remotely, Jobicy, Programathor, Himalayas and optional SerpAPI discovery.
- **Worker:** runs inside the app, fetches up to 8 sources in parallel, inserts each source as it finishes, and streams progress to the UI.
- **Score:** `10 × fit × stack^curve`. `stack` is the share of requested skills on your CV; dev roles get a small floor so a reasonable match is not buried.
- **Gaps:** requested skills that are not on your CV, listed by name.
- **Storage:** SQLite in `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`.
- **Secrets:** the SerpAPI key lives in the Windows Credential Manager, never in the database.

## Development status

| Area | Status |
| --- | --- |
| Desktop app (Tauri v2 + Vue 3) | ✅ |
| 62 ATS presets + custom boards | ✅ |
| CV import (PDF / pasted text) | ✅ |
| Job-based score, coverage and gaps | ✅ |
| Incremental worker + live events | ✅ |
| Filters, notifications, tray, autostart | ✅ |
| Local SQLite, no account/cloud | ✅ |
| Security hardening (URL/CSP/CV/slug validation) | ✅ |
| CI, `cargo audit`, batch performance | ✅ |
| Auto-update via GitHub Releases | ✅ |
| MCP server for AI agents (stdio) | ✅ |
| Code signing | ⏳ certificate |

## Features

| Feature | Status |
| --- | --- |
| ATS discovery (Ashby, Greenhouse, Lever, Workable) | ✅ |
| Public remote feeds (RemoteOK, Remotive, WWR, Jobicy, Himalayas) | ✅ |
| Brazil-focused sources (Gupy, Programathor) | ✅ |
| Wellfound role pages | ✅ |
| Optional SerpAPI boolean discovery | ✅ |
| CV skills, seniority, languages, contact parsing | ✅ |
| Job-based match score and named gaps | ✅ |
| FILTERED view with reasons per rule | ✅ |
| Live worker logs, progress and source log | ✅ |
| Desktop notifications with daily cap | ✅ |
| Tray, autostart and single instance | ✅ |
| Auto-update | ✅ (unsigned) |
| MCP server for AI agents (search, add, curate, remove) | ✅ |
| Code signing | ⏳ certificate |
| Multiple CV profiles | 🔜 |
| Full-text search | 🔜 |
| AI-assisted applications | 🔜 |

## Download

Grab the latest Windows installer from
[GitHub Releases](https://github.com/lnxdxtf/project-apply/releases/latest).
The build is unsigned, so SmartScreen shows a warning until a certificate is
available. Installed copies update themselves from the same releases.

## Agent access (MCP)

Project Apply ships a local [MCP](https://modelcontextprotocol.io) server over
stdio, so any MCP-capable agent (OpenCode, Claude Code, Codex, Cursor, ...) can
use the local database **without an API key**. Agents can:

- search and read jobs, stats, profile summary and sources;
- add postings they find elsewhere — validated, deduplicated and scored locally;
- curate with statuses and notes;
- permanently remove jobs when asked.

Results are JSON, so each client renders them in its own UI. Enable it in
**Settings → Background → Agent access (MCP)**; setup and permissions are in
[docs/MCP.md](docs/MCP.md), including OpenCode, Claude Desktop and Codex examples.
End-to-end workflows (automated sourcing, applying with Browse, multiple agents
and standard answers) are in [docs/USE_CASES.md](docs/USE_CASES.md).

## Quick start

Prerequisites: Windows 10/11, WebView2, Rust stable, Bun, and the Tauri build dependencies.

```bash
bun install
bun run app:dev     # desktop app in development
bun run build       # frontend build
bun run typecheck   # vue-tsc
bun run smoke       # E2E via CDP (Edge/Chrome headless)

cd src-tauri
cargo test
```

Build the installer:

```bash
bun run app:build
```

## Contributing

Contributions are welcome, in English or Portuguese.

- Open an issue for bugs, source adapters, scoring ideas or docs.
- Fork, create a branch, and open a PR with a short description.
- Before opening a PR: `cargo test`, `bun run typecheck`, `bun run smoke`.
- Keep commits in Conventional Commits style (`feat:`, `fix:`, `docs:`…).
- Never commit a CV, API keys or the local SQLite database.
- Translation fixes for `README.pt-BR.md` are welcome.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full workflow.

**OpenCode Agent:** this repository is set up to use the [OpenCode Agent](https://github.com/apps/opencode-agent). Mention `/opencode` or `/oc` in an issue or PR to ask it to explain code, implement a fix or review a change. The workflow/API key will be added in Phase 5.

## Security and privacy

- Local-first: no account, no telemetry, no remote database.
- Job links are opened only after `http(s)` validation in the Rust backend.
- PDF imports validate path, extension and size (25 MB max).
- Board slugs are validated before being interpolated into provider URLs.
- The optional SerpAPI key is stored in the OS keychain.
- `outside search terms` jobs are dropped at ingest; the explicit **PURGE OUTSIDE TERMS** action preserves applied/shortlisted/dismissed rows.
- The MCP server is stdio-only, off by default, gated by Settings and never exposes raw CV contact data.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Sources and presets](docs/SOURCES.md)
- [Development](docs/DEVELOPMENT.md)
- [Release and auto-update](docs/RELEASE.md)
- [MCP server](docs/MCP.md)
- [Use cases (OpenCode + Browse + Automations)](docs/USE_CASES.md)
- [Roadmap](docs/ROADMAP.md)

## License

[MIT](LICENSE) © 2026 Gabriel Michaliszen.
