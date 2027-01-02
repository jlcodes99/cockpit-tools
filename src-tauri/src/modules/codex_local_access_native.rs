// Host integration for the independently implemented native Responses engine.
// Reuses account storage and metrics, never the retired gateway's wire logic.
use crate::modules::codex_native_api::{self as native_api, contract as native_contract};

const NATIVE_PRIMARY_CALLER: &str = "native:primary";
const NATIVE_INTERNAL_CALLER: &str = "native:internal";
const NATIVE_ROUTING_CURSOR_LIMIT: usize = 1024;
const NATIVE_SELECTION_GATE_LIMIT: usize = 10_000;
const NATIVE_SOFT_BINDING_LIMIT: usize = 65_536;
static NATIVE_SYSTEM_PROXY_IO: std::sync::LazyLock<Arc<Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(Semaphore::new(1)));
static NATIVE_API_RUNNING: AtomicBool = AtomicBool::new(false);
static NATIVE_RESPONSE_TIMINGS_ENABLED: AtomicBool = AtomicBool::new(false);
static NATIVE_PROFILE_RUNNING: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static NATIVE_ACCOUNT_IO: std::sync::LazyLock<Arc<Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(Semaphore::new(4)));

pub(crate) fn native_api_running() -> bool {
    NATIVE_API_RUNNING.load(Ordering::Acquire) || NATIVE_PROFILE_RUNNING.load(Ordering::Acquire) > 0
}

fn native_listener_timeouts(timeouts: &CodexLocalAccessTimeouts) -> (Duration, Duration, Duration) {
    (
        Duration::from_millis(timeouts.legacy_request_read_timeout_ms.clamp(1000, LOCAL_ACCESS_TIMEOUT_MAX_MS)),
        Duration::from_millis(timeouts.legacy_request_read_timeout_ms.clamp(1000, 120_000)),
        Duration::from_millis(timeouts.legacy_stream_idle_timeout_ms.clamp(1000, 1_800_000)),
    )
}

async fn ensure_native_gateway_locked(
    collection: &CodexLocalAccessCollection,
) -> Result<(), String> {
    let bind_host = bind_host_for_collection(collection);
    let fingerprint = format!("native:{}:{}", bind_host, collection.port);
    {
        let runtime = gateway_runtime().lock().await;
        if runtime.native_handle.as_ref().is_some_and(|handle| {
            !handle.is_finished()
                && handle.addr.port() == collection.port
                && handle.addr.ip().to_string() == bind_host
        }) && runtime.sidecar_config_fingerprint.as_deref() == Some(fingerprint.as_str())
        {
            return Ok(());
        }
        if runtime
            .native_handle
            .as_ref()
            .is_some_and(|handle| !handle.pause_if_idle())
        {
            return Err("NATIVE_API_BUSY".into());
        }
    }
    let (endpoint, stopped) = stop_gateway_locked_checked("native_start").await;
    stopped?;
    if let Some(endpoint) = endpoint {
        wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await?;
    }
    // An older detached Go writer must release the port and history journal
    // before the Rust listener takes over. Match the exact managed config.
    let config_path = sidecar_config_path(&local_access_sidecar_dir()?);
    let retired = tokio::task::spawn_blocking(move || {
        process::stop_managed_sidecar_writer_for_handoff(
            CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME,
            &config_path,
            std::process::id(),
        )
    }).await.map_err(|error| format!("Cannot retire the previous API service: {error}"))??;
    if retired != 0 {
        wait_for_gateway_port_release(bind_host, collection.port).await?;
    }
    let addr = format!("{bind_host}:{}", collection.port)
        .parse()
        .map_err(|_| "NATIVE_API_INVALID_ADDRESS".to_string())?;
    let path = native_global_identity_path()?;
    let (body, request_timeout, idle_timeout) = native_listener_timeouts(&collection.timeouts);
    let options = native_api::Options {
        shared_continuation_references: true,
        session_identity_mapping_enabled: collection.session_identity_mapping_enabled,
        request_body_timeout: Some(body),
        request_timeout,
        idle_timeout,
        ..Default::default()
    };
    let host = Arc::new(NativeHostBridge {
        shared_loopback_listener: bind_host == CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST,
        ..Default::default()
    });
    native_contract::Host::set_cooling_disabled(host.as_ref(), collection.disable_cooling);
    native_contract::Host::set_session_affinity_enabled(host.as_ref(), collection.session_affinity);
    let handle = native_api::start_with_acp(addr, host.clone(), path, options, Some(collection)).await?;
    let mut runtime = gateway_runtime().lock().await;
    runtime.actual_port = Some(handle.addr.port());
    runtime.actual_bind_host = Some(bind_host.to_string());
    if let Some(latest) = runtime.collection.as_ref() {
        let (body, request, idle) = native_listener_timeouts(&latest.timeouts);
        handle.set_timeouts(body, request, idle);
        handle.set_acp_limits(latest);
    }
    runtime.native_handle = Some(handle);
    runtime.native_health_source = Some(Arc::downgrade(&host));
    runtime.sidecar_config_fingerprint = Some(fingerprint);
    runtime.applied_collection = Some(collection.clone());
    runtime.running = true;
    NATIVE_API_RUNNING.store(true, Ordering::Release);
    runtime.last_error = None;
    logger::log_codex_api_info(&format!(
        "[NativeAPI] Listening on {bind_host}:{}",
        collection.port
    ));
    Ok(())
}





fn native_patch_mode(current: &str, mode: CodexLocalAccessGatewayMode) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(current).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err("Invalid API service configuration".into());
    }
    if mode != CodexLocalAccessGatewayMode::Native && native_json_has_chatgpt_plan_reference(&value)
    {
        return Err("CHATGPT_PLAN_NATIVE_REQUIRED".into());
    }
    if mode != CodexLocalAccessGatewayMode::Native
        && value.get("apiKeys").and_then(Value::as_array).is_some_and(|keys| {
            keys.iter().any(|key| key.get("enabled").and_then(Value::as_bool).unwrap_or(true)
                && key.get("workbuddyDelegate").is_some_and(|value| !value.is_null()))
        })
    {
        return Err("WORKBUDDY_DELEGATE_NATIVE_REQUIRED".into());
    }
    value["gatewayMode"] = serde_json::to_value(mode).map_err(|error| error.to_string())?;
    value["nativeGatewayDefaultMigrated"] = json!(true);
    value["updatedAt"] = json!(now_ms());
    serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
}

fn native_json_has_chatgpt_plan_reference(value: &Value) -> bool {
    if value
        .get("officialAccountBindings")
        .and_then(Value::as_object)
        .is_some_and(|map| !map.is_empty())
    {
        return true;
    }
    ["accountIds", "imageGenerationAccountIds"]
        .iter()
        .any(|field| {
            value
                .get(field)
                .and_then(Value::as_array)
                .is_some_and(|ids| {
                    ids.iter()
                        .filter_map(Value::as_str)
                        .any(|id| id.starts_with("chatgpt_plan_"))
                })
        })
        || value
            .get("apiKeys")
            .and_then(Value::as_array)
            .is_some_and(|keys| {
                keys.iter().any(|key| {
                    native_json_has_chatgpt_plan_reference(key)
                        || key
                            .pointer("/modelRouting/routes")
                            .and_then(Value::as_array)
                            .is_some_and(|routes| {
                                routes.iter().any(|route| {
                                    route
                                        .get("providerAccountId")
                                        .and_then(Value::as_str)
                                        .is_some_and(|id| id.starts_with("chatgpt_plan_"))
                                })
                            })
                })
            })
}

fn native_validate_chatgpt_plan_mode(
    collection: &CodexLocalAccessCollection,
    mode: CodexLocalAccessGatewayMode,
) -> Result<(), String> {
    if mode != CodexLocalAccessGatewayMode::Native
        && collection.api_keys.iter().any(|key| key.enabled && key.workbuddy_delegate.is_some())
    {
        return Err("WORKBUDDY_DELEGATE_NATIVE_REQUIRED".into());
    }
    if mode != CodexLocalAccessGatewayMode::Native
        && (!collection.official_account_bindings.is_empty()
            || effective_sidecar_account_ids(collection)
                .iter()
                .any(|id| id.starts_with("chatgpt_plan_")))
    {
        return Err("CHATGPT_PLAN_NATIVE_REQUIRED".into());
    }
    Ok(())
}



