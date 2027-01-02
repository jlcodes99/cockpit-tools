use std::process::Stdio;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;
use tokio_tungstenite::{accept_async, tungstenite::Message};

use cockpit_core::modules::automation_protocol::{
    CLIENT_ACTIONS_FEATURE, CODEX_ACCOUNT_ALIAS_FEATURE, CODEX_ACCOUNT_ORGANIZATION_FEATURE, CODEX_ACCOUNT_PIN_FEATURE,
    PELICAN_FINGERPRINT_FEATURE,
    PELICAN_TESTS_FEATURE, REQUEST_TYPE, RESPONSE_TYPE, VERSION,
};

const CLI: &str = env!("CARGO_BIN_EXE_cockpit-cli");
const TEST_TOKEN: &str = "test-only-local-automation-token";

struct Session {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}

impl Session {
    async fn start(directory: &std::path::Path) -> Self {
        let mut process = Command::new(CLI)
            .arg("mcp")
            .env("COCKPIT_TOOLS_DATA_DIR", directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let mut session = Self {
            process,
            input,
            output,
            id: 0,
        };
        let initialize = session
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": { "name": "cockpit-local-test", "version": "1.0.0" }
                }),
            )
            .await;
        assert_eq!(initialize["protocolVersion"], "2025-11-25");
        assert_eq!(initialize["serverInfo"]["name"], "cockpit-tools");
        session
            .send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await;
        session
    }

    async fn send(&mut self, data: Value) {
        let line = format!("{data}\n");
        self.input.write_all(line.as_bytes()).await.unwrap();
        self.input.flush().await.unwrap();
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params }))
            .await;
        let mut line = String::new();
        timeout(Duration::from_secs(10), self.output.read_line(&mut line))
            .await
            .unwrap()
            .unwrap();
        assert!(!line.contains(TEST_TOKEN));
        let response: Value =
            serde_json::from_str(&line).expect("stdout is exclusively MCP JSON-RPC");
        assert_eq!(response["id"], self.id);
        assert!(response["error"].is_null(), "{response}");
        response["result"].clone()
    }

    async fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await
    }

    async fn close(self) {
        drop(self.input);
        let mut process = self.process;
        assert!(timeout(Duration::from_secs(10), process.wait())
            .await
            .unwrap()
            .unwrap()
            .success());
    }
}

