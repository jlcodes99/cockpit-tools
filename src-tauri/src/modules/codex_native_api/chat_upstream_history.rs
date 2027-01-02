//! Only the Chat wire copy may omit a completed, superseded reasoning item.
//! Stored Responses history and the next attempt retain the original body.
use super::{incompatible, ServiceError};
use serde_json::Value;
use std::collections::HashMap;

fn has_cipher(item: &Value) -> bool {
    item.get("encrypted_content").is_some_and(|v| !v.is_null())
}

fn incomplete_pair() -> ServiceError {
    incompatible("input.call_id", "Chat history needs each tool call and its matching result. Continue on the original provider or start a new conversation.")
}

pub(crate) fn project_previous_reasoning(body: &mut Value) -> Result<(), ServiceError> {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    if input.iter().any(|item| {
        matches!(
            item["type"].as_str(),
            Some("compaction" | "compaction_summary")
        )
    }) {
        return Err(incompatible("input.compaction",
            "Compressed state cannot be transferred to Chat. Continue on the original provider or start a new conversation with a public summary."));
    }
    if !input.iter().any(has_cipher) {
        return Ok(());
    }
    let last_user = input.iter().rposition(|item| {
        item["role"] == "user"
            && (item.get("type").is_none() || item["type"] == "message")
            && (item["content"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
                || item["content"]
                    .as_array()
                    .is_some_and(|parts| !parts.is_empty()))
    });
    let mut pending = HashMap::new();
    for (idx, item) in input.iter().enumerate() {
        let kind = item["type"].as_str().unwrap_or("message");
        if has_cipher(item)
            && !(kind == "reasoning"
                && item["encrypted_content"]
                    .as_str()
                    .is_some_and(|v| !v.is_empty())
                && last_user.is_some_and(|last| idx < last)
                && item.get("status").is_none_or(|s| s == "completed")
                && item.get("call_id").is_none()
                && item
                    .get("content")
                    .is_none_or(|v| v.is_null() || v.as_array().is_some_and(Vec::is_empty)))
        {
            return Err(incompatible("input.encrypted_content",
                "Only encrypted reasoning from an earlier completed turn can be omitted. Continue on the original provider or start a new conversation."));
        }
        match kind {
            "function_call" | "custom_tool_call" => {
                let id = item["call_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or_else(incomplete_pair)?;
                if pending.insert(id, kind).is_some() {
                    return Err(incomplete_pair());
                }
            }
            "function_call_output" | "custom_tool_call_output" => {
                let id = item["call_id"].as_str().ok_or_else(incomplete_pair)?;
                if pending.remove(id) != kind.strip_suffix("_output") {
                    return Err(incomplete_pair());
                }
            }
            _ => {}
        }
    }
    if !pending.is_empty() {
        return Err(incomplete_pair());
    }
    input.retain_mut(|item| {
        if !has_cipher(item) {
            return true;
        }
        // Preserve public summary text but never substitute a synthetic message
        // for an opaque-only item.
        if let Some(fields) = item.as_object_mut() {
            fields.remove("encrypted_content");
        }
        item["summary"].as_array().is_some_and(|parts| {
            parts
                .iter()
                .any(|part| part["text"].as_str().is_some_and(|text| !text.is_empty()))
        })
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chat_history_projection_preserves_public_messages_and_paired_tools_on_a_copy() {
        let saved = json!({"model":"local","input":[
            {"role":"user","content":"earlier"},
            {"type":"reasoning","id":"r","encrypted_content":"fixture-opaque","summary":[]},
            {"type":"function_call","call_id":"t1","name":"lookup","arguments":"{}"},
            {"type":"function_call_output","call_id":"t1","output":"public result"},
            {"type":"reasoning","encrypted_content":"another-opaque","summary":[{"type":"summary_text","text":"public summary"}]},
            {"role":"assistant","content":"answer"},
            {"role":"user","content":"follow up"}
        ]});
        assert!(super::super::responses_to_chat(&saved).is_err());
        let mut attempt = saved.clone();
        project_previous_reasoning(&mut attempt).unwrap();
        let chat = super::super::responses_to_chat(&attempt).unwrap();
        assert!(!chat.to_string().contains("opaque"));
        assert_eq!(chat["messages"][0]["content"], "earlier");
        assert_eq!(chat["messages"][1]["tool_calls"][0]["id"], "t1");
        assert_eq!(chat["messages"][2]["tool_call_id"], "t1");
        assert_eq!(chat["messages"][2]["content"], "public result");
        assert_eq!(chat["messages"][3]["reasoning_content"], "public summary");
        assert_eq!(chat["messages"][4]["content"], "follow up");
        assert_eq!(saved["input"][1]["encrypted_content"], "fixture-opaque");
    }

    #[test]
    fn chat_history_projection_does_not_remove_state_or_incomplete_pairs() {
        for other in [
            json!({"type":"compaction","encrypted_content":"private"}),
            json!({"type":"function_call","name":"read","call_id":"t"}),
            json!({"type":"function_call_output","call_id":"t","output":"output"}),
            json!({"type":"reasoning","encrypted_content":"private","status":"in_progress"}),
            json!({"type":"message","role":"assistant","encrypted_content":"private"}),
        ] {
            let mut request = json!({"input":[{"type":"reasoning","encrypted_content":"private"},
                other,{"role":"user","content":"follow up"}]});
            let saved = request.clone();
            let error = project_previous_reasoning(&mut request).unwrap_err();
            assert!(!error.message.contains("private"));
            assert_eq!(request, saved);
        }
        let mut active = json!({"input":[{"role":"user","content":"now"},
            {"type":"reasoning","encrypted_content":"private"}]});
        assert!(project_previous_reasoning(&mut active).is_err());
    }
}
