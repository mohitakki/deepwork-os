//! Mock enforcement providers (PRD §F4/§F5/§F6).
//!
//! These are the MVP defaults: they record intent in memory and emit no OS
//! changes, so the engine and UI are fully testable with zero OS risk. Real
//! Windows providers (Phase 3) implement the same traits behind the privileged
//! helper.

use std::sync::Mutex;

use async_trait::async_trait;
use tracing::info;

use crate::application::error::AppResult;
use crate::application::ports::{
    AppBlockProvider, AppProviderStatus, BlockProvider, BreakVerifier, ProviderStatus,
};

/// Records intended website blocks without touching the OS.
#[derive(Default)]
pub struct MockBlockProvider {
    blocked: Mutex<Vec<String>>,
}

#[async_trait]
impl BlockProvider for MockBlockProvider {
    async fn block(&self, domains: &[String]) -> AppResult<()> {
        let mut g = self.blocked.lock().expect("poisoned");
        *g = domains.to_vec();
        info!(target: "enforcement", count = g.len(), "mock website block");
        Ok(())
    }

    async fn unblock(&self) -> AppResult<()> {
        self.blocked.lock().expect("poisoned").clear();
        info!(target: "enforcement", "mock website unblock");
        Ok(())
    }

    async fn status(&self) -> AppResult<ProviderStatus> {
        let g = self.blocked.lock().expect("poisoned");
        Ok(ProviderStatus {
            name: "mock-website".into(),
            active: !g.is_empty(),
            enforcing: false,
            blocked_count: g.len() as i32,
        })
    }
}

/// Records intended app blocks and can simulate a running blocked app.
#[derive(Default)]
pub struct MockAppBlockProvider {
    /// Apps reported as "currently running" for simulation.
    running: Mutex<Vec<String>>,
    closed: Mutex<Vec<String>>,
}

impl MockAppBlockProvider {
    /// Simulate a set of running blocked apps (Phase 2 distraction simulation).
    pub fn simulate_running(&self, apps: Vec<String>) {
        *self.running.lock().expect("poisoned") = apps;
    }
}

#[async_trait]
impl AppBlockProvider for MockAppBlockProvider {
    async fn detect_running(&self) -> AppResult<Vec<String>> {
        Ok(self.running.lock().expect("poisoned").clone())
    }

    async fn close(&self, app: &str) -> AppResult<()> {
        self.closed.lock().expect("poisoned").push(app.to_string());
        self.running.lock().expect("poisoned").retain(|a| a != app);
        info!(target: "enforcement", app, "mock app close");
        Ok(())
    }

    async fn prevent_launch(&self, apps: &[String]) -> AppResult<()> {
        info!(target: "enforcement", count = apps.len(), "mock prevent-launch (no-op)");
        Ok(())
    }

    async fn status(&self) -> AppResult<AppProviderStatus> {
        Ok(AppProviderStatus {
            name: "mock-application".into(),
            active: true,
            enforcing: false,
            can_prevent_launch: false, // honest: the mock cannot
            running_blocked: self.running.lock().expect("poisoned").clone(),
        })
    }
}

/// Manual break verification: completable once a configured fraction of the
/// break has elapsed (default: the full duration).
pub struct ManualVerifier {
    pub required_ratio: f64,
}

impl ManualVerifier {
    pub fn new(required_ratio: f64) -> Self {
        Self {
            required_ratio: required_ratio.clamp(0.0, 1.0),
        }
    }
}

impl Default for ManualVerifier {
    fn default() -> Self {
        Self::new(1.0)
    }
}

#[async_trait]
impl BreakVerifier for ManualVerifier {
    async fn can_complete(&self, elapsed_seconds: i64, required_seconds: i64) -> bool {
        elapsed_seconds as f64 >= required_seconds as f64 * self.required_ratio
    }

    fn name(&self) -> &'static str {
        "manual"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_block_records_domains() {
        let p = MockBlockProvider::default();
        p.block(&["youtube.com".into(), "x.com".into()])
            .await
            .unwrap();
        assert_eq!(p.status().await.unwrap().blocked_count, 2);
        p.unblock().await.unwrap();
        assert_eq!(p.status().await.unwrap().blocked_count, 0);
    }

    #[tokio::test]
    async fn mock_app_close_removes_running() {
        let p = MockAppBlockProvider::default();
        p.simulate_running(vec!["Discord".into()]);
        assert_eq!(p.detect_running().await.unwrap(), vec!["Discord"]);
        p.close("Discord").await.unwrap();
        assert!(p.detect_running().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn manual_verifier_requires_full_duration_by_default() {
        let v = ManualVerifier::default();
        assert!(!v.can_complete(59, 60).await);
        assert!(v.can_complete(60, 60).await);
    }
}
