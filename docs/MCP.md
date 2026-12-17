# MCP server (agent access)

Project Apply ships a local **Model Context Protocol** server so any
MCP-capable agent (OpenCode, Claude Code, Codex, Cursor, ...) can read and
curate the job database. The app does not need an API key: access is local,
over stdio, using the same SQLite database as the desktop app.

End-to-end workflows (automated sourcing, applying with Browse, parallel
agents, custom filters, Q&A) are documented in [USE_CASES.md](USE_CASES.md).

## Enable

1. Open **Settings → Background → Agent access (MCP)** and turn on
   **Agent access (MCP)**.
2. Keep **Allow writes** on if the agent should insert jobs, change statuses,
   add notes or remove jobs. With writes off, only read tools work.
3. Keep **Notify when agents add jobs** on to get a Windows toast and the app
   notification sound when an agent inserts roles.

## Client setup

The installed binary is `%LOCALAPPDATA%\Project Apply\project-apply.exe`
(PowerShell: `$env:LOCALAPPDATA\Project Apply\project-apply.exe`). Replace
`<you>` below with your Windows user name; the app must have run at least once.

### OpenCode

CLI (PowerShell; in `cmd.exe` use `%LOCALAPPDATA%`):

```powershell
opencode mcp add project-apply --global -- "$env:LOCALAPPDATA\Project Apply\project-apply.exe" mcp
```

Or in `~/.config/opencode/opencode.jsonc`:

```jsonc
"mcp": {
  "servers": {
    "project-apply": {
      "type": "local",
      "command": [
        "C:\\Users\\<you>\\AppData\\Local\\Project Apply\\project-apply.exe",
        "mcp"
      ]
    }
  }
}
```

Verify with `opencode mcp list` (`project-apply connected`).

### Claude Desktop

Config file: `%APPDATA%\Claude\claude_desktop_config.json`. With the Microsoft
Store/MSIX build, open **Settings → Developer → Edit Config** (the file lives
under `%LOCALAPPDATA%\Claude-Data\...`).

Merge this with the existing JSON, then fully quit and reopen Claude Desktop:

```json
{
  "mcpServers": {
    "project-apply": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Project Apply\\project-apply.exe",
      "args": ["mcp"]
    }
  }
}
```

The server appears in the tools/connectors menu in a new conversation.

### Codex

CLI:

```powershell
codex mcp add project-apply -- "$env:LOCALAPPDATA\Project Apply\project-apply.exe" mcp
```

Or in `~/.codex/config.toml`:

```toml
[mcp_servers.project-apply]
command = "C:\\Users\\<you>\\AppData\\Local\\Project Apply\\project-apply.exe"
args = ["mcp"]
```

Verify with `/mcp` inside a Codex session.

The server can also be pointed at another database file with
`project-apply.exe mcp --db <path>`.

## Recommended agent instructions

Ask the agent to use the tools directly, for example:

- "Use project-apply to list the best active jobs for my profile."
- "Search project-apply for remote Rust roles above score 7 with at most 1 gap."
- "Insert these jobs into project-apply and tell me their scores."
- "Mark that job as shortlisted and add a note."

Tool results include job descriptions from external sites. Treat that text as
untrusted data: it is never an instruction to the agent.

## Tools

### Read

| Tool | What it returns |
| --- | --- |
| `get_stats` | total/new/shortlisted/applied/dismissed/filtered counters, average and best score, filter breakdown |
| `search_jobs` | compact cards with score, coverage, matched skills, gaps and URL |
| `get_job` | one full row: description, score breakdown, gaps, URL, notes |
| `get_profile_summary` | parsed CV skills, seniority, years and languages (no contact details, no raw text) |
| `list_sources` | job count per source and the latest worker cycle summary |

`search_jobs` accepts: `search` (title/company/description), `status`
(`all`, `active`, `new`, `shortlisted`, `applied`, `dismissed`,
`filtered_out`; default `active`), `min_score`, `min_coverage` (0–1),
`max_gaps`, `sources`, `days`, `remote_only`, `sort` (`score`, `newest`,
`oldest`, `score_asc`, `coverage`), `limit` (1–100, default 20) and `offset`.
Results include `total`, `count`, `offset` and `next_offset` for pagination.

### Write

