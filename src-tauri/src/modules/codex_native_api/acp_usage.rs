//! Agent context occupancy is a gauge. Token usage and platform credits are
//! independent measurements; never book the entire context as a new request.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// One ledger entry spans multiple Responses handoffs. Count each period
/// from the first model fragment until the agent asks for tools or finishes.
/// Tool execution, approvals, retries and waiting for the next fragment do
/// not advance this clock. A parallel batch can close a period only once.
#[derive(Default)]
pub(super) struct GenerationTime {
    started: Option<Instant>,
    elapsed: Duration,
    incomplete: bool,
}

impl GenerationTime {
    pub fn fragment(&mut self, now: Instant) {
        self.started.get_or_insert(now);
    }

    pub fn tool_request(&mut self, now: Instant) {
        // The agent can send only a complete tool call, with no timed
        // fragments. Its output is still included in the final ledger.
        self.incomplete |= self.started.is_none();
        self.pause(now);
    }

    pub fn pause(&mut self, now: Instant) {
        if let Some(first) = self.started.take() {
            self.elapsed += now.saturating_duration_since(first);
        }
    }

    pub fn milliseconds(&self) -> Option<u64> {
        if self.incomplete || self.started.is_some() {
            return None;
        }
        u64::try_from(self.elapsed.as_millis()).ok().filter(|ms| *ms > 0)
    }
}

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
    pub keyed: Value,
    messages: HashMap<String, Value>,
    last_message: Option<String>,
    request_credits: HashMap<String, f64>,
    message_credits: HashMap<String, f64>,
    gauge: ContextGauge,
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

