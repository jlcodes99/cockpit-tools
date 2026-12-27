// Process 模块：Application path resolution, platform signatures and persisted path guards。
// 通过 include! 保持原 modules::process 作用域和平台分支行为。

/// Cockpit 为每个 Codex 实例生成的 Electron user-data 目录名。
/// 目录布局为 `instances/codex-app-data/<md5(实例目录)>`。
#[cfg(any(target_os = "macos", test))]
const CODEX_APP_DATA_DIR_NAME: &str = "codex-app-data";

/// macOS 主进程命令行里可用于关联实例的线索。
///
/// `codex_home` 来自 `open --env`（多数情况下 `ps` 看不到），
/// `app_data_hash` 来自 `--user-data-dir`（`ps` 一定能看到）。
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct CodexMacosProfileHint {
    codex_home: Option<String>,
    app_data_hash: Option<String>,
}

#[cfg(target_os = "macos")]
pub(crate) fn antigravity_macos_bundle_target(
    bundle: &Path,
    metadata: Option<&plist::Dictionary>,
) -> Option<&'static str> {
    let bundle_id = metadata
        .and_then(|info| info.get("CFBundleIdentifier"))
        .and_then(plist::Value::as_string);
    match bundle_id {
        Some("com.google.antigravity") => Some("antigravity"),
        Some("com.google.antigravity-ide") => Some("antigravity_ide"),
        _ => match bundle.file_name()?.to_str()?.to_ascii_lowercase().as_str() {
            "antigravity.app" => Some("antigravity"),
            "antigravity ide.app" => Some("antigravity_ide"),
            _ => None,
        },
    }
}

#[cfg(target_os = "macos")]
fn resolve_macos_antigravity_custom_path(path: &Path, desktop: bool) -> Option<PathBuf> {
    let Some(bundle) = path.ancestors().find(|path| {
        path.extension().and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("app"))
    }) else {
        return (!desktop && path.is_file()).then(|| path.to_path_buf());
    };
    let info = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok();
    let metadata = info.as_ref().and_then(plist::Value::as_dictionary);
    let is_desktop = antigravity_macos_bundle_target(bundle, metadata) == Some("antigravity");
    if is_desktop != desktop {
        return None;
    }

    let binaries = bundle.join("Contents/MacOS");
    let declared = metadata
        .and_then(|info| info.get("CFBundleExecutable"))
        .and_then(plist::Value::as_string)
        .filter(|name| Path::new(name).file_name().is_some_and(|file| file == *name));
    let conventional: &[&str] = if desktop { &["Antigravity", "Electron"] } else { &["Electron"] };
    declared
        .into_iter()
        .chain(conventional.iter().copied())
        .map(|name| binaries.join(name))
        .find(|path| path.is_file())
}

#[cfg(target_os = "macos")]
fn resolve_macos_app_root_from_config(app: &str) -> Option<String> {
    let current = config::get_user_config();
    let raw = match app {
        "antigravity" => current.antigravity_app_path,
        "codex" => current.codex_app_path,
        "zed" => current.zed_app_path,
        "vscode" => current.vscode_app_path,
        "codebuddy" => current.codebuddy_app_path,
        "codebuddy_cn" => current.codebuddy_cn_app_path,
        "zcode" => current.zcode_app_path,
        "minimaxcode" | "minimax_code" => current.minimax_code_app_path,
        _ => String::new(),
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = std::path::Path::new(trimmed);
    let app_root = normalize_macos_app_root(path)?;
    if std::path::Path::new(&app_root).exists() {
        return Some(app_root);
    }
    None
}

/// 从已解析的可执行文件路径中提取 .app 根路径
#[cfg(target_os = "macos")]
pub(super) fn resolve_macos_app_root_from_launch_path(launch_path: &std::path::Path) -> Option<String> {
    let app_root = normalize_macos_app_root(launch_path)?;
    if std::path::Path::new(&app_root).exists() {
        Some(app_root)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
pub(super) fn spawn_open_app_with_options(
    app_root: &str,
    args: &[String],
    force_new_instance: bool,
) -> Result<u32, String> {
    spawn_open_app_with_options_and_env(app_root, args, force_new_instance, &[])
}

#[cfg(target_os = "macos")]
pub(super) fn spawn_open_app_with_options_and_env(
    app_root: &str,
    args: &[String],
    force_new_instance: bool,
    env_pairs: &[(&str, &str)],
) -> Result<u32, String> {
    spawn_open_app_with_options_and_env_and_egress(
        app_root,
        args,
        force_new_instance,
        env_pairs,
        None,
    )
}

#[cfg(target_os = "macos")]
fn spawn_open_app_with_options_and_env_and_egress(
    app_root: &str,
    args: &[String],
    force_new_instance: bool,
    env_pairs: &[(&str, &str)],
    launch_proxy: Option<&CodexLaunchProxy>,
) -> Result<u32, String> {
    let mut cmd = Command::new("open");
    sanitize_macos_gui_launch_env(&mut cmd);
    match launch_proxy {
        None => append_managed_proxy_env_to_open_args(&mut cmd),
        Some(CodexLaunchProxy::Direct) => {}
        Some(proxy) => append_effective_proxy_env_to_open_args(&mut cmd, proxy),
    }
    for (key, value) in env_pairs {
        cmd.arg("--env").arg(format!("{}={}", key, value));
    }
    if let Some(proxy @ CodexLaunchProxy::Direct) = launch_proxy {
        append_effective_proxy_env_to_open_args(&mut cmd, proxy);
    }
    if force_new_instance {
        cmd.arg("-n");
    }
    cmd.arg("-a").arg(app_root);
    if !args.is_empty() {
        cmd.arg("--args");
        for arg in args {
            if !arg.trim().is_empty() {
                cmd.arg(arg);
            }
        }
    }
    let pid = spawn_detached_unix(&mut cmd).map_err(|e| format!("启动失败: {}", e))?;
    Ok(pid)
}

/// macOS `open -n -a` 启动 Antigravity，显式注入出口代理（账号代理优先，回落全局）。
#[cfg(target_os = "macos")]
pub(crate) fn spawn_open_app_with_antigravity_proxy(
    app_root: &str,
    args: &[String],
    force_new_instance: bool,
    proxy: &AntigravityLaunchProxy,
) -> Result<u32, String> {
    let mut cmd = Command::new("open");
    sanitize_macos_gui_launch_env(&mut cmd);
    append_antigravity_proxy_env_to_open_args(&mut cmd, proxy);
    if force_new_instance {
        cmd.arg("-n");
    }
    cmd.arg("-a").arg(app_root);
    if !args.is_empty() {
        cmd.arg("--args");
        for arg in args {
            if !arg.trim().is_empty() {
                cmd.arg(arg);
            }
        }
    }
    spawn_detached_unix(&mut cmd).map_err(|e| format!("启动失败: {}", e))
}

fn find_antigravity_process_exe() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        // Use ps to avoid sysinfo TCC dialogs on macOS
        let output = Command::new("ps")
            .args(["-axww", "-o", "pid=,command="])
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
            let _pid_str = parts.next().unwrap_or("").trim();
            let cmdline = parts.next().unwrap_or("").trim();
            let lower = cmdline.to_lowercase();
            if !lower.contains(ANTIGRAVITY_APP_CONTENTS_MARKER) {
                continue;
            }
            if lower.contains("antigravity tools.app/contents/") {
                continue;
            }
            if lower.contains("--type=") || lower.contains("crashpad_handler") {
                continue;
            }
            if let Some(exe) = extract_macos_exe_from_cmdline(cmdline) {
                return Some(std::path::PathBuf::from(exe));
            }
        }
        return None;
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut system = System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );

        let current_pid = std::process::id();

        for (pid, process) in system.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == current_pid {
                continue;
            }

            let name = process.name().to_string_lossy().to_lowercase();
            let exe_path = process
                .exe()
                .and_then(|p| p.to_str())
                .unwrap_or("")
                .to_lowercase();

            let args = process.cmd();
            let args_str = args
                .iter()
                .map(|arg| arg.to_string_lossy().to_lowercase())
                .collect::<Vec<String>>()
                .join(" ");

            let is_helper = args_str.contains("--type=")
                || name.contains("helper")
                || name.contains("plugin")
                || name.contains("renderer")
                || name.contains("gpu")
                || name.contains("crashpad")
                || name.contains("utility")
                || name.contains("audio")
                || name.contains("sandbox")
                || exe_path.contains("crashpad");

            #[cfg(target_os = "windows")]
            let is_antigravity = is_windows_antigravity_ide_main_executable(&name, &exe_path);
            #[cfg(target_os = "linux")]
            let is_antigravity = (name.contains("antigravity-ide")
                || exe_path.contains("/antigravity-ide"))
                && !name.contains("tools")
                && !exe_path.contains("tools");

            if is_antigravity && !is_helper {
                if let Some(exe) = process.exe() {
                    return Some(exe.to_path_buf());
                }
            }
        }

        None
    }
}

fn find_vscode_process_exe() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        // Use ps to avoid sysinfo TCC dialogs on macOS
        let output = Command::new("ps")
            .args(["-axww", "-o", "pid=,command="])
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
            let _pid_str = parts.next().unwrap_or("").trim();
            let cmdline = parts.next().unwrap_or("").trim();
            if let Some(executable) = vscode_macos_running_executable(cmdline) {
                return Some(executable);
            }
        }
        return None;
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut system = System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );

        let current_pid = std::process::id();

        for (pid, process) in system.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == current_pid {
                continue;
            }

            let name = process.name().to_string_lossy().to_lowercase();
            let exe_path = process
                .exe()
                .and_then(|p| p.to_str())
                .unwrap_or("")
                .to_lowercase();

            let args = process.cmd();
            let args_str = args
                .iter()
                .map(|arg| arg.to_string_lossy().to_lowercase())
                .collect::<Vec<String>>()
                .join(" ");

            let is_helper = args_str.contains("--type=")
                || name.contains("helper")
                || name.contains("renderer")
                || name.contains("gpu")
                || name.contains("crashpad")
                || name.contains("utility")
                || name.contains("audio")
                || name.contains("sandbox");

            #[cfg(target_os = "windows")]
            let is_vscode = (name == "code.exe" || exe_path.ends_with("\\code.exe")) && !is_helper;
            #[cfg(target_os = "linux")]
            let is_vscode = (name == "code" || exe_path.ends_with("/code")) && !is_helper;

            if is_vscode {
                if let Some(exe) = process.exe() {
                    return Some(exe.to_path_buf());
                }
            }
        }

        None
    }
}

#[cfg(target_os = "macos")]
fn find_codex_process_exe() -> Option<std::path::PathBuf> {
    // Use ps to avoid sysinfo TCC dialogs on macOS
    let output = Command::new("ps")
        .args(["-axww", "-o", "pid=,command="])
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
        let _pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let lower = cmdline.to_lowercase();
        if !is_codex_macos_main_process_command_line(&lower) {
            continue;
        }
        if lower.contains("--type=") || lower.contains("crashpad_handler") {
            continue;
        }
        if let Some(exe) = extract_macos_exe_from_cmdline(cmdline) {
            return Some(std::path::PathBuf::from(exe));
        }
    }
    None
}

/// 列出当前登记在案的 Codex 实例目录（含默认实例），用于按目录哈希反查进程归属。
///
/// 读不到实例列表时返回空集合：此时行为与修复前一致，仅依赖 `CODEX_HOME`。
#[cfg(target_os = "macos")]
fn known_managed_codex_homes_for_match() -> Vec<String> {
    let mut homes: Vec<String> = Vec::new();
    if let Ok(default_home) = crate::modules::codex_instance::get_default_codex_home() {
        homes.push(default_home.to_string_lossy().to_string());
    }
    if let Ok(store) = crate::modules::codex_instance::load_instance_store() {
        for instance in store.instances {
            if !instance.user_data_dir.trim().is_empty() {
                homes.push(instance.user_data_dir);
            }
        }
    }
    homes.retain(|home| !home.trim().is_empty());
    homes.sort();
    homes.dedup();
    homes
}

// 纯字符串判定，不依赖平台 API：macOS 运行时与 Linux 测试构建都需要它。
#[cfg(any(target_os = "macos", test))]
fn is_codex_macos_main_process_command_line(lower_cmdline: &str) -> bool {
    let path = lower_cmdline.trim_start_matches('"');
    let exe = path.split_once(".app/contents/macos/");
    exe.is_some_and(|(bundle, args)| {
        if !bundle.starts_with('/') || bundle.contains(" /") { return false; }
        let app = bundle.rsplit('/').next().unwrap_or(bundle);
        let bin = args.split_whitespace().next().unwrap_or("").trim_end_matches('"');
        matches!((app, bin), ("chatgpt" | "codex", "chatgpt") | ("codex", "codex"))
    })
}

/// Codex macOS 辅助进程判定（renderer / GPU / crashpad 等）。
///
/// 与修复前 `codex_macos_process_home` 内的判定列表保持一致，
/// 避免把主进程误判成 helper 或反过来。
#[cfg(any(target_os = "macos", test))]
fn is_codex_macos_helper_args(args_lower: &str) -> bool {
    args_lower.contains("--type=")
        || args_lower.contains("helper")
        || args_lower.contains("renderer")
        || args_lower.contains("gpu")
        || args_lower.contains("crashpad")
        || args_lower.contains("utility")
        || args_lower.contains("audio")
        || args_lower.contains("sandbox")
}

