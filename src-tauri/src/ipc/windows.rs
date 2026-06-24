//! Focus / break overlay window management.
//!
//! Overlays must cover *every* monitor — a single fullscreen window only ever
//! covers the display it lives on, leaving secondary monitors usable. So we
//! create one borderless, always-on-top window per monitor, each positioned and
//! sized to its monitor's physical bounds (the `fullscreen` flag is avoided here
//! because it fights with manual cross-monitor positioning).
//!
//! Monitor hotplug (a display plugged in or unplugged while an overlay is
//! showing) is handled by [`reconcile_overlay`], driven from the engine tick:
//! it adds windows for new monitors, drops windows for vanished ones, and
//! re-pins survivors to their (possibly rearranged) bounds.

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tracing::warn;

/// Bring the main window to the foreground (used when the active time-slot
/// changes while the app is hidden in the tray). Restores from minimized,
/// re-shows if hidden, and takes focus. No-op if the window doesn't exist.
pub fn reveal_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// `(url, title)` for a known overlay prefix; `None` for anything else.
fn overlay_meta(prefix: &str) -> Option<(&'static str, &'static str)> {
    match prefix {
        "focus" => Some(("index.html#/focus", "Deep Work")),
        "break" => Some(("index.html#/break", "Break")),
        _ => None,
    }
}

/// Parse the monitor index out of an overlay label (`{prefix}-{index}`).
fn overlay_index(label: &str, prefix: &str) -> Option<usize> {
    label.strip_prefix(prefix)?.strip_prefix('-')?.parse().ok()
}

/// True if `label` is an overlay window for `prefix`.
fn is_overlay_label(label: &str, prefix: &str) -> bool {
    overlay_index(label, prefix).is_some()
}

/// True if at least one overlay window for `prefix` currently exists.
fn has_overlay(app: &AppHandle, prefix: &str) -> bool {
    app.webview_windows()
        .values()
        .any(|w| is_overlay_label(w.label(), prefix))
}

/// Move/resize a window to physical `pos`/`size`, but only when it isn't
/// already there — avoids per-tick churn and flicker during reconciliation.
/// Windows are decoration-less, so outer bounds equal the monitor bounds.
fn place(window: &WebviewWindow, pos: PhysicalPosition<i32>, size: PhysicalSize<u32>) {
    let needs_move = window
        .outer_position()
        .map(|p| p.x != pos.x || p.y != pos.y)
        .unwrap_or(true);
    if needs_move {
        if let Err(e) = window.set_position(Position::Physical(pos)) {
            // If this fails (e.g. a missing capability), the overlay can't be
            // pinned over the monitor and won't cover the screen — surface it.
            warn!(label = window.label(), error = %e, "failed to position overlay");
        }
    }

    let needs_resize = window
        .outer_size()
        .map(|s| s.width != size.width || s.height != size.height)
        .unwrap_or(true);
    if needs_resize {
        if let Err(e) = window.set_size(Size::Physical(size)) {
            warn!(label = window.label(), error = %e, "failed to size overlay");
        }
    }
}

/// Build a hidden, borderless, always-on-top overlay window for `prefix` at the
/// given index, pin it to the monitor bounds, then reveal it. Returns the window
/// so callers can take focus if desired.
fn build_overlay(
    app: &AppHandle,
    prefix: &str,
    index: usize,
    url: &str,
    title: &str,
    pos: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
) -> tauri::Result<WebviewWindow> {
    let label = format!("{prefix}-{index}");
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title(title)
        .always_on_top(true)
        .decorations(false)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    place(&window, pos, size);
    let _ = window.show();
    Ok(window)
}

/// Build one always-on-top overlay window per monitor, each pinned to its
/// monitor's physical bounds. Windows are labelled `{prefix}-{i}`.
/// Idempotent: if any overlay for `prefix` already exists, just refocus them.
fn open_overlay(app: &AppHandle, prefix: &str) -> tauri::Result<()> {
    let Some((url, title)) = overlay_meta(prefix) else {
        return Ok(());
    };
    open_overlay_url(app, prefix, url, title)
}

