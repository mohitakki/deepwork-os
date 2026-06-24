//! `WindowsHostsBlockProvider` — real website blocking via the `hosts` file,
//! applied by the elevated helper. Degrades to log-only if elevation is denied.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use tracing::{info, warn};

use super::pipe::{send_command, HelperCommand};
use super::{helper_path, spawn_helper_elevated};
use crate::application::error::{AppError, AppResult};
use crate::application::ports::{BlockProvider, ProviderStatus};

/// Blocks websites by editing the managed hosts region through the helper.
#[derive(Default)]
pub struct WindowsHostsBlockProvider {
    enforcing: AtomicBool,
    blocked_count: AtomicI32,
    /// Once elevation is declined we stop prompting for the rest of the session.
    elevation_denied: AtomicBool,
}

impl WindowsHostsBlockProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Send a command, spawning the elevated helper on demand if it isn't running.
    async fn ensure_and_send(&self, cmd: HelperCommand) -> Result<(), String> {
        // Fast path: helper already running.
        match send_command(&cmd).await {
            Ok(r) if r.ok => return Ok(()),
            Ok(r) => return Err(r.message),
            Err(_) => { /* not running — fall through to elevate */ }
        }

        if self.elevation_denied.load(Ordering::Relaxed) {
            return Err("elevation previously denied this session".into());
        }

        let exe = helper_path().ok_or("could not locate helper executable")?;
        if !exe.exists() {
            return Err(format!("helper not found at {}", exe.display()));
        }
        if let Err(e) = spawn_helper_elevated(&exe) {
            self.elevation_denied.store(true, Ordering::Relaxed);
            return Err(e);
        }

        // Wait for the helper's pipe to come up, then send.
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Ok(r) = send_command(&cmd).await {
                return if r.ok { Ok(()) } else { Err(r.message) };
            }
        }
        Err("helper did not become available".into())
    }
}

#[async_trait]
impl BlockProvider for WindowsHostsBlockProvider {
    async fn block(&self, domains: &[String]) -> AppResult<()> {
        let cmd = HelperCommand::Block {
            domains: domains.to_vec(),
        };
        match self.ensure_and_send(cmd).await {
            Ok(()) => {
                self.enforcing.store(true, Ordering::Relaxed);
                self.blocked_count
                    .store(domains.len() as i32, Ordering::Relaxed);
                info!(count = domains.len(), "hosts block applied");
                Ok(())
            }
            Err(e) => {
                self.enforcing.store(false, Ordering::Relaxed);
                warn!(error = %e, "hosts block unavailable — degrading to log-only");
                Err(AppError::Provider(e))
            }
        }
    }

    async fn unblock(&self) -> AppResult<()> {
        // Always attempt to remove the region (re-elevating if the helper exited).
        if let Err(e) = self.ensure_and_send(HelperCommand::Unblock).await {
            warn!(error = %e, "hosts unblock could not be confirmed");
        }
        self.enforcing.store(false, Ordering::Relaxed);
        self.blocked_count.store(0, Ordering::Relaxed);
        Ok(())
    }

    async fn status(&self) -> AppResult<ProviderStatus> {
        Ok(ProviderStatus {
            name: "windows-hosts".into(),
            active: self.enforcing.load(Ordering::Relaxed),
            enforcing: self.enforcing.load(Ordering::Relaxed),
            blocked_count: self.blocked_count.load(Ordering::Relaxed),
        })
    }
}
