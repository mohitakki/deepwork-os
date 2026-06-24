//! IPC error envelope. Every command returns `Result<T, AppErrorDto>`.

use serde::Serialize;
use ts_rs::TS;

use crate::application::error::AppError;

/// Serializable error returned to the frontend as `{ code, message, details? }`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct AppErrorDto {
    pub code: String,
    pub message: String,
    #[ts(optional)]
    pub details: Option<String>,
}

impl From<AppError> for AppErrorDto {
    fn from(e: AppError) -> Self {
        AppErrorDto {
            code: e.code().to_string(),
            message: e.to_string(),
            details: None,
        }
    }
}

/// Result alias for IPC commands.
pub type IpcResult<T> = Result<T, AppErrorDto>;