#[derive(Default)]
struct NativeHostBridge {
    shared_loopback_listener: bool,
    collection_override: Option<CodexLocalAccessCollection>,
    profile_dir: Option<PathBuf>,
    account_overrides: HashMap<String, CodexAccount>,
    bindings: TokioMutex<NativeSoftBindings>,
    binding_instance: OnceLock<uuid::Uuid>,
    session_affinity_enabled: AtomicBool,
    binding_epoch: AtomicU64,
    acp_selection: Mutex<()>,
    routing_cursors: Mutex<HashMap<String, (String, u64)>>,
    selection_gates: Mutex<HashMap<String, std::sync::Weak<TokioMutex<()>>>>,
    gates: Mutex<HashMap<String, Arc<Semaphore>>>,
    account_waiters: AtomicU64,
    cooldowns: Mutex<HashMap<NativeCooldownKey, NativeCooldown>>,
    audio_hints: Mutex<NativeAudioHints>,
    cooling_disabled: AtomicBool,
    clients: Mutex<NativeHttpClientCache>,
    tls_roots: Arc<TokioMutex<Option<(Instant, Arc<rustls::RootCertStore>)>>>,
    system_proxy_cache: TokioMutex<Option<(Instant, Option<String>)>>,
}

include!("codex_local_access_native_cooldown.rs");
include!("codex_local_access_native_health.rs");
include!("codex_local_access_native_retry.rs");
include!("codex_local_access_native_official_fallback.rs");

fn native_official_report_attempt(
    report: &native_contract::RequestReport,
) -> Option<&native_api::diagnostics::DiagnosticAttempt> {
    let context = report.diagnostics.as_ref()?;
    if context.failure_phase.as_deref().is_some_and(|phase| phase != "upstream") {
        return None;
    }
    let attempt = context.attempts.last()?;
    if attempt.account_id != report.account_id
        || attempt.model_id != report.upstream_model
        || attempt.authorization_route.as_deref() != Some("official")
        || matches!(attempt.transport.as_str(), "" | "preflight")
    {
        return None;
    }
    match attempt.status? {
        200..=299 if report.success && attempt.success => Some(attempt),
        401 | 403 | 429 | 500..=599
            if !report.success && !attempt.success && attempt.failure_phase.as_deref() == Some("upstream") =>
        {
            Some(attempt)
        }
        _ => None,
    }
}

fn native_recorded_failure_cools_account(report: &native_contract::RequestReport) -> bool {
    // The final report must keep the transport's request-fault classification.
    // Retaining a soft binding is ineffective if recording the same failure
    // subsequently cools that account and forces its next request elsewhere.
    if report
        .diagnostics
        .as_ref()
        .is_some_and(|context| context.upstream_request_scoped)
        || matches!(
            report.error.as_deref(),
            Some(
                "upstream_request_scoped"
                    | "quota_reserved"
                    | "request_scoped"
                    | "connection_lifecycle"
                    | "client_cancelled"
                    | "client_disconnected"
                    | "client_interrupted"
            )
        )
    {
        return false;
    }
    if report
        .diagnostics
        .as_ref()
        .is_some_and(|d| d.endpoint.ends_with("/responses/compact"))
        && !matches!(report.status, 401 | 402 | 403 | 429)
    {
        return false;
    }
    if !report.success && !report.account_id.is_empty() && native_report_model_unavailable(report) {
        return true;
    }
    // A generic upstream 404 can describe the requested resource or endpoint.
    // Only a confirmed model-unavailable error gets the model's long cooldown.
    if report.success
        || report.account_id.is_empty()
        || !matches!(report.status, 401 | 402 | 403 | 408 | 429 | 500..=599)
    {
        return false;
    }
    if matches!(report.status, 401 | 402 | 403 | 429) {
        return true;
    }
    // These statuses were generated by this gateway, not returned by the
    // account's upstream. A shared network outage must not drain the pool.
    !matches!(
        report.error.as_deref(),
        Some(
            "upstream_unavailable"
                | "account_cooling"
                | "upstream_stream_error"
                | "upstream_websocket_lost"
                | "incomplete_upstream_stream"
                | "upstream_connect_timeout"
                | "network_recovery_exhausted"
                | "upstream_idle_timeout"
                | "upstream_total_timeout"
                | "upstream_timeout"
                | "websocket_connect_failed"
                | "websocket_connect_timeout"
                | "websocket_initial_timeout"
                | "websocket_send_failed"
                | "websocket_send_timeout"
                | "realtime_upstream_disconnected"
                | "realtime_client_disconnected"
                | "realtime_write_failed"
                | "realtime_write_timeout"
                | "service_stopping"
                | "blocking_capacity_timeout"
                | "blocking_operation_timeout"
                | "blocking_operation_failed"
                | "execution_policy_timeout"
                | "request_policy_timeout"
                | "routing_timeout"
                | "image_routing_timeout"
                | "identity_store_unavailable"
                | "identity_store_full"
                | "recovery_store_unavailable"
        )
    )
}

fn native_report_model_unavailable(report: &native_contract::RequestReport) -> bool {
    !report
        .diagnostics
        .as_ref()
        .is_some_and(|d| d.endpoint.ends_with("/responses/compact"))
        && (report.error.as_deref() == Some("upstream_model_unavailable")
            || native_api::upstream_errors::model_unavailable(
                report.status,
                &serde_json::json!({"error":{"code":report.error}}),
                &report.upstream_model,
            ))
}

impl NativeHostBridge {
    fn record_failure_cooldown(&self, report: &native_contract::RequestReport) {
        if report.success {
            if let Ok(mut states) = self.cooldowns.lock() {
                states.retain(|key, state| key.account != report.account_id || state.quota);
            }
            return;
        }
        if report.official_registration_id.is_some()
            && !report
                .account_id
                .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
        {
            return;
        }
        if !native_recorded_failure_cools_account(report) {
            return;
        }
        if report.diagnostics.as_ref().and_then(|context| context.attempts.last())
            .is_some_and(|attempt| attempt.account_id == report.account_id && attempt.confirmed_quota_cooldown_recorded)
        {
            return;
        }
        if let Ok(mut cooldowns) = self.cooldowns.lock() {
            if self.cooling_disabled.load(Ordering::Acquire) {
                return;
            }
            if report.transient_rate_limit {
                native_upsert_transient_rate_limit(&mut cooldowns, &report.account_id,
                    &report.upstream_model, report.retry_after, Instant::now());
                return;
            }
            if report
                .error_message
                .as_deref()
                .is_some_and(native_api::diagnostics::is_cloudflare_challenge)
            {
                native_upsert_challenge_cooldown(
                    &mut cooldowns,
                    &report.account_id,
                    &report.upstream_model,
                    Instant::now(),
                );
                return;
            }
            native_update_cooldown(
                &mut cooldowns,
                &report.account_id,
                &report.upstream_model,
                if native_report_model_unavailable(report) {
                    404
                } else {
                    report.status
                },
                report.retry_after,
                native_report_credential_scope(report),
                Instant::now(),
                !report.diagnostics.as_ref().and_then(|context| context.attempts.last())
                    .is_some_and(|attempt| {
                        attempt.account_id == report.account_id && attempt.failure_cooldown_recorded
                    }),
            );
        }
    }

    fn for_collection(collection: CodexLocalAccessCollection) -> Self {
        Self {
            cooling_disabled: AtomicBool::new(collection.disable_cooling),
            session_affinity_enabled: AtomicBool::new(collection.session_affinity),
            collection_override: Some(collection),
            ..Default::default()
        }
    }
    async fn collection(
        &self,
    ) -> Result<CodexLocalAccessCollection, native_contract::ServiceError> {
        match &self.collection_override {
            Some(collection) => Ok(collection.clone()),
            None => native_collection().await,
        }
    }

    // Route snapshots must drop dormant overrides even when an independent
    // key, image source or alternate authorization can still select that ID.
    async fn routing_collection(
        &self,
    ) -> Result<CodexLocalAccessCollection, native_contract::ServiceError> {
        let mut collection = self.collection().await?;
        restrict_member_preferences_to_pool(&mut collection);
        Ok(collection)
    }

    async fn collection_for_caller(
        &self,
        caller: &native_contract::Caller,
    ) -> Result<CodexLocalAccessCollection, native_contract::ServiceError> {
        let mut collection = self.collection().await?;
        if self.shared_loopback_listener && is_antigravity_api_key_id(&caller.id) {
            if let Some(key) = antigravity_api_gateway_key(&collection).await {
                if key.id == caller.id {
                    collection.api_keys.push(key);
                }
            }
        }
        Ok(collection)
    }
}

fn native_error(status: u16, code: &'static str, message: &str) -> native_contract::ServiceError {
    native_contract::ServiceError::new(status, code, message)
}

async fn native_collection() -> Result<CodexLocalAccessCollection, native_contract::ServiceError> {
    gateway_runtime()
        .lock()
        .await
        .collection
        .clone()
        .ok_or_else(|| native_error(503, "service_unavailable", "API service is not configured"))
}