/// 从 Codex macOS 主进程命令行里取出它能用来匹配实例的 profile 线索。
///
/// 受管实例由 `open --env CODEX_HOME=...` 启动，但 `open` 是 launcher，`ps -Eww`
/// 只能看到 `--user-data-dir=...instances/codex-app-data/<md5>`，环境变量并不可见。
/// 因此这里把 `--user-data-dir` 一并解析出来，交给上层按哈希反查实例。
#[cfg(any(target_os = "macos", test))]
fn codex_macos_profile_hint(cmdline: &str) -> Option<CodexMacosProfileHint> {
    if !is_codex_macos_main_process_command_line(&cmdline.to_lowercase()) {
        return None;
    }
    let tokens = split_command_tokens(cmdline);
    let all_tokens = tokens.clone();
    let mut args: Vec<String> = Vec::new();
    let mut env_tokens: Vec<String> = Vec::new();
    let mut saw_env = false;
    for (idx, token) in tokens.into_iter().enumerate() {
        if idx == 0 {
            args.push(token);
            continue;
        }
        if !saw_env && is_env_token(&token) {
            saw_env = true;
            env_tokens.push(token);
            continue;
        }
        if saw_env {
            env_tokens.push(token);
        } else {
            args.push(token);
        }
    }
    let args_lower = args.join(" ").to_lowercase();
    if is_codex_macos_helper_args(&args_lower) {
        return None;
    }
    // `ps` 里环境变量以独立 token 形式出现；`extract_env_value` 兜底处理
    // 被空格拆开的 `CODEX_HOME=...`。
    let codex_home = extract_env_value_from_tokens(&env_tokens, "CODEX_HOME")
        .or_else(|| {
            env_tokens
                .iter()
                .find_map(|token| token.strip_prefix("CODEX_HOME=").map(str::to_string))
        })
        .or_else(|| extract_env_value(cmdline, "CODEX_HOME"));
    // 必须扫描全部 token：`ps` 输出里 `KEY=VALUE` 环境变量紧跟在可执行文件之后，
    // 一旦进入 env 段，后续的 `--user-data-dir` 就不再计入 `args`。
    let app_data_hash = all_tokens.iter().find_map(|token| {
        token
            .strip_prefix("--user-data-dir=")
            .and_then(codex_app_data_hash_from_user_data_dir)
    });
    Some(CodexMacosProfileHint {
        codex_home,
        app_data_hash,
    })
}

/// `.../instances/codex-app-data/<32 位十六进制>` → `<32 位十六进制>`。
///
/// 只认 cockit 自己生成的目录布局，避免把无关的 Electron profile 当成实例。
#[cfg(any(target_os = "macos", test))]
fn codex_app_data_hash_from_user_data_dir(raw: &str) -> Option<String> {
    let normalized = raw.trim().trim_end_matches('/').replace('\\', "/");
    let (parent, hash) = normalized.rsplit_once('/')?;
    if hash.len() != 32 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let parent = parent.rsplit('/').next().unwrap_or_default();
    (parent == CODEX_APP_DATA_DIR_NAME).then(|| hash.to_ascii_lowercase())
}

/// 由实例目录反推它对应的 Electron user-data 目录名（`md5(canonical(home))`）。
///
/// 与 `codex_instance::get_macos_app_user_data_dir` 使用同一规则，但只做字符串
/// 计算，不触碰文件系统之外的平台 API，便于在测试构建里复用。
#[cfg(any(target_os = "macos", test))]
fn codex_app_data_hash_for_home(home: &str) -> Option<String> {
    let trimmed = home.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = std::fs::canonicalize(trimmed)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|_| trimmed.to_string());
    Some(format!("{:x}", md5::compute(normalized.as_bytes())))
}

#[cfg(target_os = "macos")]
fn resolve_codex_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "ChatGPT")
        .or_else(|| resolve_macos_exec_path(path_str, "Codex"))
}

#[cfg(target_os = "windows")]
fn is_windows_antigravity_main_executable(name: &str, exe_path: &str) -> bool {
    (name == "antigravity ide.exe"
        || name == "antigravity.exe"
        || name == "antigravity-ide.exe"
        || exe_path.ends_with("\\antigravity ide.exe")
        || exe_path.ends_with("\\antigravity.exe")
        || exe_path.ends_with("\\antigravity-ide.exe"))
        && !exe_path.contains("crashpad")
}

#[cfg(target_os = "windows")]
fn is_windows_antigravity_ide_main_executable(name: &str, exe_path: &str) -> bool {
    (name == "antigravity ide.exe"
        || name == "antigravity-ide.exe"
        || exe_path.ends_with("\\antigravity ide.exe")
        || exe_path.ends_with("\\antigravity-ide.exe"))
        && !exe_path.contains("crashpad")
}

#[cfg(target_os = "windows")]
fn resolve_windows_antigravity_ide_custom_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if path.is_file() {
        let lower = path.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with("\\antigravity ide.exe") || lower.ends_with("\\antigravity-ide.exe") {
            return Some(path);
        }
        return None;
    }

    if path.is_dir() {
        for exe_name in ["Antigravity IDE.exe", "antigravity-ide.exe"] {
            let candidate = path.join(exe_name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(target_os = "linux")]
fn linux_antigravity_discovery_paths(
    home: Option<&Path>,
    path_env: Option<&std::ffi::OsStr>,
) -> Vec<std::path::PathBuf> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    let mut push_candidate = |candidate: PathBuf| {
        if seen.insert(candidate.clone()) {
            candidates.push(candidate);
        }
    };

    for candidate in [
        "/usr/bin/antigravity-ide",
        "/usr/local/bin/antigravity-ide",
        "/opt/antigravity-ide",
        "/usr/share/antigravity-ide",
    ] {
        push_candidate(PathBuf::from(candidate));
    }
    if let Some(home) = home {
        push_candidate(home.join(".local/bin/antigravity-ide"));
        push_candidate(home.join(".local/share/antigravity-ide"));
    }
    if let Some(path_env) = path_env {
        for directory in std::env::split_paths(path_env) {
            if directory.as_os_str().is_empty() {
                continue;
            }
            push_candidate(directory.join("antigravity-ide"));
        }
    }
    candidates
}

#[cfg(target_os = "linux")]
fn is_linux_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let Ok(path_c) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        return unsafe {
            libc::faccessat(
                libc::AT_FDCWD,
                path_c.as_ptr(),
                libc::X_OK,
                libc::AT_EACCESS,
            ) == 0
        };
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    {
        use std::os::unix::fs::PermissionsExt;
        return metadata.permissions().mode() & 0o111 != 0;
    }

    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(target_os = "linux")]
fn resolve_linux_exec_in_dir(
    path: &Path,
    dir_candidates: &[&str],
    label: &str,
) -> Result<std::path::PathBuf, String> {
    if path.is_file() {
        return is_linux_executable_file(path)
            .then(|| path.to_path_buf())
            .ok_or_else(|| format!("Linux {label} executable is not executable: {}", path.display()));
    }
    if path.is_dir() {
        return dir_candidates
            .iter()
            .map(|relative| path.join(relative))
            .find(|candidate| is_linux_executable_file(candidate))
            .ok_or_else(|| {
                format!(
                    "Linux {label} install directory does not contain an executable {}: {}",
                    dir_candidates.join(" or "),
                    path.display()
                )
            });
    }
    Err(format!("Linux {label} path does not exist: {}", path.display()))
}

#[cfg(target_os = "linux")]
fn resolve_linux_antigravity_exec_path(path: &Path) -> Result<std::path::PathBuf, String> {
    resolve_linux_exec_in_dir(path, &["antigravity-ide", "bin/antigravity-ide"], "Antigravity")
}

#[cfg(target_os = "linux")]
fn resolve_linux_antigravity_legacy_exec_path(path: &Path) -> Result<std::path::PathBuf, String> {
    resolve_linux_exec_in_dir(
        path,
        &["antigravity-app", "antigravity", "Antigravity.AppImage"],
        "Antigravity Desktop",
    )
}

#[cfg(target_os = "linux")]
fn first_linux_antigravity_executable(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find_map(|candidate| resolve_linux_antigravity_exec_path(&candidate).ok())
}

#[cfg(target_os = "linux")]
fn linux_antigravity_install_root_for_match(path: &Path) -> Option<PathBuf> {
    let file_name = path.file_name()?.to_string_lossy();
    if !file_name.eq_ignore_ascii_case("antigravity-ide") {
        return None;
    }
    let parent = path.parent()?;
    if parent
        .file_name()
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"))
        .unwrap_or(false)
    {
        return parent.parent().map(Path::to_path_buf);
    }
    Some(parent.to_path_buf())
}

#[cfg(target_os = "linux")]
fn antigravity_executable_paths_match(expected: &str, actual: &str) -> bool {
    let expected_norm = normalize_path_for_compare(expected);
    let actual_norm = normalize_path_for_compare(actual);
    if expected_norm.is_empty() || actual_norm.is_empty() {
        return false;
    }
    if expected_norm == actual_norm {
        return true;
    }

    let canon = |raw: &str, fallback: &str| {
        std::fs::canonicalize(raw)
            .map(|path| normalize_path_for_compare(&path.to_string_lossy()))
            .unwrap_or_else(|_| fallback.to_owned())
    };
    let expected_canon = canon(expected, &expected_norm);
    let actual_canon = canon(actual, &actual_norm);
    if !expected_canon.is_empty() && expected_canon == actual_canon {
        return true;
    }

    let Some(expected_root) = linux_antigravity_install_root_for_match(Path::new(&expected_canon))
    else {
        return false;
    };
    let Some(actual_root) = linux_antigravity_install_root_for_match(Path::new(&actual_canon))
    else {
        return false;
    };
    normalize_path_for_compare(&expected_root.to_string_lossy())
        == normalize_path_for_compare(&actual_root.to_string_lossy())
}

#[cfg(target_os = "linux")]
fn persisted_linux_antigravity_identity_matches(
    expected_launch: &str,
    actual_executable: &str,
    user_data_dir: Option<&str>,
    allowed_user_data_dirs: &HashSet<String>,
    allow_missing_user_data_dir: bool,
) -> bool {
    if antigravity_executable_paths_match(expected_launch, actual_executable) {
        return true;
    }
    match user_data_dir {
        Some(value) => {
            let normalized = normalize_path_for_compare(value);
            !normalized.is_empty() && allowed_user_data_dirs.contains(&normalized)
        }
        None => allow_missing_user_data_dir,
    }
}

fn antigravity_install_root_from_executable(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let is_linux_launcher = path
        .file_name()
        .map(|name| {
            name.to_string_lossy()
                .eq_ignore_ascii_case("antigravity-ide")
        })
        .unwrap_or(false);
    let is_bin_directory = parent
        .file_name()
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"))
        .unwrap_or(false);
    if is_linux_launcher && is_bin_directory {
        return parent.parent().map(Path::to_path_buf);
    }
    Some(parent.to_path_buf())
}

pub(crate) fn antigravity_install_root_from_path(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return antigravity_install_root_from_executable(path);
    }
    if path.is_dir() {
        #[cfg(target_os = "linux")]
        {
            let is_bin_directory = path
                .file_name()
                .map(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"))
                .unwrap_or(false);
            if is_bin_directory && path.join("antigravity-ide").is_file() {
                return path.parent().map(Path::to_path_buf);
            }
        }
        return Some(path.to_path_buf());
    }
    None
}

pub fn detect_antigravity_exec_path() -> Option<std::path::PathBuf> {
    if let Some(path) = find_antigravity_process_exe() {
        return Some(path);
    }

    #[cfg(target_os = "macos")]
    {
        let path = std::path::PathBuf::from(ANTIGRAVITY_APP_PATH);
        if path.exists() {
            return Some(path);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            let base = std::path::PathBuf::from(&local_appdata)
                .join("Programs")
                .join("Antigravity IDE");
            candidates.push(base.join("Antigravity IDE.exe"));
            candidates.push(base.join("antigravity-ide.exe"));
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            let base = std::path::PathBuf::from(&program_files).join("Antigravity IDE");
            candidates.push(base.join("Antigravity IDE.exe"));
            candidates.push(base.join("antigravity-ide.exe"));
        }
        if let Ok(program_files_x86) = std::env::var("PROGRAMFILES(X86)") {
            let base = std::path::PathBuf::from(&program_files_x86).join("Antigravity IDE");
            candidates.push(base.join("Antigravity IDE.exe"));
            candidates.push(base.join("antigravity-ide.exe"));
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "antigravity",
            &["Antigravity IDE.exe", "antigravity-ide.exe"],
            &["antigravity-ide"],
            &["antigravity-ide", "antigravity ide"],
            &["antigravity ide", "antigravity-ide"],
        ) {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir();
        if let Some(executable) = first_linux_antigravity_executable(
            linux_antigravity_discovery_paths(home.as_deref(), std::env::var_os("PATH").as_deref()),
        ) {
            return Some(executable);
        }
    }

    None
}

pub fn detect_antigravity_legacy_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        for candidate in [
            ANTIGRAVITY_LEGACY_APP_PATH,
            "/Applications/Antigravity.app/Contents/MacOS/Electron",
        ] {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            let base = std::path::PathBuf::from(local_appdata)
                .join("Programs")
                .join("Antigravity");
            candidates.push(base.join("Antigravity.exe"));
            candidates.push(base.join("Electron.exe"));
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            let base = std::path::PathBuf::from(program_files).join("Antigravity");
            candidates.push(base.join("Antigravity.exe"));
            candidates.push(base.join("Electron.exe"));
        }
        if let Ok(program_files_x86) = std::env::var("PROGRAMFILES(X86)") {
            let base = std::path::PathBuf::from(program_files_x86).join("Antigravity");
            candidates.push(base.join("Antigravity.exe"));
            candidates.push(base.join("Electron.exe"));
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "antigravity_legacy",
            &["Antigravity.exe", "antigravity.exe", "Electron.exe"],
            &["antigravity"],
            &["antigravity"],
            &["antigravity"],
        ) {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut candidates = vec![
            PathBuf::from("/usr/bin/antigravity-app"),
            PathBuf::from("/opt/Antigravity/antigravity-app"),
            PathBuf::from("/usr/bin/antigravity"),
            PathBuf::from("/opt/antigravity/antigravity"),
            PathBuf::from("/usr/share/antigravity/antigravity"),
        ];
        if let Some(path_env) = std::env::var_os("PATH") {
            for directory in std::env::split_paths(&path_env) {
                if !directory.as_os_str().is_empty() {
                    candidates.push(directory.join("antigravity-app"));
                }
            }
        }
        if let Some(executable) = candidates
            .into_iter()
            .find_map(|candidate| resolve_linux_antigravity_legacy_exec_path(&candidate).ok())
        {
            return Some(executable);
        }
    }

    None
}

