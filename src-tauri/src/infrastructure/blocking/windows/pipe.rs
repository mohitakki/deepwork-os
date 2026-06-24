//! Local IPC protocol between the main app (normal privilege) and the privileged
//! helper (elevated). One JSON request → one JSON response over a named pipe.

use std::io;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ClientOptions;

/// The named pipe the helper serves on.
pub const PIPE_NAME: &str = r"\\.\pipe\deepworkos-helper";

/// Commands the main app sends to the elevated helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum HelperCommand {
    /// Liveness check.
    Ping,
    /// Replace the managed hosts region with these domains.
    Block { domains: Vec<String> },
    /// Remove the managed hosts region.
    Unblock,
    /// Ask the helper to exit.
    Shutdown,
}

/// The helper's reply.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelperResponse {
    pub ok: bool,
    pub message: String,
}

impl HelperResponse {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
        }
    }
    pub fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
        }
    }
}

/// Create a named-pipe server instance reachable by the normal-privilege app
/// even though the helper runs elevated.
///
/// An elevated (high-integrity) process's pipe is, by default, unreachable from
/// the medium-integrity main app. We attach a security descriptor that grants
/// all users access (`D:(A;;GA;;;WD)`) and labels the object low-integrity
/// (`S:(ML;;NW;;;LW)`) so the lower-integrity client may connect and write.
pub fn create_server(
    first_instance: bool,
) -> io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use std::ffi::c_void;

    use tokio::net::windows::named_pipe::ServerOptions;
    use windows::core::w;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

    let sddl = w!("D:(A;;GA;;;WD)S:(ML;;NW;;;LW)");
    let mut psd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &mut psd, None)
            .map_err(|e| io::Error::other(format!("SDDL convert failed: {e}")))?;
    }

    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: false.into(),
    };

    let result = unsafe {
        ServerOptions::new()
            .first_pipe_instance(first_instance)
            .create_with_security_attributes_raw(PIPE_NAME, &mut sa as *mut _ as *mut c_void)
    };

    // The kernel copies the descriptor into the pipe object; free our copy.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
    result
}

/// Connect to the helper pipe and exchange one command/response.
///
/// Returns an `io::Error` (typically `NotFound`) if the helper isn't running, so
/// the caller can decide to spawn it elevated and retry.
pub async fn send_command(cmd: &HelperCommand) -> io::Result<HelperResponse> {
    let mut client = ClientOptions::new().open(PIPE_NAME)?;

    let mut payload = serde_json::to_vec(cmd).map_err(io::Error::other)?;
    payload.push(b'\n');
    client.write_all(&payload).await?;
    client.flush().await?;

    let mut reader = BufReader::new(client);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    serde_json::from_str(line.trim()).map_err(io::Error::other)
}
