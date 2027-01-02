use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::DateTime;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::commands::account::cli_launch::{antigravity_cli_proxy_pairs, find_cli};
use crate::models::TokenData;

use super::antigravity_background::{self, Child, Input};
use super::antigravity_cli_error::CliError;
use super::antigravity_cli_quota::installed_cli_version;
use super::antigravity_credential::{
    CLI_TOKEN_FILE, CLI_UNIFIED_SESSION_FILE, CLI_UNIFIED_TOKEN_FILE,
};
use super::antigravity_proxy::LaunchProxy;
use super::oauth::{FLEXIBLE_API_SCOPE, UNIFIED_OAUTH_CLIENT_KEY};
use super::t3code_provider_bindings::antigravity_identity::FORCE_PROFILE_TOKEN;

pub(crate) const UNIFIED_LOGIN_MIN_VERSION: (u32, u32, u32) = (1, 5, 28);
const OUTPUT_LIMIT: u64 = 256 * 1024;
const AUTH_URL_PREFIX: &str = "https://accounts.google.com/o/oauth2/auth";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LoginMode {
    #[default]
    Unified,
    Legacy,
}

impl LoginMode {
    pub(crate) fn for_token(token: &TokenData) -> Self {
        if token.is_unified_oauth() { Self::Unified } else { Self::Legacy }
    }

    pub(crate) fn env_value(self) -> &'static str {
        if self == Self::Unified { "1" } else { "0" }
    }

    pub(crate) fn configure(self, command: &mut Command) {
        command.env("AGY_UNIFIED_LOGIN", self.env_value());
    }
}

pub(crate) struct OAuthResult {
    pub(crate) token: TokenData,
    pub(crate) email: String,
}

pub(crate) struct OAuthSession {
    mode: LoginMode,
    pub(crate) auth_url: String,
    binary: PathBuf,
    proxy: Option<Vec<(String, String)>>,
    runtime: tokio::runtime::Handle,
    process: Option<(Child, tempfile::TempDir)>,
    stderr: tokio::task::JoinHandle<io::Result<Vec<u8>>>,
}

impl Drop for OAuthSession {
    fn drop(&mut self) {
        self.stderr.abort();
        let Some((mut child, home)) = self.process.take() else {
            return;
        };
        // A cancellation can drop the future during URL preparation, stdin write or wait.
        // Keep the isolated home alive until this particular worker has exited.
        let _ = child.start_kill();
        self.runtime.spawn(async move {
            match tokio::time::timeout(Duration::from_secs(3), child.wait()).await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => super::logger::log_warn(&format!("[agy] login wait: {error}")),
                Err(_) => super::logger::log_warn("[agy] login cleanup timed out"),
            }
            drop(child);
            drop(IsolatedHomeCleanup(Some(home)));
        });
    }
}

fn create_isolated_home(prefix: &str) -> io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

fn build_isolated_agy_command(
    binary: &Path,
    home: &Path,
    proxy_pairs: Option<&[(String, String)]>,
) -> Result<Command, String> {
    let mut command = antigravity_background::command(binary)
        .map_err(|error| format!("启动 agy 失败: {error}"))?;
    command
        .current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("TMPDIR", home)
        .env("TMP", home)
        .env("TEMP", home)
        .env("GEMINI_HOME", home.join(".gemini"))
        .env(FORCE_PROFILE_TOKEN, "1")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("NO_BROWSER", "1")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_API_KEY")
        .env_remove("GOOGLE_APPLICATION_CREDENTIALS")
        .env_remove("AGY_ADC_AUTH")
        .env_remove("GOOGLE_GEMINI_BASE_URL")
        .env_remove("CLOUD_CODE_URL");
    if let Some(pairs) = proxy_pairs {
        command.envs(pairs.iter().cloned());
    }
    Ok(command)
}

async fn read_bounded(pipe: impl AsyncRead + Unpin) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    pipe.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes).await?;
    if bytes.len() as u64 > OUTPUT_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "CLI output too large",
        ));
    }
    Ok(bytes)
}

pub(crate) async fn resolve_unified_cli() -> Result<PathBuf, String> {
    let binary = tokio::task::spawn_blocking(find_cli)
        .await
        .map_err(|error| format!("定位 agy CLI 失败: {error}"))?
        .ok_or_else(|| "ANTIGRAVITY_UNIFIED_CLI_REQUIRED".to_string())?;
    let (_, version) = installed_cli_version(&binary).await?;
    if version < UNIFIED_LOGIN_MIN_VERSION {
        return Err("ANTIGRAVITY_UNIFIED_CLI_OUTDATED".to_string());
    }
    Ok(binary)
}