fn native_key_matches(expected: &str, supplied: &str) -> bool {
    if expected.is_empty() || supplied.is_empty() {
        return false;
    }
    let mut difference = expected.len() ^ supplied.len();
    for (index, byte) in expected.bytes().enumerate() {
        difference |= usize::from(byte ^ supplied.as_bytes().get(index).copied().unwrap_or(0));
    }
    difference == 0
}

fn native_caller_key<'a>(
    collection: &'a CodexLocalAccessCollection,
    caller: &native_contract::Caller,
) -> Result<Option<&'a CodexLocalAccessApiKey>, native_contract::ServiceError> {
    if caller.id == NATIVE_INTERNAL_CALLER {
        return Ok(None);
    }
    if !collection.enabled {
        return Err(native_error(
            503,
            "service_disabled",
            "API service is disabled",
        ));
    }
    if caller.id == NATIVE_PRIMARY_CALLER && collection.api_keys.is_empty() {
        return Ok(None);
    }
    let key = collection
        .api_keys
        .iter()
        .find(|key| key.id == caller.id && key.enabled)
        .ok_or_else(|| {
            native_error(
                401,
                "invalid_api_key",
                "API key is disabled or no longer exists",
            )
        })?;
    if key.token_limit.is_some_and(|limit| key.token_used >= limit) {
        return Err(native_error(
            429,
            "token_limit_reached",
            "API key token limit reached",
        ));
    }
    check_key_budget(key, now_ms(), false)?;
    Ok(Some(key))
}

fn native_pattern_matches(pattern: &str, value: &str) -> bool {
    // Bounded wildcard matching, with '*' as the only special character.
    // Go uses per-code-point lowercase, without contextual final-sigma folding.
    let lower = |value: &str| {
        value
            .trim()
            .chars()
            .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
            .collect::<String>()
    };
    let (pattern, value) = (lower(pattern), lower(value));
    if pattern.is_empty() || value.is_empty() {
        return false;
    }
    let (pattern, value) = (pattern.as_bytes(), value.as_bytes());
    let (mut p, mut v, mut star, mut retry) = (0, 0, None, 0);
    while v < value.len() {
        if p < pattern.len() && pattern[p] == value[v] {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            retry = v;
        } else if let Some(position) = star {
            retry += 1;
            v = retry;
            p = position + 1;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

fn native_excluded(patterns: &[String], model: &str) -> bool {
    !model.is_empty()
        && patterns
            .iter()
            .any(|pattern| native_pattern_matches(pattern, model))
}

fn native_scoped_account_ids(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
) -> Vec<String> {
    active_service_account_ids(
        collection,
        match key {
            Some(key)
                if !key
                    .inherit_account_pool
                    .unwrap_or(key.account_ids.is_empty()) =>
            {
                key.account_ids.clone()
            }
            _ => collection.account_ids.clone(),
        },
    )
}

fn native_quota_allows(collection: &CodexLocalAccessCollection, account: &CodexAccount) -> bool {
    let now = now_ms();
    if pool_account_quota_cooldown(collection, account, now).is_some_and(|snapshot| snapshot.active(now)) {
        return false;
    }
    native_bound_quota_reserve_allows(collection, account)
}

fn native_is_reserve_model(model: &str) -> bool {
    model.trim().eq_ignore_ascii_case("gpt-reserve")
}

fn native_is_ordinary_quota_model(model: &str) -> bool {
    !native_is_reserve_model(model) && !native_is_spark_model(model)
}

fn native_model_quota_allows(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    model: &str,
) -> bool {
    // Official subscription sharing has its own route health and upstream
    // limits. Ordinary account quota checks apply to raw local credentials.
    if native_is_chatgpt_plan_account(account) {
        return true;
    }
    if native_is_reserve_model(model) && !account.is_api_key_auth() {
        account_has_gpt_reserve_entitlement(account)
            && native_bound_quota_reserve_allows(collection, account)
    } else {
        native_quota_allows(collection, account)
    }
}

fn native_image_allows(collection: &CodexLocalAccessCollection, account: &CodexAccount) -> bool {
    if native_is_chatgpt_plan_account(account)
        || collection.image_generation_mode != CodexLocalAccessImageGenerationMode::Enabled
    {
        return false;
    }
    match collection
        .image_generation_account_policies
        .get(&account.id)
        .copied()
        .unwrap_or_default()
    {
        CodexLocalAccessImageGenerationPolicy::Enabled => true,
        CodexLocalAccessImageGenerationPolicy::Disabled => false,
        CodexLocalAccessImageGenerationPolicy::Inherit => !account.is_api_key_auth()
            || crate::modules::codex_remote_service::for_routing_account(account).is_some_and(|remote| remote.capabilities.hosted_images),
    }
}

fn native_model_for_key(
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    model: &str,
) -> Result<String, native_contract::ServiceError> {
    let antigravity_only = key.is_some_and(|key| is_antigravity_api_key_id(&key.id));
    if antigravity_only && !is_antigravity_api_model(model) {
        return Err(native_error(403, "model_not_allowed", "Use a listed Antigravity model"));
    }
    if model.is_empty() {
        return Ok(String::new());
    }
    let model = if let Some(prefix) = key
        .and_then(|key| key.model_prefix.as_deref())
        .filter(|p| !p.is_empty())
    {
        model
            .strip_prefix(&format!("{}/", prefix.trim_end_matches('/')))
            .ok_or_else(|| {
                native_error(
                    403,
                    "model_not_allowed",
                    "Model is outside this API key namespace",
                )
            })?
    } else {
        model
    };
    let base_model = native_api::gpt_thinking::model_name(model);
    if native_excluded(&collection.excluded_models, model)
        || native_excluded(&collection.excluded_models, base_model)
        || key.is_some_and(|key| {
            native_excluded(&key.excluded_models, model)
                || native_excluded(&key.excluded_models, base_model)
                || (!key.allowed_models.is_empty()
                    && !native_excluded(&key.allowed_models, model)
                    && !native_excluded(&key.allowed_models, base_model))
        })
    {
        return Err(native_error(
            403,
            "model_not_allowed",
            "Model is not allowed for this API key",
        ));
    }
    let canonical = collection
        .model_aliases
        .iter()
        .find(|alias| alias.alias.eq_ignore_ascii_case(base_model))
        .map(|alias| alias.source_model.as_str())
        .or_else(|| {
            // Old Codex threads can still send a GPT-shaped ID to the DeepSeek
            // instance they were bound to. Shared API service keys keep GPT IDs.
            let key = key.filter(|key| {
                matches!(key.account_ids.as_slice(), [id] if key.id == provider_gateway_api_key_id(id))
            })?;
            let gateway = key.provider_gateway.as_ref().filter(|gateway| {
                codex_account::is_official_deepseek_base_url(&gateway.base_url)
            })?;
            legacy_deepseek_model_id(base_model, gateway.upstream_models.iter().map(String::as_str))
        })
        .unwrap_or(base_model);
    if antigravity_only && canonical != model {
        return Err(native_error(403, "model_not_allowed", "Use a listed Antigravity model, not an alias"));
    }
    if native_excluded(&collection.excluded_models, canonical)
        || key.is_some_and(|key| native_excluded(&key.excluded_models, canonical))
    {
        return Err(native_error(
            403,
            "model_not_allowed",
            "The upstream model is excluded for this API key",
        ));
    }
    Ok(canonical.to_string())
}

fn native_device_restriction_applies(account: &CodexAccount) -> bool {
    !account.is_api_key_auth() && !account.is_web_session_auth()
        && !account.is_agent_identity_auth() && !native_is_chatgpt_plan_account(account)
}

fn native_eligible(account: &CodexAccount) -> bool {
    !account.is_web_session_auth()
        && codex_account::api_account_auth_allows_routing(account)
        && (account.upstream_grok_account_id.is_none()
            || codex_account::is_grok_upstream_provider(account))
        && !(codex_account::is_workbuddy_upstream_provider(account)
            && account.workbuddy_model_catalog_scope.is_some()
            && account.api_model_catalog.is_empty())
        && native_wire_api(account).is_ok()
}

fn native_account_mapped_model<'a>(account: &'a CodexAccount, model: &str) -> Option<&'a str> {
    account.api_model_mappings
        .iter()
        .find(|mapping| mapping.client_model.eq_ignore_ascii_case(model))
        .map(|mapping| mapping.upstream_model.as_str())
}

fn native_account_model(account: &CodexAccount, model: &str) -> Option<String> {
    if account.is_api_key_auth() {
        let slots = automatic_api_service_account_model_slots(account);
        if !slots.is_empty() {
            return slots
                .into_iter()
                .find(|(client, _)| client.trim().eq_ignore_ascii_case(model.trim()))
                .map(|(_, upstream)| upstream);
        }
        return (provider_gateway_wire_api_for_account(account) == "responses")
            .then(|| model.to_owned());
    }
    let mapped = native_account_mapped_model(account, model).unwrap_or(model);
    Some(mapped.to_string())
}

async fn native_load_accounts(
    ids: Vec<String>,
) -> Result<Vec<CodexAccount>, native_contract::ServiceError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let permit = NATIVE_ACCOUNT_IO
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| native_error(503, "service_unavailable", "Account reader is unavailable"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        codex_account::load_accounts_for_routing(&ids)
            .map(|mut account| {
                crate::modules::codex_provider_tool_search::warm(&account);
                if let Some(remote) = crate::modules::codex_remote_service::for_account(&account) {
                    for model in remote.image_models {
                        if !account.api_model_catalog.contains(&model) { account.api_model_catalog.push(model); }
                    }
                }
                account
            })
            .collect()
    })
    .await
    .map_err(|_| native_error(500, "account_read_failed", "Unable to read accounts"))
}

