//! Durable, caller- and owner-scoped protocol identities. Never rewrites model content.
//!
//! Public methods perform SQLite/history work and must run on a blocking worker.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use axum::http::{HeaderMap, HeaderValue};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{agent_communication, contract::ServiceError};

#[path = "continuity.rs"]
mod continuity;
pub use continuity::{handoff_scope, handoff_snapshot_path};
#[path = "identity_handoff.rs"]
mod identity_handoff;
pub(crate) use identity_handoff::begin_handoff;
#[path = "identity_automatic_history.rs"]
mod automatic_history;
#[path = "identity_chat_tool_signatures.rs"]
pub(super) mod chat_tool_signatures;
#[path = "identity_thread_choice.rs"]
pub(crate) mod thread_choice;
#[path = "identity_key_continuity.rs"]
mod key_continuity;
#[path = "identity_partial_history.rs"]
mod partial_history;
#[path = "identity_maintenance.rs"]
pub mod maintenance;
pub(crate) use partial_history::PartialHistory;
#[path = "identity_rebuild.rs"]
pub(crate) mod rebuild;
// Per-request work is bounded independently of lifetime history size.
const MAX_REQUEST_OPAQUE_REFS: usize = 100_000;
const OPAQUE_TTL_SECONDS: i64 = 24 * 60 * 60;
const MAX_ID_BYTES: usize = 4096;
// Canonical metadata includes the tool inventory. Bound metadata expansion
// independently of conversation input; HTTP headers have their transport limit.
const MAX_METADATA_BYTES: usize = 16 * 1024 * 1024;

pub struct IdentityStore {
    connection: Mutex<Connection>,
    path: PathBuf,
    session_identity_mapping_enabled: AtomicBool,
    shared_continuation_references: AtomicBool,
    maintenance_running: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct RequestIdentity {
    pub session_id: Option<String>,
    pub thread_id: Option<String>,
    pub parent_thread_id: Option<String>,
    /// Compatibility projection of known ownership; never a durable soft hint.
    pub preferred_account_id: Option<String>,
    /// Hard ownership of an upstream resource required by an incremental request.
    pub state_account_id: Option<String>,
    pub(super) thread_choice: Option<thread_choice::Selection>,
    pub(super) prediction: Option<thread_choice::Prediction>,
    caller: String,
    session_identity_mapping_enabled: bool,
    pub(super) generated_session: bool,
    prompt_cache_session: Option<String>,
    /// Ordinary forwarding does not require proof that history can be replayed.
    forwarding: bool,
    turn_id: Option<String>,
    opaque: Vec<OpaqueRef>,
    canonical_metadata: Option<Value>,
    generation: Option<String>,
    rebuild_enabled: bool,
    rebuild_input: Option<Vec<Value>>,
    rebuild_parameters: Option<Value>,
    rebuild_base_revision: Option<i64>,
    rebuild_new_generation: bool,
    portable_body: bool,
    implicit_parent: bool,
    detached_parent: bool,
    detached_turn_states: Vec<OpaqueRef>,
    unregistered_blobs: std::collections::HashSet<String>,
}

impl RequestIdentity {
    pub(super) fn turn_id(&self) -> Option<&str> {
        self.turn_id.as_deref()
    }

    pub(super) fn restrict_session_mapping(&mut self, allowed: bool) -> bool {
        self.session_identity_mapping_enabled &= allowed;
        self.session_identity_mapping_enabled
    }

    pub(super) fn use_prompt_cache_session(
        &mut self,
        headers: &HeaderMap,
        body: &Value,
    ) -> Result<(), ServiceError> {
        if self.opaque.is_empty()
            && self.parent_thread_id.is_none()
            && self.turn_id.is_none()
            && self.canonical_metadata.is_none()
            && !headers.contains_key("session-id")
            && !headers.contains_key("x-codex-window-id")
        {
            // The upstream cache partition can be shared by independent
            // requests. Keep thread, history and routing identities separate.
            self.prompt_cache_session = identity_value(body.get("prompt_cache_key"))?
                .map(|key| super::compat_http::cache_digest(["responses-cache-session", &key]));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Binding {
    caller: String,
    session_identity_mapping_enabled: bool,
    account_id: String,
    owner_id: String,
    session_id: Option<String>,
    thread_id: Option<String>,
    turn_id: Option<String>,
    parent_thread_id: Option<String>,
    portable_body: bool,
    input_blobs: Vec<OpaqueRef>,
    // Header and event workers clone the binding. Share the potentially large
    // replay input and parameters until a retry needs to edit its own copy.
    generation: Option<Arc<rebuild::Generation>>,
    pending_input: Option<Arc<automatic_history::Admission>>,
    partial_content_seen: Arc<AtomicBool>,
}

impl Binding {
    fn check_observed_owner(
        &self,
        existing: Option<&(String, String)>,
        stage: &'static str,
        kind: &'static str,
    ) -> Result<(), ServiceError> {
        let Some((account, owner)) = existing else {
            return Ok(());
        };
        let mismatch = match (account != &self.account_id, owner != &self.owner_id) {
            (false, false) => return Ok(()),
            (true, false) => "account",
            (false, true) => "owner",
            (true, true) => "both",
        };
        // Only fixed labels are safe to include here. Never log the binding,
        // the upstream reference (even hashed), or the transcript.
        tracing::warn!(target: "codex_api", stage, kind, mismatch, "upstream_state_owner_conflict");
        Err(ServiceError::new(
            409,
            "upstream_state_owner_conflict",
            format!(
                "Upstream state is already bound to a different owner. Resume with the original account and workspace, or start a new conversation without the old state. [stage={stage} kind={kind} mismatch={mismatch}]"
            ),
        ))
    }

    /// Partial-history publication can fall back to the replay plan if the
    /// active generation is missing either the input or the parameters.
    pub(super) fn needs_partial_history_plan(&self) -> bool {
        self.generation.as_ref().is_some_and(|g| g.input.is_none() || g.parameters.is_none())
    }

    pub(super) fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    pub(super) fn repair_rejected_reasoning(&mut self, repair: &super::encrypted_reasoning::Repair) {
        if let Some(input) = self
            .generation
            .as_mut()
            .filter(|generation| generation.input.is_some())
            .and_then(|generation| Arc::make_mut(generation).input.as_mut())
        {
            repair.apply_items(input);
        }
    }
    /// Steering has upstream-owned history. Preserve ownership references, but
    /// never advertise a partial control payload as a complete replay checkpoint.
    pub(super) fn steering_scope(&self) -> Self {
        let mut binding = self.clone();
        binding.generation = None;
        binding.pending_input = None;
        binding.input_blobs.clear();
        binding
    }
    /// A provider projection may omit incompatible opaque state. A successful
    /// request cannot establish ownership of bytes that were never sent.
    pub(crate) fn retain_transmitted_input_blobs(&mut self, body: &Value) {
        let mut sent = Vec::new();
        collect_encrypted(body.get("input"), &mut sent);
        let sent: std::collections::HashSet<_> = sent
            .into_iter()
            .map(|reference| (reference.kind, reference.digest))
            .collect();
        self.input_blobs
            .retain(|reference| sent.contains(&(reference.kind, reference.digest.clone())));
    }
}

#[derive(Clone, Debug)]
struct OpaqueRef {
    kind: &'static str,
    digest: String,
}

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError::new(400, "invalid_protocol_identity", message)
}

fn storage(error: impl std::fmt::Display) -> ServiceError {
    // SQLite errors contain schema/operation details, never include caller-provided values.
    ServiceError::new(
        503,
        "identity_store_unavailable",
        format!("Identity storage unavailable: {error}"),
    )
}

fn timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

fn identity_value(value: Option<&Value>) -> Result<Option<String>, ServiceError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => checked_identity(value),
        Some(_) => Err(invalid("Protocol identifiers must be strings")),
    }
}

fn checked_identity(value: &str) -> Result<Option<String>, ServiceError> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > MAX_ID_BYTES || value.chars().any(char::is_control) {
        return Err(invalid(
            "Protocol identifier exceeds its allowed size or contains control characters",
        ));
    }
    // Identity is opaque: do not trim, lowercase, or otherwise merge distinct client values.
    Ok(Some(value.to_owned()))
}

fn header_identity(headers: &HeaderMap, name: &str) -> Result<Option<String>, ServiceError> {
    match headers.get(name) {
        None => Ok(None),
        Some(value) => checked_identity(
            value
                .to_str()
                .map_err(|_| invalid("Invalid identity header"))?,
        ),
    }
}

fn primary_identity(
    canonical: Option<&Value>,
    flat: Option<&Value>,
    headers: &HeaderMap,
    header: &str,
) -> Result<Option<String>, ServiceError> {
    for candidate in [canonical, flat] {
        if let Some(value) = identity_value(candidate)? {
            return Ok(Some(value));
        }
    }
    header_identity(headers, header)
}

fn request_parent(
    headers: &HeaderMap, body: &Value, canonical: Option<&Value>,
) -> Result<Option<String>, ServiceError> {
    let flat = body.get("client_metadata");
    match canonical {
        Some(meta) => identity_value(meta.get("parent_thread_id")),
        None => primary_identity(None, flat.and_then(|v| v.get("x-codex-parent-thread-id")), headers, "x-codex-parent-thread-id"),
    }
}

// ACP owns its own session. Read the original client IDs only, without opening
// the Codex account mapping database or rewriting any request identifiers.
pub(super) fn acp_ids(headers: &HeaderMap, body: &Value) -> Result<(Option<String>, Option<String>), ServiceError> {
    let metadata = canonical_metadata(headers, body)?;
    let (thread, session, turn) = acp_request_ids(headers, body, metadata.as_ref())?;
    Ok((thread.or(session), turn))
}

