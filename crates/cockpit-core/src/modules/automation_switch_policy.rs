//! Native auto-switch configuration exposed through a bounded field allowlist.
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchPlatform {
    Antigravity,
    Codex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum SwitchPolicyOperation {
    Get {
        platform: SwitchPlatform,
    },
    Update {
        platform: SwitchPlatform,
        settings: Map<String, Value>,
    },
}

pub fn fields(platform: SwitchPlatform) -> Map<String, Value> {
    let percent = json!({"type":"integer","minimum":0,"maximum":100});
    let nullable_percent = json!({"type":["integer","null"],"minimum":0,"maximum":100,
        "description":"null inherits the existing shared/window threshold."});
    let boolean = json!({"type":"boolean"});
    let ids = json!({"type":"array","maxItems":1000,"uniqueItems":true,
        "items":{"type":"string","minLength":1,"maxLength":200}});
    let scope = json!({"type":"string","enum":["all_accounts","selected_accounts"]});
    let value = match platform {
        SwitchPlatform::Antigravity => json!({
            "auto_switch_enabled":boolean,
            "auto_switch_threshold":percent,
            "auto_switch_claude_enabled":boolean,
            "auto_switch_claude_threshold":nullable_percent,
            "auto_switch_antigravity_enabled":boolean,
            "auto_switch_antigravity_threshold":nullable_percent,
            "auto_switch_credits_enabled":boolean,
            "auto_switch_credits_threshold":{"type":"integer","minimum":0,"maximum":2147483647},
            "auto_switch_window_thresholds_enabled":boolean,
            "auto_switch_five_hour_threshold":percent,
            "auto_switch_weekly_threshold":percent,
            "auto_switch_scope_mode":{"type":"string","enum":["any_group","selected_groups"]},
            "auto_switch_selected_group_ids":ids,
            "auto_switch_account_scope_mode":scope,
            "auto_switch_selected_account_ids":ids
        }),
        SwitchPlatform::Codex => json!({
            "codex_auto_switch_enabled":boolean,
            "codex_auto_switch_primary_threshold":percent,
            "codex_auto_switch_secondary_threshold":percent,
            "codex_auto_switch_account_scope_mode":scope,
            "codex_auto_switch_selected_account_ids":ids
        }),
    };
    value.as_object().unwrap().clone()
}

pub fn mcp_tools() -> Vec<Value> {
    let mut tools = Vec::new();
    for (name, platform) in [
        ("antigravity", SwitchPlatform::Antigravity),
        ("codex", SwitchPlatform::Codex),
    ] {
        for update in [false, true] {
            let mut properties = json!({});
            let mut required = Vec::new();
            if update {
                properties["settings"] = json!({"type":"object","properties":fields(platform),
                    "additionalProperties":false,"minProperties":1});
                required.push("settings");
            }
            tools.push(json!({
                "name":format!("cockpit_{name}_auto_switch_{}", if update {"update"} else {"get"}),
                "description":if update {
                    "Patch the native auto-switch policy. Fields use Cockpit configuration names. Unspecified fields retain their current values. Applies to the existing background evaluator, including managed instances. Gemini family is named antigravity in these settings. Thresholds are remaining percent. This does not immediately switch an account."
                } else {"Read the native auto-switch policy used by background quota checks."},
                "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
                "annotations":{"readOnlyHint":!update,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}
            }));
        }
    }
    tools
}

pub fn mcp_operation(
    name: &str,
    arguments: Value,
) -> Option<Result<SwitchPolicyOperation, String>> {
    let (platform, update) = match name {
        "cockpit_antigravity_auto_switch_get" => (SwitchPlatform::Antigravity, false),
        "cockpit_antigravity_auto_switch_update" => (SwitchPlatform::Antigravity, true),
        "cockpit_codex_auto_switch_get" => (SwitchPlatform::Codex, false),
        "cockpit_codex_auto_switch_update" => (SwitchPlatform::Codex, true),
        _ => return None,
    };
    Some((|| {
        let args = arguments.as_object().ok_or("Arguments must be an object")?;
        let command = if update {
            if args.len() != 1 {
                return Err("Expected settings".into());
            }
            let settings = args
                .get("settings")
                .and_then(Value::as_object)
                .ok_or("Expected settings")?
                .clone();
            SwitchPolicyOperation::Update { platform, settings }
        } else {
            if !args.is_empty() {
                return Err("Unexpected arguments".into());
            }
            SwitchPolicyOperation::Get { platform }
        };
        command.validate()?;
        Ok(command)
    })())
}

impl SwitchPolicyOperation {
    pub fn validate(&self) -> Result<(), String> {
        let Self::Update { platform, settings } = self else {
            return Ok(());
        };
        if settings.is_empty() {
            return Err("Empty policy update".into());
        }
        let schemas = fields(*platform);
        for (name, value) in settings {
            let schema = schemas.get(name).ok_or("Unknown policy field")?;
            let valid = match schema["type"].as_str() {
                Some("boolean") => value.is_boolean(),
                Some("integer") => value
                    .as_i64()
                    .is_some_and(|n| n >= 0 && n <= schema["maximum"].as_i64().unwrap()),
                Some("string") => schema["enum"].as_array().unwrap().contains(value),
                Some("array") => value.as_array().is_some_and(|items| {
                    items.len() <= 1000
                        && items.iter().all(|id| {
                            id.as_str().is_some_and(|id| {
                                !id.is_empty()
                                    && id.len() <= 200
                                    && id.trim() == id
                                    && id != "."
                                    && id != ".."
                                    && !id.contains(['/', '\\', ':'])
                                    && !id.chars().any(char::is_control)
                            })
                        })
                        && items
                            .iter()
                            .map(Value::to_string)
                            .collect::<std::collections::HashSet<_>>()
                            .len()
                            == items.len()
                }),
                _ => value.is_null() || value.as_i64().is_some_and(|n| (0..=100).contains(&n)),
            };
            if !valid {
                return Err("Invalid policy field value".into());
            }
        }
        Ok(())
    }
}
