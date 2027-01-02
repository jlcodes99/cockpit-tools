use crate::models::codex::CodexTokens;
use crate::modules::logger;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;
use uuid::Uuid;

const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const AUTH_ENDPOINT: &str = "https://auth.openai.com/oauth/authorize";
const TOKEN_ENDPOINT: &str = "https://auth.openai.com/oauth/token";
const SCOPES: &str =
    "openid profile email offline_access api.connectors.read api.connectors.invoke";
const ORIGINATOR: &str = "Codex Desktop";
const OAUTH_CALLBACK_PORT: u16 = 1455;
/// 官方 Codex 登录服务在 1455 被占用时会回退到 1457，这里保持一致。
const OAUTH_FALLBACK_CALLBACK_PORT: u16 = 1457;
const OAUTH_PORT_IN_USE_CODE: &str = "CODEX_OAUTH_PORT_IN_USE";
const OAUTH_STATE_FILE: &str = "codex_oauth_pending.json";
const OAUTH_WINDOW_LABEL: &str = "codex-oauth-incognito";
const OAUTH_TIMEOUT_SECONDS: i64 = 10 * 60;
const OFFICIAL_HOSTED_AUTH_ENDPOINT: &str = "https://chatgpt.com/codex/desktop-auth";
const OFFICIAL_CLIENT_IDENTITY_FILE: &str = "codex-official-client-identity.txt";
const TOKEN_REFRESH_SKEW_SECONDS: i64 = 300;
pub const ID_TOKEN_REFRESH_LEAD_SECONDS: i64 = 10 * 60;
const TOKEN_REFRESH_TIMEOUT: Duration = Duration::from_secs(25);
const DEVICE_USER_CODE_ENDPOINT: &str = "https://auth.openai.com/api/accounts/deviceauth/usercode";
const DEVICE_TOKEN_ENDPOINT: &str = "https://auth.openai.com/api/accounts/deviceauth/token";
const DEVICE_VERIFICATION_URL: &str = "https://auth.openai.com/codex/device";
const DEVICE_EXCHANGE_REDIRECT_URI: &str = "https://auth.openai.com/deviceauth/callback";
const DEVICE_TIMEOUT_SECONDS: u64 = 15 * 60;
const DEVICE_DEFAULT_POLL_SECONDS: u64 = 5;

pub fn get_callback_port() -> u16 {
    OAUTH_CALLBACK_PORT
}

fn apply_codex_auth_identity_headers(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request
        .header(
            "User-Agent",
            format!(
                "{}/{} ({}; {})",
                ORIGINATOR,
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )
        .header("originator", ORIGINATOR)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexOAuthLoginStartResponse {
    pub login_id: String,
    pub auth_url: String,
    /// 本次登录实际使用的出口；None 表示走原有默认授权出口。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<CodexOAuthLoginProxyUse>,
}

/// 本次登录使用的出口描述：只含展示摘要与可编辑地址，绝不含凭据。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexOAuthLoginProxyUse {
    /// `account`：按重新授权账号的生效出口解析；`explicit`：沿用用户填写的地址。
    pub source: String,
    /// 出口外观（协议 / 服务器 / 端口，或资源名称），与账号响应使用同一套脱敏规则。
    pub summary: serde_json::Value,
    /// 可回填输入框的地址；资源绑定快照不回填，由后端按登录会话直接使用。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexDeviceAuthStartResponse {
    pub login_id: String,
    pub user_code: String,
    pub verification_url: String,
    pub poll_interval_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<CodexOAuthLoginProxyUse>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CodexDeviceAuthErrorEvent {
    login_id: String,
    error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CodexOAuthLoginCallbackEvent {
    login_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CodexOAuthLoginTimeoutEvent {
    login_id: String,
    callback_url: String,
    timeout_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OAuthState {
    login_id: String,
    auth_url: String,
    redirect_uri: String,
    code_verifier: String,
    state: String,
    port: u16,
    expires_at: i64,
    code: Option<String>,
    #[serde(default)]
    device_auth_id: Option<String>,
    #[serde(default)]
    device_user_code: Option<String>,
    #[serde(default)]
    device_poll_interval_seconds: Option<u64>,
    #[serde(default)]
    exchange_redirect_uri: Option<String>,
    #[serde(default)]
    proxy_required: bool,
    #[serde(skip)]
    queue_target: Option<String>,
}

struct PendingOAuthProxy {
    login_id: String,
    raw_url: String,
    browser_url: String,
    request_url: String,
    tunnel: Option<crate::modules::codex_proxy_engine::NodeTunnel>,
}

pub struct CodexOAuthCompletion {
    pub tokens: CodexTokens,
    pub proxy_url: Option<String>,
}

lazy_static::lazy_static! {
    static ref OAUTH_STATE: Arc<Mutex<Option<OAuthState>>> = Arc::new(Mutex::new(None));
    static ref OAUTH_PROXY: Mutex<Option<PendingOAuthProxy>> = Mutex::new(None);
    static ref COMPLETE_ATTEMPT_SEQ: AtomicU64 = AtomicU64::new(0);
    static ref OFFICIAL_CLIENT_STABLE_ID: Mutex<Option<String>> = Mutex::new(None);
}
static OAUTH_START_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn generate_base64url_token() -> String {
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..32).map(|_| rng.gen::<u8>()).collect();
    URL_SAFE_NO_PAD.encode(bytes)
}

fn generate_code_challenge(code_verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let result = hasher.finalize();
    URL_SAFE_NO_PAD.encode(result)
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn extract_token_error_code(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value
        .get("error")
        .and_then(|item| item.as_str())
        .or_else(|| {
            value
                .get("error")
                .and_then(|item| item.get("code"))
                .and_then(|item| item.as_str())
        })
        .or_else(|| value.get("code").and_then(|item| item.as_str()))
        .filter(|code| {
            !code.is_empty()
                && code
                    .bytes()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'_')
        })
        .map(str::to_owned)
}

pub(crate) fn format_token_refresh_http_error(status: reqwest::StatusCode, body: &str) -> String {
    let mut message = format!("Token 刷新失败: status={}", status);
    if let Some(code) = extract_token_error_code(body) {
        message.push_str(&format!(", error_code={}", code));
    }
    message.push_str(&format!(", body_len={}", body.len()));
    message
}

fn load_pending_state_from_disk() -> Option<OAuthState> {
    match crate::modules::oauth_pending_state::load::<OAuthState>(OAUTH_STATE_FILE) {
        Ok(Some(state)) => {
            if state.expires_at <= now_timestamp() {
                let _ = crate::modules::oauth_pending_state::clear(OAUTH_STATE_FILE);
                None
            } else {
                Some(state)
            }
        }
        Ok(None) => None,
        Err(err) => {
            logger::log_warn(&format!(
                "Codex OAuth 读取持久化 pending 状态失败，已忽略: {}",
                err
            ));
            let _ = crate::modules::oauth_pending_state::clear(OAUTH_STATE_FILE);
            None
        }
    }
}

fn persist_state_to_disk(state: Option<&OAuthState>) {
    let result = match state {
        // Device auth is tied to an in-process poller. Do not restore a stale
        // device code after restart as if it were a local callback flow.
        Some(value) if value.device_auth_id.is_some() || value.queue_target.is_some() => {
            crate::modules::oauth_pending_state::clear(OAUTH_STATE_FILE)
        }
        Some(value) => crate::modules::oauth_pending_state::save(OAUTH_STATE_FILE, value),
        None => crate::modules::oauth_pending_state::clear(OAUTH_STATE_FILE),
    };
    if let Err(err) = result {
        logger::log_warn(&format!("Codex OAuth 写入持久化 pending 状态失败: {}", err));
    }
}

fn hydrate_oauth_state_if_missing() {
    let mut guard = OAUTH_STATE.lock().unwrap();
    if guard.is_none() {
        *guard = load_pending_state_from_disk();
    }
}

fn install_oauth_state(state: OAuthState, proxy: Option<PendingOAuthProxy>) -> Result<(), String> {
    let mut guard = OAUTH_STATE.lock().unwrap();
    if guard.is_some() {
        return Err("PROXY_OAUTH_SESSION_ACTIVE".into());
    }
    *OAUTH_PROXY.lock().map_err(|_| "PROXY_OAUTH_UNAVAILABLE")? = proxy;
    *guard = Some(state);
    persist_state_to_disk(guard.as_ref());
    Ok(())
}

fn active_proxy(login_id: &str) -> Result<(String, String, String), String> {
    let guard = OAUTH_PROXY.lock().map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?;
    let proxy = guard
        .as_ref()
        .filter(|proxy| {
            proxy.login_id == login_id
                && proxy
                    .tunnel
                    .as_ref()
                    .is_none_or(|tunnel| tunnel.is_running())
        })
        .ok_or("PROXY_OAUTH_UNAVAILABLE")?;
    Ok((
        proxy.raw_url.clone(),
        proxy.browser_url.clone(),
        proxy.request_url.clone(),
    ))
}

/// 只读解析：重新授权账号当前的生效出口（账号独立绑定 > 统一代理 > 默认出口）。
///
/// 直接调用 `codex_account_proxy::configured_url`，不复制也不修改优先级实现；
/// 账号不在本地时不借用其他账号的代理，读取失败交由调用方在授权弹框内提示。
async fn resolve_reauth_egress_proxy(account_id: &str) -> Result<Option<String>, String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Ok(None);
    }
    let account = crate::modules::codex_proxy_runtime::load(account_id).await?;
    Ok(crate::modules::codex_account_proxy::configured_url(&account)?
        .map(|value| value.into_owned()))
}

/// 出口外观复用账号响应的脱敏摘要；资源绑定快照含凭据且可能很大，绝不回传前端。
fn oauth_proxy_use(source: &str, value: &str) -> CodexOAuthLoginProxyUse {
    struct Redacted<'a>(&'a str);
    impl Serialize for Redacted<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            crate::modules::codex_account_proxy::serialize_summary(
                &Some(self.0.to_string()),
                serializer,
            )
        }
    }
    let summary = serde_json::to_value(Redacted(value))
        .unwrap_or_else(|_| serde_json::json!({ "protocol": "UNKNOWN" }));
    // Never send a saved account's credentials or a node link back to the webview.
    let input = Url::parse(value).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
            && url.username().is_empty() && url.password().is_none()
            && url.query().is_none() && url.fragment().is_none() && matches!(url.path(), "" | "/")
    }).map(|_| value.to_owned());
    CodexOAuthLoginProxyUse {
        source: source.to_string(),
        summary,
        input,
    }
}

fn oauth_proxy_matches_request(requested: Option<&str>, normalized: &str) -> bool {
    requested.is_some_and(|value| {
        crate::modules::codex_proxy_runtime::normalize_binding(value)
            .is_ok_and(|value| value == normalized)
    })
}

