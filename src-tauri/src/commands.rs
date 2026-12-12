use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::AppState;
use crate::error::{AppError, AppResult};
use crate::models::{Job, JobsQuery, LogEntry, NormalizedJob, RunSummary, Stats, WorkerStatus};
use crate::profile::{self, Profile};
use crate::score::{apply_filters, score_job};
use crate::settings::Settings;
use crate::worker;

// ------------------------------------------------------------------ jobs

#[tauri::command]
pub async fn get_jobs(
    state: State<'_, Arc<AppState>>,
    query: Option<JobsQuery>,
) -> AppResult<Vec<Job>> {
    state.db.list_jobs(&query.unwrap_or_default())
}

#[tauri::command]
pub async fn count_jobs(
    state: State<'_, Arc<AppState>>,
    query: Option<JobsQuery>,
) -> AppResult<i64> {
    state.db.count_jobs(&query.unwrap_or_default())
}

#[tauri::command]
pub async fn take_last_visit(state: State<'_, Arc<AppState>>) -> AppResult<Option<String>> {
    let previous = state.db.get_meta("last_visit_at")?;
    state
        .db
        .set_meta("last_visit_at", &Utc::now().to_rfc3339())?;
    Ok(previous)
}

#[tauri::command]
pub async fn mark_visit_seen(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.db.set_meta("last_visit_at", &Utc::now().to_rfc3339())
}

#[tauri::command]
pub async fn get_job(state: State<'_, Arc<AppState>>, id: String) -> AppResult<Option<Job>> {
    state.db.get_job(&id)
}

#[tauri::command]
pub async fn set_job_status(
    state: State<'_, Arc<AppState>>,
    id: String,
    status: String,
) -> AppResult<()> {
    let allowed = ["new", "filtered_out", "shortlisted", "applied", "dismissed"];
    if !allowed.contains(&status.as_str()) {
        return Err(AppError(format!("invalid status: {status}")));
    }
    state.db.set_job_status(&id, &status)
}

#[tauri::command]
pub async fn get_stats(state: State<'_, Arc<AppState>>) -> AppResult<Stats> {
    state.db.stats()
}

#[tauri::command]
pub fn open_job_url(app: AppHandle, url: String) -> AppResult<()> {
    let url = crate::url_guard::validate_job_url(&url)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|err| AppError(format!("could not open the job link: {err}")))?;
    Ok(())
}

// -------------------------------------------------------------- settings

#[tauri::command]
pub async fn get_settings(state: State<'_, Arc<AppState>>) -> AppResult<Settings> {
    state.db.get_settings()
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    settings: Settings,
) -> AppResult<Settings> {
    let previous = state.db.get_settings().unwrap_or_default();
    let jobs_affected = previous.filters != settings.filters
        || previous.scoring != settings.scoring
        || previous.search.terms != settings.search.terms;
    state.db.save_settings(&settings)?;
    crate::sync_autostart(&app, settings.system.autostart);
    let profile = state.db.get_profile()?;
    let mut rescore: Option<RescoreOutcome> = None;
    let mut queued = false;
    if jobs_affected {
        if state.worker.is_running() {
            state.worker.request_rescore();
            queued = true;
        } else {
            rescore = Some(rescore_existing(&state.db, profile.as_ref(), &settings)?);
        }
    }
    worker::log(
        &app,
        &state.db,
        "info",
        "worker",
        if queued {
            "settings saved — rescore queued until the current cycle finishes".to_string()
        } else if let Some(outcome) = &rescore {
            format!("settings saved — {}", outcome.summary())
        } else {
            "settings saved — no rescore needed".to_string()
        },
        None,
    );
    if !queued {
        let _ = app.emit("jobs-updated", ());
    }
    state.db.get_settings()
}

#[derive(Debug, Deserialize)]
pub struct BoardPresetInput {
    pub source: String,
    pub slug: String,
}

