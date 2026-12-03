//! Named Codex client lifecycle. The host executes the native instance commands.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LaunchMode {
    App,
    Cli,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CodexInstanceOperation {
    List {},
    Create {
        name: String,
        user_data_dir: Option<String>,
        working_dir: Option<String>,
        bind_account_id: Option<String>,
        launch_mode: Option<LaunchMode>,
    },
    Update {
        instance_id: String,
        name: Option<String>,
        working_dir: Option<String>,
        launch_mode: Option<LaunchMode>,
    },
    Delete {
        instance_id: String,
    },
    Start {
        instance_id: String,
    },
    Stop {
        instance_id: String,
    },
    SwitchAccount {
        instance_id: String,
        account_id: String,
        #[serde(default)]
        launch: bool,
    },
}

fn id_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":200,"pattern":r"^[^/\\:\u0000-\u001f]+$"})
}
fn path_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":4096,"description":"Absolute local filesystem path."})
}
fn name_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":200})
}
fn mode_schema() -> Value {
    json!({"type":"string","enum":["app","cli"]})
}

pub fn mcp_tools() -> Vec<Value> {
    let id = json!({"instanceId":id_schema()});
    [
        ("list", "List Codex client instances, including __default__, with fresh observed runtime state. Credential and launch-argument fields are omitted.",json!({}),vec![],true,false),
        ("create", "Create a named, empty managed Codex profile without launching it. Omitting userDataDir allocates a new directory under Cockpit's configured Codex instances root. An optional saved account is projected using the native command.",json!({"name":name_schema(),"userDataDir":path_schema(),"workingDir":path_schema(),"bindAccountId":id_schema(),"launchMode":mode_schema()}),vec!["name"],false,false),
        ("update", "Update a managed Codex instance's name, working directory or launch mode using the native command. Use switch_account to change credentials; use an empty workingDir to clear it.",json!({"instanceId":id_schema(),"name":name_schema(),"workingDir":{"type":"string","maxLength":4096},"launchMode":mode_schema()}),vec!["instanceId"],false,false),
        ("delete", "Delete a named Codex instance and its profile directory using Cockpit's native stop/delete flow. This removes local profile/session data. __default__ cannot be deleted.",id.clone(),vec!["instanceId"],false,true),
        ("start", "Run Cockpit's native start flow for one Codex instance. App mode may stop/relaunch the existing desktop runtime; CLI mode prepares its profile and uses existing native resume behavior. A successful request is not proof that a client process is running: inspect returned running.",id.clone(),vec!["instanceId"],false,true),
        ("stop", "Stop one Codex instance through the native command, including its managed gateway and resume tracking.",id,vec!["instanceId"],false,true),
        ("switch_account", "Switch ONLY this Codex instance to a saved account using the native preflight, stop, credential projection and binding flow. Desktop mode stops the selected client. launch=false (default) preserves the native switch-only behavior; launch=true subsequently invokes the native start flow. CLI mode does not claim a desktop restart. Does not change the global selected account. Inspect returned running and launchRequested.",json!({"instanceId":id_schema(),"accountId":id_schema(),"launch":{"type":"boolean","default":false}}),vec!["instanceId","accountId"],false,true),
    ].into_iter().map(|(name,description,properties,required,read,destructive)|json!({
        "name":format!("cockpit_codex_instances_{name}"),"description":description,
        "inputSchema":{"type":"object","additionalProperties":false,"properties":properties,"required":required},
        "annotations":{"readOnlyHint":read,"destructiveHint":destructive,"idempotentHint":read,"openWorldHint":false}
    })).collect()
}

