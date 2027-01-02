use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

use axum::{
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use tokio::{
    net::TcpListener,
    sync::{watch, Semaphore},
    task::JoinHandle,
};

use super::{
    contract::{Caller, Host, ServiceError},
    identity::IdentityStore,
    lifecycle::{stopping_error, Activity, RequestTracker, StopSignal},
};

#[derive(Clone, Debug)]
pub struct Options {
    /// Preserve client protocol IDs when disabled; continuity checks still apply.
    pub session_identity_mapping_enabled: bool,
    /// Authenticated API keys may continue explicitly supplied response references.
    /// This does not share identity namespaces, key permissions or usage accounting.
    pub shared_continuation_references: bool,
    /// usize::MAX leaves conversation request sizes unrestricted by the gateway.
    pub max_body_bytes: usize,
    /// Per uploaded image file, rather than the sum of a multipart request.
    pub max_upload_bytes: usize,
    /// Ordinary Go responses are collected without a gateway size cap.
    pub max_response_bytes: usize,
    /// Independent Images API; OAuth images use ordinary Responses limits.
    pub max_image_response_bytes: usize,
    /// Codex executor SSE line budget.
    pub max_event_bytes: usize,
    /// Chat provider gateway SSE line budget.
    pub max_provider_event_bytes: usize,
    /// Zero preserves the host's per-account concurrency policy without another global cap.
    pub max_in_flight: usize,
    pub request_timeout: Duration,
    pub request_body_timeout: Option<Duration>,
    pub idle_timeout: Duration,
}

impl Options {
    pub(super) fn body_timeout(&self) -> Duration {
        self.request_body_timeout.unwrap_or(self.request_timeout)
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            session_identity_mapping_enabled: true,
            shared_continuation_references: false,
            max_body_bytes: usize::MAX,
            max_upload_bytes: 64 * 1024 * 1024,
            max_response_bytes: usize::MAX,
            max_image_response_bytes: 96 * 1024 * 1024,
            max_event_bytes: 50 * 1024 * 1024,
            max_provider_event_bytes: 4 * 1024 * 1024,
            max_in_flight: 0,
            request_timeout: Duration::from_secs(30),
            request_body_timeout: None,
            idle_timeout: Duration::from_secs(180),
        }
    }
}

// Each request gets one immutable snapshot. Listener, permits and session
// state are shared even when new timeout settings are published.
#[derive(Clone)]
struct LiveState(watch::Sender<Arc<AppState>>);

impl axum::extract::FromRef<LiveState> for Arc<AppState> {
    fn from_ref(state: &LiveState) -> Self {
        state.0.borrow().clone()
    }
}

#[derive(Clone)]
pub(super) struct AppState {
    pub reasoning_proofs: Arc<super::reasoning_policy::ProofCache>,
    pub host: Arc<dyn Host>,
    pub identity: Arc<IdentityStore>,
    pub options: Options,
    pub(super) large_uploads: Arc<super::large_upload::Queue>,
    pub(super) request_keys: Arc<super::delivery::Registry>,
    pub stop: StopSignal,
    pub anthropic_search: Arc<super::anthropic_search_cache::Cache>,
    pub compaction_tools: Arc<super::compaction_tools_cache::Cache>,
    pub workbuddy_delegate: Arc<super::workbuddy_delegate_runtime::Registry>,
    activity: Arc<Activity>,
    capacity: Arc<Semaphore>,
}

impl AppState {
    #[cfg(test)]
    pub(super) async fn test_state(
        host: Arc<dyn Host>,
        identity_path: PathBuf,
    ) -> (Arc<Self>, watch::Sender<bool>) {
        let options = Options::default();
        let (stop_tx, stop_rx) = watch::channel(false);
        let identity = Arc::new(IdentityStore::open(identity_path.clone()).unwrap());
        let delegate = super::workbuddy_delegate_runtime::Registry::new(
            identity_path.with_extension("ag-sessions"),
            identity_path.with_extension("wb-sessions"),
        );
        let state = Arc::new(Self {
            large_uploads: super::large_upload::for_listener().await,
            request_keys: Default::default(),
            reasoning_proofs: Default::default(),
            anthropic_search: Default::default(),
            compaction_tools: Default::default(),
            workbuddy_delegate: Arc::new(delegate),
            host,
            identity,
            capacity: Arc::new(Semaphore::new(options.max_in_flight)),
            options,
            stop: StopSignal(stop_rx),
            activity: Arc::new(Activity::default()),
        });
        (state, stop_tx)
    }

