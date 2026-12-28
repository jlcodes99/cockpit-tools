use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::models::minimax_code::{MinimaxCodeOAuthCompletePayload, MinimaxCodeOAuthStartResponse};

const ACCOUNT_ORIGIN_CN: &str = "https://account.minimax.cn";
const ACCOUNT_ORIGIN_EN: &str = "https://account.minimax.io";
const AGENT_ORIGIN_CN: &str = "https://agent.minimax.cn";
const AGENT_ORIGIN_CN_V3: &str = "https://code.minimax.cn";
const AGENT_ORIGIN_EN: &str = "https://agent.minimax.io";
const AGENT_ORIGINS_CN: &[&str] = &[AGENT_ORIGIN_CN_V3, AGENT_ORIGIN_CN];
const AGENT_ORIGINS_EN: &[&str] = &[AGENT_ORIGIN_EN];
const MINIMAX_DESKTOP_VERSION: &str = "3.1.27";
const DEVICE_CODE_PATH: &str = "/oauth2/device/code";
const TOKEN_PATH: &str = "/oauth2/token";
const USER_INFO_PATH: &str = "/v1/api/user/info";
const CLIENT_ID: &str = "mcode-public";
const SCOPES: &str = "agent.default";
const AUDIENCE: &str = "agent-backend";
const DEVICE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(5);
const SLOW_DOWN_BACKOFF: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct DeviceAuthorization {
    polling_code: PollingCode,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: Option<String>,
    expires_in: Duration,
    interval: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PollingCode {
    Device(String),
    User,
}

impl PollingCode {
    fn form_field<'a>(&'a self, user_code: &'a str) -> (&'static str, &'a str) {
        match self {
            Self::Device(code) => ("device_code", code),
            Self::User => ("user_code", user_code),
        }
    }
}

#[derive(Clone)]
struct PendingOAuthState {
    login_id: String,
    code_verifier: String,
    region: String,
    authorization: DeviceAuthorization,
    deadline: Instant,
    cancel: CancellationToken,
    polling: bool,
}

lazy_static::lazy_static! {
    static ref PENDING_OAUTH_STATE: Arc<Mutex<Option<PendingOAuthState>>> = Arc::new(Mutex::new(None));
}

/// Convert a server-provided `expires_in` (seconds) into an epoch-milliseconds
/// expiry. MiniMax's local `auth.json` stores `expiresAtMs`, so `expires_at` in the
/// account model is kept in milliseconds for consistency (see `workbuddy_oauth`).
pub fn expires_at_from_expires_in(expires_in: i64) -> i64 {
    chrono::Utc::now().timestamp_millis() + expires_in.saturating_mul(1000)
}

pub fn resolve_account_origin(region: &str) -> &'static str {
    if region == "en" { ACCOUNT_ORIGIN_EN } else { ACCOUNT_ORIGIN_CN }
}
pub fn resolve_agent_origin(region: &str) -> &'static str {
    if region == "en" { AGENT_ORIGIN_EN } else { AGENT_ORIGIN_CN }
}

pub(crate) fn resolve_agent_origins(region: &str) -> &'static [&'static str] {
    if region == "en" { AGENT_ORIGINS_EN } else { AGENT_ORIGINS_CN }
}

// A missing endpoint is unambiguous. A lost response or a server error
// may follow a successful claim, so never replay that POST on another host.
fn try_next_checkin_origin(is_post: bool, status: Option<u16>) -> bool {
    match status {
        Some(404) => true,
        None | Some(500..=599) => !is_post,
        _ => false,
    }
}

