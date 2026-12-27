//! Mihomo is a separate executable, never a library linked into the host.
//! Configuration (including secrets) travels over stdin, not argv or log files.
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc, LazyLock, Mutex, Weak,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

#[path = "codex_proxy_engine_delay.rs"]
mod delay;
#[path = "codex_proxy_engine_native.rs"]
mod native;
#[path = "codex_proxy_engine_process.rs"]
mod process;
use super::codex_proxy_engine_errors::ProcessTrace;
use super::codex_proxy_subscription_parser::native as native_profile;
pub(crate) use delay::validate_delay_url;
pub(crate) use native::{native_request, start_native_inspection};

pub const ENGINE_VERSION: &str = "1.19.33";
const START_TIMEOUT: Duration = Duration::from_secs(8);
type ChildEntry = (Weak<Mutex<Child>>, Arc<ProcessTrace>);
static CHILDREN: LazyLock<Mutex<HashMap<uuid::Uuid, ChildEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Isolate Mihomo's non-configuration working files from other clients and
/// accounts. Proxy secrets are sent only through stdin.
pub(crate) struct RuntimeDirectory(PathBuf);
impl RuntimeDirectory {
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
    async fn create() -> Result<Self, String> {
        tokio::time::timeout(
            Duration::from_secs(3),
            tokio::task::spawn_blocking(|| {
                let path =
                    std::env::temp_dir().join(format!("cockpit-mihomo-{}", uuid::Uuid::new_v4()));
                let mut builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                builder
                    .create(&path)
                    .map_err(|_| "PROXY_ENGINE_START_FAILED".to_string())?;
                Ok::<_, String>(Self(path))
            }),
        )
        .await
        .map_err(|_| "PROXY_ENGINE_TIMEOUT")?
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?
    }
}
impl Drop for RuntimeDirectory {
    fn drop(&mut self) {
        let path = self.0.clone();
        // Windows may briefly retain cache handles while a killed child exits.
        // Cleanup never waits on the UI or async runtime thread.
        let _ = std::thread::Builder::new()
            .name("mihomo-cleanup".into())
            .spawn(move || {
                for _ in 0..20 {
                    match std::fs::remove_dir_all(&path) {
                        Ok(()) => return,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                        Err(_) => std::thread::sleep(Duration::from_millis(100)),
                    }
                }
                super::logger::log_warn("[ProxyEngine] runtime directory cleanup deferred");
            });
    }
}

/// Dropping a lease also kills the child, including cancellation during a probe.
/// Long-lived account tunnels will keep a lease in the per-account runtime store.
pub struct NodeTunnel {
    provider_progress: Option<Arc<super::codex_proxy_engine_errors::ProviderProgress>>,
    _dependencies: Vec<NodeTunnel>,
    error: Arc<AtomicU8>,
    error_readers: Vec<tokio::task::JoinHandle<()>>,
    trace: Arc<ProcessTrace>,
    child: Arc<Mutex<Child>>,
    _process_lifetime: process::ProcessLifetime,
    id: uuid::Uuid,
    proxy_url: String,
    controller: EngineController,
    selection: Option<SelectionReader>,
    // Shared release lease prevents cleanup while the tunnel uses this engine.
    _engine_lease: Option<std::fs::File>,
    _runtime_dir: Arc<RuntimeDirectory>,
}

#[derive(Clone)]
pub struct EngineController {
    pub(crate) entry: String,
    pub(crate) proxy_url: String,
    pub(crate) endpoint: String,
    pub(crate) secret: String,
    pub(crate) tunnel_id: uuid::Uuid,
}

/// Private sidecar manifest metadata. Never expose controller credentials via
/// runtime status, request logs or frontend commands.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestRouteObserver {
    pub proxy_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mapping_url: String,
    pub controller_url: String,
    pub controller_secret: String,
    pub node_names: BTreeMap<String, String>,
    pub proxy_name: String,
}

