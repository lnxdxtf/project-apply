pub mod sources;

pub mod jsonld;
pub mod search;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::future::join_all;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::AppState;
use crate::db::Db;
use crate::error::AppResult;
use crate::models::{Job, LogEntry, NormalizedJob, RunSummary, SourceSummary, WorkerStatus};
use crate::score::{apply_filters, score_job};

pub struct WorkerManager {
    running: AtomicBool,
    last_run_at: Mutex<Option<String>>,
    last_summary: Mutex<Option<RunSummary>>,
}

impl Default for WorkerManager {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            last_run_at: Mutex::new(None),
            last_summary: Mutex::new(None),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl WorkerManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn last_run_at(&self) -> Option<String> {
        lock(&self.last_run_at).clone()
    }

    pub fn last_summary(&self) -> Option<RunSummary> {
        lock(&self.last_summary).clone()
    }

    pub fn status(&self, db: &Db) -> WorkerStatus {
        WorkerStatus {
            running: self.is_running(),
            last_run_at: self.last_run_at(),
            last_summary: self.last_summary(),
            db_path: db.path().display().to_string(),
            total_jobs: db.count_jobs().unwrap_or(0),
            total_logs: db.count_logs().unwrap_or(0),
        }
    }
}

/// Persist a log line and stream it to the frontend.
pub fn log(
    app: &AppHandle,
    db: &Db,
    level: &str,
    scope: &str,
    message: impl Into<String>,
    meta: Option<Value>,
) {
    let message = message.into();
    match db.insert_log(level, scope, &message, meta.as_ref()) {
        Ok(entry) => {
            let _ = app.emit("worker-log", &entry);
        }
        Err(_) => {
            let entry = LogEntry {
                id: 0,
                ts: Utc::now().to_rfc3339(),
                level: level.to_string(),
                scope: scope.to_string(),
                message,
                meta,
            };
            let _ = app.emit("worker-log", &entry);
        }
    }
}

pub async fn run_cycle(app: AppHandle, state: Arc<AppState>, trigger: String) -> AppResult<()> {
    if state
        .worker
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        log(
            &app,
            &state.db,
            "warn",
            "worker",
            "a cycle is already running; ignoring this trigger",
            None,
        );
        return Ok(());
    }

    let result = run_cycle_inner(&app, &state, &trigger).await;
    state.worker.running.store(false, Ordering::SeqCst);

    if let Err(err) = &result {
        log(
            &app,
            &state.db,
            "error",
            "worker",
            format!("ciclo finalizado com erro: {err}"),
            None,
        );
    }
    let _ = app.emit("worker-status", ());
    result
}

