//! # Infrastructure layer
//!
//! Concrete adapters implementing the `application::ports`. Depends on
//! `application` + `core`; nothing depends inward on it.

pub mod ai;
pub mod blocking;
pub mod clock;
pub mod db;
pub mod notifications;