pub(crate) async fn request_signed_json(
    client: &reqwest::Client,
    access_token: &str,
    region: &str,
    account_id: &str,
    real_user_id: Option<&str>,
    path: &str,
    extra_query: &[(&str, String)],
    is_post: bool,
) -> Result<Value, String> {
    let signed = build_signed_params(path, extra_query, account_id, real_user_id, is_post);
    let mut last_network_error = None;
    let mut last_server_status = None;

    for origin in resolve_agent_origins(region) {
        let url = format!("{origin}{}", signed.path_with_query);
        let request = if is_post {
            client.post(&url).json(&serde_json::json!({}))
        } else {
            client.get(&url)
        };
        let response = request
            .bearer_auth(access_token)
            .header("accept", "application/json")
            .header("x-timestamp", signed.timestamp.to_string())
            .header("x-signature", &signed.signature)
            .header("yy", &signed.yy)
            .send()
            .await;

        match response {
            Ok(response) if try_next_checkin_origin(is_post, Some(response.status().as_u16())) => {
                last_server_status = Some(response.status().as_u16());
            }
            Ok(response) if !response.status().is_success() => {
                return Err(format!("HTTP {}", response.status().as_u16()));
            }
            Ok(response) => {
                return response.json::<Value>().await.map_err(|error| format!("解析签到响应失败: {}", error.without_url()));
            }
            Err(error) if !try_next_checkin_origin(is_post, None) => return Err(error.without_url().to_string()),
            Err(error) => last_network_error = Some(error.without_url().to_string()),
        }
    }

    if let Some(status) = last_server_status {
        return Err(format!("HTTP {status}"));
    }
    Err(last_network_error.unwrap_or_else(|| "MiniMax 签到请求失败".to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SignedParams {
    path_with_query: String,
    timestamp: i64,
    signature: String,
    yy: String,
}

fn build_signed_params(
    path: &str,
    extra_query: &[(&str, String)],
    account_id: &str,
    real_user_id: Option<&str>,
    is_post: bool,
) -> SignedParams {
    let timestamp = chrono::Utc::now().timestamp();
    let timezone_offset = -(chrono::Local::now().offset().local_minus_utc() / 60);
    build_signed_params_at(path, extra_query, account_id, real_user_id, is_post, timestamp, timezone_offset)
}

fn build_signed_params_at(
    path: &str,
    extra_query: &[(&str, String)],
    account_id: &str,
    real_user_id: Option<&str>,
    is_post: bool,
    timestamp: i64,
    timezone_offset: i32,
) -> SignedParams {
    let os_name = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let mut params = vec![
        ("device_platform", "web".to_string()),
        ("biz_id", "3".to_string()),
        ("app_id", "3001".to_string()),
        ("version_code", "22201".to_string()),
        ("unix", timestamp.to_string()),
        ("timezone_offset", timezone_offset.to_string()),
        ("is_desktop", "1".to_string()),
        ("desktop_version", MINIMAX_DESKTOP_VERSION.to_string()),
        ("sys_language", "zh".to_string()),
        ("lang", "zh".to_string()),
        ("device_id", device_id_for(account_id)),
        ("os_name", os_name.to_string()),
        ("browser_name", "Chrome".to_string()),
        ("user_id", real_user_id.filter(|value| !value.is_empty()).unwrap_or("0").to_string()),
        ("screen_width", "1920".to_string()),
        ("screen_height", "1080".to_string()),
    ];
    params.extend(extra_query.iter().map(|(key, value)| (*key, value.clone())));
    params.push(("client", "desktop".to_string()));

    let query = params.iter()
        .map(|(key, value)| format!("{}={}", encode_query_component(key), encode_query_component(value)))
        .collect::<Vec<_>>()
        .join("&");
    let path_with_query = if path.contains('?') { format!("{path}&{query}") } else { format!("{path}?{query}") };
    let (signature, yy) = sign_payload(&path_with_query, timestamp, is_post);

    SignedParams { path_with_query, timestamp, signature, yy }
}

fn sign_payload(path_with_query: &str, timestamp: i64, is_post: bool) -> (String, String) {
    let body = if is_post { "{}" } else { "" };
    let signature = md5_hex(&format!("{timestamp}I*7Cf%WZ#S&%1RlZJ&C2{body}"));
    let yy = md5_hex(&format!("{}_{}{}ooui", encode_uri_component(path_with_query), "{}", md5_hex(&timestamp.to_string())));
    (signature, yy)
}

fn md5_hex(value: &str) -> String {
    format!("{:x}", md5::compute(value.as_bytes()))
}

fn device_id_for(account_id: &str) -> String {
    let digest = md5::compute(account_id.as_bytes());
    let bytes = digest.0;
    let value = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    format!("{:08}", 10_000_000 + value % 90_000_000)
}

fn encode_uri_component(value: &str) -> String {
    value.chars().map(|character| match character {
        'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')' => character.to_string(),
        _ => {
            let mut bytes = [0; 4];
            character.encode_utf8(&mut bytes).bytes().map(|byte| format!("%{byte:02X}")).collect()
        }
    }).collect()
}

fn encode_query_component(value: &str) -> String {
    value.chars().map(|character| match character {
        'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '*' => character.to_string(),
        ' ' => "+".to_string(),
        _ => {
            let mut bytes = [0; 4];
            character.encode_utf8(&mut bytes).bytes().map(|byte| format!("%{byte:02X}")).collect()
        }
    }).collect()
}

pub(crate) fn build_client() -> Result<reqwest::Client, String> {
    crate::utils::http::account_proxy_builder()
        .user_agent("MiniMax Code")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))
}

fn generate_login_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..16).map(|_| rng.gen::<u8>()).collect();
    format!("mmc_{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

fn base64_url_safe_no_pad(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn generate_code_verifier() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..32).map(|_| rng.gen::<u8>()).collect();
    base64_url_safe_no_pad(&bytes)
}

