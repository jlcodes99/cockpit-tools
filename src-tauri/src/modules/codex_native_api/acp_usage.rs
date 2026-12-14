//! Agent context occupancy is a gauge. Token usage and platform credits are
//! independent measurements; never book the entire context as a new request.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// The running session size is independent of the billed counters. If an
/// agent omits usage updates, estimate only the newly exchanged text.
#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ContextGauge {
    pub used_tokens: Option<u64>,
    pub max_tokens: Option<u64>,
    pub estimated: bool,
}

impl ContextGauge {
    pub fn observe(&mut self, update: &Value) {
        let meta = &update["_meta"];
        if let Some(size) = number(update, &["size", "context_window"])
            .or_else(|| number(meta, &["codebuddy.ai/contextWindow"]))
            .filter(|size| *size > 0)
        {
            self.max_tokens = Some(size);
        }
        if let Some(used) = number(update, &["used", "context_used"])
            .or_else(|| number(meta, &["codebuddy.ai/contextUsed"]))
        {
            self.used_tokens = Some(used);
            self.estimated = false;
        }
    }

    pub fn add_text(&mut self, items: &[Value]) {
        fn text_bytes(item: &Value) -> u64 {
            match item {
                Value::String(text) => text.len() as u64,
                Value::Array(parts) => parts.iter().map(text_bytes).sum(),
                Value::Object(_) => ["text", "content", "output", "arguments", "input"]
                    .iter()
                    .map(|key| text_bytes(&item[*key]))
                    .sum(),
                _ => 0,
            }
        }
        let bytes: u64 = items.iter().map(text_bytes).sum();
        if bytes > 0 {
            self.used_tokens = Some(
                self.used_tokens
                    .unwrap_or_default()
                    .saturating_add(bytes.div_ceil(4)),
            );
            self.estimated = true;
        }
    }

    pub fn needs_compaction(&self) -> bool {
        !self.estimated
            && self
                .used_tokens
                .zip(self.max_tokens)
                .is_some_and(|(used, size)| {
                    size > 0
                        && used
                            >= crate::modules::codex_protocol::derived_auto_compact_token_limit(
                                size as i64,
                            ) as u64
                })
    }
}

#[derive(Default)]
pub(super) struct TurnUsage {
    messages: HashMap<String, Value>,
    last_message: Option<String>,
    request_credits: HashMap<String, f64>,
    message_credits: HashMap<String, f64>,
    context: Option<u64>,
    window: Option<u64>,
    cost: Option<(String, f64)>,
}

fn number(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| value[*key].as_u64())
}

fn tokens(value: &Value) -> Option<Value> {
    let input = number(value, &["input_tokens", "inputTokens", "prompt_tokens"]);
    let output = number(
        value,
        &["output_tokens", "outputTokens", "completion_tokens"],
    );
    let total = number(value, &["total_tokens", "totalTokens"])
        .or_else(|| Some(input?.saturating_add(output?)));
    let mut result = json!({});
    if let Some(input) = input {
        result["input_tokens"] = json!(input);
    }
    if let Some(output) = output {
        result["output_tokens"] = json!(output);
    }
    if let Some(total) = total {
        result["total_tokens"] = json!(total);
    }
    let cached = value["input_tokens_details"]["cached_tokens"]
        .as_u64()
        .or_else(|| value["prompt_tokens_details"]["cached_tokens"].as_u64())
        .or_else(|| {
            number(
                value,
                &[
                    "cachedReadTokens",
                    "cachedTokens",
                    "cache_read_input_tokens",
                ],
            )
        });
    let written = value["input_tokens_details"]["cache_write_tokens"]
        .as_u64()
        .or_else(|| number(value, &["cachedWriteTokens", "cache_creation_input_tokens"]));
    if let Some(cached) = cached {
        result["input_tokens_details"] = json!({"cached_tokens":cached});
    }
    if let Some(written) = written {
        result["input_tokens_details"]["cache_write_tokens"] = json!(written);
    }
    // Some ACP agents report uncached input separately. Convert only when
    // their reported total proves the cache wasn't already included.
    if let (Some(input), Some(output), Some(total)) = (input, output, total) {
        let inclusive = input
            .checked_add(cached.unwrap_or_default())
            .and_then(|n| n.checked_add(written.unwrap_or_default()));
        if let Some(inclusive) = inclusive.filter(|n| n.checked_add(output) == Some(total)) {
            result["input_tokens"] = json!(inclusive);
        }
    }
    if let Some(reasoning) = value["output_tokens_details"]["reasoning_tokens"]
        .as_u64()
        .or_else(|| value["completion_tokens_details"]["reasoning_tokens"].as_u64())
        .or_else(|| number(value, &["thoughtTokens", "reasoningTokens"]))
    {
        result["output_tokens_details"] = json!({"reasoning_tokens":reasoning});
    }
    (input.is_some() || output.is_some() || total.is_some()).then_some(result)
}

