//! Retain Responses tools across the local Codex compaction request.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Cache {
    inner: Mutex<Entries>,
}

#[derive(Default)]
struct Entries {
    items: HashMap<String, Entry>,
    bytes: usize,
}

struct Entry {
    snapshot: Snapshot,
    created: Instant,
    bytes: usize,
}

#[derive(Clone)]
pub(super) struct Snapshot {
    pub(super) tools: Arc<Value>,
    pub(super) parallel_tool_calls: Option<bool>,
}

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;
const TTL: Duration = Duration::from_secs(6 * 60 * 60);

fn valid_session(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty() && value.len() <= 4096)
}

pub(super) fn scope(prepared: &super::mapping::Prepared, body: &Value) -> Option<String> {
    let legacy = prepared
        .source_headers
        .get("session_id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| valid_session(Some(value)));
    let metadata = body.get("client_metadata");
    let session = prepared
        .request
        .thread_id
        .as_deref()
        .and_then(|value| valid_session(Some(value)))
        .or(prepared.request.session_id.as_deref())
        .and_then(|value| valid_session(Some(value)))
        .or(legacy)
        .or_else(|| metadata.and_then(|value| valid_session(value["thread_id"].as_str())))
        .or_else(|| metadata.and_then(|value| valid_session(value["session_id"].as_str())))
        .or_else(|| valid_session(body["prompt_cache_key"].as_str()))?;
    let mut hash = Sha256::new();
    for value in [
        prepared.caller.id.as_str(),
        prepared.route.account_id.as_str(),
        prepared.route.base_url.as_str(),
        prepared.route.model.as_str(),
        session,
    ] {
        hash.update(value.as_bytes());
        hash.update([0]);
    }
    for name in [
        "authorization",
        "x-api-key",
        "api-key",
        "x-goog-api-key",
        "x-xai-token-auth",
    ] {
        hash.update(name.as_bytes());
        hash.update([0]);
        if let Some(value) = prepared.route.headers.get(name) {
            hash.update(value.as_bytes());
        }
        hash.update([0]);
    }
    Some(format!("{:x}", hash.finalize()))
}

impl Cache {
    pub(super) fn record(&self, scope: Option<&str>, body: &Value) {
        let Some(scope) = scope else { return };
        let Some(tools) = body["tools"].as_array().filter(|tools| !tools.is_empty()) else {
            return;
        };
        let tools = Arc::new(Value::Array(tools.clone()));
        let parallel_tool_calls = body["parallel_tool_calls"].as_bool();
        let bytes = tools.to_string().len() + usize::from(parallel_tool_calls.is_some());
        if bytes > MAX_BYTES {
            return;
        }
        let mut entries = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        let key = scope.to_owned();
        if let Some(previous) = entries.items.remove(&key) {
            entries.bytes = entries.bytes.saturating_sub(previous.bytes);
        }
        while entries.items.len() >= MAX_ENTRIES || entries.bytes.saturating_add(bytes) > MAX_BYTES
        {
            let Some(oldest) = entries
                .items
                .iter()
                .min_by_key(|(_, entry)| entry.created)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(entry) = entries.items.remove(&oldest) {
                entries.bytes = entries.bytes.saturating_sub(entry.bytes);
            }
        }
        entries.bytes += bytes;
        entries.items.insert(
            key,
            Entry {
                snapshot: Snapshot {
                    tools,
                    parallel_tool_calls,
                },
                created: Instant::now(),
                bytes,
            },
        );
    }

    pub(super) fn restore(&self, scope: Option<&str>, body: &mut Value) -> bool {
        if body["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty())
        {
            return false;
        }
        let Some(scope) = scope else { return false };
        let snapshot = {
            let entries = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            entries
                .items
                .get(scope)
                .filter(|entry| entry.created.elapsed() < TTL)
                .map(|entry| entry.snapshot.clone())
        };
        let Some(snapshot) = snapshot else {
            return false;
        };
        body["tools"] = (*snapshot.tools).clone();
        if let Some(value) = snapshot.parallel_tool_calls {
            if body.get("parallel_tool_calls").is_none() {
                body["parallel_tool_calls"] = Value::Bool(value);
            }
        }
        body["tool_choice"] = Value::String("none".to_owned());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn records_and_restores_tools_for_a_compaction_request() {
        let cache = Cache::default();
        let tools = json!([{"type":"function","name":"search"}]);
        cache.record(
            Some("session"),
            &json!({"tools":tools,"parallel_tool_calls":true}),
        );
        let mut body = json!({"tools":[]});

        assert!(cache.restore(Some("session"), &mut body));
        assert_eq!(body["tools"], json!([{"type":"function","name":"search"}]));
        assert_eq!(body["parallel_tool_calls"], true);
        assert_eq!(body["tool_choice"], "none");
    }

    #[test]
    fn does_not_replace_explicit_tools_and_ignores_empty_records() {
        let cache = Cache::default();
        cache.record(Some("session"), &json!({"tools":[]}));
        let mut missing = json!({});
        assert!(!cache.restore(Some("session"), &mut missing));

        cache.record(
            Some("session"),
            &json!({"tools":[{"type":"function","name":"kept"}]}),
        );
        let mut explicit = json!({"tools":[{"type":"function","name":"client"}]});
        assert!(!cache.restore(Some("session"), &mut explicit));
        assert_eq!(explicit["tools"][0]["name"], "client");
    }

    #[test]
    fn isolates_sessions_models_and_accounts() {
        let cache = Cache::default();
        cache.record(Some("account-a/model-a/session-a"), &json!({"tools":[1]}));
        for scope in [
            "account-a/model-a/session-b",
            "account-a/model-b/session-a",
            "account-b/model-a/session-a",
        ] {
            let mut body = json!({"tools":[]});
            assert!(!cache.restore(Some(scope), &mut body));
        }
        let mut body = json!({"tools":[]});
        assert!(cache.restore(Some("account-a/model-a/session-a"), &mut body));
    }

    #[test]
    fn evicts_the_oldest_entry_when_entry_limit_is_exceeded() {
        let cache = Cache::default();
        for index in 0..=MAX_ENTRIES {
            cache.record(
                Some(&format!("scope-{index}")),
                &json!({"tools":[{"name":index}]}),
            );
        }
        let mut oldest = json!({"tools":[]});
        assert!(!cache.restore(Some("scope-0"), &mut oldest));
        let mut newest = json!({"tools":[]});
        assert!(cache.restore(Some(&format!("scope-{MAX_ENTRIES}")), &mut newest));
    }

    #[test]
    fn evicts_the_oldest_entry_when_byte_limit_is_exceeded() {
        let cache = Cache::default();
        let first = "a".repeat(17 * 1024 * 1024);
        let second = "b".repeat(17 * 1024 * 1024);
        cache.record(Some("first"), &json!({"tools":[first]}));
        cache.record(Some("second"), &json!({"tools":[second]}));

        let mut oldest = json!({"tools":[]});
        assert!(!cache.restore(Some("first"), &mut oldest));
        let mut newest = json!({"tools":[]});
        assert!(cache.restore(Some("second"), &mut newest));
    }
}
