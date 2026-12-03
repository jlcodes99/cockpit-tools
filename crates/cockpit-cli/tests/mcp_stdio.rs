use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{path::Path, process::Stdio, sync::Arc, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpListener, process::Command, time::timeout};
use tokio::{sync::Barrier, task::JoinSet};
use tokio_tungstenite::{accept_async, tungstenite::Message};

fn initialize(version: &str) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":version,"capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}})
}

fn ready() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/initialized"})
}

async fn run(root: &Path, lines: Vec<String>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cockpit-cli"))
        .arg("mcp")
        .env("COCKPIT_TOOLS_DATA_DIR", root)
        .env("HOME", root)
        .env("APPDATA", root)
        .env("XDG_DATA_HOME", root.join("xdg"))
        .env_remove("COCKPIT_TOOLS_PROFILE")
        .env_remove("COCKPIT_TOOLS_TEST_DATA_DIR")
        .env_remove("COCKPIT_TEST_DATA_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = lines.join("\n") + "\n";
    let feed = tokio::spawn(async move {
        stdin.write_all(input.as_bytes()).await.unwrap();
        stdin.shutdown().await.unwrap();
    });
    let output = timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .expect("MCP process did not exit after stdin EOF")
        .unwrap();
    feed.await.unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains("fixture-secret"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("fixture-secret"));
    stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("stdout must contain only MCP JSON"))
        .collect()
}

#[tokio::test]
async fn executable_lifecycle_negotiation_and_validation() {
    let root = tempfile::tempdir().unwrap();
    let frames = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}).to_string(),
        initialize("2025-11-25").to_string(),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}).to_string(),
        ready().to_string(),
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"fixture-secret"}})
            .to_string(),
        json!({"jsonrpc":"2.0","id":"ping","method":"ping"}).to_string(),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}).to_string(),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"fixture-secret"}})
            .to_string(),
        "{broken fixture-secret".into(),
        "[]".into(),
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}).to_string(),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/list","params":[]}).to_string(),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/list","params":{"cursor":"bogus"}})
            .to_string(),
        json!({"jsonrpc":"2.0","id":7,"method":"missing"}).to_string(),
        initialize("2025-11-25").to_string(),
    ];
    let replies = run(root.path(), frames).await;
    assert_eq!(replies.len(), 13);
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[1]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(replies[2]["error"]["code"], -32002);
    assert_eq!(replies[3]["id"], "ping");
    assert!(replies[4]["result"]["tools"].as_array().unwrap().len() >= 7);
    for (index, code) in [
        (5, -32602),
        (6, -32700),
        (7, -32600),
        (8, -32600),
        (9, -32602),
        (10, -32602),
        (11, -32601),
        (12, -32600),
    ] {
        assert_eq!(replies[index]["error"]["code"], code, "reply {index}");
    }
    for (requested, negotiated) in [
        ("2024-11-05", "2024-11-05"),
        ("2025-03-26", "2025-03-26"),
        ("2025-06-18", "2025-06-18"),
        ("2099-01-01", "2025-11-25"),
    ] {
        let replies = run(root.path(), vec![initialize(requested).to_string()]).await;
        assert_eq!(replies[0]["result"]["protocolVersion"], negotiated);
    }
}

#[tokio::test]
async fn executable_recovers_after_oversized_frames() {
    let root = tempfile::tempdir().unwrap();
    let replies = run(
        root.path(),
        vec![
            "x".repeat(1024 * 1024 + 1),
            initialize("2025-11-25").to_string(),
            ready().to_string(),
            json!({"jsonrpc":"2.0","id":2,"method":"ping"}).to_string(),
        ],
    )
    .await;
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[2]["result"], json!({}));
}

fn tool_call(name: &str, id: u32) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":{}}})
}

