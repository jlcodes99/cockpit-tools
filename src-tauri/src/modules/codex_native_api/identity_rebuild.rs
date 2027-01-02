//! Complete wire-history checkpoints with a bounded hot cache. Blob provenance stays immutable.
use super::*;
use std::collections::{HashMap, HashSet};

#[path = "identity_checkpoint.rs"]
pub(crate) mod checkpoint_store;

// Checkpoints keep reusable settings, but a prior turn's forced tool choice
// must not force another call when the current request leaves the choice open.
pub(in crate::modules::codex_native_api) fn inherited_parameter(
    key: &str,
    mut value: Value,
) -> Value {
    if key != "tool_choice" {
        return value;
    }
    if value["type"] == "allowed_tools" {
        if value["mode"] == "required" {
            value["mode"] = Value::String("auto".into());
        }
        return value;
    }
    if value == "required" || value.is_object() {
        return Value::String("auto".into());
    }
    value
}

pub(in crate::modules::codex_native_api) fn checkpoint_parameters(
    body: &Value,
) -> serde_json::Map<String, Value> {
    [
        "instructions",
        "tools",
        "tool_choice",
        "parallel_tool_calls",
        "text",
        "reasoning",
    ]
    .into_iter()
    .filter_map(|key| {
        body.get(key)
            .filter(|value| !value.is_null())
            .map(|value| (key.to_owned(), value.clone()))
    })
    .collect()
}

const MAX_CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CACHE_BYTES: i64 = 64 * 1024 * 1024;
const MAX_CHECKPOINTS: i64 = 128;

#[derive(Clone, Debug)]
pub(super) struct Generation {
    pub id: String,
    pub base_revision: i64,
    pub activate: bool,
    pub input: Option<Vec<Value>>,
    pub parameters: Option<Value>,
    pub output: Arc<std::sync::Mutex<std::collections::BTreeMap<u64, String>>>,
    pub cancelled: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub headers: HeaderMap,
    pub body: Value,
    pub base_revision: i64,
    // A replay-only custom result merge must not replace accepted source history.
    // This also maps every merged item's original ID to its ordered result group.
    pub source_input: Option<Arc<Vec<Value>>>,
}

pub(super) fn initialize(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS native_rebuild_active_v1 (
           caller TEXT NOT NULL, thread TEXT NOT NULL, account TEXT NOT NULL,
           owner TEXT NOT NULL, generation TEXT NOT NULL, revision INTEGER NOT NULL,
           PRIMARY KEY(caller,thread));
         CREATE TABLE IF NOT EXISTS native_rebuild_refs_v1 (
           caller TEXT NOT NULL, kind TEXT NOT NULL, digest TEXT NOT NULL,
           generation TEXT NOT NULL, PRIMARY KEY(caller,kind,digest));
         CREATE TABLE IF NOT EXISTS native_rebuild_checkpoints_v1 (
           caller TEXT NOT NULL, response TEXT NOT NULL, thread TEXT NOT NULL,
           account TEXT NOT NULL, generation TEXT NOT NULL, transcript TEXT NOT NULL,
           bytes INTEGER NOT NULL, created INTEGER NOT NULL, parameters TEXT,
           PRIMARY KEY(caller,response));
         CREATE TABLE IF NOT EXISTS native_rebuild_blobs_v1 (
           caller TEXT NOT NULL, thread TEXT NOT NULL, generation TEXT NOT NULL,
           digest TEXT NOT NULL, account TEXT NOT NULL, owner TEXT NOT NULL,
           PRIMARY KEY(caller,thread,generation,digest));
         CREATE TABLE IF NOT EXISTS native_rebuild_portable_v1 (
           caller TEXT NOT NULL, thread TEXT NOT NULL, generation TEXT NOT NULL,
           account TEXT NOT NULL, owner TEXT NOT NULL,
           PRIMARY KEY(caller,thread,generation));",
    )?;
    let has_parameters = connection
        .prepare("PRAGMA table_info(native_rebuild_checkpoints_v1)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .any(|name| name == "parameters");
    if !has_parameters {
        connection.execute(
            "ALTER TABLE native_rebuild_checkpoints_v1 ADD COLUMN parameters TEXT",
            [],
        )?;
    }
    checkpoint_store::initialize(connection)
}

pub(super) fn reference_generation(
    connection: &Connection,
    caller: &str,
    refs: &[OpaqueRef],
) -> Result<Option<String>, ServiceError> {
    let mut generation = None;
    for reference in refs {
        // Sticky routing tokens can be reissued; they are not conversation IDs.
        if reference.kind == "turn_state" {
            continue;
        }
        let current = connection.query_row(
            "SELECT generation FROM native_rebuild_refs_v1 WHERE caller=?1 AND kind=?2 AND digest=?3",
            params![caller,reference.kind,reference.digest], |row| row.get::<_,String>(0),
        ).optional().map_err(storage)?.unwrap_or_default();
        if generation
            .as_ref()
            .is_some_and(|expected| expected != &current)
        {
            return Err(ServiceError::new(
                409,
                "mixed_upstream_generation",
                "Request contains state from different upstream conversations",
            ));
        }
        generation = Some(current);
    }
    Ok(generation)
}

fn active(
    connection: &Connection,
    caller: &str,
    thread: &str,
) -> Result<Option<(String, String, i64)>, ServiceError> {
    connection.query_row(
        "SELECT owner,generation,revision FROM native_rebuild_active_v1 WHERE caller=?1 AND thread=?2",
        params![caller,thread], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
    ).optional().map_err(storage)
}

