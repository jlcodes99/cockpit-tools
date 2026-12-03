//! Newline-delimited JSON-RPC. Stdout is reserved exclusively for MCP frames.
use cockpit_core::modules::automation_protocol::{mcp_operation, mcp_tools, Outcome};
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::{sync::mpsc, task::JoinSet};

const VERSION: &str = "2025-11-25";
const MAX_FRAME: usize = 1024 * 1024;
const MAX_CALLS: usize = 16;

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    New,
    Initializing,
    Ready,
}

pub async fn run() -> anyhow::Result<()> {
    serve(BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
}

// Consume oversized frames without retaining unbounded client input in memory.
async fn frame(reader: &mut (impl AsyncBufRead + Unpin)) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    let mut oversized = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok((!bytes.is_empty() || oversized).then_some(bytes));
        }
        let end = available.iter().position(|byte| *byte == b'\n');
        let count = end.map_or(available.len(), |index| index + 1);
        if bytes.len() + count > MAX_FRAME {
            oversized = true;
            bytes.clear();
        } else if !oversized {
            bytes.extend_from_slice(&available[..count]);
        }
        reader.consume(count);
        if end.is_some() {
            // An empty frame is also invalid JSON, so it serves as the oversize marker.
            return Ok(Some(bytes));
        }
    }
}

