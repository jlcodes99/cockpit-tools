use base64::{engine::general_purpose, Engine as _};
use chrono::{DateTime, Utc};
use rcgen::generate_simple_self_signed;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, Mutex as TokioMutex, Notify};
use tokio::time::{timeout, Duration};
use tokio_rustls::TlsAcceptor;

const START_CASCADE_PATH: &str = "/exa.language_server_pb.LanguageServerService/StartCascade";
const SEND_USER_CASCADE_MESSAGE_PATH: &str =
    "/exa.language_server_pb.LanguageServerService/SendUserCascadeMessage";
const GET_CASCADE_TRAJECTORY_PATH: &str =
    "/exa.language_server_pb.LanguageServerService/GetCascadeTrajectory";
const DELETE_CASCADE_TRAJECTORY_PATH: &str =
    "/exa.language_server_pb.LanguageServerService/DeleteCascadeTrajectory";
pub const INTERNAL_PREPARE_START_CONTEXT_PATH: &str = "/__ag_internal__/wakeup/prepareStartContext";
pub const INTERNAL_HEALTH_CHECK_PATH: &str = "/__ag_internal__/wakeup/health";
pub const INTERNAL_START_CONTEXT_ID_HEADER: &str = "x-ag-wakeup-context-id";

const PREPARED_START_CONTEXT_TTL_SECS: i64 = 60;

const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HTTP_REQUEST_BYTES: usize = 512 * 1024;
// 低于唤醒客户端 30s HTTP 请求超时窗口，保证极端卡死时网关能先返回明确超时原因。
const OFFICIAL_LS_START_TIMEOUT: Duration = Duration::from_secs(25);
const OFFICIAL_LS_STDERR_CALLBACK_GRACE: Duration = Duration::from_millis(150);
const OFFICIAL_LS_STDERR_INIT_FALLBACK_DELAY: Duration = Duration::from_millis(2500);
const OFFICIAL_LS_EXTENSION_BIND_TIMEOUT: Duration = Duration::from_secs(8);
const LOCAL_GATEWAY_BIND_TIMEOUT: Duration = Duration::from_secs(8);
const LOCAL_GATEWAY_TLS_SETUP_TIMEOUT: Duration = Duration::from_secs(8);
const OFFICIAL_LS_CLOUD_CODE_DAILY: &str = "https://daily-cloudcode-pa.googleapis.com";
const OFFICIAL_LS_CLOUD_CODE_PROD: &str = "https://cloudcode-pa.googleapis.com";
const OFFICIAL_LS_DEFAULT_APP_DATA_DIR: &str = "antigravity-ide";
const STANDALONE_LS_APP_DATA_DIR: &str = "cockpit-antigravity-wakeup";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static LOCAL_GATEWAY_BASE_URL: OnceLock<TokioMutex<Option<String>>> = OnceLock::new();
static LOCAL_GATEWAY_START_LOCK: OnceLock<TokioMutex<()>> = OnceLock::new();

fn local_gateway_store() -> &'static TokioMutex<Option<String>> {
    LOCAL_GATEWAY_BASE_URL.get_or_init(|| TokioMutex::new(None))
}

fn local_gateway_start_lock() -> &'static TokioMutex<()> {
    LOCAL_GATEWAY_START_LOCK.get_or_init(|| TokioMutex::new(()))
}

#[derive(Debug, Clone)]
struct PreparedStartContext {
    account_id: String,
    prepared_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareStartContextRequest {
    account_id: String,
    #[serde(default)]
    context_id: Option<String>,
}

#[derive(Debug, Default)]
struct PendingStartContexts {
    keyed: HashMap<String, PreparedStartContext>,
    legacy_fifo: VecDeque<PreparedStartContext>,
}

impl PendingStartContexts {
    fn prune_expired(&mut self, now: DateTime<Utc>) {
        self.keyed.retain(|_, ctx| {
            now.signed_duration_since(ctx.prepared_at).num_seconds()
                <= PREPARED_START_CONTEXT_TTL_SECS
        });
        while let Some(front) = self.legacy_fifo.front() {
            if now.signed_duration_since(front.prepared_at).num_seconds()
                > PREPARED_START_CONTEXT_TTL_SECS
            {
                let _ = self.legacy_fifo.pop_front();
                continue;
            }
            break;
        }
    }

    fn insert(&mut self, context_id: Option<&str>, ctx: PreparedStartContext) {
        self.prune_expired(ctx.prepared_at);
        if let Some(id) = context_id.map(str::trim).filter(|value| !value.is_empty()) {
            self.keyed.insert(id.to_string(), ctx);
        } else {
            self.legacy_fifo.push_back(ctx);
        }
    }

    fn take(
        &mut self,
        context_id: Option<&str>,
        now: DateTime<Utc>,
    ) -> Option<PreparedStartContext> {
        self.prune_expired(now);
        if let Some(id) = context_id.map(str::trim).filter(|value| !value.is_empty()) {
            // Explicit context IDs must never fall back to another account's queued entry.
            self.keyed.remove(id)
        } else {
            self.legacy_fifo.pop_front()
        }
    }
}

fn pending_start_contexts() -> &'static Mutex<PendingStartContexts> {
    static PENDING: OnceLock<Mutex<PendingStartContexts>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(PendingStartContexts::default()))
}

fn pop_prepared_start_context(
    context_id: Option<&str>,
) -> Result<Option<PreparedStartContext>, String> {
    let mut guard = pending_start_contexts()
        .lock()
        .map_err(|_| "准备上下文锁失败".to_string())?;
    Ok(guard.take(context_id, Utc::now()))
}

fn parse_json_object_body(body: &[u8], name: &str) -> Result<Value, (u16, String)> {
    if body.is_empty() {
        return Ok(json!({}));
    }

    let payload: Value =
        serde_json::from_slice(body).map_err(|e| (400, format!("{} 请求体无效: {}", name, e)))?;
    if !payload.is_object() {
        return Err((400, format!("{} 请求体必须为 JSON object", name)));
    }
    Ok(payload)
}

fn extract_required_cascade_id(payload: &Value, name: &str) -> Result<String, (u16, String)> {
    let cascade_id = payload
        .get("cascadeId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| (400, format!("{} 缺少 cascadeId", name)))?;
    Ok(cascade_id.to_string())
}

fn get_official_ls_session(cascade_id: &str) -> Result<Arc<OfficialLsCascadeSession>, String> {
    let guard = official_ls_sessions()
        .lock()
        .map_err(|_| "官方 LS 会话映射锁失败".to_string())?;
    guard
        .get(cascade_id)
        .cloned()
        .ok_or_else(|| format!("会话不存在: {}", cascade_id))
}

fn remove_official_ls_session(
    cascade_id: &str,
) -> Result<Option<Arc<OfficialLsCascadeSession>>, String> {
    let mut guard = official_ls_sessions()
        .lock()
        .map_err(|_| "官方 LS 会话映射锁失败".to_string())?;
    Ok(guard.remove(cascade_id))
}

async fn shutdown_official_ls_session(session: &Arc<OfficialLsCascadeSession>) {
    let mut process_guard = session.process.lock().await;
    if let Some(mut process) = process_guard.take() {
        process.shutdown().await;
    }
}

async fn start_official_ls_cascade_session(
    prepared: PreparedStartContext,
    start_body: &Value,
) -> Result<(Value, Arc<OfficialLsCascadeSession>), String> {
    let (egress_proxy_url, token) = ensure_wakeup_account_token(&prepared.account_id).await?;
    let mut ls = start_official_ls_process(
        &prepared.account_id,
        &token,
        egress_proxy_url.as_deref(),
    )
    .await?;
    let client = build_official_ls_local_client(30)?;
    let base_url = format!("https://127.0.0.1:{}", ls.started.https_port);
    let start_resp = match post_start_cascade_to_official_ls(
        &client,
        &base_url,
        &ls.ls_csrf_token,
        start_body,
    )
    .await
    {
        Ok(v) => v,
        Err(err) => {
            ls.shutdown().await;
            return Err(err);
        }
    };

    start_resp
        .get("cascadeId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "官方 LS StartCascade 未返回 cascadeId".to_string())?;

    let session = Arc::new(OfficialLsCascadeSession {
        account_id: prepared.account_id,
        client,
        base_url,
        ls_csrf_token: ls.ls_csrf_token.clone(),
        process: TokioMutex::new(Some(ls)),
    });

    Ok((start_resp, session))
}

async fn proxy_official_ls_session_json_request(
    session: &OfficialLsCascadeSession,
    path: &str,
    body: &Value,
) -> Result<Value, String> {
    post_json_to_official_ls(
        &session.client,
        &session.base_url,
        &session.ls_csrf_token,
        path,
        body,
    )
    .await
}

fn json_response(status_code: u16, status_text: &str, body: &Value) -> Vec<u8> {
    let body_bytes = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n\r\n",
        status_code,
        status_text,
        body_bytes.len()
    );
    let mut resp = headers.into_bytes();
    resp.extend_from_slice(&body_bytes);
    resp
}

fn text_response(status_code: u16, status_text: &str, body: &str, content_type: &str) -> Vec<u8> {
    let body_bytes = body.as_bytes();
    let headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n\r\n",
        status_code, status_text, content_type, body_bytes.len()
    );
    let mut resp = headers.into_bytes();
    resp.extend_from_slice(body_bytes);
    resp
}

fn options_response() -> Vec<u8> {
    text_response(200, "OK", "", "text/plain; charset=utf-8")
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|idx| idx + 4)
}

fn parse_content_length(header_bytes: &[u8]) -> Result<usize, String> {
    let header_text = String::from_utf8_lossy(header_bytes);
    for line in header_text.lines() {
        let mut parts = line.splitn(2, ':');
        let Some(name) = parts.next() else { continue };
        let Some(value) = parts.next() else { continue };
        if name.trim().eq_ignore_ascii_case("content-length") {
            return value
                .trim()
                .parse::<usize>()
                .map_err(|e| format!("非法 Content-Length: {}", e));
        }
    }
    Ok(0)
}

