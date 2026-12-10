use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const TOKEN: &str = "cockpit-test-only-access-token-1234567890";
const CODEX_PROFILE: &str = "codex user's $profile";

struct TestServer {
    child: Child,
    port: u16,
    _profile: tempfile::TempDir,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl TestServer {
    fn start() -> Self {
        let profile = tempfile::Builder::new()
            .prefix("cockpit user's ")
            .tempdir()
            .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_cockpit-cli"))
            .args(["serve", "--port", "0"])
            .env("COCKPIT_WEB_TOKEN", TOKEN)
            .env("COCKPIT_TOOLS_DATA_DIR", profile.path())
            .env("CODEX_HOME", profile.path().join(CODEX_PROFILE))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stderr = BufReader::new(child.stderr.take().unwrap());
        let mut address = String::new();
        stderr.read_line(&mut address).unwrap();
        let port = address
            .trim()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .expect("server startup address");
        // Keep draining logs so the child cannot block on a full stderr pipe.
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        });
        Self {
            child,
            port,
            _profile: profile,
        }
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            request.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        for (key, value) in headers {
            request.push_str(&format!("{key}: {value}\r\n"));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        stream.write_all(body.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.into(), body.into())
    }

    fn api(&self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let auth = format!("Bearer {TOKEN}");
        let (status, _, body) = self.request(
            method,
            path,
            &[
                ("Authorization", &auth),
                ("Content-Type", "application/json"),
            ],
            body,
        );
        (status, serde_json::from_str(&body).unwrap())
    }
}

#[test]
fn serves_embedded_assets_and_enforces_http_boundaries() {
    let server = TestServer::start();
    for path in ["/", "/app.js", "/style.css"] {
        let (status, headers, body) = server.request("GET", path, &[], "");
        assert_eq!(status, 200, "{path}");
        assert!(headers.to_lowercase().contains("content-security-policy:"));
        assert!(!body.is_empty());
        assert!(!body.contains(TOKEN));
    }
    assert_eq!(server.request("GET", "/api/accounts/codex", &[], "").0, 401);
    assert_eq!(
        server
            .request(
                "GET",
                "/api/accounts/codex",
                &[("Authorization", "Bearer incorrect")],
                ""
            )
            .0,
        401
    );
    assert_eq!(
        server
            .request("GET", "/", &[("Host", "attacker.example")], "")
            .0,
        403
    );
    assert_eq!(
        server
            .request("GET", "/", &[("Origin", "https://attacker.example")], "")
            .0,
        403
    );
    assert_eq!(server.request("GET", "/../Cargo.toml", &[], "").0, 404);
    let auth = format!("Bearer {TOKEN}");
    assert_eq!(
        server
            .request(
                "POST",
                "/api/accounts/codex/import",
                &[("Authorization", &auth)],
                "{}"
            )
            .0,
        415
    );
    let oversized = " ".repeat(1024 * 1024 + 1);
    assert_eq!(
        server
            .api("POST", "/api/accounts/codex/import", &oversized)
            .0,
        413
    );
    assert_eq!(server.api("GET", "/api/accounts/unknown", "").0, 404);
    assert_eq!(
        server
            .api("POST", "/api/accounts/codex/missing/switch", "{}")
            .0,
        404
    );
    for platform in ["codex", "cursor", "copilot"] {
        let (status, list) = server.api("GET", &format!("/api/accounts/{platform}"), "");
        assert_eq!(status, 200, "{list}");
        assert_eq!(list["accounts"], json!([]));
        assert_eq!(list.get("active_account_id"), Some(&Value::Null));
        assert_eq!(
            server
                .api("POST", &format!("/api/accounts/{platform}/import"), "{")
                .0,
            400
        );
    }
}

