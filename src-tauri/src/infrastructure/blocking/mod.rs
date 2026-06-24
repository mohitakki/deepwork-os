//! Enforcement provider adapters.
//!
//! `mock` holds the MVP no-op providers. The `windows` submodule (Phase 3) will
//! add `WindowsHostsBlockProvider` / `WindowsProcessBlockProvider` behind the
//! same traits and a privileged helper.

pub mod mock;

#[cfg(windows)]
pub mod windows;