async fn read_http_request<R>(stream: &mut R) -> Result<Vec<u8>, String>
where
    R: AsyncRead + Unpin,
{
    let mut buffer = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let bytes_read = timeout(REQUEST_READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .map_err(|_| "读取网关请求超时".to_string())?
            .map_err(|e| format!("读取网关请求失败: {}", e))?;

        if bytes_read == 0 {
            break;
        }

        buffer.extend_from_slice(&chunk[..bytes_read]);
        if buffer.len() > MAX_HTTP_REQUEST_BYTES {
            return Err("请求体过大".to_string());
        }

        if header_end.is_none() {
            if let Some(end) = find_header_end(&buffer) {
                content_length = parse_content_length(&buffer[..end])?;
                header_end = Some(end);
            }
        }

        if let Some(end) = header_end {
            if buffer.len() >= end.saturating_add(content_length) {
                return Ok(buffer[..(end + content_length)].to_vec());
            }
        }
    }

    Err("请求不完整".to_string())
}

#[derive(Debug)]
struct ParsedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn parse_http_request(raw: &[u8]) -> Result<ParsedRequest, String> {
    let Some(header_end) = find_header_end(raw) else {
        return Err("缺少 HTTP 头结束标记".to_string());
    };
    let header_text = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = header_text.lines();
    let request_line = lines.next().ok_or_else(|| "请求行为空".to_string())?.trim();

    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "请求行缺少 method".to_string())?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| "请求行缺少 target".to_string())?
        .to_string();

    let mut headers = HashMap::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, ':');
        let Some(name) = parts.next() else { continue };
        let Some(value) = parts.next() else { continue };
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    Ok(ParsedRequest {
        method,
        target,
        headers,
        body: raw[header_end..].to_vec(),
    })
}

fn normalize_path(target: &str) -> String {
    if target.starts_with("http://") || target.starts_with("https://") {
        if let Ok(url) = url::Url::parse(target) {
            return url.path().to_string();
        }
    }
    if let Ok(url) = url::Url::parse(&format!("http://localhost{}", target)) {
        return url.path().to_string();
    }
    target.to_string()
}

fn rpc_method_name_from_path(path: &str) -> &str {
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path);
    last.split(':').next().unwrap_or(last)
}

fn path_matches_rpc_method(path: &str, method_name: &str) -> bool {
    rpc_method_name_from_path(path) == method_name
}

#[derive(Debug, Clone, Copy)]
struct OfficialLsStartedInfo {
    https_port: u16,
    http_port: u16,
    lsp_port: u16,
}

struct OfficialLsExtensionServerState {
    csrf_token: String,
    uss_oauth_topic_bytes: Vec<u8>,
    empty_topic_bytes: Vec<u8>,
    started_sender: Mutex<Option<oneshot::Sender<OfficialLsStartedInfo>>>,
    shutdown_notify: Arc<Notify>,
}

struct OfficialLsExtensionServerHandle {
    port: u16,
    csrf_token: String,
    started_receiver: oneshot::Receiver<OfficialLsStartedInfo>,
    shutdown_notify: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for OfficialLsExtensionServerHandle {
    fn drop(&mut self) {
        self.shutdown_notify.notify_waiters();
        self.task.abort();
    }
}

struct OfficialLsProcessHandle {
    child: Child,
    stdout_task: Option<tokio::task::JoinHandle<()>>,
    stderr_task: Option<tokio::task::JoinHandle<()>>,
    extension_server: OfficialLsExtensionServerHandle,
    started: OfficialLsStartedInfo,
    ls_csrf_token: String,
    isolated_gemini_dir: Option<tempfile::TempDir>,
}

struct OfficialLsCascadeSession {
    account_id: String,
    client: reqwest::Client,
    base_url: String,
    ls_csrf_token: String,
    process: TokioMutex<Option<OfficialLsProcessHandle>>,
}

fn official_ls_sessions() -> &'static Mutex<HashMap<String, Arc<OfficialLsCascadeSession>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<OfficialLsCascadeSession>>>> =
        OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

const APP_PATH_NOT_FOUND_PREFIX: &str = "APP_PATH_NOT_FOUND:";

fn app_path_missing_error(app: &str) -> String {
    format!("{}{}", APP_PATH_NOT_FOUND_PREFIX, app)
}

#[cfg(target_os = "macos")]
fn normalize_macos_app_root(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let path_str = path.to_string_lossy();
    let app_idx = path_str.find(".app")?;
    let root = &path_str[..app_idx + 4];
    let root_path = std::path::PathBuf::from(root);
    if root_path.exists() {
        Some(root_path)
    } else {
        None
    }
}

fn resolve_configured_antigravity_root(path_str: &str) -> Option<std::path::PathBuf> {
    let raw = path_str.trim();
    if raw.is_empty() {
        return None;
    }

    let original_path = std::path::PathBuf::from(raw);
    let resolved_path =
        std::fs::canonicalize(&original_path).unwrap_or_else(|_| original_path.clone());

    #[cfg(target_os = "macos")]
    {
        if let Some(root) = normalize_macos_app_root(&original_path)
            .or_else(|| normalize_macos_app_root(&resolved_path))
        {
            return Some(root);
        }
    }

    #[cfg(any(target_os = "linux", test))]
    {
        return crate::modules::process::antigravity_install_root_from_path(&resolved_path);
    }

    #[cfg(not(any(target_os = "linux", test)))]
    {
        if resolved_path.is_file() {
            return resolved_path.parent().map(std::path::Path::to_path_buf);
        }
        if resolved_path.is_dir() {
            return Some(resolved_path);
        }
        None
    }
}

#[cfg(test)]
mod configured_antigravity_root_tests {
    use super::{
        antigravity_extension_bin_dir, configure_official_ls_auth, resolve_configured_antigravity_root,
        resolve_official_ls_runtime, standalone_ls_binary, Command,
    };
    use std::path::{Path, PathBuf};

    struct RootTestDir(PathBuf);

    impl RootTestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "cockpit-tools-wakeup-antigravity-root-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create wakeup root test directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for RootTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn bin_antigravity_launcher_resolves_install_root() {
        let install = RootTestDir::new("bin-launcher");
        let launcher = install.path().join("bin").join("antigravity-ide");
        std::fs::create_dir_all(launcher.parent().expect("launcher parent"))
            .expect("create launcher directory");
        std::fs::write(&launcher, b"launcher").expect("write launcher");

        assert_eq!(
            resolve_configured_antigravity_root(&launcher.to_string_lossy()),
            Some(std::fs::canonicalize(install.path()).expect("canonicalize install root"))
        );
    }

    #[test]
    fn bin_directory_resolves_install_root() {
        let install = RootTestDir::new("bin-directory");
        let bin = install.path().join("bin");
        let launcher = bin.join("antigravity-ide");
        std::fs::create_dir_all(&bin).expect("create bin directory");
        std::fs::write(&launcher, b"launcher").expect("write launcher");

        assert_eq!(
            resolve_configured_antigravity_root(&bin.to_string_lossy()),
            Some(std::fs::canonicalize(install.path()).expect("canonicalize install root"))
        );
    }

    #[test]
    fn wakeup_distinguishes_missing_ide_from_missing_language_server() {
        assert_eq!(
            resolve_official_ls_runtime(None, || None).map(|runtime| runtime.binary),
            Err("APP_PATH_NOT_FOUND:antigravity".into())
        );

        let install = RootTestDir::new("language-server");
        let bin = antigravity_extension_bin_dir(install.path());
        assert_eq!(
            resolve_official_ls_runtime(Some(install.path()), || None).map(|runtime| runtime.binary),
            Err(format!("WAKEUP_OFFICIAL_LS_UNAVAILABLE:{}", bin.display()))
        );

        let name = if cfg!(target_os = "windows") {
            "language_server_windows_x64.exe"
        } else {
            "language_server"
        };
        let server = bin.join(name);
        std::fs::create_dir_all(&bin).expect("create extension bin directory");
        std::fs::write(&server, b"fixture").expect("write language server fixture");
        assert_eq!(
            resolve_official_ls_runtime(Some(install.path()), || panic!("IDE already has a server"))
                .map(|runtime| runtime.binary),
            Ok(server),
        );
    }

    #[test]
    fn wakeup_uses_standalone_server_when_ide_has_no_bundled_server() {
        let ide = RootTestDir::new("ide-without-server");
        let desktop = RootTestDir::new("standalone-server");
        let binary = standalone_ls_binary(desktop.path());
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::write(&binary, b"fixture").unwrap();

        for ide_root in [Some(ide.path()), None] {
            let runtime = resolve_official_ls_runtime(ide_root, || Some(desktop.0.clone())).unwrap();
            assert_eq!(runtime.binary, binary);
            assert!(runtime.standalone);
        }
    }

    #[test]
    fn wakeup_only_passes_the_account_token_to_standalone_auth() {
        for (standalone, expected_flag) in [(false, "--enable_lsp"), (true, "--standalone")] {
            let mut command = Command::new("language_server");
            let token = "fixture-access-token";
            configure_official_ls_auth(&mut command, standalone, token);
            assert_eq!(
                command.as_std().get_args().collect::<Vec<_>>(),
                [std::ffi::OsStr::new(expected_flag)]
            );
            let child_token = command
                .as_std()
                .get_envs()
                .find(|(key, _)| *key == "JETSKI_OAUTH_TOKEN")
                .and_then(|(_, value)| value);
            assert_eq!(child_token, standalone.then(|| std::ffi::OsStr::new(token)));
        }
    }