async fn prepare_proxy(login_id: String, input: String) -> Result<PendingOAuthProxy, String> {
    let raw_url = crate::modules::codex_proxy_runtime::normalize_binding(&input)?;
    let parsed = Url::parse(&raw_url).map_err(|_| "PROXY_INVALID_URL")?;
    if matches!(parsed.scheme(), "http" | "socks5")
        && parsed.username().is_empty()
        && parsed.password().is_none()
    {
        return Ok(PendingOAuthProxy {
            login_id,
            raw_url: raw_url.clone(),
            browser_url: raw_url.clone(),
            request_url: raw_url,
            tunnel: None,
        });
    }
    let tunnel = crate::modules::codex_proxy_engine::start_desktop(&raw_url).await?;
    let loopback = tunnel.proxy_url().to_string();
    Ok(PendingOAuthProxy {
        login_id,
        raw_url,
        browser_url: loopback.clone(),
        request_url: loopback,
        tunnel: Some(tunnel),
    })
}

fn ensure_callback_listener_for_state(app_handle: &AppHandle, state: &OAuthState) {
    if state.device_auth_id.is_some() {
        return;
    }
    if state.expires_at <= now_timestamp() {
        clear_oauth_state_if_matches(&state.state, &state.login_id);
        return;
    }

    match TcpListener::bind(("127.0.0.1", state.port)) {
        Ok(listener) => {
            let server = match tiny_http::Server::from_listener(listener, None) {
                Ok(server) => server,
                Err(error) => {
                    logger::log_warn(&format!(
                        "Codex OAuth 回调监听恢复失败: login_id={}, port={}, error={}",
                        state.login_id, state.port, error
                    ));
                    return;
                }
            };
            let expected_state = state.state.clone();
            let expected_login_id = state.login_id.clone();
            let callback_url = state.redirect_uri.clone();
            let app_handle_clone = app_handle.clone();
            let port = state.port;
            tokio::spawn(start_callback_server(
                server,
                port,
                expected_state,
                expected_login_id,
                callback_url,
                app_handle_clone,
            ));
            logger::log_info(&format!(
                "Codex OAuth 已恢复回调监听: login_id={}, port={}",
                state.login_id, state.port
            ));
        }
        Err(err) if err.kind() == ErrorKind::AddrInUse => {
            logger::log_info(&format!(
                "Codex OAuth 回调端口已占用，视为监听中: login_id={}, port={}",
                state.login_id, state.port
            ));
        }
        Err(err) => {
            logger::log_warn(&format!(
                "Codex OAuth 回调监听恢复失败: login_id={}, port={}, error={}",
                state.login_id, state.port, err
            ));
        }
    }
}

fn bind_callback_listener() -> Result<(u16, TcpListener), String> {
    let mut last_error: Option<String> = None;

    for port in [OAUTH_CALLBACK_PORT, OAUTH_FALLBACK_CALLBACK_PORT] {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => return Ok((port, listener)),
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                logger::log_warn(&format!(
                    "Codex OAuth 回调端口被占用，尝试下一个端口: port={}",
                    port
                ));
            }
            Err(error) => {
                last_error = Some(format!("无法绑定端口 {}: {}", port, error));
            }
        }
    }

    match last_error {
        Some(error) => Err(error),
        None => Err(format!(
            "{}:{}",
            OAUTH_PORT_IN_USE_CODE, OAUTH_CALLBACK_PORT
        )),
    }
}

fn parse_device_poll_interval(value: Option<&serde_json::Value>) -> u64 {
    value
        .and_then(|item| item.as_u64().or_else(|| item.as_str()?.parse().ok()))
        .filter(|seconds| *seconds > 0)
        .unwrap_or(DEVICE_DEFAULT_POLL_SECONDS)
}

async fn resolve_login_proxy(
    proxy_url: Option<String>,
    reauth_account_id: Option<String>,
) -> Result<(Option<String>, Option<CodexOAuthLoginProxyUse>), String> {
    // 已有账号重新授权且未显式填写地址时，默认沿用该账号当前生效出口；
    // 首次添加没有账号 ID，因此不会带入任何账号代理。解析失败按错误返回，不静默改走直连。
    let (requested_proxy, proxy_source) = match proxy_url.filter(|value| !value.trim().is_empty()) {
        Some(value) => (Some(value), Some("explicit")),
        None => {
            let account_id = reauth_account_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            match account_id {
                Some(account_id) => match resolve_reauth_egress_proxy(account_id).await? {
                    Some(value) => (Some(value), Some("account")),
                    None => (None, None),
                },
                None => (None, None),
            }
        }
    };
    let proxy_use = requested_proxy
        .as_deref()
        .map(|value| oauth_proxy_use(proxy_source.unwrap_or("explicit"), value));
    Ok((requested_proxy, proxy_use))
}

fn login_http_client(proxy_url: Option<&str>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(TOKEN_REFRESH_TIMEOUT)
        .timeout(TOKEN_REFRESH_TIMEOUT);
    if let Some(proxy_url) = proxy_url {
        let proxy = reqwest::Proxy::all(proxy_url).map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?;
        builder = builder.no_proxy().proxy(proxy);
    } else {
        builder = crate::utils::http::apply_platform_proxy(builder, "codex")?;
    }
    builder.build().map_err(|_| "PROXY_OAUTH_UNAVAILABLE".into())
}

async fn request_device_user_code(client: &reqwest::Client) -> Result<(String, String, u64), String> {
    let response = client
        .post(DEVICE_USER_CODE_ENDPOINT)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "client_id": CLIENT_ID }))
        .send()
        .await
        .map_err(|error| format!("请求 Codex 设备授权码失败: {}", error))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("读取 Codex 设备授权响应失败: {}", error))?;
    if !status.is_success() {
        return Err(format!("Codex 设备授权码请求失败: status={}", status));
    }
    let value: serde_json::Value = serde_json::from_str(&body)
        .map_err(|error| format!("解析 Codex 设备授权响应失败: {}", error))?;
    let device_auth_id = value
        .get("device_auth_id")
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let user_code = value
        .get("user_code")
        .or_else(|| value.get("usercode"))
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if device_auth_id.is_empty() || user_code.is_empty() {
        return Err("Codex 设备授权响应缺少 device_auth_id 或 user_code".to_string());
    }
    Ok((
        device_auth_id,
        user_code,
        parse_device_poll_interval(value.get("interval")),
    ))
}

async fn poll_device_token(
    client: reqwest::Client,
    login_id: String,
    device_auth_id: String,
    user_code: String,
    poll_interval_seconds: u64,
    app_handle: AppHandle,
) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(DEVICE_TIMEOUT_SECONDS);
    loop {
        let still_active = OAUTH_STATE.lock().unwrap().as_ref().is_some_and(|state| {
            state.login_id == login_id
                && state.device_auth_id.as_deref() == Some(device_auth_id.as_str())
        });
        if !still_active {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            clear_oauth_state_for_login_id(&login_id);
            let _ = app_handle.emit(
                "codex-oauth-login-timeout",
                CodexOAuthLoginTimeoutEvent {
                    login_id: login_id.clone(),
                    callback_url: DEVICE_VERIFICATION_URL.to_string(),
                    timeout_seconds: DEVICE_TIMEOUT_SECONDS,
                },
            );
            return;
        }
        let response = client
            .post(DEVICE_TOKEN_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(&serde_json::json!({
                "device_auth_id": device_auth_id,
                "user_code": user_code,
            }))
            .send()
            .await;
        match response {
            Ok(response) if response.status().is_success() => {
                let body = match response.text().await {
                    Ok(body) => body,
                    Err(error) => {
                        logger::log_warn(&format!("读取 Codex 设备令牌响应失败: {}", error));
                        continue;
                    }
                };
                let value: serde_json::Value = match serde_json::from_str(&body) {
                    Ok(value) => value,
                    Err(error) => {
                        logger::log_warn(&format!("解析 Codex 设备令牌响应失败: {}", error));
                        continue;
                    }
                };
                let code = value
                    .get("authorization_code")
                    .and_then(|item| item.as_str())
                    .unwrap_or_default()
                    .trim();
                let verifier = value
                    .get("code_verifier")
                    .and_then(|item| item.as_str())
                    .unwrap_or_default()
                    .trim();
                let challenge = value
                    .get("code_challenge")
                    .and_then(|item| item.as_str())
                    .unwrap_or_default()
                    .trim();
                if code.is_empty() || verifier.is_empty() || challenge.is_empty() {
                    emit_device_auth_error(
                        &app_handle,
                        &login_id,
                        "Codex 设备令牌响应缺少 authorization_code/code_verifier/code_challenge"
                            .to_string(),
                    );
                    return;
                }
                let mut guard = OAUTH_STATE.lock().unwrap();
                if let Some(state) = guard.as_mut().filter(|state| {
                    state.login_id == login_id
                        && state.device_auth_id.as_deref() == Some(device_auth_id.as_str())
                }) {
                    state.code = Some(code.to_string());
                    state.code_verifier = verifier.to_string();
                    state.exchange_redirect_uri = Some(DEVICE_EXCHANGE_REDIRECT_URI.to_string());
                    persist_state_to_disk(Some(state));
                    drop(guard);
                    if let Err(error) = close_oauth_window(&app_handle, &login_id) {
                        logger::log_warn(&error);
                    }
                    let _ = app_handle.emit(
                        "codex-oauth-login-completed",
                        CodexOAuthLoginCallbackEvent { login_id },
                    );
                }
                return;
            }
            Ok(response) => {
                let status = response.status();
                let started = crate::modules::codex_device_restrictions::now();
                let body = crate::modules::codex_device_restrictions::bounded_error_body(response).await.unwrap_or_default();
                if crate::modules::codex_device_restrictions::explicit_message(&body) {
                    crate::modules::codex_device_restrictions::observe(format!("login:{login_id}"),
                        crate::modules::codex_device_restrictions::OAUTH, "device_authorization", None, started, true).await;
                    emit_device_auth_error(&app_handle, &login_id, crate::modules::codex_device_restrictions::paused_message());
                    return;
                }
                if status != reqwest::StatusCode::FORBIDDEN && status != reqwest::StatusCode::NOT_FOUND {
                    emit_device_auth_error(&app_handle, &login_id, format!("Codex 设备授权轮询失败: status={}", status));
                    return;
                }
            }
            Err(error) => logger::log_warn(&format!("Codex 设备授权轮询请求失败: {}", error)),
        }
        tokio::time::sleep(Duration::from_secs(poll_interval_seconds.max(1))).await;
    }
}

fn emit_device_auth_error(app_handle: &AppHandle, login_id: &str, error: String) {
    logger::log_warn(&format!(
        "Codex 设备授权失败: login_id={}, error={}",
        login_id, error
    ));
    clear_oauth_state_for_login_id(login_id);
    let _ = app_handle.emit(
        "codex-device-auth-error",
        CodexDeviceAuthErrorEvent {
            login_id: login_id.to_string(),
            error,
        },
    );
}

