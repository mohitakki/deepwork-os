//! DeepWork OS privileged helper (Windows).
//!
//! Runs **elevated** (launched via UAC by the main app) and serves a named pipe.
//! Its sole job is to apply/remove the managed region of the `hosts` file on
//! request — the one operation that needs administrator rights. It validates
//! every request, only ever touches its own marked region, flushes DNS, and
//! audits actions to a log file. Idle-exits so an elevated process never lingers.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    helper::run().await;
}

#[cfg(not(windows))]
fn main() {
    eprintln!("deepwork-helper is Windows-only.");
}

#[cfg(windows)]
mod helper {
    use std::io::Write;
    use std::time::Duration;

    use deepwork_os_lib::infrastructure::blocking::windows::flush_dns;
    use deepwork_os_lib::infrastructure::blocking::windows::hosts;
    use deepwork_os_lib::infrastructure::blocking::windows::pipe::{
        create_server, HelperCommand, HelperResponse,
    };
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::NamedPipeServer;

    const IDLE_TIMEOUT: Duration = Duration::from_secs(600);

    fn audit(msg: &str) {
        let path = std::env::temp_dir().join("deepwork-helper.log");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{msg}");
        }
    }

    pub async fn run() {
        // Single instance: if the pipe already exists, another helper is serving.
        let mut server = match create_server(true) {
            Ok(s) => s,
            Err(e) => {
                audit(&format!("could not create pipe (already running?): {e}"));
                return;
            }
        };
        audit("helper started");

        loop {
            match tokio::time::timeout(IDLE_TIMEOUT, server.connect()).await {
                Err(_) => {
                    audit("idle timeout, exiting");
                    break;
                }
                Ok(Err(e)) => {
                    audit(&format!("connect error: {e}"));
                    break;
                }
                Ok(Ok(())) => {}
            }

            let connected = server;
            // Pre-create the next instance so a client never races a missing pipe.
            server = match create_server(false) {
                Ok(s) => s,
                Err(e) => {
                    audit(&format!("could not create next pipe instance: {e}"));
                    let _ = handle(connected).await;
                    break;
                }
            };

            if handle(connected).await {
                audit("shutdown requested, exiting");
                break;
            }
        }
    }

    /// Handle one connection. Returns `true` if asked to shut down.
    async fn handle(stream: NamedPipeServer) -> bool {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        if reader.read_line(&mut line).await.is_err() {
            return false;
        }

        let (response, shutdown) = match serde_json::from_str::<HelperCommand>(line.trim()) {
            Ok(cmd) => dispatch(cmd),
            Err(e) => (HelperResponse::err(format!("bad command: {e}")), false),
        };

        if let Ok(mut payload) = serde_json::to_vec(&response) {
            payload.push(b'\n');
            let mut stream = reader.into_inner();
            let _ = stream.write_all(&payload).await;
            let _ = stream.flush().await;
        }
        shutdown
    }

    fn dispatch(cmd: HelperCommand) -> (HelperResponse, bool) {
        match cmd {
            HelperCommand::Ping => (HelperResponse::ok("pong"), false),
            HelperCommand::Shutdown => (HelperResponse::ok("bye"), true),
            HelperCommand::Block { domains } => (apply(&domains), false),
            HelperCommand::Unblock => (apply(&[]), false),
        }
    }

    /// Rewrite only the managed region; never touches anything else.
    fn apply(domains: &[String]) -> HelperResponse {
        let current = hosts::read_hosts().unwrap_or_default();
        let updated = hosts::apply_block(&current, domains);
        if updated == current {
            return HelperResponse::ok("no change");
        }
        match hosts::write_hosts(&updated) {
            Ok(()) => {
                flush_dns();
                audit(&format!("applied block: {} domain(s)", domains.len()));
                HelperResponse::ok(format!("applied {} domain(s)", domains.len()))
            }
            Err(e) => {
                audit(&format!("write failed: {e}"));
                HelperResponse::err(format!("hosts write failed: {e}"))
            }
        }
    }
}