    #[test]
    fn standalone_ls_identity_omits_hub_subclient_so_token_env_is_not_bypassed() {
        let mut command = Command::new("language_server");
        configure_official_ls_auth(&mut command, true, "account-b-token");
        super::configure_standalone_ls_identity(&mut command, Some("2.35.2"));

        let args: Vec<&str> = command
            .as_std()
            .get_args()
            .map(|arg| arg.to_str().expect("utf-8 arg"))
            .collect();
        assert_eq!(
            args,
            [
                "--standalone",
                "--override_ide_name",
                "antigravity",
                "--override_ide_version",
                "2.35.2",
                "--override_user_agent_name",
                "antigravity",
            ]
        );
        assert!(
            !args.iter().any(|arg| *arg == "--subclient_type" || *arg == "hub"),
            "standalone LS must not enable Hub mode, which reads system credentials instead of JETSKI_OAUTH_TOKEN"
        );
    }

    #[test]
    fn prepared_start_contexts_keyed_lookup_never_cross_binds_after_abandoned_start() {
        let now = chrono::Utc::now();
        let mut contexts = super::PendingStartContexts::default();
        contexts.insert(
            Some("ctx-failed-a"),
            super::PreparedStartContext {
                account_id: "account-tos-a".to_string(),
                prepared_at: now,
            },
        );
        contexts.insert(
            Some("ctx-good-b"),
            super::PreparedStartContext {
                account_id: "account-good-b".to_string(),
                prepared_at: now,
            },
        );
        contexts.insert(
            None,
            super::PreparedStartContext {
                account_id: "account-legacy".to_string(),
                prepared_at: now,
            },
        );

        let popped_b = contexts
            .take(Some("ctx-good-b"), now)
            .expect("keyed context for B must resolve directly to B");
        assert_eq!(popped_b.account_id, "account-good-b");

        assert!(
            contexts.take(Some("ctx-missing"), now).is_none(),
            "missing keyed context must not fall back to another account's pending context"
        );

        let popped_legacy = contexts
            .take(None, now)
            .expect("legacy FIFO caller still pops its own entry");
        assert_eq!(popped_legacy.account_id, "account-legacy");

        let expired_time =
            now + chrono::Duration::seconds(super::PREPARED_START_CONTEXT_TTL_SECS + 5);
        assert!(
            contexts.take(Some("ctx-failed-a"), expired_time).is_none(),
            "expired keyed context must be pruned"
        );
    }

    #[test]
    fn official_ls_proxy_injects_account_egress_with_loopback_bypass_and_rejects_invalid() {
        let mut command = Command::new("language_server");
        super::configure_official_ls_proxy(
            &mut command,
            super::OFFICIAL_LS_CLOUD_CODE_DAILY,
            Some(" socks5://127.0.0.1:19009 "),
        )
        .expect("valid egress proxy should succeed");

        let envs: std::collections::HashMap<_, _> = command
            .as_std()
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_str()?.to_string(), v?.to_str()?.to_string())))
            .collect();
        for key in [
            "http_proxy",
            "https_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ] {
            assert_eq!(
                envs.get(key).map(String::as_str),
                Some("socks5://127.0.0.1:19009"),
                "missing proxy env {key}"
            );
        }
        for key in ["no_proxy", "NO_PROXY"] {
            let value = envs.get(key).expect("loopback no_proxy must be present");
            assert!(value.contains("127.0.0.1") && value.contains("localhost"));
        }

        let mut invalid_cmd = Command::new("language_server");
        assert!(
            super::configure_official_ls_proxy(
                &mut invalid_cmd,
                super::OFFICIAL_LS_CLOUD_CODE_DAILY,
                Some("://invalid-proxy"),
            )
            .is_err(),
            "invalid account egress proxy must fail instead of falling back to direct"
        );
    }

    #[test]
    fn isolated_standalone_gemini_dirs_are_unique_and_cleaned_on_drop() {
        assert!(
            super::create_isolated_standalone_gemini_dir(false)
                .unwrap()
                .is_none()
        );
        let dir_a = super::create_isolated_standalone_gemini_dir(true)
            .unwrap()
            .expect("standalone session should allocate isolated gemini dir");
        let dir_b = super::create_isolated_standalone_gemini_dir(true)
            .unwrap()
            .expect("second standalone session should allocate distinct isolated gemini dir");
        let path_a = dir_a.path().to_path_buf();
        let path_b = dir_b.path().to_path_buf();
        assert_ne!(path_a, path_b);
        assert!(path_a.is_dir() && path_b.is_dir());
        drop(dir_a);
        drop(dir_b);
        assert!(!path_a.exists() && !path_b.exists());
    }

    #[tokio::test]
    async fn wakeup_account_token_resolves_managed_proxy_and_respects_clear_tombstone() {
        let _env = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let root = tempfile::tempdir().unwrap();
        let keys = ["COCKPIT_TOOLS_TEST_DATA_DIR", "COCKPIT_TOOLS_DATA_DIR"];
        let previous = keys.map(std::env::var_os);
        struct Restore([Option<std::ffi::OsString>; 2]);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, old) in ["COCKPIT_TOOLS_TEST_DATA_DIR", "COCKPIT_TOOLS_DATA_DIR"]
                    .into_iter()
                    .zip(&self.0)
                {
                    match old {
                        Some(val) => std::env::set_var(key, val),
                        None => std::env::remove_var(key),
                    }
                }
            }
        }
        let _restore = Restore(previous);
        for key in keys {
            std::env::set_var(key, root.path());
        }

        let mut account = crate::modules::account::upsert_account(
            "wakeup-proxy@fixture.invalid".to_string(),
            Some("wakeup-proxy".to_string()),
            crate::models::token::TokenData::new(
                "fresh-access-token".to_string(),
                "fresh-refresh-token".to_string(),
                3600,
                None,
                None,
                None,
            ),
        )
        .unwrap();
        account.egress_proxy_url = Some("http://127.0.0.1:18888".to_string());
        crate::modules::account::save_account(&account).unwrap();

        let (resolved_legacy, _) = super::ensure_wakeup_account_token(&account.id)
            .await
            .expect("legacy egress proxy should resolve when no managed route exists");
        assert_eq!(resolved_legacy.as_deref(), Some("http://127.0.0.1:18888/"));

        crate::modules::antigravity_proxy::clear(account.id.clone())
            .await
            .expect("clearing antigravity proxy should write tombstone");
        // Simulate a stale account struct write keeping the legacy field on disk.
        crate::modules::account::save_account(&account).unwrap();
        let (resolved_cleared, _) = super::ensure_wakeup_account_token(&account.id)
            .await
            .expect("cleared tombstone should suppress legacy egress proxy");
        assert_eq!(resolved_cleared, None);
    }
}

fn antigravity_extension_dir(root: &std::path::Path) -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    {
        return root
            .join("Contents")
            .join("Resources")
            .join("app")
            .join("extensions")
            .join("antigravity");
    }
    #[cfg(not(target_os = "macos"))]
    {
        return root
            .join("resources")
            .join("app")
            .join("extensions")
            .join("antigravity");
    }
}

fn antigravity_extension_bin_dir(root: &std::path::Path) -> std::path::PathBuf {
    antigravity_extension_dir(root).join("bin")
}

#[cfg(target_os = "macos")]
fn default_antigravity_app_root() -> std::path::PathBuf {
    std::path::PathBuf::from("/Applications/Antigravity IDE.app")
}

#[cfg(target_os = "windows")]
fn default_antigravity_app_root() -> std::path::PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join("Programs")
        .join("Antigravity IDE")
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn default_antigravity_app_root() -> std::path::PathBuf {
    std::path::PathBuf::from("/usr/share/antigravity-ide")
}

fn find_official_ls_binary_under(root: &std::path::Path) -> Option<std::path::PathBuf> {
    let bin_dir = antigravity_extension_bin_dir(root);

    #[cfg(target_os = "windows")]
    let preferred = [
        "language_server_windows_x64.exe",
        "language_server_windows_arm64.exe",
        "language_server_windows.exe",
    ];
    #[cfg(target_os = "macos")]
    let preferred = [
        "language_server_macos_arm",
        "language_server_macos_x64",
        "language_server_macos",
        "language_server_darwin_arm64",
        "language_server_darwin_x64",
        "language_server_darwin",
        "language_server",
    ];
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let preferred = [
        "language_server_linux_x64",
        "language_server_linux_arm64",
        "language_server_linux",
        "language_server",
    ];

    for name in preferred {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let mut dynamic_candidates: Vec<std::path::PathBuf> = Vec::new();
    let bin_dir = antigravity_extension_bin_dir(root);
    let entries = std::fs::read_dir(bin_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with("language_server") {
            continue;
        }
        #[cfg(target_os = "windows")]
        if !lower.ends_with(".exe") {
            continue;
        }
        dynamic_candidates.push(path);
    }

    dynamic_candidates.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    dynamic_candidates.into_iter().next()
}

fn standalone_ls_binary(root: &std::path::Path) -> std::path::PathBuf {
    let resources = if cfg!(target_os = "macos") {
        root.join("Contents").join("Resources")
    } else {
        root.join("resources")
    };
    resources.join("bin").join(if cfg!(target_os = "windows") {
        "language_server.exe"
    } else {
        "language_server"
    })
}

fn standalone_ls_root(binary: &std::path::Path) -> Option<&std::path::Path> {
    binary
        .ancestors()
        .nth(if cfg!(target_os = "macos") { 4 } else { 3 })
        .filter(|root| standalone_ls_binary(root) == binary)
}

struct OfficialLsRuntime {
    binary: std::path::PathBuf,
    standalone: bool,
}

fn resolve_official_ls_runtime(
    ide_root: Option<&std::path::Path>,
    desktop_root: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Result<OfficialLsRuntime, String> {
    if let Some(binary) = ide_root.and_then(find_official_ls_binary_under) {
        return Ok(OfficialLsRuntime {
            binary,
            standalone: false,
        });
    }

    let desktop_binary = desktop_root().map(|root| standalone_ls_binary(&root));
    if let Some(binary) = desktop_binary.as_ref().filter(|path| path.is_file()) {
        return Ok(OfficialLsRuntime {
            binary: binary.clone(),
            standalone: true,
        });
    }

    let paths = ide_root
        .map(antigravity_extension_bin_dir)
        .into_iter()
        .chain(desktop_binary.and_then(|path| path.parent().map(std::path::Path::to_path_buf)))
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    if paths.is_empty() {
        Err(app_path_missing_error("antigravity"))
    } else {
        Err(format!("WAKEUP_OFFICIAL_LS_UNAVAILABLE:{}", paths.join(" · ")))
    }
}

fn official_ls_runtime() -> Result<OfficialLsRuntime, String> {
    if let Ok(v) = std::env::var("AG_WAKEUP_OFFICIAL_LS_BINARY_PATH") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            let binary = std::path::PathBuf::from(trimmed);
            let standalone = standalone_ls_root(&binary).is_some();
            return Ok(OfficialLsRuntime { binary, standalone });
        }
    }

    let config = crate::modules::config::get_user_config();
    let ide_root = resolve_configured_antigravity_root(&config.antigravity_app_path).or_else(|| {
        let root = default_antigravity_app_root();
        root.is_dir().then_some(root)
    });
    resolve_official_ls_runtime(ide_root.as_deref(), || {
        resolve_configured_antigravity_root(&config.antigravity_legacy_app_path).or_else(|| {
            let detected = crate::modules::process::detect_antigravity_legacy_exec_path()?;
            resolve_configured_antigravity_root(detected.to_str()?)
        })
    })
}

