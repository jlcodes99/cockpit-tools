//! A terminal user message can carry completed ACP history to another model.
//! Never resolve a server-side reference or forward native arguments and receipts.
use super::workbuddy_delegate_protocol as protocol;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(super) fn messages(body: &Value, outstanding: &[String]) -> Option<Vec<Value>> {
    if !body["previous_response_id"].is_null() {
        return None;
    }
    let items = body["input"].as_array()?;
    let current = protocol::current_user_index(items)?;
    let mut calls = HashMap::new();
    let mut native = false;
    let mut messages = Vec::new();
    let mut prior_user = false;
    for (index, item) in items.iter().enumerate() {
        protocol::check_item(item).ok()?;
        let kind = item["type"].as_str();
        if let Some(id) = item["id"].as_str() {
            if id.starts_with("resp_wb_")
                || id.starts_with("call_wb_")
                || (id.starts_with("msg_wb_") && item["role"] != "assistant")
            {
                return None;
            }
        }
        match kind {
            Some("function_call" | "custom_tool_call" | "tool_search_call") => {
                let id = item["call_id"].as_str()?;
                if id.is_empty() || index >= current || calls.insert(id, kind).is_some() {
                    return None;
                }
                native |= id.starts_with("call_wb_");
            }
            Some("function_call_output" | "custom_tool_call_output" | "tool_search_output") => {
                let id = item["call_id"].as_str()?;
                let call = calls.get_mut(id)?;
                if index >= current
                    || (kind != Some("tool_search_output") && item["output"].is_null())
                    || !matches!(
                        (call.take(), kind),
                        (Some("function_call"), Some("function_call_output"))
                            | (Some("custom_tool_call"), Some("custom_tool_call_output"))
                            | (Some("tool_search_call"), Some("tool_search_output"))
                    )
                {
                    return None;
                }
            }
            None | Some("message") if item.get("call_id").is_none() => {
                let role = item["role"].as_str()?;
                if !matches!(role, "user" | "assistant" | "developer" | "system") {
                    return None;
                }
                if index == current
                    && !protocol::message_text(item)
                        .ok()?
                        .iter()
                        .any(|v| !v.trim().is_empty())
                {
                    return None;
                }
                prior_user |= index < current && role == "user";
                let mut message =
                    json!({"type":"message", "role":role, "content":item.get("content")?});
                if role == "assistant" && item["phase"].is_string() {
                    message["phase"] = item["phase"].clone();
                }
                messages.push(message);
            }
            Some("reasoning" | "additional_tools") if item.get("call_id").is_none() => {}
            _ => return None,
        }
    }
    (native
        && prior_user
        && calls.values().all(Option::is_none)
        && outstanding.iter().all(|id| calls.contains_key(id.as_str())))
    .then_some(messages)
}

pub(super) fn handoff_to_gpt(body: &mut Value) -> bool {
    if !body["model"]
        .as_str()
        .is_some_and(|name| name.starts_with("gpt-") || name.starts_with("codex"))
    {
        return false;
    }
    let Some(history) = messages(body, &[]) else {
        return false;
    };
    body["input"] = Value::Array(history);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Value {
        json!({"model":"gpt-6.3-astra","input":[
            {"role":"user","content":"first question"},
            {"type":"function_call","name":"dummy","call_id":"call_wb_a","arguments":"PRIVATE"},
            {"type":"function_call_output","call_id":"call_wb_a","output":"PRIVATE"},
            {"role":"assistant","id":"msg_wb_1","content":"answer"},
            {"role":"user","content":"continue"}
        ]})
    }

    #[test]
    fn paired_history_only_hands_off_messages() {
        let mut body = request();
        assert!(messages(&body, &["call_wb_b".into()]).is_none());
        assert!(handoff_to_gpt(&mut body));
        assert_eq!(body["input"][2]["content"], "continue");
        assert!(!body.to_string().contains("PRIVATE"));
        assert!(!super::super::workbuddy_delegate::has_native_reference(
            &body
        ));
    }

    #[test]
    fn incomplete_duplicate_and_live_references_remain_protected() {
        for mode in 0..9 {
            let mut body = request();
            match mode {
                0 => body["previous_response_id"] = json!("resp_wb_live"),
                1 => body["input"][2]["call_id"] = json!("call_wb_other"),
                2 => body["input"][2]["type"] = json!("custom_tool_call_output"),
                3 => {
                    body["input"].as_array_mut().unwrap().remove(1);
                }
                4 => {
                    body["input"].as_array_mut().unwrap().remove(2);
                }
                5 => {
                    body["input"].as_array_mut().unwrap().truncate(3);
                }
                6 => {
                    let receipt = body["input"][2].clone();
                    body["input"].as_array_mut().unwrap().insert(3, receipt);
                }
                7 => body["input"][2]["output"] = Value::Null,
                _ => body["model"] = json!("workbuddy/unavailable"),
            }
            let before = body.clone();
            assert!(!handoff_to_gpt(&mut body));
            assert_eq!(body, before);
        }
    }
}
