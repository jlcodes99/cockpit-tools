#[path = "../src/modules/automation_codex_sessions.rs"]
mod sessions;

use serde_json::json;

#[test]
fn mcp_session_request_fixture_roundtrips_versioned_operation_payload() {
    let command = sessions::mcp_operation(
        "cockpit_codex_sessions_usage_requests",
        json!({
            "query":{"sessionId":"fixture-session","instanceId":"__default__","fromTimestamp":10,"toTimestamp":20},
            "cursor":{"timestamp":15,"requestId":"codex_session:thread-v1:fixture"}
        }),
    ).unwrap().unwrap();
    let encoded = serde_json::to_value(&command).unwrap();
    assert_eq!(encoded["action"], "usage_requests");
    assert_eq!(encoded["query"]["sessionId"], "fixture-session");
    assert_eq!(
        encoded["cursor"]["requestId"],
        "codex_session:thread-v1:fixture"
    );
    let decoded: sessions::CodexSessionOperation = serde_json::from_value(encoded).unwrap();
    decoded.validate().unwrap();
}
