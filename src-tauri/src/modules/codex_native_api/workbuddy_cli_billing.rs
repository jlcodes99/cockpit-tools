//! Read-only billing handshake for a separately authenticated personal CLI.
//! Do not create a session, send prompts, invoke login/renewal, or pass its
//! account response through the conversation actor's generic RPC cache.
use super::{cli_identity, cli_process, normalize_path, workbuddy_cli, MAX_FRAME};
use crate::modules::{
    automation::workbuddy_credits::{from_cli_resource, CreditSnapshot},
    platform_account_proxy, workbuddy_oauth,
};
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use std::{sync::Arc, time::Duration};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};

type Result<T> = std::result::Result<T, &'static str>;
const UNAVAILABLE: &str = "quota_unavailable";

// A frame can include login material. Keep only the one response needed
// by this call, and never interpolate a provider error into the UI or logs.
pub(in super::super) struct Frame(Vec<u8>);
impl Drop for Frame {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

#[derive(Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    #[serde(borrow)]
    result: Option<&'a RawValue>,
    error: Option<RpcError>,
}

#[derive(Deserialize)]
struct RpcError {
    code: Option<i64>,
}

impl Frame {
    fn envelope(&self) -> Result<Envelope<'_>> {
        serde_json::from_slice(&self.0).map_err(|_| UNAVAILABLE)
    }
    pub(in super::super) fn result(&self) -> Result<&str> {
        let reply = self.envelope()?;
        if let Some(error) = reply.error {
            return Err(match error.code {
                Some(401 | 403 | -32000) => "auth_required",
                Some(-32601) => "unsupported",
                _ => UNAVAILABLE,
            });
        }
        reply.result.map(RawValue::get).ok_or(UNAVAILABLE)
    }
}

// Shared by the isolated interactive sign-in and the read-only billing probe. Limit the
// number of irrelevant notifications and bytes even if the CLI misbehaves.
pub(in super::super) async fn request(
    stdin: &mut (impl AsyncWrite + Unpin),
    stdout: &mut (impl AsyncBufRead + Unpin),
    method: &'static str,
    params: serde_json::Value,
) -> Result<Frame> {
    let id = uuid::Uuid::new_v4().to_string();
    let mut msg = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string();
    msg.push('\n');
    stdin
        .write_all(msg.as_bytes())
        .await
        .map_err(|_| UNAVAILABLE)?;
    stdin.flush().await.map_err(|_| UNAVAILABLE)?;
    for _ in 0..32 {
        let mut frame = Frame(Vec::new());
        let n = (&mut *stdout)
            .take((MAX_FRAME + 1) as u64)
            .read_until(b'\n', &mut frame.0)
            .await
            .map_err(|_| UNAVAILABLE)?;
        if n == 0 || n > MAX_FRAME || frame.0.last() != Some(&b'\n') {
            return Err(UNAVAILABLE);
        }
        if frame
            .envelope()?
            .id
            .and_then(|v| serde_json::from_str::<&str>(v.get()).ok())
            == Some(id.as_str())
        {
            return Ok(frame);
        }
    }
    Err(UNAVAILABLE)
}

#[derive(Deserialize)]
struct Login<'a> {
    #[serde(borrow, rename = "userInfo")]
    user: Personal<'a>,
}

#[derive(Deserialize)]
struct Personal<'a> {
    #[serde(borrow, rename = "accessToken")]
    access: &'a str,
}

// Neither the credential nor the identity frame is returned to a caller.
// Only a matching personal subject can authorize an HTTPS balance request.
fn verify_subject(frame: &Frame, subject: &str) -> Result<()> {
    frame.result()?;
    match cli_identity::check(&frame.0, subject) {
        "verified" => Ok(()),
        "mismatch" => Err("identity_mismatch"),
        "signed_out" => Err("auth_required"),
        _ => Err("identity_unverified"),
    }
}

fn checked_access<'a>(frame: &'a Frame, subject: &str) -> Result<&'a str> {
    verify_subject(frame, subject)?;
    let login: Login<'_> = serde_json::from_str(frame.result()?).map_err(|_| "unsupported")?;
    let access = login.user.access;
    if access.is_empty() || access.len() > 16384 || access.bytes().any(|b| b.is_ascii_control()) {
        return Err("auth_required");
    }
    Ok(access)
}

fn billing_error(error: &str) -> &'static str {
    if error == "CLI_CREDITS_INACTIVE" {
        "inactive"
    } else if error == "CLI_CREDITS_SOURCE_CHANGED" {
        "identity_mismatch"
    } else if workbuddy_oauth::quota_unauthorized(error)
        || (error.starts_with("BUDDY_RESOURCE_API: ") || error.starts_with("BUDDY_RESOURCE_HTTP: "))
            && matches!(
                error.split_whitespace().last(),
                Some("401" | "403" | "10085")
            )
    {
        "quota_denied"
    } else if error == "BUDDY_RESOURCE_TIMEOUT" {
        "timeout"
    } else {
        UNAVAILABLE
    }
}