#[cfg(target_os = "macos")]
fn resolve_vscode_macos_bundle_executable(path: &Path) -> Option<PathBuf> {
    let bundle = path.ancestors().find(|path| {
        path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    })?;
    let contents = bundle.join("Contents");
    let binaries = contents.join("MacOS");
    let metadata = plist::Value::from_file(contents.join("Info.plist")).ok();
    if let Some(executable) = metadata.as_ref()
        .and_then(plist::Value::as_dictionary)
        .and_then(|info| info.get("CFBundleExecutable"))
        .and_then(plist::Value::as_string)
    {
        let name = Path::new(executable);
        if name.file_name()? != executable {
            return None;
        }
        let binary = binaries.join(name);
        return binary.is_file().then_some(binary);
    }
    ["Code", "Electron"].into_iter()
        .map(|name| binaries.join(name))
        .find(|binary| binary.is_file())
}

#[cfg(target_os = "macos")]
fn vscode_macos_running_executable(command: &str) -> Option<PathBuf> {
    let lower = command.to_ascii_lowercase();
    if lower.contains("--type=") || lower.contains("crashpad_handler") {
        return None;
    }
    let bundle_end = lower.find(".app/contents/macos/")? + ".app".len();
    let bundle = Path::new(&command[..bundle_end]);
    if !bundle.is_absolute() {
        return None;
    }
    let name = bundle.file_name()?.to_str()?.to_ascii_lowercase();
    if !matches!(name.as_str(), "visual studio code.app" | "visual studio code - insiders.app") {
        return None;
    }
    let executable = resolve_vscode_macos_bundle_executable(bundle)?;
    let tail = command.strip_prefix(executable.to_str()?)?;
    (tail.is_empty() || tail.starts_with(char::is_whitespace)).then_some(executable)
}

#[cfg(target_os = "macos")]
fn detect_vscode_macos_application(
    system_applications: &Path,
    user_applications: Option<&Path>,
) -> Option<PathBuf> {
    ["Visual Studio Code.app", "Visual Studio Code - Insiders.app"]
        .into_iter()
        .flat_map(|name| {
            std::iter::once(system_applications)
                .chain(user_applications)
                .map(move |directory| directory.join(name))
        })
        .find_map(|bundle| resolve_vscode_macos_bundle_executable(&bundle))
}

fn detect_vscode_exec_path() -> Option<std::path::PathBuf> {
    if let Some(path) = find_vscode_process_exe() {
        return Some(path);
    }

    #[cfg(target_os = "macos")]
    {
        let user_applications = dirs::home_dir().map(|home| home.join("Applications"));
        return detect_vscode_macos_application(Path::new("/Applications"), user_applications.as_deref());
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("Microsoft VS Code")
                    .join("Code.exe"),
            );
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("VSCode")
                    .join("Code.exe"),
            );
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            candidates.push(
                std::path::PathBuf::from(program_files)
                    .join("Microsoft VS Code")
                    .join("Code.exe"),
            );
        }
        if let Ok(program_files_x86) = std::env::var("PROGRAMFILES(X86)") {
            candidates.push(
                std::path::PathBuf::from(program_files_x86)
                    .join("Microsoft VS Code")
                    .join("Code.exe"),
            );
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "vscode",
            &["Code.exe", "Code - Insiders.exe"],
            &["code", "code-insiders"],
            &["vscode", "vscode-insiders"],
            &["visual studio code", "vs code", "vscode"],
        ) {
            return Some(path);
        }
        if let Some(path) = detect_vscode_exec_path_by_registry() {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = [
            "/usr/bin/code",
            "/snap/bin/code",
            "/var/lib/flatpak/exports/bin/com.visualstudio.code",
            "/usr/local/bin/code",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
        if let Some(home) = dirs::home_dir() {
            let user_local = home.join(".local/bin/code");
            if user_local.exists() {
                return Some(user_local);
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    None
}

fn detect_codebuddy_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/CodeBuddy.app/Contents/MacOS/CodeBuddy",
            "/Applications/CodeBuddy.app/Contents/MacOS/Electron",
            "/Applications/CodeBuddy.app",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("CodeBuddy")
                    .join("CodeBuddy.exe"),
            );
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            candidates.push(
                std::path::PathBuf::from(program_files)
                    .join("CodeBuddy")
                    .join("CodeBuddy.exe"),
            );
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = [
            "/usr/bin/codebuddy",
            "/usr/local/bin/codebuddy",
            "/opt/codebuddy/codebuddy",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

fn detect_codebuddy_cn_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/WorkBuddy Code CN.app/Contents/MacOS/Electron",
            "/Applications/CodeBuddy CN.app/Contents/MacOS/CodeBuddy CN",
            "/Applications/CodeBuddy CN.app/Contents/MacOS/CodeBuddy",
            "/Applications/CodeBuddy CN.app/Contents/MacOS/Electron",
            "/Applications/CodeBuddy CN.app",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("CodeBuddy CN")
                    .join("CodeBuddy CN.exe"),
            );
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("CodeBuddy CN")
                    .join("CodeBuddy.exe"),
            );
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            candidates.push(
                std::path::PathBuf::from(&program_files)
                    .join("CodeBuddy CN")
                    .join("CodeBuddy CN.exe"),
            );
            candidates.push(
                std::path::PathBuf::from(program_files)
                    .join("CodeBuddy CN")
                    .join("CodeBuddy.exe"),
            );
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = [
            "/usr/bin/codebuddy-cn",
            "/usr/local/bin/codebuddy-cn",
            "/opt/codebuddy-cn/codebuddy-cn",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

fn detect_qoder_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut roots = vec![std::path::PathBuf::from("/Applications")];
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications"));
        }
        return ["Qoder IDE.app", "Qoder.app"]
            .into_iter()
            .flat_map(|name| roots.iter().map(move |root| root.join(name)))
            .find_map(|path| crate::modules::qoder_cn_clients::mac_global_ide_executable(&path));
    }

    #[cfg(target_os = "windows")]
    {
        let roots = [
            std::env::var_os("LOCALAPPDATA").map(|dir| std::path::PathBuf::from(dir).join("Programs")),
            std::env::var_os("PROGRAMFILES").map(std::path::PathBuf::from),
            std::env::var_os("PROGRAMFILES(X86)").map(std::path::PathBuf::from),
        ];
        return [r"Qoder IDE\Qoder IDE.exe", r"Qoder\Qoder.exe"]
            .into_iter()
            .flat_map(|name| roots.iter().flatten().map(move |root| root.join(name)))
            .find(|path| can_probe_passive_windows_path(&path.to_string_lossy()) && is_qoder_ide_executable(path));
    }

    #[cfg(target_os = "linux")]
    {
        return ["/usr/share/qoder-ide/qoder-ide", "/usr/bin/qoder-ide", "/usr/bin/qoder", "/usr/local/bin/qoder", "/opt/qoder/qoder"]
            .into_iter()
            .map(std::path::PathBuf::from)
            .find(|path| is_qoder_ide_executable(path));
    }

    #[allow(unreachable_code)]
    None
}

pub(crate) fn detect_qoder_cn_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut roots = vec![std::path::PathBuf::from("/Applications")];
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications"));
        }
        return ["Qoder CN.app", "QoderCN.app"]
            .into_iter()
            .flat_map(|name| roots.iter().map(move |root| root.join(name)))
            .find_map(|path| {
                super::qoder_cn_clients::mac_executable(&path, super::qoder_cn_clients::Client::Desktop)
            })
            .or_else(|| super::qoder_native::qoder_cn_desktop_executable(&sysinfo::System::new_all()));
    }

    #[cfg(target_os = "windows")]
    {
        let roots = [
            std::env::var_os("LOCALAPPDATA").map(|dir| std::path::PathBuf::from(dir).join("Programs")),
            std::env::var_os("PROGRAMFILES").map(std::path::PathBuf::from),
            std::env::var_os("PROGRAMFILES(X86)").map(std::path::PathBuf::from),
        ];
        let common_paths = [
            r"Qoder CN\Qoder CN.exe",
            r"Qoder CN\Qoder.exe",
            r"Qoder CN\Qoder Launcher.exe",
            r"QoderCN\Qoder CN.exe",
        ];
        if let Some(path) = common_paths
            .into_iter()
            .flat_map(|name| roots.iter().flatten().map(move |root| root.join(name)))
            .find(|path| can_probe_passive_windows_path(&path.to_string_lossy()) && path.is_file())
        {
            return Some(path);
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "Qoder CN",
            &[
                "Qoder CN.exe",
                "Qoder.exe",
                "Qoder Launcher.exe",
                "QoderLauncher.exe",
                "Electron.exe",
            ],
            &["qoder-cn"],
            &["qoder-cn"],
            &["qoder cn", "qoder-cn", "qodercn"],
        ) {
            return Some(path);
        }
        return running_qoder_cn_executable();
    }

    #[cfg(target_os = "linux")]
    {
        return ["/usr/bin/qoder-cn", "/usr/local/bin/qoder-cn", "/opt/qoder-cn/qoder-cn"]
            .into_iter()
            .map(std::path::PathBuf::from)
            .find(|path| path.is_file());
    }

    #[allow(unreachable_code)]
    None
}

/// 运行中的 CN 桌面端可执行文件。走 `qoder_native` 的判定，只有落在 CN 安装目录里的进程才算，
/// 避免把全局版 `Qoder Launcher.exe` 当成 CN 客户端。
#[cfg(target_os = "windows")]
fn running_qoder_cn_executable() -> Option<std::path::PathBuf> {
    let system = sysinfo::System::new_all();
    crate::modules::qoder_native::qoder_cn_desktop_executable(&system)
}

