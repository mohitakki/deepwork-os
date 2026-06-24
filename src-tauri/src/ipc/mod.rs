//! # IPC / delivery layer
//!
//! Tauri command registration, event re-emission, window management, tray, and
//! the application bootstrap (dependency wiring). This is the only layer that
//! knows about Tauri.

pub mod commands;
pub mod dto;
pub mod error;
pub mod events;
pub mod notify;
pub mod state;
pub mod windows;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;
use tauri_plugin_autostart::{ManagerExt, MacosLauncher};
use tokio::sync::Mutex;
use tracing::{error, info};

use crate::application::engine::{Engine, EngineConfig, EngineDeps};
use crate::application::event_bus::EventBus;
use crate::application::ports::{AppBlockProvider, BlockProvider, NotificationService};
use crate::application::services::AppServices;
use crate::infrastructure::blocking::mock::ManualVerifier;
#[cfg(not(windows))]
use crate::infrastructure::blocking::mock::{MockAppBlockProvider, MockBlockProvider};
use crate::infrastructure::clock::SystemClock;
use crate::infrastructure::db::{connect_and_migrate, ensure_default_user};
use crate::infrastructure::db::{
    schedule_repo::SqliteScheduleRepo, score_repo::SqliteScoreRepo,
    session_repo::SqliteSessionRepo, violation_repo::SqliteViolationRepo,
};
use events::forward_events;
use notify::TauriNotifier;
use state::{load_settings, AppState};

/// Set once the user explicitly quits (tray → Quit). Lets the main-window
/// close handler distinguish "hide to tray" from a real shutdown.
static QUITTING: AtomicBool = AtomicBool::new(false);

/// Initialize tracing: pretty stdout + a rolling daily file in `<data>/logs/`.
fn init_tracing(log_dir: &Path) {
    use tracing_subscriber::prelude::*;
    let _ = std::fs::create_dir_all(log_dir);
    let file_appender = tracing_appender::rolling::daily(log_dir, "deepwork.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    // Keep the worker guard alive for the process lifetime.
    Box::leak(Box::new(guard));

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stdout))
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(non_blocking),
        )
        .try_init();
}

type BootResult = Result<(), Box<dyn std::error::Error>>;

/// Wire dependencies, spawn the engine, register state and event forwarding.
async fn bootstrap(handle: tauri::AppHandle, db_path: std::path::PathBuf) -> BootResult {
    let pool = connect_and_migrate(&db_path).await?;
    let user_id = ensure_default_user(&pool).await?;
    let settings = load_settings(&pool, &user_id).await?;
    info!(%user_id, "database ready");

    let schedules = Arc::new(SqliteScheduleRepo::new(pool.clone()));
    let sessions = Arc::new(SqliteSessionRepo::new(pool.clone()));
    let scores = Arc::new(SqliteScoreRepo::new(pool.clone()));
    let violations = Arc::new(SqliteViolationRepo::new(pool.clone()));

    // No first-run seeding: a fresh install starts with no schedule so the user
    // sets up their own day first (onboarding empty states guide them on the
    // Dashboard and Schedules screens). A built-in example is still available
    // on demand via the Schedules screen's "Create my schedule" action.
    // Real enforcement on Windows; mock providers elsewhere (PRD §3).
    #[cfg(windows)]
    let blocker: Arc<dyn BlockProvider> = Arc::new(
        crate::infrastructure::blocking::windows::host_provider::WindowsHostsBlockProvider::new(),
    );
    #[cfg(windows)]
    let app_blocker: Arc<dyn AppBlockProvider> = Arc::new(
        crate::infrastructure::blocking::windows::process_provider::WindowsProcessBlockProvider::new(),
    );
    #[cfg(not(windows))]
    let blocker: Arc<dyn BlockProvider> = Arc::new(MockBlockProvider::default());
    #[cfg(not(windows))]
    let app_blocker: Arc<dyn AppBlockProvider> = Arc::new(MockAppBlockProvider::default());

    let verifier = Arc::new(ManualVerifier::default());
    let notifier: Arc<dyn NotificationService> = Arc::new(TauriNotifier::new(
        handle.clone(),
        settings.notifications_enabled,
    ));
    let bus = EventBus::new();

    let services = AppServices {
        schedules: schedules.clone(),
        sessions: sessions.clone(),
        scores: scores.clone(),
        violations: violations.clone(),
        blocker: blocker.clone(),
        app_blocker: app_blocker.clone(),
        notifier: notifier.clone(),
        user_id: user_id.clone(),
    };

    let deps = EngineDeps {
        clock: Arc::new(SystemClock),
        schedules,
        sessions,
        scores,
        violations,
        blocker,
        app_blocker,
        verifier,
        notifier: notifier.clone(),
        bus: bus.clone(),
        config: EngineConfig {
            user_id: user_id.clone(),
            tick: Duration::from_secs(1),
            blocklist: settings.blocklist.clone(),
            app_blocklist: settings.app_blocklist.clone(),
            enforcement_on: settings.enforcement_on,
            break_warning_seconds: 60,
        },
    };
    let engine = Arc::new(Engine::new(deps)).spawn();

    forward_events(handle.clone(), bus.clone());

    handle.manage(AppState {
        services,
        engine,
        bus,
        settings: Mutex::new(settings),
        notifier,
        pool,
        user_id,
    });

    Ok(())
}

