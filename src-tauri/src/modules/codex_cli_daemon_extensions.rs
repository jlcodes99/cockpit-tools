//! Talk to an existing profile-scoped control socket. Never start or restart a daemon.
use crate::modules::client_extensions::reload::{ReloadKind, ReloadState};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::{client, Message, WebSocket};

const IO_TIMEOUT: Duration = Duration::from_secs(3);

fn connection_error(error: std::io::Error) -> ReloadState {
    use std::io::ErrorKind;
    // An exited CLI can leave its socket behind. Windows reports WSAECONNREFUSED.
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => ReloadState::Absent,
        _ => ReloadState::Failed,
    }
}

#[cfg(unix)]
async fn connect(home: &Path) -> Result<std::os::unix::net::UnixStream, ReloadState> {
    let stream = super::connect_control_socket(home)
        .await
        .map_err(connection_error)?;
    stream.into_std().map_err(|_| ReloadState::Failed)
}

#[cfg(windows)]
async fn connect(home: &Path) -> Result<socket2::Socket, ReloadState> {
    let path = super::windows_control_socket_path(home)
        .await
        .map_err(connection_error)?;
    if !tokio::fs::try_exists(&path)
        .await
        .map_err(connection_error)?
    {
        return Err(ReloadState::Absent);
    }
    tauri::async_runtime::spawn_blocking(move || super::connect_windows_control_socket(&path))
        .await
        .map_err(|_| ReloadState::Failed)?
        .map_err(connection_error)
}

pub(crate) async fn reload_extensions(home: &Path, kind: ReloadKind) -> ReloadState {
    let socket = match connect(home).await {
        Ok(socket) => socket,
        Err(state) => return state,
    };
    let home = home.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        if socket.set_nonblocking(false).is_err()
            || socket.set_read_timeout(Some(IO_TIMEOUT)).is_err()
            || socket.set_write_timeout(Some(IO_TIMEOUT)).is_err()
        {
            return ReloadState::Failed;
        }
        exchange(socket, &home, kind).map_or_else(|state| state, |()| ReloadState::Accepted)
    })
    .await
    .unwrap_or(ReloadState::Failed)
}

fn exchange<S: Read + Write>(io: S, home: &Path, kind: ReloadKind) -> Result<(), ReloadState> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (mut socket, _) = client("ws://localhost/rpc", io).map_err(|_| ReloadState::Failed)?;
    let reply = request(
        &mut socket,
        deadline,
        1,
        json!({
            "method": "initialize", "params": {
                "clientInfo":{"name":"cockpit-tools","version":env!("CARGO_PKG_VERSION")},
                "capabilities":null
            }
        }),
    )?;
    // Codex can place a symlink at the control socket for long profile paths.
    // Validate the home returned by the peer before sending a mutating request.
    let peer = reply["codexHome"]
        .as_str()
        .ok_or(ReloadState::Unavailable)?;
    if Path::new(peer) != home
        && !std::fs::canonicalize(peer)
            .is_ok_and(|p| std::fs::canonicalize(home).is_ok_and(|h| p == h))
    {
        return Err(ReloadState::Failed);
    }
    socket
        .send(Message::Text(r#"{"method":"initialized"}"#.into()))
        .map_err(|_| ReloadState::Failed)?;
    let result = request(&mut socket, deadline, 2, kind.request())?;
    let _ = socket.close(None);
    if kind.accepted(&result) {
        Ok(())
    } else {
        Err(ReloadState::Failed)
    }
}

fn request<S: Read + Write>(
    socket: &mut WebSocket<S>,
    deadline: Instant,
    id: u64,
    mut request: Value,
) -> Result<Value, ReloadState> {
    request["id"] = id.into();
    socket
        .send(Message::Text(request.to_string().into()))
        .map_err(|_| ReloadState::Failed)?;
    while Instant::now() < deadline {
        let Message::Text(text) = socket.read().map_err(|_| ReloadState::Failed)? else {
            continue;
        };
        let mut reply: Value = serde_json::from_str(&text).map_err(|_| ReloadState::Failed)?;
        if reply["id"].as_u64() != Some(id) || reply.get("method").is_some() {
            continue;
        }
        if reply["error"]["code"].as_i64() == Some(-32601) {
            return Err(ReloadState::Unavailable);
        }
        if !reply["error"].is_null() {
            return Err(ReloadState::Failed);
        }
        return Ok(reply["result"].take());
    }
    Err(ReloadState::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use tokio_tungstenite::tungstenite::accept;

    fn daemon_exchange(
        profile: &str,
        should_reload: bool,
        reply: Value,
    ) -> Result<(), ReloadState> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let profile = profile.to_owned();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
            let mut ws = accept(stream).unwrap();
            let init = ws.read().unwrap();
            assert!(init.to_text().unwrap().contains("initialize"));
            ws.send(Message::Text(
                json!({"id":1, "result":{"codexHome":profile}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
            if !should_reload {
                assert!(ws.read().is_err());
                return;
            }
            assert!(ws
                .read()
                .unwrap()
                .to_text()
                .unwrap()
                .contains("initialized"));
            let command: Value =
                serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(command, json!({"id":2,"method":"config/mcpServer/reload"}));
            ws.send(Message::Text(
                json!({"id":42,"result":{}}).to_string().into(),
            ))
            .unwrap();
            ws.send(Message::Text(reply.to_string().into())).unwrap();
        });
        let stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        let result = exchange(stream, Path::new("selected-profile"), ReloadKind::Mcp);
        server.join().unwrap();
        result
    }

    #[test]
    fn control_socket_requires_matching_profile_and_matching_rpc_reply() {
        assert_eq!(
            daemon_exchange("another-profile", false, json!({})),
            Err(ReloadState::Failed)
        );
        assert_eq!(
            daemon_exchange(
                "selected-profile",
                true,
                json!({"id":2,"error":{"code":-32601}})
            ),
            Err(ReloadState::Unavailable)
        );
        assert_eq!(
            daemon_exchange("selected-profile", true, json!({"id":2,"result":{}})),
            Ok(())
        );
    }

    #[tokio::test]
    async fn closed_control_socket_is_absent_and_left_untouched() {
        // The per-user macOS temp path plus the control socket can exceed sun_path.
        #[cfg(unix)]
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        #[cfg(windows)]
        let dir = tempfile::tempdir().unwrap();
        let control = dir.path().join("app-server-control");
        std::fs::create_dir(&control).unwrap();
        let socket = control.join("app-server-control.sock");
        #[cfg(unix)]
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        #[cfg(windows)]
        {
            use socket2::{Domain, SockAddr, Socket, Type};
            let listener = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
            listener.bind(&SockAddr::unix(&socket).unwrap()).unwrap();
            listener.listen(1).unwrap();
        }
        assert!(socket.exists());
        assert_eq!(
            reload_extensions(dir.path(), ReloadKind::Skills).await,
            ReloadState::Absent
        );
        assert!(socket.exists());
    }

    #[test]
    fn control_socket_errors_do_not_hide_access_or_timeout_failures() {
        use std::io::ErrorKind;
        for kind in [ErrorKind::PermissionDenied, ErrorKind::TimedOut] {
            assert_eq!(connection_error(kind.into()), ReloadState::Failed);
        }
    }

    #[tokio::test]
    async fn missing_profile_socket_never_starts_a_new_server() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            reload_extensions(dir.path(), ReloadKind::Skills).await,
            ReloadState::Absent
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