fn generate_code_challenge(verifier: &str) -> String {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub fn clear_pending_oauth_login(login_id: &str) -> Result<(), String> {
    cancel_login(Some(login_id))
}

fn parse_device_authorization(body: &Value, now_ms: i64) -> Result<DeviceAuthorization, String> {
    let field = |name: &str| {
        body.get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let user_code = field("user_code").ok_or("device/code 响应缺少 user_code")?;
    let account_expiry = body.get("expired_in").and_then(Value::as_i64).filter(|value| *value > 0);
    let polling_code = match field("device_code") {
        Some(code) => PollingCode::Device(code),
        None if account_expiry.is_some() => PollingCode::User,
        None => return Err("device/code 响应缺少授权凭据".into()),
    };
    let verification_uri = field("verification_uri")
        .or_else(|| field("verification_url"))
        .ok_or("device/code 响应缺少 verification_uri")?;
    let uses_user_code = polling_code == PollingCode::User;
    let verification_uri_complete = field("verification_uri_complete")
        .or_else(|| uses_user_code.then(|| verification_uri.clone()));
    let expires_in_ms = body.get("expires_in").and_then(Value::as_i64)
        .filter(|value| *value > 0)
        .map(|seconds| seconds.saturating_mul(1000))
        .or_else(|| account_expiry.map(|expiry| {
            if expiry >= 1_000_000_000_000 {
                expiry.saturating_sub(now_ms)
            } else {
                expiry.saturating_mul(1000)
            }
        }))
        .filter(|value| *value > 0)
        .ok_or("device/code 响应中的授权有效期无效或已过期")?;
    let interval = body.get("interval").and_then(Value::as_u64)
        .filter(|value| *value > 0)
        .map(|value| if uses_user_code { Duration::from_millis(value) } else { Duration::from_secs(value) })
        .unwrap_or(DEFAULT_POLL_INTERVAL);
    Ok(DeviceAuthorization {
        polling_code,
        user_code,
        verification_uri,
        verification_uri_complete,
        expires_in: Duration::from_millis(expires_in_ms as u64),
        interval,
    })
}

impl PendingOAuthState {
    fn response(&self) -> MinimaxCodeOAuthStartResponse {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        MinimaxCodeOAuthStartResponse {
            login_id: self.login_id.clone(),
            verification_uri: self.authorization.verification_uri.clone(),
            verification_uri_complete: self.authorization.verification_uri_complete.clone(),
            user_code: self.authorization.user_code.clone(),
            expires_in: duration_seconds_rounded_up(remaining),
            interval_seconds: duration_seconds_rounded_up(self.authorization.interval),
        }
    }
}

fn duration_seconds_rounded_up(duration: Duration) -> u64 {
    duration.as_secs().saturating_add(u64::from(duration.subsec_nanos() != 0))
}

/// Step 1: request a device code + user code.
pub async fn start_login(region: &str) -> Result<MinimaxCodeOAuthStartResponse, String> {
    let client = build_client()?;
    let origin = resolve_account_origin(region);
    let url = format!("{origin}{DEVICE_CODE_PATH}");

    let code_verifier = generate_code_verifier();
    let code_challenge = generate_code_challenge(&code_verifier);

    let body = client
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .form(&[
            ("client_id", CLIENT_ID),
            ("scope", SCOPES),
            ("audience", AUDIENCE),
            ("code_challenge", &code_challenge),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .map_err(|e| format!("请求 device/code 失败: {e}"))?
        .json::<Value>()
        .await
        .map_err(|e| format!("解析 device/code 响应失败: {e}"))?;

    let authorization = parse_device_authorization(&body, chrono::Utc::now().timestamp_millis())?;
    let deadline = Instant::now()
        .checked_add(authorization.expires_in)
        .ok_or("device/code 响应中的授权有效期无效")?;
    let state = PendingOAuthState {
        login_id: generate_login_id(),
        code_verifier,
        region: region.to_string(),
        authorization,
        deadline,
        cancel: CancellationToken::new(),
        polling: false,
    };
    let response = state.response();
    let mut pending = PENDING_OAUTH_STATE.lock().map_err(|_| "获取锁失败".to_string())?;
    if let Some(previous) = pending.replace(state) {
        previous.cancel.cancel();
    }
    Ok(response)
}

#[derive(Debug, PartialEq, Eq)]
enum TokenPoll {
    Waiting,
    SlowDown,
    Granted,
}

fn classify_poll(status: reqwest::StatusCode, body: &Value) -> Result<TokenPoll, String> {
    let outcome = if status.is_success() {
        body.get("status").and_then(Value::as_str)
            .or_else(|| body.get("error").and_then(Value::as_str))
    } else {
        body.get("error").and_then(Value::as_str)
    };
    match outcome {
        Some("pending" | "authorization_pending") => Ok(TokenPoll::Waiting),
        Some("slow_down") => Ok(TokenPoll::SlowDown),
        Some("denied" | "access_denied") => Err("OAuth 失败 (access_denied)".into()),
        Some("expired" | "expired_token") => Err("OAuth 失败 (expired_token)".into()),
        _ if status.is_success() && body.get("access_token").and_then(Value::as_str).is_some() => Ok(TokenPoll::Granted),
        Some(error) => Err(format!("OAuth 失败 ({error})")),
        None if status.is_success() => Err("token 响应缺少 access_token".into()),
        None => Err(format!("OAuth 请求失败 ({status})")),
    }
}

async fn poll_token(client: &reqwest::Client, state: &PendingOAuthState) -> Result<Value, String> {
    let origin = resolve_account_origin(&state.region);
    let url = format!("{origin}{TOKEN_PATH}");
    let authorization = &state.authorization;
    let mut interval = authorization.interval;
    loop {
        let response = client
            .post(&url)
            .form(&[
                ("grant_type", DEVICE_GRANT_TYPE),
                authorization.polling_code.form_field(&authorization.user_code),
                ("client_id", CLIENT_ID),
                ("code_verifier", state.code_verifier.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("请求 token 失败: {e}"))?;
        let status = response.status();
        let body = response.json::<Value>().await
            .map_err(|e| format!("解析 token 响应失败: {e}"))?;
        match classify_poll(status, &body)? {
            TokenPoll::Waiting => {}
            TokenPoll::SlowDown => interval = interval.saturating_add(SLOW_DOWN_BACKOFF),
            TokenPoll::Granted => return Ok(body),
        }
        tokio::time::sleep_until(
            Instant::now().checked_add(interval).map_or(state.deadline, |next| next.min(state.deadline))
        ).await;
    }
}

struct CompletionGuard<'a>(&'a str);

impl Drop for CompletionGuard<'_> {
    fn drop(&mut self) {
        let _ = clear_pending_oauth_login(self.0);
    }
}

/// Complete one pending authorization, including identity validation.
pub async fn complete_login(login_id: &str) -> Result<MinimaxCodeOAuthCompletePayload, String> {
    let client = build_client()?;
    let state = {
        let mut pending = PENDING_OAUTH_STATE.lock().map_err(|_| "获取锁失败".to_string())?;
        let state = pending.as_mut().filter(|s| s.login_id == login_id)
            .ok_or("没有匹配的登录请求")?;
        if state.polling {
            return Err("登录请求已在处理中".into());
        }
        state.polling = true;
        state.clone()
    };
    let _guard = CompletionGuard(login_id);
    tokio::select! {
        biased;
        _ = state.cancel.cancelled() => Err("登录已取消".into()),
        result = async {
            let body = tokio::time::timeout_at(state.deadline, poll_token(&client, &state))
                .await.map_err(|_| "登录超时".to_string())??;
            complete_account(&client, &state.region, body).await
        } => result,
    }
}

async fn complete_account(
    client: &reqwest::Client,
    region: &str,
    body: Value,
) -> Result<MinimaxCodeOAuthCompletePayload, String> {
    let access_token = body.get("access_token").and_then(Value::as_str)
        .ok_or("token 响应缺少 access_token")?.to_string();
    let refresh_token = body.get("refresh_token").and_then(Value::as_str).map(str::to_owned);
    let expires_at = body.get("expires_in").and_then(Value::as_i64).map(expires_at_from_expires_in);
    let token_type = body.get("token_type").and_then(Value::as_str).map(str::to_owned);

    let (uid, nickname, email_raw) = fetch_user_info(client, &access_token, region).await?;
    let email = resolve_display_name(&email_raw, nickname.as_deref(), uid.as_deref());
    if email.trim().is_empty() {
        return Err("获取 MiniMax Code 账号信息失败：未返回 uid 或邮箱".into());
    }
    let quota_result = fetch_usage_snapshot(client, &access_token, region).await;
    let status_reason = quota_result.as_ref().err().cloned();
    let quota_raw = quota_result.ok();
    Ok(MinimaxCodeOAuthCompletePayload {
        email,
        id: None,
        uid,
        nickname,
        access_token,
        refresh_token,
        token_type,
        expires_at,
        region: Some(region.to_string()),
        auth_file: None,
        quota_raw,
        auth_raw: None,
        profile_raw: None,
        status: Some(if status_reason.is_some() { "quota_error" } else { "normal" }.into()),
        status_reason,
    })
}

pub fn cancel_login(login_id: Option<&str>) -> Result<(), String> {
    let mut pending = PENDING_OAUTH_STATE.lock().map_err(|_| "获取锁失败".to_string())?;
    if pending.as_ref().is_some_and(|state| login_id.is_none() || login_id == Some(state.login_id.as_str())) {
        if let Some(state) = pending.take() {
            state.cancel.cancel();
        }
    }
    Ok(())
}

pub fn peek_pending_login() -> Option<MinimaxCodeOAuthStartResponse> {
    let pending = PENDING_OAUTH_STATE.lock().ok()?;
    let state = pending.as_ref()?;
    (Instant::now() < state.deadline).then(|| state.response())
}

pub async fn fetch_user_info(
    client: &reqwest::Client,
    access_token: &str,
    region: &str,
) -> Result<(Option<String>, Option<String>, String), String> {
    let origin = resolve_agent_origin(region);
    // These query params are mandatory. Without them the endpoint answers
    // `HTTP 400` with a body carrying no `error` field, which surfaced as the
    // useless "HTTP 400 Bad Request: 400 Bad Request" and broke every OAuth
    // login. Shape taken from the official client's `fetchIdentity`, and
    // cross-checked against a working independent implementation.
    let url = user_info_url(
        &origin,
        chrono::Utc::now().timestamp(),
        -(chrono::Local::now().offset().local_minus_utc() / 60),
    );
    let response = client
        .get(&url)
        .bearer_auth(access_token)
        .header("accept", "application/json")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .send()
        .await
        .map_err(|e| format!("请求 user/info 失败: {e}"))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|e| format!("解析 user/info 响应失败: {e}"))?;
    reject_api_error_envelope(status, &body, "查询 user/info")?;

    parse_user_info_body(&body)
}

/// Query string `/v1/api/user/info` requires. Built as a function so the shape
/// is pinned by a test rather than only by whatever the server currently wants.
fn user_info_url(origin: &str, unix: i64, timezone_offset: i32) -> String {
    format!(
        "{origin}{USER_INFO_PATH}?device_platform=mcode&biz_id=3&app_id=3001&version_code=22201&unix={unix}&timezone_offset={timezone_offset}"
    )
}

/// Extract the identity from a `/v1/api/user/info` body.
///
/// The profile is nested under `data.userInfo`; the official client falls back
/// to `data.user_info`, then `body.userInfo`. Reading the fields straight off
/// `data` (as this used to) always produced an empty identity, which the caller
/// reported as "未返回 uid 或邮箱" and broke the whole OAuth login.
fn parse_user_info_body(
    body: &Value,
) -> Result<(Option<String>, Option<String>, String), String> {
    let user = body
        .get("data")
        .and_then(|data| data.get("userInfo").or_else(|| data.get("user_info")))
        .or_else(|| body.get("userInfo"))
        .or_else(|| body.get("user_info"))
        .cloned()
        .unwrap_or(Value::Null);

    let uid = first_non_empty_str(&user, &["realUserID", "real_user_id", "userID", "user_id"]);
    // `subUserName` is the account's actual login name; `userName` is a generated
    // display name like "MiniMax670583". Prefer the real one for the card.
    let nickname = first_non_empty_str(
        &user,
        &["subUserName", "sub_user_name", "userName", "user_name", "name"],
    );
    let email = first_non_empty_str(&user, &["email", "userMail", "user_email", "userEmail"]);
    Ok((uid, nickname, email.unwrap_or_default()))
}

/// Pull a human-readable reason out of an error body.
///
/// The endpoints use several shapes for the same thing, and some carry the reason
/// nested inside an object or under a different key. Falling back to the bare
/// HTTP status (as this did) turns a diagnosable failure into
/// "HTTP 400 Bad Request: 400 Bad Request".
fn error_detail(body: &Value) -> Option<String> {
    let candidates = [
        body.get("error").and_then(|v| v.as_str()).map(str::to_string),
        body.get("error")
            .and_then(|v| v.get("message"))
            .and_then(|v| v.as_str())
            .map(str::to_string),
        body.get("error_description").and_then(|v| v.as_str()).map(str::to_string),
        body.get("message").and_then(|v| v.as_str()).map(str::to_string),
        body.get("status_msg").and_then(|v| v.as_str()).map(str::to_string),
        body.get("statusInfo")
            .and_then(|v| v.get("message").or_else(|| v.get("status_msg")))
            .and_then(|v| v.as_str())
            .map(str::to_string),
        body.get("base_resp")
            .and_then(|v| v.get("status_msg"))
            .and_then(|v| v.as_str())
            .map(str::to_string),
    ];
    let mut parts: Vec<String> = Vec::new();
    for candidate in candidates.into_iter().flatten() {
        let trimmed = candidate.trim().to_string();
        if !trimmed.is_empty() && !parts.contains(&trimmed) {
            parts.push(trimmed);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" / "))
    }
}

/// Pick the value shown on the account card: real email, else the username, else
/// the raw id.
///
/// `/v1/api/user/info` usually returns no email address, so falling straight
/// through to the numeric `realUserID` put strings like "570025187764355072" on
/// the card. The username is a far better label; the raw id is a last resort.
pub(crate) fn resolve_display_name(email: &str, nickname: Option<&str>, uid: Option<&str>) -> String {
    if !email.trim().is_empty() {
        return email.trim().to_string();
    }
    if let Some(nickname) = nickname.map(str::trim).filter(|n| !n.is_empty()) {
        return nickname.to_string();
    }
    uid.map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// First non-blank string among `keys`, matching the client's `field()` helper.
fn first_non_empty_str(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value.get(*key).and_then(Value::as_str).map(str::trim)
            .filter(|value| !value.is_empty()).map(str::to_owned)
    })
}

pub async fn fetch_credit_details(
    client: &reqwest::Client,
    access_token: &str,
    region: &str,
) -> Result<Value, String> {
    let origin = resolve_agent_origin(region);
    let tz = crate::modules::minimax_code_api::iana_timezone();
    let url = format!("{origin}/minimax-cloud/api/v1/credit/details?timezone_id={tz}");
    let response = client
        .get(&url)
        .query(&[("page_number", "1"), ("page_size", "20"), ("include_expired", "true")])
        .bearer_auth(access_token)
        .header("accept", "application/json")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .send()
        .await
        .map_err(|e| format!("请求 credit/details 失败: {e}"))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|e| format!("解析 credit/details 响应失败: {e}"))?;
    reject_quota_error_envelope(status, &body)?;
    Ok(body)
}