async fn handshake(
    cli: &workbuddy_cli::Binding,
    stdin: &mut (impl AsyncWrite + Unpin),
    stdout: &mut (impl AsyncBufRead + Unpin),
) -> Result<Frame> {
    let init = request(
        stdin,
        stdout,
        "initialize",
        json!({
            "protocolVersion":1, "clientCapabilities":{},
            "clientInfo":{"name":"cockpit-codex-native-delegate","version":"1"}
        }),
    )
    .await?;
    let init: serde_json::Value = serde_json::from_str(init.result()?).map_err(|_| UNAVAILABLE)?;
    if init["protocolVersion"] != 1 {
        return Err("unsupported");
    }
    let frame = request(stdin, stdout, cli_identity::METHOD, json!({})).await?;
    verify_subject(&frame, &cli.subject)?;
    // ACP SDK types alone do not show that the CLI implements quota/status.
    // The opt-in compatibility check sends no session or billing request.
    #[cfg(test)]
    if std::env::var("COCKPIT_WB_CLI_BILLING").as_deref() == Ok("check-native-quota-only") {
        let status = request(stdin, stdout, "quota/status", json!({})).await?;
        let response = status.envelope()?;
        if let Some(error) = response.error {
            eprintln!(
                "CLI_NATIVE_QUOTA identity=verified rpc_code={:?}",
                error.code
            );
            if matches!(error.code, Some(401 | 403 | -32000)) {
                return Err("auth_required");
            }
        } else {
            let parsed: serde_json::Value =
                serde_json::from_str(status.result()?).map_err(|_| UNAVAILABLE)?;
            eprintln!(
                "CLI_NATIVE_QUOTA identity=verified usage_shape={} itemized={}",
                parsed.get("quota").is_some(),
                parsed.pointer("/data/resources").is_some()
            );
        }
    }
    #[cfg(test)]
    if std::env::var("COCKPIT_WB_CLI_BILLING").as_deref() == Ok("verify-one-personal-profile") {
        eprintln!(
            "CLI_BILLING identity=verified quota_capability={}",
            init["agentCapabilities"]
                .get("quota")
                .is_some_and(|v| !v.is_null() && v != false)
        );
    }
    Ok(frame)
}

// Test-only guard for the opt-in three-member check. A failed handshake
// must stop queued launches even while that child is still being reaped.
#[cfg(test)]
tokio::task_local! {
    pub(crate) static STOP_PROBE: std::cell::Cell<bool>;
}

#[cfg(test)]
fn check_probe() -> Result<()> {
    if STOP_PROBE.try_with(|s| s.get()).unwrap_or(false) {
        return Err("probe_stopped");
    }
    Ok(())
}

#[cfg(test)]
fn record_probe_error(error: &str) {
    if matches!(
        error,
        "identity_unverified" | "identity_mismatch" | "auth_required" | "quota_denied"
    ) {
        let _ = STOP_PROBE.try_with(|s| s.set(true));
    }
}

async fn verified_identity(
    cli: &workbuddy_cli::Binding,
    _slot: tokio::sync::SemaphorePermit<'_>,
) -> Result<Frame> {
    #[cfg(test)]
    check_probe()?;
    workbuddy_cli::check_launch(cli).map_err(|_| "profile_unavailable")?;
    let scratch = tempfile::Builder::new()
        .prefix("cockpit-cli-credits-")
        .tempdir()
        .map_err(|_| UNAVAILABLE)?;
    let root = normalize_path(scratch.path().canonicalize().map_err(|_| UNAVAILABLE)?);
    let cwd = root.join("empty");
    let tmp = root.join("tmp");
    std::fs::create_dir(&cwd)
        .and_then(|_| std::fs::create_dir(&tmp))
        .map_err(|_| UNAVAILABLE)?;
    let mut cmd = cli_process::command(cli, &cwd, &tmp, "", "", false, false);
    let (mut child, lifetime) =
        crate::modules::owned_child::spawn(&mut cmd).map_err(|_| UNAVAILABLE)?;
    let result = tokio::time::timeout(Duration::from_secs(40), async {
        let mut stdin = child.stdin.take().ok_or(UNAVAILABLE)?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or(UNAVAILABLE)?);
        handshake(cli, &mut stdin, &mut stdout).await
    })
    .await
    .unwrap_or(Err("timeout"));
    #[cfg(test)]
    if let Err(code) = &result {
        record_probe_error(code);
    }
    // Only the private Windows job or this owned child handle is affected.
    drop(lifetime);
    if !matches!(
        tokio::time::timeout(Duration::from_secs(2), child.wait()).await,
        Ok(Ok(_))
    ) {
        let _ = child.start_kill();
        if !matches!(
            tokio::time::timeout(Duration::from_secs(2), child.wait()).await,
            Ok(Ok(_))
        ) {
            return Err(UNAVAILABLE);
        }
    }
    result
}

