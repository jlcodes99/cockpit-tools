use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeupPlatform {
    Antigravity,
    Codex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum WakeupOperation {
    State {
        platform: WakeupPlatform,
    },
    SaveState {
        platform: WakeupPlatform,
        state: Value,
        expected_rules_revision: Option<u64>,
    },
    History {
        platform: WakeupPlatform,
        #[serde(default)]
        retry: bool,
    },
    ClearHistory {
        platform: WakeupPlatform,
    },
    RunEnabled {
        platform: WakeupPlatform,
    },
    CodexRunTask {
        task_id: String,
        run_id: Option<String>,
    },
    AntigravityTrigger {
        account_id: String,
        model: String,
        prompt: Option<String>,
        max_output_tokens: Option<u32>,
        cancel_scope_id: Option<String>,
        transport_mode: Option<String>,
    },
    CodexTrigger {
        account_ids: Vec<String>,
        prompt: Option<String>,
        model: Option<String>,
        model_reasoning_effort: Option<String>,
        run_id: Option<String>,
        cancel_scope_id: Option<String>,
    },
    CancelScope {
        platform: WakeupPlatform,
        scope_id: String,
    },
    ReleaseScope {
        platform: WakeupPlatform,
        scope_id: String,
    },
    Models {},
    ValidateCrontab {
        expression: String,
    },
}

pub fn mcp_tools() -> Vec<Value> {
    let platform = json!({"type":"string","enum":["antigravity","codex"]});
    let string = json!({"type":"string","minLength":1,"maxLength":4096});
    let entries = [
        ("state", "Read native wakeup scheduler state, including configured tasks and schedules.", json!({"platform":platform}), vec!["platform"], true),
        ("save_state", "Replace native wakeup scheduler rules. Read state first and preserve all tasks to keep. Antigravity state uses enabled and tasks; send its rulesRevision as expectedRulesRevision for concurrent edit protection. Codex state uses enabled, tasks, modelPresets, modelPresetMigrations. Returns normalized native state.",json!({"platform":platform,"state":{"type":"object","description":"State object returned by cockpit_wakeup_state, with desired task changes."},"expectedRulesRevision":{"type":"integer","minimum":0}}),vec!["platform","state"],false),
        ("history", "Read safe wakeup history summaries and completeness status.",json!({"platform":platform,"retry":{"type":"boolean"}}),vec!["platform"],true),
        ("clear_history", "Clear stored wakeup history for this platform.",json!({"platform":platform}),vec!["platform"],false),
        ("run_enabled", "Execute enabled native wakeup tasks now. May consume provider quota and trigger configured confirmation flows.",json!({"platform":platform}),vec!["platform"],false),
        ("codex_run_task", "Execute one saved Codex wakeup task by ID, using native scheduler checks.",json!({"taskId":string,"runId":string}),vec!["taskId"],false),
        ("antigravity_trigger", "Send a manual wakeup request to one Antigravity account. May consume quota.",json!({"accountId":string,"model":string,"prompt":{"type":"string","maxLength":65536},"maxOutputTokens":{"type":"integer","minimum":0},"cancelScopeId":string,"transportMode":{"type":"string","enum":["acp","clientless","language_server"]}}),vec!["accountId","model"],false),
        ("codex_trigger", "Send manual wakeup requests to saved Codex accounts using native execution. May consume quota.",json!({"accountIds":{"type":"array","minItems":1,"maxItems":100,"items":string},"prompt":{"type":"string","maxLength":65536},"model":string,"modelReasoningEffort":string,"runId":string,"cancelScopeId":string}),vec!["accountIds"],false),
        ("cancel_scope", "Cancel active wakeup requests in one caller-selected scope.",json!({"platform":platform,"scopeId":string}),vec!["platform","scopeId"],false),
        ("release_scope", "Release a cancelled wakeup scope using native lifecycle handling.",json!({"platform":platform,"scopeId":string}),vec!["platform","scopeId"],false),
        ("models", "Fetch models available for Antigravity wakeup.",json!({}),vec![],true),
        ("validate_crontab", "Validate a native Antigravity wakeup cron expression.",json!({"expression":string}),vec!["expression"],true),
    ];
    entries.into_iter().map(|(name, description, properties, required, read)|json!({
        "name":format!("cockpit_wakeup_{name}"),"description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read,"destructiveHint":name=="clear_history","idempotentHint":read,"openWorldHint":matches!(name,"run_enabled"|"codex_trigger"|"antigravity_trigger"|"codex_run_task"|"models")}
    })).collect()
}

pub fn mcp_operation(name: &str, arguments: Value) -> Option<Result<WakeupOperation, String>> {
    let action = name.strip_prefix("cockpit_wakeup_")?;
    if !matches!(
        action,
        "state"
            | "save_state"
            | "history"
            | "clear_history"
            | "run_enabled"
            | "codex_run_task"
            | "antigravity_trigger"
            | "codex_trigger"
            | "cancel_scope"
            | "release_scope"
            | "models"
            | "validate_crontab"
    ) {
        return None;
    }
    Some((|| {
        let Value::Object(mut args) = arguments else {
            return Err("arguments_must_be_object".into());
        };
        if args.insert("action".into(), json!(action)).is_some() {
            return Err("unexpected_action".into());
        }
        let command: WakeupOperation =
            serde_json::from_value(Value::Object(args)).map_err(|_| "invalid_wakeup_arguments")?;
        command.validate()?;
        Ok(command)
    })())
}

impl WakeupOperation {
    pub fn validate(&self) -> Result<(), String> {
        let text = |v: &str| !v.is_empty() && v.len() <= 4096 && !v.chars().any(char::is_control);
        let ok = match self {
            Self::SaveState { state, .. } => {
                state.is_object()
                    && state["enabled"].is_boolean()
                    && state["tasks"].as_array().is_some_and(|t| t.len() <= 1000)
            }
            Self::CodexRunTask { task_id, .. } => text(task_id),
            Self::AntigravityTrigger {
                model,
                prompt,
                transport_mode,
                ..
            } => {
                text(model)
                    && prompt.as_ref().is_none_or(|v| v.len() <= 65536)
                    && transport_mode
                        .as_deref()
                        .is_none_or(|v| matches!(v, "acp" | "clientless" | "language_server"))
            }
            Self::CodexTrigger {
                account_ids,
                prompt,
                ..
            } => {
                !account_ids.is_empty()
                    && account_ids.len() <= 100
                    && prompt.as_ref().is_none_or(|v| v.len() <= 65536)
            }
            Self::CancelScope { scope_id, .. } | Self::ReleaseScope { scope_id, .. } => {
                text(scope_id)
            }
            Self::ValidateCrontab { expression } => text(expression),
            _ => true,
        };
        if ok {
            Ok(())
        } else {
            Err("invalid_wakeup_arguments".into())
        }
    }
}
