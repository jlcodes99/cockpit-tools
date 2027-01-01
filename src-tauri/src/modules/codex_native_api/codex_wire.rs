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

/// A standalone compact response is a *window*, not just its encrypted item.
/// Its prefix can carry the only tool declarations, instructions, user messages,
/// or settings. An inline trigger need not carry those tools in its ciphertext.
/// Never infer redundancy from a marker alone. Only collapse an exact duplicate
/// of the entire leading window with the very same identified checkpoint.
pub(super) fn trim_redundant_compacted_history(body: &mut Value) -> bool {
    if ["previous_response_id", "conversation", "conversation_id"]
        .iter()
        .any(|key| body.get(key).is_some_and(|v| !v.is_null()))
    {
        return false;
    }
    let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return false;
    };
    let Some(index) = items.iter().position(|item| item["type"] == "compaction") else {
        return false;
    };
    let window = index + 1;
    // Older checkpoints omit status. Identical partial checkpoints are still incomplete.
    let marker = &items[index];
    if window > (items.len() - 1) / 2
        || marker.get("status").is_some_and(|status| status != "completed")
        || !["id", "encrypted_content"].iter().all(|key| {
            marker[*key].as_str().is_some_and(|s| !s.trim().is_empty())
        })
        || items[window + index] != *marker
        || items[..window] != items[window..2 * window]
    {
        return false;
    }
    // No partial conversations, unrecognised extensions, or in-flight tool
    // pairs. A newer invocation may refer to any of the original item IDs.
    let ordinary = |item: &Value| match item["type"].as_str() {
        Some("message") | None => matches!(item["role"].as_str(),
            Some("user" | "developer" | "system" | "assistant")),
        Some("additional_tools" | "configuration_update") => true,
        _ => false,
    };
    let tail = &items[2 * window..];
    if !items[..index].iter().all(ordinary)
        || !tail.iter().all(ordinary)
        || !tail.iter().any(|item| item["role"] == "user")
    {
        return false;
    }
    items.drain(..window);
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
        let lite_filters_web_search =
            (headers.contains_key(LITE_HEADER) || lite::metadata_enabled(body))
                && !lite::uses_image(body);
        normalize_builtin_tools(body, !lite_filters_web_search);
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

fn normalize_builtin_tools(body: &mut Value, replace_standalone_web_run: bool) {
    fn normalize_preview_type(tool: &mut Value) {
        if matches!(
            tool["type"].as_str(),
            Some("web_search_preview" | "web_search_preview_2025_03_11")
        ) {
            tool["type"] = json!("web_search");
        }
    }
    fn is_standalone_web_run_choice(tool: &Value) -> bool {
        if tool["type"].as_str() != Some("function") {
            return false;
        }
        let name = tool["name"].as_str().map(str::trim);
        let namespace = tool["namespace"].as_str().map(str::trim);
        name == Some("web.run") || (namespace == Some("web") && name == Some("run"))
    }
    fn normalize_choice_entry(entry: &mut Value, replace_standalone_web_run: bool) {
        normalize_preview_type(entry);
        if replace_standalone_web_run && is_standalone_web_run_choice(entry) {
            *entry = json!({"type": "web_search"});
        }
    }
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        for entry in tools.iter_mut() {
            normalize_preview_type(entry);
        }
        if replace_standalone_web_run {
            let mut has_web_search = tools.iter().any(|entry| entry["type"] == "web_search");
            let mut normalized = Vec::with_capacity(tools.len());
            let mut add_web_search = false;
            for mut entry in std::mem::take(tools) {
                if entry["type"] == "function"
                    && entry["name"].as_str().map(str::trim) == Some("web.run")
                {
                    if !has_web_search {
                        normalized.push(json!({"type": "web_search"}));
                        has_web_search = true;
                    }
                    continue;
                }
                if entry["type"] == "namespace"
                    && entry["name"].as_str().map(str::trim) == Some("web")
                {
                    if let Some(children) = entry.get_mut("tools").and_then(Value::as_array_mut) {
                        let before = children.len();
                        children.retain(|child| {
                            !(child["type"] == "function"
                                && child["name"].as_str().map(str::trim) == Some("run"))
                        });
                        if children.len() != before {
                            if children.is_empty() {
                                if !has_web_search {
                                    normalized.push(json!({"type": "web_search"}));
                                    has_web_search = true;
                                }
                                continue;
                            }
                            add_web_search = !has_web_search;
                        }
                    }
                }
                normalized.push(entry);
            }
            if add_web_search && !has_web_search {
                normalized.push(json!({"type": "web_search"}));
            }
            *tools = normalized;
        }
    }
    if let Some(choice) = body.get_mut("tool_choice") {
        normalize_choice_entry(choice, replace_standalone_web_run);
        if let Some(tools) = choice.get_mut("tools").and_then(Value::as_array_mut) {
            for entry in tools {
                normalize_choice_entry(entry, replace_standalone_web_run);
            }
        }
    }
}

