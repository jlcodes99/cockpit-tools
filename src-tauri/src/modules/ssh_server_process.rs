//! Own the SSH child and its stdin for the full command lifetime.
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::time::timeout;

pub(crate) async fn output(
    mut command: Command,
    duration: Duration,
    payload: Option<String>,
) -> Result<Output, String> {
    command
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if payload.is_some() {
        command.stdin(Stdio::piped());
    }
    // Include writing stdin: a stalled SSH handshake can leave write_all
    // pending before wait_with_output ever begins. Dropping the timed-out
    // future also terminates its owned child and releases both output pipes.
    timeout(duration, async {
        let mut child = command
            .spawn()
            .map_err(|e| format!("ssh_binary_missing: {e}"))?;
        if let Some(payload) = payload {
            let mut stdin = child
                .stdin
                .take()
                .ok_or("ssh_connection_failed: stdin unavailable")?;
            stdin
                .write_all(payload.as_bytes())
                .await
                .map_err(|e| format!("ssh_connection_failed: {e}"))?;
            drop(stdin);
        }
        child
            .wait_with_output()
            .await
            .map_err(|e| format!("ssh_connection_failed: {e}"))
    })
    .await
    .map_err(|_| "ssh_connection_failed: SSH command timed out".to_string())?
}

pub(super) struct ReverseForward {
    child: Child,
    remote_port: u16,
}

impl ReverseForward {
    pub(super) fn remote_port(&self) -> u16 {
        self.remote_port
    }

    pub(super) fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

pub(super) async fn reverse_forward<F: std::future::Future<Output = Result<(), String>>>(
    command: impl Fn(u16) -> Command,
    local_port: u16,
    previous_port: Option<u16>,
    duration: Duration,
    verify_before_retry: impl FnOnce() -> F,
) -> Result<ReverseForward, String> {
    timeout(duration, async {
        if let Some(port) = previous_port {
            if let Some(forward) = start_forward(command(port), local_port, port).await? {
                return Ok(forward);
            }
            // The binding, target or service can change while ssh is connecting.
            verify_before_retry().await?;
        }
        // Only a refused fixed port can fall through to one server allocation.
        start_forward(command(0), local_port, 0).await?
            .ok_or_else(|| "SSH did not allocate a remote port".to_string())
    })
    .await
    .map_err(|_| "SSH reverse forwarding timed out".to_string())?
}

/// A running turn can only use this exact old port. Do not create an unrelated
/// listener if another process still owns it.
pub(super) async fn restore_fixed_forward(
    command: Command,
    local_port: u16,
    port: u16,
    duration: Duration,
) -> Result<Option<ReverseForward>, String> {
    timeout(duration, start_forward(command, local_port, port)).await
        .map_err(|_| "SSH reverse forwarding timed out".to_string())?
}

async fn start_forward(
    mut command: Command,
    local_port: u16,
    requested: u16,
) -> Result<Option<ReverseForward>, String> {
    let mut child = command.kill_on_drop(true)
        // The remote session waits for EOF. Even a crashed parent releases its pipe.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("ssh_binary_missing: {error}"))?;
    let mut stderr = BufReader::new(child.stderr.take().ok_or("SSH stderr unavailable")?);
    let Some(remote_port) = wait_for_forward(&mut stderr, local_port, requested).await? else {
        return Ok(None);
    };
    // Continue draining until the tunnel is closed so diagnostics cannot block ssh.
    tokio::spawn(async move {
        let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    });
    Ok(Some(ReverseForward { child, remote_port }))
}

async fn wait_for_forward(
    stderr: &mut BufReader<ChildStderr>,
    local_port: u16,
    requested: u16,
) -> Result<Option<u16>, String> {
    // OpenSSH reports the server-selected port after sshd acknowledges the request.
    let destination = format!(" for remote forward to 127.0.0.1:{local_port}");
    // OpenSSH emits "Allocated port" only for dynamic forwards. For a
    // fixed port use the acknowledgement for this exact listener and target.
    let endpoints = format!("listen 127.0.0.1:{requested}, connect 127.0.0.1:{local_port}");
    let accepted = format!("debug1: remote forward success for: {endpoints}");
    let refused = format!("debug1: remote forward failure for: {endpoints}");
    let mut buffer = Vec::new();
    let mut diagnostic = "SSH closed before confirming remote forwarding".to_string();
    loop {
        buffer.clear();
        if stderr
            .read_until(b'\n', &mut buffer)
            .await
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err(diagnostic);
        }
        let line = String::from_utf8_lossy(&buffer);
        let line = line.trim();
        // GatewayPorts notices describe sshd's binding policy. A confirmed port
        // remains usable through the remote loopback address under that policy.
        if requested == 0 {
            if let Some(port) = allocated_forward_port(line, &destination) {
                return Ok(Some(port));
            }
        } else if line == accepted {
            return Ok(Some(requested));
        } else if line == refused {
            return Ok(None);
        }
        if !line.is_empty() && !line.starts_with("debug") {
            diagnostic = line.to_string();
        }
    }
}

