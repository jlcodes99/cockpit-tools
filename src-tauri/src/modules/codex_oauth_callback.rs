//! The loopback listener and the manual fallback accept the same callback.
//! A receipt only means Cockpit received a code. Account verification and
//! saving happen later, in the desktop's completion step.
use super::{now_timestamp, persist_state_to_disk, OAuthState, OAUTH_SESSION_MISSING, OAUTH_STATE};
use crate::modules::codex_device_restrictions;
use tiny_http::{Header, Method, Request, Response};

const PATH: &str = "/auth/callback";
const RECEIPT: &str = r#"<!doctype html>
<html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Cockpit · 已收到登录回调</title>
<style>
body { color-scheme: light dark; font: 1rem/1.6 system-ui, sans-serif; margin: 0;
       min-height: 100vh; display: grid; place-items: center; text-align: center; }
main { padding: 2rem; } h1 { font-size: 1.5rem; }
</style>
<main><h1>已收到登录回调</h1><p>请返回 Cockpit 查看登录结果。你可以关闭此页面。</p></main>
</html>"#;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    Invalid,
    Expired,
    Replaced,
    AlreadyReceived,
    DeviceLimit,
}

impl Rejection {
    pub(super) fn message(&self) -> String {
        match self {
            Self::Invalid => "回调链接无效，请使用本次登录的完整回调链接".into(),
            Self::Expired => {
                "CODEX_OAUTH_RESTART_REQUIRED: OAuth 登录已超时，请重新发起授权".into()
            }
            Self::Replaced => OAUTH_SESSION_MISSING.into(),
            Self::AlreadyReceived => "本次登录已收到回调，请返回 Cockpit 查看结果".into(),
            Self::DeviceLimit => codex_device_restrictions::paused_message(),
        }
    }
}

fn loopback(host: &str, port: u16) -> bool {
    host.eq_ignore_ascii_case(&format!("localhost:{port}")) || host == format!("127.0.0.1:{port}")
}

fn query_for(input: &str, port: u16) -> Result<&str, Rejection> {
    let input = input.trim();
    if input.is_empty() || input.contains('#') || input.chars().any(char::is_control) {
        return Err(Rejection::Invalid);
    }
    // Match the literal path before URL normalization. A pasted query may omit
    // the origin and path, but a complete URL must target this listener.
    match input.split_once('?') {
        Some(("" | PATH, query)) => Ok(query),
        Some((base, query)) => {
            let host = base
                .strip_prefix("http://")
                .and_then(|s| s.strip_suffix(PATH))
                .filter(|host| loopback(host, port));
            host.map(|_| query).ok_or(Rejection::Invalid)
        }
        None if !input.starts_with('/') && !input.contains("://") => Ok(input),
        _ => Err(Rejection::Invalid),
    }
}

fn accept(
    current: &mut OAuthState,
    login_id: &str,
    listener: Option<(&str, u16)>,
    input: &str,
    now: i64,
) -> Result<(), Rejection> {
    if current.login_id != login_id
        || current.device_auth_id.is_some()
        || listener.is_some_and(|(state, port)| current.state != state || current.port != port)
    {
        return Err(Rejection::Replaced);
    }
    if current.expires_at <= now {
        return Err(Rejection::Expired);
    }
    let query = query_for(input, current.port)?;
    let (mut state, mut code, mut error, mut description) = (None, None, None, None);
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let field = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            "error_description" => &mut description,
            _ => continue,
        };
        if field.replace(value).is_some() {
            return Err(Rejection::Invalid);
        }
    }
    if current.state.is_empty() || state.as_deref() != Some(current.state.as_str()) {
        return Err(Rejection::Invalid);
    }
    if error.is_some() || description.is_some() {
        if current.code.is_none()
            && code.is_none()
            && description
                .as_deref()
                .is_some_and(codex_device_restrictions::explicit_message)
        {
            return Err(Rejection::DeviceLimit);
        }
        return Err(Rejection::Invalid);
    }
    let code = code
        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(Rejection::Invalid)?;
    if let Some(previous) = &current.code {
        return Err(if previous == code.as_ref() {
            Rejection::AlreadyReceived
        } else {
            Rejection::Invalid
        });
    }
    current.code = Some(code.into_owned());
    Ok(())
}

pub(super) fn receive(
    login_id: &str,
    listener: Option<(&str, u16)>,
    input: &str,
) -> Result<(), Rejection> {
    let mut guard = OAUTH_STATE.lock().unwrap();
    let current = guard.as_mut().ok_or(Rejection::Replaced)?;
    accept(current, login_id, listener, input, now_timestamp())?;
    persist_state_to_disk(Some(current));
    Ok(())
}