#[cfg(test)]
mod compact_history_tests {
    use super::*;

    #[test]
    fn retains_unique_history_before_a_fresh_user_turn() {
        let mut body = json!({"input":[
            {"type":"message","role":"user","content":"old"},
            {"type":"compaction","encrypted_content":"cipher"},
            {"type":"message","role":"user","content":"new"}
        ]});
        let original = body.clone();
        assert!(!trim_redundant_compacted_history(&mut body));
        assert_eq!(body, original);
    }

    #[test]
    fn preserves_compaction_window_with_inline_tools_and_instructions() {
        let mut body = json!({"input":[
            {"type":"message","role":"system","content":"system policy"},
            {"type":"message","role":"developer","content":"current instructions"},
            {"type":"additional_tools","role":"developer","tools":[
                {"type":"function","name":"inspect_file","parameters":{"type":"object"}}
            ]},
            {"type":"message","role":"user","content":"original constraints"},
            {"type":"configuration_update","reasoning":{"effort":"max"}},
            {"type":"function_call","name":"inspect_file","arguments":"{}","call_id":"probe"},
            {"type":"function_call_output","call_id":"probe","output":"already checked"},
            {"type":"compaction","id":"cmp_1","encrypted_content":"opaque-state"},
            {"type":"message","role":"user","content":"continue"}
        ]});
        let original = body.clone();
        assert!(!trim_redundant_compacted_history(&mut body));
        assert_eq!(body, original);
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

    fn duplicated_window() -> Value {
        let mut items = vec![
            json!({"type":"message","role":"developer","content":"preserve instructions"}),
            json!({"type":"additional_tools","tools":[{"type":"function","name":"probe"}]}),
            json!({"type":"message","role":"user","content":"save the complete track"}),
            json!({"type":"compaction","id":"cmp_a","encrypted_content":"opaque"}),
        ];
        items.extend_from_within(..);
        items.push(json!({"type":"configuration_update","reasoning":{"effort":"max"}}));
        items.push(json!({"role":"user","content":"continue"}));
        json!({"input":items, "tools":[{"type":"web_search"}], "instructions":"keep this"})
    }

    #[test]
    fn only_an_exact_repeated_window_is_collapsed_once() {
        for status in [None, Some("completed")] {
            let mut body = duplicated_window();
            if let Some(status) = status {
                for i in [3, 7] {
                    body["input"][i]["status"] = json!(status);
                }
            }
            let mut expected = body.clone();
            expected["input"].as_array_mut().unwrap().drain(..4);
            assert!(trim_redundant_compacted_history(&mut body));
            assert_eq!(body, expected);
            assert!(!trim_redundant_compacted_history(&mut body));
            assert_eq!(body, expected);
        }
    }

    #[test]
    fn identical_unfinished_checkpoints_do_not_replace_history() {
        for status in [json!("in_progress"), json!("failed"), json!("incomplete"), Value::Null] {
            let mut body = duplicated_window();
            for i in [3, 7] {
                body["input"][i]["status"] = status.clone();
            }
            let original = body.clone();
            assert!(!trim_redundant_compacted_history(&mut body), "{status}");
            assert_eq!(body, original);
        }
    }

    #[test]
    fn does_not_trim_pending_tool_receipt() {
        for kind in [
            "function_call_output", "computer_call_output", "custom_tool_call_output",
            "tool_call_output", "mcp_tool_call_output", "tool_search_output",
        ] {
            let mut body = duplicated_window();
            body["input"][8] = json!({"type":kind, "call_id":"call_1", "output":"done"});
            let original = body.clone();
            assert!(!trim_redundant_compacted_history(&mut body), "{kind}");
            assert_eq!(body, original);
        }
    }

    #[test]
    fn incomplete_latest_compaction_does_not_fall_back_to_an_older_marker() {
        let mut body = duplicated_window();
        body["input"][8] = json!({
            "type":"compaction", "id":"cmp_b", "status":"incomplete", "encrypted_content":"partial"
        });
        let original = body.clone();
        assert!(!trim_redundant_compacted_history(&mut body));
        assert_eq!(body, original);
    }

    #[test]
    fn ambiguous_anchored_or_inflight_history_is_preserved() {
        for variant in 0..12 {
            let mut body = duplicated_window();
            match variant {
                0 => body["previous_response_id"] = json!("resp_parent"),
                1 => body["conversation_id"] = json!("conv_owner"),
                2 => body["conversation"] = json!({"id":"conv_owner"}),
                3 => body["input"][7]["id"] = json!("cmp_b"),
                4 => body["input"][7]["encrypted_content"] = json!("new-state"),
                5 => body["input"][5]["tools"][0]["name"] = json!("different"),
                6 => body["input"][4]["content"] = json!("new instructions"),
                7 => body["input"][9] = json!({"type":"function_call_output","call_id":"pending","output":"ok"}),
                8 => body["input"][8] = json!({"type":"context_compaction","encrypted_content":"next"}),
                9 => for i in [3, 7] { body["input"][i]["id"] = Value::Null; },
                10 => for i in [3, 7] { body["input"][i]["encrypted_content"] = json!(" "); },
                _ => for i in [0, 4] { body["input"][i] = json!({"type":"unknown_extension"}); },
            }
            let original = body.clone();
            assert!(!trim_redundant_compacted_history(&mut body), "{variant}");
            assert_eq!(body, original, "{variant}");
        }
    }

    #[test]
    fn chatgpt_route_normalizes_standalone_web_run_to_native_web_search() {
        let mut headers = HeaderMap::new();
        let mut chatgpt_body = json!({
            "model": "gpt-6.3-astra",
            "input": [{"type": "message", "role": "user", "content": "hi"}],
            "tools": [
                {"type": "function", "name": "exec_command", "parameters": {"type": "object"}},
                {
                    "type": "namespace",
                    "name": "web",
                    "description": "Tools in the web namespace.",
                    "tools": [
                        {"type": "function", "name": "run", "parameters": {"type": "object"}}
                    ]
                }
            ],
            "tool_choice": {"type": "function", "namespace": "web", "name": "run"}
        });
        let mut third_party_body = chatgpt_body.clone();

        normalize(&mut headers, &mut chatgpt_body, true, false).unwrap();
        assert_eq!(
            chatgpt_body["tools"],
            json!([
                {"type": "function", "name": "exec_command", "parameters": {"type": "object"}},
                {"type": "web_search"}
            ])
        );
        assert_eq!(chatgpt_body["tool_choice"], json!({"type": "web_search"}));

        normalize(&mut headers, &mut third_party_body, false, false).unwrap();
        assert_eq!(third_party_body["tools"][1]["type"], "namespace");
        assert_eq!(third_party_body["tools"][1]["name"], "web");
        assert_eq!(third_party_body["tools"][1]["tools"][0]["name"], "run");
    }

    #[test]
    fn standalone_web_run_normalization_deduplicates_and_preserves_sibling_tools() {
        let mut dedup_body = json!({
            "tools": [
                {"type": "web_search"},
                {"type": "function", "name": "web.run", "parameters": {"type": "object"}}
            ],
            "tool_choice": {
                "type": "allowed_tools",
                "mode": "auto",
                "tools": [{"type": "function", "name": "web.run"}]
            }
        });
        normalize_builtin_tools(&mut dedup_body, true);
        assert_eq!(dedup_body["tools"], json!([{"type": "web_search"}]));
        assert_eq!(
            dedup_body["tool_choice"]["tools"],
            json!([{"type": "web_search"}])
        );

        let mut sibling_body = json!({
            "tools": [
                {
                    "type": "namespace",
                    "name": "web",
                    "tools": [
                        {"type": "function", "name": "run", "parameters": {"type": "object"}},
                        {"type": "function", "name": "fetch", "parameters": {"type": "object"}}
                    ]
                }
            ]
        });
        normalize_builtin_tools(&mut sibling_body, true);
        assert_eq!(
            sibling_body["tools"],
            json!([
                {
                    "type": "namespace",
                    "name": "web",
                    "tools": [
                        {"type": "function", "name": "fetch", "parameters": {"type": "object"}}
                    ]
                },
                {"type": "web_search"}
            ])
        );
    }

    #[test]
    fn chatgpt_responses_lite_preserves_standalone_web_run() {
        let mut headers = HeaderMap::new();
        headers.insert(LITE_HEADER, axum::http::HeaderValue::from_static("true"));
        let mut lite_body = json!({
            "model": "gpt-6.3-astra",
            "input": [{"type": "message", "role": "user", "content": "hi"}],
            "tools": [
                {
                    "type": "namespace",
                    "name": "web",
                    "tools": [
                        {"type": "function", "name": "run", "parameters": {"type": "object"}}
                    ]
                }
            ],
            "tool_choice": {"type": "function", "namespace": "web", "name": "run"}
        });
        normalize(&mut headers, &mut lite_body, true, false).unwrap();
        assert_eq!(lite_body["tools"][0]["type"], "namespace");
        assert_eq!(lite_body["tools"][0]["name"], "web");
        assert_eq!(lite_body["tools"][0]["tools"][0]["name"], "run");
        assert_eq!(
            lite_body["tool_choice"],
            json!({"type": "function", "namespace": "web", "name": "run"})
        );
    }
}
