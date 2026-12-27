//! Compatibility fixes require an explicit pre-execution rejection, never a guess.
use super::{
    chat,
    contract::{Route, ServiceError},
};
use serde_json::{json, Value};

pub(super) fn ingress(mut body: Value) -> Result<Value, ServiceError> {
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        items.retain(|item| !super::workbuddy_delegate_protocol::switch_notice(item));
    }
    let native = body.get("input").is_some_and(|input| !input.is_null());
    if !native
        && body["messages"]
            .as_array()
            .is_some_and(|messages| !messages.is_empty())
    {
        // Preserve only the native fields the Chat adapter consumes. Do not
        // clone the entire conversation just to restore a few declarations.
        let template = if body.get("prompt").is_some_and(|prompt| !prompt.is_string()) {
            body.as_object_mut().unwrap().remove("prompt")
        } else {
            None
        };
        let stream_options = body.as_object_mut().unwrap().remove("stream_options");
        let native_choice = body
            .get("tool_choice")
            .filter(|choice| {
                matches!(choice["type"].as_str(), Some("function" | "custom"))
                    && choice.get("function").is_none()
                    && choice.get("custom").is_none()
            })
            .cloned();
        let mut native_tools = Vec::new();
        if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
            for (index, tool) in tools.iter_mut().enumerate() {
                if tool["type"] == "function" && tool.get("function").is_none() {
                    native_tools.push((index, tool.clone()));
                    let mut function = tool.as_object().unwrap().clone();
                    function.remove("type");
                    *tool = json!({"type":"function","function":function});
                }
            }
        }
        body = chat::prepare_responses_ingress(body)?.responses;
        if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
            for (index, tool) in native_tools {
                tools[index] = tool;
            }
        }
        if let Some(template) = template {
            body["prompt"] = template;
        }
        if let Some(choice) = native_choice {
            body["tool_choice"] = choice;
        }
        if let Some(mut options) = stream_options {
            if let Some(object) = options.as_object_mut() {
                object.remove("include_usage");
            }
            if !options.as_object().is_some_and(|object| object.is_empty()) {
                body["stream_options"] = options;
            }
        }
        body.as_object_mut().unwrap().remove("previous_response_id");
    }
    if let Some(object) = body.as_object_mut() {
        object.remove("messages");
        object.remove("commands");
        if object.get("prompt").is_some_and(Value::is_string) {
            let prompt = object.remove("prompt").unwrap();
            if object.get("input").is_none_or(Value::is_null) {
                object.insert("input".into(), prompt);
            }
        }
    }
    Ok(body)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Repair {
    Reasoning(super::encrypted_reasoning::Repair),
    PersistentEffort,
    ReasoningEffortMax,
    Remove(String),
    RemoveAll(Vec<String>),
    Status(String),
    NullContent(usize),
    Schema(String),
}
impl Repair {
    fn apply(&self, body: &mut Value) -> bool {
        match self {
            Self::Reasoning(repair) => repair.apply(body),
            Self::PersistentEffort => body.get_mut("reasoning")
                .and_then(Value::as_object_mut)
                .is_some_and(|reasoning| reasoning.remove("effort").is_some()),
            Self::ReasoningEffortMax => body
                .pointer_mut("/reasoning/effort")
                .filter(|effort| effort.as_str() == Some("ultra"))
                .map(|effort| {
                    *effort = Value::String("max".into());
                    true
                })
                .unwrap_or(false),
            Self::Remove(pointer) => {
                let Some((parent, key)) = pointer.rsplit_once('/') else {
                    return false;
                };
                body.pointer_mut(parent)
                    .and_then(Value::as_object_mut)
                    .is_some_and(|object| object.remove(key).is_some())
            }
            Self::RemoveAll(pointers) => pointers.iter().fold(false, |changed, pointer| {
                Self::Remove(pointer.clone()).apply(body) | changed
            }),
            Self::Status(kind) => {
                let mut changed = false;
                for item in body["input"].as_array_mut().into_iter().flatten() {
                    if item["type"].as_str() == Some(kind) {
                        changed |= item
                            .as_object_mut()
                            .is_some_and(|object| object.remove("status").is_some());
                    }
                }
                changed
            }
            Self::NullContent(index) => {
                let Some(item) = body
                    .get_mut("input")
                    .and_then(Value::as_array_mut)
                    .and_then(|input| input.get_mut(*index))
                else {
                    return false;
                };
                if item.get("content") != Some(&Value::Null) {
                    return false;
                }
                if item["type"] == "reasoning" {
                    item.as_object_mut().unwrap().remove("content");
                } else if item["type"] == "message" || item["role"].is_string() {
                    item["content"] = json!("");
                } else {
                    return false;
                }
                true
            }
            Self::Schema(pointer) => {
                let Some(schema) = body.pointer_mut(pointer).and_then(Value::as_object_mut) else {
                    return false;
                };
                if schema.get("type").is_some_and(|v| !v.is_null()) {
                    return false;
                }
                schema.insert("type".into(), json!("object"));
                true
            }
        }
    }
}
fn rejects_restored_tools(event: &Value, original: &Value, added_parallel: bool) -> bool {
    let error = super::diagnostics::error_object(event);
    // A provider can acknowledge execution without returning output tokens.
    for envelope in [event, &event["body"], &event["response"], &event["body"]["response"], error] {
        if ["executed", "execution_started"].iter().any(|field| {
            envelope.get(*field).is_some_and(|value| value != false)
        }) {
            return false;
        }
    }
    let code = error["code"].as_str().unwrap_or_default();
    if code == "unsupported_tool_choice" {
        return original.get("tool_choice").is_none();
    }
    let message = error["message"].as_str().unwrap_or_default().to_ascii_lowercase();
    let unsupported = matches!(code, "unsupported_parameter" | "unknown_parameter" | "unsupported_value")
        || message.contains("unsupported parameter") || message.contains("unknown parameter")
        || message.contains("not supported");
    if !unsupported { return false; }
    match parameter(error).as_deref() {
        Some("tool_choice") => original.get("tool_choice").is_none(),
        Some("parallel_tool_calls") => added_parallel && original.get("parallel_tool_calls").is_none(),
        Some("tools") => true,
        _ => false,
    }
}

