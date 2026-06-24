//! Tauri command handlers (the controller layer). Each maps an intent onto the
//! application services / engine and returns a typed `Result<T, AppErrorDto>`.
//! No business logic lives here beyond input adaptation.

use chrono::Local;
use tauri::{AppHandle, State};

use super::dto::{ScheduleDraft, SettingsPatch};
use super::error::{AppErrorDto, IpcResult};
use super::state::{save_settings, AppState, Settings};
use super::windows;
use crate::application::engine::EngineCommand;
use crate::application::event_bus::EngineSnapshot;
use crate::application::ports::{FocusScoreRow, ViolationRow, WeeklyTemplate};
use crate::application::services::AnalyticsOverview;
use crate::core::entities::Schedule;

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn days_ago(n: i64) -> String {
    (Local::now() - chrono::Duration::days(n))
        .format("%Y-%m-%d")
        .to_string()
}

// --------------------------------------------------------------------------
// Schedules (F1)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn schedule_list(state: State<'_, AppState>) -> IpcResult<Vec<Schedule>> {
    Ok(state.services.schedules.list(&state.user_id).await?)
}

#[tauri::command]
pub async fn schedule_get(state: State<'_, AppState>, id: String) -> IpcResult<Option<Schedule>> {
    Ok(state.services.schedules.get(&id).await?)
}

#[tauri::command]
pub async fn schedule_active(state: State<'_, AppState>) -> IpcResult<Option<Schedule>> {
    Ok(state.services.schedules.get_active(&state.user_id).await?)
}

#[tauri::command]
pub async fn schedule_create(
    state: State<'_, AppState>,
    draft: ScheduleDraft,
) -> IpcResult<Schedule> {
    let schedule = draft.into_schedule(&state.user_id, false);
    state.services.save_schedule(&schedule).await?;
    Ok(schedule)
}

#[tauri::command]
pub async fn schedule_update(state: State<'_, AppState>, schedule: Schedule) -> IpcResult<()> {
    state.services.save_schedule(&schedule).await?;
    // Editing the active schedule must re-evaluate immediately.
    let _ = state.engine.send(EngineCommand::Reevaluate).await;
    Ok(())
}

#[tauri::command]
pub async fn schedule_delete(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    state.services.schedules.delete(&id).await?;
    let _ = state.engine.send(EngineCommand::Reevaluate).await;
    Ok(())
}

#[tauri::command]
pub async fn schedule_duplicate(state: State<'_, AppState>, id: String) -> IpcResult<Schedule> {
    Ok(state.services.duplicate_schedule(&id).await?)
}

#[tauri::command]
pub async fn schedule_set_active(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    state
        .services
        .schedules
        .set_active(&state.user_id, &id)
        .await?;
    let _ = state.engine.send(EngineCommand::Reevaluate).await;
    Ok(())
}

#[tauri::command]
pub async fn block_delete(state: State<'_, AppState>, block_id: String) -> IpcResult<()> {
    state.services.schedules.delete_block(&block_id).await?;
    let _ = state.engine.send(EngineCommand::Reevaluate).await;
    Ok(())
}

#[tauri::command]
pub async fn weekly_template_get(state: State<'_, AppState>) -> IpcResult<Option<WeeklyTemplate>> {
    Ok(state
        .services
        .schedules
        .weekly_template_get(&state.user_id)
        .await?)
}

#[tauri::command]
pub async fn weekly_template_set(
    state: State<'_, AppState>,
    template: WeeklyTemplate,
) -> IpcResult<()> {
    state
        .services
        .schedules
        .weekly_template_set(&state.user_id, &template)
        .await?;
    let _ = state.engine.send(EngineCommand::Reevaluate).await;
    Ok(())
}

// --------------------------------------------------------------------------
// Engine (F2)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn engine_get_state(state: State<'_, AppState>) -> IpcResult<EngineSnapshot> {
    Ok(state.engine.snapshot().await)
}

#[tauri::command]
pub async fn engine_override(state: State<'_, AppState>, action: String) -> IpcResult<()> {
    let cmd = match action.as_str() {
        "skip" => EngineCommand::SkipCurrent,
        "complete" => EngineCommand::CompleteCurrent,
        other => {
            return Err(AppErrorDto {
                code: "invalid_input".into(),
                message: format!("unknown override action: {other}"),
                details: None,
            })
        }
    };
    state.engine.send(cmd).await?;
    Ok(())
}

