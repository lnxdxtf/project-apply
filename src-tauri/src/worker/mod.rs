pub mod sources;
pub mod terms;

pub mod jsonld;
pub mod search;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::stream::StreamExt;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::models::{
    AgentJobsSummary, AppliedJob, Job, LogEntry, NormalizedJob, RunSummary, SourceLogEntry,
    SourceSummary, WorkerStatus,
};
use crate::score::{apply_filters, score_job};

pub struct WorkerManager {
    running: AtomicBool,
    pending_rescore: AtomicBool,
    last_run_at: Mutex<Option<String>>,
    last_summary: Mutex<Option<RunSummary>>,
}

impl Default for WorkerManager {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            pending_rescore: AtomicBool::new(false),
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

    /// Ask for a rescore after the current cycle. This avoids writing scores
    /// while the worker is still inserting with an older settings snapshot.
    pub fn request_rescore(&self) {
        self.pending_rescore.store(true, Ordering::SeqCst);
    }

    pub fn take_pending_rescore(&self) -> bool {
        self.pending_rescore.swap(false, Ordering::SeqCst)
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
            total_jobs: db.count_all_jobs().unwrap_or(0),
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
                run_id: None,
                error: None,
                updated_at: None,
            };
            let _ = app.emit("worker-log", &entry);
        }
    }
}

