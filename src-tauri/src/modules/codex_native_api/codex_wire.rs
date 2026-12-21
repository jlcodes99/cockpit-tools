//! Official Codex request compatibility, separate from identity rewriting and routing.
use axum::http::HeaderMap;
use serde_json::{json, Value};

use super::contract::{Route, ServiceError, WireApi};

#[path = "codex_wire_calls.rs"]
mod calls;
#[path = "codex_wire_headers.rs"]
mod final_headers;
#[path = "codex_wire_lite.rs"]
mod lite;
#[path = "codex_wire_schema.rs"]
mod schema;
pub(super) use final_headers::{finalize_routing_hint, ROUTING_HINT};

pub(super) const LITE_HEADER: &str = "x-openai-internal-codex-responses-lite";

pub(super) fn uses_inline_compaction(route: &Route, compact: bool) -> bool {
    compact
        && route.chatgpt
        && !route.chatgpt_plan
        && route.wire_api == WireApi::Responses
        && route.compact_endpoint.is_none()
        && !super::grok_errors::applies(route)
}

pub(super) fn add_compaction_trigger(body: &mut Value) -> Result<(), ServiceError> {
    let input = body["input"].as_array_mut().ok_or_else(|| {
        ServiceError::new(400, "invalid_compaction_input", "Compaction requires input history")
    })?;
    input.retain(|item| item["type"] != "compaction_trigger");
    input.push(json!({"type":"compaction_trigger"}));
    Ok(())
}

/// A completed compaction item replaces the history before it. Some clients
/// keep that old prefix in the next request as well, defeating compaction and
/// causing an otherwise valid continuation to be rejected as malformed.
/// Pending tool receipts are intentionally left untouched.
pub(super) fn trim_redundant_compacted_history(body: &mut Value) -> bool {
    let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) else { return false; };
    let Some(index) = items.iter().rposition(|item| {
        item["type"] == "compaction"
            && item["encrypted_content"].as_str().is_some_and(|value| !value.trim().is_empty())
    }) else { return false; };
    if index == 0 || index + 1 >= items.len() { return false; }
    let tail = &items[index + 1..];
    if tail.iter().any(|item| matches!(item["type"].as_str(), Some("function_call_output" | "computer_call_output" | "custom_tool_call_output"))) {
        return false;
    }
    if !tail.iter().any(|item| item["role"] == "user" || (item["type"] == "message" && item["role"] == "user")) {
        return false;
    }
    items.drain(..index);
    true
}

pub(super) fn adapt_compaction_response(response: &mut Value) -> Result<(), ServiceError> {
    if !response["output"].as_array().is_some_and(|items| {
        items.iter().any(|item| {
            item["type"] == "compaction"
                && item["encrypted_content"].as_str().is_some_and(|value| !value.is_empty())
        })
    }) {
        return Err(ServiceError::new(
            502, "incomplete_upstream_compaction", "Upstream did not return a compaction item",
        ));
    }
    response["object"] = json!("response.compaction");
    Ok(())
}

pub(super) fn responses_lite(headers: &HeaderMap, body: &Value) -> bool {
    headers
        .get(LITE_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        || lite::metadata_enabled(body)
}

/// CPA applies these helpers after SIWC request rules as well. This public
/// adapter uses upstream HTTP even when the downstream connection is a socket.
/// It must not inherit backend defaults, hosted-tool filtering or backend IDs.
pub(super) fn normalize_plan_tools(body: &mut Value, responses_lite: bool) {
    if responses_lite {
        body["parallel_tool_calls"] = json!(false);
    } else if body.get("parallel_tool_calls").is_some()
        && !body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty())
    {
        if let Some(body) = body.as_object_mut() {
            body.remove("parallel_tool_calls");
        }
    }
    schema::normalize_tools(body);
}

