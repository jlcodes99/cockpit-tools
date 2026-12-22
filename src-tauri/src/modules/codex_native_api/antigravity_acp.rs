//! Per-session MCP transport for the official Antigravity ACP process.
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::{contract::ServiceError, workbuddy_delegate_protocol::ToolCatalog};

pub(super) fn is_model(body: &Value) -> bool {
    body["model"]
        .as_str()
        .is_some_and(|model| model.starts_with("antigravity/") || model.contains("/antigravity/"))
}

const SERVER: &str = "cockpit";
pub(super) const MCP_CALL_METHOD: &str = "_cockpit.mcpTool";
const MCP_RPC_PREFIX: &str = "cockpit_mcp_";
const MAX_TOOL_CALLS: usize = 8;
type Dispatch = dyn Fn(Value) -> Result<(), ServiceError> + Send + Sync;

pub(super) struct McpBridge {
    token: String,
    definitions: Box<dyn Fn() -> Vec<Value> + Send + Sync>,
    dispatch: Box<Dispatch>,
    replies: Mutex<HashMap<String, oneshot::Sender<Value>>>,
}

impl McpBridge {
    pub(super) fn new(
        token: String,
        definitions: Box<dyn Fn() -> Vec<Value> + Send + Sync>,
        dispatch: Box<Dispatch>,
    ) -> Arc<Self> {
        Arc::new(Self {
            token,
            definitions,
            dispatch,
            replies: Mutex::new(HashMap::new()),
        })
    }

    pub(super) fn router(self: Arc<Self>) -> Router {
        Router::new()
            .route("/mcp", post(handle_rpc))
            .layer(DefaultBodyLimit::max(1024 * 1024))
            .with_state(self)
    }

    pub(super) fn deliver(&self, frame: &Value) -> bool {
        let Some(id) = frame["id"]
            .as_str()
            .filter(|id| id.starts_with(MCP_RPC_PREFIX))
        else {
            return false;
        };
        if let Some(reply) = self
            .replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
        {
            let _ = reply.send(frame["result"].clone());
        }
        true
    }

    pub(super) fn cancel(&self) {
        self.replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    async fn call(&self, params: &Value) -> Result<Value, &'static str> {
        let tool = params["name"].as_str().ok_or("Missing MCP tool name")?;
        let input = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let id = format!("{MCP_RPC_PREFIX}{}", uuid::Uuid::new_v4().simple());
        let (send, receive) = oneshot::channel();
        {
            let mut replies = self.replies.lock().unwrap_or_else(|e| e.into_inner());
            if replies.len() >= MAX_TOOL_CALLS {
                return Err("Too many pending MCP calls");
            }
            replies.insert(id.clone(), send);
        }
        let _pending = PendingReply {
            bridge: self,
            id: &id,
        };
        (self.dispatch)(json!({"jsonrpc":"2.0","id":id,"method":MCP_CALL_METHOD,
            "params":{"toolId":tool,"input":input}}))
        .map_err(|_| "Codex declined the tool call")?;
        let result = tokio::time::timeout(super::workbuddy_delegate_runtime::TOOL_IDLE, receive)
            .await
            .map_err(|_| "Codex tool result timed out")?
            .map_err(|_| "Codex tool call was cancelled")?;
        if result["status"] == "error" {
            return Ok(json!({"isError":true,"content":[{"type":"text","text":result["error"]["message"]}]}));
        }
        let value = &result["output"];
        if let Some(blocks) = value.as_array() {
            return Ok(json!({"content":blocks}));
        }
        if value.is_object() {
            return Ok(json!({"structuredContent":value,"content":[{"type":"text","text":value.to_string()}]}));
        }
        let text = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        Ok(json!({"content":[{"type":"text","text":text}]}))
    }
}

struct PendingReply<'a> {
    bridge: &'a McpBridge,
    id: &'a str,
}

impl Drop for PendingReply<'_> {
    fn drop(&mut self) {
        self.bridge
            .replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(self.id);
    }
}

