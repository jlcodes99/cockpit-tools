use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::modules::{config, logger, process};

pub const PRIMARY_RUNTIME_METADATA_FILE: &str = "orca-runtime.json";
pub const ORCA_DATA_FILE: &str = "orca-data.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTransportMetadata {
    pub kind: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrcaRuntimeMetadata {
    pub runtime_id: String,
    pub pid: u32,
    #[serde(default)]
    pub transports: Vec<RuntimeTransportMetadata>,
    #[serde(default)]
    pub transport: Option<RuntimeTransportMetadata>,
    pub auth_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OrcaRuntimeConnection {
    pub runtime_id: String,
    pub pid: u32,
    pub transport_kind: String,
    pub endpoint: String,
    pub auth_token: String,
}

pub fn default_user_data_dir_for(
    platform: &str,
    home: Option<&Path>,
    app_data: Option<&Path>,
    xdg_config: Option<&Path>,
    env_override: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(raw) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(PathBuf::from(raw));
    }
    match platform {
        "macos" => {
            let home = home.ok_or_else(|| "无法获取用户主目录".to_string())?;
            let canonical = home.join("Library/Application Support/orca");
            if canonical.exists() {
                return Ok(canonical);
            }
            let capitalized = home.join("Library/Application Support/Orca");
            if capitalized.exists() {
                return Ok(capitalized);
            }
            Ok(canonical)
        }
        "windows" => Ok(app_data
            .ok_or_else(|| "无法获取 APPDATA 目录".to_string())?
            .join("orca")),
        "linux" => {
            if let Some(xdg) = xdg_config {
                return Ok(xdg.join("orca"));
            }
            Ok(home
                .ok_or_else(|| "无法获取用户主目录".to_string())?
                .join(".config/orca"))
        }
        _ => Err("Orca 当前仅支持 macOS、Windows 和 Linux".to_string()),
    }
}

pub fn default_user_data_dir() -> Result<PathBuf, String> {
    let env_override = std::env::var("ORCA_USER_DATA_PATH").ok();
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir();
        return default_user_data_dir_for(
            "macos",
            home.as_deref(),
            None,
            None,
            env_override.as_deref(),
        );
    }
    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA").map(PathBuf::from);
        return default_user_data_dir_for(
            "windows",
            None,
            app_data.as_deref(),
            None,
            env_override.as_deref(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir();
        let xdg = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        return default_user_data_dir_for(
            "linux",
            home.as_deref(),
            None,
            xdg.as_deref(),
            env_override.as_deref(),
        );
    }
    #[allow(unreachable_code)]
    Err("Orca 当前仅支持 macOS、Windows 和 Linux".to_string())
}