async fn serve_operation(listener: &TcpListener, expected: &Value, data: Value) {
    let (tcp, _) = listener.accept().await.unwrap();
    let mut socket = accept_async(tcp).await.unwrap();
    let message = socket.next().await.unwrap().unwrap().into_text().unwrap();
    let message: Value = serde_json::from_str(&message).unwrap();
    assert_eq!(message["type"], REQUEST_TYPE);
    let request = &message["payload"];
    assert_eq!(request["authToken"], TEST_TOKEN);
    assert_eq!(&request["command"], expected);
    socket
        .send(Message::Text(
            json!({
                "type": RESPONSE_TYPE,
                "payload": {
                    "requestId": request["requestId"],
                    "version": VERSION,
                    "status": "ok",
                    "data": data,
                }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn serves_all_tools_and_routes_read_write_and_refresh_to_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server_file = data.path().join("server.json");
    std::fs::write(
        &server_file,
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_switch_targets": ["codebuddy_cn_cli"],
            "automation_query_targets": ["codebuddy_cn_cli"],
            "automation_features": [CLIENT_ACTIONS_FEATURE, PELICAN_TESTS_FEATURE]
        })
        .to_string(),
    )
    .unwrap();

    let desktop = tokio::spawn(async move {
        let operations = [
            (
                json!({ "operation": "health" }),
                json!({ "connected": true, "protocolVersion": VERSION, "targets": [{ "id": "t3code", "launch": "native" }] }),
            ),
            (
                json!({ "operation": "list", "platform": "codex" }),
                json!([{ "id": "account-1", "plan": "Pro" }]),
            ),
            (
                json!({ "operation": "quota", "platform": "codex", "accountId": "account-1", "refresh": false }),
                json!({ "quota": { "status": "stale" } }),
            ),
            (
                json!({ "operation": "codebuddy_cn_cli_quota", "accountId": "account-2", "refresh": true }),
                json!({ "quota": { "status": "available" } }),
            ),
            (
                json!({ "operation": "launch_codebuddy_cn_cli", "accountId": "account-2" }),
                json!({ "platform": "codebuddy_cn_cli", "accountId": "account-2", "effect": "cli_launch_dispatched", "warnings": [] }),
            ),
            (
                json!({ "operation": "api_members" }),
                json!([{ "accountId": "member-1", "sourceAccountId": "account-1" }]),
            ),
            (
                json!({ "operation": "api_add", "accountIds": ["account-1"] }),
                json!({ "addedAccountIds": ["account-1"], "skippedAccounts": [] }),
            ),
            (
                json!({ "operation": "api_remove", "accountIds": ["member-1"] }),
                json!({ "removedAccountIds": ["member-1"] }),
            ),
            (
                json!({ "operation": "switch", "platform": "codex", "accountId": "account-1" }),
                Value::Null,
            ),
            (
                json!({ "operation": "switch_and_start", "platform": "codex", "accountId": "account-1" }),
                json!({ "platform": "codex", "accountId": "account-1", "effect": "client_started", "warnings": [] }),
            ),
            (
                json!({ "operation": "codex_default_status" }),
                json!({ "instanceId": "__default__", "boundAccountId": "account-1", "running": true, "launchMode": "app" }),
            ),
            (
                json!({ "operation": "t3_code_instances" }),
                json!([{ "id": "__default__", "running": true }]),
            ),
            (
                json!({ "operation": "t3_code_providers", "t3InstanceId": null, "driver": "antigravity" }),
                json!({ "t3InstanceId": "__default__", "providers": [{ "driver": "antigravity", "defaultProviderId": "antigravity",
                    "accounts": [{ "accountId": "ag-with-quota", "windows": [{"id": "model", "remainingPercent": 70}] }] }] }),
            ),
            (
                json!({ "operation": "t3_code_switch_provider", "driver": "antigravity", "accountId": "ag-with-quota", "t3InstanceId": null, "providerInstanceId": null }),
                json!({ "t3InstanceId": "__default__", "driver": "antigravity", "providerInstanceId": "antigravity", "accountId": "ag-with-quota",
                    "effect": "default_selection_queued", "appliedLive": false, "restartRequired": false, "running": true }),
            ),
            (
                json!({ "operation": "codex_pelican_start", "accountIds": ["account-1"], "prompt": "Test prompt", "model": "gpt-6.3-astra", "effort": "low", "concurrency": 3 }),
                json!({ "id": "batch-1", "status": "running", "items": [] }),
            ),
            (
                json!({ "operation": "codex_pelican_active" }),
                json!({ "id": "batch-1", "status": "running", "items": [] }),
            ),
            (
                json!({ "operation": "codex_pelican_get", "batchId": "batch-1" }),
                json!({ "id": "batch-1", "status": "completed", "items": [] }),
            ),
            (
                json!({ "operation": "codex_pelican_history", "offset": 0, "limit": 5 }),
                json!({ "items": [{ "id": "batch-1" }], "hasMore": false }),
            ),
            (
                json!({ "operation": "codex_pelican_cancel", "batchId": "batch-1" }),
                json!({ "id": "batch-1", "status": "cancelled", "items": [] }),
            ),
        ];
        for (expected, data) in operations {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(tcp).await.unwrap();
            let message = socket.next().await.unwrap().unwrap().into_text().unwrap();
            let message: Value = serde_json::from_str(&message).unwrap();
            assert_eq!(message["type"], REQUEST_TYPE);
            let request = &message["payload"];
            assert_eq!(request["authToken"], TEST_TOKEN);
            assert_eq!(request["command"], expected);
            let mut reply = json!({ "requestId": request["requestId"], "version": VERSION });
            if data.is_null() {
                reply["status"] = json!("error");
                reply["code"] = json!("switch_busy");
                reply["message"] = json!("Switch already in progress");
            } else {
                reply["status"] = json!("ok");
                reply["data"] = data;
            }
            socket
                .send(Message::Text(
                    json!({ "type": RESPONSE_TYPE, "payload": reply })
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
        }
    });

    let mut mcp = Session::start(data.path()).await;
    let tools = mcp.request("tools/list", json!({})).await;
    let mut names: Vec<_> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "add_api_service_members",
            "add_codex_group_members",
            "cancel_pelican_test",
            "check_connection",
            "get_account_quota",
            "get_active_pelican_test",
            "get_codex_default_status",
            "get_pelican_test",
            "list_accounts",
            "list_api_service_members",
            "list_codex_account_groups",
            "list_pelican_provider_targets",
            "list_pelican_tests",
            "list_platforms",
            "list_t3code_instances",
            "list_t3code_providers",
            "move_codex_group_members",
            "pin_codex_accounts",
            "refresh_account_quota",
            "remove_api_service_members",
            "remove_codex_group_members",
            "start_pelican_test",
            "switch_account",
            "switch_t3code_provider_account",
            "unpin_codex_accounts",
            "update_codex_account_alias",
            "update_codex_account_tags"
        ]
    );
    let platforms = mcp.call("list_platforms", json!({})).await;
    assert!(platforms["structuredContent"]["platforms"]
        .as_array()
        .unwrap()
        .contains(&json!("codebuddy_cn_cli")));

    let calls = [
        ("check_connection", json!({}), "/connected", json!(true)),
        (
            "list_accounts",
            json!({ "platform": "codex" }),
            "/accounts/0/id",
            json!("account-1"),
        ),
        (
            "get_account_quota",
            json!({ "platform": "codex", "accountId": "account-1" }),
            "/quota/status",
            json!("stale"),
        ),
        (
            "refresh_account_quota",
            json!({ "platform": "codebuddy_cn_cli", "accountId": "account-2" }),
            "/quota/status",
            json!("available"),
        ),
        (
            "switch_account",
            json!({ "platform": "codebuddy_cn_cli", "accountId": "account-2" }),
            "/effect",
            json!("cli_launch_dispatched"),
        ),
        (
            "list_api_service_members",
            json!({}),
            "/members/0/accountId",
            json!("member-1"),
        ),
        (
            "add_api_service_members",
            json!({ "accountIds": ["account-1"] }),
            "/addedAccountIds/0",
            json!("account-1"),
        ),
        (
            "remove_api_service_members",
            json!({ "memberIds": ["member-1"] }),
            "/removedAccountIds/0",
            json!("member-1"),
        ),
    ];
    for (tool, arguments, field, expected) in calls {
        let result = mcp.call(tool, arguments).await;
        assert_eq!(result["isError"], false, "{tool}: {result}");
        assert_eq!(
            result["structuredContent"].pointer(field),
            Some(&expected),
            "{tool}: {result}"
        );
    }
    let switch_error = mcp
        .call(
            "switch_account",
            json!({ "platform": "codex", "accountId": "account-1" }),
        )
        .await;
    assert_eq!(switch_error["isError"], true);
    assert_eq!(switch_error["structuredContent"]["code"], "switch_busy");
    let launch = mcp
        .call(
            "switch_account",
            json!({
                "platform": "codex", "accountId": "account-1", "launchAfterSwitch": true,
            }),
        )
        .await;
    assert_eq!(launch["structuredContent"]["effect"], "client_started");
    let status = mcp.call("get_codex_default_status", json!({})).await;
    assert_eq!(status["structuredContent"]["boundAccountId"], "account-1");
    assert_eq!(status["structuredContent"]["running"], true);
    let instances = mcp.call("list_t3code_instances", json!({})).await;
    assert_eq!(
        instances["structuredContent"]["instances"][0]["id"],
        "__default__"
    );
    let providers = mcp
        .call("list_t3code_providers", json!({"driver": "antigravity"}))
        .await;
    let candidate = &providers["structuredContent"]["providers"][0]["accounts"][0];
    assert_eq!(candidate["windows"][0]["remainingPercent"], 70);
    let switched = mcp
        .call(
            "switch_t3code_provider_account",
            json!({
                "driver": "antigravity", "accountId": candidate["accountId"],
            }),
        )
        .await;
    assert_eq!(
        switched["structuredContent"]["effect"],
        "default_selection_queued"
    );
    assert_eq!(switched["structuredContent"]["appliedLive"], false);
    let started = mcp
        .call(
            "start_pelican_test",
            json!({
                "accountIds": ["account-1"],
                "prompt": "Test prompt",
                "model": "gpt-6.3-astra",
                "effort": "low",
            }),
        )
        .await;
    assert_eq!(started["structuredContent"]["id"], "batch-1");
    let active = mcp.call("get_active_pelican_test", json!({})).await;
    assert_eq!(active["structuredContent"]["id"], "batch-1");
    let batch = mcp
        .call("get_pelican_test", json!({ "batchId": "batch-1" }))
        .await;
    assert_eq!(batch["structuredContent"]["status"], "completed");
    let history = mcp
        .call("list_pelican_tests", json!({ "offset": 0, "limit": 5 }))
        .await;
    assert_eq!(history["structuredContent"]["items"][0]["id"], "batch-1");
    let cancelled = mcp
        .call("cancel_pelican_test", json!({ "batchId": "batch-1" }))
        .await;
    assert_eq!(cancelled["structuredContent"]["status"], "cancelled");
    desktop.await.unwrap();
    std::fs::remove_file(server_file).unwrap();
    let error = mcp.call("check_connection", json!({})).await;
    assert_eq!(error["isError"], true);
    assert_eq!(error["structuredContent"]["code"], "host_unavailable");
    mcp.close().await;
}

#[tokio::test]
async fn old_desktop_rejects_explicit_launch_before_sending_any_request() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN, "automation_version": VERSION,
        })
        .to_string(),
    )
    .unwrap();
    let output = Command::new(CLI)
        .args([
            "account",
            "switch",
            "codex",
            "account-1",
            "--launch",
            "--json",
        ])
        .env("COCKPIT_TOOLS_DATA_DIR", data.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported_host_feature"));
    assert!(timeout(Duration::from_millis(50), listener.accept())
        .await
        .is_err());
}

