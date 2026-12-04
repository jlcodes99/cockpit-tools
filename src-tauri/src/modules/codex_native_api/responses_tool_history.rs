//! Final-wire compatibility for historical Codex input items.
//! Apply only to the upstream request copy, after source/owner/checkpoint proof.
use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

/// Some clients serialize parameter-less historical function calls as a blank
/// arguments string. Strict Responses servers require valid JSON. Do not repair
/// nonblank malformed JSON, synthesize missing calls/results, or touch signed
/// history: those require the original caller/upstream to resolve the failure.
pub(super) fn normalize_empty_function_arguments(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        if item.get("type").and_then(Value::as_str) != Some("function_call") || opaque_call(item) {
            continue;
        }
        if item
            .get("arguments")
            .and_then(Value::as_str)
            .is_some_and(|raw| raw.trim().is_empty())
        {
            item["arguments"] = json!("{}");
        }
    }
}

/// Restore the text kept in a client-compatible reasoning summary for DeepSeek.
/// Only the inline upstream copy changes. An opaque item without text stays opaque.
pub(super) fn restore_deepseek_reasoning_text(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input.iter_mut().filter(|item| item["type"] == "reasoning") {
        if !item["content"].is_null() && !item["content"].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let Some(summary) = item["summary"].as_array() else {
            continue;
        };
        let text = summary
            .iter()
            .filter(|part| part["type"] == "summary_text")
            .filter_map(|part| part["text"].as_str())
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>();
        if !text.is_empty() {
            item["content"] = json!([{"type":"reasoning_text","text":text.join("\n")}]);
        }
    }
}

/// DeepSeek accepts plaintext reasoning content. Its UUID-index marker is
/// not an encrypted payload, and must not replace valid plaintext history.
pub(super) fn normalize_deepseek_reasoning_history(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        if item["type"] != "reasoning"
            || !item["content"].as_array().is_some_and(|parts| {
                !parts.is_empty() && parts.iter().all(|part| {
                    part["type"] == "reasoning_text"
                        && part["text"].as_str().is_some_and(|text| !text.trim().is_empty())
                })
            })
        {
            continue;
        }
        let placeholder = item["encrypted_content"]
            .as_str()
            .is_some_and(super::deepseek_responses::is_reasoning_placeholder);
        if placeholder {
            item.as_object_mut().expect("reasoning item is an object").remove("encrypted_content");
        }
    }
}

pub(super) fn deepseek_rejected_missing_reasoning(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    message.contains("reasoning_text") && message.contains("must be passed back")
}

