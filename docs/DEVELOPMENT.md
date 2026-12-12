# Development

## Requirements

- Windows 10/11 with WebView2.
- Rust stable.
- Bun.
- Tauri v2 build dependencies.

## Commands

```bash
bun install
bun run app:dev     # desktop app in development
bun run dev         # frontend only, demo data at http://localhost:1420
bun run build       # frontend build
bun run typecheck   # vue-tsc
bun run smoke       # E2E via CDP (Edge/Chrome headless)
bun run app:build   # NSIS/MSI installer
```

Backend:

```bash
cd src-tauri
cargo test
cargo clippy --all-targets
cargo fmt --check
cargo audit        # install with: cargo install cargo-audit
```

Web mode uses an in-memory demo backend for jobs, profile, logs and settings; settings/profile persist in `localStorage` between reloads. It does not need Rust.

## Smoke test

`bun run smoke` starts the dev server and Edge/Chrome headless if needed, drives the app via CDP and validates navigation, reactivity, filters, CV import, auto-save and persistence. Screenshots go to `%TEMP%\opencode\smoke`.

## Project layout

```text
src/                      Vue 3 + TypeScript
src/components/           UI components
src/views/                Jobs, Profile, Settings, Logs
src/lib/api.ts            invoke() wrappers
src/lib/store.ts          reactive state + Tauri events
src/lib/demo.ts           in-memory demo backend
scripts/smoke.ts          E2E via CDP
scripts/cdp.ts            dependency-free CDP driver
src-tauri/src/
  db.rs                   SQLite schema + queries
  worker/mod.rs           cycle, scheduler, logs, events
  worker/sources.rs       source adapters
  worker/search.rs        SerpAPI discovery
  worker/terms.rs         per-source term translation
  score.rs                scoring and filters
  profile.rs              PDF/CV parsing
  skill_lexicon.rs        tech skill lexicon for postings
  text.rs                 HTML → text
  commands.rs             Tauri commands
```

## Design tokens

Defined in `src/style.css` via Tailwind 4 `@theme`:

- `ink`, `surface`, `raised`, `paper`, `muted`, `dim`, `lime`, `blue`, `err`.
- Hairlines use `border-white/8` and `/18`.
- No shadows, gradients, glow or rounded corners (>2px).
- Primary button is white with black text; lime/blue are text colors.
- `prefers-reduced-motion` is respected.
- `data-testid` is stable on everything used by the smoke test.

## Data and secrets

- SQLite: `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`.
- SerpAPI key: Windows Credential Manager, never SQLite.
- Never commit a CV, API key, `.env` or the local database.

## Release

- Local installer: `bun run app:build` (no updater artifacts, no signing key required).
- Release: push a `v*` tag; `.github/workflows/release.yml` builds NSIS/MSI,
  creates updater artifacts and `latest.json`, and publishes a GitHub Release.
- Auto-update keys, secrets and code signing are documented in
  [RELEASE.md](RELEASE.md).
