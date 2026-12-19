use std::{
    sync::{LazyLock, Mutex},
    time::Duration,
};

use regex::Regex;
use reqwest::{
    header::{HeaderMap, HeaderValue},
    Client, RequestBuilder, StatusCode,
};
use serde_json::{json, Value};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::codebuddy_cn_oauth::{
    parse_checkin_status_data, CheckinResponse, CheckinStatusResponse,
};
use crate::models::workbuddy::WorkbuddyOAuthStartResponse;

const ORIGIN: &str = "https://www.workbuddy.ai";
const HOST: &str = "www.workbuddy.ai";
const TIMEOUT: Duration = Duration::from_secs(300);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const START_REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_TRANSIENT_FAILURES: u8 = 3;

struct PendingLogin {
    id: String,
    state: String,
    client: Client,
    deadline: Instant,
    cancel: CancellationToken,
    polling: bool,
}

#[derive(Default)]
struct LoginState {
    generation: u64,
    pending: Option<PendingLogin>,
}

static LOGIN: Mutex<LoginState> = Mutex::new(LoginState {
    generation: 0,
    pending: None,
});

fn client() -> Result<Client, String> {
    client_with_connect_timeout(Duration::from_secs(3))
}

fn client_with_connect_timeout(connect_timeout: Duration) -> Result<Client, String> {
    crate::utils::http::account_proxy_builder()
        .connect_timeout(connect_timeout)
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .map_err(|error| error.to_string())
}

fn anonymous(request: RequestBuilder) -> RequestBuilder {
    request
        .header("X-No-Authorization", "true")
        .header("X-No-User-Id", "true")
        .header("X-No-Enterprise-Id", "true")
        .header("X-No-Department-Info", "true")
}

enum RequestError {
    Transport(reqwest::Error),
    Http(StatusCode),
}

impl RequestError {
    fn transient(&self) -> bool {
        match self {
            Self::Transport(error) => {
                error.is_timeout()
                    || error.is_connect()
                    || (error.status().is_none() && (error.is_request() || error.is_body()))
            }
            Self::Http(status) => matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504),
        }
    }

    fn detail(&self) -> String {
        match self {
            Self::Transport(error) => {
                use std::error::Error;
                let mut detail = error.to_string();
                let mut source = error.source();
                while let Some(cause) = source {
                    detail.push_str(&format!(": {cause}"));
                    source = cause.source();
                }
                detail
            }
            Self::Http(status) => format!("HTTP {status}"),
        }
    }

    fn oauth_message(&self, stage: &str) -> String {
        let detail = self.detail();
        crate::modules::logger::log_warn(&format!("[WorkBuddy AI OAuth] {stage}: {detail}"));
        match self {
            Self::Transport(error) if error.is_timeout() => "WORKBUDDY_AI_NETWORK_TIMEOUT".into(),
            Self::Transport(error)
                if error.is_connect() || error.is_request() || error.is_body() =>
            {
                "WORKBUDDY_AI_NETWORK_CONNECTION".into()
            }
            _ => detail,
        }
    }
}

async fn request_json(request: RequestBuilder) -> Result<(StatusCode, Value), RequestError> {
    let response = request
        .send()
        .await
        .map_err(|error| RequestError::Transport(error.without_url()))?;
    let status = response.status();
    if matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504) {
        return Err(RequestError::Http(status));
    }
    match response.json().await {
        Ok(body) => Ok((status, body)),
        Err(error) if error.is_decode() && !status.is_success() => Err(RequestError::Http(status)),
        Err(error) => Err(RequestError::Transport(error.without_url())),
    }
}

