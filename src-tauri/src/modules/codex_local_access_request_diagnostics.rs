// Request diagnostics use an independent, bounded row and an on-demand reader.
// Neither body persistence nor SQLite lock waits run on the gateway request task.
use crate::models::codex_local_access::{
    CodexLocalAccessRequestAttempt, CodexLocalAccessRequestDetail, CodexLocalAccessRequestPayload,
};

const REQUEST_DIAGNOSTICS_QUEUE_CAPACITY: usize = 64;
const REQUEST_DIAGNOSTICS_MAX_ATTEMPTS: usize = 32;
const REQUEST_DIAGNOSTICS_MAX_PAYLOADS: usize = 8;
const REQUEST_DIAGNOSTICS_PAYLOAD_BYTES: usize = 16 * 1024;
const REQUEST_DIAGNOSTICS_REQUEST_BYTES: usize = 64 * 1024;
const REQUEST_DIAGNOSTICS_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const REQUEST_DIAGNOSTICS_MAX_ROWS: i64 = 2000;
const REQUEST_DIAGNOSTICS_TOTAL_PAYLOAD_BYTES: i64 = 32 * 1024 * 1024;
const REQUEST_DIAGNOSTICS_PRUNE_BATCH: i64 = 256;

static REQUEST_DIAGNOSTICS_DROPPED: AtomicU64 = AtomicU64::new(0);
static REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH: AtomicU64 = AtomicU64::new(0);
static REQUEST_DIAGNOSTICS_PAYLOAD_CLEARED_BEFORE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static REQUEST_LOG_WRITE_EPOCH: AtomicU64 = AtomicU64::new(0);
static REQUEST_LOG_RECORDS_CLEARED_BEFORE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static REQUEST_PAYLOAD_LOGGING_ENABLED: AtomicBool = AtomicBool::new(false);
include!("codex_local_access_request_identity.rs");
include!("codex_local_access_session_index.rs");
static REQUEST_FIRST_RESPONSE_CACHE: std::sync::LazyLock<Mutex<HashMap<String, (u64, i64)>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static REQUEST_PAYLOAD_SETTING_WRITE_LOCK: std::sync::LazyLock<TokioMutex<()>> =
    std::sync::LazyLock::new(|| TokioMutex::new(()));
static REQUEST_PAYLOAD_SETTINGS_REVISION: AtomicU64 = AtomicU64::new(0);
static REQUEST_PAYLOAD_SETTINGS_SYNC_RUNNING: AtomicBool = AtomicBool::new(false);
static REQUEST_PAYLOAD_SETTINGS_ERROR: std::sync::LazyLock<Mutex<Option<(u64, String)>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestPayloadLoggingStatus {
    pending: bool,
    error: Option<String>,
}

fn request_payload_logging_status_for(
    revision: u64,
    pending: bool,
    failure: Option<&(u64, String)>,
) -> RequestPayloadLoggingStatus {
    RequestPayloadLoggingStatus {
        pending,
        error: failure
            .filter(|(failed_revision, _)| *failed_revision == revision)
            .map(|(_, error)| error.clone()),
    }
}

pub fn get_local_access_request_payload_logging_status() -> RequestPayloadLoggingStatus {
    let failure = REQUEST_PAYLOAD_SETTINGS_ERROR.lock().ok();
    request_payload_logging_status_for(
        REQUEST_PAYLOAD_SETTINGS_REVISION.load(Ordering::SeqCst),
        REQUEST_PAYLOAD_SETTINGS_SYNC_RUNNING.load(Ordering::SeqCst),
        failure.as_deref().and_then(Option::as_ref),
    )
}

enum RequestDiagnosticWrite {
    Usage(Box<CodexLocalAccessUsageEvent>, u64),
    OverloadAttempt(Box<LocalAccessOverloadAttempt>, u64),
    OverloadOutcome(String, String, Option<String>, u64),
    Detail(Box<CodexLocalAccessRequestDetail>, u64, u64),
}

fn request_diagnostics_writer(
) -> Option<&'static std::sync::mpsc::SyncSender<RequestDiagnosticWrite>> {
    static WRITER: OnceLock<Option<std::sync::mpsc::SyncSender<RequestDiagnosticWrite>>> =
        OnceLock::new();
    WRITER
        .get_or_init(|| {
            let (sender, receiver) =
                std::sync::mpsc::sync_channel(REQUEST_DIAGNOSTICS_QUEUE_CAPACITY);
            match std::thread::Builder::new()
                .name("codex-request-diagnostics".into())
                .spawn(move || run_request_diagnostics_writer(receiver))
            {
                Ok(_) => Some(sender),
                Err(error) => {
                    logger::log_codex_api_warn(&format!("启动 API 服务诊断写入线程失败: {error}"));
                    None
                }
            }
        })
        .as_ref()
}

fn try_queue_request_diagnostic_to(
    sender: &std::sync::mpsc::SyncSender<RequestDiagnosticWrite>,
    write: RequestDiagnosticWrite,
) -> bool {
    // Full queues lose diagnostics only: request execution and memory statistics continue.
    sender.try_send(write).is_ok()
}

