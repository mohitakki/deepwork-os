//! Bridges the in-process [`EventBus`] to the frontend via `app.emit`, and
//! drives focus/break window side-effects from engine events. The frontend is
//! purely reactive; this is the only place engine events cross into the UI.

use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;
use tracing::warn;

use super::windows;
use crate::application::event_bus::{DomainEvent, EventBus};

/// Spawn the task that forwards engine events to the frontend.
pub fn forward_events(app: AppHandle, bus: EventBus) {
    let mut rx = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => handle(&app, event),
                Err(RecvError::Lagged(n)) => {
                    warn!(skipped = n, "event subscriber lagged");
                }
                Err(RecvError::Closed) => break,
            }
        }
    });
}

fn emit<P: serde::Serialize + Clone>(app: &AppHandle, channel: &str, payload: P) {
    if let Err(e) = app.emit(channel, payload) {
        warn!(channel, error = %e, "emit failed");
    }
}

fn handle(app: &AppHandle, event: DomainEvent) {
    match &event {
        DomainEvent::Tick { snapshot } => {
            // Re-tile active overlays so a monitor plugged in / unplugged while
            // an overlay is showing gets covered / cleaned up within ~1 tick.
            // No-ops unless the respective overlay is currently open.
            windows::reconcile_overlay(app, "break");
            windows::reconcile_overlay(app, "focus");
            emit(app, "engine://tick", snapshot.clone());
        }
        DomainEvent::BlockTransition { .. } => {
            // A new time-slot began. Do NOT force the main window to the
            // foreground on every transition — that surfaced the app (and stole
            // focus) on each slot change, which read as an unexpected pop-up and
            // also fought the break overlay for focus. The frontend just updates
            // reactively; dedicated focus/break overlays open via their own
            // events when a block needs to take over the screen. The user can
            // still open the app from the tray.
            emit(app, "engine://block-changed", event.clone());
        }
        DomainEvent::BlockActivated { .. } => emit(app, "engine://block-changed", event.clone()),
        DomainEvent::FocusScoreUpdated { .. } => emit(app, "engine://score-updated", event.clone()),
        DomainEvent::ViolationRecorded { .. } => emit(app, "engine://violation", event.clone()),
        DomainEvent::EnforcementChanged { .. } => emit(app, "enforcement://changed", event.clone()),
        DomainEvent::ScheduleCompleted { .. } => {
            emit(app, "engine://schedule-completed", event.clone())
        }
        DomainEvent::BreakStarting { .. } => emit(app, "engine://break-starting", event.clone()),
        DomainEvent::BreakEnding { .. } => emit(app, "engine://break-ending", event.clone()),
        DomainEvent::DeepWorkStarted { .. } => {
            // Deep Work blocks distractions only (apps/sites via the enforcement
            // providers) — it does NOT take over the whole screen. The
            // fullscreen overlay is reserved for breaks / family time. Users can
            // still opt into the focus window manually via `focus_window_open`.
            emit(app, "engine://deep-work-started", event.clone());
        }
        DomainEvent::DeepWorkEnded { .. } => {
            // Close the focus window only if the user manually opened it; no-op
            // otherwise. Deep Work no longer auto-opens a fullscreen overlay.
            windows::close_focus(app);
            emit(app, "engine://deep-work-ended", event.clone());
        }
        DomainEvent::BreakStarted { .. } => {
            let _ = windows::open_break(app);
            emit(app, "engine://break-started", event.clone());
        }
        DomainEvent::BreakCompleted { .. } | DomainEvent::BreakSkipped { .. } => {
            windows::close_break(app);
            emit(app, "engine://break-ended", event.clone());
        }
        DomainEvent::ScreenLockStarted { .. } => {
            // Reuse the full-screen break overlay window; the UI renders the
            // away-block (lock) variant based on the active block's kind.
            let _ = windows::open_break(app);
            emit(app, "engine://screen-lock-started", event.clone());
        }
        DomainEvent::ScreenLockEnded { .. } => {
            windows::close_break(app);
            emit(app, "engine://screen-lock-ended", event.clone());
        }
        _ => emit(app, "engine://event", event.clone()),
    }
}
