//! Typed MCP operations for the official Codex reset-card flow.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CodexResetOperation {
    Cards {
        account_id: String,
    },
    OfficialHistory {
        account_id: String,
        cursor: Option<String>,
    },
    UsageHistory {
        account_id: String,
        cursor: Option<i64>,
    },
    Redeem {
        account_id: String,
        redemption_id: Uuid,
        confirm: bool,
    },
}

pub fn mcp_tools() -> Vec<Value> {
    let id = json!({"type":"string","minLength":1,"description":"Saved Codex account ID from cockpit_accounts_list."});
    let tools = [
        ("cards", "Read the official Codex reset-card balance, availability and expiry for a saved account.", json!({"accountId":id}), vec!["accountId"], true),
        ("official_history", "Read official Codex reset-card grant and redemption events. Pass nextCursor unchanged to continue.", json!({"accountId":id,"cursor":{"type":"string","maxLength":4096}}), vec!["accountId"], true),
        ("usage_history", "Read Cockpit's local reset-card attempts and receipts for this account. Pass nextCursor to continue.", json!({"accountId":id,"cursor":{"type":"integer","minimum":1}}), vec!["accountId"], true),
        ("redeem", "Redeem one Codex reset card on behalf of the user after explicit authorization. Codex selects the card and eligible quota windows. Generate a UUID v4 for each intended redemption. If the response is missing or unconfirmed, retry with the same redemptionId.", json!({"accountId":id,"redemptionId":{"type":"string","format":"uuid","description":"One UUID v4 per intended redemption. Reuse it when retrying the same intent."},"confirm":{"type":"boolean","const":true}}), vec!["accountId","redemptionId","confirm"], false),
    ];
    tools.into_iter().map(|(name, description, properties, required, read_only)| json!({
        "name":format!("cockpit_codex_reset_{name}"),
        "description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read_only,"destructiveHint":!read_only,"idempotentHint":true,"openWorldHint":name != "usage_history"}
    })).collect()
}

pub fn mcp_operation(name: &str, arguments: Value) -> Option<Result<CodexResetOperation, String>> {
    let action = name.strip_prefix("cockpit_codex_reset_")?;
    if !matches!(
        action,
        "cards" | "official_history" | "usage_history" | "redeem"
    ) {
        return None;
    }
    Some((|| {
        let Value::Object(mut args) = arguments else {
            return Err("Tool arguments must be an object".into());
        };
        if args.insert("action".into(), json!(action)).is_some() {
            return Err("Unknown tool argument".into());
        }
        let command: CodexResetOperation = serde_json::from_value(Value::Object(args))
            .map_err(|_| "Invalid reset-card arguments")?;
        command.validate().map_err(str::to_owned)?;
        Ok(command)
    })())
}

impl CodexResetOperation {
    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Redeem { confirm: false, .. } => {
                Err("Reset-card redemption requires confirm=true")
            }
            Self::Redeem { redemption_id, .. } if redemption_id.get_version_num() != 4 => {
                Err("redemptionId must be a UUID v4")
            }
            Self::OfficialHistory {
                cursor: Some(cursor),
                ..
            } if cursor.len() > 4096 => Err("Invalid reset-card history cursor"),
            Self::UsageHistory {
                cursor: Some(cursor),
                ..
            } if *cursor <= 0 => Err("Invalid reset-card history cursor"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_redemption_intent_and_preserves_uuid() {
        let id = "2ca512c6-d714-4596-986a-25214f0f24c2";
        let name = "cockpit_codex_reset_redeem";
        for args in [
            json!({"accountId":"saved","redemptionId":id}),
            json!({"accountId":"saved","redemptionId":id,"confirm":false}),
            json!({"accountId":"saved","redemptionId":"00000000-0000-0000-0000-000000000000","confirm":true}),
            json!({"accountId":"saved","redemptionId":id,"confirm":true,"creditId":"other"}),
        ] {
            assert!(mcp_operation(name, args).unwrap().is_err());
        }
        let parsed = mcp_operation(
            name,
            json!({"accountId":"saved","redemptionId":id,"confirm":true}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap()["redemptionId"], id);
    }
}