/// The desktop displays membership balances, not the sum of a paginated credit ledger.
pub async fn fetch_usage_snapshot(client: &reqwest::Client, access_token: &str, region: &str) -> Result<Value, String> {
    let origin = resolve_agent_origin(region);
    async fn post(client: &reqwest::Client, token: &str, url: String, body: Value) -> Result<Value, String> {
        let response = client.post(&url).bearer_auth(token).json(&body).send().await
            .map_err(|error| format!("MiniMax 资源查询失败: {error}"))?;
        let status = response.status();
        let value: Value = response.json().await.map_err(|error| error.to_string())?;
        reject_api_error_envelope(status, &value, "查询 MiniMax 套餐与积分")?;
        Ok(value)
    }
    let extra = post(client, access_token, format!("{origin}/matrix/api/v1/user/get_user_extra_info"), serde_json::json!({})).await?;
    let personal = extra.get("workspaces").and_then(Value::as_array)
        .and_then(|items| items.iter().find(|item| item["workspace_type"] == 0));
    let workspace_id = personal.and_then(|workspace| workspace.get("workspace_id"));
    let body = workspace_id.map(|id| serde_json::json!({"workspace_id":id})).unwrap_or_else(|| serde_json::json!({}));
    let membership = post(client, access_token, format!("{origin}/matrix/api/v1/commerce/get_membership_info"), body).await?;
    if membership.get("subscription_type").is_none() && membership.get("op_credit_summary").is_none()
        && membership.get("opcredit_balance").is_none() {
        return Err("MiniMax 套餐响应缺少套餐或积分字段".into());
    }
    Ok(serde_json::json!({"membership":membership,"workspace":personal}))
}