pub async fn start_device_auth(
    app_handle: AppHandle,
    proxy_url: Option<String>,
    reauth_account_id: Option<String>,
) -> Result<CodexDeviceAuthStartResponse, String> {
    let _start_guard = OAUTH_START_GATE
        .try_lock()
        .map_err(|_| "CODEX_OAUTH_START_BUSY")?;
    hydrate_oauth_state_if_missing();
    if OAUTH_STATE.lock().unwrap().is_some() {
        return Err("Codex OAuth 登录会话已存在，请先取消当前流程".to_string());
    }
    let (requested_proxy, proxy_use) =
        resolve_login_proxy(proxy_url, reauth_account_id).await?;
    let login_id = generate_base64url_token();
    let route = match requested_proxy {
        Some(input) => Some(prepare_proxy(login_id.clone(), input).await?),
        None => None,
    };
    // Acquire the route before even asking for a code. Reuse this exact HTTP client for polling.
    let client = login_http_client(route.as_ref().map(|r| r.request_url.as_str()))?;
    let (device_auth_id, user_code, poll_interval_seconds) = request_device_user_code(&client).await?;
    let state = OAuthState {
        login_id: login_id.clone(),
        auth_url: DEVICE_VERIFICATION_URL.to_string(),
        redirect_uri: DEVICE_EXCHANGE_REDIRECT_URI.to_string(),
        code_verifier: String::new(),
        state: generate_base64url_token(),
        port: 0,
        expires_at: now_timestamp() + DEVICE_TIMEOUT_SECONDS as i64,
        code: None,
        device_auth_id: Some(device_auth_id.clone()),
        device_user_code: Some(user_code.clone()),
        device_poll_interval_seconds: Some(poll_interval_seconds),
        exchange_redirect_uri: Some(DEVICE_EXCHANGE_REDIRECT_URI.to_string()),
        proxy_required: route.is_some(),
        queue_target: None,
    };
    install_oauth_state(state, route)?;
    tokio::spawn(poll_device_token(
        client,
        login_id.clone(),
        device_auth_id,
        user_code.clone(),
        poll_interval_seconds,
        app_handle,
    ));
    Ok(CodexDeviceAuthStartResponse {
        login_id,
        user_code,
        verification_url: DEVICE_VERIFICATION_URL.to_string(),
        poll_interval_seconds,
        proxy: proxy_use,
    })
}

fn decode_query_component(value: &str) -> String {
    urlencoding::decode(value)
        .map(|v| v.into_owned())
        .unwrap_or_else(|_| value.to_string())
}

fn parse_query_params(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            let key = parts.next()?.trim();
            if key.is_empty() {
                return None;
            }
            let raw_value = parts.next().unwrap_or("");
            Some((key.to_string(), decode_query_component(raw_value)))
        })
        .collect()
}

fn parse_callback_url(callback_url: &str, port: u16) -> Result<Url, String> {
    let trimmed = callback_url.trim();
    if trimmed.is_empty() {
        return Err("回调链接不能为空".to_string());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Url::parse(trimmed).map_err(|e| format!("回调链接格式无效: {}", e));
    }

    if trimmed.starts_with('/') {
        return Url::parse(format!("http://localhost:{}{}", port, trimmed).as_str())
            .map_err(|e| format!("回调链接格式无效: {}", e));
    }

    Url::parse(
        format!(
            "http://localhost:{}/auth/callback?{}",
            port,
            trimmed.trim_start_matches('?')
        )
        .as_str(),
    )
    .map_err(|e| format!("回调链接格式无效: {}", e))
}

fn build_auth_url(redirect_uri: &str, code_challenge: &str, state: &str) -> String {
    let mut url = Url::parse(AUTH_ENDPOINT).expect("valid Codex OAuth authorize endpoint");
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", CLIENT_ID);
        query.append_pair("redirect_uri", redirect_uri);
        query.append_pair("scope", SCOPES);
        query.append_pair("code_challenge", code_challenge);
        query.append_pair("code_challenge_method", "S256");
        query.append_pair("id_token_add_organizations", "true");
        query.append_pair("codex_cli_simplified_flow", "true");
        query.append_pair("codex_streamlined_login", "true");
        query.append_pair("state", state);
        query.append_pair("originator", ORIGINATOR);
        query.append_pair("codex_app_version", &official_client_version());
        let stable_id = official_client_stable_id();
        query.append_pair("source_surface_stable_id", &stable_id);
        query.append_pair("codex_origin_stable_id", &stable_id);
    }
    hosted_auth_url(&url.to_string())
}

/// 用户设置优先；留空时使用远端配置缓存，并在无缓存时回退内置默认值。
pub(crate) fn official_client_version() -> String {
    let configured = crate::modules::config::get_user_config().codex_oauth_app_version;
    if let Some(version) =
        crate::modules::remote_config::normalize_codex_oauth_app_version(&configured)
    {
        return version;
    }
    crate::modules::remote_config::cached_codex_oauth_app_version()
}

/// 为两个 stable ID 提供同一个持久化值；它们用于官方登录包装的客户端关联标识。
fn official_client_stable_id() -> String {
    if let Ok(mut cached) = OFFICIAL_CLIENT_STABLE_ID.lock() {
        if let Some(value) = cached.as_ref() {
            return value.clone();
        }

        let path = crate::modules::account::get_data_dir()
            .ok()
            .map(|dir| dir.join(OFFICIAL_CLIENT_IDENTITY_FILE));
        if let Some(path) = path.as_ref() {
            if let Ok(value) = fs::read_to_string(path) {
                let value = value.trim();
                if !value.is_empty() {
                    let value = value.to_string();
                    *cached = Some(value.clone());
                    return value;
                }
            }
        }

        let value = Uuid::new_v4().to_string();
        if let Some(path) = path {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, &value);
        }
        *cached = Some(value.clone());
        value
    } else {
        Uuid::new_v4().to_string()
    }
}

use super::authorization_browser as browser;

fn browser_authorization_url(pending: &OAuthState, login_id: &str) -> Result<String, String> {
    if pending.login_id != login_id
        || pending.expires_at <= now_timestamp()
        || pending.code.is_some()
        || pending.device_auth_id.is_some()
        || pending.proxy_required
    {
        return Err("CODEX_PRIVATE_BROWSER_SESSION_INVALID".into());
    }
    Ok(pending.auth_url.clone())
}

pub(crate) fn open_oauth_browser(login_id: &str, browser_id: &str) -> Result<(), String> {
    hydrate_oauth_state_if_missing();
    let auth_url = {
        let state = OAUTH_STATE.lock().map_err(|_| "AUTHORIZATION_BROWSER_OPEN_FAILED")?;
        let pending = state.as_ref().ok_or("CODEX_PRIVATE_BROWSER_SESSION_INVALID")?;
        browser_authorization_url(pending, login_id)?
    };
    let link = browser::web_url(&auth_url)?;
    if link.scheme() != "https"
        || link.host_str() != Some("chatgpt.com")
        || link.path() != "/codex/desktop-auth"
    {
        return Err("CODEX_PRIVATE_BROWSER_SESSION_INVALID".into());
    }
    browser::open_browser(browser_id, &link)
}

/// 将授权地址包装成官方桌面使用的 hosted login 地址。
fn hosted_auth_url(auth_url: &str) -> String {
    format!(
        "{}?authorize_url={}&codex_streamlined_login=true&no_universal_links=1",
        OFFICIAL_HOSTED_AUTH_ENDPOINT,
        urlencoding::encode(auth_url)
    )
}

#[cfg(test)]
#[test]
fn explicit_browser_uses_only_the_active_browser_login() {
    let mut state: OAuthState = serde_json::from_value(serde_json::json!({
        "login_id": "active", "auth_url": hosted_auth_url("https://auth.openai.com/oauth/authorize"),
        "redirect_uri": "http://localhost:1455/auth/callback",
        "code_verifier": "test", "state": "state", "port": 1455, "expires_at": now_timestamp() + 60,
    })).unwrap();
    assert_eq!(browser_authorization_url(&state, "active").unwrap(), state.auth_url);
    assert!(browser_authorization_url(&state, "another").is_err());
    state.device_auth_id = Some("device".to_string());
    assert!(browser_authorization_url(&state, "active").is_err());
    state.device_auth_id = None;
    state.proxy_required = true;
    assert!(browser_authorization_url(&state, "active").is_err());
    state.proxy_required = false;
    state.expires_at = 0;
    assert!(browser_authorization_url(&state, "active").is_err());
}

fn authorize_url_matches_pending(url: &Url, pending: &OAuthState) -> bool {
    Url::parse(&pending.auth_url).is_ok_and(|expected| expected == *url)
}

pub(crate) fn browser_proxy_supported() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2::available!(macos = 14.0)
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

#[cfg(test)]
#[tokio::test]
async fn oauth_embedded_proxy_checks_the_native_os_and_keeps_the_exchange_on_the_same_exit() {
    #[cfg(target_os = "macos")]
    {
        let version = sysinfo::System::os_version().unwrap();
        let major = version.split('.').next().unwrap().parse::<u32>().unwrap();
        assert_eq!(browser_proxy_supported(), major >= 14);
    }
    #[cfg(not(target_os = "macos"))]
    assert!(browser_proxy_supported());
    for url in ["http://127.0.0.1:3128", "socks5://127.0.0.1:1080"] {
        let route = prepare_proxy("fixture".into(), url.into()).await.unwrap();
        assert_eq!(route.browser_url, route.request_url);
        assert_eq!(Url::parse(&route.browser_url).unwrap(), Url::parse(url).unwrap());
        assert!(route.tunnel.is_none());
    }
}

#[tokio::test]
async fn device_proxy_client_routes_usercode_poll_and_exchange_through_one_endpoint() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    let listener = tokio::spawn(async move {
        let mut paths = Vec::new();
        for _ in 0..3 {
            let (mut socket, _) = server.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let n = socket.read(&mut buf).await.unwrap();
            let request = std::str::from_utf8(&buf[..n]).unwrap();
            paths.push(request.split_whitespace().nth(1).unwrap().to_string());
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        }
        paths
    });
    let (requested, used) = resolve_login_proxy(Some(url), Some("missing".into())).await.unwrap();
    assert_eq!(used.unwrap().source, "explicit");
    let sensitive = oauth_proxy_use("account", "http://test:fixture@localhost:9000/");
    assert!(sensitive.input.is_none());
    assert!(!serde_json::to_string(&sensitive).unwrap().contains("fixture"));
    let route = prepare_proxy("device-fixture".into(), requested.unwrap()).await.unwrap();
    let client = login_http_client(Some(&route.request_url)).unwrap();
    let mut expected = Vec::new();
    for (i, endpoint) in [DEVICE_USER_CODE_ENDPOINT, DEVICE_TOKEN_ENDPOINT, TOKEN_ENDPOINT].iter().enumerate() {
        let target = format!("http://fixture.invalid{}", Url::parse(endpoint).unwrap().path());
        let request = if i == 2 {
            login_http_client(Some(&route.request_url)).unwrap().post(&target)
        } else {
            client.post(&target)
        };
        assert!(request.send().await.unwrap().status().is_success());
        expected.push(target);
    }
    assert_eq!(listener.await.unwrap(), expected);
    assert!(login_http_client(Some("not a valid proxy")).is_err());
}