pub fn mcp_operation(
    name: &str,
    arguments: Value,
) -> Option<Result<CodexInstanceOperation, String>> {
    let action = name.strip_prefix("cockpit_codex_instances_")?;
    if !matches!(
        action,
        "list" | "create" | "update" | "delete" | "start" | "stop" | "switch_account"
    ) {
        return None;
    }
    Some((|| {
        let mut args = arguments
            .as_object()
            .cloned()
            .ok_or("arguments_must_be_object")?;
        if args.contains_key("action") {
            return Err("unexpected_action".into());
        }
        args.insert("action".into(), json!(action));
        let command: CodexInstanceOperation = serde_json::from_value(Value::Object(args))
            .map_err(|_| "invalid_instance_arguments")?;
        command.validate()?;
        Ok(command)
    })())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.trim() == id
        && !matches!(id, "." | "..")
        && !id.contains(['/', '\\', ':'])
        && !id.chars().any(char::is_control)
}
fn valid_name(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 200 && !value.chars().any(char::is_control)
}
fn valid_path(value: &str, allow_empty: bool) -> bool {
    (allow_empty && value.is_empty())
        || (!value.is_empty()
            && value.len() <= 4096
            && !value.chars().any(char::is_control)
            && std::path::Path::new(value).is_absolute())
}
impl CodexInstanceOperation {
    pub fn validate(&self) -> Result<(), String> {
        let valid = match self {
            Self::List {} => true,
            Self::Create {
                name,
                user_data_dir,
                working_dir,
                bind_account_id,
                ..
            } => {
                valid_name(name)
                    && user_data_dir
                        .as_deref()
                        .is_none_or(|v| valid_path(v, false))
                    && working_dir.as_deref().is_none_or(|v| valid_path(v, false))
                    && bind_account_id.as_deref().is_none_or(valid_id)
            }
            Self::Update {
                instance_id,
                name,
                working_dir,
                launch_mode,
            } => {
                valid_id(instance_id)
                    && (name.is_some() || working_dir.is_some() || launch_mode.is_some())
                    && name.as_deref().is_none_or(valid_name)
                    && working_dir.as_deref().is_none_or(|v| valid_path(v, true))
            }
            Self::Delete { instance_id } => valid_id(instance_id) && instance_id != "__default__",
            Self::Start { instance_id } | Self::Stop { instance_id } => valid_id(instance_id),
            Self::SwitchAccount {
                instance_id,
                account_id,
                ..
            } => valid_id(instance_id) && valid_id(account_id),
        };
        if valid {
            Ok(())
        } else {
            Err("invalid_instance_arguments".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instance_tools_are_explicit_bounded_and_cannot_override_dispatch() {
        assert_eq!(mcp_tools().len(), 7);
        for (tool, args) in [
            (
                "switch_account",
                json!({"instanceId":"one","accountId":"../secret"}),
            ),
            (
                "switch_account",
                json!({"instanceId":"one","accountId":"saved","action":"delete"}),
            ),
            ("delete", json!({"instanceId":"__default__"})),
            ("create", json!({"name":"ok","userDataDir":"relative"})),
            ("create", json!({"name":"x".repeat(201)})),
            ("update", json!({"instanceId":"one"})),
            ("list", json!({"unexpected":"secret"})),
            ("start", json!({"instanceId":"one","extraArgs":"secret"})),
        ] {
            assert!(
                mcp_operation(&format!("cockpit_codex_instances_{tool}"), args)
                    .unwrap()
                    .is_err(),
                "expected {tool} to reject invalid arguments"
            );
        }
        assert!(mcp_operation("cockpit_codex_instances_arbitrary", json!({})).is_none());
    }
    #[test]
    fn instance_switch_default_preserves_native_switch_only_behavior() {
        let op = mcp_operation(
            "cockpit_codex_instances_switch_account",
            json!({"instanceId":"named","accountId":"saved"}),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            op,
            CodexInstanceOperation::SwitchAccount { launch: false, .. }
        ));
        assert!(mcp_operation(
            "cockpit_codex_instances_update",
            json!({"instanceId":"named","workingDir":""})
        )
        .unwrap()
        .is_ok());
        assert!(mcp_operation(
            "cockpit_codex_instances_create",
            json!({"name":"new","launchMode":"cli"})
        )
        .unwrap()
        .is_ok());
    }
}