async fn oauth_get(
    request: impl Fn() -> RequestBuilder,
    stage: &str,
) -> Result<(StatusCode, Value), RequestError> {
    for attempt in 1..=MAX_TRANSIENT_FAILURES {
        match request_json(request()).await {
            Ok(response) => return Ok(response),
            Err(error) if error.transient() && attempt < MAX_TRANSIENT_FAILURES => {
                crate::modules::logger::log_warn(&format!(
                    "[WorkBuddy AI OAuth] {stage}, retry {attempt}: {}",
                    error.detail()
                ));
                tokio::time::sleep(POLL_INTERVAL * u32::from(attempt)).await;
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

fn data(status: reqwest::StatusCode, body: &Value) -> Result<&Value, String> {
    let code = body.get("code").and_then(Value::as_i64);
    if status.is_success() && matches!(code, None | Some(0 | 200)) {
        if let Some(value) = body.get("data").filter(|value| value.is_object()) {
            return Ok(value);
        }
    }
    Err(format!(
        "WorkBuddy AI HTTP {status}, code {}",
        code.map_or_else(|| "—".into(), |value| value.to_string())
    ))
}

pub async fn start() -> Result<WorkbuddyOAuthStartResponse, String> {
    let generation = {
        let mut login = LOGIN.lock().map_err(|error| error.to_string())?;
        login.generation += 1;
        login.generation
    };
    let client = client()?;
    let request = || {
        anonymous(
            client
                .post(format!("{ORIGIN}/v2/plugin/auth/state"))
                .query(&[("platform", "workbuddy-ai")])
                .header("X-Domain", HOST)
                .json(&json!({})),
        )
    };
    // Only replay on failure to establish a connection. A read timeout may
    // arrive after the server has already created the authorization state.
    let (status, body) = tokio::time::timeout(START_REQUEST_TIMEOUT, async {
        match request_json(request()).await {
            Err(RequestError::Transport(error)) if error.is_connect() => {
                crate::modules::logger::log_warn(&format!(
                    "[WorkBuddy AI OAuth] auth/state reconnect: {}",
                    RequestError::Transport(error).detail(),
                ));
                request_json(request()).await
            }
            result => result,
        }
    })
    .await
    .map_err(|_| {
        crate::modules::logger::log_warn("[WorkBuddy AI OAuth] auth/state deadline exceeded");
        "WORKBUDDY_AI_NETWORK_TIMEOUT".to_string()
    })?
    .map_err(|error| error.oauth_message("auth/state"))?;
    let payload = data(status, &body)?;
    let state = payload["state"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("WORKBUDDY_AI_MISSING_STATE")?;
    let mut url = Url::parse(
        payload["authUrl"]
            .as_str()
            .ok_or("WORKBUDDY_AI_MISSING_AUTH_URL")?,
    )
    .map_err(|error| error.to_string())?;
    if url.scheme() != "https" || url.host_str() != Some(HOST) {
        return Err("WORKBUDDY_AI_INVALID_AUTH_URL".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    url.query_pairs_mut().append_pair("loginSessionId", &id);
    let mut login = LOGIN.lock().map_err(|error| error.to_string())?;
    if login.generation != generation {
        return Err("WORKBUDDY_AI_LOGIN_CANCELLED".into());
    }
    if let Some(old) = login.pending.replace(PendingLogin {
        id: id.clone(),
        state: state.into(),
        client,
        deadline: Instant::now() + TIMEOUT,
        cancel: CancellationToken::new(),
        polling: false,
    }) {
        old.cancel.cancel();
    }
    Ok(WorkbuddyOAuthStartResponse {
        login_id: id,
        verification_uri: url.to_string(),
        verification_uri_complete: Some(url.to_string()),
        expires_in: TIMEOUT.as_secs(),
        interval_seconds: POLL_INTERVAL.as_secs(),
    })
}

pub fn cancel(id: Option<&str>) -> Result<(), String> {
    let mut login = LOGIN.lock().map_err(|error| error.to_string())?;
    if id.is_none() {
        login.generation += 1;
    }
    let pending = &mut login.pending;
    if pending
        .as_ref()
        .is_some_and(|login| id.is_none_or(|id| id == login.id))
    {
        if let Some(login) = pending.take() {
            login.cancel.cancel();
        }
    }
    Ok(())
}

struct CompletionGuard<'a>(&'a str);
impl Drop for CompletionGuard<'_> {
    fn drop(&mut self) {
        let _ = cancel(Some(self.0));
    }
}

pub async fn complete(id: &str) -> Result<Value, String> {
    let (state, client, deadline, cancel_token) = {
        let mut state = LOGIN.lock().map_err(|error| error.to_string())?;
        let login = state
            .pending
            .as_mut()
            .filter(|login| login.id == id)
            .ok_or("WORKBUDDY_AI_LOGIN_CANCELLED")?;
        if login.polling {
            return Err("WORKBUDDY_AI_LOGIN_IN_PROGRESS".into());
        }
        login.polling = true;
        (
            login.state.clone(),
            login.client.clone(),
            login.deadline,
            login.cancel.clone(),
        )
    };
    let _guard = CompletionGuard(id);
    tokio::select! {
        biased;
        _ = cancel_token.cancelled() => Err("WORKBUDDY_AI_LOGIN_CANCELLED".into()),
        result = tokio::time::timeout_at(deadline, login(&client, &state)) => {
            result.map_err(|_| "WORKBUDDY_AI_LOGIN_TIMEOUT".to_string())?
        }
    }
}

fn domain(auth: &Value) -> &str {
    auth["domain"]
        .as_str()
        .filter(|value| !value.is_empty())
        .unwrap_or(HOST)
}

fn token(auth: &Value) -> Result<&str, String> {
    auth["accessToken"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "WORKBUDDY_AI_MISSING_ACCESS_TOKEN".into())
}

fn normalize_auth(mut auth: Value) -> Value {
    let now = chrono::Utc::now().timestamp_millis();
    auth["lastRefreshTime"] = json!(now);
    for (absolute, relative) in [
        ("expiresAt", "expiresIn"),
        ("refreshExpiresAt", "refreshExpiresIn"),
    ] {
        if auth[absolute].is_null() {
            if let Some(seconds) = auth[relative].as_i64() {
                auth[absolute] = json!(now.saturating_add(seconds.saturating_mul(1000)));
            }
        }
    }
    auth
}

async fn poll(
    request: impl Fn() -> RequestBuilder,
    stage: &str,
    pending_code: i64,
    retry_account_auth: bool,
) -> Result<Value, String> {
    let mut retried = false;
    loop {
        tokio::time::sleep(POLL_INTERVAL).await;
        let (status, body) = match oauth_get(&request, stage).await {
            Err(RequestError::Http(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN))
                if retry_account_auth && !retried =>
            {
                retried = true;
                continue;
            }
            result => result.map_err(|error| error.oauth_message(stage))?,
        };
        if body["code"].as_i64() == Some(pending_code) {
            continue;
        }
        if retry_account_auth && !retried && matches!(status.as_u16(), 401 | 403) {
            retried = true;
            continue;
        }
        return data(status, &body).cloned();
    }
}

async fn accounts(client: &Client, auth: &Value) -> Result<Vec<Value>, String> {
    let access_token = token(auth)?;
    let (status, body) = oauth_get(
        || {
            client
                .get(format!("{ORIGIN}/v2/plugin/accounts"))
                .header("X-Domain", domain(auth))
                .bearer_auth(access_token)
        },
        "accounts",
    )
    .await
    .map_err(|error| error.oauth_message("accounts"))?;
    data(status, &body)?["accounts"]
        .as_array()
        .cloned()
        .ok_or_else(|| "WORKBUDDY_AI_MISSING_ACCOUNTS".into())
}

fn uid(account: &Value) -> Option<&str> {
    account["uid"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
}

fn same_account(left: &Value, right: &Value) -> bool {
    uid(left).is_some()
        && uid(left) == uid(right)
        && left["enterpriseId"].as_str().filter(|v| !v.is_empty())
            == right["enterpriseId"].as_str().filter(|v| !v.is_empty())
}

fn session(auth: Value, selected: Value, all_accounts: Vec<Value>) -> Result<Value, String> {
    if uid(&selected).is_none() {
        return Err("WORKBUDDY_AI_MISSING_ACCOUNT_ID".into());
    }
    let mut account = selected;
    let mut snapshot = all_accounts;
    if let Some(previous) = snapshot.iter().find(|item| same_account(item, &account)) {
        if let (Some(current), Some(details)) = (account.as_object_mut(), previous.as_object()) {
            for (key, value) in details {
                current.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
    } else {
        snapshot.push(account.clone());
    }
    let available: Vec<_> = snapshot
        .iter()
        .filter(|item| item["pluginEnabled"].as_bool() == Some(true))
        .cloned()
        .collect();
    Ok(json!({"auth": auth, "account": account, "accounts": available, "allAccounts": snapshot}))
}

async fn login(client: &Client, state: &str) -> Result<Value, String> {
    let auth = normalize_auth(
        poll(
            || {
                anonymous(
                    client
                        .get(format!("{ORIGIN}/v2/plugin/auth/token"))
                        .query(&[("state", state)]),
                )
            },
            "auth/token",
            11217,
            false,
        )
        .await?,
    );
    let access_token = token(&auth)?;
    let selected = poll(
        || {
            client
                .get(format!("{ORIGIN}/v2/plugin/login/account"))
                .query(&[("state", state)])
                .bearer_auth(access_token)
                .header("X-Domain", domain(&auth))
                .header("X-No-User-Id", "true")
                .header("X-No-Enterprise-Id", "true")
                .header("X-No-Department-Info", "true")
        },
        "login/account",
        12151,
        true,
    )
    .await?;
    let snapshot = accounts(client, &auth).await?;
    session(auth, selected, snapshot)
}

pub async fn session_from_access_token(access_token: &str) -> Result<Value, String> {
    let client = client()?;
    let auth = json!({ "accessToken": access_token, "domain": HOST });
    let snapshot = accounts(&client, &auth).await?;
    let selected = snapshot
        .iter()
        .find(|item| item["lastLogin"].as_bool() == Some(true))
        .or_else(|| snapshot.first())
        .cloned()
        .ok_or("WORKBUDDY_AI_MISSING_ACCOUNTS")?;
    session(auth, selected, snapshot)
}

#[derive(Debug, Clone)]
pub(crate) struct WorkbuddyAiRenewError {
    pub message: String,
    pub auth_rejected: bool,
}

impl WorkbuddyAiRenewError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            auth_rejected: false,
        }
    }

    fn rejected(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            auth_rejected: true,
        }
    }
}

pub async fn renew_auth(session_value: &Value) -> Result<Value, String> {
    renew_auth_checked(session_value)
        .await
        .map_err(|error| error.message)
}

pub(crate) async fn renew_auth_checked(
    session_value: &Value,
) -> Result<Value, WorkbuddyAiRenewError> {
    let client = client().map_err(WorkbuddyAiRenewError::new)?;
    let mut auth = session_value["auth"].clone();
    if let Some(refresh_token) = auth["refreshToken"]
        .as_str()
        .filter(|value| !value.is_empty())
    {
        let access_token = token(&auth).map_err(WorkbuddyAiRenewError::new)?;
        let (status, body) = match request_json(
            client
                .post(format!("{ORIGIN}/v2/plugin/auth/token/refresh"))
                .bearer_auth(access_token)
                .header("X-Domain", domain(&auth))
                .header("X-Refresh-Token", refresh_token)
                .header("X-Auth-Refresh-Source", "plugin")
                .json(&json!({})),
        )
        .await
        {
            Ok(result) => result,
            Err(error) => {
                return Err(WorkbuddyAiRenewError::new(error.detail()));
            }
        };
        let body_code = body
            .get("code")
            .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()));
        let mut error_text = String::new();
        for pointer in ["/msg", "/message", "/error/message"] {
            if let Some(text) = body.pointer(pointer).and_then(Value::as_str) {
                error_text.push(' ');
                error_text.push_str(text);
            }
        }
        let error_text = error_text.to_ascii_lowercase().replace('_', " ");
        let rejected = matches!(body_code, Some(12153))
            || error_text.contains("invalid grant")
            || (error_text.contains("refresh")
                && (error_text.contains("revoked")
                    || error_text.contains("expired")
                    || error_text.contains("invalid")));
        let mut renewed = data(status, &body)
            .map_err(|message| {
                if rejected {
                    WorkbuddyAiRenewError::rejected(message)
                } else {
                    WorkbuddyAiRenewError::new(message)
                }
            })?
            .clone();
        renewed = normalize_auth(renewed);
        token(&renewed).map_err(WorkbuddyAiRenewError::new)?;
        if renewed["refreshToken"].is_null() {
            renewed["refreshToken"] = auth["refreshToken"].clone();
        }
        if renewed["domain"].is_null() {
            renewed["domain"] = auth["domain"].clone();
        }
        auth = renewed;
    }
    let mut renewed = session_value.clone();
    renewed["auth"] = auth;
    Ok(renewed)
}

pub async fn credit_usage(session: &Value) -> Result<Value, String> {
    let auth = &session["auth"];
    let account = &session["account"];
    let headers = super::workbuddy_oauth::billing_headers(
        token(auth)?,
        uid(account),
        account["enterpriseId"].as_str().filter(|id| !id.is_empty()),
        auth["domain"].as_str().filter(|value| !value.is_empty()),
        "en",
    )?;
    let client = client_with_connect_timeout(Duration::from_secs(6))?;
    if account["enterpriseId"]
        .as_str()
        .is_some_and(|id| !id.is_empty())
    {
        let (status, body) = request_json(
            client
                .post(format!(
                    "{ORIGIN}/v2/billing/meter/get-enterprise-user-usage"
                ))
                .headers(headers)
                .json(&json!({})),
        )
        .await
        .map_err(|error| match error {
            RequestError::Http(StatusCode::UNAUTHORIZED) => {
                "BUDDY_RESOURCE_HTTP: get-enterprise-user-usage 401".into()
            }
            error => error.detail(),
        })?;
        if status == StatusCode::UNAUTHORIZED {
            return Err("BUDDY_RESOURCE_HTTP: get-enterprise-user-usage 401".into());
        }
        data(status, &body)?;
        return super::workbuddy_oauth::wrap_enterprise_usage_as_resource(&body);
    }
    super::buddy_resource_api::fetch_international(&client, ORIGIN, headers).await
}

const CHECKIN_USER_AGENT: &str = "WorkBuddy/5.12.4";
const CHECKIN_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const CHECKIN_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const CHECKIN_CLAIM_RETRY_DELAYS: [u64; 2] = [2, 4];
const CHECKIN_ERROR_MESSAGE_LIMIT: usize = 200;

#[derive(Debug, Clone)]
pub(crate) struct WorkbuddyAiCheckinError {
    pub message: String,
    pub unauthorized: bool,
    pub terminal: bool,
}

impl WorkbuddyAiCheckinError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unauthorized: false,
            terminal: false,
        }
    }

    fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unauthorized: true,
            terminal: false,
        }
    }

    fn terminal(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unauthorized: false,
            terminal: true,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WorkbuddyAiCheckinOutcome {
    pub response: CheckinResponse,
    pub terminal: bool,
}

impl From<WorkbuddyAiCheckinError> for String {
    fn from(error: WorkbuddyAiCheckinError) -> Self {
        error.message
    }
}

struct CheckinMeterError {
    status: u16,
    code: i64,
    message: String,
    unreadable: bool,
    transport: bool,
}

impl CheckinMeterError {
    fn is_transient(&self) -> bool {
        self.status >= 500 || self.code == 10000
    }
}

fn checkin_client() -> Result<Client, String> {
    crate::utils::http::account_proxy_builder()
        .connect_timeout(CHECKIN_CONNECT_TIMEOUT)
        .timeout(CHECKIN_REQUEST_TIMEOUT)
        .user_agent(CHECKIN_USER_AGENT)
        .build()
        .map_err(|error| format!("创建 WorkBuddy AI 签到 HTTP 客户端失败: {error}"))
}

fn insert_header(headers: &mut HeaderMap, name: &'static str, value: String) -> Result<(), String> {
    let value = HeaderValue::from_str(&value)
        .map_err(|error| format!("WorkBuddy AI 签到请求头 {name} 无效: {error}"))?;
    headers.insert(name, value);
    Ok(())
}

fn session_domain(session: &Value) -> &str {
    let auth = &session["auth"];
    let account = &session["account"];
    [
        auth["domain"].as_str(),
        session["domain"].as_str(),
        account["domain"].as_str(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|value| !value.is_empty())
    .unwrap_or(HOST)
}

fn cloud_hosted_origin(domain: &str) -> Option<String> {
    let host = domain.trim().to_ascii_lowercase();
    if host.is_empty() || host == HOST {
        return None;
    }
    if host == "tencent.sso.copilot.tencent.com" || host == "tencent.sso.codebuddy.cn" {
        return None;
    }
    let prefix = host
        .strip_suffix(".sso.copilot.tencent.com")
        .or_else(|| host.strip_suffix(".copilot.qq.com"))
        .or_else(|| host.strip_suffix(".sso.codebuddy.cn"))?;
    if prefix.is_empty()
        || !prefix
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return None;
    }
    Some(format!("https://{host}"))
}

fn checkin_origin(session: &Value) -> String {
    cloud_hosted_origin(session_domain(session)).unwrap_or_else(|| ORIGIN.to_string())
}

fn checkin_headers(session: &Value) -> Result<HeaderMap, String> {
    let auth = &session["auth"];
    let account = &session["account"];
    let access_token = token(auth)?;
    let mut headers = HeaderMap::new();
    insert_header(&mut headers, "Authorization", format!("Bearer {access_token}"))?;
    insert_header(&mut headers, "Accept", "application/json".into())?;
    insert_header(&mut headers, "Content-Type", "application/json".into())?;
    insert_header(&mut headers, "User-Agent", CHECKIN_USER_AGENT.into())?;
    insert_header(
        &mut headers,
        "X-User-Id",
        uid(account).unwrap_or_default().to_string(),
    )?;
    insert_header(
        &mut headers,
        "X-Domain",
        session_domain(session).to_string(),
    )?;
    insert_header(&mut headers, "X-Product", "SaaS".into())?;
    insert_header(&mut headers, "X-IDE-Type", "WorkBuddy".into())?;
    if let Some(enterprise_id) = account["enterpriseId"]
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        insert_header(&mut headers, "X-Enterprise-Id", enterprise_id.to_string())?;
        insert_header(&mut headers, "X-Tenant-Id", enterprise_id.to_string())?;
    }
    Ok(headers)
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
        .map(|offset| from + offset)
}