fn detect_zcode_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![std::path::PathBuf::from(
            "/Applications/ZCode.app/Contents/MacOS/ZCode",
        )];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications/ZCode.app/Contents/MacOS/ZCode"));
        }
        if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
            return Some(path);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates
                .push(std::path::PathBuf::from(&local_appdata).join("Programs/ZCode/ZCode.exe"));
            candidates.push(std::path::PathBuf::from(local_appdata).join("ZCode/ZCode.exe"));
        }
        for variable in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Ok(root) = std::env::var(variable) {
                candidates.push(std::path::PathBuf::from(root).join("ZCode/ZCode.exe"));
            }
        }
        if let Some(path) = candidates
            .into_iter()
            .find(|path| can_probe_passive_windows_path(&path.to_string_lossy()) && path.is_file())
        {
            return Some(path);
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "ZCode",
            &["ZCode.exe"],
            &["zcode"],
            &["zcode"],
            &["zcode", "z.ai"],
        ) {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        for candidate in [
            "/usr/bin/zcode",
            "/usr/local/bin/zcode",
            "/opt/ZCode/zcode",
            "/opt/zcode/zcode",
            "/snap/bin/zcode",
        ] {
            let path = std::path::PathBuf::from(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
        if let Some(home) = dirs::home_dir() {
            let path = home.join(".local/bin/zcode");
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

fn detect_zed_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/Zed.app/Contents/MacOS/zed",
            "/Applications/Zed.app",
            "/usr/local/bin/zed",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("Zed")
                    .join("Zed.exe"),
            );
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            candidates.push(
                std::path::PathBuf::from(program_files)
                    .join("Zed")
                    .join("Zed.exe"),
            );
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = ["/usr/bin/zed", "/usr/local/bin/zed", "/opt/zed/zed"];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

fn detect_trae_exec_path() -> Option<std::path::PathBuf> {
    detect_trae_exec_path_for_platform(crate::modules::trae_account::TraePlatformKind::Trae)
}

fn detect_trae_exec_path_for_platform(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let app_root = format!("/Applications/{}", platform.macos_app_name());
        let candidates = [
            format!("{}/Contents/MacOS/Trae", app_root),
            format!("{}/Contents/MacOS/Electron", app_root),
            app_root,
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        let app_dir = platform.app_support_dir_name();
        let exe_names: &[&str] = match platform {
            crate::modules::trae_account::TraePlatformKind::Trae => &["Trae.exe"],
            crate::modules::trae_account::TraePlatformKind::TraeSolo => {
                &["TRAE SOLO.exe", "Trae.exe", "Electron.exe"]
            }
            crate::modules::trae_account::TraePlatformKind::TraeCn => {
                &["Trae CN.exe", "Trae.exe", "Electron.exe"]
            }
            crate::modules::trae_account::TraePlatformKind::TraeSoloCn => {
                &["TRAE SOLO CN.exe", "Trae.exe", "Electron.exe"]
            }
        };
        for base_path in crate::modules::trae_account::windows_trae_install_base_paths(platform) {
            if base_path.is_file() {
                candidates.push(base_path);
                continue;
            }
            for exe_name in exe_names {
                candidates.push(base_path.join(exe_name));
            }
        }
        let current = config::get_user_config();
        let configured_scan_roots = trae_configured_app_scan_roots(&current, platform);
        if !configured_scan_roots.trim().is_empty() {
            for root in
                expand_windows_scan_roots(parse_windows_scan_roots(Some(configured_scan_roots)))
            {
                for exe_name in exe_names {
                    if root
                        .file_name()
                        .and_then(|value| value.to_str())
                        .map(|value| value.eq_ignore_ascii_case(app_dir))
                        .unwrap_or(false)
                    {
                        candidates.push(root.join(exe_name));
                    }
                    candidates.push(root.join(app_dir).join(exe_name));
                }
            }
        }
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            for exe_name in exe_names {
                candidates.push(
                    std::path::PathBuf::from(&local_appdata)
                        .join("Programs")
                        .join(app_dir)
                        .join(exe_name),
                );
            }
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            for exe_name in exe_names {
                candidates.push(
                    std::path::PathBuf::from(&program_files)
                        .join(app_dir)
                        .join(exe_name),
                );
            }
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy())
                && candidate.exists()
                && windows_trae_candidate_matches_platform(&candidate, platform)
            {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates: &[&str] = match platform {
            crate::modules::trae_account::TraePlatformKind::Trae => {
                &["/usr/bin/trae", "/usr/local/bin/trae", "/opt/trae/trae"]
            }
            crate::modules::trae_account::TraePlatformKind::TraeSolo => &[
                "/usr/bin/trae-solo",
                "/usr/local/bin/trae-solo",
                "/opt/trae-solo/trae-solo",
            ],
            crate::modules::trae_account::TraePlatformKind::TraeCn => &[
                "/usr/bin/trae-cn",
                "/usr/local/bin/trae-cn",
                "/opt/trae-cn/trae-cn",
            ],
            crate::modules::trae_account::TraePlatformKind::TraeSoloCn => &[
                "/usr/bin/trae-solo-cn",
                "/usr/local/bin/trae-solo-cn",
                "/opt/trae-solo-cn/trae-solo-cn",
            ],
        };
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

fn detect_workbuddy_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let system = PathBuf::from("/Applications/WorkBuddy.app");
        let user = dirs::home_dir().map(|home| home.join("Applications/WorkBuddy.app"));
        for bundle in std::iter::once(system).chain(user) {
            if let Some(executable) = resolve_workbuddy_macos_exec_path(&bundle.to_string_lossy()) {
                if !workbuddy_install_is_international(&executable) {
                    return Some(executable);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                std::path::PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("WorkBuddy")
                    .join("WorkBuddy.exe"),
            );
        }
        if let Ok(program_files) = std::env::var("PROGRAMFILES") {
            candidates.push(
                std::path::PathBuf::from(program_files)
                    .join("WorkBuddy")
                    .join("WorkBuddy.exe"),
            );
        }
        for candidate in candidates {
            if can_probe_passive_windows_path(&candidate.to_string_lossy())
                && candidate.is_file()
                && !workbuddy_install_is_international(&candidate)
            {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = [
            "/usr/bin/workbuddy",
            "/usr/local/bin/workbuddy",
            "/opt/workbuddy/workbuddy",
        ];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

#[cfg(target_os = "macos")]
fn resolve_codebuddy_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["CodeBuddy", "Electron"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name.contains("codebuddy") || file_name == "electron" {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_codebuddy_cn_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        // The 5.1 update renames the app bundle but keeps the same bundle ID and data root.
        let app_root_path = if app_root_path.file_name().is_some_and(|name| name == "CodeBuddy CN.app")
            && !app_root_path.exists()
        {
            app_root_path.with_file_name("WorkBuddy Code CN.app")
        } else {
            app_root_path
        };
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["CodeBuddy CN", "CodeBuddy", "Electron"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name.contains("codebuddy") || file_name == "electron" {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_qoder_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["Qoder", "Electron"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name.contains("qoder") || file_name == "electron" {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_zed_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["zed", "Zed"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name == "zed" || file_name.contains("zed") {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_trae_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["Trae", "Electron"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name.contains("trae") || file_name == "electron" {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_workbuddy_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let app_root_path = std::path::PathBuf::from(&app_root);
        let macos_dir = app_root_path.join("Contents").join("MacOS");

        for binary_name in ["WorkBuddy", "Electron"] {
            let candidate = macos_dir.join(binary_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        if let Ok(entries) = std::fs::read_dir(&macos_dir) {
            let mut fallback: Option<std::path::PathBuf> = None;
            for entry in entries.flatten() {
                let candidate = entry.path();
                if !candidate.is_file() {
                    continue;
                }
                let file_name = candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if file_name.contains("crashpad") || file_name.contains("helper") {
                    continue;
                }
                if file_name.contains("workbuddy") || file_name == "electron" {
                    return Some(candidate);
                }
                if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
            if let Some(candidate) = fallback {
                return Some(candidate);
            }
        }
    }

    if path.is_file() {
        return Some(path);
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn resolve_qoder_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "Qoder")
}

#[cfg(not(target_os = "macos"))]
fn resolve_zed_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "zed")
}

#[cfg(not(target_os = "macos"))]
fn resolve_trae_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "Trae")
}

#[cfg(not(target_os = "macos"))]
fn resolve_workbuddy_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "WorkBuddy")
}

#[cfg(not(target_os = "macos"))]
fn resolve_codebuddy_cn_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "CodeBuddy CN")
}

#[cfg(not(target_os = "macos"))]
fn resolve_codebuddy_macos_exec_path(path_str: &str) -> Option<std::path::PathBuf> {
    resolve_macos_exec_path(path_str, "CodeBuddy")
}

/// 商店版 Codex 桌面端在 `InstallLocation` 下的约定相对路径，取自 `AppxManifest.xml`
/// 里 `Application Id="App"` 的 `Executable`。
#[cfg(target_os = "windows")]
const CODEX_STORE_GUI_RELATIVE_EXE: &str = r"app\ChatGPT.exe";

/// 只接受商店版 Codex 桌面端的主界面程序 `ChatGPT.exe`。
///
/// 同一个包目录里还有 `app\Codex.exe`（另一个 GUI 二进制，不是启动入口）与
/// `app\resources\codex.exe`（CLI），都不能当官方桌面端的启动路径。
#[cfg(any(target_os = "windows", test))]
fn is_chatgpt_store_gui_exe(path: &std::path::Path) -> bool {
    // 测试会在非 Windows 平台构造 Windows 风格路径，Unix 下 `Path::file_name()`
    // 不把 `\` 当分隔符，会返回整串；这里按两种分隔符取最后一段。
    path.to_string_lossy()
        .rsplit(|value| value == '\\' || value == '/')
        .next()
        .is_some_and(|value| value.eq_ignore_ascii_case("ChatGPT.exe"))
}

/// Read only the PE headers. A desktop path must not resolve to a console CLI,
/// DLL or script merely because its filename exists.
#[cfg(target_os = "windows")]
pub(crate) fn windows_executable_has_gui_subsystem(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let check = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos)?;
        if &dos[..2] != b"MZ" {
            return Ok(false);
        }
        let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
        file.seek(SeekFrom::Start(u64::from(offset)))?;
        let mut pe = [0u8; 94];
        file.read_exact(&mut pe)?;
        let magic = u16::from_le_bytes([pe[24], pe[25]]);
        let characteristics = u16::from_le_bytes([pe[22], pe[23]]);
        Ok(&pe[..4] == b"PE\0\0"
            && matches!(magic, 0x10b | 0x20b)
            && u16::from_le_bytes([pe[92], pe[93]]) == 2
            && characteristics & 0x2000 == 0)
    };
    check().unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn is_usable_codex_windows_gui_path(path: &Path) -> bool {
    is_chatgpt_store_gui_exe(path) && windows_executable_has_gui_subsystem(path)
}

/// 读取 `AppxManifest.xml` 中桌面主程序的 `Executable`，不假定 Application Id。
#[cfg(target_os = "windows")]
fn appx_manifest_gui_executable(install_location: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(install_location.join("AppxManifest.xml")).ok()?;
    appx_manifest_gui_executable_from_text(&String::from_utf8_lossy(&bytes))
}

#[cfg(any(target_os = "windows", test))]
fn appx_manifest_gui_executable_from_text(text: &str) -> Option<String> {
    codex_manifest_gui_entry(text, |_| true).map(|(_, executable)| executable)
}

// OpenAI.Codex 26.1215.4371.0 registers the companion with --open-skydive
// against the same ChatGPT.exe. It is not the desktop launch target.
#[cfg(any(target_os = "windows", test))]
const CODEX_SKYDIVE_APP_ID: &str = "Skydive";

#[cfg(any(target_os = "windows", test))]
fn codex_manifest_gui_entry(
    text: &str,
    matches_path: impl Fn(&str) -> bool,
) -> Option<(String, String)> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(text);
    let mut matched = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == b"Application" =>
            {
                let mut id = None;
                let mut executable = None;
                for attribute in element.attributes() {
                    let attribute = attribute.ok()?;
                    let value = attribute.decode_and_unescape_value(reader.decoder()).ok()?;
                    match attribute.key.as_ref() {
                        b"Id" => id = Some(value.into_owned()),
                        b"Executable" => executable = Some(value.into_owned()),
                        _ => {}
                    }
                }
                if let (Some(id), Some(executable)) = (id, executable) {
                    if !id.trim().is_empty()
                        && !id.eq_ignore_ascii_case(CODEX_SKYDIVE_APP_ID)
                        && is_chatgpt_store_gui_exe(Path::new(&executable))
                        && !executable.contains(':')
                        && !executable.starts_with(['/', '\\'])
                        && !executable.split(['/', '\\']).any(|part| part == "..")
                        && matches_path(&executable)
                    {
                        if matched.is_some() {
                            return None;
                        }
                        matched = Some((id, executable));
                    }
                }
            }
            Event::Eof => return matched,
            _ => {}
        }
    }
}

/// 在给定 `InstallLocation` 下解析商店版桌面端主程序，只返回 `ChatGPT.exe`。
#[cfg(target_os = "windows")]
fn codex_store_gui_exe_in(install_location: &std::path::Path) -> Option<std::path::PathBuf> {
    if let Some(relative) = appx_manifest_gui_executable(install_location) {
        let candidate = install_location.join(relative.replace('/', "\\"));
        if is_chatgpt_store_gui_exe(&candidate) && candidate.is_file() {
            return Some(candidate);
        }
    }

    let fallback = install_location.join(CODEX_STORE_GUI_RELATIVE_EXE);
    if is_chatgpt_store_gui_exe(&fallback) && fallback.is_file() {
        return Some(fallback);
    }
    None
}

/// 一个「当前用户已注册」的商店版 Codex 包。
#[cfg(target_os = "windows")]
struct CodexStorePackage {
    family_name: String,
    install_location: std::path::PathBuf,
}

/// 列出当前用户已注册的商店版 Codex 包（稳定版优先，同渠道按版本排序）。
///
/// 只读包注册信息：不扫描 WindowsApps 目录（普通用户会被拒，且带 `-Filter` 时可能
/// 静默返回空），也不依赖客户端是否正在运行。PFN 一并输出，便于日志和后续匹配。
#[cfg(target_os = "windows")]
fn codex_store_packages() -> Vec<CodexStorePackage> {
    let script = r#"$names = @('OpenAI.Codex', 'OpenAI.ChatGPT', 'OpenAI.ChatGPT-Desktop', 'OpenAI.CodexBeta')
$pkgs = @()
foreach ($name in $names) {
  $pkgs += @(Get-AppxPackage -Name $name -ErrorAction SilentlyContinue)
}
if ($pkgs.Count -eq 0) {
  $pkgs = @(Get-AppxPackage -ErrorAction SilentlyContinue |
    Where-Object {
      $_.PackageFamilyName -like 'OpenAI.Codex*' -or
      $_.PackageFamilyName -like 'OpenAI.ChatGPT*'
    })
}
$pkgs |
  Where-Object { $_.InstallLocation -and $_.PackageFamilyName } |
  Sort-Object -Property @{ Expression = { if ($_.Name -ieq 'OpenAI.CodexBeta') { 1 } else { 0 } } },
                        @{ Expression = { $_.Version }; Descending = $true } |
  ForEach-Object { Write-Output ([string]$_.PackageFamilyName + '|' + [string]$_.InstallLocation.Trim()) }"#;

    let mut packages = Vec::new();
    let Ok(output) =
        powershell_output_with_timeout(&["-Command", script], WINDOWS_PROCESS_PROBE_TIMEOUT)
    else {
        crate::modules::logger::log_warn(
            "[Path Detect] 读取商店包注册信息失败（PowerShell 调用失败）",
        );
        return packages;
    };
    if !output.status.success() {
        crate::modules::logger::log_warn(&format!(
            "[Path Detect] 读取商店包注册信息失败: status={}, stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
        return packages;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim().trim_matches('"');
        if line.is_empty() {
            continue;
        }
        let Some((family_name, install_location)) = line.split_once('|') else {
            continue;
        };
        let family_name = family_name.trim();
        let install_location = install_location.trim();
        if family_name.is_empty() || install_location.is_empty() {
            continue;
        }
        packages.push(CodexStorePackage {
            family_name: family_name.to_string(),
            install_location: std::path::PathBuf::from(install_location),
        });
    }
    packages
}

/// 解析「当前用户已注册的商店版 Codex 桌面端」主程序路径，只返回 `ChatGPT.exe`。
#[cfg(target_os = "windows")]
fn detect_codex_store_gui_exe() -> Option<std::path::PathBuf> {
    for package in codex_store_packages() {
        if let Some(exe) = codex_store_gui_exe_in(&package.install_location)
            .filter(|path| is_usable_codex_windows_gui_path(path))
        {
            crate::modules::logger::log_info(&format!(
                "[Path Detect] codex store hit: pfn={} install_location={} exe={}",
                package.family_name,
                package.install_location.to_string_lossy(),
                exe.to_string_lossy()
            ));
            return Some(exe);
        }
        crate::modules::logger::log_warn(&format!(
            "[Path Detect] 商店包 {} 的安装目录里没有可用的 ChatGPT.exe: {}",
            package.family_name,
            package.install_location.to_string_lossy()
        ));
    }
    None
}

const CODEX_MANAGED_STORE_LAUNCH_UNSAFE_PREFIX: &str = "CODEX_MANAGED_STORE_LAUNCH_UNSAFE:";

fn codex_managed_store_launch_unsafe_error(
    direct_error: &str,
    powershell_error: &str,
    diagnostics: &str,
) -> String {
    format!(
        "{}direct_error={}; powershell_error={}{}",
        CODEX_MANAGED_STORE_LAUNCH_UNSAFE_PREFIX,
        direct_error,
        powershell_error,
        if diagnostics.trim().is_empty() {
            String::new()
        } else {
            format!("; {}", diagnostics.trim())
        }
    )
}

pub(crate) fn detect_codex_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        if let Some(path) = find_codex_process_exe() {
            return Some(path);
        }
        let path = std::path::PathBuf::from(CODEX_CHATGPT_APP_PATH);
        if path.exists() {
            return Some(path);
        }
        let path = std::path::PathBuf::from(CODEX_APP_PATH);
        if path.exists() {
            return Some(path);
        }
    }

    #[cfg(target_os = "windows")]
    {
        // 只按当前用户「已注册」的商店包解析：不扫描 WindowsApps 目录（普通用户会被拒，
        // 带 -Filter 的枚举还可能静默返回空），也不依赖客户端此刻是否正在运行。
        if let Some(path) = detect_codex_store_gui_exe() {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        for candidate in linux_codex_discovery_paths(
            dirs::home_dir().as_deref(),
            std::env::var_os("PATH").as_deref(),
        ) {
            if is_linux_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(target_os = "linux")]
fn linux_codex_discovery_paths(
    home: Option<&Path>,
    path_env: Option<&std::ffi::OsStr>,
) -> Vec<std::path::PathBuf> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    let mut push_candidate = |candidate: PathBuf| {
        if seen.insert(candidate.clone()) {
            candidates.push(candidate);
        }
    };

    for candidate in [
        "/usr/bin/chatgpt",
        "/usr/local/bin/chatgpt",
        "/usr/lib/chatgpt/ChatGPT",
        "/opt/chatgpt/ChatGPT",
    ] {
        push_candidate(PathBuf::from(candidate));
    }
    if let Some(home) = home {
        push_candidate(home.join(".local/bin/chatgpt"));
    }
    if let Some(path_env) = path_env {
        for directory in std::env::split_paths(path_env) {
            if !directory.as_os_str().is_empty() {
                push_candidate(directory.join("chatgpt"));
            }
        }
    }
    candidates
}

/// macOS / Linux 的启动路径探测并写回；Windows 走 `resolve_codex_launch_path` 里的
/// 「商店包解析 + 写回」分支，不再需要这个包装函数。
#[cfg(not(target_os = "windows"))]
fn detect_and_save_codex_launch_path() -> Option<std::path::PathBuf> {
    let expected_current = config::get_user_config().codex_app_path;
    let detected = detect_codex_exec_path()?;
    update_app_path_in_config("codex", &detected, &expected_current);
    Some(detected)
}

#[cfg(any(target_os = "windows", test))]
fn normalized_windows_path_text(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase()
}

#[cfg(target_os = "windows")]
fn is_windowsapps_launch_path(path: &Path) -> bool {
    normalized_windows_path_text(path).contains("\\windowsapps\\")
}

#[cfg(target_os = "windows")]
fn is_legacy_codex_store_launch_path(path: &Path) -> bool {
    let normalized = normalized_windows_path_text(path);
    normalized.ends_with("\\codex.exe") && normalized.contains("\\windowsapps\\openai.codex_")
}

#[cfg(target_os = "windows")]
fn is_chatgpt_windows_launch_path(path: &Path) -> bool {
    normalized_windows_path_text(path).ends_with("\\chatgpt.exe")
}

#[cfg(target_os = "macos")]
fn normalized_macos_codex_path_text(path: &Path) -> String {
    path.to_string_lossy()
        .trim()
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

#[cfg(target_os = "macos")]
fn is_official_legacy_codex_macos_path(path: &Path) -> bool {
    matches!(
        normalized_macos_codex_path_text(path).as_str(),
        "/applications/codex.app" | "/applications/codex.app/contents/macos/codex"
    )
}

#[cfg(target_os = "macos")]
fn is_official_chatgpt_macos_path(path: &Path) -> bool {
    matches!(
        normalized_macos_codex_path_text(path).as_str(),
        "/applications/chatgpt.app" | "/applications/chatgpt.app/contents/macos/chatgpt"
    )
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn should_migrate_legacy_codex_launch_path(current: &Path, detected: &Path) -> bool {
    let mut should_migrate = false;

    #[cfg(target_os = "windows")]
    {
        should_migrate |=
            is_legacy_codex_store_launch_path(current) && is_chatgpt_windows_launch_path(detected);
    }

    #[cfg(target_os = "macos")]
    {
        should_migrate |= is_official_legacy_codex_macos_path(current)
            && is_official_chatgpt_macos_path(detected);
    }

    should_migrate
}

/// 只有旧官方 Codex 安装路径才需要继续执行 ChatGPT 路径迁移探测。
///
/// `detect_codex_exec_path` 在 Windows 上可能调用 PowerShell/Get-AppxPackage；
/// 已迁移的 ChatGPT 路径和用户自定义路径不需要反复承担这项开销。
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn should_probe_legacy_codex_launch_path(current: &Path) -> bool {
    let mut should_probe = false;

    #[cfg(target_os = "windows")]
    {
        should_probe |= is_legacy_codex_store_launch_path(current);
    }

    #[cfg(target_os = "macos")]
    {
        should_probe |= is_official_legacy_codex_macos_path(current);
    }

    should_probe
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn migrate_legacy_codex_launch_path(custom_path: &str) -> Option<std::path::PathBuf> {
    let current_path = std::path::PathBuf::from(custom_path);
    if !should_probe_legacy_codex_launch_path(&current_path) {
        return None;
    }
    let detected = detect_codex_exec_path()?;
    if !should_migrate_legacy_codex_launch_path(&current_path, &detected) {
        return None;
    }

    update_app_path_in_config("codex", &detected, custom_path);
    crate::modules::logger::log_info(&format!(
        "[Path Detect] migrated legacy Codex launch path to ChatGPT: old={} new={}",
        current_path.to_string_lossy(),
        detected.to_string_lossy()
    ));
    Some(detected)
}

#[cfg(windows)]
pub(crate) fn windows_opencode_install_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        let programs = PathBuf::from(local_appdata).join("Programs");
        for folder in ["@opencodedesktop", "OpenCode"] {
            candidates.push(programs.join(folder).join("OpenCode.exe"));
        }
    }
    if let Some(program_files) = std::env::var_os("PROGRAMFILES") {
        candidates.push(PathBuf::from(program_files).join("OpenCode/OpenCode.exe"));
    }
    candidates
}

fn detect_opencode_exec_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let candidate = std::path::PathBuf::from("/Applications/OpenCode.app");
        if candidate.exists() {
            return Some(candidate);
        }
    }

    #[cfg(target_os = "windows")]
    {
        for candidate in windows_opencode_install_candidates() {
            if can_probe_passive_windows_path(&candidate.to_string_lossy()) && candidate.exists() {
                return Some(candidate);
            }
        }
        if let Some(path) = detect_windows_exec_path_by_signatures(
            "opencode",
            &["OpenCode.exe", "opencode.exe"],
            &["opencode"],
            &["opencode"],
            &["opencode", "open code"],
        ) {
            return Some(path);
        }
    }

    #[cfg(target_os = "linux")]
    {
        let candidates = ["/usr/bin/opencode", "/opt/opencode/opencode"];
        for candidate in candidates {
            let path = std::path::PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopLaunchPath {
    pub configured_path: Option<String>,
    pub resolved_path: Option<std::path::PathBuf>,
    pub uses_configured_path: bool,
}

pub(crate) fn detect_preview_desktop_path(app: &str) -> Option<std::path::PathBuf> {
    match app {
        "antigravity" | "antigravity_ide" => detect_antigravity_exec_path(),
        "antigravity_legacy" => detect_antigravity_legacy_exec_path(),
        "codebuddy" => detect_codebuddy_exec_path(),
        "codebuddy_cn" => detect_codebuddy_cn_exec_path(),
        _ => None,
    }
}

pub(crate) fn inspect_preview_desktop_path(app: &str) -> Option<DesktopLaunchPath> {
    let current = config::get_user_config();
    let configured_path = normalize_custom_path(Some(match app {
        "antigravity" | "antigravity_ide" => &current.antigravity_app_path,
        "antigravity_legacy" => &current.antigravity_legacy_app_path,
        "codebuddy" => &current.codebuddy_app_path,
        "codebuddy_cn" => &current.codebuddy_cn_app_path,
        _ => return None,
    }));
    let configured_executable = configured_path.as_deref().and_then(|path| match app {
        "codebuddy" => resolve_codebuddy_macos_exec_path(path),
        "codebuddy_cn" => resolve_codebuddy_cn_macos_exec_path(path),
        _ => resolve_antigravity_configured_path(path, app == "antigravity_legacy"),
    });
    let uses_configured_path = configured_executable.is_some();
    let resolved_path = configured_executable.or_else(|| detect_preview_desktop_path(app));
    Some(DesktopLaunchPath {
        configured_path,
        resolved_path,
        uses_configured_path,
    })
}

fn resolve_antigravity_configured_path(custom: &str, legacy: bool) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        resolve_macos_antigravity_custom_path(Path::new(custom), legacy)
    }

    #[cfg(target_os = "linux")]
    {
        let executable = if legacy {
            resolve_linux_antigravity_legacy_exec_path(Path::new(custom)).ok()?
        } else {
            resolve_linux_antigravity_exec_path(Path::new(custom)).ok()?
        };
        if legacy {
            let actual = executable.canonicalize().unwrap_or_else(|_| executable.clone());
            if linux_antigravity_install_root_for_match(&executable).is_some()
                || linux_antigravity_install_root_for_match(&actual).is_some()
            {
                return None;
            }
        }
        Some(executable)
    }

    #[cfg(target_os = "windows")]
    {
        if !legacy {
            return resolve_windows_antigravity_ide_custom_path(custom);
        }
        let path = std::path::PathBuf::from(custom);
        let lower = custom.to_ascii_lowercase().replace(['-', '_'], " ");
        if lower.contains("antigravity ide") {
            return None;
        }
        let names = ["Antigravity.exe", "Electron.exe"];
        if path.is_file() {
            let known_name = path.file_name().is_some_and(|name| {
                names.iter().any(|exe| name.to_string_lossy().eq_ignore_ascii_case(exe))
            });
            return (known_name || lower.contains("antigravity")).then_some(path);
        }
        names.into_iter().map(|name| path.join(name)).find(|candidate| candidate.is_file())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        if legacy { None } else { resolve_macos_exec_path(custom, "Electron") }
    }
}

pub(crate) fn resolve_antigravity_launch_path() -> Result<std::path::PathBuf, String> {
    inspect_preview_desktop_path("antigravity")
        .and_then(|path| path.resolved_path)
        .ok_or_else(|| app_path_missing_error("antigravity"))
}

pub fn ensure_antigravity_launch_path_configured() -> Result<(), String> {
    resolve_antigravity_launch_path().map(|_| ())
}

pub(crate) fn resolve_antigravity_legacy_launch_path() -> Result<std::path::PathBuf, String> {
    inspect_preview_desktop_path("antigravity_legacy")
        .and_then(|path| path.resolved_path)
        .ok_or_else(|| app_path_missing_error("antigravity_legacy"))
}

pub fn ensure_antigravity_legacy_launch_path_configured() -> Result<(), String> {
    resolve_antigravity_legacy_launch_path().map(|_| ())
}

pub fn ensure_vscode_launch_path_configured() -> Result<(), String> {
    if config::get_user_config().vscode_app_path.trim().is_empty() {
        detect_and_save_app_path("vscode", false);
    }
    resolve_vscode_launch_path().map(|_| ())
}

pub fn ensure_codex_launch_path_configured() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        // A StartApps alias alone is not a usable desktop executable. Use the
        // same configured-path/registered-package resolver as the launch flow.
        return resolve_codex_launch_path().map(|_| ());
    }

    #[cfg(not(target_os = "windows"))]
    {
        if resolve_codex_launch_path().is_ok() {
            return Ok(());
        }
        if detect_and_save_app_path("codex", true).is_some() {
            return Ok(());
        }
        resolve_codex_launch_path().map(|_| ())
    }
}

pub fn ensure_codebuddy_launch_path_configured() -> Result<(), String> {
    resolve_codebuddy_launch_path().map(|_| ())
}

pub fn ensure_codebuddy_cn_launch_path_configured() -> Result<(), String> {
    resolve_codebuddy_cn_launch_path().map(|_| ())
}

pub fn ensure_trae_launch_path_configured() -> Result<(), String> {
    resolve_trae_launch_path().map(|_| ())
}

pub fn ensure_workbuddy_launch_path_configured() -> Result<(), String> {
    resolve_workbuddy_launch_path().map(|_| ())
}

/// MiniMax Code 客户端 exe 解析。
///
/// 直接复用账号模块里的解析器（配置覆盖 → 常见安装路径），避免两份候选逻辑漂移。
/// 解析失败时回填用户配置，保持与其它平台一致的行为。
pub(crate) fn resolve_minimax_code_launch_path() -> Result<std::path::PathBuf, String> {
    crate::modules::minimax_code_account::resolve_minimax_code_launch_path()
}

pub fn ensure_minimax_code_launch_path_configured() -> Result<(), String> {
    resolve_minimax_code_launch_path().map(|_| ())
}

#[cfg(target_os = "macos")]
fn resolve_macos_vscode_executable(path: &str) -> Option<PathBuf> {
    ["Code", "Electron"]
        .into_iter()
        .find_map(|binary| resolve_macos_exec_path(path, binary).filter(|path| path.is_file()))
}

fn resolve_vscode_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().vscode_app_path)) {
        #[cfg(target_os = "macos")]
        {
            if let Some(exec) = resolve_macos_vscode_executable(&custom) {
                return Ok(exec);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Some(exec) = resolve_macos_exec_path(&custom, "Electron") {
                return Ok(exec);
            }
        }
        return Err(app_path_missing_error("vscode"));
    }

    Err(app_path_missing_error("vscode"))
}

fn resolve_codebuddy_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().codebuddy_app_path))
    {
        if let Some(exec) = resolve_codebuddy_macos_exec_path(&custom) {
            return Ok(exec);
        }
        return Err(app_path_missing_error("codebuddy"));
    }

    if let Some(detected) = detect_codebuddy_exec_path() {
        let detected_str = detected.to_string_lossy();
        if let Some(exec) = resolve_codebuddy_macos_exec_path(&detected_str) {
            return Ok(exec);
        }
        #[cfg(target_os = "macos")]
        if detected.is_file() {
            return Ok(detected);
        }
        #[cfg(not(target_os = "macos"))]
        if detected.exists() {
            return Ok(detected);
        }
    }

    Err(app_path_missing_error("codebuddy"))
}

#[cfg(target_os = "macos")]
fn codebuddy_cn_main_matches(command: &str, expected: &str) -> bool {
    command.strip_prefix(expected).is_some_and(|args| {
        (args.is_empty() || args.starts_with(char::is_whitespace))
            && !is_helper_command_line(&args.to_ascii_lowercase())
    })
}

#[cfg(all(target_os = "macos", test))]
#[test]
fn codebuddy_cn_follows_renamed_bundle_and_matches_only_its_main_process() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("CodeBuddy CN.app");
    let new = dir
        .path()
        .join("WorkBuddy Code CN.app/Contents/MacOS/Electron");
    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    std::fs::write(&new, []).unwrap();
    assert_eq!(
        resolve_codebuddy_cn_macos_exec_path(&old.to_string_lossy()),
        Some(new.clone())
    );
    let expected = new.to_string_lossy();
    assert!(codebuddy_cn_main_matches(&expected, &expected));
    assert!(codebuddy_cn_main_matches(
        &format!("{expected} --user-data-dir=/tmp/cn"),
        &expected
    ));
    assert!(!codebuddy_cn_main_matches(
        &format!("{expected} --type=renderer"),
        &expected
    ));
    assert!(!codebuddy_cn_main_matches(
        &format!("other {expected}"),
        &expected
    ));
    assert!(!codebuddy_cn_main_matches(
        "/Applications/CodeBuddy.app/Contents/MacOS/Electron",
        &expected
    ));
    assert!(!codebuddy_cn_main_matches(
        "/Applications/WorkBuddy.app/Contents/MacOS/Electron",
        &expected
    ));
    let legacy = old.join("Contents/MacOS/Electron");
    std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    std::fs::write(&legacy, []).unwrap();
    assert_eq!(
        resolve_codebuddy_cn_macos_exec_path(&old.to_string_lossy()),
        Some(legacy)
    );
}

fn resolve_codebuddy_cn_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) =
        normalize_custom_path(Some(&config::get_user_config().codebuddy_cn_app_path))
    {
        if let Some(exec) = resolve_codebuddy_cn_macos_exec_path(&custom) {
            return Ok(exec);
        }
        return Err(app_path_missing_error("codebuddy_cn"));
    }

    if let Some(detected) = detect_codebuddy_cn_exec_path() {
        let detected_str = detected.to_string_lossy();
        if let Some(exec) = resolve_codebuddy_cn_macos_exec_path(&detected_str) {
            return Ok(exec);
        }
        #[cfg(target_os = "macos")]
        if detected.is_file() {
            return Ok(detected);
        }
        #[cfg(not(target_os = "macos"))]
        if detected.exists() {
            return Ok(detected);
        }
    }

    Err(app_path_missing_error("codebuddy_cn"))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn is_qoder_ide_executable(path: &std::path::Path) -> bool {
    if !crate::commands::cli_launch_path::executable_file(path) {
        return false;
    }
    let executable = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if path.file_name().is_some_and(|name| {
        name.eq_ignore_ascii_case(if cfg!(windows) { "Qoder IDE.exe" } else { "qoder-ide" })
    }) {
        return true;
    }
    executable.parent().is_some_and(|dir| dir.join("resources/app/product.json").is_file())
        && executable.file_stem().is_some_and(|name| name.eq_ignore_ascii_case("qoder"))
}

