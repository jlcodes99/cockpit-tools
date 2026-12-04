//! Responses usage defaults shared by HTTP, SSE and WebSocket client output.
use serde_json::{Map, Value};

/// Call only for Responses output, not raw Chat/Claude/Gemini usage objects.
/// Compaction responses deliberately retain their original usage shape.
pub(super) fn normalize_usage_details(payload: &mut Value) -> bool {
    if payload.get("object").and_then(Value::as_str) == Some("response.compaction") {
        return false;
    }
    let mut changed = false;
    for path in ["/response/usage", "/usage"] {
        if let Some(usage) = payload.pointer_mut(path).and_then(Value::as_object_mut) {
            for (field, count) in [
                ("output_tokens_details", "reasoning_tokens"),
                ("input_tokens_details", "cached_tokens"),
            ] {
                let details = usage.entry(field).or_insert(Value::Null);
                if !details.is_object() {
                    *details = Value::Object(Map::new());
                    changed = true;
                }
                let details = details.as_object_mut().unwrap();
                if details.get(count).is_none_or(Value::is_null) {
                    details.insert(count.into(), Value::from(0));
                    changed = true;
                }
            }
        }
    }
    changed
}
