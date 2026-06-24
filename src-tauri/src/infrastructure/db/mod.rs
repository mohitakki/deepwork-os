//! SQLite connection pool, migrations, and repository implementations.

pub mod schedule_repo;
pub mod score_repo;
pub mod session_repo;
pub mod violation_repo;

use std::path::Path;
use std::str::FromStr;

use chrono::Utc;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use sqlx::ConnectOptions;

use crate::application::error::{AppError, AppResult};

/// Embedded, forward-only migrations from `src-tauri/migrations/`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Open (creating if needed) the SQLite pool at `db_path` and run migrations.
pub async fn connect_and_migrate(db_path: &Path) -> AppResult<SqlitePool> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Repository(format!("create db dir: {e}")))?;
    }

    let url = format!("sqlite://{}", db_path.to_string_lossy());
    let opts = SqliteConnectOptions::from_str(&url)
        .map_err(|e| AppError::Repository(format!("bad sqlite url: {e}")))?
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5))
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .log_statements(tracing::log::LevelFilter::Debug);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .map_err(|e| AppError::Repository(format!("connect: {e}")))?;

    MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| AppError::Repository(format!("migrate: {e}")))?;

    Ok(pool)
}

/// Open an in-memory database (used by tests) with migrations applied.
pub async fn connect_in_memory() -> AppResult<SqlitePool> {
    let opts = SqliteConnectOptions::from_str("sqlite::memory:")
        .map_err(|e| AppError::Repository(format!("bad sqlite url: {e}")))?
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .map_err(|e| AppError::Repository(format!("connect: {e}")))?;
    MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| AppError::Repository(format!("migrate: {e}")))?;
    Ok(pool)
}

/// Ensure a single local user exists and return its id.
pub async fn ensure_default_user(pool: &SqlitePool) -> AppResult<String> {
    let existing: Option<(String,)> = sqlx::query_as("SELECT id FROM users LIMIT 1")
        .fetch_optional(pool)
        .await
        .map_err(map_sqlx)?;
    if let Some((id,)) = existing {
        return Ok(id);
    }
    let id = new_id();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO users (id, display_name, settings_json, created_at, updated_at)
         VALUES (?, 'Me', '{}', ?, ?)",
    )
    .bind(&id)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(map_sqlx)?;
    Ok(id)
}

/// A fresh UUID v4 string.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Current UTC time as an ISO-8601 / RFC3339 string.
pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// Map a sqlx error onto an application repository error.
pub fn map_sqlx(e: sqlx::Error) -> AppError {
    AppError::Repository(e.to_string())
}

/// Convert a 0/1 integer to a bool.
pub fn to_bool(i: i64) -> bool {
    i != 0
}

/// Convert a bool to a 0/1 integer.
pub fn to_int(b: bool) -> i64 {
    i64::from(b)
}