fn strip_html_block(raw: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut output = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    loop {
        let Some(start) = find_ascii_ci(raw, &open, cursor) else {
            output.push_str(&raw[cursor..]);
            break;
        };
        output.push_str(&raw[cursor..start]);
        output.push(' ');
        let after_open = start + open.len();
        let Some(close_start) = find_ascii_ci(raw, &close, after_open) else {
            break;
        };
        let Some(close_end_offset) = raw[close_start..].find('>') else {
            break;
        };
        cursor = close_start + close_end_offset + 1;
    }
    output
}

fn strip_html_tags(raw: &str) -> String {
    let mut cleaned = strip_html_block(raw, "script");
    cleaned = strip_html_block(&cleaned, "style");
    let bytes = cleaned.as_bytes();
    let mut output = String::with_capacity(cleaned.len());
    let mut cursor = 0usize;
    let mut scan = 0usize;
    while scan < bytes.len() {
        if bytes[scan] == b'<' {
            let next = bytes.get(scan + 1).copied();
            let tag_like = matches!(next, Some(b'/') | Some(b'!') | Some(b'?'))
                || next.is_some_and(|byte| byte.is_ascii_alphabetic());
            if tag_like {
                if let Some(close_offset) = cleaned[scan..].find('>') {
                    output.push_str(&cleaned[cursor..scan]);
                    output.push(' ');
                    scan += close_offset + 1;
                    cursor = scan;
                    continue;
                }
            }
        }
        scan += 1;
    }
    output.push_str(&cleaned[cursor..]);
    output
}

