use super::{mcp_tool, AccountPlatform};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AccountLibraryOperation {
    SetTags {
        platform: AccountPlatform,
        account_id: String,
        tags: Vec<String>,
    },
    SetNote {
        platform: AccountPlatform,
        account_id: String,
        note: String,
    },
    SetName {
        account_id: String,
        name: String,
    },
    RecycleList {
        platform: AccountPlatform,
    },
    RecycleMove {
        platform: AccountPlatform,
        account_id: String,
    },
    RecycleRestore {
        platform: AccountPlatform,
        recycle_id: String,
    },
    RecyclePurge {
        platform: AccountPlatform,
        recycle_id: String,
        confirm: bool,
    },
}

pub fn mcp_tools() -> Vec<Value> {
    let platforms = json!({"type":"string","enum":AccountPlatform::ALL.iter().map(|p|p.as_str()).collect::<Vec<_>>()});
    let note_platform =
        json!({"type":"string","enum":["antigravity","antigravity_ide","codex","claude_manager"]});
    let recycle_platform =
        json!({"type":"string","enum":["antigravity","antigravity_ide","codex"]});
    let account_id = json!({"type":"string","minLength":1,"description":"Exact account ID from cockpit_accounts_list."});
    let recycle_id = json!({"type":"string","format":"uuid","description":"Entry ID from cockpit_accounts_manage_recycle_list."});
    [
        ("set_tags", "Replace the saved account's tags. Pass an empty array to clear them.", json!({"platform":platforms,"accountId":account_id,"tags":{"type":"array","maxItems":100,"items":{"type":"string","minLength":1,"maxLength":120}}}), vec!["platform","accountId","tags"], false, false),
        ("set_note", "Replace the account's plain note. Pass an empty string to clear it. Existing authentication details remain in the account store.", json!({"platform":note_platform,"accountId":account_id,"note":{"type":"string","maxLength":8192}}), vec!["platform","accountId","note"], false, false),
        ("set_name", "Change the saved display name of a Codex account.", json!({"accountId":account_id,"name":{"type":"string","maxLength":256}}), vec!["accountId","name"], false, false),
        ("recycle_list", "List recoverable account metadata in the selected platform's recycle bin.", json!({"platform":recycle_platform}), vec!["platform"], true, false),
        ("recycle_move", "Move one saved account to its recoverable recycle bin using the native account removal workflow.", json!({"platform":recycle_platform,"accountId":account_id}), vec!["platform","accountId"], false, true),
        ("recycle_restore", "Restore one account by its recycle entry ID.", json!({"platform":recycle_platform,"recycleId":recycle_id}), vec!["platform","recycleId"], false, false),
        ("recycle_purge", "Permanently remove one recycled account after the user authorizes deletion. Restoration is unavailable after this action.", json!({"platform":recycle_platform,"recycleId":recycle_id,"confirm":{"type":"boolean","const":true}}), vec!["platform","recycleId","confirm"], false, true),
    ].into_iter().map(|(name, description, properties, required, read_only, destructive)| {
        mcp_tool(&format!("cockpit_accounts_manage_{name}"), description, properties, &required, read_only, destructive)
    }).collect()
}

pub fn mcp_operation(
    name: &str,
    arguments: Value,
) -> Option<Result<AccountLibraryOperation, String>> {
    let action = name.strip_prefix("cockpit_accounts_manage_")?;
    if !matches!(
        action,
        "set_tags"
            | "set_note"
            | "set_name"
            | "recycle_list"
            | "recycle_move"
            | "recycle_restore"
            | "recycle_purge"
    ) {
        return None;
    }
    Some((|| {
        let Value::Object(mut args) = arguments else {
            return Err("Expected account management arguments".into());
        };
        if args.insert("action".into(), json!(action)).is_some() {
            return Err("Unexpected action field".into());
        }
        let command: AccountLibraryOperation = serde_json::from_value(Value::Object(args))
            .map_err(|_| "Invalid account management arguments")?;
        command.validate()?;
        Ok(command)
    })())
}

impl AccountLibraryOperation {
    pub fn validate(&self) -> Result<(), &'static str> {
        use AccountPlatform::{Antigravity, AntigravityIde, Claude, Codex};
        let bin_platform = |platform| matches!(platform, Antigravity | AntigravityIde | Codex);
        let bin_id = |id: &str| uuid::Uuid::parse_str(id).is_ok();
        match self {
            Self::SetTags { tags, .. }
                if tags.len() > 100
                    || tags.iter().any(|tag| {
                        tag.trim().is_empty()
                            || tag.chars().count() > 120
                            || tag.chars().any(char::is_control)
                    }) =>
            {
                Err("Invalid account tags")
            }
            Self::SetName { name, .. }
                if name.chars().count() > 256 || name.chars().any(char::is_control) =>
            {
                Err("Invalid account name")
            }
            Self::SetNote { platform, note, .. }
                if !(bin_platform(*platform) || *platform == Claude)
                    || note.chars().count() > 8192
                    || note.contains('\0') =>
            {
                Err("Invalid account note")
            }
            Self::RecycleList { platform } | Self::RecycleMove { platform, .. }
                if !bin_platform(*platform) =>
            {
                Err("This platform does not have a recoverable account recycle bin")
            }
            Self::RecycleRestore {
                platform,
                recycle_id,
            } if !bin_platform(*platform) || !bin_id(recycle_id) => {
                Err("Invalid account recycle entry")
            }
            Self::RecyclePurge {
                platform,
                recycle_id,
                confirm,
            } if !bin_platform(*platform) || !bin_id(recycle_id) || !*confirm => {
                Err("Invalid or unconfirmed permanent removal")
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn account_bin_rejects_unsupported_platforms_and_unconfirmed_delete() {
        let list = "cockpit_accounts_manage_recycle_list";
        assert!(mcp_operation(list, json!({"platform":"cursor"}))
            .unwrap()
            .is_err());
        let purge = "cockpit_accounts_manage_recycle_purge";
        let id = "f8395cda-c2fe-44c8-adbf-71caf7e3c21c";
        assert!(mcp_operation(
            purge,
            json!({"platform":"codex","recycleId":id,"confirm":false})
        )
        .unwrap()
        .is_err());
        assert!(mcp_operation(
            purge,
            json!({"platform":"codex","recycleId":id,"confirm":true})
        )
        .unwrap()
        .is_ok());
        assert!(mcp_operation(
            purge,
            json!({"platform":"codex","recycleId":"../sample","confirm":true})
        )
        .unwrap()
        .is_err());
    }
}
