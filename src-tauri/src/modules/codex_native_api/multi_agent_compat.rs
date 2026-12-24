//! Codex multi-agent compatibility, ported from CPA v8.0.32 (911f49c).
//! Policy is supplied by the host: model compatibility, optimization and orphan
//! delegation are independent gates. No function in this module decrypts data.
use axum::http::HeaderMap;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[path = "multi_agent_compat_integer.rs"]
mod integer;
#[path = "grok_integer_schema.rs"]
pub(crate) mod integer_fields;
#[path = "multi_agent_compat_models.rs"]
mod models;
#[path = "multi_agent_compat_plaintext.rs"]
mod plaintext;
pub(super) use integer::normalize_request as normalize_integer_tools;
pub(super) use models::format_models;
pub use models::ModelProfile;

const COLLABORATION: &str = "collaboration";
const OPTIMIZED: &str = "collaboration-optimize";

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub optimize: bool,
    pub is_compat: bool,
    pub orphan_delegation: bool,
    /// Equivalent to CPA's Responses-boundary tools-prepared request context.
    pub tools_prepared: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub optimized_namespace: bool,
    restored_flat_tools: HashSet<String>,
    plaintext_enabled: bool,
    plaintext: plaintext::Policy,
}

impl Context {
    pub fn is_active(&self) -> bool {
        self.optimized_namespace || (self.plaintext_enabled && self.plaintext.can_mark())
    }
    /// Restore before protocol translation, plaintext declaration or recording
    /// client-visible history. Arguments and tool result payloads are opaque.
    pub fn restore(&self, value: &mut Value) {
        if self.optimized_namespace {
            restore_value(value, &self.restored_flat_tools);
        }
        if self.plaintext_enabled {
            self.plaintext.mark(value, false);
        }
    }

    /// Refresh after the final wire adapter has moved or replaced declarations.
    /// No input text, argument content or credentials are retained.
    pub fn capture_final(&mut self, body: &Value) {
        self.plaintext = plaintext::Policy::for_request(body, self.optimized_namespace);
    }

    /// Only use after the caller proves a continuation on the same authenticated
    /// upstream socket. Top-level replacements and malformed additions revoke
    /// inherited evidence according to the Go sidecar's policy.
    pub fn inherit_plaintext(&mut self, previous: &Self) {
        if self.plaintext_enabled && previous.plaintext_enabled {
            self.plaintext.inherit(&previous.plaintext);
        }
    }

    /// Identity observation occurs before namespace restoration on some paths.
    pub fn mark_wire_calls(&self, value: &mut Value) {
        if self.plaintext_enabled {
            self.plaintext.mark(value, true);
        }
    }
}