/// One line per (run, scope). Emitted with the same id so the UI replaces it
/// in place instead of appending a new line.
pub fn log_run(
    app: &AppHandle,
    db: &Db,
    run_id: i64,
    level: &str,
    scope: &str,
    message: impl Into<String>,
    error: Option<&str>,
) -> Option<LogEntry> {
    let message = message.into();
    match db.upsert_run_log(run_id, level, scope, &message, error) {
        Ok(entry) => {
            let _ = app.emit("worker-log", &entry);
            Some(entry)
        }
        Err(err) => {
            log(
                app,
                db,
                "error",
                "worker",
                format!("failed to write log: {err}"),
                None,
            );
            None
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

    let _ = app.emit("worker-status", ());
    let result = run_cycle_inner(&app, &state, &trigger).await;
    state.worker.running.store(false, Ordering::SeqCst);
    run_pending_rescore(&app, &state);

    if let Err(err) = &result {
        let message = err.to_string();
        // Close the open section so the UI never spins forever on a dead run.
        if let Ok(Some(run_id)) = state.db.latest_running_run() {
            let _ = state.db.fail_run(run_id, &message);
            log_run(
                &app,
                &state.db,
                run_id,
                "error",
                "worker",
                "run aborted",
                Some(&message),
            );
        }
        log(
            &app,
            &state.db,
            "error",
            "system",
            format!("worker cycle failed: {message}"),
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

    let planned = planned_sources(&settings);
    let header_scope = "worker";

    log_run(
        app,
        db,
        run_id,
        "running",
        header_scope,
        format!("run #{run_id} started · trigger {trigger}"),
        None,
    );

    let mut planned = planned;
    planned.retain(|(label, _)| match source_cooldown_until(db, label) {
        Some(until) => {
            log_run(
                app,
                db,
                run_id,
                "warn",
                label,
                format!("skipped - cooling down until {}", until.to_rfc3339()),
                None,
            );
            false
        }
        None => true,
    });

    if profile.is_none() {
        log(
            app,
            db,
            "warn",
            "system",
            "no resume imported: scoring stays neutral (5.0) until you import a PDF",
            None,
        );
    }

    if planned.is_empty() {
        log_run(
            app,
            db,
            run_id,
            "warn",
            "setup",
            "no sources enabled in settings",
            None,
        );
    }

    let client = sources::http_client()?;
    let limit = settings.schedule.max_jobs_per_source.max(1);

    // One line per source, created up-front so the UI can show it as running.
    for (label, _) in &planned {
        log_run(app, db, run_id, "running", label, "fetching…", None);
    }

    let mut summary = RunSummary {
        run_id,
        trigger: trigger.to_string(),
        started_at,
        status: "ok".into(),
        ..Default::default()
    };
    *lock(&state.worker.last_summary) = Some(summary.clone());

    let mut stream = futures::stream::iter(planned)
        .map(|(_, kind)| fetch_source(client.clone(), kind, limit))
        .buffer_unordered(8);

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut notifiable: Vec<Job> = Vec::new();

    while let Some((label, result)) = stream.next().await {
        match result {
            Ok(mut jobs) => {
                clear_source_cooldown(db, &label);
                let fetched = jobs.len() as u32;
                summary.fetched += fetched;
                log_run(
                    app,
                    db,
                    run_id,
                    "running",
                    &label,
                    format!("{fetched} job(s) read — saving…"),
                    None,
                );
                for job in jobs.iter_mut() {
                    job.collected_from = Some(label.clone());
                }

                let jobs = sources::dedupe(jobs);
                let mut inserted = 0u32;
                let mut updated = 0u32;
                let mut filtered = 0u32;
                let mut duplicates = 0u32;
                let mut ready: Vec<Job> = Vec::new();

                for job in jobs {
                    let key = (
                        job.company.trim().to_lowercase(),
                        sources::normalize_title(&job.title),
                    );
                    if !seen.insert(key) {
                        duplicates += 1;
                        continue;
                    }
                    match build_job(db, job, profile.as_ref(), &settings, false) {
                        Ok(BuildOutcome::Dropped) => filtered += 1,
                        Ok(BuildOutcome::Duplicate { .. }) => updated += 1,
                        Ok(BuildOutcome::Ready(job)) => ready.push(*job),
                        Err(err) => {
                            summary.errors += 1;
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

                if !ready.is_empty() {
                    let result = db.upsert_jobs(&ready);
                    match result {
                        Ok(flags) => {
                            for (job, is_new) in ready.into_iter().zip(flags) {
                                let is_filtered = job.status == "filtered_out";
                                if is_new {
                                    inserted += 1;
                                    if !is_filtered {
                                        notifiable.push(job);
                                    }
                                } else {
                                    updated += 1;
                                }
                                if is_filtered {
                                    filtered += 1;
                                }
                            }
                        }
                        Err(err) => {
                            summary.errors += ready.len() as u32;
                            log(
                                app,
                                db,
                                "error",
                                "worker",
                                format!("failed to save source batch: {err}"),
                                None,
                            );
                        }
                    }
                }

                summary.inserted += inserted;
                summary.updated += updated;
                summary.filtered_out += filtered;
                summary.sources.push(SourceSummary {
                    source: label.clone(),
                    ok: true,
                    fetched,
                    error: None,
                });

                let entry = SourceLogEntry {
                    source: label.clone(),
                    fetched,
                    inserted,
                    updated,
                    filtered,
                    ok: true,
                    error: None,
                    at: Utc::now().to_rfc3339(),
                };
                let _ = app.emit("worker-source", &entry);
                *lock(&state.worker.last_summary) = Some(summary.clone());
                let _ = app.emit("worker-progress", &summary);
                if inserted + updated > 0 {
                    let _ = app.emit("jobs-updated", ());
                }

                let mut parts = vec![format!("{fetched} job(s) read")];
                if inserted > 0 {
                    parts.push(format!("{inserted} discovered"));
                }
                if updated > 0 {
                    parts.push(format!("{updated} known"));
                }
                if filtered > 0 {
                    parts.push(format!("{filtered} filtered"));
                }
                log_run(app, db, run_id, "ok", &label, parts.join(" · "), None);

                if duplicates > 0 {
                    log_run(
                        app,
                        db,
                        run_id,
                        "ok",
                        "dedupe",
                        format!("{duplicates} duplicate posting(s) skipped across sources"),
                        None,
                    );
                }
            }
            Err(err) => {
                let limited = rate_limited(&err);
                if limited {
                    set_source_cooldown(db, &label);
                } else {
                    summary.errors += 1;
                }
                summary.sources.push(SourceSummary {
                    source: label.clone(),
                    ok: false,
                    fetched: 0,
                    error: Some(err.clone()),
                });
                let entry = SourceLogEntry {
                    source: label.clone(),
                    fetched: 0,
                    inserted: 0,
                    updated: 0,
                    filtered: 0,
                    ok: false,
                    error: Some(err.clone()),
                    at: Utc::now().to_rfc3339(),
                };
                let _ = app.emit("worker-source", &entry);
                *lock(&state.worker.last_summary) = Some(summary.clone());
                let _ = app.emit("worker-progress", &summary);
                log_run(
                    app,
                    db,
                    run_id,
                    if limited { "warn" } else { "error" },
                    &label,
                    if limited {
                        "source rate-limited - cooling down"
                    } else {
                        "source request failed"
                    },
                    Some(&err),
                );
            }
        }
    }

    let finished_at = Utc::now().to_rfc3339();
    summary.finished_at = Some(finished_at.clone());
    if summary.errors > 0 && summary.fetched == 0 {
        summary.status = "error".into();
    }

    db.finish_run(&summary)?;
    *lock(&state.worker.last_summary) = Some(summary.clone());
    *lock(&state.worker.last_run_at) = Some(finished_at);

    let failed: Vec<String> = summary
        .sources
        .iter()
        .filter(|source| !source.ok)
        .filter_map(|source| {
            source
                .error
                .clone()
                .map(|error| format!("{}: {error}", source.source))
        })
        .collect();
    let level = if summary.status == "error" || !failed.is_empty() {
        if summary.inserted == 0 && summary.fetched == 0 {
            "error"
        } else {
            "warn"
        }
    } else {
        "ok"
    };
    let failure_text = if failed.is_empty() {
        None
    } else {
        Some(failed.join(" · "))
    };

    log_run(
        app,
        db,
        run_id,
        level,
        header_scope,
        format!(
            "run #{run_id} finished · {} fetched · {} discovered · {} filtered · {} error(s)",
            summary.fetched, summary.inserted, summary.filtered_out, summary.errors
        ),
        failure_text.as_deref(),
    );

    send_notifications(app, db, &settings, &notifiable);

    let _ = app.emit("worker-run", &summary);
    let _ = app.emit("jobs-updated", ());
    Ok(())
}

enum SourceKind {
    Ashby(String),
    Greenhouse(String),
    Lever(String),
    Workable(String),
    Wellfound(Vec<String>),
    RemoteOk(Vec<String>),
    Remotive,
    WeWorkRemotely,
    Jobicy,
    Gupy(String),
    Programathor,
    Himalayas,
    Search(Box<crate::settings::Search>),
}

/// Sources that will run in this cycle, with the label used in the logs.
fn planned_sources(settings: &crate::settings::Settings) -> Vec<(String, SourceKind)> {
    let mut planned: Vec<(String, SourceKind)> = Vec::new();

    if settings.sources.ashby_enabled {
        for slug in &settings.sources.ashby {
            planned.push((format!("ashby:{slug}"), SourceKind::Ashby(slug.clone())));
        }
    }
    if settings.sources.greenhouse_enabled {
        for token in &settings.sources.greenhouse {
            planned.push((
                format!("greenhouse:{token}"),
                SourceKind::Greenhouse(token.clone()),
            ));
        }
    }
    if settings.sources.lever_enabled {
        for slug in &settings.sources.lever {
            let slug = slug.trim();
            if !slug.is_empty() {
                planned.push((format!("lever:{slug}"), SourceKind::Lever(slug.to_string())));
            }
        }
    }
    if settings.sources.workable_enabled {
        for slug in &settings.sources.workable {
            let slug = slug.trim();
            if !slug.is_empty() {
                planned.push((
                    format!("workable:{slug}"),
                    SourceKind::Workable(slug.to_string()),
                ));
            }
        }
    }
    if settings.sources.remoteok {
        planned.push((
            "remoteok".into(),
            SourceKind::RemoteOk(terms::for_remoteok(&settings.search.terms)),
        ));
    }
    if settings.sources.remotive {
        planned.push(("remotive".into(), SourceKind::Remotive));
    }
    if settings.sources.weworkremotely {
        planned.push(("weworkremotely".into(), SourceKind::WeWorkRemotely));
    }
    if settings.sources.jobicy {
        planned.push(("jobicy".into(), SourceKind::Jobicy));
    }
    if settings.sources.gupy {
        for term in terms::for_gupy(&settings.search.terms) {
            planned.push((format!("gupy:{term}"), SourceKind::Gupy(term)));
        }
    }
    if settings.sources.wellfound {
        let roles = terms::for_wellfound(&settings.search.terms);
        if !roles.is_empty() {
            planned.push(("wellfound".into(), SourceKind::Wellfound(roles)));
        }
    }
    if settings.sources.programathor {
        planned.push(("programathor".into(), SourceKind::Programathor));
    }
    if settings.sources.himalayas {
        planned.push(("himalayas".into(), SourceKind::Himalayas));
    }
    if settings.search.enabled && settings.search.run_with_worker {
        planned.push((
            "search:serpapi".into(),
            SourceKind::Search(Box::new(settings.search.clone())),
        ));
    }

    planned
}

/// Discovery-only run (SerpAPI), triggered manually from Settings.
/// Run a rescore that was requested while a cycle was in progress.
fn run_pending_rescore(app: &AppHandle, state: &Arc<AppState>) {
    if !state.worker.take_pending_rescore() {
        return;
    }
    let settings = state.db.get_settings().unwrap_or_default();
    let profile = state.db.get_profile().unwrap_or(None);
    match crate::commands::rescore_existing(&state.db, profile.as_ref(), &settings) {
        Ok(outcome) => {
            log(
                app,
                &state.db,
                "success",
                "worker",
                format!("{} after the cycle (queued request)", outcome.summary()),
                None,
            );
            let _ = app.emit("jobs-updated", ());
        }
        Err(err) => {
            log(
                app,
                &state.db,
                "error",
                "worker",
                format!("queued rescore failed: {err}"),
                None,
            );
        }
    }
}

pub async fn run_discovery(app: AppHandle, state: Arc<AppState>) -> AppResult<()> {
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
            "system",
            "a run is already in progress; ignoring the discovery trigger",
            None,
        );
        return Ok(());
    }

    let _ = app.emit("worker-status", ());
    let result = run_discovery_inner(&app, &state).await;
    state.worker.running.store(false, Ordering::SeqCst);
    run_pending_rescore(&app, &state);
    if let Err(err) = &result {
        let message = err.to_string();
        if let Ok(Some(run_id)) = state.db.latest_running_run() {
            let _ = state.db.fail_run(run_id, &message);
            log_run(
                &app,
                &state.db,
                run_id,
                "error",
                "worker",
                "discovery aborted",
                Some(&message),
            );
        }
        log(
            &app,
            &state.db,
            "error",
            "system",
            format!("discovery run failed: {message}"),
            None,
        );
    }
    let _ = app.emit("worker-status", ());
    result
}

async fn run_discovery_inner(app: &AppHandle, state: &Arc<AppState>) -> AppResult<()> {
    let db = &state.db;
    let settings = db.get_settings()?;
    let profile = db.get_profile()?;
    let scope = "search:serpapi";

    let run_id = db.start_run("discovery")?;
    let started_at = Utc::now().to_rfc3339();

    log_run(
        app,
        db,
        run_id,
        "running",
        "worker",
        format!("discovery run #{run_id} started"),
        None,
    );
    log_run(app, db, run_id, "running", scope, "querying SerpAPI…", None);

    let mut summary = RunSummary {
        run_id,
        trigger: "discovery".into(),
        started_at,
        status: "ok".into(),
        ..Default::default()
    };

    let client = sources::http_client()?;
    let mut notifiable: Vec<Job> = Vec::new();
    match search::discover(&client, &settings.search).await {
        Ok(jobs) => {
            let found = jobs.len() as u32;
            summary.fetched = found;
            for normalized in jobs {
                match persist_job(db, normalized, profile.as_ref(), &settings) {
                    Ok(PersistOutcome::Dropped) => summary.filtered_out += 1,
                    Ok(PersistOutcome::Duplicate) => summary.updated += 1,
                    Ok(PersistOutcome::Saved {
                        inserted,
                        filtered,
                        job,
                    }) => {
                        if inserted {
                            summary.inserted += 1;
                            if !filtered {
                                notifiable.push(*job);
                            }
                        } else {
                            summary.updated += 1;
                        }
                        if filtered {
                            summary.filtered_out += 1;
                        }
                    }
                    Err(_) => summary.errors += 1,
                }
                if summary.inserted.is_multiple_of(25) && summary.inserted > 0 {
                    *lock(&state.worker.last_summary) = Some(summary.clone());
                    let _ = app.emit("worker-progress", &summary);
                    let _ = app.emit("jobs-updated", ());
                }
            }
            log_run(
                app,
                db,
                run_id,
                if summary.errors > 0 { "warn" } else { "ok" },
                scope,
                format!(
                    "{} posting(s) extracted · {} discovered · {} filtered",
                    found, summary.inserted, summary.filtered_out
                ),
                None,
            );
            if let Some(key) = crate::keychain::serpapi_key()
                && let Ok((remaining, plan)) = search::serpapi_account(&client, &key).await
            {
                log_run(
                    app,
                    db,
                    run_id,
                    "ok",
                    scope,
                    format!(
                        "serpapi {} · {} search(es) left",
                        plan.unwrap_or_else(|| "plan".into()),
                        remaining
                            .map(|value| value.to_string())
                            .unwrap_or_else(|| "?".into())
                    ),
                    None,
                );
            }
        }
        Err(err) => {
            let message = err.to_string();
            summary.errors += 1;
            log_run(
                app,
                db,
                run_id,
                "error",
                scope,
                "discovery failed",
                Some(&message),
            );
        }
    }

    let finished_at = Utc::now().to_rfc3339();
    summary.finished_at = Some(finished_at.clone());
    summary.status = if summary.errors > 0 && summary.fetched == 0 {
        "error".into()
    } else {
        "ok".into()
    };
    db.finish_run(&summary)?;
    *lock(&state.worker.last_summary) = Some(summary.clone());
    *lock(&state.worker.last_run_at) = Some(finished_at);

    log_run(
        app,
        db,
        run_id,
        if summary.errors > 0 { "warn" } else { "ok" },
        "worker",
        format!(
            "discovery run #{run_id} finished · {} posting(s)",
            summary.fetched
        ),
        None,
    );

    send_notifications(app, db, &settings, &notifiable);

    let _ = app.emit("worker-run", &summary);
    let _ = app.emit("jobs-updated", ());
    Ok(())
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
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Greenhouse(token) => {
            let label = format!("greenhouse:{token}");
            let result = fetch_with_retry!(sources::fetch_greenhouse(&client, &token, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Lever(slug) => {
            let label = format!("lever:{slug}");
            let result = fetch_with_retry!(sources::fetch_lever(&client, &slug, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Workable(slug) => {
            let label = format!("workable:{slug}");
            let result = fetch_with_retry!(sources::fetch_workable(&client, &slug, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Wellfound(terms) => {
            let result =
                fetch_with_retry!(sources::fetch_wellfound(&client, &terms, limit.min(30)))
                    .map(sources::dedupe)
                    .map_err(|e| e.to_string());
            ("wellfound".to_string(), result)
        }
        SourceKind::RemoteOk(tags) => {
            let result = fetch_with_retry!(sources::fetch_remoteok(&client, &tags, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("remoteok".to_string(), result)
        }
        SourceKind::Remotive => {
            let result = fetch_with_retry!(sources::fetch_remotive(&client, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("remotive".to_string(), result)
        }
        SourceKind::WeWorkRemotely => {
            let result = fetch_with_retry!(sources::fetch_weworkremotely(&client, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("weworkremotely".to_string(), result)
        }
        SourceKind::Jobicy => {
            let result = fetch_with_retry!(sources::fetch_jobicy(&client, limit))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("jobicy".to_string(), result)
        }
        SourceKind::Gupy(term) => {
            let label = format!("gupy:{term}");
            let result = fetch_with_retry!(sources::fetch_gupy(&client, &term, limit.min(24)))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Programathor => {
            let result = fetch_with_retry!(sources::fetch_programathor(&client, limit.min(24)))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("programathor".to_string(), result)
        }
        SourceKind::Himalayas => {
            let result = fetch_with_retry!(sources::fetch_himalayas(&client, limit.min(100)))
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            ("himalayas".to_string(), result)
        }
        SourceKind::Search(config) => {
            let label = "search:serpapi".to_string();
            let result = search::discover(&client, &config)
                .await
                .map(sources::dedupe)
                .map_err(|e| e.to_string());
            (label, result)
        }
    }
}

const NOTIFICATION_WAV: &[u8] = include_bytes!("../../assets/notification.wav");

/// Windows toasts only accept system sound names, so the custom WAV is played
/// by the app itself (async) whenever a notification is shown.
#[cfg(windows)]
fn play_notification_sound(app: &AppHandle) {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }

    let Ok(dir) = app.path().app_data_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("notification.wav");
    if !path.exists() && std::fs::write(&path, NOTIFICATION_WAV).is_err() {
        return;
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    const SND_ASYNC: u32 = 0x0001;
    const SND_FILENAME: u32 = 0x0002_0000;
    unsafe {
        PlaySoundW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_FILENAME,
        );
    }
}

#[cfg(not(windows))]
fn play_notification_sound(_app: &AppHandle) {}

pub fn send_test_notification(app: &AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app
        .notification()
        .builder()
        .title("Project Apply")
        .body("Notifications are working — this is the test sound.")
        .show();
    play_notification_sound(app);
}

const SOURCE_COOLDOWN_MINUTES: i64 = 45;

fn rate_limited(message: &str) -> bool {
    message.contains("HTTP 429")
        || message.contains("429 Too Many Requests")
        || message.contains("Too Many Requests")
}

fn source_cooldown_until(db: &Db, label: &str) -> Option<DateTime<Utc>> {
    let key = format!("source_cooldown.{label}");
    let raw = db.get_meta(&key).ok().flatten()?;
    let until = DateTime::parse_from_rfc3339(&raw).ok()?.with_timezone(&Utc);
    if until > Utc::now() {
        Some(until)
    } else {
        let _ = db.set_meta(&key, "");
        None
    }
}

fn set_source_cooldown(db: &Db, label: &str) -> Option<DateTime<Utc>> {
    let until = Utc::now() + chrono::Duration::minutes(SOURCE_COOLDOWN_MINUTES);
    db.set_meta(&format!("source_cooldown.{label}"), &until.to_rfc3339())
        .ok()?;
    Some(until)
}

fn clear_source_cooldown(db: &Db, label: &str) {
    let _ = db.set_meta(&format!("source_cooldown.{label}"), "");
}

fn send_notifications(
    app: &AppHandle,
    db: &Db,
    settings: &crate::settings::Settings,
    jobs: &[Job],
) {
    let config = &settings.notifications;
    if !config.enabled || jobs.is_empty() {
        return;
    }
    let mut hits: Vec<&Job> = jobs
        .iter()
        .filter(|job| {
            notification_match(
                job.score,
                job.match_data.as_ref().map(|data| data.coverage),
                config,
            )
        })
        .collect();
    if hits.is_empty() {
        return;
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let stored_date = db.get_meta("notify_date").ok().flatten();
    let stored_count = if stored_date.as_deref() == Some(today.as_str()) {
        db.get_meta("notify_count")
            .ok()
            .flatten()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0)
    } else {
        0
    };
    if daily_cap_hit(
        &today,
        stored_date.as_deref(),
        stored_count,
        config.max_per_day,
    ) {
        log(
            app,
            db,
            "info",
            "system",
            format!(
                "notification suppressed - daily cap reached ({}/{})",
                stored_count, config.max_per_day
            ),
            None,
        );
        return;
    }

    let total = hits.len();
    let mut body = hits
        .iter()
        .take(3)
        .map(|job| format!("{} · {} ({:.1})", job.company, job.title, job.score))
        .collect::<Vec<_>>()
        .join("\n");
    if total > 3 {
        body.push_str(&format!("\n+{} more", total - 3));
    }

    use tauri_plugin_notification::NotificationExt;
    match app
        .notification()
        .builder()
        .title(format!("{total} role(s) discovered"))
        .body(body)
        .show()
    {
        Ok(()) => {
            let _ = db.set_meta("notify_date", &today);
            let _ = db.set_meta("notify_count", &(stored_count + 1).to_string());
            play_notification_sound(app);
        }
        Err(err) => {
            log(
                app,
                db,
                "warn",
                "system",
                format!("notification failed: {err}"),
                None,
            );
        }
    }
}

/// Score and coverage are both required when a coverage gate is configured.
fn notification_match(
    score: f32,
    coverage: Option<f32>,
    config: &crate::settings::Notifications,
) -> bool {
    if score < config.min_score {
        return false;
    }
    if config.min_coverage_pct <= 0.0 {
        return true;
    }
    let min_coverage = (config.min_coverage_pct / 100.0).clamp(0.0, 1.0);
    coverage.unwrap_or(0.0) >= min_coverage
}

fn daily_cap_hit(today: &str, stored_date: Option<&str>, count: u32, max: u32) -> bool {
    max > 0 && stored_date == Some(today) && count >= max
}

enum PersistOutcome {
    Dropped,
    Duplicate,
    Saved {
        inserted: bool,
        filtered: bool,
        job: Box<Job>,
    },
}

enum BuildOutcome {
    Dropped,
    Duplicate { id: Option<String> },
    Ready(Box<Job>),
}

fn build_job(
    db: &Db,
    normalized: NormalizedJob,
    profile: Option<&crate::profile::Profile>,
    settings: &crate::settings::Settings,
    keep_filtered: bool,
) -> AppResult<BuildOutcome> {
    let breakdown = score_job(profile, &normalized, &settings.scoring);
    let mut reasons = apply_filters(&normalized, &settings.filters, &settings.search.terms);
    if breakdown.total < settings.filters.min_score {
        reasons.push(format!(
            "score {:.1} below the configured minimum ({:.1})",
            breakdown.total, settings.filters.min_score
        ));
    }
    if !keep_filtered
        && reasons
            .iter()
            .any(|reason| reason == crate::score::OUTSIDE_SEARCH_TERMS)
    {
        return Ok(BuildOutcome::Dropped);
    }
    let filtered = !reasons.is_empty();
    let status = if filtered { "filtered_out" } else { "new" };
    let filter_reason = reasons.first().cloned();

    let now = Utc::now().to_rfc3339();
    let origin = if normalized.source == "agent" {
        normalized.collected_from.clone()
    } else {
        None
    };
    let job = Job {
        id: sources::job_id(&normalized.source, &normalized.external_id),
        source: normalized.source.clone(),
        origin,
        agent: None,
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
        filter_reason,
        filter_reasons: reasons,
        applied_at: None,
        notes: None,
    };

    if let Some(existing) = db.find_job_id_by_company_title(&job.company, &job.title)?
        && existing != job.id
    {
        db.merge_job_details(
            &existing,
            job.location.as_deref(),
            job.salary.as_deref(),
            job.description.as_deref(),
        )?;
        return Ok(BuildOutcome::Duplicate { id: Some(existing) });
    }

    Ok(BuildOutcome::Ready(Box::new(job)))
}

/// Result of ingesting a job from an external agent (MCP `upsert_jobs`).
pub enum IngestOutcome {
    Inserted(Box<Job>),
    Updated(Box<Job>),
    Duplicate { id: Option<String> },
}

/// Ingests a job supplied by an external agent. Unlike the worker path,
/// postings outside the search terms are kept as `filtered_out` instead of
/// being dropped.
pub fn ingest_job(
    db: &Db,
    normalized: NormalizedJob,
    profile: Option<&crate::profile::Profile>,
    settings: &crate::settings::Settings,
) -> AppResult<IngestOutcome> {
    match build_job(db, normalized, profile, settings, true)? {
        BuildOutcome::Dropped => Err(AppError("job was dropped by filters".into())),
        BuildOutcome::Duplicate { id } => Ok(IngestOutcome::Duplicate { id }),
        BuildOutcome::Ready(job) => {
            let job = *job;
            let inserted = db.upsert_job(&job)?;
            if inserted {
                Ok(IngestOutcome::Inserted(Box::new(job)))
            } else {
                Ok(IngestOutcome::Updated(Box::new(job)))
            }
        }
    }
}

fn persist_job(
    db: &Db,
    normalized: NormalizedJob,
    profile: Option<&crate::profile::Profile>,
    settings: &crate::settings::Settings,
) -> AppResult<PersistOutcome> {
    match build_job(db, normalized, profile, settings, false)? {
        BuildOutcome::Dropped => Ok(PersistOutcome::Dropped),
        BuildOutcome::Duplicate { .. } => Ok(PersistOutcome::Duplicate),
        BuildOutcome::Ready(job) => {
            let filtered = job.status == "filtered_out";
            let inserted = db.upsert_job(&job)?;
            Ok(PersistOutcome::Saved {
                inserted,
                filtered,
                job,
            })
        }
    }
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

/// Drains writes made by the MCP process (`agent_events`) so the dashboard
/// refreshes without a manual reload and the user gets a notification.
pub fn spawn_agent_watcher(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let events = match state.db.pending_agent_events(200) {
                Ok(events) => events,
                Err(err) => {
                    eprintln!("agent watcher: {err}");
                    continue;
                }
            };
            if events.is_empty() {
                continue;
            }

            let ids: Vec<i64> = events.iter().map(|event| event.id).collect();
            let mut summary = AgentJobsSummary::default();
            let mut origins: Vec<String> = Vec::new();
            let mut applied: Vec<AppliedJob> = Vec::new();
            let mut applied_ids: HashSet<String> = HashSet::new();
            for event in &events {
                match event.kind.as_str() {
                    "jobs_upserted" => {
                        summary.inserted += event.inserted.max(0) as u32;
                        summary.updated += event.updated.max(0) as u32;
                        summary.duplicates += event.duplicates.max(0) as u32;
                        summary.rejected += event.rejected.max(0) as u32;
                        if let Some(origin) = event
                            .origin
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                        {
                            for part in origin.split(',') {
                                let part = part.trim();
                                if !part.is_empty()
                                    && !origins
                                        .iter()
                                        .any(|existing| existing.eq_ignore_ascii_case(part))
                                {
                                    origins.push(part.to_string());
                                }
                            }
                        }
                    }
                    "job_applied" => {
                        if let Some(job_id) = event.job_id.as_deref()
                            && applied_ids.insert(job_id.to_string())
                            && let Ok(Some(job)) = state.db.get_job(job_id)
                        {
                            applied.push(AppliedJob {
                                id: job.id,
                                title: job.title,
                                company: job.company,
                                origin: job.origin,
                                agent: job.agent,
                            });
                        }
                    }
                    _ => {}
                }
            }
            summary.origins = origins;

            let _ = app.emit("jobs-updated", ());
            let _ = app.emit("agent-jobs", &summary);
            if !applied.is_empty() {
                let _ = app.emit("agent-applied", &applied);
            }
            let _ = state.db.mark_agent_events_seen(&ids);

            let settings = state.db.get_settings().unwrap_or_default();
            if settings.mcp.notify {
                if summary.inserted > 0 {
                    send_agent_notification(&app, &summary);
                }
                if !applied.is_empty() {
                    send_applied_notification(&app, &applied);
                }
            }
        }
    });
}

fn send_applied_notification(app: &AppHandle, jobs: &[AppliedJob]) {
    use tauri_plugin_notification::NotificationExt;
    let title = if jobs.len() == 1 {
        "Application submitted".to_string()
    } else {
        format!("{} applications submitted", jobs.len())
    };
    let mut lines: Vec<String> = jobs
        .iter()
        .take(3)
        .map(|job| {
            let via = job
                .origin
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| format!(" ({value})"))
                .unwrap_or_default();
            let company = job.company.trim();
            if company.is_empty() {
                format!("{}{}", job.title.trim(), via)
            } else {
                format!("{} — {}{}", job.title.trim(), company, via)
            }
        })
        .collect();
    if jobs.len() > 3 {
        lines.push(format!("+{} more", jobs.len() - 3));
    }
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(lines.join("\n"))
        .show();
    play_notification_sound(app);
}

fn send_agent_notification(app: &AppHandle, summary: &AgentJobsSummary) {
    use tauri_plugin_notification::NotificationExt;
    let total = summary.inserted;
    let title = format!("Agent added {total} job(s)");
    let body = match summary.origins.as_slice() {
        [] => "Open Project Apply to review the new roles.".to_string(),
        [only] => format!("From {only}"),
        many => format!("From {}", many.join(", ")),
    };
    let _ = app.notification().builder().title(title).body(body).show();
    play_notification_sound(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(settings: &crate::settings::Settings) -> Vec<String> {
        planned_sources(settings)
            .into_iter()
            .map(|(label, _)| label)
            .collect()
    }

    #[test]
    fn gupy_toggle_disables_the_source() {
        let mut settings = crate::settings::Settings::default();
        settings.sources.gupy = false;
        assert!(
            !labels(&settings)
                .iter()
                .any(|label| label.starts_with("gupy:"))
        );

        settings.sources.gupy = true;
        assert!(
            labels(&settings)
                .iter()
                .any(|label| label.starts_with("gupy:"))
        );
    }

    #[test]
    fn ats_switches_disable_their_boards() {
        let mut settings = crate::settings::Settings::default();
        settings.sources.ashby_enabled = false;
        settings.sources.greenhouse_enabled = false;
        settings.sources.lever_enabled = false;
        settings.sources.workable_enabled = false;
        let active = labels(&settings);
        for prefix in ["ashby:", "greenhouse:", "lever:", "workable:"] {
            assert!(
                !active.iter().any(|label| label.starts_with(prefix)),
                "{prefix} still planned: {active:?}"
            );
        }

        settings.sources.ashby_enabled = true;
        assert!(
            labels(&settings)
                .iter()
                .any(|label| label.starts_with("ashby:"))
        );
    }

    #[test]
    fn coverage_gate_requires_both_when_configured() {
        let mut config = crate::settings::Notifications {
            enabled: true,
            min_score: 7.0,
            min_coverage_pct: 50.0,
            max_per_day: 6,
        };
        assert!(notification_match(7.5, Some(0.6), &config));
        assert!(!notification_match(7.5, Some(0.4), &config));
        assert!(!notification_match(6.9, Some(0.9), &config));

        config.min_coverage_pct = 0.0;
        assert!(notification_match(7.0, None, &config));
        assert!(!notification_match(6.9, None, &config));
    }

    #[test]
    fn daily_cap_only_counts_today() {
        assert!(daily_cap_hit("2026-12-11", Some("2026-12-11"), 6, 6));
        assert!(!daily_cap_hit("2026-12-11", Some("2026-12-11"), 5, 6));
        assert!(!daily_cap_hit("2026-12-11", Some("2026-12-10"), 6, 6));
        assert!(!daily_cap_hit("2026-12-11", Some("2026-12-11"), 99, 0));
    }

    #[test]
    fn recognizes_rate_limits() {
        assert!(rate_limited(
            "HTTP 429 Too Many Requests em https://programathor.com.br/jobs"
        ));
        assert!(!rate_limited("HTTP 500 Internal Server Error"));
    }

    #[test]
    fn source_cooldown_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "project-apply-cooldown-{}.sqlite3",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");

        assert!(source_cooldown_until(&db, "programathor").is_none());
        assert!(set_source_cooldown(&db, "programathor").is_some());
        assert!(source_cooldown_until(&db, "programathor").is_some());
        clear_source_cooldown(&db, "programathor");
        assert!(source_cooldown_until(&db, "programathor").is_none());

        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}
