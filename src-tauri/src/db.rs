use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use chrono::Utc;
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};

use crate::error::{AppError, AppResult};
use crate::models::{AgentEvent, Job, JobsQuery, LogEntry, RunSummary, SourceSummary, Stats};
use crate::profile::Profile;
use crate::settings::Settings;

const JOB_COLUMNS: &str = "id, source, external_id, company, title, location, remote, salary, url, \
     description, posted_at, first_seen_at, last_seen_at, score, match_data, status, \
     filter_reason, applied_at, notes, filter_reasons, origin, agent";

pub struct Db {
    conn: Mutex<Connection>,
    path: PathBuf,
}

/// One row produced by a rescore pass (see `Db::apply_rescore`).
pub struct RescoreRow {
    pub id: String,
    pub score: f32,
    pub match_data: String,
    pub status: String,
    pub filter_reason: Option<String>,
    pub filter_reasons: Vec<String>,
}

/// Lightweight row for chunked rescoring: no match_data, filters or notes.
pub struct RescoreJob {
    pub id: String,
    pub source: String,
    pub external_id: String,
    pub company: String,
    pub title: String,
    pub location: Option<String>,
    pub remote: Option<bool>,
    pub salary: Option<String>,
    pub url: String,
    pub description: Option<String>,
    pub posted_at: Option<String>,
    pub status: String,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> AppResult<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = Connection::open(&path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Word-boundary matching for blocked keywords, mirroring score::apply_filters
        // (a plain LIKE '%java%' would also hide "JavaScript").
        conn.create_scalar_function(
            "contains_phrase",
            2,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let haystack: String = ctx.get(0)?;
                let needle: String = ctx.get(1)?;
                Ok(crate::text::contains_phrase(&haystack, &needle))
            },
        )?;
        let db = Self {
            conn: Mutex::new(conn),
            path,
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError("banco de dados travado".into()))
    }

    fn migrate(&self) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS profile (
                id         INTEGER PRIMARY KEY CHECK (id = 1),
                data       TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS jobs (
                id            TEXT PRIMARY KEY,
                source        TEXT NOT NULL,
                external_id   TEXT NOT NULL,
                company       TEXT NOT NULL,
                title         TEXT NOT NULL,
                location      TEXT,
                remote        INTEGER,
                salary        TEXT,
                url           TEXT NOT NULL,
                description   TEXT,
                posted_at     TEXT,
                first_seen_at TEXT NOT NULL,
                last_seen_at  TEXT NOT NULL,
                score         REAL NOT NULL DEFAULT 0,
                match_data    TEXT,
                status        TEXT NOT NULL DEFAULT 'new',
                filter_reason TEXT,
                filter_reasons TEXT,
                applied_at    TEXT,
                notes         TEXT,
                origin        TEXT,
                agent         TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_jobs_score ON jobs(score DESC);
            CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status);
            CREATE INDEX IF NOT EXISTS idx_jobs_seen ON jobs(last_seen_at DESC);
            CREATE INDEX IF NOT EXISTS idx_jobs_company_title
                ON jobs(company COLLATE NOCASE, title COLLATE NOCASE);

            CREATE TABLE IF NOT EXISTS logs (
                id      INTEGER PRIMARY KEY AUTOINCREMENT,
                ts      TEXT NOT NULL,
                level   TEXT NOT NULL,
                scope   TEXT NOT NULL,
                message TEXT NOT NULL,
                meta    TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_logs_id ON logs(id DESC);

            CREATE TABLE IF NOT EXISTS worker_runs (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                trigger     TEXT NOT NULL,
                started_at  TEXT NOT NULL,
                finished_at TEXT,
                status      TEXT NOT NULL,
                summary     TEXT
            );

            CREATE TABLE IF NOT EXISTS agent_events (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                ts         TEXT NOT NULL,
                kind       TEXT NOT NULL,
                origin     TEXT,
                job_id     TEXT,
                inserted   INTEGER NOT NULL DEFAULT 0,
                updated    INTEGER NOT NULL DEFAULT 0,
                duplicates INTEGER NOT NULL DEFAULT 0,
                rejected   INTEGER NOT NULL DEFAULT 0,
                seen_at    TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_agent_events_pending
                ON agent_events(seen_at) WHERE seen_at IS NULL;
            "#,
        )?;
        drop(conn);
        self.ensure_log_columns()?;
        self.ensure_job_columns()?;
        self.ensure_agent_event_columns()?;
        Ok(())
    }

    /// Agent events gained a job reference for applied-job notifications.
    fn ensure_agent_event_columns(&self) -> AppResult<()> {
        let conn = self.lock()?;
        let existing: Vec<String> = conn
            .prepare("PRAGMA table_info(agent_events)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !existing.iter().any(|column| column == "job_id") {
            conn.execute("ALTER TABLE agent_events ADD COLUMN job_id TEXT", [])?;
        }
        Ok(())
    }

    /// Jobs gained a multi-reason filter field after the first release.
    fn ensure_job_columns(&self) -> AppResult<()> {
        let conn = self.lock()?;
        let existing: Vec<String> = conn
            .prepare("PRAGMA table_info(jobs)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !existing.iter().any(|column| column == "filter_reasons") {
            conn.execute("ALTER TABLE jobs ADD COLUMN filter_reasons TEXT", [])?;
        }
        if !existing.iter().any(|column| column == "origin") {
            conn.execute("ALTER TABLE jobs ADD COLUMN origin TEXT", [])?;
        }
        if !existing.iter().any(|column| column == "agent") {
            conn.execute("ALTER TABLE jobs ADD COLUMN agent TEXT", [])?;
        }
        drop(conn);
        self.backfill_agent_jobs()?;
        Ok(())
    }

    /// Agent jobs stored before `origin`/`agent` existed get labelled from
    /// their URL (LinkedIn, Gupy, a company domain) and from the client that
    /// was in use when the feature shipped (OpenCode).
    fn backfill_agent_jobs(&self) -> AppResult<()> {
        let conn = self.lock()?;
        let rows: Vec<(String, String)> = {
            let mut stmt = conn.prepare(
                "SELECT id, url FROM jobs
                 WHERE source = 'agent' AND (origin IS NULL OR origin = '')",
            )?;
            let mapped = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, url) in rows {
            if let Some(origin) = crate::url_guard::infer_origin(&url) {
                conn.execute(
                    "UPDATE jobs SET origin = ?2 WHERE id = ?1",
                    params![id, origin],
                )?;
            }
        }
        conn.execute(
            "UPDATE jobs SET agent = 'opencode'
             WHERE source = 'agent' AND (agent IS NULL OR agent = '')",
            [],
        )?;
        Ok(())
    }

    /// Logs gained run grouping after the first release, so old databases need
    /// the new columns added in place.
    fn ensure_log_columns(&self) -> AppResult<()> {
        let conn = self.lock()?;
        let existing: Vec<String> = conn
            .prepare("PRAGMA table_info(logs)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        for (name, decl) in [
            ("run_id", "INTEGER"),
            ("error", "TEXT"),
            ("updated_at", "TEXT"),
        ] {
            if !existing.iter().any(|column| column == name) {
                conn.execute(&format!("ALTER TABLE logs ADD COLUMN {name} {decl}"), [])?;
            }
        }

        conn.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_logs_run_scope
             ON logs(run_id, scope) WHERE run_id IS NOT NULL;",
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------- settings

    pub fn get_settings(&self) -> AppResult<Settings> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|v| serde_json::from_str::<Settings>(&v).ok())
            .unwrap_or_default())
    }

    pub fn has_settings(&self) -> AppResult<bool> {
        let conn = self.lock()?;
        Ok(conn
            .query_row("SELECT 1 FROM settings WHERE key = 'settings'", [], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    /// Terms from the removed per-source lists, read from the raw JSON so the
    /// migration still sees keys the typed settings no longer deserialize.
    pub fn legacy_terms(&self) -> Vec<String> {
        let Ok(conn) = self.lock() else {
            return Vec::new();
        };
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let Some(json) =
            raw.and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok())
        else {
            return Vec::new();
        };
        let mut terms = Vec::new();
        let mut collect = |path: &str, active_path: &str| {
            let active = json
                .pointer(active_path)
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            if active {
                return;
            }
            if let Some(list) = json.pointer(path).and_then(|value| value.as_array()) {
                for term in list.iter().filter_map(|value| value.as_str()) {
                    terms.push(term.to_string());
                }
            }
        };
        collect("/sources/gupy_terms", "/sources/gupy_use_global");
        collect("/sources/wellfound_terms", "/sources/wellfound_use_global");
        collect("/search/terms_override", "/search/use_global_terms");
        terms
    }

    /// Small boolean flags stored alongside settings (used by one-off migrations).
    pub fn get_flag(&self, key: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![format!("flag.{key}")],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.as_deref() == Some("1"))
    }

    pub fn set_flag(&self, key: &str, value: bool) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![format!("flag.{key}"), if value { "1" } else { "0" }],
        )?;
        Ok(())
    }

    /// Free-form metadata (timestamps, cursors) stored next to the settings.
    pub fn get_meta(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![format!("meta.{key}")],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![format!("meta.{key}"), value],
        )?;
        Ok(())
    }

    /// Removes every `meta.<prefix>*` row. Used by the settings reset to drop
    /// source cooldowns without touching job history.
    pub fn clear_meta_prefix(&self, prefix: &str) -> AppResult<usize> {
        let conn = self.lock()?;
        let removed = conn.execute(
            "DELETE FROM settings WHERE key LIKE ?1",
            params![format!("meta.{prefix}%")],
        )?;
        Ok(removed)
    }

    pub fn save_settings(&self, settings: &Settings) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    // ----------------------------------------------------------------- profile

    pub fn get_profile(&self) -> AppResult<Option<Profile>> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row("SELECT data FROM profile WHERE id = 1", [], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|v| serde_json::from_str::<Profile>(&v).ok()))
    }

    pub fn save_profile(&self, profile: &Profile) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO profile (id, data, updated_at) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
            params![serde_json::to_string(profile)?, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn clear_profile(&self) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM profile", [])?;
        Ok(())
    }

    // -------------------------------------------------------------------- jobs

    fn upsert_job_on(conn: &Connection, job: &Job) -> AppResult<bool> {
        let exists: bool = conn
            .query_row("SELECT 1 FROM jobs WHERE id = ?1", params![job.id], |_| {
                Ok(())
            })
            .optional()?
            .is_some();

        if exists {
            conn.execute(
                "UPDATE jobs SET
                    company = ?2, title = ?3, location = ?4, remote = ?5, salary = ?6,
                    url = ?7, description = ?8, posted_at = ?9, last_seen_at = ?10,
                    score = ?11, match_data = ?12, filter_reason = ?13,
                    filter_reasons = ?14,
                    status = CASE WHEN status IN ('applied','dismissed','shortlisted')
                                  THEN status ELSE ?15 END,
                    origin = COALESCE(?16, origin),
                    agent = COALESCE(?17, agent)
                 WHERE id = ?1",
                params![
                    job.id,
                    job.company,
                    job.title,
                    job.location,
                    job.remote,
                    job.salary,
                    job.url,
                    job.description,
                    job.posted_at,
                    job.last_seen_at,
                    job.score,
                    job.match_data
                        .as_ref()
                        .map(serde_json::to_string)
                        .transpose()?,
                    job.filter_reason,
                    serde_json::to_string(&job.filter_reasons)?,
                    job.status,
                    job.origin,
                    job.agent,
                ],
            )?;
            Ok(false)
        } else {
            conn.execute(
                "INSERT INTO jobs (id, source, external_id, company, title, location, remote,
                    salary, url, description, posted_at, first_seen_at, last_seen_at, score,
                    match_data, status, filter_reason, filter_reasons, applied_at, notes, origin, agent)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
                params![
                    job.id,
                    job.source,
                    job.external_id,
                    job.company,
                    job.title,
                    job.location,
                    job.remote,
                    job.salary,
                    job.url,
                    job.description,
                    job.posted_at,
                    job.first_seen_at,
                    job.last_seen_at,
                    job.score,
                    job.match_data.as_ref().map(serde_json::to_string).transpose()?,
                    job.status,
                    job.filter_reason,
                    serde_json::to_string(&job.filter_reasons)?,
                    job.applied_at,
                    job.notes,
                    job.origin,
                    job.agent,
                ],
            )?;
            Ok(true)
        }
    }

    pub fn upsert_job(&self, job: &Job) -> AppResult<bool> {
        let conn = self.lock()?;
        Self::upsert_job_on(&conn, job)
    }

    /// Insert/update a whole source pack in one transaction. Returns one
    /// `inserted` flag per job, in the same order.
    pub fn upsert_jobs(&self, jobs: &[Job]) -> AppResult<Vec<bool>> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut flags = Vec::with_capacity(jobs.len());
        for job in jobs {
            flags.push(Self::upsert_job_on(&tx, job)?);
        }
        tx.commit()?;
        Ok(flags)
    }

    /// Finds a stored row with the same company/title (case-insensitive), used
    /// to deduplicate the same role arriving from different sources/cycles.
    pub fn find_job_id_by_company_title(
        &self,
        company: &str,
        title: &str,
    ) -> AppResult<Option<String>> {
        let conn = self.lock()?;
        let id: Option<String> = conn
            .query_row(
                "SELECT id FROM jobs
                 WHERE company = ?1 COLLATE NOCASE AND title = ?2 COLLATE NOCASE
                 LIMIT 1",
                params![company.trim(), title.trim()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(id)
    }

    /// Fills null/empty fields on an existing duplicate without overwriting
    /// data that the first source already provided.
    pub fn merge_job_details(
        &self,
        id: &str,
        location: Option<&str>,
        salary: Option<&str>,
        description: Option<&str>,
    ) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE jobs SET
                location = COALESCE(NULLIF(location, ''), ?2),
                salary = COALESCE(NULLIF(salary, ''), ?3),
                description = CASE
                    WHEN description IS NULL OR description = '' THEN ?4
                    ELSE description
                END
             WHERE id = ?1",
            params![id, location, salary, description],
        )?;
        Ok(())
    }

    /// WHERE clause shared by `list_jobs` and `count_jobs` (keeps pagination
    /// and the view counter in sync).
    fn jobs_filter(query: &JobsQuery) -> (String, Vec<Value>) {
        let mut sql = String::from(" WHERE 1 = 1");
        let mut args: Vec<Value> = Vec::new();

        if let Some(status) = query
            .status
            .as_ref()
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        {
            if status.eq_ignore_ascii_case("active") {
                sql.push_str(" AND status IN ('new', 'shortlisted', 'applied')");
            } else {
                sql.push_str(" AND status = ?");
                args.push(Value::Text(status.clone()));
            }
        }
        if let Some(min) = query.min_score {
            sql.push_str(" AND score >= ?");
            args.push(Value::Real(min as f64));
        }
        if let Some(search) = query.search.as_ref().map(|s| s.trim().to_lowercase())
            && !search.is_empty()
        {
            sql.push_str(
                    " AND (lower(title) LIKE ? OR lower(company) LIKE ? OR lower(coalesce(description,'')) LIKE ?)",
                );
            let like = format!("%{search}%");
            args.push(Value::Text(like.clone()));
            args.push(Value::Text(like.clone()));
            args.push(Value::Text(like));
        }

        if let Some(blocked) = query
            .blocked_keywords
            .as_ref()
            .filter(|list| !list.is_empty())
        {
            for keyword in blocked {
                let keyword = keyword.trim();
                if keyword.is_empty() {
                    continue;
                }
                sql.push_str(
                    " AND NOT contains_phrase(title, ?) \
                     AND NOT contains_phrase(coalesce(description,''), ?)",
                );
                args.push(Value::Text(keyword.to_string()));
                args.push(Value::Text(keyword.to_string()));
            }
        }

        if let Some(sources) = query.sources.as_ref().filter(|s| !s.is_empty()) {
            // `web` is the discovery pseudo-source: selecting it shows every
            // company board plus the jobs found through search.
            let mut clauses = Vec::new();
            for source in sources {
                if source.eq_ignore_ascii_case("web") {
                    clauses.push(
                        "source IN ('web','lever','ashby','greenhouse','workable')".to_string(),
                    );
                } else {
                    clauses.push("source = ?".to_string());
                    args.push(Value::Text(source.clone()));
                }
            }
            sql.push_str(&format!(" AND ({})", clauses.join(" OR ")));
        }

        if query.remote_only == Some(true) {
            sql.push_str(" AND remote = 1");
        }

        if let Some(min) = query.min_coverage {
            sql.push_str(" AND CAST(json_extract(match_data, '$.coverage') AS REAL) >= ?");
            args.push(Value::Real(min as f64));
        }
        if let Some(max) = query.max_gaps {
            sql.push_str(" AND json_array_length(json_extract(match_data, '$.gap_skills')) <= ?");
            args.push(Value::Integer(max));
        }
        if let Some(since) = query.new_since.as_ref().filter(|s| !s.is_empty()) {
            sql.push_str(" AND julianday(first_seen_at) > julianday(?)");
            args.push(Value::Text(since.clone()));
        }

        if let Some(days) = query.days.filter(|d| *d > 0) {
            // posted_at is RFC 3339 (may carry an offset), so compare via julianday.
            sql.push_str(
                " AND julianday(coalesce(posted_at, first_seen_at)) >= julianday('now', ?)",
            );
            args.push(Value::Text(format!("-{days} days")));
        }

        (sql, args)
    }

    pub fn list_jobs(&self, query: &JobsQuery) -> AppResult<Vec<Job>> {
        let conn = self.lock()?;
        let (filter, mut args) = Self::jobs_filter(query);
        let mut sql = format!("SELECT {JOB_COLUMNS} FROM jobs{filter}");

        // `id` keeps pagination stable when score/last_seen_at are tied.
        sql.push_str(match query.sort.as_deref() {
            Some("newest") => {
                " ORDER BY julianday(coalesce(posted_at, first_seen_at)) DESC, id ASC"
            }
            Some("oldest") => " ORDER BY julianday(coalesce(posted_at, first_seen_at)) ASC, id ASC",
            Some("score_asc") => " ORDER BY score ASC, last_seen_at DESC, id ASC",
            Some("coverage") => {
                " ORDER BY CAST(json_extract(match_data, '$.coverage') AS REAL) DESC, \
                  json_array_length(json_extract(match_data, '$.gap_skills')) ASC, id ASC"
            }
            Some("score") | Some("score_desc") | None => {
                " ORDER BY score DESC, last_seen_at DESC, id ASC"
            }
            Some(_) => " ORDER BY score DESC, last_seen_at DESC, id ASC",
        });

        let limit = query.limit.unwrap_or(50).clamp(1, 2000);
        let offset = query.offset.unwrap_or(0);
        sql.push_str(" LIMIT ? OFFSET ?");
        args.push(Value::Integer(limit as i64));
        args.push(Value::Integer(offset as i64));

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(args.iter()), row_to_job)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn count_jobs(&self, query: &JobsQuery) -> AppResult<i64> {
        let conn = self.lock()?;
        let (filter, args) = Self::jobs_filter(query);
        Ok(conn.query_row(
            &format!("SELECT COUNT(*) FROM jobs{filter}"),
            params_from_iter(args.iter()),
            |row| row.get(0),
        )?)
    }

    pub fn get_job(&self, id: &str) -> AppResult<Option<Job>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!("SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1"))?;
        Ok(stmt.query_row(params![id], row_to_job).optional()?)
    }

    pub fn set_job_status(&self, id: &str, status: &str) -> AppResult<()> {
        let conn = self.lock()?;
        let applied_at = if status == "applied" {
            Some(Utc::now().to_rfc3339())
        } else {
            None
        };
        conn.execute(
            "UPDATE jobs SET status = ?2, applied_at = COALESCE(?3, applied_at) WHERE id = ?1",
            params![id, status, applied_at],
        )?;
        Ok(())
    }

    /// Replaces (or clears) the note attached to a job. Returns false if the job does not exist.
    pub fn set_job_note(&self, id: &str, note: Option<&str>) -> AppResult<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE jobs SET notes = ?2 WHERE id = ?1",
            params![id, note],
        )?;
        Ok(changed > 0)
    }

    /// Records the MCP client that inserted an agent job. The first agent wins.
    pub fn set_job_agent_if_missing(&self, id: &str, agent: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE jobs SET agent = ?2
             WHERE id = ?1 AND source = 'agent' AND (agent IS NULL OR agent = '')",
            params![id, agent],
        )?;
        Ok(changed > 0)
    }

    /// Job count per source, used by the MCP `list_sources` tool.
    pub fn source_counts(&self) -> AppResult<Vec<(String, i64)>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT source, COUNT(*) FROM jobs
             GROUP BY source
             ORDER BY COUNT(*) DESC, source ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Keyset-paginated rows for rescoring. Keeps memory bounded and selects
    /// only the columns the scorer/filter needs.
    pub fn jobs_for_rescore_page(
        &self,
        after_id: Option<&str>,
        limit: u32,
    ) -> AppResult<Vec<RescoreJob>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, source, external_id, company, title, location, remote, salary, url,
                    description, posted_at, status
             FROM jobs
             WHERE (?1 IS NULL OR id > ?1)
             ORDER BY id
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![after_id, limit], |row| {
            Ok(RescoreJob {
                id: row.get(0)?,
                source: row.get(1)?,
                external_id: row.get(2)?,
                company: row.get(3)?,
                title: row.get(4)?,
                location: row.get(5)?,
                remote: row.get(6)?,
                salary: row.get(7)?,
                url: row.get(8)?,
                description: row.get(9)?,
                posted_at: row.get(10)?,
                status: row.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Bulk update of score/filter results in a single transaction.
    /// Individual upserts were the bottleneck when toggling a filter.
    pub fn apply_rescore(&self, rows: &[RescoreRow]) -> AppResult<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "UPDATE jobs SET score = ?2, match_data = ?3, status = ?4, filter_reason = ?5,
                    filter_reasons = ?6
                 WHERE id = ?1",
            )?;
            for row in rows {
                stmt.execute(params![
                    row.id,
                    row.score,
                    row.match_data,
                    row.status,
                    row.filter_reason,
                    serde_json::to_string(&row.filter_reasons)?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn count_all_jobs(&self) -> AppResult<i64> {
        let conn = self.lock()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get(0))?)
    }

    pub fn stats(&self) -> AppResult<Stats> {
        let conn = self.lock()?;
        let mut s = Stats::default();
        conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(status = 'new'), 0),
                    COALESCE(SUM(status = 'filtered_out'), 0),
                    COALESCE(SUM(status = 'shortlisted'), 0),
                    COALESCE(SUM(status = 'applied'), 0),
                    COALESCE(SUM(status = 'dismissed'), 0),
                    COALESCE(AVG(CASE WHEN status NOT IN ('filtered_out', 'dismissed') THEN score END), 0),
                    COALESCE(MAX(score), 0),
                    COALESCE(SUM(last_seen_at >= datetime('now', '-1 day')), 0)
             FROM jobs",
            [],
            |r| {
                s.total = r.get(0)?;
                s.new = r.get(1)?;
                s.filtered_out = r.get(2)?;
                s.shortlisted = r.get(3)?;
                s.applied = r.get(4)?;
                s.dismissed = r.get(5)?;
                s.avg_score = r.get::<_, f64>(6)? as f32;
                s.best_score = r.get::<_, f64>(7)? as f32;
                s.last_24h = r.get(8)?;
                Ok(())
            },
        )?;

        let mut stmt = conn.prepare(
            "SELECT COALESCE(filter_reason, ''), COUNT(*)
             FROM jobs WHERE status = 'filtered_out'
             GROUP BY filter_reason",
        )?;
        let reasons = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for row in reasons {
            let (reason, count) = row?;
            if reason.starts_with("location not in") {
                s.filtered_location += count;
            } else if reason.starts_with("remote only") {
                s.filtered_remote += count;
            } else if reason.starts_with("blocked title") {
                s.filtered_title += count;
            } else if reason.starts_with("blocked keyword")
                || reason.starts_with("missing a required keyword")
            {
                s.filtered_keywords += count;
            } else if reason.starts_with("score ") {
                s.filtered_score += count;
            } else {
                s.filtered_other += count;
            }
        }

        Ok(s)
    }

    // -------------------------------------------------------------------- logs

    fn log_by_id(&self, conn: &Connection, id: i64) -> AppResult<Option<LogEntry>> {
        let mut stmt = conn.prepare(
            "SELECT id, ts, level, scope, message, meta, run_id, error, updated_at
             FROM logs WHERE id = ?1",
        )?;
        Ok(stmt.query_row(params![id], row_to_log).optional()?)
    }

    pub fn insert_log(
        &self,
        level: &str,
        scope: &str,
        message: &str,
        meta: Option<&serde_json::Value>,
    ) -> AppResult<LogEntry> {
        let conn = self.lock()?;
        let ts = Utc::now().to_rfc3339();
        let meta_text = meta.map(serde_json::to_string).transpose()?;
        conn.execute(
            "INSERT INTO logs (ts, level, scope, message, meta, run_id, error, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, ?1)",
            params![ts, level, scope, message, meta_text],
        )?;
        let entry = self.log_by_id(&conn, conn.last_insert_rowid())?;
        entry.ok_or_else(|| AppError("log não encontrado".into()))
    }

    /// One line per (run, scope): creates it on first call and updates in place
    /// afterwards. Returns the persisted entry (with a stable id).
    pub fn upsert_run_log(
        &self,
        run_id: i64,
        level: &str,
        scope: &str,
        message: &str,
        error: Option<&str>,
    ) -> AppResult<LogEntry> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM logs WHERE run_id = ?1 AND scope = ?2",
                params![run_id, scope],
                |row| row.get(0),
            )
            .optional()?;

        let id = match existing {
            Some(id) => {
                conn.execute(
                    "UPDATE logs SET level = ?2, message = ?3, error = ?4, updated_at = ?5
                     WHERE id = ?1",
                    params![id, level, message, error, now],
                )?;
                id
            }
            None => {
                conn.execute(
                    "INSERT INTO logs (ts, level, scope, message, meta, run_id, error, updated_at)
                     VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?1)",
                    params![now, level, scope, message, run_id, error],
                )?;
                conn.last_insert_rowid()
            }
        };

        let entry = self.log_by_id(&conn, id)?;
        entry.ok_or_else(|| AppError("log não encontrado".into()))
    }

    pub fn list_logs(&self, limit: u32) -> AppResult<Vec<LogEntry>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, ts, level, scope, message, meta, run_id, error, updated_at
             FROM logs ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 5000)], row_to_log)?;
        let mut out = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        out.reverse();
        Ok(out)
    }

    pub fn count_logs(&self) -> AppResult<i64> {
        let conn = self.lock()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM logs", [], |r| r.get(0))?)
    }

    pub fn trim_logs(&self, keep: i64) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM logs WHERE id NOT IN (SELECT id FROM logs ORDER BY id DESC LIMIT ?1)",
            params![keep],
        )?;
        Ok(())
    }

    pub fn clear_logs(&self) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM logs", [])?;
        Ok(())
    }

    // ------------------------------------------------------------- agent events

    /// Records a write made by the MCP process so the running app can refresh
    /// the dashboard and notify the user.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_agent_event(
        &self,
        kind: &str,
        origin: Option<&str>,
        job_id: Option<&str>,
        inserted: u32,
        updated: u32,
        duplicates: u32,
        rejected: u32,
    ) -> AppResult<i64> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO agent_events
                (ts, kind, origin, job_id, inserted, updated, duplicates, rejected)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                Utc::now().to_rfc3339(),
                kind,
                origin,
                job_id,
                inserted,
                updated,
                duplicates,
                rejected
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn pending_agent_events(&self, limit: u32) -> AppResult<Vec<AgentEvent>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, ts, kind, origin, job_id, inserted, updated, duplicates, rejected
             FROM agent_events
             WHERE seen_at IS NULL
             ORDER BY id ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 500)], |row| {
            Ok(AgentEvent {
                id: row.get(0)?,
                ts: row.get(1)?,
                kind: row.get(2)?,
                origin: row.get(3)?,
                job_id: row.get(4)?,
                inserted: row.get(5)?,
                updated: row.get(6)?,
                duplicates: row.get(7)?,
                rejected: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn mark_agent_events_seen(&self, ids: &[i64]) -> AppResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE agent_events SET seen_at = ?2 WHERE id = ?1")?;
            let now = Utc::now().to_rfc3339();
            for id in ids {
                stmt.execute(params![id, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Danger zone: removes every stored job. Profile, settings and logs are kept.
    pub fn clear_jobs(&self) -> AppResult<i64> {
        let conn = self.lock()?;
        let removed = conn.execute("DELETE FROM jobs", [])?;
        Ok(removed as i64)
    }

    /// Permanently deletes one job. Used by the MCP `remove_job` tool.
    pub fn delete_job(&self, id: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        let removed = conn.execute("DELETE FROM jobs WHERE id = ?1", params![id])?;
        Ok(removed > 0)
    }

    /// Drops jobs that no longer match the search terms. Jobs with a manual
    /// status (applied/shortlisted/dismissed) are always preserved.
    pub fn purge_outside_search_terms(&self) -> AppResult<i64> {
        let conn = self.lock()?;
        let removed = conn.execute(
            "DELETE FROM jobs
             WHERE status NOT IN ('applied', 'dismissed', 'shortlisted')
               AND (filter_reason = ?1 OR filter_reasons LIKE ?2)",
            params![
                crate::score::OUTSIDE_SEARCH_TERMS,
                format!("%{}%", crate::score::OUTSIDE_SEARCH_TERMS)
            ],
        )?;
        Ok(removed as i64)
    }

    /// A run that was still "running" when the app died can never finish on its own.
    pub fn mark_stale_runs(&self) -> AppResult<u32> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE worker_runs SET status = 'interrupted', finished_at = ?1 WHERE status = 'running'",
            params![Utc::now().to_rfc3339()],
        )?;
        Ok(changed as u32)
    }

    // -------------------------------------------------------------------- runs
    pub fn start_run(&self, trigger: &str) -> AppResult<i64> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO worker_runs (trigger, started_at, status) VALUES (?1, ?2, 'running')",
            params![trigger, Utc::now().to_rfc3339()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn finish_run(&self, summary: &RunSummary) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE worker_runs SET finished_at = ?2, status = ?3, summary = ?4 WHERE id = ?1",
            params![
                summary.run_id,
                summary.finished_at,
                summary.status,
                serde_json::to_string(summary)?
            ],
        )?;
        Ok(())
    }

    pub fn latest_running_run(&self) -> AppResult<Option<i64>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                "SELECT id FROM worker_runs WHERE status = 'running' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// A cycle that returned an error never reached `finish_run`, so close the
    /// row here to keep the run history honest.
    pub fn fail_run(&self, run_id: i64, message: &str) -> AppResult<()> {
        let conn = self.lock()?;
        let (trigger, started_at): (String, String) = conn.query_row(
            "SELECT trigger, started_at FROM worker_runs WHERE id = ?1",
            params![run_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let finished_at = Utc::now().to_rfc3339();
        let summary = RunSummary {
            run_id,
            trigger,
            started_at,
            finished_at: Some(finished_at.clone()),
            status: "error".into(),
            errors: 1,
            sources: vec![SourceSummary {
                source: "worker".into(),
                ok: false,
                fetched: 0,
                error: Some(message.to_string()),
            }],
            ..Default::default()
        };
        conn.execute(
            "UPDATE worker_runs SET status = 'error', finished_at = ?2, summary = ?3 WHERE id = ?1",
            params![run_id, finished_at, serde_json::to_string(&summary)?],
        )?;
        Ok(())
    }

    pub fn list_runs(&self, limit: u32) -> AppResult<Vec<RunSummary>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT summary FROM worker_runs ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map(params![limit.clamp(1, 200)], |r| {
            let raw: Option<String> = r.get(0)?;
            Ok(raw.and_then(|s| serde_json::from_str::<RunSummary>(&s).ok()))
        })?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect())
    }
}

fn row_to_job(r: &Row<'_>) -> rusqlite::Result<Job> {
    let match_data: Option<String> = r.get(14)?;
    let filter_reasons: Option<String> = r.get(19)?;
    Ok(Job {
        id: r.get(0)?,
        source: r.get(1)?,
        origin: r.get(20)?,
        agent: r.get(21)?,
        external_id: r.get(2)?,
        company: r.get(3)?,
        title: r.get(4)?,
        location: r.get(5)?,
        remote: r.get(6)?,
        salary: r.get(7)?,
        url: r.get(8)?,
        description: r.get(9)?,
        posted_at: r.get(10)?,
        first_seen_at: r.get(11)?,
        last_seen_at: r.get(12)?,
        score: r.get::<_, f64>(13)? as f32,
        match_data: match_data.and_then(|m| serde_json::from_str(&m).ok()),
        status: r.get(15)?,
        filter_reason: r.get(16)?,
        filter_reasons: filter_reasons
            .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
            .unwrap_or_default(),
        applied_at: r.get(17)?,
        notes: r.get(18)?,
    })
}

fn row_to_log(row: &Row<'_>) -> rusqlite::Result<LogEntry> {
    let meta: Option<String> = row.get(5)?;
    Ok(LogEntry {
        id: row.get(0)?,
        ts: row.get(1)?,
        level: row.get(2)?,
        scope: row.get(3)?,
        message: row.get(4)?,
        meta: meta.and_then(|value| serde_json::from_str(&value).ok()),
        run_id: row.get(6)?,
        error: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> (Db, PathBuf) {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "project-apply-test-{tag}-{}-{:?}.sqlite3",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&path);
        (Db::open(&path).expect("open test db"), path)
    }

    fn cleanup(path: &Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn run_logs_keep_one_line_per_scope() {
        let (db, path) = temp_db("logs");
        let run = db.start_run("test").unwrap();
        let first = db
            .upsert_run_log(run, "running", "gupy:dev", "fetching...", None)
            .unwrap();
        let second = db
            .upsert_run_log(run, "ok", "gupy:dev", "10 job(s) read", None)
            .unwrap();

        assert_eq!(first.id, second.id, "same row is updated in place");
        assert_eq!(second.level, "ok");
        assert_eq!(db.list_logs(50).unwrap().len(), 1);

        // Another run writes its own line for the same scope.
        let other = db.start_run("test").unwrap();
        db.upsert_run_log(other, "ok", "gupy:dev", "3 job(s) read", None)
            .unwrap();
        assert_eq!(db.list_logs(50).unwrap().len(), 2);

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn failed_run_is_closed_with_an_error_summary() {
        let (db, path) = temp_db("runs");
        let run = db.start_run("manual").unwrap();
        assert_eq!(db.latest_running_run().unwrap(), Some(run));

        db.fail_run(run, "boom").unwrap();

        assert!(db.latest_running_run().unwrap().is_none());
        let runs = db.list_runs(10).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "error");
        assert!(runs[0].finished_at.is_some());
        assert_eq!(runs[0].sources[0].error.as_deref(), Some("boom"));

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn clear_jobs_keeps_profile_and_logs() {
        let (db, path) = temp_db("danger");
        db.insert_log("ok", "worker", "hello", None).unwrap();
        let removed = db.clear_jobs().unwrap();
        assert_eq!(removed, 0);
        assert_eq!(db.count_logs().unwrap(), 1);

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn backfills_agent_origin_from_url_on_open() {
        let (db, path) = temp_db("origin-backfill");
        let mut job = sample_job("agent-job", 5.0, true);
        job.source = "agent".into();
        job.url = "https://www.linkedin.com/jobs/view/1".into();
        job.origin = None;
        db.upsert_job(&job).unwrap();

        drop(db);
        let db = Db::open(&path).unwrap();
        let job = db.get_job("agent-job").unwrap().unwrap();
        assert_eq!(job.origin.as_deref(), Some("linkedin"));
        assert_eq!(job.agent.as_deref(), Some("opencode"));

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn agent_events_roundtrip_pending_and_seen() {
        let (db, path) = temp_db("agent-events");
        let id = db
            .insert_agent_event("jobs_upserted", Some("linkedin"), None, 3, 1, 2, 0)
            .unwrap();
        let pending = db.pending_agent_events(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, id);
        assert_eq!(pending[0].origin.as_deref(), Some("linkedin"));
        assert_eq!(pending[0].job_id, None);
        assert_eq!(pending[0].inserted, 3);

        db.mark_agent_events_seen(&[id]).unwrap();
        assert!(db.pending_agent_events(10).unwrap().is_empty());

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn purge_outside_terms_preserves_manual_statuses() {
        let (db, path) = temp_db("purge-outside");
        let mut outside = sample_job("outside", 1.0, true);
        outside.status = "filtered_out".into();
        outside.filter_reason = Some("outside search terms".into());
        outside.filter_reasons = vec!["outside search terms".into()];
        db.upsert_job(&outside).unwrap();

        let mut applied = sample_job("applied", 1.0, true);
        applied.status = "applied".into();
        applied.filter_reason = Some("outside search terms".into());
        applied.filter_reasons = vec!["outside search terms".into()];
        db.upsert_job(&applied).unwrap();

        db.upsert_job(&sample_job("kept", 5.0, true)).unwrap();

        let removed = db.purge_outside_search_terms().unwrap();
        assert_eq!(removed, 1);
        assert!(db.get_job("outside").unwrap().is_none());
        assert!(db.get_job("applied").unwrap().is_some());
        assert!(db.get_job("kept").unwrap().is_some());

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn company_title_dedupe_and_merge() {
        let (db, path) = temp_db("dedupe");
        let mut first = sample_job("first", 5.0, true);
        first.company = "Acme".into();
        first.title = "Engineer".into();
        first.description = None;
        first.salary = None;
        db.upsert_job(&first).unwrap();

        assert_eq!(
            db.find_job_id_by_company_title("acme", "engineer").unwrap(),
            Some("first".to_string())
        );

        db.merge_job_details("first", Some("Remote"), Some("$100k"), Some("Rust"))
            .unwrap();
        let merged = db.get_job("first").unwrap().unwrap();
        assert_eq!(merged.location.as_deref(), Some("Remote"));
        assert_eq!(merged.salary.as_deref(), Some("$100k"));
        assert_eq!(merged.description.as_deref(), Some("Rust"));

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn upsert_jobs_batches_and_reports_inserts() {
        let (db, path) = temp_db("batch-upsert");
        db.upsert_job(&sample_job("existing", 4.0, true)).unwrap();

        let flags = db
            .upsert_jobs(&[
                sample_job("new-a", 5.0, true),
                sample_job("existing", 6.0, true),
                sample_job("new-b", 7.0, true),
            ])
            .unwrap();
        assert_eq!(flags, vec![true, false, true]);
        assert_eq!(db.count_all_jobs().unwrap(), 3);
        assert_eq!(db.get_job("existing").unwrap().unwrap().score, 6.0);

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn jobs_for_rescore_page_paginates() {
        let (db, path) = temp_db("rescore-pages");
        for i in 0..5 {
            db.upsert_job(&sample_job(&format!("j{i}"), 5.0, true))
                .unwrap();
        }
        let mut seen = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let page = db.jobs_for_rescore_page(after.as_deref(), 2).unwrap();
            if page.is_empty() {
                break;
            }
            after = page.last().map(|job| job.id.clone());
            seen.extend(page.into_iter().map(|job| job.id));
        }
        seen.sort();
        assert_eq!(seen, vec!["j0", "j1", "j2", "j3", "j4"]);

        drop(db);
        cleanup(&path);
    }

    fn sample_job(id: &str, score: f32, remote: bool) -> Job {
        Job {
            id: id.into(),
            source: "test".into(),
            origin: None,
            agent: None,
            external_id: id.into(),
            company: "Acme".into(),
            title: format!("Engineer {id}"),
            location: Some("Remote".into()),
            remote: Some(remote),
            salary: None,
            url: "https://example.com".into(),
            description: Some("Rust and TypeScript".into()),
            posted_at: Some("2026-01-01T00:00:00Z".into()),
            first_seen_at: "2026-01-01T00:00:00Z".into(),
            last_seen_at: "2026-01-01T00:00:00Z".into(),
            score,
            match_data: None,
            status: "new".into(),
            filter_reason: None,
            filter_reasons: Vec::new(),
            applied_at: None,
            notes: None,
        }
    }

    #[test]
    fn pagination_is_stable_and_count_follows_filters() {
        let (db, path) = temp_db("paging");
        for i in 0..5 {
            db.upsert_job(&sample_job(&format!("j{i}"), i as f32, i % 2 == 0))
                .unwrap();
        }

        let page = |offset: u32| {
            db.list_jobs(&JobsQuery {
                sort: Some("score_desc".into()),
                limit: Some(2),
                offset: Some(offset),
                ..Default::default()
            })
            .unwrap()
        };
        let p0 = page(0);
        let p1 = page(2);
        let p2 = page(4);
        assert_eq!(p0.len(), 2);
        assert_eq!(p1.len(), 2);
        assert_eq!(p2.len(), 1);

        let ids: Vec<String> = p0
            .iter()
            .chain(p1.iter())
            .chain(p2.iter())
            .map(|job| job.id.clone())
            .collect();
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), 5, "no duplicates across pages: {ids:?}");
        assert!(p0[0].score >= p0[1].score);

        assert_eq!(db.count_jobs(&JobsQuery::default()).unwrap(), 5);
        assert_eq!(
            db.count_jobs(&JobsQuery {
                min_score: Some(3.0),
                ..Default::default()
            })
            .unwrap(),
            2
        );
        assert_eq!(
            db.count_jobs(&JobsQuery {
                remote_only: Some(true),
                ..Default::default()
            })
            .unwrap(),
            3
        );

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn blocked_keywords_exclude_title_and_description() {
        let (db, path) = temp_db("blocked");
        let mut php = sample_job("php", 5.0, true);
        php.title = "PHP Developer".into();
        php.description = Some("Laravel backend".into());
        db.upsert_job(&php).unwrap();

        let mut ok = sample_job("ok", 5.0, true);
        ok.description = Some("Rust and TypeScript".into());
        db.upsert_job(&ok).unwrap();

        let jobs = db
            .list_jobs(&JobsQuery {
                blocked_keywords: Some(vec!["PhP".into(), "laravel".into()]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, "ok");
        assert_eq!(db.count_jobs(&JobsQuery::default()).unwrap(), 2);

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn blocked_keywords_respect_word_boundaries() {
        let (db, path) = temp_db("blocked-boundary");
        let mut java = sample_job("java", 5.0, true);
        java.title = "Java Engineer".into();
        java.description = Some("Spring and Kafka".into());
        db.upsert_job(&java).unwrap();

        let mut js = sample_job("js", 5.0, true);
        js.title = "JavaScript Engineer".into();
        js.description = Some("Node and TypeScript".into());
        db.upsert_job(&js).unwrap();

        let jobs = db
            .list_jobs(&JobsQuery {
                blocked_keywords: Some(vec!["Java".into()]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, "js", "JavaScript is not Java");

        drop(db);
        cleanup(&path);
    }

    #[test]
    fn web_source_aggregates_company_boards() {
        let (db, path) = temp_db("web-sources");
        for (id, source) in [
            ("lever", "lever"),
            ("ashby", "ashby"),
            ("greenhouse", "greenhouse"),
            ("workable", "workable"),
            ("web", "web"),
            ("gupy", "gupy"),
            ("remoteok", "remoteok"),
        ] {
            let mut job = sample_job(id, 5.0, true);
            job.source = source.into();
            job.external_id = format!("{source}-{id}");
            db.upsert_job(&job).unwrap();
        }

        let web = db
            .list_jobs(&JobsQuery {
                sources: Some(vec!["web".into()]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(web.len(), 5, "web = every company board + discovery");

        let mixed = db
            .list_jobs(&JobsQuery {
                sources: Some(vec!["web".into(), "gupy".into()]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(mixed.len(), 6);

        drop(db);
        cleanup(&path);
    }
}