#[tokio::test]
async fn cli_pelican_commands_send_the_expected_operations() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [PELICAN_TESTS_FEATURE],
        })
        .to_string(),
    )
    .unwrap();
    let desktop = tokio::spawn(async move {
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_pelican_start",
                "accountIds": ["account-1", "account-2"],
                "prompt": "Test prompt",
                "model": "gpt-6.3-astra",
                "effort": "low",
                "concurrency": 2,
            }),
            json!({ "id": "batch-1", "status": "running", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_active" }),
            json!({ "id": "batch-1", "status": "running", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_get", "batchId": "batch-1" }),
            json!({ "id": "batch-1", "status": "completed", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_history", "offset": 3, "limit": 2 }),
            json!({ "items": [{ "id": "batch-1" }], "hasMore": false }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_cancel", "batchId": "batch-1" }),
            json!({ "id": "batch-1", "status": "cancelled", "items": [] }),
        )
        .await;
    });

    let run = |args: &'static [&'static str]| {
        let data_path = data.path().to_owned();
        async move {
            let output = Command::new(CLI)
                .args(args)
                .env("COCKPIT_TOOLS_DATA_DIR", data_path)
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        }
    };
    let started = run(&[
        "pelican",
        "start",
        "account-1",
        "account-2",
        "--prompt",
        "Test prompt",
        "--model",
        "gpt-6.3-astra",
        "--effort",
        "low",
        "--concurrency",
        "2",
        "--json",
    ])
    .await;
    assert_eq!(started["id"], "batch-1");
    let active = run(&["pelican", "active", "--json"]).await;
    assert_eq!(active["status"], "running");
    let batch = run(&["pelican", "get", "batch-1", "--json"]).await;
    assert_eq!(batch["status"], "completed");
    let history = run(&[
        "pelican", "history", "--offset", "3", "--limit", "2", "--json",
    ])
    .await;
    assert_eq!(history["items"][0]["id"], "batch-1");
    let cancelled = run(&["pelican", "cancel", "batch-1", "--json"]).await;
    assert_eq!(cancelled["status"], "cancelled");
    desktop.await.unwrap();
}

#[tokio::test]
async fn cli_pelican_fingerprint_commands_send_the_expected_operations() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [PELICAN_FINGERPRINT_FEATURE],
        })
        .to_string(),
    )
    .unwrap();
    let desktop = tokio::spawn(async move {
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_pelican_fingerprint_start",
                "accountIds": ["account-1"],
                "providerTargets": [{
                    "providerId": "provider-1",
                    "apiKeyId": "key-1",
                    "model": "model-1",
                }],
                "model": "gpt-6.3-astra",
                "effort": "medium",
                "concurrency": 4,
                "image": true,
                "tokenizer": true,
            }),
            json!({ "id": "batch-fp-1", "mode": "fingerprint", "status": "running", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_pelican_fingerprint_start",
                "accountIds": [],
                "providerTargets": [{
                    "providerId": "provider-1",
                    "apiKeyId": "key-1",
                    "model": "model-1",
                }],
                "model": "",
                "effort": "",
                "concurrency": 3,
                "image": false,
                "tokenizer": false,
            }),
            json!({ "id": "batch-fp-provider", "mode": "fingerprint", "status": "running", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_provider_targets" }),
            json!([{
                "providerId": "provider-1",
                "providerName": "Relay",
                "apiKeyId": "key-1",
                "apiKeyName": "Key 1",
                "models": ["model-1"],
            }]),
        )
        .await;
    });

    let run = |args: &'static [&'static str]| {
        let data_path = data.path().to_owned();
        async move {
            let output = Command::new(CLI)
                .args(args)
                .env("COCKPIT_TOOLS_DATA_DIR", data_path)
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        }
    };
    let started = run(&[
        "pelican",
        "start",
        "account-1",
        "--mode",
        "fingerprint",
        "--provider-target",
        "provider-1:key-1:model-1",
        "--model",
        "gpt-6.3-astra",
        "--effort",
        "medium",
        "--concurrency",
        "4",
        "--fingerprint-image",
        "--fingerprint-tokenizer",
        "--json",
    ])
    .await;
    assert_eq!(started["id"], "batch-fp-1");
    let provider_only = run(&[
        "pelican",
        "start",
        "--mode",
        "fingerprint",
        "--provider-target",
        "provider-1:key-1:model-1",
        "--json",
    ])
    .await;
    assert_eq!(provider_only["id"], "batch-fp-provider");
    let providers = run(&["pelican", "providers", "--json"]).await;
    assert_eq!(providers[0]["apiKeyName"], "Key 1");
    desktop.await.unwrap();
}