/// Run after the host's image policy and identity mapping, for the selected route.
/// Third-party API-key payloads retain their generation settings and tool schemas.
pub(super) fn normalize(
    headers: &mut HeaderMap,
    body: &mut Value,
    chatgpt: bool,
    compact: bool,
) -> Result<(), ServiceError> {
    normalize_inner(headers, body, chatgpt, compact, false)
}

/// WebSocket preserves Go's parallel-tool default even when no tools are declared.
pub(super) fn normalize_websocket(
    headers: &mut HeaderMap,
    body: &mut Value,
    chatgpt: bool,
) -> Result<(), ServiceError> {
    normalize_inner(headers, body, chatgpt, false, true)
}

/// OpenAI steering accepts only its protocol fields, including API-key routes.
/// Keep client correlation IDs locally; unrelated vendor extensions stay opaque.
pub(super) fn normalize_steering(body: &mut Value, chatgpt: bool, endpoint: &str) {
    let public_openai = reqwest::Url::parse(endpoint).is_ok_and(|url| matches!(url.scheme(), "https" | "wss")
        && url.host_str().is_some_and(|host| host == "api.openai.com" || host.ends_with(".api.openai.com")));
    if (chatgpt || public_openai) && body["type"] == "response.steer" {
        if let Some(object) = body.as_object_mut() {
            object.remove("event_id");
        }
    }
}

fn normalize_inner(
    headers: &mut HeaderMap,
    body: &mut Value,
    chatgpt: bool,
    compact: bool,
    websocket: bool,
) -> Result<(), ServiceError> {
    if chatgpt {
        super::codex_hosted_images::validate(headers, body)?;
        super::codex_hosted_images::normalize(body);
    }
    let streaming = body.get("stream").and_then(Value::as_bool) == Some(true);
    let Some(object) = body.as_object_mut() else {
        return Err(ServiceError::new(
            400,
            "invalid_json",
            "Request body must be a JSON object",
        ));
    };
    if compact {
        object.remove("stream");
    }
    if !chatgpt {
        headers.remove(LITE_HEADER);
        return Ok(());
    }
    if !compact {
        if let Some(Value::String(text)) = object.get("input") {
            object.insert("input".into(), json!([{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}]));
        }
        object.insert("stream".into(), json!(true));
        object.insert("store".into(), json!(false));
        if object.get("parallel_tool_calls") != Some(&Value::Bool(false)) {
            object.insert("parallel_tool_calls".into(), json!(true));
        }
        let mut include = vec!["reasoning.encrypted_content"];
        if let Some(requested) = object.get("include").and_then(Value::as_array) {
            include.extend(
                ["web_search_call.action.sources", "web_search_call.results", "output.encrypted_content"]
                    .into_iter()
                    .filter(|field| requested.iter().any(|item| item.as_str() == Some(*field))),
            );
        }
        object.insert("include".into(), json!(include));
        for field in [
            "max_completion_tokens",
            "temperature",
            "top_p",
            "truncation",
            "prompt_cache_options",
            "prompt_cache_retention",
            "context_management",
            "user",
            "safety_identifier",
        ] {
            object.remove(field);
        }
        if !websocket {
            object.remove("generate");
            let delivery = streaming
                .then(|| {
                    object
                        .get("stream_options")?
                        .get("reasoning_summary_delivery")
                        .cloned()
                })
                .flatten();
            object.remove("stream_options");
            if let Some(delivery) = delivery {
                object.insert(
                    "stream_options".into(),
                    json!({"reasoning_summary_delivery": delivery}),
                );
            }
        }
        if let Some(tier) = object.get("service_tier") {
            let tier = tier.as_str().map(|tier| tier.trim().to_ascii_lowercase());
            match tier.as_deref() {
                Some("priority" | "fast") => {
                    object.insert("service_tier".into(), json!("priority"));
                }
                Some("ultrafast") => {
                    object.insert("service_tier".into(), json!("ultrafast"));
                }
                _ => {
                    object.remove("service_tier");
                }
            }
        }
        if let Some(items) = object.get_mut("input").and_then(Value::as_array_mut) {
            for item in items {
                if item["role"] == "system" {
                    item["role"] = json!("developer");
                }
                if let Some(parts) = item.get_mut("content").and_then(Value::as_array_mut) {
                    for part in parts {
                        if let Some(part) = part.as_object_mut() {
                            part.remove("prompt_cache_breakpoint");
                        }
                    }
                }
            }
        }
        normalize_builtin_tools(body);
    }
    calls::normalize(body);
    super::responses_tool_history::strip_legacy_codex_item_ids(body);
    let object = body.as_object_mut().expect("Object checked above");
    if object.get("instructions").is_none_or(Value::is_null) {
        object.insert("instructions".into(), json!(""));
    }
    super::responses_tool_history::normalize_empty_function_arguments(body);
    let metadata_lite = lite::metadata_enabled(body);
    let header_lite = headers.contains_key(LITE_HEADER);
    let explicit_lite = headers
        .get(LITE_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        || metadata_lite;
    if !websocket {
        if explicit_lite {
            body["parallel_tool_calls"] = json!(false);
        } else if !body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty())
        {
            body.as_object_mut().unwrap().remove("parallel_tool_calls");
        }
        schema::normalize_tools(body);
    }
    if !compact && (header_lite || metadata_lite) {
        body["parallel_tool_calls"] = json!(false);
        if lite::uses_image(body) {
            // Optional image declarations never change the selected protocol.
            // Forced hosted images were rejected before any mutation above.
            if metadata_lite && !header_lite {
                headers.insert(LITE_HEADER, axum::http::HeaderValue::from_static("true"));
            }
        } else {
            lite::filter(body);
            if metadata_lite && !header_lite {
                headers.insert(LITE_HEADER, axum::http::HeaderValue::from_static("true"));
            }
        }
    }
    if websocket {
        if explicit_lite {
            body["parallel_tool_calls"] = json!(false);
        }
        schema::normalize_tools(body);
    }
    Ok(())
}