pub(crate) fn extract_auth_url(output: &str) -> Option<String> {
    for token in output.split_whitespace() {
        let cleaned = token.trim_matches(|ch: char| {
            matches!(ch, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']' | ',')
        });
        if cleaned.starts_with(AUTH_URL_PREFIX)
            || cleaned.starts_with("https://accounts.google.com/o/oauth2/v2/auth")
        {
            if let Ok(parsed) = url::Url::parse(cleaned) {
                if parsed.scheme() == "https" && parsed.host_str() == Some("accounts.google.com") {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn extract_complete_auth_url(output: &str, eof: bool) -> Option<String> {
    if eof {
        return extract_auth_url(output);
    }
    let (head, _) = output.rsplit_once(char::is_whitespace)?;
    extract_auth_url(head)
}

pub(crate) fn sanitize_login_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("ANTIGRAVITY_OAUTH_CODE_REJECTED".to_string());
    }
    if trimmed
        .chars()
        .any(|ch| ch == '\r' || ch == '\n' || ch.is_control())
    {
        return Err("ANTIGRAVITY_OAUTH_CODE_REJECTED".to_string());
    }
    Ok(trimmed.to_string())
}

// Unstructured diagnostics are only used for classification.
const LOCATION_ERROR: &str = "Your current account is not eligible for Antigravity, because it is not currently available in your location.";

fn is_agy_transport_failure(output: &str) -> bool {
    super::oauth::is_transient_network_message(output)
        || output.contains("token exchange failed due to a network error")
        || output.contains("dial tcp")
        || output.contains("context deadline exceeded")
}

fn login_failure(output: &str) -> &'static str {
    let output = output.to_ascii_lowercase();
    if output.contains(super::antigravity_cli_quota::REGION_REJECTION) {
        LOCATION_ERROR
    } else if output.contains("invalid_grant") || output.contains("invalid authorization code") {
        "ANTIGRAVITY_OAUTH_CODE_REJECTED"
    } else if output.contains("access_denied") {
        "ANTIGRAVITY_OAUTH_DENIED"
    } else if is_agy_transport_failure(&output) {
        "ANTIGRAVITY_OAUTH_NETWORK"
    } else {
        "ANTIGRAVITY_OAUTH_FAILED"
    }
}

pub(crate) async fn start_session(
    account_id: Option<&str>,
    mode: LoginMode,
) -> Result<OAuthSession, String> {
    let binary = resolve_unified_cli().await?;
    // Reauthorization must use the same exit as the account's quota and switch
    // commands. A new account has no binding, so it follows the platform.
    let route = match account_id {
        Some(id) => super::antigravity_proxy::launch_proxy(id).await?,
        None => LaunchProxy::Follow,
    };
    start_login(binary, antigravity_cli_proxy_pairs(&route), mode).await
}

async fn start_login(
    binary: PathBuf,
    proxy: Option<Vec<(String, String)>>,
    mode: LoginMode,
) -> Result<OAuthSession, String> {
    let temp_dir = tokio::task::spawn_blocking(|| create_isolated_home("cockpit-agy-login-"))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("创建 agy 登录临时目录失败: {error}"))?;
    let mut command = build_isolated_agy_command(&binary, temp_dir.path(), proxy.as_deref())?;
    mode.configure(&mut command);
    command.args(["login", "--no-browser"]);
    let mut child = antigravity_background::spawn(command, Input::Piped)
        .await
        .map_err(|error| format!("启动 agy 登录流程失败: {error}"))?;
    // Drain stderr immediately. A full diagnostic pipe must not block the URL on stdout.
    let stderr = child.stderr.take().ok_or("agy stderr")?;
    let mut session = OAuthSession {
        mode,
        auth_url: String::new(),
        binary,
        proxy,
        runtime: tokio::runtime::Handle::current(),
        process: Some((child, temp_dir)),
        stderr: tokio::spawn(read_bounded(stderr)),
    };
    let (child, _) = session.process.as_mut().unwrap();
    let stdout = child.stdout.as_mut().ok_or("agy stdout")?;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    let auth_url = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let n = stdout
                .read(&mut chunk)
                .await
                .map_err(|error| format!("读取 agy 登录链接失败: {error}"))?;
            if n == 0 {
                if let Some(url) =
                    extract_complete_auth_url(&String::from_utf8_lossy(&buffer), true)
                {
                    return Ok(url);
                }
                break;
            }
            buffer.extend_from_slice(&chunk[..n]);
            if buffer.len() as u64 > OUTPUT_LIMIT {
                return Err("agy 登录输出过长".to_string());
            }
            let text = String::from_utf8_lossy(&buffer);
            if let Some(url) = extract_complete_auth_url(&text, false) {
                return Ok(url);
            }
        }
        let errors = (&mut session.stderr)
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
        if let Some(detail) = CliError::from_output(&buffer, &errors, &[]) {
            return Err(detail.display());
        }
        Err("未能从 agy login 获取授权链接".to_string())
    })
    .await
    .map_err(|_| "ANTIGRAVITY_OAUTH_TIMEOUT".to_string())??;
    session.auth_url = auth_url;
    Ok(session)
}

fn verified_email_from_jwt(jwt: &str) -> Option<String> {
    use base64::{
        engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
        Engine as _,
    };

    let payload_b64 = jwt.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .or_else(|_| URL_SAFE.decode(payload_b64))
        .ok()?;
    let claims = serde_json::from_slice::<Value>(&decoded).ok()?;
    if claims.get("email_verified").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    claims
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(crate) fn parse_cli_token_file(
    raw: &str,
    from_unified_file: bool,
) -> Result<(TokenData, Option<String>), String> {
    let payload: Value =
        serde_json::from_str(raw).map_err(|error| format!("解析 agy 凭据失败: {error}"))?;
    let token_obj = payload
        .get("token")
        .and_then(Value::as_object)
        .ok_or_else(|| "agy 凭据缺少 token 字段".to_string())?;
    let access_token = token_obj
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string();
    let refresh_token = token_obj
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "agy 凭据缺少 refresh_token".to_string())?
        .to_string();

    let now = chrono::Utc::now().timestamp();
    let expiry_timestamp = token_obj
        .get("expiry")
        .and_then(Value::as_str)
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| {
            let expires_in = token_obj
                .get("expires_in")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            now + expires_in
        });
    let expires_in = (expiry_timestamp - now).max(0);
    let id_token = payload
        .get("id_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let email = id_token
        .as_deref()
        .and_then(verified_email_from_jwt)
        .or_else(|| {
            payload
                .get("id_token_email")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        });
    let is_unified = from_unified_file
        || payload.get("unified").and_then(Value::as_bool) == Some(true)
        || super::oauth::id_token_uses_unified_client(id_token.as_deref())
        || super::oauth::scope_has_flexible_api(token_obj.get("scope").and_then(Value::as_str));
    let scope = token_obj
        .get("scope")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| is_unified.then(|| FLEXIBLE_API_SCOPE.to_string()));
    let client_key = is_unified.then(|| UNIFIED_OAUTH_CLIENT_KEY.to_string());

    let mut token = TokenData::new(
        access_token,
        refresh_token,
        expires_in,
        email.clone(),
        None,
        None,
    )
    .with_oauth_metadata(client_key, id_token)
    .with_granted_scopes(scope);
    token.expiry_timestamp = expiry_timestamp;
    Ok((token, email))
}