impl TurnUsage {
    pub fn observe(&mut self, update: &Value) {
        let meta = &update["_meta"];
        self.context = update["used"]
            .as_u64()
            .or_else(|| meta["codebuddy.ai/contextUsed"].as_u64())
            .or(self.context);
        self.window = update["size"]
            .as_u64()
            .or_else(|| meta["codebuddy.ai/contextWindow"].as_u64())
            .filter(|&s| s > 0)
            .or(self.window);
        let request = meta["codebuddy.ai/requestId"].as_str().unwrap_or_default();
        let id = meta["codebuddy.ai/messageId"]
            .as_str()
            .or_else(|| update["messageId"].as_str())
            .unwrap_or(request);
        let usage = meta.get("usage").unwrap_or(&update["usage"]);
        if let Some(value) = tokens(usage) {
            self.last_message = Some(id.to_owned());
            self.messages.insert(id.to_owned(), value);
        }
        if let Some(amount) = usage["credit"].as_f64() {
            self.message_credits.insert(id.into(), amount);
        }
        // WorkBuddy publishes a running total keyed by the current request.
        if let Some(map) = meta["codebuddy.ai/requestCredits"].as_object() {
            for (key, amount) in map {
                if request.is_empty() || key == request {
                    if let Some(value) = amount.as_f64() {
                        self.request_credits.insert(key.clone(), value);
                    }
                }
            }
        } else if let Some(amount) = update["cost"]["amount"].as_f64() {
            let currency = update["cost"]["currency"].as_str().unwrap_or_default();
            if currency.is_empty() && !request.is_empty() {
                self.request_credits.insert(request.to_owned(), amount);
            } else if matches!(
                currency.to_ascii_lowercase().as_str(),
                "credit" | "credits" | "points"
            ) {
                self.request_credits.insert(request.into(), amount);
            } else if !currency.is_empty() {
                self.cost = Some((currency.into(), amount));
            }
        }
    }

    pub fn finish(&mut self, result: &Value) -> Option<Value> {
        let mut usage = tokens(&result["usage"])
            .or_else(|| tokens(&result["_meta"]["usage"]))
            .unwrap_or_else(|| json!({}));
        if usage.as_object().unwrap().is_empty() {
            for message in self.messages.values() {
                for key in ["input_tokens", "output_tokens", "total_tokens"] {
                    if let Some(n) = message[key].as_u64() {
                        usage[key] =
                            json!(usage[key].as_u64().unwrap_or_default().saturating_add(n));
                    }
                }
                for (group, key) in [
                    ("input_tokens_details", "cached_tokens"),
                    ("input_tokens_details", "cache_write_tokens"),
                    ("output_tokens_details", "reasoning_tokens"),
                ] {
                    if let Some(n) = message[group][key].as_u64() {
                        usage[group][key] = json!(usage[group][key]
                            .as_u64()
                            .unwrap_or_default()
                            .saturating_add(n));
                    }
                }
            }
        }
        let mut info = json!({});
        self.context = result["_meta"]["codebuddy.ai/contextUsed"]
            .as_u64()
            .or(self.context);
        self.window = result["_meta"]["codebuddy.ai/contextWindow"]
            .as_u64()
            .or(self.window);
        if let Some(used) = self.context {
            info["context_used"] = json!(used);
        }
        if let Some(size) = self.window {
            info["context_window"] = json!(size);
        }
        let credits = if self.request_credits.is_empty() {
            &self.message_credits
        } else {
            &self.request_credits
        };
        if let Some(value) = result["usage"]["credit"].as_f64() {
            info["credits"] = json!(value);
        } else if !credits.is_empty() {
            info["credits"] = json!(credits.values().sum::<f64>());
        }
        if let Some((unit, amount)) = &self.cost {
            info["cost"] = json!({"currency":unit,"amount":amount});
        }
        if info != json!({}) {
            usage["acp"] = info;
        }
        // A single ACP prompt can cover many Responses/tool round trips.
        // Keep the prompt totals for local accounting and retain the latest
        // model step separately for Codex's context / compaction calculation.
        if let Some(last) = self
            .last_message
            .as_ref()
            .and_then(|id| self.messages.get(id))
        {
            usage["_last_inference"] = last.clone();
        }
        *self = Self::default();
        (usage != json!({})).then_some(usage)
    }
}