pub fn ensure_official_ls_binary_ready() -> Result<String, String> {
    Ok(official_ls_runtime()?.binary.to_string_lossy().into_owned())
}

fn official_ls_cloud_code_endpoint(token: &crate::models::token::TokenData) -> &'static str {
    if token.is_gcp_tos == Some(true) {
        OFFICIAL_LS_CLOUD_CODE_PROD
    } else {
        OFFICIAL_LS_CLOUD_CODE_DAILY
    }
}

fn official_ls_app_data_dir_name(standalone: bool) -> String {
    if let Ok(v) = std::env::var("AG_WAKEUP_OFFICIAL_LS_APP_DATA_DIR") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let default = if standalone {
        STANDALONE_LS_APP_DATA_DIR
    } else {
        OFFICIAL_LS_DEFAULT_APP_DATA_DIR
    };
    default.into()
}

pub(crate) fn official_antigravity_root_for_version() -> Option<std::path::PathBuf> {
    let user_config = crate::modules::config::get_user_config();
    if let Some(root) = resolve_configured_antigravity_root(user_config.antigravity_app_path.trim())
    {
        return Some(root);
    }

    #[cfg(target_os = "macos")]
    {
        let default_root = default_antigravity_app_root();
        if default_root.exists() {
            return Some(default_root);
        }
    }

    None
}

fn official_antigravity_info_plist_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        return official_antigravity_root_for_version()
            .map(|root| root.join("Contents").join("Info.plist"));
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn read_json_string_field(path: &std::path::Path, key: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&content).ok()?;
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn official_antigravity_product_json_path() -> Option<std::path::PathBuf> {
    let root = official_antigravity_root_for_version()?;
    #[cfg(target_os = "macos")]
    let candidates = [
        root.join("Contents")
            .join("Resources")
            .join("app")
            .join("product.json"),
        root.join("resources").join("app").join("product.json"),
        root.join("app").join("product.json"),
    ];
    #[cfg(not(target_os = "macos"))]
    let candidates = [
        root.join("resources").join("app").join("product.json"),
        root.join("app").join("product.json"),
    ];

    for path in candidates {
        if path.exists() {
            return Some(path);
        }
    }

    None
}

fn parse_version_from_plutil_output(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("\"CFBundleShortVersionString\"") {
            continue;
        }
        let Some(version) = line.split("=>").nth(1) else {
            continue;
        };
        let version = version.trim().trim_matches('"');
        if !version.is_empty() {
            return Some(version.to_string());
        }
    }
    None
}

fn official_antigravity_extension_path() -> String {
    let user_config = crate::modules::config::get_user_config();
    if let Some(root) = resolve_configured_antigravity_root(user_config.antigravity_app_path.trim())
    {
        let ext_path = antigravity_extension_dir(&root);
        if ext_path.exists() {
            return ext_path.to_string_lossy().to_string();
        }
        return root.to_string_lossy().to_string();
    }

    let default_root = default_antigravity_app_root();
    let default_ext_path = antigravity_extension_dir(&default_root);
    if default_ext_path.exists() {
        return default_ext_path.to_string_lossy().to_string();
    }
    default_root.to_string_lossy().to_string()
}

pub(crate) fn official_antigravity_app_version() -> String {
    if let Ok(v) = std::env::var("AG_WAKEUP_OFFICIAL_APP_VERSION") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if let Some(product_json_path) = official_antigravity_product_json_path() {
        if let Some(version) = read_json_string_field(&product_json_path, "ideVersion")
            .or_else(|| read_json_string_field(&product_json_path, "version"))
        {
            return version;
        }
    }

    let plist_path = official_antigravity_info_plist_path();
    if let Some(plist_path) = plist_path {
        let output = std::process::Command::new("plutil")
            .arg("-p")
            .arg(&plist_path)
            .output();
        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(version) = parse_version_from_plutil_output(&text) {
                    return version;
                }
            }
        }
    }

    // 未读取到官方安装版本时，不再返回写死版本号。
    String::new()
}

fn build_official_ls_metadata_bytes() -> Vec<u8> {
    use crate::utils::protobuf::{encode_len_delim_field, encode_varint};

    let mut out = Vec::new();
    let push_str = |buf: &mut Vec<u8>, field_num: u32, value: &str| {
        if value.is_empty() {
            return;
        }
        buf.extend(encode_len_delim_field(field_num, value.as_bytes()));
    };

    // exa.codeium_common_pb.Metadata
    // 1=ide_name, 7=ide_version, 12=extension_name, 17=extension_path, 4=locale, 24=device_fingerprint
    push_str(&mut out, 1, "Antigravity IDE");
    push_str(&mut out, 7, &official_antigravity_app_version());
    push_str(&mut out, 17, &official_antigravity_extension_path());
    push_str(&mut out, 12, "antigravity");
    push_str(
        &mut out,
        4,
        &std::env::var("LANG")
            .ok()
            .and_then(|v| v.split('.').next().map(|s| s.replace('_', "-")))
            .unwrap_or_else(|| "zh-CN".to_string()),
    );
    push_str(&mut out, 24, &uuid::Uuid::new_v4().to_string());

    // ensure the message is not empty to avoid LS startup error
    if out.is_empty() {
        out.extend(encode_varint(0));
    }

    out
}

fn build_uss_oauth_topic_bytes(token: &crate::models::token::TokenData) -> Vec<u8> {
    let expiry = token.expiry_timestamp.max(0);
    let oauth_info = crate::utils::protobuf::create_oauth_info_with_metadata(
        &token.access_token,
        &token.refresh_token,
        expiry,
        token.is_gcp_tos,
        token.id_token.as_deref(),
        token.email.as_deref(),
    );
    let oauth_info_b64 = general_purpose::STANDARD.encode(oauth_info);

    // exa.unified_state_sync_pb.Topic
    // Topic.data -> map<string, Row>
    // Row.value stores base64(oauth_info)
    let row = crate::utils::protobuf::encode_string_field(1, &oauth_info_b64);
    let entry = [
        crate::utils::protobuf::encode_string_field(1, "oauthTokenInfoSentinelKey"),
        crate::utils::protobuf::encode_len_delim_field(2, &row),
    ]
    .concat();
    crate::utils::protobuf::encode_len_delim_field(1, &entry)
}

fn build_unified_state_sync_update_initial_state(topic_bytes: &[u8]) -> Vec<u8> {
    // exa.extension_server_pb.UnifiedStateSyncUpdate: field 1 = initial_state (Topic)
    crate::utils::protobuf::encode_len_delim_field(1, topic_bytes)
}

fn parse_official_ls_started_request(body: &[u8]) -> Result<OfficialLsStartedInfo, String> {
    let mut offset = 0usize;
    let mut https_port: Option<u16> = None;
    let mut http_port: Option<u16> = None;
    let mut lsp_port: Option<u16> = None;

    while offset < body.len() {
        let (tag, new_offset) = crate::utils::protobuf::read_varint(body, offset)?;
        let wire_type = (tag & 7) as u8;
        let field_num = (tag >> 3) as u32;

        match (field_num, wire_type) {
            (1, 0) => {
                let (v, end) = crate::utils::protobuf::read_varint(body, new_offset)?;
                https_port = u16::try_from(v).ok();
                offset = end;
                continue;
            }
            (2, 0) => {
                let (v, end) = crate::utils::protobuf::read_varint(body, new_offset)?;
                lsp_port = u16::try_from(v).ok();
                offset = end;
                continue;
            }
            (5, 0) => {
                let (v, end) = crate::utils::protobuf::read_varint(body, new_offset)?;
                http_port = u16::try_from(v).ok();
                offset = end;
                continue;
            }
            _ => {}
        }

        offset = crate::utils::protobuf::skip_field(body, new_offset, wire_type)?;
    }

    Ok(OfficialLsStartedInfo {
        https_port: https_port
            .ok_or_else(|| "LanguageServerStarted 缺少 https_port".to_string())?,
        http_port: http_port.unwrap_or(0),
        lsp_port: lsp_port.unwrap_or(0),
    })
}

fn parse_subscribe_topic_from_connect_body(body: &[u8]) -> Result<String, String> {
    let payload = decode_connect_request_first_message(body)?;
    let mut offset = 0usize;
    while offset < payload.len() {
        let (tag, new_offset) = crate::utils::protobuf::read_varint(payload, offset)?;
        let wire_type = (tag & 7) as u8;
        let field_num = (tag >> 3) as u32;
        if field_num == 1 && wire_type == 2 {
            let (len, content_offset) = crate::utils::protobuf::read_varint(payload, new_offset)?;
            let len = len as usize;
            let end = content_offset + len;
            if end > payload.len() {
                return Err("SubscribeToUnifiedStateSyncTopic 请求体长度非法".to_string());
            }
            let topic = std::str::from_utf8(&payload[content_offset..end])
                .map_err(|e| format!("topic UTF-8 解码失败: {}", e))?;
            return Ok(topic.to_string());
        }
        offset = crate::utils::protobuf::skip_field(payload, new_offset, wire_type)?;
    }
    Err("SubscribeToUnifiedStateSyncTopic 缺少 topic".to_string())
}