fn queue_request_diagnostic(write: RequestDiagnosticWrite) {
    if !request_diagnostics_writer()
        .is_some_and(|sender| try_queue_request_diagnostic_to(sender, write))
    {
        REQUEST_DIAGNOSTICS_DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

include!("codex_local_access_usage_writer.rs");

fn cached_request_first_response(request_id: Option<&str>) -> Option<u64> {
    let request_id = request_id.filter(|id| !id.is_empty())?;
    REQUEST_FIRST_RESPONSE_CACHE
        .try_lock()
        .ok()?
        .get(request_id)
        .map(|entry| entry.0)
}

fn queue_request_diagnostics(detail: CodexLocalAccessRequestDetail) {
    queue_request_diagnostics_at_epoch(
        detail,
        REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH.load(Ordering::SeqCst),
        REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst),
    );
}

fn prepare_request_diagnostic_payloads(
    detail: &mut CodexLocalAccessRequestDetail,
    logging_enabled: bool,
    cleared_before: i64,
) {
    if !logging_enabled || detail.captured_at_ms <= cleared_before {
        detail.payloads.clear();
    }
}

fn queue_request_diagnostics_at_epoch(
    mut detail: CodexLocalAccessRequestDetail,
    payload_epoch: u64,
    log_epoch: u64,
) {
    if detail.request_id.trim().is_empty() || detail.request_id.len() > 256 {
        return;
    }
    if log_epoch != REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst)
        || detail.captured_at_ms <= REQUEST_LOG_RECORDS_CLEARED_BEFORE.load(Ordering::SeqCst)
        || now_ms().saturating_sub(detail.captured_at_ms) > REQUEST_DIAGNOSTICS_RETENTION_MS
    {
        return;
    }
    prepare_request_diagnostic_payloads(
        &mut detail,
        REQUEST_PAYLOAD_LOGGING_ENABLED.load(Ordering::SeqCst),
        REQUEST_DIAGNOSTICS_PAYLOAD_CLEARED_BEFORE.load(Ordering::SeqCst),
    );
    if let Some(first_response_ms) = detail.first_response_ms {
        if let Ok(mut cache) = REQUEST_FIRST_RESPONSE_CACHE.try_lock() {
            let now = now_ms();
            cache.retain(|_, entry| now.saturating_sub(entry.1) < 60 * 60 * 1000);
            if cache.len() >= 512 && !cache.contains_key(&detail.request_id) {
                if let Some(oldest) = cache
                    .iter()
                    .min_by_key(|entry| entry.1 .1)
                    .map(|entry| entry.0.clone())
                {
                    cache.remove(&oldest);
                }
            }
            cache.insert(detail.request_id.clone(), (first_response_ms, now));
        }
        if let Ok(mut runtime) = gateway_runtime().try_lock() {
            for event in &mut runtime.stats.events {
                if event.request_id == detail.request_id {
                    event.first_response_ms = Some(first_response_ms);
                }
            }
        }
    }
    queue_request_diagnostic(RequestDiagnosticWrite::Detail(
        Box::new(detail),
        payload_epoch,
        log_epoch,
    ));
}

fn request_logs_first_response_select(conn: &Connection) -> Result<&'static str, String> {
    request_logs_has_column(conn, "first_response_ms")
        .map(|present| {
            if present {
                "first_response_ms"
            } else {
                "NULL AS first_response_ms"
            }
        })
        .map_err(|error| format!("检查请求首响列失败: {error}"))
}

fn create_request_diagnostics_table(conn: &Connection) -> Result<(), SqliteError> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS request_diagnostics (
            request_id TEXT PRIMARY KEY,
            client_identity_captured INTEGER NOT NULL DEFAULT 0,
            client_session_id TEXT,
            client_thread_id TEXT,
            client_identity_metadata_captured INTEGER NOT NULL DEFAULT 0,
            client_installation_id TEXT,
            client_chatgpt_account_id TEXT,
            captured_at_ms INTEGER NOT NULL,
            first_response_ms INTEGER,
            failure_phase TEXT,
            attempts_json TEXT NOT NULL DEFAULT '[]',
            connection_recovery_json TEXT,
            payloads_json TEXT NOT NULL DEFAULT '[]',
            payload_bytes INTEGER NOT NULL DEFAULT 0,
            truncated INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_request_diagnostics_captured_at
            ON request_diagnostics(captured_at_ms);
    "#,
    )?;
    let has_connection_recovery = conn.prepare("PRAGMA table_info(request_diagnostics)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?
        .iter().any(|name| name == "connection_recovery_json");
    if !has_connection_recovery {
        conn.execute("ALTER TABLE request_diagnostics ADD COLUMN connection_recovery_json TEXT", [])?;
    }
    ensure_request_identity_columns(conn)?;
    ensure_session_query_index(conn)
}

fn diagnostics_table_exists(conn: &Connection) -> Result<bool, SqliteError> {
    conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='request_diagnostics')", [], |row| row.get(0))
}

fn diagnostic_truncate(value: &str, limit: usize) -> String {
    let mut end = value.len().min(limit);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

fn diagnostic_optional(value: Option<String>, limit: usize) -> Option<String> {
    value
        .filter(|value| !value.trim().is_empty())
        .map(|value| diagnostic_truncate(&value, limit))
}

fn diagnostic_sensitive_field(key: &str) -> bool {
    let normalized = key.to_ascii_lowercase().replace(['-', '_', ' '], "");
    matches!(
        normalized.as_str(),
        "authorization"
            | "proxyauthorization"
            | "cookie"
            | "setcookie"
            | "apikey"
            | "xapikey"
            | "accesskey"
            | "accesskeyid"
            | "secretaccesskey"
            | "token"
            | "accesstoken"
            | "refreshtoken"
            | "idtoken"
            | "password"
            | "passwd"
            | "clientsecret"
            | "secret"
            | "privatekey"
            | "agentprivatekey"
            | "credential"
            | "credentials"
            | "assertion"
            | "clientassertion"
    )
}

fn redact_diagnostic_json(value: &mut Value) {
    let protected = crate::modules::codex_native_api::ProtectedCalls::for_request(value);
    redact_diagnostic_fields(value, 0, &protected);
}

fn redact_diagnostic_fields(
    value: &mut Value,
    depth: usize,
    protected: &crate::modules::codex_native_api::ProtectedCalls,
) {
    if protected.contains(value) && value.get("arguments").is_some() {
        value["arguments"] = Value::String("[REDACTED]".into());
    }
    if depth >= 48 {
        *value = Value::String("[omitted: nesting limit]".into());
        return;
    }
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                if diagnostic_sensitive_field(key) {
                    *value = Value::String("[REDACTED]".into());
                } else {
                    redact_diagnostic_fields(value, depth + 1, protected);
                }
            }
        }
        Value::Array(array) => {
            for value in array {
                redact_diagnostic_fields(value, depth + 1, protected);
            }
        }
        _ => {}
    }
}