    pub(super) fn begin_with_peer(
        &self,
        peer: Option<SocketAddr>,
    ) -> Result<RequestTracker, ServiceError> {
        let mut tracker = self.begin()?;
        tracker.set_peer(peer.map(|address| address.ip().to_canonical()));
        Ok(tracker)
    }

    pub(super) fn blocking_work(&self) -> super::lifecycle::BlockingWorkGuard {
        super::lifecycle::BlockingWorkGuard::new(self.activity.clone())
    }

    pub fn begin(&self) -> Result<RequestTracker, ServiceError> {
        if self.stop.stopped() || !self.activity.accepting.load(Ordering::SeqCst) {
            return Err(stopping_error());
        }
        let permit = if self.options.max_in_flight == 0 {
            None
        } else {
            Some(self.capacity.clone().try_acquire_owned().map_err(|_| {
                ServiceError::new(
                    429,
                    "service_busy",
                    "The API service has reached its concurrent request limit",
                )
            })?)
        };
        let tracker = RequestTracker::new(
            self.activity.clone(),
            self.host.clone(),
            self.stop.clone(),
            permit,
        );
        if self.stop.stopped() || !self.activity.accepting.load(Ordering::SeqCst) {
            return Err(stopping_error());
        }
        Ok(tracker)
    }

    pub async fn authorize(&self, headers: &HeaderMap) -> Result<Caller, ServiceError> {
        self.authorize_for(headers, false).await
    }

    pub(super) async fn authorize_for(&self, headers: &HeaderMap, management: bool) -> Result<Caller, ServiceError> {
        let bearer = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ServiceError::new(401, "invalid_api_key", "A valid Bearer API key is required")
            })?;
        let mut stop = self.stop.clone();
        let authorization = if management { self.host.authorize_management(bearer) } else { self.host.authorize(bearer) };
        tokio::select! {
            _ = stop.wait() => Err(stopping_error()),
            result = tokio::time::timeout(self.options.request_timeout, authorization) =>
                result.map_err(|_| ServiceError::new(504, "authorization_timeout", "API key validation timed out"))?,
        }
    }

    pub(super) async fn model_catalog(
        &self,
        caller: &Caller,
    ) -> Result<serde_json::Value, ServiceError> {
        let mut stop = self.stop.clone();
        tokio::select! {
            _ = stop.wait() => Err(stopping_error()),
            result = tokio::time::timeout(self.options.request_timeout, self.host.models(caller)) =>
                result.map_err(|_| ServiceError::new(504, "model_catalog_timeout", "Model catalog lookup timed out"))?,
        }
    }
}

pub(super) fn request_peer(request: &axum::http::Extensions) -> Option<SocketAddr> {
    request.get::<axum::extract::ConnectInfo<SocketAddr>>().map(|peer| peer.0)
}

pub struct Handle {
    state: LiveState,
    delegate: Arc<super::workbuddy_delegate_runtime::Registry>,
    pub addr: SocketAddr,
    host: Arc<dyn Host>,
    identity: Arc<IdentityStore>,
    stop: watch::Sender<bool>,
    activity: Arc<Activity>,
    task: Option<JoinHandle<Result<(), std::io::Error>>>,
    maintenance_task: Option<JoinHandle<()>>,
}

impl Handle {
    pub(crate) fn set_acp_limits(&self, collection: &crate::models::codex_local_access::CodexLocalAccessCollection) {
        self.delegate.configure_capacity(collection);
    }

    pub(crate) fn acp_status(&self, release_idle: bool) -> crate::models::codex_local_access::CodexAcpStatus {
        self.delegate.capacity_status(release_idle)
    }

    #[cfg(test)]
    pub(super) fn acp_registry(&self) -> Arc<super::workbuddy_delegate_runtime::Registry> {
        self.delegate.clone()
    }

    #[cfg(test)]
    pub(super) fn upload_queue(&self) -> Arc<super::large_upload::Queue> {
        self.state.0.borrow().large_uploads.clone()
    }

