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
    io::{join, AsyncReadExt, AsyncWriteExt, Join},
    process::{Child, ChildStdin, ChildStdout},
    time::timeout,
};
use tokio_tungstenite::{client_async, WebSocketStream};

const HELPER: &str = include_str!("ssh_server_daemon.py");
const PROBE: Duration = Duration::from_secs(14);
const UNAVAILABLE: &str = "ssh_daemon_unavailable";
const UNCONFIRMED: &str = "ssh_daemon_restart_unconfirmed";
pub(super) const BUSY: &str = "ssh_daemon_busy";

/// A deferred attempt holds no raw auth files. Ignore the volatile timestamp
/// in the marker for deduplication, but verify its exact digest before restart.
pub(super) struct Plan {
    hashes: [String; 4],
    identity: Result<ReconnectIdentity, String>,
    selected: bool,
    busy_pid: Option<u32>,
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
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}
type Socket = WebSocketStream<Join<ChildStdout, ChildStdin>>;

enum Probe {
    Offline,
    Confirmed(String),
    NeedsReload(u32, Child, Socket, u64),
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
            child,
        })
    }

    async fn header(&mut self, error: &'static str) -> Result<([u8; 4], u32), String> {
        let mut magic = [0; 4];
        self.output
            .read_exact(&mut magic)
            .await
            .map_err(|_| error)?;
        let pid = self.output.read_u32().await.map_err(|_| error)?;
        match &magic {
            b"CHG2" => Err("ssh_projection_changed".into()),
            b"PEER" => Err("ssh_daemon_changed".into()),
            b"MODE" => Err("ssh_daemon_launch_unsupported".into()),
            b"STOP" => Err("ssh_daemon_stop_pending".into()),
            b"BOOT" => Err("ssh_daemon_start_failed".into()),
            _ => Ok((magic, pid)),
        }
    }

    async fn send_control(&mut self, byte: u8) -> Result<(), String> {
        // On Windows flush the pipe before waiting for the helper's response.
        self.input
            .write_all(&[byte])
            .await
            .map_err(|_| UNCONFIRMED)?;
        self.input.flush().await.map_err(|_| UNCONFIRMED.into())
    }

    async fn proxy(self, error: &'static str) -> Result<(Child, Socket, u64, Value), String> {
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
        Ok((self.child, socket, id, result))
    }
}