/// DeepSeek requires results immediately after the entire batch of calls.
/// Repair inline history only; continuation references may own results outside this request.
pub(super) fn normalize_deepseek_tool_history(body: &mut Value) {
    if !body["previous_response_id"].is_null() || !body["conversation"].is_null() {
        return;
    }
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    if input.iter().any(|item| item["type"] == "item_reference") {
        return;
    }
    let mut occurrences = HashMap::new();
    for (index, item) in input.iter().enumerate() {
        if let Some(id) = item["call_id"].as_str() {
            let (count, last) = occurrences.entry(id).or_insert((0usize, index));
            *count += 1;
            *last = index;
        }
    }
    let mut batches = HashMap::new();
    let mut moved_outputs = HashSet::new();
    let mut batch_start = 0;
    while batch_start < input.len() {
        let batch_len = input[batch_start..]
            .iter()
            .take_while(|item| {
                matches!(item["type"].as_str(), Some("function_call" | "custom_tool_call"))
            })
            .count();
        if batch_len == 0 {
            batch_start += 1;
            continue;
        }
        let batch_end = batch_start + batch_len;
        let pairs = (batch_start..batch_end)
            .map(|index| {
                let call = &input[index];
                let output_type = match call["type"].as_str() {
                    Some("function_call") if call["arguments"].is_string() => "function_call_output",
                    Some("custom_tool_call") if call["input"].is_string() => "custom_tool_call_output",
                    _ => return None,
                };
                let id = call["call_id"].as_str().filter(|id| !id.trim().is_empty())?;
                if !call["name"].as_str().is_some_and(|name| !name.is_empty()) || opaque_call(call) {
                    return None;
                }
                match occurrences[id] {
                    (1, _) if output_type == "function_call_output" => Some((id, None)),
                    (2, output) if output >= batch_end
                        && input[output]["type"] == output_type
                        && !opaque_call(&input[output]) =>
                    {
                        Some((id, Some(output)))
                    }
                    _ => None,
                }
            })
            .collect::<Option<Vec<_>>>();
        batch_start = batch_end;
        let Some(pairs) = pairs else {
            continue;
        };
        let mut outputs: Vec<_> = pairs.iter().filter_map(|(_, output)| *output).collect();
        outputs.sort_unstable();
        let missing: Vec<_> = pairs
            .into_iter()
            .filter_map(|(id, output)| output.is_none().then(|| id.to_owned()))
            .collect();
        if missing.is_empty() && outputs.iter().copied().eq(batch_end..batch_end + outputs.len()) {
            continue;
        }
        moved_outputs.extend(outputs.iter().copied());
        batches.insert(batch_end - 1, (outputs, missing));
    }
    if batches.is_empty() {
        return;
    }
    let mut original = std::mem::take(input);
    input.reserve(original.len());
    for index in 0..original.len() {
        if moved_outputs.contains(&index) {
            continue;
        }
        input.push(original[index].take());
        if let Some((outputs, missing)) = batches.remove(&index) {
            input.extend(outputs.into_iter().map(|output| original[output].take()));
            for call_id in missing {
                // Let the model decide how to proceed with the incomplete call.
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": "Tool result unavailable: the client did not record a result for this call."
                }));
            }
        }
    }
}

fn opaque_call(item: &Value) -> bool {
    // Match the native identity/capability fields and preserve common signed
    // provider extensions too. A malformed non-null marker is kept untouched.
    [
        "encrypted_content",
        "signature",
        "thought_signature",
        "thoughtSignature",
    ]
    .iter()
    .any(|key| item.get(*key).is_some_and(|value| !value.is_null()))
        || item
            .get("encrypted_function_args")
            .is_some_and(|value| !value.is_null() && !value.as_array().is_some_and(Vec::is_empty))
}

/// The old relay used generic IDs for messages, custom calls and reasoning.
/// Remove them from complete inline items while preserving references, signed
/// items and the saved replay source.
pub(super) fn strip_legacy_codex_item_ids(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    let referenced: HashSet<String> = input
        .iter()
        .flat_map(|item| {
            [
                item.get("item_id"),
                (item["type"] == "item_reference")
                    .then(|| item.get("id"))
                    .flatten(),
            ]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|id| id.starts_with("item_"))
            .map(str::to_owned)
        })
        .collect();
    for item in input {
        let inline = match item["type"].as_str() {
            Some("message") => {
                item["role"].is_string()
                    && (item["content"].is_string() || item["content"].is_array())
            }
            Some("custom_tool_call") => {
                item["call_id"].as_str().is_some_and(|id| !id.is_empty())
                    && item["name"].is_string()
                    && item["input"].is_string()
            }
            Some("reasoning") => {
                (item["content"].is_null()
                    || item["content"].as_array().is_some_and(Vec::is_empty))
                    && item["summary"].as_array().is_some_and(|parts| {
                        !parts.is_empty()
                            && parts.iter().all(|part| {
                                part["type"] == "summary_text" && part["text"].is_string()
                            })
                    })
            }
            _ => false,
        };
        if inline
            && !opaque_call(item)
            && item["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("item_") && !referenced.contains(id))
        {
            if let Some(object) = item.as_object_mut() {
                object.remove("id");
            }
        }
    }
}
