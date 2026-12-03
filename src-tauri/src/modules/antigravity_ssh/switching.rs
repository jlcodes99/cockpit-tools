use super::{windows, Outcome, SwitchResult};
use crate::modules::{account, antigravity_credential, codex_ssh};
use serde::Deserialize;
use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::time::{sleep, timeout, Instant};
use windows::ActiveTarget;

const REMOTE_HELPER: &str = include_str!("remote.py");
const WIRE_PREFIX: &[u8] = b"cockpit-antigravity-ssh ";
const SSH_TIMEOUT: Duration = Duration::from_secs(40);
const RPC_TIMEOUT: Duration = Duration::from_secs(3);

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
}

impl RemoteHelper {
    fn spawn(target: &ActiveTarget, apply: bool) -> Result<Self, Outcome> {
        let mut command = target.command();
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
        })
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
    duration: Duration,
) -> Option<ActiveTarget> {
    let deadline = Instant::now() + duration;
    loop {
        if let Some(target) = tokio::task::spawn_blocking(windows::active_targets)
            .await
            .ok()?
            .into_iter()
            .find(|target| target.view.id == id && previous_port != Some(target.socks_port))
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
    target: &ActiveTarget,
    payload: &str,
    email: &str,
) -> Result<bool, Outcome> {
    let mut helper = RemoteHelper::spawn(target, true)?;
    let server = LanguageServer::bound_to(target, helper.reply().await?).await?;
    if server.is_account(email).await? {
        return Ok(false);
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

async fn verify_after_reconnect(target: &ActiveTarget, email: &str) -> Outcome {
    if !request_reconnect(target).await {
        return Outcome::Reconnect;
    }
    let Some(reconnected) = wait_for_target(
        &target.view.id,
        Some(target.socks_port),
        Duration::from_secs(12),
    )
    .await
    else {
        return Outcome::Reconnect;
    };
    let verified = timeout(Duration::from_secs(12), async {
        loop {
            if let Ok(mut helper) = RemoteHelper::spawn(&reconnected, false) {
                if let Ok(reply) = helper.reply().await {
                    if let Ok(server) = LanguageServer::bound_to(&reconnected, reply).await {
                        if matches!(server.is_account(email).await, Ok(true)) {
                            break;
                        }
                    }
                }
            }
            sleep(Duration::from_millis(450)).await;
        }
    })
    .await
    .is_ok();
    if verified {
        Outcome::Verified
    } else {
        Outcome::Unverified
    }
}

async fn switch_target(target_id: &str, payload: &str, email: &str) -> Outcome {
    let Some(target) = wait_for_target(target_id, None, Duration::from_secs(9)).await else {
        return Outcome::Unavailable;
    };
    match timeout(SSH_TIMEOUT, write_credential(&target, payload, email)).await {
        Ok(Ok(true)) => verify_after_reconnect(&target, email).await,
        Ok(Ok(false)) => Outcome::Verified,
        Ok(Err(Outcome::Interrupted)) => {
            request_reconnect(&target).await;
            Outcome::Failed
        }
        Ok(Err(outcome)) => outcome,
        Err(_) => Outcome::Failed,
    }
}

pub(super) async fn run(
    account_id: String,
    mut target_ids: Vec<String>,
) -> Result<Vec<SwitchResult>, String> {
    target_ids.sort_unstable();
    target_ids.dedup();
    if target_ids.is_empty() || target_ids.len() > 20 {
        return Ok(Vec::new());
    }
    let _permit = account::try_begin_antigravity_switch(&account::ANTIGRAVITY_SWITCH_GATE)?;
    let current = tokio::task::spawn_blocking(account::get_current_account)
        .await
        .map_err(|_| "ANTIGRAVITY_SSH_ACCOUNT_UNAVAILABLE")??;
    let account = current
        .filter(|current| current.id == account_id)
        .ok_or("ANTIGRAVITY_SSH_ACCOUNT_CHANGED")?;
    let payload = antigravity_credential::build_antigravity_credential_payload(&account)?;
    let mut results = Vec::with_capacity(target_ids.len());
    for target_id in target_ids {
        let outcome = if account.token.lacks_aicode_scope() {
            Outcome::ManualSignIn
        } else {
            switch_target(&target_id, &payload, &account.email).await
        };
        results.push(SwitchResult { target_id, outcome });
    }
    Ok(results)
}