static CHECKIN_JWT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"eyJ[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_+/=-]*")
        .expect("valid JWT mask regex")
});
static CHECKIN_BEARER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\bbearer\b[\s:=,]*("[^"]*"|'[^']*'|[^\s"',;&)}\]]+)"#)
        .expect("valid Bearer mask regex")
});
static CHECKIN_KEY_VALUE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(access[_-]?token|refresh[_-]?token|id[_-]?token|bearer[_-]?token|bearer[_-]?ticket|token|api[_-]?key|apikey|secret|password)\b(\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s"',;&)}\]]+)"#,
    )
    .expect("valid key-value mask regex")
});

fn sanitize_meter_message(raw: &str, access_token: &str) -> String {
    let text = strip_html_tags(raw.trim());
    let mut message = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if access_token.len() >= 8 {
        message = message.replace(access_token, "…");
    }
    message = CHECKIN_JWT_RE.replace_all(&message, "…").into_owned();
    message = CHECKIN_BEARER_RE
        .replace_all(&message, "Bearer …")
        .into_owned();
    message = CHECKIN_KEY_VALUE_RE
        .replace_all(&message, "${1}${2}…")
        .into_owned();
    if message.chars().count() > CHECKIN_ERROR_MESSAGE_LIMIT {
        message = message
            .chars()
            .take(CHECKIN_ERROR_MESSAGE_LIMIT)
            .collect::<String>()
            .trim_end()
            .to_string()
            + "…";
    }
    message
}

