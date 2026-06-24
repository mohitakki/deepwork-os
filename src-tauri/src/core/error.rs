//! Domain error types for the `core` layer.
//!
//! These are pure, typed errors with no I/O concerns. Higher layers map them
//! onto application/IPC errors. Never `panic!` for a recoverable condition.

use thiserror::Error;

/// Errors produced by pure domain logic (validation, resolution, state).
#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum DomainError {
    /// A schedule block had `end_minute <= start_minute` or fell outside `[0, 1440]`.
    #[error("invalid block time range: start={start}, end={end} (must satisfy 0 <= start < end <= 1440)")]
    InvalidBlockRange { start: i32, end: i32 },

    /// Two blocks in the same schedule overlap in time.
    #[error("blocks overlap: '{a}' [{a_start}-{a_end}) and '{b}' [{b_start}-{b_end})")]
    OverlappingBlocks {
        a: String,
        a_start: i32,
        a_end: i32,
        b: String,
        b_start: i32,
        b_end: i32,
    },

    /// A required label/name was empty or whitespace-only.
    #[error("empty {field}")]
    EmptyField { field: &'static str },

    /// A string did not parse into a known enum variant.
    #[error("invalid {kind} value: '{value}'")]
    InvalidEnum { kind: &'static str, value: String },

    /// A minute-of-day value was outside `[0, 1440)`.
    #[error("minute-of-day out of range: {0} (expected 0..1440)")]
    MinuteOutOfRange(i32),
}

/// Convenience result alias for domain operations.
pub type DomainResult<T> = Result<T, DomainError>;
