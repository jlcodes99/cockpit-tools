use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::DateTime;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStderr, ChildStdout, Command};

use crate::commands::account::cli_launch::{antigravity_cli_proxy_pairs, find_cli};
use crate::models::TokenData;

use super::antigravity_background::{self, Child, Input};
use super::antigravity_cli_quota::parse_cli_version;
use super::antigravity_credential::{CLI_TOKEN_FILE, CLI_UNIFIED_SESSION_FILE, CLI_UNIFIED_TOKEN_FILE};
use super::antigravity_proxy::LaunchProxy;
use super::oauth::{FLEXIBLE_API_SCOPE, UNIFIED_OAUTH_CLIENT_KEY};
use super::t3code_provider_bindings::antigravity_identity::{parse_identity, FORCE_PROFILE_TOKEN};

pub(crate) const UNIFIED_LOGIN_MIN_VERSION: (u32, u32, u32) = (1, 5, 28);
const OUTPUT_LIMIT: u64 = 256 * 1024;
const AUTH_URL_PREFIX: &str = "https://accounts.google.com/o/oauth2/auth";

static SECRET_PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"ya29\.[A-Za-z0-9._-]+|1//[A-Za-z0-9._/-]+|eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
    )
    .expect("valid OAuth redaction pattern")
});

pub(crate) struct UnifiedOAuthResult {
    pub(crate) token: TokenData,
    pub(crate) email: String,
    pub(crate) display_name: Option<String>,
}

pub(crate) struct UnifiedOAuthSession {
    pub(crate) auth_url: String,
    temp_dir: tempfile::TempDir,
    child: Child,
    stdin: Option<tokio::process::ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
}

impl UnifiedOAuthSession {
    pub(crate) fn abort(mut self) {
        let _ = self.stdin.take();
        let _ = self.child.start_kill();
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
    let mut command =
        antigravity_background::command(binary).map_err(|error| format!("启动 agy 失败: {error}"))?;
    command
        .current_dir(home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("TMPDIR", home)
        .env("TMP", home)
        .env("TEMP", home)
        .env("GEMINI_HOME", home.join(".gemini"))
        .env(FORCE_PROFILE_TOKEN, "1")
        .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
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
    let home = create_isolated_home("cockpit-agy-ver-")
        .map_err(|error| format!("创建 agy 临时目录失败: {error}"))?;
    let mut probe = build_isolated_agy_command(&binary, home.path(), None)?;
    probe.arg("--version");
    let output = tokio::time::timeout(Duration::from_secs(4), async {
        let mut child = antigravity_background::spawn(probe, Input::Null)
            .await
            .map_err(|error| format!("执行 agy --version 失败: {error}"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法读取 agy 版本输出".to_string())?;
        let (status, bytes) = tokio::try_join!(
            async { child.wait().await.map_err(|error| error.to_string()) },
            async { read_bounded(stdout).await.map_err(|error| error.to_string()) }
        )?;
        if !status.success() {
            return Err("ANTIGRAVITY_UNIFIED_CLI_OUTDATED".to_string());
        }
        Ok::<_, String>(bytes)
    })
    .await
    .map_err(|_| "ANTIGRAVITY_UNIFIED_CLI_OUTDATED".to_string())??;

    let Some((_, version)) = parse_cli_version(&output) else {
        return Err("ANTIGRAVITY_UNIFIED_CLI_OUTDATED".to_string());
    };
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
        return Err("授权码或回调链接不能为空".to_string());
    }
    if trimmed.chars().any(|ch| ch == '\r' || ch == '\n' || ch.is_control()) {
        return Err("授权码或回调链接格式无效".to_string());
    }
    Ok(trimmed.to_string())
}

fn redact_error(raw: &str, secret_inputs: &[&str]) -> String {
    let mut safe = raw.trim().to_string();
    for secret in secret_inputs {
        if !secret.is_empty() {
            safe = safe.replace(secret, "[REDACTED]");
        }
    }
    SECRET_PATTERN
        .replace_all(&safe, "[REDACTED]")
        .chars()
        .take(400)
        .collect()
}

pub(crate) async fn start_session() -> Result<UnifiedOAuthSession, String> {
    let binary = resolve_unified_cli().await?;
    let temp_dir = create_isolated_home("cockpit-agy-login-")
        .map_err(|error| format!("创建 agy 登录临时目录失败: {error}"))?;
    let proxy_pairs = antigravity_cli_proxy_pairs(&LaunchProxy::Follow);
    let mut command =
        build_isolated_agy_command(&binary, temp_dir.path(), proxy_pairs.as_deref())?;
    command.args(["login", "--no-browser"]);

    let mut child = antigravity_background::spawn(command, Input::Piped)
        .await
        .map_err(|error| format!("启动 agy 登录流程失败: {error}"))?;
    let stdin = child.stdin.take();
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 agy 登录输出".to_string())?;
    let stderr = child.stderr.take();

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
        Err("未能从 agy login 获取授权链接".to_string())
    })
    .await
    .map_err(|_| "获取 agy 登录链接超时".to_string());

    match auth_url.and_then(|inner| inner) {
        Ok(auth_url) => Ok(UnifiedOAuthSession {
            auth_url,
            temp_dir,
            child,
            stdin,
            stdout: Some(stdout),
            stderr,
        }),
        Err(error) => {
            let _ = child.start_kill();
            Err(error)
        }
    }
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

pub(crate) fn parse_unified_token_file(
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
                .unwrap_or(3600);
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

fn read_email_from_cli_log(profile_dir: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let mut file = fs::File::open(profile_dir.join("cli.log")).ok()?;
    io::Read::read_to_end(&mut io::Read::take(&mut file, OUTPUT_LIMIT), &mut bytes).ok()?;
    parse_identity(&String::from_utf8_lossy(&bytes)).map(|identity| identity.email)
}

pub(crate) async fn submit_and_finish(
    mut session: UnifiedOAuthSession,
    raw_input: &str,
) -> Result<UnifiedOAuthResult, String> {
    let input = sanitize_login_input(raw_input)?;
    let mut stdin = session
        .stdin
        .take()
        .ok_or_else(|| "agy 登录会话输入已关闭".to_string())?;
    stdin
        .write_all(format!("{input}\n").as_bytes())
        .await
        .map_err(|error| format!("向 agy 提交授权码失败: {error}"))?;
    stdin
        .flush()
        .await
        .map_err(|error| format!("向 agy 提交授权码失败: {error}"))?;
    drop(stdin);

    let stdout = session.stdout.take();
    let stderr = session.stderr.take();
    let (status, stdout_bytes, stderr_bytes) = tokio::time::timeout(Duration::from_secs(45), async {
        let wait = async {
            session
                .child
                .wait()
                .await
                .map_err(|error| format!("等待 agy 登录结束失败: {error}"))
        };
        let out = async {
            match stdout {
                Some(pipe) => read_bounded(pipe).await.unwrap_or_default(),
                None => Vec::new(),
            }
        };
        let err = async {
            match stderr {
                Some(pipe) => read_bounded(pipe).await.unwrap_or_default(),
                None => Vec::new(),
            }
        };
        let (status, out, err) = tokio::join!(wait, out, err);
        Ok::<_, String>((status?, out, err))
    })
    .await
    .map_err(|_| {
        let _ = session.child.start_kill();
        "等待 agy 完成授权超时，请检查网络或代理后重试".to_string()
    })??;

    if !status.success() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&stderr_bytes),
            String::from_utf8_lossy(&stdout_bytes)
        );
        let detail = redact_error(&combined, &[&input]);
        return Err(if detail.is_empty() {
            format!("agy 授权失败 (exit={:?})", status.code())
        } else {
            format!("agy 授权失败: {detail}")
        });
    }