pub(super) fn add_counters(usage: &mut Value, message: &Value) {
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

impl TurnUsage {
    pub fn observe(&mut self, update: &Value) {
        let meta = &update["_meta"];
        self.gauge.observe(update);
        self.gauge.observe(&update["usage"]["acp"]);
        let request = meta["codebuddy.ai/requestId"].as_str().unwrap_or_default();
        let id = meta["codebuddy.ai/messageId"]
            .as_str()
            .or_else(|| update["messageId"].as_str())
            .unwrap_or(request);
        let usage = meta.get("usage").unwrap_or(&update["usage"]);
        if let Some(value) = tokens(usage) {
            // Only keyed observations can be updated without counting a
            // repeated or corrected message snapshot as another model step.
            if !id.is_empty() {
                if let Some(old) = self.messages.get(id) {
                    super::acp_handoff_usage::subtract(&mut self.keyed, old);
                }
                add_counters(&mut self.keyed, &value);
            }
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

    /// Only observed counters belong to an interrupted request. A gauge by
    /// itself tells us nothing about new work, even if the context grew.
    pub fn interrupted(&mut self, previous: Option<Value>, result: &Value) -> Option<Value> {
        let mut measured = json!({});
        for sample in [previous, self.finish(result)].into_iter().flatten() {
            add_counters(&mut measured, &sample);
            if let Some(credits) = sample["acp"]["credits"].as_f64().filter(|n| *n >= 0.0) {
                let total = measured["acp"]["credits"].as_f64().unwrap_or_default() + credits;
                if total.is_finite() {
                    measured["acp"]["credits"] = json!(total);
                }
            }
        }
        (measured != json!({})).then_some(measured)
    }

    pub fn finish(&mut self, result: &Value) -> Option<Value> {
        let mut usage = tokens(&result["usage"])
            .or_else(|| tokens(&result["_meta"]["usage"]))
            .unwrap_or_else(|| json!({}));
        if usage.as_object().unwrap().is_empty() {
            for message in self.messages.values() {
                add_counters(&mut usage, message);
            }
        }
        let mut info = json!({});
        self.gauge.observe(result);
        self.gauge.observe(&result["usage"]["acp"]);
        if let Some(used) = self.gauge.used_tokens {
            info["context_used"] = json!(used);
        }
        if let Some(size) = self.gauge.max_tokens {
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
/// usage carries only a measured inference. Occupancy lives in metadata.
pub(super) fn split_response_usage(document: &mut Value) -> Option<Value> {
    let mut usage = document.as_object_mut()?.remove("usage")?;
    let generation = usage.as_object_mut()?.remove("_generation_ms");
    let measured = usage.as_object_mut()?.remove("_last_inference");
    if let Some(used) = usage["acp"]["context_used"].as_u64().filter(|n| *n > 0) {
        if document["metadata"].is_null() {
            document["metadata"] = json!({});
        }
        if let Some(metadata) = document["metadata"].as_object_mut() {
            metadata.insert("cockpit_acp_context_used".into(), Value::String(used.to_string()));
            if let Some(size) = usage["acp"]["context_window"].as_u64().filter(|n| *n > 0) {
                metadata.insert("cockpit_acp_context_window".into(), Value::String(size.to_string()));
            }
        }
    }
    // An aggregate exceeding the measured occupancy is not a single inference.
    // Keep it for billing, but do not send it as context if the agent omitted
    // per-step counters. Never synthesize input/output from the occupancy.
    let mut current = measured.unwrap_or_else(|| {
        if antigravity_sample_needed(&usage).is_some() { Value::Null } else { usage.clone() }
    });
    if ["input_tokens", "output_tokens", "total_tokens"]
        .iter()
        .all(|key| current[*key].is_u64())
    {
        if let Some(info) = usage.get("acp") {
            current["acp"] = info.clone();
        }
        document["usage"] = current;
    }
    // Keep this measurement local. It belongs to the full ledger, never to
    // the last-inference usage sent to the Codex client.
    if let Some(ms) = generation {
        usage["acp"]["generation_ms"] = ms;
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
    generator_usage(&data).filter(|step| step["total_tokens"].as_u64() == Some(used))
}

pub(super) fn generator_usage(data: &[u8]) -> Option<Value> {
    let step = crate::modules::antigravity_token_usage::protobuf::parse_gen_metadata_slim(data, true).usage?;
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
    fn acp_interrupt_preserves_only_measured_work_once() {
        let mut updates = TurnUsage::default();
        updates.observe(&json!({"used":7000,"size":10000}));
        assert!(updates.interrupted(None, &Value::Null).is_none());
        for (id, input) in [("a", 2), ("a", 7), ("b", 3)] {
            updates.observe(&json!({"used":8000, "messageId":id,
                "usage":{"inputTokens":input,"outputTokens":2,"cachedReadTokens":1,
                         "thoughtTokens":1,"credit":0.25}}));
        }
        let previous = json!({"input_tokens":50,"output_tokens":5,"total_tokens":55,
            "acp":{"credits":1.0,"context_used":4000},"_last_inference":{"total_tokens":55}});
        assert_eq!(updates.interrupted(Some(previous), &Value::Null), Some(json!({
            "input_tokens":60,"output_tokens":9,"total_tokens":69,
            "input_tokens_details":{"cached_tokens":2},
            "output_tokens_details":{"reasoning_tokens":2},"acp":{"credits":1.5}
        })));
        assert!(updates.interrupted(None, &Value::Null).is_none());
    }

    #[test]
    fn acp_interrupted_prompt_prefers_final_measurement_to_its_snapshots() {
        let mut updates = TurnUsage::default();
        updates.observe(&json!({"usage":{"inputTokens":5,"outputTokens":1}}));
        let result = json!({"stopReason":"cancelled","usage":{"inputTokens":9,"outputTokens":2}});
        assert_eq!(updates.interrupted(None, &result),
            Some(json!({"input_tokens":9,"output_tokens":2,"total_tokens":11})));
        updates.observe(&json!({"size":8000, "used":1000, "cost":{"currency":"credits","amount":0.5}}));
        assert_eq!(updates.interrupted(None, &Value::Null), Some(json!({"acp":{"credits":0.5}})));
    }

    #[test]
    fn acp_generation_pairs_the_whole_ledger_and_excludes_tool_waits() {
        let mut clock = GenerationTime::default();
        let t = Instant::now();
        clock.pause(t);
        assert_eq!(clock.milliseconds(), None);
        clock.fragment(t);
        clock.fragment(t + Duration::from_secs(1));
        clock.tool_request(t + Duration::from_millis(619995));
        clock.pause(t + Duration::from_secs(630)); // another parallel tool
        clock.fragment(t + Duration::from_secs(900));
        clock.pause(t + Duration::from_millis(905737));
        assert_eq!(clock.milliseconds(), Some(625732));

        let mut doc = json!({"usage":{
            "input_tokens":33579117, "output_tokens":165820, "total_tokens":33744937,
            "acp":{"credits":60.34}, "_generation_ms":clock.milliseconds(),
            "_last_inference":{"input_tokens":200, "output_tokens":300, "total_tokens":500}
        }});
        let ledger = split_response_usage(&mut doc).unwrap();
        assert_eq!(doc["usage"]["output_tokens"],300);
        assert!(doc["usage"]["acp"].get("generation_ms").is_none());
        assert!(doc["usage"].get("_generation_ms").is_none());
        assert_eq!(ledger["acp"]["generation_ms"],625732);
        assert_eq!(ledger["output_tokens"],165820);
        assert_eq!(ledger["acp"]["credits"],60.34);
    }

    #[test]
    fn acp_untimed_tool_cannot_inherit_the_final_response_duration() {
        let mut clock = GenerationTime::default();
        let start = Instant::now();
        clock.tool_request(start);
        clock.fragment(start + Duration::from_secs(10));
        clock.pause(start + Duration::from_secs(15));
        assert_eq!(clock.milliseconds(), None);
    }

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
    fn acp_metadata_survives_missing_inference_without_fabricating_usage() {
        let ledger = json!({"total_tokens":855000,"input_tokens":850000,"output_tokens":5000,
            "acp":{"context_used":51138,"context_window":1048576}});
        let mut doc = json!({"metadata":{"cockpit_switch":"kept"},"usage":ledger});
        doc["usage"]["_last_inference"] = Value::Null;
        assert_eq!(split_response_usage(&mut doc), Some(ledger));
        assert!(doc.get("usage").is_none());
        assert_eq!(doc["metadata"], json!({"cockpit_switch":"kept",
            "cockpit_acp_context_used":"51138","cockpit_acp_context_window":"1048576"}));

        let mut doc = json!({"usage":{"acp":{"context_used":12,"context_window":0}}});
        split_response_usage(&mut doc);
        assert_eq!(doc["metadata"], json!({"cockpit_acp_context_used":"12"}));
        let mut doc = json!({"usage":{"acp":{"context_used":0}}});
        split_response_usage(&mut doc);
        assert!(doc.get("metadata").is_none());
    }

    #[test]
    fn acp_usage_final_gauge_survives_missing_step_without_inflating_context() {
        let mut turn = TurnUsage::default();
        turn.observe(&json!({"used":5,"size":0}));
        let ledger = turn.finish(&json!({"usage":{
            "inputTokens":850000,"outputTokens":5000,"totalTokens":855000,
            "acp":{"context_window":1048576,"context_used":51138}
        }})).unwrap();
        assert_eq!(ledger["acp"]["context_window"], 1048576);
        assert_eq!(ledger["acp"]["context_used"], 51138);
        let mut doc = json!({"usage":ledger});
        assert_eq!(split_response_usage(&mut doc).unwrap()["total_tokens"], 855000);
        assert!(doc.get("usage").is_none());
        assert!(turn.finish(&json!({})).is_none());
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