fn native_quota(account: &CodexAccount) -> i32 {
    account
        .quota
        .as_ref()
        .map(|q| {
            let hourly = if q.hourly_window_present == Some(false) {
                100
            } else {
                q.hourly_percentage
            };
            let weekly = if q.weekly_window_present == Some(false) {
                100
            } else {
                q.weekly_percentage
            };
            let remaining = hourly.min(weekly);
            if remaining <= 0 && quota_has_usable_credits(q) {
                1
            } else {
                remaining
            }
        })
        .unwrap_or(100)
}

include!("codex_local_access_native_scheduler.rs");

fn native_thread_choice_removed(
    collection: &CodexLocalAccessCollection,
    caller: &native_contract::Caller,
    account: &str,
) -> Result<bool, native_contract::ServiceError> {
    let key = native_caller_key(collection, caller)?;
    if caller.id == NATIVE_INTERNAL_CALLER || key.is_some_and(|k|
        k.provider_gateway.is_some() || k.workbuddy_delegate.is_some() || k.model_routing.is_some()
    ) {
        return Ok(false);
    }
    let members = key.filter(|k| !api_key_inherits_account_pool(k))
        .map_or(&collection.account_ids, |k| &k.account_ids);
    Ok(!members.iter().any(|id| id == account))
}

