// Canonical, non-overlapping OpenAI/Codex usage buckets, matching the SDK v2 contract.
fn native_usage_capture(value: &Value) -> UsageCapture {
    fn field<'a>(value: &'a Value, paths: &[&str]) -> Option<&'a Value> {
        paths.iter().find_map(|path| value.pointer(path))
    }
    fn number(value: Option<&Value>) -> (u64, bool) {
        match value {
            None | Some(Value::Null) => (0, true),
            Some(Value::String(value)) => value
                .parse::<i64>()
                .map(|v| (v.max(0) as u64, v >= 0))
                .unwrap_or((0, false)),
            Some(value) => value
                .as_i64()
                .map(|v| (v.max(0) as u64, v >= 0))
                .unwrap_or((0, false)),
        }
    }
    let input = field(value, &["/prompt_tokens", "/input_tokens"]);
    let output = field(value, &["/completion_tokens", "/output_tokens"]);
    let cache = field(
        value,
        &[
            "/prompt_tokens_details/cached_tokens",
            "/input_tokens_details/cached_tokens",
        ],
    );
    let write = field(
        value,
        &[
            "/input_tokens_details/cache_creation_tokens",
            "/input_tokens_details/cache_write_tokens",
            "/prompt_tokens_details/cache_creation_tokens",
            "/prompt_tokens_details/cache_write_tokens",
        ],
    );
    let reasoning = field(
        value,
        &[
            "/completion_tokens_details/reasoning_tokens",
            "/output_tokens_details/reasoning_tokens",
        ],
    );
    let (input_tokens, input_valid) = number(input);
    let (output_tokens, output_valid) = number(output);
    let (cached_tokens, cache_valid) = number(cache);
    let (write_tokens, write_valid) = number(write);
    let (reasoning_tokens, reasoning_valid) = number(reasoning);
    let (total, total_valid) = number(value.get("total_tokens"));
    let expected = if input_valid && output_valid {
        input_tokens.saturating_add(output_tokens)
    } else {
        0
    };
    let resolved = if total == 0 { expected } else { total };
    let mut breakdown = CodexTokenBreakdown {
        schema_version: 2,
        acp: value.get("acp").and_then(|value|serde_json::from_value(value.clone()).ok()),
        total_tokens: resolved,
        ..Default::default()
    };
    if input.is_none()
        && output.is_none()
        && cache.is_none()
        && write.is_none()
        && reasoning.is_none()
    {
        breakdown.quality = if total == 0 && breakdown.acp.is_some() {
            "unknown"
        } else if total == 0 {
            "complete"
        } else {
            "unclassified"
        }
        .into();
        breakdown.unclassified_tokens = total;
    } else {
        let cache_read = if input.is_some() { cached_tokens } else { 0 };
        let cache_write = if input.is_some() { write_tokens } else { 0 };
        let output_reasoning = if output.is_some() {
            reasoning_tokens
        } else {
            0
        };
        let valid = input_valid
            && output_valid
            && total_valid
            && (input.is_none() || (cache_valid && write_valid))
            && (output.is_none() || reasoning_valid)
            && cache_read.saturating_add(cache_write) <= input_tokens
            && output_reasoning <= output_tokens
            && if input.is_some() && output.is_some() {
                resolved == expected
            } else {
                resolved >= expected
            };
        if valid {
            breakdown.quality = if resolved == expected {
                "complete"
            } else {
                "unclassified"
            }
            .into();
            breakdown.input.total_tokens = input_tokens;
            breakdown.input.uncached_tokens = input_tokens - cache_read - cache_write;
            breakdown.input.cache_read_tokens = cache_read;
            breakdown.input.cache_write_tokens = cache_write;
            if let Some(ttls) = value.pointer("/input_tokens_details/cache_write_tokens_details") {
                breakdown.input.cache_write_ttl_12h_tokens = ttls["ttl_30m_tokens"].as_u64()
                    .zip(ttls["ttl_12h_tokens"].as_u64())
                    .filter(|(short, long)| short.checked_add(*long) == Some(cache_write))
                    .map(|(_, long)| long);
            }
            breakdown.output.total_tokens = output_tokens;
            breakdown.output.non_reasoning_tokens = output_tokens - output_reasoning;
            breakdown.output.reasoning_tokens = output_reasoning;
            breakdown.unclassified_tokens = resolved - expected;
        } else {
            breakdown.quality = "inconsistent".into();
            breakdown.unclassified_tokens = resolved;
        }
    }
    UsageCapture {
        input_tokens,
        output_tokens,
        total_tokens: resolved,
        cached_tokens,
        reasoning_tokens,
        token_breakdown: Some(breakdown),
    }
}