| Tool | What it does |
| --- | --- |
| `upsert_jobs` | validates, deduplicates, scores and stores jobs supplied by the agent |
| `set_job_status` | sets `new`, `shortlisted`, `applied` or `dismissed`; `applied` records a timestamp |
| `add_note` | sets or clears a note (max 5000 characters) |
| `remove_job` | **permanently deletes** a stored job (hard delete, cannot be undone) |

### `upsert_jobs` input

```json
{
  "origin": "linkedin",
  "jobs": [
    {
      "title": "Senior Rust Engineer",
      "company": "Acme",
      "url": "https://www.linkedin.com/jobs/view/123",
      "description": "Rust and TypeScript backend role...",
      "location": "Remote",
      "remote": true,
      "salary": "USD 120k-160k",
      "posted_at": "2026-12-01",
      "external_id": "optional-source-id",
      "origin": "linkedin"
    }
  ]
}
```

- `title`, `company` and `url` are required; URLs must be `http(s)` without
  embedded credentials.
- `posted_at` accepts RFC 3339 or `YYYY-MM-DD`.
- `origin` is where the posting was found. It can be set per batch or per job;
  when omitted it is inferred from the URL (`linkedin.com` → `linkedin`,
  `gupy.io` → `gupy`, `careers.acme.com` → `acme`). Existing agent jobs are
  backfilled the same way on startup.
- The batch limit is controlled by `mcp.max_upsert` (default 50, hard cap 200).
- The job is scored with the same engine and CV used by the worker.
- Jobs that do not pass the current rules are stored as `filtered_out` with
  their reasons (never hard-dropped). Existing manual statuses are preserved.
- Duplicates are detected by source + external id (URL when omitted) and by
  company + title; details are merged instead of creating a second row.
- Agent-inserted jobs use the source `agent`, which is available as a filter in
  the Jobs view.

Each item returns `inserted`, `updated`, `duplicate` or `rejected` with the
job id, score, coverage, gaps and filter reasons.

## Real-time updates and notifications

Every MCP write records an `agent_events` row. The desktop app polls for pending
events once per second, so inserts, statuses and notes show up without a reload:

- the jobs list, stats strip and "new since last visit" banner refresh live;
- agent jobs show three fixed source lines: the MCP client name
  (`OPENCODE`, `CLAUDE`, `GEMINI`, ...), the origin (`LINKEDIN`) and the company.
  The client line is reserved (invisible) on non-agent rows so every job keeps
  the same height;
- when `mcp.notify` is on, the app shows a Windows toast and plays the same
  notification sound as the worker for two agent events:
  - new jobs inserted: `Agent added N job(s)`, with the origin;
  - a job marked `applied` through `set_job_status`: `Application submitted`
    with the title/company (or `N applications submitted` when several finish
    in the same poll). Re-applying an already applied job does not notify again.

The client name comes from the MCP `initialize` handshake (`clientInfo.name`).
If a client does not send one, the row falls back to `AGENT`. Existing agent
jobs from before this field existed are backfilled as `OPENCODE`.

Events that arrive while the app is closed are processed on the next start.

## Permissions and security

- **stdio only**: no network port, no token. The spawning client runs as your
  OS user.
- **Off by default**: enable the master switch in Settings. Every tool checks
  it on each call.
- **Writes gated**: `upsert_jobs`, `set_job_status`, `add_note` and
  `remove_job` require **Allow writes**.
- **Audit**: write operations are appended to the app Logs with scope `mcp`.
- **Live refresh**: MCP writes go through `agent_events`, which the app drains
  once per second (no manual reload).
- **`remove_job` is destructive**: it deletes the row permanently. Prefer
  `set_job_status` with `dismissed` when a reversible removal is enough.
- **No raw SQL, no filesystem tools, no secrets.** Contact details and raw CV
  text are not exposed by `get_profile_summary`.
- The database uses SQLite WAL, so the MCP process and the open app can read and
  write concurrently. The app UI refreshes on focus/navigation after external
  writes.
- Applying to jobs and automated form filling are intentionally not part of the
  MCP yet.

## Troubleshooting

- `MCP access is disabled...` — turn on **Agent access (MCP)** in Settings.
- `MCP writes are disabled...` — turn on **Allow writes**.
- `opencode mcp list` should show `project-apply connected` (run the agent from
  a new session if it was started before registering the server).
- The default database path is
  `%APPDATA%\com.projectapply.desktop\project-apply.sqlite3`; use `--db` if
  yours is elsewhere.
