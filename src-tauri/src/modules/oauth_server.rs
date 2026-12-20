use crate::modules::{antigravity_unified_oauth, oauth};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::sync::watch;
use tokio::time::{timeout, Duration};

type CallbackResult = Result<OAuthCallback, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OAuthFlowMode {
    Standard,
    Unified,
}

pub(crate) fn normalize_oauth_mode(raw: Option<&str>) -> OAuthFlowMode {
    match raw.map(str::trim).map(|v| v.to_ascii_lowercase()).as_deref() {
        Some("unified") => OAuthFlowMode::Unified,
        _ => OAuthFlowMode::Standard,
    }
}

pub(crate) enum OAuthCallbackData {
    Standard(oauth::TokenResponse),
    Unified(antigravity_unified_oauth::UnifiedOAuthResult),
}

enum OAuthCallbackPayload {
    Code(String),
    Unified(antigravity_unified_oauth::UnifiedOAuthResult),
}

pub(crate) struct OAuthCallback {
    payload: OAuthCallbackPayload,
    outcome: Option<oneshot::Sender<Outcome>>,
}

#[derive(Clone, Copy)]
enum Outcome {
    Saved,
    ExchangeFailed,
    SaveFailed,
    Unknown,
}

impl OAuthCallback {
    pub(crate) async fn exchange_and_save<T, F, Fut>(
        self,
        redirect_uri: &str,
        save: F,
    ) -> Result<T, String>
    where
        F: FnOnce(OAuthCallbackData) -> Fut,
        Fut: std::future::Future<Output = Result<T, String>>,
    {
        let token = match self.payload {
            OAuthCallbackPayload::Code(code) => oauth::exchange_code(&code, redirect_uri)
                .await
                .map(OAuthCallbackData::Standard),
            OAuthCallbackPayload::Unified(result) => Ok(OAuthCallbackData::Unified(result)),
        };
        finish_login(self.outcome, token, save).await
    }
}

async fn finish_login<Token, T, F, Fut>(
    outcome: Option<oneshot::Sender<Outcome>>,
    token: Result<Token, String>,
    save: F,
) -> Result<T, String>
where
    F: FnOnce(Token) -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let (result, status) = match token {
        Ok(token) => {
            let result = save(token).await;
            let status = if result.is_ok() {
                Outcome::Saved
            } else {
                Outcome::SaveFailed
            };
            (result, status)
        }
        Err(error) => (Err(error), Outcome::ExchangeFailed),
    };
    if let Some(sender) = outcome {
        let _ = sender.send(status);
    }
    result
}

struct OAuthFlowState {
    mode: OAuthFlowMode,
    auth_url: String,
    redirect_uri: String,
    expected_state: String,
    cancel_tx: watch::Sender<bool>,
    code_tx: Arc<tokio::sync::Mutex<Option<oneshot::Sender<CallbackResult>>>>,
    code_rx: Option<oneshot::Receiver<CallbackResult>>,
    unified_session: Option<Arc<Mutex<Option<antigravity_unified_oauth::UnifiedOAuthSession>>>>,
}

#[derive(Default)]
struct OAuthFlowCoordinator {
    generation: u64,
    desired_mode: Option<OAuthFlowMode>,
    active: Option<OAuthFlowState>,
}

impl OAuthFlowCoordinator {
    fn abort_active(&mut self) {
        if let Some(s) = self.active.take() {
            let _ = s.cancel_tx.send(true);
            if let Some(slot) = s.unified_session {
                if let Ok(mut guard) = slot.lock() {
                    if let Some(session) = guard.take() {
                        session.abort();
                    }
                }
            }
        }
    }

    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.desired_mode = None;
        self.abort_active();
    }

    fn begin_prepare(&mut self, mode: OAuthFlowMode) -> Result<String, u64> {
        if let Some(s) = self.active.as_ref() {
            if s.mode == mode {
                return Ok(s.auth_url.clone());
            }
            self.abort_active();
        }
        if self.desired_mode != Some(mode) {
            self.generation = self.generation.wrapping_add(1);
            self.desired_mode = Some(mode);
        }
        Err(self.generation)
    }

    fn check_commit(&mut self, mode: OAuthFlowMode, my_gen: u64) -> Result<Option<String>, ()> {
        if self.generation != my_gen || self.desired_mode != Some(mode) {
            return Err(());
        }
        if let Some(s) = self.active.as_ref() {
            if s.mode == mode {
                return Ok(Some(s.auth_url.clone()));
            }
        }
        Ok(None)
    }
}

