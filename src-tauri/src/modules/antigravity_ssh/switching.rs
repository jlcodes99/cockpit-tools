use super::common::{self, ActiveTarget};
#[cfg(target_os = "macos")]
use super::macos as platform;
#[cfg(target_os = "windows")]
use super::windows as platform;
use super::{settings, DiscoveredTarget, Outcome, SshTarget, SwitchResult, SyncConfig};
use crate::modules::{account, antigravity_credential, codex_ssh};
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::time::{sleep, timeout, Instant};

const REMOTE_HELPER: &str = include_str!("remote.py");
const WIRE_PREFIX: &[u8] = b"cockpit-antigravity-ssh ";
const SSH_TIMEOUT: Duration = Duration::from_secs(40);
const RPC_TIMEOUT: Duration = Duration::from_secs(3);
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
enum Reply {
    Ready {
        port: u16,
        csrf: String,
    },
    Written,
    ManualSignIn,
    Incompatible,
    Busy,
    Interrupted,
    Unavailable,
    #[serde(other)]
    Failed,
}

impl Reply {
    fn outcome(self) -> Outcome {
        match self {
            Self::ManualSignIn => Outcome::ManualSignIn,
            Self::Incompatible => Outcome::Incompatible,
            Self::Busy => Outcome::Busy,
            Self::Interrupted => Outcome::Interrupted,
            Self::Unavailable => Outcome::Unavailable,
            _ => Outcome::Failed,
        }
    }
}

struct RemoteHelper {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    proof: tempfile::TempPath,
}

impl RemoteHelper {
    async fn spawn(target: &ActiveTarget, apply: bool) -> Result<Self, Outcome> {
        let proof = tempfile::Builder::new()
            .prefix(common::PROOF_PREFIX)
            .rand_bytes(common::PROOF_NONCE_LEN)
            .tempfile()
            .map_err(|_| Outcome::Unavailable)?
            .into_temp_path();
        let mut command = target.command_with_host_proof(&proof).await?;
        let mode = if apply { "switch" } else { "status" };
        let mut child = command
            .arg(format!(
                "python3 -I -c {} {mode}",
                codex_ssh::shell_single_quote(REMOTE_HELPER)
            ))
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Outcome::Unavailable)?;
        Ok(Self {
            stdin: child.stdin.take().ok_or(Outcome::Unavailable)?,
            stdout: BufReader::new(child.stdout.take().ok_or(Outcome::Unavailable)?),
            _child: child,
            proof,
        })
    }

    async fn bind(
        &mut self,
        target: &ActiveTarget,
        expected: Option<&str>,
    ) -> Result<(LanguageServer, String), Outcome> {
        let reply = self.reply().await;
        let identity = tokio::fs::read_to_string(&self.proof)
            .await
            .ok()
            .filter(|value| {
                value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        if let (Some(expected), Some(observed)) = (expected, &identity) {
            if expected != observed {
                return Err(Outcome::IdentityChanged);
            }
        }
        let reply = reply?;
        if !matches!(reply, Reply::Ready { .. }) {
            return Err(reply.outcome());
        }
        let identity = identity.ok_or(Outcome::IdentityChanged)?;
        Ok((LanguageServer::bound_to(target, reply).await?, identity))
    }

    async fn reply(&mut self) -> Result<Reply, Outcome> {
        let mut line = Vec::new();
        for _ in 0..16 {
            line.clear();
            let read = (&mut self.stdout)
                .take(8192)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| Outcome::Unavailable)?;
            if read == 0 || line.last() != Some(&b'\n') {
                break;
            }
            if let Some(record) = line.strip_prefix(WIRE_PREFIX) {
                return serde_json::from_slice(record).map_err(|_| Outcome::Unavailable);
            }
        }
        Err(Outcome::Unavailable)
    }

    async fn send(&mut self, payload: &str) -> Result<(), Outcome> {
        self.stdin
            .write_all(payload.as_bytes())
            .await
            .map_err(|_| Outcome::Failed)?;
        self.stdin
            .write_all(b"\n")
            .await
            .map_err(|_| Outcome::Failed)?;
        self.stdin.shutdown().await.map_err(|_| Outcome::Failed)
    }
}