/// Reject every shape the MiniMax cloud API uses to report failure.
///
/// These endpoints answer 401 with a JSON body
/// (`{"error":"invalid access token"}`), so checking only that the body parsed
/// would store the error envelope as if it were data and hide the real cause.
fn reject_api_error_envelope(
    status: reqwest::StatusCode,
    body: &Value,
    endpoint: &str,
) -> Result<(), String> {
    if !status.is_success() {
        let detail = error_detail(body).unwrap_or_else(|| status.to_string());
        return Err(format!("{endpoint} 失败 (HTTP {status}: {detail})"));
    }
    if let Some(err) = body.get("error").and_then(|v| v.as_str()) {
        return Err(format!("{endpoint} 失败 ({err})"));
    }
    for (envelope_key, code_key, msg_key) in [
        ("base_resp", "status_code", "status_msg"),
        ("statusInfo", "code", "message"),
    ] {
        let Some(envelope) = body.get(envelope_key) else {
            continue;
        };
        let Some(code) = envelope.get(code_key).and_then(Value::as_i64) else {
            continue;
        };
        if code != 0 {
            let msg = envelope.get(msg_key).and_then(|v| v.as_str()).unwrap_or("");
            return Err(format!(
                "{endpoint} 失败 ({envelope_key} {code_key}={code}: {msg})"
            ));
        }
    }
    Ok(())
}