/// A completed generation may retain accepted input when rebuilding is disabled.
pub(super) fn accepted_scope(
    connection: &Connection,
    caller: &str,
    thread: Option<&str>,
    account: Option<&str>,
    generation: Option<&str>,
) -> Result<Option<(String, String, String)>, ServiceError> {
    let Some(thread) = thread else {
        return Ok(None);
    };
    if let (Some(account), Some(generation)) = (account, generation) {
        return Ok(connection.query_row("SELECT account,owner,generation FROM native_rebuild_portable_v1 WHERE caller=?1 AND thread=?2 AND account=?3 AND generation=?4",params![caller,thread,account,generation],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional().map_err(storage)?);
    }
    connection.query_row("SELECT a.account,a.owner,a.generation FROM native_rebuild_active_v1 a WHERE a.caller=?1 AND a.thread=?2 AND EXISTS(SELECT 1 FROM native_rebuild_portable_v1 b WHERE b.caller=a.caller AND b.thread=a.thread AND b.account=a.account AND b.owner=a.owner AND b.generation=a.generation) AND (?3 IS NULL OR a.account=?3)",params![caller,thread,account],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional().map_err(storage)
}
pub(super) fn full_input(
    connection: &Connection,
    caller: &str,
    thread: Option<&str>,
    body: &Value,
) -> Result<bool, ServiceError> {
    let Some(input) = body.get("input").and_then(Value::as_array) else {
        return Ok(false);
    };
    if !replay_items(input)
        || body.get("conversation").is_some_and(|v| !v.is_null())
        || body.get("conversation_id").is_some_and(|v| !v.is_null())
    {
        return Ok(false);
    }
    let Some(previous) = body.get("previous_response_id").and_then(Value::as_str) else {
        return Ok(true);
    };
    let Some(previous) = checkpoint_store::transcript(connection, caller, thread, previous)? else {
        return Ok(false);
    };
    Ok(matches_checkpoint_prefix(&previous, input))
}

pub(super) fn blob_accepted(
    connection: &Connection,
    caller: &str,
    thread: Option<&str>,
    reference: &OpaqueRef,
    scope: &(String, String, String),
) -> Result<bool, ServiceError> {
    Ok(connection.query_row("SELECT 1 FROM native_rebuild_blobs_v1 WHERE caller=?1 AND thread=?2 AND generation=?3 AND digest=?4 AND account=?5 AND owner=?6",params![caller,thread,scope.2,reference.digest,scope.0,scope.1],|_|Ok(())).optional().map_err(storage)?.is_some())
}

/// Confirm that every cross-owner encrypted blob carried in `opaque` was already
/// accepted by `owner` under `thread`'s active `generation`. Blobs owned by
/// `owner` or unregistered in `native_opaque_v1` do not constitute a cross-owner
/// origin change.
pub(super) fn encrypted_blobs_accepted_by_thread(
    connection: &Connection,
    caller: &str,
    thread: &str,
    generation: &str,
    owner: &str,
    opaque: &[OpaqueRef],
) -> Result<bool, ServiceError> {
    for reference in opaque.iter().filter(|r| r.kind == "encrypted") {
        let old: Option<String> = connection
            .query_row(
                "SELECT owner FROM native_opaque_v1 WHERE caller=?1 AND kind=?2 AND digest=?3",
                params![caller, reference.kind, reference.digest],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        if old.is_some_and(|old| old != owner) {
            let accepted = connection
                .query_row(
                    "SELECT 1 FROM native_rebuild_blobs_v1 WHERE caller=?1 AND thread=?2 AND generation=?3 AND digest=?4 AND owner=?5",
                    params![caller, thread, generation, reference.digest, owner],
                    |_| Ok(()),
                )
                .optional()
                .map_err(storage)?
                .is_some();
            if !accepted {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn select_generation(
    transaction: &Transaction<'_>,
    context: &RequestIdentity,
    owner: &str,
) -> Result<Option<Generation>, ServiceError> {
    let Some(thread) = context.thread_id.as_deref() else {
        return Ok(None);
    };
    let existing = active(transaction, &context.caller, thread)?;
    if let Some(generation) = &context.generation {
        return Ok(Some(Generation {
            id: generation.clone(),
            base_revision: 0,
            activate: false,
            input: context.rebuild_input.clone(),
            parameters: context.rebuild_parameters.clone(),
            output: Default::default(),
            cancelled: Default::default(),
        }));
    }
    if let Some((old_owner, generation, revision)) = existing
        .as_ref()
        .filter(|(old_owner, _, _)| old_owner == owner && !context.rebuild_new_generation)
    {
        let _ = old_owner;
        return Ok(Some(Generation {
            id: generation.clone(),
            base_revision: *revision,
            activate: false,
            input: context.rebuild_input.clone(),
            parameters: context.rebuild_parameters.clone(),
            output: Default::default(),
            cancelled: Default::default(),
        }));
    }
    if !context.rebuild_enabled {
        return Ok(None);
    }
    let inherited_parent = if !context.rebuild_new_generation {
        if let Some(parent) = context.parent_thread_id.as_deref() {
            active(transaction, &context.caller, parent)?
                .filter(|(parent_owner, _, _)| parent_owner == owner)
                .map(|(_, generation, _)| (parent, generation))
        } else {
            None
        }
    } else {
        None
    };
    let mut changed_origin = false;
    if context.portable_body {
        changed_origin = match inherited_parent.as_ref() {
            Some((parent, parent_generation)) => !encrypted_blobs_accepted_by_thread(
                transaction,
                &context.caller,
                parent,
                parent_generation,
                owner,
                &context.opaque,
            )?,
            None => {
                let mut foreign = false;
                for reference in context.opaque.iter().filter(|r| r.kind == "encrypted") {
                    let old: Option<String> = transaction
                        .query_row(
                            "SELECT owner FROM native_opaque_v1 WHERE caller=?1 AND kind=?2 AND digest=?3",
                            params![context.caller, reference.kind, reference.digest],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(storage)?;
                    foreign |= old.is_some_and(|old| old != owner);
                }
                foreign
            }
        };
    }
    let old_affinity: Option<String> = transaction.query_row("SELECT owner FROM native_affinity_v1 WHERE caller=?1 AND kind='thread' AND original=?2",params![context.caller,thread],|row|row.get(0)).optional().map_err(storage)?;
    let changed_origin = changed_origin || old_affinity.is_some_and(|old| old != owner);
    // A same-account child may inherit its parent's completed mapping namespace.
    if let Some((_, generation)) = inherited_parent.filter(|_| !changed_origin) {
        return Ok(Some(Generation {
            id: generation,
            base_revision: 0,
            activate: true,
            input: context.rebuild_input.clone(),
            parameters: context.rebuild_parameters.clone(),
            output: Default::default(),
            cancelled: Default::default(),
        }));
    }
    Ok(Some(Generation {
        id: if existing.is_none() && !context.rebuild_new_generation && !changed_origin {
            String::new()
        } else {
            uuid::Uuid::now_v7().to_string()
        },
        base_revision: context
            .rebuild_base_revision
            .unwrap_or_else(|| existing.map_or(0, |(_, _, revision)| revision)),
        activate: true,
        input: context.rebuild_input.clone(),
        parameters: context.rebuild_parameters.clone(),
        output: Default::default(),
        cancelled: Default::default(),
    }))
}

pub(super) fn mapping_owner(owner: &str, generation: Option<&Generation>) -> String {
    match generation.filter(|g| !g.id.is_empty()) {
        Some(g) => format!("{owner}:native-generation:{}", g.id),
        None => owner.to_owned(),
    }
}

pub(super) fn observe_output(binding: &Binding, event: &Value) -> Result<(), ServiceError> {
    let Some(generation) = binding
        .generation
        .as_ref()
        .filter(|generation| generation.input.is_some())
    else {
        return Ok(());
    };
    if event["type"] != "response.output_item.done" {
        return Ok(());
    }
    let mut output = generation.output.lock().map_err(storage)?;
    let index = event
        .get("output_index")
        .and_then(Value::as_u64)
        .filter(|index| *index < 4096)
        .unwrap_or(u64::MAX);
    let digest = event
        .get("item")
        .map(|item| format!("{:x}", Sha256::digest(item.to_string().as_bytes())))
        .unwrap_or_default();
    if output
        .get(&index)
        .is_some_and(|previous| previous != &digest)
    {
        // Every delivered item must agree with the terminal transcript; do not
        // let a later duplicate overwrite evidence already seen by the client.
        binding.abort_rebuild();
    } else {
        output.insert(index, digest);
    }
    Ok(())
}

pub(super) fn may_publish_affinity(
    connection: &Connection,
    context: &RequestIdentity,
    owner: &str,
    generation: Option<&Generation>,
) -> Result<bool, ServiceError> {
    let Some(generation) = generation else {
        // Binding an unverified continuation is not proof that its upstream
        // accepted it. An unsent candidate must not leave a new routing pin.
        return Ok(!context.requires_forwarding_account_pin());
    };
    if generation.activate {
        return Ok(false);
    }
    let Some(thread) = context.thread_id.as_deref() else {
        return Ok(true);
    };
    Ok(active(connection, &context.caller, thread)?.is_none_or(
        |(active_owner, active_generation, _)| {
            active_owner == owner && active_generation == generation.id
        },
    ))
}

/// Only explicit plaintext representations are accepted. Summaries never decrypt reasoning.
fn plain_items(items: &[Value]) -> bool {
    items.iter().all(|item| {
        if !item.is_object() || has_opaque_or_attachment(item) {
            return false;
        }
        match item.get("type").and_then(Value::as_str) {
            Some("message") | None => {
                matches!(
                    item.get("role").and_then(Value::as_str),
                    Some("user" | "assistant" | "developer" | "system")
                ) && item.get("content").is_some_and(|content| {
                    content.is_string()
                        || content.as_array().is_some_and(|parts| {
                            parts.iter().all(|part| {
                                matches!(
                                    part.get("type").and_then(Value::as_str),
                                    Some("input_text" | "output_text" | "text" | "refusal")
                                ) && part
                                    .get(if part["type"] == "refusal" {
                                        "refusal"
                                    } else {
                                        "text"
                                    })
                                    .is_some_and(Value::is_string)
                            })
                        })
                })
            }
            Some("function_call") => {
                let communication = item
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| {
                        matches!(
                            name,
                            "spawn_agent"
                                | "send_message"
                                | "followup_task"
                                | "collaboration.spawn_agent"
                                | "collaboration.send_message"
                                | "collaboration.followup_task"
                        )
                    });
                let explicit_plaintext = item
                    .get("encrypted_function_args")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty);
                item.get("arguments")
                    .and_then(Value::as_str)
                    .is_some_and(|arguments| serde_json::from_str::<Value>(arguments).is_ok())
                    && (!communication || explicit_plaintext)
                    && super::agent_communication::encrypted_message(item).is_none()
            }
            Some("function_call_output") => item.get("output").is_some_and(Value::is_string),
            Some("additional_tools") => {
                item["role"] == "developer"
                    && item
                        .get("tools")
                        .and_then(Value::as_array)
                        .is_some_and(|tools| tools.iter().all(Value::is_object))
            }
            _ => false,
        }
    })
}

fn opaque_field(key: &str, value: &Value) -> bool {
    (matches!(key, "encrypted_content" | "file_id" | "asset_pointer" | "signature")
        && !value.is_null())
        || (key == "encrypted_function_args"
            && !value.is_null()
            && value.as_array().is_none_or(|args| !args.is_empty()))
        || has_opaque_or_attachment(value)
}

fn has_opaque_or_attachment(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.iter().any(|(key, value)| opaque_field(key, value)),
        Value::Array(array) => array.iter().any(has_opaque_or_attachment),
        _ => false,
    }
}

// A parameter schema describes future arguments; its property names are not
// resource handles. Only executable tool/configuration values are checked.
fn resource_handles(value: &Value, inherited_definition: bool) -> bool {
    match value {
        Value::Object(object) => {
            let definition = inherited_definition
                || matches!(
                    object.get("type").and_then(Value::as_str),
                    Some("function" | "custom")
                )
                || (object.get("type").is_none()
                    && object.get("name").is_some_and(Value::is_string)
                    && (object.contains_key("parameters") || object.contains_key("input_schema")));
            object.iter().any(|(key, value)| {
                if definition && matches!(key.as_str(), "parameters" | "input_schema" | "schema") {
                    return false;
                }
                (matches!(
                    key.as_str(),
                    "file_id" | "file_ids" | "vector_store_ids" | "container_id" | "asset_pointer"
                ) && !value.is_null())
                    || (key == "container" && value.is_string() && value != "auto")
                    || resource_handles(value, definition)
            })
        }
        Value::Array(array) => array
            .iter()
            .any(|value| resource_handles(value, inherited_definition)),
        _ => false,
    }
}
pub(in crate::modules::codex_native_api) fn replay_tools(tools: Option<&Value>) -> bool {
    tools.is_none_or(|tools| !resource_handles(tools, false))
}

// Completed MCP records already contain their results. They are history,
// never a request to run a tool or approve an operation on the new account.
fn portable_mcp_record(item: &Value) -> bool {
    let present = |value: &Value| value.as_str().is_some_and(|s| !s.trim().is_empty());
    // A definition can legitimately describe a parameter called file_id.
    // Inspect the actual arguments, never interpret schema names as handles.
    let portable_fields = |record: &Value, definition: &str| {
        record.as_object().is_some_and(|fields| fields.iter().all(|(key, value)| {
            key == definition || value.is_null()
                || (!matches!(key.as_str(), "authorization" | "headers" | "access_token" | "api_key")
                    && !opaque_field(key, value))
        }))
    };
    if !present(&item["server_label"]) || !item["error"].is_null()
        || !item["approval_request_id"].is_null() || !item["approval_id"].is_null()
    {
        return false;
    }
    match item["type"].as_str() {
        Some("mcp_list_tools") => (item["status"].is_null() || item["status"] == "completed")
            && portable_fields(item, "tools")
            && item["tools"].as_array().is_some_and(|tools| tools.iter().all(|tool| {
                present(&tool["name"]) && tool["input_schema"].is_object()
                    && portable_fields(tool, "input_schema")
            })),
        Some("mcp_call") => item["status"] == "completed" && present(&item["name"])
            && portable_fields(item, "arguments")
            && item["output"].is_string()
            && item["arguments"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok())
                .is_some_and(|args| args.is_object() && !resource_handles(&args, false)),
        _ => false,
    }
}

/// Validate a self-contained wire representation without decrypting or dropping
/// content. Server-only item references and nonportable attachment handles decline.
pub(in crate::modules::codex_native_api) fn replay_items(items: &[Value]) -> bool {
    fn parts(value: &Value, agent: bool) -> bool {
        value.as_array().is_some_and(|parts| {
            parts.iter().all(|part| match part["type"].as_str() {
                Some("input_text" | "output_text" | "text") => part["text"].is_string(),
                Some("refusal") if !agent => part["refusal"].is_string(),
                Some("encrypted_content") => part["encrypted_content"]
                    .as_str()
                    .is_some_and(|v| !v.is_empty()),
                Some("input_image") if !agent => part["image_url"].is_string(),
                Some("input_audio") if !agent => part["audio_url"].is_string(),
                _ => false,
            })
        })
    }
    let completed_calls: HashSet<_> = items
        .iter()
        .filter(|item| item["type"] == "function_call_output")
        .filter_map(|item| item["call_id"].as_str())
        .collect();
    items.iter().all(|item| {
        if !item.is_object() || resource_handles(item, false) {
            return false;
        }
        if item
            .get("encrypted_content")
            .is_some_and(|v| !v.is_null() && !v.is_string())
        {
            return false;
        }
        if item.get("encrypted_function_args").is_some_and(|v| {
            !v.is_null() && v.as_array().is_none_or(|v| !v.iter().all(Value::is_string))
        }) {
            return false;
        }
        match item["type"].as_str() {
            Some("message") | None => {
                matches!(
                    item["role"].as_str(),
                    Some("user" | "assistant" | "developer" | "system")
                ) && (item["content"].is_string() || parts(&item["content"], false))
            }
            Some("agent_message") => {
                item["author"].is_string()
                    && item["recipient"].is_string()
                    && parts(&item["content"], true)
            }
            Some("reasoning") => {
                item["encrypted_content"]
                    .as_str()
                    .is_some_and(|v| !v.is_empty())
                    || item["summary"].is_array()
                    || item["content"].is_array()
            }
            Some("compaction" | "compaction_summary" | "context_compaction") => item
                ["encrypted_content"]
                .as_str()
                .is_some_and(|v| !v.is_empty()),
            Some("function_call") => {
                // A matching client result establishes historical completion,
                // including argument parsing errors. Without that evidence,
                // retain the strict check used to publish new output safely.
                item["name"].is_string()
                    && item["arguments"].as_str().is_some_and(|arguments| {
                        item["call_id"]
                            .as_str()
                            .is_some_and(|id| completed_calls.contains(id))
                            || serde_json::from_str::<Value>(arguments).is_ok()
                    })
            }
            Some("custom_tool_call") => item["name"].is_string() && item["input"].is_string(),
            Some("function_call_output" | "custom_tool_call_output") => {
                item["output"].is_string() || parts(&item["output"], false)
            }
            Some("additional_tools" | "tool_search_output") => item["tools"]
                .as_array()
                .is_some_and(|v| v.iter().all(Value::is_object)),
            Some("local_shell_call") => item["action"].is_object(),
            Some("tool_search_call") => item.get("arguments").is_some(),
            Some("mcp_list_tools" | "mcp_call") => portable_mcp_record(item),
            Some("web_search_call") => item["action"].is_object(),
            Some("image_generation_call") => item["result"].is_string(),
            Some("configuration_update") => item["reasoning"].is_object(),
            Some("compaction_trigger") => true,
            _ => false,
        }
    })
}

pub(in crate::modules::codex_native_api) fn paired_tools(items: &[Value]) -> bool {
    paired_tool_items(items)
}

pub(in crate::modules::codex_native_api) fn paired_tool_items<'a>(
    items: impl IntoIterator<Item = &'a Value>,
) -> bool {
    let mut pending = HashMap::new();
    let mut seen = HashSet::new();
    for item in items {
        match item.get("type").and_then(Value::as_str) {
            Some(kind @ ("function_call" | "custom_tool_call" | "local_shell_call")) => {
                let Some(id) = item.get("call_id").and_then(Value::as_str) else {
                    return false;
                };
                if !seen.insert(id) {
                    return false;
                }
                // Official LocalShellCall returns FunctionCallOutput, including
                // the synthetic "aborted" result inserted by the client.
                let output = if kind == "custom_tool_call" {
                    "custom_tool_call_output"
                } else {
                    "function_call_output"
                };
                pending.insert(id, output);
            }
            Some(kind @ ("function_call_output" | "custom_tool_call_output")) => {
                if super::super::responses_host_results::is_standalone(item) {
                    continue;
                }
                let Some(id) = item.get("call_id").and_then(Value::as_str) else {
                    return false;
                };
                if pending.remove(id) != Some(kind) {
                    return false;
                }
            }
            _ => {}
        }
    }
    pending.is_empty()
}

/// Compare against an authenticated caller/thread checkpoint, never arbitrary
/// client history. Some clients omit an empty plaintext marker on replay. Only
/// that direction is equivalent, and only for the otherwise identical call.
/// Keep the input and opaque-reference validation unchanged.
fn matches_checkpoint_prefix(previous: &[Value], incoming: &[Value]) -> bool {
    incoming.len() >= previous.len()
        && previous.iter().zip(incoming).all(|(saved, replayed)| {
            let (Some(saved), Some(replayed)) = (saved.as_object(), replayed.as_object()) else {
                return false;
            };
            let mut saved = saved.clone();
            let mut replayed = replayed.clone();
            saved.remove("id");
            replayed.remove("id");
            if saved == replayed {
                return true;
            }
            let omitted_plaintext_marker = saved.get("type").and_then(Value::as_str)
                == Some("function_call")
                && saved.get("namespace").and_then(Value::as_str) == Some("collaboration")
                && matches!(
                    saved.get("name").and_then(Value::as_str),
                    Some("spawn_agent" | "send_message" | "followup_task")
                )
                && saved
                    .get("call_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.trim().is_empty())
                && saved
                    .get("encrypted_function_args")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                && !replayed.contains_key("encrypted_function_args");
            if !omitted_plaintext_marker {
                return false;
            }
            saved.remove("encrypted_function_args");
            saved == replayed
        })
}

pub(super) fn merge_checkpoint(previous: Vec<Value>, incoming: &[Value]) -> Option<Vec<Value>> {
    if !previous.iter().chain(incoming).all(Value::is_object) {
        return None;
    }
    if matches_checkpoint_prefix(&previous, incoming) {
        return Some(incoming.to_vec());
    }
    // Incremental input may only finish pending tools or append a fresh user turn.
    // Assistant/reasoning/tool-call items could be truncated or diverged full history, not a delta.
    if incoming.iter().any(|item| {
        item.get("role").and_then(Value::as_str) == Some("assistant")
            || matches!(
                item.get("type").and_then(Value::as_str),
                Some(
                    "function_call"
                        | "custom_tool_call"
                        | "local_shell_call"
                        | "reasoning"
                        | "compaction"
                        | "web_search_call"
                        | "tool_search_call"
                        | "mcp_call"
                        | "computer_call"
                        | "image_generation_call"
                        | "code_interpreter_call"
                )
            )
    }) {
        return None;
    }
    // Overlapping results require proof that the new item is an exec
    // notification for an already completed call, not another tool result.
    let existing_outputs: HashSet<(&str, &str)> = previous
        .iter()
        .filter_map(|item| {
            let kind = item.get("type").and_then(Value::as_str)?;
            if !matches!(kind, "function_call_output" | "custom_tool_call_output") {
                return None;
            }
            let call_id = item.get("call_id").and_then(Value::as_str)?;
            Some((kind, call_id))
        })
        .collect();
    let overlapping: Vec<usize> = incoming
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let kind = item.get("type").and_then(Value::as_str)?;
            let call_id = item.get("call_id").and_then(Value::as_str)?;
            existing_outputs
                .contains(&(kind, call_id))
                .then_some(previous.len() + index)
        })
        .collect();
    let mut complete = previous;
    complete.extend_from_slice(incoming);
    if !overlapping.is_empty() {
        let notifications =
            super::super::responses_custom_results::exec_notification_indices(&complete);
        if !overlapping.iter().all(|index| notifications.contains(index)) {
            return None;
        }
    }
    Some(complete)
}

#[cfg(test)]
mod merge_checkpoint_tests {
    use super::super::super::responses_custom_results::replay;
    use super::merge_checkpoint;
    use serde_json::json;

    #[test]
    fn durable_checkpoint_replay_preserves_interleaved_late_exec_notifications() {
        let previous = vec![
            json!({"type":"custom_tool_call","call_id":"exec-1","name":"exec","input":"fixture","status":"completed"}),
            json!({"type":"custom_tool_call_output","call_id":"exec-1","output":"initial result"}),
            json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"subtask completed"}]}),
            json!({"type":"function_call","call_id":"other","name":"fixture","arguments":"{}"}),
        ];
        let incoming = [
            json!({"type":"function_call_output","call_id":"other","output":"another result"}),
            json!({"type":"custom_tool_call_output","call_id":"exec-1","name":"exec","output":"late completion","id":"ctco_00000000-0000-4000-8000-000000000001"}),
            json!({"type":"message","role":"user","content":[{"type":"input_text","text":"continue"}]}),
        ];
        let mut expected = previous.clone();
        expected.extend_from_slice(&incoming);
        assert_eq!(merge_checkpoint(previous, &incoming), Some(expected));
    }

    #[test]
    fn durable_checkpoint_replay_still_rejects_overlapping_ordinary_or_unproven_results() {
        let old_id = "ctco_00000000-0000-4000-8000-000000000001";
        let previous = vec![
            json!({"type":"custom_tool_call","call_id":"exec-1","name":"exec","input":"fixture","status":"completed"}),
            json!({"type":"custom_tool_call_output","call_id":"exec-1","output":"initial result","id":old_id}),
            json!({"type":"function_call","call_id":"other","name":"fixture","arguments":"{}"}),
            json!({"type":"function_call_output","call_id":"other","output":"another result"}),
        ];
        for result in [
            json!({"type":"custom_tool_call_output","call_id":"exec-1","output":"second ordinary result"}),
            json!({"type":"custom_tool_call_output","call_id":"exec-1","name":"exec","output":"notice with an existing ID","id":old_id}),
            json!({"type":"custom_tool_call_output","call_id":"exec-1","name":"exec","output":[{"type":"input_text","text":"not a notice"}]}),
            json!({"type":"function_call_output","call_id":"other","output":"second ordinary result"}),
        ] {
            assert!(merge_checkpoint(previous.clone(), &[result]).is_none());
        }
    }

    #[test]
    fn plugin_history_requires_finished_inline_results_without_approval_or_owner_handles() {
        let mut tools = json!({"type":"mcp_list_tools","server_label":"design",
            "tools":[{"name":"read","input_schema":{"properties":{"file_id":{"type":"string"}}}}]});
        assert!(super::replay_items(&[tools.clone()]));
        tools["tools"][0]["signature"] = json!("opaque");
        assert!(!super::replay_items(&[tools]));
        let completed = json!({"type":"mcp_call","name":"read","server_label":"design",
            "arguments":"{}", "output":"ok", "status":"completed"});
        for (key, value) in [
            ("approval_request_id", json!("approval")),
            ("authorization", json!("fixture")),
            ("headers", json!({"Authorization":"fixture"})),
            ("signature", json!("opaque")),
            ("status", json!("in_progress")),
            ("arguments", json!(r#"{"file_id":"uploaded"}"#)),
            ("output", json!(null)),
            ("error", json!("interrupted")),
            ("type", json!("mcp_approval_request")),
        ] {
            let mut item = completed.clone();
            item[key] = value;
            assert!(!super::replay_items(&[item]), "{key}");
        }
    }

    #[test]
    fn orca_mail_preserves_replay_and_does_not_mask_unpaired_calls() {
        let mail = json!({"type":"function_call_output","namespace":"agent","name":"orca_mail",
            "output":"Synthetic worker status"});
        let call = json!({"type":"function_call","call_id":"real","name":"fixture","arguments":"{}"});
        let result = json!({"type":"function_call_output","call_id":"real","output":"done"});
        let history = [mail.clone(), call.clone(), result.clone(), mail.clone()];
        assert_eq!(replay(&history).as_deref(), Some(history.as_slice()));
        assert!(replay(&[call, mail.clone()]).is_none());
        assert!(replay(&[mail.clone(), result]).is_none());
        let mut unpaired = mail;
        unpaired["call_id"] = json!("missing");
        assert!(replay(&[unpaired]).is_none());
    }

    #[test]
    fn scheduled_heartbeat_without_call_id_is_replayable() {
        let heartbeat = json!({
            "type": "function_call_output",
            "namespace": "agent",
            "name": "automation_run",
            "output": "<heartbeat><instructions>probe</instructions></heartbeat>"
        });
        let call =
            json!({"type":"function_call","call_id":"real","name":"fixture","arguments":"{}"});
        let result = json!({"type":"function_call_output","call_id":"real","output":"done"});
        let history = [
            heartbeat.clone(),
            call.clone(),
            result.clone(),
            heartbeat.clone(),
        ];
        assert_eq!(replay(&history).as_deref(), Some(history.as_slice()));
        assert!(replay(&[call, heartbeat.clone()]).is_none());
        assert!(replay(&[heartbeat.clone(), result]).is_none());

        let header_scheduled = json!({
            "type": "function_call_output",
            "namespace": "agent",
            "name": "automation_run",
            "output": "Automation: Daily check\nAutomation ID: 3d7a478a-21cc-4a51-b605-15db9b6f0a17\n\nRun check."
        });
        assert_eq!(
            replay(&[header_scheduled.clone()]).as_deref(),
            Some([header_scheduled].as_slice())
        );

        let mut ordinary = heartbeat.clone();
        ordinary["output"] = json!("ordinary result");
        assert!(replay(&[ordinary]).is_none());
        let mut unpaired = heartbeat;
        unpaired["call_id"] = json!("missing");
        assert!(replay(&[unpaired]).is_none());
    }
}

pub(super) fn complete_input_available(
    connection: &Connection,
    caller: &str,
    thread: Option<&str>,
    headers: &HeaderMap,
    body: &Value,
) -> Result<bool, ServiceError> {
    if automatic_history::complete_input(headers, body) {
        return Ok(true);
    }
    if headers.contains_key("conversation_id")
        || ["conversation", "conversation_id"]
            .iter()
            .any(|key| body.get(key).is_some_and(|v| !v.is_null()))
        || !replay_tools(body.get("tools"))
    {
        return Ok(false);
    }
    let (Some(previous), Some(input)) = (
        body.get("previous_response_id").and_then(Value::as_str),
        body.get("input").and_then(Value::as_array),
    ) else {
        return Ok(false);
    };
    let Some(transcript) = checkpoint_store::transcript(connection, caller, thread, previous)?
        .and_then(|previous| merge_checkpoint(previous, input))
    else {
        return Ok(false);
    };
    Ok(super::super::responses_custom_results::replayable(&transcript))
}

impl IdentityStore {
    /// An omitted input is a valid first turn with instructions/tools only.
    /// Admit its empty history only inside opt-in capability replacement.
    pub(crate) fn normalize_capability_input(
        &self,
        context: &mut RequestIdentity,
        headers: &HeaderMap,
        body: &mut Value,
    ) -> Result<(), ServiceError> {
        self.normalize_http_input(context, headers, body)?;
        if body.get("input").is_none_or(Value::is_null) {
            body["input"] = serde_json::json!([]);
        }
        if body["input"].as_array().is_some_and(Vec::is_empty)
            && context.opaque.is_empty()
            && !headers.contains_key("conversation_id")
            && !headers.contains_key("x-codex-turn-state")
            && ["previous_response_id", "conversation", "conversation_id"]
                .iter()
                .all(|key| body.get(key).is_none_or(Value::is_null))
            && replay_tools(body.get("tools"))
        {
            context.portable_body = true;
        }
        Ok(())
    }

    /// Normalize only an OAuth HTTP request (or a planning-only copy), before
    /// checkpoint capture. Keep the logical identities generated by inspection
    /// when a generic SDK supplied no explicit session/thread metadata.
    pub(crate) fn normalize_http_input(
        &self,
        context: &mut RequestIdentity,
        headers: &HeaderMap,
        body: &mut Value,
    ) -> Result<bool, ServiceError> {
        let input = match body.get("input") {
            Some(Value::String(text)) => serde_json::json!([
                {"type":"message","role":"user","content":[{"type":"input_text","text":text}]}
            ]),
            None | Some(Value::Null)
                if body.get("previous_response_id").and_then(Value::as_str)
                    .is_some_and(|previous| !previous.trim().is_empty()) =>
            {
                // The checkpoint provides all input for a continuation with no delta.
                Value::Array(Vec::new())
            }
            _ => return Ok(false),
        };
        body["input"] = input;
        let mut probe_headers = headers.clone();
        let mut probe = body.clone();
        supplement_identities(context, &mut probe_headers, &mut probe)?;
        let mapping_enabled = context.session_identity_mapping_enabled;
        *context = if context.forwarding {
            self.inspect_for_forwarding(&context.caller, &probe_headers, &probe, true)?
        } else {
            self.inspect_for_rebuild(&context.caller, &probe_headers, &probe)?
        };
        context.session_identity_mapping_enabled = mapping_enabled;
        Ok(true)
    }

    /// ChatGPT's HTTP endpoint cannot resolve previous_response_id. Reconstruct
    /// the complete request from this caller's authenticated checkpoint before
    /// sending, even when the selected account has not changed. The checkpoint
    /// parameter manifest supplies only omitted fields; explicit null/empty
    /// values remain authoritative. This does not relax cross-account planning.
    pub(crate) fn expand_http_previous(
        &self,
        context: &mut RequestIdentity,
        headers: &HeaderMap,
        body: &Value,
        parameter_source: &Value,
    ) -> Result<Plan, ServiceError> {
        let incomplete = || {
            ServiceError::new(
            409,
            "continuation_history_incomplete",
            "Previous response history is unavailable for HTTP continuation; resend the complete conversation input; existing history was preserved",
        )
        };
        let previous = body
            .get("previous_response_id")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(incomplete)?;
        let checkpoint = {
            let connection = self.checkpoint_reader()?;
            checkpoint_store::metadata(&connection, &context.caller, previous)?
        };
        let checkpoint_store::Metadata {
            thread,
            account,
            parameters,
        } = checkpoint.ok_or_else(incomplete)?;
        if context.thread_id.as_deref() != Some(thread.as_str())
            || context.state_account_id.as_deref() != Some(account.as_str())
        {
            return Err(incomplete());
        }
        let parameters = parameters.as_deref().ok_or_else(incomplete)?;
        let parameters = serde_json::from_str::<serde_json::Map<String, Value>>(parameters)
            .map_err(|_| incomplete())?;
        let mut candidate = body.clone();
        self.normalize_http_input(context, headers, &mut candidate)?;
        let object = candidate.as_object_mut().ok_or_else(incomplete)?;
        for key in [
            "instructions",
            "tools",
            "tool_choice",
            "parallel_tool_calls",
            "text",
            "reasoning",
        ] {
            if parameter_source.get(key).is_none() {
                if let Some(value) = parameters.get(key) {
                    object.insert(key.into(), inherited_parameter(key, value.clone()));
                }
            }
        }
        // Revalidate the real request, including parameter inheritance and all
        // cached tool/cipher evidence, instead of trusting a planning preview.
        let mut expanded = self.inspect_for_rebuild(&context.caller, headers, &candidate)?;
        expanded.session_identity_mapping_enabled = context.session_identity_mapping_enabled;
        let plan = self
            .configure_rebuild(&mut expanded, headers, &candidate, true)?
            .ok_or_else(incomplete)?;
        *context = expanded;
        Ok(plan)
    }

    /// Planning-only capability probe for transports which add their defaults
    /// after account selection. Never returns a request eligible for sending:
    /// Bind must validate the transport's actual normalized body separately.
    pub(crate) fn preview_rebuild_with_checkpoint_parameters(
        &self,
        context: &RequestIdentity,
        headers: &HeaderMap,
        body: &Value,
    ) -> Result<Option<Plan>, ServiceError> {
        let Some(previous) = body.get("previous_response_id").and_then(Value::as_str) else {
            return Ok(None);
        };
        let raw = {
            let connection = self.checkpoint_reader()?;
            checkpoint_store::metadata(&connection, &context.caller, previous)?
                .and_then(|checkpoint| checkpoint.parameters)
        };
        let Some(raw) = raw else {
            return Ok(None);
        };
        let Ok(parameters) = serde_json::from_str::<serde_json::Map<String, Value>>(&raw) else {
            return Ok(None);
        };
        let mut probe = body.clone();
        let mut probe_context = context.clone();
        let normalized = self.normalize_http_input(&mut probe_context, headers, &mut probe)?;
        let Some(object) = probe.as_object_mut() else {
            return Ok(None);
        };
        let mut missing = false;
        for (key, value) in parameters {
            if !object.contains_key(&key) {
                let value = inherited_parameter(&key, value);
                object.insert(key, value);
                missing = true;
            }
        }
        if !missing && !normalized {
            return Ok(None);
        }
        self.configure_rebuild(&mut probe_context, headers, &probe, true)
    }

    pub(crate) fn protect_unrebuildable(
        &self,
        context: &mut RequestIdentity,
    ) -> Result<(), ServiceError> {
        let connection = self.connection.lock().map_err(storage)?;
        if context.state_account_id.is_none() {
            for thread in [
                context.thread_id.as_deref(),
                context.parent_thread_id.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                let bound:Option<(String,String)>=connection.query_row("SELECT account,generation FROM native_rebuild_active_v1 WHERE caller=?1 AND thread=?2",params![context.caller,thread],|row|Ok((row.get(0)?,row.get(1)?))).optional().map_err(storage)?;
                if let Some((account, generation)) = bound {
                    context.state_account_id = Some(account.clone());
                    context.preferred_account_id = Some(account);
                    context.generation = Some(generation);
                    break;
                }
            }
        }
        let accepted = accepted_scope(
            &connection,
            &context.caller,
            context.thread_id.as_deref(),
            context.state_account_id.as_deref(),
            context.generation.as_deref(),
        )?;
        let mut origin: Option<String> = context.state_account_id.clone();
        for reference in &context.opaque {
            // History blobs are sent for the upstream to judge. They do not
            // prove ownership of a server resource or authorize replay.
            if context.forwarding && reference.kind == "encrypted" {
                continue;
            }
            if automatic_history::is_unregistered(context, reference) {
                return Err(automatic_history::incomplete());
            }
            if context.detached_parent && reference.kind == "parent_response" {
                continue;
            }
            if reference.kind == "turn_state"
                && context
                    .detached_turn_states
                    .iter()
                    .any(|r| r.digest == reference.digest)
            {
                continue;
            }
            let found = automatic_history::lookup(
                &connection,
                &context.caller,
                reference,
                context.thread_id.as_deref(),
                context.turn_id.as_deref(),
            )?;
            let Some((account, _)) = found else {
                if context.forwarding {
                    continue;
                }
                return Err(unknown_state());
            };
            if reference.kind == "encrypted" {
                if let Some(scope) = &accepted {
                    if blob_accepted(
                        &connection,
                        &context.caller,
                        context.thread_id.as_deref(),
                        reference,
                        scope,
                    )? {
                        continue;
                    }
                }
            }
            if origin.as_ref().is_some_and(|origin| origin != &account) {
                return Err(ServiceError::new(
                    409,
                    "mixed_upstream_state",
                    "An incomplete history cannot be replayed across upstream owners",
                ));
            }
            origin = Some(account);
        }
        if context.state_account_id.is_none() {
            if let Some(account) = origin {
                context.state_account_id = Some(account.clone());
                context.preferred_account_id = Some(account);
                context.generation =
                    reference_generation(&connection, &context.caller, &context.opaque)?;
            } else {
                let affinity:Option<String>=connection.query_row("SELECT account FROM native_affinity_v1 WHERE caller=?1 AND kind='thread' AND original=?2",params![context.caller,context.thread_id],|row|row.get(0)).optional().map_err(storage)?;
                if let Some(account) = affinity {
                    context.state_account_id = Some(account.clone());
                    context.preferred_account_id = Some(account);
                }
            }
        }
        if accepted.is_none() {
            context.portable_body = false;
        }
        Ok(())
    }
    pub(crate) fn configure_rebuild(
        &self,
        context: &mut RequestIdentity,
        headers: &HeaderMap,
        body: &Value,
        enabled: bool,
    ) -> Result<Option<Plan>, ServiceError> {
        context.rebuild_enabled = false;
        if !enabled || (!context.portable_body && context.parent_thread_id.is_some()) {
            return Ok(None);
        }
        if body.get("conversation").is_some_and(|v| !v.is_null())
            || body.get("conversation_id").is_some_and(|v| !v.is_null())
            || headers.contains_key("conversation_id")
            || !replay_tools(body.get("tools"))
            || (!context.portable_body
                && body
                    .get("tools")
                    .and_then(Value::as_array)
                    .is_some_and(|tools| tools.iter().any(|tool| tool["type"] != "function")))
        {
            return Ok(None);
        }
        let Some(input) = body.get("input").and_then(Value::as_array) else {
            return Ok(None);
        };
        if !(if context.portable_body {
            replay_items(input)
        } else {
            plain_items(input)
        }) {
            return Ok(None);
        }
        let transcript =
            if let Some(previous) = body.get("previous_response_id").and_then(Value::as_str) {
                // A separate read connection keeps large history decoding off the
                // shared identity mutex; WAL readers do not block identity writes.
                let connection = self.checkpoint_reader()?;
                let Some(checkpoint_store::Metadata {
                    thread,
                    account,
                    parameters: Some(parameters),
                }) = checkpoint_store::metadata(&connection, &context.caller, previous)?
                else {
                    return Ok(None);
                };
                if context.thread_id.as_deref() != Some(thread.as_str())
                    || context.state_account_id.as_deref() != Some(account.as_str())
                {
                    return Ok(None);
                }
                let Some(previous) = checkpoint_store::transcript(
                    &connection,
                    &context.caller,
                    Some(&thread),
                    previous,
                )?
                else {
                    return Ok(None);
                };
                let Ok(parameters) =
                    serde_json::from_str::<serde_json::Map<String, Value>>(&parameters)
                else {
                    return Ok(None);
                };
                // Never guess whether omitted instructions/tools should inherit across accounts.
                if parameters.keys().any(|key| body.get(key).is_none()) {
                    return Ok(None);
                }
                let Some(transcript) = merge_checkpoint(previous, input) else {
                    return Ok(None);
                };
                transcript
            } else {
                if !context.portable_body && !context.opaque.is_empty() {
                    return Ok(None);
                }
                input.clone()
            };
        // Cache admission is checked when publishing a checkpoint, not when
        // validating a complete request that can already be sent upstream.
        context.rebuild_enabled = true;
        context.rebuild_input = Some(transcript.clone());
        context.rebuild_parameters = Some(Value::Object(checkpoint_parameters(body)));
        let connection = self.checkpoint_reader()?;
        let base_revision = active(
            &connection,
            &context.caller,
            context.thread_id.as_deref().unwrap_or_default(),
        )?
        .map_or(0, |(_, generation, revision)| {
            if context
                .generation
                .as_ref()
                .is_some_and(|source| source != &generation)
            {
                -1
            } else {
                revision
            }
        });
        drop(connection);
        context.rebuild_base_revision = Some(base_revision);
        let Some(replay) = super::super::responses_custom_results::replay(&transcript) else {
            return Ok(None);
        };
        let (mut fresh_input, source_input) = match replay {
            std::borrow::Cow::Borrowed(_) => (transcript, None),
            std::borrow::Cow::Owned(replay) => (replay, Some(Arc::new(transcript))),
        };
        let mut upstream_headers = headers.clone();
        let mut upstream_body = match body.as_object() {
            Some(fields) => {
                let mut copy = serde_json::Map::with_capacity(fields.len());
                for (key, value) in fields {
                    if key != "input" {
                        copy.insert(key.clone(), value.clone());
                    }
                }
                Value::Object(copy)
            }
            None => body.clone(),
        };
        if !context.portable_body {
            for item in &mut fresh_input {
                item.as_object_mut().unwrap().remove("id");
            }
        }
        upstream_body["input"] = Value::Array(fresh_input);
        for key in ["previous_response_id", "conversation", "conversation_id"] {
            upstream_body.as_object_mut().unwrap().remove(key);
        }
        for key in ["x-codex-turn-state", "conversation_id"] {
            upstream_headers.remove(key);
        }
        if let Some(metadata) = upstream_body
            .get_mut("client_metadata")
            .and_then(Value::as_object_mut)
        {
            metadata.remove("x-codex-turn-state");
            metadata.remove("parent_response_id");
            if let Some(raw) = metadata
                .get("x-codex-turn-metadata")
                .and_then(Value::as_str)
            {
                let mut canonical = parse_metadata(raw)?;
                for key in ["parent_response_id", "x-codex-turn-state"] {
                    canonical.as_object_mut().unwrap().remove(key);
                }
                metadata.insert(
                    "x-codex-turn-metadata".into(),
                    Value::String(ascii_json(&canonical)?),
                );
            }
        }
        if let Some(raw) = upstream_headers.get("x-codex-turn-metadata") {
            let mut canonical = parse_metadata(raw.to_str().map_err(storage)?)?;
            for key in ["parent_response_id", "x-codex-turn-state"] {
                canonical.as_object_mut().unwrap().remove(key);
            }
            upstream_headers.insert(
                "x-codex-turn-metadata",
                HeaderValue::from_str(&ascii_json(&canonical)?).map_err(storage)?,
            );
        }
        Ok(Some(Plan {
            headers: upstream_headers,
            body: upstream_body,
            base_revision,
            source_input,
        }))
    }

    pub(super) fn commit_rebuild(
        &self,
        binding: &Binding,
        event: &Value,
    ) -> Result<(), ServiceError> {
        let Some(generation) = &binding.generation else {
            return Ok(());
        };
        if generation
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Ok(());
        }

        let Some(thread) = binding.thread_id.as_deref() else {
            return Ok(());
        };
        let response = event.get("response").unwrap_or(event);
        if response.get("output").and_then(Value::as_array).is_none() {
            return Ok(());
        }
        let Some(id) = response.get("id").and_then(Value::as_str) else {
            return Ok(());
        };
        let output = response["output"].as_array().unwrap();
        let streamed = generation.output.lock().map_err(storage)?;
        let complete_output = replay_items(output)
            && streamed.iter().all(|(index, digest)| {
                output.get(*index as usize).is_some_and(|item| {
                    format!("{:x}", Sha256::digest(item.to_string().as_bytes())) == *digest
                })
            });
        drop(streamed);
        let checkpoint = if complete_output
            && (if binding.portable_body {
                replay_items(output)
            } else {
                plain_items(output)
            }) {
            generation
                .input
                .as_ref()
                .map(|input| {
                    checkpoint_store::Completed::prepare(
                        input,
                        output,
                        generation.parameters.as_ref(),
                    )
                })
                .transpose()?
        } else {
            None
        };
        let mut connection = self.connection.lock().map_err(storage)?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage)?;
        if generation
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Ok(());
        }
        let mut activated = false;
        if generation.activate
            && complete_output
            && !generation
                .cancelled
                .load(std::sync::atomic::Ordering::Acquire)
        {
            if generation.base_revision == 0 {
                activated = transaction.execute("INSERT OR IGNORE INTO native_rebuild_active_v1(caller,thread,account,owner,generation,revision) VALUES(?1,?2,?3,?4,?5,1)",params![binding.caller,thread,binding.account_id,binding.owner_id,generation.id]).map_err(storage)? == 1;
            } else {
                activated = transaction.execute("UPDATE native_rebuild_active_v1 SET account=?3,owner=?4,generation=?5,revision=revision+1 WHERE caller=?1 AND thread=?2 AND revision=?6",params![binding.caller,thread,binding.account_id,binding.owner_id,generation.id,generation.base_revision]).map_err(storage)? == 1;
            }
        }
        if activated {
            for (kind, value) in [
                ("thread", binding.thread_id.as_ref()),
                ("session", binding.session_id.as_ref()),
            ] {
                if let Some(value) = value.filter(|_| {
                    kind != "session" || (binding.parent_thread_id.is_none() && !binding.prediction)
                }) {
                    save_affinity(
                        &transaction,
                        &binding.caller,
                        kind,
                        value,
                        &binding.account_id,
                        &binding.owner_id,
                    )?;
                }
            }
        }
        if binding.portable_body && complete_output {
            automatic_history::accept_input(&transaction, binding)?;
            transaction.execute("INSERT OR IGNORE INTO native_rebuild_portable_v1(caller,thread,generation,account,owner) VALUES(?1,?2,?3,?4,?5)",params![binding.caller,thread,generation.id,binding.account_id,binding.owner_id]).map_err(storage)?;
            for reference in &binding.input_blobs {
                transaction.execute("INSERT OR IGNORE INTO native_rebuild_blobs_v1(caller,thread,generation,digest,account,owner) VALUES(?1,?2,?3,?4,?5,?6)",params![binding.caller,thread,generation.id,reference.digest,binding.account_id,binding.owner_id]).map_err(storage)?;
            }
        }
        if let Some(checkpoint) = checkpoint {
            checkpoint.publish(&transaction, binding, generation, thread, id)?;
            evict_hot_cache(&transaction)?;
        }
        // Publish at most one complete generation, or let cancellation win and
        // roll the entire transaction back, including newly accepted input.
        if generation
            .cancelled
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_err()
        {
            return Ok(());
        }
        transaction.commit().map_err(storage)
    }
}

