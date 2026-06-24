//! Application-layer error type.

use thiserror::Error;

use crate::core::DomainError;

/// Errors surfaced by use cases / the engine. Wraps domain errors and adapter
/// failures (reported as strings to keep `application` free of infra types).
#[derive(Debug, Error)]
pub enum AppError {
    /// A pure domain rule was violated.
    #[error(transparent)]
    Domain(#[from] DomainError),

    /// A repository / persistence operation failed.
    #[error("repository error: {0}")]
    Repository(String),

    /// A provider (blocking, notifications) failed.
    #[error("provider error: {0}")]
    Provider(String),

    /// The requested entity was not found.
    #[error("not found: {0}")]
    NotFound(String),

    /// Invalid input that isn't a pure-domain concern (e.g. unknown id format).
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// An unexpected internal failure.
    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    /// Stable machine-readable error code for the IPC envelope.
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Domain(_) => "domain_error",
            AppError::Repository(_) => "repository_error",
            AppError::Provider(_) => "provider_error",
            AppError::NotFound(_) => "not_found",
            AppError::InvalidInput(_) => "invalid_input",
            AppError::Internal(_) => "internal_error",
        }
    }
}

/// Convenience result alias for use cases.
pub type AppResult<T> = Result<T, AppError>;