fn normalize_rejection_diagnostics(
    detail: CodexLocalAccessRequestDetail,
) -> CodexLocalAccessRequestDetail {
    // Projection instead of clearing selected fields: future payload/account fields
    // must opt in explicitly before being retained for a request that never sent.
    normalize_request_diagnostics(CodexLocalAccessRequestDetail {
        request_id: detail.request_id,
        client_identity_captured: detail.client_identity_captured,
        client_session_id: detail.client_session_id,
        client_thread_id: detail.client_thread_id,
        captured_at_ms: detail.captured_at_ms,
        failure_phase: detail.failure_phase,
        connection_recovery: detail.connection_recovery,
        truncated: detail.truncated,
        ..Default::default()
    })
}

fn normalize_request_diagnostics(
    mut detail: CodexLocalAccessRequestDetail,
) -> CodexLocalAccessRequestDetail {
    detail.request_id = detail.request_id.trim().to_string();
    detail.captured_at_ms = detail.captured_at_ms.max(0);
    detail.failure_phase = diagnostic_optional(detail.failure_phase, 80);
    if let Some(recovery) = detail.connection_recovery.as_mut() {
        recovery.normalize();
        detail.truncated |= recovery.dropped_attempts > 0;
    }
    detail.truncated |= normalize_diagnostic_identity(
        &mut detail.client_identity_captured,
        &mut detail.client_session_id,
        &mut detail.client_thread_id,
    );
    detail.truncated |= normalize_diagnostic_identity(
        &mut detail.client_identity_metadata_captured,
        &mut detail.client_installation_id,
        &mut detail.client_chatgpt_account_id,
    );
    detail.truncated |= detail.attempts.len() > REQUEST_DIAGNOSTICS_MAX_ATTEMPTS;
    detail.attempts.sort_by_key(|attempt| attempt.sequence);
    detail.attempts.truncate(REQUEST_DIAGNOSTICS_MAX_ATTEMPTS);
    for attempt in &mut detail.attempts {
        detail.truncated |= normalize_diagnostic_identity(
            &mut attempt.upstream_identity_captured,
            &mut attempt.upstream_session_id,
            &mut attempt.upstream_thread_id,
        );
        detail.truncated |= normalize_diagnostic_identity(
            &mut attempt.upstream_identity_metadata_captured,
            &mut attempt.upstream_installation_id,
            &mut attempt.upstream_chatgpt_account_id,
        );
        detail.truncated |= normalize_diagnostic_account_profile(&mut attempt.account_identity);
        attempt.account_id = diagnostic_truncate(&attempt.account_id, 256);
        attempt.account_email = diagnostic_optional(attempt.account_email.take(), 256);
        attempt.model_id = diagnostic_truncate(&attempt.model_id, 256);
        attempt.response_model = diagnostic_optional(attempt.response_model.take(), 256);
        attempt.observed_top_p = attempt.observed_top_p.filter(|value| value.is_finite());
        attempt.top_p_drift_warning =
            crate::modules::codex_native_api::diagnostics::compute_top_p_drift_warning(
                attempt.client_sent_top_p,
                attempt.observed_top_p,
            );
        if let Some(models) = &mut attempt.image_request {
            models.requested_model = diagnostic_optional(models.requested_model.take(), 256);
            models.upstream_model = diagnostic_truncate(&models.upstream_model, 256);
            models.responses_model = diagnostic_optional(models.responses_model.take(), 256);
            models.upstream_status = models.upstream_status.filter(|status| (100..=599).contains(status));
        }
        attempt.transport = diagnostic_truncate(&attempt.transport, 32);
        attempt.error_category = diagnostic_optional(attempt.error_category.take(), 128);
        attempt.error_message = diagnostic_optional(attempt.error_message.take(), 1024);
        attempt.upstream_request_id = attempt.upstream_request_id.take().filter(|value| {
            !value.is_empty() && value.len() <= 256
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        });
        attempt.failure_phase = diagnostic_optional(attempt.failure_phase.take(), 80);
        attempt.transport_error = attempt.transport_error.take()
            .filter(|kind| matches!(kind.as_str(), "tls_decrypt" | "network"));
        if attempt.transport_error.is_none() {
            attempt.transport_pool_retired = None;
        }
        attempt.upstream_http_version = attempt.upstream_http_version.take().filter(|version| {
            matches!(version.as_str(), "HTTP/0.9" | "HTTP/1.0" | "HTTP/1.1" | "HTTP/2.0" | "HTTP/3.0")
        });
        detail.truncated |= normalize_capability_fallback_trace(attempt);
        detail.truncated |= normalize_authorization_fallback_trace(attempt);
        detail.truncated |= normalize_service_tier_adaptation(attempt);
    }
    detail.truncated |= detail.payloads.len() > REQUEST_DIAGNOSTICS_MAX_PAYLOADS;
    detail.payloads.truncate(REQUEST_DIAGNOSTICS_MAX_PAYLOADS);
    let mut remaining = REQUEST_DIAGNOSTICS_REQUEST_BYTES;
    detail
        .payloads
        .retain(|payload| matches!(payload.stage.as_str(), "client" | "upstream"));
    for payload in &mut detail.payloads {
        payload.transport = diagnostic_truncate(&payload.transport, 32);
        payload.content_type = diagnostic_truncate(&payload.content_type, 128);
        payload.headers.retain(|key, _| {
            matches!(
                key.to_ascii_lowercase().as_str(),
                "content-type"
                    | "content-encoding"
                    | "accept"
                    | "user-agent"
                    | "openai-beta"
                    | "x-request-id"
            )
        });
        for value in payload.headers.values_mut() {
            *value = diagnostic_truncate(value, 256);
        }
        // The private sidecar emits already-redacted truncated snapshots. Full JSON is
        // redacted again here; unparseable, untrusted complete bodies are never persisted.
        if let Ok(mut value) = serde_json::from_str::<Value>(&payload.body) {
            redact_diagnostic_json(&mut value);
            payload.body =
                serde_json::to_string(&value).unwrap_or_else(|_| "[omitted: serialization]".into());
        } else if !payload.truncated {
            payload.body = "[omitted: non-JSON request body]".into();
            payload.truncated = true;
        }
        let limit = remaining.min(REQUEST_DIAGNOSTICS_PAYLOAD_BYTES);
        if payload.body.len() > limit {
            payload.body = diagnostic_truncate(&payload.body, limit);
            payload.truncated = true;
        }
        remaining = remaining.saturating_sub(payload.body.len());
        detail.truncated |= payload.truncated;
        payload.sha256 = format!("{:x}", Sha256::digest(payload.body.as_bytes()));
    }
    detail
}