static OAUTH_FLOW_STATE: OnceLock<Mutex<OAuthFlowCoordinator>> = OnceLock::new();
const OAUTH_CALLBACK_PATH: &str = "/oauth-callback";
const MAX_HTTP_REQUEST_BYTES: usize = 32 * 1024;
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(5);
const OAUTH_FLOW_WAIT_TIMEOUT: Duration = Duration::from_secs(10 * 60);

fn get_oauth_flow_state() -> &'static Mutex<OAuthFlowCoordinator> {
    OAUTH_FLOW_STATE.get_or_init(|| Mutex::new(OAuthFlowCoordinator::default()))
}

// Stream a single, non-cacheable page. No polling endpoint, callback URL or
// upstream error text is exposed to another browser session.
fn browser_text(key: &str) -> String {
    let locale = crate::modules::config::get_user_config().language;
    crate::modules::i18n::translate(&locale, key, &[])
}

fn pending_page() -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
    Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n\
    <!doctype html><html><meta charset='utf-8'><title>Cockpit Tools · Google OAuth</title>\
    <body style='font-family:sans-serif;text-align:center;padding:3rem;color-scheme:light dark'>\
    <script>history.replaceState(null,'',location.pathname)</script>\
    <main aria-live='polite'><div id='pending'><h1>{}</h1></div>",
        browser_text("accounts.oauth.authorizing")
    )
}

async fn respond_to_browser(
    mut stream: tokio::net::TcpStream,
    outcome: oneshot::Receiver<Outcome>,
) {
    if stream.write_all(pending_page().as_bytes()).await.is_err() {
        return;
    }
    let status = timeout(Duration::from_secs(90), outcome)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(Outcome::Unknown);
    let (title, detail) = match status {
        Outcome::Saved => (
            "common.shared.oauth.success",
            "common.shared.oauth.accountSaved",
        ),
        Outcome::ExchangeFailed => (
            "common.shared.oauth.failed",
            "common.shared.oauth.checkInApp",
        ),
        Outcome::SaveFailed => (
            "common.shared.oauth.accountSaveFailed",
            "common.shared.oauth.checkInApp",
        ),
        Outcome::Unknown => ("common.shared.oauth.checkInApp", ""),
    };
    let mut content = format!("<h1>{}</h1>", browser_text(title));
    if !detail.is_empty() {
        content.push_str(&format!("<p>{}</p>", browser_text(detail)));
    }
    if matches!(status, Outcome::Saved) {
        content.push_str("<script>setTimeout(()=>window.close(),2000)</script>");
    }
    let _ = stream
        .write_all(
            format!("<style>#pending{{display:none}}</style>{content}</main></body></html>")
                .as_bytes(),
        )
        .await;
    let _ = stream.shutdown().await;
}

fn oauth_fail_html(message: &str) -> String {
    format!(
        "HTTP/1.1 400 Bad Request\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
    <html>\
    <body style='font-family: sans-serif; text-align: center; padding: 50px; background: #0d1117; color: #fff;'>\
        <h1 style='color: #f87171;'>❌ {}</h1>\
        <p>{}</p>\
    </body>\
    </html>",
        browser_text("common.shared.oauth.failed"), message
    )
}

fn oauth_not_found_response() -> &'static str {
    "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nNot Found"
}

fn oauth_options_response() -> &'static str {
    "HTTP/1.1 200 OK\r\n\
    Access-Control-Allow-Origin: *\r\n\
    Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
    Access-Control-Allow-Headers: Content-Type\r\n\
    Content-Length: 0\r\n\r\n"
}

fn clear_oauth_flow_state(redirect_uri: &str) {
    if let Ok(mut coord) = get_oauth_flow_state().lock() {
        if coord
            .active
            .as_ref()
            .is_some_and(|flow| flow.redirect_uri == redirect_uri)
        {
            coord.active = None;
            coord.desired_mode = None;
            coord.generation = coord.generation.wrapping_add(1);
        }
    }
}

