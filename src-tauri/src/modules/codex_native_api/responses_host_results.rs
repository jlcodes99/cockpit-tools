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
            (Some("agent"), Some("automation_run")) => item["output"]
                .as_str()
                .is_some_and(is_automation_run_output),
            (Some("agent"), Some("orca_mail")) => item["output"].is_string(),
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

pub(super) fn is_automation_run_output(output: &str) -> bool {
    let trimmed = output.trim();
    if trimmed.starts_with("<heartbeat>") && trimmed.ends_with("</heartbeat>") {
        return true;
    }
    let mut lines = trimmed.lines();
    let Some(first) = lines.next() else {
        return false;
    };
    let Some(second) = lines.next() else {
        return false;
    };
    first
        .strip_prefix("Automation:")
        .is_some_and(|value| !value.trim().is_empty())
        && second
            .strip_prefix("Automation ID:")
            .is_some_and(|value| !value.trim().is_empty())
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
    fn orca_mail_is_standalone_only_for_the_exact_envelope() {
        let mail = json!({
            "type": "function_call_output",
            "namespace": "agent",
            "name": "orca_mail",
            "output": "Synthetic worker status"
        });
        assert!(is_host_result(&mail));
        assert!(is_standalone(&mail));
        let mut empty = mail.clone();
        empty["call_id"] = json!("");
        assert!(is_standalone(&empty));
        for id in [Value::Null, json!(0), json!(" "), json!("call_1")] {
            let mut invalid = mail.clone();
            invalid["call_id"] = id;
            assert!(!is_standalone(&invalid));
        }
        for (field, value) in [
            ("namespace", json!("other")),
            ("name", json!("other_tool")),
            ("type", json!("function_call")),
            ("output", json!(null)),
            ("output", json!([])),
        ] {
            let mut invalid = mail.clone();
            invalid[field] = value;
            assert!(!is_host_result(&invalid));
        }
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
            ("output", json!("Automation:   \nAutomation ID: auto-1")),
            ("output", json!("Automation: Daily check\nAutomation ID:   ")),
            ("output", json!("Automation: Daily check\nNot an ID line")),
            ("output", json!([])),
        ] {
            let mut malformed = heartbeat();
            malformed[field] = value;
            assert!(!is_host_result(&malformed));
            assert!(!is_standalone(&malformed));
        }
    }

    #[test]
    fn automation_header_format_without_call_id_is_standalone() {
        let scheduled = json!({
            "type": "function_call_output",
            "id": "fco_1",
            "namespace": "agent",
            "name": "automation_run",
            "output": "Automation: Daily check\nAutomation ID: 3d7a478a-21cc-4a51-b605-15db9b6f0a17\nAutomation memory: /tmp/memory.md\nLast run: 2026-12-24T06:41:33.063Z (1798094493063)\n\nCheck status."
        });
        assert!(is_host_result(&scheduled));
        assert!(is_standalone(&scheduled));

        let mut crlf = scheduled.clone();
        crlf["output"] = json!("Automation: Daily check\r\nAutomation ID: auto-1\r\n\r\nRun.");
        assert!(is_host_result(&crlf));
        assert!(is_standalone(&crlf));

        let mut with_call_id = scheduled;
        with_call_id["call_id"] = json!("call_1");
        assert!(is_host_result(&with_call_id));
        assert!(!is_standalone(&with_call_id));
    }
}
