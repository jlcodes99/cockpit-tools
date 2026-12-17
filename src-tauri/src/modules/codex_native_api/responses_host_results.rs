//! Codex clients can inject these host results without a model-issued call.
//! Recognize the envelope exactly; replay validation still checks its payload.
use serde_json::Value;

pub(super) fn is_host_result(item: &Value) -> bool {
    item["type"] == "function_call_output"
        && match (item["namespace"].as_str(), item["name"].as_str()) {
            (Some("codex_app" | "codex_tui"), Some("create_thread" | "send_message_to_thread")) => {
                true
            }
            // A scheduled turn is injected by the client without a tool call.
            (Some("agent"), Some("automation_run")) => item["output"].as_str().is_some_and(|s| {
                let s = s.trim();
                s.starts_with("<heartbeat>") && s.ends_with("</heartbeat>")
            }),
            (Some("agent"), Some(name)) => {
                // Goal objective snapshots are client host results without a model call.
                matches!(
                    name,
                    "browser_tabs"
                        | "browser_info"
                        | "ide_context"
                        | "terminal_info"
                        | "untrusted_context"
                        | "codex_apps_open_page"
                        | "codex_apps_writing_block_edits"
                        | "goal_objective"
                ) || selected_page_part(name)
            }
            _ => false,
        }
}

fn selected_page_part(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix("codex_apps_selected_page_part_") else {
        return false;
    };
    let Some((part, total)) = suffix.split_once("_of_") else {
        return false;
    };
    // Accept only canonical positive ASCII indices, with checked numeric bounds.
    // Other agent operations and malformed page-part names remain ordinary results.
    let number = |raw: &str| -> Option<u32> {
        if raw.is_empty() || raw.starts_with('0') || !raw.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        raw.parse().ok()
    };
    matches!((number(part), number(total)),
        (Some(part), Some(total)) if part <= total)
}

pub(super) fn is_standalone(item: &Value) -> bool {
    is_host_result(item)
        && match item.get("call_id") {
            None => true,
            Some(Value::String(id)) => id.is_empty(),
            // Explicit malformed or stale IDs must follow normal pairing rules.
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn heartbeat() -> Value {
        json!({
            "type": "function_call_output",
            "namespace": "agent",
            "name": "automation_run",
            "output": "<heartbeat><instructions>probe</instructions></heartbeat>"
        })
    }

    #[test]
    fn automation_heartbeat_without_call_id_is_standalone() {
        assert!(is_host_result(&heartbeat()));
        assert!(is_standalone(&heartbeat()));

        let mut empty = heartbeat();
        empty["call_id"] = json!("");
        assert!(is_standalone(&empty));
        for id in [Value::Null, json!(0), json!(" "), json!("call_1")] {
            let mut invalid = heartbeat();
            invalid["call_id"] = id;
            assert!(!is_standalone(&invalid));
        }
    }

    #[test]
    fn automation_heartbeat_requires_exact_host_envelope() {
        for (field, value) in [
            ("namespace", json!("other")),
            ("name", json!("other_tool")),
            ("type", json!("function_call")),
            ("output", json!("ordinary automation result")),
            ("output", json!("<heartbeat>incomplete")),
            ("output", json!("<heartbeat>ok</heartbeat>extra")),
            ("output", json!([])),
        ] {
            let mut malformed = heartbeat();
            malformed[field] = value;
            assert!(!is_host_result(&malformed));
            assert!(!is_standalone(&malformed));
        }
    }
}