fn extract_code_from_callback_url(
    callback_url: &Url,
    expected_state: &str,
) -> Result<String, String> {
    let mut code = None;
    let mut state = None;
    let mut oauth_error = None;
    for (key, value) in callback_url.query_pairs() {
        match key.as_ref() {
            "code" if code.is_none() => code = Some(value.into_owned()),
            "state" if state.is_none() => state = Some(value.into_owned()),
            "error" if oauth_error.is_none() => oauth_error = Some(value.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = oauth_error.filter(|value| !value.trim().is_empty()) {
        let safe_code: String = err
            .trim()
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .take(64)
            .collect();
        let safe_code = if safe_code.is_empty() {
            "unknown".to_string()
        } else {
            safe_code
        };
        return Err(format!("ANTIGRAVITY_OAUTH_GOOGLE_ERROR:{safe_code}"));
    }

    let Some(code) = code.filter(|value| !value.trim().is_empty()) else {
        return Err("未能在回调中获取 Authorization Code".to_string());
    };

    let Some(state) = state.filter(|value| !value.trim().is_empty()) else {
        return Err("未能在回调中获取 OAuth state".to_string());
    };

    if state != expected_state {
        return Err("OAuth state 校验失败".to_string());
    }

    Ok(code)
}

fn parse_manual_callback_url(raw_callback_url: &str, redirect_uri: &str) -> Result<Url, String> {
    let trimmed = raw_callback_url.trim();
    if trimmed.is_empty() {
        return Err("回调链接不能为空".to_string());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Url::parse(trimmed).map_err(|e| format!("OAuth 回调 URL 解析失败: {}", e));
    }

    let redirect =
        Url::parse(redirect_uri).map_err(|e| format!("OAuth redirect_uri 无效: {}", e))?;
    let host = redirect
        .host_str()
        .ok_or_else(|| "OAuth redirect_uri 缺少 host".to_string())?;
    let origin = match redirect.port() {
        Some(port) => format!("{}://{}:{}", redirect.scheme(), host, port),
        None => format!("{}://{}", redirect.scheme(), host),
    };

    if trimmed.starts_with('/') {
        return Url::parse(format!("{}{}", origin, trimmed).as_str())
            .map_err(|e| format!("OAuth 回调 URL 解析失败: {}", e));
    }

    Url::parse(
        format!(
            "{}{}?{}",
            origin,
            OAUTH_CALLBACK_PATH,
            trimmed.trim_start_matches('?')
        )
        .as_str(),
    )
    .map_err(|e| format!("OAuth 回调 URL 解析失败: {}", e))
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Result<Option<String>, String> {
    let mut buffer = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let deadline = tokio::time::Instant::now() + REQUEST_READ_TIMEOUT;
    loop {
        let read = tokio::time::timeout_at(deadline, stream.read(&mut chunk)).await;
        let bytes_read = match read {
            Ok(Ok(n)) if n > 0 => n,
            _ if buffer.is_empty() => return Ok(None),
            Err(_) => return Err("读取 OAuth 回调请求超时".into()),
            Ok(Err(_)) => return Err("读取 OAuth 回调请求失败".into()),
            Ok(Ok(_)) => return Err("OAuth 回调请求不完整".into()),
        };
        let start = buffer.len().saturating_sub(3);
        buffer.extend_from_slice(&chunk[..bytes_read]);
        if let Some(offset) = buffer[start..].windows(4).position(|w| w == b"\r\n\r\n") {
            let end = start + offset + 4;
            if end <= MAX_HTTP_REQUEST_BYTES {
                return Ok(Some(String::from_utf8_lossy(&buffer[..end]).into_owned()));
            }
        }
        if buffer.len() >= MAX_HTTP_REQUEST_BYTES {
            return Err("OAuth 回调请求头过长".into());
        }
    }
}

fn parse_request_target(request: &str) -> Result<(String, String), String> {
    let request_line = request
        .lines()
        .next()
        .ok_or_else(|| "OAuth 回调请求行为空".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "OAuth 回调请求缺少 method".to_string())?;
    let target = parts
        .next()
        .ok_or_else(|| "OAuth 回调请求缺少 target".to_string())?;

    Ok((method.to_string(), target.to_string()))
}

async fn process_callback_request(
    stream: &mut tokio::net::TcpStream,
    port: u16,
    expected_state: &str,
) -> Option<Result<String, String>> {
    // Chrome may probe both localhost address families and close one socket
    // without sending a request. It must not consume the one-shot callback.
    let request = match read_http_request(stream).await {
        Ok(request) => request?,
        Err(err) => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err(err));
        }
    };

    let (method, target) = match parse_request_target(&request) {
        Ok(parsed) => parsed,
        Err(err) => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err(err));
        }
    };

    if method.eq_ignore_ascii_case("OPTIONS") {
        let _ = stream.write_all(oauth_options_response().as_bytes()).await;
        let _ = stream.flush().await;
        return None;
    }

    let callback_url = match if target.starts_with("http://") || target.starts_with("https://") {
        Url::parse(&target)
    } else {
        Url::parse(&format!("http://localhost:{}{}", port, target))
    } {
        Ok(url) => url,
        Err(_) => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err("OAuth 回调 URL 解析失败".to_string()));
        }
    };

    if callback_url.path() != OAUTH_CALLBACK_PATH {
        let _ = stream
            .write_all(oauth_not_found_response().as_bytes())
            .await;
        let _ = stream.flush().await;
        return None;
    }

    let code = match extract_code_from_callback_url(&callback_url, expected_state) {
        Ok(code) => code,
        Err(err) if err == "未能在回调中获取 Authorization Code" => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err(err));
        }
        Err(err) if err == "未能在回调中获取 OAuth state" => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err(err));
        }
        Err(err) => {
            let response = oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"));
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.flush().await;
            return Some(Err(err));
        }
    };

    Some(Ok(code))
}

