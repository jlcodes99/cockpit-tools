//! Restore terminal output only from complete items observed in this response.
use std::collections::BTreeMap;

use serde_json::Value;

use super::contract::ServiceError;

pub(super) struct OutputCollector {
    indexed: BTreeMap<u64, Value>,
    unindexed: Vec<Value>,
    identity_invalid: bool,
}

impl OutputCollector {
    pub(super) fn new() -> Self {
        Self {
            indexed: BTreeMap::new(),
            unindexed: Vec::new(),
            identity_invalid: false,
        }
    }

    /// Only complete, contiguous items from this upstream attempt may fill an
    /// omitted successful terminal output for identity persistence. Other public
    /// repairs remain presentation-only and must retain the original evidence.
    pub(super) fn can_restore_identity(&self, event: &Value) -> bool {
        if self.identity_invalid
            || self.indexed.is_empty()
            || !self.unindexed.is_empty()
            || !matches!(
                event["type"].as_str(),
                Some("response.completed" | "response.done")
            )
            || event.get("error").is_some_and(|error| !error.is_null())
        {
            return false;
        }
        let Some(response) = event.get("response").and_then(Value::as_object) else {
            return false;
        };
        response.get("status").and_then(Value::as_str) == Some("completed")
            && response
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| !id.trim().is_empty())
            && response.get("error").is_none_or(Value::is_null)
            && response
                .get("output")
                .is_none_or(|output| output.as_array().is_some_and(Vec::is_empty))
            && self
                .indexed
                .keys()
                .enumerate()
                .all(|(expected, index)| *index == expected as u64)
    }

    pub(super) fn observe(&mut self, event: &mut Value) -> Result<bool, ServiceError> {
        if matches!(
            super::events::response_terminal_kind(event),
            Some("error" | "response.failed" | "response.incomplete" | "response.cancelled")
        ) || event.get("error").is_some_and(|error| !error.is_null())
            || event
                .pointer("/response/error")
                .is_some_and(|error| !error.is_null())
        {
            self.identity_invalid = true;
        }
        match event.get("type").and_then(Value::as_str) {
            Some("response.output_item.done") => {
                let Some(item) = event.get("item").filter(|item| {
                    item.is_object()
                        && item
                            .get("type")
                            .and_then(Value::as_str)
                            .is_some_and(|v| !v.is_empty())
                }) else {
                    self.identity_invalid = true;
                    return Ok(false);
                };
                let index = event.get("output_index").and_then(Value::as_u64);
                self.identity_invalid |= index.is_none()
                    || !complete_identity_item(item)
                    || index
                        .and_then(|index| self.indexed.get(&index))
                        .is_some_and(|previous| previous != item);
                if let Some(index) = index {
                    self.indexed.insert(index, item.clone());
                } else {
                    self.unindexed.push(item.clone());
                }
                Ok(false)
            }
            Some("response.completed" | "response.done" | "response.incomplete") => {
                let reconcile_calls = event["type"] != "response.incomplete";
                let Some(response) = event.get_mut("response").and_then(Value::as_object_mut)
                else {
                    return Ok(false);
                };
                let collected = || {
                    self.indexed
                        .values()
                        .chain(self.unindexed.iter())
                };
                let changed = match response.get_mut("output") {
                    Some(Value::Array(output)) if !output.is_empty() => {
                        let calls: BTreeMap<_, _> = collected()
                            .filter(|item| complete_tool_call(item))
                            .map(|item| (item["call_id"].as_str().unwrap().trim(), item))
                            .collect();
                        let mut changed = false;
                        for (index, item) in output.iter_mut().enumerate() {
                            let missing_id = item.get("id").is_none_or(|id| {
                                id.is_null() || id.as_str().is_some_and(|id| id.trim().is_empty())
                            });
                            if missing_id {
                                if let Some(id) = self
                                    .indexed
                                    .get(&(index as u64))
                                    .and_then(|item| item.get("id"))
                                    .and_then(Value::as_str)
                                    .filter(|id| !id.trim().is_empty())
                                {
                                    if let Some(object) = item.as_object_mut() {
                                        object.insert("id".into(), Value::String(id.into()));
                                        changed = true;
                                    }
                                }
                            }
                            if reconcile_calls && is_tool_call(item) {
                                if let Some(call) =
                                    item["call_id"].as_str().and_then(|id| calls.get(id.trim()))
                                {
                                    if &*item != *call {
                                        *item = (*call).clone();
                                        changed = true;
                                    }
                                }
                            }
                        }
                        changed
                    }
                    _ if !self.indexed.is_empty() || !self.unindexed.is_empty() => {
                        let output = collected()
                            .filter(|item| {
                                !reconcile_calls || !is_tool_call(item) || complete_tool_call(item)
                            })
                            .cloned()
                            .collect();
                        let restored = Value::Array(output);
                        let changed = response.get("output") != Some(&restored);
                        response.insert("output".into(), restored);
                        changed
                    }
                    _ => false,
                };
                Ok(changed)
            }
            _ => Ok(false),
        }
    }
}

