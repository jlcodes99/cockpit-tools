#[path = "../src/modules/automation_switch_policy.rs"]
mod policy;
use serde_json::json;

#[test]
fn patches_preserve_omitted_and_explicit_null_thresholds() {
    let command = policy::mcp_operation("cockpit_antigravity_auto_switch_update",
        json!({"settings":{"auto_switch_claude_enabled":false,"auto_switch_antigravity_threshold":null}}))
        .unwrap().unwrap();
    let encoded = serde_json::to_value(command).unwrap();
    assert_eq!(encoded["settings"].as_object().unwrap().len(), 2);
    assert!(encoded["settings"]["auto_switch_antigravity_threshold"].is_null());
}

#[test]
fn rejects_cross_platform_fields_and_invalid_policy_before_host_dispatch() {
    for args in [
        json!({"settings":{"auto_switch_enabled":true}}),
        json!({"settings":{"codex_auto_switch_primary_threshold":101}}),
        json!({"settings":{"codex_auto_switch_enabled":"true"}}),
        json!({"settings":{"codex_auto_switch_selected_account_ids":["../other"]}}),
        json!({"settings":{"codex_auto_switch_selected_account_ids":["same","same"]}}),
        json!({"settings":{"codex_auto_switch_account_scope_mode":"all"}}),
        json!({"settings":{},"operation":"shell"}),
    ] {
        assert!(
            policy::mcp_operation("cockpit_codex_auto_switch_update", args)
                .unwrap()
                .is_err()
        );
    }
    let direct = serde_json::from_value::<policy::SwitchPolicyOperation>(json!({
        "action":"update","platform":"codex","settings":{"ws_enabled":false}
    }))
    .unwrap();
    assert!(direct.validate().is_err());
}

#[test]
fn catalog_and_reads_have_exact_argument_contract() {
    assert_eq!(policy::mcp_tools().len(), 4);
    assert!(
        policy::mcp_operation("cockpit_codex_auto_switch_get", json!({}))
            .unwrap()
            .is_ok()
    );
    assert!(
        policy::mcp_operation("cockpit_codex_auto_switch_get", json!({"settings":{}}))
            .unwrap()
            .is_err()
    );
    assert!(policy::mcp_operation("unlisted", json!({})).is_none());
}