#[cfg(test)]
mod acp_log_tests {
    use super::*;

    #[test]
    fn acp_log_preserves_tool_handoffs_without_marking_missing_tokens_as_zero() {
        for (value, quality, marker) in [
            (json!({"acp":{"tool_handoff":true}}), "unknown", Some(true)),
            (json!({"acp":{"context_used":123}}), "unknown", None),
            (json!({"input_tokens":0,"output_tokens":0,"acp":{}}), "complete", None),
        ] {
            let usage = native_usage_capture(&value);
            let saved = serialize_token_breakdown_for_db(usage.token_breakdown.as_ref());
            let details = deserialize_token_breakdown_from_db(&saved).unwrap();
            assert_eq!(details.quality, quality);
            assert_eq!(details.acp.unwrap().tool_handoff, marker);
        }
    }

    #[test]
    fn acp_log_and_summary_agree_on_the_generation_window() {
        let conn = open_local_access_logs_db_once(std::path::Path::new(":memory:"), true).unwrap();
        for (id, member, paired, expected) in [
            ("old", "workbuddy-oauth:one", None, None),
            ("new", "workbuddy-oauth:one", Some(625732), Some(625732)),
            ("ag", "antigravity-oauth:two", Some(65000), Some(65000)),
            ("regular", "ordinary", None, Some(5737)),
        ] {
            let usage = native_usage_capture(&json!({
                "input_tokens":100,"output_tokens":165820,"total_tokens":165920,
                "acp":{"context_used":100,"generation_ms":paired}
            }));
            let event = CodexLocalAccessUsageEvent {
                account_id: member.into(), request_id: id.into(), timestamp: 1000,
                success: true, http_status: Some(200), output_generation_ms: Some(5737),
                output_tokens: usage.output_tokens, token_breakdown: usage.token_breakdown,
                ..Default::default()
            };
            insert_local_access_usage_event(&conn, &event).unwrap();
            crate::modules::codex_request_summary::refresh_request(&conn, id).unwrap();
            let raw = conn.query_row("SELECT * FROM request_logs WHERE request_id=?1",
                [id], usage_event_from_row).unwrap();
            let summary: String = conn.query_row(
                "SELECT data_json FROM request_display_summaries WHERE request_id=?1",
                [id], |row| row.get(0)).unwrap();
            let data: Value = serde_json::from_str(&summary).unwrap();
            assert_eq!(raw.output_generation_ms, expected);
            assert_eq!(data["outputGenerationMs"].as_u64(), expected);
            assert_eq!(data["acpGenerationMs"].as_u64(), paired);
            assert_eq!(data["outputTokens"], 165820);
        }
    }

    #[test]
    fn acp_request_log_roundtrip_preserves_context_and_credits_separately() {
        let value = json!({"input_tokens":30,"output_tokens":5,"total_tokens":35,
            "acp":{"credits":1.25,"context_used":12600,"context_window":64000,"generation_ms":5000}});
        let usage = native_usage_capture(&value);
        assert_eq!(usage.total_tokens,35);
        let encoded = serialize_token_breakdown_for_db(usage.token_breakdown.as_ref());
        let stored = deserialize_token_breakdown_from_db(&encoded).unwrap();
        assert_eq!(stored.quality,"complete");
        let info = stored.acp.unwrap();
        assert_eq!(info.credits,Some(1.25));
        assert_eq!(info.generation_ms,Some(5000));
        assert_eq!(info.context_used,Some(12600));
        assert_eq!(info.context_window,Some(64000));
        let gauge = native_usage_capture(&json!({"acp":{"context_used":200}}));
        assert_eq!(gauge.token_breakdown.unwrap().quality,"unknown");
        assert!(native_usage_capture(&json!({"total_tokens":5})).token_breakdown.unwrap().acp.is_none());
    }
}
