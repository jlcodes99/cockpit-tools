//! Explicit MCP surface for Codex session management; no arbitrary host dispatch.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsageQuery {
    pub from_timestamp: Option<i64>,
    pub to_timestamp: Option<i64>,
    pub instance_id: Option<String>,
    pub model: Option<String>,
    pub project_key: Option<String>,
    pub session_id: Option<String>,
    #[serde(default)]
    pub include_projects: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsageCursor {
    pub timestamp: i64,
    pub request_id: String,
}

fn default_limit() -> usize {
    50
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum CodexSessionOperation {
    List {
        title_query: Option<String>,
        content_query: Option<String>,
        #[serde(default)]
        offset: usize,
        #[serde(default = "default_limit")]
        limit: usize,
    },
    ListTrash {
        #[serde(default)]
        offset: usize,
        #[serde(default = "default_limit")]
        limit: usize,
    },
    TokenStats {
        session_ids: Vec<String>,
    },
    Usage {
        #[serde(default)]
        query: UsageQuery,
    },
    UsageRequests {
        #[serde(default)]
        query: UsageQuery,
        cursor: Option<UsageCursor>,
    },
    SyncUsage {
        #[serde(default)]
        rebuild: bool,
        #[serde(default)]
        query: UsageQuery,
    },
    Trash {
        session_ids: Vec<String>,
    },
    Restore {
        session_ids: Vec<String>,
    },
    SyncToInstance {
        session_ids: Vec<String>,
        target_instance_id: String,
    },
}

fn id_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":200,"pattern":r"^[^/\\:\u0000-\u001f]+$"})
}

fn ids_schema() -> Value {
    json!({"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":id_schema()})
}

fn query_schema() -> Value {
    json!({"type":"object","additionalProperties":false,"properties":{
        "fromTimestamp":{"type":"integer","minimum":0,"description":"Inclusive Unix seconds."},
        "toTimestamp":{"type":"integer","minimum":0,"description":"Inclusive Unix seconds; must be >= fromTimestamp."},
        "instanceId":id_schema(),"sessionId":id_schema(),
        "model":{"type":"string","maxLength":500},
        "projectKey":{"type":"string","maxLength":4096},
        "includeProjects":{"type":"boolean","default":false}
    }})
}

pub fn mcp_tools() -> Vec<Value> {
    let page = json!({"offset":{"type":"integer","minimum":0,"default":0},
        "limit":{"type":"integer","minimum":1,"maximum":200,"default":50}});
    let mut list = page.clone();
    list["titleQuery"] = json!({"type":"string","maxLength":4096});
    list["contentQuery"] = json!({"type":"string","maxLength":4096,"description":"Search stored conversation text; may scan rollout files."});
    let tools = [
        ("list", "List sessions across configured Codex instances, including archived sessions. Returns rows, total and nextOffset; offsets refer to the current listing.", list, vec![], true, false, true),
        ("list_trash", "List recoverable trashed sessions across Codex instances. Returns rows, total and nextOffset.", page, vec![], true, false, true),
        ("token_stats", "Read token counts for selected sessions across Codex instances.", json!({"sessionIds":ids_schema()}), vec!["sessionIds"], true, false, true),
        ("usage", "Read cached Codex session usage totals and breakdowns. Run sync_usage to refresh the cache.", json!({"query":query_schema()}), vec![], true, false, true),
        ("usage_requests", "Read a page of up to 50 cached usage requests. Pass the returned nextCursor unchanged with the same query for the next page.", json!({"query":query_schema(),"cursor":{"type":"object","additionalProperties":false,"required":["timestamp","requestId"],"properties":{"timestamp":{"type":"integer","minimum":0},"requestId":{"type":"string","minLength":1,"maxLength":2048}}}}), vec![], true, false, true),
        ("sync_usage", "Scan local session rollouts and update the usage cache. rebuild=true rebuilds derived usage data; session originals are preserved. Error details are omitted; errorCount reports scan failures.", json!({"query":query_schema(),"rebuild":{"type":"boolean","default":false}}), vec![], false, false, true),
        ("trash", "Move selected sessions to recoverable trash across ALL configured instances. May remove their live client entries; restore is available. Does not permanently delete the trash.", json!({"sessionIds":ids_schema()}), vec!["sessionIds"], false, true, false),
        ("restore", "Restore selected sessions from recoverable trash across Codex instances.", json!({"sessionIds":ids_schema()}), vec!["sessionIds"], false, false, false),
        ("sync_to_instance", "Copy selected sessions to one configured Codex instance using Cockpit's existing backup and synchronization flow.", json!({"sessionIds":ids_schema(),"targetInstanceId":id_schema()}), vec!["sessionIds","targetInstanceId"], false, false, false),
    ];
    tools.into_iter().map(|(name, description, properties, required, read, destructive, idempotent)| json!({
        "name":format!("cockpit_codex_sessions_{name}"),"description":description,
        "inputSchema":{"type":"object","additionalProperties":false,"properties":properties,"required":required},
        "annotations":{"readOnlyHint":read,"destructiveHint":destructive,"idempotentHint":idempotent,"openWorldHint":false}
    })).collect()
}