// Listen on both loopback families before advertising localhost. A single-family
// machine gets an explicit IP so the browser cannot choose an unbound address.
struct OAuthCallbackListeners {
    ipv4: Option<TcpListener>,
    ipv6: Option<TcpListener>,
    port: u16,
}

fn callback_redirect_uri(port: u16, has_ipv4: bool, has_ipv6: bool) -> String {
    let host = match (has_ipv4, has_ipv6) {
        (true, true) => "localhost",
        (true, false) => "127.0.0.1",
        (false, true) => "[::1]",
        (false, false) => unreachable!("OAuth needs a bound loopback listener"),
    };
    format!("http://{}:{}{}", host, port, OAUTH_CALLBACK_PATH)
}

async fn bind_callback_listeners() -> Result<OAuthCallbackListeners, String> {
    let (first, is_ipv6) = match TcpListener::bind("[::1]:0").await {
        Ok(listener) => (listener, true),
        Err(_) => (
            TcpListener::bind("127.0.0.1:0")
                .await
                .map_err(|e| format!("无法绑定本地端口: {}", e))?,
            false,
        ),
    };
    let port = first
        .local_addr()
        .map_err(|e| format!("无法获取本地端口: {}", e))?
        .port();
    let other_address = if is_ipv6 {
        format!("127.0.0.1:{}", port)
    } else {
        format!("[::1]:{}", port)
    };
    let other = TcpListener::bind(&other_address).await.ok();
    let (ipv4, ipv6) = if is_ipv6 {
        (other, Some(first))
    } else {
        (Some(first), other)
    };
    Ok(OAuthCallbackListeners { ipv4, ipv6, port })
}