fn normalize_service_tier_adaptation(attempt: &mut CodexLocalAccessRequestAttempt) -> bool {
    let Some(trace) = attempt.service_tier_adaptation.as_ref() else { return false; };
    let valid = trace.is_valid_for_route(attempt.authorization_route.as_deref());
    if !valid { attempt.service_tier_adaptation = None; }
    !valid
}

/// Only a recorded switch within the selected account can label an authorization fallback.
fn normalize_authorization_fallback_trace(attempt: &mut CodexLocalAccessRequestAttempt) -> bool {
    let Some(mut trace) = attempt.authorization_fallback.take() else { return false; };
    let valid_id = |value: &str| !value.trim().is_empty() && value.len() <= 256
        && !value.chars().any(char::is_control) && !value.contains("://");
    if trace.from_route != "official" || trace.to_route != "local_gateway"
        || trace.from_account_id != trace.to_account_id || trace.to_account_id != attempt.account_id
        || attempt.authorization_route.as_deref() != Some("local_gateway")
        || !valid_id(&trace.from_account_id) || trace.reason.is_empty() || trace.reason.len() > 80
        || !trace.reason.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    { return true; }
    if trace.trigger_stage.is_empty() { trace.trigger_stage = "upstream".into(); }
    if !matches!(trace.trigger_stage.as_str(), "upstream" | "preflight" | "health_pause") { return true; }
    trace.error_code = trace.error_code.take().filter(|value| !value.is_empty() && value.len() <= 128
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')));
    trace.error_message = diagnostic_optional(trace.error_message.take(), 1024);
    trace.status = trace.status.filter(|status| (100..=599).contains(status));
    attempt.authorization_fallback = Some(trace);
    false
}

/// Fallback provenance is bounded routing metadata, independent of payload
/// capture. A malformed or unrelated record must never label an ordinary retry.
fn normalize_capability_fallback_trace(attempt: &mut CodexLocalAccessRequestAttempt) -> bool {
    let Some(mut trace) = attempt.capability_fallback.take() else {
        return false;
    };
    let valid_field = |value: &str| {
        !value.trim().is_empty()
            && value.len() <= 256
            && !value.chars().any(char::is_control)
            && !value.contains("://")
    };
    if !matches!(trace.reason.as_str(), "preflight" | "upstream_unsupported")
        || ![
            &trace.from_account_id,
            &trace.from_model,
            &trace.to_account_id,
            &trace.to_model,
        ]
        .into_iter()
        .all(|value| valid_field(value))
        || trace.from_account_id == trace.to_account_id
        || trace.to_account_id != attempt.account_id
        || trace.to_model != attempt.model_id
    {
        return true;
    }
    let old_len = trace.capabilities.len();
    trace.capabilities.retain(|capability| {
        capability == "unknown_tool"
            || crate::models::codex_local_access::CODEX_CAPABILITY_IDS
                .contains(&capability.as_str())
    });
    trace.capabilities.sort();
    trace.capabilities.dedup();
    if trace.capabilities.is_empty() {
        return true;
    }
    let truncated = old_len != trace.capabilities.len();
    attempt.capability_fallback = Some(trace);
    truncated
}

fn request_diagnostic_from_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<CodexLocalAccessRequestDetail> {
    let first_response_ms: Option<i64> = row.get("first_response_ms")?;
    let attempts: String = row.get("attempts_json")?;
    let payloads: String = row.get("payloads_json")?;
    let parse_error = |error| {
        SqliteError::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    };
    // An absent legacy column is different from corrupt/unsupported evidence.
    let connection_recovery_json = match row.get::<_, Option<String>>("connection_recovery_json") {
        Ok(value) => value,
        Err(SqliteError::InvalidColumnName(_)) => None,
        Err(error) => return Err(error),
    };
    let connection_recovery = connection_recovery_json.map(|raw| {
        if raw.len() > 32 * 1024 {
            return Err(SqliteError::FromSqlConversionFailure(0, rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData,
                    "connection recovery diagnostic exceeds bounded size"))));
        }
        serde_json::from_str(&raw).map_err(parse_error)
    }).transpose()?;
    Ok(CodexLocalAccessRequestDetail {
        request_id: row.get("request_id")?,
        client_identity_captured: diagnostic_identity_bool_column(row, "client_identity_captured")?,
        client_session_id: diagnostic_identity_text_column(row, "client_session_id")?,
        client_thread_id: diagnostic_identity_text_column(row, "client_thread_id")?,
        client_identity_metadata_captured: diagnostic_identity_bool_column(
            row,
            "client_identity_metadata_captured",
        )?,
        client_installation_id: diagnostic_identity_text_column(row, "client_installation_id")?,
        client_chatgpt_account_id: diagnostic_identity_text_column(
            row,
            "client_chatgpt_account_id",
        )?,
        captured_at_ms: row.get("captured_at_ms")?,
        first_response_ms: first_response_ms.and_then(|value| u64::try_from(value).ok()),
        failure_phase: row.get("failure_phase")?,
        attempts: serde_json::from_str(&attempts).map_err(parse_error)?,
        connection_recovery,
        payloads: serde_json::from_str(&payloads).map_err(parse_error)?,
        truncated: row.get::<_, i64>("truncated")? != 0,
    })
}