#[tokio::test]
async fn old_desktop_rejects_pelican_commands_before_sending_any_request() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
        })
        .to_string(),
    )
    .unwrap();
    let output = Command::new(CLI)
        .args(["pelican", "active", "--json"])
        .env("COCKPIT_TOOLS_DATA_DIR", data.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported_host_feature"));
    assert!(timeout(Duration::from_millis(50), listener.accept())
        .await
        .is_err());
}

#[tokio::test]
async fn old_desktop_rejects_pelican_fingerprint_before_sending_any_request() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [PELICAN_TESTS_FEATURE],
        })
        .to_string(),
    )
    .unwrap();
    let output = Command::new(CLI)
        .args([
            "pelican",
            "start",
            "account-1",
            "--mode",
            "fingerprint",
            "--model",
            "gpt-6.3-astra",
            "--json",
        ])
        .env("COCKPIT_TOOLS_DATA_DIR", data.path())
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported_host_feature"));
    assert!(timeout(Duration::from_millis(50), listener.accept())
        .await
        .is_err());
}

#[tokio::test]
async fn mcp_pelican_fingerprint_and_providers_route_to_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [PELICAN_TESTS_FEATURE, PELICAN_FINGERPRINT_FEATURE],
        })
        .to_string(),
    )
    .unwrap();
    let desktop = tokio::spawn(async move {
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_pelican_fingerprint_start",
                "accountIds": ["account-1"],
                "providerTargets": [{
                    "providerId": "provider-1",
                    "apiKeyId": "key-1",
                    "model": "model-1",
                }],
                "model": "gpt-6.3-astra",
                "effort": "medium",
                "concurrency": 2,
                "image": true,
                "tokenizer": true,
            }),
            json!({ "id": "batch-fp-2", "mode": "fingerprint", "status": "running", "items": [] }),
        )
        .await;
        serve_operation(
            &listener,
            &json!({ "operation": "codex_pelican_provider_targets" }),
            json!([{ "providerId": "provider-1", "apiKeyId": "key-1", "model": "model-1" }]),
        )
        .await;
    });

    let mut mcp = Session::start(data.path()).await;
    let started = mcp
        .call(
            "start_pelican_test",
            json!({
                "mode": "fingerprint",
                "accountIds": ["account-1"],
                "providerTargets": [{
                    "providerId": "provider-1",
                    "apiKeyId": "key-1",
                    "model": "model-1",
                }],
                "model": "gpt-6.3-astra",
                "effort": "medium",
                "concurrency": 2,
                "fingerprintImage": true,
                "fingerprintTokenizer": true,
            }),
        )
        .await;
    assert_eq!(started["isError"], false, "{started}");
    assert_eq!(started["structuredContent"]["id"], "batch-fp-2");
    let providers = mcp.call("list_pelican_provider_targets", json!({})).await;
    assert_eq!(
        providers["structuredContent"]["targets"][0]["apiKeyId"],
        "key-1"
    );
    desktop.await.unwrap();
    mcp.close().await;
}