fn acp_request_ids(headers: &HeaderMap, body: &Value, metadata: Option<&Value>)
    -> Result<(Option<String>, Option<String>, Option<String>), ServiceError>
{
    let flat = body.get("client_metadata");
    let field = |name: &str| metadata.and_then(|v| v.get(name));
    let thread = primary_identity(field("thread_id"), flat.and_then(|v| v.get("thread_id")), headers, "thread-id")?;
    let session = primary_identity(field("session_id"), flat.and_then(|v| v.get("session_id")), headers, "session-id")?;
    let turn = identity_value(field("turn_id").or_else(|| flat.and_then(|v| v.get("turn_id"))))?;
    Ok((thread, session.or(header_identity(headers, "session_id")?), turn))
}

pub(super) fn acp_choice_context(headers: &HeaderMap, body: &Value, continuation: Option<&str>)
    -> Result<(Option<String>, Option<String>, bool, bool), ServiceError>
{
    let canonical = canonical_metadata(headers, body)?;
    let (explicit, session, _) = acp_request_ids(headers, body, canonical.as_ref())?;
    let thread = continuation.map(str::to_owned).or_else(|| explicit.clone()).or(session);
    // An optional invalid parent cannot invalidate a previously usable ACP session.
    let parent = request_parent(headers, body, canonical.as_ref()).ok().flatten();
    let meta = canonical.as_ref().or_else(|| body.get("client_metadata"));
    let prediction = meta.is_some_and(thread_choice::is_prediction);
    let origin = thread_choice::origin(parent.as_deref(), canonical.as_ref().or(meta.filter(|_| prediction)));
    let inherit = explicit.is_some() && explicit == thread;
    Ok((thread, origin.map(str::to_owned), inherit, prediction))
}

pub(super) fn is_summary_request(
    headers: &HeaderMap,
    body: &Value,
) -> Result<bool, ServiceError> {
    let metadata = canonical_metadata(headers, body)?;
    if let Some(kind) = metadata
        .as_ref()
        .and_then(|metadata| metadata["request_kind"].as_str())
    {
        return Ok(kind == "compaction");
    }
    // Older clients may omit request_kind. Recognize only the stock final user
    // prompt from Codex's prompts/templates/compact/prompt.md.
    let Some(message) = body["input"]
        .as_array()
        .and_then(|items| items.last())
        .filter(|item| item["role"] == "user" && item["type"].as_str().is_none_or(|kind| kind == "message"))
    else {
        return Ok(false);
    };
    let text = message["content"].as_str().or_else(|| {
        let [part] = message["content"].as_array()?.as_slice() else {
            return None;
        };
        (part["type"] == "input_text")
            .then(|| part["text"].as_str())
            .flatten()
    });
    Ok(text.is_some_and(|text| {
        let text = text.trim();
        if text.len() > 512 {
            return false;
        }
        let text = text.replace("\r\n", "\n");
        format!("{:x}", Sha256::digest(text.as_bytes()))
            == "bab68c28f14288fc320a002bf87e6e53c3bb88288eb047893a9e65c96ef9c35c"
    }))
}

fn parse_metadata(raw: &str) -> Result<Value, ServiceError> {
    if raw.len() > MAX_METADATA_BYTES {
        return Err(invalid("Turn metadata exceeds its allowed size"));
    }
    let metadata: Value =
        serde_json::from_str(raw).map_err(|_| invalid("Invalid turn metadata JSON"))?;
    if !metadata.is_object() {
        return Err(invalid("Turn metadata must be an object"));
    }
    Ok(metadata)
}

pub(super) fn canonical_metadata(headers: &HeaderMap, body: &Value) -> Result<Option<Value>, ServiceError> {
    if let Some(raw) = body.pointer("/client_metadata/x-codex-turn-metadata") {
        return raw
            .as_str()
            .ok_or_else(|| invalid("Turn metadata must be a JSON string"))
            .and_then(parse_metadata)
            .map(Some);
    }
    headers
        .get("x-codex-turn-metadata")
        .map(|value| {
            value
                .to_str()
                .map_err(|_| invalid("Invalid turn metadata header"))
                .and_then(parse_metadata)
        })
        .transpose()
}

fn digest(kind: &'static str, value: &str) -> OpaqueRef {
    let bytes = Sha256::digest(value.as_bytes());
    OpaqueRef {
        kind,
        digest: format!("{bytes:x}"),
    }
}

fn turn_state_reference(value: &str, thread: Option<&str>, turn: Option<&str>) -> OpaqueRef {
    // An opaque routing token may legitimately be reissued to multiple turns.
    // Include presence and length so absent, empty and concatenated values cannot alias.
    let mut hasher = Sha256::new();
    for part in [Some(value), thread, turn] {
        match part {
            Some(part) => {
                hasher.update([1]);
                hasher.update((part.len() as u64).to_be_bytes());
                hasher.update(part.as_bytes());
            }
            None => hasher.update([0]),
        }
    }
    OpaqueRef {
        kind: "turn_state",
        digest: format!("{:x}", hasher.finalize()),
    }
}

fn collect_encrypted(items: Option<&Value>, output: &mut Vec<OpaqueRef>) {
    if let Some(items) = items.and_then(Value::as_array) {
        for item in items {
            collect_encrypted_item(item, output);
        }
    }
}

fn collect_encrypted_item(item: &Value, output: &mut Vec<OpaqueRef>) {
    if matches!(
        item.get("type").and_then(Value::as_str),
        Some(
            "message"
                | "reasoning"
                | "local_shell_call"
                | "function_call"
                | "tool_search_call"
                | "custom_tool_call"
                | "web_search_call"
                | "image_generation_call"
                | "compaction"
                | "compaction_summary"
                | "context_compaction"
        )
    ) {
        if let Some(value) = item
            .get("encrypted_content")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
        {
            output.push(digest("encrypted", value));
        }
    }
    if item.get("type").and_then(Value::as_str) == Some("function_call") {
        if let Some(arguments) = item
            .get("encrypted_function_args")
            .and_then(Value::as_array)
        {
            for argument in arguments
                .iter()
                .filter_map(Value::as_str)
                .filter(|v| !v.is_empty())
            {
                output.push(digest("encrypted", argument));
            }
        }
        if let Some(message) = agent_communication::encrypted_message(item) {
            output.push(digest("encrypted", &message));
        }
    }
    if matches!(
        item.get("type").and_then(Value::as_str),
        Some("message" | "agent_message" | "function_call_output" | "custom_tool_call_output")
    ) {
        let content_field = if matches!(
            item["type"].as_str(),
            Some("function_call_output" | "custom_tool_call_output")
        ) {
            "output"
        } else {
            "content"
        };
        if let Some(content) = item.get(content_field).and_then(Value::as_array) {
            for part in content {
                if part.get("type").and_then(Value::as_str) == Some("encrypted_content") {
                    if let Some(value) = part
                        .get("encrypted_content")
                        .and_then(Value::as_str)
                        .filter(|v| !v.is_empty())
                    {
                        output.push(digest("encrypted", value));
                    }
                }
            }
        }
    }
}

