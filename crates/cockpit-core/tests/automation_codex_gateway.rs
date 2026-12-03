#[path = "../src/modules/automation_codex_gateway.rs"]
mod gateway;
use serde_json::json;
#[test]
fn gateway_schema_validation_matches_native_contract() {
    for (action, args) in [
        ("stats", json!({"startAt":3,"endAt":2})),
        ("set_port", json!({"port":0})),
        ("status", json!({"unexpected":true})),
        ("instances", json!({"token":"unexpected"})),
        (
            "request_logs",
            json!({"startAt":0,"endAt":100,"page":1,"pageSize":201}),
        ),
        ("recover_accounts", json!({"accountIds":["saved","saved"]})),
        (
            "set_account_quota_floor",
            json!({"accountId":"saved","hourlyPercent":0}),
        ),
        (
            "set_account_quota_floor",
            json!({"accountId":"saved","weeklyPercent":101}),
        ),
        (
            "stop_instance",
            json!({"instanceId":"../profile","kind":"providerGateway"}),
        ),
        (
            "stop_instance",
            json!({"instanceId":"saved","kind":"provider"}),
        ),
        ("status", json!({"action":"set_enabled","enabled":true})),
    ] {
        assert!(
            gateway::mcp_operation(&format!("cockpit_codex_gateway_{action}"), args)
                .unwrap()
                .is_err()
        );
    }
    let command = gateway::mcp_operation(
        "cockpit_codex_gateway_restart_instance",
        json!({"instanceId":"__default__","kind":"boundOauth"}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(serde_json::to_value(command).unwrap()["kind"], "boundOauth");
    let command = gateway::mcp_operation(
        "cockpit_codex_gateway_set_account_quota_floor",
        json!({"accountId":"saved","hourlyPercent":null,"weeklyPercent":20}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(serde_json::to_value(command).unwrap()["weeklyPercent"], 20);
    assert_eq!(gateway::mcp_tools().len(), 11);
}