fn reject_quota_error_envelope(status: reqwest::StatusCode, body: &Value) -> Result<(), String> {
    reject_api_error_envelope(status, body, "查询 credit/details")
}

/// Build a payload from a manually-pasted access token.
pub async fn build_payload_from_token(access_token: &str, region: Option<&str>) -> Result<MinimaxCodeOAuthCompletePayload, String> {
    let client = build_client()?;
    let region = region.unwrap_or("cn").to_string();
    let (uid, nickname, email_raw) = fetch_user_info(&client, access_token, &region).await?;
    let email = resolve_display_name(&email_raw, nickname.as_deref(), uid.as_deref());
    if email.trim().is_empty() {
        return Err("获取 MiniMax Code 账号信息失败：未返回 uid 或邮箱".to_string());
    }
    let quota_result = fetch_usage_snapshot(&client, access_token, &region).await;
    let status_reason = quota_result.as_ref().err().cloned();
    let quota_raw = quota_result.ok();
    Ok(MinimaxCodeOAuthCompletePayload {
        email,
        id: None,
        uid, nickname,
        access_token: access_token.to_string(),
        refresh_token: None,
        token_type: Some("Bearer".to_string()),
        expires_at: None,
        region: Some(region),
        auth_file: None,
        quota_raw, auth_raw: None, profile_raw: None,
        status: Some(if status_reason.is_some() { "quota_error" } else { "normal" }.into()),
        status_reason,
    })
}