fn oauth_window_label(login_id: &str) -> String {
    format!("{OAUTH_WINDOW_LABEL}-{}", URL_SAFE_NO_PAD.encode(Sha256::digest(login_id.as_bytes())))
}

fn is_window_login_active(current: Option<&OAuthState>, login_id: &str, now: i64) -> bool {
    current.is_some_and(|login| {
        login.login_id == login_id && login.expires_at > now && login.code.is_none()
    })
}

pub fn open_incognito_oauth_window(app: &AppHandle, auth_url: &str) -> Result<(), String> {
    hydrate_oauth_state_if_missing();
    let parsed = Url::parse(auth_url.trim())
        .map_err(|error| format!("Codex OAuth 授权地址无效: {}", error))?;
    let pending = OAUTH_STATE
        .lock()
        .map_err(|_| "获取 Codex OAuth 状态锁失败".to_string())?
        .as_ref()
        .cloned()
        .ok_or_else(|| "Codex OAuth 登录会话不存在或已结束".to_string())?;
    if pending.expires_at <= now_timestamp() {
        return Err("Codex OAuth 登录已超时，请重新发起授权".to_string());
    }
    if !authorize_url_matches_pending(&parsed, &pending) {
        return Err("Codex OAuth 授权地址与当前登录会话不匹配".to_string());
    }
    if pending.code.is_some() {
        return Ok(());
    }

    let browser_proxy = if pending.proxy_required {
        if !browser_proxy_supported() {
            return Err("PROXY_OAUTH_BROWSER_UNSUPPORTED".into());
        }
        let (_, browser_url, _) = active_proxy(&pending.login_id)?;
        Some(Url::parse(&browser_url).map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?)
    } else {
        None
    };
    let callback = Url::parse(&format!("http://localhost:{}/auth/callback", pending.port))
        .map_err(|_| "Codex OAuth callback is invalid")?;
    build_incognito_oauth_window(
        app,
        &oauth_window_label(&pending.login_id),
        "Codex OAuth",
        parsed,
        callback,
        browser_proxy,
        &pending.login_id,
    )?;
    // Cancellation or callback completion can win the race with native creation.
    // Release the state lock before dispatching any operation to the UI thread.
    let active = is_window_login_active(
        OAUTH_STATE.lock().map_err(|_| OAUTH_SESSION_MISSING)?.as_ref(),
        &pending.login_id,
        now_timestamp(),
    );
    if !active {
        close_oauth_window(app, &pending.login_id)?;
    }
    Ok(())
}

/// Shared ephemeral WebView for independent OAuth registrations. The caller
/// must supply its own session-owned URL and exact loopback callback.
/// This uses the native WebView, not a shell/browser subprocess on Windows.
pub(crate) fn build_incognito_oauth_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    authorize: Url,
    callback: Url,
    browser_proxy: Option<Url>,
    _login_id: &str,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(label) {
        window.destroy().map_err(|_| "OAuth window reset failed")?;
    }
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(authorize));
    if let Some(proxy) = browser_proxy {
        #[cfg(windows)]
        {
            // WebView2 can reuse a browser process for the same data folder,
            // which would ignore new proxy flags or affect the main window.
            let isolated = app
                .path()
                .app_cache_dir()
                .map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?
                .join("oauth-proxy-webview")
                .join(_login_id);
            builder = builder.data_directory(isolated);
        }
        builder = builder.proxy_url(proxy).on_new_window(|_, _| {
            // A separate popup may not inherit this WebView's proxy. Keep the
            // opted-in flow fail closed instead of opening an uncontrolled tab.
            tauri::webview::NewWindowResponse::Deny
        });
    }
    builder
        .title(title)
        .inner_size(920.0, 720.0)
        .min_inner_size(640.0, 560.0)
        .center()
        .incognito(true)
        .on_navigation(move |url| {
            if url.origin() == callback.origin()
                && url.path() == callback.path()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
            {
                logger::log_info("Codex OAuth 无痕窗口正在访问本地回调地址");
                return true;
            }
            let allowed = matches!(url.scheme(), "https" | "about");
            if !allowed {
                logger::log_warn(&format!(
                    "Codex OAuth 无痕窗口已阻止非 HTTPS 导航: scheme={}",
                    url.scheme()
                ));
            }
            allowed
        })
        .build()
        .map_err(|error| format!("创建 Codex OAuth 无痕窗口失败: {}", error))?;

    Ok(())
}

pub fn close_oauth_window(app: &AppHandle, login_id: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&oauth_window_label(login_id)) {
        window
            .destroy()
            .map_err(|error| format!("关闭 Codex OAuth 无痕窗口失败: {}", error))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrivateBrowserKind {
    Edge,
    Chrome,
    Brave,
    Vivaldi,
    Opera,
    Firefox,
}

impl PrivateBrowserKind {
    fn from_system_identifier(identifier: &str) -> Option<Self> {
        let value = identifier.to_ascii_lowercase();
        if value.contains("edge") || value.contains("microsoft-edge") || value.contains("msedge") {
            Some(Self::Edge)
        } else if value.contains("brave") {
            Some(Self::Brave)
        } else if value.contains("vivaldi") {
            Some(Self::Vivaldi)
        } else if value.contains("opera") {
            Some(Self::Opera)
        } else if value.contains("firefox") {
            Some(Self::Firefox)
        } else if value.contains("chrome") || value.contains("chromium") {
            Some(Self::Chrome)
        } else {
            None
        }
    }

    fn launch_args<'a>(self, auth_url: &'a str) -> Vec<&'a str> {
        match self {
            Self::Edge => vec!["--inprivate", "--new-window", auth_url],
            Self::Chrome | Self::Brave | Self::Vivaldi => {
                vec!["--incognito", "--new-window", auth_url]
            }
            Self::Opera => vec!["--private", "--new-window", auth_url],
            Self::Firefox => vec!["-private-window", auth_url],
        }
    }
}

#[cfg(target_os = "windows")]
fn parse_windows_command_executable(command_line: &str) -> Option<std::path::PathBuf> {
    let trimmed = command_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = rest[..end].trim();
        return (!exe.is_empty()).then(|| std::path::PathBuf::from(exe));
    }
    let bytes = trimmed.as_bytes();
    for i in 0..=bytes.len().saturating_sub(4) {
        if trimmed.is_char_boundary(i)
            && trimmed.is_char_boundary(i + 4)
            && trimmed[i..i + 4].eq_ignore_ascii_case(".exe")
        {
            let after = &trimmed[i + 4..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                return Some(std::path::PathBuf::from(&trimmed[..i + 4]));
            }
        }
    }
    trimmed
        .split_whitespace()
        .next()
        .map(std::path::PathBuf::from)
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
const PRIVATE_BROWSER_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

#[cfg(target_os = "windows")]
fn windows_default_browser_prog_id() -> Option<String> {
    let mut command = std::process::Command::new("reg.exe");
    command.args([
        "query",
        r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
        "/v",
        "ProgId",
    ]);
    let output = super::process_timeout::output_with_timeout(&mut command, PRIVATE_BROWSER_PROBE_TIMEOUT)
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.lines().find_map(|line| {
        if !line.to_ascii_lowercase().contains("progid") {
            return None;
        }
        let (_, value) = line.split_once("REG_SZ")?;
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

#[cfg(target_os = "windows")]
fn windows_prog_id_executable(prog_id: &str) -> Option<std::path::PathBuf> {
    let trimmed_id = prog_id.trim();
    if trimmed_id.is_empty() {
        return None;
    }
    let key = format!(r"HKCR\{trimmed_id}\shell\open\command");
    let mut command = std::process::Command::new("reg.exe");
    command.args(["query", &key, "/ve"]);
    let output = super::process_timeout::output_with_timeout(&mut command, PRIVATE_BROWSER_PROBE_TIMEOUT)
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let command_line = stdout.lines().find_map(|line| {
        let value = line
            .split_once("REG_EXPAND_SZ")
            .map(|(_, v)| v)
            .or_else(|| line.split_once("REG_SZ").map(|(_, v)| v))?;
        let trimmed = value.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    })?;
    let expanded = browser::expand_windows_env_vars(command_line);
    parse_windows_command_executable(&expanded).filter(|path| path.is_file())
}

#[cfg(target_os = "windows")]
fn open_windows_private_browser(
    auth_url: &str,
) -> Result<(std::path::PathBuf, PrivateBrowserKind), String> {
    use std::os::windows::process::CommandExt;
    let default_prog_id = windows_default_browser_prog_id();
    let default_kind = default_prog_id
        .as_deref()
        .and_then(PrivateBrowserKind::from_system_identifier);

    let default_resolved = default_prog_id.as_deref().and_then(|prog_id| {
        let path = windows_prog_id_executable(prog_id)?;
        let kind = default_kind.or_else(|| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(PrivateBrowserKind::from_system_identifier)
        })?;
        Some((path, kind))
    });

    let selected = if let Some(found) = default_resolved {
        Some(found)
    } else {
        let mut candidates = Vec::new();
        for (variable, relative_path, kind) in [
            (
                "ProgramFiles(x86)",
                "Microsoft/Edge/Application/msedge.exe",
                PrivateBrowserKind::Edge,
            ),
            (
                "ProgramFiles",
                "Microsoft/Edge/Application/msedge.exe",
                PrivateBrowserKind::Edge,
            ),
            (
                "LOCALAPPDATA",
                "Microsoft/Edge/Application/msedge.exe",
                PrivateBrowserKind::Edge,
            ),
            (
                "ProgramFiles",
                "Google/Chrome/Application/chrome.exe",
                PrivateBrowserKind::Chrome,
            ),
            (
                "ProgramFiles(x86)",
                "Google/Chrome/Application/chrome.exe",
                PrivateBrowserKind::Chrome,
            ),
            (
                "LOCALAPPDATA",
                "Google/Chrome/Application/chrome.exe",
                PrivateBrowserKind::Chrome,
            ),
            (
                "ProgramFiles",
                "BraveSoftware/Brave-Browser/Application/brave.exe",
                PrivateBrowserKind::Brave,
            ),
            (
                "ProgramFiles(x86)",
                "BraveSoftware/Brave-Browser/Application/brave.exe",
                PrivateBrowserKind::Brave,
            ),
            (
                "LOCALAPPDATA",
                "BraveSoftware/Brave-Browser/Application/brave.exe",
                PrivateBrowserKind::Brave,
            ),
            (
                "ProgramFiles",
                "Mozilla Firefox/firefox.exe",
                PrivateBrowserKind::Firefox,
            ),
            (
                "ProgramFiles(x86)",
                "Mozilla Firefox/firefox.exe",
                PrivateBrowserKind::Firefox,
            ),
            (
                "LOCALAPPDATA",
                "Mozilla Firefox/firefox.exe",
                PrivateBrowserKind::Firefox,
            ),
            (
                "ProgramFiles",
                "Vivaldi/Application/vivaldi.exe",
                PrivateBrowserKind::Vivaldi,
            ),
            (
                "ProgramFiles(x86)",
                "Vivaldi/Application/vivaldi.exe",
                PrivateBrowserKind::Vivaldi,
            ),
            (
                "LOCALAPPDATA",
                "Vivaldi/Application/vivaldi.exe",
                PrivateBrowserKind::Vivaldi,
            ),
            (
                "ProgramFiles",
                "Programs/Opera/opera.exe",
                PrivateBrowserKind::Opera,
            ),
            (
                "ProgramFiles(x86)",
                "Programs/Opera/opera.exe",
                PrivateBrowserKind::Opera,
            ),
            (
                "LOCALAPPDATA",
                "Programs/Opera/opera.exe",
                PrivateBrowserKind::Opera,
            ),
            (
                "ProgramFiles",
                "Programs/Opera GX/opera.exe",
                PrivateBrowserKind::Opera,
            ),
            (
                "ProgramFiles(x86)",
                "Programs/Opera GX/opera.exe",
                PrivateBrowserKind::Opera,
            ),
            (
                "LOCALAPPDATA",
                "Programs/Opera GX/opera.exe",
                PrivateBrowserKind::Opera,
            ),
        ] {
            if let Some(root) = std::env::var_os(variable) {
                candidates.push((std::path::PathBuf::from(root).join(relative_path), kind));
            }
        }

        default_kind
            .and_then(|kind| {
                candidates
                    .iter()
                    .find(|(path, candidate_kind)| *candidate_kind == kind && path.is_file())
                    .cloned()
            })
            .or_else(|| candidates.into_iter().find(|(path, _)| path.is_file()))
    };

    let (browser, kind) = selected.ok_or_else(|| "CODEX_PRIVATE_BROWSER_UNAVAILABLE".to_string())?;

    std::process::Command::new(&browser)
        .creation_flags(0x08000000)
        .args(kind.launch_args(auth_url))
        .spawn()
        .map_err(private_browser_launch_error)?;
    Ok((browser, kind))
}

#[cfg(target_os = "macos")]
fn macos_browser_bundle(kind: PrivateBrowserKind) -> &'static str {
    match kind {
        PrivateBrowserKind::Edge => "com.microsoft.edgemac",
        PrivateBrowserKind::Chrome => "com.google.Chrome",
        PrivateBrowserKind::Brave => "com.brave.Browser",
        PrivateBrowserKind::Vivaldi => "com.vivaldi.Vivaldi",
        PrivateBrowserKind::Opera => "com.operasoftware.Opera",
        PrivateBrowserKind::Firefox => "org.mozilla.firefox",
    }
}

#[cfg(target_os = "macos")]
fn macos_open_private_args<'a>(
    bundle: &'a str,
    kind: PrivateBrowserKind,
    auth_url: &'a str,
) -> Vec<&'a str> {
    let mut args = vec!["-n", "-b", bundle, "--args"];
    args.extend(kind.launch_args(auth_url));
    args
}