fn read_request_diagnostic(
    conn: &Connection,
    request_id: &str,
) -> Result<Option<CodexLocalAccessRequestDetail>, String> {
    if !diagnostics_table_exists(conn).map_err(|error| format!("检查请求诊断失败: {error}"))?
    {
        return Ok(None);
    }
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT * FROM request_diagnostics WHERE request_id=?1",
        params![request_id],
        request_diagnostic_from_row,
    )
    .optional()
    .map_err(|error| format!("读取请求诊断失败: {error}"))
}

fn merge_request_diagnostics(
    mut previous: CodexLocalAccessRequestDetail,
    incoming: CodexLocalAccessRequestDetail,
) -> CodexLocalAccessRequestDetail {
    let newer = incoming.captured_at_ms >= previous.captured_at_ms;
    if incoming.client_identity_metadata_captured
        && (!previous.client_identity_metadata_captured || newer)
    {
        previous.client_identity_metadata_captured = true;
        previous.client_installation_id = incoming.client_installation_id.clone();
        previous.client_chatgpt_account_id = incoming.client_chatgpt_account_id.clone();
    }
    if incoming.client_identity_captured && (!previous.client_identity_captured || newer) {
        previous.client_identity_captured = true;
        previous.client_session_id = incoming.client_session_id.clone();
        previous.client_thread_id = incoming.client_thread_id.clone();
    }
    previous.first_response_ms = match (previous.first_response_ms, incoming.first_response_ms) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, right) => left.or(right),
    };
    if newer {
        previous.failure_phase = incoming.failure_phase;
    }
    previous.captured_at_ms = previous.captured_at_ms.max(incoming.captured_at_ms);
    previous.truncated |= incoming.truncated;
    if let Some(mut recovery) = incoming.connection_recovery {
        if let Some(old) = previous.connection_recovery.as_mut() {
            old.total_attempts = old.total_attempts.max(recovery.total_attempts);
            for attempt in recovery.attempts.drain(..) {
                if !old.attempts.iter().any(|known| known.sequence == attempt.sequence) {
                    old.attempts.push(attempt);
                }
            }
            if recovery.stop_reason.is_some()
                && recovery.finished_at_ms.is_some_and(|finished| old.finished_at_ms.is_none_or(|old| finished >= old))
            {
                old.stop_reason = recovery.stop_reason;
                old.finished_at_ms = recovery.finished_at_ms;
            }
            old.normalize();
        } else {
            recovery.normalize();
            previous.connection_recovery = Some(recovery);
        }
    }
    for mut attempt in incoming.attempts {
        match previous
            .attempts
            .iter_mut()
            .find(|old| old.sequence == attempt.sequence)
        {
            Some(old) if newer => {
                let same_attempt = old.account_id == attempt.account_id
                    && old.started_at_ms == attempt.started_at_ms;
                if !attempt.upstream_identity_metadata_captured && same_attempt {
                    attempt.upstream_identity_metadata_captured =
                        old.upstream_identity_metadata_captured;
                    attempt.upstream_installation_id = old.upstream_installation_id.clone();
                    attempt.upstream_chatgpt_account_id = old.upstream_chatgpt_account_id.clone();
                    if attempt.account_identity.is_none() {
                        attempt.account_identity = old.account_identity.clone();
                    }
                }
                if !attempt.upstream_identity_captured
                    && old.upstream_identity_captured
                    && old.account_id == attempt.account_id
                    && old.started_at_ms == attempt.started_at_ms
                {
                    attempt.upstream_identity_captured = true;
                    attempt.upstream_session_id = old.upstream_session_id.clone();
                    attempt.upstream_thread_id = old.upstream_thread_id.clone();
                }
                // A later completion snapshot may omit optional provenance.
                // Retain it only for the very same account/model/attempt.
                if same_attempt && old.model_id == attempt.model_id {
                    attempt.client_reasoning = attempt.client_reasoning.or(old.client_reasoning);
                    attempt.upstream_reasoning = attempt.upstream_reasoning.or(old.upstream_reasoning);
                    attempt.session_affinity = attempt.session_affinity.or(old.session_affinity);
                    attempt.quota_failover = attempt.quota_failover.or(old.quota_failover);
                    attempt.authorization_route = attempt.authorization_route.or_else(|| old.authorization_route.clone());
                    attempt.authorization_fallback = attempt.authorization_fallback.or_else(|| old.authorization_fallback.clone());
                    attempt.upstream_request_id = attempt.upstream_request_id.or_else(|| old.upstream_request_id.clone());
                    attempt.responses_history_rejection = attempt.responses_history_rejection
                        .or_else(|| old.responses_history_rejection.clone());
                    attempt.response_model = attempt.response_model.or_else(|| old.response_model.clone());
                    attempt.client_sent_top_p = attempt.client_sent_top_p || old.client_sent_top_p;
                    attempt.observed_top_p = attempt.observed_top_p.or(old.observed_top_p);
                    attempt.top_p_drift_warning =
                        crate::modules::codex_native_api::diagnostics::compute_top_p_drift_warning(
                            attempt.client_sent_top_p,
                            attempt.observed_top_p,
                        );
                    attempt.transport_error = attempt.transport_error.or_else(|| old.transport_error.clone());
                    attempt.transport_pool_retired = match (old.transport_pool_retired, attempt.transport_pool_retired) {
                        (Some(old), Some(new)) => Some(old || new),
                        (old, new) => new.or(old),
                    };
                    attempt.upstream_http_version = attempt.upstream_http_version.or_else(|| old.upstream_http_version.clone());
                    attempt.transport_http1_fallback = attempt.transport_http1_fallback.or(old.transport_http1_fallback);
                }
                if same_attempt
                    && old.model_id == attempt.model_id
                    && old.capability_fallback.is_some()
                {
                    attempt.capability_fallback = old.capability_fallback.clone();
                }
                *old = attempt;
            }
            Some(_) => {}
            None => previous.attempts.push(attempt),
        }
    }
    for payload in incoming.payloads {
        match previous.payloads.iter_mut().find(|old| {
            old.stage == payload.stage && old.attempt_sequence == payload.attempt_sequence
        }) {
            Some(old) if newer => *old = payload,
            Some(_) => {}
            None => previous.payloads.push(payload),
        }
    }
    normalize_request_diagnostics(previous)
}

