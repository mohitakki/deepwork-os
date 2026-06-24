//! Managed application state shared across IPC commands.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::sync::Mutex;
use ts_rs::TS;

use crate::application::engine::EngineHandle;
use crate::application::error::AppResult;
use crate::application::event_bus::EventBus;
use crate::application::ports::NotificationService;
use crate::application::services::AppServices;
use crate::infrastructure::db::map_sqlx;

/// User-facing settings (persisted in `users.settings_json`).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct Settings {
    pub blocklist: Vec<String>,
    pub app_blocklist: Vec<String>,
    pub notifications_enabled: bool,
    pub enforcement_on: bool,
    /// Launch the app automatically when the user logs into the OS. Defaults to
    /// `true` so a fresh install starts on boot with no manual action. The
    /// startup reconciler ([`super::ensure_autostart`]) honors this value, so
    /// turning it off here persists across reboots.
    #[serde(default = "default_true")]
    pub autostart_on: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            blocklist: vec![
                "youtube.com".into(),
                "instagram.com".into(),
                "x.com".into(),
                "reddit.com".into(),
            ],
            app_blocklist: vec!["Discord".into(), "Steam".into()],
            notifications_enabled: true,
            enforcement_on: true,
            autostart_on: true,
        }
    }
}

/// Tauri-managed application state.
pub struct AppState {
    pub services: AppServices,
    pub engine: EngineHandle,
    pub bus: EventBus,
    pub settings: Mutex<Settings>,
    pub notifier: Arc<dyn NotificationService>,
    pub pool: SqlitePool,
    pub user_id: String,
}

/// Load settings from the user row, falling back to defaults.
pub async fn load_settings(pool: &SqlitePool, user_id: &str) -> AppResult<Settings> {
    let row = sqlx::query("SELECT settings_json FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(map_sqlx)?;
    let json: String = row
        .map(|r| r.get::<String, _>("settings_json"))
        .unwrap_or_else(|| "{}".to_string());
    Ok(serde_json::from_str(&json).unwrap_or_default())
}

/// Persist settings into the user row.
pub async fn save_settings(pool: &SqlitePool, user_id: &str, settings: &Settings) -> AppResult<()> {
    let json = serde_json::to_string(settings)
        .map_err(|e| crate::application::error::AppError::Internal(e.to_string()))?;
    sqlx::query("UPDATE users SET settings_json = ?, updated_at = ? WHERE id = ?")
        .bind(json)
        .bind(crate::infrastructure::db::now_iso())
        .bind(user_id)
        .execute(pool)
        .await
        .map_err(map_sqlx)?;
    Ok(())
}
