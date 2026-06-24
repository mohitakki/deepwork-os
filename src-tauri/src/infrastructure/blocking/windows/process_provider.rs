//! `WindowsProcessBlockProvider` — real application blocking by terminating
//! same-user processes (no elevation needed). `prevent_launch` is best-effort
//! and honestly reported as unavailable.

use std::sync::Mutex;

use async_trait::async_trait;
use sysinfo::{ProcessesToUpdate, System};
use tracing::info;

use crate::application::error::AppResult;
use crate::application::ports::{AppBlockProvider, AppProviderStatus};

/// Process names we will never terminate, regardless of user configuration.
const CRITICAL: &[&str] = &[
    "system",
    "registry",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "explorer",
    "dwm",
    "ctfmon",
    "fontdrvhost",
    "spoolsv",
    "deepwork-os",
    "deepwork-helper",
];

/// Normalize a process / app name for comparison: lowercase, drop `.exe`.
fn normalize(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .trim_end_matches(".exe")
        .to_string()
}

fn is_critical(normalized: &str) -> bool {
    CRITICAL.contains(&normalized)
}

/// Whether a running process `proc_name` matches a configured blocklist `entry`.
fn name_matches(proc_name: &str, entry: &str) -> bool {
    let p = normalize(proc_name);
    let e = normalize(entry);
    !e.is_empty() && p == e && !is_critical(&p)
}

pub struct WindowsProcessBlockProvider {
    blocklist: Mutex<Vec<String>>,
    sys: Mutex<System>,
}

impl Default for WindowsProcessBlockProvider {
    fn default() -> Self {
        Self {
            blocklist: Mutex::new(Vec::new()),
            sys: Mutex::new(System::new()),
        }
    }
}

impl WindowsProcessBlockProvider {
    pub fn new() -> Self {
        Self::default()
    }

    fn running_matches(&self) -> Vec<String> {
        let blocklist = self.blocklist.lock().expect("poisoned").clone();
        if blocklist.is_empty() {
            return Vec::new();
        }
        let mut sys = self.sys.lock().expect("poisoned");
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let mut found = Vec::new();
        for proc_ in sys.processes().values() {
            let name = proc_.name().to_string_lossy().to_string();
            if blocklist.iter().any(|entry| name_matches(&name, entry)) && !found.contains(&name) {
                found.push(name);
            }
        }
        found
    }
}

#[async_trait]
impl AppBlockProvider for WindowsProcessBlockProvider {
    async fn detect_running(&self) -> AppResult<Vec<String>> {
        Ok(self.running_matches())
    }

    async fn close(&self, app: &str) -> AppResult<()> {
        let mut sys = self.sys.lock().expect("poisoned");
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let mut killed = 0;
        for proc_ in sys.processes().values() {
            let name = proc_.name().to_string_lossy().to_string();
            if name_matches(&name, app) && proc_.kill() {
                killed += 1;
            }
        }
        if killed > 0 {
            info!(app, killed, "terminated blocked application");
        }
        Ok(())
    }

    async fn prevent_launch(&self, apps: &[String]) -> AppResult<()> {
        // No true prevention without a driver; we store the set so detect/close
        // can act on it. Capability is reported honestly as false.
        *self.blocklist.lock().expect("poisoned") = apps.to_vec();
        Ok(())
    }

    async fn status(&self) -> AppResult<AppProviderStatus> {
        Ok(AppProviderStatus {
            name: "windows-process".into(),
            active: true,
            enforcing: true,
            can_prevent_launch: false,
            running_blocked: self.running_matches(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_is_case_and_extension_insensitive() {
        assert!(name_matches("Discord.exe", "discord"));
        assert!(name_matches("steam.exe", "Steam"));
        assert!(name_matches("Telegram.exe", "telegram.exe"));
        assert!(!name_matches("Code.exe", "discord"));
    }

    #[test]
    fn never_matches_critical_processes() {
        assert!(!name_matches("explorer.exe", "explorer"));
        assert!(!name_matches("svchost.exe", "svchost"));
        assert!(!name_matches("lsass.exe", "lsass"));
        assert!(!name_matches("deepwork-helper.exe", "deepwork-helper"));
    }

    #[test]
    fn empty_entry_never_matches() {
        assert!(!name_matches("Discord.exe", ""));
    }
}