#[tokio::test]
async fn executable_uses_authenticated_desktop_adapter_and_redacts_errors() {
    use cockpit_core::modules::automation_protocol::{
        mcp_tools, REQUEST_TYPE, RESPONSE_TYPE, VERSION,
    };
    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(root.path().join("server.json"), json!({"ws_port":listener.local_addr().unwrap().port(),"auth_token":"fixture-secret","automation_version":VERSION}).to_string()).unwrap();
    // Choose the argument-free platform listing from the shared contract.
    let tools = mcp_tools();
    let name = tools
        .iter()
        .find(|tool| tool["name"].as_str().unwrap().contains("platform"))
        .unwrap()["name"]
        .as_str()
        .unwrap();
    let fixture = tokio::spawn(async move {
        let barrier = Arc::new(Barrier::new(5));
        let mut peers = JoinSet::new();
        for _ in 0..5 {
            let (stream, _) = listener.accept().await.unwrap();
            let barrier = barrier.clone();
            peers.spawn(async move {
                let mut socket = accept_async(stream).await.unwrap();
                let Message::Text(raw) = socket.next().await.unwrap().unwrap() else {
                    panic!("expected text request")
                };
                let request: Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(request["type"], REQUEST_TYPE);
                assert_eq!(request["payload"]["authToken"], "fixture-secret");
                let command = &request["payload"]["command"];
                let scenario = if command["operation"] == "platforms" {
                    0
                } else {
                    assert_eq!(command["operation"], "quota");
                    command["accountId"]
                        .as_str()
                        .unwrap()
                        .parse::<usize>()
                        .unwrap()
                };
                // Responses require all peers to be in flight, as with wakeup and cancel.
                barrier.wait().await;
                let mut reply =
                    json!({"version":VERSION,"requestId":request["payload"]["requestId"]});
                if scenario == 2 {
                    socket
                        .send(Message::Text("fixture-secret".into()))
                        .await
                        .unwrap();
                    return;
                }
                if scenario == 1 || scenario == 4 {
                    reply["status"] = json!("error");
                    reply["code"] = json!("fixture-secret");
                    reply["message"] = json!("fixture-secret");
                    if scenario == 4 {
                        reply["code"] = json!("RESET_CARD_UNCONFIRMED");
                    }
                } else {
                    reply["status"] = json!("ok");
                    reply["data"] = json!(["codex", "cursor"]);
                }
                if scenario == 3 {
                    reply["version"] = json!(VERSION + 1);
                }
                socket
                    .send(Message::Text(
                        json!({"type":RESPONSE_TYPE,"payload":reply})
                            .to_string()
                            .into(),
                    ))
                    .await
                    .unwrap();
            });
        }
        while let Some(peer) = peers.join_next().await {
            peer.unwrap();
        }
    });
    let mut frames = vec![
        initialize("2025-11-25").to_string(),
        ready().to_string(),
        tool_call(name, 2).to_string(),
    ];
    for scenario in 1..5 {
        let mut call = tool_call("cockpit_account_quota", scenario + 2);
        call["params"]["arguments"] = json!({"platform":"codex","accountId":scenario.to_string()});
        frames.push(call.to_string());
    }
    let mut replies = run(root.path(), frames).await;
    replies.sort_by_key(|reply| reply["id"].as_u64().unwrap());
    fixture.await.unwrap();
    assert_eq!(
        replies[1]["result"]["structuredContent"]["data"],
        json!(["codex", "cursor"])
    );
    assert_eq!(replies[1]["result"]["isError"], false);
    assert_eq!(replies[2]["result"]["isError"], true);
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["result"]["isError"], true);
    assert_eq!(replies[5]["result"]["isError"], true);
    assert_eq!(
        replies[5]["result"]["structuredContent"]["error"]["code"],
        "RESET_CARD_UNCONFIRMED"
    );
    assert!(
        replies[5]["result"]["structuredContent"]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("same redemptionId")
    );
    assert_eq!(
        replies[2]["result"]["structuredContent"]["error"]["code"],
        "operation_failed"
    );
    std::fs::write(root.path().join("server.json"), "fixture-secret").unwrap();
    let replies = run(
        root.path(),
        vec![
            initialize("2025-11-25").to_string(),
            ready().to_string(),
            tool_call(name, 2).to_string(),
        ],
    )
    .await;
    assert_eq!(replies[1]["result"]["isError"], true);
}