/// One-time activation of the built-in ATS boards. The frontend sends the
/// catalog and the DB flag keeps this idempotent across restarts.
#[tauri::command]
pub fn activate_board_presets(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    presets: Vec<BoardPresetInput>,
) -> AppResult<Option<Settings>> {
    if state.db.get_flag("board_presets_v1")? {
        return Ok(None);
    }
    let mut settings = state.db.get_settings()?;
    let mut added = 0usize;
    for preset in presets {
        if settings.sources.add_board(&preset.source, &preset.slug) {
            added += 1;
        }
    }
    state.db.save_settings(&settings)?;
    state.db.set_flag("board_presets_v1", true)?;
    worker::log(
        &app,
        &state.db,
        "info",
        "settings",
        format!("{added} built-in board(s) enabled from the preset catalog"),
        None,
    );
    Ok(Some(settings))
}

#[derive(Debug, Serialize)]
pub struct ResetResult {
    pub settings: Settings,
    pub rescored: u32,
}

/// Resets every setting to the dev-fullstack default, keeps the jobs, enables
/// the whole preset catalog and rescores. The SerpAPI key lives in the OS
/// keychain, so it is untouched.
#[tauri::command]
pub fn reset_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    presets: Vec<BoardPresetInput>,
) -> AppResult<ResetResult> {
    if state.worker.is_running() {
        return Err(AppError(
            "a worker cycle is running; try again when it finishes".into(),
        ));
    }
    let mut settings = Settings::default();
    settings.sources.ashby.clear();
    settings.sources.greenhouse.clear();
    settings.sources.lever.clear();
    settings.sources.workable.clear();
    for preset in presets {
        settings.sources.add_board(&preset.source, &preset.slug);
    }
    state.db.save_settings(&settings)?;
    let _ = state.db.clear_meta_prefix("source_cooldown.");
    crate::sync_autostart(&app, settings.system.autostart);
    let profile = state.db.get_profile()?;
    let outcome = rescore_existing(&state.db, profile.as_ref(), &settings)?;
    let purged = state.db.purge_outside_search_terms().unwrap_or(0);
    worker::log(
        &app,
        &state.db,
        "warn",
        "settings",
        format!(
            "settings reset to dev defaults — {} · {purged} outside-term job(s) purged",
            outcome.summary()
        ),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(ResetResult {
        settings,
        rescored: outcome.total,
    })
}

// --------------------------------------------------------------- profile

#[tauri::command]
pub async fn get_profile(state: State<'_, Arc<AppState>>) -> AppResult<Option<Profile>> {
    state.db.get_profile()
}

fn save_imported_profile(
    app: &AppHandle,
    state: &State<'_, Arc<AppState>>,
    path: std::path::PathBuf,
) -> AppResult<Profile> {
    let path = profile::validate_pdf_path(&path.to_string_lossy())?;
    let raw = profile::extract_pdf_text(&path.to_string_lossy())?;
    let filename = path.file_name().map(|f| f.to_string_lossy().to_string());
    let parsed = profile::parse_text(&raw, filename);
    state.db.save_profile(&parsed)?;
    worker::log(
        app,
        &state.db,
        "success",
        "profile",
        format!(
            "resume imported: {} skills detected, seniority {}, {} language(s)",
            parsed.skills.len(),
            parsed
                .seniority
                .clone()
                .unwrap_or_else(|| "desconhecida".into()),
            parsed.languages.len()
        ),
        None,
    );
    let _ = app.emit("profile-updated", &parsed);

    if !parsed.skills.is_empty() {
        worker::log(
            app,
            &state.db,
            "info",
            "profile",
            format!("skills: {}", parsed.skills.join(", ")),
            None,
        );
    }
    rescore_after_profile(app, state, &parsed)?;
    Ok(parsed)
}

/// Opens the native file picker inside Rust. The webview never sends an
/// arbitrary filesystem path, which removes a whole IPC surface.
#[tauri::command]
pub async fn pick_and_import_cv(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> AppResult<Option<Profile>> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Select your resume PDF")
        .add_filter("PDF", &["pdf"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|err| AppError(format!("invalid resume path: {err}")))?;
    Ok(Some(save_imported_profile(&app, &state, path)?))
}

#[tauri::command]
pub async fn set_cv_text(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    text: String,
    filename: Option<String>,
) -> AppResult<Profile> {
    if text.trim().len() < 30 {
        return Err(AppError("resume text is too short".into()));
    }
    let parsed = profile::parse_text(&text, filename);
    state.db.save_profile(&parsed)?;
    worker::log(
        &app,
        &state.db,
        "success",
        "profile",
        format!(
            "resume saved from text: {} skills detected",
            parsed.skills.len()
        ),
        None,
    );
    let _ = app.emit("profile-updated", &parsed);
    rescore_after_profile(&app, &state, &parsed)?;
    Ok(parsed)
}

#[tauri::command]
pub async fn update_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut profile: Profile,
) -> AppResult<Profile> {
    profile.updated_at = Some(chrono::Utc::now().to_rfc3339());
    let previous = state.db.get_profile()?;
    let affects_score = previous
        .as_ref()
        .map(|old| {
            old.skills != profile.skills
                || old.seniority != profile.seniority
                || old.raw_text != profile.raw_text
        })
        .unwrap_or(true);
    state.db.save_profile(&profile)?;
    worker::log(
        &app,
        &state.db,
        "info",
        "profile",
        "profile updated manually",
        None,
    );
    let _ = app.emit("profile-updated", &profile);
    if affects_score {
        rescore_after_profile(&app, &state, &profile)?;
    }
    Ok(profile)
}

#[tauri::command]
pub async fn clear_profile(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.db.clear_profile()?;
    if state.worker.is_running() {
        state.worker.request_rescore();
        worker::log(
            &app,
            &state.db,
            "info",
            "profile",
            "resume cleared — rescore queued until the current cycle finishes",
            None,
        );
        let _ = app.emit("jobs-updated", ());
        return Ok(());
    }
    let settings = state.db.get_settings()?;
    let outcome = rescore_existing(&state.db, None, &settings)?;
    worker::log(
        &app,
        &state.db,
        "info",
        "profile",
        format!("resume cleared - {}", outcome.summary()),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(())
}

// ----------------------------------------------------------------- worker

#[tauri::command]
pub async fn run_cycle_now(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<()> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = worker::run_cycle(app, state, "manual".into()).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn run_discovery_now(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<()> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = worker::run_discovery(app, state).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn test_notification(app: AppHandle) -> AppResult<()> {
    worker::send_test_notification(&app);
    Ok(())
}

#[derive(Serialize)]
pub struct DetectedBoard {
    pub source: String,
    pub slug: String,
}

#[derive(Serialize)]
pub struct SerpApiStatus {
    pub remaining: Option<i64>,
    pub plan: Option<String>,
}

#[derive(Serialize)]
pub struct SourceTermsPreview {
    pub search: Vec<String>,
    pub gupy: Vec<String>,
    pub wellfound: Vec<String>,
    pub remoteok: Vec<String>,
}

#[tauri::command]
pub fn preview_source_terms(terms: Vec<String>) -> SourceTermsPreview {
    SourceTermsPreview {
        search: crate::worker::terms::for_search(&terms),
        gupy: crate::worker::terms::for_gupy(&terms),
        wellfound: crate::worker::terms::for_wellfound(&terms),
        remoteok: crate::worker::terms::for_remoteok(&terms),
    }
}

#[tauri::command]
pub async fn serpapi_key_status() -> AppResult<bool> {
    Ok(crate::keychain::serpapi_configured())
}

#[tauri::command]
pub async fn set_serpapi_key(key: String) -> AppResult<()> {
    crate::keychain::set_serpapi_key(&key)
}

#[tauri::command]
pub async fn clear_serpapi_key() -> AppResult<()> {
    crate::keychain::clear_serpapi_key()
}

#[tauri::command]
pub async fn test_serpapi_key() -> AppResult<SerpApiStatus> {
    let key = crate::keychain::serpapi_key()
        .ok_or_else(|| AppError("SerpAPI key is not configured".into()))?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()?;
    let (remaining, plan) = crate::worker::search::serpapi_account(&client, &key).await?;
    Ok(SerpApiStatus { remaining, plan })
}

#[tauri::command]
pub async fn preview_search_queries(settings: Settings) -> AppResult<Vec<String>> {
    Ok(crate::worker::search::build_queries(&settings.search))
}

/// Try the company name against every supported board and return the first hit.
#[tauri::command]
pub async fn detect_company(name: String) -> AppResult<Option<DetectedBoard>> {
    let client = reqwest::Client::builder()
        .user_agent("ProjectApply/0.1 (+local job discovery)")
        .timeout(std::time::Duration::from_secs(8))
        .build()?;

    for slug in crate::worker::sources::slug_candidates(&name) {
        let probes = [
            (
                "ashby",
                format!("https://api.ashbyhq.com/posting-api/job-board/{slug}"),
                true,
            ),
            (
                "greenhouse",
                format!("https://boards-api.greenhouse.io/v1/boards/{slug}/jobs"),
                true,
            ),
            (
                "lever",
                format!("https://api.lever.co/v0/postings/{slug}?mode=json"),
                false,
            ),
            (
                "workable",
                format!("https://apply.workable.com/api/v1/widget/accounts/{slug}"),
                true,
            ),
        ];
        for (source, url, object) in probes {
            if probe_board(&client, &url, object).await {
                return Ok(Some(DetectedBoard {
                    source: source.into(),
                    slug,
                }));
            }
        }
    }
    Ok(None)
}

async fn probe_board(client: &reqwest::Client, url: &str, object: bool) -> bool {
    let Ok(res) = client.get(url).send().await else {
        return false;
    };
    if !res.status().is_success() {
        return false;
    }
    let Ok(json) = res.json::<serde_json::Value>().await else {
        return false;
    };
    if object {
        json.get("jobs").is_some()
    } else {
        json.is_array()
    }
}

#[tauri::command]
pub async fn clear_jobs(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<i64> {
    let removed = state.db.clear_jobs()?;
    worker::log(
        &app,
        &state.db,
        "warn",
        "system",
        format!("{removed} job(s) deleted from the database"),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(removed)
}

/// Explicit maintenance action: delete rows rejected by `outside search terms`.
/// Manual statuses (applied/shortlisted/dismissed) are preserved.
#[tauri::command]
pub async fn purge_outside_terms(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> AppResult<i64> {
    let removed = state.db.purge_outside_search_terms()?;
    worker::log(
        &app,
        &state.db,
        "warn",
        "system",
        format!("{removed} outside-search-term job(s) purged"),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(removed)
}

#[tauri::command]
pub async fn get_status(state: State<'_, Arc<AppState>>) -> AppResult<WorkerStatus> {
    Ok(state.worker.status(&state.db))
}

#[tauri::command]
pub async fn get_runs(
    state: State<'_, Arc<AppState>>,
    limit: Option<u32>,
) -> AppResult<Vec<RunSummary>> {
    state.db.list_runs(limit.unwrap_or(20))
}

#[tauri::command]
pub async fn rescore_all(app: AppHandle, state: State<'_, Arc<AppState>>) -> AppResult<u32> {
    if state.worker.is_running() {
        state.worker.request_rescore();
        worker::log(
            &app,
            &state.db,
            "info",
            "worker",
            "rescore queued until the current cycle finishes",
            None,
        );
        return Ok(0);
    }
    let settings = state.db.get_settings()?;
    let profile = state.db.get_profile()?;
    let outcome = rescore_existing(&state.db, profile.as_ref(), &settings)?;
    worker::log(
        &app,
        &state.db,
        "info",
        "worker",
        format!("{} with the current profile/filters", outcome.summary()),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(outcome.total)
}

pub(crate) struct RescoreOutcome {
    pub total: u32,
    pub moved_to_filtered: u32,
    pub moved_to_new: u32,
}

impl RescoreOutcome {
    pub fn summary(&self) -> String {
        format!(
            "{} job(s) rescored · {} moved to filtered · {} moved to new",
            self.total, self.moved_to_filtered, self.moved_to_new
        )
    }
}

/// Recompute score/filter for every stored job. Used after the CV or the filters change
/// so the list reflects the new configuration without waiting for the next cycle.
pub(crate) fn rescore_existing(
    db: &crate::db::Db,
    profile: Option<&Profile>,
    settings: &Settings,
) -> AppResult<RescoreOutcome> {
    let mut after: Option<String> = None;
    let mut total = 0u32;
    let mut moved_to_filtered = 0u32;
    let mut moved_to_new = 0u32;
    loop {
        let jobs = db.jobs_for_rescore_page(after.as_deref(), 250)?;
        if jobs.is_empty() {
            break;
        }
        let mut rows: Vec<crate::db::RescoreRow> = Vec::with_capacity(jobs.len());
        for job in &jobs {
            let normalized = NormalizedJob {
                source: job.source.clone(),
                external_id: job.external_id.clone(),
                company: job.company.clone(),
                title: job.title.clone(),
                location: job.location.clone(),
                remote: job.remote,
                salary: job.salary.clone(),
                url: job.url.clone(),
                description: job.description.clone(),
                posted_at: job.posted_at.clone(),
                collected_from: None,
            };
            let breakdown = score_job(profile, &normalized, &settings.scoring);
            let mut reasons = apply_filters(&normalized, &settings.filters, &settings.search.terms);
            if breakdown.total < settings.filters.min_score {
                reasons.push(format!(
                    "score {:.1} below the configured minimum ({:.1})",
                    breakdown.total, settings.filters.min_score
                ));
            }
            let manual = matches!(job.status.as_str(), "applied" | "dismissed" | "shortlisted");
            let status = if manual {
                job.status.clone()
            } else if !reasons.is_empty() {
                "filtered_out".to_string()
            } else {
                "new".to_string()
            };
            if !manual && job.status != status {
                if status == "filtered_out" {
                    moved_to_filtered += 1;
                } else if status == "new" {
                    moved_to_new += 1;
                }
            }
            rows.push(crate::db::RescoreRow {
                id: job.id.clone(),
                score: breakdown.total,
                match_data: serde_json::to_string(&breakdown)?,
                status,
                filter_reason: reasons.first().cloned(),
                filter_reasons: reasons,
            });
        }
        db.apply_rescore(&rows)?;
        total += rows.len() as u32;
        after = jobs.last().map(|job| job.id.clone());
    }
    Ok(RescoreOutcome {
        total,
        moved_to_filtered,
        moved_to_new,
    })
}

fn rescore_after_profile(
    app: &AppHandle,
    state: &State<'_, Arc<AppState>>,
    profile: &Profile,
) -> AppResult<()> {
    if state.worker.is_running() {
        state.worker.request_rescore();
        worker::log(
            app,
            &state.db,
            "info",
            "profile",
            "profile saved — rescore queued until the current cycle finishes",
            None,
        );
        return Ok(());
    }
    let settings = state.db.get_settings()?;
    let outcome = rescore_existing(&state.db, Some(profile), &settings)?;
    worker::log(
        app,
        &state.db,
        "success",
        "profile",
        format!("{} with the new resume", outcome.summary()),
        None,
    );
    let _ = app.emit("jobs-updated", ());
    Ok(())
}

// ------------------------------------------------------------------- logs

#[tauri::command]
pub async fn get_logs(
    state: State<'_, Arc<AppState>>,
    limit: Option<u32>,
) -> AppResult<Vec<LogEntry>> {
    state.db.list_logs(limit.unwrap_or(400))
}

#[tauri::command]
pub async fn clear_logs(state: State<'_, Arc<AppState>>) -> AppResult<()> {
    state.db.clear_logs()
}