fn insert_request_diagnostic(
    conn: &Connection,
    detail: CodexLocalAccessRequestDetail,
) -> Result<(), String> {
    create_request_diagnostics_table(conn)
        .map_err(|error| format!("创建请求诊断表失败: {error}"))?;
    let detail = normalize_request_diagnostics(detail);
    let detail = match read_request_diagnostic(conn, &detail.request_id)? {
        Some(previous) => merge_request_diagnostics(previous, detail),
        None => detail,
    };
    let attempts = serde_json::to_string(&detail.attempts).map_err(|error| error.to_string())?;
    let payloads = serde_json::to_string(&detail.payloads).map_err(|error| error.to_string())?;
    let connection_recovery = detail.connection_recovery.as_ref()
        .map(serde_json::to_string).transpose().map_err(|error| error.to_string())?;
    let payload_bytes: usize = detail
        .payloads
        .iter()
        .map(|payload| payload.body.len())
        .sum();
    conn.execute(r#"INSERT INTO request_diagnostics
        (request_id,captured_at_ms,first_response_ms,failure_phase,attempts_json,payloads_json,payload_bytes,truncated,client_identity_captured,client_session_id,client_thread_id,client_identity_metadata_captured,client_installation_id,client_chatgpt_account_id,connection_recovery_json)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) ON CONFLICT(request_id) DO UPDATE SET
        captured_at_ms=excluded.captured_at_ms,first_response_ms=excluded.first_response_ms,
        failure_phase=excluded.failure_phase,attempts_json=excluded.attempts_json,connection_recovery_json=excluded.connection_recovery_json,
        payloads_json=excluded.payloads_json,payload_bytes=excluded.payload_bytes,truncated=excluded.truncated,
        client_identity_captured=excluded.client_identity_captured,client_session_id=excluded.client_session_id,client_thread_id=excluded.client_thread_id,
        client_identity_metadata_captured=excluded.client_identity_metadata_captured,client_installation_id=excluded.client_installation_id,client_chatgpt_account_id=excluded.client_chatgpt_account_id"#,
        params![detail.request_id,detail.captured_at_ms,detail.first_response_ms.map(|value| value.min(i64::MAX as u64) as i64),
            detail.failure_phase,attempts,payloads,payload_bytes as i64,bool_to_db_value(detail.truncated),
            bool_to_db_value(detail.client_identity_captured),detail.client_session_id,detail.client_thread_id,
            bool_to_db_value(detail.client_identity_metadata_captured),detail.client_installation_id,detail.client_chatgpt_account_id,connection_recovery])
        .map_err(|error| format!("写入请求诊断失败: {error}"))?;
    // This updates metadata only; usage events and aggregate statistics are never replayed.
    if request_logs_has_column(conn, "first_response_ms").unwrap_or(false) {
        conn.execute(
            "UPDATE request_logs SET first_response_ms=?1 WHERE request_id=?2",
            params![
                detail
                    .first_response_ms
                    .map(|value| value.min(i64::MAX as u64) as i64),
                detail.request_id
            ],
        )
        .map_err(|error| format!("更新请求首响失败: {error}"))?;
    }
    Ok(())
}

fn prune_request_diagnostics(conn: &Connection, now: i64) -> Result<usize, String> {
    let mut removed = conn.execute("DELETE FROM request_diagnostics WHERE request_id IN
        (SELECT request_id FROM request_diagnostics WHERE captured_at_ms<?1 ORDER BY captured_at_ms LIMIT ?2)",
        params![now.saturating_sub(REQUEST_DIAGNOSTICS_RETENTION_MS),REQUEST_DIAGNOSTICS_PRUNE_BATCH])
        .map_err(|error| format!("清理过期请求诊断失败: {error}"))?;
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM request_diagnostics", [], |row| {
            row.get(0)
        })
        .map_err(|error| error.to_string())?;
    if rows > REQUEST_DIAGNOSTICS_MAX_ROWS {
        removed += conn.execute("DELETE FROM request_diagnostics WHERE request_id IN
            (SELECT request_id FROM request_diagnostics ORDER BY captured_at_ms,request_id LIMIT ?1)",
            params![(rows - REQUEST_DIAGNOSTICS_MAX_ROWS).min(REQUEST_DIAGNOSTICS_PRUNE_BATCH)])
            .map_err(|error| format!("清理超量请求诊断失败: {error}"))?;
    }
    // Evict old bodies first, retaining the useful account trace and first-response metric.
    let payload_bytes: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(payload_bytes),0) FROM request_diagnostics",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if payload_bytes > REQUEST_DIAGNOSTICS_TOTAL_PAYLOAD_BYTES {
        let mut statement = conn
            .prepare(
                "SELECT request_id,payload_bytes FROM request_diagnostics WHERE payload_bytes>0
            ORDER BY captured_at_ms,request_id LIMIT ?1",
            )
            .map_err(|error| error.to_string())?;
        let bodies = statement
            .query_map(params![REQUEST_DIAGNOSTICS_PRUNE_BATCH], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        drop(statement);
        let mut excess = payload_bytes - REQUEST_DIAGNOSTICS_TOTAL_PAYLOAD_BYTES;
        for (request_id, bytes) in bodies {
            if excess <= 0 {
                break;
            }
            conn.execute("UPDATE request_diagnostics SET payloads_json='[]',payload_bytes=0,truncated=1 WHERE request_id=?1", params![request_id]).map_err(|error| error.to_string())?;
            excess -= bytes;
        }
    }
    Ok(removed)
}