#[test]
fn imports_accounts_without_returning_credentials_and_switches_codex_headlessly() {
    let server = TestServer::start();
    let api_key = "sk-test-only-import-key-never-use";
    let (status, result) = server.api(
        "POST",
        "/api/accounts/codex/import",
        &json!({"auth_mode": "apikey", "OPENAI_API_KEY": api_key}).to_string(),
    );
    assert_eq!(status, 200, "{result}");
    assert_eq!(result["imported"], 1);
    let (status, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(status, 200);
    assert!(!list.to_string().contains(api_key));
    assert_eq!(list["active_account_id"], Value::Null);
    let id = list["accounts"][0]["id"].as_str().unwrap();
    let cli_endpoint = format!("/api/accounts/codex/{id}/cli-command");
    let instances = server._profile.path().join("instances/codex");
    let (status, prepared) = server.api("POST", &cli_endpoint, "{}");
    assert_eq!(status, 200, "{prepared}");
    assert!(!prepared.to_string().contains(api_key));
    let mut entries = std::fs::read_dir(&instances).unwrap();
    let instance = entries.next().unwrap().unwrap().path();
    assert!(entries.next().is_none());
    assert!(instance
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("cli-"));
    let instance_auth: Value =
        serde_json::from_reader(std::fs::File::open(instance.join("auth.json")).unwrap()).unwrap();
    assert_eq!(instance_auth["OPENAI_API_KEY"], api_key);
    assert_eq!(
        server.api("POST", &cli_endpoint, "{}"),
        (200, prepared.clone())
    );
    let (status, result) = server.api("POST", &format!("/api/accounts/codex/{id}/switch"), "{}");
    assert_eq!(status, 200, "{result}");
    let codex_home = server._profile.path().join(CODEX_PROFILE);
    let auth_path = codex_home.join("auth.json");
    let auth: Value = serde_json::from_str(&std::fs::read_to_string(&auth_path).unwrap()).unwrap();
    assert_eq!(auth["OPENAI_API_KEY"], api_key);
    let (_, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(list["active_account_id"], id);
    #[cfg(unix)]
    {
        let launch = prepared["launch_command"].as_str().unwrap();
        let assignments = launch
            .strip_suffix(r#" codex -c 'cli_auth_credentials_store="file"'"#)
            .unwrap();
        let output = Command::new("/bin/sh")
            .args([
                "-c",
                &format!(r#"{assignments} /bin/sh -c 'printf "%s\n" "$CODEX_HOME" "$NO_PROXY" "$no_proxy"'"#),
            ])
            .env("NO_PROXY", "upper.example")
            .env("no_proxy", "lower.example")
            .output()
            .unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        let bypass = "upper.example,lower.example,127.0.0.1,127.0.0.0/8,localhost,::1,::1/128";
        assert_eq!(
            stdout,
            format!("{}\n{bypass}\n{bypass}\n", instance.display())
        );
    }

    let second_key = "sk-second-test-only-import-key-never-use";
    let (status, result) = server.api(
        "POST",
        "/api/accounts/codex/import",
        &json!({"auth_mode": "apikey", "OPENAI_API_KEY": second_key}).to_string(),
    );
    assert_eq!(status, 200, "{result}");
    let (_, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(list["active_account_id"], id);
    let second_id = list["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["id"].as_str().unwrap())
        .find(|candidate| *candidate != id)
        .unwrap();
    let (status, second_prepared) = server.api(
        "POST",
        &format!("/api/accounts/codex/{second_id}/cli-command"),
        "{}",
    );
    assert_eq!(status, 200, "{second_prepared}");
    assert_ne!(second_prepared, prepared);
    let (_, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(list["active_account_id"], id);
    let instance_auth: Value =
        serde_json::from_reader(std::fs::File::open(instance.join("auth.json")).unwrap()).unwrap();
    assert_eq!(instance_auth["OPENAI_API_KEY"], api_key);
    let (status, result) = server.api(
        "POST",
        &format!("/api/accounts/codex/{second_id}/switch"),
        "{}",
    );
    assert_eq!(status, 200, "{result}");
    let (_, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(list["active_account_id"], second_id);
    assert!(!list.to_string().contains(api_key));
    assert!(!list.to_string().contains(second_key));

    std::fs::write(
        &auth_path,
        r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-unsaved-test-key"}"#,
    )
    .unwrap();
    let (_, list) = server.api("GET", "/api/accounts/codex", "");
    assert_eq!(list["active_account_id"], Value::Null);

    let cursor = json!({"email": "cursor@example.test", "access_token": "cursor-test-secret", "membership_type": "pro"});
    let (status, result) = server.api("POST", "/api/accounts/cursor/import", &cursor.to_string());
    assert_eq!(status, 200, "{result}");
    let (_, list) = server.api("GET", "/api/accounts/cursor", "");
    assert_eq!(list["accounts"][0]["email"], "cursor@example.test");
    assert!(!list.to_string().contains("cursor-test-secret"));

    let copilot = json!({"id": "copilot test", "github_login": "octocat", "github_id": 1, "github_access_token": "github-test-secret", "copilot_token": "copilot-test-secret", "created_at": 1, "last_used": 1,
        "copilot_quota_snapshots": { "premium_models": { "percent_remaining": 75.0 } }});
    let (status, result) = server.api("POST", "/api/accounts/copilot/import", &copilot.to_string());
    assert_eq!(status, 200, "{result}");
    let (_, list) = server.api("GET", "/api/accounts/copilot", "");
    assert_eq!(list["accounts"][0]["email"], "octocat");
    assert_eq!(list["accounts"][0]["quotas"][0]["remaining_percent"], 75.0);
    assert_eq!(list["active_account_id"], Value::Null);
    assert!(!list.to_string().contains("github-test-secret"));
    assert!(!list.to_string().contains("copilot-test-secret"));
    assert_eq!(
        server
            .api("POST", "/api/accounts/copilot/copilot%20test/switch", "{}")
            .0,
        409
    );
}
