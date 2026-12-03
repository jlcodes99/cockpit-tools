use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingStrategy {
    Auto,
    Random,
    SingleAccount,
    QuotaHighFirst,
    QuotaLowFirst,
    PlanHighFirst,
    PlanLowFirst,
    ExpirySoonFirst,
    FiveHourResetSoonFirst,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CodexGatewayOperation {
    Status {},
    RequestLogs {
        start_at: i64,
        end_at: i64,
        page: u32,
        page_size: u32,
        account_id: Option<String>,
        model_query: Option<String>,
        success: Option<bool>,
    },
    RecoverAccounts {
        account_ids: Vec<String>,
    },
    Stats {
        start_at: i64,
        end_at: i64,
    },
    SetEnabled {
        enabled: bool,
    },
    SetPort {
        port: u16,
    },
    SetRouting {
        strategy: RoutingStrategy,
    },
    SetAccountQuotaFloor {
        account_id: String,
        hourly_percent: Option<i32>,
        weekly_percent: Option<i32>,
    },
    Instances {},
    StopInstance {
        instance_id: String,
        kind: String,
    },
    RestartInstance {
        instance_id: String,
        kind: String,
    },
}

pub fn mcp_tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1,"maxLength":200});
    let instance = json!({"instanceId":id,"kind":{"type":"string","enum":["providerGateway","mixedModel","boundOauth"]}});
    [
        ("request_logs","Read a bounded page of gateway request metadata and tokens. Times are Unix milliseconds. Payloads, provider errors and key values are excluded.",json!({"startAt":{"type":"integer","minimum":0},"endAt":{"type":"integer","minimum":0},"page":{"type":"integer","minimum":1},"pageSize":{"type":"integer","minimum":1,"maximum":200},"accountId":id,"modelQuery":{"type":"string","maxLength":500},"success":{"type":"boolean"}}),vec!["startAt","endAt","page","pageSize"],true,false),
        ("recover_accounts","Run the native API service account recovery flow for selected saved member IDs.",json!({"accountIds":{"type":"array","items":id,"minItems":1,"maxItems":100,"uniqueItems":true}}),vec!["accountIds"],false,false),
        ("status","Read running state and nonsecret API gateway settings and membership.",json!({}),vec![],true,false),
        ("stats","Read API gateway token, latency, success and cost totals and account/model/key-ID breakdowns for an inclusive Unix-millisecond range.",json!({"startAt":{"type":"integer","minimum":0},"endAt":{"type":"integer","minimum":0}}),vec!["startAt","endAt"],true,false),
        ("set_enabled","Start or stop the global Codex API gateway through the native command. Disabling may restore the default client profile configuration.",json!({"enabled":{"type":"boolean"}}),vec!["enabled"],false,true),
        ("set_port","Change the global API gateway listening port through the native command.",json!({"port":{"type":"integer","minimum":1,"maximum":65535}}),vec!["port"],false,true),
        ("set_routing","Change the API gateway account selection strategy. Custom uses the existing saved custom rules.",json!({"strategy":{"type":"string","enum":["auto","random","single_account","quota_high_first","quota_low_first","plan_high_first","plan_low_first","expiry_soon_first","five_hour_reset_soon_first","custom"]}}),vec!["strategy"],false,false),
        ("set_account_quota_floor","Set per-account short/weekly quota reserve percentages. Omitted or null windows clear their overrides, using native semantics.",json!({"accountId":id,"hourlyPercent":{"type":["integer","null"],"minimum":1,"maximum":100},"weeklyPercent":{"type":["integer","null"],"minimum":1,"maximum":100}}),vec!["accountId"],false,false),
        ("instances","Read actual per-instance gateway status with account IDs and port numbers.",json!({}),vec![],true,false),
        ("stop_instance","Stop one instance gateway by the instance ID and kind returned by instances. Native mixed routing disable behavior applies.",instance.clone(),vec!["instanceId","kind"],false,true),
        ("restart_instance","Restart one instance gateway by the instance ID and kind returned by instances.",instance,vec!["instanceId","kind"],false,true),
    ].into_iter().map(|(name,description,properties,required,read,destructive)| json!({
        "name":format!("cockpit_codex_gateway_{name}"),"description":description,
        "inputSchema":{"type":"object","additionalProperties":false,"properties":properties,"required":required},
        "annotations":{"readOnlyHint":read,"destructiveHint":destructive,"idempotentHint":name != "restart_instance","openWorldHint":false}
    })).collect()
}

pub fn mcp_operation(
    name: &str,
    arguments: Value,
) -> Option<Result<CodexGatewayOperation, String>> {
    let action = name.strip_prefix("cockpit_codex_gateway_")?;
    if !matches!(
        action,
        "request_logs"
            | "recover_accounts"
            | "status"
            | "stats"
            | "set_enabled"
            | "set_port"
            | "set_routing"
            | "set_account_quota_floor"
            | "instances"
            | "stop_instance"
            | "restart_instance"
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
        let command: CodexGatewayOperation =
            serde_json::from_value(Value::Object(args)).map_err(|_| "invalid_gateway_arguments")?;
        command.validate()?;
        Ok(command)
    })())
}

impl CodexGatewayOperation {
    pub fn validate(&self) -> Result<(), String> {
        let valid_id = |id: &str| {
            !id.is_empty()
                && id.len() <= 200
                && id.trim() == id
                && id != "."
                && id != ".."
                && !id.contains(['/', '\\', ':'])
                && !id.chars().any(char::is_control)
        };
        let valid = match self {
            Self::RequestLogs {
                start_at,
                end_at,
                page,
                page_size,
                account_id,
                model_query,
                ..
            } => {
                *start_at >= 0
                    && end_at >= start_at
                    && *page > 0
                    && (1..=200).contains(page_size)
                    && account_id.as_deref().is_none_or(valid_id)
                    && model_query.as_ref().is_none_or(|s| s.len() <= 500)
            }
            Self::RecoverAccounts { account_ids } => {
                !account_ids.is_empty()
                    && account_ids.len() <= 100
                    && account_ids.iter().all(|id| valid_id(id))
                    && account_ids
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        == account_ids.len()
            }
            Self::Stats { start_at, end_at } => *start_at >= 0 && end_at >= start_at,
            Self::SetPort { port } => *port > 0,
            Self::SetAccountQuotaFloor {
                account_id,
                hourly_percent,
                weekly_percent,
            } => {
                valid_id(account_id)
                    && [hourly_percent, weekly_percent]
                        .iter()
                        .all(|v| v.is_none_or(|v| (1..=100).contains(&v)))
            }
            Self::StopInstance { instance_id, kind }
            | Self::RestartInstance { instance_id, kind } => {
                valid_id(instance_id)
                    && matches!(
                        kind.as_str(),
                        "providerGateway" | "mixedModel" | "boundOauth"
                    )
            }
            _ => true,
        };
        if valid {
            Ok(())
        } else {
            Err("invalid_gateway_arguments".into())
        }
    }
}
