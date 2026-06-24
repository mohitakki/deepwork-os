//! DeepWork OS — library crate root.
//!
//! Layering (dependencies point inward): `ipc → application → core`, and
//! `infrastructure → application/core`. See `CLAUDE.md` and `PRD.md` §4.
//!
//! The Tauri entry point is [`run`], wired in `ipc::bootstrap` once the outer
//! layers are in place.

pub mod application;
pub mod core;
pub mod infrastructure;
pub mod ipc;

/// Application entry point invoked by `main.rs`. Delegates to the IPC bootstrap.
pub fn run() {
    ipc::run();
}