pub(crate) fn qoder_ide_launch_candidate(configured: Option<&str>) -> Option<std::path::PathBuf> {
    if let Some(custom) = normalize_custom_path(configured) {
        #[cfg(target_os = "macos")]
        return crate::modules::qoder_cn_clients::mac_global_ide_executable(std::path::Path::new(&custom));
        #[cfg(not(target_os = "macos"))]
        return {
            let path = std::path::PathBuf::from(custom);
            is_qoder_ide_executable(&path).then_some(path)
        };
    }
    detect_qoder_exec_path()
}

pub(crate) fn resolve_qoder_launch_path() -> Result<std::path::PathBuf, String> {
    qoder_ide_launch_candidate(Some(&config::get_user_config().qoder_app_path))
        .ok_or_else(|| app_path_missing_error("qoder"))
}

pub(crate) fn resolve_qoder_cn_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) =
        normalize_custom_path(Some(&config::get_user_config().qoder_cn_app_path))
    {
        #[cfg(target_os = "macos")]
        let resolved = super::qoder_cn_clients::mac_executable(
            std::path::Path::new(&custom), super::qoder_cn_clients::Client::Desktop,
        );
        #[cfg(not(target_os = "macos"))]
        let resolved = resolve_qoder_macos_exec_path(&custom);
        if let Some(exec) = resolved {
            return Ok(exec);
        }
        return Err(app_path_missing_error("qoder_cn"));
    }

    if let Some(detected) = detect_qoder_cn_exec_path() {
        let detected_str = detected.to_string_lossy();
        if let Some(exec) = resolve_qoder_macos_exec_path(&detected_str) {
            // 探测结果落盘，避免每次切号都重跑一遍注册表/快捷方式扫描。
            update_app_path_in_config(
                "qoder_cn",
                &exec,
                &config::get_user_config().qoder_cn_app_path,
            );
            return Ok(exec);
        }
        #[cfg(target_os = "macos")]
        if detected.is_file() {
            return Ok(detected);
        }
        #[cfg(not(target_os = "macos"))]
        if detected.exists() {
            update_app_path_in_config(
                "qoder_cn",
                &detected,
                &config::get_user_config().qoder_cn_app_path,
            );
            return Ok(detected);
        }
    }

    Err(app_path_missing_error("qoder_cn"))
}