fn request_route_observer(
    proxy_url: &str,
    controller: &EngineController,
    selection: Option<&SelectionReader>,
) -> RequestRouteObserver {
    let node_names = selection
        .map(|reader| {
            reader
                .names
                .iter()
                .filter(|(tag, _)| !reader.groups.contains_key(*tag))
                .map(|(tag, name)| (tag.clone(), name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let proxy_url = url::Url::parse(proxy_url)
        .ok()
        .and_then(|url| {
            Some(format!(
                "{}://{}:{}",
                url.scheme(),
                url.host_str()?,
                url.port_or_known_default()?
            ))
        })
        .unwrap_or_default();
    RequestRouteObserver {
        mapping_url: String::new(),
        proxy_url,
        controller_url: controller.endpoint.clone(),
        controller_secret: controller.secret.clone(),
        node_names,
        proxy_name: String::new(),
    }
}

/// Clone before releasing the runtime lock; all HTTP work happens without that lock.
#[derive(Clone)]
pub struct SelectionReader {
    entry: String,
    native: bool,
    endpoint: String,
    secret: String,
    names: BTreeMap<String, String>,
    groups: BTreeMap<String, Vec<String>>,
    measured: Arc<Mutex<HashMap<(String, String), ProxySelection>>>,
}
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySelection {
    pub name: String,
    pub delay_ms: Option<u64>,
    pub checked_at: Option<i64>,
}

fn selection_history(name: String, value: &Value) -> ProxySelection {
    let history = value["history"]
        .as_array()
        .and_then(|entries| entries.last());
    let checked_at = history
        .and_then(|entry| entry["time"].as_str())
        .and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok())
        .map(|time| time.timestamp_millis());
    let delay_ms = history
        .and_then(|entry| entry["delay"].as_u64())
        .filter(|delay| *delay > 0 && checked_at.is_some() && value["alive"] != false);
    ProxySelection {
        name,
        delay_ms,
        checked_at,
    }
}

const CURRENT_DELAY_URL: &str = "https://www.gstatic.com/generate_204";

impl SelectionReader {
    pub(crate) async fn latency_target(&self) -> Result<Option<(String, String)>, String> {
        self.selected_tag()
            .await?
            .map(|(tag, url)| {
                Ok((
                    tag,
                    validate_delay_url(url.as_deref().unwrap_or(CURRENT_DELAY_URL))?,
                ))
            })
            .transpose()
    }

    pub(crate) async fn measure_current_delay(
        &self,
        controller: &EngineController,
    ) -> Result<((String, String), Result<u64, String>), String> {
        let target = self
            .latency_target()
            .await?
            .ok_or("PROXY_LATENCY_NOT_RUNNING")?;
        let result = controller.measure_leaf_delay(&target.0, &target.1).await;
        if self.latency_target().await?.as_ref() != Some(&target) {
            return Err("PROXY_BINDING_CHANGED".into());
        }
        Ok((target, result))
    }

    pub(crate) fn record_latency(&self, target: (String, String), delay_ms: Option<u64>) {
        let Some(name) = self.names.get(&target.0).cloned() else {
            return;
        };
        if let Ok(mut measured) = self.measured.lock() {
            measured.insert(
                target,
                ProxySelection {
                    name,
                    delay_ms,
                    checked_at: Some(chrono::Utc::now().timestamp_millis()),
                },
            );
        }
    }

    fn latest_latency(&self, target: &(String, String), history: ProxySelection) -> ProxySelection {
        self.measured
            .lock()
            .ok()
            .and_then(|measured| {
                measured
                    .get(target)
                    .filter(|sample| sample.checked_at >= history.checked_at)
                    .cloned()
            })
            .unwrap_or(history)
    }

    pub async fn selected_node(&self) -> Result<Option<String>, String> {
        Ok(self.selected_tag().await?.and_then(|(tag, _)| {
            self.names
                .get(&tag)
                .cloned()
                .or_else(|| self.native.then_some(tag))
        }))
    }

    /// Read the running engine's last health check for the selected leaf. Never
    /// substitute a group delay or an unrelated UI probe for this node's history.
    pub async fn selected_info(&self) -> Result<Option<ProxySelection>, String> {
        tokio::time::timeout(Duration::from_secs(3), async {
            let Some((tag, test_url)) = self.selected_tag().await? else {
                return Ok(None);
            };
            let Some(name) = self
                .names
                .get(&tag)
                .cloned()
                .or_else(|| self.native.then(|| tag.clone()))
            else {
                return Ok(None);
            };
            let history = async {
                let client = reqwest::Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_millis(900))
                    .build()
                    .map_err(|_| ())?;
                let mut response = client
                    .get(format!(
                        "{}/proxies/{}",
                        self.endpoint,
                        urlencoding::encode(&tag)
                    ))
                    .bearer_auth(&self.secret)
                    .send()
                    .await
                    .map_err(|_| ())?;
                if !response.status().is_success() {
                    return Err(());
                }
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
                    if bytes.len() + chunk.len() > 64 * 1024 {
                        return Err(());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                serde_json::from_slice::<Value>(&bytes).map_err(|_| ())
            }
            .await
            .unwrap_or(Value::Null);
            let history = test_url
                .as_deref()
                .and_then(|url| history["extra"].get(url))
                .unwrap_or(&history);
            let target = (
                tag,
                validate_delay_url(test_url.as_deref().unwrap_or(CURRENT_DELAY_URL))?,
            );
            Ok(Some(
                self.latest_latency(&target, selection_history(name, history)),
            ))
        })
        .await
        .map_err(|_| "PROXY_STATUS_FAILED".to_string())?
    }

    async fn selected_tag(&self) -> Result<Option<(String, Option<String>)>, String> {
        // Total deadline includes nested selectors. Never follow a controller redirect
        // or inherit user/system proxy settings for the authenticated localhost query.
        tokio::time::timeout(Duration::from_secs(2), async {
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(2))
                .build()
                .map_err(|_| "PROXY_STATUS_FAILED")?;
            let mut tag = self.entry.clone();
            if tag.is_empty() {
                return Ok(None);
            }
            let mut test_url = None;
            for _ in 0..=16 {
                let Some(members) = self.groups.get(&tag) else {
                    return Ok(
                        (self.native || self.names.contains_key(&tag)).then_some((tag, test_url))
                    );
                };
                let mut response = client
                    .get(format!(
                        "{}/proxies/{}",
                        self.endpoint,
                        urlencoding::encode(&tag)
                    ))
                    .bearer_auth(&self.secret)
                    .send()
                    .await
                    .map_err(|_| "PROXY_STATUS_FAILED")?;
                if !response.status().is_success() {
                    return Err("PROXY_STATUS_FAILED".into());
                }
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(|_| "PROXY_STATUS_FAILED")? {
                    if bytes.len() + chunk.len() > 64 * 1024 {
                        return Err("PROXY_STATUS_FAILED".into());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                let value: Value =
                    serde_json::from_slice(&bytes).map_err(|_| "PROXY_STATUS_FAILED")?;
                // A load-balancer selects per connection; it has no single
                // current exit. Do not present its group name as a node.
                if value["type"] == "LoadBalance" {
                    return Ok(None);
                }
                if let Some(url) = value["testUrl"].as_str().filter(|url| !url.trim().is_empty()) {
                    test_url = Some(url.to_owned());
                }
                let now = value["now"].as_str().ok_or("PROXY_STATUS_FAILED")?;
                if now.is_empty() && !(self.native && members.iter().any(String::is_empty)) {
                    return Ok(None);
                }
                if !self.native && !members.iter().any(|member| member == now) {
                    return Err("PROXY_STATUS_FAILED".into());
                }
                tag = now.to_owned();
            }
            Err("PROXY_STATUS_FAILED".into())
        })
        .await
        .map_err(|_| "PROXY_STATUS_FAILED".to_string())?
    }
}

impl NodeTunnel {
    pub(crate) fn native_provider_failed(&self, kind: &str, name: &str) -> bool {
        self.provider_progress
            .as_ref()
            .is_some_and(|p| p.failed(kind, name))
    }
    pub(crate) fn native_directory(&self) -> &Path {
        &self._runtime_dir.0
    }
    pub(crate) fn native_directory_lease(&self) -> Arc<RuntimeDirectory> {
        self._runtime_dir.clone()
    }
    pub fn failure(&self, fallback: String) -> String {
        super::codex_proxy_engine_errors::code(self.error.load(Ordering::Relaxed))
            .unwrap_or(&fallback)
            .to_owned()
    }

    pub fn is_running(&self) -> bool {
        self.child
            .lock()
            .is_ok_and(|mut child| matches!(child.try_wait(), Ok(None)))
    }
    /// Reclamation must preserve a child whose state cannot be read immediately.
    pub(crate) fn try_is_running(&self) -> Option<bool> {
        self.child
            .try_lock()
            .ok()?
            .try_wait()
            .ok()
            .map(|status| status.is_none())
    }

    pub fn proxy_url(&self) -> &str {
        &self.proxy_url
    }

    pub fn selection_reader(&self) -> Option<SelectionReader> {
        self.selection.clone()
    }
    pub(crate) fn diagnostic_id(&self) -> uuid::Uuid {
        self.id
    }

    pub fn controller(&self) -> EngineController {
        self.controller.clone()
    }

    pub(crate) fn request_route_observer(&self) -> RequestRouteObserver {
        request_route_observer(&self.proxy_url, &self.controller, self.selection.as_ref())
    }
    pub async fn selected_node(&self) -> Result<Option<String>, String> {
        match &self.selection {
            Some(reader) => reader.selected_node().await,
            None => Ok(None),
        }
    }

    pub async fn stop(self) -> Result<(), String> {
        self.trace.stopping(&self.child, "explicit_stop");
        self.child
            .lock()
            .map_err(|_| "PROXY_ENGINE_STOP_FAILED")?
            .start_kill()
            .map_err(|_| "PROXY_ENGINE_STOP_FAILED")?;
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let exited = self
                    .child
                    .lock()
                    .map_err(|_| "PROXY_ENGINE_STOP_FAILED")?
                    .try_wait()
                    .map_err(|_| "PROXY_ENGINE_STOP_FAILED")?
                    .is_some();
                if exited {
                    return Ok::<(), String>(());
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .map_err(|_| "PROXY_ENGINE_STOP_FAILED")?
    }
}

impl Drop for NodeTunnel {
    fn drop(&mut self) {
        self.trace.stopping(&self.child, "lease_drop");
        for reader in self.error_readers.drain(..) {
            reader.abort();
        }
        request_child_stop(&self.child, self.id);
        if let Ok(mut children) = CHILDREN.lock() {
            children.remove(&self.id);
        }
    }
}

/// Called synchronously at host exit: signal only, never wait or spawn a shell.
/// Covers children still starting, not merely committed account runtimes.
pub fn shutdown_all() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    let children = CHILDREN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter_map(|(id, (child, trace))| child.upgrade().map(|child| (*id, child, trace.clone())))
        .collect::<Vec<_>>();
    for (id, child, trace) in children {
        trace.stopping(&child, "host_shutdown");
        request_child_stop(&child, id);
    }
}

fn request_child_stop(child: &Mutex<Child>, id: uuid::Uuid) {
    let mut child = child
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Err(error) = child.start_kill() {
        super::logger::log_warn(&format!(
            "[ProxyEngine] stop_failed: tunnel_id={id}, kind={:?}, os_code={:?}",
            error.kind(),
            error.raw_os_error()
        ));
    }
}

/// Explicitly installed engines take precedence; lookup never downloads or searches PATH.
pub async fn engine_ready() -> Result<bool, String> {
    match engine_path_async().await {
        Ok(_) => Ok(true),
        Err(error) if error == "PROXY_ENGINE_MISSING" => Ok(false),
        Err(error) => Err(error),
    }
}

/// Filesystem lookup must never run on an async runtime thread or under a runtime lock.
pub(crate) async fn engine_path_async() -> Result<PathBuf, String> {
    tokio::time::timeout(
        Duration::from_secs(3),
        tokio::task::spawn_blocking(engine_path),
    )
    .await
    .map_err(|_| "PROXY_ENGINE_TIMEOUT")?
    .map_err(|_| "PROXY_ENGINE_START_FAILED")?
}

fn engine_path() -> Result<PathBuf, String> {
    if let Some(path) = super::codex_proxy_engine_install::managed_path()? {
        return Ok(path);
    }
    let name = if cfg!(windows) {
        "mihomo.exe"
    } else {
        "mihomo"
    };
    // Do not search PATH or download executables implicitly at runtime.
    let current = std::env::current_exe().map_err(|_| "PROXY_ENGINE_MISSING")?;
    for candidate in engine_candidates(&current, name) {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    #[cfg(debug_assertions)]
    {
        let local = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sidecars/mihomo/bin")
            .join(name);
        if local.is_file() {
            return Ok(local);
        }
    }
    Err("PROXY_ENGINE_MISSING".into())
}

fn engine_candidates(current_exe: &Path, name: &str) -> Vec<PathBuf> {
    let Some(parent) = current_exe.parent() else {
        return Vec::new();
    };
    let mut candidates = vec![
        parent.join(name),
        parent.join("proxy-engine").join(name),
        parent.join("resources").join("proxy-engine").join(name),
    ];
    // macOS app bundle: Contents/MacOS/app -> Contents/Resources/proxy-engine
    if let Some(contents) = parent.parent() {
        candidates.push(contents.join("Resources").join("proxy-engine").join(name));
        candidates.push(contents.join("resources").join("proxy-engine").join(name));
        // Tauri Linux resources live under ../lib/<executable name> for
        // AppImage, deb/rpm, and local builds, not beside the executable.
        #[cfg(target_os = "linux")]
        if let Some(exe_name) = current_exe.file_name() {
            candidates.push(
                contents
                    .join("lib")
                    .join(exe_name)
                    .join("proxy-engine")
                    .join(name),
            );
        }
    }
    candidates
}

fn command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    // Avoid inherited global proxy/credential settings affecting node connections.
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "no_proxy",
    ] {
        command.env_remove(key);
    }
    for (key, _) in std::env::vars_os() {
        if inherited_engine_override(&key) {
            command.env_remove(key);
        }
    }
    command
}

fn runtime_command(binary: &Path, directory: &Path) -> Command {
    let mut command = command(binary);
    command
        .args(["-f", "-"])
        .arg("-d")
        .arg(directory)
        // Empty stdin must never fall back to a config in the host's working directory.
        .current_dir(directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn inherited_engine_override(key: &std::ffi::OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    key.starts_with("CLASH_")
        || key.starts_with("MIHOMO_")
        || matches!(key.as_str(), "SKIP_SAFE_PATH_CHECK" | "SAFE_PATHS")
}

pub(crate) async fn verify_version(binary: &Path) -> Result<(), String> {
    verify_version_with_timeout(binary, Duration::from_secs(3)).await
}

/// Installation is a cold launch: OS security assessment can precede any output.
/// Runtime callers retain their short deadline; installers supply a separate budget.
pub(crate) async fn verify_version_with_timeout(
    binary: &Path,
    timeout: Duration,
) -> Result<(), String> {
    let output = tokio::time::timeout(timeout, async {
        let mut command = command(binary);
        command
            .arg("-v")
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let (child, _process_lifetime) = process::spawn(&mut command)?;
        child.wait_with_output().await
    })
    .await
    .map_err(|_| {
        super::logger::log_warn(&format!(
            "[ProxyEngine] version check timed out (budget_ms={})",
            timeout.as_millis()
        ));
        "PROXY_ENGINE_TIMEOUT"
    })?
    .map_err(|error| {
        // Never log a binary path, arbitrary process output or inherited credentials.
        super::logger::log_warn(&format!(
            "[ProxyEngine] version check spawn failed (kind={:?}, os_code={:?})",
            error.kind(),
            error.raw_os_error()
        ));
        "PROXY_ENGINE_START_FAILED"
    })?;
    if !output.status.success() {
        super::logger::log_warn(&format!(
            "[ProxyEngine] version check exited unsuccessfully (status={})",
            output.status
        ));
        return Err("PROXY_ENGINE_START_FAILED".into());
    }
    if !version_matches(&output.stdout) {
        super::logger::log_warn("[ProxyEngine] version check returned an unexpected version");
        return Err("PROXY_ENGINE_VERSION".into());
    }
    Ok(())
}

fn version_matches(output: &[u8]) -> bool {
    let text = String::from_utf8_lossy(output);
    let mut words = text.split_whitespace();
    words.next() == Some("Mihomo")
        && words.next() == Some("Meta")
        && words
            .next()
            .is_some_and(|v| v.strip_prefix('v').unwrap_or(v) == ENGINE_VERSION)
}

fn configuration(
    outbound: Value,
    port: u16,
    username: &str,
    password: &str,
) -> Result<Value, String> {
    if let Some((profile, target, _)) = native_profile::from_outbound(&outbound)? {
        return native_profile::configuration(&profile, &target, port, username, password);
    }
    let (proxies, groups) = super::codex_proxy_catalog_binding::runtime_parts(outbound)?;
    Ok(json!({
        "mixed-port": port, "bind-address": "127.0.0.1", "allow-lan": false,
        "authentication": [format!("{username}:{password}")], "skip-auth-prefixes": [],
        "mode": "rule", "log-level": "warning", "ipv6": true,
        "find-process-mode": "off", "geo-auto-update": false,
        "profile": {"store-selected": false, "store-fake-ip": false},
        "tun": {"enable": false}, "sniffer": {"enable": false},
        "dns": {"enable": false},
        "proxies": proxies, "proxy-groups": groups,
        "rules": ["MATCH,account-node"]
    }))
}

async fn start_resource(
    input: &str,
    desktop: bool,
    unified_delay: bool,
) -> Result<NodeTunnel, String> {
    let outbounds = super::codex_proxy_catalog_binding::outbounds(input)?;
    let names = super::codex_proxy_catalog_binding::names(input)?;
    let binary = engine_path_async().await?;
    start_with_binary_options(
        &binary,
        json!(outbounds),
        desktop,
        Some(names),
        super::codex_proxy_catalog_binding::decode(input)?.network,
        unified_delay,
    )
    .await
}

pub async fn start(input: &str) -> Result<NodeTunnel, String> {
    if input.starts_with(super::codex_proxy_catalog_binding::PREFIX) {
        return start_resource(input, false, false).await;
    }
    let outbound = crate::modules::codex_proxy_node_parser::parse_node_link(input)?;
    let name = url::Url::parse(input)
        .ok()
        .and_then(|url| {
            url.fragment()
                .and_then(|name| urlencoding::decode(name).ok())
                .map(|name| name.into_owned())
        })
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "{}:{}",
                outbound["server"].as_str().unwrap_or_default(),
                outbound["server_port"]
            )
        });
    let binary = engine_path_async().await?;
    start_with_binary_named(
        &binary,
        outbound,
        false,
        Some(BTreeMap::from([("account-node".into(), name)])),
    )
    .await
}

/// A latency check gets its own authenticated controller and process. Unified
/// delay affects only this isolated probe, never an account's running tunnel.
pub async fn start_latency(input: &str) -> Result<NodeTunnel, String> {
    if input.starts_with(super::codex_proxy_catalog_binding::PREFIX) {
        return start_resource(input, false, true).await;
    }
    let outbound = crate::modules::codex_proxy_node_parser::parse_node_link(input)?;
    let binary = engine_path_async().await?;
    start_with_binary_options(&binary, outbound, false, None, Default::default(), true).await
}

/// Desktop Chromium cannot authenticate a SOCKS proxy from command-line flags.
/// This explicitly requested listener is loopback-only, but not a local-user ACL.
pub async fn start_desktop(input: &str) -> Result<NodeTunnel, String> {
    if input.starts_with(super::codex_proxy_catalog_binding::PREFIX) {
        return start_resource(input, true, false).await;
    }
    let outbound = desktop_outbound(input)?;
    let binary = engine_path_async().await?;
    start_with_binary_mode(&binary, outbound, true).await
}

/// A sidecar receives an authenticated loopback proxy URL, never the upstream
/// proxy credentials. Unlike Chromium, it can use the random local SOCKS auth.
pub async fn start_sidecar(input: &str) -> Result<NodeTunnel, String> {
    if input.starts_with(super::codex_proxy_catalog_binding::PREFIX) {
        return start_resource(input, false, false).await;
    }
    let outbound = if direct_scheme(input) {
        desktop_outbound(input)?
    } else {
        crate::modules::codex_proxy_node_parser::parse_node_link(input)?
    };
    let binary = engine_path_async().await?;
    start_with_binary(&binary, outbound).await
}

fn direct_scheme(input: &str) -> bool {
    url::Url::parse(input)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h"))
}

fn desktop_outbound(input: &str) -> Result<Value, String> {
    let url = url::Url::parse(input).map_err(|_| "PROXY_INVALID_URL")?;
    if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h") {
        return crate::modules::codex_proxy_node_parser::parse_node_link(input);
    }
    crate::modules::codex_account_proxy::normalize_direct_proxy(input)?;
    let decode = |value: &str| {
        urlencoding::decode(value)
            .map(|s| s.into_owned())
            .map_err(|_| "PROXY_INVALID_URL".to_string())
    };
    let host = url
        .host_str()
        .ok_or("PROXY_INVALID_URL")?
        .trim_start_matches('[')
        .trim_end_matches(']');
    let mut outbound = json!({
        "type": if url.scheme().starts_with("socks") { "socks" } else { "http" },
        "server": host, "server_port": url.port_or_known_default().ok_or("PROXY_INVALID_URL")?,
        "connect_timeout": "10s"
    });
    if url.scheme().starts_with("socks") {
        outbound["version"] = json!("5");
    }
    if url.scheme() == "https" {
        outbound["tls"] = json!({"enabled":true,"server_name":host});
    }
    if !url.username().is_empty() || url.password().is_some() {
        outbound["username"] = json!(decode(url.username())?);
        outbound["password"] = json!(decode(url.password().unwrap_or(""))?);
    }
    Ok(outbound)
}

async fn start_with_binary(binary: &Path, outbound: Value) -> Result<NodeTunnel, String> {
    start_with_binary_mode(binary, outbound, false).await
}

async fn start_with_binary_mode(
    binary: &Path,
    outbound: Value,
    desktop: bool,
) -> Result<NodeTunnel, String> {
    start_with_binary_named(binary, outbound, desktop, None).await
}

async fn start_with_binary_named(
    binary: &Path,
    outbound: Value,
    desktop: bool,
    names: Option<BTreeMap<String, String>>,
) -> Result<NodeTunnel, String> {
    start_with_binary_options(binary, outbound, desktop, names, Default::default(), false).await
}
async fn start_with_binary_options(
    binary: &Path,
    outbound: Value,
    desktop: bool,
    names: Option<BTreeMap<String, String>>,
    network: super::codex_proxy_network::NetworkOptions,
    unified_delay: bool,
) -> Result<NodeTunnel, String> {
    network.validate()?;
    let startup_timeout = if outbound["inspection"] == true
        || outbound
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["inspection"] == true))
    {
        Duration::from_secs(35)
    } else {
        START_TIMEOUT
    };
    let outbound = native_profile::resolve(outbound).await?;
    let (outbound, dependencies) = native::dependencies(binary, outbound).await?;
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return Err("PROXY_ENGINE_STOPPED".into());
    }
    let lease_binary = binary.to_owned();
    let engine_lease = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::task::spawn_blocking(move || {
            super::codex_proxy_engine_install::lease_managed(&lease_binary)
        }),
    )
    .await
    .map_err(|_| "PROXY_ENGINE_TIMEOUT")?
    .map_err(|_| "PROXY_ENGINE_START_FAILED")?
    .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    super::codex_proxy_engine_install::verify_managed(binary).await?;
    verify_version(binary).await?;
    let mut tunnel = tokio::time::timeout(
        startup_timeout,
        start_inner(
            binary,
            outbound,
            desktop,
            engine_lease,
            names,
            network,
            unified_delay,
        ),
    )
    .await
    .map_err(|_| "PROXY_ENGINE_TIMEOUT".to_string())??;
    tunnel._dependencies = dependencies;
    Ok(tunnel)
}

