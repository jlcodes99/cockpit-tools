//! Preserve provider-owned Gemini signatures across typed Codex history replay.
use super::{storage, IdentityStore};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAX_ENTRIES: i64 = 2048;
const MAX_SIGNATURE_BYTES: usize = 128 * 1024;

pub(super) fn initialize(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS native_chat_tool_signatures_v1 (
            scope TEXT NOT NULL, tool TEXT NOT NULL, signature TEXT NOT NULL,
            UNIQUE(scope, tool));",
    )
}

fn tool_key(item: &Value) -> Option<String> {
    let kind = item["type"].as_str()?;
    let payload = match kind {
        "function_call" => item["arguments"].as_str()?,
        "custom_tool_call" => item["input"].as_str()?,
        _ => return None,
    };
    let id = item["call_id"].as_str().filter(|id| !id.is_empty())?;
    let name = item["name"].as_str()?;
    let namespace = item["namespace"].as_str().unwrap_or_default();
    // Status and wire item IDs can be omitted by the replaying client.
    let mut digest = Sha256::new();
    for value in [kind, id, name, namespace, payload] {
        digest.update((value.len() as u64).to_be_bytes());
        digest.update(value.as_bytes());
    }
    Some(format!("{:x}", digest.finalize()))
}

fn signed_output(event: &Value) -> Vec<(String, &str)> {
    let response = match event["type"].as_str() {
        Some("response.completed" | "response.done") => &event["response"],
        Some("response") | None if event["status"] == "completed" => event,
        _ => return Vec::new(),
    };
    response["output"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let signature = item
                .pointer("/extra_content/google/thought_signature")?
                .as_str()?;
            if signature.is_empty() || signature.len() > MAX_SIGNATURE_BYTES {
                return None;
            }
            Some((tool_key(item)?, signature))
        })
        .take(MAX_ENTRIES as usize)
        .collect()
}

fn missing_input(body: &Value) -> Vec<(usize, String)> {
    let mut seen = HashSet::new();
    body["input"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, item)| {
            if item
                .pointer("/extra_content/google/thought_signature")
                .is_some()
                || item
                    .get("extra_content")
                    .is_some_and(|value| !value.is_object())
                || item
                    .pointer("/extra_content/google")
                    .is_some_and(|value| !value.is_object())
            {
                return None;
            }
            let key = tool_key(item)?;
            seen.insert(key.clone()).then_some((index, key))
        })
        .collect()
}

fn restore_input(body: &mut Value, signatures: Vec<(usize, String)>) {
    for (index, signature) in signatures {
        let item = &mut body["input"][index];
        if item.get("extra_content").is_none() {
            item["extra_content"] = json!({});
        }
        if item.pointer("/extra_content/google").is_none() {
            item["extra_content"]["google"] = json!({});
        }
        item["extra_content"]["google"]["thought_signature"] = Value::String(signature);
    }
}

impl IdentityStore {
    pub(in crate::modules::codex_native_api) fn remember_chat_tool_signatures(
        &self,
        scope: &str,
        event: &Value,
    ) -> Result<(), super::ServiceError> {
        let signatures = signed_output(event);
        if signatures.is_empty() {
            return Ok(());
        }
        let mut connection = self.connection.lock().map_err(storage)?;
        let transaction = connection.transaction().map_err(storage)?;
        for (key, signature) in signatures {
            transaction.execute(
                "INSERT OR REPLACE INTO native_chat_tool_signatures_v1(scope, tool, signature) VALUES (?1, ?2, ?3)",
                params![scope, key, signature],
            ).map_err(storage)?;
        }
        transaction.execute(
            "DELETE FROM native_chat_tool_signatures_v1 WHERE rowid <= (
                SELECT rowid FROM native_chat_tool_signatures_v1 ORDER BY rowid DESC LIMIT 1 OFFSET ?1
            )", [MAX_ENTRIES],
        ).map_err(storage)?;
        transaction.commit().map_err(storage)
    }

    pub(in crate::modules::codex_native_api) fn restore_chat_tool_signatures(
        &self,
        scope: &str,
        mut body: Value,
    ) -> Result<Value, super::ServiceError> {
        let reader = self.checkpoint_reader()?;
        let known_scope: bool = reader
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM native_chat_tool_signatures_v1 WHERE scope = ?1)",
                [scope],
                |row| row.get(0),
            )
            .map_err(storage)?;
        if !known_scope {
            return Ok(body);
        }
        let missing = missing_input(&body);
        let mut statement = reader.prepare(
            "SELECT signature FROM native_chat_tool_signatures_v1 WHERE scope = ?1 AND tool = ?2",
        ).map_err(storage)?;
        let mut results = Vec::new();
        for (index, key) in missing {
            let signature = statement
                .query_row(params![scope, key], |row| row.get(0))
                .optional()
                .map_err(storage)?;
            if let Some(signature) = signature {
                results.push((index, signature));
            }
        }
        restore_input(&mut body, results);
        Ok(body)
    }
}
