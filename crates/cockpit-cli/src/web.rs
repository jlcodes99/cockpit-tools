//! A standalone browser UI. Keep the HTTP API explicit: never expose arbitrary
//! Tauri commands, arbitrary filesystem paths, or serialized credential-bearing accounts.
use anyhow::{bail, Context};
use cockpit_core::modules::{
    codex_account, codex_instance, codex_quota, cursor_account, github_copilot_account,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const MAX_BODY: u64 = 1024 * 1024;
const WORKERS: usize = 4;
const INDEX: &str = include_str!("web/index.html");
const SCRIPT: &str = include_str!("web/app.js");
const STYLE: &str = include_str!("web/style.css");

#[derive(clap::Args)]
pub struct ServeArgs {
    /// Local HTTP port. Access remotely through an SSH tunnel.
    #[arg(long, default_value_t = 1422)]
    port: u16,
}

#[derive(Clone, Copy)]
enum Platform {
    Codex,
    Cursor,
    Copilot,
}

impl Platform {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "codex" => Some(Self::Codex),
            "cursor" => Some(Self::Cursor),
            "copilot" => Some(Self::Copilot),
            _ => None,
        }
    }
}

#[derive(Serialize)]
struct Quota {
    label: String,
    remaining_percent: f64,
}

#[derive(Serialize)]
struct Account {
    id: String,
    email: String,
    plan: Option<String>,
    tags: Vec<String>,
    updated_at: Option<i64>,
    quotas: Vec<Quota>,
}

fn quota(label: &str, remaining: f64) -> Quota {
    Quota {
        label: label.into(),
        remaining_percent: remaining.clamp(0.0, 100.0),
    }
}

async fn prepare_codex_launch_command(account_id: &str) -> Result<String, String> {
    let instance = codex_instance::get_or_create_account_cli_instance(account_id)?;
    let home = std::path::absolute(Path::new(&instance.user_data_dir))
        .map_err(|err| format!("Could not resolve Codex instance home: {err}"))?;
    codex_account::prepare_account_for_injection_from_auth_dir(account_id, Some(&home)).await?;
    let home = home.to_str().ok_or("Codex instance path must be UTF-8")?;
    let home = home.replace('\'', "'\"'\"'");
    let bypass = r#""${NO_PROXY:+$NO_PROXY,}${no_proxy:+$no_proxy,}127.0.0.1,127.0.0.0/8,localhost,::1,::1/128""#;
    // Select the auth.json written above even if the instance config prefers a keyring.
    Ok(format!(
        r#"NO_PROXY={bypass} no_proxy={bypass} CODEX_HOME='{home}' codex -c 'cli_auth_credentials_store="file"'"#
    ))
}

fn accounts(platform: Platform) -> Result<Value, String> {
    let (rows, warning, active_account_id): (Vec<Account>, _, _) = match platform {
        Platform::Codex => {
            let rows = codex_account::list_accounts_checked()?;
            let active_account_id = codex_account::resolve_local_active_account_id(&rows);
            let rows = rows
                .into_iter()
                .map(|a| {
                    let mut quotas = Vec::new();
                    if let Some(q) = a.quota {
                        if q.hourly_window_present != Some(false) {
                            quotas.push(quota("Primary window", q.hourly_percentage.into()));
                        }
                        if q.weekly_window_present != Some(false) {
                            quotas.push(quota("Secondary window", q.weekly_percentage.into()));
                        }
                    }
                    Account {
                        id: a.id,
                        email: a.email,
                        plan: a.plan_type,
                        tags: a.tags.unwrap_or_default(),
                        updated_at: a.usage_updated_at,
                        quotas,
                    }
                })
                .collect();
            (rows, None, active_account_id)
        }
        Platform::Cursor => {
            let (rows, warning) = cursor_account::list_accounts_for_cli()?;
            let active_account_id = cursor_account::resolve_local_active_account_id(&rows);
            (
                rows.into_iter()
                    .map(|a| Account {
                        id: a.id,
                        email: a.email,
                        plan: a.membership_type,
                        tags: a.tags.unwrap_or_default(),
                        updated_at: a.usage_updated_at,
                        quotas: a
                            .sand_usage
                            .filter(|q| !q.stale)
                            .map(|q| vec![quota("Usage", 100.0 - q.percent_used)])
                            .unwrap_or_default(),
                    })
                    .collect(),
                warning,
                active_account_id,
            )
        }
        Platform::Copilot => {
            let (rows, warning) = github_copilot_account::list_accounts_for_cli()?;
            (
                rows.into_iter()
                    .map(|a| {
                        let mut quotas = Vec::new();
                        if let Some(snapshots) = a.copilot_quota_snapshots.as_ref() {
                            let premium_key = if snapshots.get("premium_models").is_some() {
                                "premium_models"
                            } else {
                                "premium_interactions"
                            };
                            for (key, label) in [
                                (premium_key, "Premium interactions"),
                                ("chat", "Chat"),
                                ("completions", "Completions"),
                            ] {
                                let snapshot = &snapshots[key];
                                if snapshot["unlimited"].as_bool() == Some(true) {
                                    continue;
                                }
                                if let Some(remaining) = snapshot["percent_remaining"].as_f64() {
                                    quotas.push(quota(label, remaining));
                                }
                            }
                        }
                        Account {
                            id: a.id,
                            email: a
                                .github_email
                                .filter(|s| !s.is_empty())
                                .unwrap_or(a.github_login),
                            plan: a.copilot_plan,
                            tags: a.tags.unwrap_or_default(),
                            updated_at: a.usage_updated_at,
                            quotas,
                        }
                    })
                    .collect(),
                warning,
                None,
            )
        }
    };
    Ok(json!({ "accounts": rows, "warning": warning, "active_account_id": active_account_id }))
}

