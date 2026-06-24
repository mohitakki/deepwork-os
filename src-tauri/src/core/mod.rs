//! # Core domain layer
//!
//! Pure domain logic with **no I/O, no Tauri, no SQL**. Everything here is
//! deterministic and unit-testable in isolation. Outer layers depend inward on
//! this module; it depends on nothing but `std` and small utility crates
//! (`serde`, `ts-rs`).
//!
//! Refer to this module as `crate::core` throughout the crate to avoid clashing
//! with the `::core` standard library crate.

pub mod entities;
pub mod error;
pub mod rules;
pub mod scoring;
pub mod session_state;
pub mod time;

pub use error::{DomainError, DomainResult};