async fn accept_callback(
    listener: &Option<TcpListener>,
) -> std::io::Result<(tokio::net::TcpStream, std::net::SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

// Queue the event before waking a waiting login. Otherwise an immediate
// failure can reset the UI before the event arrives and start another wait.
fn deliver_callback(
    sender: oneshot::Sender<CallbackResult>,
    result: CallbackResult,
    notify: impl FnOnce(),
) -> Result<(), String> {
    if !sender.is_closed() {
        notify();
    }
    sender
        .send(result)
        .map_err(|_| "OAuth 回调发送失败，请重新发起授权".to_string())
}

async fn ensure_oauth_flow_prepared(
    app_handle: &tauri::AppHandle,
    mode: OAuthFlowMode,
) -> Result<String, String> {
    use tauri::Emitter;

    let my_gen = {
        let mut coord = get_oauth_flow_state()
            .lock()
            .map_err(|_| "OAuth 状态锁被污染".to_string())?;
        match coord.begin_prepare(mode) {
            Ok(auth_url) => return Ok(auth_url),
            Err(gen) => gen,
        }
    };

    if mode == OAuthFlowMode::Unified {
        let session = antigravity_unified_oauth::start_session().await?;
        let auth_url = session.auth_url.clone();
        let mut coord = get_oauth_flow_state()
            .lock()
            .map_err(|_| "OAuth 状态锁被污染".to_string())?;
        match coord.check_commit(OAuthFlowMode::Unified, my_gen) {
            Err(()) => {
                session.abort();
                return Err("OAuth 流程已取消".to_string());
            }
            Ok(Some(existing_url)) => {
                session.abort();
                return Ok(existing_url);
            }
            Ok(None) => {}
        }
        let (cancel_tx, _cancel_rx) = watch::channel(false);
        let (code_tx, code_rx) = oneshot::channel::<CallbackResult>();
        let redirect_uri = "https://antigravity.google/oauth-callback".to_string();
        coord.active = Some(OAuthFlowState {
            mode: OAuthFlowMode::Unified,
            auth_url: auth_url.clone(),
            redirect_uri,
            expected_state: String::new(),
            cancel_tx,
            code_tx: Arc::new(tokio::sync::Mutex::new(Some(code_tx))),
            code_rx: Some(code_rx),
            unified_session: Some(Arc::new(Mutex::new(Some(session)))),
        });
        drop(coord);
        let _ = app_handle.emit("oauth-url-generated", &auth_url);
        return Ok(auth_url);
    }

    let listeners = bind_callback_listeners().await?;
    // Two callers can both pass the fast path while the socket is binding.
    let mut coord = get_oauth_flow_state()
        .lock()
        .map_err(|_| "OAuth 状态锁被污染".to_string())?;
    match coord.check_commit(OAuthFlowMode::Standard, my_gen) {
        Err(()) => {
            drop(listeners);
            return Err("OAuth 流程已取消".to_string());
        }
        Ok(Some(existing_url)) => {
            drop(listeners);
            return Ok(existing_url);
        }
        Ok(None) => {}
    }
    let port = listeners.port;
    let redirect_uri =
        callback_redirect_uri(port, listeners.ipv4.is_some(), listeners.ipv6.is_some());
    let state_token = uuid::Uuid::new_v4().to_string();
    let auth_url = oauth::get_auth_url(&redirect_uri, Some(&state_token));

    let (cancel_tx, cancel_rx) = watch::channel(false);
    let (code_tx, code_rx) = oneshot::channel::<CallbackResult>();

    let code_tx = std::sync::Arc::new(tokio::sync::Mutex::new(Some(code_tx)));
    let app_handle_clone = app_handle.clone();

    let tx = code_tx.clone();
    let mut rx = cancel_rx;
    let expected_state = state_token.clone();
    tokio::spawn(async move {
        loop {
            let accept_result = tokio::select! {
                res = accept_callback(&listeners.ipv4) => Some(res),
                res = accept_callback(&listeners.ipv6) => Some(res),
                _ = rx.changed() => None,
            };

            let Some(accept_result) = accept_result else {
                break;
            };

            let Ok((mut stream, _)) = accept_result else {
                continue;
            };

            let result = process_callback_request(&mut stream, port, &expected_state).await;
            if let Some(result) = result {
                let sender = tx.lock().await.take();
                if let Some(sender) = sender {
                    let callback = result.map(|code| {
                        let (outcome, receiver) = oneshot::channel();
                        tokio::spawn(respond_to_browser(stream, receiver));
                        OAuthCallback {
                            payload: OAuthCallbackPayload::Code(code),
                            outcome: Some(outcome),
                        }
                    });
                    let _ = deliver_callback(sender, callback, || {
                        let _ = app_handle_clone.emit("oauth-callback-received", ());
                    });
                } else if result.is_ok() {
                    let _ = stream
                        .write_all(
                            oauth_fail_html(&browser_text("common.shared.oauth.checkInApp"))
                                .as_bytes(),
                        )
                        .await;
                }
                break;
            }
        }
    });

    coord.active = Some(OAuthFlowState {
        mode: OAuthFlowMode::Standard,
        auth_url: auth_url.clone(),
        redirect_uri,
        expected_state: state_token.clone(),
        cancel_tx,
        code_tx: code_tx.clone(),
        code_rx: Some(code_rx),
        unified_session: None,
    });
    drop(coord);

    let _ = app_handle.emit("oauth-url-generated", &auth_url);

    Ok(auth_url)
}

/// 预生成 OAuth URL
pub async fn prepare_oauth_url(
    app_handle: tauri::AppHandle,
    mode: OAuthFlowMode,
) -> Result<String, String> {
    ensure_oauth_flow_prepared(&app_handle, mode).await
}

/// 取消当前的 OAuth 流程
pub fn cancel_oauth_flow() {
    if let Ok(mut coord) = get_oauth_flow_state().lock() {
        coord.cancel();
    }
}

pub async fn submit_oauth_callback_url(
    app_handle: tauri::AppHandle,
    callback_url: &str,
) -> Result<(), String> {
    use tauri::Emitter;

    let (mode, redirect_uri, expected_state, code_tx, unified_session, mut cancel_rx) = {
        let coord = get_oauth_flow_state()
            .lock()
            .map_err(|_| "OAuth 状态锁被污染".to_string())?;
        let state = coord
            .active
            .as_ref()
            .ok_or_else(|| "OAuth 状态不存在，请先发起授权".to_string())?;
        (
            state.mode,
            state.redirect_uri.clone(),
            state.expected_state.clone(),
            state.code_tx.clone(),
            state.unified_session.clone(),
            state.cancel_tx.subscribe(),
        )
    };

    if mode == OAuthFlowMode::Unified {
        let session = unified_session
            .and_then(|slot| slot.lock().ok().and_then(|mut guard| guard.take()))
            .ok_or_else(|| "OAuth 回调已处理或会话已失效，请重新发起授权".to_string())?;
        let result = tokio::select! {
            res = antigravity_unified_oauth::submit_and_finish(session, callback_url) => res,
            _ = cancel_rx.changed() => {
                return Err("OAuth 授权已取消".to_string());
            }
        };
        let result = match result {
            Ok(value) => value,
            Err(error) => {
                clear_oauth_flow_state(&redirect_uri);
                return Err(error);
            }
        };
        let mut tx = code_tx.lock().await;
        let sender = tx
            .take()
            .ok_or_else(|| "OAuth 回调已处理，请勿重复提交".to_string())?;
        return deliver_callback(
            sender,
            Ok(OAuthCallback {
                payload: OAuthCallbackPayload::Unified(result),
                outcome: None,
            }),
            || {
                let _ = app_handle.emit("oauth-callback-received", ());
            },
        );
    }

    let parsed = parse_manual_callback_url(callback_url, &redirect_uri)?;
    if parsed.path() != OAUTH_CALLBACK_PATH {
        return Err(format!("回调链接路径无效，必须为 {}", OAUTH_CALLBACK_PATH));
    }

    let code = extract_code_from_callback_url(&parsed, expected_state.as_str())?;

    let mut tx = code_tx.lock().await;
    let sender = tx
        .take()
        .ok_or_else(|| "OAuth 回调已处理，请勿重复提交".to_string())?;
    deliver_callback(
        sender,
        Ok(OAuthCallback {
            payload: OAuthCallbackPayload::Code(code),
            outcome: None,
        }),
        || {
            let _ = app_handle.emit("oauth-callback-received", ());
        },
    )
}

/// 启动 OAuth 流程并等待回调
pub(crate) async fn start_oauth_flow(
    app_handle: tauri::AppHandle,
    browser_id: Option<String>,
    mode: OAuthFlowMode,
) -> Result<(OAuthCallback, String), String> {
    let auth_url = ensure_oauth_flow_prepared(&app_handle, mode).await?;

    let (code_rx, redirect_uri) = {
        let mut coord = get_oauth_flow_state()
            .lock()
            .map_err(|_| "OAuth 状态锁被污染".to_string())?;
        let Some(state) = coord
            .active
            .as_mut()
            .filter(|state| state.auth_url == auth_url)
        else {
            return Err("OAuth 状态不存在".to_string());
        };
        let rx = state
            .code_rx
            .take()
            .ok_or_else(|| "OAuth 授权已在进行中".to_string())?;
        (rx, state.redirect_uri.clone())
    };

    if let Err(error) =
        super::authorization_browser::open_link(&app_handle, browser_id, &auth_url).await
    {
        if let Ok(mut coord) = get_oauth_flow_state().lock() {
            if let Some(state) = coord
                .active
                .as_mut()
                .filter(|state| state.auth_url == auth_url)
            {
                state.code_rx = Some(code_rx);
            }
        }
        return Err(error);
    }

    wait_for_callback(code_rx, redirect_uri).await
}

async fn wait_for_callback(
    code_rx: oneshot::Receiver<CallbackResult>,
    redirect_uri: String,
) -> Result<(OAuthCallback, String), String> {
    let result = timeout(OAUTH_FLOW_WAIT_TIMEOUT, code_rx).await;
    clear_oauth_flow_state(&redirect_uri);
    match result {
        Ok(Ok(callback)) => callback.map(|value| (value, redirect_uri)),
        Ok(Err(_)) => Err("等待 OAuth 回调失败".to_string()),
        Err(_) => Err("等待 OAuth 回调超时，请重试".to_string()),
    }
}

/// 完成 OAuth 流程（不打开浏览器）

pub(crate) async fn complete_oauth_flow(
    app_handle: tauri::AppHandle,
    mode: OAuthFlowMode,
) -> Result<(OAuthCallback, String), String> {
    let auth_url = ensure_oauth_flow_prepared(&app_handle, mode).await?;

    let (code_rx, redirect_uri) = {
        let mut coord = get_oauth_flow_state()
            .lock()
            .map_err(|_| "OAuth 状态锁被污染".to_string())?;
        let Some(state) = coord
            .active
            .as_mut()
            .filter(|state| state.auth_url == auth_url)
        else {
            return Err("OAuth 状态不存在".to_string());
        };
        let rx = state
            .code_rx
            .take()
            .ok_or_else(|| "OAuth 授权已在进行中".to_string())?;
        (rx, state.redirect_uri.clone())
    };

    wait_for_callback(code_rx, redirect_uri).await
}

#[cfg(test)]
mod antigravity_oauth_callback_tests {
    use super::*;
    use tokio::net::TcpStream;

    async fn browser() -> (TcpStream, oneshot::Sender<Outcome>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, _) = listener.accept().await.unwrap();
        let (tx, rx) = oneshot::channel();
        tokio::spawn(respond_to_browser(stream, rx));
        let mut bytes = vec![0; pending_page().len()];
        client.read_exact(&mut bytes).await.unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert!(html.contains(&browser_text("accounts.oauth.authorizing")));
        assert!(
            !html.contains(&browser_text("common.shared.oauth.success"))
                && !html.contains("window.close")
        );
        (client, tx)
    }

    async fn final_page(mut client: TcpStream) -> String {
        let mut page = String::new();
        timeout(Duration::from_secs(3), client.read_to_string(&mut page))
            .await
            .unwrap()
            .unwrap();
        page
    }

    #[test]
    fn callback_notifies_before_releasing_waiter_and_skips_cancelled_flows() {
        let (sender, mut receiver) = oneshot::channel();
        let mut notified = false;
        deliver_callback(sender, Err("invalid state".into()), || {
            assert!(matches!(
                receiver.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            notified = true;
        })
        .unwrap();
        assert!(notified);
        assert!(matches!(receiver.try_recv(), Ok(Err(e)) if e == "invalid state"));

        let (sender, receiver) = oneshot::channel();
        drop(receiver);
        assert!(
            deliver_callback(sender, Err("cancelled".into()), || panic!("stale event")).is_err()
        );
    }

    #[tokio::test]
    async fn partial_callback_reports_failure_without_disclosing_request() {
        for stalled in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let mut client = TcpStream::connect(address).await.unwrap();
            let (mut socket, _) = listener.accept().await.unwrap();
            client.write_all(b"GET /oauth-callback?code=private-code&state=private-state HTTP/1.1\r\nHost: local").await.unwrap();
            if !stalled {
                client.shutdown().await.unwrap();
            }
            socket.readable().await.unwrap();
            let result =
                process_callback_request(&mut socket, address.port(), "private-state").await;
            let error = result.expect("partial request consumed").unwrap_err();
            assert!(error.contains(if stalled { "超时" } else { "不完整" }));
            drop(socket);
            let page = final_page(client).await;
            assert!(
                page.starts_with("HTTP/1.1 400")
                    && page.contains(&browser_text("common.shared.oauth.failed"))
            );
            assert!(!page.contains("private-") && !error.contains("private-"));
        }
    }

    #[tokio::test]
    async fn empty_preconnect_does_not_consume_the_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let probe = TcpStream::connect(address).await.unwrap();
        let (mut idle, _) = listener.accept().await.unwrap();
        drop(probe);
        assert!(process_callback_request(&mut idle, address.port(), "one")
            .await
            .is_none());
        let mut browser = TcpStream::connect(address).await.unwrap();
        let (mut callback, _) = listener.accept().await.unwrap();
        browser
            .write_all(
                b"GET /oauth-callback?code=test&state=one HTTP/1.1\r\nHost: localhost\r\n\r\n",
            )
            .await
            .unwrap();
        assert_eq!(
            process_callback_request(&mut callback, address.port(), "one").await,
            Some(Ok("test".into()))
        );
    }

    #[tokio::test]
    async fn only_saved_account_completes_browser_login() {
        let (client, tx) = browser().await;
        let (release, wait) = oneshot::channel::<()>();
        let task = tokio::spawn(finish_login(Some(tx), Ok(()), |_| async move {
            wait.await.unwrap();
            Ok(42)
        }));
        tokio::task::yield_now().await;
        assert_eq!(
            client.try_read(&mut [0; 1]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        release.send(()).unwrap();
        assert_eq!(task.await.unwrap().unwrap(), 42);
        let page = final_page(client).await;
        assert!(
            page.contains(&browser_text("common.shared.oauth.success"))
                && page.contains(&browser_text("common.shared.oauth.accountSaved"))
        );
    }

    #[tokio::test]
    async fn token_failure_never_saves_or_leaks_details() {
        let (client, tx) = browser().await;
        let result: Result<(), _> =
            finish_login(Some(tx), Err::<(), _>("private".into()), |_| async {
                panic!("should not save")
            })
            .await;
        assert_eq!(result.unwrap_err(), "private");
        let page = final_page(client).await;
        assert!(page.contains(&browser_text("common.shared.oauth.failed")));
        assert!(
            !page.contains("private")
                && !page.contains(&browser_text("common.shared.oauth.success"))
                && !page.contains("window.close")
        );
    }

    #[tokio::test]
    async fn profile_or_storage_error_is_not_success() {
        let (client, tx) = browser().await;
        let result = finish_login(Some(tx), Ok(()), |_| async {
            Err::<(), _>("private".into())
        })
        .await;
        assert!(result.is_err());
        let page = final_page(client).await;
        assert!(page.contains(&browser_text("common.shared.oauth.accountSaveFailed")));
        assert!(
            !page.contains("private")
                && !page.contains(&browser_text("common.shared.oauth.success"))
        );
    }

    #[tokio::test]
    async fn cancellation_does_not_claim_success() {
        let (client, tx) = browser().await;
        drop(tx);
        assert!(final_page(client)
            .await
            .contains(&browser_text("common.shared.oauth.checkInApp")));
    }

    #[tokio::test]
    async fn late_result_cannot_overwrite_timed_out_page() {
        let (client, tx) = browser().await;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(91)).await;
        tokio::task::yield_now().await;
        tokio::time::resume();
        assert!(final_page(client)
            .await
            .contains(&browser_text("common.shared.oauth.checkInApp")));
        assert!(tx.send(Outcome::Saved).is_err());
    }

    #[tokio::test]
    async fn manual_callback_requires_matching_state_and_preserves_save_result() {
        let callback =
            Url::parse("http://localhost:1234/oauth-callback?code=test&state=one").unwrap();
        assert!(extract_code_from_callback_url(&callback, "two").is_err());
        let code = extract_code_from_callback_url(&callback, "one").unwrap();
        assert_eq!(
            finish_login(None, Ok(code), |token| async { Ok(token) })
                .await
                .unwrap(),
            "test"
        );
    }

    #[test]
    fn google_oauth_error_callback_reports_specific_error_code() {
        let callback = Url::parse(
            "http://localhost:1234/oauth-callback?error=admin_policy_enforced&state=one",
        )
        .unwrap();
        assert_eq!(
            extract_code_from_callback_url(&callback, "one").unwrap_err(),
            "ANTIGRAVITY_OAUTH_GOOGLE_ERROR:admin_policy_enforced"
        );
        let unsafe_callback = Url::parse(
            "http://localhost:1234/oauth-callback?error=bad%20value%3Cscript%3E&state=one",
        )
        .unwrap();
        assert_eq!(
            extract_code_from_callback_url(&unsafe_callback, "one").unwrap_err(),
            "ANTIGRAVITY_OAUTH_GOOGLE_ERROR:badvaluescript"
        );
    }

    #[test]
    fn coordinator_discards_superseded_oauth_preparations() {
        let mut coord = OAuthFlowCoordinator::default();
        let unified_gen = coord.begin_prepare(OAuthFlowMode::Unified).unwrap_err();
        let concurrent_unified_gen = coord.begin_prepare(OAuthFlowMode::Unified).unwrap_err();
        assert_eq!(unified_gen, concurrent_unified_gen);

        // Cancel and switch to Standard before the Unified preparation finishes.
        coord.cancel();
        let standard_gen = coord.begin_prepare(OAuthFlowMode::Standard).unwrap_err();
        assert_ne!(standard_gen, unified_gen);
        assert!(coord
            .check_commit(OAuthFlowMode::Unified, unified_gen)
            .is_err());
        assert_eq!(
            coord.check_commit(OAuthFlowMode::Standard, standard_gen),
            Ok(None)
        );

        // Direct mode switch without explicit cancel also invalidates the previous generation.
        let next_unified_gen = coord.begin_prepare(OAuthFlowMode::Unified).unwrap_err();
        assert_ne!(next_unified_gen, standard_gen);
        assert!(coord
            .check_commit(OAuthFlowMode::Standard, standard_gen)
            .is_err());
        assert_eq!(
            coord.check_commit(OAuthFlowMode::Unified, next_unified_gen),
            Ok(None)
        );
    }
}