pub(super) fn handle_request(
    request: Request,
    port: u16,
    receive: impl FnOnce(&str) -> Result<(), Rejection>,
) -> Result<(), Rejection> {
    let mut hosts = request.headers().iter().filter(|h| h.field.equiv("Host"));
    let local = hosts
        .next()
        .is_some_and(|h| loopback(h.value.as_str(), port))
        && hosts.next().is_none();
    let target = request.url();
    let result =
        if request.method() == &Method::Get && local && target.split('?').next() == Some(PATH) {
            receive(target)
        } else {
            Err(Rejection::Invalid)
        };
    let (status, body) = match &result {
        Ok(()) => (200, RECEIPT.to_owned()),
        Err(reason) => (
            match reason {
                Rejection::DeviceLimit => 403,
                Rejection::Replaced | Rejection::Expired => 410,
                Rejection::AlreadyReceived => 409,
                Rejection::Invalid => 400,
            },
            reason.message(),
        ),
    };
    let content_type = if result.is_ok() {
        "text/html; charset=utf-8"
    } else {
        "text/plain; charset=utf-8"
    };
    let response = Response::from_string(body)
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", content_type).unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
        .with_header(Header::from_bytes("Referrer-Policy", "no-referrer").unwrap());
    let _ = request.respond(response);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    fn pending(port: u16) -> OAuthState {
        serde_json::from_value(serde_json::json!({
            "login_id": "selected", "auth_url": "https://example.invalid",
            "redirect_uri": format!("http://localhost:{port}/auth/callback"),
            "code_verifier": "unused", "state": "local", "port": port, "expires_at": 101,
        }))
        .unwrap()
    }

    #[test]
    fn manual_callback_requires_an_unambiguous_local_destination() {
        for prefix in [
            "",
            "?",
            "/auth/callback?",
            "http://localhost:1457/auth/callback?",
            "http://127.0.0.1:1457/auth/callback?",
        ] {
            let mut login = pending(1457);
            let input = format!("{prefix}extra=ok&state=local&code=a%2Bb%3Dc");
            accept(&mut login, "selected", None, &input, 100).unwrap();
            assert_eq!(login.code.as_deref(), Some("a+b=c"));
            assert_eq!(
                accept(&mut login, "selected", None, &input, 100),
                Err(Rejection::AlreadyReceived)
            );
            assert!(accept(&mut login, "selected", None, "state=local&code=new", 100).is_err());
            assert_eq!(login.code.as_deref(), Some("a+b=c"));
        }
        for input in [
            "https://example.invalid/auth/callback?code=x&state=local",
            "http://localhost:1455/auth/callback?code=x&state=local",
            "http://name@localhost:1457/auth/callback?code=x&state=local",
            "http://localhost:1457/a/../auth/callback?code=x&state=local",
            "/auth/callback-extra?code=x&state=local",
            "/auth/callback?code=x&state=local#fragment",
            "code=x&state=local&%73tate=local",
            "code=x&code=y&state=local",
            "code=x&error=denied&state=local",
            "code=&state=local",
            "code=%20&state=local",
            "state=local",
            "code=x",
            "code=x&state=other",
            "code=x&state=local&error_description=bad",
        ] {
            let mut login = pending(1457);
            assert_eq!(
                accept(&mut login, "selected", None, input, 100),
                Err(Rejection::Invalid)
            );
            assert!(login.code.is_none());
        }
    }

    #[test]
    fn expired_replaced_and_device_logins_cannot_receive_a_browser_code() {
        let mut login = pending(1455);
        let input = "state=local&code=test";
        for (id, listener, now) in [
            ("selected", None, 101),
            ("previous", None, 100),
            ("selected", Some(("old", 1455)), 100),
            ("selected", Some(("local", 1457)), 100),
        ] {
            assert!(accept(&mut login, id, listener, input, now).is_err());
            assert!(login.code.is_none());
        }
        let limit = "error=denied&error_description=Device+limit+reached";
        for (state, expected) in [
            ("other", Rejection::Invalid),
            ("local", Rejection::DeviceLimit),
        ] {
            assert_eq!(
                accept(
                    &mut login,
                    "selected",
                    None,
                    &format!("{limit}&state={state}"),
                    100
                ),
                Err(expected)
            );
        }
        login.device_auth_id = Some("device".into());
        assert_eq!(
            accept(&mut login, "selected", None, input, 100),
            Err(Rejection::Replaced)
        );
        assert!(login.code.is_none());
    }

    #[test]
    fn loopback_receipt_is_sent_only_for_the_first_valid_callback() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let port = addr.port();
        let server = tiny_http::Server::from_listener(listener, None).unwrap();
        let mut login = pending(port);
        let timeout = Duration::from_secs(5);
        let good = format!("localhost:{port}");
        let path = "/auth/callback?code=fixture-code&state=local";
        for (method, host, target, status) in [
            ("POST", good.as_str(), path, 400),
            ("GET", "other.invalid", path, 400),
            ("GET", &good, "/auth/callback2?code=x&state=local", 400),
            ("GET", &good, "/auth/callback?code=x&state=other", 400),
            ("GET", &good, path, 200),
            ("GET", &good, path, 409),
            ("GET", &good, "/auth/callback?code=other&state=local", 400),
        ] {
            let mut client = TcpStream::connect_timeout(&addr, timeout).unwrap();
            client.set_read_timeout(Some(timeout)).unwrap();
            write!(client, "{method} {target} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            let request = server
                .recv_timeout(timeout)
                .unwrap()
                .expect("missing request");
            let result = handle_request(request, port, |url| {
                accept(&mut login, "selected", Some(("local", port)), url, 100)
            });
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")));
            assert_eq!(result.is_ok(), status == 200);
            assert_eq!(response.contains("已收到登录回调"), status == 200);
            assert!(response.to_lowercase().contains("cache-control: no-store"));
            assert!(response
                .to_lowercase()
                .contains("referrer-policy: no-referrer"));
            assert!(!response.contains("授权成功") && !response.contains("fixture-code"));
        }
        assert_eq!(login.code.as_deref(), Some("fixture-code"));
    }
}