/// Drop the oldest checkpoint prefix until both hot-cache budgets fit.
fn evict_hot_cache(transaction: &Transaction<'_>) -> Result<(), ServiceError> {
    let (count, bytes): (i64, i64) = transaction
        .query_row(
            "SELECT COUNT(*),COALESCE(SUM(bytes),0) FROM native_rebuild_checkpoints_v1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(storage)?;
    if count <= MAX_CHECKPOINTS && bytes <= MAX_CACHE_BYTES {
        return Ok(());
    }
    transaction
        .execute(
            "DELETE FROM native_rebuild_checkpoints_v1 WHERE rowid IN (
               SELECT rowid FROM (
                 SELECT rowid,
                        COALESCE(SUM(bytes) OVER (
                          ORDER BY created, rowid
                          ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
                        ), 0) AS prev_bytes,
                        COUNT(*) OVER (
                          ORDER BY created, rowid
                          ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
                        ) AS prev_count
                 FROM native_rebuild_checkpoints_v1
               )
               WHERE ?1 - prev_count > ?3 OR ?2 - prev_bytes > ?4
             )",
            params![count, bytes, MAX_CHECKPOINTS, MAX_CACHE_BYTES],
        )
        .map_err(storage)?;
    Ok(())
}

impl RequestIdentity {
    pub(crate) fn requires_forwarding_account_pin(&self) -> bool {
        self.forwarding && !self.opaque.is_empty()
    }

