//! Shared Codex App Server JSON-RPC over local Unix sockets or SSH stdio.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashSet;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::{tungstenite::Message, WebSocketStream};

pub(crate) async fn request(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    id: &mut u64,
    method: &str,
    params: Value,
) -> Option<Value> {
    *id += 1;
    socket
        .send(Message::Text(
            json!({ "id": *id, "method": method, "params": params })
                .to_string()
                .into(),
        ))
        .await
        .ok()?;
    while let Some(message) = socket.next().await {
        match message.ok()? {
            Message::Text(text) => {
                let reply: Value = serde_json::from_str(&text).ok()?;
                if reply.get("id").and_then(Value::as_u64) == Some(*id) {
                    return reply.get("result").cloned();
                }
            }
            Message::Close(_) => return None,
            _ => {}
        }
    }
    None
}

pub(crate) async fn initialize(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    id: &mut u64,
) -> Option<()> {
    request(
        socket,
        id,
        "initialize",
        json!({
            "clientInfo": {"name": "cockpit-idle-probe", "version": env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi": true}
        }),
    )
    .await?;
    socket
        .send(Message::Text(r#"{"method":"initialized"}"#.into()))
        .await
        .ok()?;
    Some(())
}

#[cfg(unix)]
pub(crate) async fn read_idle_status(
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
) -> Option<bool> {
    let mut id = 0;
    initialize(&mut socket, &mut id).await?;
    check_threads(&mut socket, &mut id).await
}

pub(crate) async fn check_threads(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    id: &mut u64,
) -> Option<bool> {
    let mut cursor = None::<String>;
    let mut visited = HashSet::new();
    loop {
        let page = request(
            socket,
            id,
            "thread/loaded/list",
            json!({ "cursor": cursor, "limit": 100 }),
        )
        .await?;
        for entry in page.get("data")?.as_array()? {
            let thread_id = entry.as_str().filter(|id| !id.is_empty())?;
            let result = request(
                socket,
                id,
                "thread/read",
                json!({ "threadId": thread_id, "includeTurns": false }),
            )
            .await?;
            if result.pointer("/thread/id")?.as_str()? != thread_id {
                return None;
            }
            match result.pointer("/thread/status/type")?.as_str()? {
                "idle" => {}
                "active" => return Some(false),
                _ => return None,
            }
        }
        match page.get("nextCursor") {
            None | Some(Value::Null) => return Some(true),
            Some(Value::String(next)) if !next.is_empty() && visited.insert(next.clone()) => {
                cursor = Some(next.clone());
            }
            _ => return None,
        }
    }
}