async fn run_cycle_inner(app: &AppHandle, state: &Arc<AppState>, trigger: &str) -> AppResult<()> {
    let db = &state.db;
    let settings = db.get_settings()?;
    let profile = db.get_profile()?;
    let run_id = db.start_run(trigger)?;
    let started_at = Utc::now().to_rfc3339();

    log(
        app,
        db,
        "info",
        "worker",
        format!(
            "cycle #{run_id} started (trigger: {trigger}) — sources: {} ashby, {} greenhouse, remoteok={}",
            settings.sources.ashby.len(),
            settings.sources.greenhouse.len(),
            settings.sources.remoteok
        ),
        None,
    );

    if profile.is_none() {
        log(
            app,
            db,
            "warn",
            "worker",
            "no resume imported: scoring stays neutral (5.0) until you import a PDF",
            None,
        );
    }

    let client = sources::http_client()?;
    let limit = settings.schedule.max_jobs_per_source.max(1);
    let mut tasks = Vec::new();

    for slug in &settings.sources.ashby {
        tasks.push(fetch_source(
            client.clone(),
            SourceKind::Ashby(slug.clone()),
            limit,
        ));
    }

    for token in &settings.sources.greenhouse {
        tasks.push(fetch_source(
            client.clone(),
            SourceKind::Greenhouse(token.clone()),
            limit,
        ));
    }

    if settings.sources.remoteok {
        tasks.push(fetch_source(client.clone(), SourceKind::RemoteOk, limit));
    }

    for term in &settings.sources.gupy_terms {
        let term = term.trim();
        if term.is_empty() {
            continue;
        }
        tasks.push(fetch_source(
            client.clone(),
            SourceKind::Gupy(term.to_string()),
            limit,
        ));
    }

    if settings.sources.programathor {
        tasks.push(fetch_source(
            client.clone(),
            SourceKind::Programathor,
            limit,
        ));
    }

    if settings.sources.himalayas {
        tasks.push(fetch_source(client.clone(), SourceKind::Himalayas, limit));
    }

    if settings.search.enabled {
        tasks.push(fetch_source(
            client.clone(),
            SourceKind::Search(Box::new(settings.search.clone())),
            limit,
        ));
    }

    if tasks.is_empty() {
        log(
            app,
            db,
            "warn",
            "worker",
            "no sources enabled in settings",
            None,
        );
    }

    let mut summary = RunSummary {
        run_id,
        trigger: trigger.to_string(),
        started_at,
        status: "ok".into(),
        ..Default::default()
    };

    let results = join_all(tasks).await;

    let mut fetched_by_label: BTreeMap<String, u32> = BTreeMap::new();
    let mut all_jobs: Vec<NormalizedJob> = Vec::new();

    for (label, result) in results {
        match result {
            Ok(mut jobs) => {
                fetched_by_label.insert(label.clone(), jobs.len() as u32);
                summary.fetched += jobs.len() as u32;
                for job in jobs.iter_mut() {
                    job.collected_from = Some(label.clone());
                }
                all_jobs.extend(jobs);
            }
            Err(err) => {
                // A rate-limited discovery provider is expected, not a failure.
                let cooling = err.contains("cooling down");
                if !cooling {
                    summary.errors += 1;
                }
                summary.sources.push(SourceSummary {
                    source: label.clone(),
                    ok: false,
                    fetched: 0,
                    error: Some(err.clone()),
                });
                log(
                    app,
                    db,
                    if cooling { "warn" } else { "error" },
                    &label,
                    format!("source request failed: {err}"),
                    None,
                );
            }
        }
    }

    let before_dedupe = all_jobs.len();
    let jobs = sources::dedupe_all(all_jobs);
    if jobs.len() < before_dedupe {
        log(
            app,
            db,
            "info",
            "worker",
            format!(
                "{} duplicate posting(s) across sources or regions were merged",
                before_dedupe - jobs.len()
            ),
            None,
        );
    }

    let mut per_label: BTreeMap<String, (u32, u32, u32)> = BTreeMap::new();
    let mut highlights: Vec<(f32, String, String, String)> = Vec::new();
    let mut failed: u32 = 0;

    for normalized in jobs {
        let label = normalized
            .collected_from
            .clone()
            .unwrap_or_else(|| normalized.source.clone());
        match persist_job(db, normalized, profile.as_ref(), &settings) {
            Ok(outcome) => {
                let entry = per_label.entry(label).or_default();
                if outcome.filtered {
                    entry.2 += 1;
                }
                if outcome.inserted {
                    entry.0 += 1;
                    highlights.push((
                        outcome.job.score,
                        outcome.job.company.clone(),
                        outcome.job.title.clone(),
                        outcome.job.source.clone(),
                    ));
                } else {
                    entry.1 += 1;
                }
            }
            Err(err) => {
                failed += 1;
                log(
                    app,
                    db,
                    "error",
                    "worker",
                    format!("failed to save job: {err}"),
                    None,
                );
            }
        }
    }
    summary.errors += failed;

    for (label, fetched) in fetched_by_label.iter() {
        let (inserted, updated, filtered) = per_label.get(label).copied().unwrap_or((0, 0, 0));
        summary.inserted += inserted;
        summary.updated += updated;
        summary.filtered_out += filtered;
        summary.sources.push(SourceSummary {
            source: label.clone(),
            ok: true,
            fetched: *fetched,
            error: None,
        });

        let filtered_note = if filtered > 0 {
            format!(", {filtered} filtered")
        } else {
            String::new()
        };
        let (source_name, source_arg) = label
            .split_once(':')
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or((label.clone(), String::new()));
        log(
            app,
            db,
            "success",
            label,
            format!(
                "{fetched} job(s) read — {inserted} new, {updated} already known{filtered_note}"
            ),
            Some(serde_json::json!({
                "source": source_name,
                "board": source_arg,
                "fetched": fetched,
                "inserted": inserted,
                "updated": updated,
                "filtered": filtered,
            })),
        );
    }

    highlights.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (score, company, title, source) in highlights.iter().take(25) {
        log(
            app,
            db,
            "job",
            source,
            format!("new match {score:.1}/10 — {company} · {title}"),
            None,
        );
    }

    let finished_at = Utc::now().to_rfc3339();
    summary.finished_at = Some(finished_at.clone());
    if summary.errors > 0 && summary.fetched == 0 {
        summary.status = "error".into();
    }

    db.finish_run(&summary)?;
    *lock(&state.worker.last_summary) = Some(summary.clone());
    *lock(&state.worker.last_run_at) = Some(finished_at);

    log(
        app,
        db,
        if summary.status == "error" {
            "error"
        } else {
            "success"
        },
        "worker",
        format!(
            "cycle #{run_id} done: {} fetched, {} new, {} filtered, {} errors",
            summary.fetched, summary.inserted, summary.filtered_out, summary.errors
        ),
        Some(serde_json::to_value(&summary)?),
    );

    let _ = app.emit("worker-run", &summary);
    let _ = app.emit("jobs-updated", ());
    Ok(())
}