/// Separate ACP prompts in one client turn are billed separately. Keep the
/// newest context gauge, adding only the measured counters to the ledger.
pub(super) fn finish_followup(previous: Option<Value>, current: Option<Value>) -> Option<Value> {
    let Some(old) = previous else { return current };
    let Some(mut new) = current else {
        let mut unmeasured = old;
        unmeasured["_last_inference"] = Value::Null;
        return Some(unmeasured);
    };
    if new.get("_last_inference").is_none() {
        let step = new.clone();
        new["_last_inference"] = step;
    }
    for field in ["input_tokens","output_tokens","total_tokens"] {
        if let (Some(a),Some(b)) = (old[field].as_u64(),new[field].as_u64()) {
            new[field] = json!(a.saturating_add(b));
        }
    }
    for (field, counter) in [("input_tokens_details","cached_tokens"),("input_tokens_details","cache_write_tokens"),("output_tokens_details","reasoning_tokens")] {
        if let Some(before) = old[field][counter].as_u64().filter(|_| new[field].is_object() || new[field].is_null()) {
            let after = new[field][counter].as_u64().unwrap_or(0);
            new[field][counter] = json!(before.saturating_add(after));
        }
    }
    Some(new)
}

#[test]
fn image_followup_preserves_last_context_and_sums_usage() {
    let step = |input| json!({"input_tokens":input,"output_tokens":10,"total_tokens":input+10});
    let mut doc = json!({"usage":finish_followup(Some(step(100)),Some(step(140)))});
    assert_eq!(split_response_usage(&mut doc).unwrap()["total_tokens"],260);
    assert_eq!(doc["usage"]["total_tokens"],150);
}

/// Return the complete turn for the gateway ledger. The downstream Responses
/// document carries only a measured inference, never a context gauge.
pub(super) fn split_response_usage(document: &mut Value) -> Option<Value> {
    let mut usage = document.as_object_mut()?.remove("usage")?;
    let measured = usage.as_object_mut()?.remove("_last_inference");
    let mut current = measured.unwrap_or_else(|| usage.clone());
    if ["input_tokens", "output_tokens", "total_tokens"]
        .iter()
        .all(|key| current[*key].is_u64())
    {
        if let Some(info) = usage.get("acp") {
            current["acp"] = info.clone();
        }
        document["usage"] = current;
    }
    Some(usage)
}

/// Antigravity's session/prompt result sums all model steps, including tools.
/// An occupancy smaller than that sum identifies a multi-step response.
pub(super) fn antigravity_sample_needed(usage: &Value) -> Option<u64> {
    let used = usage["acp"]["context_used"].as_u64()?;
    (used > 0
        && used < usage["total_tokens"].as_u64()?
        && usage["_last_inference"]["total_tokens"].as_u64() != Some(used))
    .then_some(used)
}

/// Read exactly the active conversation's newest generator. Never search
/// neighboring sessions or use an earlier step if this one hasn't landed.
fn latest_generator_usage(path: &Path, used: u64) -> Option<Value> {
    use crate::modules::antigravity_token_usage::protobuf::parse_gen_metadata_slim;
    use rusqlite::{Connection, OpenFlags};
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    connection.busy_timeout(Duration::from_millis(50)).ok()?;
    let data: Vec<u8> = connection.query_row(
        "SELECT CASE WHEN length(data)<=?1 THEN data END FROM gen_metadata ORDER BY idx DESC LIMIT 1",
        [4 * 1024 * 1024], |row| row.get(0),
    ).ok()?;
    let step = parse_gen_metadata_slim(&data, true).usage?;
    if step.total_tokens != used {
        return None;
    }
    Some(json!({
        "input_tokens":step.input_tokens.checked_add(step.cache_read_tokens)?.checked_add(step.cache_write_tokens)?,
        "input_tokens_details":{"cached_tokens":step.cache_read_tokens,"cache_write_tokens":step.cache_write_tokens},
        "output_tokens":step.output_tokens.checked_add(step.thinking_tokens)?,
        "output_tokens_details":{"reasoning_tokens":step.thinking_tokens},
        "total_tokens":step.total_tokens
    }))
}

pub(super) async fn antigravity_last_inference(
    profile_dir: &Path,
    session: &str,
    used: u64,
) -> Option<Value> {
    let session = uuid::Uuid::parse_str(session).ok()?;
    let path = profile_dir
        .join("antigravity-acp/conversations")
        .join(format!("{session}.db"));
    // The ACP completion event can arrive before the generator transaction commits.
    // Keep the original deadline. Only accept a matching measurement, never the turn total.
    tokio::time::timeout(Duration::from_millis(250), async {
        for delay in [0, 20, 45, 90] {
            if delay != 0 { tokio::time::sleep(Duration::from_millis(delay)).await; }
            let path = path.clone();
            if let Some(sample) = tokio::task::spawn_blocking(move || latest_generator_usage(&path, used)).await.ok()? {
                return Some(sample);
            }
        }
        None
    }).await.ok().flatten()
}

