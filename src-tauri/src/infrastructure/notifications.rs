//! Notification adapters.
//!
//! [`LoggingNotifier`] is the dependency-free default used by the engine and in
//! tests; it records notifications via `tracing`. The Tauri-backed notifier
//! (wrapping `tauri-plugin-notification`) lives in the IPC layer where the
//! `AppHandle` is available.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use tracing::info;

use crate::application::error::AppResult;
use crate::application::ports::NotificationService;

/// A notifier that logs instead of showing OS notifications.
pub struct LoggingNotifier {
    enabled: AtomicBool,
}

impl LoggingNotifier {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: AtomicBool::new(enabled),
        }
    }
}

impl Default for LoggingNotifier {
    fn default() -> Self {
        Self::new(true)
    }
}

#[async_trait]
impl NotificationService for LoggingNotifier {
    async fn notify(&self, title: &str, body: &str) -> AppResult<()> {
        if self.enabled.load(Ordering::Relaxed) {
            info!(target: "notification", %title, %body, "notify");
        }
        Ok(())
    }

    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }
}