#[test]
fn compaction_fallback_needs_a_rejection_of_the_injected_parameter() {
    let error = json!({"error":{"code":"unsupported_value","param":"tool_choice"}});
    assert!(rejects_restored_tools(&error, &json!({"tools":[]}), false));
    assert!(!rejects_restored_tools(&error, &json!({"tool_choice":"none"}), false));
    assert!(!rejects_restored_tools(&json!({"error":{"code":"unsupported_tool_choice","execution_started":true}}), &json!({}), false));
    assert!(!rejects_restored_tools(&json!({"error":{"code":"unsupported_parameter","param":"other"}}), &json!({}), false));
    let parallel = json!({"error":{"code":"unsupported_parameter","param":"parallel_tool_calls"}});
    assert!(!rejects_restored_tools(&parallel, &json!({}), false));
    assert!(rejects_restored_tools(&parallel, &json!({}), true));
}

fn parameter(error: &Value) -> Option<String> {
    let object = super::diagnostics::error_object(error);
    if let Some(param) = object["param"].as_str().filter(|v| !v.is_empty()) {
        return Some(param.to_ascii_lowercase());
    }
    let message = object["message"].as_str()?.to_ascii_lowercase();
    let regex = regex::Regex::new(r#"(?:unknown|unsupported) parameter\s*[:=]?\s*["']?([a-z_]+(?:\[\d+\])?(?:\.[a-z_]+(?:\[\d+\])?)*)"#).ok()?;
    regex.captures(&message).map(|c| c[1].to_owned())
}
fn pointer(param: &str) -> Option<String> {
    let regex = regex::Regex::new(r"^[a-z_]+(?:\[\d+\])?(?:\.[a-z_]+(?:\[\d+\])?)*$").ok()?;
    regex.is_match(param).then(|| {
        format!(
            "/{}",
            param.replace('[', "/").replace(']', "").replace('.', "/")
        )
    })
}

/// Optional request hints that never change what the model is asked to do.
/// Strict upstreams that reject one of them by name can safely receive the
/// request again without it.
const OPTIONAL_HINT_FIELDS: &[&str] = &[
    "client_metadata",
    "metadata",
    "prompt_cache_key",
    "prompt_cache_retention",
    "safety_identifier",
    "service_tier",
    "verbosity",
];

/// Google's OpenAI-compatible endpoint lists every rejected top-level field in one
/// 400: `Invalid JSON payload received. Unknown name "x": Cannot find field.`
/// Nested names carry an `at '<path>'` suffix and are intentionally not matched.
fn unknown_name_repair(body: &Value, message: &str) -> Option<Repair> {
    static UNKNOWN_NAME_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = UNKNOWN_NAME_RE.get_or_init(|| {
        regex::Regex::new(r#"Unknown name "([a-z_]+)": Cannot find field"#)
            .expect("valid Google Unknown name regex")
    });
    let mut pointers = Vec::new();
    for captures in regex.captures_iter(message) {
        let name = &captures[1];
        let pointer = format!("/{name}");
        if OPTIONAL_HINT_FIELDS.contains(&name)
            && body.get(name).is_some()
            && !pointers.contains(&pointer)
        {
            pointers.push(pointer);
        }
    }
    (!pointers.is_empty()).then_some(Repair::RemoveAll(pointers))
}

fn named_null_schema_repair(body: &Value, message: &str) -> Option<Repair> {
    let (name, detail) = message
        .strip_prefix("Invalid schema for function '")?
        .split_once("': ")?;
    if detail.trim_end_matches('.')
        != r#"schema must be a JSON Schema of 'type: "object"', got 'type: null'"#
    {
        return None;
    }
    let mut matches = body["tools"]
        .as_array()?
        .iter()
        .enumerate()
        .filter(|(_, tool)| tool["type"] == "function" && tool["name"].as_str() == Some(name));
    let (index, tool) = matches.next()?;
    if matches.next().is_some()
        || !tool["parameters"].is_object()
        || !tool["parameters"]["type"].is_null()
    {
        return None;
    }
    Some(Repair::Schema(format!("/tools/{index}/parameters")))
}

// A plain disabled effort is also valid outside Persistent. Recognize the
// structured deadline or Codex's developer envelope, never quoted user text.
fn persistent_request(body: &Value) -> bool {
    if let Some(setting) = body["reasoning"]["experimental"].get("persistent") {
        return super::reasoning_diagnostics::persistent_deadline(setting);
    }
    let marker = |text: &str| {
        text.trim().strip_prefix("<persistent_mode>")
            .and_then(|content| content.strip_suffix("</persistent_mode>"))
            .is_some_and(|content| !content.trim().is_empty())
    };
    body["input"].as_array().is_some_and(|items| items.iter().any(|item| {
        if item["role"] != "developer" { return false; }
        let content = &item["content"];
        content.as_str().is_some_and(marker) || content.as_array().is_some_and(|parts| {
            parts.iter().any(|part| part["type"] == "input_text" && part["text"].as_str().is_some_and(marker))
        })
    }))
}

// Codex sends "disabled" for Persistent mode. Some Astra backends reject that
// sentinel. Keep the client's clock, deadline, tools and history on the retry.
fn persistent_effort_repair(route: &Route, body: &Value, event: &Value) -> Option<Repair> {
    if !route.chatgpt
        || route.chatgpt_plan
        || route.wire_api != super::contract::WireApi::Responses
        || super::grok_errors::applies(route)
        || route.model != "gpt-6.3-astra"
        || body["model"] != "gpt-6.3-astra"
        || body["reasoning"]["effort"] != "disabled"
        || !persistent_request(body)
    {
        return None;
    }
    let error = super::diagnostics::error_object(event);
    if error["code"] != "unsupported_value"
        || !(error["param"].is_null() || error["param"] == "reasoning.effort")
        || !error["message"].as_str()?.starts_with(
            "Unsupported value: 'disabled' is not supported with the 'gpt-6.3-astra' model.",
        )
    {
        return None;
    }
    Some(Repair::PersistentEffort)
}

// Match only the complete HTTP validation envelope actually observed. In
// particular, an embedded error next to output/usage or an execution marker
// (even one nested in the error itself) cannot authorize another send.
fn validation_rejection(event: &Value, param: &str, message: &str) -> bool {
    let error = &event["error"];
    event.as_object().is_some_and(|o| o.len() == 1)
        && error.as_object().is_some_and(|o| o.len() == 4)
        && error["type"] == "invalid_request_error"
        && error["code"] == "invalid_value"
        && error["param"] == param
        && error["message"] == message
}

pub(super) fn native_astra(route: &Route) -> bool {
    route.chatgpt
        && !route.chatgpt_plan
        && route.wire_api == super::contract::WireApi::Responses
        && route.model == "gpt-6.3-astra"
        && !super::grok_errors::applies(route)
}

// Codex's UI preset is not a general instruction to rewrite every request.
// Keep the first send intact. Allow exactly the observed list of valid efforts.
fn reasoning_effort_max_repair(body: &Value, error: &Value) -> Option<Repair> {
    (body["model"] == "gpt-6.3-astra"
        && body["reasoning"]["effort"] == "ultra"
        && validation_rejection(error, "reasoning.effort",
            "Invalid value: 'ultra'. Supported values are: 'none', 'minimal', 'low', 'medium', 'high', 'xhigh', and 'max'."))
        .then_some(Repair::ReasoningEffortMax)
}

fn contains_inline_audio(parts: &Value) -> bool {
    parts.as_array().is_some_and(|parts| parts.iter().any(|part| {
        part["type"] == "input_audio" && part["audio_url"].as_str().is_some_and(|url| {
            url.strip_prefix("data:audio/")
                .and_then(|rest| rest.split_once(";base64,"))
                .is_some_and(|(format, data)| !format.trim().is_empty() && !data.trim().is_empty())
        })
    }))
}

/// Media emitted by a client tool is carried by the result's output array.
/// Never parse text, arguments, opaque references or tool schemas as media.
/// The full identity and portability checks in mapping still run afterwards.
fn has_replayable_audio_input(body: &Value) -> bool {
    let Some(items) = body["input"].as_array() else { return false };
    let mut tool_audio = false;
    for item in items {
        match item["type"].as_str() {
            Some("message") | None if item["role"] == "user"
                && contains_inline_audio(&item["content"]) => return true,
            Some("function_call_output" | "custom_tool_call_output")
                if item["call_id"].as_str().is_some_and(|id| !id.trim().is_empty())
                    && contains_inline_audio(&item["output"]) => tool_audio = true,
            _ => {}
        }
    }
    tool_audio && super::identity::rebuild::paired_tools(items)
}

/// This signal is only for a checked capability replacement. It never
/// authorizes deleting audio, retrying a transient failure, or cooling a key.
pub(super) fn audio_rejection(
    prepared: &super::mapping::Prepared,
    status: u16,
    event: &Value,
) -> bool {
    status == 400
        && validation_rejection(event, "input", "Audio input is not supported by this model.")
        && native_astra(&prepared.route)
        && prepared.capability_fallback_enabled
        && !prepared.compact
        && prepared.raw_chat.is_none()
        && prepared.image_route_request.is_none()
        && !prepared.transport_pinned
        && prepared.execution.selected_account().is_none()
        && prepared.request.target_account_id.is_none()
        && prepared.request.auxiliary.is_none()
        && prepared.request.required_capabilities.iter().any(|id| id == "audio_input")
        && has_replayable_audio_input(&prepared.body)
}

fn repair(body: &Value, error: &Value) -> Option<Repair> {
    // Google wraps its error envelope in a one-element array.
    let error = error.as_array().and_then(|errors| errors.first()).unwrap_or(error);
    let error = super::diagnostics::error_object(error);
    let code = error["code"].as_str().unwrap_or_default();
    let message = error["message"].as_str().unwrap_or_default();
    if let Some(repair) = unknown_name_repair(body, message) {
        return Some(repair);
    }
    if matches!(code, "" | "invalid_request_error" | "invalid_function_parameters") {
        if let Some(repair) = named_null_schema_repair(body, message) {
            return Some(repair);
        }
    }
    let message = message.to_ascii_lowercase();
    let param = parameter(error)?;
    let pointer = pointer(&param)?;
    let explicit = matches!(code, "unknown_parameter" | "unsupported_parameter")
        || message.contains("unknown parameter")
        || message.contains("unsupported parameter");
    if explicit && matches!(param.as_str(), "max_output_tokens" | "truncation") {
        return Some(Repair::Remove(pointer));
    }
    if code == "invalid_function_parameters"
        && message.contains("type")
        && message.contains("none")
        && pointer.starts_with("/tools/")
        && pointer.ends_with("/parameters")
    {
        return Some(Repair::Schema(pointer));
    }
    if param.ends_with("prompt_cache_breakpoint")
        && (code == "invalid_parameter" || message.contains("not supported on this model"))
    {
        return Some(Repair::Remove(pointer));
    }
    // Some upstream nodes intermittently reject the hosted web-search
    // `indexed_web_access` declaration that other nodes accept. Only drop
    // it after the upstream names it explicitly; pre-stripping would
    // silently downgrade indexed search on every request.
    if explicit {
        if let Some(rest) = param.strip_prefix("tools[") {
            if let Some((index, "indexed_web_access")) = rest.split_once("].") {
                if let Ok(index) = index.parse::<usize>() {
                    let tool = body["tools"].as_array().and_then(|tools| tools.get(index));
                    if matches!(
                        tool.and_then(|tool| tool["type"].as_str()),
                        Some("web_search" | "web_search_preview" | "web_search_preview_2025_03_11")
                    ) && tool.is_some_and(|tool| tool.get("indexed_web_access").is_some())
                    {
                        return Some(Repair::Remove(pointer));
                    }
                }
            }
        }
    }
    let rest = param.strip_prefix("input[")?;
    let (index, field) = rest.split_once("].")?;
    let index = index.parse::<usize>().ok()?;
    let item = body["input"].as_array()?.get(index)?;
    match field {
        "status" if explicit => Some(
            item["type"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or(Repair::Remove(pointer), |kind| {
                    Repair::Status(kind.to_owned())
                }),
        ),
        "namespace"
            if explicit
                && matches!(
                    item["type"].as_str(),
                    Some(
                        "function_call"
                            | "function_call_output"
                            | "custom_tool_call"
                            | "custom_tool_call_output"
                    )
                ) =>
        {
            Some(Repair::Remove(pointer))
        }
        "content"
            if matches!(code, "invalid_type" | "invalid_request_error" | "")
                && message.contains("null")
                && message.contains(&param) =>
        {
            Some(Repair::NullContent(index))
        }
        "content"
            if code == "array_above_max_length"
                && message.contains("maximum length 0")
                && message.contains(&param)
                && item["type"] == "reasoning" =>
        {
            Some(Repair::Remove(pointer))
        }
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Budget {
    attempts: u8,
    restored_tools: bool,
    rejected_tools: bool,
    last_tools_fallback: bool,
    reasoning_repaired: bool,
    last_reasoning: bool,
    repairs: Vec<(String, String, Repair)>,
}
impl Budget {
    pub fn reason(&self) -> &'static str {
        if self.last_tools_fallback { return "compaction_tools_fallback"; }
        match self.repairs.last() {
            Some((_, _, Repair::PersistentEffort)) => "persistent_effort_omitted_on_retry",
            Some((_, _, Repair::ReasoningEffortMax)) => "reasoning_effort_ultra_fallback_to_max",
            Some((_, _, Repair::Reasoning(_))) => "encrypted_reasoning_repaired",
            _ => "unsupported_field_repaired",
        }
    }
    pub fn commit_reasoning(&self, prepared: &mut super::mapping::Prepared) {
        if !self.last_reasoning { return; }
        let Some((_,_,Repair::Reasoning(repair))) = self.repairs.last() else { return; };
        let mut replay = prepared.replay_body().clone();
        repair.apply(&mut replay);
        if let Some(plan) = &mut prepared.rebuild_plan { repair.apply(&mut plan.body); }
        prepared.bridge_body = Some(replay);
        prepared.binding.repair_rejected_reasoning(repair);
        // Keep the wire template unchanged: earlier indexed field repairs must
        // run before this removal on every send, including subsequent repairs.
        let mut outbound = prepared.body.clone();
        self.apply(&prepared.route, &mut outbound);
        prepared.binding.retain_transmitted_input_blobs(&outbound);
    }
    pub fn apply(&self, route: &Route, body: &mut Value) {
        for (account, model, repair) in &self.repairs {
            if account == &route.account_id && model == &route.model {
                repair.apply(body);
            }
        }
    }

    pub fn attempt_body(&mut self, prepared: &super::mapping::Prepared) -> Value {
        let mut body = prepared.body.clone();
        self.restored_tools = !self.rejected_tools && prepared.compaction_tools.as_ref()
            .is_some_and(|injection| injection.apply(prepared, &mut body));
        body
    }

    pub fn rejected_for(&mut self, prepared: &super::mapping::Prepared, body: &Value, status: u16, event: &Value) -> bool {
        if status != 400 || self.attempts >= 6 || super::bootstrap::http_execution_observed(event) {
            return false;
        }
        let route = &prepared.route;
        let ordinary = !prepared.compact && prepared.raw_chat.is_none()
            && prepared.image_route_request.is_none();
        let allow_reasoning = ordinary && !prepared.source_headers.contains_key("conversation_id");
        self.last_reasoning = false;
        self.last_tools_fallback = false;
        if self.restored_tools && !self.rejected_tools && prepared.compaction_tools.as_ref().is_some_and(|injection| {
            rejects_restored_tools(event, &prepared.body, injection.adds_parallel_tool_calls())
        }) {
            self.attempts += 1;
            self.last_tools_fallback = true;
            self.rejected_tools = true;
            return true;
        }
        let reasoning = (allow_reasoning && !self.reasoning_repaired && route.wire_api == super::contract::WireApi::Responses && !route.chatgpt_plan)
            .then(|| super::encrypted_reasoning::Repair::rejected(body, event)).flatten();
        let reasoning_effort = (ordinary && native_astra(route))
            .then(|| reasoning_effort_max_repair(body, event))
            .flatten();
        let Some(repair) = reasoning
            .map(Repair::Reasoning)
            .or(reasoning_effort)
            .or_else(|| ordinary.then(|| persistent_effort_repair(route, body, event)).flatten())
            .or_else(|| repair(body, event))
        else {
            return false;
        };
        let key = (route.account_id.clone(), route.model.clone(), repair);
        if self.repairs.contains(&key) || !key.2.apply(&mut body.clone()) {
            return false;
        }
        self.attempts += 1;
        self.last_reasoning = matches!(&key.2, Repair::Reasoning(_));
        self.reasoning_repaired |= self.last_reasoning;
        self.repairs.push(key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retries_ultra_as_max_only_after_explicit_supported_values_error() {
        let body = json!({"model":"gpt-6.3-astra","reasoning":{"effort":"ultra"}});
        let error = json!({
            "error": {
                "type": "invalid_request_error",
                "code": "invalid_value",
                "param": "reasoning.effort",
                "message": "Invalid value: 'ultra'. Supported values are: 'none', 'minimal', 'low', 'medium', 'high', 'xhigh', and 'max'."
            }
        });
        let repair = reasoning_effort_max_repair(&body, &error)
            .expect("explicit ultra rejection should be repairable");
        assert_eq!(repair, Repair::ReasoningEffortMax);

        let mut retry = body.clone();
        assert!(repair.apply(&mut retry));
        assert_eq!(retry.pointer("/reasoning/effort"), Some(&json!("max")));
        assert!(!repair.apply(&mut retry));
        for (path, value) in [
            ("/error/message", "Both 'ultra' and 'max' are unsupported."),
            ("/error/type", "permission_error"),
            ("/error/code", "unsupported_value"),
            ("/error/param", "input"),
        ] {
            let mut other = error.clone();
            *other.pointer_mut(path).unwrap() = json!(value);
            assert!(reasoning_effort_max_repair(&body, &other).is_none());
        }
        let mut started = error.clone();
        started["error"]["execution_started"] = json!(true);
        assert!(reasoning_effort_max_repair(&body, &started).is_none());
        let mut other = body.clone();
        other["model"] = json!("different-model");
        assert!(reasoning_effort_max_repair(&other, &error).is_none());
    }

    #[test]
    fn does_not_change_ultra_for_unrelated_errors() {
        let body = json!({"model":"gpt-6.3-astra","reasoning":{"effort":"ultra"}});
        let error = json!({
            "error": {
                "code": "invalid_value",
                "param": "reasoning.effort",
                "message": "The account is temporarily unavailable"
            }
        });
        assert!(reasoning_effort_max_repair(&body, &error).is_none());
    }

    #[test]
    fn removes_indexed_web_access_only_after_explicit_rejection() {
        let body = json!({"tools":[
            {"type":"function","name":"shell"},
            {"type":"web_search","external_web_access":true,"indexed_web_access":true}
        ]});
        let error = json!({"error":{
            "code":"unknown_parameter",
            "param":"tools[1].indexed_web_access",
            "message":"Unknown parameter: 'tools[1].indexed_web_access'."
        }});
        let repair = repair(&body, &error).expect("explicit rejection should be repairable");
        let mut retry = body.clone();
        assert!(repair.apply(&mut retry));
        assert!(retry["tools"][1].get("indexed_web_access").is_none());
        assert_eq!(retry["tools"][1]["external_web_access"], json!(true));
        assert!(!repair.apply(&mut retry));
    }

    #[test]
    fn grok_keeps_indexed_web_access_until_the_upstream_rejects_it() {
        let (mut body, _) = super::super::grok_wire::prepare(json!({"tools":[{
            "type":"web_search_preview","external_web_access":true,
            "indexed_web_access":true,"search_context_size":"low"
        }]})).unwrap();
        assert_eq!(body["tools"][0], json!({"type":"web_search","indexed_web_access":true}));
        let error = json!({"error":{"code":"unsupported_parameter","param":"tools[0].indexed_web_access"}});
        assert!(repair(&body, &error).unwrap().apply(&mut body));
        assert_eq!(body["tools"][0], json!({"type":"web_search"}));
    }

    #[test]
    fn keeps_indexed_web_access_without_explicit_rejection() {
        let body = json!({"tools":[
            {"type":"web_search","external_web_access":true,"indexed_web_access":true}
        ]});
        for error in [
            json!({"error":{"code":"rate_limit_exceeded","param":"tools[0].indexed_web_access","message":"slow down"}}),
            json!({"error":{"code":"unknown_parameter","param":"tools[0].external_web_access","message":"Unknown parameter"}}),
        ] {
            assert!(repair(&body, &error).is_none());
        }
        // Same field name on a function tool is not the hosted declaration.
        let function_body = json!({"tools":[{"type":"function","indexed_web_access":true}]});
        let error = json!({"error":{
            "code":"unknown_parameter",
            "param":"tools[0].indexed_web_access",
            "message":"Unknown parameter: 'tools[0].indexed_web_access'."
        }});
        assert!(repair(&function_body, &error).is_none());
        // Field absent: nothing to repair.
        let absent = json!({"tools":[{"type":"web_search"}]});
        assert!(repair(&absent, &error).is_none());
    }

    #[test]
    fn does_not_change_other_reasoning_levels() {
        let body = json!({"model":"gpt-6.3-astra","reasoning":{"effort":"max"}});
        let error = json!({
            "error": {
                "code": "invalid_value",
                "param": "reasoning.effort",
                "message": "Invalid value: 'max'. Supported values are: 'none', 'minimal'."
            }
        });
        assert!(reasoning_effort_max_repair(&body, &error).is_none());
    }
}