// agy currently emits "Signed in as address (Google OAuth)." on stdout.
// Never accept an arbitrary address from a warning, log line or account hint.
fn status_email(stdout: &[u8]) -> Result<String, String> {
    let invalid = "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE";
    let text = std::str::from_utf8(stdout).map_err(|_| invalid)?;
    let mut lines = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Signed in as "));
    let value = lines.next().ok_or(invalid)?;
    if lines.next().is_some() {
        return Err(invalid.into());
    }
    let email = value
        .split_once(" (")
        .map(|(mail, _)| mail)
        .unwrap_or(value)
        .trim();
    let (local, domain) = email.split_once('@').ok_or(invalid)?;
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || email
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(invalid.into());
    }
    Ok(email.to_string())
}

async fn login_email(
    binary: &Path,
    home: &Path,
    proxy: Option<&[(String, String)]>,
    mode: LoginMode,
) -> Result<String, String> {
    let mut command = build_isolated_agy_command(binary, home, proxy)?;
    mode.configure(&mut command);
    command.args(["login", "--status"]);
    let (status, stdout, stderr) =
        super::antigravity_cli_quota::run(command, Duration::from_secs(15))
            .await
            .map_err(|error| error.code().to_string())?;
    if !status.success() {
        return Err(renewal_error(&stdout, &stderr));
    }
    status_email(&stdout)
}

pub(crate) async fn check_import_login(token: &TokenData) -> Result<String, String> {
    let binary = resolve_unified_cli().await?;
    let proxy = antigravity_cli_proxy_pairs(&LaunchProxy::Follow);
    verify_import_login(&binary, token, proxy.as_deref()).await
}