impl IdentityStore {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let connection = Connection::open(&path).map_err(|error| error.to_string())?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(|error| error.to_string())?;
        maintenance::enable_incremental_auto_vacuum_if_empty(&connection)
            .map_err(|error| error.to_string())?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS native_identity_v1 (
                caller TEXT NOT NULL, owner TEXT NOT NULL, original TEXT NOT NULL,
                mapped TEXT NOT NULL, PRIMARY KEY(caller, owner, original));
             CREATE UNIQUE INDEX IF NOT EXISTS native_identity_v1_mapped ON native_identity_v1(mapped);
             CREATE TABLE IF NOT EXISTS native_affinity_v1 (
                caller TEXT NOT NULL, kind TEXT NOT NULL, original TEXT NOT NULL,
                account TEXT NOT NULL, owner TEXT NOT NULL,
                PRIMARY KEY(caller, kind, original));
             CREATE TABLE IF NOT EXISTS native_opaque_v1 (
                caller TEXT NOT NULL, kind TEXT NOT NULL, digest TEXT NOT NULL,
                account TEXT NOT NULL, owner TEXT NOT NULL,
                session TEXT, thread TEXT, turn TEXT, expires INTEGER NOT NULL,
                PRIMARY KEY(caller, kind, digest));
             CREATE INDEX IF NOT EXISTS native_opaque_v1_expiry ON native_opaque_v1(expires);
             CREATE INDEX IF NOT EXISTS native_opaque_v1_reference ON native_opaque_v1(kind,digest);
             CREATE TABLE IF NOT EXISTS native_recovery_commits_v1 (
                id TEXT PRIMARY KEY, caller TEXT NOT NULL, thread TEXT NOT NULL,
                account TEXT NOT NULL, owner TEXT NOT NULL, completed_at INTEGER NOT NULL);"
        ).map_err(|error| error.to_string())?;
        rebuild::initialize(&connection).map_err(|error| error.to_string())?;
        let connection = maintenance::migrate_and_slim_on_open(&path, connection)?;
        chat_tool_signatures::initialize(&connection).map_err(|error| error.to_string())?;
        thread_choice::initialize(&connection).map_err(|error| error.to_string())?;
        Ok(Self {
            connection: Mutex::new(connection),
            path,
            session_identity_mapping_enabled: AtomicBool::new(true),
            shared_continuation_references: AtomicBool::new(false),
            maintenance_running: AtomicBool::new(false),
        })
    }

    pub fn set_session_identity_mapping_enabled(&self, enabled: bool) {
        self.session_identity_mapping_enabled
            .store(enabled, Ordering::Release);
    }

    pub fn inspect(
        &self,
        caller: &str,
        headers: &HeaderMap,
        body: &Value,
    ) -> Result<RequestIdentity, ServiceError> {
        self.inspect_mode(caller, headers, body, false, false)
    }

    pub(crate) fn inspect_for_rebuild(
        &self,
        caller: &str,
        headers: &HeaderMap,
        body: &Value,
    ) -> Result<RequestIdentity, ServiceError> {
        self.inspect_mode(caller, headers, body, true, false)
    }

    pub(crate) fn inspect_for_forwarding(
        &self,
        caller: &str,
        headers: &HeaderMap,
        body: &Value,
        allow_rebuild: bool,
    ) -> Result<RequestIdentity, ServiceError> {
        self.inspect_mode(caller, headers, body, allow_rebuild, true)
    }

    fn checkpoint_reader(&self) -> Result<Connection, ServiceError> {
        let connection =
            Connection::open_with_flags(&self.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(storage)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(storage)?;
        Ok(connection)
    }

    fn inspect_mode(
        &self,
        caller: &str,
        headers: &HeaderMap,
        body: &Value,
        portable_requested: bool,
        forwarding: bool,
    ) -> Result<RequestIdentity, ServiceError> {
        // Keep this request's wire policy stable while configuration changes.
        let session_identity_mapping_enabled =
            self.session_identity_mapping_enabled.load(Ordering::Acquire);
        if checked_identity(caller)?.is_none() {
            return Err(invalid("A caller identity is required"));
        }
        self.adopt_client_continuation(caller, headers, body)?;
        let canonical_value = canonical_metadata(headers, body)?;
        let canonical = canonical_value.as_ref();
        let flat = body.get("client_metadata");
        let mut session_id = primary_identity(
            canonical.and_then(|v| v.get("session_id")),
            flat.and_then(|v| v.get("session_id")),
            headers,
            "session-id",
        )?;
        if session_id.is_none() {
            // Legacy clients such as Pi use the underscore spelling. Resolve it
            // before generating a root, preserving the existing validation order.
            session_id = header_identity(headers, "session_id")?;
        }
        let mut thread_id = primary_identity(
            canonical.and_then(|v| v.get("thread_id")),
            flat.and_then(|v| v.get("thread_id")), headers, "thread-id",
        )?;
        let mut parent_thread_id = request_parent(headers, body, canonical)?;
        let explicit_thread = thread_id.is_some();
        let turn_id = if let Some(canonical) = canonical {
            identity_value(canonical.get("turn_id"))?
        } else {
            identity_value(flat.and_then(|v| v.get("turn_id")))?
        };
        // Input/tool scans and accepted-history decoding can be large. Keep
        // them off the publication mutex and use one consistent WAL snapshot.
        let reader = self.checkpoint_reader()?;
        let connection = reader.unchecked_transaction().map_err(storage)?;
        let mut opaque = Vec::new();
        if let Some(value) = identity_value(body.get("previous_response_id"))? {
            let reference = digest("response", &value);
            let restored: Option<(Option<String>, Option<String>)> = connection.query_row(
                    "SELECT session,thread FROM native_opaque_v1 WHERE caller=?1 AND kind='response' AND digest=?2",
                    params![caller, reference.digest], |row| Ok((row.get(0)?, row.get(1)?)),
                ).optional().map_err(storage)?;
            if restored.is_none() {
                automatic_history::lookup(
                    &connection,
                    caller,
                    &reference,
                    thread_id.as_deref(),
                    turn_id.as_deref(),
                )?;
                // Ordinary native Responses/WS requests can refer to history
                // held by their upstream. Local HTTP expansion still requires
                // its own checkpoint and requests full input when unavailable.
                if !forwarding {
                    return Err(ServiceError::new(
                        409,
                        "previous_response_not_found",
                        "Previous response is unavailable; resend the full conversation input",
                    ));
                }
            }
            let (previous_session, previous_thread) = restored.unwrap_or_default();
            if session_id.is_none() || thread_id.is_none() {
                session_id = session_id.or(previous_session);
                thread_id = thread_id.or(previous_thread);
                if !forwarding && session_id.is_none() && thread_id.is_none() {
                    return Err(unknown_state());
                }
            }
            opaque.push(reference);
        }
        // Guardian can review a live parent response before it becomes a resumable
        // checkpoint. Its reference still belongs to the parent's upstream owner.
        for value in [
            identity_value(flat.and_then(|v| v.get("parent_response_id")))?,
            identity_value(canonical.and_then(|v| v.get("parent_response_id")))?,
        ]
        .into_iter()
        .flatten()
        {
            opaque.push(digest("parent_response", &value));
        }
        // Claude compatibility validates a client session and agent before
        // setting its internal scope. Use it only when no native identity or
        // response reference supplied a root. Stateless requests remain unique.
        let generated_session = session_id.is_none()
            && thread_id.is_none()
            && !headers.contains_key(super::compat_http::CLAUDE_CACHE_SCOPE);
        match (&session_id, &thread_id) {
            (None, None) => {
                let root = headers
                    .get(super::compat_http::CLAUDE_CACHE_SCOPE)
                    .and_then(|scope| scope.to_str().ok())
                    .filter(|_| opaque.is_empty() && parent_thread_id.is_none())
                    .map(|scope| super::compat_http::cache_digest(["claude-session", caller, scope]))
                    .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
                session_id = Some(root.clone());
                thread_id = Some(root);
            }
            (Some(session), None) => thread_id = Some(session.clone()),
            (None, Some(thread)) => session_id = Some(thread.clone()),
            (Some(_), Some(_)) => {}
        }
        // Serial child tasks (e.g. compaction/summary/memory) may carry the root
        // session in HTTP headers while placing the child thread ID in both
        // client_metadata.session_id and thread_id with no explicit parent header.
        // Treat that distinct header root as an implicit soft parent only.
        let mut implicit_parent = false;
        if parent_thread_id.is_none() {
            let header_session = match header_identity(headers, "session-id")? {
                Some(value) => Some(value),
                None => header_identity(headers, "session_id")?,
            };
            if let Some(root) = header_session.filter(|root| {
                thread_id.as_deref() != Some(root.as_str())
                    && session_id.as_deref() != Some(root.as_str())
            }) {
                parent_thread_id = Some(root);
                implicit_parent = true;
            }
        }
        for value in [
            header_identity(headers, "x-codex-turn-state")?,
            identity_value(flat.and_then(|v| v.get("x-codex-turn-state")))?,
            identity_value(canonical.and_then(|v| v.get("x-codex-turn-state")))?,
        ]
        .into_iter()
        .flatten()
        {
            opaque.push(turn_state_reference(
                &value,
                thread_id.as_deref(),
                turn_id.as_deref(),
            ));
        }
        collect_encrypted(body.get("input"), &mut opaque);
        let mut seen = std::collections::HashSet::new();
        opaque.retain(|reference| seen.insert((reference.kind, reference.digest.clone())));
        if portable_requested && opaque.len() > MAX_REQUEST_OPAQUE_REFS {
            return Err(ServiceError::new(413, "continuation_history_too_large", "Conversation input exceeds the per-request reference limit; existing history was preserved"));
        }

        let mut preferred_account_id = None;
        let mut expected_owner = None;
        let portable_requested = portable_requested
            && body
                .get("input")
                .and_then(Value::as_array)
                .is_some_and(|items| rebuild::replay_items(items));
        let mut portable_body = portable_requested;
        let automatic_input = portable_requested
            && rebuild::complete_input_available(
                &connection,
                caller,
                thread_id.as_deref(),
                headers,
                body,
            )?;
        let mut unregistered_blobs = std::collections::HashSet::new();
        // Server references determine continuation ownership. Body blobs retain
        // their observed provenance, but may be replayed as complete payloads.
        let mut server_refs = Vec::new();
        for reference in opaque.iter().filter(|reference| {
            reference.kind != "encrypted"
                && reference.kind != "parent_response"
                && reference.kind != "turn_state"
        }) {
            let found = automatic_history::lookup(
                &connection,
                caller,
                reference,
                thread_id.as_deref(),
                turn_id.as_deref(),
            )?;
            let Some((account, owner)) = found else {
                if forwarding {
                    continue;
                }
                return Err(unknown_state());
            };
            server_refs.push(reference.clone());
            if expected_owner
                .as_ref()
                .is_some_and(|expected| expected != &owner)
            {
                return Err(ServiceError::new(
                    409,
                    "mixed_upstream_state",
                    "Request contains state from different upstream owners",
                ));
            }
            expected_owner = Some(owner);
            preferred_account_id = Some(account);
        }
        let mut generation = rebuild::reference_generation(&connection, caller, &server_refs)?;
        // Closing the switch stops new migrations, not a generation's already
        // accepted history. A successful replay grants no rights to other callers.
        let accepted_scope = rebuild::accepted_scope(
            &connection,
            caller,
            thread_id.as_deref(),
            preferred_account_id.as_deref(),
            generation.as_deref(),
        )?;
        if preferred_account_id.is_none() {
            if let Some((account, owner, accepted_generation)) = &accepted_scope {
                preferred_account_id = Some(account.clone());
                expected_owner = Some(owner.clone());
                generation = Some(accepted_generation.clone());
            }
        }
        let mut detached_turn_states = Vec::new();
        for reference in opaque
            .iter()
            .filter(|reference| reference.kind == "turn_state")
        {
            // A complete input does not depend on an unregistered sticky route.
            // Known routes still validate caller, logical thread and turn.
            let found = automatic_history::lookup(
                &connection,
                caller,
                reference,
                thread_id.as_deref(),
                turn_id.as_deref(),
            )?;
            let Some((account, owner)) = found else {
                if automatic_input || (portable_requested && !server_refs.is_empty()) {
                    detached_turn_states.push(reference.clone());
                    continue;
                }
                if forwarding {
                    continue;
                }
                return Err(if portable_requested {
                    automatic_history::incomplete()
                } else {
                    unknown_state()
                });
            };
            if expected_owner
                .as_ref()
                .is_some_and(|expected| expected != &owner)
            {
                if accepted_scope.is_some() {
                    detached_turn_states.push(reference.clone());
                    continue;
                }
                return Err(ServiceError::new(
                    409,
                    "mixed_upstream_state",
                    "Routing token belongs to a different upstream owner",
                ));
            }
            if expected_owner.is_none() {
                preferred_account_id = Some(account);
                expected_owner = Some(owner);
            }
        }
        portable_body |= accepted_scope.is_some();
        let full_input = (portable_requested || accepted_scope.is_some())
            && !headers.contains_key("conversation_id")
            && rebuild::full_input(&connection, caller, thread_id.as_deref(), body)?;
        let mut detached_parent = false;
        for reference in opaque
            .iter()
            .filter(|reference| reference.kind == "parent_response")
        {
            let found = automatic_history::lookup(
                &connection,
                caller,
                reference,
                thread_id.as_deref(),
                turn_id.as_deref(),
            )?;
            let Some((account, owner)) = found else {
                if automatic_input {
                    detached_parent = true;
                    continue;
                }
                if forwarding {
                    continue;
                }
                return Err(if portable_requested {
                    automatic_history::incomplete()
                } else {
                    unknown_state()
                });
            };
            if expected_owner
                .as_ref()
                .is_some_and(|expected| expected != &owner)
            {
                if full_input {
                    detached_parent = true;
                    continue;
                }
                return Err(ServiceError::new(
                    409,
                    "mixed_upstream_state",
                    "Incremental history cannot detach a different owner's parent response",
                ));
            }
            if expected_owner.is_none() {
                expected_owner = Some(owner);
                preferred_account_id = Some(account);
                generation =
                    rebuild::reference_generation(&connection, caller, &[reference.clone()])?;
            }
        }
        for reference in opaque
            .iter()
            .filter(|reference| reference.kind == "encrypted")
        {
            let found = automatic_history::lookup(
                &connection,
                caller,
                reference,
                thread_id.as_deref(),
                turn_id.as_deref(),
            )?;
            let Some((account, owner)) = found else {
                if automatic_input || forwarding {
                    unregistered_blobs.insert(reference.digest.clone());
                    continue;
                }
                return Err(if portable_requested {
                    automatic_history::incomplete()
                } else {
                    unknown_state()
                });
            };
            let accepted = if let Some(scope) = &accepted_scope {
                rebuild::blob_accepted(&connection, caller, thread_id.as_deref(), reference, scope)?
            } else {
                false
            };
            if portable_requested || accepted || forwarding {
                portable_body |= portable_requested || accepted;
                continue;
            }
            if expected_owner
                .as_ref()
                .is_some_and(|expected| expected != &owner)
            {
                return Err(ServiceError::new(
                    409,
                    "mixed_upstream_state",
                    "Request contains state from different upstream owners",
                ));
            }
            expected_owner = Some(owner);
            preferred_account_id = Some(account);
        }
        if !portable_body {
            generation = rebuild::reference_generation(
                &connection,
                caller,
                if forwarding { &server_refs } else { &opaque },
            )?;
        } else if preferred_account_id.is_none() {
            if let Some((account, _, accepted_generation)) = accepted_scope {
                preferred_account_id = Some(account);
                generation = Some(accepted_generation);
            }
        }
        let state_account_id = preferred_account_id.clone();
        // Durable affinities retain handoff history, but do not bypass the host's
        // caller/model-scoped TTL routing cache or its user-controlled switch.
        // A generated or session-only ID is not proof of a child thread.
        let prediction = canonical.or(flat).is_some_and(thread_choice::is_prediction);
        let explicit_parent = parent_thread_id.as_deref().filter(|_| !implicit_parent);
        let origin = thread_choice::origin(explicit_parent, canonical.or(flat.filter(|_| prediction)));
        let thread_choice = if generated_session {
            None
        } else {
            thread_choice::for_request(&connection, caller, thread_id.as_deref(), origin.filter(|_| explicit_thread))?
        };
        Ok(RequestIdentity {
            thread_choice,
            prediction: thread_choice::prediction(&connection, caller, prediction, origin)?,
            session_id,
            thread_id,
            parent_thread_id,
            preferred_account_id,
            state_account_id,
            caller: caller.to_owned(),
            session_identity_mapping_enabled,
            generated_session,
            prompt_cache_session: None,
            forwarding,
            turn_id,
            opaque,
            canonical_metadata: canonical_value,
            generation,
            rebuild_enabled: false,
            rebuild_input: None,
            rebuild_parameters: None,
            rebuild_base_revision: None,
            rebuild_new_generation: false,
            portable_body,
            implicit_parent,
            detached_parent,
            detached_turn_states,
            unregistered_blobs,
        })
    }

    /// A fallback marker describes authorization, not a change of owner. Reuse
    /// existing opaque state only when this caller's evidence proves that the
    /// selected credential already owns it. This performs no publication.
    pub(crate) fn same_upstream_owner(
        &self,
        context: &RequestIdentity,
        account_id: &str,
        owner_id: &str,
    ) -> Result<bool, ServiceError> {
        if context.state_account_id.as_deref() != Some(account_id)
            || !context.unregistered_blobs.is_empty()
        {
            return Ok(false);
        }
        let reader = self.checkpoint_reader()?;
        let connection = reader.unchecked_transaction().map_err(storage)?;
        let scope = rebuild::accepted_scope(
            &connection, &context.caller, context.thread_id.as_deref(),
            Some(account_id), context.generation.as_deref(),
        )?;
        let accepted_here = scope.as_ref().is_some_and(|(account, owner, _)| {
            account == account_id && owner == owner_id
        });
        let mut proven = accepted_here;
        for reference in &context.opaque {
            if automatic_history::detached(context, reference) {
                continue;
            }
            let Some((account, owner)) = automatic_history::lookup(
                &connection, &context.caller, reference,
                context.thread_id.as_deref(), context.turn_id.as_deref(),
            )? else {
                return Ok(false);
            };
            if account == account_id && owner == owner_id {
                proven = true;
                continue;
            }
            if accepted_here && reference.kind == "encrypted"
                && rebuild::blob_accepted(
                    &connection, &context.caller, context.thread_id.as_deref(), reference,
                    scope.as_ref().expect("accepted scope checked"),
                )?
            {
                continue;
            }
            return Ok(false);
        }
        Ok(proven)
    }

    pub fn rewrite(
        &self,
        context: &RequestIdentity,
        account_id: &str,
        owner_id: &str,
        headers: &mut HeaderMap,
        body: &mut Value,
    ) -> Result<Binding, ServiceError> {
        if checked_identity(account_id)?.is_none() || checked_identity(owner_id)?.is_none() {
            return Err(invalid("An upstream account and stable owner are required"));
        }
        // The request and checkpoint input stay fixed throughout the transaction.
        // Validate them once before taking the shared publication lock.
        let complete_unregistered_history = context.portable_body
            && !context.forwarding
            && context.opaque.iter().any(|reference| {
                automatic_history::is_unregistered(context, reference)
            })
            && (automatic_history::complete_input(headers, body)
                || (context.rebuild_enabled
                    && context.rebuild_input.as_ref().is_some_and(|input| {
                        super::responses_custom_results::replayable(input)
                    })));
        let wait_started = std::time::Instant::now();
        let mut connection = self.connection.lock().map_err(storage)?;
        let lock_wait = wait_started.elapsed();
        if lock_wait >= Duration::from_secs(1) {
            tracing::warn!(target: "codex_api", elapsed_ms = lock_wait.as_millis() as u64,
                "[NativeAPI][slow_identity_rewrite_lock]");
        }
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;

        for reference in &context.opaque {
            let found = automatic_history::lookup(
                &transaction,
                &context.caller,
                reference,
                context.thread_id.as_deref(),
                context.turn_id.as_deref(),
            )?;
            if automatic_history::detached(context, reference) {
                continue;
            }
            let Some((_, owner)) = found else {
                // A missing local record is not an upstream rejection. The
                // lookup above still enforces isolation from other callers.
                if context.forwarding {
                    continue;
                }
                if complete_unregistered_history
                    && automatic_history::is_unregistered(context, reference)
                {
                    continue;
                }
                return Err(automatic_history::incomplete());
            };
            if owner != owner_id
                && !((context.portable_body || context.forwarding) && reference.kind == "encrypted")
                && !(context.detached_parent && reference.kind == "parent_response")
                && !(reference.kind == "turn_state"
                    && context
                        .detached_turn_states
                        .iter()
                        .any(|stale| stale.digest == reference.digest))
            {
                return Err(ServiceError::new(
                    409,
                    "upstream_state_owner_changed",
                    "Existing upstream state cannot be transferred to a different account owner",
                ));
            }
        }
        if context.session_identity_mapping_enabled && !body.is_object() {
            return Err(invalid("Responses body must be an object"));
        }
        // Commit both mappings and affinity before publishing any transformed request.
        // Stage only the small identity metadata fields rather than cloning a large
        // multi-megabyte conversation body while holding the identity mutex.
        let mut new_headers = headers.clone();
        let mut staged_body = {
            let mut map = serde_json::Map::new();
            if let Some(object) = body.as_object() {
                for key in ["prompt_cache_key", "client_metadata"] {
                    if let Some(value) = object.get(key) {
                        map.insert(key.to_owned(), value.clone());
                    }
                }
            }
            Value::Object(map)
        };
        if context.session_identity_mapping_enabled {
            supplement_identities(context, &mut new_headers, &mut staged_body)?;
        }
        if context.detached_parent {
            strip_parent_anchor(&mut new_headers, &mut staged_body)?;
        }
        if !context.detached_turn_states.is_empty() {
            strip_stale_turn_states(context, &mut new_headers, &mut staged_body)?;
        }
        let generation = rebuild::select_generation(&transaction, context, owner_id)?;
        let mapping_owner = rebuild::mapping_owner(owner_id, generation.as_ref());
        if context.session_identity_mapping_enabled {
            // An account retry can allocate a new history generation for each
            // stateless request. Its cache identifiers are scoped to the caller
            // and account owner, independent of that history generation.
            let cache_owner = if context.prompt_cache_session.is_some() {
                owner_id
            } else {
                &mapping_owner
            };
            rewrite_headers(
                &transaction,
                &context.caller,
                &mapping_owner,
                cache_owner,
                &mut new_headers,
            )?;
            rewrite_body(
                &transaction,
                &context.caller,
                &mapping_owner,
                cache_owner,
                &mut staged_body,
            )?;
        }
        // Passthrough retains related parent/window/cache references as well:
        // mapping those independently would break the client's original IDs.
        // Ownership validation, continuity and affinity remain active in both modes.
        let publish_affinity =
            rebuild::may_publish_affinity(&transaction, context, owner_id, generation.as_ref())?;
        for (kind, value) in [
            ("thread", context.thread_id.as_ref()),
            ("session", context.session_id.as_ref()),
        ] {
            if let Some(value) = value.filter(|_| {
                publish_affinity && (kind != "session" || context.parent_thread_id.is_none())
            }) {
                save_affinity(
                    &transaction,
                    &context.caller,
                    kind,
                    value,
                    account_id,
                    owner_id,
                )?;
            }
        }
        transaction.commit().map_err(storage)?;
        drop(connection);
        *headers = new_headers;
        if let (Some(target), Some(staged)) = (body.as_object_mut(), staged_body.as_object_mut()) {
            for key in ["prompt_cache_key", "client_metadata"] {
                if let Some(value) = staged.remove(key) {
                    target.insert(key.to_owned(), value);
                }
            }
        }
        let pending_input = (generation.is_none() && !context.unregistered_blobs.is_empty())
            .then(|| Arc::new(automatic_history::Admission::default()));
        Ok(Binding {
            caller: context.caller.clone(),
            session_identity_mapping_enabled: context.session_identity_mapping_enabled,
            account_id: account_id.to_owned(),
            owner_id: owner_id.to_owned(),
            session_id: context.session_id.clone(),
            thread_id: context.thread_id.clone(),
            turn_id: context.turn_id.clone(),
            parent_thread_id: context.parent_thread_id.clone(),
            portable_body: context.portable_body,
            input_blobs: context
                .opaque
                .iter()
                .filter(|reference| reference.kind == "encrypted")
                .cloned()
                .collect(),
            generation: generation.map(Arc::new),
            pending_input,
            partial_content_seen: Default::default(),
        })
    }

    pub fn observe_headers(
        &self,
        binding: &Binding,
        headers: &HeaderMap,
    ) -> Result<(), ServiceError> {
        let Some(value) = header_identity(headers, "x-codex-turn-state")? else {
            return Ok(());
        };
        self.record(
            binding,
            &[turn_state_reference(
                &value,
                binding.thread_id.as_deref(),
                binding.turn_id.as_deref(),
            )],
        )
    }

    pub fn observe_event(&self, binding: &Binding, event: &Value) -> Result<(), ServiceError> {
        self.observe_event_with_partial_history(binding, event, None)
    }

    pub(crate) fn observe_event_with_partial_history(
        &self,
        binding: &Binding,
        event: &Value,
        replay: Option<&Value>,
    ) -> Result<(), ServiceError> {
        binding.note_partial_content(event);
        rebuild::observe_output(binding, event)?;
        automatic_history::observe_output(binding, event)?;
        if event["type"] == "response.incomplete" {
            self.commit_partial_history(binding, event, replay)?;
        }
        if matches!(
            event.get("type").and_then(Value::as_str),
            Some(
                "error"
                    | "response.error"
                    | "response.failed"
                    | "response.incomplete"
                    | "response.cancelled"
            )
        ) || matches!(
            event
                .get("response")
                .unwrap_or(event)
                .get("status")
                .and_then(Value::as_str),
            Some("failed" | "incomplete" | "cancelled")
        ) {
            binding.abort_rebuild();
        }
        if matches!(
            event.get("type").and_then(Value::as_str),
            Some("error" | "response.error")
        ) || event.get("error").is_some_and(|error| !error.is_null())
            || event
                .pointer("/response/error")
                .is_some_and(|error| !error.is_null())
        {
            binding.abort_rebuild();
            return Ok(());
        }
        let completed = successful_response_event(event).map_err(|error| {
            // A malformed terminal must never activate a new history generation.
            binding.abort_rebuild();
            error
        })?;
        if !completed
            && matches!(
                event.get("type").and_then(Value::as_str),
                Some("response.completed" | "response.done")
            )
        {
            binding.abort_rebuild();
        }
        let mut references = Vec::new();
        match event.get("type").and_then(Value::as_str) {
            Some("response.metadata") => {
                if let Some(headers) = event.get("headers").and_then(Value::as_object) {
                    for (name, value) in headers {
                        if name.eq_ignore_ascii_case("x-codex-turn-state") {
                            if let Some(value) = identity_value(Some(value))? {
                                references.push(turn_state_reference(
                                    &value,
                                    binding.thread_id.as_deref(),
                                    binding.turn_id.as_deref(),
                                ));
                            }
                        }
                    }
                }
            }
            Some("response.output_item.done") => {
                if let Some(item) = event.get("item") {
                    collect_encrypted_item(item, &mut references);
                }
            }
            Some(
                "response.created"
                | "response.completed"
                | "response.done"
                | "response.incomplete"
                | "response.failed"
                | "response"
                | "",
            ) => {
                let response = event.get("response").unwrap_or(event);
                if let Some(value) = identity_value(response.get("id"))? {
                    references.push(digest("parent_response", &value));
                }
                // Only a completed response is a valid continuation checkpoint. The
                // active transport holds created response IDs needed for interrupts.
                if completed {
                    if let Some(value) = identity_value(response.get("id"))? {
                        references.push(digest("response", &value));
                    }
                }
                collect_encrypted(response.get("output"), &mut references);
            }
            None => {
                let response = event.get("response").unwrap_or(event);
                if response.get("id").is_none() || response.get("output").is_none() {
                    return Ok(());
                }
                if let Some(value) = identity_value(response.get("id"))? {
                    references.push(digest("parent_response", &value));
                }
                if completed {
                    if let Some(value) = identity_value(response.get("id"))? {
                        references.push(digest("response", &value));
                    }
                }
                collect_encrypted(response.get("output"), &mut references);
            }
            _ => return Ok(()),
        }
        self.record(binding, &references)?;
        if completed {
            self.commit_rebuild(binding, event)?;
            self.commit_automatic_input(binding, event)?;
        }

        Ok(())
    }

    fn record(&self, binding: &Binding, references: &[OpaqueRef]) -> Result<(), ServiceError> {
        if references.is_empty() {
            return Ok(());
        }
        let mut connection = self.connection.lock().map_err(storage)?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        let now = timestamp();
        // Routing expiry never erases server-observed ownership evidence.
        // Re-observation must still reject a different account for server resources.
        for reference in references {
            let existing: Option<(String, String)> = transaction
                .query_row(
                    "SELECT account,owner FROM native_opaque_v1 WHERE caller=?1 AND kind=?2 AND digest=?3",
                    params![binding.caller, reference.kind, reference.digest],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(storage)?;
            if reference.kind == "encrypted"
                && binding.portable_body
                && (existing.is_some()
                    || binding
                        .input_blobs
                        .iter()
                        .any(|blob| blob.digest == reference.digest))
            {
                // A successful upstream can echo a carried blob. Its original
                // provenance remains immutable; it is not a new server resource.
                continue;
            }
            binding.check_observed_owner(existing.as_ref(), "record", reference.kind)?;
            transaction.execute(
                "INSERT INTO native_opaque_v1(caller,kind,digest,account,owner,session,thread,turn,expires)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(caller,kind,digest) DO UPDATE SET expires=MAX(native_opaque_v1.expires,excluded.expires)",
                params![binding.caller, reference.kind, reference.digest, binding.account_id, binding.owner_id, binding.session_id, binding.thread_id, binding.turn_id, if reference.kind == "turn_state" { now + OPAQUE_TTL_SECONDS } else { 0 }],
            ).map_err(storage)?;
            if let Some(generation) = binding
                .generation
                .as_ref()
                .filter(|_| reference.kind != "encrypted" || !binding.portable_body)
            {
                transaction.execute("INSERT OR IGNORE INTO native_rebuild_refs_v1(caller,kind,digest,generation) VALUES(?1,?2,?3,?4)", params![binding.caller,reference.kind,reference.digest,generation.id]).map_err(storage)?;
            }
        }
        transaction.commit().map_err(storage)
    }
}

fn successful_response_event(event: &Value) -> Result<bool, ServiceError> {
    if !matches!(
        event.get("type").and_then(Value::as_str),
        None | Some("" | "response" | "response.done" | "response.completed")
    ) {
        return Ok(false);
    }
    let response = event.get("response").unwrap_or(event);
    if response.get("status").and_then(Value::as_str) != Some("completed")
        || response.get("error").is_some_and(|error| !error.is_null())
        || event.get("error").is_some_and(|error| !error.is_null())
    {
        return Ok(false);
    }
    Ok(identity_value(response.get("id"))?.is_some_and(|id| !id.trim().is_empty()))
}

fn validate_opaque(
    connection: &Connection,
    caller: &str,
    reference: &OpaqueRef,
    thread: Option<&str>,
    turn: Option<&str>,
) -> Result<(String, String), ServiceError> {
    automatic_history::lookup(connection, caller, reference, thread, turn)?
        .ok_or_else(unknown_state)
}

fn unknown_state() -> ServiceError {
    ServiceError::new(409, "unknown_upstream_state", "This continuation belongs to an unknown or expired upstream session; start a new conversation in this service")
}

fn supplement_identities(
    context: &RequestIdentity,
    headers: &mut HeaderMap,
    body: &mut Value,
) -> Result<(), ServiceError> {
    // Session-Id may deliberately contain a cache alias (ephemeral forks and
    // internal requests). Thread-Id and x-client-request-id are projections of
    // the logical thread, however, and must never retain stale header values.
    if header_identity(headers, "session-id")?.is_none() {
        set_identity_header(
            headers,
            "session-id",
            context.prompt_cache_session.as_deref().or(context.session_id.as_deref()),
        )?;
    }
    // Forward only the canonical spelling through the caller/owner mapping;
    // never leave the original alias alongside the isolated upstream identity.
    headers.remove("session_id");
    for (name, value) in [
        ("thread-id", context.thread_id.as_deref()),
        ("x-client-request-id", context.thread_id.as_deref()),
    ] {
        set_identity_header(headers, name, value)?;
    }
    let object = body
        .as_object_mut()
        .ok_or_else(|| invalid("Responses body must be an object"))?;
    let flat = object
        .entry("client_metadata")
        .or_insert_with(|| Value::Object(Default::default()));
    if flat.is_null() {
        *flat = Value::Object(Default::default());
    }
    let flat = flat
        .as_object_mut()
        .ok_or_else(|| invalid("Client metadata must be an object"))?;
    for (name, value) in [
        ("session_id", context.session_id.as_ref()),
        ("thread_id", context.thread_id.as_ref()),
    ] {
        if let Some(value) = value {
            flat.insert(name.to_owned(), Value::String(value.clone()));
        }
    }
    if let Some(canonical) = &context.canonical_metadata {
        // Official client_metadata and compatibility headers are projections of
        // the canonical body snapshot, not independent identity sources. Memory
        // requests intentionally omit thread/window identity from that snapshot,
        // while retaining the flat transport fields; do not fill the omissions.
        for (source, target) in [
            ("turn_id", "turn_id"),
            ("parent_turn_id", "parent_turn_id"),
            ("root_turn_id", "root_turn_id"),
            ("parent_thread_id", "x-codex-parent-thread-id"),
        ] {
            match identity_value(canonical.get(source))? {
                Some(value) => {
                    flat.insert(target.to_owned(), Value::String(value));
                }
                None => {
                    flat.remove(target);
                }
            }
        }
        set_identity_header(
            headers,
            "x-codex-parent-thread-id",
            identity_value(canonical.get("parent_thread_id"))?.as_deref(),
        )?;
        if canonical.get("request_kind").and_then(Value::as_str) != Some("memory") {
            let window = identity_value(canonical.get("window_id"))?;
            match &window {
                Some(value) => {
                    flat.insert("x-codex-window-id".to_owned(), Value::String(value.clone()));
                }
                None => {
                    flat.remove("x-codex-window-id");
                }
            }
            set_identity_header(headers, "x-codex-window-id", window.as_deref())?;
        }
        if flat.contains_key("x-codex-turn-metadata") {
            flat.insert(
                "x-codex-turn-metadata".to_owned(),
                Value::String(serde_json::to_string(canonical).map_err(storage)?),
            );
        }
        if headers.contains_key("x-codex-turn-metadata") {
            let mut compatibility = canonical.clone();
            compatibility
                .as_object_mut()
                .unwrap()
                .remove("tool_namespaces_info");
            headers.insert(
                "x-codex-turn-metadata",
                HeaderValue::from_str(&ascii_json(&compatibility)?)
                    .map_err(|_| invalid("Invalid turn metadata header"))?,
            );
        }
    }
    Ok(())
}

fn set_identity_header(
    headers: &mut HeaderMap,
    name: &'static str,
    value: Option<&str>,
) -> Result<(), ServiceError> {
    if let Some(value) = value {
        headers.insert(
            name,
            HeaderValue::from_str(value).map_err(|_| invalid("Invalid identity header"))?,
        );
    } else {
        headers.remove(name);
    }
    Ok(())
}

fn ascii_json(value: &Value) -> Result<String, ServiceError> {
    let serialized = serde_json::to_string(value).map_err(storage)?;
    let mut result = String::with_capacity(serialized.len());
    for character in serialized.chars() {
        if character.is_ascii() {
            result.push(character);
        } else {
            for code_unit in character.encode_utf16(&mut [0; 2]) {
                use std::fmt::Write;
                write!(&mut result, "\\u{code_unit:04x}").map_err(storage)?;
            }
        }
    }
    Ok(result)
}

fn map_identity(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    original: &str,
) -> Result<String, ServiceError> {
    if checked_identity(original)?.is_none() {
        return Ok(original.to_owned());
    }
    if let Some(mapped) = transaction
        .query_row(
            "SELECT mapped FROM native_identity_v1 WHERE caller=?1 AND owner=?2 AND original=?3",
            params![caller, owner, original],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage)?
    {
        return Ok(mapped);
    }
    let mapped = uuid::Uuid::now_v7().to_string();
    transaction
        .execute(
            "INSERT INTO native_identity_v1(caller,owner,original,mapped) VALUES(?1,?2,?3,?4)",
            params![caller, owner, original, mapped],
        )
        .map_err(storage)?;
    Ok(mapped)
}

fn map_window(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    value: &str,
) -> Result<String, ServiceError> {
    if let Some((thread, number)) = value.rsplit_once(':') {
        if !thread.is_empty()
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Ok(format!(
                "{}:{number}",
                map_identity(transaction, caller, owner, thread)?
            ));
        }
    }
    map_identity(transaction, caller, owner, value)
}