enum SourceKind {
    Ashby(String),
    Greenhouse(String),
    RemoteOk,
    Gupy(String),
    Programathor,
    Himalayas,
    Search(Box<crate::settings::Search>),
}

/// One retry with a short backoff: large board payloads occasionally fail to
/// decode when several sources are fetched in parallel.
macro_rules! fetch_with_retry {
    ($call:expr) => {{
        let mut result = $call.await;
        if result.is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            result = $call.await;
        }
        result
    }};
}

async fn fetch_source(
    client: reqwest::Client,
    kind: SourceKind,
    limit: u32,
) -> (String, Result<Vec<NormalizedJob>, String>) {
    match kind {
        SourceKind::Ashby(slug) => {
            let label = format!("ashby:{slug}");
            let result = fetch_with_retry!(sources::fetch_ashby(&client, &slug, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Greenhouse(token) => {
            let label = format!("greenhouse:{token}");
            let result = fetch_with_retry!(sources::fetch_greenhouse(&client, &token, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::RemoteOk => {
            let result = fetch_with_retry!(sources::fetch_remoteok(&client, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("remoteok".to_string(), result)
        }
        SourceKind::Gupy(term) => {
            let label = format!("gupy:{term}");
            let result = fetch_with_retry!(sources::fetch_gupy(&client, &term, limit.min(24)))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Programathor => {
            let result = fetch_with_retry!(sources::fetch_programathor(&client, limit.min(24)))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("programathor".to_string(), result)
        }
        SourceKind::Himalayas => {
            let result = fetch_with_retry!(sources::fetch_himalayas(&client, limit.min(100)))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("himalayas".to_string(), result)
        }
        SourceKind::Search(config) => {
            let result = search::discover(&client, &config)
                .await
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("search:ddg".to_string(), result)
        }
    }
}

struct PersistOutcome {
    inserted: bool,
    filtered: bool,
    job: Job,
}

fn persist_job(
    db: &Db,
    normalized: NormalizedJob,
    profile: Option<&crate::profile::Profile>,
    settings: &crate::settings::Settings,
) -> AppResult<PersistOutcome> {
    let breakdown = score_job(profile, &normalized);
    let mut reason = apply_filters(&normalized, &settings.filters);
    if reason.is_none() && breakdown.total < settings.filters.min_score {
        reason = Some(format!(
            "score {:.1} below the configured minimum ({:.1})",
            breakdown.total, settings.filters.min_score
        ));
    }
    let status = if reason.is_some() {
        "filtered_out"
    } else {
        "new"
    };
    let filtered = reason.is_some();

    let now = Utc::now().to_rfc3339();
    let job = Job {
        id: sources::job_id(&normalized.source, &normalized.external_id),
        source: normalized.source.clone(),
        external_id: normalized.external_id.clone(),
        company: normalized.company,
        title: normalized.title,
        location: normalized.location,
        remote: normalized.remote,
        salary: normalized.salary,
        url: normalized.url,
        description: normalized.description,
        posted_at: normalized.posted_at,
        first_seen_at: now.clone(),
        last_seen_at: now,
        score: breakdown.total,
        match_data: Some(breakdown),
        status: status.to_string(),
        filter_reason: reason,
        applied_at: None,
        notes: None,
    };

    let inserted = db.upsert_job(&job)?;
    Ok(PersistOutcome {
        inserted,
        filtered,
        job,
    })
}

pub fn spawn_scheduler(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        let settings = state.db.get_settings().unwrap_or_default();
        if settings.schedule.run_on_start {
            log(
                &app,
                &state.db,
                "info",
                "scheduler",
                "running the startup cycle (run_on_start)",
                None,
            );
            let _ = run_cycle(app.clone(), state.clone(), "startup".into()).await;
        }

        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let settings = match state.db.get_settings() {
                Ok(s) => s,
                Err(_) => continue,
            };
            let interval = settings.schedule.interval_minutes as i64;
            if interval <= 0 {
                continue;
            }
            let due = match state.worker.last_run_at() {
                None => true,
                Some(ts) => DateTime::parse_from_rfc3339(&ts)
                    .map(|t| (Utc::now() - t.with_timezone(&Utc)).num_minutes() >= interval)
                    .unwrap_or(true),
            };
            if due {
                let _ = run_cycle(app.clone(), state.clone(), "schedule".into()).await;
            }
        }
    });
}