pub fn mcp_operation(
    name: &str,
    arguments: Value,
) -> Option<Result<CodexSessionOperation, String>> {
    let action = name.strip_prefix("cockpit_codex_sessions_")?;
    if !matches!(
        action,
        "list"
            | "list_trash"
            | "token_stats"
            | "usage"
            | "usage_requests"
            | "sync_usage"
            | "trash"
            | "restore"
            | "sync_to_instance"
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
        let command: CodexSessionOperation =
            serde_json::from_value(Value::Object(args)).map_err(|_| "invalid_arguments")?;
        command.validate()?;
        Ok(command)
    })())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.trim() == id
        && id != "."
        && id != ".."
        && !id.contains(['/', '\\', ':'])
        && !id.chars().any(char::is_control)
}

impl CodexSessionOperation {
    /// Also called by the host: the authenticated protocol is a separate input boundary.
    pub fn validate(&self) -> Result<(), String> {
        let invalid = || "invalid_session_arguments".to_owned();
        match self {
            Self::List {
                title_query,
                content_query,
                limit,
                ..
            } => {
                if !(1..=200).contains(limit)
                    || [title_query, content_query]
                        .iter()
                        .any(|s| s.as_ref().is_some_and(|s| s.len() > 4096))
                {
                    return Err(invalid());
                }
            }
            Self::ListTrash { limit, .. } if !(1..=200).contains(limit) => return Err(invalid()),
            Self::TokenStats { session_ids }
            | Self::Trash { session_ids }
            | Self::Restore { session_ids }
            | Self::SyncToInstance { session_ids, .. } => {
                if session_ids.is_empty()
                    || session_ids.len() > 100
                    || session_ids.iter().any(|id| !valid_id(id))
                    || session_ids
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != session_ids.len()
                {
                    return Err(invalid());
                }
                if let Self::SyncToInstance {
                    target_instance_id, ..
                } = self
                {
                    if !valid_id(target_instance_id) {
                        return Err(invalid());
                    }
                }
            }
            Self::Usage { query }
            | Self::UsageRequests { query, .. }
            | Self::SyncUsage { query, .. } => {
                if query.from_timestamp.is_some_and(|n| n < 0)
                    || query.to_timestamp.is_some_and(|n| n < 0)
                    || matches!((query.from_timestamp, query.to_timestamp), (Some(a), Some(b)) if a > b)
                    || [&query.instance_id, &query.session_id]
                        .iter()
                        .any(|s| s.as_ref().is_some_and(|s| !valid_id(s)))
                    || query.model.as_ref().is_some_and(|s| s.len() > 500)
                    || query.project_key.as_ref().is_some_and(|s| s.len() > 4096)
                {
                    return Err(invalid());
                }
                if let Self::UsageRequests {
                    cursor: Some(cursor),
                    ..
                } = self
                {
                    if cursor.timestamp < 0
                        || cursor.request_id.is_empty()
                        || cursor.request_id.len() > 2048
                        || cursor.request_id.chars().any(char::is_control)
                    {
                        return Err(invalid());
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_and_dispatch_agree() {
        for tool in mcp_tools() {
            let name = tool["name"].as_str().unwrap();
            let args = if name.ends_with("sync_to_instance") {
                json!({"sessionIds":["fixture-session"],"targetInstanceId":"__default__"})
            } else if ["token_stats", "trash", "restore"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
                && !name.ends_with("list_trash")
            {
                json!({"sessionIds":["fixture-session"]})
            } else {
                json!({})
            };
            assert!(mcp_operation(name, args).unwrap().is_ok(), "{name}");
            assert!(mcp_operation(name, json!({"action":"trash"}))
                .unwrap()
                .is_err());
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        }
        assert!(mcp_operation("cockpit_codex_sessions_delete", json!({})).is_none());
    }
    #[test]
    fn rejects_unbounded_pages_traversal_and_invalid_ranges() {
        for (tool, args) in [
            ("list", json!({"limit":0})),
            ("list", json!({"limit":201})),
            ("trash", json!({"sessionIds":["../secret"]})),
            ("restore", json!({"sessionIds":["one","one"]})),
            (
                "usage",
                json!({"query":{"fromTimestamp":2,"toTimestamp":1}}),
            ),
            ("usage", json!({"query":{"unknown":true}})),
            (
                "usage_requests",
                json!({"cursor":{"timestamp":1,"requestId":""}}),
            ),
        ] {
            assert!(
                mcp_operation(&format!("cockpit_codex_sessions_{tool}"), args)
                    .unwrap()
                    .is_err()
            );
        }
    }
}