#[tauri::command]
pub async fn engine_pause(state: State<'_, AppState>) -> IpcResult<()> {
    state.engine.send(EngineCommand::Pause).await?;
    Ok(())
}

#[tauri::command]
pub async fn engine_resume(state: State<'_, AppState>) -> IpcResult<()> {
    state.engine.send(EngineCommand::Resume).await?;
    Ok(())
}

// --------------------------------------------------------------------------
// Break (F6)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn break_complete(state: State<'_, AppState>) -> IpcResult<()> {
    state.engine.send(EngineCommand::CompleteBreak).await?;
    Ok(())
}

#[tauri::command]
pub async fn break_skip(state: State<'_, AppState>) -> IpcResult<()> {
    state.engine.send(EngineCommand::SkipBreak).await?;
    Ok(())
}

/// Defeat the screen lock of an enforced away-block (records a violation).
#[tauri::command]
pub async fn screen_lock_override(state: State<'_, AppState>) -> IpcResult<()> {
    state.engine.send(EngineCommand::OverrideLock).await?;
    Ok(())
}

/// Open a self-contained 1-minute break preview (rings + counts down) so the
/// user can see exactly what a real break looks like. Does not touch the engine,
/// sessions, score, or enforcement — purely a UI test of the overlay.
#[tauri::command]
pub async fn break_test(app: AppHandle) -> IpcResult<()> {
    windows::open_break_test(&app).map_err(|e| AppErrorDto {
        code: "window_error".into(),
        message: e.to_string(),
        details: None,
    })
}

/// Close the test break overlay (used by the preview's own buttons / auto-end).
#[tauri::command]
pub async fn break_test_stop(app: AppHandle) -> IpcResult<()> {
    windows::close_break(&app);
    Ok(())
}

// --------------------------------------------------------------------------
// Focus window (F3)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn focus_window_open(app: AppHandle) -> IpcResult<()> {
    windows::open_focus(&app).map_err(|e| AppErrorDto {
        code: "window_error".into(),
        message: e.to_string(),
        details: None,
    })
}

#[tauri::command]
pub async fn focus_window_close(app: AppHandle) -> IpcResult<()> {
    windows::close_focus(&app);
    Ok(())
}

// --------------------------------------------------------------------------
// Score (F8) + Analytics (F9)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn score_today(state: State<'_, AppState>) -> IpcResult<Option<FocusScoreRow>> {
    Ok(state
        .services
        .scores
        .get_day(&state.user_id, &today())
        .await?)
}

#[tauri::command]
pub async fn score_history(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> IpcResult<Vec<FocusScoreRow>> {
    Ok(state.services.analytics_range(&from, &to).await?)
}

#[tauri::command]
pub async fn analytics_overview(state: State<'_, AppState>) -> IpcResult<AnalyticsOverview> {
    Ok(state
        .services
        .analytics_overview(&today(), &days_ago(29))
        .await?)
}

#[tauri::command]
pub async fn analytics_range(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> IpcResult<Vec<FocusScoreRow>> {
    Ok(state.services.analytics_range(&from, &to).await?)
}

// --------------------------------------------------------------------------
// Violations (F7)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn violations_list(state: State<'_, AppState>) -> IpcResult<Vec<ViolationRow>> {
    Ok(state
        .services
        .violations
        .list_for_day(&state.user_id, &today())
        .await?)
}

// --------------------------------------------------------------------------
// Settings (cross-cutting)
// --------------------------------------------------------------------------

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> IpcResult<Settings> {
    Ok(state.settings.lock().await.clone())
}

#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> IpcResult<Settings> {
    let mut settings = state.settings.lock().await;
    if let Some(b) = patch.blocklist {
        settings.blocklist = b;
    }
    if let Some(a) = patch.app_blocklist {
        settings.app_blocklist = a;
    }
    if let Some(n) = patch.notifications_enabled {
        settings.notifications_enabled = n;
        state.notifier.set_enabled(n);
    }
    if let Some(e) = patch.enforcement_on {
        settings.enforcement_on = e;
    }
    if let Some(a) = patch.autostart_on {
        settings.autostart_on = a;
        // Apply the OS-level autostart registration immediately. Best-effort:
        // surface a failure to the caller so the toggle can reflect reality.
        super::apply_autostart(&app, a).map_err(|e| AppErrorDto {
            code: "autostart_error".into(),
            message: e,
            details: None,
        })?;
    }
    save_settings(&state.pool, &state.user_id, &settings).await?;
    Ok(settings.clone())
}
