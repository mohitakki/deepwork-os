//! Tauri-backed [`NotificationService`] using `tauri-plugin-notification`.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::application::error::{AppError, AppResult};
use crate::application::ports::NotificationService;

/// Shows real OS notifications, honoring the enabled toggle.
pub struct TauriNotifier {
    app: AppHandle,
    enabled: AtomicBool,
}

impl TauriNotifier {
    pub fn new(app: AppHandle, enabled: bool) -> Self {
        Self {
            app,
            enabled: AtomicBool::new(enabled),
        }
    }
}

#[async_trait]
impl NotificationService for TauriNotifier {
    async fn notify(&self, title: &str, body: &str) -> AppResult<()> {
        if !self.enabled.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|e| AppError::Provider(format!("notification: {e}")))?;
        Ok(())
    }

    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }
}
