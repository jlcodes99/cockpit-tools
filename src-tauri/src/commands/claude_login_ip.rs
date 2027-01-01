use crate::modules::codex_proxy_launch_guard::{parse_country, query_trace};
use serde::Serialize;
use std::{net::IpAddr, time::Duration};

const ENDPOINT: &str = "https://claude.ai/cdn-cgi/trace";
const UNAVAILABLE: &str = "CLAUDE_LOGIN_IP_UNAVAILABLE";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginIp {
    ip: IpAddr,
    country: String,
    checked_at: i64,
}

fn parse_login_ip(body: &[u8]) -> Result<LoginIp, String> {
    let text = std::str::from_utf8(body).map_err(|_| UNAVAILABLE)?;
    let mut ips = text.lines().filter_map(|line| line.strip_prefix("ip="));
    let ip = ips.next().and_then(|ip| ip.parse().ok()).ok_or(UNAVAILABLE)?;
    if ips.next().is_some() {
        return Err(UNAVAILABLE.into());
    }
    Ok(LoginIp {
        ip,
        country: parse_country(body).map_err(|_| UNAVAILABLE)?,
        checked_at: chrono::Utc::now().timestamp_millis(),
    })
}

// The login helpers have no bound account proxy. Use the process environment
// and system proxy without loading any saved Claude profile or cookie jar.
fn login_client(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, String> {
    builder
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| UNAVAILABLE.into())
}

#[tauri::command]
pub async fn claude_login_ip() -> Result<LoginIp, String> {
    tokio::time::timeout(Duration::from_secs(9), async {
        let client = tokio::task::spawn_blocking(|| login_client(reqwest::Client::builder()))
            .await
            .map_err(|_| UNAVAILABLE)??;
        let body = query_trace(&client, ENDPOINT).await.map_err(|_| UNAVAILABLE)?;
        parse_login_ip(&body)
    })
    .await
    .map_err(|_| UNAVAILABLE.to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_ip_and_region_from_the_same_trace() {
        for ip in ["192.0.2.1", "2001:db8::1"] {
            let body = format!("h=claude.ai\r\nip={ip}\r\nloc=JP\r\ncolo=NRT\r\n");
            let result = serde_json::to_value(parse_login_ip(body.as_bytes()).unwrap()).unwrap();
            assert_eq!(result["country"], "JP");
            assert_eq!(result["ip"], ip);
            assert!(result["checkedAt"].as_i64().unwrap() > 0);
        }
        for body in [
            "ip=bad\nloc=JP",
            "ip=192.0.2.1\nloc=XX",
            "ip=192.0.2.1\nloc=JP\nloc=US",
            "ip=192.0.2.1\nip=192.0.2.2\nloc=JP",
            "loc=JP",
            "ip=192.0.2.1",
            "<html>login required</html>",
        ] {
            assert_eq!(parse_login_ip(body.as_bytes()).unwrap_err(), UNAVAILABLE);
        }
    }

    #[tokio::test]
    async fn anonymous_probe_does_not_follow_redirects_or_accept_oversized_replies() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let client = login_client(reqwest::Client::builder().no_proxy()).unwrap();
        for (code, body, expected) in [
            ("302 Found", String::new(), false),
            ("200 OK", "a".repeat(16_385), false),
            ("200 OK", "ip=192.0.2.1\nloc=CA".to_string(), true),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/cdn-cgi/trace", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 4096];
                let mut n = 0;
                while !bytes[..n].ends_with(b"\r\n\r\n") {
                    let count = socket.read(&mut bytes[n..]).await.unwrap();
                    assert!(count > 0);
                    n += count;
                }
                let request = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
                assert!(request.starts_with("get /cdn-cgi/trace http/1.1"));
                assert!(!request.contains("authorization:") && !request.contains("cookie:"));
                let response = format!(
                    "HTTP/1.1 {code}\r\nLocation: /other\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                if code == "302 Found" {
                    assert!(tokio::time::timeout(Duration::from_millis(150), listener.accept()).await.is_err());
                }
            });
            let result = query_trace(&client, &url).await;
            server.await.unwrap();
            assert_eq!(result.is_ok(), expected);
            if let Ok(bytes) = result {
                assert_eq!(parse_login_ip(&bytes).unwrap().country, "CA");
            }
        }
    }
}