// Check again after startup and proxy selection; both can take seconds.
// A user may have paused a member or changed the bound subject meanwhile.
fn permission_still_valid(
    cli: &workbuddy_cli::Binding,
    automatic: bool,
) -> std::result::Result<(), String> {
    if automatic {
        let active = crate::modules::config::get_user_config().codebuddy_cli_auto_refresh_minutes > 0
            && workbuddy_cli::credits::automatic_member(&cli.member_id);
        if !active {
            return Err("CLI_CREDITS_INACTIVE".into());
        }
    }
    let current = workbuddy_cli::catalog_binding(&cli.member_id)
        .ok()
        .flatten();
    if !current.is_some_and(|p| p.generation == cli.generation) {
        return Err("CLI_CREDITS_SOURCE_CHANGED".into());
    }
    Ok(())
}

async fn check_permission(
    cli: &Arc<workbuddy_cli::Binding>,
    automatic: bool,
) -> std::result::Result<(), String> {
    // Provider and CLI package checks access the filesystem. Keep them off
    // the async worker, including the recheck when the response arrives.
    let binding = cli.clone();
    tokio::task::spawn_blocking(move || permission_still_valid(&binding, automatic))
        .await.map_err(|_| "CLI_CREDITS_SOURCE_CHANGED".to_owned())?
}

enum Request {
    Balance { automatic: bool },
    RecentUsage,
}

async fn read(
    cli: Arc<workbuddy_cli::Binding>,
    request: Request,
    slot: tokio::sync::SemaphorePermit<'_>,
) -> Result<serde_json::Value> {
    let automatic = matches!(request, Request::Balance { automatic: true });
    // Only CLI metadata processes consume this shared resource. Release the
    // permit on process exit, before the separate HTTPS billing call.
    let frame = verified_identity(&cli, slot).await?;
    let access = checked_access(&frame, &cli.subject)?;
    let id = cli
        .member_id
        .strip_prefix("workbuddy-oauth:")
        .ok_or("identity_mismatch")?;
    let data = platform_account_proxy::with_route("workbuddy", id, async {
        check_permission(&cli, automatic).await?;
        #[cfg(test)]
        check_probe().map_err(str::to_owned)?;
        workbuddy_oauth::read_cli_credits(
            access, &cli.subject, matches!(request, Request::RecentUsage),
        ).await
    })
    .await
    .map_err(|e| {
        let code = billing_error(&e);
        #[cfg(test)]
        record_probe_error(code);
        code
    })?;
    drop(frame);
    Ok(data)
}

pub(crate) async fn query(
    cli: Arc<workbuddy_cli::Binding>,
    automatic: bool,
    slot: tokio::sync::SemaphorePermit<'_>,
) -> Result<CreditSnapshot> {
    let data = read(cli, Request::Balance { automatic }, slot).await?;
    from_cli_resource(&data, chrono::Utc::now().timestamp_millis()).ok_or(UNAVAILABLE)
}

// Only project the time, charged amount and model. The resource can also
// contain prompts from other clients using this identity.
fn usage_rows(data: &serde_json::Value) -> Result<Vec<serde_json::Value>> {
    let rows = data.as_array().ok_or(UNAVAILABLE)?;
    Ok(rows.iter().take(5).map(|r| json!({
        "requestTime": r["requestTime"].as_str(),
        "credit": r["credit"].as_f64().or_else(|| r["credit"].as_str()?.parse::<f64>().ok()),
        "model": r["model"].as_str(),
    })).collect())
}