fn strip_stale_turn_states(
    context: &RequestIdentity,
    headers: &mut HeaderMap,
    body: &mut Value,
) -> Result<(), ServiceError> {
    let stale = |value: Option<&Value>| -> Result<bool, ServiceError> {
        Ok(identity_value(value)?.is_some_and(|value| {
            let reference = turn_state_reference(
                &value,
                context.thread_id.as_deref(),
                context.turn_id.as_deref(),
            );
            context
                .detached_turn_states
                .iter()
                .any(|stale| stale.digest == reference.digest)
        }))
    };
    if let Some(value) = header_identity(headers, "x-codex-turn-state")? {
        if stale(Some(&Value::String(value)))? {
            headers.remove("x-codex-turn-state");
        }
    }
    if let Some(metadata) = body
        .get_mut("client_metadata")
        .and_then(Value::as_object_mut)
    {
        if stale(metadata.get("x-codex-turn-state"))? {
            metadata.remove("x-codex-turn-state");
        }
        if let Some(raw) = metadata
            .get("x-codex-turn-metadata")
            .and_then(Value::as_str)
        {
            let mut canonical = parse_metadata(raw)?;
            if stale(canonical.get("x-codex-turn-state"))? {
                canonical
                    .as_object_mut()
                    .unwrap()
                    .remove("x-codex-turn-state");
            }
            metadata.insert(
                "x-codex-turn-metadata".into(),
                Value::String(ascii_json(&canonical)?),
            );
        }
    }
    if let Some(raw) = headers.get("x-codex-turn-metadata") {
        let mut canonical = parse_metadata(raw.to_str().map_err(storage)?)?;
        if stale(canonical.get("x-codex-turn-state"))? {
            canonical
                .as_object_mut()
                .unwrap()
                .remove("x-codex-turn-state");
        }
        headers.insert(
            "x-codex-turn-metadata",
            HeaderValue::from_str(&ascii_json(&canonical)?).map_err(storage)?,
        );
    }
    Ok(())
}