impl native_contract::Host for NativeHostBridge {
    fn composer_prediction_allowed<'a>(
        &'a self, source: Option<&'a str>, target: &'a native_contract::Route,
    ) -> futures_util::future::BoxFuture<'a, Result<bool, native_contract::ServiceError>> {
        Box::pin(async move {
            // Instance-exclusive gateways do not share the pool's routing settings.
            if self.profile_dir.is_some() { return Ok(true); }
            let settings = crate::modules::config::prediction::current()
                .map_err(|_| native_error(500, "prediction_settings_unavailable", "Unable to read prediction settings"))?;
            if !settings.enabled || !settings.policy.has_overrides() { return Ok(settings.enabled); }
            let target_id = target.account_id.as_str();
            let source = source.filter(|id| *id != target_id);
            let target_api = Some(!target.chatgpt && !target.chatgpt_plan);
            let ids = std::iter::once((target_id, target_api)).chain(source.map(|id| (id, None)))
                .filter(|(id, api)| settings.policy.needs_account(id, *api))
                .map(|(id, _)| id.to_owned()).collect();
            let accounts = self.load_accounts(ids).await?;
            let allowed = |id: &str, kind: Option<bool>| {
                let account = accounts.iter().find(|a| a.id == id);
                let api = kind.or_else(|| account.map(|a| !native_is_oauth_authorization_account(a)));
                let provider = account.and_then(|a| a.api_provider_id.as_deref()).map(str::trim);
                settings.policy.allows(id, api, provider)
            };
            Ok(allowed(target_id, target_api)
                && source.is_none_or(|id| allowed(id, None)))
        })
    }

    fn thread_choice_removed<'a>(
        &'a self, caller: &'a native_contract::Caller, account: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<bool, native_contract::ServiceError>> {
        Box::pin(async move {
            if self.profile_dir.is_some() {
                return Ok(false);
            }
            if let Some(collection) = &self.collection_override {
                return native_thread_choice_removed(collection, caller, account);
            }
            let runtime = gateway_runtime().lock().await;
            let collection = runtime.collection.as_ref()
                .ok_or_else(|| native_error(503, "service_unavailable", "API service is not configured"))?;
            native_thread_choice_removed(collection, caller, account)
        })
    }

    fn switch_notice<'a>(&'a self, caller: &'a native_contract::Caller, from: &'a str, to: &'a str,
        model: &'a str, reason: String) -> futures_util::future::BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            // Dedicated instance gateways have their own bindings and keep
            // their existing platform-only notices.
            if self.profile_dir.is_some() { return Some(reason); }
            let collection = self.collection().await.ok()?;
            let key = native_caller_key(&collection, caller).ok()?;
            switch_notices::render(&collection, key, from, to, model, reason).await
        })
    }
    fn permits_acp_profile(&self, home: &Path) -> bool {
        match self.profile_dir.as_deref() {
            Some(profile) => profile == home,
            None => self.collection_override.is_none(),
        }
    }

    fn observe_official_failure<'a>(
        &'a self,
        route: &'a native_contract::Route,
        model: &'a str,
        failure: &'a native_contract::OfficialFallbackFailure,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if route
                .account_id
                .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
            {
                if failure.trigger_stage == "upstream" {
                    if failure.status == 429
                        && matches!(
                            failure.code.as_str(),
                            "subscription_sharing_usage_limit_exceeded"
                                | "usage_limit_reached"
                                | "insufficient_quota"
                                | "quota_exceeded"
                        )
                    {
                        self.route_quota_exhausted(route, failure.status, failure.retry_after)
                            .await;
                    } else {
                        self.route_failed_with_context(
                            &route.account_id,
                            model,
                            failure.status,
                            failure.retry_after,
                            matches!(failure.status, 401 | 403),
                            failure.message.as_deref(),
                        )
                        .await;
                    }
                }
                return;
            }
            native_observe_official_rejection(route, model, failure).await;
        })
    }
    fn fallback_to_local<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        failed: &'a native_contract::Route,
        request: native_contract::RouteRequest,
        failure: native_contract::OfficialFallbackFailure,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<Option<native_contract::Route>, native_contract::ServiceError>,
    > {
        Box::pin(native_fallback_to_local(
            self, caller, failed, request, failure,
        ))
    }
    fn invalidate_transport(&self, identity: &str) -> bool {
        self.clients
            .lock()
            .map(|mut cache| cache.invalidate(identity))
            .unwrap_or(false)
    }
    fn invalidate_http2_transport(&self, identity: &str) -> bool {
        self.clients.lock().map(|mut cache| cache.invalidate_http2(identity, Instant::now())).unwrap_or(false)
    }
    fn multi_agent_policy<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        route: Option<&'a native_contract::Route>,
        requested_model: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::MultiAgentPolicy, native_contract::ServiceError>,
    > {
        Box::pin(native_multi_agent_policy(
            self,
            caller,
            route,
            requested_model,
        ))
    }
    fn observe_rate_limits(&self, account_id: &str, snapshot: QuotaSnapshot, model: &str, started: Instant) {
        observe_gateway_quota(account_id, snapshot.clone(), started, !native_is_reserve_model(model));
        if native_is_ordinary_quota_model(model)
            && self
                .account_overrides
                .get(account_id)
                .cloned()
                .or_else(|| try_get_cached_account_for_routing(account_id))
                .is_none_or(|account| {
                    !account.is_api_key_auth()
                        && !account.is_agent_identity_auth()
                        && !account.is_web_session_auth()
                })
        {
            observe_routing_quota(account_id, snapshot, started);
        }
    }
    fn quota_request_started(&self, account_id: &str) {
        note_gateway_quota_request(account_id);
    }
    fn check_quota_before_send(
        &self,
        account_id: &str,
        caller: &native_contract::Caller,
        model: &str,
    ) -> Result<(), native_contract::ServiceError> {
        // Admission can precede the actual upload. A different in-flight
        // request may have just signalled a floor while we were queued.
        if caller.id != NATIVE_INTERNAL_CALLER && !native_is_reserve_model(model)
            && self.collection_override.is_none()
        {
            if let Some((floors, block, now)) = live_pool_admission(account_id) {
                return Err(pool_floor_error(floors, &block, now));
            }
        }
        let local = self
            .collection_override
            .as_ref()
            .filter(|collection| collection.bound_oauth_account_id.as_deref() == Some(account_id))
            .and_then(|collection| collection.bound_oauth_quota_reserve.as_ref());
        check_gateway_quota_before_send(account_id, self.collection_override.is_none(), local)
    }
    fn request_quota_refresh(&self, account_id: &str) {
        let bound = quota_reserve_coordinator().lock().ok()
            .is_some_and(|runtime| runtime.watched_account.as_deref() == Some(account_id));
        if bound && self.collection_override.is_none() && crate::get_app_handle().is_some() {
            trigger_bound_oauth_quota_refresh_in_background("请求发送前复核", Duration::from_secs(1));
        }
    }
    fn set_session_affinity_enabled(&self, enabled: bool) {
        if self
            .session_affinity_enabled
            .swap(enabled, Ordering::AcqRel)
            != enabled
        {
            // Route preparation observes this epoch before reading/publishing
            // bindings. Never block a synchronous configuration callback.
            self.binding_epoch.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn set_cooling_disabled(&self, disabled: bool) {
        self.cooling_disabled.store(disabled, Ordering::Release);
        if disabled {
            if let Ok(mut states) = self.cooldowns.lock() {
                states.retain(|_, state| state.reason == NATIVE_CONFIRMED_QUOTA);
            }
        }
    }
    fn websockets_enabled(
        &self,
    ) -> futures_util::future::BoxFuture<'_, Result<bool, native_contract::ServiceError>> {
        Box::pin(async { Ok(self.collection().await?.responses_websockets_enabled) })
    }
    fn authorize<'a>(
        &'a self,
        bearer: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Caller, native_contract::ServiceError>,
    > {
        Box::pin(async move {
            if self.collection_override.is_none()
                && native_key_matches(internal_api_service_key(), bearer)
            {
                return Ok(native_contract::Caller {
                    id: NATIVE_INTERNAL_CALLER.into(),
                    label: "Internal".into(),
                });
            }
            let collection = self.collection().await?;
            if !collection.enabled {
                return Err(native_error(
                    503,
                    "service_disabled",
                    "API service is disabled",
                ));
            }
            let caller = collection
                .api_keys
                .iter()
                .find(|key| key.enabled && native_key_matches(&key.key, bearer))
                .map(|key| native_contract::Caller {
                    id: key.id.clone(),
                    label: key.label.clone(),
                })
                .or_else(|| {
                    (collection.api_keys.is_empty()
                        && native_key_matches(&collection.api_key, bearer))
                    .then(|| native_contract::Caller {
                        id: NATIVE_PRIMARY_CALLER.into(),
                        label: "Default".into(),
                    })
                });
            let caller = if let Some(caller) = caller {
                caller
            } else if self.shared_loopback_listener {
                antigravity_api_gateway_key(&collection)
                    .await
                    .filter(|key| native_key_matches(&key.key, bearer))
                    .map(|key| native_contract::Caller { id: key.id, label: key.label })
                    .ok_or_else(|| native_error(401, "invalid_api_key", "Invalid API key"))?
            } else {
                return Err(native_error(401, "invalid_api_key", "Invalid API key"));
            };
            if !is_antigravity_api_key_id(&caller.id) {
                restore_key_budget(self, &caller).await?;
            }
            let collection = self.collection_for_caller(&caller).await?;
            native_caller_key(&collection, &caller)?;
            Ok(caller)
        })
    }

    fn authorize_management<'a>(&'a self, bearer: &'a str) -> futures_util::future::BoxFuture<'a, Result<native_contract::Caller, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection().await?;
            let key = collection.api_keys.iter().find(|key| {
                !is_antigravity_api_key_id(&key.id) && native_key_matches(&key.key, bearer)
            }).ok_or_else(|| native_error(401, "invalid_api_key", "Invalid API key"))?;
            let caller = native_contract::Caller { id: key.id.clone(), label: key.label.clone() };
            restore_key_budget(self, &caller).await?;
            Ok(caller)
        })
    }

    fn caller_permit<'a>(&'a self, caller: &'a native_contract::Caller) -> futures_util::future::BoxFuture<'a, Result<Option<Arc<dyn Send + Sync>>, native_contract::ServiceError>> {
        Box::pin(async move {
            usage_log_admission()?;
            let collection = self.collection_for_caller(caller).await?;
            let key = native_caller_key(&collection, caller)?;
            let key_permit=key.map(acquire_key_concurrency).transpose()?;
            Ok(Some(usage_caller_permit(key_permit)?))
        })
    }

    fn route_failed<'a>(
        &'a self,
        account_id: &'a str,
        status: u16,
        retry_after: Option<Duration>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Ok(mut cooldowns) = self.cooldowns.lock() {
                if self.cooling_disabled.load(Ordering::Acquire) {
                    return;
                }
                native_upsert_cooldown(
                    &mut cooldowns,
                    account_id,
                    "",
                    status,
                    retry_after,
                    true,
                    Instant::now(),
                );
            }
        })
    }

    fn route_failed_for_model<'a>(
        &'a self,
        account_id: &'a str,
        model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        credential_scope: bool,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Ok(mut states) = self.cooldowns.lock() {
                if self.cooling_disabled.load(Ordering::Acquire) {
                    return;
                }
                native_upsert_cooldown(
                    &mut states,
                    account_id,
                    model,
                    status,
                    retry_after,
                    credential_scope,
                    Instant::now(),
                );
            }
        })
    }

    fn route_quota_exhausted<'a>(
        &'a self, route: &'a native_contract::Route, _status: u16, retry_after: Option<Duration>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if self.selected_route_current(route).await {
                if let Ok(mut states) = self.cooldowns.lock() {
                    let now = Instant::now();
                    if route.chatgpt {
                        let key = native_oauth_quota_key(&route.account_id, &route.model);
                        native_mark_quota_exhausted_at_key(&mut states, key, retry_after, now);
                    } else {
                        native_mark_quota_exhausted(&mut states, &route.account_id, retry_after, now);
                    }
                }
            }
        })
    }

    fn route_transient_rate_limited<'a>(
        &'a self, route: &'a native_contract::Route, model: &'a str, retry_after: Option<Duration>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if !self.selected_route_current(route).await || self.cooling_disabled.load(Ordering::Acquire) { return; }
            if let Ok(mut states) = self.cooldowns.lock() {
                native_upsert_transient_rate_limit(&mut states, &route.account_id, model, retry_after, Instant::now());
            }
        })
    }

    fn route_failed_attempt<'a>(
        &'a self,
        route: &'a native_contract::Route,
        model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        credential_scope: bool,
        message: Option<&'a str>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if route.official_registration_id.is_some()
                && !route
                    .account_id
                    .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
            {
                native_observe_official_failure(route, model, status, message, retry_after).await;
                return;
            }
            if self.selected_route_current(route).await {
                self.route_failed_with_context(
                    &route.account_id,
                    model,
                    status,
                    retry_after,
                    credential_scope,
                    message,
                )
                .await;
            }
        })
    }

    fn route_failed_with_context<'a>(
        &'a self,
        account_id: &'a str,
        model: &'a str,
        status: u16,
        retry_after: Option<Duration>,
        credential_scope: bool,
        message: Option<&'a str>,
    ) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if message.is_some_and(native_api::diagnostics::is_cloudflare_challenge) {
                if let Ok(mut states) = self.cooldowns.lock() {
                    if self.cooling_disabled.load(Ordering::Acquire) {
                        return;
                    }
                    native_upsert_challenge_cooldown(
                        &mut states,
                        account_id,
                        model,
                        Instant::now(),
                    );
                }
            } else {
                self.route_failed_for_model(
                    account_id,
                    model,
                    status,
                    retry_after,
                    credential_scope,
                )
                .await;
            }
        })
    }

    fn responses_websocket_passthrough<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        route: &'a native_contract::Route,
    ) -> futures_util::future::BoxFuture<'a, Result<bool, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection().await?;
            let key = native_caller_key(&collection, caller)?;
            if route.wire_api != native_contract::WireApi::Responses
                || key.is_some_and(|key| {
                    key.provider_gateway.is_some() || key.model_routing.is_some()
                })
            {
                return Ok(false);
            }
            let account = self.load_route_account(route).await?.ok_or_else(|| {
                native_error(
                    404,
                    "account_not_found",
                    "Selected account no longer exists",
                )
            })?;
            Ok(!native_is_chatgpt_plan_account(&account)
                && (!account.is_api_key_auth() || account.api_supports_websockets))
        })
    }

    fn retry_cooldown_wait<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
        max_wait: Duration,
    ) -> futures_util::future::BoxFuture<'a, Result<Option<Duration>, native_contract::ServiceError>>
    {
        Box::pin(native_retry_cooldown_wait(self, caller, request, max_wait))
    }

    fn scope_compaction_model<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        requested: &'a str,
        target: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<String, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection_for_caller(caller).await?;
            let key = native_caller_key(&collection, caller)?;
            // A summary must not make an invalid original request valid. The
            // normal route selection checks the target and its mapped upstream.
            native_model_for_key(&collection, key, requested)?;
            let prefix = key.and_then(|key| key.model_prefix.as_deref())
                .map(|prefix| prefix.trim_end_matches('/'))
                .filter(|prefix| !prefix.is_empty());
            Ok(match prefix {
                Some(prefix) => format!("{prefix}/{target}"),
                None => target.to_owned(),
            })
        })
    }

    fn execution_policy(
        &self,
    ) -> futures_util::future::BoxFuture<
        '_,
        Result<native_contract::ExecutionPolicy, native_contract::ServiceError>,
    > {
        Box::pin(async {
            let collection = self.collection().await?;
            let limits = &collection.timeouts;
            let open_timeout = Duration::from_millis(
                limits.sidecar_stream_open_timeout_ms.max(1000),
            );
            Ok(native_contract::ExecutionPolicy {
                compaction_model: collection.compaction_model.clone(),
                // Rebuilding is native protocol behavior, not a persisted user setting.
                account_switch_rebuild: true,
                chat_skip_old_reasoning: collection.chat_skip_old_reasoning,
                open_timeout,
                idle_timeout: Duration::from_millis(
                    limits.sidecar_stream_idle_timeout_ms.max(1000),
                ),
                // Go ordinary requests have no total deadline, including active streams.
                total_timeout: Duration::ZERO,
                network_recovery_timeout: Duration::from_secs(120).max(open_timeout),
                network_recovery_max_failures: 12,
                image_open_timeout: Duration::from_millis(
                    limits.sidecar_image_stream_open_timeout_ms.max(1000),
                ),
                image_idle_timeout: Duration::from_millis(
                    limits.sidecar_image_stream_idle_timeout_ms.max(1000),
                ),
                stream_open_max_attempts: limits.sidecar_stream_open_max_attempts.clamp(1, 3),
                credential_retries: collection.max_retry_credentials,
                retry_max_delay: Duration::from_millis(collection.max_retry_interval_ms),
                continuous_overload_retry: false,
                send_retries: limits.upstream_send_retry_attempts,
                send_retry_max_delay: Duration::from_millis(
                    limits.upstream_send_retry_max_delay_ms,
                ),
                retry_base_delay: Duration::from_millis(limits.upstream_send_retry_base_delay_ms),
                status_retries: limits.single_account_status_retry_attempts,
                status_retry_base_delay: Duration::from_millis(
                    limits.single_account_status_retry_base_delay_ms,
                ),
                status_retry_max_delay: Duration::from_millis(
                    limits.single_account_status_retry_max_delay_ms,
                ),
                bootstrap_retries: limits.sidecar_streaming_bootstrap_retries,
                keepalive: Duration::from_secs(limits.sidecar_stream_keepalive_seconds.into()),
                immediate_sse: collection.immediate_sse_response,
                websocket_connect_budget: Duration::from_millis(limits.websocket_connect_budget_ms.max(1000)),
                websocket_connect_timeout: Duration::from_millis(
                    limits.websocket_connect_timeout_ms.max(1000),
                ),
                websocket_initial_timeout: Duration::from_millis(
                    limits.websocket_initial_message_timeout_ms.max(1000),
                ),
                websocket_fragment_timeout: Duration::from_millis(
                    limits.websocket_fragment_timeout_ms,
                ),
                websocket_idle_timeout: Duration::from_millis(
                    limits.websocket_idle_timeout_ms.max(1000),
                ),
                websocket_heartbeat: Duration::from_millis(limits.websocket_heartbeat_interval_ms),
            })
        })
    }

    fn route_audio_candidate<'a>(
        &'a self, caller: &'a native_contract::Caller, request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<(native_contract::Route, Option<native_contract::RouteCommit<'a>>), native_contract::ServiceError>> {
        Box::pin(async move {
            let (route, commit) = native_select_candidate(self, caller, request, false).await?;
            Ok((route, Some(commit)))
        })
    }

    fn note_astra_audio_rejection(&self, caller: &native_contract::Caller, route: &native_contract::Route) {
        if let Ok(mut hints) = self.audio_hints.lock() {
            hints.note(&caller.id, &route.account_id, Instant::now());
        }
    }

    fn capability_fallback_decision<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        route: &'a native_contract::Route,
        request: &'a native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::CapabilityFallbackDecision, native_contract::ServiceError>,
    > {
        Box::pin(native_capability_fallback_decision(
            self, caller, route, request,
        ))
    }

    fn route_for_rebuild<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<native_contract::Route, native_contract::ServiceError>> {
        Box::pin(native_select_route_with_owner_wait(self, caller, request, true))
    }

    fn workbuddy_delegate_route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        public_model: &'a str,
        member: Option<&'a str>,
        member_required: bool,
        effort: Option<&'a str>,
        excluded_members: &'a [String],
    ) -> futures_util::future::BoxFuture<'a, Result<Option<native_contract::WorkbuddyDelegateSelection>, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection_for_caller(caller).await?;
            let key = native_caller_key(&collection, caller)?;
            if let Some(key) = key {
                if let Some(config) = &key.workbuddy_delegate {
                    if excluded_members.contains(&config.provider_account_id) {
                        return Ok(None);
                    }
                    let mut selection = native_workbuddy_delegate_selection(&collection, key, config, public_model, effort).await?;
                    selection.image_generation = self.profile_dir.is_some() && !collection.image_generation_account_ids.is_empty()
                        && collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Enabled;
                    return Ok(Some(selection));
                }
            }
            let antigravity_only = key.is_some_and(|key| is_antigravity_api_key_id(&key.id));
            if antigravity_only {
                native_model_for_key(&collection, key, public_model)?;
            }
            let mut selected = native_acp_pool_selection(self, caller, &collection, key, public_model, member, member_required, effort, excluded_members).await.transpose()?;
            if antigravity_only && selected.is_none() {
                return Err(native_error(403, "model_not_allowed", "No eligible Antigravity route"));
            }
            if let Some(route) = &mut selected {
                if antigravity_only && route.antigravity_source.is_none() {
                    return Err(native_error(403, "model_not_allowed", "No eligible Antigravity route"));
                }
                route.image_generation = !antigravity_only && !collection.image_generation_account_ids.is_empty()
                    && collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Enabled;
            }
            Ok(selected)
        })
    }

    fn route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(native_select_route(self, caller, request))
    }

    fn refresh_route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        previous: &'a native_contract::Route,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(native_refresh_route(self, caller, previous, request))
    }

    fn validate_websocket_control<'a>(
        &'a self, caller: &'a native_contract::Caller, route: &'a native_contract::Route,
        request: &'a native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<(), native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection().await?;
            let key = native_caller_key(&collection, caller)?;
            let public_model = native_model_for_key(&collection, key, &request.model)?;
            let plan = native_model_route_plan(&collection, key, &public_model)?;
            let mut account = self.load_route_account(route).await?.ok_or_else(|| native_error(404, "account_not_found", "Selected account no longer exists"))?;
            if codex_account::is_grok_upstream_provider(&account) {
                account = native_grok::current_account(account).await?;
            }
            if !native_model_visible(&collection, key, &plan, &account)
                || native_wire_api(&account)? != route.wire_api
                || (account.is_api_key_auth() && !codex_account::is_grok_upstream_provider(&account)
                    && account.api_base_url.as_deref().filter(|url| !url.trim().is_empty()).unwrap_or("https://api.openai.com/v1").trim_end_matches('/') != route.base_url.trim_end_matches('/'))
                || native_plan_account_model(&plan, &account).as_deref() != Some(&route.model)
                || native_account_owner(&account, &route.base_url) != route.owner_id
                || !self.selected_route_current(route).await
                || !self.websockets_enabled().await? {
                return Err(native_error(403, "websocket_control_denied", "The active account or model is no longer authorized for this WebSocket"));
            }
            Ok(())
        })
    }

    fn models<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection_for_caller(caller).await?;
            let key = native_caller_key(&collection, caller)?;
            if let Some((key, config)) = key.and_then(|key| key.workbuddy_delegate.as_ref().map(|config| (key, config))) {
                if key.acp_desktop_catalog.is_some() {
                    acp_windows::warm().await;
                    let models = acp_desktop_visible_models(&collection, key, config)?;
                    return Ok(acp_desktop_api_catalog(config, &models));
                }
                workbuddy_delegate_validate_key_scope(&collection, key, config, &config.public_model)?;
                return Ok(workbuddy_delegate_catalog(config));
            }
            if key.is_some_and(|key| is_antigravity_api_key_id(&key.id)) {
                acp_windows::warm().await;
                let mut catalog = json!({ "object": "list", "data": [], "models": [] });
                append_acp_pool_catalog(&mut catalog, &collection, key);
                return Ok(catalog);
            }
            native_model_catalog_snapshot(self, caller, &collection, key)
                .await
                .map(|(catalog, _)| catalog)
        })
    }

    fn token_count_model<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        model: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<String, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection_for_caller(caller).await?;
            let key = native_caller_key(&collection, caller)?;
            native_token_count_model(&collection, key, self.profile_dir.is_some(), model)
        })
    }

    fn payload_logging_enabled(&self) -> futures_util::future::BoxFuture<'_, bool> {
        Box::pin(async { native_request_payload_logging_enabled() })
    }
    fn overload_attempt(&self, request_id: &str, attempt: &native_api::diagnostics::DiagnosticAttempt) {
        if self.collection_override.is_none() { queue_overload_attempt(request_id, attempt); }
    }

    fn overload_outcome(&self, request_id: &str, outcome: &str, account_id: Option<&str>) {
        if self.collection_override.is_none() { queue_overload_outcome(request_id, outcome, account_id); }
    }

    fn diagnostic(
        &self,
        context: NativeDiagnosticContext,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async move {
            if let Some(prepare_ms) = context.initial_local_prepare_ms {
                let debug_logs = self.collection_override.as_ref().map_or_else(
                    || NATIVE_RESPONSE_TIMINGS_ENABLED.load(Ordering::Relaxed),
                    |collection| collection.debug_logs,
                );
                if debug_logs {
                    let upstream_ms = context.first_upstream_response_ms
                        .map_or_else(|| "-".to_owned(), |elapsed| elapsed.to_string());
                    logger::log_codex_api_info(&format!(
                        "[NativeAPI] response timing request_id={} initial_local_prepare_ms={prepare_ms} dispatch_to_first_upstream_response_ms={upstream_ms}",
                        context.request_id,
                    ));
                }
            }
            native_record_diagnostic(context);
        })
    }
    fn management<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: NativeManagementRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, native_contract::ServiceError>> {
        Box::pin(native_management(self, caller, request))
    }

    fn image_route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::ImageRouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::ImageRoute, native_contract::ServiceError>,
    > {
        Box::pin(native_image_route(self, caller, request))
    }

    fn prepare_body<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        route: &'a native_contract::Route,
        headers: &'a axum::http::HeaderMap,
        body: Value,
        dedicated_image: bool,
        compact: bool,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, native_contract::ServiceError>> {
        Box::pin(async move {
            let collection = self.collection().await?;
            let key = native_caller_key(&collection, caller)?;
            // WorkBuddy stores its tenant scope on the same route field but
            // validates it independently in the ACP adapter before sending.
            if (route.chatgpt_plan || route.official_fallback_registration_id.is_some())
                && route
                    .authorization_scope_fingerprint
                    .as_deref()
                    .is_some_and(|scope| {
                        native_official_scope_fingerprint(&collection, caller) != scope
                    })
            {
                // Nothing reached upstream and the rejected route names its
                // account: carry that identity for attribution and for the
                // re-route helpers instead of a bare opaque 409.
                return Err(native_error(
                    409,
                    "official_fallback_authorization_changed",
                    "API key or model authorization changed before sending",
                )
                .with_local_rejected_account(route.account_id.clone()));
            }
            let account = self.load_route_account(route).await?.ok_or_else(|| {
                native_error(
                    404,
                    "account_not_found",
                    "Selected account no longer exists",
                )
            })?;
            let body = native_prepare_provider_vision_body(&collection, key, &account, body);
            Ok(native_prepare_image_body(
                &collection,
                &account,
                headers,
                body,
                dedicated_image,
                compact,
            ))
        })
    }

    fn reasoning_ceiling<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
    ) -> futures_util::future::BoxFuture<'a, Result<Option<crate::models::codex_local_access::CodexReasoningLevel>, native_contract::ServiceError>> {
        Box::pin(async move {
            let lookup = |collection: &CodexLocalAccessCollection| {
                collection.api_keys.iter().find(|key| key.id == caller.id)
                    .and_then(|key| key.max_reasoning_effort)
            };
            if let Some(collection) = &self.collection_override {
                return Ok(lookup(collection));
            }
            let runtime = gateway_runtime().lock().await;
            Ok(runtime.collection.as_ref().and_then(lookup))
        })
    }

    fn record_rejection(
        &self,
        report: native_contract::RequestReport,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async move {
            let (Some(peer), Some(context)) = (report.peer_ip, report.diagnostics) else {
                return;
            };
            let request_kind = match report.operation {
                "image_generation" => CodexLocalAccessRequestKind::ImageGeneration,
                "image_edit" => CodexLocalAccessRequestKind::ImageEdit,
                "other" => CodexLocalAccessRequestKind::Other,
                _ => CodexLocalAccessRequestKind::Text,
            };
            let timestamp = context.started_at_ms;
            let request_id = context.request_id.clone();
            let client_instance_id = context.client_instance_id.clone().unwrap_or_default();
            let rejection_diagnostics = Some(Box::new(native_rejection_diagnostic(context)));
            let event = CodexLocalAccessUsageEvent {
                local_rejection: true,
                rejection_diagnostics,
                connection_source: Some(classify_native_request_peer(peer).await),
                timestamp,
                request_id,
                api_key_id: report.caller.id,
                api_key_label: report.caller.label,
                client_instance_id,
                requested_model: report.requested_model,
                request_kind,
                http_status: Some(report.status),
                error_category: report.error.unwrap_or_default(),
                error_message: report.error_message.unwrap_or_default(),
                latency_ms: report.elapsed.as_millis().min(u64::MAX as u128) as u64,
                ..Default::default()
            };
            let _ = queue_local_access_usage_event(event).await;
        })
    }

    fn record(
        &self,
        report: native_contract::RequestReport,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async move {
            let official_attempt = native_official_report_attempt(&report);
            let official_feedback = (report.official_registration_id.is_none()
                && !report.account_id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX))
                || official_attempt.is_some();
            if let (Some(id), Some(revision), Some(fingerprint), Some(attempt)) = (
                report.official_registration_id.as_deref().or_else(|| {
                    report
                        .account_id
                        .strip_prefix(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                }),
                report.official_authorization_revision.as_deref(),
                report.official_access_fingerprint.as_deref(),
                official_attempt,
            ) {
                crate::modules::chatgpt_plan::observe_inference_result(
                    id,
                    revision,
                    fingerprint,
                    attempt.status.expect("upstream status checked"),
                    report
                        .official_authorization_error
                        .as_deref()
                        .or(attempt.error_category.as_deref()),
                )
                .await;
                if report.success
                    && !report
                        .account_id
                        .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                {
                    native_note_official_health(
                        crate::modules::chatgpt_plan::record_official_route_success(
                            id,
                            &report.account_id,
                            revision,
                            &report.upstream_model,
                            attempt.started_at_ms,
                            fingerprint,
                        )
                        .await,
                    );
                } else if !report.success
                    && !report
                        .account_id
                        .starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                    && (!report
                        .diagnostics
                        .as_ref()
                        .is_some_and(|context| context.upstream_request_scoped)
                        || attempt
                            .error_category
                            .as_deref()
                            .is_some_and(|code| code.contains("not_eligible")))
                {
                    if let Ok(snapshot) = crate::modules::chatgpt_plan::official_route_snapshot(
                        id,
                        &report.account_id,
                        &report.upstream_model,
                    )
                    .await
                    {
                        if snapshot.authorization_revision == revision {
                            native_note_official_health(
                                crate::modules::chatgpt_plan::record_official_route_failure(
                                    &snapshot,
                                    &report.upstream_model,
                                    attempt.status.expect("upstream status checked"),
                                    report
                                        .official_authorization_error
                                        .as_deref()
                                        .or(attempt.error_category.as_deref())
                                        .unwrap_or("official_unavailable"),
                                    attempt.error_message.as_deref(),
                                    report.retry_after,
                                    Some(fingerprint),
                                )
                                .await,
                            );
                        }
                    }
                }
            }
            let current = if let (Some(id), Some(revision)) = (
                &report.official_fallback_registration_id,
                &report.official_fallback_authorization_revision,
            ) {
                self.selected_fallback_current(&report.account_id, id, revision)
                    .await
            } else {
                self.selected_authorization_current(
                    &report.account_id,
                    report.official_registration_id.as_deref(),
                    report.official_authorization_revision.as_deref(),
                )
                .await
            };
            if current && official_feedback && report.official_registration_id.is_none() && self.account_overrides.is_empty() {
                let restricted = !report.success && report.error_message.as_deref()
                    .is_some_and(crate::modules::codex_device_restrictions::explicit_message);
                if report.success || restricted {
                    if let Ok(accounts) = self.load_accounts(vec![report.account_id.clone()]).await {
                        if let Some(account) = accounts.first().filter(|a| native_device_restriction_applies(a)) {
                            let started = crate::modules::codex_device_restrictions::now()
                                .saturating_sub(report.elapsed.as_millis().min(i64::MAX as u128) as i64);
                            crate::modules::codex_device_restrictions::observe_account(account,
                                crate::modules::codex_device_restrictions::API, "api_response", started, restricted).await;
                        }
                    }
                }
            }
            if current && official_feedback {
                self.record_failure_cooldown(&report);
                self.record_soft_binding_result(&report).await;
            }
            // Issue #4172: passive observation only — never cools, pauses, or disables the account.
            if !report.client_sent_top_p && !report.account_id.is_empty() {
                if let Some(observed_top_p) = report.observed_top_p.filter(|value| value.is_finite()) {
                    record_account_observed_top_p(
                        &report.account_id,
                        observed_top_p,
                        report.top_p_drift_warning,
                    )
                    .await;
                }
            }
            let diagnostics = report.diagnostics.as_ref();
            let proxy_route = diagnostics
                .and_then(|d| d.proxy_route.clone())
                .and_then(|value| serde_json::from_value::<CodexLocalAccessProxyRoute>(value).ok());
            let request_kind = match report.operation {
                "image_generation" => CodexLocalAccessRequestKind::ImageGeneration,
                "image_edit" => CodexLocalAccessRequestKind::ImageEdit,
                "other" => CodexLocalAccessRequestKind::Other,
                _ => diagnostics
                    .map(|d| d.endpoint.as_str())
                    .map(|path| {
                        if path.ends_with("images/generations") {
                            CodexLocalAccessRequestKind::ImageGeneration
                        } else if path.ends_with("images/edits") {
                            CodexLocalAccessRequestKind::ImageEdit
                        } else if path.contains("audio")
                            || path.contains("realtime")
                            || path.contains("transcribe")
                            || path.contains("/live")
                        {
                            CodexLocalAccessRequestKind::Other
                        } else {
                            CodexLocalAccessRequestKind::Text
                        }
                    })
                    .unwrap_or(CodexLocalAccessRequestKind::Text),
            };
            if let Some(measured) = report.usage.as_ref().filter(|_| report.success) {
                acp_windows::observe(&report.account_id, &report.upstream_model, measured);
            }
            let usage = report.usage.as_ref().filter(|usage| {
                usage["acp"].is_object() || ["input_tokens", "output_tokens", "prompt_tokens", "completion_tokens", "total_tokens"].iter()
                    .any(|field| usage.get(*field).is_some_and(|value| !value.is_null()))
            }).map(native_usage_capture);
            // A delegated prompt may span several HTTP/WS requests. The last
            // request's diagnostics measure only the final handoff.
            let output_generation_ms = crate::modules::codex_request_summary::paired_generation_ms(
                Some(&report.account_id), diagnostics.and_then(|d| d.output_generation_ms),
                usage.as_ref().and_then(|u| u.token_breakdown.as_ref()?.acp.as_ref()?.generation_ms),
            );
            let connection_source = match report.peer_ip {
                Some(peer) => Some(classify_native_request_peer(peer).await),
                None => None,
            };
            if let Err(error) = record_request_stats_with_meta(
                (!report.account_id.is_empty()).then_some(report.account_id.as_str()),
                None,
                Some(&report.caller.id),
                Some(&report.caller.label),
                Some(&report.upstream_model),
                request_kind,
                report.success,
                (!report.success)
                    .then_some(report.error.as_deref().unwrap_or("native_request_failed")),
                report.elapsed.as_millis() as u64,
                usage,
                RequestStatsMeta {
                    connection_source,
                    authorization_route: Some(if report.official_registration_id.is_some() {
                        "official"
                    } else {
                        "local_gateway"
                    }),
                    gateway_mode: Some(CodexLocalAccessGatewayMode::Native),
                    proxy_route: proxy_route.as_ref(),
                    request_id: diagnostics.map(|d| d.request_id.as_str()),
                    client_instance_id: diagnostics.and_then(|d| d.client_instance_id.as_deref()),
                    first_response_ms: diagnostics.and_then(|d| d.first_response_ms),
                    output_generation_ms,
                    input_text_characters: report.input_text_characters,
                    service_tier: effective_billing_service_tier(
                        report.requested_service_tier.as_deref(),
                        report.response_service_tier.as_deref(),
                    ),
                    requested_service_tier: report.requested_service_tier.as_deref(),
                    response_service_tier: report.response_service_tier.as_deref(),
                    reasoning_effort: report.reasoning_effort.as_deref(),
                    http_status: Some(report.status),
                    error_message: report.error_message.as_deref().or(report.error.as_deref()),
                    requested_model: Some(&report.requested_model),
                    upstream_model: Some(&report.upstream_model),
                },
            )
            .await
            {
                logger::log_codex_api_warn(&format!(
                    "[NativeAPI] Failed to persist usage: {error}"
                ));
            }
        })
    }
}