fn json_code(value: &Value) -> i64 {
    match value.get("code") {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn json_string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    })
}

fn json_i64_field(value: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| match value.get(*key) {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) => text.trim().parse::<i64>().ok(),
        _ => None,
    })
}

fn json_bool_field(value: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| value.get(*key).and_then(Value::as_bool))
}

async fn checkin_meter(
    session: &Value,
    client: &Client,
    path: &str,
) -> Result<Value, CheckinMeterError> {
    let headers = checkin_headers(session).map_err(|message| CheckinMeterError {
        status: 0,
        code: 0,
        message,
        unreadable: false,
        transport: false,
    })?;
    let access_token = token(&session["auth"]).unwrap_or("");
    let response = client
        .post(format!("{}{}", checkin_origin(session), path))
        .headers(headers)
        .json(&json!({}))
        .send()
        .await
        .map_err(|error| CheckinMeterError {
            status: 0,
            code: 0,
            message: format!("请求 WorkBuddy AI {path} 失败: {error}"),
            unreadable: false,
            transport: true,
        })?;
    let status = response.status();
    let status_code = status.as_u16();
    let raw = response.text().await.map_err(|error| CheckinMeterError {
        status: status_code,
        code: 0,
        message: format!("读取 WorkBuddy AI {path} 响应失败: {error}"),
        unreadable: false,
        transport: true,
    })?;
    let (parsed_body, parsed) = match serde_json::from_str::<Value>(&raw) {
        Ok(value) => (Some(value), true),
        Err(_) => (None, false),
    };
    if status.is_success() && !parsed {
        let snippet = sanitize_meter_message(&raw, access_token);
        let detail = if snippet.is_empty() {
            "(empty)".to_string()
        } else {
            snippet
        };
        return Err(CheckinMeterError {
            status: status_code,
            code: 0,
            message: format!("unreadable reply {detail}"),
            unreadable: true,
            transport: false,
        });
    }
    let env = parsed_body.unwrap_or(Value::Null);
    let code = json_code(&env);
    if !status.is_success() || code != 0 {
        let sanitized_field = |keys: &[&str]| {
            json_string_field(&env, keys)
                .map(|text| sanitize_meter_message(&text, access_token))
                .filter(|text| !text.is_empty())
        };
        let raw_message = sanitized_field(&["message"]);
        let api_message = sanitized_field(&["msg"]);
        let error_message = env
            .pointer("/error/message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| sanitize_meter_message(text, access_token))
            .filter(|text| !text.is_empty());
        let more = raw_message
            .clone()
            .or_else(|| api_message.clone())
            .or_else(|| error_message.clone())
            .or_else(|| {
                (!parsed)
                    .then(|| sanitize_meter_message(&raw, access_token))
                    .filter(|text| !text.is_empty())
            });
        let message = if code != 0 {
            api_message.unwrap_or_else(|| match more {
                Some(detail) => format!("error {code}: {detail}"),
                None => format!("error {code}"),
            })
        } else if let Some(message) = api_message.or(raw_message) {
            message
        } else if let Some(detail) = more {
            detail
        } else {
            status
                .canonical_reason()
                .unwrap_or("HTTP error")
                .to_string()
        };
        return Err(CheckinMeterError {
            status: status_code,
            code,
            message,
            unreadable: false,
            transport: false,
        });
    }
    Ok(env.get("data").cloned().unwrap_or(Value::Null))
}

fn inactive_checkin_status() -> CheckinStatusResponse {
    CheckinStatusResponse {
        today_checked_in: false,
        active: false,
        streak_days: 0,
        daily_credit: 0,
        today_credit: None,
        next_streak_day: None,
        is_streak_day: None,
        checkin_dates: None,
        streak_bonus_days: None,
        streak_bonus_credit: None,
    }
}

fn checked_in_checkin_status() -> CheckinStatusResponse {
    CheckinStatusResponse {
        today_checked_in: true,
        active: true,
        streak_days: 0,
        daily_credit: 0,
        today_credit: None,
        next_streak_day: None,
        is_streak_day: None,
        checkin_dates: None,
        streak_bonus_days: None,
        streak_bonus_credit: None,
    }
}

fn parse_checkin_status(value: &Value) -> Result<CheckinStatusResponse, WorkbuddyAiCheckinError> {
    if !value.is_object() {
        return Ok(inactive_checkin_status());
    }
    parse_checkin_status_data(value).map_err(WorkbuddyAiCheckinError::new)
}

fn checkin_failed_response(message: impl Into<String>) -> CheckinResponse {
    CheckinResponse {
        success: false,
        message: Some(message.into()),
        warning: None,
        reward: None,
        credit: None,
        streak_days: None,
        is_streak_day: None,
        next_checkin_in: None,
    }
}

fn checkin_claimed_response(data: &Value) -> CheckinResponse {
    let credit = json_i64_field(data, &["credit", "today_credit", "todayCredit"]);
    let streak_days = json_i64_field(data, &["streak_days", "streakDays"]);
    let is_streak_day = json_bool_field(data, &["is_streak_day", "isStreakDay"]);
    let next_checkin_in = json_i64_field(data, &["next_checkin_in", "nextCheckinIn"]);
    let message = json_string_field(data, &["message"]);
    let reward = data.get("reward").filter(|value| !value.is_null()).cloned();
    CheckinResponse {
        success: true,
        message,
        warning: None,
        reward,
        credit,
        streak_days,
        is_streak_day,
        next_checkin_in,
    }
}

fn checkin_outcome(response: CheckinResponse, terminal: bool) -> WorkbuddyAiCheckinOutcome {
    WorkbuddyAiCheckinOutcome { response, terminal }
}

pub(crate) async fn get_checkin_status(
    session: Value,
) -> Result<CheckinStatusResponse, WorkbuddyAiCheckinError> {
    let client = checkin_client().map_err(WorkbuddyAiCheckinError::new)?;
    match checkin_meter(
        &session,
        &client,
        "/v2/billing/meter/checkin-activity-status",
    )
    .await
    {
        Ok(data) => parse_checkin_status(&data),
        Err(error) if error.code == 1001 => Ok(checked_in_checkin_status()),
        Err(error) if error.status == 401 => {
            Err(WorkbuddyAiCheckinError::unauthorized(error.message))
        }
        Err(error) if matches!(error.code, 1002 | 1003) => {
            Err(WorkbuddyAiCheckinError::terminal(error.message))
        }
        Err(error) => Err(WorkbuddyAiCheckinError::new(error.message)),
    }
}

pub(crate) async fn perform_checkin(
    session: Value,
) -> Result<WorkbuddyAiCheckinOutcome, WorkbuddyAiCheckinError> {
    let client = checkin_client().map_err(WorkbuddyAiCheckinError::new)?;
    let status = match checkin_meter(
        &session,
        &client,
        "/v2/billing/meter/checkin-activity-status",
    )
    .await
    {
        Ok(data) => match parse_checkin_status(&data) {
            Ok(status) => status,
            Err(error) => return Err(error),
        },
        Err(error) if error.code == 1001 => {
            return Ok(checkin_outcome(checkin_failed_response("今日已签到"), true));
        }
        Err(error) if error.status == 401 => {
            return Err(WorkbuddyAiCheckinError::unauthorized(error.message));
        }
        Err(error) if matches!(error.code, 1002 | 1003) => {
            return Err(WorkbuddyAiCheckinError::terminal(error.message));
        }
        Err(error) => return Err(WorkbuddyAiCheckinError::new(error.message)),
    };
    if !status.active {
        return Ok(checkin_outcome(
            checkin_failed_response("签到活动未开启或不适用"),
            false,
        ));
    }
    if status.today_checked_in {
        return Ok(checkin_outcome(checkin_failed_response("今日已签到"), true));
    }

    let mut attempt = 0usize;
    loop {
        match checkin_meter(&session, &client, "/v2/billing/meter/daily-checkin").await {
            Ok(data) => {
                return Ok(checkin_outcome(checkin_claimed_response(&data), false));
            }
            Err(error) => {
                if error.code == 1001 {
                    let message = if error.message.trim().is_empty() {
                        "今日已签到".to_string()
                    } else {
                        error.message
                    };
                    return Ok(checkin_outcome(checkin_failed_response(message), true));
                }
                if error.code == 1002 || error.code == 1003 {
                    return Ok(checkin_outcome(checkin_failed_response(error.message), true));
                }
                if error.status == 401 {
                    let summary_ok = checkin_meter(
                        &session,
                        &client,
                        "/billing/meter/get-user-resource-summary",
                    )
                    .await
                    .is_ok();
                    if summary_ok {
                        return Ok(checkin_outcome(
                            checkin_failed_response(
                                "WorkBuddy AI 的签到需要使用 WorkBuddy AI 官方客户端",
                            ),
                            true,
                        ));
                    }
                    return Err(WorkbuddyAiCheckinError::unauthorized(error.message));
                }
                if error.unreadable {
                    return Ok(checkin_outcome(
                        checkin_failed_response(format!("签到失败: {}", error.message)),
                        false,
                    ));
                }
                if error.is_transient() && attempt < CHECKIN_CLAIM_RETRY_DELAYS.len() {
                    let delay = CHECKIN_CLAIM_RETRY_DELAYS[attempt];
                    attempt += 1;
                    crate::modules::logger::log_warn(&format!(
                        "[WorkBuddy AI Checkin] 签到请求暂时失败，{} 秒后重试 ({}/{}): {}",
                        delay,
                        attempt,
                        CHECKIN_CLAIM_RETRY_DELAYS.len(),
                        error.message
                    ));
                    tokio::time::sleep(Duration::from_secs(delay)).await;
                    continue;
                }
                if error.transport {
                    return Err(WorkbuddyAiCheckinError::new(error.message));
                }
                return Ok(checkin_outcome(checkin_failed_response(error.message), false));
            }
        }
    }
}