async fn verify_import_login(
    binary: &Path,
    token: &TokenData,
    proxy: Option<&[(String, String)]>,
) -> Result<String, String> {
    let account = crate::models::Account::new(
        String::new(),
        token.email.clone().unwrap_or_default(),
        token.clone(),
    );
    let home = tokio::task::spawn_blocking(move || {
        let home = create_isolated_home("cockpit-agy-status-")?;
        let dir = home.path().join(".gemini/antigravity-cli");
        fs::create_dir_all(&dir)?;
        super::antigravity_credential::write_cli_profile_token(&dir, &account)?;
        Ok::<_, io::Error>(home)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    let email = login_email(binary, home.path(), proxy, LoginMode::for_token(token)).await?;
    check_email(token.email.as_deref(), &email)?;
    Ok(email)
}

pub(super) fn check_email(expected: Option<&str>, actual: &str) -> Result<(), String> {
    if expected.is_some_and(|mail| !mail.trim().eq_ignore_ascii_case(actual.trim())) {
        return Err("ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH".into());
    }
    Ok(())
}

pub(crate) async fn submit_and_finish(
    mut session: OAuthSession,
    raw_input: &str,
) -> Result<OAuthResult, String> {
    finish_login(&mut session, raw_input, Duration::from_secs(45)).await
}

async fn finish_login(
    session: &mut OAuthSession,
    raw_input: &str,
    timeout: Duration,
) -> Result<OAuthResult, String> {
    let input = sanitize_login_input(raw_input)?;
    let (child, temp_dir) = session.process.as_mut().ok_or("ANTIGRAVITY_OAUTH_FAILED")?;
    let mut stdin = child.stdin.take().ok_or("ANTIGRAVITY_OAUTH_FAILED")?;
    let stdout = child.stdout.take().ok_or("ANTIGRAVITY_OAUTH_FAILED")?;
    let (status, stdout_bytes, stderr_bytes) = tokio::time::timeout(timeout, async {
        let input_line = format!("{input}\n");
        let submit = async move {
            stdin.write_all(input_line.as_bytes()).await?;
            stdin.flush().await
        };
        let read_errors = async { (&mut session.stderr).await.map_err(io::Error::other)? };
        let (write, status, output, errors) =
            tokio::join!(submit, child.wait(), read_bounded(stdout), read_errors);
        let status = status.map_err(|error| format!("等待 agy 登录结束失败: {error}"))?;
        // Prefer a concrete failure from agy when it exited before reading the code.
        if status.success() {
            write.map_err(|error| format!("向 agy 提交授权码失败: {error}"))?;
        }
        Ok::<_, String>((
            status,
            output.map_err(|e| e.to_string())?,
            errors.map_err(|e| e.to_string())?,
        ))
    })
    .await
    .map_err(|_| "ANTIGRAVITY_OAUTH_TIMEOUT".to_string())??;

    if !status.success() {
        if let Some(detail) = CliError::from_output(&stdout_bytes, &stderr_bytes, &[&input]) {
            return Err(detail.display());
        }
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&stderr_bytes),
            String::from_utf8_lossy(&stdout_bytes)
        );
        return Err(login_failure(&combined).into());
    }

    let profile_dir = temp_dir.path().join(".gemini").join("antigravity-cli");
    let requested_unified = session.mode == LoginMode::Unified;
    let (raw, is_unified_file) = tokio::task::spawn_blocking(move || {
        // A CLI can write both files. Prefer this flow's mode, and still
        // verify the grant below for versions using the common filename.
        let (selected, other) = if requested_unified {
            (CLI_UNIFIED_TOKEN_FILE, CLI_TOKEN_FILE)
        } else {
            (CLI_TOKEN_FILE, CLI_UNIFIED_TOKEN_FILE)
        };
        match fs::read_to_string(profile_dir.join(selected)) {
            Ok(raw) => Ok((raw, requested_unified)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::read_to_string(profile_dir.join(other)).map(|raw| (raw, !requested_unified))
            }
            Err(error) => Err(error),
        }
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| format!("读取 agy 登录凭据失败: {error}"))?;
    let (mut token, expected) = parse_cli_token_file(&raw, is_unified_file)?;
    // Only accept the grant requested for this session. A legacy grant must
    // retain its own client metadata for subsequent renewals.
    if token.is_unified_oauth() != requested_unified {
        return Err("ANTIGRAVITY_OAUTH_MODE_MISMATCH".into());
    }
    if token.access_token.is_empty() || token.expiry_timestamp <= chrono::Utc::now().timestamp() {
        return Err("ANTIGRAVITY_OAUTH_ACCESS_INVALID".into());
    }
    // The status check belongs to the same login. Do not re-resolve another
    // installation or start a second version probe after the code was accepted.
    let email = login_email(
        &session.binary,
        temp_dir.path(),
        session.proxy.as_deref(),
        session.mode,
    )
    .await
    .map_err(|reason| match reason.as_str() {
        "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE" => "ANTIGRAVITY_OAUTH_STATUS_UNKNOWN".to_owned(),
        _ => reason,
    })?;
    check_email(expected.as_deref(), &email)?;
    token.email = Some(email.clone());
    if session.mode == LoginMode::Legacy {
        token.oauth_client_key = Some(super::oauth::DEFAULT_OAUTH_CLIENT_KEY.into());
    }
    Ok(OAuthResult { token, email })
}

fn validate_renewal(previous: &TokenData, next: &TokenData, now: i64) -> Result<(), String> {
    if let (Some(expected), Some(actual)) = (&previous.email, &next.email) {
        if !expected.trim().eq_ignore_ascii_case(actual.trim()) {
            return Err("ANTIGRAVITY_SWITCH_BUSY".into());
        }
    }
    if previous.is_unified_oauth() != next.is_unified_oauth()
        || previous.email.is_some() && next.email.is_none()
        || next.access_token.trim().is_empty()
        || next.expiry_timestamp <= now
        || (!previous.access_token.is_empty() && next.expiry_timestamp <= previous.expiry_timestamp)
    {
        return Err("ANTIGRAVITY_RENEWAL_FAILED".into());
    }
    Ok(())
}

fn renewal_error(stdout: &[u8], stderr: &[u8]) -> String {
    let reason = renewal_reason(stdout, stderr);
    let Some(detail) = CliError::from_output(stdout, stderr, &[]) else {
        return reason;
    };
    if reason == LOCATION_ERROR {
        return detail.display();
    }
    // The first line is consumed by refresh/recovery policy, the rest is for the dialog.
    format!("{reason}\n{}", detail.display())
}

pub(super) fn renewal_login_failure(error: &str) -> Option<super::antigravity_cli_quota::QuotaError> {
    use super::antigravity_cli_quota::QuotaError;
    // Only the structured first line is authoritative. A transport error may
    // include arbitrary CLI diagnostics on the following lines.
    match error.lines().next()? {
        "error_code=invalid_grant: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE" => Some(QuotaError::InvalidGrant),
        "error_code=invalid_token: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE"
        | "ANTIGRAVITY_QUOTA_AUTH_REQUIRED" => Some(QuotaError::AuthRequired),
        _ => None,
    }
}

fn renewal_reason(stdout: &[u8], stderr: &[u8]) -> String {
    let output = format!(
        "{}\n{}",
        String::from_utf8_lossy(stderr),
        String::from_utf8_lossy(stdout)
    )
    .to_ascii_lowercase();
    if output.contains(super::antigravity_cli_quota::REGION_REJECTION) {
        return LOCATION_ERROR.to_string();
    }
    for code in [
        "invalid_grant",
        "unauthorized_client",
        "invalid_client",
        "invalid_token",
        "access_denied",
        "insufficient_scope",
    ] {
        if output.contains(code) {
            return format!("error_code={code}: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE");
        }
    }
    if super::antigravity_cli_quota::is_usage_sign_in_prompt(&output) {
        return super::antigravity_cli_quota::QuotaError::AuthRequired.code().into();
    }
    if is_agy_transport_failure(&output) {
        return "刷新请求失败: [transient_transport] agy usage".into();
    }
    "ANTIGRAVITY_RENEWAL_FAILED".into()
}

async fn renew_with_cli(
    mut command: Command,
    path: &Path,
    seed: &[u8],
) -> Result<TokenData, String> {
    // login --status verifies the grant but does not persist a renewed token.
    // usage writes it before fetching quotas. The account need not support quotas.
    command
        .args(["usage", "--json"])
        .env("AGY_CLI_NONINTERACTIVE_HEADLESS", "1");
    let child = antigravity_background::spawn(command, Input::Null)
        .await
        .map_err(|error| format!("启动 agy 失败: {error}"))?;
    #[cfg(unix)]
    let mut owner = antigravity_background::ProbeChild::new(child);
    #[cfg(unix)]
    let child = owner.child();
    #[cfg(not(unix))]
    let mut child = child;
    let stdout = child.stdout.take().ok_or("agy stdout")?;
    let stderr = child.stderr.take().ok_or("agy stderr")?;
    let output =
        async { tokio::try_join!(child.wait(), read_bounded(stdout), read_bounded(stderr)) };
    tokio::pin!(output);
    loop {
        let finished = tokio::select! {
            result = &mut output => Some(result.map_err(|e| format!("等待 agy 进程结束失败: {e}"))?),
            _ = tokio::time::sleep(Duration::from_millis(200)) => None,
        };
        let raw = match tokio::fs::File::open(path).await {
            Ok(file) => read_bounded(file).await,
            Err(error) => Err(error),
        };
        match raw {
            Ok(bytes) if bytes != seed => {
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE")?;
                match parse_cli_token_file(text, path.ends_with(CLI_UNIFIED_TOKEN_FILE)) {
                    Ok((next, _)) if !next.access_token.is_empty() => return Ok(next),
                    // The CLI can clear a rejected grant. Wait for its error code.
                    _ if finished.is_none() => continue,
                    _ => {}
                }
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("读取刷新后的 agy 凭据失败: {e}"));
            }
            _ => {}
        }
        if let Some((_, stdout, stderr)) = finished {
            return Err(renewal_error(&stdout, &stderr));
        }
    }
}

// The quota process may still have its log or database open when the credential
// is ready. Clean up off the async worker, including on timeout or cancellation.
struct IsolatedHomeCleanup(Option<tempfile::TempDir>);