fn normalize_configured_executable(candidate: &Path) -> Option<PathBuf> {
    if candidate.is_file() {
        return Some(candidate.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    {
        if candidate
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
            && candidate.is_dir()
        {
            for bin_name in ["Orca", "orca", "Electron"] {
                let inner = candidate.join("Contents/MacOS").join(bin_name);
                if inner.is_file() {
                    return Some(inner);
                }
            }
        }
    }
    if candidate.is_dir() {
        for name in ["Orca.exe", "orca.exe", "Orca", "orca"] {
            let inner = candidate.join(name);
            if inner.is_file() {
                return Some(inner);
            }
        }
    }
    None
}

pub fn detect_executable() -> Option<PathBuf> {
    let configured = config::get_user_config().orca_app_path;
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        if let Some(resolved) = normalize_configured_executable(Path::new(trimmed)) {
            return Some(resolved);
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut bundles = vec![PathBuf::from("/Applications/Orca.app")];
        if let Some(home) = dirs::home_dir() {
            bundles.push(home.join("Applications/Orca.app"));
        }
        for bundle in bundles {
            if let Some(exe) = normalize_configured_executable(&bundle) {
                return Some(exe);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            candidates.push(local.join("Programs\\orca\\Orca.exe"));
            candidates.push(local.join("Programs\\Orca\\Orca.exe"));
            candidates.push(local.join("orca\\Orca.exe"));
            candidates.push(local.join("Orca\\Orca.exe"));
        }
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Ok(pf) = std::env::var(var) {
                let pf = PathBuf::from(pf);
                candidates.push(pf.join("Orca\\Orca.exe"));
                candidates.push(pf.join("orca\\Orca.exe"));
            }
        }
        for exe in candidates {
            if exe.is_file() {
                return Some(exe);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut candidates = vec![
            PathBuf::from("/usr/bin/orca"),
            PathBuf::from("/usr/local/bin/orca"),
            PathBuf::from("/opt/Orca/orca"),
            PathBuf::from("/opt/orca/orca"),
        ];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join(".local/bin/orca"));
            candidates.push(home.join("Applications/Orca.AppImage"));
        }
        for exe in candidates {
            if exe.is_file() {
                return Some(exe);
            }
        }
    }

    crate::modules::t3code_provider_bindings::extensions::resolve_cli_binary(
        "orca",
        &[".local/bin", ".orca/bin"],
        false,
    )
}

pub fn resolve_executable() -> Result<PathBuf, String> {
    let custom = config::get_user_config().orca_app_path;
    let trimmed = custom.trim();
    if !trimmed.is_empty() {
        if let Some(exe) = normalize_configured_executable(Path::new(trimmed)) {
            return Ok(exe);
        }
        return Err("APP_PATH_NOT_FOUND:orca".to_string());
    }
    if let Some(detected) = detect_executable() {
        #[cfg(target_os = "macos")]
        let saved_path = detected
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
            .unwrap_or(detected.as_path())
            .to_string_lossy()
            .into_owned();
        #[cfg(not(target_os = "macos"))]
        let saved_path = process::normalize_windows_user_facing_path(&detected.to_string_lossy());
        let _ = config::patch_user_config(move |cfg| {
            if cfg.orca_app_path.trim().is_empty() {
                cfg.orca_app_path = saved_path;
            }
            Ok(())
        });
        return Ok(detected);
    }
    Err("APP_PATH_NOT_FOUND:orca".to_string())
}

pub fn detect_and_save_orca_launch_path(force: bool) -> Option<String> {
    let current = config::get_user_config().orca_app_path;
    if !force && !current.trim().is_empty() {
        if normalize_configured_executable(Path::new(current.trim())).is_some() {
            return Some(current);
        }
    }
    if let Some(found) = process::detect_and_save_app_path("orca", force) {
        return Some(found);
    }
    let detected = detect_executable()?;
    #[cfg(target_os = "macos")]
    let saved_path = detected
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        .unwrap_or(detected.as_path())
        .to_string_lossy()
        .into_owned();
    #[cfg(not(target_os = "macos"))]
    let saved_path = process::normalize_windows_user_facing_path(&detected.to_string_lossy());

    let saved_clone = saved_path.clone();
    let _ = config::patch_user_config(move |cfg| {
        cfg.orca_app_path = saved_clone;
        Ok(())
    });
    Some(saved_path)
}

pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        if rc == 0 {
            return true;
        }
        let err = std::io::Error::last_os_error();
        return err.raw_os_error() == Some(libc::EPERM);
    }
    #[cfg(windows)]
    {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
        let mut system = System::new();
        let target = Pid::from_u32(pid);
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[target]),
            true,
            ProcessRefreshKind::nothing(),
        );
        return system.process(target).is_some();
    }
    #[allow(unreachable_code)]
    false
}