#[cfg(target_os = "macos")]
fn open_macos_private_browser(auth_url: &str) -> Result<(String, PrivateBrowserKind), String> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSString, NSURL};

    let (bundle, kind) = objc2::rc::autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let default = NSURL::URLWithString(&NSString::from_str(auth_url))
            .and_then(|url| workspace.URLForApplicationToOpenURL(&url))
            .and_then(|url| NSBundle::bundleWithURL(&url))
            .and_then(|bundle| bundle.bundleIdentifier())
            .map(|identifier| identifier.to_string())
            .and_then(|identifier| {
                PrivateBrowserKind::from_system_identifier(&identifier).map(|kind| (identifier, kind))
            });
        default.or_else(|| {
            [
                PrivateBrowserKind::Edge,
                PrivateBrowserKind::Chrome,
                PrivateBrowserKind::Brave,
                PrivateBrowserKind::Vivaldi,
                PrivateBrowserKind::Opera,
                PrivateBrowserKind::Firefox,
            ]
            .into_iter()
            .find_map(|kind| {
                let bundle = macos_browser_bundle(kind);
                workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
                    .map(|_| (bundle.to_owned(), kind))
            })
        })
    })
    .ok_or_else(|| "CODEX_PRIVATE_BROWSER_UNAVAILABLE".to_string())?;
    let mut command = std::process::Command::new("/usr/bin/open");
    command.args(macos_open_private_args(&bundle, kind, auth_url));
    let output = super::process_timeout::output_with_timeout(&mut command, Duration::from_secs(5))
        .map_err(private_browser_launch_error)?;
    if !output.status.success() {
        return Err(private_browser_launch_error(output.status));
    }
    Ok((bundle, kind))
}

#[cfg(target_os = "linux")]
fn linux_default_browser() -> Option<String> {
    let mut command = std::process::Command::new("xdg-settings");
    command.args(["get", "default-web-browser"]);
    let output = super::process_timeout::output_with_timeout(&mut command, PRIVATE_BROWSER_PROBE_TIMEOUT)
        .ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "linux")]
fn linux_browser_names(desktop_id: &str) -> &[&str] {
    match desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id) {
        "chromium" | "chromium_chromium" | "org.chromium.Chromium" => &["chromium", "chromium-browser"],
        "chromium-browser" => &["chromium-browser", "chromium"],
        "google-chrome" | "com.google.Chrome" => &["google-chrome", "google-chrome-stable"],
        "google-chrome-stable" => &["google-chrome-stable", "google-chrome"],
        "microsoft-edge" | "com.microsoft.Edge" => &["microsoft-edge", "microsoft-edge-stable"],
        "microsoft-edge-stable" => &["microsoft-edge-stable", "microsoft-edge"],
        "brave-browser" | "com.brave.Browser" => &["brave-browser"],
        "vivaldi" | "com.vivaldi.Vivaldi" => &["vivaldi", "vivaldi-stable"],
        "vivaldi-stable" => &["vivaldi-stable", "vivaldi"],
        "opera" | "com.opera.Opera" => &["opera"],
        "firefox" | "org.mozilla.firefox" => &["firefox"],
        _ => &[],
    }
}

#[cfg(target_os = "linux")]
fn open_linux_private_browser(
    auth_url: &str,
) -> Result<(std::path::PathBuf, PrivateBrowserKind), String> {
    let candidates = [
        ("microsoft-edge", PrivateBrowserKind::Edge),
        ("microsoft-edge-stable", PrivateBrowserKind::Edge),
        ("google-chrome", PrivateBrowserKind::Chrome),
        ("google-chrome-stable", PrivateBrowserKind::Chrome),
        ("chromium", PrivateBrowserKind::Chrome),
        ("chromium-browser", PrivateBrowserKind::Chrome),
        ("brave-browser", PrivateBrowserKind::Brave),
        ("vivaldi", PrivateBrowserKind::Vivaldi),
        ("vivaldi-stable", PrivateBrowserKind::Vivaldi),
        ("opera", PrivateBrowserKind::Opera),
        ("firefox", PrivateBrowserKind::Firefox),
    ];
    let selected = linux_default_browser()
        .and_then(|desktop_id| {
            linux_browser_names(&desktop_id).iter().find_map(|binary| {
                let kind = PrivateBrowserKind::from_system_identifier(binary)?;
                browser::find_binary_in_path(binary).map(|path| (path, kind))
            })
        })
        .or_else(|| {
            candidates
                .iter()
                .find_map(|(binary, kind)| browser::find_binary_in_path(binary).map(|path| (path, *kind)))
        })
        .ok_or_else(|| "CODEX_PRIVATE_BROWSER_UNAVAILABLE".to_string())?;

    std::process::Command::new(&selected.0)
        .args(selected.1.launch_args(auth_url))
        .spawn()
        .map_err(private_browser_launch_error)?;
    Ok(selected)
}

fn private_browser_launch_error(error: impl std::fmt::Display) -> String {
    logger::log_warn(&format!("Codex private browser launch failed: {error}"));
    "CODEX_PRIVATE_BROWSER_LAUNCH_FAILED".to_string()
}

pub fn open_incognito_oauth_browser(auth_url: &str) -> Result<(), String> {
    hydrate_oauth_state_if_missing();
    const INVALID_SESSION: &str = "CODEX_PRIVATE_BROWSER_SESSION_INVALID";
    let parsed = Url::parse(auth_url.trim()).map_err(|_| INVALID_SESSION.to_string())?;
    let pending = OAUTH_STATE
        .lock()
        .map_err(private_browser_launch_error)?
        .as_ref()
        .cloned()
        .ok_or_else(|| INVALID_SESSION.to_string())?;
    if pending.expires_at <= now_timestamp() || !authorize_url_matches_pending(&parsed, &pending) {
        return Err(INVALID_SESSION.to_string());
    }
    if pending.proxy_required {
        return Err("PROXY_OAUTH_BROWSER_UNSUPPORTED".to_string());
    }

    #[cfg(target_os = "windows")]
    let kind = {
        let (_browser, kind) = open_windows_private_browser(parsed.as_str())?;
        kind
    };

    #[cfg(target_os = "macos")]
    let kind = {
        let (_bundle, kind) = open_macos_private_browser(parsed.as_str())?;
        kind
    };

    #[cfg(target_os = "linux")]
    let kind = {
        let (_binary, kind) = open_linux_private_browser(parsed.as_str())?;
        kind
    };

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    return Err("CODEX_PRIVATE_BROWSER_UNAVAILABLE".to_string());

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        logger::log_info(&format!(
            "Codex OAuth 系统无痕浏览器已打开: kind={:?}, login_id={}, port={}",
            kind, pending.login_id, pending.port
        ));
        Ok(())
    }
}

fn to_start_response(
    state: &OAuthState,
    proxy: Option<CodexOAuthLoginProxyUse>,
) -> CodexOAuthLoginStartResponse {
    CodexOAuthLoginStartResponse {
        login_id: state.login_id.clone(),
        auth_url: state.auth_url.clone(),
        proxy,
    }
}

fn take_matching_login(
    pending: &mut Option<OAuthState>,
    login_id: Option<&str>,
    state: Option<&str>,
) -> Result<Option<OAuthState>, String> {
    let Some(current) = pending.as_ref() else { return Ok(None) };
    if login_id.is_some_and(|id| id != current.login_id)
        || state.is_some_and(|value| value != current.state)
    {
        return Err("OAuth loginId 不匹配".into());
    }
    Ok(pending.take())
}