fn native_oauth_refresh_error(reason: &str) -> native_contract::ServiceError {
    if codex_account::api_refresh_requires_reauth(reason) {
        native_error(
            401,
            "reauthorization_required",
            "Unable to refresh account credentials; check account authorization",
        )
    } else {
        native_error(
            503,
            "credential_refresh_failed",
            "Unable to refresh account credentials",
        )
    }
}

// Network renewals must not consume the workers that read other accounts.
// An observed generation and a forced 401 refresh have different semantics.
static NATIVE_RENEWAL_IO: std::sync::LazyLock<Semaphore> =
    std::sync::LazyLock::new(|| Semaphore::new(4));

type NativeRenewalResult = Result<CodexAccount, native_contract::ServiceError>;

fn native_join_renewal(
    key: (String, u64, bool),
    refresh: impl FnOnce() -> Result<CodexAccount, String> + Send + 'static,
) -> watch::Receiver<Option<NativeRenewalResult>> {
    type Pending = std::sync::Weak<watch::Sender<Option<NativeRenewalResult>>>;
    static ACTIVE: OnceLock<Mutex<HashMap<(String, u64, bool), Pending>>> = OnceLock::new();
    let mut active = ACTIVE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sender) = active.get(&key).and_then(Pending::upgrade) {
        return sender.subscribe();
    }
    active.retain(|_, sender| sender.strong_count() > 0);
    let (sender, receiver) = watch::channel(None);
    let sender = Arc::new(sender);
    active.insert(key, Arc::downgrade(&sender));
    tokio::spawn(async move {
        // Cancel unstarted work when the last caller leaves. Once a refresh has
        // started it owns the slot through the final credential write, even if
        // its caller timed out. New waiters can still join the same operation.
        let permit = tokio::select! {
            _ = sender.closed() => return,
            permit = NATIVE_RENEWAL_IO.acquire() => match permit {
                Ok(permit) => permit,
                Err(_) => return,
            },
        };
        let result = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            refresh()
        }).await;
        let result = match result {
            Ok(result) => result.map_err(|reason| native_oauth_refresh_error(&reason)),
            Err(_) => Err(native_error(500, "credential_refresh_failed", "Credential worker failed")),
        };
        let _ = sender.send(Some(result));
    });
    receiver
}

