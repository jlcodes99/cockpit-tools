use std::net::SocketAddr;
use tokio::net::TcpStream;

/// Allow non-browser local clients (no Origin header) and trusted desktop/IDE
/// webview origins while rejecting arbitrary browser origins (CSWSH defense).
pub(super) fn is_allowed_ws_origin(origin: &str) -> bool {
    let normalized = origin.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost" => true,
        _ => {
            let Some((scheme, authority)) = normalized.split_once("://") else {
                return false;
            };
            matches!(scheme, "vscode-webview" | "vscode-file")
                && !authority.is_empty()
                && authority
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        }
    }
}

pub(super) async fn accept_ws_with_origin_check(
    stream: TcpStream,
    addr: SocketAddr,
) -> Result<tokio_tungstenite::WebSocketStream<TcpStream>, tokio_tungstenite::tungstenite::Error> {
    tokio_tungstenite::accept_hdr_async(
        stream,
        |req: &tokio_tungstenite::tungstenite::handshake::server::Request,
         resp: tokio_tungstenite::tungstenite::handshake::server::Response| {
            let mut origins = req.headers().get_all("origin").iter();
            if let Some(origin) = origins.next() {
                if origins.next().is_some() || !origin.to_str().is_ok_and(is_allowed_ws_origin) {
                    crate::modules::logger::log_warn(&format!(
                        "[WS] 拒绝非可信 Origin 握手 {}",
                        addr
                    ));
                    let err = tokio_tungstenite::tungstenite::http::Response::builder()
                        .status(403)
                        .body(Some("Forbidden origin".to_string()))
                        .unwrap();
                    return Err(err);
                }
            }
            Ok(resp)
        },
    )
    .await
}

#[cfg(test)]
#[test]
fn tauri_desktop_origins_are_consistent_on_both_platforms() {
    for origin in [
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ] {
        assert!(is_allowed_ws_origin(origin));
    }
    for origin in [
        "null",
        "https://tauri.localhost.example.invalid",
        "vscode-file://",
    ] {
        assert!(!is_allowed_ws_origin(origin));
    }
}