fn strip_parent_anchor(headers: &mut HeaderMap, body: &mut Value) -> Result<(), ServiceError> {
    if let Some(metadata) = body
        .get_mut("client_metadata")
        .and_then(Value::as_object_mut)
    {
        metadata.remove("parent_response_id");
        if let Some(raw) = metadata
            .get("x-codex-turn-metadata")
            .and_then(Value::as_str)
        {
            let mut canonical = parse_metadata(raw)?;
            canonical
                .as_object_mut()
                .unwrap()
                .remove("parent_response_id");
            metadata.insert(
                "x-codex-turn-metadata".into(),
                Value::String(ascii_json(&canonical)?),
            );
        }
    }
    if let Some(raw) = headers.get("x-codex-turn-metadata") {
        let mut canonical = parse_metadata(raw.to_str().map_err(storage)?)?;
        canonical
            .as_object_mut()
            .unwrap()
            .remove("parent_response_id");
        headers.insert(
            "x-codex-turn-metadata",
            HeaderValue::from_str(&ascii_json(&canonical)?).map_err(storage)?,
        );
    }
    Ok(())
}

fn parent_mapping_owner(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    parent: &str,
) -> Result<String, ServiceError> {
    let stable_owner = owner.split(":native-generation:").next().unwrap_or(owner);
    let active: Option<(String, String)> = transaction
        .query_row(
            "SELECT owner,generation FROM native_rebuild_active_v1 WHERE caller=?1 AND thread=?2",
            params![caller, parent],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    Ok(
        match active.filter(|(parent_owner, _)| parent_owner == stable_owner) {
            Some((_, generation)) if !generation.is_empty() => {
                format!("{stable_owner}:native-generation:{generation}")
            }
            _ => stable_owner.to_owned(),
        },
    )
}

fn map_field(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    object: &mut Value,
    key: &str,
    window: bool,
) -> Result<(), ServiceError> {
    if let Some(original) = identity_value(object.get(key))? {
        let parent_owner;
        let owner = if matches!(
            key,
            "parent_thread_id" | "x-codex-parent-thread-id" | "forked_from_thread_id"
        ) {
            parent_owner = parent_mapping_owner(transaction, caller, owner, &original)?;
            parent_owner.as_str()
        } else {
            owner
        };
        let mapped = if window {
            map_window(transaction, caller, owner, &original)?
        } else {
            map_identity(transaction, caller, owner, &original)?
        };
        object[key] = Value::String(mapped);
    }
    Ok(())
}

fn rewrite_canonical(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    metadata: &mut Value,
) -> Result<(), ServiceError> {
    for key in [
        "session_id",
        "thread_id",
        "turn_id",
        "parent_thread_id",
        "forked_from_thread_id",
        "parent_turn_id",
        "root_turn_id",
        "context_window_id",
        "first_window_id",
        "previous_window_id",
        "prompt_cache_key",
    ] {
        map_field(transaction, caller, owner, metadata, key, false)?;
    }
    map_field(transaction, caller, owner, metadata, "window_id", true)
}

fn rewrite_headers(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    cache_owner: &str,
    headers: &mut HeaderMap,
) -> Result<(), ServiceError> {
    for name in [
        "session-id",
        "thread-id",
        "x-client-request-id",
        "x-codex-parent-thread-id",
        "conversation_id",
        "x-codex-window-id",
    ] {
        if let Some(original) = header_identity(headers, name)? {
            let parent_owner;
            let owner = if name == "x-codex-parent-thread-id" {
                parent_owner = parent_mapping_owner(transaction, caller, owner, &original)?;
                parent_owner.as_str()
            } else if name == "session-id" {
                cache_owner
            } else {
                owner
            };
            let mapped = if name == "x-codex-window-id" {
                map_window(transaction, caller, owner, &original)?
            } else {
                map_identity(transaction, caller, owner, &original)?
            };
            headers.insert(
                name,
                HeaderValue::from_str(&mapped)
                    .map_err(|_| invalid("Invalid mapped identity header"))?,
            );
        }
    }
    if let Some(raw) = headers.get("x-codex-turn-metadata") {
        let mut metadata = parse_metadata(
            raw.to_str()
                .map_err(|_| invalid("Invalid turn metadata header"))?,
        )?;
        rewrite_canonical(transaction, caller, owner, &mut metadata)?;
        let raw = ascii_json(&metadata)?;
        headers.insert(
            "x-codex-turn-metadata",
            HeaderValue::from_str(&raw)
                .map_err(|_| invalid("Invalid mapped turn metadata header"))?,
        );
    }
    Ok(())
}

fn rewrite_body(
    transaction: &Transaction<'_>,
    caller: &str,
    owner: &str,
    cache_owner: &str,
    body: &mut Value,
) -> Result<(), ServiceError> {
    map_field(transaction, caller, cache_owner, body, "prompt_cache_key", false)?;
    if let Some(metadata) = body.get_mut("client_metadata") {
        for key in [
            "session_id",
            "thread_id",
            "turn_id",
            "parent_turn_id",
            "root_turn_id",
            "x-codex-parent-thread-id",
        ] {
            map_field(transaction, caller, owner, metadata, key, false)?;
        }
        map_field(
            transaction,
            caller,
            owner,
            metadata,
            "x-codex-window-id",
            true,
        )?;
        if let Some(raw) = metadata.get("x-codex-turn-metadata") {
            let mut canonical = parse_metadata(
                raw.as_str()
                    .ok_or_else(|| invalid("Turn metadata must be a JSON string"))?,
            )?;
            rewrite_canonical(transaction, caller, owner, &mut canonical)?;
            metadata["x-codex-turn-metadata"] =
                Value::String(serde_json::to_string(&canonical).map_err(storage)?);
        }
    }
    Ok(())
}

fn save_affinity(
    transaction: &Transaction<'_>,
    caller: &str,
    kind: &str,
    original: &str,
    account: &str,
    owner: &str,
) -> Result<(), ServiceError> {
    transaction.execute(
        "INSERT INTO native_affinity_v1(caller,kind,original,account,owner) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(caller,kind,original) DO UPDATE SET account=excluded.account, owner=excluded.owner",
        params![caller, kind, original, account, owner],
    ).map_err(storage)?;
    Ok(())
}

#[cfg(test)]
#[test]
fn observation_shares_history_until_a_retry_repairs_it() {
    use serde_json::json;

    let body = json!({"input": [
        {"type": "message", "role": "user", "content": "hello"},
        {"type": "reasoning", "encrypted_content": "test-cipher"}
    ]});
    let error = json!({"error": {
        "code": "invalid_encrypted_content", "param": "input[1].encrypted_content"
    }});
    let repair = super::encrypted_reasoning::Repair::rejected(&body, &error).unwrap();
    let original = Binding {
        caller: "caller".into(),
        session_identity_mapping_enabled: true,
        account_id: "account".into(),
        owner_id: "owner".into(),
        session_id: None,
        thread_id: None,
        turn_id: None,
        parent_thread_id: None,
        portable_body: false,
        input_blobs: vec![],
        generation: Some(Arc::new(rebuild::Generation {
            id: "generation".into(),
            base_revision: 1,
            activate: true,
            input: body["input"].as_array().cloned(),
            parameters: Some(json!({"instructions": "test"})),
            output: Default::default(),
            cancelled: Default::default(),
        })),
        pending_input: None,
        partial_content_seen: Default::default(),
    };
    let mut retry = original.clone();
    assert!(!original.needs_partial_history_plan());
    let mut incomplete = original.clone();
    Arc::make_mut(incomplete.generation.as_mut().unwrap()).input = None;
    assert!(incomplete.needs_partial_history_plan());
    let mut missing_parameters = original.clone();
    Arc::make_mut(missing_parameters.generation.as_mut().unwrap()).parameters = None;
    assert!(missing_parameters.needs_partial_history_plan());
    assert!(!original.steering_scope().needs_partial_history_plan());
    let before = original.generation.as_ref().unwrap();
    assert!(Arc::ptr_eq(before, retry.generation.as_ref().unwrap()));

    retry.repair_rejected_reasoning(&repair);
    let after = retry.generation.as_ref().unwrap();
    assert_eq!(before.input.as_ref().unwrap(), body["input"].as_array().unwrap());
    assert_eq!(after.input.as_ref().unwrap(), &[body["input"][0].clone()]);
    assert_eq!(before.parameters, after.parameters);
    assert!(Arc::ptr_eq(&before.output, &after.output));
    retry.abort_rebuild();
    assert!(before.cancelled.load(Ordering::Acquire));
    assert!(original.steering_scope().generation.is_none());
}

#[cfg(test)]
mod implicit_parent_tests {
    use super::*;
    use serde_json::json;

    fn affinity_rows(path: &std::path::Path, caller: &str) -> Vec<(String, String, String)> {
        let conn = Connection::open(path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT kind, original, account FROM native_affinity_v1
                 WHERE caller=?1 ORDER BY kind, original",
            )
            .unwrap();
        stmt.query_map([caller], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn serial_child_with_distinct_header_session_infers_implicit_parent_without_polluting_parent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let root = uuid::Uuid::new_v4().to_string();
        let child = uuid::Uuid::new_v4().to_string();

        // Seed parent session/thread affinity on account-a.
        let mut parent_headers = HeaderMap::new();
        parent_headers.insert("session-id", root.parse().unwrap());
        parent_headers.insert("thread-id", root.parse().unwrap());
        let mut parent_body = json!({
            "model": "gpt-5",
            "input": [{"role": "user", "content": "parent"}],
            "client_metadata": {
                "session_id": root,
                "thread_id": root,
                "x-codex-turn-metadata": json!({"session_id": root, "thread_id": root}).to_string()
            }
        });
        let parent_ctx = store
            .inspect_for_forwarding("caller", &parent_headers, &parent_body, true)
            .unwrap();
        assert_eq!(parent_ctx.parent_thread_id, None);
        assert!(!parent_ctx.implicit_parent);
        store
            .rewrite(&parent_ctx, "account-a", "owner-a", &mut parent_headers, &mut parent_body)
            .unwrap();

        // Seed manual pin and rebuild row on parent to confirm implicit parent stays soft.
        {
            let mut db = Connection::open(&path).unwrap();
            thread_choice::set(&mut db, "caller", &root, 0, Some("account-a")).unwrap();
            db.execute(
                "INSERT INTO native_rebuild_active_v1(caller,thread,account,owner,generation,revision)
                 VALUES('caller',?1,'account-a','owner-a','gen-parent',1)",
                [&root],
            )
            .unwrap();
        }

        for (header_name, empty_canonical) in [
            ("session-id", false),
            ("Session-Id", false),
            ("session_id", false),
            ("session_id", true),
        ] {
            let child_id = uuid::Uuid::new_v4().to_string();
            let mut child_headers = HeaderMap::new();
            child_headers.insert(
                axum::http::header::HeaderName::from_bytes(header_name.as_bytes()).unwrap(),
                root.parse().unwrap(),
            );
            child_headers.insert("thread-id", child_id.parse().unwrap());
            let canonical_json = if empty_canonical {
                json!({"request_kind": "memory"})
            } else {
                json!({"session_id": child_id, "thread_id": child_id})
            };
            let mut child_body = json!({
                "model": "gpt-5",
                "input": [{"role": "user", "content": "serial child"}],
                "client_metadata": {
                    "session_id": child_id,
                    "thread_id": child_id,
                    "x-codex-turn-metadata": canonical_json.to_string()
                }
            });
            let mut ctx = store
                .inspect_for_forwarding("caller", &child_headers, &child_body, true)
                .unwrap();
            assert_eq!(ctx.session_id.as_deref(), Some(child_id.as_str()));
            assert_eq!(ctx.thread_id.as_deref(), Some(child_id.as_str()));
            assert_eq!(ctx.parent_thread_id.as_deref(), Some(root.as_str()));
            assert!(ctx.implicit_parent);
            assert!(ctx.thread_choice.is_none());

            // Implicit parent stays soft under protect_unrebuildable and still allows plain rebuild.
            store.protect_unrebuildable(&mut ctx).unwrap();
            assert_eq!(ctx.state_account_id, None);
            assert_eq!(ctx.preferred_account_id, None);
            let plan = store
                .configure_rebuild(&mut ctx, &child_headers, &child_body, true)
                .unwrap();
            assert!(plan.is_some());

            // Rewriting child on overflow account-b defers thread affinity until
            // completion (activate = true), never overwrites parent's session
            // affinity, and never fabricates x-codex-parent-thread-id on the wire.
            let binding = store
                .rewrite(&ctx, "account-b", "owner-b", &mut child_headers, &mut child_body)
                .unwrap();
            assert!(!child_headers.contains_key("x-codex-parent-thread-id"));
            assert_eq!(binding.generation.as_ref().map(|g| g.activate), Some(true));
            let before_complete = affinity_rows(&path, "caller");
            assert!(!before_complete.iter().any(|(_, orig, _)| orig == &child_id));
            store
                .observe_event(
                    &binding,
                    &json!({
                        "type": "response.completed",
                        "response": {
                            "id": format!("resp-{child_id}"),
                            "status": "completed",
                            "output": []
                        }
                    }),
                )
                .unwrap();
            let rows = affinity_rows(&path, "caller");
            assert!(rows.contains(&("session".into(), root.clone(), "account-a".into())));
            assert!(rows.contains(&("thread".into(), root.clone(), "account-a".into())));
            assert!(rows.contains(&("thread".into(), child_id.clone(), "account-b".into())));
            assert!(!rows.iter().any(|(kind, orig, _)| kind == "session" && orig == &child_id));
        }

        // Same-owner implicit child must not inherit the parent's rebuild generation.
        let same_owner_child = uuid::Uuid::new_v4().to_string();
        let mut same_owner_headers = HeaderMap::new();
        same_owner_headers.insert("session-id", root.parse().unwrap());
        same_owner_headers.insert("thread-id", same_owner_child.parse().unwrap());
        let mut same_owner_body = json!({
            "model": "gpt-5",
            "input": [{"role": "user", "content": "same owner serial child"}],
            "client_metadata": {
                "session_id": same_owner_child,
                "thread_id": same_owner_child,
                "x-codex-turn-metadata": json!({
                    "session_id": same_owner_child,
                    "thread_id": same_owner_child
                }).to_string()
            }
        });
        let mut same_ctx = store
            .inspect_for_forwarding("caller", &same_owner_headers, &same_owner_body, true)
            .unwrap();
        assert!(same_ctx.implicit_parent);
        assert!(store
            .configure_rebuild(&mut same_ctx, &same_owner_headers, &same_owner_body, true)
            .unwrap()
            .is_some());
        let same_binding = store
            .rewrite(&same_ctx, "account-a", "owner-a", &mut same_owner_headers, &mut same_owner_body)
            .unwrap();
        assert_eq!(
            same_binding.generation.as_ref().map(|g| g.id.as_str()),
            Some("")
        );

        // Empty canonical `session-id` header falls back to underscore `session_id` header.
        let mut fallback_headers = HeaderMap::new();
        fallback_headers.insert("session-id", "".parse().unwrap());
        fallback_headers.insert("session_id", root.parse().unwrap());
        fallback_headers.insert("thread-id", child.parse().unwrap());
        let fallback_body = json!({
            "model": "gpt-5",
            "input": [{"role": "user", "content": "legacy fallback"}],
            "client_metadata": {"session_id": child, "thread_id": child}
        });
        let ctx = store
            .inspect_for_forwarding("caller", &fallback_headers, &fallback_body, true)
            .unwrap();
        assert_eq!(ctx.parent_thread_id.as_deref(), Some(root.as_str()));
        assert!(ctx.implicit_parent);
    }

    #[test]
    fn independent_sessions_and_explicit_parents_keep_existing_identity_behavior() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let root = uuid::Uuid::new_v4().to_string();
        let explicit = uuid::Uuid::new_v4().to_string();
        let child = uuid::Uuid::new_v4().to_string();
        {
            let mut db = Connection::open(&path).unwrap();
            thread_choice::set(&mut db, "caller", &explicit, 0, Some("account-x")).unwrap();
        }

        // 1. No session header.
        let body = json!({
            "model": "gpt-5",
            "input": [],
            "client_metadata": {"session_id": child, "thread_id": child}
        });
        let ctx = store.inspect_for_forwarding("caller", &HeaderMap::new(), &body, true).unwrap();
        assert_eq!(ctx.parent_thread_id, None);
        assert!(!ctx.implicit_parent);

        // 2. Header session equals resolved thread/session.
        let mut same_headers = HeaderMap::new();
        same_headers.insert("session-id", child.parse().unwrap());
        same_headers.insert("thread-id", child.parse().unwrap());
        let ctx = store.inspect_for_forwarding("caller", &same_headers, &body, true).unwrap();
        assert_eq!(ctx.parent_thread_id, None);
        assert!(!ctx.implicit_parent);

        // 3. Header session provides resolved session_id (legacy alias, no client_metadata.session_id).
        let mut alias_headers = HeaderMap::new();
        alias_headers.insert("session-id", root.parse().unwrap());
        alias_headers.insert("thread-id", child.parse().unwrap());
        let alias_body = json!({"model": "gpt-5", "input": []});
        let ctx = store.inspect_for_forwarding("caller", &alias_headers, &alias_body, true).unwrap();
        assert_eq!(ctx.session_id.as_deref(), Some(root.as_str()));
        assert_eq!(ctx.thread_id.as_deref(), Some(child.as_str()));
        assert_eq!(ctx.parent_thread_id, None);
        assert!(!ctx.implicit_parent);

        // 4. Explicit parent_thread_id in canonical metadata wins over header session-id.
        let mut explicit_headers = HeaderMap::new();
        explicit_headers.insert("session-id", root.parse().unwrap());
        explicit_headers.insert("thread-id", child.parse().unwrap());
        let explicit_body = json!({
            "model": "gpt-5",
            "input": [],
            "client_metadata": {
                "session_id": child,
                "thread_id": child,
                "x-codex-turn-metadata": json!({
                    "session_id": child,
                    "thread_id": child,
                    "parent_thread_id": explicit
                }).to_string()
            }
        });
        let ctx = store.inspect_for_forwarding("caller", &explicit_headers, &explicit_body, true).unwrap();
        assert_eq!(ctx.parent_thread_id.as_deref(), Some(explicit.as_str()));
        assert!(!ctx.implicit_parent);
        assert!(ctx.thread_choice.is_some());

        // 5. Explicit x-codex-parent-thread-id header wins when canonical metadata is absent.
        explicit_headers.insert("x-codex-parent-thread-id", explicit.parse().unwrap());
        let ctx = store.inspect_for_forwarding("caller", &explicit_headers, &body, true).unwrap();
        assert_eq!(ctx.parent_thread_id.as_deref(), Some(explicit.as_str()));
        assert!(!ctx.implicit_parent);
        assert!(ctx.thread_choice.is_some());
    }
}

#[test]
fn owner_conflicts_distinguish_reference_and_partial_writes_without_exposing_ids() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let store = IdentityStore::open(dir.path().join("identity.sqlite")).unwrap();
    let binding = Binding {
        caller: "private-caller".into(),
        session_identity_mapping_enabled: true,
        account_id: "private-account".into(),
        owner_id: "private-owner".into(),
        session_id: Some("private-session".into()),
        thread_id: Some("private-thread".into()),
        turn_id: None,
        parent_thread_id: None,
        portable_body: false,
        input_blobs: vec![],
        generation: None,
        pending_input: None,
        partial_content_seen: Default::default(),
    };
    let created = json!({"type":"response.created","response":{"id":"private-response"}});
    store.observe_event(&binding, &created).unwrap();
    store.observe_event(&binding, &created).unwrap();
    let headers = HeaderMap::from_iter([(
        axum::http::header::HeaderName::from_static("x-codex-turn-state"),
        axum::http::HeaderValue::from_static("private-turn"),
    )]);
    store.observe_headers(&binding, &headers).unwrap();
    let check = |error: ServiceError, stage: &str, kind: &str, mismatch: &str| {
        assert_eq!(error.status, 409);
        assert_eq!(error.code, "upstream_state_owner_conflict");
        assert!(error.message.contains("new conversation"), "{}", error.message);
        assert!(error.message.contains(&format!("stage={stage}")));
        assert!(error.message.contains(&format!("kind={kind}")));
        assert!(error.message.contains(&format!("mismatch={mismatch}")));
        assert!(!error.message.contains("private-"));
    };
    let mut changed = binding.clone();
    changed.owner_id = "private-other-owner".into();
    check(store.observe_headers(&changed, &headers).unwrap_err(), "record", "turn_state", "owner");
    changed.account_id = "private-other-account".into();
    check(store.observe_event(&changed, &created).unwrap_err(), "record", "parent_response", "both");
    changed.owner_id.clone_from(&binding.owner_id);
    changed.generation = Some(Arc::new(rebuild::Generation {
        id: "private-generation".into(),
        base_revision: 0,
        activate: true,
        input: Some(vec![json!({"type":"message","role":"user","content":"private-text"})]),
        parameters: Some(json!({})),
        output: Default::default(),
        cancelled: Default::default(),
    }));
    let incomplete = json!({"type":"response.incomplete","response":{
        "status":"incomplete","id":"private-response","output":[]
    }});
    check(store.observe_event(&changed, &incomplete).unwrap_err(), "partial_history", "parent_response", "account");
    // Conflicting writes must leave the actual owner's records intact.
    store.observe_headers(&binding, &headers).unwrap();
    store.observe_event(&binding, &created).unwrap();
    let independent = Binding { caller: "private-other-caller".into(), ..changed };
    store.observe_headers(&independent, &headers).unwrap();
}
