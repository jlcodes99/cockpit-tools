//! ACP has native plan and search events. Only project recognized events;
//! delegated commands already have their own Codex tool records.
use super::workbuddy_delegate_protocol::ToolCatalog;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Updates {
    last_plan: Option<Value>,
    pub next_plan: Option<Value>,
    searches: HashMap<String, String>,
    complete: Vec<Value>,
}

pub(super) fn web_permission(params: &Value, antigravity: bool) -> bool {
    let tool = &params["toolCall"];
    if antigravity {
        tool["kind"] == "search"
            && matches!(
                tool["title"].as_str(),
                Some("Running search_web" | "Run search_web" | "search_web")
            )
    } else {
        tool["_meta"]["codebuddy.ai/toolName"] == "WebSearch"
    }
}

impl Updates {
    pub fn plan(&mut self, update: &Value, tools: &ToolCatalog, publish: bool) -> bool {
        let Some(entries) = update["entries"]
            .as_array()
            .or_else(|| update["plan"]["entries"].as_array())
        else {
            return false;
        };
        let mut active = false;
        let plan: Vec<_> = entries
            .iter()
            .filter_map(|e| {
                let step = e["content"].as_str().or_else(|| e["step"].as_str())?.trim();
                if step.is_empty() {
                    return None;
                }
                let status = match e["status"].as_str() {
                    Some("completed" | "done") => "completed",
                    Some("in_progress" | "inProgress") if !active => {
                        active = true;
                        "in_progress"
                    }
                    _ => "pending",
                };
                Some(json!({"step":step,"status":status}))
            })
            .collect();
        if plan.is_empty() && self.last_plan.is_none() { return false; }
        let plan = Value::Array(plan);
        if self.last_plan.as_ref() == Some(&plan) {
            return false;
        }
        self.last_plan = Some(plan.clone());
        if !publish { return true; }
        let id = format!("call_wb_{}", uuid::Uuid::new_v4().simple());
        self.next_plan = tools.plan_item(plan, &id);
        true
    }

    pub fn search(&mut self, update: &Value) {
        if !matches!(
            update["sessionUpdate"].as_str(),
            Some("tool_call" | "tool_call_update")
        ) {
            return;
        }
        let Some(id) = update["toolCallId"].as_str() else {
            return;
        };
        if web_permission(&json!({"toolCall":update}), false)
            || matches!(
                update["title"].as_str(),
                Some(
                    "WebSearch"
                        | "Running search_web"
                        | "Run search_web"
                        | "search_web"
                        | "web_search"
                )
            )
        {
            let query = update["rawInput"]["query"]
                .as_str()
                .or_else(|| update["rawInput"]["queryText"].as_str());
            if let Some(query) = query {
                self.searches.insert(id.into(), query.into());
            }
        }
        match update["status"].as_str() {
            Some("completed") => {
                if let Some(query) = self.searches.remove(id) {
                    self.complete.push(json!({"id":format!("ws_{}",uuid::Uuid::new_v4().simple()),
                        "type":"web_search_call","status":"completed","action":{"type":"search","query":query}}));
                }
            }
            Some("failed" | "cancelled") => {
                self.searches.remove(id);
            }
            _ => {}
        }
    }

    pub fn take_searches(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.complete)
    }
}