#[cfg(test)]
#[path = "acp_usage_live_tests.rs"]
mod live;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acp_snapshots_do_not_charge_twice_or_count_context_as_input() {
        let mut state = TurnUsage::default();
        for (id, n, c) in [("a", 4, 0.1), ("a", 6, 0.2), ("b", 3, 0.3)] {
            state.observe(&json!({"used":25000,"size":64000,"_meta":{"codebuddy.ai/requestId":"r","codebuddy.ai/messageId":id,
                "usage":{"prompt_tokens":n,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":1}},
                "codebuddy.ai/requestCredits":{"r":c}}}));
        }
        let value = state.finish(&json!({})).unwrap();
        assert_eq!(value["input_tokens"], 9);
        assert_eq!(value["total_tokens"], 13);
        assert_eq!(value["input_tokens_details"]["cached_tokens"], 2);
        assert_eq!(value["acp"]["credits"], 0.3);
        assert_eq!(value["acp"]["context_used"], 25000);
        let mut doc = json!({"usage":value});
        let ledger = split_response_usage(&mut doc).unwrap();
        assert_eq!(ledger["total_tokens"], 13);
        assert_eq!(doc["usage"]["input_tokens"], 3);
        assert_eq!(doc["usage"]["total_tokens"], 5);
        assert_eq!(doc["usage"]["input_tokens_details"]["cached_tokens"], 1);
        assert!(doc["usage"].get("_last_inference").is_none());
        assert!(ledger.get("_last_inference").is_none());
        assert!(state.finish(&json!({})).is_none());
        state.observe(&json!({"used":88,"size":500}));
        assert!(state
            .finish(&json!({}))
            .unwrap()
            .get("input_tokens")
            .is_none());
    }

    #[test]
    fn acp_usage_includes_cache_once_when_the_agent_reports_exclusive_input() {
        for input in [2579, 11823] {
            let mut turn = TurnUsage::default();
            turn.observe(&json!({"used":11897,"size":1048576}));
            let ledger = turn
                .finish(&json!({"usage":{
                    "inputTokens":input,"cachedReadTokens":9244,"outputTokens":74,
                    "thoughtTokens":62,"totalTokens":11897
                }}))
                .unwrap();
            assert_eq!(ledger["input_tokens"], 11823);
            assert_eq!(ledger["input_tokens_details"]["cached_tokens"], 9244);
            assert_eq!(ledger["output_tokens_details"]["reasoning_tokens"], 62);
            assert!(antigravity_sample_needed(&ledger).is_none());
            let mut document = json!({"usage":ledger});
            assert_eq!(split_response_usage(&mut document), Some(ledger));
            assert_eq!(document["usage"]["total_tokens"], 11897);
        }
    }

    #[test]
    fn acp_multistep_uses_the_latest_matching_generator_or_omits_usage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("probe.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "CREATE TABLE gen_metadata(idx INTEGER PRIMARY KEY, data BLOB)",
            [],
        )
        .unwrap();
        // f1.f4 usage: 7 uncached, 3 written, 13 read, 10 output incl. 4 thinking.
        let record = vec![10u8, 12, 34, 10, 16, 7, 24, 10, 32, 3, 40, 13, 72, 4];
        conn.execute("INSERT INTO gen_metadata VALUES(1, ?1)", [&record])
            .unwrap();
        let usage = json!({"input_tokens":83,"output_tokens":17,"total_tokens":100,
            "acp":{"context_used":33,"context_window":1048576}});
        let used = antigravity_sample_needed(&usage).unwrap();
        let sample = latest_generator_usage(&path, used).unwrap();
        assert_eq!(sample["input_tokens"], 23);
        assert_eq!(sample["output_tokens"], 10);
        assert_eq!(sample["output_tokens_details"]["reasoning_tokens"], 4);
        assert_eq!(sample["total_tokens"], 33);
        let mut doc = json!({"usage":usage});
        doc["usage"]["_last_inference"] = sample;
        assert_eq!(split_response_usage(&mut doc), Some(usage.clone()));
        assert_eq!(doc["usage"]["total_tokens"], 33);
        let mut newer = record.clone();
        newer[5] += 1;
        conn.execute("INSERT INTO gen_metadata VALUES(2, ?1)", [&newer])
            .unwrap();
        assert!(latest_generator_usage(&path, used).is_none());
        let mut doc = json!({"usage":usage});
        doc["usage"]["_last_inference"] = Value::Null;
        assert_eq!(split_response_usage(&mut doc), Some(usage));
        assert!(doc.get("usage").is_none());
    }
}