/// Like [`open_overlay`] but with an explicit `url`/`title`, so callers can point
/// the same per-monitor overlay machinery at a variant page (e.g. the
/// self-contained `#/break-test` preview). Windows are still labelled
/// `{prefix}-{i}`, so [`close_overlay`]/[`reconcile_overlay`] keep working.
fn open_overlay_url(app: &AppHandle, prefix: &str, url: &str, title: &str) -> tauri::Result<()> {
    // Already showing? Refocus and bail (covers rapid re-entry / re-trigger).
    if has_overlay(app, prefix) {
        for w in app.webview_windows().values() {
            if is_overlay_label(w.label(), prefix) {
                let _ = w.set_focus();
            }
        }
        return Ok(());
    }

    let monitors = app.available_monitors().unwrap_or_default();

    // Fallback: no monitor info available → single fullscreen window so the
    // overlay still appears (degrades to old single-screen behaviour).
    if monitors.is_empty() {
        WebviewWindowBuilder::new(app, format!("{prefix}-0"), WebviewUrl::App(url.into()))
            .title(title)
            .fullscreen(true)
            .always_on_top(true)
            .decorations(false)
            .skip_taskbar(true)
            .build()?;
        return Ok(());
    }

    for (i, monitor) in monitors.iter().enumerate() {
        let window = build_overlay(app, prefix, i, url, title, *monitor.position(), *monitor.size())?;
        let _ = window.set_focus();
    }
    Ok(())
}

/// Re-tile an active overlay set to the current monitor layout. No-op unless an
/// overlay for `prefix` is currently open, so it is cheap to call every tick.
/// Handles monitors plugged in (spawn a new overlay), unplugged (close the
/// stranded overlay), or rearranged (re-pin to the new bounds).
pub fn reconcile_overlay(app: &AppHandle, prefix: &str) {
    let Some((url, title)) = overlay_meta(prefix) else {
        return;
    };
    if !has_overlay(app, prefix) {
        return;
    }

    let monitors = app.available_monitors().unwrap_or_default();
    // No monitor info → keep existing overlays rather than stranding the user.
    if monitors.is_empty() {
        return;
    }

    // Close overlays whose monitor index no longer exists (unplugged display).
    for w in app.webview_windows().values() {
        if let Some(idx) = overlay_index(w.label(), prefix) {
            if idx >= monitors.len() {
                if let Err(e) = w.close() {
                    warn!(label = w.label(), error = %e, "failed to close stale overlay");
                }
            }
        }
    }

    // Ensure every current monitor has a correctly-placed overlay.
    for (i, monitor) in monitors.iter().enumerate() {
        let label = format!("{prefix}-{i}");
        match app.get_webview_window(&label) {
            Some(window) => {
                let _ = window.set_always_on_top(true);
                place(&window, *monitor.position(), *monitor.size());
            }
            None => {
                if let Err(e) =
                    build_overlay(app, prefix, i, url, title, *monitor.position(), *monitor.size())
                {
                    warn!(label, error = %e, "failed to spawn overlay for new monitor");
                }
            }
        }
    }
}

/// Close every overlay window for `prefix` across all monitors.
fn close_overlay(app: &AppHandle, prefix: &str) {
    for w in app.webview_windows().values() {
        if is_overlay_label(w.label(), prefix) {
            if let Err(e) = w.close() {
                warn!(label = w.label(), error = %e, "failed to close overlay window");
            }
        }
    }
}

/// Open the always-on-top Deep Work window across all monitors.
pub fn open_focus(app: &AppHandle) -> tauri::Result<()> {
    open_overlay(app, "focus")
}

/// Close the Deep Work windows if open.
pub fn close_focus(app: &AppHandle) {
    close_overlay(app, "focus");
}

/// Open the mandatory-break overlay across all monitors.
pub fn open_break(app: &AppHandle) -> tauri::Result<()> {
    open_overlay(app, "break")
}

/// Open the break overlay in self-contained **test** mode (`?test=1`): a short
/// preview that rings and counts down from one minute without involving the
/// engine, sessions, score, or enforcement. Closed via [`close_break`].
pub fn open_break_test(app: &AppHandle) -> tauri::Result<()> {
    open_overlay_url(app, "break", "index.html#/break-test", "Break (test)")
}

/// Close the break overlay windows if open.
pub fn close_break(app: &AppHandle) {
    close_overlay(app, "break");
}