fn decode_connect_request_first_message(body: &[u8]) -> Result<&[u8], String> {
    if body.len() < 5 {
        return Err("Connect 请求体过短".to_string());
    }
    let flags = body[0];
    if flags & 0x01 != 0 {
        return Err("暂不支持压缩的 Connect 请求".to_string());
    }
    let len = u32::from_be_bytes([body[1], body[2], body[3], body[4]]) as usize;
    let start = 5usize;
    let end = start + len;
    if end > body.len() {
        return Err("Connect 请求帧长度非法".to_string());
    }
    Ok(&body[start..end])
}

fn encode_connect_envelope(flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(flags);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn encode_connect_message_envelope(payload: &[u8]) -> Vec<u8> {
    encode_connect_envelope(0, payload)
}

fn encode_connect_end_ok_envelope() -> Vec<u8> {
    encode_connect_envelope(0x02, br#"{}"#)
}

fn binary_http_response(
    status_code: u16,
    status_text: &str,
    content_type: &str,
    body: &[u8],
) -> Vec<u8> {
    let headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status_code,
        status_text,
        content_type,
        body.len()
    );
    let mut resp = headers.into_bytes();
    resp.extend_from_slice(body);
    resp
}

fn extension_unary_response(request_content_type: &str, proto_body: &[u8]) -> Vec<u8> {
    let content_type_lc = request_content_type.to_ascii_lowercase();
    if content_type_lc.starts_with("application/connect+proto") {
        let body = encode_connect_message_envelope(proto_body);
        return binary_http_response(200, "OK", "application/connect+proto", &body);
    }

    binary_http_response(
        200,
        "OK",
        if request_content_type.is_empty() {
            "application/proto"
        } else {
            request_content_type
        },
        proto_body,
    )
}

fn chunked_http_stream_headers(status_code: u16, status_text: &str, content_type: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n",
        status_code, status_text, content_type
    )
    .into_bytes()
}

fn encode_chunked_bytes(payload: &[u8]) -> Vec<u8> {
    let mut out = format!("{:X}\r\n", payload.len()).into_bytes();
    out.extend_from_slice(payload);
    out.extend_from_slice(b"\r\n");
    out
}

fn encode_chunked_final() -> Vec<u8> {
    b"0\r\n\r\n".to_vec()
}

fn build_official_ls_local_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .no_proxy()
        // lgtm[rs/disabled-certificate-check] 仅连接官方 LS 的本地 HTTPS（127.0.0.1），使用自签名证书，非公网 TLS 校验放宽
        .danger_accept_invalid_certs(true)
        // 本地回环 HTTPS 连接统一关闭 SNI，避免服务端记录 IP-SNI 非法告警。
        .tls_sni(false)
        .build()
        .map_err(|e| format!("创建官方 LS 本地客户端失败: {}", e))
}

async fn post_start_cascade_to_official_ls(
    client: &reqwest::Client,
    base_url: &str,
    csrf_token: &str,
    body: &Value,
) -> Result<Value, String> {
    let mut body = body.clone();
    if let Some(fields) = body.as_object_mut() {
        // The official LS requires a trajectory source. Preserve an explicit one.
        fields.entry("source")
            .or_insert_with(|| json!("CORTEX_TRAJECTORY_SOURCE_INTERACTIVE_CASCADE"));
    }
    post_json_to_official_ls(client, base_url, csrf_token, START_CASCADE_PATH, &body).await
}

async fn post_json_to_official_ls(
    client: &reqwest::Client,
    base_url: &str,
    csrf_token: &str,
    path: &str,
    body: &Value,
) -> Result<Value, String> {
    let url = format!("{}{}", base_url.trim_end_matches('/'), path);
    let resp = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header("x-codeium-csrf-token", csrf_token)
        .json(body)
        .send()
        .await
        .map_err(|e| format!("官方 LS 请求失败: {} ({})", e, path))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let preview: String = text.chars().take(512).collect();
        crate::modules::logger::log_error(&format!(
            "[WakeupGateway] 官方 LS 返回错误: status={}, path={}, body_len={}, body={}",
            status,
            path,
            text.len(),
            preview
        ));
        return Err(format!(
            "官方 LS 返回错误: {} - {} ({})",
            status, text, path
        ));
    }

    resp.json::<Value>()
        .await
        .map_err(|e| format!("官方 LS 响应解析失败: {} ({})", e, path))
}

#[cfg(test)]
mod start_cascade_wire_tests {
    use super::*;
    use axum::{http::{HeaderMap, StatusCode}, routing::post, Json, Router};

    #[tokio::test]
    async fn wakeup_start_cascade_sends_the_required_source_and_preserves_explicit_values() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().route(START_CASCADE_PATH, post(
            |headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers["x-codeium-csrf-token"], "fixture");
                let Some(source) = body["source"].as_str() else {
                    return (StatusCode::BAD_REQUEST, Json(json!({
                        "message":"CortexTrajectorySource is unspecified"
                    })));
                };
                (StatusCode::OK, Json(json!({"cascadeId":"fixture-cascade","source":source})))
            },
        ));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();
        let rejection = post_json_to_official_ls(&client, &base, "fixture", START_CASCADE_PATH, &json!({})).await.unwrap_err();
        assert!(rejection.contains("CortexTrajectorySource is unspecified"));
        for (body, expected) in [
            (json!({}), "CORTEX_TRAJECTORY_SOURCE_INTERACTIVE_CASCADE"),
            (json!({"source":"fixture-source"}), "fixture-source"),
        ] {
            let response = post_start_cascade_to_official_ls(&client, &base, "fixture", &body).await.unwrap();
            assert_eq!(response["cascadeId"], "fixture-cascade");
            assert_eq!(response["source"], expected);
        }
        server.abort();
    }
}

enum OfficialLsExtensionAction {
    Close(Vec<u8>),
    HoldStream {
        content_type: String,
        first_message: Vec<u8>,
        shutdown_notify: Arc<Notify>,
    },
}

async fn handle_official_ls_extension_connection<S>(
    mut stream: S,
    state: Arc<OfficialLsExtensionServerState>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let action = match read_http_request(&mut stream).await {
        Ok(raw) => match parse_http_request(&raw) {
            Ok(parsed) => route_official_ls_extension_request(parsed, state.clone()).await,
            Err(err) => OfficialLsExtensionAction::Close(text_response(
                400,
                "Bad Request",
                &err,
                "text/plain; charset=utf-8",
            )),
        },
        Err(err) => OfficialLsExtensionAction::Close(text_response(
            400,
            "Bad Request",
            &err,
            "text/plain; charset=utf-8",
        )),
    };

    match action {
        OfficialLsExtensionAction::Close(resp) => {
            let _ = stream.write_all(&resp).await;
            let _ = stream.flush().await;
            let _ = stream.shutdown().await;
        }
        OfficialLsExtensionAction::HoldStream {
            content_type,
            first_message,
            shutdown_notify,
        } => {
            let headers = chunked_http_stream_headers(200, "OK", &content_type);
            let _ = stream.write_all(&headers).await;
            let _ = stream
                .write_all(&encode_chunked_bytes(&encode_connect_message_envelope(
                    &first_message,
                )))
                .await;
            let _ = stream.flush().await;

            shutdown_notify.notified().await;

            let _ = stream
                .write_all(&encode_chunked_bytes(&encode_connect_end_ok_envelope()))
                .await;
            let _ = stream.write_all(&encode_chunked_final()).await;
            let _ = stream.flush().await;
            let _ = stream.shutdown().await;
        }
    }
}

