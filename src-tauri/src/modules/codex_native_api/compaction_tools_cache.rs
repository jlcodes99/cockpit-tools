//! Retain Responses tools across the local Codex compaction request.
use super::contract::{Caller, Route, RouteRequest, WireApi};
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
struct Snapshot {
    tools: Arc<Vec<u8>>,
    parallel_tool_calls: Option<bool>,
}

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;
const TTL: Duration = Duration::from_secs(6 * 60 * 60);

fn scope(caller: &Caller, route: &Route, request: &RouteRequest) -> Option<String> {
    let session = request
        .thread_id
        .as_deref()
        .or(request.session_id.as_deref())
        .filter(|id| !id.is_empty())?;
    let mut hash = Sha256::new();
    for value in [
        caller.id.as_str(),
        route.account_id.as_str(),
        route.owner_id.as_str(),
        route
            .authorization_scope_fingerprint
            .as_deref()
            .unwrap_or(""),
        route.base_url.as_str(),
        route.model.as_str(),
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
        if let Some(value) = route.headers.get(name) {
            hash.update(value.as_bytes());
        }
        hash.update([0]);
    }
    Some(format!("{:x}", hash.finalize()))
}

// Build the snapshot inside the existing identity worker, before the normal
// per-transport schema conversion. A busy worker pool must never make this
// optional optimization a second prerequisite for sending a request.
pub(super) fn eligible_scope(
    caller: &Caller,
    route: &Route,
    request: &RouteRequest,
    body: &Value,
) -> Option<String> {
    if route.chatgpt_plan
        || route.wire_api != WireApi::Responses
        || super::grok_errors::applies(route)
        || body["generate"] == false
        || request
            .auxiliary
            .as_deref()
            .is_some_and(|op| op != "responses.websocket")
        || crate::modules::codex_account::is_official_deepseek_base_url(&route.base_url)
    {
        return None;
    }
    scope(caller, route, request)
}

struct Limited(Vec<u8>);
impl std::io::Write for Limited {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_BYTES - self.0.len() {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Injection {
    scope: String,
    tools: Arc<Value>,
    parallel: Option<bool>,
}

impl Injection {
    pub(super) fn adds_parallel_tool_calls(&self) -> bool {
        self.parallel.is_some()
    }

    pub(super) fn apply(&self, prepared: &super::mapping::Prepared, body: &mut Value) -> bool {
        // Credential refresh may have changed the authorization scope.
        if scope(&prepared.caller, &prepared.route, &prepared.request).as_deref()
            != Some(&self.scope)
            || !accepts_tools(body)
        {
            return false;
        }
        self.insert(body);
        true
    }

    fn insert(&self, body: &mut Value) {
        body["tools"] = (*self.tools).clone();
        body["tool_choice"] = Value::String("none".to_owned());
        if let Some(value) = self
            .parallel
            .filter(|_| body.get("parallel_tool_calls").is_none())
        {
            body["parallel_tool_calls"] = Value::Bool(value);
        }
    }
}

fn accepts_tools(body: &Value) -> bool {
    body.get("tools")
        .is_none_or(|tools| tools.as_array().is_some_and(Vec::is_empty))
        && body
            .get("tool_choice")
            .is_none_or(|choice| choice == "none")
}

impl Cache {
    pub(super) fn prepare(
        &self,
        scope: String,
        summary: bool,
        body: &Value,
        limit: usize,
    ) -> Option<Injection> {
        if summary {
            self.suggestion(&scope, body, limit)
        } else {
            if body.get("tools").is_some() {
                self.record(Some(&scope), body);
            }
            None
        }
    }

