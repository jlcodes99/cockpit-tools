use serde_json::{json, Value};

#[path = "deepseek_responses_compaction.rs"]
pub(super) mod compaction;

pub(super) fn is_reasoning_placeholder(raw: &str) -> bool {
    raw.rsplit_once('-').is_some_and(|(id, index)| {
        id.len() == 36
            && uuid::Uuid::parse_str(id).is_ok()
            && !index.is_empty()
            && index.bytes().all(|byte| byte.is_ascii_digit())
    })
}

pub(super) fn normalize_output(response: &mut Value) {
    if let Some(item) = response.get_mut("item") {
        normalize_item(item);
    }
    for path in ["/output", "/response/output"] {
        if let Some(output) = response.pointer_mut(path).and_then(Value::as_array_mut) {
            for item in output {
                normalize_item(item);
            }
        }
    }
}

fn normalize_item(item: &mut Value) {
    let Some(item) = item
        .as_object_mut()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("reasoning"))
    else {
        return;
    };
    if let Some(parts) = item
        .get("content")
        .and_then(Value::as_array)
        .filter(|parts| {
            !parts.is_empty()
                && parts
                    .iter()
                    .all(|part| part["type"] == "reasoning_text" && part["text"].is_string())
        })
    {
        // DeepSeek needs the full reasoning text alongside tool calls on replay.
        // Store that text as a summary so the client can also resume with GPT.
        let summary: Vec<_> = parts
            .iter()
            .map(|part| json!({"type": "summary_text", "text": part["text"]}))
            .collect();
        item.insert("summary".into(), Value::Array(summary));
        item.insert("content".into(), Value::Array(Vec::new()));
    }
    if item
        .get("encrypted_content")
        .and_then(Value::as_str)
        .is_some_and(is_reasoning_placeholder)
    {
        item.remove("encrypted_content");
    }
}