fn is_tool_call(item: &Value) -> bool {
    matches!(
        item.get("type").and_then(Value::as_str),
        Some("function_call" | "custom_tool_call")
    )
}

fn complete_identity_item(item: &Value) -> bool {
    if !item
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| !id.trim().is_empty())
        || item
            .get("status")
            .is_some_and(|status| status.as_str() != Some("completed"))
    {
        return false;
    }
    match item["type"].as_str() {
        Some("message") => {
            matches!(
                item["role"].as_str(),
                Some("assistant" | "user" | "system" | "developer")
            ) && complete_content(&item["content"], false)
        }
        Some("agent_message") => {
            item["author"].is_string()
                && item["recipient"].is_string()
                && complete_content(&item["content"], true)
        }
        Some("function_call") => {
            complete_tool_call(item)
                && item["arguments"]
                    .as_str()
                    .is_some_and(|arguments| serde_json::from_str::<Value>(arguments).is_ok())
        }
        Some("custom_tool_call") => complete_tool_call(item),
        Some("reasoning") => {
            item["encrypted_content"]
                .as_str()
                .is_some_and(|cipher| !cipher.is_empty())
                || item["summary"].is_array()
                || item["content"].is_array()
        }
        Some("compaction" | "compaction_summary" | "context_compaction") => item
            ["encrypted_content"]
            .as_str()
            .is_some_and(|cipher| !cipher.is_empty()),
        Some("function_call_output" | "custom_tool_call_output") => {
            complete_content(&item["output"], false)
        }
        Some("additional_tools" | "tool_search_output") => item["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().all(Value::is_object)),
        Some("local_shell_call" | "web_search_call") => item["action"].is_object(),
        Some("image_generation_call") => item["result"].is_string(),
        Some("tool_search_call") => item.get("arguments").is_some(),
        Some("configuration_update") => item["reasoning"].is_object(),
        _ => false,
    }
}

fn complete_content(content: &Value, agent: bool) -> bool {
    if !agent && content.is_string() {
        return true;
    }
    content.as_array().is_some_and(|parts| {
        !parts.is_empty()
            && parts.iter().all(|part| match part["type"].as_str() {
                Some("input_text" | "output_text" | "text") => part["text"].is_string(),
                Some("encrypted_content") if agent => part["encrypted_content"]
                    .as_str()
                    .is_some_and(|cipher| !cipher.is_empty()),
                Some("refusal") if !agent => part["refusal"].is_string(),
                _ => false,
            })
    })
}

pub(super) fn complete_tool_call(item: &Value) -> bool {
    if !["call_id", "name"].into_iter().all(|field| {
        item.get(field)
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
    }) {
        return false;
    }
    let field = match item.get("type").and_then(Value::as_str) {
        Some("function_call") => "arguments",
        Some("custom_tool_call") => "input",
        _ => return false,
    };
    item.get(field).is_some_and(Value::is_string)
}