async fn handle_rpc(
    State(bridge): State<Arc<McpBridge>>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> Response {
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        != Some(bridge.token.as_str())
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(id) = message.get("id") else {
        return StatusCode::ACCEPTED.into_response();
    };
    let result = match message["method"].as_str() {
        Some("initialize") => Ok(
            json!({"protocolVersion":message["params"]["protocolVersion"],
            "capabilities":{"tools":{}},"serverInfo":{"name":"Cockpit Codex tools","version":"1"}}),
        ),
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({"tools":(bridge.definitions)()})),
        Some("tools/call") => bridge.call(&message["params"]).await,
        _ => Err("Unknown MCP method"),
    };
    Json(match result {
        Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
        Err(message) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":message}}),
    })
    .into_response()
}

pub(super) fn model_config(value: &Value) -> Option<&Value> {
    value["configOptions"]
        .as_array()?
        .iter()
        .find(|option| option["id"] == "model" || option["category"] == "model")
}

pub(super) fn thinking_config(value: &Value) -> Option<&Value> {
    value["configOptions"]
        .as_array()?
        .iter()
        .find(|option| option["category"] == "thought_level" || option["id"] == "thought_level")
}

pub(super) fn current_model(value: &Value) -> Option<&str> {
    model_config(value)
        .and_then(|option| option["currentValue"].as_str())
        .or_else(|| value["models"]["currentModelId"].as_str())
}

pub(super) fn observed_identity(root: &Path, email: &str, started: std::time::SystemTime) -> bool {
    let Ok(files) = std::fs::read_dir(root.join("antigravity-acp/log")) else {
        return false;
    };
    let mut matched = false;
    for entry in files.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("acp-") || !name.ends_with(".log") {
            continue;
        }
        let Ok(file) = std::fs::File::open(entry.path()) else {
            continue;
        };
        if !file
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| time >= started)
        {
            continue;
        }
        let mut contents = Vec::new();
        use std::io::Read;
        if file.take(128 * 1024).read_to_end(&mut contents).is_err() {
            continue;
        }
        if let Some(identity) =
            crate::modules::t3code_provider_bindings::antigravity_identity::parse_identity(
                &String::from_utf8_lossy(&contents),
            )
        {
            if !identity.email.eq_ignore_ascii_case(email) || identity.uses_keyring {
                return false;
            }
            matched |= identity.uses_file_storage;
        }
    }
    matched
}