async fn route_official_ls_extension_request(
    parsed: ParsedRequest,
    state: Arc<OfficialLsExtensionServerState>,
) -> OfficialLsExtensionAction {
    let path = normalize_path(&parsed.target);
    let method = parsed.method.to_ascii_uppercase();
    let content_type = parsed
        .headers
        .get("content-type")
        .cloned()
        .unwrap_or_else(|| "application/proto".to_string());
    let request_csrf = parsed
        .headers
        .get("x-codeium-csrf-token")
        .cloned()
        .unwrap_or_default();

    if method == "OPTIONS" {
        return OfficialLsExtensionAction::Close(text_response(
            200,
            "OK",
            "",
            "text/plain; charset=utf-8",
        ));
    }
    if method != "POST" {
        return OfficialLsExtensionAction::Close(text_response(
            405,
            "Method Not Allowed",
            "Only POST is supported",
            "text/plain; charset=utf-8",
        ));
    }
    if request_csrf != state.csrf_token {
        return OfficialLsExtensionAction::Close(text_response(
            403,
            "Forbidden",
            "Invalid CSRF token",
            "text/plain; charset=utf-8",
        ));
    }

    if path_matches_rpc_method(&path, "LanguageServerStarted") {
        match parse_official_ls_started_request(&parsed.body) {
            Ok(started) => {
                if let Ok(mut guard) = state.started_sender.lock() {
                    if let Some(tx) = guard.take() {
                        let _ = tx.send(started);
                    }
                }
                return OfficialLsExtensionAction::Close(extension_unary_response(
                    &content_type,
                    &[],
                ));
            }
            Err(err) => {
                crate::modules::logger::log_error(&format!(
                    "[WakeupGateway] 官方 LS LanguageServerStarted 解析失败: {}",
                    err
                ));
                return OfficialLsExtensionAction::Close(text_response(
                    400,
                    "Bad Request",
                    &err,
                    "text/plain; charset=utf-8",
                ));
            }
        }
    }

    if path_matches_rpc_method(&path, "SubscribeToUnifiedStateSyncTopic") {
        let topic = match parse_subscribe_topic_from_connect_body(&parsed.body) {
            Ok(v) => v,
            Err(err) => {
                crate::modules::logger::log_error(&format!(
                    "[WakeupGateway] 官方 LS SubscribeToUnifiedStateSyncTopic 解析失败: {}",
                    err
                ));
                return OfficialLsExtensionAction::Close(text_response(
                    400,
                    "Bad Request",
                    &err,
                    "text/plain; charset=utf-8",
                ));
            }
        };

        let topic_bytes = match topic.as_str() {
            "uss-oauth" => &state.uss_oauth_topic_bytes,
            "uss-enterprisePreferences" | "uss-agentPreferences" => &state.empty_topic_bytes,
            _ => &state.empty_topic_bytes,
        };
        let update = build_unified_state_sync_update_initial_state(topic_bytes);

        return OfficialLsExtensionAction::HoldStream {
            content_type: "application/connect+proto".to_string(),
            first_message: update,
            shutdown_notify: state.shutdown_notify.clone(),
        };
    }

    // Minimal unary implementations to keep the official LS alive for wakeup usage.
    if path_matches_rpc_method(&path, "IsAgentManagerEnabled") {
        let body = [
            crate::utils::protobuf::encode_varint((1 << 3) as u64),
            vec![1u8],
        ]
        .concat();
        return OfficialLsExtensionAction::Close(extension_unary_response(&content_type, &body));
    }

    // 官方扩展会周期性探测 Chrome DevTools MCP URL；对唤醒场景返回空字符串即可。
    if path_matches_rpc_method(&path, "GetChromeDevtoolsMcpUrl") {
        let body = crate::utils::protobuf::encode_string_field(1, "");
        return OfficialLsExtensionAction::Close(extension_unary_response(&content_type, &body));
    }

    // 唤醒场景不提供终端 shell 能力，返回默认值（false/empty）。
    if path_matches_rpc_method(&path, "CheckTerminalShellSupport") {
        return OfficialLsExtensionAction::Close(extension_unary_response(&content_type, &[]));
    }

    // 唤醒场景不使用浏览器 onboarding，返回默认端口 0。
    if path_matches_rpc_method(&path, "GetBrowserOnboardingPort") {
        return OfficialLsExtensionAction::Close(extension_unary_response(&content_type, &[]));
    }

    let empty_ok_paths = [
        "/PushUnifiedStateSyncUpdate",
        "/GetSecretValue",
        "/StoreSecretValue",
        "/LogEvent",
        "/RecordError",
        "/RestartUserStatusUpdater",
        "/OpenSetting",
        "/PlaySound",
        "/BroadcastConversationDeletion",
    ];

    if empty_ok_paths.iter().any(|suffix| {
        path.ends_with(suffix) || path_matches_rpc_method(&path, suffix.trim_start_matches('/'))
    }) {
        return OfficialLsExtensionAction::Close(extension_unary_response(&content_type, &[]));
    }

    crate::modules::logger::log_warn(&format!(
        "[WakeupGateway] 官方 LS 调用了未实现扩展接口: {}",
        path
    ));
    OfficialLsExtensionAction::Close(binary_http_response(
        200,
        "OK",
        if content_type.is_empty() {
            "application/proto"
        } else {
            &content_type
        },
        &[],
    ))
}

async fn run_official_ls_extension_server(
    listener: TcpListener,
    state: Arc<OfficialLsExtensionServerState>,
) {
    loop {
        tokio::select! {
            _ = state.shutdown_notify.notified() => {
                break;
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let state = state.clone();
                        tokio::spawn(async move {
                            handle_official_ls_extension_connection(stream, state).await;
                        });
                    }
                    Err(err) => {
                        crate::modules::logger::log_error(&format!(
                            "[WakeupGateway] 官方 LS 扩展服务 accept 失败: {}",
                            err
                        ));
                        break;
                    }
                }
            }
        }
    }
}