/// Resolves the true Orca desktop Electron main process PID, strictly excluding background
/// daemons (`Orca Agents`, `orcad`, `orca-sidecar`), menu-bar helpers (`Orca Menu Bar`),
/// and Chromium/Electron helper processes (`--type=...`).
pub fn resolve_orca_main_pid() -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("ps")
            .args(["-ww", "-axo", "pid=,command="])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for raw_line in stdout.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            let Some(pid_end) = line.find(char::is_whitespace) else {
                continue;
            };
            let Ok(pid) = line[..pid_end].parse::<u32>() else {
                continue;
            };
            let command = line[pid_end..].trim_start();
            let lower_cmd = command.to_ascii_lowercase();
            if !lower_cmd.contains("orca") {
                continue;
            }
            if lower_cmd.contains("--type=")
                || lower_cmd.contains(" --type ")
                || lower_cmd.contains("--bootstrap-fd")
                || lower_cmd.contains("crashpad_handler")
                || lower_cmd.contains("orca-menu-bar")
                || lower_cmd.contains("orca menu bar")
                || lower_cmd.contains("orca agents")
                || lower_cmd.contains("orca-sidecar")
                || lower_cmd.contains("orcad")
            {
                continue;
            }
            let Some(executable) = process::macos_process_executable(pid) else {
                continue;
            };
            let lower_exe = executable.to_ascii_lowercase();
            if let Some((bundle_prefix, bin_name)) = lower_exe.rsplit_once(".app/contents/macos/") {
                let bundle_leaf = bundle_prefix.rsplit('/').next().unwrap_or("");
                if bundle_leaf == "orca" && bin_name == "orca" {
                    return Some(pid);
                }
            }
        }
        return None;
    }

    #[cfg(not(target_os = "macos"))]
    {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        for (pid, proc_info) in system.processes() {
            let exe_name = proc_info
                .exe()
                .and_then(Path::file_name)
                .map(|v| v.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let proc_name = proc_info.name().to_string_lossy().to_ascii_lowercase();
            let is_orca_bin = matches!(exe_name.as_str(), "orca" | "orca.exe")
                || matches!(proc_name.as_str(), "orca" | "orca.exe");
            if !is_orca_bin {
                continue;
            }
            let cmd_joined = proc_info
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            if cmd_joined.contains("--type=")
                || cmd_joined.contains("helper")
                || cmd_joined.contains("crashpad_handler")
                || cmd_joined.contains("orca-sidecar")
                || cmd_joined.contains("orca-menu-bar")
                || cmd_joined.contains("orca-terminal-host")
                || cmd_joined.contains("orcad")
            {
                continue;
            }
            return Some(pid.as_u32());
        }
        None
    }
}

pub fn read_live_runtime_connection(user_data_dir: &Path) -> Option<OrcaRuntimeConnection> {
    let meta_path = user_data_dir.join(PRIMARY_RUNTIME_METADATA_FILE);
    let raw = fs::read_to_string(&meta_path).ok()?;
    let meta: OrcaRuntimeMetadata = serde_json::from_str(&raw).ok()?;
    if !is_pid_alive(meta.pid) {
        return None;
    }
    // Verify the desktop main process is genuinely running so a stale metadata PID or orphan daemon
    // never misleads Cockpit into thinking the Orca app window is already open.
    if resolve_orca_main_pid().is_none() {
        return None;
    }
    let auth_token = meta.auth_token?.trim().to_string();
    if auth_token.is_empty() {
        return None;
    }
    #[cfg(unix)]
    let preferred_kind = "unix";
    #[cfg(windows)]
    let preferred_kind = "named-pipe";
    #[cfg(not(any(unix, windows)))]
    let preferred_kind = "unix";

    let transport = meta
        .transports
        .iter()
        .find(|t| t.kind == preferred_kind)
        .or_else(|| meta.transport.as_ref().filter(|t| t.kind == preferred_kind))?;

    let endpoint = transport.endpoint.trim();
    if endpoint.is_empty() {
        return None;
    }

    #[cfg(unix)]
    {
        if !Path::new(endpoint).exists() {
            return None;
        }
        if std::os::unix::net::UnixStream::connect(endpoint).is_err() {
            return None;
        }
    }

    Some(OrcaRuntimeConnection {
        runtime_id: meta.runtime_id,
        pid: meta.pid,
        transport_kind: transport.kind.clone(),
        endpoint: endpoint.to_string(),
        auth_token,
    })
}

