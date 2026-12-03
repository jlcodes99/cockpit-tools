//! Typed Antigravity automation; desktop and IDE registries are always explicit.
use super::{checked_arguments, mcp_tool, Operation};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntigravityTarget {
    Desktop,
    Ide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstanceInitMode {
    Empty,
    Copy,
    ExistingDir,
}
impl InstanceInitMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Copy => "copy",
            Self::ExistingDir => "existing_dir",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AntigravityUsageQuery {
    pub preset: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub granularity: Option<String>,
    pub model: Option<String>,
    pub workspace: Option<String>,
    pub kind: Option<String>,
    pub search: Option<String>,
    pub source: Option<String>,
    pub usage_page: Option<usize>,
    pub tz_offset_minutes: Option<i32>,
    pub sort: Option<String>,
    pub order: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AntigravityOperation {
    InstancesList {
        target: AntigravityTarget,
    },
    InstancesDefaults {
        target: AntigravityTarget,
    },
    InstancesStatus {
        target: AntigravityTarget,
        instance_id: String,
    },
    InstancesCreate {
        target: AntigravityTarget,
        name: String,
        user_data_dir: String,
        init_mode: InstanceInitMode,
        copy_source_instance_id: Option<String>,
        account_id: Option<String>,
    },
    InstancesUpdate {
        target: AntigravityTarget,
        instance_id: String,
        name: Option<String>,
        account_id: Option<String>,
        #[serde(default)]
        clear_account: bool,
        follow_local_account: Option<bool>,
    },
    InstancesStart {
        target: AntigravityTarget,
        instance_id: String,
    },
    InstancesStop {
        target: AntigravityTarget,
        instance_id: String,
    },
    InstancesSwitch {
        target: AntigravityTarget,
        instance_id: String,
        account_id: String,
    },
    InstancesFocus {
        target: AntigravityTarget,
        instance_id: String,
    },
    InstancesDelete {
        target: AntigravityTarget,
        instance_id: String,
    },
    UsageQuery {
        query: Option<AntigravityUsageQuery>,
    },
    UsageSync {
        #[serde(default)]
        rebuild: bool,
        query: Option<AntigravityUsageQuery>,
    },
    UsageDetail {
        conversation_id: String,
    },
    UsageSettings {},
}

pub fn mcp_tools() -> Vec<Value> {
    let target = json!({"type":"string","enum":["desktop","ide"],"description":"Select the desktop or IDE instance registry explicitly."});
    let id = json!({"type":"string","minLength":1,"description":"Exact saved instance ID. __default__ explicitly selects the main instance."});
    let account = json!({"type":"string","minLength":1});
    let mut tools = Vec::new();
    for (suffix, description, read, destructive) in [
        ("list", "List saved instances and their observed running state.", true, false),
        ("defaults", "Read instance directory defaults.", true, false),
        ("status", "Read the state of one exact saved instance.", true, false),
        ("start", "Start or restart one exact saved instance with its configured account.", false, true),
        ("stop", "Stop one exact saved instance.", false, true),
        ("focus", "Focus one exact saved instance window.", false, false),
        ("delete", "Delete one stopped named instance registration and its owned profile data. Main instance cannot be deleted.", false, true),
    ] {
        let mut props = json!({"target":target});
        let required = if matches!(suffix, "list" | "defaults") { vec!["target"] } else { props["instanceId"] = id.clone(); vec!["target","instanceId"] };
        tools.push(mcp_tool(&format!("cockpit_antigravity_instances_{suffix}"), description, props, &required, read, destructive));
    }
    tools.push(mcp_tool("cockpit_antigravity_instances_create", "Create a named profile without starting it. Copy mode requires an exact source instance ID.", json!({"target":target,"name":{"type":"string","minLength":1},"userDataDir":{"type":"string","minLength":1},"initMode":{"type":"string","enum":["empty","copy","existing_dir"]},"copySourceInstanceId":id,"accountId":account}), &["target","name","userDataDir","initMode"], false, false));
    tools.push(mcp_tool("cockpit_antigravity_instances_update", "Update one exact instance name or account binding without launching. clearAccount explicitly removes the binding; followLocalAccount only applies to __default__.", json!({"target":target,"instanceId":id,"name":{"type":"string","minLength":1},"accountId":account,"clearAccount":{"type":"boolean"},"followLocalAccount":{"type":"boolean"}}), &["target","instanceId"], false, false));
    tools.push(mcp_tool("cockpit_antigravity_instances_switch", "Switch one exact instance to a saved account and restart it. Default instance uses the existing client account switch.", json!({"target":target,"instanceId":id,"accountId":account}), &["target","instanceId","accountId"], false, true));
    let query = json!({"type":"object","additionalProperties":false,"properties":{
        "preset":{"type":"string","enum":["today","7d","30d","month","all","custom"]},
        "from":{"type":"string"},"to":{"type":"string"},"granularity":{"type":"string","enum":["hour","day","week","month"]},
        "model":{"type":"string"},"workspace":{"type":"string"},"kind":{"type":"string","enum":["","main","swarm","subagent"]},
        "source":{"type":"string","enum":["","desktop","cli"]},"search":{"type":"string"},
        "usagePage":{"type":"integer","minimum":1},"tzOffsetMinutes":{"type":"integer","minimum":-840,"maximum":840},
        "sort":{"type":"string"},"order":{"type":"string","enum":["asc","desc"]},"page":{"type":"integer","minimum":1},"pageSize":{"type":"integer","minimum":1,"maximum":1000}}});
    tools.push(mcp_tool("cockpit_antigravity_usage_query", "Query cached Antigravity desktop/CLI session token statistics. Exact and estimated totals remain separate.", json!({"query":query}), &[], true, false));
    tools.push(mcp_tool("cockpit_antigravity_usage_sync", "Scan configured local Antigravity sources into Cockpit's usage cache. rebuild=true rebuilds only this cache.", json!({"query":query,"rebuild":{"type":"boolean","default":false}}), &[], false, false));
    tools.push(mcp_tool("cockpit_antigravity_usage_detail", "Read one exact conversation's token turns, models and context audit without transcript text.", json!({"conversationId":{"type":"string","minLength":1}}), &["conversationId"], true, false));
    tools.push(mcp_tool(
        "cockpit_antigravity_usage_settings",
        "Read configured token usage source directories and rehydrate status.",
        json!({}),
        &[],
        true,
        false,
    ));
    tools
}

pub fn mcp_operation(name: &str, arguments: Value) -> Result<Operation, String> {
    let tools = mcp_tools();
    let tool = tools
        .iter()
        .find(|tool| tool["name"] == name)
        .ok_or("Unknown MCP tool")?;
    let properties = tool["inputSchema"]["properties"]
        .as_object()
        .expect("tool properties");
    let keys: Vec<_> = properties.keys().map(String::as_str).collect();
    let mut args = checked_arguments(arguments, &keys)?;
    let action = name
        .strip_prefix("cockpit_antigravity_")
        .ok_or("Unknown MCP tool")?;
    args.insert("action".into(), json!(action));
    let command = serde_json::from_value(Value::Object(args))
        .map_err(|_| "Invalid MCP tool arguments".to_string())?;
    Ok(Operation::Antigravity { command })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_targets_and_schema_are_required() {
        assert!(
            matches!(mcp_operation("cockpit_antigravity_instances_start", json!({"target":"ide","instanceId":"named"})).unwrap(), Operation::Antigravity {command: AntigravityOperation::InstancesStart {target:AntigravityTarget::Ide,instance_id}} if instance_id == "named")
        );
        for args in [
            json!({"instanceId":"named"}),
            json!({"target":"unknown","instanceId":"named"}),
            json!({"target":"desktop","instanceId":"named","extraArgs":"--token=secret"}),
        ] {
            assert!(mcp_operation("cockpit_antigravity_instances_start", args).is_err());
        }
        assert!(mcp_operation(
            "cockpit_antigravity_usage_query",
            json!({"query":{"rawCommand":"secret"}})
        )
        .is_err());
        assert!(mcp_operation("cockpit_antigravity_instances_close_all", json!({})).is_err());
    }
    #[test]
    fn every_catalog_entry_maps_to_typed_wire_operation() {
        for tool in mcp_tools() {
            let name = tool["name"].as_str().unwrap();
            let mut args = json!({});
            for key in tool["inputSchema"]["required"].as_array().unwrap() {
                let key = key.as_str().unwrap();
                args[key] = json!(match key {
                    "target" => "desktop",
                    "initMode" => "empty",
                    _ => "fixture",
                });
            }
            let command = mcp_operation(name, args).unwrap();
            let wire = serde_json::to_value(command).unwrap();
            assert_eq!(wire["operation"], "antigravity");
            assert_eq!(
                wire["command"]["action"],
                name.trim_start_matches("cockpit_antigravity_")
            );
        }
    }
}
