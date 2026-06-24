//! # Application layer
//!
//! Use cases and orchestration. Depends on [`crate::core`] plus the trait
//! **ports** defined here; never on infrastructure types. Contains the Schedule
//! Engine, the in-process event bus, and the use-case services.

pub mod engine;
pub mod error;
pub mod event_bus;
pub mod ports;
pub mod services;

pub use error::{AppError, AppResult};
pub use event_bus::{DomainEvent, EngineSnapshot, EventBus};
