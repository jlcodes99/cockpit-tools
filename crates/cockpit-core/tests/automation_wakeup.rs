#[path = "../src/modules/automation_wakeup.rs"]
mod wakeup;
use serde_json::json;

#[test]
fn manual_task_boundary_rejects_ambiguous_input() {
    for args in [
        json!({"accountIds":[]}),
        json!({"accountIds":["id"],"command":"shell"}),
        json!({"accountIds":["id"],"prompt":"x".repeat(65537)}),
    ] {
        assert!(wakeup::mcp_operation("cockpit_wakeup_codex_trigger", args)
            .unwrap()
            .is_err());
    }
    assert!(wakeup::mcp_operation(
        "cockpit_wakeup_antigravity_trigger",
        json!({"accountId":"a","model":"m","transportMode":"bad"})
    )
    .unwrap()
    .is_err());
}
#[test]
fn state_revision_and_exact_task_roundtrip() {
    let args = json!({"platform":"antigravity","state":{"enabled":true,"tasks":[]},"expectedRulesRevision":33});
    let command = wakeup::mcp_operation("cockpit_wakeup_save_state", args)
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(command).unwrap()["expectedRulesRevision"],
        33
    );
    assert!(wakeup::mcp_operation(
        "cockpit_wakeup_save_state",
        json!({"platform":"codex","state":{}})
    )
    .unwrap()
    .is_err());
    let tools = wakeup::mcp_tools();
    assert_eq!(tools.len(), 12);
    assert!(tools
        .iter()
        .all(|t| t["inputSchema"]["additionalProperties"] == false));
}