    let profile_dir = session.temp_dir.path().join(".gemini").join("antigravity-cli");
    let unified_path = profile_dir.join(CLI_UNIFIED_TOKEN_FILE);
    let legacy_path = profile_dir.join(CLI_TOKEN_FILE);
    let (token_path, is_unified_file) = if unified_path.is_file() {
        (unified_path, true)
    } else if legacy_path.is_file() {
        (legacy_path, false)
    } else {
        return Err("agy 登录完成但未生成凭据文件".to_string());
    };
    let raw = fs::read_to_string(&token_path)
        .map_err(|error| format!("读取 agy 凭据文件失败: {error}"))?;
    let (mut token, mut email) = parse_unified_token_file(&raw, is_unified_file)?;
    if email.is_none() {
        email = read_email_from_cli_log(&profile_dir);
    }
    let mut display_name = None;
    if !token.access_token.is_empty() {
        if let Ok(info) = super::oauth::get_user_info(&token.access_token).await {
            if email.is_none() && !info.email.trim().is_empty() {
                email = Some(info.email.trim().to_string());
            }
            display_name = info.get_display_name();
        }
    }
    let email = email.ok_or_else(|| "未能从 agy 授权结果解析账号邮箱".to_string())?;
    token.email = Some(email.clone());
    if token.oauth_client_key.is_none() && is_unified_file {
        token.oauth_client_key = Some(UNIFIED_OAUTH_CLIENT_KEY.to_string());
    }
    Ok(UnifiedOAuthResult {
        token,
        email,
        display_name,
    })
}