pub fn resolve_zcode_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().zcode_app_path)) {
        if let Some(exec) = resolve_macos_exec_path(&custom, "ZCode") {
            return Ok(exec);
        }
        return Err(app_path_missing_error("zcode"));
    }

    if let Some(detected) = detect_zcode_exec_path() {
        update_app_path_in_config("zcode", &detected, "");
        let detected = detected.to_string_lossy();
        if let Some(exec) = resolve_macos_exec_path(&detected, "ZCode") {
            return Ok(exec);
        }
    }

    Err(app_path_missing_error("zcode"))
}

pub fn ensure_zed_launch_path_configured() -> Result<(), String> {
    resolve_zed_launch_path().map(|_| ())
}

pub fn resolve_zed_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().zed_app_path)) {
        if let Some(exec) = resolve_zed_macos_exec_path(&custom) {
            return Ok(exec);
        }
        return Err(app_path_missing_error("zed"));
    }

    if let Some(detected) = detect_zed_exec_path() {
        let detected_str = detected.to_string_lossy();
        if let Some(exec) = resolve_zed_macos_exec_path(&detected_str) {
            return Ok(exec);
        }
        #[cfg(target_os = "macos")]
        if detected.is_file() {
            return Ok(detected);
        }
        #[cfg(not(target_os = "macos"))]
        if detected.exists() {
            return Ok(detected);
        }
    }

    Err(app_path_missing_error("zed"))
}

fn resolve_trae_launch_path() -> Result<std::path::PathBuf, String> {
    resolve_trae_launch_path_for_platform(crate::modules::trae_account::TraePlatformKind::Trae)
}

fn trae_configured_app_path(
    current: &config::UserConfig,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> &str {
    match platform {
        crate::modules::trae_account::TraePlatformKind::Trae => current.trae_app_path.as_str(),
        crate::modules::trae_account::TraePlatformKind::TraeSolo => {
            current.trae_solo_app_path.as_str()
        }
        crate::modules::trae_account::TraePlatformKind::TraeCn => current.trae_cn_app_path.as_str(),
        crate::modules::trae_account::TraePlatformKind::TraeSoloCn => {
            current.trae_solo_cn_app_path.as_str()
        }
    }
}

#[cfg(target_os = "windows")]
fn trae_configured_app_scan_roots(
    current: &config::UserConfig,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> &str {
    match platform {
        crate::modules::trae_account::TraePlatformKind::Trae => {
            current.trae_app_scan_roots.as_str()
        }
        crate::modules::trae_account::TraePlatformKind::TraeSolo => {
            current.trae_solo_app_scan_roots.as_str()
        }
        crate::modules::trae_account::TraePlatformKind::TraeCn => {
            current.trae_cn_app_scan_roots.as_str()
        }
        crate::modules::trae_account::TraePlatformKind::TraeSoloCn => {
            current.trae_solo_cn_app_scan_roots.as_str()
        }
    }
}

fn resolve_trae_launch_path_for_platform(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Result<std::path::PathBuf, String> {
    let current = config::get_user_config();
    if let Some(custom) = normalize_custom_path(Some(trae_configured_app_path(&current, platform)))
    {
        if let Some(exec) = resolve_trae_macos_exec_path(&custom) {
            return Ok(exec);
        }
        return Err(app_path_missing_error(platform.provider_key()));
    }

    if let Some(detected) = detect_trae_exec_path_for_platform(platform) {
        let detected_str = detected.to_string_lossy();
        if let Some(exec) = resolve_trae_macos_exec_path(&detected_str) {
            return Ok(exec);
        }
        #[cfg(target_os = "macos")]
        if detected.is_file() {
            return Ok(detected);
        }
        #[cfg(not(target_os = "macos"))]
        if detected.exists() {
            return Ok(detected);
        }
    }

    Err(app_path_missing_error(platform.provider_key()))
}

pub(crate) fn resolve_workbuddy_launch_path() -> Result<std::path::PathBuf, String> {
    let custom = normalize_custom_path(Some(&config::get_user_config().workbuddy_app_path));
    select_workbuddy_launch_path(custom.as_deref(), detect_workbuddy_exec_path)
}

#[cfg(target_os = "macos")]
fn resolve_codex_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().codex_app_path)) {
        if let Some(migrated) = migrate_legacy_codex_launch_path(&custom) {
            return Ok(migrated);
        }
        if let Some(exec) = resolve_codex_macos_exec_path(&custom) {
            return Ok(exec);
        }
        if let Some(detected) = detect_and_save_codex_launch_path() {
            return Ok(detected);
        }
        return Err(app_path_missing_error("codex"));
    }

    if let Some(detected) = detect_and_save_codex_launch_path() {
        return Ok(detected);
    }

    Err(app_path_missing_error("codex"))
}

/// Windows：解析 Codex 桌面端启动路径。
///
/// 规则（按优先级）：
/// 1. 配置里的路径存在且是桌面主程序 → 直接使用；CLI 与辅助程序不能作为桌面入口。
/// 2. 未配置或路径已经不可用 → 按当前用户已注册的商店包解析
///    （PFN → InstallLocation → 清单里的 `Executable`），解析成功即**写回配置**作为新的启动路径。
///    商店更新换目录后旧目录若还在但已不能执行，由启动失败后的重新解析兜底。
/// 3. 商店包解析不到 → 遗留商店路径迁移（旧版 `Codex.exe` → `ChatGPT.exe`）。
///
/// 全程只读包注册信息：不扫描 WindowsApps 目录（普通用户会被拒，带 `-Filter` 的枚举
/// 还可能静默返回空），也不依赖客户端是否正在运行；只接受 `ChatGPT.exe`。
#[cfg(target_os = "windows")]
fn resolve_codex_launch_path() -> Result<std::path::PathBuf, String> {
    let configured = config::get_user_config().codex_app_path;
    let configured_path = normalize_custom_path(Some(&configured)).map(std::path::PathBuf::from);

    if let Some(path) = configured_path.as_deref() {
        if is_usable_codex_windows_gui_path(path) {
            return Ok(path.to_path_buf());
        }
        crate::modules::logger::log_warn(&format!(
            "[Codex Start] 配置路径已失效或不是桌面主程序，准备重新探测: {}",
            path.to_string_lossy()
        ));
    }

    if let Some(detected) = detect_codex_store_gui_exe() {
        update_app_path_in_config("codex", &detected, &configured);
        crate::modules::logger::log_info(&format!(
            "[Codex Start] 已自动探测并写回 Codex 启动路径: {}",
            detected.to_string_lossy()
        ));
        return Ok(detected);
    }

    if let Some(migrated) = migrate_legacy_codex_launch_path(&configured) {
        return Ok(migrated);
    }

    Err(app_path_missing_error("codex"))
}

#[cfg(target_os = "linux")]
fn resolve_codex_launch_path() -> Result<std::path::PathBuf, String> {
    if let Some(custom) = normalize_custom_path(Some(&config::get_user_config().codex_app_path)) {
        if let Some(exec) = resolve_macos_exec_path(&custom, "Codex") {
            return Ok(exec);
        }
        if let Some(detected) = detect_and_save_codex_launch_path() {
            return Ok(detected);
        }
        return Err(app_path_missing_error("codex"));
    }

    if let Some(detected) = detect_and_save_codex_launch_path() {
        return Ok(detected);
    }

    Err(app_path_missing_error("codex"))
}

pub fn detect_and_save_app_path(app: &str, force: bool) -> Option<String> {
    detect_and_save_app_path_raw(app, force).map(|path| normalize_windows_user_facing_path(&path))
}

