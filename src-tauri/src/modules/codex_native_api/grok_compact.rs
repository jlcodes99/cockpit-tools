//! Translate Codex's inline compact control into xAI's compact operation.
use super::ServiceError;
use serde_json::{json, Value};

pub(in crate::modules::codex_native_api) fn triggered(body: &Value) -> bool {
    body.get("input")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items
                .iter()
                .any(|item| item["type"] == "compaction_trigger")
        })
}

pub(super) fn prepare(body: &mut Value) {
    if let Some(object) = body.as_object_mut() {
        for key in [
            "stream",
            "tools",
            "tool_choice",
            "parallel_tool_calls",
            "max_output_tokens",
            "temperature",
            "top_p",
            "top_k",
            "stop",
        ] {
            object.remove(key);
        }
    }
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        items.retain(|item| item["type"] != "compaction_trigger");
    }
}

pub(in crate::modules::codex_native_api) fn events(
    mut response: Value,
    model: &str,
) -> Result<Vec<Value>, ServiceError> {
    let item = response
        .get("output")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .cloned()
        .filter(|item| {
            matches!(
                item["type"].as_str(),
                Some("compaction" | "compaction_summary")
            ) && item["encrypted_content"]
                .as_str()
                .is_some_and(|blob| !blob.is_empty())
        })
        .ok_or_else(|| {
            ServiceError::new(
                502,
                "invalid_grok_compaction",
                "Grok compact response is missing its compaction state",
            )
        })?;
    let id = response
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            ServiceError::new(
                502,
                "invalid_grok_compaction",
                "Grok compact response is missing its response ID",
            )
        })?
        .to_owned();
    let mut item = item;
    item["type"] = json!("compaction");
    response["id"] = json!(id);
    response["object"] = json!("response");
    response["model"] = json!(model);
    response["status"] = json!("completed");
    response["output"] = json!([item]);
    let mut started = response.clone();
    started["status"] = json!("in_progress");
    started["output"] = json!([]);
    Ok(vec![
        json!({"type":"response.created","sequence_number":0,"response":started}),
        json!({"type":"response.in_progress","sequence_number":1,"response":started}),
        json!({"type":"response.output_item.added","sequence_number":2,"output_index":0,"item":item}),
        json!({"type":"response.output_item.done","sequence_number":3,"output_index":0,"item":item}),
        json!({"type":"response.completed","sequence_number":4,"response":response}),
    ])
}