#[tokio::test]
async fn codex_organization_tools_route_to_the_desktop() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [
                CLIENT_ACTIONS_FEATURE,
                PELICAN_TESTS_FEATURE,
                CODEX_ACCOUNT_ORGANIZATION_FEATURE,
                CODEX_ACCOUNT_PIN_FEATURE,
                CODEX_ACCOUNT_ALIAS_FEATURE
            ]
        })
        .to_string(),
    )
    .unwrap();

    let tag_result = json!({
        "accounts": [
            {"id": "account-1", "email": "one@example.com", "tags": ["正常"]}
        ]
    });
    let groups_v1 = json!({
        "groups": [
            {"id": "g1", "name": "正常", "accountIds": []},
            {"id": "g2", "name": "降智", "accountIds": ["account-1"]}
        ],
        "revision": 1
    });
    let groups_v2 = json!({
        "groups": [
            {"id": "g1", "name": "正常", "accountIds": ["account-1"]},
            {"id": "g2", "name": "降智", "accountIds": []}
        ],
        "revision": 2
    });
    let groups_v3 = json!({
        "groups": [
            {"id": "g1", "name": "正常", "accountIds": []},
            {"id": "g2", "name": "降智", "accountIds": []}
        ],
        "revision": 3
    });
    let groups_v4 = json!({
        "groups": [
            {"id": "g1", "name": "正常", "accountIds": ["account-1"]},
            {"id": "g2", "name": "降智", "accountIds": []}
        ],
        "revision": 4
    });

    let desktop = tokio::spawn(async move {
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_tags_update",
                "accountIds": ["account-1"],
                "add": ["正常"],
                "remove": ["降智"]
            }),
            tag_result,
        )
        .await;
        serve_operation(
            &listener,
            &json!({"operation": "codex_account_groups_list"}),
            groups_v1,
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_add",
                "group": "正常",
                "accountIds": ["account-1"]
            }),
            groups_v2,
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_remove",
                "group": "正常",
                "accountIds": ["account-1"]
            }),
            groups_v3,
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_move",
                "fromGroup": "降智",
                "toGroup": "正常",
                "accountIds": ["account-1"]
            }),
            groups_v4,
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_pin_update",
                "accountIds": ["account-1"],
                "pinned": true
            }),
            json!({"accounts": [{"id": "account-1", "email": "one@example.com", "pinned": true}]}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_pin_update",
                "accountIds": ["account-1"],
                "pinned": false
            }),
            json!({"accounts": [{"id": "account-1", "email": "one@example.com", "pinned": false}]}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({"operation":"codex_account_alias_update","accountId":"account-1","alias":"Office"}),
            json!({"id":"account-1","alias":"Office"}),
        ).await;
    });

    let mut mcp = Session::start(data.path()).await;
    let tags = mcp
        .call(
            "update_codex_account_tags",
            json!({
                "accountIds": ["account-1"],
                "add": ["正常"],
                "remove": ["降智"]
            }),
        )
        .await;
    assert_eq!(tags["isError"], false, "{tags}");
    assert_eq!(tags["structuredContent"]["accounts"][0]["tags"][0], "正常");
    let groups = mcp.call("list_codex_account_groups", json!({})).await;
    assert_eq!(groups["structuredContent"]["revision"], 1);
    let added = mcp
        .call(
            "add_codex_group_members",
            json!({"group": "正常", "accountIds": ["account-1"]}),
        )
        .await;
    assert_eq!(added["structuredContent"]["revision"], 2);
    let removed = mcp
        .call(
            "remove_codex_group_members",
            json!({"group": "正常", "accountIds": ["account-1"]}),
        )
        .await;
    assert_eq!(removed["structuredContent"]["revision"], 3);
    let moved = mcp
        .call(
            "move_codex_group_members",
            json!({
                "fromGroup": "降智",
                "toGroup": "正常",
                "accountIds": ["account-1"]
            }),
        )
        .await;
    assert_eq!(moved["structuredContent"]["revision"], 4);
    let pinned = mcp
        .call("pin_codex_accounts", json!({"accountIds": ["account-1"]}))
        .await;
    assert_eq!(pinned["structuredContent"]["accounts"][0]["pinned"], true);
    let unpinned = mcp
        .call("unpin_codex_accounts", json!({"accountIds": ["account-1"]}))
        .await;
    assert_eq!(
        unpinned["structuredContent"]["accounts"][0]["pinned"],
        false
    );
    let alias = mcp.call("update_codex_account_alias", json!({"accountId":"account-1","alias":"Office"})).await;
    assert_eq!(alias["structuredContent"]["alias"], "Office");
    desktop.await.unwrap();
    mcp.close().await;
}