/// Refresh an access token using the refresh token.
pub async fn refresh_token(
    refresh_token: &str,
    region: &str,
) -> Result<Value, String> {
    let client = build_client()?;
    let origin = resolve_account_origin(region);
    let url = format!("{origin}{TOKEN_PATH}");
    let body: Value = client
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", CLIENT_ID),
            ("scope", SCOPES),
            ("audience", AUDIENCE),
        ])
        .send()
        .await
        .map_err(|e| format!("刷新 token 失败: {e}"))?
        .json()
        .await
        .map_err(|e| format!("解析刷新响应失败: {e}"))?;
    if let Some(err) = body.get("error").and_then(|v| v.as_str()) {
        return Err(format!("刷新 token 失败 ({err})"));
    }
    Ok(body)
}

/// Build a payload from the MiniMax client's local `auth.json` (used by local import).
pub fn payload_from_local_record(id: &str, region: &str, rec: &Value, auth_file: &str) -> MinimaxCodeOAuthCompletePayload {
    let access = rec.get("accessToken").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let refresh = rec.get("refreshToken").and_then(|v| v.as_str()).map(|s| s.to_string());
    let token_type = rec.get("tokenType").and_then(|v| v.as_str()).map(|s| s.to_string());
    let expires_at = rec.get("expiresAtMs").and_then(|v| v.as_i64());
    let id_prefix: String = id.chars().take(12).collect();
    MinimaxCodeOAuthCompletePayload {
        // The record key's account component is `base64url(sha256("<dataDir>/auth\0mcode-public"))`
        // — a stable per-data-dir identifier, so use it as the identity seed.
        email: format!("MiniMax Code 本机账号 ({id_prefix})"),
        id: Some(id.to_string()),
        uid: None,
        nickname: None,
        access_token: access,
        refresh_token: refresh,
        token_type,
        expires_at,
        region: Some(region.to_string()),
        auth_file: Some(auth_file.to_string()),
        quota_raw: None,
        auth_raw: Some(rec.clone()),
        profile_raw: None,
        status: Some("normal".to_string()),
        status_reason: None,
    }
}