pub(super) fn is_codex_client(user_agent: &str) -> bool {
    let user_agent = user_agent.trim();
    user_agent.starts_with("Codex Desktop/")
        || user_agent.starts_with("codex-tui/")
        || user_agent == "codex_cli_rs"
        || user_agent.starts_with("codex_cli_rs/")
        || user_agent.starts_with("codex_exec/")
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim()
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn message_tool(tool: &Value) -> bool {
    field(tool, "type").trim() == "function"
        && matches!(
            field(tool, "name").trim(),
            "spawn_agent" | "send_message" | "followup_task"
        )
}

/// Executor order matches OptimizeCodexMultiAgentV2RequestForAuth: orphan
/// delegation, optional optimization, then model-specific input compatibility.
/// `headers` must be the original caller headers, before upstream UA rewriting.
pub(super) fn prepare(
    headers: &HeaderMap,
    body: &mut Value,
    options: Options,
    profiles: &[ModelProfile],
) -> Context {
    rewrite_orphans(headers, body, options.orphan_delegation);
    let enabled = options.optimize && is_codex_client(header(headers, "user-agent"));
    let mut context = Context {
        plaintext_enabled: enabled,
        ..Default::default()
    };
    if enabled {
        context.restored_flat_tools = restored_flat_tools(body);
        rewrite_agent_content(body);
        let conflict = has_namespace_conflict(body);
        let markdown = if options.tools_prepared || conflict {
            String::new()
        } else {
            format_models(profiles)
        };
        visit_tool_roots(body, &mut |tools| prepare_tools(tools, &markdown));
        if !conflict {
            visit_tool_roots(body, &mut |tools| {
                context.optimized_namespace |= optimize_namespaces(tools);
            });
            if context.optimized_namespace {
                optimize_history_namespaces(body, &context.restored_flat_tools);
            }
        }
    }
    if options.is_compat {
        rewrite_input(body, true, true);
    }
    context.capture_final(body);
    context
}

/// CPA's pre-translation path for non-Codex target protocols. The caller only
/// invokes this for Responses input translated to a non-Responses target.
pub(super) fn prepare_translated_input(headers: &HeaderMap, body: &mut Value, options: Options) {
    rewrite_orphans(headers, body, options.orphan_delegation);
    let enabled =
        options.is_compat || (options.optimize && is_codex_client(header(headers, "user-agent")));
    if enabled {
        rewrite_input(body, true, options.is_compat);
    }
}

/// Ordinary provider gateways used this projection before the Rust migration,
/// including native Responses targets. Keep it distinct from Codex's private
/// agent_message envelope and from the public ChatGPT plan adapter.
pub(super) fn prepare_portable_gateway_input(
    headers: &HeaderMap,
    body: &mut Value,
    options: Options,
) -> Result<(), super::contract::ServiceError> {
    if !options.is_compat
        && !(options.optimize && is_codex_client(header(headers, "user-agent")))
    {
        return Ok(());
    }
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        for item in items {
            if field(item, "type").trim() == "agent_message" {
                super::agent_communication::portable_message(item).map_err(|message| {
                    super::contract::ServiceError::new(400, "invalid_protocol_history", message)
                })?;
            }
        }
    }
    Ok(())
}

/// SIWC is a public Responses boundary. Its adapter can explicitly request
/// standard message input independently of the optional CPA optimization gate.
pub(super) fn portable_input(body: &mut Value) {
    rewrite_input(body, true, true);
}

/// Request-boundary preparation leaves namespaces intact. Reusing the returned
/// flag as Options.tools_prepared avoids replacing the selected model catalog a
/// second time when the eventual executor applies its account policy.
pub(super) fn prepare_boundary_tools(
    headers: &HeaderMap,
    body: &mut Value,
    enabled: bool,
    profiles: &[ModelProfile],
) -> bool {
    if !enabled || !is_codex_client(header(headers, "user-agent")) {
        return false;
    }
    let markdown = if has_namespace_conflict(body) {
        String::new()
    } else {
        format_models(profiles)
    };
    visit_tool_roots(body, &mut |tools| prepare_tools(tools, &markdown));
    true
}

/// Full Responses-boundary stage, before identity inspection or translation.
/// Orphan compatibility uses its own flag/header even if optimization is off.
pub(super) fn prepare_boundary(
    headers: &HeaderMap,
    body: &mut Value,
    options: Options,
    profiles: &[ModelProfile],
) -> bool {
    rewrite_orphans(headers, body, options.orphan_delegation);
    prepare_boundary_tools(headers, body, options.optimize, profiles)
}

pub(super) fn prepare_ingress(
    headers: &HeaderMap,
    body: &mut Value,
    options: Options,
    profiles: &[ModelProfile],
) -> bool {
    prepare_boundary(headers, body, options, profiles)
}

fn visit_tool_roots(body: &mut Value, visitor: &mut impl FnMut(&mut Vec<Value>)) {
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        visitor(tools);
    }
    if let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) {
        for item in input {
            if field(item, "type").trim() == "additional_tools" {
                if let Some(tools) = item.get_mut("tools").and_then(Value::as_array_mut) {
                    visitor(tools);
                }
            }
        }
    }
}

fn prepare_tools(tools: &mut [Value], model_list: &str) {
    for tool in tools {
        if message_tool(tool) {
            if let Some(message) = tool
                .pointer_mut("/parameters/properties/message")
                .and_then(Value::as_object_mut)
            {
                message.remove("encrypted");
            }
            if field(tool, "name").trim() == "spawn_agent" && !model_list.is_empty() {
                if let Some(description) = tool.get("description").and_then(Value::as_str) {
                    let description = models::replace_model_sections(description, model_list);
                    tool["description"] = Value::String(description);
                }
            }
        }
        if field(tool, "type").trim() == "namespace" {
            if let Some(nested) = tool.get_mut("tools").and_then(Value::as_array_mut) {
                prepare_tools(nested, model_list);
            }
        }
    }
}