    #[cfg(test)]
    pub(super) fn upload_counters(&self) -> (usize, usize, u64) {
        self.state.0.borrow().large_uploads.counters()
    }

    #[cfg(test)]
    pub(super) fn upload_waiting_bytes(&self) -> u64 {
        self.state.0.borrow().large_uploads.waiting_bytes()
    }

    #[cfg(test)]
    pub(super) fn upload_pre_output_bytes(&self) -> u64 {
        self.state.0.borrow().large_uploads.pre_output_bytes()
    }

    pub(crate) fn set_timeouts(&self, body: Duration, request: Duration, idle: Duration) {
        self.state.0.send_if_modified(|snapshot| {
            let options = &snapshot.options;
            if (options.request_body_timeout, options.request_timeout, options.idle_timeout)
                == (Some(body), request, idle) {
                return false;
            }
            let options = &mut Arc::make_mut(snapshot).options;
            options.request_body_timeout = Some(body);
            options.request_timeout = request;
            options.idle_timeout = idle;
            true
        });
    }

    pub(crate) fn acp_context(&self, caller: &str, thread: &str) -> Option<serde_json::Value> {
        self.delegate.context(caller, thread)
    }

    pub(crate) fn saved_acp_context(
        &self, caller: &str, thread: &str, antigravity: bool, root: Option<std::path::PathBuf>,
    ) -> impl std::future::Future<Output = Option<serde_json::Value>> + Send + 'static {
        let registry = Arc::clone(&self.delegate);
        let owner = super::workbuddy_delegate_runtime::Owner {
            caller_id: caller.to_owned(), thread_id: thread.to_owned(),
        };
        async move { registry.saved_context(owner, antigravity, root).await }
    }

    pub fn identity_store(&self) -> Arc<IdentityStore> {
        Arc::clone(&self.identity)
    }
    pub fn set_session_identity_mapping_enabled(&self, enabled: bool) {
        self.identity.set_session_identity_mapping_enabled(enabled);
    }
    pub fn set_cooling_disabled(&self, disabled: bool) {
        self.host.set_cooling_disabled(disabled);
    }
    pub fn set_session_affinity_enabled(&self, enabled: bool) {
        self.host.set_session_affinity_enabled(enabled);
    }
    pub fn active_requests(&self) -> usize {
        self.activity.count.load(Ordering::Acquire)
    }
    pub fn pause_if_idle(&self) -> bool {
        self.activity.accepting.store(false, Ordering::SeqCst);
        if self.activity.count.load(Ordering::SeqCst) == 0 {
            return true;
        }
        self.activity.accepting.store(true, Ordering::SeqCst);
        false
    }

    pub fn is_finished(&self) -> bool {
        self.task.as_ref().is_none_or(JoinHandle::is_finished)
            && self.activity.tasks.load(Ordering::SeqCst) == 0
    }

    pub async fn shutdown(&mut self, grace: Duration) -> Result<(), String> {
        self.stop.send_replace(true);
        if let Some(task) = self.maintenance_task.take() {
            task.abort();
            // No new maintenance worker can be submitted after this join.
            // An already submitted one retains its own BlockingWorkGuard.
            let _ = task.await;
        }
        let deadline = tokio::time::Instant::now() + grace;
        if let Some(mut task) = self.task.take() {
            match tokio::time::timeout_at(deadline, &mut task).await {
                Ok(Ok(Ok(()))) => {}
                Ok(Ok(Err(error))) => return Err(error.to_string()),
                Ok(Err(error)) => return Err(error.to_string()),
                Err(_) => {
                    task.abort();
                    let _ = task.await;
                    return Err("Native API shutdown timed out".to_string());
                }
            }
        }
        while self.activity.tasks.load(Ordering::SeqCst) > 0 {
            let changed = self.activity.changed.notified();
            if self.activity.tasks.load(Ordering::SeqCst) == 0 {
                break;
            }
            if tokio::time::timeout_at(deadline, changed).await.is_err() {
                return Err("Native API connections did not stop before the deadline".to_string());
            }
        }
        Ok(())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if let Some(task) = self.maintenance_task.take() {
            task.abort();
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

async fn bind_listener(addr: SocketAddr) -> std::io::Result<TcpListener> {
    #[cfg(windows)]
    {
        use socket2::{Domain, Protocol, Socket, Type};

        // This constructor sets WSA_FLAG_NO_HANDLE_INHERIT at socket creation.
        let socket = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
        socket.set_nonblocking(true)?;
        socket.bind(&addr.into())?;
        socket.listen(128)?;
        TcpListener::from_std(socket.into())
    }
    #[cfg(not(windows))]
    {
        TcpListener::bind(addr).await
    }
}

pub async fn start(
    addr: SocketAddr,
    host: Arc<dyn Host>,
    identity_path: PathBuf,
    options: Options,
) -> Result<Handle, String> {
    start_with_acp(addr, host, identity_path, options, None).await
}

pub(crate) async fn start_with_acp(
    addr: SocketAddr,
    host: Arc<dyn Host>,
    identity_path: PathBuf,
    options: Options,
    collection: Option<&crate::models::codex_local_access::CodexLocalAccessCollection>,
) -> Result<Handle, String> {
    if options.max_body_bytes == 0 || options.max_upload_bytes == 0 || options.max_event_bytes == 0
    {
        return Err("Native API limits must be greater than zero".to_string());
    }
    let antigravity_sessions = identity_path.with_extension("antigravity-sessions");
    let workbuddy_sessions = identity_path.with_extension(if super::workbuddy_cli::separate_sessions() {
        "workbuddy-cli-sessions"
    } else { "workbuddy-sessions" });
    let handoff = super::identity::begin_handoff(&identity_path)?;
    let (stop, receiver) = watch::channel(false);
    let identity = super::blocking::run(
        StopSignal(receiver.clone()),
        options.request_timeout,
        move || {
            let _handoff = handoff;
            let store = IdentityStore::open(identity_path.clone())
                .map_err(|message| ServiceError::new(500, "identity_state_error", message))?;
            store
                .import_handoff(
                    &super::identity::handoff_snapshot_path(&identity_path),
                    &super::identity::handoff_scope(&identity_path),
                )
                .map_err(|message| ServiceError::new(500, "identity_handoff_error", message))?;
            Ok(store)
        },
    )
    .await
    .map_err(|error| error.message)?;
    let listener = bind_listener(addr).await.map_err(|error| {
        match error.kind() {
            std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
                format!("listen tcp {addr}: bind: {error}")
            }
            _ => error.to_string(),
        }
    })?;
    let addr = listener.local_addr().map_err(|error| error.to_string())?;
    let activity = Arc::new(Activity::default());
    identity.set_session_identity_mapping_enabled(options.session_identity_mapping_enabled);
    identity.set_shared_continuation_references(options.shared_continuation_references);
    let identity = Arc::new(identity);
    let delegate = super::workbuddy_delegate_runtime::Registry::new(antigravity_sessions, workbuddy_sessions);
    if let Some(collection) = collection {
        delegate.configure_capacity(collection);
    }
    #[cfg(test)]
    let delegate = delegate.with_antigravity_fixture(host.antigravity_fixture());
    let state = Arc::new(AppState {
        large_uploads: super::large_upload::for_listener().await,
        request_keys: Default::default(),
        reasoning_proofs: Default::default(),
        anthropic_search: Default::default(),
        compaction_tools: Default::default(),
        workbuddy_delegate: Arc::new(delegate),
        host: host.clone(),
        identity: identity.clone(),
        capacity: Arc::new(Semaphore::new(options.max_in_flight)),
        options,
        stop: StopSignal(receiver.clone()),
        activity: activity.clone(),
    });
    let mut router = Router::<LiveState>::new()
        .route("/v1/models", get(models))
        .route("/models", get(models))
        .route("/v1/cockpit/quota", get(super::diagnostics::management))
        .route("/v1/cockpit/connection", get(super::diagnostics::management))
        .route("/v1/cockpit/usage", get(super::diagnostics::management))
        .route("/v1/cockpit/stats", get(super::diagnostics::management))
        .route("/v1/cockpit/requests", get(super::diagnostics::management))
        .route("/v1/cockpit/session", get(super::diagnostics::management))
        .route(
            "/v1/cockpit/diagnostics/config",
            post(super::diagnostics::management),
        )
        .route(
            "/v1/cockpit/diagnostics/events",
            get(super::diagnostics::management),
        )
        .route(
            "/v1/cockpit/auth/reset",
            post(super::diagnostics::management),
        )
        .route(
            "/v1/cockpit/accounts/reset-scheduler",
            post(super::diagnostics::management),
        )
        .route(
            "/v1/cockpit/service-tier-default",
            post(super::diagnostics::management),
        )
        .route("/v1/messages", post(super::compat_http::handle))
        .route(
            "/v1/messages/count_tokens",
            post(super::compat_http::handle),
        )
        .route("/v1beta/models", get(super::compat_http::handle))
        .route(
            "/v1beta/models/{*action}",
            get(super::compat_http::handle).post(super::compat_http::handle),
        )
        .route("/api/version", get(super::compat_http::handle))
        .route("/api/tags", get(super::compat_http::handle))
        .route("/api/show", post(super::compat_http::handle))
        .route("/api/chat", post(super::compat_http::handle))
        .route("/v1/chat/completions", post(super::edge::chat_completions))
        .route("/chat/completions", post(super::edge::chat_completions))
        .route("/v1/completions", post(super::edge::completions))
        .route("/completions", post(super::edge::completions))
        .route(
            "/v1/responses",
            post(super::http::responses).get(super::websocket::upgrade),
        )
        .route(
            "/responses",
            post(super::http::responses).get(super::websocket::upgrade),
        )
        .route("/v1/responses/compact", post(super::http::compact))
        .route("/responses/compact", post(super::http::compact))
        .route("/v1/images/generations", post(super::images::generations))
        .route("/images/generations", post(super::images::generations))
        .route("/v1/images/edits", post(super::images::edits))
        .route("/images/edits", post(super::images::edits))
        .route(
            "/v1/chat/completions/v1/responses",
            post(super::http::responses),
        )
        .route(
            "/v1/chat/completions/v1/responses/compact",
            post(super::http::compact),
        );
    for path in [
        "/v1/alpha/search",
        "/backend-api/codex/alpha/search",
        "/v1/realtime/calls",
        "/v1/realtime/client_secrets",
        "/v1/realtime/sessions",
        "/v1/realtime/transcription_sessions",
        "/v1/realtime/translations/client_secrets",
        "/backend-api/codex/realtime/calls",
        "/transcribe",
        "/v1/transcribe",
        "/backend-api/transcribe",
        "/backend-api/codex/transcribe",
        "/v1/audio/transcriptions",
        "/v1/audio/translations",
        "/v1/audio/speech",
        "/audio/transcriptions",
        "/audio/translations",
        "/audio/speech",
    ] {
        router = router.route(path, post(super::auxiliary::http));
    }
    for path in [
        "/v1/live/{call_id}",
        "/v1/realtime/calls/{call_id}",
        "/backend-api/codex/realtime/calls/{call_id}",
        "/backend-api/codex/{call_id}",
    ] {
        router = router.route(path, get(super::auxiliary::websocket));
    }
    for action in ["hangup", "accept", "reject", "refer"] {
        router = router.route(
            &format!("/v1/realtime/calls/{{call_id}}/{action}"),
            post(super::auxiliary::http),
        );
    }
    router = router
        // V3 opens a direct WebSocket here. WebRTC still creates a call by POST.
        .route(
            "/v1/live",
            post(super::auxiliary::http).get(super::auxiliary::websocket),
        )
        .route(
            "/v1/realtime",
            post(super::auxiliary::http).get(super::auxiliary::websocket),
        )
        .route(
            "/v1/realtime/translations",
            post(super::auxiliary::http).get(super::auxiliary::http),
        );
    let delegate_registry = Arc::clone(&state.workbuddy_delegate);
    let delegate = Arc::clone(&delegate_registry);
    let live = LiveState(watch::channel(state.clone()).0);
    let router = router
        .fallback(|| async {
            ServiceError::new(
                404,
                "unsupported_endpoint",
                "This endpoint is not supported by the native Responses service",
            )
        })
        .layer(DefaultBodyLimit::max(
            state
                .options
                .max_body_bytes
                .max(state.options.max_upload_bytes),
        ))
        .layer(axum::middleware::from_fn_with_state(live.clone(), super::http_compression::response))
        .layer(axum::middleware::from_fn(cors))
        .with_state(live.clone());
    let maintenance_task = spawn_identity_maintenance_loop(
        Arc::clone(&identity),
        Arc::clone(&activity),
        StopSignal(receiver.clone()),
    );
    let task = tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            StopSignal(receiver).wait().await;
            delegate_registry.shutdown().await;
        })
        .await
    });
    Ok(Handle {
        state: live,
        delegate,
        addr,
        host,
        identity,
        stop,
        activity,
        task: Some(task),
        maintenance_task: Some(maintenance_task),
    })
}

