//! Refresh the service belonging to the configured remote CODEX_HOME over SSH
//! stdio only. No Desktop process, renderer, automatic connection or CDP needed.
use super::{
    remote_account::{projected_identity, ReconnectIdentity},
    ssh_command, CodexAccount, SshServer,
};
use crate::modules::{
    codex_account::CodexAccountProjectionBundle, codex_cli_daemon::rpc,
    codex_ssh::shell_single_quote,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{future::Future, process::Stdio, time::Duration};
use tokio::{
    io::{join, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    process::{Child, ChildStdin, ChildStdout},
    time::timeout,
};
use tokio_tungstenite::client_async;

const HELPER: &str = include_str!("ssh_server_daemon.py");
const PROBE: Duration = Duration::from_secs(14);
const UNAVAILABLE: &str = "ssh_daemon_unavailable";
const UNCONFIRMED: &str = "ssh_daemon_restart_unconfirmed";

/// Ignore the marker timestamp for deduplication, but verify its exact digest before restart.
pub(super) struct Plan {
    hashes: [String; 4],
    identity: Result<ReconnectIdentity, String>,
}

fn receipt(pid: u32, hashes: &[String; 4]) -> String {
    let mut hash = Sha256::new();
    hash.update(pid.to_be_bytes());
    for item in [&hashes[0], &hashes[1], &hashes[3]] {
        hash.update(item.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

struct Channel {
    _child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

enum Probe {
    Offline,
    Confirmed(String),
    NeedsReload(u32),
}

impl Channel {
    fn open(server: &SshServer, previous: u32, hashes: &[String; 4]) -> Result<Self, String> {
        let mut command = ssh_command(server, 8, &["-T", "-o", "ClearAllForwardings=yes"]);
        let mut child = command
            .args(["python3", "-I", "-c"])
            .arg(shell_single_quote(&HELPER.replace("\r\n", "\n")))
            .arg(shell_single_quote(&server.codex_home))
            .arg(previous.to_string())
            .args(hashes)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            output: child.stdout.take().ok_or(UNAVAILABLE)?,
            input: child.stdin.take().ok_or(UNAVAILABLE)?,
            _child: child,
        })
    }

    async fn read_account(self, error: &'static str) -> Result<Value, String> {
        let (mut socket, _) = client_async("ws://localhost/rpc", join(self.output, self.input))
            .await
            .map_err(|_| error)?;
        let mut id = 0;
        rpc::initialize(&mut socket, &mut id).await.ok_or(error)?;
        let result = rpc::request(
            &mut socket,
            &mut id,
            "account/read",
            json!({"refreshToken":false}),
        )
        .await
        .ok_or(error)?;
        if !result.is_object() || result.get("account").is_none() {
            return Err(error.into());
        }
        Ok(result)
    }
}

async fn header(
    output: &mut (impl AsyncRead + Unpin),
    error: &'static str,
) -> Result<([u8; 4], u32), String> {
    let mut magic = [0; 4];
    output.read_exact(&mut magic).await.map_err(|_| error)?;
    let pid = output.read_u32().await.map_err(|_| error)?;
    match &magic {
        b"CHG2" => Err("ssh_projection_changed".into()),
        b"PEER" => Err("ssh_daemon_changed".into()),
        b"MODE" => Err("ssh_daemon_launch_unsupported".into()),
        b"STOP" => Err("ssh_daemon_stop_pending".into()),
        b"BOOT" => Err("ssh_daemon_start_failed".into()),
        _ => Ok((magic, pid)),
    }
}

async fn send_control(input: &mut (impl AsyncWrite + Unpin), byte: u8) -> Result<(), String> {
    // On Windows flush the pipe before waiting for the helper's response.
    input.write_all(&[byte]).await.map_err(|_| UNCONFIRMED)?;
    input.flush().await.map_err(|_| UNCONFIRMED.into())
}

fn listener_pid((tag, pid): ([u8; 4], u32), previous: u32, error: &str) -> Result<u32, String> {
    if &tag != b"CTD2" || pid <= 1 || pid == previous {
        return Err(error.into());
    }
    Ok(pid)
}

// One transaction. Never replay a restart after an ambiguous response.
async fn restart(
    input: &mut (impl AsyncWrite + Unpin),
    output: &mut (impl AsyncRead + Unpin),
    pid: u32,
    check: impl Future<Output = Result<(), String>>,
) -> Result<u32, String> {
    send_control(input, b'R').await?;
    let mut result = header(output, UNCONFIRMED).await?;
    if result == (*b"DRN2", pid) {
        // Confirm only the same listener and projection, even if another switch raced us.
        timeout(Duration::from_secs(3), check)
            .await
            .map_err(|_| UNCONFIRMED)??;
        send_control(input, b'F').await?;
        result = header(output, UNCONFIRMED).await?;
    }
    listener_pid(result, pid, UNCONFIRMED)
}

async fn with_probe_timeout<T>(
    operation: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    timeout(PROBE, operation)
        .await
        .map_err(|_| "ssh_daemon_probe_timeout")?
}

fn has_receipt(server: &SshServer, signature: &str) -> bool {
    server.last_sync.as_ref().is_some_and(|last| {
        last.verified && last.error.is_none() && last.daemon_receipt.as_deref() == Some(signature)
    })
}

impl Plan {
    pub(super) fn new(
        account: &CodexAccount,
        bundle: &CodexAccountProjectionBundle,
    ) -> Result<Self, String> {
        let digest = |name: &str| match bundle.files.iter().find(|f| f.relative_path == name) {
            Some(f) if f.sha256.len() == 64 && f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) => {
                Ok(f.sha256.clone())
            }
            None if name == "cockpit-model-catalog.json" => Ok("-".to_string()),
            _ => Err("projected_hash_unavailable"),
        };
        Ok(Self {
            hashes: [
                digest("auth.json")?,
                digest("config.toml")?,
                digest(".cockpit_codex_auth.json")?,
                digest("cockpit-model-catalog.json")?,
            ],
            identity: projected_identity(account, bundle),
        })
    }

    async fn probe(&self, server: &SshServer) -> Result<Probe, String> {
        let mut channel = Channel::open(server, 0, &self.hashes)?;
        // Only a positive OFF2 means file-only success.
        let response = header(&mut channel.output, UNAVAILABLE).await?;
        if response == (*b"OFF2", 0) {
            return Ok(Probe::Offline);
        }
        let pid = listener_pid(response, 0, UNAVAILABLE)?;
        let identity = self.identity.as_ref().map_err(Clone::clone)?;
        let before = channel.read_account(UNAVAILABLE).await?;
        let signature = receipt(pid, &self.hashes);
        if has_receipt(server, &signature) && identity.verify_daemon(&before).is_ok() {
            return Ok(Probe::Confirmed(signature));
        }
        Ok(Probe::NeedsReload(pid))
    }

    async fn prepare(
        &self,
        server: &SshServer,
        pid: u32,
        check: impl Future<Output = Result<(), String>>,
    ) -> Result<Channel, String> {
        let mut channel = Channel::open(server, pid, &self.hashes)?;
        if header(&mut channel.output, UNAVAILABLE).await? != (*b"RDY2", pid) {
            return Err("ssh_daemon_changed".into());
        }
        check.await?;
        Ok(channel)
    }

    async fn reload(
        &self,
        mut channel: Channel,
        pid: u32,
        check: impl Future<Output = Result<(), String>>,
    ) -> Result<Option<String>, String> {
        let new_pid = restart(&mut channel.input, &mut channel.output, pid, check).await?;
        let result = channel.read_account(UNCONFIRMED).await?;
        self.identity
            .as_ref()
            .map_err(Clone::clone)?
            .verify_daemon(&result)?;
        Ok(Some(receipt(new_pid, &self.hashes)))
    }

    pub(super) async fn refresh<F: Future<Output = Result<(), String>>>(
        &self,
        server: &SshServer,
        check: impl Fn() -> F,
    ) -> Result<Option<String>, String> {
        check().await?;
        let pid = match with_probe_timeout(self.probe(server)).await? {
            Probe::Offline => return Ok(None),
            Probe::Confirmed(signature) => return Ok(Some(signature)),
            Probe::NeedsReload(pid) => pid,
        };
        let channel = with_probe_timeout(self.prepare(server, pid, check())).await?;
        timeout(Duration::from_secs(45), self.reload(channel, pid, check()))
            .await
            .map_err(|_| "ssh_daemon_restart_timeout")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn dispatch(replies: &[u8], current: bool) -> (Vec<u8>, Result<u32, String>) {
        let mut sent = Vec::new();
        let mut replies = replies;
        let check = async { current.then_some(()).ok_or_else(|| "superseded".to_owned()) };
        let result = restart(&mut sent, &mut replies, 44, check).await;
        (sent, result)
    }

    #[tokio::test]
    async fn restart_preserves_specific_remote_failures() {
        for (tag, error) in [
            (b"CHG2", "ssh_projection_changed"),
            (b"PEER", "ssh_daemon_changed"),
            (b"MODE", "ssh_daemon_launch_unsupported"),
            (b"STOP", "ssh_daemon_stop_pending"),
            (b"BOOT", "ssh_daemon_start_failed"),
        ] {
            let reply = [tag.as_slice(), &[0; 4]].concat();
            assert_eq!(
                dispatch(&reply, true).await,
                (b"R".to_vec(), Err(error.into()))
            );
        }
    }

    #[tokio::test]
    async fn restart_finishes_the_same_shutdown_without_an_idle_probe() {
        let replies = b"DRN2\0\0\0,CTD2\0\0\0-";
        assert_eq!(dispatch(replies, true).await, (b"RF".to_vec(), Ok(45)));
        assert_eq!(
            dispatch(replies, false).await,
            (b"R".to_vec(), Err("superseded".into()))
        );
        assert_eq!(
            dispatch(b"CTD2\0\0\0-", true).await,
            (b"R".to_vec(), Ok(45))
        );
    }

    #[tokio::test]
    async fn restart_never_replays_or_confirms_an_ambiguous_reply() {
        for response in [
            b"DRN2\0\0\0-",
            b"CTD2\0\0\0,",
            b"CTD2\0\0\0\x01",
            b"????\0\0\0-",
        ] {
            assert_eq!(
                dispatch(response, true).await,
                (b"R".to_vec(), Err(UNCONFIRMED.into()))
            );
        }
        assert_eq!(
            dispatch(b"DRN2\0\0\0,", true).await,
            (b"RF".to_vec(), Err(UNCONFIRMED.into()))
        );
    }

    #[test]
    fn skip_requires_same_daemon_and_all_effective_files_but_not_marker_timestamp() {
        let hashes = ["a", "b", "c", "d"].map(str::to_owned);
        let first = receipt(2, &hashes);
        assert_ne!(first, receipt(3, &hashes));
        for i in 0..4 {
            let mut next = hashes.clone();
            next[i].push('x');
            assert_eq!(first == receipt(2, &next), i == 2);
        }
    }
}