const MIXED_PORT_ATTEMPTS: usize = 64;

fn mixed_port_candidate(attempt: usize) -> u16 {
    if attempt == 0 {
        0
    } else {
        // Consecutive ephemeral TCP ports can fall in the same UDP exclusion.
        use rand::Rng;
        rand::thread_rng().gen_range(49_152..=u16::MAX)
    }
}

// Mihomo's mixed listener needs both transports on the same loopback port.
// Windows can exclude a port for UDP while still offering it to TCP bind(0).
fn reserve_mixed_port(
    mut candidate_port: impl FnMut(usize) -> u16,
) -> Result<(std::net::TcpListener, std::net::UdpSocket), String> {
    use std::io::ErrorKind::{AddrInUse, PermissionDenied};
    use std::net::{Ipv4Addr, TcpListener, UdpSocket};
    for attempt in 0..MIXED_PORT_ATTEMPTS {
        let candidate = candidate_port(attempt);
        let tcp = match TcpListener::bind((Ipv4Addr::LOCALHOST, candidate)) {
            Ok(socket) => socket,
            Err(e) if matches!(e.kind(), AddrInUse | PermissionDenied) => continue,
            Err(_) => return Err("PROXY_ENGINE_START_FAILED".into()),
        };
        let addr = tcp.local_addr().map_err(|_| "PROXY_ENGINE_START_FAILED")?;
        match UdpSocket::bind(addr) {
            Ok(udp) => return Ok((tcp, udp)),
            Err(e) if matches!(e.kind(), AddrInUse | PermissionDenied) => continue,
            Err(_) => return Err("PROXY_ENGINE_START_FAILED".into()),
        }
    }
    Err("PROXY_ENGINE_START_FAILED".into())
}