struct LanguageServer {
    client: reqwest::Client,
    port: u16,
    csrf: String,
}

impl LanguageServer {
    async fn bound_to(target: &ActiveTarget, reply: Reply) -> Result<Self, Outcome> {
        let Reply::Ready { port, csrf } = reply else {
            return Err(reply.outcome());
        };
        let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{}", target.socks_port))
            .map_err(|_| Outcome::Unavailable)?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .proxy(proxy)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(RPC_TIMEOUT)
            .build()
            .map_err(|_| Outcome::Unavailable)?;
        let server = Self { client, port, csrf };
        // The helper's private discovery token must be accepted over the App's
        // live tunnel. A changed SSH alias must never receive the credential.
        server.rpc("GetLocalUserInfo").await?;
        Ok(server)
    }

    async fn rpc(&self, method: &str) -> Result<Value, Outcome> {
        let url = format!(
            "http://127.0.0.1:{}/exa.language_server_pb.LanguageServerService/{method}",
            self.port
        );
        let mut response = self
            .client
            .post(url)
            .header("content-type", "application/json")
            .header("connect-protocol-version", "1")
            .header("x-codeium-csrf-token", &self.csrf)
            .body("{}")
            .send()
            .await
            .map_err(|_| Outcome::Unavailable)?;
        match response.status().as_u16() {
            200 => {}
            404 | 405 | 501 => return Err(Outcome::Incompatible),
            _ => return Err(Outcome::Unavailable),
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Outcome::Unavailable)? {
            if data.len() + chunk.len() > 1024 * 1024 {
                return Err(Outcome::Unavailable);
            }
            data.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&data).map_err(|_| Outcome::Incompatible)?;
        if !value.is_object() {
            return Err(Outcome::Incompatible);
        }
        Ok(value)
    }

    async fn is_account(&self, email: &str) -> Result<bool, Outcome> {
        match self.rpc("GetUserStatus").await {
            Ok(status) => Ok(observed_email(&status)
                .is_some_and(|observed| observed.eq_ignore_ascii_case(email))),
            Err(Outcome::Incompatible) => Err(Outcome::Incompatible),
            Err(_) => Ok(false),
        }
    }
}

fn observed_email(status: &Value) -> Option<&str> {
    status.pointer("/userStatus/email").and_then(Value::as_str)
}

async fn wait_for_target(
    id: &str,
    previous_port: Option<u16>,
    deadline: Instant,
) -> Option<ActiveTarget> {
    loop {
        if let Some(target) = tokio::task::spawn_blocking(platform::active_targets)
            .await
            .ok()?
            .into_iter()
            .find(|target| target.id == id && previous_port != Some(target.socks_port))
        {
            return Some(target);
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_millis(350)).await;
    }
}

async fn write_credential(
    pending: &PendingSync,
    saved: &SshTarget,
    target: &ActiveTarget,
    payload: &str,
    email: &str,
    account_id: &str,
) -> Result<bool, Outcome> {
    let mut helper = RemoteHelper::spawn(target, true).await?;
    let (server, _) = helper.bind(target, Some(&saved.identity)).await?;
    if server.is_account(email).await? {
        return Ok(false);
    }
    // A settings update can cancel a planned write until it reaches this point.
    // Hold the config gate until the helper finishes its credential transaction.
    let _config = settings::CONFIG_GATE.lock().await;
    if !pending.authorizes(saved).await? {
        return Err(Outcome::Cancelled);
    }
    if !current_account_is(account_id).await {
        return Err(Outcome::Cancelled);
    }
    helper.send(payload).await?;
    match helper.reply().await? {
        Reply::Written => Ok(true),
        other => Err(other.outcome()),
    }
}