// Compare, remove and persist under the same lock as installation and callback handling.
// The listener checks its own login every 100 ms. Sending /cancel by port could hit
// a different login that has already rebound that port.
fn remove_oauth_state(login_id: Option<&str>, state: Option<&str>) -> Result<Option<String>, String> {
    let mut guard = OAUTH_STATE.lock().unwrap();
    let Some(removed) = take_matching_login(&mut guard, login_id, state)? else {
        return Ok(None);
    };
    persist_state_to_disk(None);
    let lease = OAUTH_PROXY.lock().map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?.take();
    drop(guard);
    drop(lease);
    Ok(Some(removed.login_id))
}

fn clear_oauth_state_if_matches(expected_state: &str, expected_login_id: &str) {
    let _ = remove_oauth_state(Some(expected_login_id), Some(expected_state));
}

fn clear_oauth_state_for_login_id(expected_login_id: &str) {
    let _ = remove_oauth_state(Some(expected_login_id), None);
}

#[test]
fn stale_login_cleanup_preserves_new_callback() {
    let mut pending: Option<OAuthState> = serde_json::from_value(serde_json::json!({
        "login_id":"new", "auth_url":"url", "redirect_uri":"uri", "code_verifier":"test",
        "state":"new_state", "port":1455, "expires_at":100, "code":"new_code"
    })).unwrap();
    assert!(take_matching_login(&mut pending, Some("old"), None).is_err());
    assert!(take_matching_login(&mut pending, Some("new"), Some("old_state")).is_err());
    assert_ne!(oauth_window_label("old"), oauth_window_label("new"));
    assert!(!is_window_login_active(pending.as_ref(), "new", 10));
    let login = take_matching_login(&mut pending, Some("new"), None).unwrap().unwrap();
    assert_eq!(login.code.as_deref(), Some("new_code"));
    let active = OAuthState { code: None, ..login };
    assert!(is_window_login_active(Some(&active), "new", 10));
    assert!(!is_window_login_active(Some(&active), "new", 100));
    assert!(!is_window_login_active(Some(&active), "old", 10));
    assert!(!is_window_login_active(None, "new", 10));
    assert!(take_matching_login(&mut pending, None, None).unwrap().is_none());
}

pub async fn start_oauth_login(
    app_handle: AppHandle,
    proxy_url: Option<String>,
    reauth_account_id: Option<String>,
    queued: bool,
) -> Result<CodexOAuthLoginStartResponse, String> {
    let queue_target = if queued {
        let target = reauth_account_id.clone().ok_or("CODEX_QUEUE_TARGET_CHANGED")?;
        Some(tokio::task::spawn_blocking(move || {
            crate::modules::codex_account::check_queued_login_target(&target).map(|_| target)
        }).await.map_err(|error| error.to_string())??)
    } else {
        None
    };
    let _start_guard = OAUTH_START_GATE
        .try_lock()
        .map_err(|_| "CODEX_OAUTH_START_BUSY")?;
    let (requested_proxy, proxy_use) =
        resolve_login_proxy(proxy_url, reauth_account_id).await?;
    if requested_proxy.is_some() && !browser_proxy_supported() {
        // Never prepare a direct login when the selected route cannot be
        // applied to the embedded browser.
        return Err("PROXY_OAUTH_BROWSER_UNSUPPORTED".into());
    }
    hydrate_oauth_state_if_missing();
    {
        let oauth_state = OAUTH_STATE.lock().unwrap();
        if let Some(state) = oauth_state.as_ref() {
            if state.expires_at <= now_timestamp() {
                let expected_state = state.state.clone();
                let expected_login_id = state.login_id.clone();
                drop(oauth_state);
                clear_oauth_state_if_matches(&expected_state, &expected_login_id);
            } else if state.proxy_required && active_proxy(&state.login_id).is_err() {
                // A restored session has no in-memory proxy lease. Discard it
                // before any browser or token request can use a direct route.
                let expected_state = state.state.clone();
                let expected_login_id = state.login_id.clone();
                drop(oauth_state);
                clear_oauth_state_if_matches(&expected_state, &expected_login_id);
            } else {
                if queued || state.queue_target.is_some() || state.device_auth_id.is_some()
                    || state.proxy_required != requested_proxy.is_some()
                    || (state.proxy_required
                        && active_proxy(&state.login_id).map_or(true, |(raw, _, _)| {
                            !oauth_proxy_matches_request(requested_proxy.as_deref(), &raw)
                        }))
                {
                    return Err("PROXY_OAUTH_SESSION_ACTIVE".into());
                }
                // Listener recovery may clean up an expired login under OAUTH_STATE.
                let state = state.clone();
                drop(oauth_state);
                ensure_callback_listener_for_state(&app_handle, &state);
                logger::log_info(&format!(
                    "Codex OAuth 复用进行中的登录会话: login_id={}, port={}, redirect_uri={}",
                    state.login_id, state.port, state.redirect_uri
                ));
                return Ok(to_start_response(&state, proxy_use));
            }
        }
    }

    let (port, listener) = bind_callback_listener()?;
    let code_verifier = generate_base64url_token();
    let code_challenge = generate_code_challenge(&code_verifier);
    let state_token = generate_base64url_token();
    let login_id = generate_base64url_token();
    let prepared_proxy = if let Some(input) = requested_proxy {
        Some(prepare_proxy(login_id.clone(), input).await?)
    } else {
        None
    };
    if OAUTH_STATE
        .lock()
        .map_err(|_| "PROXY_OAUTH_UNAVAILABLE")?
        .is_some()
    {
        return Err("PROXY_OAUTH_SESSION_ACTIVE".into());
    }
    let server = tiny_http::Server::from_listener(listener, None)
        .map_err(|error| format!("启动服务器失败: {error}"))?;
    let redirect_uri = format!("http://localhost:{}/auth/callback", port);
    let auth_url = build_auth_url(&redirect_uri, &code_challenge, &state_token);

    let oauth_state = OAuthState {
        login_id: login_id.clone(),
        auth_url: auth_url.clone(),
        redirect_uri: redirect_uri.clone(),
        code_verifier: code_verifier.clone(),
        state: state_token.clone(),
        port,
        expires_at: now_timestamp() + OAUTH_TIMEOUT_SECONDS,
        code: None,
        device_auth_id: None,
        device_user_code: None,
        device_poll_interval_seconds: None,
        exchange_redirect_uri: None,
        proxy_required: prepared_proxy.is_some(),
        queue_target,
    };

    install_oauth_state(oauth_state, prepared_proxy)?;

    tokio::spawn(start_callback_server(
        server,
        port,
        state_token,
        login_id.clone(),
        redirect_uri.clone(),
        app_handle,
    ));

    logger::log_info(&format!(
        "Codex OAuth 登录会话已创建: login_id={}, port={}, redirect_uri={}",
        login_id, port, redirect_uri
    ));

    Ok(CodexOAuthLoginStartResponse {
        login_id,
        auth_url,
        proxy: proxy_use,
    })
}