fn detect_and_save_app_path_raw(app: &str, force: bool) -> Option<String> {
    let current = config::get_user_config();
    match app {
        "antigravity" | "antigravity_ide" => {
            if !force && !current.antigravity_app_path.trim().is_empty() {
                return Some(current.antigravity_app_path);
            }
            if let Some(detected) = detect_antigravity_exec_path() {
                update_app_path_in_config("antigravity", &detected, &current.antigravity_app_path);
                return Some(config::get_user_config().antigravity_app_path);
            }
        }
        "antigravity_legacy" => {
            if !force && !current.antigravity_legacy_app_path.trim().is_empty() {
                return Some(current.antigravity_legacy_app_path);
            }
            if let Some(detected) = detect_antigravity_legacy_exec_path() {
                update_app_path_in_config("antigravity_legacy", &detected, &current.antigravity_legacy_app_path);
                return Some(config::get_user_config().antigravity_legacy_app_path);
            }
        }
        "codex" => {
            if !force && !current.codex_app_path.trim().is_empty() {
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                if migrate_legacy_codex_launch_path(&current.codex_app_path).is_some() {
                    return Some(config::get_user_config().codex_app_path);
                }
                return Some(current.codex_app_path);
            }
            if let Some(detected) = detect_codex_exec_path() {
                update_app_path_in_config("codex", &detected, &current.codex_app_path);
                return Some(config::get_user_config().codex_app_path);
            }
        }
        "zed" => {
            if !force && !current.zed_app_path.trim().is_empty() {
                return Some(current.zed_app_path);
            }
            if let Some(detected) = detect_zed_exec_path() {
                update_app_path_in_config("zed", &detected, &current.zed_app_path);
                return Some(config::get_user_config().zed_app_path);
            }
        }
        "vscode" => {
            if !force && !current.vscode_app_path.trim().is_empty() {
                return Some(current.vscode_app_path);
            }
            if let Some(detected) = detect_vscode_exec_path() {
                update_app_path_in_config("vscode", &detected, &current.vscode_app_path);
                return Some(config::get_user_config().vscode_app_path);
            }
        }
        "codebuddy" => {
            if !force && !current.codebuddy_app_path.trim().is_empty() {
                return Some(current.codebuddy_app_path);
            }
            if let Some(detected) = detect_codebuddy_exec_path() {
                update_app_path_in_config("codebuddy", &detected, &current.codebuddy_app_path);
                return Some(config::get_user_config().codebuddy_app_path);
            }
        }
        "codebuddy_cn" => {
            if !force && !current.codebuddy_cn_app_path.trim().is_empty() {
                return Some(current.codebuddy_cn_app_path);
            }
            if let Some(detected) = detect_codebuddy_cn_exec_path() {
                update_app_path_in_config(
                    "codebuddy_cn",
                    &detected,
                    &current.codebuddy_cn_app_path,
                );
                return Some(config::get_user_config().codebuddy_cn_app_path);
            }
        }
        "qoder" => {
            if !force && !current.qoder_app_path.trim().is_empty() {
                return Some(current.qoder_app_path);
            }
            if let Some(detected) = detect_qoder_exec_path() {
                update_app_path_in_config("qoder", &detected, &current.qoder_app_path);
                return Some(config::get_user_config().qoder_app_path);
            }
        }
        "qoder_cn" => {
            if !force && !current.qoder_cn_app_path.trim().is_empty() {
                return Some(current.qoder_cn_app_path);
            }
            if let Some(detected) = detect_qoder_cn_exec_path() {
                update_app_path_in_config("qoder_cn", &detected, &current.qoder_cn_app_path);
                return Some(config::get_user_config().qoder_cn_app_path);
            }
        }
        "zcode" => {
            if !force && !current.zcode_app_path.trim().is_empty() {
                return Some(current.zcode_app_path);
            }
            if let Some(detected) = detect_zcode_exec_path() {
                update_app_path_in_config("zcode", &detected, &current.zcode_app_path);
                return Some(config::get_user_config().zcode_app_path);
            }
        }
        "trae" | "trae_solo" | "trae_cn" | "trae_solo_cn" => {
            if let Ok(platform) = crate::modules::trae_account::TraePlatformKind::parse(Some(app)) {
                if !force {
                    let configured = trae_configured_app_path(&current, platform);
                    if !configured.trim().is_empty() {
                        return Some(configured.to_string());
                    }
                }
                if let Some(detected) = detect_trae_exec_path_for_platform(platform) {
                    update_app_path_in_config(
                        app,
                        &detected,
                        trae_configured_app_path(&current, platform),
                    );
                    let refreshed = config::get_user_config();
                    return Some(trae_configured_app_path(&refreshed, platform).to_string());
                }
            }
        }
        "opencode" => {
            if !force && !current.opencode_app_path.trim().is_empty() {
                return Some(current.opencode_app_path);
            }
            if let Some(detected) = detect_opencode_exec_path() {
                update_app_path_in_config("opencode", &detected, &current.opencode_app_path);
                return Some(config::get_user_config().opencode_app_path);
            }
        }
        "workbuddy" => {
            if !force {
                if let Some(custom) = normalize_custom_path(Some(&current.workbuddy_app_path)) {
                    if !workbuddy_install_is_international(Path::new(&custom)) {
                        return Some(current.workbuddy_app_path);
                    }
                }
            }
            if let Some(detected) = detect_workbuddy_exec_path() {
                update_app_path_in_config("workbuddy", &detected, &current.workbuddy_app_path);
                return Some(config::get_user_config().workbuddy_app_path);
            }
        }
        "minimaxcode" | "minimax_code" => {
            // `force` only skips the cached-config short-circuit below; the
            // resolver still prefers an already-configured path, so a re-detect
            // returns the configured path rather than re-scanning candidates.
            if !force && !current.minimax_code_app_path.trim().is_empty() {
                return Some(current.minimax_code_app_path);
            }
            if let Ok(detected) = resolve_minimax_code_launch_path() {
                update_app_path_in_config("minimaxcode", &detected, &current.minimax_code_app_path);
                return Some(config::get_user_config().minimax_code_app_path);
            }
        }
        _ => {}
    }
    None
}

pub fn is_pid_running(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        // On macOS, use ps to avoid sysinfo TCC dialogs.
        // Treat zombie/defunct process as not running.
        let output = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "stat="])
            .output();
        let output = match output {
            Ok(value) if value.status.success() => value,
            _ => return false,
        };

        let stat = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if stat.is_empty() {
            return false;
        }
        let first = stat.chars().next().unwrap_or_default();
        if first == 'Z' || first == 'z' {
            return false;
        }
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut system = System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let process = system.process(Pid::from(pid as usize));
        #[cfg(target_os = "linux")]
        return process.is_some_and(|process| linux_process_status_is_running(process.status()));
        #[cfg(not(target_os = "linux"))]
        process.is_some()
    }
}

#[cfg(target_os = "linux")]
fn linux_process_status_is_running(status: sysinfo::ProcessStatus) -> bool {
    // Exited children may still have /proc entries until their parent reaps them.
    !matches!(status, sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead)
}

#[cfg(not(target_os = "macos"))]
fn extract_user_data_dir(args: &[std::ffi::OsString]) -> Option<String> {
    let tokens: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().to_string())
        .collect();
    let mut index = 0;
    while index < tokens.len() {
        let value = tokens[index].as_str();
        if let Some(rest) = value.strip_prefix("--user-data-dir=") {
            return Some(rest.to_string());
        }
        if value == "--user-data-dir" {
            index += 1;
            if index >= tokens.len() {
                return None;
            }
            let mut parts = Vec::new();
            while index < tokens.len() {
                let part = tokens[index].as_str();
                if part.starts_with("--") {
                    break;
                }
                parts.push(part);
                index += 1;
            }
            if !parts.is_empty() {
                return Some(parts.join(" "));
            }
            return None;
        }
        index += 1;
    }
    None
}

fn extract_user_data_dir_from_command_line(command_line: &str) -> Option<String> {
    let tokens = split_command_tokens(command_line);
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if let Some(rest) = token.strip_prefix("--user-data-dir=") {
            if !rest.trim().is_empty() {
                return Some(rest.to_string());
            }
        }
        if token == "--user-data-dir" {
            index += 1;
            if index >= tokens.len() {
                return None;
            }
            let mut parts = Vec::new();
            while index < tokens.len() {
                let part = tokens[index].as_str();
                if part.starts_with("--") || is_env_token(part) {
                    break;
                }
                parts.push(part);
                index += 1;
            }
            if !parts.is_empty() {
                return Some(parts.join(" "));
            }
            return None;
        }
        index += 1;
    }
    None
}

// 纯字符串解析，不依赖平台 API：macOS 运行时与 Linux 测试构建都需要它。
#[cfg(any(target_os = "macos", test))]
fn parse_env_value(raw: &str) -> Option<String> {
    let rest = raw.trim_start();
    if rest.is_empty() {
        return None;
    }
    let value = if rest.starts_with('"') {
        let end = rest[1..].find('"').map(|idx| idx + 1).unwrap_or(rest.len());
        &rest[1..end]
    } else if rest.starts_with('\'') {
        let end = rest[1..]
            .find('\'')
            .map(|idx| idx + 1)
            .unwrap_or(rest.len());
        &rest[1..end]
    } else {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        &rest[..end]
    };
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

// 纯字符串解析，不依赖任何平台 API：macOS 运行时与 Linux 测试构建都需要它。
#[cfg(any(target_os = "macos", test))]
fn extract_env_value_from_tokens(tokens: &[String], key: &str) -> Option<String> {
    if tokens.is_empty() {
        return None;
    }
    let prefix = format!("{}=", key);
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if let Some(rest) = token.strip_prefix(&prefix) {
            let mut parts: Vec<&str> = Vec::new();
            if !rest.is_empty() {
                parts.push(rest);
            }
            let mut next = index + 1;
            while next < tokens.len() {
                let value = tokens[next].as_str();
                if value.starts_with("--") || is_env_token(value) {
                    break;
                }
                parts.push(value);
                next += 1;
            }
            if parts.is_empty() {
                return None;
            }
            let joined = parts.join(" ");
            let trimmed = joined.trim();
            if trimmed.is_empty() {
                return None;
            }
            return Some(trimmed.to_string());
        }
        index += 1;
    }
    None
}

fn split_command_tokens(command_line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;

    for ch in command_line.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                } else if ch.is_whitespace() {
                    if !current.is_empty() {
                        tokens.push(current.clone());
                        current.clear();
                    }
                } else {
                    current.push(ch);
                }
            }
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

fn is_env_token(token: &str) -> bool {
    let (key, _) = match token.split_once('=') {
        Some(parts) => parts,
        None => return false,
    };
    if key.is_empty() {
        return false;
    }
    let mut chars = key.chars();
    let first = match chars.next() {
        Some(value) => value,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

// 纯字符串解析，不依赖平台 API：macOS 运行时与 Linux 测试构建都需要它。
#[cfg(any(target_os = "macos", test))]
fn extract_env_value(command_line: &str, key: &str) -> Option<String> {
    let needle = format!("{}=", key);
    let pos = command_line.find(&needle)?;
    let rest = &command_line[pos + needle.len()..];
    parse_env_value(rest)
}

fn normalize_path_for_compare(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    #[cfg(target_os = "windows")]
    let normalized_input = normalize_windows_user_facing_path(trimmed).replace('/', "\\");
    #[cfg(not(target_os = "windows"))]
    let normalized_input = trimmed.to_string();

    let resolved = std::fs::canonicalize(&normalized_input)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or(normalized_input);

    #[cfg(target_os = "windows")]
    let resolved = normalize_windows_user_facing_path(&resolved);

    #[cfg(target_os = "windows")]
    {
        return resolved.to_lowercase();
    }
    #[cfg(not(target_os = "windows"))]
    {
        return resolved;
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_process_executable(pid: u32) -> Option<String> {
    let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // ps flattens argv into text, so spaces cannot reliably delimit argv[0].
    let len = unsafe {
        libc::proc_pidpath(
            pid.try_into().ok()?,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
        )
    };
    if len <= 0 {
        return None;
    }
    std::ffi::CStr::from_bytes_until_nul(&buffer)
        .ok()?
        .to_str()
        .ok()
        .map(str::to_owned)
}

#[cfg(target_os = "macos")]
pub(crate) fn macos_user_data_dir_from_ps(command: &str) -> Option<String> {
    let (offset, _) = command
        .rmatch_indices("--user-data-dir")
        .find(|(offset, marker)| {
            (*offset == 0 || command[..*offset].ends_with(char::is_whitespace))
                && command[*offset + marker.len()..].starts_with(['=', ' '])
        })?;
    let value = command[offset + "--user-data-dir".len() + 1..].trim_start();
    let value = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split(" --").next()?,
    }
    .trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(target_os = "windows")]
fn is_windows_codex_helper<'a>(executable: &str, args: impl Iterator<Item = &'a str>) -> bool {
    let name = executable.rsplit(['\\', '/']).next().unwrap_or(executable);
    let helper_names = ["crashpad-handler.exe", "crashpad_handler.exe", "chrome_crashpad_handler.exe", "codex-helper.exe"];
    let helper_flags = ["--type", "--utility-sub-type", "--clientprocessid", "--node-ipc", "--crashpad-handler"];
    helper_names.iter().any(|helper| name.eq_ignore_ascii_case(helper))
        || args.take_while(|arg| *arg != "--").any(|arg| {
            let flag = arg.split_once('=').map_or(arg, |(flag, _)| flag);
            helper_flags.iter().any(|helper| flag.eq_ignore_ascii_case(helper))
        })
}

fn is_helper_command_line(cmdline_lower: &str) -> bool {
    cmdline_lower.contains("--type=")
        || cmdline_lower.contains("helper")
        || cmdline_lower.contains("plugin")
        || cmdline_lower.contains("renderer")
        || cmdline_lower.contains("gpu")
        || cmdline_lower.contains("crashpad")
        || cmdline_lower.contains("utility")
        || cmdline_lower.contains("audio")
        || cmdline_lower.contains("sandbox")
        || cmdline_lower.contains("--node-ipc")
        || cmdline_lower.contains("--clientprocessid=")
        || cmdline_lower.contains("\\resources\\app\\extensions\\")
        || cmdline_lower.contains("/resources/app/extensions/")
}

#[cfg(target_os = "linux")]
fn is_linux_chromium_helper_tokens(tokens: &[String]) -> bool {
    for token in tokens {
        let token = token.to_ascii_lowercase();
        if token.starts_with("--type=")
            || token.starts_with("--utility-sub-type=")
            || token.starts_with("--clientprocessid=")
            || token.starts_with("--crashpad-handler")
        {
            return true;
        }
        if matches!(
            token.as_str(),
            "--type" | "--utility-sub-type" | "--clientprocessid" | "--node-ipc"
        ) {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn linux_proc_cmdline_args(raw: &[u8]) -> Vec<String> {
    let args: Vec<String> = raw
        .split(|byte| *byte == 0)
        .filter(|arg| !arg.is_empty())
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect();
    // Chromium/Electron replaces '\0' separators with spaces via setproctitle on Linux.
    if args.len() == 1 && args[0].bytes().any(|b| b.is_ascii_whitespace()) {
        return split_command_tokens(&args[0]);
    }
    args
}

#[cfg(target_os = "linux")]
fn linux_antigravity_launcher_signature_from_tokens(
    tokens: &[String],
    exe_path_lower: &str,
) -> bool {
    fn token_has_launcher_component(token: &str) -> bool {
        token
            .split(['/', '\\'])
            .filter(|component| !component.is_empty())
            .any(|component| {
                component
                    .to_ascii_lowercase()
                    .replace(' ', "-")
                    .replace('_', "-")
                    == "antigravity-ide"
            })
    }

    let path_has_signature = Path::new(exe_path_lower)
        .file_name()
        .map(|name| {
            name.to_string_lossy()
                .eq_ignore_ascii_case("antigravity-ide")
        })
        .unwrap_or(false);
    if path_has_signature {
        return true;
    }

    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        if is_env_token(token) {
            index += 1;
            continue;
        }
        if token == "--app" || token == "--application" {
            if let Some(value) = tokens.get(index + 1) {
                if token_has_launcher_component(value) {
                    return true;
                }
            }
            index += 2;
            continue;
        }
        let candidate = if let Some(value) = token
            .strip_prefix("--app=")
            .or_else(|| token.strip_prefix("--application="))
        {
            Some(value)
        } else if token.starts_with("--user-data-dir")
            || token.starts_with("--profile")
            || token.starts_with("--extensions-dir")
        {
            None
        } else if token.starts_with("--") {
            None
        } else {
            Some(token.as_str())
        };
        if candidate.is_some_and(token_has_launcher_component) {
            return true;
        }
        index += 1;
    }
    false
}

#[cfg(target_os = "linux")]
fn linux_antigravity_external_runtime_matches_expected_launch(
    tokens: &[String],
    expected_launch: &str,
) -> bool {
    let expected_launch = normalize_path_for_compare(expected_launch);
    if expected_launch.is_empty() {
        return false;
    }
    let expected_root = linux_antigravity_install_root_for_match(Path::new(&expected_launch))
        .or_else(|| Path::new(&expected_launch).parent().map(Path::to_path_buf));
    let Some(expected_root) = expected_root else {
        return false;
    };
    let expected_root = normalize_path_for_compare(&expected_root.to_string_lossy());
    if expected_root.is_empty() {
        return false;
    }

    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        let token_lower = token.to_ascii_lowercase();
        let app_path = if token_lower == "--app" || token_lower == "--application" {
            index += 1;
            tokens.get(index).map(String::as_str)
        } else {
            token
                .strip_prefix("--app=")
                .or_else(|| token.strip_prefix("--application="))
        };
        if let Some(app_path) = app_path {
            let app_path = Path::new(app_path);
            for ancestor in app_path.ancestors() {
                let is_resources_dir = ancestor
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("resources"));
                if !is_resources_dir {
                    continue;
                }
                if let Some(app_root) = ancestor.parent() {
                    let app_root = normalize_path_for_compare(&app_root.to_string_lossy());
                    if app_root == expected_root {
                        return true;
                    }
                }
                break;
            }
        }
        index += 1;
    }
    false
}

#[cfg(target_os = "linux")]
fn linux_is_appimage_launch_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.to_string_lossy().eq_ignore_ascii_case("appimage"))
        || crate::commands::system::antigravity_linux_asar::is_appimage_file(path)
}