impl Drop for IsolatedHomeCleanup {
    fn drop(&mut self) {
        let Some(home) = self.0.take() else { return };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        runtime.spawn_blocking(move || {
            let path = home.keep();
            let result = fs::remove_dir_all(&path);
            #[cfg(windows)]
            let result = result.or_else(|error| {
                // The worker's kill-on-close job releases Windows handles asynchronously.
                if !matches!(error.raw_os_error(), Some(5 | 32 | 145)) {
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(150));
                fs::remove_dir_all(path)
            });
            if let Err(error) = result {
                super::logger::log_warn(&format!("[agy] profile cleanup: {}", error.kind()));
            }
        });
    }
}

async fn request_renewal(
    binary: &Path,
    refresh_token: String,
    mode: LoginMode,
    proxy_pairs: Option<Vec<(String, String)>>,
) -> Result<TokenData, String> {
    let unified = mode == LoginMode::Unified;
    // Never seed a usable access token: agy can reuse it throughout Cockpit's
    // early renewal window. Let the CLI supply the identity and the new expiry.
    let mut seed = serde_json::json!({
        "token": { "token_type": "Bearer", "refresh_token": refresh_token },
        "auth_method": "consumer",
    });
    if unified {
        seed["unified"] = true.into();
    }
    let seed = seed.to_string();
    let (home, path, seed) = tokio::task::spawn_blocking(move || {
        let home = create_isolated_home("cockpit-agy-refresh-")
            .map_err(|error| format!("创建 agy 刷新临时目录失败: {error}"))?;
        let dir = home.path().join(".gemini").join("antigravity-cli");
        fs::create_dir_all(&dir).map_err(|error| format!("创建 agy 配置目录失败: {error}"))?;
        let path = dir.join(if unified {
            CLI_UNIFIED_TOKEN_FILE
        } else {
            CLI_TOKEN_FILE
        });
        super::atomic_write::write_secret_string_atomic(&path, &seed)?;
        if unified {
            super::atomic_write::write_bytes_atomic(&dir.join(CLI_UNIFIED_SESSION_FILE), &[])?;
        }
        Ok::<_, String>((home, path, seed))
    })
    .await
    .map_err(|error| error.to_string())??;
    let mut command = build_isolated_agy_command(binary, home.path(), proxy_pairs.as_deref())?;
    mode.configure(&mut command);
    let _cleanup = IsolatedHomeCleanup(Some(home));
    tokio::time::timeout(
        Duration::from_secs(20),
        renew_with_cli(command, &path, seed.as_bytes()),
    )
    .await
    .map_err(|_| "刷新请求失败: [transient_transport] agy usage timeout".to_string())?
}

// Only share the CLI result. Each waiter checks its own identity and preserves
// its own project/session fields. Dropping the last waiter cancels the child.
fn shared_renewal(
    key: String,
    request: impl std::future::Future<Output = Result<TokenData, String>> + Send + 'static,
) -> impl std::future::Future<Output = Result<TokenData, String>> {
    use futures_util::future::{BoxFuture, FutureExt, WeakShared};
    use std::{
        collections::HashMap,
        sync::{LazyLock, Mutex},
    };
    type Flight = WeakShared<BoxFuture<'static, Result<TokenData, String>>>;
    static ACTIVE: LazyLock<Mutex<HashMap<String, Flight>>> = LazyLock::new(Default::default);
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(flight) = active.get(&key).and_then(WeakShared::upgrade) {
        return flight;
    }
    active.retain(|_, flight| flight.upgrade().is_some());
    let flight = request.boxed().shared();
    if let Some(weak) = flight.downgrade() {
        active.insert(key, weak);
    }
    flight
}

pub(crate) async fn refresh_saved_token(
    current_token: &TokenData,
    launch_proxy: &LaunchProxy,
) -> Result<TokenData, String> {
    let proxy_pairs = antigravity_cli_proxy_pairs(launch_proxy);
    let mode = LoginMode::for_token(current_token);
    let key = super::antigravity_credential::token_fingerprint(
        &serde_json::json!([current_token.refresh_token, mode == LoginMode::Unified, proxy_pairs]).to_string(),
    );
    let refresh_token = current_token.refresh_token.clone();
    let refreshed = shared_renewal(key, async move {
        let binary = resolve_unified_cli().await?;
        request_renewal(&binary, refresh_token, mode, proxy_pairs).await
    })
    .await?;
    merge_renewal(current_token, refreshed, chrono::Utc::now().timestamp())
}

fn merge_renewal(
    current_token: &TokenData,
    mut refreshed: TokenData,
    now: i64,
) -> Result<TokenData, String> {
    validate_renewal(current_token, &refreshed, now)?;
    refreshed.email = current_token.email.clone().or(refreshed.email);
    refreshed.project_id = current_token.project_id.clone();
    refreshed.session_id = current_token.session_id.clone();
    refreshed.is_gcp_tos = current_token.is_gcp_tos;
    if refreshed.oauth_client_key.is_none() {
        refreshed
            .oauth_client_key
            .clone_from(&current_token.oauth_client_key);
    }
    if refreshed.granted_scopes.is_none() {
        refreshed
            .granted_scopes
            .clone_from(&current_token.granted_scopes);
    }
    if refreshed.id_token.is_none() {
        refreshed.id_token = current_token.id_token.clone();
    }
    Ok(refreshed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

    #[cfg(unix)]
    #[tokio::test]
    async fn login_owns_its_child_and_verifies_the_returned_account() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy");
        fs::write(&binary, r#"#!/bin/sh
set -eu
test "$AGY_CLI_FORCE_FILE_TOKEN_STORAGE" = 1
test "$1" = login
if [ "$2" = --status ]; then
    if test -f "$GEMINI_HOME/no-identity"; then
        echo "Unexpected status for hidden@example.invalid"
        exit 0
    fi
    echo "Signed in as fixture@example.invalid (Google OAuth)."
    exit 0
fi
test "$2" = --no-browser
echo "https://accounts.google.com/o/oauth2/auth?state=fixture"
read -r input
case "$input" in
    rejected) echo "Error: invalid_grant $input" >&2; exit 1 ;;
    ask_for_verification) echo "Error: verify the account" >&2; echo "Verify account: https://accounts.google.com/verify" >&2; exit 2 ;;
    wait) exec sleep 30 ;;
    wrong) email="another@example.invalid" ;;
    success|no-identity|expired) email="fixture@example.invalid" ;;
    *) exit 3 ;;