fn callback_success_html(locale: &str) -> String {
    use crate::modules::i18n;

    let locale = i18n::resolve_locale(locale);
    let translate = |key| {
        i18n::translate(locale, key, &[])
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let title = translate("common.shared.oauth.success");
    let hint = translate("common.shared.oauth.checkInApp");

    format!(
        r#"<!DOCTYPE html>
<html lang="{locale}" dir="auto">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>{title}</title>
    <style>
        :root {{ color-scheme: light dark; }}
        body {{
            margin: 0; padding: 1.5rem; min-height: 100vh; box-sizing: border-box;
            display: grid; place-items: center; background: Canvas; color: CanvasText;
            font: 1rem/1.55 system-ui, sans-serif;
        }}
        .container {{ text-align: center; max-width: 34rem; overflow-wrap: anywhere; }}
        h1 {{ margin: 0; font-size: clamp(1.5rem, 4vw, 2rem); line-height: 1.25; }}
        p {{ margin: .75rem 0 0; color: color-mix(in srgb, CanvasText 75%, Canvas); }}
    </style>
</head>
<body>
    <div class="container">
        <h1>✅ {title}</h1>
        <p>{hint}</p>
    </div>
</body>
</html>"#
    )
}

#[cfg(test)]
#[test]
fn callback_success_page_uses_app_locale_with_english_fallback() {
    for (locale, page_language, title, hint) in [
        (
            "en-US",
            "en-us",
            "Authorization successful",
            "Check the result in the app",
        ),
        ("zh_CN", "zh-cn", "授权成功", "请返回应用查看结果"),
        (
            "ru",
            "ru",
            "Авторизация успешна",
            "Проверьте результат в приложении",
        ),
        (
            "unknown",
            "en-us",
            "Authorization successful",
            "Check the result in the app",
        ),
    ] {
        let html = callback_success_html(locale);
        assert!(
            html.contains(&format!("lang=\"{page_language}\"")),
            "{locale}"
        );
        assert!(
            html.contains(&format!("<title>{title}</title>")),
            "{locale}"
        );
        assert!(html.contains(&format!("<h1>✅ {title}</h1>")), "{locale}");
        assert!(html.contains(&format!("<p>{hint}</p>")), "{locale}");
        assert!(html.contains("color-scheme: light dark"));
    }
}

async fn start_callback_server(
    server: tiny_http::Server,
    port: u16,
    expected_state: String,
    expected_login_id: String,
    callback_url: String,
    app_handle: AppHandle,
) {
    use tiny_http::Response;
    let timeout = std::time::Duration::from_secs(OAUTH_TIMEOUT_SECONDS as u64);

    logger::log_info(&format!(
        "Codex OAuth 回调服务器启动: login_id={}, port={}, timeout_seconds={}",
        expected_login_id,
        port,
        timeout.as_secs()
    ));

    let start = std::time::Instant::now();
    let mut clear_state_on_exit = false;

    loop {
        let should_stop = {
            let oauth_state = OAUTH_STATE.lock().unwrap();
            match oauth_state.as_ref() {
                Some(state) => state.state != expected_state || state.login_id != expected_login_id,
                None => true,
            }
        };

        if should_stop {
            logger::log_info(&format!(
                "Codex OAuth 已取消或状态已变更，停止回调监听: login_id={}",
                expected_login_id
            ));
            break;
        }

        if start.elapsed() > timeout {
            logger::log_error(&format!(
                "Codex OAuth 回调超时: login_id={}, callback_url={}, elapsed={}s",
                expected_login_id,
                callback_url,
                start.elapsed().as_secs()
            ));
            clear_state_on_exit = true;
            break;
        }

        if let Ok(Some(request)) = server.try_recv() {
            let url = request.url().to_string();

            if url.starts_with("/auth/callback") {
                let has_query = url.contains('?');
                logger::log_info(&format!(
                    "Codex OAuth 收到回调请求: login_id={}, path=/auth/callback, has_query={}",
                    expected_login_id, has_query
                ));
                let query = url.split('?').nth(1).unwrap_or("");
                let params = parse_query_params(query);
                let code = params.get("code").cloned().unwrap_or_default();
                let state = params.get("state").cloned().unwrap_or_default();
                logger::log_info(&format!(
                    "Codex OAuth 回调参数检查: login_id={}, has_code={}, has_state={}",
                    expected_login_id,
                    !code.is_empty(),
                    !state.is_empty()
                ));

                if state != expected_state {
                    logger::log_warn(&format!(
                        "Codex OAuth 回调 state 不匹配: login_id={}, expected_state={}, actual_state={}",
                        expected_login_id, expected_state, state
                    ));
                    let response = Response::from_string("State mismatch").with_status_code(400);
                    let _ = request.respond(response);
                    continue;
                }

                if params.get("error_description").is_some_and(|text|
                    crate::modules::codex_device_restrictions::explicit_message(text)) {
                    crate::modules::codex_device_restrictions::observe(format!("login:{expected_login_id}"),
                        crate::modules::codex_device_restrictions::OAUTH, "oauth_callback", None,
                        crate::modules::codex_device_restrictions::now(), true).await;
                    emit_device_auth_error(&app_handle, &expected_login_id, crate::modules::codex_device_restrictions::paused_message());
                    let _ = request.respond(Response::from_string(crate::modules::codex_device_restrictions::paused_message()).with_status_code(403));
                    break;
                }

                if code.is_empty() {
                    let mut param_keys = params.keys().cloned().collect::<Vec<_>>();
                    param_keys.sort();
                    logger::log_warn(&format!(
                        "Codex OAuth 回调缺少 code: login_id={}, param_keys={:?}",
                        expected_login_id, param_keys
                    ));
                    let response = Response::from_string("Missing code").with_status_code(400);
                    let _ = request.respond(response);
                    continue;
                }

                let locale = crate::modules::config::get_user_config().language;
                let html = callback_success_html(&locale);

                let response = Response::from_string(html).with_header(
                    tiny_http::Header::from_bytes(
                        &b"Content-Type"[..],
                        &b"text/html; charset=utf-8"[..],
                    )
                    .unwrap(),
                );
                let _ = request.respond(response);

                let login_id = {
                    let mut oauth_state = OAUTH_STATE.lock().unwrap();
                    if let Some(state_data) = oauth_state.as_mut() {
                        if state_data.state == expected_state
                            && state_data.login_id == expected_login_id
                        {
                            state_data.code = Some(code.clone());
                            persist_state_to_disk(Some(state_data));
                            Some(state_data.login_id.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

                if let Some(login_id) = login_id {
                    let _ = app_handle.emit(
                        "codex-oauth-login-completed",
                        CodexOAuthLoginCallbackEvent { login_id },
                    );
                    // 兼容新前端页面（GitHub Copilot 账号管理）使用的事件名。
                    // 目前仍复用 Codex OAuth 的后端实现，因此在这里双发事件，前端可逐步迁移。
                    let _ = app_handle.emit(
                        "ghcp-oauth-login-completed",
                        CodexOAuthLoginCallbackEvent {
                            login_id: expected_login_id.clone(),
                        },
                    );
                    logger::log_info(&format!(
                        "Codex OAuth 回调校验通过并已通知前端: login_id={}",
                        expected_login_id
                    ));
                    if let Err(error) = close_oauth_window(&app_handle, &expected_login_id) {
                        logger::log_warn(&error);
                    }
                }

                break;
            } else if url.starts_with("/cancel") {
                let response = Response::from_string("Login cancelled").with_status_code(200);
                let _ = request.respond(response);
                clear_oauth_state_if_matches(&expected_state, &expected_login_id);
                logger::log_info(&format!(
                    "Codex OAuth 收到本地取消请求: login_id={}",
                    expected_login_id
                ));
                break;
            } else {
                let response = Response::from_string("Not Found").with_status_code(404);
                let _ = request.respond(response);
            }
        }

        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }

    if clear_state_on_exit {
        clear_oauth_state_if_matches(&expected_state, &expected_login_id);
        logger::log_info(&format!(
            "Codex OAuth 已在超时后清理状态: login_id={}",
            expected_login_id
        ));
        let _ = app_handle.emit(
            "codex-oauth-login-timeout",
            CodexOAuthLoginTimeoutEvent {
                login_id: expected_login_id.clone(),
                callback_url: callback_url.clone(),
                timeout_seconds: timeout.as_secs(),
            },
        );
        let _ = app_handle.emit(
            "ghcp-oauth-login-timeout",
            CodexOAuthLoginTimeoutEvent {
                login_id: expected_login_id.clone(),
                callback_url: callback_url.clone(),
                timeout_seconds: timeout.as_secs(),
            },
        );
        logger::log_info(&format!(
            "Codex OAuth 已发送超时事件到前端: login_id={}, callback_url={}, timeout_seconds={}",
            expected_login_id,
            callback_url,
            timeout.as_secs()
        ));
        if let Err(error) = close_oauth_window(&app_handle, &expected_login_id) {
            logger::log_warn(&error);
        }
    }
}

async fn exchange_code_for_token_internal(
    login_id: &str,
    code: &str,
    code_verifier: &str,
    port: u16,
    exchange_redirect_uri: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<CodexTokens, String> {
    let observation_started = crate::modules::codex_device_restrictions::now();
    let redirect_uri = resolve_exchange_redirect_uri(port, exchange_redirect_uri);
    let client = login_http_client(proxy_url)?;

    let params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", &redirect_uri),
        ("client_id", CLIENT_ID),
        ("code_verifier", code_verifier),
    ];

    logger::log_info("Codex OAuth 开始交换 Token");

    // 官方 authorization-code exchange 使用 raw auth client，不附加运行时 originator headers。
    let response = client
        .post(TOKEN_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| {
            if proxy_url.is_some() {
                "PROXY_OAUTH_REQUEST_FAILED".to_string()
            } else {
                format!("Token 请求失败: {}", e)
            }
        })?;

    let status = response.status();
    let body = response.text().await.map_err(|e| {
        if proxy_url.is_some() {
            "PROXY_OAUTH_REQUEST_FAILED".to_string()
        } else {
            format!("读取响应失败: {}", e)
        }
    })?;

    if !status.is_success() {
        if crate::modules::codex_device_restrictions::explicit_message(&body) {
            crate::modules::codex_device_restrictions::observe(format!("login:{login_id}"),
                crate::modules::codex_device_restrictions::OAUTH, "oauth_exchange", None, observation_started, true).await;
            return Err(crate::modules::codex_device_restrictions::paused_message());
        }
        let response_summary = serde_json::from_str::<serde_json::Value>(&body)
            .map(|value| crate::modules::codex_auth_diagnostic::oauth_response_summary(&value))
            .unwrap_or_else(|_| serde_json::json!({"body_type":"non_json"}));
        crate::modules::codex_auth_diagnostic::log_event(
            "oauth_token_exchange_failed",
            serde_json::json!({
                "status": status.as_u16(),
                "body_length": body.len(),
                "response": response_summary,
            }),
        );
        logger::log_error(&format!(
            "Token 交换失败: status={}, body_len={}",
            status,
            body.len()
        ));
        return Err(format!(
            "Token 交换失败: status={}, body_len={}",
            status,
            body.len()
        ));
    }

    logger::log_info("Codex OAuth Token 交换成功");

    let token_response: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 Token 响应失败: {}", e))?;

    crate::modules::codex_auth_diagnostic::log_event(
        "oauth_token_exchange_response",
        serde_json::json!({
            "status": status.as_u16(),
            "body_length": body.len(),
            "response": crate::modules::codex_auth_diagnostic::oauth_response_summary(&token_response),
        }),
    );

    let id_token = token_response
        .get("id_token")
        .and_then(|v| v.as_str())
        .ok_or("响应中缺少 id_token")?
        .to_string();

    let access_token = token_response
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or("响应中缺少 access_token")?
        .to_string();

    let refresh_token = token_response
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    if !access_token.trim().is_empty() && !id_token.trim().is_empty() {
        crate::modules::codex_device_restrictions::observe(format!("login:{login_id}"),
            crate::modules::codex_device_restrictions::OAUTH, "oauth_exchange", None, observation_started, false).await;
    }
    Ok(CodexTokens {
        id_token,
        access_token,
        refresh_token,
    })
}

fn resolve_exchange_redirect_uri(port: u16, exchange_redirect_uri: Option<&str>) -> String {
    exchange_redirect_uri
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("http://localhost:{}/auth/callback", port))
}

const OAUTH_SESSION_MISSING: &str =
    "CODEX_OAUTH_RESTART_REQUIRED: OAuth 状态不存在，请重新发起授权";

pub async fn complete_oauth_login(
    login_id: &str,
    reauth_account_id: Option<&str>,
) -> Result<CodexOAuthCompletion, String> {
    hydrate_oauth_state_if_missing();
    let attempt_id = COMPLETE_ATTEMPT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let started_at_ms = chrono::Utc::now().timestamp_millis();
    logger::log_info(&format!(
        "Codex OAuth 开始完成登录: attempt_id={}, login_id={}, started_at_ms={}",
        attempt_id, login_id, started_at_ms
    ));
    let (code, code_verifier, port, exchange_redirect_uri, proxy_required) = {
        let oauth_state = OAUTH_STATE.lock().unwrap();
        let state = oauth_state
            .as_ref()
            .ok_or(OAUTH_SESSION_MISSING)?;
        if state.expires_at <= now_timestamp() {
            return Err("OAuth 登录已超时，请重新发起授权".to_string());
        }
        if state.login_id != login_id {
            logger::log_warn(&format!(
                "Codex OAuth loginId 不匹配: attempt_id={}, requested={}, current={}",
                attempt_id, login_id, state.login_id
            ));
            return Err("OAuth loginId 不匹配".to_string());
        }

        if state.queue_target.as_deref().is_some_and(|target| Some(target) != reauth_account_id) {
            return Err("CODEX_QUEUE_TARGET_CHANGED".into());
        }
        let code = state
            .code
            .clone()
            .ok_or("授权尚未完成，请先在浏览器中授权")?;
        logger::log_info(&format!(
            "Codex OAuth 准备完成登录: attempt_id={}, login_id={}",
            attempt_id, login_id
        ));
        (
            code,
            state.code_verifier.clone(),
            state.port,
            state.exchange_redirect_uri.clone(),
            state.proxy_required,
        )
    };

    let (raw_proxy, request_proxy) = if proxy_required {
        let (raw, _, request) = active_proxy(login_id)?;
        (Some(raw), Some(request))
    } else {
        (None, None)
    };

    let tokens = match exchange_code_for_token_internal(
        login_id,
        &code,
        &code_verifier,
        port,
        exchange_redirect_uri.as_deref(),
        request_proxy.as_deref(),
    )
    .await
    {
        Ok(tokens) => tokens,
        Err(e) => {
            let finished_ms = chrono::Utc::now().timestamp_millis();
            logger::log_error(&format!(
                "Codex OAuth 完成登录失败: attempt_id={}, login_id={}, duration_ms={}, error={}",
                attempt_id,
                login_id,
                finished_ms - started_at_ms,
                e
            ));
            return Err(e);
        }
    };

    crate::modules::codex_auth_diagnostic::log_event(
        "oauth_login_tokens_received",
        serde_json::json!({
            "attempt_id": attempt_id,
            "login_id": login_id,
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&tokens),
        }),
    );

    clear_oauth_state_for_login_id(login_id);

    logger::log_info(&format!(
        "Codex OAuth 完成并清理状态: attempt_id={}, login_id={}, duration_ms={}",
        attempt_id,
        login_id,
        chrono::Utc::now().timestamp_millis() - started_at_ms
    ));
    Ok(CodexOAuthCompletion {
        tokens,
        proxy_url: raw_proxy,
    })
}

pub fn cancel_oauth_flow_for(login_id: Option<&str>) -> Result<Option<String>, String> {
    hydrate_oauth_state_if_missing();
    remove_oauth_state(login_id, None)
}

pub fn submit_callback_url(login_id: &str, callback_url: &str) -> Result<(), String> {
    hydrate_oauth_state_if_missing();
    let (expected_state, port) = {
        let guard = OAUTH_STATE.lock().unwrap();
        let state = guard
            .as_ref()
            .ok_or_else(|| OAUTH_SESSION_MISSING.to_string())?;
        if state.login_id != login_id {
            return Err("OAuth loginId 不匹配".to_string());
        }
        (state.state.clone(), state.port)
    };

    let parsed = parse_callback_url(callback_url, port)?;
    if parsed.path() != "/auth/callback" {
        return Err("回调链接路径无效，必须为 /auth/callback".to_string());
    }

    let params = parse_query_params(parsed.query().unwrap_or_default());
    let code = params
        .get("code")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "回调链接中缺少 code 参数".to_string())?
        .to_string();
    let state = params
        .get("state")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "回调链接中缺少 state 参数".to_string())?;

    if state != expected_state {
        return Err("回调 state 校验失败，请确认粘贴的是当前登录会话链接".to_string());
    }

    let mut guard = OAUTH_STATE.lock().unwrap();
    let current = guard
        .as_mut()
        .ok_or_else(|| OAUTH_SESSION_MISSING.to_string())?;
    if current.login_id != login_id {
        return Err("OAuth loginId 不匹配".to_string());
    }
    current.code = Some(code);
    persist_state_to_disk(Some(current));

    logger::log_info(&format!(
        "Codex OAuth 已接收手动回调链接: login_id={}",
        login_id
    ));
    Ok(())
}

pub fn restore_pending_oauth_listener(app_handle: AppHandle) {
    hydrate_oauth_state_if_missing();
    let state = {
        let guard = OAUTH_STATE.lock().unwrap();
        guard.as_ref().cloned()
    };
    if let Some(pending) = state.as_ref() {
        ensure_callback_listener_for_state(&app_handle, pending);
    }
}

pub fn is_jwt_token_expired(token: &str) -> bool {
    let Some(exp) = jwt_token_expiration_timestamp(token) else {
        return true;
    };

    let now = chrono::Utc::now().timestamp();
    exp < now + TOKEN_REFRESH_SKEW_SECONDS
}

pub fn is_id_token_expired(id_token: &str) -> bool {
    is_jwt_token_expired(id_token.trim())
}

pub fn is_id_token_refresh_due(id_token: &str) -> bool {
    let Some(exp) = jwt_token_expiration_timestamp(id_token.trim()) else {
        return true;
    };

    exp <= chrono::Utc::now().timestamp() + ID_TOKEN_REFRESH_LEAD_SECONDS
}

pub fn jwt_token_expiration_timestamp(token: &str) -> Option<i64> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }

    let payload_base64 = parts[1];
    let payload_bytes = match URL_SAFE_NO_PAD.decode(payload_base64) {
        Ok(bytes) => bytes,
        Err(_) => return None,
    };

    let payload_str = match String::from_utf8(payload_bytes) {
        Ok(s) => s,
        Err(_) => return None,
    };

    let payload: serde_json::Value = match serde_json::from_str(&payload_str) {
        Ok(v) => v,
        Err(_) => return None,
    };

    payload.get("exp").and_then(|e| e.as_i64())
}