/// Build the system tray (best-effort).
fn setup_tray(app: &tauri::App) -> BootResult {
    let show = MenuItem::with_id(app, "show", "Open DeepWork OS", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("DeepWork OS")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => {
                QUITTING.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            "show" => windows::reveal_main(app),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// Reconcile the OS-level autostart registration to `enabled`.
///
/// Idempotent: only writes when the current state differs from the target, so
/// enabling an already-enabled entry (or vice versa) is a no-op. Returns the
/// underlying error as a string so callers can surface it. Generic over
/// [`tauri::Manager`] so it works with both `&App` (startup) and `&AppHandle`
/// (the settings command).
pub(super) fn apply_autostart<R, M>(manager: &M, enabled: bool) -> Result<(), String>
where
    R: tauri::Runtime,
    M: tauri::Manager<R>,
{
    let autostart = manager.autolaunch();
    let currently = autostart.is_enabled().map_err(|e| e.to_string())?;
    if enabled && !currently {
        autostart.enable().map_err(|e| e.to_string())?;
    } else if !enabled && currently {
        autostart.disable().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// On startup, reconcile autostart to the user's saved preference
/// (`Settings::autostart_on`, default `true`). Best-effort: failures are logged
/// rather than aborting startup. Honoring the saved value here is what lets a
/// user-disabled toggle stick across reboots instead of being re-enabled.
fn ensure_autostart(app: &tauri::App) {
    let desired = {
        let state = app.state::<AppState>();
        tauri::async_runtime::block_on(async { state.settings.lock().await.autostart_on })
    };
    match apply_autostart(app, desired) {
        Ok(()) => info!(autostart = desired, "autostart reconciled to saved preference"),
        Err(e) => error!(error = %e, "failed to reconcile autostart (continuing)"),
    }
}

/// The Tauri entry point.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        // Closing the main window hides it to the tray and keeps the engine
        // running in the background; only the tray "Quit" actually exits.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && !QUITTING.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = handle.path().app_data_dir()?;
            init_tracing(&data_dir.join("logs"));
            let db_path = data_dir.join("deepwork.db");

            if let Err(e) = tauri::async_runtime::block_on(bootstrap(handle, db_path)) {
                error!(error = %e, "bootstrap failed");
                return Err(e);
            }
            if let Err(e) = setup_tray(app) {
                error!(error = %e, "tray setup failed (continuing)");
            }
            ensure_autostart(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::schedule_list,
            commands::schedule_get,
            commands::schedule_active,
            commands::schedule_create,
            commands::schedule_update,
            commands::schedule_delete,
            commands::schedule_duplicate,
            commands::schedule_set_active,
            commands::block_delete,
            commands::weekly_template_get,
            commands::weekly_template_set,
            commands::engine_get_state,
            commands::engine_override,
            commands::engine_pause,
            commands::engine_resume,
            commands::break_complete,
            commands::break_skip,
            commands::break_test,
            commands::break_test_stop,
            commands::screen_lock_override,
            commands::focus_window_open,
            commands::focus_window_close,
            commands::score_today,
            commands::score_history,
            commands::analytics_overview,
            commands::analytics_range,
            commands::violations_list,
            commands::settings_get,
            commands::settings_set,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