esac
mkdir -p "$GEMINI_HOME/antigravity-cli"
ttl=3600
if [ "$input" = expired ]; then ttl=0; fi
if [ "$input" = no-identity ]; then touch "$GEMINI_HOME/no-identity"; fi
echo "{\"token\":{\"access_token\":\"fixture\",\"refresh_token\":\"fixture\",\"expires_in\":$ttl},\"id_token_email\":\"$email\",\"unified\":true}" > "$GEMINI_HOME/antigravity-cli/antigravity-oauth-token-unified"
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();

        for input in [
            "rejected",
            "ask_for_verification",
            "no-identity",
            "expired",
            "wrong",
            "wait",
            "cancel",
            "success",
        ] {
            let mut session = start_login(binary.clone(), None, LoginMode::Unified)
                .await
                .unwrap();
            let (child, home) = session.process.as_ref().unwrap();
            let home = home.path().to_owned();
            let pid = child.id().unwrap() as i32;
            match input {
                "cancel" => drop(session),
                "wait" => {
                    let err = finish_login(&mut session, input, Duration::from_millis(100))
                        .await
                        .err()
                        .unwrap();
                    assert_eq!(err, "ANTIGRAVITY_OAUTH_TIMEOUT");
                    drop(session);
                }
                "success" => {
                    let result = submit_and_finish(session, input).await.unwrap();
                    assert_eq!(result.email, "fixture@example.invalid");
                    assert!(result.token.is_unified_oauth());
                }
                _ => {
                    let error = submit_and_finish(session, input).await.err().unwrap();
                    match input {
                        "no-identity" => assert_eq!(error, "ANTIGRAVITY_OAUTH_STATUS_UNKNOWN"),
                        "expired" => assert_eq!(error, "ANTIGRAVITY_OAUTH_ACCESS_INVALID"),
                        "rejected" => {
                            assert!(error.contains("invalid_grant"));
                            assert!(!error.contains(input));
                        }
                        "ask_for_verification" => {
                            assert!(error
                                .contains("Verify account: https://accounts.google.com/verify"))
                        }
                        _ => assert_eq!(error, "ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH"),
                    }
                }
            }
            tokio::time::timeout(Duration::from_secs(4), async {
                while home.exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            // Signal 0 only queries the PID. A zombie would still exist.
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
            assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn legacy_login_reads_only_the_selected_grant_before_any_quota_check() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy");
        fs::write(&binary, r#"#!/bin/sh
set -eu
test "$1" = login
if [ "$2" = --status ]; then
    test "$AGY_UNIFIED_LOGIN" = 0
    echo "Signed in as fixture@example.invalid (Google OAuth)."
    exit 0
fi
echo "https://accounts.google.com/o/oauth2/auth?state=$AGY_UNIFIED_LOGIN"
read -r input
mkdir -p "$GEMINI_HOME/antigravity-cli"
echo '{"token":{"access_token":"fixture","refresh_token":"legacy-rt","expires_in":3600},"id_token_email":"fixture@example.invalid"}' > "$GEMINI_HOME/antigravity-cli/antigravity-oauth-token"
if [ "$input" = ok ]; then
    echo '{"token":{"access_token":"other","refresh_token":"other-rt","expires_in":3600},"id_token_email":"another@example.invalid"}' > "$GEMINI_HOME/antigravity-cli/antigravity-oauth-token-unified"
fi
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let (legacy, unified) = tokio::join!(
            start_login(binary.clone(), None, LoginMode::Legacy),
            start_login(binary, None, LoginMode::Unified)
        );
        let (legacy, unified) = (legacy.unwrap(), unified.unwrap());
        assert!(legacy.auth_url.ends_with("state=0"));
        assert!(unified.auth_url.ends_with("state=1"));
        let saved = submit_and_finish(legacy, "ok").await.unwrap();
        assert_eq!(saved.email, "fixture@example.invalid");
        assert_eq!(saved.token.refresh_token, "legacy-rt");
        assert_eq!(
            saved.token.oauth_client_key.as_deref(),
            Some(crate::modules::oauth::DEFAULT_OAUTH_CLIENT_KEY)
        );
        assert!(!saved.token.is_unified_oauth());
        assert_eq!(
            submit_and_finish(unified, "wrong-mode")
                .await
                .err()
                .as_deref(),
            Some("ANTIGRAVITY_OAUTH_MODE_MISMATCH")
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn import_renews_and_checks_only_the_selected_grant() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("agy");
        fs::write(&binary, r#"#!/bin/sh
set -eu
cd "$GEMINI_HOME/antigravity-cli"
case "$AGY_UNIFIED_LOGIN" in
  0) file=antigravity-oauth-token
     test ! -e antigravity-oauth-token-unified
     test ! -e antigravity-oauth-token-unified-session ;;
  1) file=antigravity-oauth-token-unified
     test ! -e antigravity-oauth-token
     test -f antigravity-oauth-token-unified-session ;;
  *) exit 1 ;;
esac
case "$1 $2" in
  "usage --json")
    grep -q "sample-$AGY_UNIFIED_LOGIN" "$file"
    printf '{"token":{"access_token":"fresh-%s","refresh_token":"rotated","expires_in":3600},"id_token_email":"fixture@example.org"}' "$AGY_UNIFIED_LOGIN" > "$file" ;;
  "login --status")
    grep -q "fresh-$AGY_UNIFIED_LOGIN" "$file"
    echo "Signed in as fixture@example.org (Google OAuth)." ;;
  *) exit 1 ;;
