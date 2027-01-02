//! Explicit user-initiated WeChat sign-in through the official CLI's ACP interface.
//! Login runs in a new home, never an existing desktop or CLI profile.
use super::super::super::workbuddy_delegate_runtime::cli_billing::request;
use super::super::{check_package, identity, VERIFIED_VERSION};
use super::{Pending, PersonalLogin, STORAGE};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::BufReader, process::Command, time::timeout};

const REQUIRED: &str = "CODEBUDDY_CLI_RUNTIME";
const FAILED: &str = "CODEBUDDY_CLI_AUTH_FAILED";
const INSTALL: &str = "CODEBUDDY_CLI_INSTALL";
const TIMED_OUT: &str = "CODEBUDDY_CLI_TIMEOUT";
pub(super) struct Runtime {
    pub node: PathBuf,
    pub package: PathBuf,
}

fn locate(root: &Path) -> Result<(Runtime, Option<PathBuf>), String> {
    let search = crate::modules::codex_wakeup::collect_runtime_search_dirs();
    let node = search
        .iter()
        .filter(|p| p.is_absolute())
        .map(|dir| dir.join(if cfg!(windows) { "node.exe" } else { "node" }))
        .find(|p| p.is_file())
        .ok_or(REQUIRED)?;
    let bin = node.parent().ok_or(REQUIRED)?;
    let private = root.join("codebuddy-cli/runtime").join(VERIFIED_VERSION);
    let mut candidates = vec![private.join("node_modules/@tencent-ai/codebuddy-code")];
    if let Some(cli) = crate::modules::codebuddy_cli::find_cli() {
        if let Ok(path) = cli.canonicalize() {
            if let Some(pkg) = path.parent().and_then(Path::parent) {
                candidates.push(pkg.to_owned());
            }
        }
        if let Some(dir) = cli.parent() {
            candidates.push(dir.join("node_modules/@tencent-ai/codebuddy-code"));
            candidates.push(dir.join("../lib/node_modules/@tencent-ai/codebuddy-code"));
        }
    }
    if let Some(package) = candidates.into_iter().find(|p| check_package(p).is_ok()) {
        return Ok((
            Runtime {
                node,
                package: package.canonicalize().map_err(|_| INSTALL)?,
            },
            None,
        ));
    }
    let npm = [
        bin.join("node_modules/npm/bin/npm-cli.js"),
        bin.join("../lib/node_modules/npm/bin/npm-cli.js"),
    ]
    .into_iter()
    .chain(
        search
            .iter()
            .flat_map(|p| [p.join("npm"), p.join("node_modules/npm/bin/npm-cli.js")]),
    )
    .filter_map(|p| p.canonicalize().ok())
    .find(|p| p.ends_with("npm-cli.js") && p.is_file())
    .ok_or(REQUIRED)?;
    let package = private.join("node_modules/@tencent-ai/codebuddy-code");
    Ok((Runtime { node, package }, Some(npm)))
}

async fn runtime(p: &Pending) -> Result<Runtime, String> {
    if let Some(old) = &p.previous {
        return Ok(Runtime {
            node: old.config.node_path.clone(),
            package: old.config.package_dir.clone(),
        });
    }
    let root = p.root.clone();
    let (runtime, npm) = tokio::task::spawn_blocking(move || locate(&root))
        .await
        .map_err(|_| REQUIRED)??;
    if let Some(npm) = npm {
        let dir = p.root.join("codebuddy-cli/runtime").join(VERIFIED_VERSION);
        let dest = dir.clone();
        tokio::task::spawn_blocking(move || super::private_dir(&dest))
            .await
            .map_err(|_| STORAGE)??;
        let mut cmd = Command::new(&runtime.node);
        cmd.arg(npm)
            .arg("--prefix")
            .arg(&dir)
            .args([
                "install",
                "--ignore-scripts",
                "--no-package-lock",
                "--no-save",
                "--no-audit",
                "--no-fund",
            ])
            .arg(format!("@tencent-ai/codebuddy-code@{VERIFIED_VERSION}"))
            .current_dir(&dir)
            .env_remove("NODE_OPTIONS")
            .env_remove("ELECTRON_RUN_AS_NODE")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let (mut child, _job) =
            crate::modules::owned_child::spawn(&mut cmd).map_err(|_| INSTALL)?;
        let status = timeout(Duration::from_secs(150), child.wait())
            .await
            .map_err(|_| TIMED_OUT)?
            .map_err(|_| INSTALL)?;
        if !status.success() {
            return Err(INSTALL.into());
        }
    }
    Ok(runtime)
}