// Check IDs against the saved index before passing them into file-based APIs.
fn validate_account(platform: Platform, id: &str) -> Result<(), String> {
    let list = accounts(platform)?;
    if !list["accounts"]
        .as_array()
        .expect("account list")
        .iter()
        .any(|a| a["id"] == id)
    {
        return Err("Account not found. Reload the account list.".into());
    }
    Ok(())
}

async fn dispatch(method: &Method, path: &str, body: &str) -> Result<Value, (u16, String)> {
    let parts: Vec<_> = path.split('/').collect();
    let platform = parts
        .get(3)
        .and_then(|p| Platform::parse(p))
        .ok_or((404, "Unknown platform or endpoint".into()))?;
    if parts.get(1) != Some(&"api") || parts.get(2) != Some(&"accounts") {
        return Err((404, "Unknown endpoint".into()));
    }
    match (method, parts.len(), parts.get(4).copied()) {
        (&Method::Get, 4, _) => accounts(platform).map_err(|e| (500, e)),
        (&Method::Post, 5, Some("import")) => {
            let count = match platform {
                Platform::Codex => codex_account::import_from_json(body).await.map(|a| a.len()),
                Platform::Cursor => cursor_account::import_from_json(body).map(|a| a.len()),
                Platform::Copilot => {
                    github_copilot_account::import_from_json(body).map(|a| a.len())
                }
            }
            .map_err(|e| (400, e))?;
            Ok(json!({ "imported": count }))
        }
        (&Method::Post, 6, Some(id)) => {
            let id = urlencoding::decode(id).map_err(|_| (400, "Invalid account ID".into()))?;
            let id = id.as_ref();
            validate_account(platform, id).map_err(|e| (404, e))?;
            match parts[5] {
                "cli-command" if matches!(platform, Platform::Codex) => {
                    let command = prepare_codex_launch_command(id)
                        .await
                        .map_err(|e| (400, e))?;
                    return Ok(json!({ "launch_command": command }));
                }
                "refresh" => match platform {
                    Platform::Codex => codex_quota::refresh_account_quota(id).await.map(|_| ()),
                    Platform::Cursor => cursor_account::refresh_account_async(id).await.map(|_| ()),
                    Platform::Copilot => github_copilot_account::refresh_account_token(id)
                        .await
                        .map(|_| ()),
                },
                "switch" => match platform {
                    Platform::Codex => codex_account::switch_account_managed(id).await.map(|_| ()),
                    Platform::Cursor => cursor_account::inject_to_cursor(id),
                    Platform::Copilot => {
                        return Err((409, "Copilot switching requires the desktop app.".into()))
                    }
                },
                _ => return Err((404, "Unknown action".into())),
            }
            .map_err(|e| (400, e))?;
            Ok(json!({ "ok": true }))
        }
        _ => Err((405, "Method or endpoint not supported".into())),
    }
}

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn allowed_host(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn authorized(provided: Option<&str>, token: &str) -> bool {
    let expected = format!("Bearer {token}");
    let Some(provided) = provided else {
        return false;
    };
    // Compare all bytes, avoiding an early return based on the first mismatch.
    provided.len() == expected.len()
        && provided
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |a, (b, c)| a | (b ^ c))
            == 0
}

fn respond(request: Request, status: u16, content_type: &str, body: &str) {
    let mut response = Response::from_string(body).with_status_code(StatusCode(status));
    for (name, value) in [
        ("Content-Type", content_type),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"),
    ] {
        response.add_header(Header::from_bytes(name, value).expect("static HTTP header"));
    }
    let _ = request.respond(response);
}