fn normalize_builtin_tools(body: &mut Value) {
    fn tool(tool: &mut Value) {
        if matches!(
            tool["type"].as_str(),
            Some("web_search_preview" | "web_search_preview_2025_03_11")
        ) {
            tool["type"] = json!("web_search");
        }
    }
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        for entry in tools {
            tool(entry);
        }
    }
    if let Some(choice) = body.get_mut("tool_choice") {
        tool(choice);
        if let Some(tools) = choice.get_mut("tools").and_then(Value::as_array_mut) {
            for entry in tools {
                tool(entry);
            }
        }
    }
}

#[cfg(test)]
mod compact_history_tests {
    use super::*;

    #[test]
    fn trims_prefix_only_for_a_new_user_turn() {
        let mut body = json!({"input":[
            {"type":"message","role":"user","content":"old"},
            {"type":"compaction","encrypted_content":"cipher"},
            {"type":"message","role":"user","content":"new"}
        ]});
        assert!(trim_redundant_compacted_history(&mut body));
        assert_eq!(body["input"].as_array().unwrap().len(), 2);
        assert_eq!(body["input"][0]["type"], "compaction");
    }

    #[test]
    fn keeps_terminal_or_unavailable_compaction() {
        for input in [
            json!([{ "type":"message","role":"user","content":"old" }, { "type":"compaction","encrypted_content":"cipher" }]),
            json!([{ "type":"message","role":"user","content":"old" }, { "type":"compaction","encrypted_content":"" }, { "type":"message","role":"user","content":"new" }]),
        ] {
            let mut body = json!({"input":input.clone()});
            assert!(!trim_redundant_compacted_history(&mut body));
            assert_eq!(body["input"], input);
        }
    }

    #[test]
    fn does_not_trim_pending_tool_receipt() {
        let mut body = json!({"input":[
            {"type":"message","role":"user","content":"old"},
            {"type":"compaction","encrypted_content":"cipher"},
            {"type":"function_call_output","call_id":"call_1","output":"done"}
        ]});
        assert!(!trim_redundant_compacted_history(&mut body));
    }
}
