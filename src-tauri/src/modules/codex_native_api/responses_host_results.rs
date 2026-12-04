//! Codex clients can inject these host results without a model-issued call.
//! Recognize the envelope exactly; replay validation still checks its payload.
use serde_json::Value;

pub(super) fn is_host_result(item: &Value) -> bool {
    item["type"] == "function_call_output"
        && match (item["namespace"].as_str(), item["name"].as_str()) {
            (Some("codex_app" | "codex_tui"), Some("create_thread" | "send_message_to_thread")) => {
                true
            }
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