fn command(runtime: &Runtime, home: &Path) -> Result<Command, String> {
    let mut cmd = Command::new(&runtime.node);
    let private = home.join("tmp");
    let mut paths = vec![runtime.node.parent().ok_or(REQUIRED)?.to_owned()];
    #[cfg(unix)]
    paths.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let win = PathBuf::from(root);
        paths.extend([
            win.join("System32"),
            win.join("System32/WindowsPowerShell/v1.0"),
            win,
        ]);
    }
    cmd.arg(runtime.package.join("bin/codebuddy"))
        .args([
            "--acp",
            "--acp-transport",
            "stdio",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "none",
            "--no-session-persistence",
        ])
        .current_dir(home.join("empty"))
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEBUDDY_CONFIG_DIR", home.join(".codebuddy"))
        .env("APPDATA", home.join("AppData/Roaming"))
        .env("LOCALAPPDATA", home.join("AppData/Local"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("TMPDIR", &private)
        .env("TMP", &private)
        .env("TEMP", &private)
        .env("PATH", std::env::join_paths(paths).map_err(|_| REQUIRED)?)
        .env("CODEBUDDY_INTERNET_ENVIRONMENT", "internal")
        .env("CODEBUDDY_PLUGIN_BACKGROUND_MANAGEMENT", "0")
        .env("CODEBUDDY_DISABLE_COMPILE_CACHE", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("DISABLE_TELEMETRY", "true")
        .env("DO_NOT_TRACK", "1")
        .env("CODEBUDDY_DISABLE_CRON", "1")
        .env("CODEBUDDY_DISABLE_PLUGIN_INSTALLS", "1")
        .env("CODEBUDDY_DISABLE_EXTENDED_PLUGIN_HOOKS", "1")
        .env("CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS", "1")
        .env("CODEBUDDY_DISABLE_WORKFLOWS", "1")
        .env("CODEBUDDY_DISABLE_FILE_LOGS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for key in [
        "LANG",
        "LC_ALL",
        "SystemRoot",
        "COMSPEC",
        "PATHEXT",
        "WINDIR",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    Ok(cmd)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserResponse {
    user_info: Option<User>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    user_id: Value,
    user_nickname: Option<String>,
    user_name: Option<String>,
    enterprise_id: Option<Value>,
}
#[derive(Deserialize)]
struct SavedUser {
    account: SavedAccount,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedAccount {
    uid: Value,
    enterprise_id: Option<Value>,
}

fn subject(id: Value, tenant: Option<Value>) -> Result<String, String> {
    if tenant
        .as_ref()
        .is_some_and(|org| !org.as_str().is_some_and(|s| s.trim().is_empty()))
    {
        return Err("CODEBUDDY_CLI_PERSONAL".into());
    }
    let uid = match id {
        Value::String(v) => v.trim().to_lowercase(),
        Value::Number(n) if n.is_u64() => n.to_string(),
        _ => return Err(FAILED.into()),
    };
    if uid.is_empty() {
        return Err(FAILED.into());
    }
    Ok(uid)
}

pub(super) fn verify_stored_user(raw: &str, expected: &str) -> Result<(), String> {
    let saved = serde_json::from_str::<SavedUser>(raw)
        .map_err(|_| STORAGE)?
        .account;
    if subject(saved.uid, saved.enterprise_id)? != expected {
        return Err(super::MISMATCH.into());
    }
    Ok(())
}

fn read_personal(raw: &str) -> Result<PersonalLogin, String> {
    let user = serde_json::from_str::<UserResponse>(raw)
        .map_err(|_| FAILED)?
        .user_info
        .ok_or(FAILED)?;
    let subject = subject(user.user_id, user.enterprise_id)?;
    let name = [user.user_nickname, user.user_name]
        .into_iter()
        .flatten()
        .find(|v| !v.trim().is_empty())
        .unwrap_or_else(|| subject.clone());
    Ok(PersonalLogin {
        subject,
        name,
        plan_type: None,
        signed_in_at: chrono::Utc::now().timestamp_millis(),
    })
}

async fn authenticate(cmd: &mut Command) -> Result<PersonalLogin, String> {
    let (mut child, _job) = crate::modules::owned_child::spawn(cmd).map_err(|_| REQUIRED)?;
    let mut stdin = child.stdin.take().ok_or(FAILED)?;
    let mut stdout = BufReader::new(child.stdout.take().ok_or(FAILED)?);
    let init = request(
        &mut stdin,
        &mut stdout,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{}}),
    )
    .await
    .map_err(|_| FAILED)?;
    let cfg: Value =
        serde_json::from_str(init.result().map_err(|_| FAILED)?).map_err(|_| FAILED)?;
    if cfg["protocolVersion"] != 1
        || !cfg["authMethods"]
            .as_array()
            .is_some_and(|v| v.iter().any(|m| m["id"] == "internal"))
    {
        return Err(REQUIRED.into());
    }
    let first = request(&mut stdin, &mut stdout, identity::METHOD, json!({}))
        .await
        .map_err(|_| FAILED)?;
    // Never run "authenticate" against an inherited login. The official CLI
    // explicitly revokes any existing session when processing that request.
    let prior: UserResponse =
        serde_json::from_str(first.result().map_err(|_| FAILED)?).map_err(|_| FAILED)?;
    if prior.user_info.is_some() {
        return Err(super::MISMATCH.into());
    }
    request(
        &mut stdin,
        &mut stdout,
        "authenticate",
        json!({"methodId":"internal"}),
    )
    .await
    .map_err(|_| FAILED)?
    .result()
    .map_err(|_| FAILED)?;
    let final_user = request(&mut stdin, &mut stdout, identity::METHOD, json!({}))
        .await
        .map_err(|_| FAILED)?;
    let login = read_personal(final_user.result().map_err(|_| FAILED)?)?;
    drop(stdin);
    if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
    Ok(login)
}

pub(super) async fn run(p: &Pending) -> Result<(Runtime, PersonalLogin), String> {
    let runtime = runtime(p).await?;
    let package = runtime.package.clone();
    tokio::task::spawn_blocking(move || check_package(&package).map_err(|_| REQUIRED))
        .await
        .map_err(|_| INSTALL)??;
    let mut cmd = command(&runtime, p.staging.path())?;
    let login = timeout(Duration::from_secs(240), authenticate(&mut cmd))
        .await
        .map_err(|_| TIMED_OUT)??;
    Ok((runtime, login))
}
