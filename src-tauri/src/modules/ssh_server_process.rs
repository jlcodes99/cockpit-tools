//! Own the SSH child and its stdin for the full command lifetime.
use std::num::NonZeroU16;
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ReverseForwardError {
    /// SSH connected and authenticated, but sshd rejected the requested remote listen port.
    RemotePortRejected(String),
    /// Any other launch, authentication, connection, or timeout failure.
    Other(String),
}

impl ReverseForwardError {
    pub(super) fn into_message(self) -> String {
        match self {
            Self::RemotePortRejected(message) | Self::Other(message) => message,
        }
    }
}

pub(super) async fn reverse_forward(
    mut command: Command,
    local_port: u16,
    requested_remote_port: Option<NonZeroU16>,
    duration: Duration,
) -> Result<ReverseForward, ReverseForwardError> {
    let mut child = command
        .kill_on_drop(true)
        // The remote session waits for EOF. Even a crashed parent releases its pipe.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| ReverseForwardError::Other(format!("ssh_binary_missing: {error}")))?;
    let mut stderr = BufReader::new(
        child
            .stderr
            .take()
            .ok_or_else(|| ReverseForwardError::Other("SSH stderr unavailable".to_string()))?,
    );
    let remote_port = match timeout(
        duration,
        wait_for_forward(&mut stderr, local_port, requested_remote_port),
    )
    .await
    {
        Ok(Ok(port)) => port,
        Ok(Err(error)) => {
            drop(child.stdin.take());
            let _ = timeout(Duration::from_millis(200), child.wait()).await;
            return Err(error);
        }
        Err(_) => {
            return Err(ReverseForwardError::Other(
                "SSH reverse forwarding timed out".to_string(),
            ));
        }
    };
    // Continue draining until the tunnel is closed so diagnostics cannot block ssh.
    tokio::spawn(async move {
        let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    });
    Ok(ReverseForward { child, remote_port })
}

