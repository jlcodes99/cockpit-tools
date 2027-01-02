//! Narrow compatibility for older downstream WebSocket request envelopes.
//! Official Responses v2 creates remain complete requests; only `response.append`
//! and a create that omits its model opt into the legacy shorthand defaults.
use serde_json::Value;

use super::ServiceError;

pub(super) fn normalize_create(
    mut body: Value,
    previous: Option<&Value>,
    last_response_id: Option<&str>,
) -> Result<Value, ServiceError> {
    let originally_shorthand = body["type"] == "response.append" || body.get("model").is_none();
    if body.get("model").is_none() {
        if let Some(model) = previous.and_then(|previous| previous.get("model")) {
            body.as_object_mut().map(|object| object.insert("model".into(), model.clone()));
        }
    }
    body = super::super::request_compat::ingress(body)?;
    let object = body.as_object_mut().ok_or_else(|| {
        invalid(
            "invalid_websocket_message",
            "WebSocket request must be a JSON object",
        )
    })?;
    let append = match object.get("type").and_then(Value::as_str) {
        Some("response.create") => false,
        Some("response.append")
            if previous.is_some()
                || object
                    .get("previous_response_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.trim().is_empty()) =>
        {
            true
        }
        Some("response.append") => {
            return Err(invalid(
                "websocket_create_required",
                "Send response.create before response.append",
            ));
        }
        _ => {
            return Err(invalid(
                "unsupported_websocket_event",
                "Expected response.create or response.append",
            ));
        }
    };
    let shorthand = originally_shorthand;
    if !object.contains_key("model") {
        if let Some(model) = previous.and_then(|previous| previous.get("model")) {
            object.insert("model".to_owned(), model.clone());
        }
    }
    if !object
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|model| !model.trim().is_empty())
    {
        return Err(invalid(
            "model_required",
            "A nonempty model is required in the first response.create",
        ));
    }
    match object.get("input") {
        Some(Value::Array(_)) => {}
        Some(Value::String(text)) => {
            let input = serde_json::json!([{"type":"message","role":"user","content":[{"type":"input_text","text":text}]}]);
            object.insert("input".to_owned(), input);
        }
        None | Some(Value::Null) if !append && (previous.is_none() || !shorthand) => {
            object.insert("input".to_owned(), Value::Array(Vec::new()));
        }
        _ => {
            return Err(invalid(
                "invalid_websocket_input",
                "WebSocket response input must be text or an array",
            ));
        }
    }
    if shorthand && !object.contains_key("instructions") {
        if let Some(instructions) = previous.and_then(|previous| previous.get("instructions")) {
            object.insert("instructions".to_owned(), instructions.clone());
        }
    }
    if shorthand {
        for field in [
            "tools",
            "tool_choice",
            "parallel_tool_calls",
            "reasoning",
            "text",
            "max_output_tokens",
            "temperature",
            "top_p",
        ] {
            if !object.contains_key(field) {
                if let Some(value) = previous.and_then(|previous| previous.get(field)) {
                    object.insert(field.to_owned(), value.clone());
                }
            }
        }
    }
    if let Some(value) = object.get("previous_response_id") {
        if !value.is_null() && !value.is_string() {
            return Err(invalid(
                "invalid_previous_response_id",
                "previous_response_id must be a string or null",
            ));
        }
    }
    if append {
        // Never reconstruct history or infer a checkpoint from the previous
        // request. The caller supplies only an actually completed response ID.
        let explicit = object
            .get("previous_response_id")
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty());
        let checkpoint = explicit
            .or_else(|| last_response_id.filter(|id| !id.trim().is_empty()))
            .ok_or_else(|| {
                ServiceError::new(
                    409,
                    "append_checkpoint_required",
                    "response.append requires a completed response checkpoint",
                )
            })?;
        object.insert(
            "previous_response_id".to_owned(),
            Value::String(checkpoint.to_owned()),
        );
    }
    object.insert(
        "type".to_owned(),
        Value::String("response.create".to_owned()),
    );
    object.insert("stream".to_owned(), Value::Bool(true));
    Ok(body)
}

fn invalid(code: &'static str, message: &str) -> ServiceError {
    ServiceError::new(400, code, message)
}

/// Identifies a rejected interrupt control message, never a response failure or
/// ordinary inference error. A generic `error` needs an explicit interrupt marker.
pub(super) fn is_interrupt_rejection(event: &Value) -> bool {
    match event.get("type").and_then(Value::as_str) {
        Some("response.interrupt.failed") => return true,
        Some("error") => {}
        _ => return false,
    }
    let Some(error) = event.get("error").filter(|error| error.is_object()) else {
        return false;
    };
    let code = error
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let code = code.to_ascii_lowercase();
    matches!(
        code.as_str(),
        "interrupt_not_supported"
            | "unsupported_native_inflight_message"
            | "unsupported_interrupt"
            | "invalid_interrupt"
            | "interrupt_failed"
            | "interrupt_rejected"
            | "response_interrupt_not_supported"
    ) || ["code", "param", "message"]
        .into_iter()
        .filter_map(|field| error.get(field).and_then(Value::as_str))
        .any(|value| value.to_ascii_lowercase().contains("response.interrupt"))
}

/// Explicit interrupt failures are control receipts. A completed request can
/// win the race against an interrupt already written to a reusable socket.
/// A generic response_not_in_progress without a matching target is ambiguous.
pub(super) fn stale_interrupt_receipt(
    event: &Value,
    current: Option<&str>,
    pending: bool,
    completed: &std::collections::VecDeque<String>,
) -> bool {
    let typed = event["type"] == "response.interrupt.failed";
    if typed && !pending {
        return true;
    }
    if !(typed || (event["type"] == "error" && (is_interrupt_rejection(event)
        || event.pointer("/error/code").and_then(Value::as_str) == Some("response_not_in_progress")))) {
        return false;
    }
    event.get("response_id").or_else(|| event.pointer("/error/response_id"))
        .and_then(Value::as_str)
        .is_some_and(|id| current != Some(id) && completed.iter().any(|done| done == id))
}

#[cfg(test)]
#[test]
fn late_control_receipts_do_not_consume_a_current_interrupt_or_generic_failure() {
    let completed = std::collections::VecDeque::from(["old".to_string()]);
    let stale = |event: Value, pending| stale_interrupt_receipt(&event, Some("new"), pending, &completed);
    assert!(stale(serde_json::json!({"type":"response.interrupt.failed"}), false));
    assert!(stale(serde_json::json!({"type":"response.interrupt.failed","response_id":"old"}), true));
    assert!(!stale(serde_json::json!({"type":"response.interrupt.failed","response_id":"new"}), true));
    assert!(!stale(serde_json::json!({"type":"error","error":{"code":"response_not_in_progress"}}), false));
    assert!(!stale(serde_json::json!({"type":"error","response_id":"old","error":{"code":"usage_limit_exceeded"}}), false));
    assert!(!stale(serde_json::json!({"type":"response.failed","response_id":"old","error":{"code":"response_not_in_progress"}}), false));
}