fn spawn_identity_maintenance_loop(
    identity: Arc<IdentityStore>,
    activity: Arc<Activity>,
    mut stop: StopSignal,
) -> JoinHandle<()> {
    const INITIAL_DELAY: Duration = Duration::from_secs(30);
    const INTERVAL: Duration = Duration::from_secs(10 * 60);
    const BATCH_PAUSE: Duration = Duration::from_millis(25);
    const MAX_BATCHES_PER_CYCLE: usize = 64;

    tokio::spawn(async move {
        tokio::select! {
            _ = stop.wait() => return,
            _ = tokio::time::sleep(INITIAL_DELAY) => {}
        }
        loop {
            if stop.stopped() {
                return;
            }
            if let Some(_guard) = identity.try_acquire_maintenance_guard() {
                let policy = super::identity::maintenance::MaintenancePolicy::default();
                let mut total = super::identity::maintenance::MaintenanceReport::default();
                for _ in 0..MAX_BATCHES_PER_CYCLE {
                    if stop.stopped() {
                        return;
                    }
                    if activity.count.load(Ordering::Acquire) != 0 {
                        tokio::select! {
                            _ = stop.wait() => return,
                            _ = tokio::time::sleep(Duration::from_secs(1)) => continue,
                        }
                    }
                    let store = Arc::clone(&identity);
                    let work = super::lifecycle::BlockingWorkGuard::new(Arc::clone(&activity));
                    let now_secs = chrono::Utc::now().timestamp();
                    let started = std::time::Instant::now();
                    let batch = tokio::task::spawn_blocking(move || {
                        let _work = work;
                        store.prune_archive_batch(now_secs, &policy, false)
                    })
                    .await;
                    let elapsed = started.elapsed();
                    if elapsed >= Duration::from_secs(1) {
                        tracing::warn!(target: "codex_api", elapsed_ms = elapsed.as_millis() as u64,
                            active_requests = activity.count.load(Ordering::Acquire), "[NativeAPI][slow_maintenance_batch]");
                    }
                    match batch {
                        Ok(Ok(report)) => {
                            let has_more = report.has_more;
                            total.merge(report);
                            if !has_more {
                                break;
                            }
                        }
                        Ok(Err(error)) => {
                            crate::modules::logger::log_warn(&format!(
                                "[NativeAPI][maintenance] identity.sqlite 后台清理失败: {error}"
                            ));
                            break;
                        }
                        Err(error) => {
                            crate::modules::logger::log_warn(&format!(
                                "[NativeAPI][maintenance] identity.sqlite 后台任务异常: {error}"
                            ));
                            break;
                        }
                    }
                    tokio::select! {
                        _ = stop.wait() => return,
                        _ = tokio::time::sleep(BATCH_PAUSE) => {}
                    }
                }
                if total.any_deleted() || total.vacuumed {
                    crate::modules::logger::log_info(&format!(
                        "[NativeAPI][maintenance] identity.sqlite 已清理: history={}, partial={}, checkpoints={}, items={}, vacuumed={}",
                        total.deleted_history_rows,
                        total.deleted_partial_rows,
                        total.deleted_checkpoint_rows,
                        total.deleted_item_rows,
                        total.vacuumed,
                    ));
                }
            }
            tokio::select! {
                _ = stop.wait() => return,
                _ = tokio::time::sleep(INTERVAL) => {}
            }
        }
    })
}