async fn start_official_ls_extension_server(
    token: &crate::models::token::TokenData,
) -> Result<OfficialLsExtensionServerHandle, String> {
    let listener = timeout(
        OFFICIAL_LS_EXTENSION_BIND_TIMEOUT,
        TcpListener::bind("127.0.0.1:0"),
    )
    .await
    .map_err(|_| {
        format!(
            "启动官方 LS 扩展服务失败（绑定端口超时，>{}s）",
            OFFICIAL_LS_EXTENSION_BIND_TIMEOUT.as_secs()
        )
    })?
    .map_err(|e| format!("启动官方 LS 扩展服务失败（绑定端口）: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("读取官方 LS 扩展服务端口失败: {}", e))?
        .port();
    let csrf_token = uuid::Uuid::new_v4().to_string();
    let (started_sender, started_receiver) = oneshot::channel();
    let shutdown_notify = Arc::new(Notify::new());
    let state = Arc::new(OfficialLsExtensionServerState {
        csrf_token: csrf_token.clone(),
        uss_oauth_topic_bytes: build_uss_oauth_topic_bytes(token),
        empty_topic_bytes: Vec::new(),
        started_sender: Mutex::new(Some(started_sender)),
        shutdown_notify: shutdown_notify.clone(),
    });
    let task = tokio::spawn(run_official_ls_extension_server(listener, state));

    Ok(OfficialLsExtensionServerHandle {
        port,
        csrf_token,
        started_receiver,
        shutdown_notify,
        task,
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct OfficialLsLogProgress {
    https_port: Option<u16>,
    http_port: Option<u16>,
    lsp_port: Option<u16>,
    server_initialized: bool,
    standalone_state_refreshed: bool,
}

impl OfficialLsLogProgress {
    fn observe_line(&mut self, line: &str) -> bool {
        let mut changed = false;
        if let Some((_, after)) = line
            .split_once("listening on random port at ")
            .or_else(|| line.split_once("listening on port "))
        {
            let trimmed = after.trim_start();
            let digits_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits_len > 0 {
                if let Ok(port) = trimmed[..digits_len].parse::<u16>() {
                    if port > 0 {
                        let rest = &trimmed[digits_len..];
                        if rest.contains("HTTPS") {
                            if self.https_port != Some(port) {
                                self.https_port = Some(port);
                                changed = true;
                            }
                        } else if rest.contains("HTTP") {
                            if self.http_port != Some(port) {
                                self.http_port = Some(port);
                                changed = true;
                            }
                        } else if rest.contains("LSP") && self.lsp_port != Some(port) {
                            self.lsp_port = Some(port);
                            changed = true;
                        }
                    }
                }
            }
        }
        if line.contains("initialized server successfully") && !self.server_initialized {
            self.server_initialized = true;
            changed = true;
        }
        if (line.contains("State refresh took ")
            || line.contains("Finished refreshing state")
            || line.contains("Failed to refresh state"))
            && !self.standalone_state_refreshed
        {
            self.standalone_state_refreshed = true;
            changed = true;
        }
        changed
    }

    fn started_info(&self) -> Option<OfficialLsStartedInfo> {
        Some(OfficialLsStartedInfo {
            https_port: self.https_port?,
            http_port: self.http_port.unwrap_or(0),
            lsp_port: self.lsp_port.unwrap_or(0),
        })
    }
}

fn spawn_ls_log_task<R>(
    reader: R,
    tag: &'static str,
    progress_tx: Option<tokio::sync::watch::Sender<OfficialLsLogProgress>>,
) -> tokio::task::JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(ref tx) = progress_tx {
                tx.send_if_modified(|progress| progress.observe_line(trimmed));
            }
            crate::modules::logger::log_info(&format!(
                "[WakeupGateway][OfficialLS][{}] {}",
                tag, trimmed
            ));
        }
    })
}

async fn wait_for_official_ls_log_readiness(
    mut progress_rx: tokio::sync::watch::Receiver<OfficialLsLogProgress>,
) -> Result<OfficialLsStartedInfo, String> {
    loop {
        let snapshot = *progress_rx.borrow_and_update();
        if let Some(info) = snapshot.started_info() {
            if snapshot.standalone_state_refreshed {
                tokio::time::sleep(OFFICIAL_LS_STDERR_CALLBACK_GRACE).await;
                return Ok(info);
            }
            if snapshot.server_initialized {
                match timeout(
                    OFFICIAL_LS_STDERR_INIT_FALLBACK_DELAY,
                    progress_rx.changed(),
                )
                .await
                {
                    Ok(Ok(())) => continue,
                    _ => return Ok(progress_rx.borrow().started_info().unwrap_or(info)),
                }
            }
        }
        if progress_rx.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

impl OfficialLsProcessHandle {
    async fn shutdown(&mut self) {
        self.extension_server.shutdown_notify.notify_waiters();
        self.extension_server.task.abort();

        if let Some(task) = self.stdout_task.take() {
            task.abort();
        }
        if let Some(task) = self.stderr_task.take() {
            task.abort();
        }

        let _ = self.child.start_kill();
        let _ = timeout(Duration::from_secs(2), self.child.wait()).await;
        // Release per-session isolated directory only after the child exits so
        // Windows file handles do not block cleanup.
        self.isolated_gemini_dir.take();
    }
}

fn configure_official_ls_auth(cmd: &mut Command, standalone: bool, access_token: &str) {
    if standalone {
        // The App's server selects its standalone auth provider only in this
        // mode. Give it this wakeup account's access token in the child env.
        cmd.arg("--standalone")
            .env("JETSKI_OAUTH_TOKEN", access_token)
            .stdin(Stdio::null());
    } else {
        cmd.arg("--enable_lsp").stdin(Stdio::piped());
    }
}

fn configure_standalone_ls_identity(cmd: &mut Command, standalone_version: Option<&str>) {
    let Some(version) = standalone_version
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return;
    };
    // Pass the installed desktop client's version and user agent WITHOUT
    // `--subclient_type hub`: in Antigravity 2.35+, combining
    // `--override_ide_name antigravity` with `--subclient_type hub` switches
    // setUpClients to AntigravityHubAuthProvider + system credential storage,
    // which ignores JETSKI_OAUTH_TOKEN and authenticates as the active desktop
    // account instead of the target wakeup/verification account.
    cmd.args([
        "--override_ide_name",
        "antigravity",
        "--override_ide_version",
        version,
        "--override_user_agent_name",
        "antigravity",
    ]);
}

fn create_isolated_standalone_gemini_dir(
    standalone: bool,
) -> Result<Option<tempfile::TempDir>, String> {
    if !standalone {
        return Ok(None);
    }
    if std::env::var("AG_WAKEUP_OFFICIAL_LS_APP_DATA_DIR")
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Ok(None);
    }
    tempfile::Builder::new()
        .prefix("cockpit-ag-wakeup-")
        .tempdir()
        .map(Some)
        .map_err(|error| format!("创建唤醒隔离目录失败: {}", error))
}

fn configure_official_ls_proxy(
    cmd: &mut Command,
    cloud_code_endpoint: &str,
    egress_proxy_url: Option<&str>,
) -> Result<(), String> {
    if let Some(raw) = egress_proxy_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        reqwest::Proxy::all(raw).map_err(|error| format!("账号独立代理地址无效: {}", error))?;
    }

    let pairs = crate::modules::process::antigravity_launch_proxy_pairs(egress_proxy_url);
    let has_https_proxy = pairs
        .iter()
        .any(|(key, value)| key.eq_ignore_ascii_case("https_proxy") && !value.trim().is_empty());
    for (key, value) in pairs {
        cmd.env(key, value);
    }

    #[cfg(target_os = "windows")]
    if !has_https_proxy
        && !std::env::var_os("HTTPS_PROXY").is_some_and(|value| !value.is_empty())
    {
        // The official language server uses Go's HTTP proxy environment.
        let proxy = std::env::var_os("ALL_PROXY")
            .filter(|value| !value.is_empty())
            .or_else(|| {
                super::codex_local_access::windows_system_proxy_url_for_target_with_bypass(
                    cloud_code_endpoint,
                )
                .map(Into::into)
            });
        if let Some(proxy) = proxy {
            cmd.env("HTTPS_PROXY", proxy);
            let no_proxy = crate::modules::codex_protocol::merge_local_no_proxy("");
            if !no_proxy.is_empty() {
                cmd.env("no_proxy", &no_proxy);
                cmd.env("NO_PROXY", &no_proxy);
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    let _ = (cloud_code_endpoint, has_https_proxy);

    Ok(())
}

async fn terminate_ls_child(child: &mut Child) {
    let _ = child.start_kill();
    let _ = timeout(Duration::from_secs(2), child.wait()).await;
}

async fn start_official_ls_process(
    account_id: &str,
    token: &crate::models::token::TokenData,
    egress_proxy_url: Option<&str>,
) -> Result<OfficialLsProcessHandle, String> {
    let (runtime, metadata, standalone_version) = tokio::task::spawn_blocking(|| {
        let runtime = official_ls_runtime()?;
        let metadata = (!runtime.standalone).then(build_official_ls_metadata_bytes);
        let standalone_version = standalone_ls_root(&runtime.binary)
            .and_then(crate::commands::system::antigravity_desktop_version_at);
        Ok::<_, String>((runtime, metadata, standalone_version))
    })
    .await
    .map_err(|error| error.to_string())??;
    let isolated_gemini_dir = create_isolated_standalone_gemini_dir(runtime.standalone)?;
    let mut extension_server = start_official_ls_extension_server(token).await?;
    let ls_csrf = uuid::Uuid::new_v4().to_string();
    let cloud_code_endpoint = official_ls_cloud_code_endpoint(token);
    let app_data_dir = official_ls_app_data_dir_name(runtime.standalone);

    let mut cmd = Command::new(&runtime.binary);
    configure_official_ls_auth(&mut cmd, runtime.standalone, &token.access_token);
    configure_standalone_ls_identity(&mut cmd, standalone_version.as_deref());
    cmd.arg("--csrf_token")
        .arg(&ls_csrf)
        .arg("--extension_server_port")
        .arg(extension_server.port.to_string())
        .arg("--extension_server_csrf_token")
        .arg(&extension_server.csrf_token)
        .arg("--cloud_code_endpoint")
        .arg(cloud_code_endpoint)
        .arg("--app_data_dir")
        .arg(&app_data_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(ref gemini_dir) = isolated_gemini_dir {
        cmd.arg("--gemini_dir").arg(gemini_dir.path());
    }
    configure_official_ls_proxy(&mut cmd, cloud_code_endpoint, egress_proxy_url)?;
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动官方 Language Server 失败: {}", e))?;

    if let Some(stdout) = child.stdout.take() {
        crate::modules::logger::log_info(&format!(
            "[WakeupGateway] 官方 LS 已启动进程，等待回调: account_id={}",
            account_id
        ));
        let (progress_tx, progress_rx) =
            tokio::sync::watch::channel(OfficialLsLogProgress::default());
        let stdout_task = spawn_ls_log_task(stdout, "stdout", Some(progress_tx.clone()));
        let stderr_task = child
            .stderr
            .take()
            .map(|stderr| spawn_ls_log_task(stderr, "stderr", Some(progress_tx)));

        if let (Some(metadata), Some(mut stdin)) = (metadata, child.stdin.take()) {
            if let Err(e) = stdin.write_all(&metadata).await {
                stdout_task.abort();
                if let Some(task) = stderr_task {
                    task.abort();
                }
                terminate_ls_child(&mut child).await;
                drop(isolated_gemini_dir);
                return Err(format!("写入官方 LS 初始 Metadata 失败: {}", e));
            }
            let _ = stdin.shutdown().await;
        }

        let started_result = tokio::select! {
            result = &mut extension_server.started_receiver => {
                result.map_err(|_| "官方 LS LanguageServerStarted 通知通道已关闭".to_string())
            }
            Ok(info) = wait_for_official_ls_log_readiness(progress_rx) => {
                crate::modules::logger::log_info(&format!(
                    "[WakeupGateway] 官方 LS 通过日志输出确认就绪（无 LanguageServerStarted 回调）: https_port={}",
                    info.https_port
                ));
                Ok(info)
            }
            status = child.wait() => {
                Err(match status {
                    Ok(status) => format!("官方 LS 在就绪前退出: {}", status),
                    Err(error) => format!("等待官方 LS 进程失败: {}", error),
                })
            }
            _ = tokio::time::sleep(OFFICIAL_LS_START_TIMEOUT) => {
                Err("等待官方 LS LanguageServerStarted 超时".to_string())
            }
        };

        let started = match started_result {
            Ok(info) => info,
            Err(error) => {
                stdout_task.abort();
                if let Some(task) = stderr_task {
                    task.abort();
                }
                terminate_ls_child(&mut child).await;
                drop(isolated_gemini_dir);
                return Err(error);
            }
        };

        crate::modules::logger::log_info(&format!(
            "[WakeupGateway] 官方 LS 启动完成: https_port={}, http_port={}, lsp_port={}",
            started.https_port, started.http_port, started.lsp_port
        ));

        Ok(OfficialLsProcessHandle {
            child,
            stdout_task: Some(stdout_task),
            stderr_task,
            extension_server,
            started,
            ls_csrf_token: ls_csrf,
            isolated_gemini_dir,
        })
    } else {
        terminate_ls_child(&mut child).await;
        drop(isolated_gemini_dir);
        Err("官方 LS stdout 不可用".to_string())
    }
}

async fn ensure_wakeup_account_token(
    account_id: &str,
) -> Result<
    (
        Option<String>,
        crate::models::token::TokenData,
    ),
    String,
> {
    let mut account = crate::modules::account::load_account(account_id)?;
    let egress_proxy_url = crate::modules::antigravity_proxy::launch_url(&account.id).await?;
    let token = crate::modules::oauth::ensure_fresh_token_with_proxy(
        &account.token,
        egress_proxy_url.as_deref(),
    )
    .await?;
    if token.access_token != account.token.access_token
        || token.refresh_token != account.token.refresh_token
        || token.expiry_timestamp != account.token.expiry_timestamp
        || token.project_id != account.token.project_id
        || token.is_gcp_tos != account.token.is_gcp_tos
    {
        account.token = token.clone();
        let _ = crate::modules::account::save_account(&account);
    }
    Ok((egress_proxy_url, token))
}

async fn handle_prepare_start_context(body: &[u8]) -> Result<Value, (u16, String)> {
    let req: PrepareStartContextRequest = serde_json::from_slice(body)
        .map_err(|e| (400, format!("prepareStartContext 请求体无效: {}", e)))?;

    let account_id = req.account_id.trim();
    if account_id.is_empty() {
        return Err((400, "缺少 accountId".to_string()));
    }
    let context_id = req
        .context_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let ctx = PreparedStartContext {
        account_id: account_id.to_string(),
        prepared_at: Utc::now(),
    };

    let mut guard = pending_start_contexts()
        .lock()
        .map_err(|_| (500, "准备上下文锁失败".to_string()))?;
    guard.insert(context_id.as_deref(), ctx);

    Ok(match context_id {
        Some(id) => json!({ "contextId": id }),
        None => json!({}),
    })
}

async fn handle_health_check() -> Result<Value, (u16, String)> {
    Ok(json!({ "ok": true }))
}

async fn handle_start_cascade(
    body: &[u8],
    headers: &HashMap<String, String>,
) -> Result<Value, (u16, String)> {
    let payload = parse_json_object_body(body, "StartCascade")?;
    let context_id = headers
        .get(INTERNAL_START_CONTEXT_ID_HEADER)
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let prepared = pop_prepared_start_context(context_id)
        .map_err(|e| (500, e))?
        .ok_or_else(|| {
            (
                400,
                "缺少账号上下文，请先调用内部 prepareStartContext".to_string(),
            )
        })?;

    let (start_resp, session) = start_official_ls_cascade_session(prepared, &payload)
        .await
        .map_err(|e| (500, e))?;

    let cascade_id = start_resp
        .get("cascadeId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| (500, "官方 LS StartCascade 未返回 cascadeId".to_string()))?
        .to_string();

    let insert_ok = if let Ok(mut guard) = official_ls_sessions().lock() {
        guard.insert(cascade_id, session.clone());
        true
    } else {
        false
    };
    if !insert_ok {
        shutdown_official_ls_session(&session).await;
        return Err((500, "官方 LS 会话映射锁失败".to_string()));
    }

    Ok(start_resp)
}

async fn handle_send_user_cascade_message(body: &[u8]) -> Result<Value, (u16, String)> {
    let payload = parse_json_object_body(body, "SendUserCascadeMessage")?;
    let cascade_id = extract_required_cascade_id(&payload, "SendUserCascadeMessage")?;
    let session = get_official_ls_session(&cascade_id).map_err(|e| {
        if e.starts_with("会话不存在:") {
            (404, e)
        } else {
            (500, e)
        }
    })?;

    proxy_official_ls_session_json_request(&session, SEND_USER_CASCADE_MESSAGE_PATH, &payload)
        .await
        .map_err(|e| (500, e))
}

async fn handle_get_cascade_trajectory(body: &[u8]) -> Result<Value, (u16, String)> {
    let payload = parse_json_object_body(body, "GetCascadeTrajectory")?;
    let cascade_id = extract_required_cascade_id(&payload, "GetCascadeTrajectory")?;
    let session = get_official_ls_session(&cascade_id).map_err(|e| {
        if e.starts_with("会话不存在:") {
            (404, e)
        } else {
            (500, e)
        }
    })?;

    proxy_official_ls_session_json_request(&session, GET_CASCADE_TRAJECTORY_PATH, &payload)
        .await
        .map_err(|e| (500, e))
}

async fn handle_delete_cascade_trajectory(body: &[u8]) -> Result<Value, (u16, String)> {
    let payload = parse_json_object_body(body, "DeleteCascadeTrajectory")?;
    let cascade_id = extract_required_cascade_id(&payload, "DeleteCascadeTrajectory")?;
    let session = remove_official_ls_session(&cascade_id)
        .map_err(|e| (500, e))?
        .ok_or_else(|| (404, format!("会话不存在: {}", cascade_id)))?;

    let proxy_result =
        proxy_official_ls_session_json_request(&session, DELETE_CASCADE_TRAJECTORY_PATH, &payload)
            .await;

    crate::modules::logger::log_info(&format!(
        "[WakeupGateway] 清理官方 LS 会话: cascade_id={}, account_id={}",
        cascade_id, session.account_id
    ));
    shutdown_official_ls_session(&session).await;

    proxy_result.map_err(|e| (500, e))
}

async fn route_request(parsed: ParsedRequest) -> Vec<u8> {
    let path = normalize_path(&parsed.target);
    if parsed.method.eq_ignore_ascii_case("OPTIONS") {
        return options_response();
    }
    if !parsed.method.eq_ignore_ascii_case("POST") {
        return json_response(
            405,
            "Method Not Allowed",
            &json!({ "error": "Only POST is supported" }),
        );
    }

    let result = match path.as_str() {
        INTERNAL_HEALTH_CHECK_PATH => handle_health_check().await,
        INTERNAL_PREPARE_START_CONTEXT_PATH => handle_prepare_start_context(&parsed.body).await,
        START_CASCADE_PATH => handle_start_cascade(&parsed.body, &parsed.headers).await,
        SEND_USER_CASCADE_MESSAGE_PATH => handle_send_user_cascade_message(&parsed.body).await,
        GET_CASCADE_TRAJECTORY_PATH => handle_get_cascade_trajectory(&parsed.body).await,
        DELETE_CASCADE_TRAJECTORY_PATH => handle_delete_cascade_trajectory(&parsed.body).await,
        _ => Err((404, format!("Unknown path: {}", path))),
    };

    match result {
        Ok(body) => json_response(200, "OK", &body),
        Err((status, message)) => {
            let status_text = match status {
                400 => "Bad Request",
                404 => "Not Found",
                405 => "Method Not Allowed",
                _ => "Internal Server Error",
            };
            json_response(status, status_text, &json!({ "error": message }))
        }
    }
}

async fn handle_connection<S>(mut stream: S)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let response = match read_http_request(&mut stream).await {
        Ok(raw) => match parse_http_request(&raw) {
            Ok(parsed) => route_request(parsed).await,
            Err(err) => json_response(400, "Bad Request", &json!({ "error": err })),
        },
        Err(err) => json_response(400, "Bad Request", &json!({ "error": err })),
    };

    let _ = stream.write_all(&response).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}

fn build_tls_acceptor() -> Result<TlsAcceptor, String> {
    let certified =
        generate_simple_self_signed(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .map_err(|e| format!("生成本地 TLS 证书失败: {}", e))?;

    let cert_der: Vec<u8> = certified.cert.der().to_vec();
    let key_der: Vec<u8> = certified.key_pair.serialize_der();

    let certs = vec![CertificateDer::from(cert_der)];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));

    // The host links both Rustls providers. Select one for this listener
    // so its first start does not depend on another client initializing TLS.
    let mut server_config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("创建 TLS 配置失败: {}", e))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("创建 TLS 配置失败: {}", e))?;
    server_config.alpn_protocols = vec![b"http/1.1".to_vec()];

    Ok(TlsAcceptor::from(Arc::new(server_config)))
}

#[test]
fn cold_wakeup_gateway_builds_tls_acceptor() {
    build_tls_acceptor().expect("wakeup gateway TLS must initialize on first use");
}

#[tokio::test]
async fn official_ls_stderr_readiness_resolves_when_hub_bootstrap_omits_started_callback() {
    let (tx, rx) = tokio::sync::watch::channel(OfficialLsLogProgress::default());
    for line in [
        "I1115 03:49:10.371202 8892056 main.go:1164] Starting language server process with pid 21671",
        "I1115 03:49:10.371261 8892056 server.go:292] Language server will attempt to listen on host 127.0.0.1",
        "I1115 03:49:10.377050 8892056 server.go:309] Language server listening on random port at 51447 for HTTPS (gRPC)",
        "I1115 03:49:10.422750 8892056 server.go:258] initialized server successfully in 45.141917ms",
        "I1115 03:49:11.613061 8892074 auth_manager.go:258] Auth succeeded, refreshing features and managers",
        "I1115 03:49:11.797268 8892056 standalone_auth_provider.go:147] State refresh took 1.374448041s",
    ] {
        tx.send_if_modified(|progress| progress.observe_line(line));
    }
    let info = timeout(Duration::from_secs(1), wait_for_official_ls_log_readiness(rx))
        .await
        .expect("stderr readiness must resolve without hanging for 60s")
        .unwrap();
    assert_eq!(info.https_port, 51447);
    assert_eq!(info.http_port, 0);
    assert_eq!(info.lsp_port, 0);
}

async fn run_gateway_server(listener: TcpListener, tls_acceptor: TlsAcceptor) {
    loop {
        match listener.accept().await {
            Ok((stream, _addr)) => {
                let acceptor = tls_acceptor.clone();
                tokio::spawn(async move {
                    match acceptor.accept(stream).await {
                        Ok(tls_stream) => {
                            handle_connection(tls_stream).await;
                        }
                        Err(err) => {
                            crate::modules::logger::log_error(&format!(
                                "[WakeupGateway] TLS 握手失败: {}",
                                err
                            ));
                        }
                    }
                });
            }
            Err(err) => {
                crate::modules::logger::log_error(&format!(
                    "[WakeupGateway] accept 失败，网关停止: {}",
                    err
                ));
                break;
            }
        }
    }
}

pub async fn ensure_local_gateway_started() -> Result<String, String> {
    let store = local_gateway_store();
    {
        let guard = store.lock().await;
        if let Some(base_url) = guard.as_ref() {
            return Ok(base_url.clone());
        }
    }

    let _start_guard = local_gateway_start_lock().lock().await;
    {
        let guard = store.lock().await;
        if let Some(base_url) = guard.as_ref() {
            return Ok(base_url.clone());
        }
    }

    let listener = timeout(LOCAL_GATEWAY_BIND_TIMEOUT, TcpListener::bind("127.0.0.1:0"))
        .await
        .map_err(|_| {
            format!(
                "启动本地唤醒网关失败（绑定端口超时，>{}s）",
                LOCAL_GATEWAY_BIND_TIMEOUT.as_secs()
            )
        })?
        .map_err(|e| format!("启动本地唤醒网关失败（绑定端口）: {}", e))?;

    let tls_acceptor = timeout(
        LOCAL_GATEWAY_TLS_SETUP_TIMEOUT,
        tokio::task::spawn_blocking(build_tls_acceptor),
    )
    .await
    .map_err(|_| {
        format!(
            "启动本地唤醒网关失败（TLS 初始化超时，>{}s）",
            LOCAL_GATEWAY_TLS_SETUP_TIMEOUT.as_secs()
        )
    })?
    .map_err(|e| format!("启动本地唤醒网关失败（TLS 初始化任务异常）: {}", e))??;

    let port = listener
        .local_addr()
        .map_err(|e| format!("读取本地唤醒网关端口失败: {}", e))?
        .port();
    let base_url = format!("https://127.0.0.1:{}", port);
    crate::modules::logger::log_info(&format!("[WakeupGateway] 本地网关已启动: {}", base_url));
    tokio::spawn(run_gateway_server(listener, tls_acceptor));

    let mut guard = store.lock().await;
    if let Some(existing) = guard.as_ref() {
        return Ok(existing.clone());
    }
    *guard = Some(base_url.clone());
    Ok(base_url)
}

pub async fn clear_local_gateway_base_url_cache() {
    let store = local_gateway_store();
    let mut guard = store.lock().await;
    if let Some(current) = guard.take() {
        crate::modules::logger::log_warn(&format!(
            "[WakeupGateway] 清理本地网关地址缓存: {}",
            current
        ));
    }
}
