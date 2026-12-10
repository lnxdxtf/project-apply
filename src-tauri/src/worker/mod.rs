pub mod sources;
pub mod terms;

pub mod jsonld;
pub mod search;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::stream::{FuturesUnordered, StreamExt};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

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

    let result = run_cycle_inner(&app, &state, &trigger).await;
    state.worker.running.store(false, Ordering::SeqCst);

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

    let mut stream = FuturesUnordered::new();
    for (_, kind) in planned {
        stream.push(fetch_source(client.clone(), kind, limit));
    }

    let mut fetched_by_label: BTreeMap<String, u32> = BTreeMap::new();
    let mut all_jobs: Vec<NormalizedJob> = Vec::new();

    while let Some((label, result)) = stream.next().await {
        match result {
            Ok(mut jobs) => {
                let fetched = jobs.len() as u32;
                fetched_by_label.insert(label.clone(), fetched);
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
                log_run(
                    app,
                    db,
                    run_id,
                    if cooling { "warn" } else { "error" },
                    &label,
                    "source request failed",
                    Some(&err),
                );
            }
        }
    }

    let before_dedupe = all_jobs.len();
    let jobs = sources::dedupe_all(all_jobs);
    if jobs.len() < before_dedupe {
        log_run(
            app,
            db,
            run_id,
            "ok",
            "dedupe",
            format!(
                "{} duplicate posting(s) merged across sources",
                before_dedupe - jobs.len()
            ),
            None,
        );
    }

    let mut per_label: BTreeMap<String, (u32, u32, u32)> = BTreeMap::new();
    let mut failed: u32 = 0;
    let mut notifiable: Vec<Job> = Vec::new();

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
                    if !outcome.filtered {
                        notifiable.push(outcome.job);
                    }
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
        log_run(app, db, run_id, "ok", label, parts.join(" · "), None);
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

    for slug in &settings.sources.ashby {
        planned.push((format!("ashby:{slug}"), SourceKind::Ashby(slug.clone())));
    }
    for token in &settings.sources.greenhouse {
        planned.push((
            format!("greenhouse:{token}"),
            SourceKind::Greenhouse(token.clone()),
        ));
    }
    for slug in &settings.sources.lever {
        let slug = slug.trim();
        if !slug.is_empty() {
            planned.push((format!("lever:{slug}"), SourceKind::Lever(slug.to_string())));
        }
    }
    for slug in &settings.sources.workable {
        let slug = slug.trim();
        if !slug.is_empty() {
            planned.push((
                format!("workable:{slug}"),
                SourceKind::Workable(slug.to_string()),
            ));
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
            format!("search:{}", settings.search.provider),
            SourceKind::Search(Box::new(settings.search.clone())),
        ));
    }

    planned
}