fn error(request: Request, status: u16, message: &str) {
    respond(
        request,
        status,
        "application/json",
        &json!({ "error": message }).to_string(),
    );
}

fn handle(
    mut request: Request,
    port: u16,
    token: &str,
    runtime: &tokio::runtime::Handle,
    lock: &tokio::sync::Mutex<()>,
) {
    let host = header(&request, "Host").unwrap_or_default();
    if !allowed_host(host, port) {
        return error(request, 403, "Invalid Host header");
    }
    if let Some(origin) = header(&request, "Origin") {
        if origin != format!("http://{host}") {
            return error(request, 403, "Cross-origin requests are not allowed");
        }
    }
    let path = request.url().to_owned();
    if request.method() == &Method::Get {
        let asset = match path.as_str() {
            "/" => Some(("text/html; charset=utf-8", INDEX)),
            "/app.js" => Some(("text/javascript; charset=utf-8", SCRIPT)),
            "/style.css" => Some(("text/css; charset=utf-8", STYLE)),
            _ => None,
        };
        if let Some((content_type, body)) = asset {
            return respond(request, 200, content_type, body);
        }
    }
    if !path.starts_with("/api/") {
        return error(request, 404, "Not found");
    }
    if !authorized(header(&request, "Authorization"), token) {
        return error(request, 401, "Enter the server access token to connect.");
    }
    if request.method() == &Method::Post
        && header(&request, "Content-Type").and_then(|v| v.split(';').next())
            != Some("application/json")
    {
        return error(request, 415, "Expected application/json");
    }
    if request
        .body_length()
        .is_some_and(|len| len > MAX_BODY as usize)
    {
        return error(request, 413, "Import exceeds the 1 MiB limit");
    }
    let mut body = String::new();
    if request
        .as_reader()
        .take(MAX_BODY + 1)
        .read_to_string(&mut body)
        .is_err()
    {
        return error(request, 400, "Unable to read request body");
    }
    if body.len() > MAX_BODY as usize {
        return error(request, 413, "Import exceeds the 1 MiB limit");
    }
    let result = runtime.block_on(async {
        // Core operations share account files and may switch default profiles.
        let _guard = lock.lock().await;
        dispatch(request.method(), &path, &body).await
    });
    match result {
        Ok(value) => respond(request, 200, "application/json", &value.to_string()),
        Err((status, message)) => error(request, status, &message),
    }
}

pub async fn serve(args: ServeArgs) -> anyhow::Result<()> {
    let supplied = std::env::var("COCKPIT_WEB_TOKEN").ok();
    let token = supplied.clone().unwrap_or_else(|| {
        format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        )
    });
    if token.len() < 32 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        bail!(
            "COCKPIT_WEB_TOKEN must contain at least 32 printable ASCII characters without spaces."
        );
    }
    let server = Arc::new(
        Server::http(("127.0.0.1", args.port))
            .map_err(|e| anyhow::anyhow!("Start browser server: {e}"))?,
    );
    let port = server
        .server_addr()
        .to_ip()
        .context("Expected TCP listener")?
        .port();
    eprintln!("Cockpit browser UI: http://127.0.0.1:{port}");
    if supplied.is_none() {
        eprintln!("Access token: {token}");
    } else {
        eprintln!("Access token: use COCKPIT_WEB_TOKEN.");
    }
    eprintln!("Account operations affect this server's OS user. Press Ctrl+C to stop.");
    let stopping = Arc::new(AtomicBool::new(false));
    let lock = Arc::new(tokio::sync::Mutex::new(()));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..WORKERS {
        let (server, stopping, token, lock, runtime) = (
            server.clone(),
            stopping.clone(),
            token.clone(),
            lock.clone(),
            tokio::runtime::Handle::current(),
        );
        workers.spawn_blocking(move || {
            while !stopping.load(Ordering::Relaxed) {
                match server.recv() {
                    Ok(request) => handle(request, port, &token, &runtime, &lock),
                    Err(_) => break,
                }
            }
        });
    }
    let result = tokio::select! {
        signal = tokio::signal::ctrl_c() => signal.context("Listen for Ctrl+C"),
        worker = workers.join_next() => Err(anyhow::anyhow!("Browser worker exited unexpectedly: {worker:?}")),
    };
    stopping.store(true, Ordering::Relaxed);
    for _ in 0..WORKERS {
        server.unblock();
    }
    while workers.join_next().await.is_some() {}
    result
}