fn apply_request_diagnostic_write(
    conn: &Connection,
    write: RequestDiagnosticWrite,
) -> Result<(), String> {
    match write {
        RequestDiagnosticWrite::OverloadAttempt(attempt, epoch) => {
            if epoch == REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst) {
                write_overload_attempt(conn, &attempt).map_err(|error| error.to_string())?;
            }
        }
        RequestDiagnosticWrite::OverloadOutcome(request_id, outcome, account_id, epoch) => {
            if epoch == REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst) {
                conn.execute("UPDATE overload_attempts_v1 SET outcome=?2, final_account_id=?3 WHERE request_id=?1",
                    params![request_id, outcome, account_id]).map_err(|error| error.to_string())?;
            }
        }
        RequestDiagnosticWrite::Usage(event, epoch) => {
            if epoch == REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst) {
                insert_live_local_access_usage_event(conn, &event)?;
            }
        }
        RequestDiagnosticWrite::Detail(mut detail, payload_epoch, log_epoch) => {
            if log_epoch != REQUEST_LOG_WRITE_EPOCH.load(Ordering::SeqCst) {
                return Ok(());
            }
            if payload_epoch != REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH.load(Ordering::SeqCst) {
                detail.payloads.clear();
            }
            let request_id = detail.request_id.clone();
            insert_request_diagnostic(conn, *detail)?;
            refresh_live_request_summary(conn, &request_id);
        }
    }
    Ok(())
}

fn run_request_diagnostics_writer(receiver: std::sync::mpsc::Receiver<RequestDiagnosticWrite>) {
    let mut conn: Option<Connection> = None;
    loop {
        let write = match receiver.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(write) => Some(write),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let dropped = REQUEST_DIAGNOSTICS_DROPPED.swap(0, Ordering::Relaxed);
        if dropped > 0 {
            logger::log_codex_api_warn(&format!(
                "请求诊断队列繁忙，已跳过 {dropped} 条诊断；请求及内存统计继续运行"
            ));
        }
        if conn.is_none() {
            match open_local_access_logs_db() {
                Ok(opened) => conn = Some(opened),
                Err(error) => {
                    logger::log_codex_api_warn(&format!("请求诊断数据库不可用: {error}"));
                    continue;
                }
            }
        }
        let opened = conn.as_ref().unwrap();
        let result = (|| {
            let _guard = lock_local_access_logs_db_write()?;
            if let Some(write) = write {
                apply_request_diagnostic_write(opened, write)?;
            }
            create_request_diagnostics_table(opened).map_err(|error| error.to_string())?;
            prune_request_diagnostics(opened, now_ms())?;
            prune_overload_attempts(opened, now_ms()).map_err(|error| error.to_string())?;
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            logger::log_codex_api_warn(&format!("请求诊断写入失败，已保留请求及内存统计: {error}"));
            conn = None;
        }
        // Bound each critical section to one event and one pruning batch.
        std::thread::yield_now();
    }
}

async fn load_local_access_request_detail(
    request_id: String,
) -> Result<Option<CodexLocalAccessRequestDetail>, String> {
    let request_id = request_id.trim().to_string();
    if request_id.is_empty() || request_id.len() > 256 {
        return Err("codex.localAccess.requestDetail.invalidRequestId".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = local_access_logs_db_path()?;
        if !path.exists() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| format!("打开请求诊断失败: {error}"))?;
        conn.busy_timeout(Duration::from_millis(250))
            .map_err(|error| error.to_string())?;
        let detail = read_request_diagnostic(&conn, &request_id)?;
        Ok(detail.filter(|detail| {
            now_ms().saturating_sub(detail.captured_at_ms) <= REQUEST_DIAGNOSTICS_RETENTION_MS
        }))
    })
    .await
    .map_err(|error| format!("读取请求诊断任务失败: {error}"))?
}

pub async fn get_local_access_request_payload_logging() -> Result<bool, String> {
    ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
    let runtime = gateway_runtime().lock().await;
    Ok(runtime
        .collection
        .as_ref()
        .is_some_and(|collection| collection.request_payload_logging))
}

pub async fn update_local_access_request_payload_logging(
    enabled: bool,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
    let _setting_guard = REQUEST_PAYLOAD_SETTING_WRITE_LOCK.lock().await;
    let updated_at = tauri::async_runtime::spawn_blocking(move || {
        let path = local_access_file_path()?;
        persist_request_payload_logging_at_path(&path, enabled)
    })
    .await
    .map_err(|error| format!("保存请求正文设置任务失败: {error}"))??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if let Some(collection) = runtime.collection.as_mut() {
            collection.request_payload_logging = enabled;
            collection.updated_at = collection.updated_at.max(updated_at);
        }
    }
    REQUEST_PAYLOAD_LOGGING_ENABLED.store(enabled, Ordering::SeqCst);
    // Disabling keeps historical snapshots. It also discards bodies already queued.
    if !enabled {
        REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    // The disk value is already committed. Runtime control retries independently,
    // so a slow/failed sidecar never strands a settings button or starts a restart.
    REQUEST_PAYLOAD_SETTINGS_REVISION.fetch_add(1, Ordering::SeqCst);
    schedule_request_payload_settings_sync();
    emit_local_access_state_updated();
    snapshot_state_without_gateway_reload().await
}