/// Discovery-only run (DuckDuckGo or SerpAPI), triggered manually from Settings.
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

    let result = run_discovery_inner(&app, &state).await;
    state.worker.running.store(false, Ordering::SeqCst);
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
    let scope = if settings.search.provider == "serpapi" {
        "search:serpapi"
    } else {
        "search:ddg"
    };

    // A previous DDG block survives restarts: honour it before starting a run.
    if settings.search.provider == "duckduckgo" {
        if let Ok(Some(until)) = db.get_meta("search_cooldown_until") {
            if let Ok(parsed) = DateTime::parse_from_rfc3339(&until) {
                let timestamp = parsed.with_timezone(&Utc).timestamp();
                if timestamp > Utc::now().timestamp() {
                    search::restore_cooldown(timestamp);
                }
            }
        }
        if let Some(reason) = search::cooling_down() {
            log(
                app,
                db,
                "warn",
                scope,
                format!("discovery skipped — {reason}"),
                None,
            );
            return Ok(());
        }
    }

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
    log_run(
        app,
        db,
        run_id,
        "running",
        scope,
        if settings.search.provider == "serpapi" {
            "querying SerpAPI…"
        } else {
            "querying DuckDuckGo…"
        },
        None,
    );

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
            if settings.search.provider == "duckduckgo" {
                let _ = db.set_meta("search_cooldown_until", "");
            }
            let found = jobs.len() as u32;
            summary.fetched = found;
            for normalized in jobs {
                match persist_job(db, normalized, profile.as_ref(), &settings) {
                    Ok(outcome) => {
                        if outcome.inserted {
                            summary.inserted += 1;
                            if !outcome.filtered {
                                notifiable.push(outcome.job);
                            }
                        } else {
                            summary.updated += 1;
                        }
                        if outcome.filtered {
                            summary.filtered_out += 1;
                        }
                    }
                    Err(_) => summary.errors += 1,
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
            if settings.search.provider == "serpapi" {
                if let Some(key) = crate::keychain::serpapi_key() {
                    if let Ok((remaining, plan)) = search::serpapi_account(&client, &key).await {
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
            }
        }
        Err(err) => {
            let message = err.to_string();
            let cooling = message.contains("cooling down")
                || message.contains("on cooldown")
                || message.contains("blocked");
            if cooling && settings.search.provider == "duckduckgo" {
                let until = search::cooldown_until();
                if until > Utc::now().timestamp() {
                    if let Some(date) = DateTime::<Utc>::from_timestamp(until, 0) {
                        let _ = db.set_meta("search_cooldown_until", &date.to_rfc3339());
                    }
                }
            }
            if !cooling {
                summary.errors += 1;
            }
            log_run(
                app,
                db,
                run_id,
                if cooling { "warn" } else { "error" },
                scope,
                if cooling {
                    "discovery skipped — provider cooling down"
                } else {
                    "discovery failed"
                },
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
        SourceKind::Lever(slug) => {
            let label = format!("lever:{slug}");
            let result = fetch_with_retry!(sources::fetch_lever(&client, &slug, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Workable(slug) => {
            let label = format!("workable:{slug}");
            let result = fetch_with_retry!(sources::fetch_workable(&client, &slug, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            (label, result)
        }
        SourceKind::Wellfound(terms) => {
            let result =
                fetch_with_retry!(sources::fetch_wellfound(&client, &terms, limit.min(30)))
                    .map(|jobs| sources::dedupe(jobs))
                    .map_err(|e| e.to_string());
            ("wellfound".to_string(), result)
        }
        SourceKind::RemoteOk(tags) => {
            let result = fetch_with_retry!(sources::fetch_remoteok(&client, &tags, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("remoteok".to_string(), result)
        }
        SourceKind::Remotive => {
            let result = fetch_with_retry!(sources::fetch_remotive(&client, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("remotive".to_string(), result)
        }
        SourceKind::WeWorkRemotely => {
            let result = fetch_with_retry!(sources::fetch_weworkremotely(&client, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("weworkremotely".to_string(), result)
        }
        SourceKind::Jobicy => {
            let result = fetch_with_retry!(sources::fetch_jobicy(&client, limit))
                .map(|jobs| sources::dedupe(jobs))
                .map_err(|e| e.to_string());
            ("jobicy".to_string(), result)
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
            let label = format!("search:{}", config.provider);
            let result = search::discover(&client, &config)
                .await
                .map(|jobs| sources::dedupe(jobs))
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
    let min_coverage = (config.min_coverage_pct / 100.0).clamp(0.0, 1.0);
    let mut hits: Vec<&Job> = jobs
        .iter()
        .filter(|job| {
            job.score >= config.min_score
                || (config.min_coverage_pct > 0.0
                    && job
                        .match_data
                        .as_ref()
                        .map(|data| data.coverage)
                        .unwrap_or(0.0)
                        >= min_coverage)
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
    if let Err(err) = app
        .notification()
        .builder()
        .title(format!("{total} role(s) discovered"))
        .body(body)
        .show()
    {
        log(
            app,
            db,
            "warn",
            "system",
            format!("notification failed: {err}"),
            None,
        );
    }
    play_notification_sound(app);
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
    let breakdown = score_job(profile, &normalized, &settings.scoring);
    let mut reasons = apply_filters(&normalized, &settings.filters);
    if breakdown.total < settings.filters.min_score {
        reasons.push(format!(
            "score {:.1} below the configured minimum ({:.1})",
            breakdown.total, settings.filters.min_score
        ));
    }
    let filtered = !reasons.is_empty();
    let status = if filtered { "filtered_out" } else { "new" };
    let filter_reason = reasons.first().cloned();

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
        filter_reason,
        filter_reasons: reasons,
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
}
