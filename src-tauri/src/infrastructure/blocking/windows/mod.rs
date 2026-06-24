//! Real Windows enforcement (Phase 3).
//!
//! - [`host_provider`] blocks websites by editing the `hosts` file via an
//!   elevated helper (UAC once per session), degrading to log-only if elevation
//!   is denied.
//! - [`process_provider`] blocks apps by terminating same-user processes
//!   (no elevation required).

pub mod host_provider;
pub mod hosts;
pub mod pipe;
pub mod process_provider;

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

/// `CREATE_NO_WINDOW` — keep helper/child consoles hidden.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Flush the DNS resolver cache so hosts changes take effect immediately.
pub fn flush_dns() {
    let _ = Command::new("ipconfig")
        .arg("/flushdns")
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Path to the bundled privileged helper, next to the current executable.
pub fn helper_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let candidate = dir.join("deepwork-helper.exe");
    Some(candidate)
}

/// Launch the helper elevated via `ShellExecuteW("runas", ...)`. Triggers a UAC
/// prompt. Returns `Ok` if the OS accepted the launch request (the user may
/// still cancel, surfaced as an error here when declined).
pub fn spawn_helper_elevated(exe: &std::path::Path) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(exe.to_string_lossy().as_ref());

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_HIDE,
        )
    };

    // ShellExecuteW returns a value > 32 on success (legacy HINSTANCE contract).
    let code = result.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW(runas) failed or was declined (code {code})"
        ))
    }
}
