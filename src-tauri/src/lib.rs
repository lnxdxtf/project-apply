#![allow(clippy::field_reassign_with_default)]

mod commands;
mod db;
mod error;
mod keychain;
mod mcp;
mod models;
mod profile;
mod score;
mod settings;
mod skill_lexicon;
mod text;
mod url_guard;
mod worker;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

use db::Db;
use worker::WorkerManager;

pub struct AppState {
    pub db: Db,
    pub worker: WorkerManager,
}

/// Set by the tray Quit item so the close-to-tray handler lets the app exit.
static QUITTING: AtomicBool = AtomicBool::new(false);

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit("app-shown", ());
    }
}

/// Keep the OS autostart entry in sync with the saved setting.
pub fn sync_autostart(app: &tauri::AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(err) = result {
        eprintln!("autostart: {err}");
    }
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Project Apply", true, None::<&str>)?;
    let run = MenuItem::with_id(app, "run", "Run worker now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &run, &quit])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "run" => {
                let state = app.state::<Arc<AppState>>().inner().clone();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = worker::run_cycle(handle, state, "tray".into()).await;
                });
            }
            "quit" => {
                QUITTING.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `project-apply mcp` runs the stdio MCP server without starting the GUI.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|arg| arg == "mcp").unwrap_or(false) {
        if let Err(err) = mcp::run_cli(&args[1..]) {
            eprintln!("project-apply mcp: {err}");
            std::process::exit(1);
        }
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A second launch focuses the running window (autostart duplicates
            // arrive with --hidden and stay quiet).
            if !args.iter().any(|arg| arg == "--hidden") {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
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
            // One-off: manual search queries become advanced overrides; the
            // generated queries take over from the unified terms. The old
            // defaults are dropped so the generated queries actually run.
            if !db.get_flag("search_terms_unified").unwrap_or(false) {
                const LEGACY_DEFAULTS: [&str; 3] = [
                    r#"site:jobs.lever.co ("brazil" OR "latam" OR "remote")"#,
                    r#"site:apply.workable.com ("brazil" OR "latam" OR "remote")"#,
                    r#"site:jobs.smartrecruiters.com ("brazil" OR "remote")"#,
                ];
                let mut current = db.get_settings().unwrap_or_default();
                if !current.search.queries.is_empty() {
                    let legacy = current
                        .search
                        .queries
                        .iter()
                        .all(|query| LEGACY_DEFAULTS.contains(&query.trim()));
                    if !legacy && current.search.advanced_queries.is_empty() {
                        current.search.advanced_queries = current.search.queries.clone();
                    }
                    current.search.queries.clear();
                    let _ = db.save_settings(&current);
                }
                let _ = db.set_flag("search_terms_unified", true);
            }
            // One-off: Gupy/Wellfound/search overrides collapse into the single
            // term list, which is translated per source at fetch time.
            if !db.get_flag("terms_single_field").unwrap_or(false) {
                let legacy = db.legacy_terms();
                if !legacy.is_empty() {
                    let mut current = db.get_settings().unwrap_or_default();
                    current.search.terms = crate::worker::terms::dedupe_concepts(
                        crate::worker::terms::merge(current.search.terms.clone(), legacy),
                    );
                    let _ = db.save_settings(&current);
                }
                let _ = db.set_flag("terms_single_field", true);
            }
            // One-off: Gupy gained its own switch; persist the default so the
            // raw settings row always carries the field.
            if !db.get_flag("gupy_source_default").unwrap_or(false) {
                let current = db.get_settings().unwrap_or_default();
                let _ = db.save_settings(&current);
                let _ = db.set_flag("gupy_source_default", true);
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
            let settings = state.db.get_settings().unwrap_or_default();
            sync_autostart(app.handle(), settings.system.autostart);
            build_tray(app.handle())?;
            // Autostart passes --hidden: start in the tray without a window.
            if !std::env::args().any(|arg| arg == "--hidden")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.show();
            }
            worker::spawn_scheduler(app.handle().clone(), state.clone());
            worker::spawn_agent_watcher(app.handle().clone(), state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && !QUITTING.load(Ordering::SeqCst)
            {
                // X keeps the worker alive in the tray; Quit is in the tray menu.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_jobs,
            commands::count_jobs,
            commands::take_last_visit,
            commands::mark_visit_seen,
            commands::get_job,
            commands::set_job_status,
            commands::open_job_url,
            commands::get_stats,
            commands::get_settings,
            commands::update_settings,
            commands::activate_board_presets,
            commands::reset_settings,
            commands::get_profile,
            commands::clear_profile,
            commands::pick_and_import_cv,
            commands::set_cv_text,
            commands::update_profile,
            commands::run_cycle_now,
            commands::run_discovery_now,
            commands::test_notification,
            commands::detect_company,
            commands::serpapi_key_status,
            commands::set_serpapi_key,
            commands::clear_serpapi_key,
            commands::test_serpapi_key,
            commands::preview_search_queries,
            commands::preview_source_terms,
            commands::clear_jobs,
            commands::purge_outside_terms,
            commands::get_status,
            commands::get_runs,
            commands::rescore_all,
            commands::get_logs,
            commands::clear_logs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