#[cfg(test)]
mod mixed_port_tests {
    use super::{mixed_port_candidate, reserve_mixed_port, MIXED_PORT_ATTEMPTS};
    use std::net::{Ipv4Addr, TcpListener, UdpSocket};

    #[test]
    fn retries_when_tcp_is_available_but_udp_is_busy() {
        let (blocker_tcp, blocker_udp) = reserve_mixed_port(mixed_port_candidate).unwrap();
        let addr = blocker_udp.local_addr().unwrap();
        drop(blocker_tcp);
        // The previous TCP-only check would accept this same port.
        drop(TcpListener::bind(addr).unwrap());
        let mut attempts = 0;
        let (tcp, udp_reservation) = reserve_mixed_port(|attempt| {
            attempts += 1;
            if attempt == 0 {
                addr.port()
            } else {
                mixed_port_candidate(attempt - 1)
            }
        })
        .unwrap();

        assert!(attempts >= 2);
        assert_ne!(tcp.local_addr().unwrap(), addr);
        assert_eq!(
            tcp.local_addr().unwrap(),
            udp_reservation.local_addr().unwrap()
        );
        assert_eq!(tcp.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
        assert_eq!(blocker_udp.local_addr().unwrap(), addr);
    }

    #[test]
    fn stops_retrying_when_every_candidate_is_busy() {
        let (tcp, udp) = reserve_mixed_port(mixed_port_candidate).unwrap();
        let addr = udp.local_addr().unwrap();
        drop(tcp);
        let mut attempts = 0;
        let error = reserve_mixed_port(|_| {
            attempts += 1;
            addr.port()
        })
        .unwrap_err();

        assert_eq!(attempts, MIXED_PORT_ATTEMPTS);
        assert_eq!(error, "PROXY_ENGINE_START_FAILED");
        assert!(UdpSocket::bind(addr).is_err());
    }
}

async fn start_inner(
    binary: &Path,
    outbound: Value,
    desktop: bool,
    engine_lease: Option<std::fs::File>,
    names: Option<BTreeMap<String, String>>,
    network: super::codex_proxy_network::NetworkOptions,
    unified_delay: bool,
) -> Result<NodeTunnel, String> {
    let native = native_profile::from_outbound(&outbound)?;
    let provider_progress = native.as_ref().map(|(p, _, _)| {
        Arc::new(super::codex_proxy_engine_errors::ProviderProgress::new(
            &p.config,
        ))
    });
    let entry = native
        .as_ref()
        .map(|(p, t, _)| {
            if (t["name"] == "GLOBAL" && !t["provider"].is_string())
                || (t["rules"] == true && p.config["mode"] == "global")
            {
                "GLOBAL".into()
            } else if t["rules"] == true {
                String::new()
            } else {
                p.entry()
            }
        })
        .unwrap_or_else(|| "account-node".into());
    let names = native
        .as_ref()
        .filter(|(p, _, _)| !p.names.is_empty())
        .map(|(p, t, _)| {
            let mut names = p.names.clone();
            names.insert(
                entry.clone(),
                t["name"].as_str().unwrap_or(&p.rules_name).to_owned(),
            );
            names
        })
        .or(names);
    let (listener, udp_reservation) = reserve_mixed_port(mixed_port_candidate)?;
    let port = listener
        .local_addr()
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?
        .port();
    let username = uuid::Uuid::new_v4().simple().to_string();
    let password = uuid::Uuid::new_v4().simple().to_string();
    let mut config = configuration(outbound, port, &username, &password)?;
    network.apply(&mut config)?;
    if unified_delay {
        config["unified-delay"] = json!(true);
    }
    if desktop {
        config["authentication"] = json!([]);
    }
    let controller_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    let address = controller_listener
        .local_addr()
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    let secret = uuid::Uuid::new_v4().simple().to_string();
    config["external-controller"] = json!(address.to_string());
    config["secret"] = json!(secret);
    config["external-controller-cors"] = json!({
        "allow-origins": ["http://cockpit.invalid"], "allow-private-network": false
    });
    let selection = if let Some(names) = names {
        let mut groups: BTreeMap<String, Vec<String>> = config["proxy-groups"]
            .as_array()
            .ok_or("PROXY_ENGINE_START_FAILED")?
            .iter()
            .filter_map(|v| {
                Some((
                    v["name"].as_str()?.to_owned(),
                    v["proxies"]
                        .as_array()?
                        .iter()
                        .filter_map(|m| m.as_str().map(str::to_owned))
                        .collect(),
                ))
            })
            .collect();
        if let Some((profile, target, _)) = &native {
            groups.extend(profile.members.clone());
            // A pinned provider leaf can have the same name as a selector
            // (including GLOBAL). Its next hop is not that selector.
            if target["provider"].is_string() {
                if let Some(name) = target["name"].as_str() {
                    groups.remove(name);
                }
            }
            if !entry.is_empty() && entry != "GLOBAL" {
                groups.insert(
                    entry.clone(),
                    vec![target["name"].as_str().unwrap_or("REJECT").to_owned()],
                );
            }
        }
        Some(SelectionReader {
            entry: entry.clone(),
            native: native.is_some(),
            endpoint: format!("http://{address}"),
            secret: secret.clone(),
            names,
            groups,
            measured: Default::default(),
        })
    } else {
        None
    };
    let readiness_config = config.clone();
    let config = serde_json::to_vec(&config).map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    let runtime_dir = Arc::new(RuntimeDirectory::create().await?);
    if let Some((profile, _, _)) = &native {
        native_profile::restore(profile, runtime_dir.clone()).await?;
    }
    // Do not send configuration until the child is owned by its Windows job.
    let mut command = runtime_command(binary, &runtime_dir.0);
    if let Some((profile, _, _)) = &native {
        if !profile.resource_directory.is_empty() {
            command.env("SAFE_PATHS", &profile.resource_directory);
        }
    }
    // Release the port reservations only at the child handoff.
    drop((listener, udp_reservation, controller_listener));
    let (mut child, process_lifetime) = process::spawn(&mut command).map_err(|error| {
        super::logger::log_warn(&format!(
            "[ProxyEngine] protected process spawn failed (kind={:?}, os_code={:?})",
            error.kind(),
            error.raw_os_error()
        ));
        "PROXY_ENGINE_START_FAILED"
    })?;
    let mut stdin = child.stdin.take().ok_or("PROXY_ENGINE_START_FAILED")?;
    let error = Arc::new(AtomicU8::new(0));
    let mut error_readers = Vec::new();
    let id = uuid::Uuid::new_v4();
    let trace = Arc::new(ProcessTrace::new(id));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    super::logger::log_info(&format!(
        "[ProxyEngine] process_started: tunnel_id={id}, pid={:?}, local_port={port}",
        child.id()
    ));
    let child = Arc::new(Mutex::new(child));
    if let Some(stdout) = stdout {
        error_readers.push(super::codex_proxy_engine_errors::read_with_providers(
            stdout,
            error.clone(),
            trace.clone(),
            "stdout",
            Arc::downgrade(&child),
            provider_progress.clone(),
        ));
    }
    if let Some(stderr) = stderr {
        error_readers.push(super::codex_proxy_engine_errors::read_with_providers(
            stderr,
            error.clone(),
            trace.clone(),
            "stderr",
            Arc::downgrade(&child),
            provider_progress.clone(),
        ));
    }
    let tunnel = NodeTunnel {
        provider_progress,
        _dependencies: Vec::new(),
        error,
        error_readers,
        trace,
        child,
        _process_lifetime: process_lifetime,
        id,
        _engine_lease: engine_lease,
        _runtime_dir: runtime_dir,
        controller: EngineController {
            entry: entry.clone(),
            proxy_url: if desktop {
                format!("http://127.0.0.1:{port}")
            } else {
                format!("socks5h://{username}:{password}@127.0.0.1:{port}")
            },
            endpoint: format!("http://{address}"),
            secret,
            tunnel_id: id,
        },
        selection,
        proxy_url: if desktop {
            format!("http://127.0.0.1:{port}")
        } else {
            format!("socks5h://{username}:{password}@127.0.0.1:{port}")
        },
    };
    {
        let mut children = CHILDREN.lock().map_err(|_| "PROXY_ENGINE_START_FAILED")?;
        if SHUTTING_DOWN.load(Ordering::SeqCst) {
            return Err("PROXY_ENGINE_STOPPED".into());
        }
        children.insert(tunnel.id, (Arc::downgrade(&tunnel.child), tunnel.trace.clone()));
    }
    stdin
        .write_all(&config)
        .await
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    stdin
        .shutdown()
        .await
        .map_err(|_| "PROXY_ENGINE_START_FAILED")?;
    drop(stdin);
    loop {
        if !tunnel.is_running() {
            // An exited child may be observed before its final diagnostic is drained.
            // Wait only for the bounded readers, without holding the child/runtime lock.
            let _ = tokio::time::timeout(Duration::from_millis(100), async {
                while tunnel
                    .error_readers
                    .iter()
                    .any(|reader| !reader.is_finished())
                {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await;
            return Err(tunnel.failure("PROXY_ENGINE_START_FAILED".into()));
        }
        if let Ok(Ok(mut socket)) = tokio::time::timeout(
            Duration::from_millis(200),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await
        {
            let authenticated = tokio::time::timeout(Duration::from_millis(500), async {
                socket
                    .write_all(&[5, 1, if desktop { 0 } else { 2 }])
                    .await?;
                let mut response = [0; 2];
                socket.read_exact(&mut response).await?;
                if desktop {
                    return Ok::<bool, std::io::Error>(response == [5, 0]);
                }
                if response != [5, 2] {
                    return Ok::<bool, std::io::Error>(false);
                }
                let mut auth = vec![1, username.len() as u8];
                auth.extend_from_slice(username.as_bytes());
                auth.push(password.len() as u8);
                auth.extend_from_slice(password.as_bytes());
                socket.write_all(&auth).await?;
                socket.read_exact(&mut response).await?;
                Ok(response == [1, 0])
            })
            .await;
            if matches!(authenticated, Ok(Ok(true))) && tunnel.is_running() {
                if let Some((_, target, selections)) = &native {
                    let stage = if target["inventory"] == true {
                        native_profile::ProviderStage::Import
                    } else {
                        native_profile::ProviderStage::Connection
                    };
                    native_profile::wait_providers(&tunnel, &readiness_config, stage).await?;
                    for (group, selected) in selections {
                        let path = format!("proxies/{}", urlencoding::encode(group));
                        // The socket can be ready before native providers. Wait
                        // for the saved member under the outer startup deadline.
                        loop {
                            if !tunnel.is_running() {
                                return Err("PROXY_ENGINE_START_FAILED".into());
                            }
                            if let Ok(metadata) =
                                native_request(&tunnel.controller, &path, None).await
                            {
                                if metadata["all"].as_array().is_some_and(|all| {
                                    all.iter().any(|name| name.as_str() == Some(selected))
                                }) {
                                    break;
                                }
                            }
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                        native_request(&tunnel.controller, &path, Some(json!({"name":selected})))
                            .await?;
                    }
                }
                return Ok(tunnel);
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}