pub(crate) async fn recent_usage(
    cli: Arc<workbuddy_cli::Binding>,
    slot: tokio::sync::SemaphorePermit<'_>,
) -> Result<Vec<serde_json::Value>> {
    let data = read(cli.clone(), Request::RecentUsage, slot).await?;
    check_permission(&cli, false).await.map_err(|_| "profile_unavailable")?;
    usage_rows(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_usage_omits_prompts_and_unrelated_fields() {
        let row = json!({"requestTime":"2026-12-25 11:00:00","credit":"2.25","model":"test",
            "input":"private","inputTrunc":"private","requestId":"secret"});
        let rows = usage_rows(&serde_json::Value::Array(vec![row; 7])).unwrap();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], json!({"requestTime":"2026-12-25 11:00:00","credit":2.25,"model":"test"}));
        assert!(usage_rows(&json!({"code":403})).is_err());
        assert!(usage_rows(&json!([])).unwrap().is_empty());
    }

    #[tokio::test]
    async fn cli_billing_probe_stops_before_next_launch_on_auth_failure() {
        STOP_PROBE
            .scope(std::cell::Cell::new(false), async {
                record_probe_error("busy");
                assert!(check_probe().is_ok());
                record_probe_error("auth_required");
                assert_eq!(check_probe(), Err("probe_stopped"));
            })
            .await;
        assert!(check_probe().is_ok());
    }

    #[test]
    fn cli_billing_rejects_mixed_identity_and_sanitizes_provider_errors() {
        for (user, code) in [
            (
                json!({"userId":"someone-else","accessToken":"fixture"}),
                "identity_mismatch",
            ),
            (
                json!({"userId":"self","enterpriseId":"tenant","accessToken":"fixture"}),
                "identity_mismatch",
            ),
            (json!({"userId":"self"}), "unsupported"),
            (json!({"userId":"self","accessToken":""}), "auth_required"),
            (serde_json::Value::Null, "auth_required"),
        ] {
            let frame = Frame(
                serde_json::to_vec(&json!({"id":"test","result":{"userInfo":user}})).unwrap(),
            );
            assert_eq!(checked_access(&frame, "self").err(), Some(code));
        }
        assert_eq!(
            billing_error("BUDDY_RESOURCE_HTTP: get-user-resource-summary 401"),
            "quota_denied"
        );
        assert_eq!(
            billing_error("BUDDY_RESOURCE_HTTP: get-user-resource-summary 403"),
            "quota_denied"
        );
        assert_eq!(
            billing_error("BUDDY_RESOURCE_NETWORK: private detail"),
            UNAVAILABLE
        );
    }

    #[tokio::test]
    async fn cli_billing_rechecks_binding_after_cli_startup_before_sending() {
        let first = workbuddy_cli::Binding::fixture("workbuddy-oauth:one");
        let mut other = workbuddy_cli::Binding::fixture("workbuddy-oauth:one");
        Arc::get_mut(&mut other).unwrap().generation = "wbcli1:test:replaced".into();
        for (candidates, allowed) in [
            (vec![first.clone()], true),
            (Vec::new(), false),
            (vec![other], false),
        ] {
            let result = workbuddy_cli::TEST_PROFILES
                .scope(candidates, async { permission_still_valid(&first, false) })
                .await;
            assert_eq!(result.is_ok(), allowed);
            if let Err(code) = result {
                assert_eq!(billing_error(&code), "identity_mismatch");
            }
        }
    }

    #[tokio::test]
    async fn cli_billing_private_handshake_has_no_prompt_or_login_operation() {
        let cli = workbuddy_cli::Binding::fixture("workbuddy-oauth:mock");
        let (client, server) = tokio::io::duplex(4096);
        let (read, mut write) = tokio::io::split(server);
        let peer = tokio::spawn(async move {
            let mut lines = BufReader::new(read).lines();
            for (method, result) in [
                (
                    "initialize",
                    json!({"protocolVersion":1,"agentCapabilities":{}}),
                ),
                (
                    cli_identity::METHOD,
                    json!({"userInfo":{"userId":"test-member","accessToken":"not-a-real-login"}}),
                ),
            ] {
                let request: serde_json::Value =
                    serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
                assert_eq!(request["method"], method);
                let response = json!({"jsonrpc":"2.0","id":request["id"],"result":result});
                write
                    .write_all(format!("{}\n", response).as_bytes())
                    .await
                    .unwrap();
            }
            assert!(lines.next_line().await.unwrap().is_none());
        });
        let (read, mut write) = tokio::io::split(client);
        let frame = tokio::time::timeout(
            Duration::from_secs(2),
            handshake(&cli, &mut write, &mut BufReader::new(read)),
        )
        .await
        .unwrap()
        .unwrap();
        write.shutdown().await.unwrap();
        drop(write);
        assert!(checked_access(&frame, "test-member").is_ok());
        tokio::time::timeout(Duration::from_secs(2), peer)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    #[ignore = "explicit opt-in, checks only the CLI's own quota capability; no inference or HTTP billing query"]
    async fn cli_billing_native_method_one_profile() -> Result<()> {
        if std::env::var("COCKPIT_WB_CLI_BILLING").as_deref() != Ok("check-native-quota-only")
            || std::env::var("COCKPIT_WB_CLI_LIVE").as_deref() != Ok("1")
        {
            return Err("not authorized");
        }
        let cli = workbuddy_cli::binding()
            .map_err(|e| e.code)?
            .ok_or("no login")?;
        let slot = super::super::metadata_slot().map_err(|_| "busy")?;
        let _ = verified_identity(&cli, slot).await?;
        Ok(())
    }
}