    /// Every upstream reference in the request is detached from owner binding:
    /// replayable encrypted content, or turn/parent anchors already detached
    /// because the body carries the complete conversation inline. The durable
    /// binding is advisory for such a body, and a 409 pin rejection may fall
    /// back to another account instead of stranding the conversation.
    pub(crate) fn replay_without_owner(&self) -> bool {
        !self.requires_forwarding_account_pin()
            && self.opaque.iter().all(|reference| {
                reference.kind == "encrypted"
                    || (reference.kind == "turn_state"
                        && self
                            .detached_turn_states
                            .iter()
                            .any(|detached| detached.digest == reference.digest))
                    || (reference.kind == "parent_response" && self.detached_parent)
            })
    }

    pub(crate) fn start_rebuild_generation(&mut self, plan: &Plan) {
        self.rebuild_base_revision = Some(plan.base_revision);
        self.rebuild_new_generation = true;
        self.generation = None;
        if let Some(input) = &plan.source_input {
            self.rebuild_input = Some((**input).clone());
        }
    }
    pub(crate) fn retain_binding_generation(&mut self, binding: &Binding) {
        self.session_identity_mapping_enabled = binding.session_identity_mapping_enabled;
        if let Some(generation) = &binding.generation {
            self.generation = Some(generation.id.clone());
        }
    }
    pub(crate) fn disable_checkpoints(&mut self) {
        self.rebuild_enabled = false;
        self.rebuild_input = None;
        self.rebuild_parameters = None;
    }
    pub(crate) fn disable_rebuild(&mut self) {
        self.disable_checkpoints();
        self.portable_body = false;
        self.detached_parent = false;
        self.detached_turn_states.clear();
    }
}