async fn wait_for_forward(
    stderr: &mut (impl AsyncBufRead + Unpin),
    local_port: u16,
    requested_remote_port: Option<NonZeroU16>,
) -> Result<u16, ReverseForwardError> {
    // OpenSSH reports dynamic ports via `Allocated port ...` (LogLevel=INFO) and
    // fixed-port confirmations via `debug1: remote forward success ...` (LogLevel=DEBUG1).
    let destination = format!(" for remote forward to 127.0.0.1:{local_port}");
    let mut buffer = Vec::new();
    let mut diagnostic = "SSH closed before confirming remote forwarding".to_string();
    let fixed = requested_remote_port.map(|port| {
        (
            port.get(),
            format!("listen 127.0.0.1:{port}, connect 127.0.0.1:{local_port}"),
        )
    });
    let mut rejected_target_matches = None;
    loop {
        buffer.clear();
        if stderr
            .read_until(b'\n', &mut buffer)
            .await
            .map_err(|e| ReverseForwardError::Other(e.to_string()))?
            == 0
        {
            // With ExitOnForwardFailure, the terminal error names only the port.
            // Prefer the full target when SSH printed a debug confirmation.
            let rejected = rejected_target_matches.unwrap_or_else(|| {
                requested_remote_port.is_some_and(|port| {
                    diagnostic
                        == format!("Error: remote port forwarding failed for listen port {port}")
                })
            });
            return if rejected {
                Err(ReverseForwardError::RemotePortRejected(diagnostic))
            } else {
                Err(ReverseForwardError::Other(diagnostic))
            };
        }
        let line = String::from_utf8_lossy(&buffer);
        let line = line.trim();
        // GatewayPorts notices describe sshd's binding policy. A confirmed port
        // remains usable through the remote loopback address under that policy.
        if let Some((port, target)) = &fixed {
            if line.strip_prefix("debug1: remote forward success for: ") == Some(target.as_str()) {
                return Ok(*port);
            }
            if let Some(failed) = line.strip_prefix("debug1: remote forward failure for: ") {
                rejected_target_matches = Some(failed == target);
            }
        } else if let Some(port) = allocated_forward_port(line, &destination) {
            return Ok(port);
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
    port.parse::<NonZeroU16>().ok().map(|port| port.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn reply(
        stderr: &str,
        requested: Option<NonZeroU16>,
    ) -> Result<u16, ReverseForwardError> {
        wait_for_forward(&mut stderr.as_bytes(), 1456, requested).await
    }

    #[tokio::test]
    async fn confirmation_must_match_the_requested_forward() {
        let fixed = NonZeroU16::new(41288);
        let allocated = "Allocated port 41288 for remote forward to 127.0.0.1:1456\r\n";
        let confirmed = "debug1: remote forward success for: listen 127.0.0.1:41288, connect 127.0.0.1:1456\r\n";
        assert_eq!(reply(allocated, None).await, Ok(41288));
        assert_eq!(reply(confirmed, fixed).await, Ok(41288));
        assert!(reply(
            "Allocated port 0 for remote forward to 127.0.0.1:1456",
            None
        )
        .await
        .is_err());
        assert!(reply(confirmed, None).await.is_err());
        for line in [
            allocated,
            "debug1: remote forward success for: listen 127.0.0.1:43522, connect 127.0.0.1:1456",
            "debug1: remote forward success for: listen 127.0.0.1:41288, connect 127.0.0.1:1457",
            "remote forward success for: listen 127.0.0.1:41288, connect 127.0.0.1:1456",
        ] {
            assert!(
                matches!(reply(line, fixed).await, Err(ReverseForwardError::Other(_))),
                "{line}"
            );
        }
    }

    #[tokio::test]
    async fn only_rejection_of_the_requested_port_allows_fallback() {
        let fixed = NonZeroU16::new(4128);
        let denied = "Error: remote port forwarding failed for listen port 4128";
        let debug =
            "debug1: remote forward failure for: listen 127.0.0.1:4128, connect 127.0.0.1:1456";
        for line in [denied, debug] {
            assert!(matches!(
                reply(line, fixed).await,
                Err(ReverseForwardError::RemotePortRejected(_))
            ));
        }
        assert!(matches!(
            reply(denied, None).await,
            Err(ReverseForwardError::Other(_))
        ));
        for line in [
            "Error: remote port forwarding failed for listen port 41288",
            "Error: remote port forwarding failed for listen port 43522",
            "debug1: remote forward failure for: listen 127.0.0.1:4128, connect 127.0.0.1:1457\r\nError: remote port forwarding failed for listen port 4128\r\n",
            "Error: Could not request remote forwarding.",
            "Port forwarding failed",
            "Permission denied (publickey).",
            "ssh: connect to host example.invalid port 22: Operation timed out",
        ] {
            assert!(matches!(reply(line, fixed).await, Err(ReverseForwardError::Other(_))), "{line}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reverse_forward_confirms_fixed_port_and_classifies_rejections() {
        let preferred = NonZeroU16::new(41288).unwrap();

        let mut ok_cmd = Command::new("sh");
        ok_cmd.args([
            "-c",
            "printf 'debug1: remote forward success for: listen 127.0.0.1:41288, connect 127.0.0.1:1456\\n' >&2; exec cat >/dev/null",
        ]);
        let mut forward = reverse_forward(ok_cmd, 1456, Some(preferred), Duration::from_secs(5))
            .await
            .expect("fixed remote port should confirm");
        assert_eq!(forward.remote_port(), 41288);
        assert!(forward.is_running());
        drop(forward);

        let mut rejected_cmd = Command::new("sh");
        rejected_cmd.args([
            "-c",
            "printf 'debug1: remote forward failure for: listen 127.0.0.1:41288, connect 127.0.0.1:1456\\nError: remote port forwarding failed for listen port 41288\\n' >&2; exit 255",
        ]);
        let err = match reverse_forward(rejected_cmd, 1456, Some(preferred), Duration::from_secs(5))
            .await
        {
            Ok(_) => panic!("rejected fixed remote port should fail"),
            Err(err) => err,
        };
        assert_eq!(
            err,
            ReverseForwardError::RemotePortRejected(
                "Error: remote port forwarding failed for listen port 41288".to_string()
            )
        );

        let mut auth_cmd = Command::new("sh");
        auth_cmd.args([
            "-c",
            "printf 'debug1: Authenticating to host:22\\nPermission denied (publickey).\\n' >&2; exit 255",
        ]);
        let err =
            match reverse_forward(auth_cmd, 1456, Some(preferred), Duration::from_secs(5)).await {
                Ok(_) => panic!("auth error should fail"),
                Err(err) => err,
            };
        assert_eq!(
            err,
            ReverseForwardError::Other("Permission denied (publickey).".to_string())
        );
    }
}