async fn request_reconnect(target: &ActiveTarget) -> bool {
    let closed = timeout(Duration::from_secs(8), async {
        while tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, target.socks_port))
            .await
            .is_ok()
        {
            sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .is_ok();
    closed && target.reopen()
}

async fn verify_after_reconnect(target: &ActiveTarget, saved: &SshTarget, email: &str) -> Outcome {
    if !request_reconnect(target).await {
        return Outcome::Reconnect;
    }
    let Some(reconnected) = wait_for_target(
        &target.id,
        Some(target.socks_port),
        Instant::now() + Duration::from_secs(12),
    )
    .await
    else {
        return Outcome::Reconnect;
    };
    let verified = timeout(Duration::from_secs(12), async {
        loop {
            if let Ok(mut helper) = RemoteHelper::spawn(&reconnected, false).await {
                match helper.bind(&reconnected, Some(&saved.identity)).await {
                    Ok((server, _)) => {
                        if matches!(server.is_account(email).await, Ok(true)) {
                            return Outcome::Verified;
                        }
                    }
                    Err(Outcome::IdentityChanged) => return Outcome::IdentityChanged,
                    Err(_) => {}
                }
            }
            sleep(Duration::from_millis(450)).await;
        }
    })
    .await;
    verified.unwrap_or(Outcome::Unverified)
}

async fn switch_target(
    pending: &PendingSync,
    saved: &SshTarget,
    payload: &str,
    account: &crate::models::Account,
    reconnect_deadline: Instant,
) -> Outcome {
    let Some(target) = wait_for_target(&saved.id, None, reconnect_deadline).await else {
        return Outcome::Offline;
    };
    let write = write_credential(
        pending,
        saved,
        &target,
        payload,
        &account.email,
        &account.id,
    );
    match timeout(SSH_TIMEOUT, write).await {
        Ok(Ok(true)) => verify_after_reconnect(&target, saved, &account.email).await,
        Ok(Ok(false)) => Outcome::Verified,
        Ok(Err(Outcome::Interrupted)) => {
            request_reconnect(&target).await;
            Outcome::Interrupted
        }
        Ok(Err(outcome)) => outcome,
        Err(_) => Outcome::Failed,
    }
}

async fn current_account_is(account_id: &str) -> bool {
    matches!(
        tokio::task::spawn_blocking(account::get_current_account_id).await,
        Ok(Ok(Some(current))) if current == account_id
    )
}

async fn active_targets() -> Result<Vec<ActiveTarget>, String> {
    tokio::task::spawn_blocking(platform::active_targets)
        .await
        .map_err(|_| "ANTIGRAVITY_SSH_DISCOVERY_FAILED".into())
}

pub(super) async fn discover(
    selected: Option<&HashSet<String>>,
) -> Result<Vec<DiscoveredTarget>, String> {
    let active = active_targets().await?;
    Ok(stream::iter(
        active
            .into_iter()
            .filter(|target| selected.is_none_or(|ids| ids.contains(&target.id))),
    )
    .map(|target| async move {
        let probe = async {
            let mut helper = RemoteHelper::spawn(&target, false).await?;
            helper
                .bind(&target, None)
                .await
                .map(|(_, identity)| identity)
        };
        let identity = timeout(IDENTITY_TIMEOUT, probe)
            .await
            .ok()
            .and_then(Result::ok);
        DiscoveredTarget {
            id: target.id,
            label: target.label,
            identity,
        }
    })
    .buffered(4)
    .collect()
    .await)
}

pub(crate) struct PendingSync {
    path: PathBuf,
    config: SyncConfig,
    connected_at_start: HashSet<String>,
}

pub(crate) async fn prepare_for_switch(
    app: &tauri::AppHandle,
) -> Result<Option<PendingSync>, String> {
    let path = settings::path(app)?;
    let config = settings::load(&path).await?;
    if !config.enabled {
        return Ok(None);
    }
    let connected_at_start = active_targets()
        .await?
        .into_iter()
        .filter(|active| config.targets.iter().any(|saved| saved.id == active.id))
        .map(|target| target.id)
        .collect();
    Ok(Some(PendingSync {
        path,
        config,
        connected_at_start,
    }))
}

impl PendingSync {
    async fn authorizes(&self, target: &SshTarget) -> Result<bool, Outcome> {
        let current = settings::load(&self.path)
            .await
            .map_err(|_| Outcome::Failed)?;
        Ok(current.enabled
            && current.revision == self.config.revision
            && current.targets.contains(target))
    }

    // Consumes the snapshot. Holding the switch permit across local and remote
    // writes prevents another desktop, IDE or CLI switch from overtaking it.
    pub(crate) async fn run(
        self,
        account: &crate::models::Account,
        _permit: tokio::sync::OwnedSemaphorePermit,
    ) -> Result<Vec<SwitchResult>, String> {
        if !current_account_is(&account.id).await {
            return Err("ANTIGRAVITY_SSH_ACCOUNT_CHANGED".into());
        }
        let can_sync = !account.token.lacks_aicode_scope();
        let payload = if can_sync && !self.connected_at_start.is_empty() {
            antigravity_credential::build_antigravity_credential_payload(account)?
        } else {
            String::new()
        };
        let reconnect_deadline = Instant::now() + Duration::from_secs(9);
        let mut results = Vec::with_capacity(self.config.targets.len());
        for target in &self.config.targets {
            let outcome = match self.authorizes(target).await {
                Ok(false) => Outcome::Cancelled,
                Err(outcome) => outcome,
                Ok(true) if !self.connected_at_start.contains(&target.id) => Outcome::Offline,
                Ok(true) if !can_sync => Outcome::ManualSignIn,
                Ok(true) => {
                    switch_target(&self, target, &payload, account, reconnect_deadline).await
                }
            };
            results.push(SwitchResult {
                label: target.label.clone(),
                outcome,
            });
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_in_flight_switch_loses_write_authorization_after_a_config_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let saved = SshTarget {
            id: "a".repeat(64),
            label: "build-box".into(),
            identity: "b".repeat(64),
        };
        let config = SyncConfig {
            enabled: true,
            targets: vec![saved.clone()],
            revision: "before-switch".into(),
        };
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let pending = PendingSync {
            path: path.clone(),
            config,
            connected_at_start: HashSet::from([saved.id.clone()]),
        };
        let other_identity = SshTarget {
            identity: "c".repeat(64),
            ..saved.clone()
        };
        assert!(pending.authorizes(&saved).await.unwrap());
        assert!(!pending.authorizes(&other_identity).await.unwrap());
        let paused = settings::save(&path, "before-switch".into(), false, None)
            .await
            .unwrap();
        assert!(!pending.authorizes(&saved).await.unwrap());
        settings::save(&path, paused.revision, true, None)
            .await
            .unwrap();
        assert!(!pending.authorizes(&saved).await.unwrap());
    }

    #[tokio::test]
    async fn multi_target_authorization_and_reconnect_timeout_behave_safely() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sync.json");
        let first = SshTarget {
            id: "1".repeat(64),
            label: "dev-a".into(),
            identity: "a".repeat(64),
        };
        let second = SshTarget {
            id: "2".repeat(64),
            label: "dev-b".into(),
            identity: "b".repeat(64),
        };
        let unselected = SshTarget {
            id: "3".repeat(64),
            label: "dev-c".into(),
            identity: "c".repeat(64),
        };
        let config = SyncConfig {
            enabled: true,
            targets: vec![first.clone(), second.clone()],
            revision: "rev-multi".into(),
        };
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let pending = PendingSync {
            path: path.clone(),
            config,
            connected_at_start: HashSet::from([first.id.clone()]),
        };

        assert!(pending.authorizes(&first).await.unwrap());
        assert!(pending.authorizes(&second).await.unwrap());
        assert!(!pending.authorizes(&unselected).await.unwrap());
        assert!(pending.connected_at_start.contains(&first.id));
        assert!(!pending.connected_at_start.contains(&second.id));

        let timed_out = wait_for_target(&"f".repeat(64), None, Instant::now()).await;
        assert!(timed_out.is_none());

        #[cfg(target_os = "windows")]
        let custom_config = r"C:\ssh\custom-ssh.conf";
        #[cfg(not(target_os = "windows"))]
        let custom_config = "/tmp/custom-ssh.conf";
        let custom_route = common::ssh_route(
            &[
                "ssh",
                "-F",
                custom_config,
                "-T",
                "-D",
                "127.0.0.1:4100",
                "--",
                "dev-a",
                "sh",
                "-s",
            ]
            .map(std::ffi::OsString::from),
        )
        .unwrap();
        let custom_target = ActiveTarget::new(
            first.id,
            first.label,
            custom_route.socks_port,
            PathBuf::from("/usr/bin/ssh"),
            PathBuf::from("/Applications/Antigravity.app/Contents/MacOS/Antigravity"),
            custom_route,
        );
        assert!(!custom_target.reopen());
    }
}