#[cfg(test)]
mod platform_authorization_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_device_code_and_seconds() {
        let auth = parse_device_authorization(&json!({
            "device_code": "device",
            "user_code": "user",
            "verification_uri": "https://example.com/verify",
            "expires_in": 900,
            "interval": 8
        }), 0).unwrap();
        assert_eq!(auth.polling_code.form_field(&auth.user_code), ("device_code", "device"));
        assert_eq!(auth.interval, Duration::from_secs(8));
        assert_eq!(auth.expires_in, Duration::from_secs(900));
    }

    #[test]
    fn parses_user_code_and_milliseconds_or_relative_expiry() {
        let now = 1_790_000_000_000;
        for expiry in [now + 90_000, 90] {
            let auth = parse_device_authorization(&json!({
                "user_code": "user",
                "verification_url": "https://example.com/verify",
                "expired_in": expiry,
                "interval": 1500
            }), now).unwrap();
            assert_eq!(auth.polling_code.form_field(&auth.user_code), ("user_code", "user"));
            assert_eq!(auth.interval, Duration::from_millis(1500));
            assert_eq!(auth.expires_in, Duration::from_secs(90));
            assert_eq!(auth.verification_uri_complete.as_deref(), Some("https://example.com/verify"));
        }
        assert!(parse_device_authorization(&json!({
            "user_code": "user",
            "verification_url": "https://example.com/verify",
            "expired_in": now - 1
        }), now).is_err());
    }

    #[test]
    fn recognizes_both_poll_contracts_and_rejects_terminal_responses() {
        use reqwest::StatusCode;
        assert_eq!(classify_poll(StatusCode::OK, &json!({"status":"pending"})), Ok(TokenPoll::Waiting));
        assert_eq!(classify_poll(StatusCode::BAD_REQUEST, &json!({"error":"authorization_pending"})), Ok(TokenPoll::Waiting));
        assert_eq!(classify_poll(StatusCode::OK, &json!({"status":"slow_down"})), Ok(TokenPoll::SlowDown));
        assert_eq!(classify_poll(StatusCode::BAD_REQUEST, &json!({"error":"slow_down"})), Ok(TokenPoll::SlowDown));
        for status in ["denied", "expired"] {
            assert!(classify_poll(StatusCode::OK, &json!({"status":status})).is_err());
        }
        assert_eq!(classify_poll(StatusCode::OK, &json!({"access_token":"test"})), Ok(TokenPoll::Granted));
        assert!(classify_poll(StatusCode::UNAUTHORIZED, &json!({"access_token":"test"})).is_err());
    }
}

#[cfg(test)]
mod signed_request_tests {
    use super::{
        build_signed_params_at, device_id_for, encode_uri_component, resolve_agent_origins,
        sign_payload,
    };

    #[test]
    fn desktop_signature_matches_the_published_vector() {
        let path = "/minimax-cloud/api/v1/signin/claim?device_platform=web&timezone_id=Asia%2FShanghai&client=desktop";
        let timestamp = 1_797_475_546;

        let (post_signature, yy) = sign_payload(path, timestamp, true);
        assert_eq!(post_signature, "9f67a41b64ec0daf8e302c6b19941ace");
        assert_eq!(yy, "75f8670810a4b9095cfb4ff18c4e7eb7");
        assert_eq!(
            sign_payload(path, timestamp, false).0,
            "827d9cfed14892e03dad61a98f6d5ad4"
        );
        assert_eq!(
            encode_uri_component(path),
            "%2Fminimax-cloud%2Fapi%2Fv1%2Fsignin%2Fclaim%3Fdevice_platform%3Dweb%26timezone_id%3DAsia%252FShanghai%26client%3Ddesktop"
        );
    }

    #[test]
    fn signed_query_has_required_client_and_account_fields() {
        let signed = build_signed_params_at(
            "/minimax-cloud/api/v1/signin/status",
            &[("timezone_id", "Asia/Shanghai".to_string())],
            "account-a",
            Some("real-user-123"),
            true,
            1_797_475_546,
            -480,
        );

        for parameter in [
            "device_platform=web",
            "biz_id=3",
            "app_id=3001",
            "version_code=22201",
            "timezone_offset=-480",
            "is_desktop=1",
            "desktop_version=3.1.27",
            "device_id=",
            "user_id=real-user-123",
            "timezone_id=Asia%2FShanghai",
            "client=desktop",
        ] {
            assert!(
                signed.path_with_query.contains(parameter),
                "missing {parameter}: {}",
                signed.path_with_query
            );
        }
        assert_eq!(signed.timestamp, 1_797_475_546);
        assert_eq!(signed.signature, "9f67a41b64ec0daf8e302c6b19941ace");
        assert_eq!(device_id_for("account-a"), device_id_for("account-a"));
        assert_ne!(device_id_for("account-a"), device_id_for("account-b"));
    }

    #[test]
    fn ambiguous_claim_is_not_replayed() {
        for status in [None, Some(500), Some(503)] {
            assert!(!super::try_next_checkin_origin(true, status));
            assert!(super::try_next_checkin_origin(false, status));
        }
        assert!(super::try_next_checkin_origin(true, Some(404)));
        assert!(!super::try_next_checkin_origin(false, Some(401)));
    }

    #[test]
    fn domestic_checkin_prefers_v3_origin_and_keeps_legacy_fallback() {
        assert_eq!(
            resolve_agent_origins("cn"),
            &["https://code.minimax.cn", "https://agent.minimax.cn"]
        );
        assert_eq!(resolve_agent_origins("en"), &["https://agent.minimax.io"]);
    }
}
