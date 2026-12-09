mod commands;
mod db;
mod error;
mod models;
mod profile;
mod score;
mod settings;
mod text;
mod worker;

use std::sync::Arc;

use tauri::Manager;

use db::Db;
use worker::WorkerManager;

pub struct AppState {
    pub db: Db,
    pub worker: WorkerManager,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(dir.join("project-apply.sqlite3"))?;
            let _ = db.trim_logs(5_000);
            let _ = db.mark_stale_runs();
            if !db.has_settings().unwrap_or(true) {
                let _ = db.save_settings(&settings::Settings::default());
            }
            // One-off: remote-only became the default after it shipped as opt-in.
            if !db.get_flag("remote_only_default").unwrap_or(false) {
                let mut current = db.get_settings().unwrap_or_default();
                if !current.filters.remote_only {
                    current.filters.remote_only = true;
                    let _ = db.save_settings(&current);
                }
                let _ = db.set_flag("remote_only_default", true);
            }
            // One-off: broaden a Brazil-only location filter so remote/LatAm roles fit.
            if !db.get_flag("locations_broadened").unwrap_or(false) {
                let mut current = db.get_settings().unwrap_or_default();
                let locations = &current.filters.locations_allowed;
                let brazil_only =
                    locations.len() == 1 && locations[0].eq_ignore_ascii_case("brazil");
                if brazil_only {
                    current.filters.locations_allowed = [
                        "brazil",
                        "brasil",
                        "latam",
                        "remote",
                        "anywhere",
                        "worldwide",
                    ]
                    .iter()
                    .map(|value| value.to_string())
                    .collect();
                    let _ = db.save_settings(&current);
                }
                let _ = db.set_flag("locations_broadened", true);
            }
            let state = Arc::new(AppState {
                db,
                worker: WorkerManager::new(),
            });
            app.manage(state.clone());
            // Re-score everything once on boot so stored rows always match the
            // current rules/settings, even for sources that fail to fetch.
            {
                let profile = state.db.get_profile().unwrap_or(None);
                let settings = state.db.get_settings().unwrap_or_default();
                let _ = commands::rescore_existing(&state.db, profile.as_ref(), &settings);
            }
            worker::spawn_scheduler(app.handle().clone(), state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_jobs,
            commands::count_jobs,
            commands::get_job,
            commands::set_job_status,
            commands::get_stats,
            commands::get_settings,
            commands::update_settings,
            commands::get_profile,
            commands::get_skill_catalog,
            commands::import_cv,
            commands::set_cv_text,
            commands::update_profile,
            commands::run_cycle_now,
            commands::run_discovery_now,
            commands::clear_jobs,
            commands::get_status,
            commands::get_runs,
            commands::rescore_all,
            commands::get_logs,
            commands::clear_logs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