async fn cors(mut request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    // Keep the public credential forms accepted by the existing service. Do
    // this before every route, including Responses, uploads and WS upgrades.
    if let Some(key) = client_api_key(&request) {
        if let Ok(value) = HeaderValue::from_str(&format!("Bearer {key}")) {
            request.headers_mut().insert(header::AUTHORIZATION, value);
        }
    }
    let requested_headers = request
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
        .cloned();
    let mut response = if request.method() == axum::http::Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    response.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        requested_headers.unwrap_or_else(|| HeaderValue::from_static("*")),
    );
    response.headers_mut().insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("x-request-id, retry-after, location, x-codex-turn-state, etag"),
    );
    response
}

fn client_api_key(request: &axum::extract::Request) -> Option<String> {
    let headers = request.headers();
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        match value.split_once(' ') {
            Some((scheme, key)) if scheme.eq_ignore_ascii_case("bearer") => {
                if !key.trim().is_empty() {
                    return Some(key.trim().to_owned());
                }
            }
            _ => return Some(value.to_owned()),
        }
    }
    for name in ["x-goog-api-key", "x-api-key"] {
        if let Some(key) = headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return Some(key.to_owned());
        }
    }
    let query = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes());
    for name in ["key", "auth_token"] {
        if let Some((_, key)) = query
            .clone()
            .find(|(key, value)| key == name && !value.trim().is_empty())
        {
            return Some(key.trim().to_owned());
        }
    }
    None
}

