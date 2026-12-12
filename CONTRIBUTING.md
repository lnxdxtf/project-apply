# Contributing

Thanks for helping. Contributions are welcome in English or Portuguese.

## Before you start

- Open an issue for bugs, source adapters, scoring changes or docs.
- For a larger feature, describe the approach first so we can align.
- Never paste a real CV, API key or your local SQLite database into an issue.

## Local setup

```bash
bun install
bun run app:dev
```

Useful checks:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
bun run typecheck
bun run smoke
```

## Pull requests

1. Fork and create a branch.
2. Keep the change focused; avoid drive-by refactors.
3. Add or update tests when behavior changes.
4. Run `cargo test`, `bun run typecheck` and, when possible, `bun run smoke`.
5. Write a short PR description: what changed, why and how it was tested.
6. Use Conventional Commits (`feat:`, `fix:`, `docs:`, `perf:`, `chore:`…).

## Code style

- Rust: `cargo fmt` and `cargo clippy`.
- Vue/TS: keep the existing composition API and `data-testid` conventions.
- UI copy is English; job postings stay in their source language.
- Respect the "Terminal Line" design: no shadows, gradients, glow or large radii.
- Respect `prefers-reduced-motion`.

## Sources

- Prefer public APIs or public pages; no login.
- Normalize into `NormalizedJob`, dedupe and respect the per-source limit.
- Add a fixture/test for parsing when possible.
- Document the endpoint and configuration in `docs/SOURCES.md`.

## Scoring

- Explain the expected behavior with a test using a realistic posting.
- Keep `matched + gaps == job_total`.
- Do not reintroduce a profile skill catalog; the CV is the source of truth for the candidate's skills.

## Translations

- `README.md` is English; `README.pt-BR.md` is Portuguese.
- Keep the structure and links in sync.
- Portuguese and English PRs are both welcome.

## OpenCode Agent

The repository is prepared for the [OpenCode Agent](https://github.com/apps/opencode-agent). Mention `/opencode` or `/oc` in an issue or PR to ask it to explain, implement or review. The workflow and API key are part of Phase 5.

When a commit is co-authored by the agent, use:

```text
Co-authored-by: opencode-agent[bot] <opencode-agent[bot]@users.noreply.github.com>
```

## License

By contributing, you agree that your contribution is licensed under the MIT License.
