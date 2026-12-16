use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use tauri::AppHandle;

pub(crate) use super::super::codex_instance::terminal::build_codex_terminal_launch_plan;
#[cfg(windows)]
use super::super::codex_instance::terminal::is_powershell_program;
use super::super::codex_instance::terminal::CodexTerminalLaunchPlan;
use crate::modules::account::isolated_cli;
use crate::modules::antigravity_api_profiles as api;
use crate::{models::Account, modules};

#[tauri::command]
pub(crate) async fn switch_antigravity_cli(
    app: AppHandle,
    account_id: String,
    working_dir: Option<PathBuf>,
    launch: bool,
    terminal: Option<String>,
    custom_command: Option<String>,
) -> Result<Account, String> {
    let permit =
        modules::account::try_begin_antigravity_switch(&modules::account::ANTIGRAVITY_SWITCH_GATE)?;
    if !launch {
        modules::account::ensure_antigravity_proxy_no_restart_switch(&account_id).await?;
    }
    let shared_ide = tokio::task::spawn_blocking(super::super::system::antigravity_ide_uses_shared_credentials)
        .await.map_err(|error| error.to_string())?;
    let account = modules::account::prepare_antigravity_switch(&account_id, shared_ide).await?;
    // Resolve the stable account entry before credentials or terminal state change.
    let launch_proxy = if launch {
        modules::antigravity_proxy::launch_proxy(&account.id).await?
    } else {
        modules::antigravity_proxy::LaunchProxy::Follow
    };
    let terminal_plan = if launch {
        Some(
            prepare_terminal(
                working_dir,
                terminal,
                custom_command,
                launch_proxy.clone(),
            )
            .await?,
        )
    } else {
        None
    };

    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let (account, _) = modules::antigravity_shared_switch::switch(
            &account,
            modules::antigravity_shared_switch::SwitchTarget::Cli,
            false,
            shared_ide,
            &launch_proxy,
        )?;
        modules::websocket::broadcast_account_switched(&account.id, &account.email);
        modules::websocket::broadcast_data_changed("switch_antigravity_cli");
        let _ = modules::tray::update_tray_menu(&app);
        if let Some((terminal, plan)) = terminal_plan {
            open_terminal(plan, &terminal)
                .map_err(|error| format!("ANTIGRAVITY_CLI_SWITCHED_TERMINAL_FAILED: {error}"))?;
        }
        Ok(account)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn launch_isolated_antigravity_cli(
    account_id: String,
    working_dir: Option<PathBuf>,
    terminal: Option<String>,
) -> Result<(), String> {
    let status = modules::antigravity_cli_install::status(false).await;
    let binary = status.resolved_path.ok_or("ANTIGRAVITY_CLI_NOT_FOUND")?;
    if !status.ready {
        return Err("ANTIGRAVITY_CLI_INCOMPATIBLE".into());
    }
    let account = modules::account::prepare_antigravity_switch(&account_id, false).await?;
    let proxy = modules::antigravity_proxy::launch_proxy(&account.id).await?;
    tokio::task::spawn_blocking(move || {
        let dir = resolve_directory(working_dir)?;
        let data = modules::account::get_data_dir()?;
        let home = isolated_cli::home(&data, &account.id);
        let command = isolated_command(Path::new(&binary), &dir, &home, &proxy)?;
        let (terminal, plan) = terminal_plan(&command, terminal)?;
        isolated_cli::prepare(&data, &account)?;
        open_terminal(plan, &terminal)
            .map_err(|error| format!("ANTIGRAVITY_CLI_TERMINAL_FAILED: {error}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

async fn with_api_store<T: Send + 'static>(
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(move || {
        let data = modules::account::get_data_dir().map_err(|_| api::FAILED)?;
        work(&data)
    })
    .await
    .map_err(|_| api::FAILED)?
}

#[tauri::command]
pub(crate) async fn list_antigravity_api_profiles() -> Result<Vec<api::Card>, String> {
    with_api_store(api::list).await
}

#[tauri::command]
pub(crate) async fn save_antigravity_api_profile(draft: api::Draft) -> Result<Vec<api::Card>, String> {
    with_api_store(move |data| api::save(data, draft)).await
}

#[tauri::command]
pub(crate) async fn delete_antigravity_api_profile(id: String) -> Result<Vec<api::Card>, String> {
    with_api_store(move |data| api::delete(data, &id)).await
}

#[tauri::command]
pub(crate) async fn launch_antigravity_api_profile(
    id: String,
    working_dir: Option<PathBuf>,
    terminal: Option<String>,
) -> Result<(), String> {
    let status = modules::antigravity_cli_install::status(false).await;
    let binary = status.resolved_path.ok_or("ANTIGRAVITY_CLI_NOT_FOUND")?;
    if !status.ready {
        return Err("ANTIGRAVITY_CLI_INCOMPATIBLE".into());
    }
    with_api_store(move |data| {
        let dir = resolve_directory(working_dir)?;
        let helper = std::env::current_exe().map_err(|_| api::FAILED)?;
        let launch = api::prepare(data, id, binary.into())?;
        let language = modules::config::get_user_config().language;
        let command = build_terminal_command(
            &helper, &dir, None, None, &[],
            &[api::RUN_ARG, data.to_str().ok_or(api::FAILED)?, &launch, &language],
        );
        let (terminal, plan) = terminal_plan(&command, terminal)?;
        open_terminal(plan, &terminal)
            .map_err(|_| "ANTIGRAVITY_API_TERMINAL_FAILED".into())
    }).await
}

pub(crate) const ISOLATED_UNSET: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_CLOUD_LOCATION",
    "GOOGLE_CLOUD_QUOTA_PROJECT",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GCLOUD_PROJECT",
    "CLOUDSDK_CORE_PROJECT",
    "AGY_ADC_AUTH",
    "JETSKI_OAUTH_TOKEN",
    "ANTIGRAVITY_GEMINI_DIR",
    "ANTIGRAVITY_APP_DATA_DIR",
    "GOOGLE_GEMINI_BASE_URL",
    "CLOUD_CODE_URL",
];

fn isolated_command(
    binary: &Path,
    dir: &Path,
    home: &Path,
    proxy: &modules::antigravity_proxy::LaunchProxy,
) -> Result<String, String> {
    check_terminal_proxy(proxy)?;
    let mut pairs = antigravity_cli_proxy_pairs(proxy).unwrap_or_default();
    let path = home.to_str().ok_or("ANTIGRAVITY_CLI_PROFILE_FAILED")?;
    pairs.extend([
        ("HOME".into(), path.to_owned()),
        ("USERPROFILE".into(), path.to_owned()),
        (
            "GEMINI_HOME".into(),
            home.join(".gemini").to_string_lossy().into_owned(),
        ),
        (isolated_cli::FORCE_PROFILE_TOKEN.into(), "1".into()),
    ]);
    Ok(build_terminal_command(
        binary,
        dir,
        None,
        Some(pairs),
        ISOLATED_UNSET,
        &[],
    ))
}

#[tauri::command]
pub(crate) async fn launch_antigravity_cli(
    working_dir: Option<PathBuf>,
    terminal: Option<String>,
    custom_command: Option<String>,
) -> Result<(), String> {
    let account = tokio::task::spawn_blocking(modules::account::get_current_account)
        .await
        .map_err(|error| error.to_string())??;
    let launch_proxy = match account {
        Some(account) => modules::antigravity_proxy::launch_proxy(&account.id).await?,
        None => modules::antigravity_proxy::LaunchProxy::Follow,
    };
    let (terminal, plan) =
        prepare_terminal(working_dir, terminal, custom_command, launch_proxy).await?;
    tokio::task::spawn_blocking(move || {
        open_terminal(plan, &terminal)
            .map_err(|error| format!("ANTIGRAVITY_CLI_TERMINAL_FAILED: {error}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn terminal_plan(
    command: &str,
    terminal: Option<String>,
) -> Result<(String, CodexTerminalLaunchPlan), String> {
    let terminal = terminal.unwrap_or_else(|| modules::config::get_user_config().default_terminal);
    let plan = build_codex_terminal_launch_plan(command, &terminal)
        .map_err(|error| format!("ANTIGRAVITY_CLI_TERMINAL_FAILED: {error}"))?;
    Ok((terminal, plan))
}

async fn prepare_terminal(
    working_dir: Option<PathBuf>,
    terminal: Option<String>,
    custom_command: Option<String>,
    launch_proxy: modules::antigravity_proxy::LaunchProxy,
) -> Result<(String, CodexTerminalLaunchPlan), String> {
    tokio::task::spawn_blocking(move || {
        let command = resolve_command(working_dir, custom_command, &launch_proxy)?;
        terminal_plan(&command, terminal)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn antigravity_cli_launch_command(
    working_dir: Option<PathBuf>,
    custom_command: Option<String>,
    account_id: Option<String>,
) -> Result<String, String> {
    let target_account_id = match account_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        Some(id) => Some(id.to_owned()),
        None => tokio::task::spawn_blocking(modules::account::get_current_account)
            .await
            .map_err(|error| error.to_string())??
            .map(|account| account.id),
    };
    let launch_proxy = match target_account_id {
        Some(id) => modules::antigravity_proxy::launch_proxy(&id).await?,
        None => modules::antigravity_proxy::LaunchProxy::Follow,
    };
    check_terminal_proxy(&launch_proxy)?;
    tokio::task::spawn_blocking(move || resolve_command(working_dir, custom_command, &launch_proxy))
        .await
        .map_err(|error| error.to_string())?
}

fn check_terminal_proxy(
    launch_proxy: &modules::antigravity_proxy::LaunchProxy,
) -> Result<(), String> {
    if let modules::antigravity_proxy::LaunchProxy::Legacy(url) = launch_proxy {
        let url = url::Url::parse(url).map_err(|_| "ANTIGRAVITY_PROXY_LEGACY_MIGRATE")?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err("ANTIGRAVITY_PROXY_LEGACY_MIGRATE".into());
        }
    }
    Ok(())
}

fn resolve_directory(working_dir: Option<PathBuf>) -> Result<PathBuf, String> {
    working_dir
        .or_else(dirs::home_dir)
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .ok_or_else(|| "ANTIGRAVITY_CLI_INVALID_DIRECTORY".into())
}

fn resolve_command(
    working_dir: Option<PathBuf>,
    custom_command: Option<String>,
    launch_proxy: &modules::antigravity_proxy::LaunchProxy,
) -> Result<String, String> {
    let dir = resolve_directory(working_dir)?;
    let binary = find_cli().ok_or("ANTIGRAVITY_CLI_NOT_FOUND")?;
    Ok(build_command_with_proxy(
        &binary,
        &dir,
        custom_command.as_deref(),
        launch_proxy,
    ))
}

/// CLI 启动代理：账号、平台、默认代理依次取值。
pub(crate) fn antigravity_cli_proxy_pairs(
    proxy: &modules::antigravity_proxy::LaunchProxy,
) -> Option<Vec<(String, String)>> {
    let pairs = modules::process::antigravity_launch_proxy_pairs(proxy);
    (!pairs.is_empty()).then(|| pairs.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

pub(crate) fn find_cli() -> Option<PathBuf> {
    let configured = modules::config::get_user_config().antigravity_cli_path;
    if configured.is_empty() {
        return detect_cli();
    }
    let path = PathBuf::from(configured);
    crate::commands::cli_launch_path::executable_file(&path).then_some(path)
}

pub(crate) fn detect_cli() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let installed =
        std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("agy/bin/agy.exe"));
    #[cfg(not(target_os = "windows"))]
    let installed = dirs::home_dir().map(|dir| dir.join(".local/bin/agy"));
    let name = if cfg!(target_os = "windows") {
        "agy.exe"
    } else {
        "agy"
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .chain(installed)
        .find(|candidate| {
            candidate.metadata().is_ok_and(|metadata| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                {
                    metadata.is_file()
                }
            })
        })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn build_command(binary: &Path, dir: &Path, custom_command: Option<&str>) -> String {
    build_command_with_env(binary, dir, custom_command, None)
}

#[cfg(target_os = "windows")]
pub(crate) fn build_command(binary: &Path, dir: &Path, custom_command: Option<&str>) -> String {
    build_command_with_env(binary, dir, custom_command, None)
}

fn build_command_with_proxy(
    binary: &Path,
    dir: &Path,
    custom_command: Option<&str>,
    launch_proxy: &modules::antigravity_proxy::LaunchProxy,
) -> String {
    build_command_with_env(
        binary,
        dir,
        custom_command,
        antigravity_cli_proxy_pairs(launch_proxy),
    )
}

pub(crate) fn build_command_with_env(
    binary: &Path,
    dir: &Path,
    custom_command: Option<&str>,
    proxy_pairs: Option<Vec<(String, String)>>,
) -> String {
    build_terminal_command(binary, dir, custom_command, proxy_pairs, &[], &[])
}

#[cfg(not(target_os = "windows"))]
fn build_terminal_command(
    binary: &Path,
    dir: &Path,
    custom_command: Option<&str>,
    proxy_pairs: Option<Vec<(String, String)>>,
    unset: &[&str],
    args: &[&str],
) -> String {
    fn quote(path: &Path) -> String {
        format!("'{}'", path.to_string_lossy().replace('\'', "'\"'\"'"))
    }
    fn quote_value(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\"'\"'"))
    }
    let env_prefix = match proxy_pairs {
        Some(pairs) if !pairs.is_empty() => {
            pairs
                .iter()
                .map(|(key, value)| format!("{key}={}", quote_value(value)))
                .collect::<Vec<_>>()
                .join(" ")
                + " "
        }
        _ => String::new(),
    };
    let launch = match custom_command.filter(|value| !value.trim().is_empty()) {
        Some(value) => format!(
            "{}PATH={}:\"$PATH\" /bin/sh -c {}",
            env_prefix,
            quote(binary.parent().unwrap_or_else(|| Path::new("/"))),
            quote(Path::new(value))
        ),
        None => {
            let args = args.iter().map(|arg| format!(" {}", quote_value(arg))).collect::<String>();
            format!("{}{}{args}", env_prefix, quote(binary))
        }
    };
    let env = if unset.is_empty() {
        String::new()
    } else {
        format!("/usr/bin/env -u {} ", unset.join(" -u "))
    };
    format!("cd -- {} && {env}{launch}", quote(dir))
}

#[cfg(target_os = "windows")]
fn build_terminal_command(
    binary: &Path,
    dir: &Path,
    custom_command: Option<&str>,
    proxy_pairs: Option<Vec<(String, String)>>,
    unset: &[&str],
    args: &[&str],
) -> String {
    use super::super::claude::powershell_quote;
    use base64::{engine::general_purpose::STANDARD, Engine};

    let clear = unset
        .iter()
        .map(|key| format!("$env:{key} = $null\n"))
        .collect::<String>();
    let env_lines = match proxy_pairs {
        Some(pairs) if !pairs.is_empty() => pairs
            .iter()
            .map(|(key, value)| format!("$env:{} = {}\n", key, powershell_quote(value)))
            .collect::<String>(),
        _ => String::new(),
    };
    let launch = match custom_command.filter(|value| !value.trim().is_empty()) {
        Some(value) => format!(
            "{}$env:Path = {} + ';' + $env:Path\n{}",
            env_lines,
            powershell_quote(&binary.parent().unwrap_or(binary).to_string_lossy()),
            value
        ),
        None => {
            let args = args.iter().map(|arg| format!(" {}", powershell_quote(arg))).collect::<String>();
            format!("{}& {}{args}", env_lines, powershell_quote(&binary.to_string_lossy()))
        }
    };
    let script = format!(
        "Set-Location -LiteralPath {} -ErrorAction Stop\n{clear}{}",
        powershell_quote(&dir.to_string_lossy()),
        launch,
    );
    let encoded = STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    format!("powershell -NoProfile -EncodedCommand {encoded}")
}

pub(crate) fn open_terminal(plan: CodexTerminalLaunchPlan, terminal: &str) -> Result<(), String> {
    let mut command = Command::new(&plan.program);
    command.args(&plan.args);

    #[cfg(target_os = "macos")]
    {
        let _ = terminal;
        let output =
            modules::process_timeout::output_with_timeout(&mut command, Duration::from_secs(10))
                .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        fn spawn(command: &mut Command) -> std::io::Result<std::process::Child> {
            let program = command.get_program().to_string_lossy().into_owned();
            let _guard = modules::app_lifecycle::acquire_process_spawn_guard(&program)?;
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                let flags = if is_powershell_program(&program) {
                    0x00000010 // The selected PowerShell is the interactive terminal.
                } else {
                    0x08000000
                };
                command.creation_flags(flags);
            }
            command.spawn()
        }
        let result = spawn(&mut command);
        #[cfg(target_os = "linux")]
        let result = result.or_else(|error| {
            if !terminal.is_empty() && !terminal.eq_ignore_ascii_case("system") {
                return Err(error);
            }
            let shell_command = plan.args.last().ok_or(error)?;
            spawn(Command::new("gnome-terminal").args(["--", "bash", "-lc", shell_command]))
                .or_else(|_| {
                    spawn(Command::new("konsole").args(["-e", "bash", "-lc", shell_command]))
                })
        });
        #[cfg(target_os = "linux")]
        {
            let mut child = result.map_err(|error| error.to_string())?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        #[cfg(target_os = "windows")]
        {
            let _ = terminal;
            drop(result.map_err(|error| error.to_string())?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod proxy_pairs_tests {
    use super::*;
    use modules::antigravity_proxy::LaunchProxy;

    #[test]
    fn isolated_command_rejects_proxy_secrets_in_terminal_history() {
        let result = isolated_command(
            Path::new("agy"),
            Path::new("project"),
            Path::new("profile"),
            &LaunchProxy::Legacy("http://user:password@localhost:8080".into()),
        );
        assert_eq!(result.unwrap_err(), "ANTIGRAVITY_PROXY_LEGACY_MIGRATE");
    }

    #[cfg(windows)]
    #[test]
    fn isolated_powershell_clears_inherited_auth_before_starting_agy() {
        use base64::{engine::general_purpose::STANDARD, Engine};

        let command = isolated_command(
            Path::new(r"C:\bin\agy.exe"),
            Path::new(r"C:\project"),
            Path::new(r"C:\user's home"),
            &LaunchProxy::Direct,
        )
        .unwrap();
        let bytes = STANDARD
            .decode(command.split_whitespace().last().unwrap())
            .unwrap();
        let script = String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        for key in ISOLATED_UNSET {
            assert!(script.contains(&format!("$env:{key} = $null\n")));
        }
        assert!(script.contains(r"$env:USERPROFILE = 'C:\user''s home'"));
        assert!(script.contains(r"$env:GEMINI_HOME = 'C:\user''s home\.gemini'"));
        assert!(script.contains("$env:AGY_CLI_FORCE_FILE_TOKEN_STORAGE = '1'"));
        assert!(script.ends_with(r"& 'C:\bin\agy.exe'"));
    }

    #[test]
    fn antigravity_cli_proxy_pairs_handle_entry_legacy_and_direct() {
        let entry =
            antigravity_cli_proxy_pairs(&LaunchProxy::Entry(40123))
                .unwrap();
        for key in [
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
        ] {
            assert!(entry
                .iter()
                .any(|(name, value)| name == key && value == "http://127.0.0.1:40123"));
        }
        assert!(entry
            .iter()
            .any(|(name, value)| name == "NO_PROXY" && value.contains("127.0.0.1")));

        let legacy =
            antigravity_cli_proxy_pairs(&LaunchProxy::Legacy("socks5://127.0.0.1:19009".into()))
                .unwrap();
        assert!(legacy
            .iter()
            .any(|(name, value)| name == "ALL_PROXY" && value == "socks5://127.0.0.1:19009"));

        let direct = antigravity_cli_proxy_pairs(&LaunchProxy::Direct).unwrap();
        for key in [
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
        ] {
            assert!(direct
                .iter()
                .any(|(name, value)| name == key && value.is_empty()));
        }
        assert!(direct
            .iter()
            .any(|(name, value)| name == "no_proxy" && value == "*"));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use modules::antigravity_proxy::LaunchProxy;

    #[test]
    fn isolated_cli_scopes_home_and_file_auth_to_the_child() {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("profile ' $HOME");
        let command = isolated_command(
            Path::new("/usr/bin/env"),
            base.path(),
            &home,
            &LaunchProxy::Entry(40123),
        )
        .unwrap();
        let output = Command::new("/bin/sh")
            .args(["-c", &format!("{command} && echo parent=$HOME")])
            .env_clear()
            .env("HOME", "original")
            .envs(ISOLATED_UNSET.iter().map(|name| (name, "inherited")))
            .output()
            .unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        for key in ["HOME", "USERPROFILE"] {
            assert!(stdout
                .lines()
                .any(|line| line == format!("{key}={}", home.display())));
        }
        assert!(stdout.contains(&format!("GEMINI_HOME={}/.gemini", home.display())));
        assert!(stdout.contains("AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1"));
        assert!(stdout.contains("HTTPS_PROXY=http://127.0.0.1:40123"));
        assert!(!stdout.contains("inherited"));
        assert!(stdout.ends_with("parent=original\n"));
    }

    #[test]
    fn antigravity_cli_launch_uses_the_selected_working_directory_and_literal_paths() {
        let sandbox = tempfile::tempdir().unwrap();
        let dir = sandbox.path().join("working dir ' [*]");
        std::fs::create_dir(&dir).unwrap();
        let command = build_command(Path::new("/bin/pwd"), &dir, None);
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .output()
            .unwrap();
        assert!(output.status.success());
        let actual = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            Path::new(actual.trim_end()).canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
    }

    #[test]
    fn antigravity_cli_custom_command_runs_in_the_selected_directory() {
        let sandbox = tempfile::tempdir().unwrap();
        let dir = sandbox.path().join("project ' with spaces");
        std::fs::create_dir(&dir).unwrap();
        let script = "printf '%s\\n' 'quoted argument'\npwd";
        let command = build_command(Path::new("/bin/false"), &dir, Some(script));
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .output()
            .unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        let (message, path) = stdout.split_once('\n').unwrap();
        assert_eq!(message, "quoted argument");
        assert_eq!(
            Path::new(path.trim_end()).canonicalize().unwrap(),
            dir.canonicalize().unwrap()
        );
    }

    #[test]
    fn antigravity_cli_node_entry_is_injected_for_both_http_and_https() {
        let sandbox = tempfile::tempdir().unwrap();
        let entry = "http://127.0.0.1:40123";
        let command = build_command_with_proxy(
            Path::new("/bin/sh"),
            sandbox.path(),
            Some("printf '%s\\n' \"$HTTP_PROXY\" \"$HTTPS_PROXY\" \"$ALL_PROXY\" \"$http_proxy\" \"$https_proxy\" \"$all_proxy\""),
            &LaunchProxy::Entry(40123),
        );
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.lines().collect::<Vec<_>>(), vec![entry; 6]);
    }

    #[test]
    fn antigravity_cli_proxy_env_values_are_shell_literals() {
        let sandbox = tempfile::tempdir().unwrap();
        let value = "http://user:p'ass;$(printf injected)@127.0.0.1:8080";
        let command = build_command_with_env(
            Path::new("/bin/sh"),
            sandbox.path(),
            Some("printf '%s' \"$HTTPS_PROXY\""),
            Some(vec![("HTTPS_PROXY".to_owned(), value.to_owned())]),
        );
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8(output.stdout).unwrap(), value);
    }

    #[test]
    fn antigravity_cli_command_carries_proxy_env_overrides() {
        let sandbox = tempfile::tempdir().unwrap();
        let command = build_command_with_proxy(
            Path::new("/bin/sh"),
            sandbox.path(),
            Some("printf '%s\\n' \"$HTTPS_PROXY|$NO_PROXY\""),
            &LaunchProxy::Legacy("socks5://127.0.0.1:19009".to_owned()),
        );
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        let (proxy, no_proxy) = stdout.trim_end().split_once('|').unwrap();
        assert_eq!(proxy, "socks5://127.0.0.1:19009");
        assert!(no_proxy.contains("127.0.0.1"));
        assert!(no_proxy.contains("localhost"));

        let direct_command = build_command_with_proxy(
            Path::new("/bin/sh"),
            sandbox.path(),
            Some("printf '%s|%s' \"$HTTPS_PROXY\" \"$NO_PROXY\""),
            &LaunchProxy::Direct,
        );
        let direct_output = Command::new("/bin/sh")
            .args(["-c", &direct_command])
            .env("HTTPS_PROXY", "http://inherited.invalid:8080")
            .output()
            .unwrap();
        assert!(direct_output.status.success());
        assert_eq!(String::from_utf8(direct_output.stdout).unwrap(), "|*");
    }
}