pub fn is_token_expired(access_token: &str) -> bool {
    let token = access_token.trim();
    if token.is_empty() {
        return true;
    }

    // Some short-lived Codex credentials are opaque ChatGPT access tokens
    // (`at-...`) rather than JWTs. They do not carry a local `exp` claim, so
    // treating them as expired makes Cockpit immediately force an OAuth refresh
    // and reject access-token-only imports. Let the first real upstream request
    // decide whether the opaque token is still accepted; 401 handling will mark
    // it invalid when it actually dies. Other malformed/non-JWT values still
    // fail closed instead of being treated as valid.
    if token.split('.').count() != 3 {
        return !token.starts_with("at-");
    }

    is_jwt_token_expired(token)
}

pub(crate) fn has_access_token_validity_margin(access_token: &str, now: i64) -> bool {
    jwt_token_expiration_timestamp(access_token.trim()).is_some_and(|expiry| expiry > now + 30)
}

pub(crate) fn is_access_token_usable_for_client(access_token: &str) -> bool {
    has_access_token_validity_margin(access_token, chrono::Utc::now().timestamp())
        || (!is_token_expired(access_token) && access_token.trim().starts_with("at-"))
}

pub async fn refresh_access_token(refresh_token: &str) -> Result<CodexTokens, String> {
    refresh_access_token_with_fallback(refresh_token, None).await
}

fn resolve_refreshed_id_token(
    token_response: &serde_json::Value,
    current_id_token: Option<&str>,
) -> Result<String, String> {
    if let Some(id_token) = token_response
        .get("id_token")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if !is_id_token_expired(id_token) {
            return Ok(id_token.to_string());
        }
    }

    if let Some(id_token) = current_id_token
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // OAuth refresh responses are allowed to omit id_token. Keep the old
        // value long enough to persist a possibly rotated refresh_token. The
        // client-runtime preparation layer validates id_token afterwards and
        // blocks stale auth.json projection when the old value is no longer usable.
        return Ok(id_token.to_string());
    }

    // Codex app-server authentication is based on access_token. Persist the
    // rotated token chain even when the response omits the optional OIDC token;
    // desktop runtime preparation will reject this empty value before launch.
    Ok(String::new())
}

pub async fn refresh_access_token_with_fallback(
    refresh_token: &str,
    current_id_token: Option<&str>,
) -> Result<CodexTokens, String> {
    refresh_access_token_with_account_proxy(refresh_token, current_id_token, None).await
}

pub async fn refresh_access_token_with_account_proxy(
    refresh_token: &str,
    current_id_token: Option<&str>,
    account: Option<&crate::models::codex::CodexAccount>,
) -> Result<CodexTokens, String> {
    refresh_access_token_via(refresh_token, current_id_token, account, None).await
}

/// A refresh-token-only import has no account until the exchange returns.
/// Keep its route alive through the exchange without publishing an OAuth session.
pub(super) async fn refresh_import_token(
    refresh_token: &str,
    binding: Option<&str>,
) -> Result<CodexTokens, String> {
    let Some(binding) = binding else {
        return refresh_access_token(refresh_token).await;
    };
    let route = prepare_proxy(generate_base64url_token(), binding.to_owned()).await?;
    refresh_access_token_via(refresh_token, None, None, Some(&route.request_url)).await
}

async fn refresh_access_token_via(
    refresh_token: &str,
    current_id_token: Option<&str>,
    account: Option<&crate::models::codex::CodexAccount>,
    import_route: Option<&str>,
) -> Result<CodexTokens, String> {
    let refresh_token = refresh_token.trim();
    if refresh_token.is_empty() {
        return Err("Codex 登录授权缺少 refresh_token，无法自动续期，请重新登录。".into());
    }
    use crate::modules::codex_device_restrictions as restrictions;
    if let Some(account) = account {
        restrictions::ensure_allowed(&account.id, restrictions::TOKEN).await?;
    }
    let observation_started = restrictions::now();
    let client = if let Some(account) = account {
        let builder = reqwest::Client::builder()
            .connect_timeout(TOKEN_REFRESH_TIMEOUT)
            .timeout(TOKEN_REFRESH_TIMEOUT);
        crate::modules::codex_proxy_runtime::client_builder(account, builder).await?
            .build()
            .map_err(|e| format!("创建 Token 刷新客户端失败: {}", e))?
    } else {
        login_http_client(import_route)?
    };

    logger::log_info("Codex Token 刷新中...");

    let response = apply_codex_auth_identity_headers(client.post(TOKEN_ENDPOINT))
        .json(&serde_json::json!({
            "client_id": CLIENT_ID,
            "grant_type": "refresh_token",
            "refresh_token": refresh_token,
        }))
        .send()
        .await
        .map_err(|e| super::oauth::format_refresh_transport_error("Token 刷新请求失败", e))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| super::oauth::format_refresh_transport_error("读取响应失败", e))?;

    if !status.is_success() {
        if restrictions::explicit_message(&body) {
            if let Some(account) = account {
                restrictions::observe_account(account, restrictions::TOKEN, "token_response", observation_started, true).await;
            }
            return Err(restrictions::paused_message());
        }
        let error_code = extract_token_error_code(&body);
        let response_summary = serde_json::from_str::<serde_json::Value>(&body)
            .map(|value| crate::modules::codex_auth_diagnostic::oauth_response_summary(&value))
            .unwrap_or_else(|_| serde_json::json!({"body_type":"non_json"}));
        crate::modules::codex_auth_diagnostic::log_event(
            "oauth_token_refresh_failed",
            serde_json::json!({
                "status": status.as_u16(),
                "error_code": error_code,
                "body_length": body.len(),
                "response": response_summary,
                "refresh_token": crate::modules::codex_auth_diagnostic::token_summary(refresh_token, "refresh_token"),
            }),
        );
        logger::log_error(&format!(
            "Token 刷新失败: status={}, error_code={:?}, body_len={}",
            status,
            error_code,
            body.len()
        ));
        return Err(format_token_refresh_http_error(status, &body));
    }

    logger::log_info("Codex Token 刷新成功");

    let token_response: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 Token 响应失败: {}", e))?;

    let id_token = resolve_refreshed_id_token(&token_response, current_id_token)?;

    let access_token = token_response
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or("响应中缺少 access_token")?
        .to_string();

    let new_refresh_token = token_response
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| Some(refresh_token.to_string()));

    let refreshed_tokens = CodexTokens {
        id_token,
        access_token,
        refresh_token: new_refresh_token,
    };
    crate::modules::codex_auth_diagnostic::log_event(
        "oauth_token_refresh_response",
        serde_json::json!({
            "status": status.as_u16(),
            "body_length": body.len(),
            "response": crate::modules::codex_auth_diagnostic::oauth_response_summary(&token_response),
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&refreshed_tokens),
        }),
    );

    if let Some(account) = account {
        restrictions::observe_account(account, restrictions::TOKEN, "token_response", observation_started, false).await;
    }
    Ok(refreshed_tokens)
}