#[cfg(target_os = "linux")]
fn linux_proc_environ_value(proc_dir: &Path, key: &str) -> Option<String> {
    let bytes = std::fs::read(proc_dir.join("environ")).ok()?;
    let prefix = format!("{key}=");
    bytes.split(|b| *b == 0).find_map(|entry| {
        let value = std::str::from_utf8(entry.strip_prefix(prefix.as_bytes())?).ok()?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

#[cfg(target_os = "linux")]
fn linux_appimage_env_matches(proc_dir: &Path, app_dir: &str, expected_launch: &str) -> bool {
    let Some(appimage) = linux_proc_environ_value(proc_dir, "APPIMAGE") else {
        return false;
    };
    let Some(appdir) = linux_proc_environ_value(proc_dir, "APPDIR") else {
        return false;
    };
    normalize_path_for_compare(&appdir) == normalize_path_for_compare(app_dir)
        && antigravity_executable_paths_match(expected_launch, &appimage)
}

#[cfg(target_os = "linux")]
fn linux_appimage_mountinfo_matches(
    mountinfo: &str,
    app_dir: &Path,
    expected_launch: &str,
) -> bool {
    let Some(expected_name) = Path::new(expected_launch)
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    let app_dir_norm = normalize_path_for_compare(&app_dir.to_string_lossy());
    let expected_fs_type = format!("fuse.{expected_name}");
    mountinfo.lines().any(|line| {
        let Some((left, right)) = line.split_once(" - ") else {
            return false;
        };
        let Some(mount_point) = left.split_whitespace().nth(4) else {
            return false;
        };
        if normalize_path_for_compare(mount_point) != app_dir_norm {
            return false;
        }
        let mut right_fields = right.split_whitespace();
        let fs_type = right_fields.next().unwrap_or_default().to_ascii_lowercase();
        let source = right_fields.next().unwrap_or_default().to_ascii_lowercase();
        fs_type == expected_fs_type || source == expected_name
    })
}

#[cfg(target_os = "linux")]
fn linux_proc_appimage_main_matches_expected_launch(
    proc_dir: &Path,
    proc_root: &Path,
    exe_path: &str,
    expected_launch: &str,
) -> bool {
    let exe = Path::new(exe_path);
    let Some(app_dir) = exe.parent() else {
        return false;
    };
    let Some(file_name) = exe
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    if !matches!(file_name.as_str(), "antigravity-app" | "antigravity" | "electron") {
        return false;
    }
    let app_dir_str = app_dir.to_string_lossy();
    // 1. Direct environ (when Chromium has not zeroed /proc/<pid>/environ).
    if linux_appimage_env_matches(proc_dir, &app_dir_str, expected_launch) {
        return true;
    }
    // 2. Child environ (Electron zeroes its main environ; language_server retains APPIMAGE/APPDIR).
    if let Ok(tasks) = std::fs::read_dir(proc_dir.join("task")) {
        for task in tasks.flatten() {
            let Ok(children) = std::fs::read_to_string(task.path().join("children")) else {
                continue;
            };
            if children
                .split_whitespace()
                .filter(|pid| pid.chars().all(|ch| ch.is_ascii_digit()))
                .any(|pid| linux_appimage_env_matches(&proc_root.join(pid), &app_dir_str, expected_launch))
            {
                return true;
            }
        }
    }
    // 3. Startup fallback before child spawns: verify /.mount_* + mountinfo.
    app_dir
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(".mount_"))
        && app_dir.join("AppRun").is_file()
        && std::fs::read_to_string(proc_root.join("self/mountinfo"))
            .is_ok_and(|info| linux_appimage_mountinfo_matches(&info, app_dir, expected_launch))
}

#[cfg(target_os = "linux")]
fn linux_process_matches_expected_launch(
    proc_dir: &Path,
    proc_root: &Path,
    exe_path: &str,
    expected_launch: &str,
) -> bool {
    if exe_path.is_empty() {
        return false;
    }
    if linux_is_appimage_launch_path(Path::new(expected_launch)) {
        linux_proc_appimage_main_matches_expected_launch(proc_dir, proc_root, exe_path, expected_launch)
    } else {
        antigravity_executable_paths_match(expected_launch, exe_path)
    }
}

#[cfg(target_os = "linux")]
fn is_linux_antigravity_process_candidate_from_tokens(
    tokens: &[String],
    exe_path_lower: &str,
    expected_executable_match: bool,
) -> bool {
    if !expected_executable_match
        && !linux_antigravity_launcher_signature_from_tokens(tokens, exe_path_lower)
    {
        return false;
    }
    !is_linux_chromium_helper_tokens(tokens)
}

#[cfg(target_os = "linux")]
fn extract_user_data_dir_from_tokens(tokens: &[String]) -> Option<String> {
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if let Some(rest) = token.strip_prefix("--user-data-dir=") {
            if !rest.trim().is_empty() {
                return Some(rest.to_string());
            }
        }
        if token == "--user-data-dir" {
            if let Some(value) = tokens.get(index + 1) {
                if !value.trim().is_empty() {
                    return Some(value.to_string());
                }
            }
            return None;
        }
        index += 1;
    }
    None
}

#[cfg(target_os = "linux")]
fn is_linux_antigravity_process_candidate(
    cmdline_lower: &str,
    exe_path_lower: &str,
    expected_executable_match: bool,
) -> bool {
    let tokens = split_command_tokens(cmdline_lower);
    is_linux_antigravity_process_candidate_from_tokens(
        &tokens,
        exe_path_lower,
        expected_executable_match,
    )
}

#[cfg(test)]
mod codex_macos_profile_hint_tests {
    use super::*;

    const HASH: &str = "3987a3be35a9d6d3e719572bc8ec846f";
    const MAIN: &str = "/Applications/ChatGPT.app/Contents/MacOS/ChatGPT";

    fn managed_cmdline(hash: &str) -> String {
        format!(
            "{MAIN} --user-data-dir=/Users/dev/.cockpit_tools/instances/codex-app-data/{hash}"
        )
    }

    #[test]
    fn renamed_binary_in_codex_bundle_matches_without_managed_environment() {
        let path = "/Applications/Codex.app/Contents/MacOS/ChatGPT";
        let hint = codex_macos_profile_hint(&format!("{path} /Users/dev/my-project")).unwrap();
        assert!(hint.codex_home.is_none() && hint.app_data_hash.is_none());
        assert!(codex_macos_profile_hint(&format!("{path} --type=renderer")).is_none());
        assert!(codex_macos_profile_hint(&format!("/bin/echo {path}")).is_none());
    }

    #[test]
    fn parses_executable_and_user_data_dir_without_env() {
        // 复现 #3659：`open --env CODEX_HOME=...` 注入的变量不可见，
        // 只有 --user-data-dir 能被 ps 看到。
        let hint = codex_macos_profile_hint(&managed_cmdline(HASH)).expect("main process");
        assert_eq!(hint.codex_home, None);
        assert_eq!(hint.app_data_hash.as_deref(), Some(HASH));
    }

    #[test]
    fn keeps_env_home_when_present() {
        let cmdline = format!("{} CODEX_HOME=/tmp/managed", managed_cmdline(HASH));
        let hint = codex_macos_profile_hint(&cmdline).expect("main process");
        assert_eq!(hint.codex_home.as_deref(), Some("/tmp/managed"));
        assert_eq!(hint.app_data_hash.as_deref(), Some(HASH));
    }

    #[test]
    fn ignores_helper_processes() {
        let renderer = format!("{} --type=renderer", managed_cmdline(HASH));
        assert_eq!(codex_macos_profile_hint(&renderer), None);
        let crashpad = format!(
            "/Applications/Codex.app/Contents/Frameworks/Codex Framework.framework/Versions/1/Helpers/browser_crashpad_handler --user-data-dir=/tmp/x"
        );
        assert_eq!(codex_macos_profile_hint(&crashpad), None);
    }

    #[test]
    fn rejects_foreign_user_data_dirs() {
        // 非受管目录不该被当成实例，避免误认成别人的 profile。
        assert_eq!(
            codex_app_data_hash_from_user_data_dir("/Users/dev/Library/Application Support/ChatGPT"),
            None
        );
        assert_eq!(
            codex_app_data_hash_from_user_data_dir("/tmp/instances/other-dir/not-a-hash"),
            None
        );
        assert_eq!(
            codex_app_data_hash_from_user_data_dir(&format!("/tmp/instances/not-codex-app-data/{HASH}")),
            None
        );
    }

    #[test]
    fn normalizes_hash_case_and_trailing_slash() {
        let upper = managed_cmdline(&HASH.to_ascii_uppercase());
        let hint = codex_macos_profile_hint(&upper).expect("main process");
        assert_eq!(hint.app_data_hash.as_deref(), Some(HASH));

        let with_slash = format!(
            "{MAIN} --user-data-dir=/tmp/instances/codex-app-data/{HASH}/"
        );
        let hint = codex_macos_profile_hint(&with_slash).expect("main process");
        assert_eq!(hint.app_data_hash.as_deref(), Some(HASH));
    }

    #[test]
    fn home_hash_round_trips_through_user_data_dir() {
        // 实例目录 → 哈希 → 再从命令行哈希还原实例目录，必须闭合。
        let home = "/tmp/cockpit-tools-test-home";
        let hash = codex_app_data_hash_for_home(home).expect("hash");
        assert_eq!(hash.len(), 32);
        let dir = format!("/Users/dev/.cockpit_tools/instances/codex-app-data/{hash}");
        assert_eq!(
            codex_app_data_hash_from_user_data_dir(&dir).as_deref(),
            Some(hash.as_str())
        );
    }

    #[test]
    fn legacy_codex_executable_still_matches() {
        let legacy = "/Applications/Codex.app/Contents/MacOS/Codex";
        let hint = codex_macos_profile_hint(&format!(
            "{legacy} --user-data-dir=/tmp/instances/codex-app-data/{HASH}"
        ))
        .expect("legacy main process");
        assert_eq!(hint.app_data_hash.as_deref(), Some(HASH));
    }
}

#[cfg(test)]
mod codex_macos_hash_reverse_lookup_tests {
    use super::*;

    const MAIN: &str = "/Applications/ChatGPT.app/Contents/MacOS/ChatGPT";

    /// #3659 的完整修复路径：CODEX_HOME 不可见时，只能靠 `--user-data-dir`
    /// 的哈希反查出实例目录，否则永远匹配不到主进程。
    #[test]
    fn resolves_instance_home_from_user_data_dir_hash() {
        // 用一个真实存在的目录，保证 canonicalize 能成功。
        let home = std::env::temp_dir().join(format!("cockpit-reverse-{}", std::process::id()));
        std::fs::create_dir_all(&home).expect("create temp home");
        let home_str = home.to_string_lossy().to_string();
        let hash = codex_app_data_hash_for_home(&home_str).expect("hash");
        let cmdline = format!(
            "{MAIN} --user-data-dir=/Users/dev/.cockpit_tools/instances/codex-app-data/{hash}"
        );

        let hint = codex_macos_profile_hint(&cmdline).expect("main process");
        assert_eq!(hint.codex_home, None, "CODEX_HOME 在 ps 里不可见");

        let known = vec![home_str.clone()];
        let resolved = hint
            .app_data_hash
            .as_deref()
            .and_then(|hash| resolve_codex_home_from_app_data_hash(hash, &known))
            .expect("必须能按哈希反查到实例目录");
        assert_eq!(resolved, home_str);

        std::fs::remove_dir_all(&home).ok();
    }

    /// 不同实例目录必须得到不同哈希，否则会把两个实例认成同一个。
    #[test]
    fn different_homes_yield_different_hashes() {
        let a = std::env::temp_dir().join(format!("cockpit-a-{}", std::process::id()));
        let b = std::env::temp_dir().join(format!("cockpit-b-{}", std::process::id()));
        std::fs::create_dir_all(&a).expect("create a");
        std::fs::create_dir_all(&b).expect("create b");
        let hash_a = codex_app_data_hash_for_home(&a.to_string_lossy()).expect("hash a");
        let hash_b = codex_app_data_hash_for_home(&b.to_string_lossy()).expect("hash b");
        assert_ne!(hash_a, hash_b);
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }
}
