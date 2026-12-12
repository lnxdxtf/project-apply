# Sources and presets

All direct sources use public APIs or public pages. No login is required. Optional discovery uses SerpAPI (bring your own key, stored in the OS keychain).

## ATS boards

| Source | Endpoint | Configuration |
| --- | --- | --- |
| Ashby | `api.ashbyhq.com/posting-api/job-board/<slug>` | enabled switch + presets + custom |
| Greenhouse | `boards-api.greenhouse.io/v1/boards/<token>/jobs?content=true` | presets + custom |
| Lever | `api.lever.co/v0/postings/<slug>?mode=json` | presets + custom |
| Workable | `apply.workable.com/api/v1/widget/accounts/<slug>?details=true` | presets + custom |

- Presets are always listed in Settings and can be toggled on/off; they are never deleted.
- Custom boards live under **CUSTOM** and can be removed with `×`.
- Each ATS has an **ENABLED** master switch.
- Slugs are validated before entering a provider URL.
- The worker fetches at most 8 sources in parallel.

Finding a slug:

- Ashby: `https://jobs.ashbyhq.com/<slug>`
- Greenhouse: `https://boards.greenhouse.io/<token>`
- Lever/Workable: use **Add a company** — the app probes all four ATS by name.

## Public feeds

| Source | Endpoint | Configuration |
| --- | --- | --- |
| RemoteOK | `remoteok.com/api?tags=<tag>` | on/off + tags derived from search terms |
| Remotive | `remotive.com/api/remote-jobs` | on/off |
| We Work Remotely | `weworkremotely.com/categories/remote-programming-jobs.rss` | on/off |
| Jobicy | `jobicy.com/api/v2/remote-jobs` | on/off |
| Himalayas | `himalayas.app/jobs/api` | on/off |
| Wellfound | `/role/r/<slug>` + JSON-LD `JobPosting` | on/off + roles from search terms |
| Gupy | `portal.gupy.io/job-search/term=<term>?page=N` (`__NEXT_DATA__`) | on/off + PT terms |
| Programathor | `programathor.com.br/jobs?page=N` + detail page | on/off |

### Brazil

- **Gupy** is the largest ATS in Brazil. The worker uses Portuguese variants derived from the single search-term list (`desenvolvedor`, `engenheiro de software`, `backend`, `dados`…).
- **Programathor** is a Brazilian board (listing + detail page).
- **Himalayas** is global; the adapter keeps roles open to Brazil/LatAm/worldwide.

### Wellfound

Role pages are server-rendered and expose `/jobs/<id>-<slug>` links. Each posting publishes `schema.org/JobPosting`, read by the same extractor as discovery. Roles come from the single term list (`developer` → `software-engineer`, `backend developer` → `backend-engineer`). Limits: 30 details and 90s per cycle, 15s per request, 300ms between pages.

### RemoteOK

The API accepts one tag per request. The adapter queries one tag per concept (`backend`, `front-end`, `full-stack`, `engineer`, `data`, `devops`, `ml`, `mobile`) and uses standalone terms as tags (`rust`, `node`, `typescript`), capped at 8, with a global-feed fallback.

## Optional SerpAPI discovery

Settings → 04 DISCOVERY. One term list feeds every source. The internal dictionary (`worker/terms.rs`) translates each term per source:

- discovery: one representative per concept;
- Gupy: Portuguese variants;
- Wellfound: role slug;
- RemoteOK: tag.

The preview shows what each source will receive. Terms also filter every stored job: a posting must contain any term (or PT variant) in title/description, otherwise it becomes `outside search terms` and is dropped at ingest. An empty list disables the rule.

Generated queries use:

```text
site:<domain> ("term1" OR "term2") ("location1" OR "location2")
```

Only allowlisted domains are opened (Lever, Workable, SmartRecruiters, Recruitee, Teamtailor, Breezy, Jobvite, BambooHR, Personio, Pinpoint), because those pages publish `schema.org/JobPosting` JSON-LD. LinkedIn, Indeed, Glassdoor and similar aggregators are intentionally excluded.

Limits: `max_pages_per_cycle` (default 8), 1.2s between queries, 300ms between pages. **Run with worker** is off by default; **RUN DISCOVERY NOW** runs discovery only.

## Rate limits

When a source returns HTTP 429, it enters a 45-minute cooldown (`meta.source_cooldown.<source>`) and is skipped with a warning while the other sources continue. The cooldown is cleared on the next successful fetch.

Large boards (Greenhouse can be ~3.6 MB) retry with backoff and a 60s timeout.