fn tools_conflict(tools: &Value) -> bool {
    tools.as_array().is_some_and(|tools| {
        tools.iter().any(|tool| {
            let name = field(tool, "name").trim();
            name == OPTIMIZED
                || name.starts_with("collaboration-optimize__")
                || name.starts_with("collaboration-optimize.")
                || (field(tool, "type").trim() == "namespace"
                    && tool.get("tools").is_some_and(tools_conflict))
        })
    })
}

fn call_conflicts(item: &Value) -> bool {
    if !matches!(
        field(item, "type").trim(),
        "function_call" | "custom_tool_call"
    ) {
        return false;
    }
    let namespace = field(item, "namespace").trim();
    let name = field(item, "name").trim();
    namespace == OPTIMIZED
        || name.starts_with("collaboration-optimize__")
        || name.starts_with("collaboration-optimize.")
}

fn tool_choice_conflicts(choice: &Value) -> bool {
    let Some(object) = choice.as_object() else {
        return false;
    };
    let kind = field(choice, "type").trim();
    let name = field(choice, "name").trim();
    let namespace = field(choice, "namespace").trim();
    namespace == OPTIMIZED
        || (kind == "namespace" && name == OPTIMIZED)
        || name.starts_with("collaboration-optimize__")
        || name.starts_with("collaboration-optimize.")
        || object
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| tools.iter().any(tool_choice_conflicts))
}

pub(super) fn has_namespace_conflict(body: &Value) -> bool {
    body.get("tools").is_some_and(tools_conflict)
        || body.get("tool_choice").is_some_and(tool_choice_conflicts)
        || body
            .get("input")
            .and_then(Value::as_array)
            .is_some_and(|input| {
                input.iter().any(|item| {
                    call_conflicts(item)
                        || (field(item, "type").trim() == "additional_tools"
                            && item.get("tools").is_some_and(tools_conflict))
                })
            })
}

fn optimize_tool_choice_namespaces(choice: &mut Value, restored_flat_tools: &HashSet<String>) {
    let Some(object) = choice.as_object_mut() else {
        return;
    };
    let kind = object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if kind == "namespace"
        && object
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.trim() == COLLABORATION)
    {
        object.insert("name".into(), json!(OPTIMIZED));
    } else if object
        .get("namespace")
        .and_then(Value::as_str)
        .is_some_and(|namespace| namespace.trim() == COLLABORATION)
    {
        object.insert("namespace".into(), json!(OPTIMIZED));
    } else if object
        .get("namespace")
        .and_then(Value::as_str)
        .is_none_or(|namespace| namespace.trim().is_empty())
    {
        if let Some(name) = object
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            if let Some(short) = name
                .strip_prefix("collaboration.")
                .filter(|short| !short.is_empty())
            {
                object.insert("name".into(), json!(format!("{OPTIMIZED}.{short}")));
            } else if let Some(short) = name
                .strip_prefix("collaboration__")
                .filter(|short| restored_flat_tools.contains(*short))
            {
                object.insert("name".into(), json!(format!("{OPTIMIZED}__{short}")));
            }
        }
    }
    if let Some(tools) = object.get_mut("tools").and_then(Value::as_array_mut) {
        for entry in tools {
            optimize_tool_choice_namespaces(entry, restored_flat_tools);
        }
    }
}

fn optimize_history_namespaces(body: &mut Value, restored_flat_tools: &HashSet<String>) {
    if let Some(choice) = body.get_mut("tool_choice") {
        optimize_tool_choice_namespaces(choice, restored_flat_tools);
    }
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        if !matches!(
            field(item, "type").trim(),
            "function_call" | "custom_tool_call"
        ) {
            continue;
        }
        let namespace = field(item, "namespace").trim().to_owned();
        if namespace == COLLABORATION {
            item["namespace"] = json!(OPTIMIZED);
            continue;
        }
        if !namespace.is_empty() {
            continue;
        }
        let name = field(item, "name").to_owned();
        if let Some(short) = name
            .strip_prefix("collaboration.")
            .filter(|short| !short.is_empty())
        {
            item["name"] = json!(format!("{OPTIMIZED}.{short}"));
        } else if let Some(short) = name
            .strip_prefix("collaboration__")
            .filter(|short| restored_flat_tools.contains(*short))
        {
            item["name"] = json!(format!("{OPTIMIZED}__{short}"));
        }
    }
}