pub(crate) async fn refresh_unified_token(
    current_token: &TokenData,
    launch_proxy: &LaunchProxy,
) -> Result<TokenData, String> {
    let binary = resolve_unified_cli().await?;
    let home = create_isolated_home("cockpit-agy-refresh-")
        .map_err(|error| format!("创建 agy 刷新临时目录失败: {error}"))?;
    let profile_dir = home.path().join(".gemini").join("antigravity-cli");
    fs::create_dir_all(&profile_dir)
        .map_err(|error| format!("创建 agy 配置目录失败: {error}"))?;

    let expiry = chrono::DateTime::from_timestamp(current_token.expiry_timestamp, 0)
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
    let mut payload = serde_json::json!({
        "token": {
            "access_token": current_token.access_token,
            "token_type": "Bearer",
            "refresh_token": current_token.refresh_token,
            "expiry": expiry,
        },
        "auth_method": "consumer",
        "unified": true,
        "id_token_email": current_token.email.as_deref().unwrap_or("").trim(),
    });
    if let Some(id_token) = current_token.id_token.as_deref().filter(|v| !v.is_empty()) {
        payload["id_token"] = serde_json::json!(id_token);
    }
    let unified_path = profile_dir.join(CLI_UNIFIED_TOKEN_FILE);
    let session_path = profile_dir.join(CLI_UNIFIED_SESSION_FILE);
    super::atomic_write::write_string_atomic(&unified_path, &payload.to_string())?;
    super::atomic_write::write_bytes_atomic(&session_path, &[])?;

    let proxy_pairs = antigravity_cli_proxy_pairs(launch_proxy);
    let mut command = build_isolated_agy_command(&binary, home.path(), proxy_pairs.as_deref())?;
    command.args(["login", "--status"]);
    let (status, stdout_bytes, stderr_bytes) = tokio::time::timeout(Duration::from_secs(20), async {
        let mut child = antigravity_background::spawn(command, Input::Null)
            .await
            .map_err(|error| format!("刷新请求失败: [transient_transport] {error}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let wait = child.wait();
        let out = async {
            match stdout {
                Some(pipe) => read_bounded(pipe).await.unwrap_or_default(),
                None => Vec::new(),
            }
        };
        let err = async {
            match stderr {
                Some(pipe) => read_bounded(pipe).await.unwrap_or_default(),
                None => Vec::new(),
            }
        };
        let (status, out, err) = tokio::join!(wait, out, err);
        Ok::<_, String>((
            status.map_err(|error| format!("刷新请求失败: [transient_transport] {error}"))?,
            out,
            err,
        ))
    })
    .await
    .map_err(|_| "刷新请求失败: [transient_transport] agy login --status timeout".to_string())??;

    if !status.success() {
        let stderr_text = String::from_utf8_lossy(&stderr_bytes);
        let stdout_text = String::from_utf8_lossy(&stdout_bytes);
        let lower = format!("{stderr_text}\n{stdout_text}").to_ascii_lowercase();
        if lower.contains("expired or revoked")
            || lower.contains("invalid_grant")
            || lower.contains("not signed in")
        {
            return Err("刷新失败: error_code=invalid_grant, unified token expired or revoked".to_string());
        }
        let detail = redact_error(&format!("{stderr_text}\n{stdout_text}"), &[]);
        return Err(format!("刷新失败: [transient_transport] {detail}"));
    }

    let raw = fs::read_to_string(&unified_path)
        .map_err(|error| format!("读取刷新后的 agy 凭据失败: {error}"))?;
    let (mut refreshed, _) = parse_unified_token_file(&raw, true)?;
    refreshed.email = current_token.email.clone().or(refreshed.email);
    refreshed.project_id = current_token.project_id.clone();
    refreshed.session_id = current_token.session_id.clone();
    refreshed.is_gcp_tos = current_token.is_gcp_tos;
    refreshed.oauth_client_key = Some(UNIFIED_OAUTH_CLIENT_KEY.to_string());
    if refreshed.granted_scopes.is_none() {
        refreshed.granted_scopes = current_token
            .granted_scopes
            .clone()
            .or_else(|| Some(FLEXIBLE_API_SCOPE.to_string()));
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
        let body = URL_SAFE_NO_PAD.encode(
            r#"{"email":"team@example.org","email_verified":true,"aud":"fixture-client"}"#,
        );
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
        let (token, email) = parse_unified_token_file(&raw, true).unwrap();
        assert_eq!(email.as_deref(), Some("team@example.org"));
        assert_eq!(token.oauth_client_key.as_deref(), Some(UNIFIED_OAUTH_CLIENT_KEY));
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
        let (token, email) = parse_unified_token_file(&raw, true).unwrap();
        assert_eq!(email.as_deref(), Some("fallback@example.org"));
        assert_eq!(token.oauth_client_key.as_deref(), Some(UNIFIED_OAUTH_CLIENT_KEY));
        assert_eq!(token.granted_scopes.as_deref(), Some(FLEXIBLE_API_SCOPE));
    }

    #[test]
    fn sanitizes_manual_login_input() {
        assert!(sanitize_login_input("   ").is_err());
        assert!(sanitize_login_input("code\nrm -rf").is_err());
        assert_eq!(
            sanitize_login_input("  https://antigravity.google/oauth-callback?code=abc&state=xyz  ").unwrap(),
            "https://antigravity.google/oauth-callback?code=abc&state=xyz"
        );
    }
}