async fn serve(
    mut reader: impl AsyncBufRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
) -> anyhow::Result<()> {
    let (send, mut receive) = mpsc::channel::<Value>(MAX_CALLS);
    let process_requests = async move {
        let mut phase = Phase::New;
        let mut calls = JoinSet::new();
        while let Some(bytes) = frame(&mut reader).await? {
            while let Some(completed) = calls.try_join_next() {
                completed?;
            }
            let reply = match serde_json::from_slice::<Value>(&bytes) {
                Ok(value) => dispatch(value, &mut phase, &mut calls, &send),
                Err(_) => Some(error(Value::Null, -32700, "Parse error")),
            };
            if let Some(reply) = reply {
                send.send(reply).await?;
            }
        }
        while let Some(completed) = calls.join_next().await {
            completed?;
        }
        anyhow::Ok(())
    };
    let write_responses = async move {
        while let Some(reply) = receive.recv().await {
            writer.write_all(&serde_json::to_vec(&reply)?).await?;
            writer.write_all(b"\n").await?;
            writer.flush().await?;
        }
        anyhow::Ok(())
    };
    tokio::try_join!(process_requests, write_responses)?;
    Ok(())
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

fn host_error(code: &str) -> Value {
    // Only exact, reviewed codes cross this boundary. Host/provider messages
    // can contain credentials, URLs or user input and are always discarded.
    let message = match code {
        "RESET_CARD_BUSY" => "A reset-card operation is already in progress. Wait for it to finish before retrying.",
        "RESET_CARD_PENDING_REDEMPTION" => "A reset-card redemption is pending. Consult local usage history for its original redemptionId and retry that ID.",
        "RESET_CARD_REDEMPTION_ID_CONFLICT" => "This redemptionId belongs to a different redemption. Consult local usage history and use the original matching ID.",
        "RESET_CARD_UNSUPPORTED_ACCOUNT" => "This account does not support reset-card redemption.",
        "RESET_CARD_UNCONFIRMED" => "The redemption outcome is unconfirmed. Retry with the same redemptionId; do not create a new redemption.",
        "account_not_found" => "The saved account was not found. List accounts and use an existing account ID.",
        "switch_busy" => "An account switch is already in progress. Wait for it to finish before retrying.",
        "APP_PATH_NOT_FOUND" => "The client application path is missing. Configure it in the Cockpit desktop app.",
        "APP_PATH_MISSING_AFTER_SWITCH" => "The account changed, but the client application path is missing. Configure the path before starting the client.",
        "invalid_instance_arguments" => "The instance arguments are invalid. Check the tool input schema.",
        "CODEX_SWITCH_BINDING_FAILED" => "The instance account binding changed or could not be saved. Inspect the instance before retrying its launch.",
        "CODEX_START_CANCELLED" => "The Codex instance start was cancelled. Inspect the instance state before retrying.",
        "instance_launch_failed_after_switch" => "The account switch completed, but the instance launch failed. Inspect the instance before starting it again.",
        _ => "Cockpit rejected the operation. Check the desktop app for details.",
    };
    let safe_code =
        if message == "Cockpit rejected the operation. Check the desktop app for details." {
            "operation_failed"
        } else {
            code
        };
    let structured = json!({"error":{"code":safe_code,"message":message}});
    json!({"content":[{"type":"text","text":structured.to_string()}],
        "structuredContent":structured,"isError":true})
}

fn dispatch(
    value: Value,
    phase: &mut Phase,
    calls: &mut JoinSet<()>,
    send: &mpsc::Sender<Value>,
) -> Option<Value> {
    let id = value.get("id").cloned();
    let valid_id = id
        .as_ref()
        .is_none_or(|id| id.is_string() || id.as_i64().is_some() || id.as_u64().is_some());
    let method = value.get("method").and_then(Value::as_str);
    if !value.is_object() || value["jsonrpc"] != "2.0" || !valid_id || method.is_none() {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    let method = method.unwrap();
    let params = value.get("params");
    if params.is_some_and(|params| !params.is_object()) {
        return id.map(|id| error(id, -32602, "Invalid params"));
    }
    // Notifications never execute tools or generate responses.
    let Some(id) = id else {
        if method == "notifications/initialized" && *phase == Phase::Initializing {
            *phase = Phase::Ready;
        }
        return None;
    };
    let params = params.cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "ping" => json!({}),
        "initialize" => {
            if *phase != Phase::New {
                return Some(error(id, -32600, "Already initialized"));
            }
            let Some(version) = params["protocolVersion"].as_str() else {
                return Some(error(id, -32602, "Invalid initialize params"));
            };
            if !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return Some(error(id, -32602, "Invalid initialize params"));
            }
            let version = match version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => version,
                _ => VERSION,
            };
            *phase = Phase::Initializing;
            json!({"protocolVersion":version,"capabilities":{"tools":{}},
                "serverInfo":{"name":"cockpit-tools","version":env!("CARGO_PKG_VERSION")},
                "instructions":"Cockpit desktop must be running. Account switching and API membership tools change the local desktop configuration."})
        }
        _ if *phase != Phase::Ready => {
            return Some(error(id, -32002, "Server not initialized"));
        }
        "tools/list" => {
            if params.get("cursor").is_some() {
                return Some(error(id, -32602, "Invalid cursor"));
            }
            json!({"tools":mcp_tools()})
        }
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "Tool name is required"));
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            if !arguments.is_object() {
                return Some(error(id, -32602, "Tool arguments must be an object"));
            }
            let operation = match mcp_operation(name, arguments) {
                Ok(operation) => operation,
                // Do not echo client arguments or parser diagnostics containing credentials.
                Err(_) => return Some(error(id, -32602, "Unknown tool or invalid arguments")),
            };
            if calls.len() >= MAX_CALLS {
                return Some(error(id, -32000, "Too many active tool calls"));
            }
            let send = send.clone();
            calls.spawn(async move {
                let result = match crate::automation::execute(operation).await {
                Ok(Outcome::Ok { data }) => {
                    let structured = json!({"data":data});
                    json!({"content":[{"type":"text","text":structured.to_string()}],
                        "structuredContent":structured,"isError":false})
                }
                // Host errors can include provider responses. Keep them off the MCP wire.
                Ok(Outcome::Error { code, .. }) => host_error(&code),
                Err(_) => json!({"content":[{"type":"text",
                    "text":"Cockpit desktop automation is unavailable. Open the desktop app and check its automation connection."}],"isError":true}),
                };
                let _ = send
                    .send(json!({"jsonrpc":"2.0","id":id,"result":result}))
                    .await;
            });
            return None;
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