pub fn resolve_running_state(
    user_data_dir: &Path,
) -> (bool, Option<u32>, Option<OrcaRuntimeConnection>) {
    let Some(main_pid) = resolve_orca_main_pid() else {
        return (false, None, None);
    };
    let conn = read_live_runtime_connection(user_data_dir).filter(|c| c.pid > 0);
    (true, Some(main_pid), conn)
}

fn build_clean_orca_command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in [
        "__CFBundleIdentifier",
        "XPC_SERVICE_NAME",
        "NODE_OPTIONS",
        "NODE_PATH",
        "NODE_ENV",
        "ELECTRON_RUN_AS_NODE",
        "ELECTRON_NO_ASAR",
    ] {
        cmd.env_remove(key);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

pub fn wait_for_live_runtime_connection(
    user_data_dir: &Path,
    timeout: Duration,
) -> Option<OrcaRuntimeConnection> {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if let Some(conn) = read_live_runtime_connection(user_data_dir) {
            return Some(conn);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    read_live_runtime_connection(user_data_dir)
}

pub fn start_or_restart_orca(user_data_dir: &Path, restart_if_running: bool) -> Result<(), String> {
    let exe = resolve_executable()?;
    let existing_pid = resolve_orca_main_pid();

    if let Some(old_pid) = existing_pid {
        if !restart_if_running {
            #[cfg(target_os = "macos")]
            if let Some(app_root) = process::resolve_macos_app_root_from_launch_path(&exe) {
                let _ = process::spawn_open_app_with_options(&app_root, &[], false);
            }
            let _ = wait_for_live_runtime_connection(user_data_dir, Duration::from_secs(2));
            return Ok(());
        }
        if let Err(err) = process::close_pid(old_pid, 15) {
            logger::log_warn(&format!(
                "[Orca] 关闭运行中的 Orca 主进程 (pid={old_pid}) 失败: {err}"
            ));
        }
        let wait_close = Instant::now();
        while wait_close.elapsed() < Duration::from_secs(5) {
            if resolve_orca_main_pid() != Some(old_pid) && !is_pid_alive(old_pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    let mut launched_main = false;

    #[cfg(target_os = "macos")]
    {
        if let Some(app_root) = process::resolve_macos_app_root_from_launch_path(&exe) {
            match process::spawn_open_app_with_options(&app_root, &[], true) {
                Ok(_) => {
                    let wait_open = Instant::now();
                    while wait_open.elapsed() < Duration::from_millis(2800) {
                        if resolve_orca_main_pid().is_some() {
                            launched_main = true;
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(160));
                    }
                }
                Err(err) => {
                    logger::log_warn(&format!(
                        "[Orca] macOS open -n 启动 {app_root} 失败，尝试回退直接拉起可执行文件: {err}"
                    ));
                }
            }
        }
    }

    if !launched_main {
        let mut cmd = build_clean_orca_command(&exe);
        cmd.spawn().map(process::background_child_pid).map_err(|e| format!("启动 Orca 失败: {e}"))?;
        let wait_spawn = Instant::now();
        while wait_spawn.elapsed() < Duration::from_secs(4) {
            if resolve_orca_main_pid().is_some() {
                launched_main = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(160));
        }
    }

    if !launched_main && resolve_orca_main_pid().is_none() {
        return Err("启动 Orca 超时，未检测到运行中的 Orca 主进程".to_string());
    }

    // Wait briefly for Orca's local runtime RPC socket (`orca-runtime.json`) so immediate
    // post-launch account synchronization can hot-apply into the live instance.
    let _ = wait_for_live_runtime_connection(user_data_dir, Duration::from_secs(5));
    Ok(())
}