#[tokio::test]
async fn cli_codex_organization_commands_send_expected_operations() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [
                CLIENT_ACTIONS_FEATURE,
                PELICAN_TESTS_FEATURE,
                CODEX_ACCOUNT_ORGANIZATION_FEATURE,
                CODEX_ACCOUNT_ALIAS_FEATURE
            ]
        })
        .to_string(),
    )
    .unwrap();

    let tag_result = json!({
        "accounts": [
            {"id": "account-1", "email": "one@example.com", "tags": ["正常"]},
            {"id": "account-2", "email": "two@example.com", "tags": ["正常"]}
        ]
    });
    let desktop = tokio::spawn(async move {
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_tags_update",
                "accountIds": ["account-1", "account-2"],
                "add": ["正常"],
                "remove": ["降智"]
            }),
            tag_result,
        )
        .await;
        serve_operation(
            &listener,
            &json!({"operation": "codex_account_groups_list"}),
            json!({"groups": [{"id": "g1", "name": "正常"}], "revision": 1}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_add",
                "group": "正常",
                "accountIds": ["account-1"]
            }),
            json!({"groups": [{"id": "g1", "name": "正常", "accountIds": ["account-1"]}], "revision": 2}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_remove",
                "group": "正常",
                "accountIds": ["account-1"]
            }),
            json!({"groups": [{"id": "g1", "name": "正常", "accountIds": []}], "revision": 3}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_group_move",
                "fromGroup": "降智",
                "toGroup": "正常",
                "accountIds": ["account-1"]
            }),
            json!({"groups": [{"id": "g1", "name": "正常", "accountIds": ["account-1"]}], "revision": 4}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({"operation":"codex_account_alias_update","accountId":"account-1","alias":""}),
            json!({"id":"account-1","alias":""}),
        ).await;
    });

    let run = |args: &'static [&'static str]| {
        let data_path = data.path().to_owned();
        async move {
            let output = Command::new(CLI)
                .args(args)
                .env("COCKPIT_TOOLS_DATA_DIR", data_path)
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        }
    };
    let tags = run(&[
        "account",
        "tags",
        "account-1",
        "account-2",
        "--add",
        "正常",
        "--remove",
        "降智",
        "--json",
    ])
    .await;
    assert_eq!(tags["accounts"][0]["tags"][0], "正常");
    let groups = run(&["account", "groups", "--json"]).await;
    assert_eq!(groups["revision"], 1);
    let added = run(&["account", "group", "add", "正常", "account-1", "--json"]).await;
    assert_eq!(added["revision"], 2);
    let removed = run(&["account", "group", "remove", "正常", "account-1", "--json"]).await;
    assert_eq!(removed["revision"], 3);
    let moved = run(&[
        "account",
        "group",
        "move",
        "--from",
        "降智",
        "--to",
        "正常",
        "account-1",
        "--json",
    ])
    .await;
    assert_eq!(moved["revision"], 4);
    let clear = run(&["account", "alias", "account-1", "", "--json"]).await;
    assert_eq!(clear["alias"], "");
    desktop.await.unwrap();
}