pub(super) fn prompt_media(
    items: &[Value],
    images: bool,
    embedded: bool,
) -> Result<Vec<Value>, ServiceError> {
    let mut blocks = Vec::new();
    for part in items
        .iter()
        .filter(|item| item["role"] == "user")
        .flat_map(|item| item["content"].as_array().into_iter().flatten())
    {
        match part["type"].as_str() {
            Some("input_image") if images => {
                let (mime, data) = inline_data(part["image_url"].as_str())?;
                if !mime.starts_with("image/") {
                    return Err(invalid_media());
                }
                blocks.push(json!({"type":"image","mimeType":mime,"data":data}));
            }
            Some("input_file") if embedded => {
                let (mime, data) = inline_data(part["file_data"].as_str())?;
                // Display-only URI. The file bytes come from the client, never a gateway file read.
                let name = part["filename"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .unwrap_or("attachment");
                let uri = format!("attachment://codex/{}", urlencoding::encode(name));
                blocks.push(
                    json!({"type":"resource","resource":{"uri":uri,"mimeType":mime,"blob":data}}),
                );
            }
            Some("input_image" | "input_file") => {
                return Err(ServiceError::new(
                    400,
                    "antigravity_acp_media_unavailable",
                    "This ACP session does not support the supplied attachment",
                ))
            }
            _ => {}
        }
    }
    Ok(blocks)
}

pub(super) fn inline_data(url: Option<&str>) -> Result<(&str, &str), ServiceError> {
    use base64::Engine;
    let (mime, data) = url
        .and_then(|url| url.strip_prefix("data:"))
        .and_then(|url| url.split_once(";base64,"))
        .ok_or_else(invalid_media)?;
    if mime.is_empty()
        || data.is_empty()
        || !mime
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/+.-".contains(&byte))
        || base64::engine::general_purpose::STANDARD
            .decode(data)
            .is_err()
    {
        return Err(invalid_media());
    }
    Ok((mime, data))
}

fn invalid_media() -> ServiceError {
    ServiceError::new(
        400,
        "antigravity_acp_media_invalid",
        "Send attachments as inline base64 data with their media type",
    )
}

pub(super) fn valid_permission(catalog: &ToolCatalog, discovered: &ToolCatalog, params: &Value) -> bool {
    let call = &params["toolCall"];
    let Some(name) = call["title"]
        .as_str()
        .and_then(|title| title.strip_prefix("Run mcp_cockpit_"))
    else {
        return false;
    };
    call["kind"] == "other" && catalog.catalog_for(discovered, name).valid_mcp_permission(name, &call["rawInput"])
}

pub(super) fn write_mcp_profile(
    root: &Path,
    token: &str,
    endpoint: std::net::SocketAddr,
    definitions: &[Value],
) -> Result<(), String> {
    use crate::modules::atomic_write::write_secret_string_atomic;
    let settings_path = root.join("antigravity-acp/settings.json");
    let mut settings: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    // A reused profile may have allowed host access on a previous build.
    // Codex is now the executor even if the client grants full access.
    settings["allowNonWorkspaceAccess"] = json!(false);
    settings["toolPermission"] = json!("strict");
    // Previous profiles denied native operations before they could be
    // translated. Keep strict ACP approval, remove only our old deny list.
    if settings.pointer("/permissions/deny") == Some(&json!([
        "command(*)","read_file(*)","write_file(*)","read_url(*)","execute_url(*)"
    ])) {
        settings["permissions"].as_object_mut().unwrap().remove("deny");
    }
    write_secret_string_atomic(&settings_path, &settings.to_string())?;
    if definitions.is_empty() {
        return Ok(());
    }
    let config = root.join("config");
    std::fs::create_dir_all(&config).map_err(|e| e.to_string())?;
    let tools = definitions
        .iter()
        .filter_map(|definition| {
            Some((
                definition["name"].as_str()?.to_owned(),
                json!({"eager":true,"background":"off"}),
            ))
        })
        .collect::<serde_json::Map<_, _>>();
    let config_value = json!({"mcpServers":{(SERVER):{"serverUrl":format!("http://{endpoint}/mcp"),
        "headers":{"Authorization":format!("Bearer {token}")},
        "timeoutSeconds":super::workbuddy_delegate_runtime::TOOL_IDLE.as_secs() + 15,"tools":tools}}});
    write_secret_string_atomic(&config.join("mcp_config.json"), &config_value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_acp_maps_only_inline_attachments_for_supported_session_types() {
        let items = [json!({"role":"user","content":[
            {"type":"input_image","image_url":"data:image/png;base64,aGk="},
            {"type":"input_file","filename":"notes.txt","file_data":"data:text/plain;base64,aGk="},
        ]})];
        let result = prompt_media(&items, true, true).unwrap();
        assert_eq!(result[0]["type"], "image");
        assert_eq!(result[1]["resource"]["blob"], "aGk=");
        assert!(prompt_media(&items, false, true).is_err());

        let remote = [json!({"role":"user","content":[
            {"type":"input_image","image_url":"https://example.invalid/file.png"},
        ]})];
        assert_eq!(
            prompt_media(&remote, true, true).unwrap_err().code,
            "antigravity_acp_media_invalid"
        );
    }

    #[tokio::test]
    async fn antigravity_acp_mcp_result_resolves_only_the_originating_request() {
        let (published, mut calls) = tokio::sync::mpsc::unbounded_channel();
        let bridge = McpBridge::new(
            "fixture-token".into(),
            Box::new(Vec::new),
            Box::new(move |frame| {
                published.send(frame).unwrap();
                Ok(())
            }),
        );
        let run = |name: &'static str| {
            let bridge = bridge.clone();
            tokio::spawn(async move { bridge.call(&json!({"name":name,"arguments":{}})).await })
        };
        let first = run("first");
        let first_call = calls.recv().await.unwrap();
        let second = run("second");
        let second_call = calls.recv().await.unwrap();
        assert_ne!(first_call["id"], second_call["id"]);
        assert!(
            bridge.deliver(&json!({"id":second_call["id"],"result":{"output":"second-result"}}))
        );
        assert_eq!(
            second.await.unwrap().unwrap()["content"][0]["text"],
            "second-result"
        );
        assert!(!first.is_finished());
        bridge.cancel();
        assert_eq!(
            first.await.unwrap().unwrap_err(),
            "Codex tool call was cancelled"
        );
    }

    #[test]
    fn antigravity_acp_permission_is_limited_to_the_advertised_tool_and_schema() {
        let tools = json!([{"type":"function","name":"exec_command","description":"Run a command with Codex",
            "parameters":{"type":"object","properties":{"cmd":{"type":"string"}},
                "required":["cmd"],"additionalProperties":false}}]);
        let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
        let alias = catalog.mcp_definitions()[0]["name"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut request = json!({"toolCall":{"kind":"other","title":format!("Run mcp_cockpit_{alias}"),
            "rawInput":{"cmd":"printf proof","toolSummary":"Print the test marker"}}});
        assert!(valid_permission(&catalog, &ToolCatalog::default(), &request));
        request["toolCall"]["kind"] = json!("execute");
        assert!(!valid_permission(&catalog, &ToolCatalog::default(), &request));
        request["toolCall"]["kind"] = json!("other");
        request["toolCall"]["rawInput"]["cmd"] = json!(17);
        assert!(!valid_permission(&catalog, &ToolCatalog::default(), &request));
    }
}

pub(super) const INDIVIDUAL_QUOTA: &str =
    "⚠ Individual quota reached. Please upgrade your subscription to increase your limits. Resets in ";

pub(super) const MISSING_MODEL: &str =
    "agent executor error: generating and executing: unknown model key MODEL_PLACEHOLDER_M";

pub(super) fn terminal_notice(text: &str) -> Option<ServiceError> {
    let text = text.trim();
    if let Some(id) = text.strip_prefix(MISSING_MODEL).and_then(|s| s.strip_suffix(": model not found")) {
        if !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()) {
            return Some(ServiceError::new(502, "antigravity_model_not_found", text));
        }
    }
    quota_notice(text)
}

pub(super) fn quota_notice(text: &str) -> Option<ServiceError> {
    static RESET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(||
        regex::Regex::new(r"^(?:(\d+)d)?(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?\.$").unwrap());
    let duration = text.trim().strip_prefix(INDIVIDUAL_QUOTA)?;
    let caps = RESET.captures(duration)?;
    let mut seconds = 0u64;
    for (index, unit) in [86400, 3600, 60, 1].into_iter().enumerate() {
        if let Some(n) = caps.get(index + 1) {
            seconds = seconds.checked_add(n.as_str().parse::<u64>().ok()?.checked_mul(unit)?)?;
        }
    }
    if duration == "." { return None; }
    Some(ServiceError::new(429, "antigravity_resource_exhausted", text.trim())
        .with_retry_after(Some(Duration::from_secs(seconds))))
}

pub(super) fn upstream_error(status: u16) -> ServiceError {
    match status {
        401 => ServiceError::new(401, "acp_authentication_failed", "Antigravity authorization expired"),
        429 => ServiceError::new(
            429,
            "antigravity_resource_exhausted",
            "Antigravity upstream returned HTTP 429 RESOURCE_EXHAUSTED",
        ),
        403 => ServiceError::new(
            403,
            "antigravity_permission_denied",
            "Antigravity upstream returned HTTP 403 PERMISSION_DENIED",
        ),
        _ => ServiceError::new(
            502,
            "antigravity_upstream_failed",
            "Antigravity upstream request failed",
        ),
    }
}

fn status_in_text(message: &str) -> Option<u16> {
    if message.contains("HTTP 429")
        && (message.contains("RESOURCE_EXHAUSTED") || message.contains("ResourceExhausted"))
    {
        Some(429)
    } else if message.contains("HTTP 403")
        && (message.contains("PERMISSION_DENIED") || message.contains("PermissionDenied"))
    {
        Some(403)
    } else {
        None
    }
}

pub(super) fn rpc_upstream_status(error: &Value) -> Option<u16> {
    let data = error.get("data");
    let status = data
        .and_then(|data| {
            data["status"]
                .as_u64()
                .or_else(|| data["statusCode"].as_u64())
        })
        .or_else(|| error["code"].as_u64());
    match status {
        Some(401) => Some(401),
        Some(429) => Some(429),
        Some(403) => Some(403),
        _ => error["message"].as_str().and_then(status_in_text),
    }
}

// agy can retry the transport without emitting a JSON-RPC error before the
// Cockpit deadline. Read only the bounded tail from this actor's worker logs.
pub(super) fn recent_upstream_status(root: &Path, elapsed: Duration) -> Option<u16> {
    use chrono::{Datelike, Local, NaiveDateTime};
    use std::io::{Read, Seek, SeekFrom};
    let now = Local::now();
    let since = now.naive_local() - chrono::TimeDelta::from_std(elapsed).ok()?;
    let mut latest = None;
    for entry in std::fs::read_dir(root.join("antigravity-acp/log"))
        .ok()?
        .flatten()
        .take(32)
    {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("acp-worker-") || !name.ends_with(".log") {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(entry.path()) else {
            continue;
        };
        let Ok(meta) = file.metadata() else {
            continue;
        };
        if file
            .seek(SeekFrom::Start(meta.len().saturating_sub(128 * 1024)))
            .is_err()
        {
            continue;
        }
        let mut bytes = Vec::new();
        if file.take(128 * 1024).read_to_end(&mut bytes).is_err() {
            continue;
        }
        let log = String::from_utf8_lossy(&bytes);
        for line in log.lines().filter(|line| line.contains("] Run: attempt ")) {
            let Some(stamp) = line.get(1..20) else {
                continue;
            };
            let Ok(time) = NaiveDateTime::parse_from_str(
                &format!("{}{stamp}", now.year()),
                "%Y%m%d %H:%M:%S%.f",
            ) else {
                continue;
            };
            if time >= since && latest.is_none_or(|(old, _)| time >= old) {
                latest = Some((time, status_in_text(line)));
            }
        }
    }
    latest.and_then(|(_, status)| status)
}

#[cfg(test)]
mod upstream_status_tests {
    use super::*;

    #[test]
    fn antigravity_recovers_only_current_worker_rate_limit() {
        use chrono::Local;
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("antigravity-acp/log");
        std::fs::create_dir_all(&logs).unwrap();
        let timestamp = (Local::now() - chrono::TimeDelta::seconds(70)).format("%m%d %H:%M:%S%.6f");
        let path = logs.join("acp-worker-fixture.log");
        std::fs::write(&path, format!("I{timestamp} 10 run.go:308] Run: attempt 1 failed (transport error (ResourceExhausted, HTTP 429): RESOURCE_EXHAUSTED), retrying in 4s\n")).unwrap();
        assert_eq!(
            recent_upstream_status(temp.path(), Duration::from_secs(2)),
            None
        );
        let status = recent_upstream_status(temp.path(), Duration::from_secs(120)).unwrap();
        let error = upstream_error(status);
        assert_eq!(error.status, 429);
        assert_eq!(error.code, "antigravity_resource_exhausted");
    }
}