fn optimize_namespaces(tools: &mut [Value]) -> bool {
    let mut optimized = false;
    for tool in tools {
        if field(tool, "type").trim() != "namespace" {
            continue;
        }
        let collaboration = field(tool, "name").trim() == COLLABORATION;
        if let Some(children) = tool.get_mut("tools").and_then(Value::as_array_mut) {
            let has_spawn = children.iter().any(|child| {
                field(child, "type").trim() == "function"
                    && field(child, "name").trim() == "spawn_agent"
            });
            optimized |= optimize_namespaces(children);
            if collaboration && has_spawn {
                tool["name"] = json!(OPTIMIZED);
                optimized = true;
            }
        }
    }
    optimized
}

fn rewrite_agent_content(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        if field(item, "type").trim() != "agent_message" {
            continue;
        }
        let Some(parts) = item.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for part in parts {
            if field(part, "type").trim() == "encrypted_content" {
                if let Some(text) = part.get("encrypted_content").and_then(Value::as_str) {
                    let text = text.to_owned();
                    part["type"] = json!("input_text");
                    part["text"] = Value::String(text);
                    part.as_object_mut().unwrap().remove("encrypted_content");
                }
            }
        }
    }
}

pub(super) fn rewrite_input(body: &mut Value, enabled: bool, compat: bool) {
    if enabled {
        rewrite_agent_content(body);
    }
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        if enabled && field(item, "type").trim() == "agent_message" {
            item["type"] = json!("message");
            item["role"] = json!("user");
        }
        if compat {
            if let Some(item) = item.as_object_mut() {
                for key in [
                    "author",
                    "recipient",
                    "internal_chat_message_metadata_passthrough",
                ] {
                    item.remove(key);
                }
            }
        }
    }
}

fn rewrite_orphans(headers: &HeaderMap, body: &mut Value, enabled: bool) {
    if !enabled || !header(headers, "x-openai-subagent").eq_ignore_ascii_case("collab_spawn") {
        return;
    }
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    // CPA counts all calls in the request, including calls appearing later.
    // Preserve exact call IDs: trimming only decides whether an ID is empty.
    let mut available: HashMap<String, usize> = HashMap::new();
    for item in input.iter() {
        let id = field(item, "call_id");
        if field(item, "type") == "function_call" && !id.trim().is_empty() {
            *available.entry(id.to_owned()).or_default() += 1;
        }
    }
    for item in input {
        if field(item, "type") != "function_call_output" {
            continue;
        }
        if let Some(count) = available.get_mut(field(item, "call_id")) {
            if *count > 0 {
                *count -= 1;
                continue;
            }
        }
        if field(item, "namespace") != "codex_app" {
            continue;
        }
        let label = match field(item, "name") {
            "create_thread" => "codex_app__create_thread",
            "send_message_to_thread" => "codex_app__send_message_to_thread",
            _ => continue,
        };
        let output = item
            .get("output")
            .map(|output| {
                output
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| output.to_string())
            })
            .unwrap_or_default();
        *item = json!({"type":"message","role":"user","content":[{
            "type":"input_text","text":format!("Tool output from {label}:\n{output}")
        }]});
    }
}

/// A chained CPA may already have changed an optimized flat call back to
/// `collaboration__tool`. Only recover identities declared by this request;
/// an explicitly declared flat tool with the same name remains authoritative.
fn restored_flat_tools(body: &Value) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut conflicts = HashSet::new();
    let mut roots = Vec::new();
    if let Some(tools) = body.get("tools").and_then(Value::as_array) {
        roots.push(tools);
    }
    if let Some(input) = body.get("input").and_then(Value::as_array) {
        for item in input {
            if field(item, "type") == "additional_tools" {
                if let Some(tools) = item.get("tools").and_then(Value::as_array) {
                    roots.push(tools);
                }
            }
        }
    }
    for tools in roots {
        for tool in tools {
            if field(tool, "type") == "namespace" && field(tool, "name") == COLLABORATION {
                if let Some(children) = tool.get("tools").and_then(Value::as_array) {
                    for child in children {
                        if matches!(field(child, "type"), "function" | "custom") {
                            names.insert(field(child, "name").to_owned());
                        }
                    }
                }
            } else if matches!(field(tool, "type"), "function" | "custom") {
                conflicts.insert(field(tool, "name"));
            }
        }
    }
    names.retain(|name| {
        !name.is_empty() && !conflicts.contains(format!("collaboration__{name}").as_str())
    });
    names
}