async fn models(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Response, ServiceError> {
    let _request = state.begin()?;
    let caller = state.authorize(&headers).await?;
    let catalog = state.model_catalog(&caller).await?;
    Ok(catalog_response(&headers, &catalog))
}

// The served catalog is a caller-specific projection of several accounts.
// Revalidate the actual projection after authorization, never a provider ETag.
fn catalog_response(headers: &HeaderMap, catalog: &serde_json::Value) -> Response {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(catalog).expect("model catalog is JSON");
    let tag = format!("\"{:x}\"", Sha256::digest(&bytes));
    let matched = headers.get_all(header::IF_NONE_MATCH).iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(',')).map(str::trim)
        .any(|s| s == "*" || s.strip_prefix("W/").unwrap_or(s) == tag);
    let mut response = if matched {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
    };
    response.headers_mut().insert(header::ETAG, HeaderValue::from_str(&tag).unwrap());
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    response.headers_mut().append(header::VARY, HeaderValue::from_static("Authorization, X-API-Key"));
    response
}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::BAD_GATEWAY);
        let mut response = (status, Json(super::output_error::json_error(&self))).into_response();
        if super::delivery::no_automatic_retry(self.code) {
            response.headers_mut().insert("x-should-retry", HeaderValue::from_static("false"));
        }
        if let Some(delay) = self.retry_after {
            let seconds = delay
                .as_secs()
                .saturating_add(u64::from(delay.subsec_nanos() != 0))
                .max(1);
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
        }
        response
    }
}