async fn native_prepare_account(
    account: CodexAccount,
    force: bool,
) -> Result<CodexAccount, native_contract::ServiceError> {
    if native_is_chatgpt_plan_account(&account)
        || account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || (!force && !codex_oauth::is_token_expired(&account.tokens.access_token))
    {
        return Ok(account);
    }
    let runtime = tokio::runtime::Handle::current();
    let key = (account.id.clone(), account.token_generation, force);
    let mut result = native_join_renewal(key, move || {
        runtime.block_on(async move {
            if force {
                codex_account::force_refresh_managed_account_after_observed(
                    &account.id, account.token_generation, "native-api",
                ).await
            } else {
                codex_account::prepare_account_for_quota_query(&account.id).await
            }
        })
    });
    let value = timeout(Duration::from_secs(60), result.wait_for(Option::is_some))
        .await
        .map_err(|_| native_error(504, "credential_refresh_timeout", "Credential refresh timed out"))?
        .map_err(|_| native_error(500, "credential_refresh_failed", "Credential worker failed"))?;
    value.as_ref().expect("renewal result is present").clone()
}

include!("codex_local_access_native_parity.rs");

fn native_bound_quota_reserve_allows(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> bool {
    quota_reserve_policy(collection, &account.id)
        .is_none_or(|reserve| quota_reserve_allows(&reserve, account))
}
