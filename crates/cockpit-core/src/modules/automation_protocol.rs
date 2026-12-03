//! Versioned account automation commands used by the desktop host and CLI.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[path = "automation_account_library.rs"]
mod account_library;
pub use account_library::AccountLibraryOperation;

#[path = "automation_antigravity.rs"]
mod automation_antigravity;
pub use automation_antigravity::{
    AntigravityOperation, AntigravityTarget, AntigravityUsageQuery, InstanceInitMode,
};

#[path = "automation_codex_reset.rs"]
mod codex_reset;
pub use codex_reset::CodexResetOperation;

#[path = "automation_codex_sessions.rs"]
pub mod codex_sessions;
pub use codex_sessions::CodexSessionOperation;
#[path = "automation_codex_instances.rs"]
pub mod codex_instances;
pub use codex_instances::CodexInstanceOperation;
#[path = "automation_codex_gateway.rs"]
pub mod codex_gateway;
pub use codex_gateway::CodexGatewayOperation;
#[path = "automation_switch_policy.rs"]
pub mod switch_policy;
pub use switch_policy::SwitchPolicyOperation;
#[path = "automation_wakeup.rs"]
pub mod wakeup;
pub use wakeup::WakeupOperation;

macro_rules! platforms {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub enum AccountPlatform {
            $(#[serde(rename = $name)] $variant),+
        }

        impl AccountPlatform {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }
        }
    };
}

platforms! {
    Antigravity => "antigravity",
    AntigravityIde => "antigravity_ide",
    Codex => "codex",
    Claude => "claude_manager",
    Zed => "zed",
    Copilot => "github-copilot",
    Windsurf => "windsurf",
    Kiro => "kiro",
    Cursor => "cursor",
    Grok => "grok",
    Codebuddy => "codebuddy",
    CodebuddyCn => "codebuddy_cn",
    Qoder => "qoder",
    QoderCn => "qoder_cn",
    Zcode => "zcode",
    Trae => "trae",
    TraeSolo => "trae_solo",
    TraeCn => "trae_cn",
    TraeSoloCn => "trae_solo_cn",
    Workbuddy => "workbuddy",
    WorkbuddyAi => "workbuddy_ai",
    Minimax => "minimaxcode",
}

pub const VERSION: u32 = 1;
pub const REQUEST_TYPE: &str = "request.automation";
pub const RESPONSE_TYPE: &str = "response.automation";
pub const CODEBUDDY_CN_CLI_TARGET: &str = "codebuddy_cn_cli";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Operation {
    AccountLibrary {
        command: AccountLibraryOperation,
    },
    CodexGateway {
        command: CodexGatewayOperation,
    },
    SwitchPolicy {
        command: SwitchPolicyOperation,
    },
    Wakeup {
        command: WakeupOperation,
    },
    CodexSessions {
        command: CodexSessionOperation,
    },
    CodexInstances {
        command: CodexInstanceOperation,
    },
    CodexReset {
        command: CodexResetOperation,
    },
    Antigravity {
        command: AntigravityOperation,
    },
    Platforms,
    List {
        platform: AccountPlatform,
    },
    ListCodebuddyCnCli,
    Quota {
        platform: AccountPlatform,
        account_id: String,
        #[serde(default)]
        refresh: bool,
    },
    CodebuddyCnCliQuota {
        account_id: String,
        #[serde(default)]
        refresh: bool,
    },
    Switch {
        platform: AccountPlatform,
        account_id: String,
    },
    LaunchCodebuddyCnCli {
        account_id: String,
    },
    ApiMembers,
    ApiAdd {
        account_ids: Vec<String>,
    },
    ApiRemove {
        account_ids: Vec<String>,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub version: u32,
    pub request_id: String,
    pub auth_token: String,
    pub command: Operation,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Request")
            .field("version", &self.version)
            .field("request_id", &self.request_id)
            .field("command", &self.command)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub version: u32,
    pub request_id: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    Ok { data: Value },
    Error { code: String, message: String },
}

/// Explicit MCP allowlist shared by the CLI transport and desktop protocol.
pub fn mcp_tools() -> Vec<Value> {
    let platform = json!({"type":"string", "enum": AccountPlatform::ALL.iter().map(|p| p.as_str()).collect::<Vec<_>>()});
    let id = json!({"type":"string", "minLength":1});
    let ids = json!({"type":"array", "items":id.clone(), "minItems":1});
    let mut tools = vec![
        mcp_tool(
            "cockpit_platforms",
            "List supported saved-account platforms.",
            json!({}),
            &[],
            true,
            false,
        ),
        mcp_tool(
            "cockpit_accounts_list",
            "List saved account summaries without credentials.",
            json!({"platform":platform}),
            &["platform"],
            true,
            false,
        ),
        mcp_tool(
            "cockpit_account_quota",
            "Read account quota; refresh=true contacts the provider.",
            json!({"platform":platform,"accountId":id,"refresh":{"type":"boolean","default":false}}),
            &["platform", "accountId"],
            false,
            false,
        ),
        mcp_tool(
            "cockpit_account_switch",
            "Apply a saved account to its default client; may restart that client.",
            json!({"platform":platform,"accountId":id}),
            &["platform", "accountId"],
            false,
            true,
        ),
        mcp_tool(
            "cockpit_api_members",
            "Read configured Codex API service members.",
            json!({}),
            &[],
            true,
            false,
        ),
        mcp_tool(
            "cockpit_api_add",
            "Add saved accounts to the Codex API service.",
            json!({"accountIds":ids}),
            &["accountIds"],
            false,
            false,
        ),
        mcp_tool(
            "cockpit_api_remove",
            "Remove saved accounts from the Codex API service.",
            json!({"accountIds":ids}),
            &["accountIds"],
            false,
            true,
        ),
    ];
    tools.extend(codex_sessions::mcp_tools());
    tools.extend(codex_instances::mcp_tools());
    tools.extend(codex_reset::mcp_tools());
    tools.extend(automation_antigravity::mcp_tools());
    tools.extend(codex_gateway::mcp_tools());
    tools.extend(switch_policy::mcp_tools());
    tools.extend(wakeup::mcp_tools());
    tools.extend(account_library::mcp_tools());
    tools
}

pub(super) fn mcp_tool(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read_only,"destructiveHint":destructive,"idempotentHint":read_only,"openWorldHint":false}})
}