pub(super) fn outbound_headers(headers: &HeaderMap) -> HeaderMap {
    let connection_fields: Vec<&str> = headers
        .get(header::CONNECTION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .collect();
    headers
        .iter()
        .filter(|(name, _)| {
            !name.as_str().starts_with("x-cockpit-")
                && !name.as_str().starts_with("cf-access-")
                && !matches!(
                    name.as_str(),
                    "chatgpt-account-id"
                        | "x-api-key"
                        | "x-goog-api-key"
                        | "host"
                        | "authorization"
                        | "cookie"
                        | "content-length"
                        | "connection"
                        | "keep-alive"
                        | "proxy-authenticate"
                        | "proxy-authorization"
                        | "te"
                        | "trailer"
                        | "transfer-encoding"
                        | "upgrade"
                        | "accept-encoding"
                        | "sec-websocket-key"
                        | "sec-websocket-version"
                        | "sec-websocket-extensions"
                        | "sec-websocket-protocol"
                        // Ingress metadata does not describe the new provider connection.
                        // Match exact names to preserve identity and custom API headers.
                        | "forwarded"
                        | "x-forwarded-for"
                        | "x-forwarded-host"
                        | "x-forwarded-proto"
                        | "x-forwarded-port"
                        | "x-forwarded-server"
                        | "x-real-ip"
                        | "true-client-ip"
                        | "cf-connecting-ip"
                        | "cf-connecting-ipv6"
                        | "cf-pseudo-ipv4"
                        | "cf-ipcountry"
                        | "cf-ray"
                        | "cf-visitor"
                        | "cf-warp-tag-id"
                        | "cf-worker"
                        | "cf-ew-via"
                        | "cdn-loop"
                )
                && !connection_fields
                    .iter()
                    .any(|field| name.as_str().eq_ignore_ascii_case(field))
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

pub(super) fn forward_remote_scope_headers(incoming:&HeaderMap,route:&super::contract::Route,outgoing:&mut HeaderMap) {
    let Some(key)=route.headers.get(header::AUTHORIZATION).and_then(|h|h.to_str().ok()).and_then(|h|h.strip_prefix("Bearer ")) else {return;};
    if !crate::modules::codex_remote_service::is_known(&route.base_url,key) {return;}
    // Only explicit public correlation fields survive a recognized Cockpit hop.
    // Routing/admin headers remain stripped by outbound_headers.
    for name in ["x-cockpit-instance-id","x-codex-instance-id","x-client-instance-id","x-codex-installation-id"] {
        if let Some(value)=incoming.get(name).filter(|v|v.as_bytes().len()<=128) {outgoing.insert(name,value.clone());}
    }
}

pub(super) fn downstream_response(status: StatusCode, headers: &HeaderMap, body: Body) -> Response {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let connection_scoped: std::collections::HashSet<String> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .collect();
    for (name, value) in headers {
        if !connection_scoped.contains(name.as_str())
            && ![
                "x-litellm-",
                "helicone-",
                "x-portkey-",
                "cf-aig-",
                "x-kong-",
                "x-bt-",
            ]
            .iter()
            .any(|prefix| name.as_str().starts_with(prefix))
            && !matches!(
                name.as_str(),
                "content-length"
                    | "content-encoding"
                    | "transfer-encoding"
                    | "connection"
                    | "keep-alive"
                    | "proxy-authenticate"
                    | "proxy-authorization"
                    | "te"
                    | "trailer"
                    | "set-cookie"
                    | "upgrade"
                    | "access-control-allow-origin"
                    | "access-control-allow-methods"
                    | "access-control-allow-headers"
                    | "access-control-allow-credentials"
                    | "access-control-expose-headers"
                    | "access-control-max-age"
                    | "x-models-etag"
                    | "x-cpa-trace-id"
            )
        {
            response.headers_mut().append(name.clone(), value.clone());
        }
    }
    response
}

#[test]
fn outbound_headers_strip_cloudflare_access_but_keep_provider_headers() {
    let mut incoming = HeaderMap::new();
    for name in [
        "Cf-Access-Jwt-Assertion",
        "CF-Access-Client-Id",
        "cf-access-client-secret",
        "cf-access-authenticated-user-email",
    ] {
        let name = name.parse::<header::HeaderName>().unwrap();
        incoming.insert(name, HeaderValue::from_static("private"));
    }
    incoming.insert("cf-aig-authorization", HeaderValue::from_static("provider"));
    incoming.insert("x-request-id", HeaderValue::from_static("request"));

    let outgoing = outbound_headers(&incoming);
    assert_eq!(outgoing.len(), 2);
    assert_eq!(outgoing["cf-aig-authorization"], "provider");
    assert_eq!(outgoing["x-request-id"], "request");
}

#[test]
fn catalog_etag_matches_only_the_served_projection() {
    use serde_json::json;
    let mut headers = HeaderMap::new();
    let catalog = json!({"models":[{"slug":"test","input_modalities":["text"]}]});
    let first = catalog_response(&headers, &catalog);
    let tag = &first.headers()[header::ETAG];
    headers.insert(header::IF_NONE_MATCH,format!("\"other\", W/{}",tag.to_str().unwrap()).parse().unwrap());
    let cached = catalog_response(&headers, &catalog);
    assert_eq!(cached.status(),304);
    assert_eq!(&cached.headers()[header::ETAG],tag);
    let other = catalog_response(&headers,&json!({"models":[]}));
    assert_eq!(other.status(),200);
    assert_ne!(&other.headers()[header::ETAG],tag);
    let mut event = json!({"type":"codex.response.metadata","headers":{"X-Models-ETag":["foreign"],"Other":"keep"}});
    let mut wire = super::response_wire::ResponseWire::default();
    event["sequence_number"] = json!(12);
    assert!(wire.stamp_event(&mut event));
    assert_eq!(event["headers"],json!({"Other":"keep"}));
    let mut next = json!({"type":"response.completed","response":{"status":"completed"}});
    assert!(wire.stamp_event(&mut next));
    assert_eq!(next["sequence_number"],13);
}