    fn record(&self, scope: Option<&str>, body: &Value) {
        let Some(scope) = scope else { return };
        let tools = body
            .get("tools")
            .filter(|tools| tools.as_array().is_some_and(|list| !list.is_empty()))
            .and_then(|tools| {
                let mut bytes = Limited(Vec::new());
                serde_json::to_writer(&mut bytes, tools).ok()?;
                Some(Arc::new(bytes.0))
            });
        let parallel_tool_calls = body["parallel_tool_calls"].as_bool();
        let mut entries = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = entries.items.remove(scope) {
            entries.bytes -= previous.bytes;
        }
        // An explicit empty or oversized replacement must retire the old schema.
        let Some(tools) = tools else { return };
        let bytes = tools.len();
        let key = scope.to_owned();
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

    #[cfg(test)]
    fn restore(&self, scope: Option<&str>, body: &mut Value) -> bool {
        self.restore_if_fits(scope, body, usize::MAX)
    }

    #[cfg(test)]
    fn restore_if_fits(&self, scope: Option<&str>, body: &mut Value, limit: usize) -> bool {
        let Some(injection) = scope.and_then(|scope| self.suggestion(scope, body, limit)) else {
            return false;
        };
        injection.insert(body);
        true
    }

    fn suggestion(&self, scope: &str, body: &Value, limit: usize) -> Option<Injection> {
        if !accepts_tools(body) {
            return None;
        }
        let snapshot = {
            let entries = self.inner.lock().unwrap_or_else(|error| error.into_inner());
            entries
                .items
                .get(scope)
                .filter(|entry| entry.created.elapsed() < TTL)
                .map(|entry| entry.snapshot.clone())
        };
        let snapshot = snapshot?;
        let parallel = snapshot
            .parallel_tool_calls
            .filter(|_| body.get("parallel_tool_calls").is_none());
        if limit != usize::MAX {
            // Count exactly the new fields, including separators. Existing
            // tools can only be [] and explicit tool_choice can only be "none".
            let mut additions = serde_json::json!({});
            if body.get("tools").is_none() {
                additions["tools"] = serde_json::json!([]);
            }
            if body.get("tool_choice").is_none() {
                additions["tool_choice"] = serde_json::json!("none");
            }
            if let Some(value) = parallel {
                additions["parallel_tool_calls"] = Value::Bool(value);
            }
            let mut bytes = super::request_metrics::json_bytes(body) + snapshot.tools.len() - 2;
            if !additions.as_object()?.is_empty() {
                bytes += super::request_metrics::json_bytes(&additions) - 2
                    + usize::from(!body.as_object()?.is_empty());
            }
            if bytes > limit {
                return None;
            }
        }
        Some(Injection {
            scope: scope.to_owned(),
            tools: Arc::new(serde_json::from_slice(&snapshot.tools).ok()?),
            parallel,
        })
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

        assert!(!cache.restore_if_fits(Some("session"), &mut body, 25));
        assert_eq!(body, json!({"tools":[]}));
        assert!(cache.restore(Some("session"), &mut body));
        assert_eq!(body["tools"], json!([{"type":"function","name":"search"}]));
        assert_eq!(body["parallel_tool_calls"], true);
        assert_eq!(body["tool_choice"], "none");
    }

    #[test]
    fn restoration_respects_exact_byte_limits_and_explicit_parallel_choice() {
        let cache = Cache::default();
        cache.record(Some("s"), &json!({"tools":[{"name":"lookup"}],"parallel_tool_calls":true}));
        for mut body in [json!({}), json!({"input":[]}), json!({"tools":[]}),
            json!({"tools":[],"tool_choice":"none","parallel_tool_calls":false})] {
            let mut expected = body.clone();
            assert!(cache.restore(Some("s"), &mut expected));
            if body["parallel_tool_calls"] == false {
                assert_eq!(expected["parallel_tool_calls"], false);
            }
            let bytes = serde_json::to_vec(&expected).unwrap().len();
            assert!(!cache.restore_if_fits(Some("s"), &mut body, bytes - 1));
            assert!(cache.restore_if_fits(Some("s"), &mut body, bytes));
            assert_eq!(body, expected);
        }
    }

    #[test]
    fn keeps_explicit_tools_and_retires_old_tools_after_a_clear() {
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
        assert!(!cache.restore(
            Some("session"),
            &mut json!({"tools":[],"tool_choice":"required"})
        ));
        cache.record(Some("session"), &json!({"tools":[]}));
        assert!(!cache.restore(Some("session"), &mut missing));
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