#[tokio::test]
async fn old_desktop_rejects_codex_organization_commands_before_sending_any_request() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION
        })
        .to_string(),
    )
    .unwrap();
    for args in [
        &["account", "groups", "--json"][..],
        &["account", "list", "codex", "--pinned", "--json"],
        &["account", "pin", "account-1", "--json"],
        &["account", "alias", "account-1", "test","--json"],
    ] {
        let output = Command::new(CLI)
            .args(args)
            .env("COCKPIT_TOOLS_DATA_DIR", data.path())
            .output()
            .await
            .unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("unsupported_host_feature"),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(timeout(Duration::from_millis(50), listener.accept())
        .await
        .is_err());
}

#[tokio::test]
async fn cli_codex_list_filters_and_pin_commands_send_expected_operations() {
    let data = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        data.path().join("server.json"),
        json!({
            "ws_port": listener.local_addr().unwrap().port(),
            "auth_token": TEST_TOKEN,
            "automation_version": VERSION,
            "automation_features": [
                CLIENT_ACTIONS_FEATURE,
                CODEX_ACCOUNT_ORGANIZATION_FEATURE,
                CODEX_ACCOUNT_PIN_FEATURE
            ]
        })
        .to_string(),
    )
    .unwrap();

    let accounts = json!([
        {"id": "a", "email": "a@example.com", "tags": ["正常"], "pinned": true},
        {"id": "b", "email": "b@example.com", "tags": ["降智"], "pinned": false},
        {"id": "c", "email": "c@example.com", "tags": ["正常"], "pinned": false}
    ]);
    let desktop = tokio::spawn(async move {
        for _ in 0..2 {
            serve_operation(
                &listener,
                &json!({"operation": "list", "platform": "codex"}),
                accounts.clone(),
            )
            .await;
        }
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_pin_update",
                "accountIds": ["b"],
                "pinned": true
            }),
            json!({"accounts": [{"id": "b", "email": "b@example.com", "pinned": true}]}),
        )
        .await;
        serve_operation(
            &listener,
            &json!({
                "operation": "codex_account_pin_update",
                "accountIds": ["a"],
                "pinned": false
            }),
            json!({"accounts": [{"id": "a", "email": "a@example.com", "pinned": false}]}),
        )
        .await;
    });

    let run = |args: &'static [&'static str]| {
        let data_path = data.path().to_owned();
        async move {
            let output = Command::new(CLI)
                .args(args)
                .env("COCKPIT_TOOLS_DATA_DIR", data_path)
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        }
    };

    let by_tag = run(&["account", "list", "codex", "--tag", "正常", "--json"]).await;
    assert_eq!(
        by_tag
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["a", "c"]
    );
    let pinned = run(&["account", "list", "codex", "--pinned", "--json"]).await;
    assert_eq!(pinned.as_array().unwrap().len(), 1);
    assert_eq!(pinned[0]["id"], "a");
    let pin = run(&["account", "pin", "b", "--json"]).await;
    assert_eq!(pin["accounts"][0]["pinned"], true);
    let unpin = run(&["account", "unpin", "a", "--json"]).await;
    assert_eq!(unpin["accounts"][0]["pinned"], false);
    desktop.await.unwrap();
}

#[test]
fn ships_the_cockpit_skill_with_the_cli() {
    let output = std::process::Command::new(CLI)
        .arg("skill")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        include_bytes!("../../../skills/cockpit-local/SKILL.md")
    );
}