esac
"#).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        for (mode, refresh) in [(LoginMode::Legacy, "sample-0"), (LoginMode::Unified, "sample-1")] {
            let mut token = request_renewal(&binary, refresh.into(), mode, None).await.unwrap();
            assert_eq!(LoginMode::for_token(&token), mode);
            assert_eq!(verify_import_login(&binary, &token, None).await.unwrap(), "fixture@example.org");
            token.email = Some("different@example.org".into());
            assert_eq!(
                verify_import_login(&binary, &token, None).await.unwrap_err(),
                "ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH"
            );
        }
        assert!(request_renewal(&binary, "sample-1".into(), LoginMode::Legacy, None).await.is_err());
    }

    #[test]
    fn status_requires_one_signed_in_identity() {
        let email = status_email(b"Signed in as A@example.org (Google OAuth).\r\n").unwrap();
        check_email(Some("a@example.org"), &email).unwrap();
        assert!(check_email(Some("other@example.org"), &email).is_err());
        assert!(status_email(b"not signed in. email=a@example.org").is_err());
        assert!(status_email(b"Signed in as \n").is_err());
        assert!(status_email(b"Signed in as a@b.co\nSigned in as c@d.co").is_err());
    }

    #[test]
    fn renewal_rejects_stale_or_unrelated_results() {
        let old = TokenData::new(
            "old".into(),
            "r".into(),
            0,
            Some("a@example.org".into()),
            None,
            None,
        );
        let now = old.expiry_timestamp;
        assert!(validate_renewal(&old, &old, now).is_err());
        // A successful CLI status check can leave a still-valid grant untouched.
        assert!(validate_renewal(&old, &old, now - 120).is_err());
        let mut next = old.clone();
        next.expiry_timestamp += 3600;
        next.access_token = "new".into();
        assert!(validate_renewal(&old, &next, now).is_ok());
        next.email = Some("b@example.org".into());
        assert!(validate_renewal(&old, &next, now).is_err());
    }

    #[test]
    fn legacy_renewal_preserves_the_grant_and_rejects_wrong_or_missing_identity() {
        let old = TokenData::new(
            "a".into(),
            "r".into(),
            0,
            Some("legacy@example.org".into()),
            Some("project".into()),
            None,
        )
        .with_oauth_metadata(Some("legacy".into()), Some("id".into()))
        .with_granted_scopes(Some(super::super::oauth::AICODE_SCOPE.into()));
        let raw = r#"{"id_token_email":"legacy@example.org","token":{"access_token":"new","refresh_token":"r2","expires_in":3600}}"#;
        let next = parse_cli_token_file(raw, false).unwrap().0;
        let renewed = merge_renewal(&old, next.clone(), old.expiry_timestamp).unwrap();
        assert!(!renewed.is_unified_oauth());
        assert_eq!(renewed.granted_scopes, old.granted_scopes);
        assert_eq!(renewed.oauth_client_key, old.oauth_client_key);
        assert_eq!(renewed.id_token, old.id_token);
        assert_eq!(renewed.refresh_token, "r2");
        assert_eq!(renewed.project_id, old.project_id);
        let mut missing = next;
        missing.email = None;
        assert!(merge_renewal(&old, missing, old.expiry_timestamp).is_err());
        assert!(merge_renewal(
            &old,
            parse_cli_token_file(raw, true).unwrap().0,
            old.expiry_timestamp
        )
        .is_err());
    }

    #[test]
    fn location_rejection_is_specific_and_does_not_include_cli_logs() {
        let output = format!("access_denied {LOCATION_ERROR} private");
        assert_eq!(login_failure(&output), LOCATION_ERROR);
        assert_eq!(renewal_error(b"", output.as_bytes()), LOCATION_ERROR);
    }

    #[test]
    fn renewal_errors_distinguish_revocation_from_transport_without_leaking_output() {
        let prompt = b"Error: Please sign in to view account usage.";
        for (stdout, stderr) in [(&prompt[..], &b""[..]), (&b""[..], &prompt[..])] {
            let error = renewal_error(stdout, stderr);
            assert_eq!(
                renewal_login_failure(&error).map(|kind| kind.code()),
                Some("ANTIGRAVITY_QUOTA_AUTH_REQUIRED")
            );
        }
        for error in [
            "ANTIGRAVITY_RENEWAL_FAILED\ninvalid_grant",
            "[transient_transport] agy usage\nANTIGRAVITY_QUOTA_AUTH_REQUIRED",
            "error_code=insufficient_scope: ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE",
            LOCATION_ERROR,
        ] {
            assert!(renewal_login_failure(error).is_none());
        }
        let error = renewal_error(b"secret", b"invalid_grant connection reset");
        assert_eq!(renewal_login_failure(&error).map(|kind| kind.code()), Some("invalid_grant"));
        assert!(error.contains("invalid_grant"));
        assert!(!error.contains("secret"));
        assert!(!super::super::oauth::is_transient_refresh_transport_error(
            &error
        ));
        let error = renewal_error(b"", b"dial tcp: connection refused");
        assert!(super::super::oauth::is_transient_refresh_transport_error(
            &error
        ));
    }

    #[tokio::test]
    async fn concurrent_renewals_share_only_in_flight_requests_for_the_same_key() {
        let first = shared_renewal("first".into(), async { Err("first".into()) });
        let same = shared_renewal("first".into(), async { panic!("duplicate renewal") });
        let other = shared_renewal("other".into(), async { Err("other".into()) });
        assert_eq!(first.await.unwrap_err(), "first");
        assert_eq!(same.await.unwrap_err(), "first");
        assert_eq!(other.await.unwrap_err(), "other");
        let retry = shared_renewal("first".into(), async { Err("retry".into()) });
        assert_eq!(retry.await.unwrap_err(), "retry");
    }

    #[tokio::test]
    async fn cancelled_renewal_removes_its_isolated_credentials() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().to_owned();
        fs::write(path.join(CLI_UNIFIED_TOKEN_FILE), b"fixture").unwrap();
        let cleanup = IsolatedHomeCleanup(Some(home));
        let task = tokio::spawn(async move {
            let _cleanup = cleanup;
            std::future::pending::<()>().await;
        });
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        tokio::time::timeout(Duration::from_secs(3), async {
            while tokio::fs::try_exists(&path).await.unwrap() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn renewal_requires_writeback_but_does_not_wait_for_quota() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CLI_UNIFIED_TOKEN_FILE);
        let seed = br#"{"token":{"refresh_token":"r"}}"#;
        fs::write(&path, seed).unwrap();
        let fixture = |script: &str| {
            let mut command = antigravity_background::command(Path::new("/bin/sh")).unwrap();
            command
                .arg("-c")
                .arg(script)
                .arg("fixture")
                .env("OUT", &path);
            command
        };
        assert!(renew_with_cli(fixture("exit 0"), &path, seed)
            .await
            .is_err());
        let command = fixture(
            r#"
            test "$1 $2" = "usage --json" || exit 1
            test "$AGY_CLI_NONINTERACTIVE_HEADLESS" = 1 || exit 1
            printf '%s' '{"token":{"access_token":"new","refresh_token":"r","expires_in":3600},"unified":true}' > "$OUT"
            exec sleep 10
        "#,
        );
        let renewed =
            tokio::time::timeout(Duration::from_secs(3), renew_with_cli(command, &path, seed))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(renewed.access_token, "new");
        assert!(renewed.id_token.is_none());
    }

    #[test]
    fn extracts_auth_url_from_agy_no_browser_output() {
        let sample = "Open this URL in a browser to sign in with Google:\n\n  https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=fixture-client&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fflexible-api&state=abc123\n\nPaste the authorization code:";
        let url = extract_auth_url(sample).unwrap();
        assert!(url.starts_with(AUTH_URL_PREFIX));
        assert!(url.contains("state=abc123"));
        assert!(extract_auth_url("no link here").is_none());
    }

    #[test]
    fn waits_for_terminated_auth_url_before_returning() {
        let full = "https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=fixture-client&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fflexible-api&state=abc123";
        let partial = format!("Open URL:\n  {}", &full[..full.len() - 18]);
        assert_eq!(extract_complete_auth_url(&partial, false), None);
        let terminated = format!("Open URL:\n  {full}\n");
        assert_eq!(
            extract_complete_auth_url(&terminated, false).as_deref(),
            Some(full)
        );
        let unterminated = format!("Open URL:\n  {full}");
        assert_eq!(
            extract_complete_auth_url(&unterminated, true).as_deref(),
            Some(full)
        );
    }

    #[test]
    fn parses_unified_token_file_and_prefers_verified_jwt_email() {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let body = URL_SAFE_NO_PAD
            .encode(r#"{"email":"team@example.org","email_verified":true,"aud":"fixture-client"}"#);
        let jwt = format!("{header}.{body}.sig");
        let raw = serde_json::json!({
            "token": {
                "access_token": "ya29.test",
                "refresh_token": "1//refresh",
                "token_type": "Bearer",
                "expiry": "2099-01-02T03:04:05Z"
            },
            "auth_method": "consumer",
            "unified": true,
            "id_token_email": "fallback@example.org",
            "id_token": jwt
        })
        .to_string();
        let (token, email) = parse_cli_token_file(&raw, true).unwrap();
        assert_eq!(email.as_deref(), Some("team@example.org"));
        assert_eq!(
            token.oauth_client_key.as_deref(),
            Some(UNIFIED_OAUTH_CLIENT_KEY)
        );
        assert_eq!(token.granted_scopes.as_deref(), Some(FLEXIBLE_API_SCOPE));
        assert!(token.is_unified_oauth());
        assert!(!token.lacks_aicode_scope());
        assert_eq!(token.refresh_token, "1//refresh");
    }

    #[test]
    fn parses_unified_token_file_without_id_token_using_id_token_email() {
        let raw = serde_json::json!({
            "token": {
                "access_token": "ya29.test",
                "refresh_token": "1//refresh",
                "token_type": "Bearer",
                "expiry": "2099-01-02T03:04:05Z"
            },
            "auth_method": "consumer",
            "unified": true,
            "id_token_email": "fallback@example.org"
        })
        .to_string();
        let (token, email) = parse_cli_token_file(&raw, true).unwrap();
        assert_eq!(email.as_deref(), Some("fallback@example.org"));
        assert_eq!(
            token.oauth_client_key.as_deref(),
            Some(UNIFIED_OAUTH_CLIENT_KEY)
        );
        assert_eq!(token.granted_scopes.as_deref(), Some(FLEXIBLE_API_SCOPE));
    }

    #[test]
    fn agy_proxy_eof_does_not_revoke_the_grant() {
        let diagnostic = "token exchange failed due to a network error (check firewall/proxy settings): Post https://example.invalid: EOF";
        assert_eq!(login_failure(diagnostic), "ANTIGRAVITY_OAUTH_NETWORK");
        assert!(renewal_reason(b"", diagnostic.as_bytes()).contains("[transient_transport]"));
        assert_eq!(login_failure("unrelated EOF"), "ANTIGRAVITY_OAUTH_FAILED");
    }

    #[test]
    fn exchange_failures_expose_only_the_reason_not_the_cli_output() {
        let output = r#"E1220 unified_oauth.go:278 token exchange failed: oauth2: "invalid_grant" "Bad Request" 4/private"#;
        assert_eq!(login_failure(output), "ANTIGRAVITY_OAUTH_CODE_REJECTED");
        assert_eq!(
            login_failure("dial tcp: connection refused"),
            "ANTIGRAVITY_OAUTH_NETWORK"
        );
        assert_eq!(
            login_failure("oauth2: access_denied"),
            "ANTIGRAVITY_OAUTH_DENIED"
        );
        assert_eq!(
            login_failure("unexpected: 4/private"),
            "ANTIGRAVITY_OAUTH_FAILED"
        );
    }

    #[test]
    fn sanitizes_manual_login_input() {
        assert!(sanitize_login_input("   ").is_err());
        assert!(sanitize_login_input("code\nrm -rf").is_err());
        assert_eq!(
            sanitize_login_input(
                "  https://antigravity.google/oauth-callback?code=abc&state=xyz  "
            )
            .unwrap(),
            "https://antigravity.google/oauth-callback?code=abc&state=xyz"
        );
    }
}