fn allocated_forward_port(line: &str, destination: &str) -> Option<u16> {
    let port = line
        .strip_prefix("Allocated port ")?
        .strip_suffix(destination)?;
    port.parse::<std::num::NonZeroU16>()
        .ok()
        .map(|port| port.get())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn ssh_fixture(log: &str) -> Command {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            r#"printf '%s\n' "$1" >&2; exec cat >/dev/null"#,
            "ssh",
            log,
        ]);
        command
    }

    #[tokio::test]
    async fn reverse_forward_reuses_the_confirmed_listener_or_reallocates_once_on_refusal() {
        for (reply, expected, attempts) in [
            ("success", 41001, vec![41001]),
            ("failure", 41002, vec![41001, 0]),
        ] {
            let calls = RefCell::new(Vec::new());
            let mut forward = reverse_forward(
                |port| {
                    calls.borrow_mut().push(port);
                    if port == 0 {
                        ssh_fixture("Allocated port 41002 for remote forward to 127.0.0.1:8787")
                    } else {
                        ssh_fixture(&format!(
                            "debug1: remote forward success for: listen 127.0.0.1:41001, connect 127.0.0.1:9999\n\
                             debug1: remote forward {reply} for: listen 127.0.0.1:{port}, connect 127.0.0.1:8787"
                        ))
                    }
                },
                8787, Some(41001), Duration::from_secs(3), || async { Ok(()) },
            ).await.unwrap();
            assert_eq!(calls.into_inner(), attempts);
            assert_eq!(forward.remote_port(), expected);
            assert!(forward.is_running());
        }
    }

    #[tokio::test]
    async fn rejected_port_cannot_retry_after_the_target_changes() {
        let result = reverse_forward(
            |port| {
                assert_eq!(port, 41001);
                ssh_fixture("debug1: remote forward failure for: listen 127.0.0.1:41001, connect 127.0.0.1:8787\r")
            },
            8787, Some(41001), Duration::from_secs(3),
            || async { Err("ssh_sync_superseded: target changed".into()) },
        ).await;
        assert_eq!(result.err().as_deref(), Some("ssh_sync_superseded: target changed"));
    }

    #[tokio::test]
    async fn busy_daemon_restores_only_its_old_port_when_it_becomes_available() {
        for result in ["failure", "success"] {
            let command = ssh_fixture(&format!(
                "debug1: remote forward {result} for: listen 127.0.0.1:41001, connect 127.0.0.1:8787\n\
                 Allocated port 41002 for remote forward to 127.0.0.1:8787"
            ));
            let forward = restore_fixed_forward(command, 8787, 41001, Duration::from_secs(3)).await.unwrap();
            assert_eq!(forward.as_ref().map(ReverseForward::remote_port), (result == "success").then_some(41001));
        }
    }

    #[tokio::test]
    async fn reverse_forward_propagates_auth_failure_and_timeout_without_reallocation() {
        let result = reverse_forward(
            |port| {
                assert_eq!(port, 41001);
                let mut cmd = Command::new("sh");
                cmd.args(["-c", "echo 'Permission denied' >&2; exit 255"]);
                cmd
            },
            8787,
            Some(41001),
            Duration::from_secs(3),
            || async { panic!("authentication failure must not retry") },
        )
        .await;
        assert_eq!(result.err().as_deref(), Some("Permission denied"));
        let stalled = reverse_forward(
            |port| {
                assert_eq!(port, 41001);
                ssh_fixture("Allocated port 41002 for remote forward to 127.0.0.1:8787")
            },
            8787,
            Some(41001),
            Duration::from_millis(150),
            || async { panic!("timeout must not retry") },
        )
        .await;
        assert_eq!(
            stalled.err().as_deref(),
            Some("SSH reverse forwarding timed out")
        );
    }
}