pub(super) fn checked_arguments(
    arguments: Value,
    allowed: &[&str],
) -> Result<serde_json::Map<String, Value>, String> {
    let Value::Object(arguments) = arguments else {
        return Err("Tool arguments must be an object".into());
    };
    if arguments.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("Unknown tool argument".into());
    }
    Ok(arguments)
}

pub fn mcp_operation(name: &str, arguments: Value) -> Result<Operation, String> {
    if name.starts_with("cockpit_accounts_manage_") {
        return account_library::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::AccountLibrary { command });
    }
    if name.starts_with("cockpit_codex_gateway_") {
        return codex_gateway::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::CodexGateway { command });
    }
    if name.starts_with("cockpit_wakeup_") {
        return wakeup::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::Wakeup { command });
    }
    if name.starts_with("cockpit_antigravity_auto_switch_")
        || name.starts_with("cockpit_codex_auto_switch_")
    {
        return switch_policy::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::SwitchPolicy { command });
    }
    if name.starts_with("cockpit_codex_sessions_") {
        return codex_sessions::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::CodexSessions { command });
    }
    if name.starts_with("cockpit_codex_instances_") {
        return codex_instances::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::CodexInstances { command });
    }
    if name.starts_with("cockpit_codex_reset_") {
        return codex_reset::mcp_operation(name, arguments)
            .ok_or_else(|| "Unknown MCP tool".to_string())?
            .map(|command| Operation::CodexReset { command });
    }
    if name.starts_with("cockpit_antigravity_") {
        return automation_antigravity::mcp_operation(name, arguments);
    }
    let (operation, keys): (&str, &[&str]) = match name {
        "cockpit_platforms" => ("platforms", &[]),
        "cockpit_accounts_list" => ("list", &["platform"]),
        "cockpit_account_quota" => ("quota", &["platform", "accountId", "refresh"]),
        "cockpit_account_switch" => ("switch", &["platform", "accountId"]),
        "cockpit_api_members" => ("api_members", &[]),
        "cockpit_api_add" => ("api_add", &["accountIds"]),
        "cockpit_api_remove" => ("api_remove", &["accountIds"]),
        _ => return Err("Unknown MCP tool".into()),
    };
    let mut args = checked_arguments(arguments, keys)?;
    args.insert("operation".into(), json!(operation));
    serde_json::from_value(Value::Object(args)).map_err(|_| "Invalid MCP tool arguments".into())
}

#[cfg(test)]
mod mcp_tests {
    use super::*;
    #[test]
    fn legacy_wire_contract_and_named_mcp_allowlist() {
        assert_eq!(VERSION, 1);
        let command = mcp_operation(
            "cockpit_account_quota",
            json!({"platform":"antigravity_ide","accountId":"saved"}),
        )
        .unwrap();
        assert!(matches!(
            command,
            Operation::Quota {
                platform: AccountPlatform::AntigravityIde,
                refresh: false,
                ..
            }
        ));
        assert_eq!(
            serde_json::to_value(command).unwrap(),
            json!({"operation":"quota","platform":"antigravity_ide","accountId":"saved","refresh":false})
        );
        for args in [
            json!({"operation":"switch"}),
            json!({"command":"switch_account"}),
            json!(null),
        ] {
            assert!(mcp_operation("cockpit_platforms", args).is_err());
        }
        assert!(mcp_operation("switch_account", json!({})).is_err());
    }
    #[test]
    fn catalog_has_unique_explicit_tools() {
        let tools = mcp_tools();
        let names: std::collections::HashSet<_> =
            tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), tools.len());
        for tool in tools {
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
            assert!(tool["annotations"]["readOnlyHint"].is_boolean());
        }
    }
}