impl Plan {
    pub(super) fn new(
        account: &CodexAccount,
        bundle: &CodexAccountProjectionBundle,
        selected: bool,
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
            selected,
            busy_pid: None,
        })
    }

    async fn check_manual_activity(
        &mut self,
        pid: u32,
        socket: &mut WebSocketStream<impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>,
        id: &mut u64,
    ) -> Result<(), String> {
        // Explicitly selected targets must not issue thread/loaded/list or thread/read
        // requests, wait for idle, or schedule a retry based on remote activity.
        if self.selected {
            return Ok(());
        }
        match rpc::check_threads(socket, id).await {
            Some(true) => Ok(()),
            Some(false) => {
                self.busy_pid = Some(pid);
                Err(BUSY.into())
            }
            None => Err("ssh_daemon_idle_unconfirmed".into()),
        }
    }

    /// Only a positive OFF2 means file-only success. An SSH error, unsupported
    /// runtime, malformed reply or unidentified daemon must not be treated as idle.
    pub(super) async fn refresh<F: Future<Output = Result<(), String>>>(
        &mut self,
        server: &SshServer,
        check: impl Fn() -> F,
    ) -> Result<Option<String>, String> {
        check().await?;
        let probe = timeout(PROBE, async {
            let mut channel = Channel::open(server, 0, &self.hashes)?;
            let (tag, pid) = channel.header(UNAVAILABLE).await?;
            if &tag == b"OFF2" && pid == 0 {
                return Ok::<_, String>(Probe::Offline);
            }
            if &tag != b"CTD2" || pid <= 1 {
                return Err(UNAVAILABLE.into());
            }
            if self.busy_pid.is_some_and(|old| old != pid) {
                return Err("ssh_daemon_changed".into());
            }
            let (_child, mut socket, mut id, before) = channel.proxy(UNAVAILABLE).await?;
            let identity = self.identity.as_ref().map_err(Clone::clone)?;
            let signature = receipt(pid, &self.hashes);
            if server.last_sync.as_ref().is_some_and(|last| {
                last.verified
                    && last.error.is_none()
                    && last.daemon_receipt.as_ref() == Some(&signature)
            }) && identity.verify_daemon(&before).is_ok()
            {
                return Ok(Probe::Confirmed(signature));
            }
            self.check_manual_activity(pid, &mut socket, &mut id)
                .await?;
            Ok(Probe::NeedsReload(pid, _child, socket, id))
        })
        .await
        .map_err(|_| "ssh_daemon_probe_timeout")??;
        let (pid, _child, mut socket, mut id) = match probe {
            Probe::Offline => return Ok(None),
            Probe::Confirmed(signature) => return Ok(Some(signature)),
            Probe::NeedsReload(pid, child, socket, id) => (pid, child, socket, id),
        };
        let mut channel = Channel::open(server, pid, &self.hashes)?;
        timeout(PROBE, async {
            if channel.header(UNAVAILABLE).await? != (*b"RDY2", pid) {
                return Err("ssh_daemon_changed".to_string());
            }
            // Only unselected manual targets require a second activity check.
            self.check_manual_activity(pid, &mut socket, &mut id)
                .await?;
            check().await
        })
        .await
        .map_err(|_| "ssh_daemon_probe_timeout")??;
        drop(socket);
        drop(_child);
        // One restart transaction. Never open a second one on an ambiguous outcome.
        timeout(Duration::from_secs(45), async {
            channel.send_control(b'R').await?;
            let mut result = channel.header(UNCONFIRMED).await?;
            if result == (*b"DRN2", pid) {
                // The same direct listener is draining active turns. Only a
                // selected, still-current target may interrupt those turns.
                let approval = if self.selected {
                    timeout(Duration::from_secs(3), check())
                        .await
                        .map_err(|_| UNCONFIRMED)?
                } else {
                    Ok(())
                };
                let finish = self.selected && approval.is_ok();
                channel
                    .send_control(if finish { b'F' } else { b'W' })
                    .await?;
                approval?;
                result = channel.header(UNCONFIRMED).await?;
            }
            let (tag, new_pid) = result;
            if &tag != b"CTD2" || new_pid <= 1 || new_pid == pid {
                return Err(UNCONFIRMED.to_string());
            }
            let (_child, _socket, _, result) = channel.proxy(UNCONFIRMED).await?;
            self.identity
                .as_ref()
                .map_err(Clone::clone)?
                .verify_daemon(&result)?;
            Ok(Some(receipt(new_pid, &self.hashes)))
        })
        .await
        .map_err(|_| "ssh_daemon_restart_timeout")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn selected_target_skips_both_activity_queries_even_if_thread_rpc_is_unavailable() {
        use tokio_tungstenite::tungstenite::protocol::Role;
        let (client, peer) = tokio::io::duplex(128);
        drop(peer);
        let mut socket = WebSocketStream::from_raw_socket(client, Role::Client, None).await;
        let mut plan = Plan {
            hashes: Default::default(),
            identity: Err("unused".into()),
            selected: true,
            busy_pid: None,
        };
        let mut id = 7;
        for _ in 0..2 {
            plan.check_manual_activity(44, &mut socket, &mut id)
                .await
                .unwrap();
        }
        assert_eq!(id, 7);
        assert_eq!(plan.busy_pid, None);
        plan.selected = false;
        assert_eq!(
            plan.check_manual_activity(44, &mut socket, &mut id)
                .await
                .unwrap_err(),
            "ssh_daemon_idle_unconfirmed"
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