impl Binding {
    pub(crate) fn rebuild_abort_handle(&self) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        self.generation
            .as_ref()
            .map(|generation| generation.cancelled.clone())
            .or_else(|| {
                self.pending_input
                    .as_ref()
                    .map(|pending| pending.cancelled.clone())
            })
    }
    pub(crate) fn abort_rebuild(&self) {
        if let Some(abort) = self.rebuild_abort_handle() {
            abort.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}

#[cfg(test)]
mod prediction_cache_key_tests {
    use super::*;
    use serde_json::json;

    fn encrypted_reasoning(blob: &str) -> Value {
        json!({"type": "reasoning", "encrypted_content": blob})
    }

    fn user_msg(text: &str) -> Value {
        json!({"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]})
    }

    fn completed_event(id: &str, output: Value) -> Value {
        json!({
            "type": "response.completed",
            "response": {
                "id": id,
                "status": "completed",
                "output": output
            }
        })
    }

    fn active_row(
        path: &std::path::Path,
        caller: &str,
        thread: &str,
    ) -> Option<(String, String, String, i64)> {
        let conn = Connection::open(path).unwrap();
        conn.query_row(
            "SELECT account, owner, generation, revision FROM native_rebuild_active_v1 WHERE caller=?1 AND thread=?2",
            params![caller, thread],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .unwrap()
    }

    fn affinity_rows(path: &std::path::Path, caller: &str) -> Vec<(String, String, String, String)> {
        let conn = Connection::open(path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT kind, original, account, owner FROM native_affinity_v1
                 WHERE caller=?1 ORDER BY kind, original",
            )
            .unwrap();
        stmt.query_map([caller], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// Run Turn 1 of `parent` on `account-1` (`owner-1`) producing encrypted
    /// blob `blob`, then migrate Turn 2 of `parent` to `account-2` (`owner-2`)
    /// carrying `blob`. Returns `(parent_session_id, parent_prompt_cache_key, parent_gen)`.
    fn migrate_parent_thread(
        store: &IdentityStore,
        path: &std::path::Path,
        caller: &str,
        parent: &str,
        blob: &str,
    ) -> (String, String, String) {
        // Turn 1 on owner-1 produces encrypted blob `blob`.
        let mut h1 = HeaderMap::new();
        h1.insert("session-id", parent.parse().unwrap());
        h1.insert("thread-id", parent.parse().unwrap());
        let mut b1 = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1")],
            "client_metadata": {
                "session_id": parent,
                "thread_id": parent,
                "x-codex-turn-metadata": json!({"session_id": parent, "thread_id": parent}).to_string()
            }
        });
        let mut ctx1 = store.inspect_for_forwarding(caller, &h1, &b1, true).unwrap();
        assert!(store.configure_rebuild(&mut ctx1, &h1, &b1, true).unwrap().is_some());
        let bind1 = store
            .rewrite(&ctx1, "account-1", "owner-1", &mut h1, &mut b1)
            .unwrap();
        store
            .observe_event(&bind1, &completed_event("resp-p1", json!([encrypted_reasoning(blob)])))
            .unwrap();

        // Turn 2 migrates parent to owner-2 carrying owner-1's encrypted blob.
        let mut h2 = HeaderMap::new();
        h2.insert("session-id", parent.parse().unwrap());
        h2.insert("thread-id", parent.parse().unwrap());
        let mut b2 = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("turn 2")],
            "client_metadata": {
                "session_id": parent,
                "thread_id": parent,
                "x-codex-turn-metadata": json!({"session_id": parent, "thread_id": parent}).to_string()
            }
        });
        let mut ctx2 = store.inspect_for_forwarding(caller, &h2, &b2, true).unwrap();
        let plan2 = store
            .configure_rebuild(&mut ctx2, &h2, &b2, true)
            .unwrap()
            .expect("migrating turn should be rebuildable");
        ctx2.start_rebuild_generation(&plan2);
        let bind2 = store
            .rewrite(&ctx2, "account-2", "owner-2", &mut h2, &mut b2)
            .unwrap();
        let parent_gen = bind2
            .generation
            .as_ref()
            .map(|g| g.id.clone())
            .expect("migrated parent must allocate a generation");
        assert!(!parent_gen.is_empty(), "migrated parent generation must be non-empty");
        store
            .observe_event(&bind2, &completed_event("resp-p2", json!([])))
            .unwrap();

        let active = active_row(path, caller, parent).unwrap();
        assert_eq!(active, ("account-2".into(), "owner-2".into(), parent_gen.clone(), 2));
        let mapped_session = h2.get("session-id").unwrap().to_str().unwrap().to_owned();
        let mapped_cache = b2["prompt_cache_key"].as_str().unwrap().to_owned();
        assert_eq!(mapped_session, mapped_cache);
        (mapped_session, mapped_cache, parent_gen)
    }

    #[test]
    fn migrated_parent_same_owner_predictions_skip_prewarm_and_share_active_cache_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let caller = "caller";
        let parent = uuid::Uuid::new_v4().to_string();
        let blob = "cipher-from-owner-1";

        {
            let mut db = Connection::open(&path).unwrap();
            thread_choice::set(&mut db, caller, &parent, 0, Some("account-2")).unwrap();
        }
        let (parent_session, parent_cache, parent_gen) =
            migrate_parent_thread(&store, &path, caller, &parent, blob);

        // Case 1: Explicit parent header + skipped prewarm carrying migrated encrypted blob.
        let child_explicit = uuid::Uuid::new_v4().to_string();
        let mut h_exp = HeaderMap::new();
        h_exp.insert("session-id", parent.parse().unwrap());
        h_exp.insert("thread-id", child_explicit.parse().unwrap());
        h_exp.insert("x-codex-parent-thread-id", parent.parse().unwrap());
        let mut b_exp = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("predict")],
            "client_metadata": {
                "session_id": child_explicit,
                "thread_id": child_explicit,
                "generation_trigger": "composer_prediction",
                "x-codex-turn-metadata": json!({
                    "session_id": child_explicit,
                    "thread_id": child_explicit,
                    "parent_thread_id": parent,
                    "turn_trigger": "composer_predictions",
                    "thread_source": "composer_predictions",
                    "prompt_cache_key": parent
                }).to_string()
            }
        });
        let mut ctx_exp = store.inspect_for_forwarding(caller, &h_exp, &b_exp, true).unwrap();
        assert!(ctx_exp.prediction.is_some());
        assert!(store.configure_rebuild(&mut ctx_exp, &h_exp, &b_exp, true).unwrap().is_some());
        let bind_exp = store
            .rewrite(&ctx_exp, "account-2", "owner-2", &mut h_exp, &mut b_exp)
            .unwrap();
        assert_eq!(
            bind_exp.generation.as_ref().map(|g| g.id.as_str()),
            Some(parent_gen.as_str()),
            "explicit same-owner child must inherit parent generation instead of minting a one-off UUID"
        );
        assert_eq!(h_exp.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_eq!(b_exp["prompt_cache_key"].as_str().unwrap(), parent_cache);
        let canonical_exp: Value = serde_json::from_str(
            b_exp["client_metadata"]["x-codex-turn-metadata"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(canonical_exp["prompt_cache_key"].as_str().unwrap(), parent_cache);
        store
            .observe_event(&bind_exp, &completed_event("resp-child-exp", json!([])))
            .unwrap();

        // Case 2: Implicit header session-id (Orca thread/sample shape: no parent_thread_id),
        // skipping prewarm and carrying parent's migrated encrypted blob.
        let child_implicit = uuid::Uuid::new_v4().to_string();
        let mut h_imp = HeaderMap::new();
        h_imp.insert("session-id", parent.parse().unwrap());
        h_imp.insert("thread-id", child_implicit.parse().unwrap());
        let mut b_imp = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("predict")],
            "client_metadata": {
                "session_id": child_implicit,
                "thread_id": child_implicit,
                "generation_trigger": "composer_prediction",
                "x-codex-turn-metadata": json!({
                    "session_id": child_implicit,
                    "thread_id": child_implicit,
                    "turn_trigger": "composer_predictions",
                    "thread_source": "composer_predictions"
                }).to_string()
            }
        });
        let mut ctx_imp = store.inspect_for_forwarding(caller, &h_imp, &b_imp, true).unwrap();
        assert!(ctx_imp.prediction.is_some());
        assert!(store.configure_rebuild(&mut ctx_imp, &h_imp, &b_imp, true).unwrap().is_some());
        let bind_imp = store
            .rewrite(&ctx_imp, "account-2", "owner-2", &mut h_imp, &mut b_imp)
            .unwrap();
        assert_eq!(h_imp.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_eq!(b_imp["prompt_cache_key"].as_str().unwrap(), parent_cache);
        store
            .observe_event(&bind_imp, &completed_event("resp-child-imp", json!([])))
            .unwrap();

        // Case 3: predictions.js shape (client_metadata.session_id == parent, no parent_thread_id).
        let child_source = uuid::Uuid::new_v4().to_string();
        let mut h_src = HeaderMap::new();
        let mut b_src = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("predict")],
            "client_metadata": {
                "session_id": parent,
                "thread_id": child_source,
                "x-codex-turn-metadata": json!({
                    "session_id": parent,
                    "thread_id": child_source,
                    "turn_trigger": "composer_predictions",
                    "prediction_source_thread_id": parent
                }).to_string()
            }
        });
        let mut ctx_src = store.inspect_for_forwarding(caller, &h_src, &b_src, true).unwrap();
        assert!(ctx_src.prediction.is_some());
        assert!(store.configure_rebuild(&mut ctx_src, &h_src, &b_src, true).unwrap().is_some());
        let bind_src = store
            .rewrite(&ctx_src, "account-2", "owner-2", &mut h_src, &mut b_src)
            .unwrap();
        assert_eq!(h_src.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_eq!(b_src["prompt_cache_key"].as_str().unwrap(), parent_cache);
        assert_eq!(b_src["client_metadata"]["session_id"].as_str().unwrap(), parent_session);
        store
            .observe_event(&bind_src, &completed_event("resp-child-src", json!([])))
            .unwrap();

        // Parent's rebuild revision, affinity, and explicit thread_choice must remain untouched.
        assert_eq!(
            active_row(&path, caller, &parent),
            Some(("account-2".into(), "owner-2".into(), parent_gen, 2))
        );
        let affinities = affinity_rows(&path, caller);
        assert!(affinities.contains(&("thread".into(), parent.clone(), "account-2".into(), "owner-2".into())));
        assert!(affinities.contains(&("session".into(), parent.clone(), "account-2".into(), "owner-2".into())));
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            thread_choice::read(&db, caller, &parent).unwrap(),
            thread_choice::ThreadChoice {
                account: Some("account-2".into()),
                revision: 1,
            }
        );
    }

    #[test]
    fn migrated_parent_same_owner_prewarm_then_full_prediction_keeps_parent_cache_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let caller = "caller";
        let parent = uuid::Uuid::new_v4().to_string();
        let blob = "cipher-from-owner-1";

        let (parent_session, parent_cache, parent_gen) =
            migrate_parent_thread(&store, &path, caller, &parent, blob);

        // Prewarm (in=2, no encrypted blobs) followed by full history on an implicit-parent child.
        let child = uuid::Uuid::new_v4().to_string();
        let mut h_warm = HeaderMap::new();
        h_warm.insert("session-id", parent.parse().unwrap());
        h_warm.insert("thread-id", child.parse().unwrap());
        let mut b_warm = json!({
            "model": "gpt-5",
            "generate": false,
            "prompt_cache_key": parent,
            "input": [user_msg("sys"), user_msg("warm")],
            "client_metadata": {
                "session_id": child,
                "thread_id": child,
                "x-codex-turn-metadata": json!({
                    "session_id": child,
                    "thread_id": child,
                    "turn_trigger": "composer_predictions",
                    "thread_source": "composer_predictions"
                }).to_string()
            }
        });
        let mut ctx_warm = store
            .inspect_for_forwarding(caller, &h_warm, &b_warm, true)
            .unwrap();
        assert!(store.configure_rebuild(&mut ctx_warm, &h_warm, &b_warm, true).unwrap().is_some());
        let bind_warm = store
            .rewrite(&ctx_warm, "account-2", "owner-2", &mut h_warm, &mut b_warm)
            .unwrap();
        assert_eq!(h_warm.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_eq!(b_warm["prompt_cache_key"].as_str().unwrap(), parent_cache);
        store
            .observe_event(&bind_warm, &completed_event("resp-warm", json!([])))
            .unwrap();

        let mut h_full = HeaderMap::new();
        h_full.insert("session-id", parent.parse().unwrap());
        h_full.insert("thread-id", child.parse().unwrap());
        let mut b_full = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("predict")],
            "client_metadata": {
                "session_id": child,
                "thread_id": child,
                "x-codex-turn-metadata": json!({
                    "session_id": child,
                    "thread_id": child,
                    "turn_trigger": "composer_predictions",
                    "thread_source": "composer_predictions"
                }).to_string()
            }
        });
        let mut ctx_full = store
            .inspect_for_forwarding(caller, &h_full, &b_full, true)
            .unwrap();
        assert!(store.configure_rebuild(&mut ctx_full, &h_full, &b_full, true).unwrap().is_some());
        let bind_full = store
            .rewrite(&ctx_full, "account-2", "owner-2", &mut h_full, &mut b_full)
            .unwrap();
        assert_eq!(h_full.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_eq!(b_full["prompt_cache_key"].as_str().unwrap(), parent_cache);
        store
            .observe_event(&bind_full, &completed_event("resp-full", json!([])))
            .unwrap();

        assert_eq!(
            active_row(&path, caller, &parent),
            Some(("account-2".into(), "owner-2".into(), parent_gen, 2))
        );
    }

    #[test]
    fn cross_account_prediction_isolates_namespace_and_never_pollutes_parent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let caller = "caller";
        let parent = uuid::Uuid::new_v4().to_string();
        let blob = "cipher-from-owner-1";

        {
            let mut db = Connection::open(&path).unwrap();
            thread_choice::set(&mut db, caller, &parent, 0, Some("account-2")).unwrap();
        }
        let (parent_session, parent_cache, parent_gen) =
            migrate_parent_thread(&store, &path, caller, &parent, blob);

        // Route prediction child to a DIFFERENT owner (account-3 / owner-3),
        // carrying session_id = parent and explicit parent_thread_id = parent.
        let child = uuid::Uuid::new_v4().to_string();
        let mut headers = HeaderMap::new();
        headers.insert("session-id", parent.parse().unwrap());
        headers.insert("thread-id", child.parse().unwrap());
        let mut body = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(blob), user_msg("predict")],
            "client_metadata": {
                "session_id": parent,
                "thread_id": child,
                "x-codex-turn-metadata": json!({
                    "session_id": parent,
                    "thread_id": child,
                    "turn_trigger": "composer_predictions",
                    "prediction_source_thread_id": parent
                }).to_string()
            }
        });
        let mut ctx = store
            .inspect_for_forwarding(caller, &headers, &body, true)
            .unwrap();
        assert!(ctx.prediction.is_some());
        assert!(store.configure_rebuild(&mut ctx, &headers, &body, true).unwrap().is_some());
        let binding = store
            .rewrite(&ctx, "account-3", "owner-3", &mut headers, &mut body)
            .unwrap();
        let child_gen = binding.generation.as_ref().unwrap().id.clone();
        assert!(!child_gen.is_empty());
        assert_ne!(child_gen, parent_gen);
        assert_ne!(headers.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_ne!(body["prompt_cache_key"].as_str().unwrap(), parent_cache);
        store
            .observe_event(&binding, &completed_event("resp-cross", json!([])))
            .unwrap();

        // Cross-caller request referencing the same parent UUID must also stay isolated.
        let mut other_h = HeaderMap::new();
        other_h.insert("session-id", parent.parse().unwrap());
        other_h.insert("thread-id", child.parse().unwrap());
        let mut other_b = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("other caller")],
            "client_metadata": {"session_id": child, "thread_id": child}
        });
        let mut other_ctx = store
            .inspect_for_forwarding("other-caller", &other_h, &other_b, true)
            .unwrap();
        assert!(store
            .configure_rebuild(&mut other_ctx, &other_h, &other_b, true)
            .unwrap()
            .is_some());
        store
            .rewrite(&other_ctx, "account-2", "owner-2", &mut other_h, &mut other_b)
            .unwrap();
        assert_ne!(other_h.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_ne!(other_b["prompt_cache_key"].as_str().unwrap(), parent_cache);

        // Parent affinity (both thread and session), rebuild active row, and thread_choice
        // must remain completely unpolluted by the cross-account prediction.
        assert_eq!(
            active_row(&path, caller, &parent),
            Some(("account-2".into(), "owner-2".into(), parent_gen, 2))
        );
        let affinities = affinity_rows(&path, caller);
        assert!(affinities.contains(&("thread".into(), parent.clone(), "account-2".into(), "owner-2".into())));
        assert!(affinities.contains(&("session".into(), parent.clone(), "account-2".into(), "owner-2".into())));
        assert!(!affinities.contains(&("session".into(), parent.clone(), "account-3".into(), "owner-3".into())));
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            thread_choice::read(&db, caller, &parent).unwrap(),
            thread_choice::ThreadChoice {
                account: Some("account-2".into()),
                revision: 1,
            }
        );
    }

    #[test]
    fn non_prediction_migrations_and_unaccepted_foreign_blobs_still_trigger_changed_origin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let caller = "caller";
        let parent = uuid::Uuid::new_v4().to_string();
        let parent_blob = "cipher-from-owner-1";
        let foreign_blob = "unrelated-cipher-from-owner-1";

        let (parent_session, parent_cache, parent_gen) =
            migrate_parent_thread(&store, &path, caller, &parent, parent_blob);

        // Seed an unrelated encrypted blob owned by owner-1 that `parent` NEVER accepted on owner-2.
        let other_thread = uuid::Uuid::new_v4().to_string();
        let mut oh = HeaderMap::new();
        oh.insert("session-id", other_thread.parse().unwrap());
        oh.insert("thread-id", other_thread.parse().unwrap());
        let mut ob = json!({
            "model": "gpt-5",
            "input": [user_msg("unrelated")],
            "client_metadata": {"session_id": other_thread, "thread_id": other_thread}
        });
        let mut octx = store.inspect_for_forwarding(caller, &oh, &ob, true).unwrap();
        assert!(store.configure_rebuild(&mut octx, &oh, &ob, true).unwrap().is_some());
        let obind = store
            .rewrite(&octx, "account-1", "owner-1", &mut oh, &mut ob)
            .unwrap();
        store
            .observe_event(
                &obind,
                &completed_event("resp-other", json!([encrypted_reasoning(foreign_blob)])),
            )
            .unwrap();

        // 1. Standalone new thread carrying foreign owner-1 blob on owner-2 must mint a fresh generation.
        let standalone = uuid::Uuid::new_v4().to_string();
        let mut sh = HeaderMap::new();
        sh.insert("session-id", standalone.parse().unwrap());
        sh.insert("thread-id", standalone.parse().unwrap());
        let mut sb = json!({
            "model": "gpt-5",
            "prompt_cache_key": standalone,
            "input": [user_msg("fresh"), encrypted_reasoning(foreign_blob)],
            "client_metadata": {"session_id": standalone, "thread_id": standalone}
        });
        let mut sctx = store.inspect_for_forwarding(caller, &sh, &sb, true).unwrap();
        assert!(store.configure_rebuild(&mut sctx, &sh, &sb, true).unwrap().is_some());
        let sbind = store
            .rewrite(&sctx, "account-2", "owner-2", &mut sh, &mut sb)
            .unwrap();
        let standalone_gen = sbind.generation.as_ref().unwrap().id.clone();
        assert!(!standalone_gen.is_empty());
        assert_ne!(standalone_gen, parent_gen);

        // 2. Child claiming `parent` but carrying `foreign_blob` NOT accepted by `parent` on owner-2
        // must NOT inherit `parent`'s generation or cache namespace.
        let spoof_child = uuid::Uuid::new_v4().to_string();
        let mut ch = HeaderMap::new();
        ch.insert("session-id", parent.parse().unwrap());
        ch.insert("thread-id", spoof_child.parse().unwrap());
        ch.insert("x-codex-parent-thread-id", parent.parse().unwrap());
        let mut cb = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("spoof"), encrypted_reasoning(foreign_blob)],
            "client_metadata": {
                "session_id": spoof_child,
                "thread_id": spoof_child,
                "x-codex-turn-metadata": json!({
                    "session_id": spoof_child,
                    "thread_id": spoof_child,
                    "parent_thread_id": parent
                }).to_string()
            }
        });
        let mut cctx = store.inspect_for_forwarding(caller, &ch, &cb, true).unwrap();
        assert!(store.configure_rebuild(&mut cctx, &ch, &cb, true).unwrap().is_some());
        let cbind = store
            .rewrite(&cctx, "account-2", "owner-2", &mut ch, &mut cb)
            .unwrap();
        let spoof_gen = cbind.generation.as_ref().unwrap().id.clone();
        assert!(!spoof_gen.is_empty());
        assert_ne!(spoof_gen, parent_gen);
        assert_ne!(ch.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_ne!(cb["prompt_cache_key"].as_str().unwrap(), parent_cache);

        // 3. Parent itself migrating to owner-3 must still mint a brand-new generation and key.
        let mut mh = HeaderMap::new();
        mh.insert("session-id", parent.parse().unwrap());
        mh.insert("thread-id", parent.parse().unwrap());
        let mut mb = json!({
            "model": "gpt-5",
            "prompt_cache_key": parent,
            "input": [user_msg("turn 1"), encrypted_reasoning(parent_blob), user_msg("turn 3")],
            "client_metadata": {"session_id": parent, "thread_id": parent}
        });
        let mut mctx = store.inspect_for_forwarding(caller, &mh, &mb, true).unwrap();
        let plan3 = store
            .configure_rebuild(&mut mctx, &mh, &mb, true)
            .unwrap()
            .expect("migrating parent should produce a rebuild plan");
        mctx.start_rebuild_generation(&plan3);
        let mbind = store
            .rewrite(&mctx, "account-3", "owner-3", &mut mh, &mut mb)
            .unwrap();
        let gen3 = mbind.generation.as_ref().unwrap().id.clone();
        assert!(!gen3.is_empty());
        assert_ne!(gen3, parent_gen);
        assert_ne!(mh.get("session-id").unwrap().to_str().unwrap(), parent_session);
        assert_ne!(mb["prompt_cache_key"].as_str().unwrap(), parent_cache);
    }
}
