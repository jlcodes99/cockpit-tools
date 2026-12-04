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

pub(super) async fn reverse_forward(
    mut command: Command,
    local_port: u16,
    duration: Duration,
) -> Result<ReverseForward, String> {
    let mut child = command
        .kill_on_drop(true)
        // The remote session waits for EOF. Even a crashed parent releases its pipe.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("ssh_binary_missing: {error}"))?;
    let mut stderr = BufReader::new(child.stderr.take().ok_or("SSH stderr unavailable")?);
    let remote_port = timeout(duration, wait_for_forward(&mut stderr, local_port))
        .await
        .map_err(|_| "SSH reverse forwarding timed out".to_string())??;
    // Continue draining until the tunnel is closed so diagnostics cannot block ssh.
    tokio::spawn(async move {
        let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    });
    Ok(ReverseForward { child, remote_port })
}

async fn wait_for_forward(
    stderr: &mut BufReader<ChildStderr>,
    local_port: u16,
) -> Result<u16, String> {
    // OpenSSH reports the server-selected port after sshd acknowledges the request.
    let destination = format!(" for remote forward to 127.0.0.1:{local_port}");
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
        if let Some(port) = allocated_forward_port(line, &destination) {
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
    port.parse::<std::num::NonZeroU16>()
        .ok()
        .map(|port| port.get())
}