fn restore_value(value: &mut Value, restored_flat_tools: &HashSet<String>) {
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| restore_value(item, restored_flat_tools)),
        Value::Object(object) => {
            let kind = object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let call = matches!(kind.as_str(), "function_call" | "custom_tool_call");
            if call && object.get("namespace").and_then(Value::as_str) == Some(OPTIMIZED) {
                object.insert("namespace".into(), json!(COLLABORATION));
            }
            if let Some(name) = object
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
            {
                if kind == "namespace" && name == OPTIMIZED {
                    object.insert("name".into(), json!(COLLABORATION));
                } else if call {
                    if let Some(name) = name
                        .strip_prefix("collaboration-optimize.")
                        .filter(|name| !name.is_empty())
                    {
                        object.insert("namespace".into(), json!(COLLABORATION));
                        object.insert("name".into(), json!(name));
                    } else if let Some(name) = name
                        .strip_prefix("collaboration-optimize__")
                        .filter(|name| !name.is_empty())
                    {
                        object.insert("namespace".into(), json!(COLLABORATION));
                        object.insert("name".into(), json!(name));
                    } else if let Some(name) = name
                        .strip_prefix("collaboration__")
                        .filter(|name| restored_flat_tools.contains(*name))
                        .filter(|_| {
                            object
                                .get("namespace")
                                .and_then(Value::as_str)
                                .is_none_or(|namespace| {
                                    matches!(namespace, "" | COLLABORATION | OPTIMIZED)
                                })
                        })
                    {
                        object.insert("namespace".into(), json!(COLLABORATION));
                        object.insert("name".into(), json!(name));
                    }
                }
            }
            for (key, child) in object {
                if key == "arguments"
                    || key == "input"
                    || (key == "output"
                        && matches!(
                            kind.as_str(),
                            "function_call_output" | "custom_tool_call_output"
                        ))
                {
                    continue;
                }
                restore_value(child, restored_flat_tools);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn codex_headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("user-agent", HeaderValue::from_static("Codex Desktop/1.0"));
        headers
    }

    fn collaboration_tools() -> Value {
        json!([
            {
                "type": "namespace",
                "name": "collaboration",
                "tools": [
                    {
                        "type": "function",
                        "name": "spawn_agent",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "message": { "type": "string" }
                            }
                        }
                    },
                    {
                        "type": "custom",
                        "name": "custom_collab"
                    }
                ]
            },
            {
                "type": "namespace",
                "name": "codex_app",
                "tools": [
                    { "type": "function", "name": "read_thread" }
                ]
            }
        ])
    }

    #[test]
    fn namespace_optimization_keeps_history_calls_and_tool_choice_consistent() {
        let mut body = json!({
            "tools": collaboration_tools(),
            "tool_choice": {
                "type": "allowed_tools",
                "mode": "auto",
                "tools": [
                    { "type": "function", "name": "spawn_agent", "namespace": "collaboration" },
                    { "type": "function", "name": "read_thread", "namespace": "codex_app" }
                ]
            },
            "input": [
                {
                    "type": "function_call",
                    "call_id": "call-1",
                    "name": "spawn_agent",
                    "namespace": "collaboration",
                    "arguments": "{\"namespace\":\"collaboration\"}"
                },
                {
                    "type": "function_call_output",
                    "call_id": "call-1",
                    "output": "{\"namespace\":\"collaboration\"}"
                },
                {
                    "type": "custom_tool_call",
                    "call_id": "call-2",
                    "name": "custom_collab",
                    "namespace": "collaboration",
                    "input": "collaboration payload"
                },
                {
                    "type": "function_call",
                    "call_id": "call-3",
                    "name": "collaboration.spawn_agent",
                    "arguments": "{}"
                },
                {
                    "type": "function_call",
                    "call_id": "call-4",
                    "name": "collaboration__spawn_agent",
                    "arguments": "{}"
                },
                {
                    "type": "function_call",
                    "call_id": "call-5",
                    "name": "read_thread",
                    "namespace": "codex_app",
                    "arguments": "{}"
                }
            ]
        });

        let context = prepare(
            &codex_headers(),
            &mut body,
            Options {
                optimize: true,
                ..Default::default()
            },
            &[],
        );
        assert!(context.optimized_namespace);
        assert_eq!(body["tools"][0]["name"], OPTIMIZED);
        assert_eq!(body["tools"][1]["name"], "codex_app");
        assert_eq!(body["tool_choice"]["tools"][0]["namespace"], OPTIMIZED);
        assert_eq!(body["tool_choice"]["tools"][1]["namespace"], "codex_app");

        assert_eq!(body["input"][0]["namespace"], OPTIMIZED);
        assert_eq!(body["input"][0]["name"], "spawn_agent");
        assert_eq!(
            body["input"][0]["arguments"],
            "{\"namespace\":\"collaboration\"}"
        );
        assert_eq!(
            body["input"][1]["output"],
            "{\"namespace\":\"collaboration\"}"
        );
        assert_eq!(body["input"][2]["namespace"], OPTIMIZED);
        assert_eq!(body["input"][2]["input"], "collaboration payload");
        assert_eq!(
            body["input"][3]["name"],
            "collaboration-optimize.spawn_agent"
        );
        assert_eq!(
            body["input"][4]["name"],
            "collaboration-optimize__spawn_agent"
        );
        assert_eq!(body["input"][5]["namespace"], "codex_app");

        // Response path restores collaboration-optimize back to collaboration.
        let mut response = json!({
            "type": "response.output_item.done",
            "item": {
                "type": "function_call",
                "call_id": "call-6",
                "name": "spawn_agent",
                "namespace": OPTIMIZED,
                "arguments": "{\"namespace\":\"collaboration-optimize\"}"
            }
        });
        context.restore(&mut response);
        assert_eq!(response["item"]["namespace"], COLLABORATION);
        assert_eq!(
            response["item"]["arguments"],
            "{\"namespace\":\"collaboration-optimize\"}"
        );
    }

    #[test]
    fn namespace_optimization_skips_when_history_has_optimized_conflict() {
        let mut body = json!({
            "tools": collaboration_tools(),
            "input": [
                {
                    "type": "function_call",
                    "call_id": "call-1",
                    "name": "spawn_agent",
                    "namespace": "collaboration",
                    "arguments": "{}"
                },
                {
                    "type": "function_call",
                    "call_id": "call-2",
                    "name": "other_tool",
                    "namespace": "collaboration-optimize",
                    "arguments": "{}"
                }
            ]
        });

        let context = prepare(
            &codex_headers(),
            &mut body,
            Options {
                optimize: true,
                ..Default::default()
            },
            &[],
        );
        assert!(!context.optimized_namespace);
        assert_eq!(body["tools"][0]["name"], COLLABORATION);
        assert_eq!(body["input"][0]["namespace"], COLLABORATION);
        assert_eq!(body["input"][1]["namespace"], OPTIMIZED);
    }

    #[test]
    fn history_namespace_is_untouched_when_optimization_does_not_apply() {
        let mut body = json!({
            "tools": [
                {
                    "type": "namespace",
                    "name": "collaboration",
                    "tools": [{ "type": "function", "name": "other_tool" }]
                }
            ],
            "input": [
                {
                    "type": "function_call",
                    "call_id": "call-1",
                    "name": "other_tool",
                    "namespace": "collaboration",
                    "arguments": "{}"
                }
            ]
        });

        let context = prepare(
            &codex_headers(),
            &mut body,
            Options {
                optimize: true,
                ..Default::default()
            },
            &[],
        );
        assert!(!context.optimized_namespace);
        assert_eq!(body["tools"][0]["name"], COLLABORATION);
        assert_eq!(body["input"][0]["namespace"], COLLABORATION);
    }
}