fn persist_request_payload_logging_at_path(path: &Path, enabled: bool) -> Result<i64, String> {
    let mut updated_at = 0;
    update_string_atomic(path, |current| {
        let current = current.ok_or_else(|| "本地接入集合尚未创建".to_string())?;
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(current)
            .map_err(|error| format!("解析请求正文设置失败: {error}"))?;
        if collection.request_payload_logging != enabled {
            collection.request_payload_logging = enabled;
            collection.updated_at = now_ms().max(collection.updated_at);
        }
        updated_at = collection.updated_at;
        serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())
    })?;
    Ok(updated_at)
}

async fn running_request_diagnostic_ports(enabled: bool) -> Vec<u16> {
    let mut ports = {
        let runtime = gateway_runtime().lock().await;
        if runtime.running && runtime.native_handle.is_none() {
            runtime.actual_port.into_iter().collect::<Vec<_>>()
        } else {
            Vec::new()
        }
    };
    {
        let mut runtimes = provider_gateway_runtime_store().lock().await;
        for runtime in runtimes.values_mut() {
            if let Some(collection) = runtime.collection.as_mut() {
                collection.request_payload_logging = enabled;
            }
            if runtime.sidecar_child.is_some() {
                ports.extend(runtime.actual_port);
            }
        }
    }
    ports.sort_unstable();
    ports.dedup();
    ports
}

async fn send_request_payload_setting_to_sidecar(port: u16, enabled: bool) -> Result<(), String> {
    let client = build_localhost_http_client(Duration::from_secs(3), "请求诊断设置")?;
    let response = client.post(format!("http://{CODEX_LOCAL_ACCESS_DEFAULT_CLIENT_URL_HOST}:{port}/v1/cockpit/diagnostics/config"))
        .bearer_auth(internal_api_service_key())
        .json(&json!({"requestPayloadLogging":enabled})).send().await
        .map_err(|error| format!("请求 Sidecar 诊断设置失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("Sidecar 诊断设置失败: HTTP {}", response.status()));
    }
    Ok(())
}

fn schedule_request_payload_settings_sync() {
    if REQUEST_PAYLOAD_SETTINGS_SYNC_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async {
        let mut processed_revision = REQUEST_PAYLOAD_SETTINGS_REVISION.load(Ordering::SeqCst);
        let mut retries = 0_u8;
        loop {
            let revision = REQUEST_PAYLOAD_SETTINGS_REVISION.load(Ordering::SeqCst);
            if revision != processed_revision {
                retries = 0;
                processed_revision = revision;
            }
            let enabled = REQUEST_PAYLOAD_LOGGING_ENABLED.load(Ordering::SeqCst);
            let ports = running_request_diagnostic_ports(enabled).await;
            let failures = stream::iter(ports)
                .map(|port| async move {
                    send_request_payload_setting_to_sidecar(port, enabled)
                        .await
                        .err()
                })
                .buffer_unordered(4)
                .filter_map(|error| async move { error })
                .collect::<Vec<_>>()
                .await;
            if revision != REQUEST_PAYLOAD_SETTINGS_REVISION.load(Ordering::SeqCst) {
                continue;
            }
            if failures.is_empty() {
                if let Ok(mut error) = REQUEST_PAYLOAD_SETTINGS_ERROR.lock() {
                    *error = None;
                }
                break;
            }
            retries += 1;
            if retries >= 3 {
                if let Ok(mut error) = REQUEST_PAYLOAD_SETTINGS_ERROR.lock() {
                    *error = Some((revision, failures.join("; ")));
                }
                logger::log_codex_api_warn(&format!(
                    "请求正文设置已保存，但运行网关更新失败；下次启动会应用保存值: {}",
                    failures.join("; ")
                ));
                break;
            }
            tokio::time::sleep(Duration::from_millis(u64::from(retries) * 500)).await;
        }
        REQUEST_PAYLOAD_SETTINGS_SYNC_RUNNING.store(false, Ordering::SeqCst);
        // Close the race with a toggle arriving just before the running flag cleared.
        if processed_revision != REQUEST_PAYLOAD_SETTINGS_REVISION.load(Ordering::SeqCst) {
            schedule_request_payload_settings_sync();
        }
        emit_local_access_state_updated();
    });
}

fn clear_request_payloads_from_db(conn: &Connection) -> Result<u64, String> {
    if !diagnostics_table_exists(conn).map_err(|error| error.to_string())? {
        return Ok(0);
    }
    conn.execute("UPDATE request_diagnostics SET payloads_json='[]',payload_bytes=0 WHERE payloads_json!='[]'", [])
        .map(|rows| rows as u64).map_err(|error| format!("清除请求正文失败: {error}"))
}

pub async fn clear_local_access_request_payloads() -> Result<u64, String> {
    REQUEST_DIAGNOSTICS_PAYLOAD_CLEARED_BEFORE.store(now_ms(), Ordering::SeqCst);
    REQUEST_DIAGNOSTICS_PAYLOAD_EPOCH.fetch_add(1, Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let (_guard, conn) = open_local_access_logs_db_for_write()?;
        clear_request_payloads_from_db(&conn)
    })
    .await
    .map_err(|error| format!("清除请求正文任务失败: {error}"))?
}

#[cfg(test)]
#[test]
fn acp_codex_sensitive_call_arguments_are_removed_before_diagnostic_truncation() {
    let mut body = serde_json::json!({"input":[
        {"type":"additional_tools","tools":[{"type":"namespace","name":"ns","tools":[
            {"type":"function","name":"test","parameters":{"properties":{"data":{"encrypted":true}}}}
        ]}]},
        {"type":"function_call","name":"test","namespace":"ns","arguments":"secret1"},
        {"type":"function_call","name":"test","arguments":"visible"},
        {"type":"function_call","name":"send_message","arguments":"secret2"},
        {"type":"function_call","name":"other","encrypted_function_args":["data"],"arguments":"secret3"}
    ]});
    redact_diagnostic_json(&mut body);
    assert!(!body.to_string().contains("secret"));
    assert_eq!(body["input"][2]["arguments"], "visible");
}
