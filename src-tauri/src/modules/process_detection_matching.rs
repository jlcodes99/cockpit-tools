// Process 模块：Running-process enumeration, PID matching and window focus resolution。
// 通过 include! 保持原 modules::process 作用域和平台分支行为。

#[cfg(not(target_os = "macos"))]
fn is_antigravity_main_process(
    name: &str,
    exe_path: &str,
    command_line_lower: Option<&str>,
) -> bool {
    let cmdline = command_line_lower.unwrap_or("");
    if cmdline.contains("antigravity tools") || cmdline.contains("antigravity tools.app/contents/")
    {
        return false;
    }
    if !cmdline.is_empty() && is_helper_command_line(cmdline) {
        return false;
    }

    #[cfg(target_os = "macos")]
    {
        let _ = name;
        return exe_path.contains("antigravity ide.app")
            && !exe_path.contains("antigravity tools.app")
            && !exe_path.contains("crashpad");
    }

    #[cfg(target_os = "windows")]
    {
        return is_windows_antigravity_main_executable(name, exe_path);
    }

    #[cfg(target_os = "linux")]
    {
        return (name.contains("antigravity-ide") || exe_path.contains("/antigravity-ide"))
            && !name.contains("tools")
            && !exe_path.contains("tools");
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (name, exe_path);
        false
    }
}

fn collect_running_process_exe_by_pid() -> HashMap<u32, String> {
    let mut map = HashMap::new();

    #[cfg(target_os = "macos")]
    {
        // Use ps to avoid sysinfo TCC dialogs on macOS
        if let Ok(output) = Command::new("ps")
            .args(["-axww", "-o", "pid=,command="])
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
                let pid_str = parts.next().unwrap_or("").trim();
                let cmdline = parts.next().unwrap_or("").trim();
                let pid = match pid_str.parse::<u32>() {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if let Some(exe) = extract_macos_exe_from_cmdline(cmdline) {
                    let normalized = normalize_path_for_compare(&exe);
                    if !normalized.is_empty() {
                        map.insert(pid, normalized);
                    }
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut system = System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        for (pid, process) in system.processes() {
            let Some(exe) = process.exe().and_then(|value| value.to_str()) else {
                continue;
            };
            let normalized = normalize_path_for_compare(exe);
            if normalized.is_empty() {
                continue;
            }
            map.insert(pid.as_u32(), normalized);
        }
    }

    map
}

fn collect_pids_by_custom_launch_path(path: &str) -> Vec<u32> {
    let expected = normalize_path_for_compare(path);
    if expected.is_empty() {
        return Vec::new();
    }

    #[cfg(target_os = "macos")]
    let expected_app_root = normalize_macos_app_root(std::path::Path::new(path))
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());

    let mut pids = Vec::new();
    for (pid, actual) in collect_running_process_exe_by_pid() {
        if actual == expected {
            pids.push(pid);
            continue;
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(expected_root) = expected_app_root.as_ref() {
                let actual_root = normalize_macos_app_root(std::path::Path::new(&actual))
                    .map(|value| normalize_path_for_compare(&value))
                    .filter(|value| !value.is_empty());
                if actual_root.as_ref() == Some(expected_root) {
                    pids.push(pid);
                }
            }
        }
    }

    pids.sort();
    pids.dedup();
    pids
}

fn start_custom_app_from_path(path: &str) -> Result<(), String> {
    let path_obj = Path::new(path);
    if !path_obj.exists() {
        return Err(format!("指定应用路径不存在: {}", path));
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(app_root) = normalize_macos_app_root(path_obj) {
            let mut cmd = Command::new("open");
            sanitize_macos_gui_launch_env(&mut cmd);
            append_managed_proxy_env_to_open_args(&mut cmd);
            cmd.args(["-n", "-a", &app_root]);
            let output = cmd
                .output()
                .map_err(|err| format!("启动指定应用失败: {}", err))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stderr = stderr.trim();
                return Err(if stderr.is_empty() {
                    "启动指定应用失败".to_string()
                } else {
                    format!("启动指定应用失败: {}", stderr)
                });
            }
            return Ok(());
        }

        let mut cmd = Command::new(path_obj);
        apply_managed_proxy_env_to_command(&mut cmd);
        sanitize_macos_gui_launch_env(&mut cmd);
        spawn_detached_unix(&mut cmd)?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let mut cmd = Command::new(path_obj);
        apply_managed_proxy_env_to_command(&mut cmd);
        cmd.creation_flags(CREATE_NO_WINDOW);
        spawn_command_with_trace(&mut cmd).map_err(|err| format!("启动指定应用失败: {}", err))?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new(path_obj);
        apply_managed_proxy_env_to_command(&mut cmd);
        spawn_command_with_trace(&mut cmd).map_err(|err| format!("启动指定应用失败: {}", err))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err("当前系统暂不支持启动指定应用".to_string())
}

pub fn restart_specified_app_by_path(custom_path: &str, timeout_secs: u64) -> Result<(), String> {
    let path = normalize_custom_path(Some(custom_path)).ok_or("指定应用启动路径不能为空")?;
    let pids = collect_pids_by_custom_launch_path(&path);
    if !pids.is_empty() {
        close_pids(&pids, timeout_secs)?;
    }
    start_custom_app_from_path(&path)
}

fn filter_entries_by_expected_launch_path(
    app_label: &str,
    entries: Vec<(u32, Option<String>)>,
    expected: Option<String>,
) -> Vec<(u32, Option<String>)> {
    filter_entries_by_expected_launch_path_with_options(app_label, entries, expected, false)
}

fn filter_antigravity_entries_by_expected_launch_path(
    app_label: &str,
    entries: Vec<(u32, Option<String>)>,
    expected: Option<String>,
) -> Vec<(u32, Option<String>)> {
    filter_entries_by_expected_launch_path_with_options(app_label, entries, expected, true)
}

fn filter_entries_by_expected_launch_path_with_options(
    app_label: &str,
    entries: Vec<(u32, Option<String>)>,
    expected: Option<String>,
    allow_linux_antigravity_layout: bool,
) -> Vec<(u32, Option<String>)> {
    if entries.is_empty() {
        return entries;
    }
    let Some(expected) = expected else {
        return Vec::new();
    };
    #[cfg(not(target_os = "linux"))]
    let _ = allow_linux_antigravity_layout;
    let exe_by_pid = collect_running_process_exe_by_pid();
    #[cfg(target_os = "macos")]
    let expected_app_root = normalize_macos_app_root(std::path::Path::new(&expected))
        .map(|root| normalize_path_for_compare(&root))
        .filter(|root| !root.is_empty());
    let mut result = Vec::new();
    let mut missing_exe = 0usize;
    let mut path_mismatch = 0usize;
    #[cfg(target_os = "macos")]
    let mut app_root_match = 0usize;
    for (pid, dir) in entries {
        match exe_by_pid.get(&pid) {
            Some(actual) if actual == &expected => result.push((pid, dir)),
            Some(actual) => {
                #[cfg(target_os = "linux")]
                if allow_linux_antigravity_layout
                    && linux_process_matches_expected_launch(
                        &PathBuf::from(format!("/proc/{pid}")),
                        Path::new("/proc"),
                        actual,
                        &expected,
                    )
                {
                    result.push((pid, dir));
                    continue;
                }
                #[cfg(target_os = "linux")]
                if allow_linux_antigravity_layout
                    && linux_antigravity_external_runtime_pid_matches_expected_launch(
                        pid, &expected,
                    )
                {
                    result.push((pid, dir));
                    continue;
                }
                #[cfg(not(target_os = "macos"))]
                let _ = actual;
                #[cfg(target_os = "macos")]
                {
                    if let Some(expected_root) = expected_app_root.as_ref() {
                        let actual_root = normalize_macos_app_root(std::path::Path::new(actual))
                            .map(|root| normalize_path_for_compare(&root))
                            .filter(|root| !root.is_empty());
                        if actual_root.as_ref() == Some(expected_root) {
                            app_root_match += 1;
                            result.push((pid, dir));
                            continue;
                        }
                    }
                }
                path_mismatch += 1;
            }
            None => missing_exe += 1,
        }
    }
    if result.is_empty() {
        #[cfg(target_os = "macos")]
        {
            crate::modules::logger::log_warn(&format!(
                "[{} Resolve] 启动路径硬匹配未命中：expected={}, path_mismatch={}, missing_exe={}, app_root_match={}",
                app_label, expected, path_mismatch, missing_exe, app_root_match
            ));
        }
        #[cfg(not(target_os = "macos"))]
        crate::modules::logger::log_warn(&format!(
            "[{} Resolve] 启动路径硬匹配未命中：expected={}, path_mismatch={}, missing_exe={}",
            app_label, expected, path_mismatch, missing_exe
        ));
    } else {
        #[cfg(target_os = "macos")]
        if app_root_match > 0 {
            crate::modules::logger::log_info(&format!(
                "[{} Resolve] 使用 .app 根路径匹配到进程：expected={}, app_root_match={}",
                app_label, expected, app_root_match
            ));
        }
    }
    result
}

fn resolve_expected_antigravity_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_antigravity_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[AG Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[AG Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_vscode_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_vscode_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[VSCode Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[VSCode Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_codebuddy_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_codebuddy_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[CodeBuddy Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[CodeBuddy Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_codebuddy_cn_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_codebuddy_cn_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[CodeBuddy CN Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[CodeBuddy CN Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_qoder_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_qoder_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[Qoder Resolve] launch path missing or invalid, skip PID match: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[Qoder Resolve] launch path is empty, skip PID match");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_trae_launch_path_for_platform_match(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<String> {
    let launch_path = match resolve_trae_launch_path_for_platform(platform) {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[Trae Resolve] platform={} launch path missing or invalid, skip PID match: {}",
                platform.provider_key(),
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[Trae Resolve] launch path is empty, skip PID match");
        return None;
    }
    Some(normalized)
}

fn resolve_expected_workbuddy_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_workbuddy_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[WorkBuddy Resolve] 启动路径未配置或无效，跳过 PID 匹配：{}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[WorkBuddy Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn resolve_expected_codex_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_codex_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[Codex Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[Codex Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

#[cfg(target_os = "windows")]
fn windows_antigravity_process_name_for_expected_exe(expected_exe_path: &str) -> String {
    Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| {
            name.eq_ignore_ascii_case("Antigravity.exe")
                || name.eq_ignore_ascii_case("Antigravity IDE.exe")
        })
        .unwrap_or("Antigravity IDE.exe")
        .to_string()
}

#[cfg(target_os = "windows")]
fn collect_antigravity_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut result = Vec::new();
    let process_name = windows_antigravity_process_name_for_expected_exe(expected_exe_path);
    let script = build_windows_path_filtered_process_probe_script(&process_name, expected_exe_path);
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output = match output {
        Ok(value) => value,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::TimedOut {
                crate::modules::logger::log_warn("[AG Probe] PowerShell 进程探测超时（5s）");
            } else {
                crate::modules::logger::log_warn(&format!(
                    "[AG Probe] PowerShell 进程探测失败: {}",
                    err
                ));
            }
            return result;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[AG Probe] PowerShell 进程探测返回非 0 状态: {}, stderr={}",
            output.status,
            stderr.trim()
        ));
        return result;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if !is_antigravity_main_process(&process_name.to_lowercase(), "", Some(&lower)) {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline);
        result.push((pid, dir));
    }
    result
}

#[cfg(target_os = "windows")]
fn resolve_windows_process_exe_for_match(process: &sysinfo::Process) -> (Option<String>, bool) {
    if let Some(exe) = process.exe().and_then(|value| value.to_str()) {
        let normalized = normalize_path_for_compare(exe);
        if !normalized.is_empty() {
            return (Some(normalized), false);
        }
    }
    if let Some(first) = process.cmd().first() {
        let normalized = normalize_path_for_compare(first.to_string_lossy().as_ref());
        if !normalized.is_empty() {
            return (Some(normalized), true);
        }
    }
    (None, false)
}

#[cfg(any(test, target_os = "windows"))]
#[derive(Debug, Default)]
struct WindowsSysinfoProbeResult {
    entries: Vec<(u32, Option<String>)>,
    missing_exe: usize,
    missing_cmd: usize,
    snapshot_empty: bool,
}

#[cfg(any(test, target_os = "windows"))]
impl WindowsSysinfoProbeResult {
    fn needs_powershell_fallback(&self) -> bool {
        self.snapshot_empty || self.missing_exe > 0 || self.missing_cmd > 0
    }

    #[cfg(target_os = "windows")]
    fn verified_exe(&mut self, exe: Option<&Path>) -> Option<String> {
        // argv[0] can be a bare or relative name, not the actual image path.
        // Leave such candidates to PowerShell rather than trusting a match or miss.
        let normalized = exe
            .filter(|path| path.is_absolute())
            .and_then(Path::to_str)
            // sysinfo 0.33.1 uses a MAX_PATH + 1 UTF-16 buffer and does not
            // distinguish truncation from success. A full buffer is inconclusive.
            .filter(|path| path.encode_utf16().count() < 260)
            .map(normalize_path_for_compare)
            .filter(|path| !path.is_empty());
        if normalized.is_none() {
            self.missing_exe += 1;
        }
        normalized
    }
}

#[cfg(any(test, target_os = "windows"))]
fn resolve_windows_probe_with_sysinfo_first<FPowershell>(
    log_prefix: &str,
    strict_mode: bool,
    sysinfo_probe: impl FnOnce() -> WindowsSysinfoProbeResult,
    powershell_probe: FPowershell,
) -> Vec<(u32, Option<String>)>
where
    FPowershell: FnOnce() -> Vec<(u32, Option<String>)>,
{
    if strict_mode {
        let entries = powershell_probe();
        if entries.is_empty() {
            crate::modules::logger::log_warn(&format!(
                "[{log_prefix} Probe] strict mode enabled and PowerShell returned empty; skip sysinfo fallback"
            ));
        }
        return entries;
    }

    let sysinfo_result = sysinfo_probe();
    if !sysinfo_result.needs_powershell_fallback() {
        return sysinfo_result.entries;
    }

    crate::modules::logger::log_warn(&format!(
        "[{log_prefix} Probe] sysinfo probe incomplete (snapshot_empty={}, missing_exe={}, missing_cmd={}); fallback to PowerShell probe",
        sysinfo_result.snapshot_empty,
        sysinfo_result.missing_exe,
        sysinfo_result.missing_cmd
    ));
    let ps_entries = powershell_probe();
    if !ps_entries.is_empty() {
        ps_entries
    } else {
        sysinfo_result.entries
    }
}

#[cfg(target_os = "windows")]
fn windows_probe_name_key(name: &str) -> String {
    name.to_lowercase()
}

#[cfg(target_os = "windows")]
fn refresh_windows_sysinfo_candidate_details(
    candidate_pids: &[Pid],
    refresh: impl FnOnce(&mut System, &[Pid]) -> usize,
) -> (System, bool) {
    let mut stage2 = System::new();
    if candidate_pids.is_empty() {
        return (stage2, false);
    }

    // A fresh System excludes exited candidates. If none refresh, sysinfo
    // cannot tell us whether every candidate exited or the snapshot failed.
    // Treat that result as inconclusive and let the caller fall back.
    let refreshed = refresh(&mut stage2, candidate_pids);
    (stage2, refreshed == 0)
}

#[cfg(target_os = "windows")]
fn collect_windows_sysinfo_candidates(
    mut name_matches: impl FnMut(&str) -> bool,
) -> (System, bool) {
    // Skip executable and command-line reads in this pass. The Windows
    // sysinfo backend still opens process handles while making the snapshot.
    let mut stage1 = System::new();
    stage1.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    if stage1.processes().is_empty() {
        return (stage1, true);
    }

    let current_pid = std::process::id();
    let candidate_pids: Vec<Pid> = stage1
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            if pid.as_u32() == current_pid {
                return None;
            }
            let name = windows_probe_name_key(&process.name().to_string_lossy());
            name_matches(&name).then_some(*pid)
        })
        .collect();
    drop(stage1);

    refresh_windows_sysinfo_candidate_details(&candidate_pids, |stage2, pids| {
        stage2.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(pids),
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::Always)
                .with_cmd(UpdateKind::Always),
        )
    })
}

#[cfg(target_os = "windows")]
fn collect_antigravity_process_entries_from_sysinfo(
    expected_exe_path: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }
    let expected_file_name = Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(windows_probe_name_key);

    let (system, snapshot_empty) = collect_windows_sysinfo_candidates(|name| {
        expected_file_name.as_deref() == Some(name)
            || is_windows_antigravity_main_executable(name, "")
    });
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let pid_u32 = pid.as_u32();
        let name = process.name().to_string_lossy().to_lowercase();
        let exe_path = process
            .exe()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_lowercase();
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_lower = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");

        if !is_antigravity_main_process(&name, &exe_path, Some(&args_lower)) {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args);
                result.entries.push((pid_u32, dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

#[cfg(target_os = "linux")]
fn collect_antigravity_process_entries_from_proc(
    proc_root: &Path,
    expected_launch: &str,
) -> Vec<(u32, Option<String>)> {
    let mut result = Vec::new();
    let entries = match std::fs::read_dir(proc_root) {
        Ok(value) => value,
        Err(_) => return result,
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let pid_str = file_name.to_string_lossy();
        if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let process_dir = entry.path();
        let cmdline = match std::fs::read(process_dir.join("cmdline")) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let args = linux_proc_cmdline_args(&cmdline);
        if args.is_empty() {
            continue;
        }
        let exe_path = std::fs::read_link(process_dir.join("exe"))
            .ok()
            .and_then(|path| path.to_str().map(str::to_string))
            .unwrap_or_default();
        let exe_path_lower = exe_path.to_lowercase();
        let expected_executable_match =
            linux_process_matches_expected_launch(&process_dir, proc_root, &exe_path, expected_launch);
        if !is_linux_antigravity_process_candidate_from_tokens(
            &args,
            &exe_path_lower,
            expected_executable_match,
        ) {
            continue;
        }
        if !expected_executable_match
            && !linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
        {
            continue;
        }
        let dir = extract_user_data_dir_from_tokens(&args);
        result.push((pid, dir));
    }
    result
}

#[cfg(target_os = "linux")]
fn read_linux_process_entry(
    pid: u32,
    expected_launch: &str,
    allowed_user_data_dirs: &HashSet<String>,
    allow_missing_user_data_dir: bool,
) -> Option<(u32, Option<String>)> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args = linux_proc_cmdline_args(&cmdline);
    if args.is_empty() {
        return None;
    }
    let exe_path = std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()?
        .to_str()?
        .to_string();
    if exe_path.is_empty() {
        return None;
    }
    let expected_executable_match = linux_process_matches_expected_launch(
        &PathBuf::from(format!("/proc/{pid}")),
        Path::new("/proc"),
        &exe_path,
        expected_launch,
    );
    if !is_linux_antigravity_process_candidate_from_tokens(
        &args,
        &exe_path.to_ascii_lowercase(),
        expected_executable_match,
    ) {
        return None;
    }
    if !expected_executable_match
        && !linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
    {
        return None;
    }
    let user_data_dir = extract_user_data_dir_from_tokens(&args);
    if !persisted_linux_antigravity_identity_matches(
        expected_launch,
        &exe_path,
        user_data_dir.as_deref(),
        allowed_user_data_dirs,
        allow_missing_user_data_dir,
    ) {
        return None;
    }
    Some((pid, user_data_dir))
}

#[cfg(target_os = "linux")]
fn linux_antigravity_external_runtime_pid_matches_expected_launch(
    pid: u32,
    expected_launch: &str,
) -> bool {
    let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let args = linux_proc_cmdline_args(&cmdline);
    linux_antigravity_external_runtime_matches_expected_launch(&args, expected_launch)
}

#[cfg(target_os = "linux")]
fn append_persisted_linux_antigravity_pid(
    entries: &mut Vec<(u32, Option<String>)>,
    last_pid: Option<u32>,
    expected_launch: Option<&str>,
    allowed_user_data_dirs: &HashSet<String>,
    allow_missing_user_data_dir: bool,
) {
    let (Some(pid), Some(expected_launch)) = (last_pid, expected_launch) else {
        return;
    };
    if entries.iter().any(|(entry_pid, _)| *entry_pid == pid) {
        return;
    }
    if let Some(entry) = read_linux_process_entry(
        pid,
        expected_launch,
        allowed_user_data_dirs,
        allow_missing_user_data_dir,
    ) {
        entries.push(entry);
    }
}

pub fn collect_antigravity_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_antigravity_launch_path_for_match();
    if expected_launch.is_none() {
        return Vec::new();
    }

    #[cfg(target_os = "macos")]
    {
        let entries = collect_antigravity_process_entries_macos();
        if !entries.is_empty() {
            return filter_antigravity_entries_by_expected_launch_path(
                "AG",
                entries,
                expected_launch.clone(),
            );
        }
        let entries = collect_antigravity_process_entries_from_ps();
        if !entries.is_empty() {
            return filter_antigravity_entries_by_expected_launch_path(
                "AG",
                entries,
                expected_launch.clone(),
            );
        }
        // macOS 下避免回退到 sysinfo，防止触发 TCC「其他 App 数据」授权弹窗
        return Vec::new();
    }

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch
            .as_deref()
            .expect("expected launch path must exist");
        return resolve_windows_probe_with_sysinfo_first(
            "AG",
            strict_process_detect_enabled(),
            || collect_antigravity_process_entries_from_sysinfo(expected),
            || collect_antigravity_process_entries_from_powershell(expected),
        );
    }

    #[cfg(target_os = "linux")]
    {
        let expected = expected_launch
            .as_deref()
            .expect("expected launch path must exist");
        let entries = collect_antigravity_process_entries_from_proc(Path::new("/proc"), expected);
        if !entries.is_empty() {
            return filter_antigravity_entries_by_expected_launch_path(
                "AG",
                entries,
                expected_launch.clone(),
            );
        }
        return Vec::new();
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Vec::new()
    }
}

fn resolve_expected_antigravity_legacy_launch_path_for_match() -> Option<String> {
    let launch_path = match resolve_antigravity_legacy_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[AG Legacy Resolve] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return None;
        }
    };
    let normalized = normalize_path_for_compare(launch_path.to_string_lossy().as_ref());
    if normalized.is_empty() {
        crate::modules::logger::log_warn("[AG Legacy Resolve] 启动路径为空，跳过 PID 匹配");
        return None;
    }
    Some(normalized)
}

pub(crate) const ANTIGRAVITY_DESKTOP_PROBE_FAILED: &str = "ANTIGRAVITY_DESKTOP_PROBE_FAILED:";

#[cfg(target_os = "windows")]
fn collect_antigravity_legacy_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Result<Vec<(u32, Option<String>)>, String> {
    let mut result = Vec::new();
    let script = format!(
        "$ErrorActionPreference = 'Stop'; {}",
        build_windows_path_filtered_process_probe_script("Antigravity.exe", expected_exe_path)
    );
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output =
        output.map_err(|err| format!("{ANTIGRAVITY_DESKTOP_PROBE_FAILED} {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "{ANTIGRAVITY_DESKTOP_PROBE_FAILED} PowerShell exited with {}",
            output.status
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !is_windows_antigravity_legacy_main_command_line(cmdline) {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline);
        result.push((pid, dir));
    }
    Ok(result)
}

#[cfg(any(test, target_os = "windows"))]
fn is_windows_antigravity_legacy_main_args(args: &[String]) -> bool {
    let Some((executable, args)) = args.split_first() else {
        return false;
    };
    if !executable
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("Antigravity.exe"))
    {
        return false;
    }

    // The bundled agy-node uses Antigravity.exe with a Node bootstrap and
    // no Electron profile flag. It must never be treated as the default app.
    !args.iter().take_while(|arg| arg.as_str() != "--").any(|arg| {
        matches!(arg.split('=').next(), Some("--type" | "--import"))
    })
}

#[cfg(any(test, target_os = "windows"))]
fn is_windows_antigravity_legacy_main_command_line(cmdline: &str) -> bool {
    let args = parse_extra_args(cmdline);
    is_windows_antigravity_legacy_main_args(&args)
}

#[cfg(target_os = "windows")]
fn collect_antigravity_legacy_process_entries_from_sysinfo(
    expected_exe_path: &str,
    (system, snapshot_empty): (System, bool),
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }

    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let tokens: Vec<String> = args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect();
                if !is_windows_antigravity_legacy_main_args(&tokens) {
                    continue;
                }
                let dir = extract_user_data_dir(args);
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

#[cfg(test)]
mod windows_antigravity_legacy_process_tests {
    use super::*;

    #[test]
    fn desktop_restart_distinguishes_absence_from_probe_failure_before_and_after_close() {
        type ProbeResult = Result<Vec<(u32, Option<String>)>, String>;
        let run = |initial: ProbeResult, remaining: ProbeResult, expected_closed| {
            let closed = std::cell::Cell::new(false);
            let result = close_managed_instances_common(
                "AG Legacy Close",
                "close",
                "no targets",
                "not running",
                "Antigravity",
                "close failed",
                &["default".to_owned()],
                20,
                |pids, _| {
                    assert_eq!(pids, [42]);
                    closed.set(true);
                    Ok(())
                },
                || initial.clone(),
                |entries, _| entries.iter().map(|entry| entry.0).collect(),
                |_| remaining.clone(),
                None,
                None,
                None,
            );
            assert_eq!(closed.get(), expected_closed);
            result
        };
        let probe_failed = format!("{ANTIGRAVITY_DESKTOP_PROBE_FAILED} timed out");
        assert_eq!(run(Ok(Vec::new()), Ok(Vec::new()), false), Ok(()));
        assert_eq!(run(Ok(vec![(42, None)]), Ok(Vec::new()), true), Ok(()));
        assert_eq!(
            run(Err(probe_failed.clone()), Ok(Vec::new()), false),
            Err(probe_failed.clone())
        );
        assert_eq!(
            run(Ok(vec![(42, None)]), Err(probe_failed.clone()), true),
            Err(probe_failed)
        );
    }

    #[test]
    fn node_sidecars_never_match_either_desktop_profile() {
        let main = r#""C:\Program Files\Antigravity\Antigravity.exe" --reuse-window"#;
        let named = r#""C:\Program Files\Antigravity\Antigravity.exe" "--user-data-dir=C:\Users\me\Second Profile""#;
        let sidecar = r#""C:\Program Files\Antigravity\Antigravity.exe" "--import=file:///C:/Users/me/isolated/.gemini/antigravity/lib/node_modules/sidecar/sdk.mjs" "C:\Users\me\isolated\.gemini\config\plugins\agy-powertools\sidecars\inspector\main.mjs""#;
        let renderer = r#""C:\Program Files\Antigravity\Antigravity.exe" --type=renderer "--user-data-dir=C:\Users\me\Second Profile""#;
        let entries: Vec<_> = [(10, main), (11, named), (12, sidecar), (13, renderer)]
            .into_iter()
            .filter(|(_, command)| is_windows_antigravity_legacy_main_command_line(command))
            .map(|(pid, command)| (pid, extract_user_data_dir_from_command_line(command)))
            .collect();

        let default_dir = normalize_path_for_compare(r"C:\Users\me\Antigravity");
        let named_dir = normalize_path_for_compare(r"C:\Users\me\Second Profile");
        assert_eq!(
            collect_matching_pids_by_user_data_dir(&entries, &default_dir, true),
            [10]
        );
        assert_eq!(
            collect_matching_pids_by_user_data_dir(&entries, &named_dir, false),
            [11]
        );
    }

    #[test]
    fn sysinfo_first_skips_powershell_when_snapshot_is_complete() {
        let ps_calls = std::cell::Cell::new(0usize);
        let matched = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            || WindowsSysinfoProbeResult {
                entries: vec![(101, Some("dir-a".to_string()))],
                ..Default::default()
            },
            || {
                ps_calls.set(ps_calls.get() + 1);
                vec![(999, None)]
            },
        );
        assert_eq!(matched, vec![(101, Some("dir-a".to_string()))]);
        assert_eq!(ps_calls.get(), 0);

        let absent = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            WindowsSysinfoProbeResult::default,
            || {
                ps_calls.set(ps_calls.get() + 1);
                vec![(999, None)]
            },
        );
        assert!(absent.is_empty());
        assert_eq!(ps_calls.get(), 0);
    }

    #[test]
    fn sysinfo_first_falls_back_when_incomplete_or_strict() {
        let ps_calls = std::cell::Cell::new(0usize);
        let from_ps = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            || WindowsSysinfoProbeResult {
                entries: vec![(10, None)],
                missing_cmd: 1,
                ..Default::default()
            },
            || {
                ps_calls.set(ps_calls.get() + 1);
                vec![(20, Some("from-ps".to_string()))]
            },
        );
        assert_eq!(from_ps, vec![(20, Some("from-ps".to_string()))]);
        assert_eq!(ps_calls.get(), 1);

        // If PowerShell returns empty on fallback, keep readable sysinfo matches.
        let kept = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            || WindowsSysinfoProbeResult {
                entries: vec![(10, Some("readable".to_string()))],
                missing_exe: 1,
                ..Default::default()
            },
            || {
                ps_calls.set(ps_calls.get() + 1);
                Vec::new()
            },
        );
        assert_eq!(kept, vec![(10, Some("readable".to_string()))]);
        assert_eq!(ps_calls.get(), 2);

        // Empty OS snapshot triggers PowerShell fallback.
        let snapshot_fallback = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            || WindowsSysinfoProbeResult {
                snapshot_empty: true,
                ..Default::default()
            },
            || {
                ps_calls.set(ps_calls.get() + 1);
                vec![(30, None)]
            },
        );
        assert_eq!(snapshot_fallback, vec![(30, None)]);
        assert_eq!(ps_calls.get(), 3);

        // Strict mode bypasses sysinfo and invokes PowerShell directly.
        let sysinfo_calls = std::cell::Cell::new(0usize);
        let strict = resolve_windows_probe_with_sysinfo_first(
            "Test",
            true,
            || {
                sysinfo_calls.set(sysinfo_calls.get() + 1);
                WindowsSysinfoProbeResult {
                    entries: vec![(10, None)],
                    ..Default::default()
                }
            },
            || {
                ps_calls.set(ps_calls.get() + 1);
                vec![(40, None)]
            },
        );
        assert_eq!(strict, vec![(40, None)]);
        assert_eq!(sysinfo_calls.get(), 0);
        assert_eq!(ps_calls.get(), 4);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn sysinfo_incomplete_second_snapshot_uses_powershell() {
        let pid = Pid::from_u32(std::process::id());
        let (_, absent_is_incomplete) = refresh_windows_sysinfo_candidate_details(&[], |_, _| {
            panic!("no candidates should skip the second refresh")
        });
        assert!(!absent_is_incomplete);

        let entries = resolve_windows_probe_with_sysinfo_first(
            "Test",
            false,
            || {
                let (_, snapshot_empty) =
                    refresh_windows_sysinfo_candidate_details(&[pid], |_, pids| {
                        assert_eq!(pids, &[pid]);
                        0
                    });
                WindowsSysinfoProbeResult {
                    snapshot_empty,
                    ..Default::default()
                }
            },
            || vec![(pid.as_u32(), None)],
        );
        assert_eq!(entries, vec![(pid.as_u32(), None)]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn sysinfo_unverified_exe_requires_powershell() {
        let mut result = WindowsSysinfoProbeResult::default();
        let verified = Path::new(r"C:\Apps\Editor.exe");
        assert_eq!(
            result.verified_exe(Some(verified)).as_deref(),
            Some(normalize_path_for_compare(verified.to_str().unwrap()).as_str()),
        );
        assert!(!result.needs_powershell_fallback());
        assert_eq!(result.verified_exe(None), None);
        assert_eq!(result.verified_exe(Some(Path::new(""))), None);
        assert_eq!(result.verified_exe(Some(Path::new("Editor.exe"))), None);
        let long_path = format!(r"C:\Apps\{}\Editor.exe", "a".repeat(255));
        assert_eq!(result.verified_exe(Some(Path::new(&long_path))), None);
        assert_eq!(result.missing_exe, 4);
        let entries =
            resolve_windows_probe_with_sysinfo_first("Test", false, || result, || vec![(45, None)]);
        assert_eq!(entries, vec![(45, None)]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_probe_names_use_same_case_normalization_as_paths() {
        let expected = normalize_path_for_compare(r"C:\Apps\Éditeur.exe");
        let basename = expected.rsplit('\\').next().unwrap();
        assert_eq!(windows_probe_name_key("Éditeur.exe"), basename);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_sysinfo_two_stage_probe_reads_live_child_exe_and_args() {
        use std::io::{BufRead, Write};
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;

        const CHILD_ENV: &str = "COCKPIT_TEST_SYSINFO_PROBE_CHILD";
        const FAKE_PROFILE: &str = r"C:\CockpitSysinfoProbeTest\Profile With Spaces";

        if std::env::var_os(CHILD_ENV).is_some() {
            println!("ready");
            std::io::stdout().flush().unwrap();
            let _ = std::io::stdin().read_line(&mut String::new());
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Éditeur-CockpitProbe.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let expected_exe = normalize_path_for_compare(&exe.to_string_lossy());
        let test_name = std::thread::current().name().unwrap().to_string();

        let mut child = Command::new(&exe)
            .args([
                "--exact",
                &test_name,
                "--nocapture",
                "--skip",
                &format!("--user-data-dir={FAKE_PROFILE}"),
            ])
            .env(CHILD_ENV, "1")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();

        let reader = std::io::BufReader::new(child.stdout.take().unwrap());
        assert!(
            reader
                .lines()
                .map_while(Result::ok)
                .any(|line| line.trim() == "ready"),
            "child test process exited before signaling ready"
        );

        let probe = collect_named_electron_process_entries_from_sysinfo(
            &expected_exe,
            "cockpit-sysinfo-probe-fallback.exe",
        );
        drop(child.stdin.take());
        let _ = child.wait();

        assert!(
            !probe.needs_powershell_fallback(),
            "expected complete sysinfo probe, got {probe:?}"
        );
        let expected_dir = normalize_path_for_compare(FAKE_PROFILE);
        assert!(
            probe
                .entries
                .iter()
                .any(|(pid, dir)| *pid == child.id() && dir.as_deref() == Some(expected_dir.as_str())),
            "expected child pid {} with dir {expected_dir} in {:?}",
            child.id(),
            probe.entries
        );
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn try_collect_antigravity_legacy_process_entries(
) -> Result<Vec<(u32, Option<String>)>, String> {
    // Transactions resolve the path before taking a fresh snapshot for close/restart.
    let expected = require_antigravity_desktop_path()?;
    probe_antigravity_desktop(Some(expected))
}

#[cfg(target_os = "windows")]
fn require_antigravity_desktop_path() -> Result<String, String> {
    resolve_expected_antigravity_legacy_launch_path_for_match()
        .ok_or_else(|| format!("{ANTIGRAVITY_DESKTOP_PROBE_FAILED} missing desktop launch path"))
}

#[cfg(target_os = "windows")]
fn probe_antigravity_desktop(
    verified_path: Option<String>,
) -> Result<Vec<(u32, Option<String>)>, String> {
    let snapshot = (!strict_process_detect_enabled())
        .then(|| collect_windows_sysinfo_candidates(|name| name == "antigravity.exe"));
    // Only a successful native snapshot can rule out a running app without a path.
    let expected = match verified_path {
        Some(path) => path,
        None if snapshot.as_ref().is_some_and(|(system, failed)| {
            !failed && system.processes().is_empty()
        }) => return Ok(Vec::new()),
        None => require_antigravity_desktop_path()?,
    };
    if let Some(snapshot) = snapshot {
        let sysinfo_result =
            collect_antigravity_legacy_process_entries_from_sysinfo(&expected, snapshot);
        if !sysinfo_result.needs_powershell_fallback() {
            return Ok(sysinfo_result.entries);
        }
        crate::modules::logger::log_warn(&format!(
            "[AG Legacy Probe] sysinfo probe incomplete (snapshot_empty={}, missing_exe={}, missing_cmd={}); fallback to PowerShell probe",
            sysinfo_result.snapshot_empty,
            sysinfo_result.missing_exe,
            sysinfo_result.missing_cmd
        ));
    }
    collect_antigravity_legacy_process_entries_from_powershell(&expected)
}

pub fn collect_antigravity_legacy_process_entries() -> Vec<(u32, Option<String>)> {
    #[cfg(target_os = "windows")]
    return probe_antigravity_desktop(None).unwrap_or_else(|err| {
        crate::modules::logger::log_warn(&format!("[AG Legacy Probe] {err}"));
        Vec::new()
    });

    #[cfg(not(target_os = "windows"))]
    let expected_launch = resolve_expected_antigravity_legacy_launch_path_for_match();
    #[cfg(not(target_os = "windows"))]
    if expected_launch.is_none() {
        return Vec::new();
    }

    #[cfg(target_os = "macos")]
    {
        let entries = collect_antigravity_legacy_process_entries_from_ps();
        if !entries.is_empty() {
            return filter_antigravity_entries_by_expected_launch_path(
                "AG Legacy",
                entries,
                expected_launch,
            );
        }
        return Vec::new();
    }

    #[cfg(target_os = "linux")]
    {
        let expected = expected_launch
            .as_deref()
            .expect("expected launch path must exist");
        // The process scan verifies the executable. Profile matching happens
        // later, where a missing flag identifies the default instance.
        let entries = collect_antigravity_process_entries_from_proc(Path::new("/proc"), expected);
        return filter_antigravity_entries_by_expected_launch_path(
            "AG Legacy",
            entries,
            expected_launch,
        );
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Vec::new()
    }
}

fn pick_preferred_pid(mut pids: Vec<u32>) -> Option<u32> {
    if pids.is_empty() {
        return None;
    }
    pids.sort();
    pids.dedup();
    pids.first().copied()
}

fn normalize_non_empty_path_for_compare(value: &str) -> Option<String> {
    let normalized = normalize_path_for_compare(value);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn build_user_data_dir_match_target(
    requested_user_data_dir: Option<&str>,
    default_user_data_dir: Option<String>,
    fallback_to_default_when_missing: bool,
) -> Option<(String, bool)> {
    let requested_target =
        requested_user_data_dir.and_then(|value| normalize_non_empty_path_for_compare(value));
    let default_target =
        default_user_data_dir.and_then(|value| normalize_non_empty_path_for_compare(&value));
    let target = requested_target.or_else(|| {
        if fallback_to_default_when_missing {
            default_target.clone()
        } else {
            None
        }
    })?;
    let allow_none_for_target = default_target
        .as_ref()
        .map(|value| value == &target)
        .unwrap_or(false);
    Some((target, allow_none_for_target))
}

fn collect_matching_pids_by_user_data_dir(
    entries: &[(u32, Option<String>)],
    target_dir: &str,
    allow_none_for_target: bool,
) -> Vec<u32> {
    let mut explicit_matches = Vec::new();
    let mut missing_dir_matches = Vec::new();
    for (pid, dir) in entries {
        match dir.as_ref() {
            Some(value) => {
                let normalized = normalize_path_for_compare(value);
                if !normalized.is_empty() && normalized == target_dir {
                    explicit_matches.push(*pid);
                }
            }
            None => {
                if allow_none_for_target {
                    missing_dir_matches.push(*pid);
                }
            }
        }
    }
    // 精确 `--user-data-dir` 匹配优先于「无目录参数」兜底：多开实例的窗口进程
    // 可能不暴露目录（dir=None），若目标恰好是默认目录，无条件兜底会把这些
    // 进程误判为默认实例，切号时误杀其它账号窗口，或把其它账号 PID 报成运行中。
    // 只有当目标实例没有任何精确匹配时，才启用兜底以兼容旧版启动方式。
    if !explicit_matches.is_empty() {
        return explicit_matches;
    }
    missing_dir_matches
}

fn resolve_pid_from_entries_by_user_data_dir(
    last_pid: Option<u32>,
    target_dir: &str,
    allow_none_for_target: bool,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    if target_dir.is_empty() {
        return None;
    }

    let matches =
        collect_matching_pids_by_user_data_dir(entries, target_dir, allow_none_for_target);

    if let Some(pid) = last_pid {
        if is_pid_running(pid) && matches.contains(&pid) {
            return Some(pid);
        }
        if is_pid_running(pid) {
            crate::modules::logger::log_warn(&format!(
                "[PID Resolve] 忽略不匹配的 last_pid={}，target={}，matched_pids={}",
                pid,
                summarize_text_for_process_log(target_dir, 96),
                summarize_pid_list_for_log(&matches)
            ));
        }
    }

    pick_preferred_pid(matches)
}

fn get_default_antigravity_user_data_dir() -> Option<String> {
    crate::modules::instance::get_default_user_data_dir()
        .ok()
        .map(|value| normalize_path_for_compare(&value.to_string_lossy()))
        .filter(|value| !value.is_empty())
}

fn get_default_antigravity_legacy_user_data_dir() -> Option<String> {
    crate::modules::antigravity_legacy_instance::get_default_user_data_dir()
        .ok()
        .map(|value| normalize_path_for_compare(&value.to_string_lossy()))
        .filter(|value| !value.is_empty())
}

fn resolve_antigravity_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_antigravity_user_data_dir(),
        !strict_process_detect_enabled(),
    )
}

fn resolve_antigravity_legacy_target_and_fallback(
    user_data_dir: Option<&str>,
) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_antigravity_legacy_user_data_dir(),
        !strict_process_detect_enabled(),
    )
}

fn resolve_vscode_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_vscode_user_data_dir_for_os(),
        !strict_process_detect_enabled(),
    )
}

fn resolve_codebuddy_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_codebuddy_user_data_dir_for_os(),
        !strict_process_detect_enabled(),
    )
}

fn resolve_codebuddy_cn_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_codebuddy_cn_user_data_dir_for_os(),
        !strict_process_detect_enabled(),
    )
}

fn resolve_qoder_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    let target = match user_data_dir {
        Some(path) => normalize_non_empty_path_for_compare(path)?,
        None => normalize_non_empty_path_for_compare(&get_default_qoder_user_data_dir_for_os()?)?,
    };
    let unflagged = get_unflagged_qoder_user_data_dir()
        .and_then(|path| normalize_non_empty_path_for_compare(&path));
    let allow_none = unflagged.as_deref() == Some(target.as_str());
    Some((target, allow_none))
}

fn get_unflagged_qoder_user_data_dir() -> Option<String> {
    let executable = resolve_qoder_launch_path().ok();
    crate::modules::qoder_paths::user_data_dir(&[], executable.as_deref())
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

pub(crate) fn same_qoder_profile_path(left: &Path, right: &Path) -> bool {
    normalize_path_for_compare(&left.to_string_lossy())
        == normalize_path_for_compare(&right.to_string_lossy())
}

fn resolve_trae_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    resolve_trae_target_and_fallback_for_platform(
        user_data_dir,
        crate::modules::trae_account::TraePlatformKind::Trae,
    )
}

fn resolve_trae_target_and_fallback_for_platform(
    user_data_dir: Option<&str>,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<(String, bool)> {
    build_user_data_dir_match_target(
        user_data_dir,
        get_default_trae_user_data_dir_for_platform_for_os(platform),
        !strict_process_detect_enabled(),
    )
}

fn resolve_workbuddy_target_and_fallback(user_data_dir: Option<&str>) -> Option<(String, bool)> {
    // Prefer matching Electron userData (`.../app`) which is what the official
    // process command line contains (`--user-data-dir=~/.workbuddy/app`).
    let normalized_request = user_data_dir.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        crate::modules::workbuddy_instance::resolve_workbuddy_runtime_dirs(trimmed)
            .ok()
            .map(|(_, electron_dir)| electron_dir.to_string_lossy().to_string())
            .or_else(|| Some(trimmed.to_string()))
    });
    build_user_data_dir_match_target(
        normalized_request.as_deref(),
        get_default_workbuddy_user_data_dir_for_os(),
        !strict_process_detect_enabled(),
    )
}

#[cfg(target_os = "windows")]
fn get_default_codex_windows_app_user_data_dir() -> Option<String> {
    let appdata = std::env::var("APPDATA").ok()?;
    let legacy_dir = std::path::PathBuf::from(&appdata).join("Codex");
    let modern_dir = legacy_dir.join("web").join("Codex");
    let target = if modern_dir.exists() {
        modern_dir
    } else if legacy_dir.exists() {
        legacy_dir
    } else {
        modern_dir
    };
    Some(target.to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
fn get_managed_codex_windows_app_user_data_dir(codex_home: &str) -> Option<String> {
    let trimmed = codex_home.trim();
    if trimmed.is_empty() {
        return None;
    }
    crate::modules::codex_instance::get_windows_app_user_data_dir(Path::new(trimmed))
        .ok()
        .map(|value| value.to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
fn get_default_codex_windows_app_user_data_dirs(default_codex_home: &str) -> HashSet<String> {
    let mut dirs = HashSet::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = std::path::PathBuf::from(appdata).join("Codex");
        for app_dir in [base.clone(), base.join("web").join("Codex")] {
            let normalized = normalize_path_for_compare(&app_dir.to_string_lossy());
            if !normalized.is_empty() {
                dirs.insert(normalized);
            }
        }
    }
    if let Some(app_dir) = get_managed_codex_windows_app_user_data_dir(default_codex_home) {
        let normalized = normalize_path_for_compare(&app_dir);
        if !normalized.is_empty() {
            dirs.insert(normalized);
        }
    }
    dirs
}

#[cfg(target_os = "windows")]
fn is_codex_windows_main_process_command_line(cmdline: &str) -> bool {
    let lower = cmdline.to_ascii_lowercase();
    !lower.is_empty() && !is_helper_command_line(&lower) && !lower.contains("crashpad_handler")
}

#[cfg(target_os = "windows")]
fn is_codex_windows_resource_process_command_line(cmdline: &str) -> bool {
    let lower = cmdline.to_ascii_lowercase();
    lower.contains(r"\app\resources\codex.exe") || lower.contains("resources\\codex.exe")
}

#[cfg(target_os = "windows")]
fn get_codex_windows_resource_exec_path() -> Option<String> {
    let launch_path = resolve_codex_launch_path().ok()?;
    let resource_path = launch_path.parent()?.join("resources").join("codex.exe");
    Some(resource_path.to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
fn collect_codex_windows_resource_process_pids() -> Vec<u32> {
    let Some(expected_exe_path) = get_codex_windows_resource_exec_path() else {
        return Vec::new();
    };
    let expected = normalize_path_for_compare(&expected_exe_path);
    if expected.is_empty() {
        return Vec::new();
    }

    let entries = resolve_windows_probe_with_sysinfo_first(
        "Codex Resource",
        strict_process_detect_enabled(),
        || {
            let (system, snapshot_empty) =
                collect_windows_sysinfo_candidates(|name| name == "codex.exe");
            if snapshot_empty {
                return WindowsSysinfoProbeResult {
                    snapshot_empty: true,
                    ..Default::default()
                };
            }
            let mut result = WindowsSysinfoProbeResult::default();
            for (pid, process) in system.processes() {
                let args = process.cmd();
                if args.is_empty() {
                    result.missing_cmd += 1;
                    continue;
                }
                let Some(resolved_exe) = result.verified_exe(process.exe()) else {
                    continue;
                };
                if !is_matching_codex_windows_exe(&resolved_exe, &expected) {
                    continue;
                }
                let args_line = args
                    .iter()
                    .map(|arg| arg.to_string_lossy().to_string())
                    .collect::<Vec<String>>()
                    .join(" ");
                if is_codex_windows_resource_process_command_line(&args_line) {
                    result.entries.push((pid.as_u32(), None));
                }
            }
            result.entries.sort_by_key(|(pid, _)| *pid);
            result.entries.dedup_by(|a, b| a.0 == b.0);
            result
        },
        || {
            let script =
                build_windows_path_filtered_process_probe_script("codex.exe", &expected_exe_path);
            let mut entries = Vec::new();
            let output = powershell_output_with_timeout(
                &["-NoProfile", "-Command", &script],
                WINDOWS_PROCESS_PROBE_TIMEOUT,
            );
            if let Ok(output) = output {
                if output.status.success() {
                    for line in String::from_utf8_lossy(&output.stdout).lines() {
                        let line = line.trim();
                        if line.is_empty() {
                            continue;
                        }
                        let mut parts = line.splitn(2, '|');
                        let pid_str = parts.next().unwrap_or("").trim();
                        let cmdline = parts.next().unwrap_or("").trim();
                        let Ok(pid) = pid_str.parse::<u32>() else {
                            continue;
                        };
                        if is_codex_windows_resource_process_command_line(cmdline) {
                            entries.push((pid, None));
                        }
                    }
                }
            }
            entries.sort_by_key(|(pid, _)| *pid);
            entries.dedup_by(|a, b| a.0 == b.0);
            entries
        },
    );
    entries.into_iter().map(|(pid, _)| pid).collect()
}

#[cfg(target_os = "windows")]
fn resolve_codex_windows_target_and_fallback(codex_home: Option<&str>) -> Option<(String, bool)> {
    match codex_home {
        Some(home) => build_user_data_dir_match_target(
            get_managed_codex_windows_app_user_data_dir(home).as_deref(),
            get_default_codex_windows_app_user_data_dir(),
            false,
        ),
        None => build_user_data_dir_match_target(
            None,
            get_default_codex_windows_app_user_data_dir(),
            true,
        ),
    }
}

#[cfg(target_os = "macos")]
fn qoder_macos_process_profile(cmdline: &str, expected: &str) -> Option<Option<String>> {
    let executable = extract_macos_exe_from_cmdline(cmdline)?;
    if executable != expected
        && (Path::new(&executable).file_name() != Path::new(expected).file_name()
            || normalize_path_for_compare(&executable) != expected)
    {
        return None;
    }
    let args = &cmdline[executable.len()..];
    if split_command_tokens(args)
        .iter()
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| arg == "--type" || arg.starts_with("--type="))
    {
        return None;
    }
    let profile_args = args.split_once(" -- ").map_or(args, |(before, _)| before);
    Some(extract_user_data_dir_from_command_line(profile_args))
}

#[cfg(target_os = "macos")]
fn collect_qoder_process_entries_macos(expected: &str) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let output = Command::new("ps").args(["-axww", "-o", "pid=,command="]).output();
    if let Ok(output) = output {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
            let pid_str = parts.next().unwrap_or("").trim();
            let cmdline = parts.next().unwrap_or("").trim();
            let pid = match pid_str.parse::<u32>() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if let Some(dir) = qoder_macos_process_profile(cmdline, expected) {
                entries.push((pid, dir));
            }
        }
    }
    entries
}

#[cfg(target_os = "macos")]
fn collect_trae_process_entries_macos_for_platform(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let bundle_pattern = format!(
        "{}/contents/macos/",
        platform.macos_app_name().to_ascii_lowercase()
    );
    let output = Command::new("ps").args(["-axo", "pid,command"]).output();
    if let Ok(output) = output {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines().skip(1) {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
            let pid_str = parts.next().unwrap_or("").trim();
            let cmdline = parts.next().unwrap_or("").trim();
            let pid = match pid_str.parse::<u32>() {
                Ok(value) => value,
                Err(_) => continue,
            };
            let lower = cmdline.to_lowercase();
            let is_trae = lower.contains(&bundle_pattern);
            if !is_trae {
                continue;
            }
            if lower.contains("crashpad_handler") || is_helper_command_line(&lower) {
                continue;
            }
            let dir = extract_user_data_dir_from_command_line(cmdline);
            entries.push((pid, dir));
        }
    }
    entries
}

pub fn resolve_qoder_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_qoder_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_qoder_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_qoder_process_entries();
    resolve_qoder_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub fn resolve_trae_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_trae_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub(crate) fn resolve_trae_pid_from_entries_for_platform(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<u32> {
    let (target, allow_none_for_target) =
        resolve_trae_target_and_fallback_for_platform(user_data_dir, platform)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_trae_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_trae_process_entries();
    resolve_trae_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub fn resolve_trae_pid_for_platform(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<u32> {
    let entries = collect_trae_process_entries_for_platform(platform);
    resolve_trae_pid_from_entries_for_platform(last_pid, user_data_dir, &entries, platform)
}

pub fn resolve_antigravity_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_antigravity_target_and_fallback(user_data_dir)?;
    let matches = collect_matching_pids_by_user_data_dir(entries, &target, allow_none_for_target);

    if let Some(pid) = last_pid {
        if is_pid_running(pid) && matches.contains(&pid) {
            return Some(pid);
        }
        if is_pid_running(pid) {
            crate::modules::logger::log_warn(&format!(
                "[AG Resolve] 忽略不匹配的 last_pid={}，target={}，matched_pids={}",
                pid,
                summarize_text_for_process_log(&target, 96),
                summarize_pid_list_for_log(&matches)
            ));
        }
    }

    pick_preferred_pid(matches)
}

pub fn resolve_antigravity_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    #[cfg(target_os = "linux")]
    let mut entries = collect_antigravity_process_entries();
    #[cfg(not(target_os = "linux"))]
    let entries = collect_antigravity_process_entries();
    #[cfg(target_os = "linux")]
    {
        let (allowed_user_data_dirs, allow_missing_user_data_dir) =
            resolve_antigravity_target_and_fallback(user_data_dir)
                .map(|(target, allow_missing)| (HashSet::from([target]), allow_missing))
                .unwrap_or_default();
        let expected_launch = resolve_expected_antigravity_launch_path_for_match();
        append_persisted_linux_antigravity_pid(
            &mut entries,
            last_pid,
            expected_launch.as_deref(),
            &allowed_user_data_dirs,
            allow_missing_user_data_dir,
        );
    }
    resolve_antigravity_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub fn resolve_antigravity_legacy_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) =
        resolve_antigravity_legacy_target_and_fallback(user_data_dir)?;
    let matches = collect_matching_pids_by_user_data_dir(entries, &target, allow_none_for_target);

    if let Some(pid) = last_pid {
        if is_pid_running(pid) && matches.contains(&pid) {
            return Some(pid);
        }
        if is_pid_running(pid) {
            crate::modules::logger::log_warn(&format!(
                "[AG Legacy Resolve] 忽略不匹配的 last_pid={}，target={}，matched_pids={}",
                pid,
                summarize_text_for_process_log(&target, 96),
                summarize_pid_list_for_log(&matches)
            ));
        }
    }

    pick_preferred_pid(matches)
}

pub fn resolve_antigravity_legacy_pid(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
) -> Option<u32> {
    let entries = collect_antigravity_legacy_process_entries();
    resolve_antigravity_legacy_pid_from_entries(last_pid, user_data_dir, &entries)
}

#[cfg(target_os = "macos")]
fn focus_window_by_pid(pid: u32) -> Result<(), String> {
    let script = format!(
        "tell application \"System Events\" to set frontmost of (first process whose unix id is {}) to true",
        pid
    );
    crate::modules::logger::log_info(&format!("[Focus] macOS osascript start pid={}", pid));
    let output = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("调用 osascript 失败: {}", e))?;
    if output.status.success() {
        crate::modules::logger::log_info(&format!("[Focus] macOS osascript success pid={}", pid));
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "窗口聚焦失败，请检查系统辅助功能权限: {}",
        stderr.trim()
    ))
}

#[cfg(target_os = "windows")]
fn focus_window_by_pid(pid: u32) -> Result<(), String> {
    let command = format!(
        r#"$targetPid={pid};$h=[IntPtr]::Zero;for($i=0;$i -lt 20;$i++){{$p=Get-Process -Id $targetPid -ErrorAction Stop;$h=$p.MainWindowHandle;if ($h -ne 0) {{ break }};Start-Sleep -Milliseconds 150}};if ($h -eq 0) {{ throw 'MAIN_WINDOW_HANDLE_EMPTY' }};Add-Type @' 
using System; 
using System.Runtime.InteropServices; 
public class Win32 {{ 
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd); 
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int nCmdShow); 
}} 
'@;[Win32]::ShowWindowAsync($h, 9) | Out-Null;[Win32]::SetForegroundWindow($h) | Out-Null;"#
    );
    crate::modules::logger::log_info(&format!("[Focus] Windows PowerShell start pid={}", pid));
    let output = powershell_output(&["-NoProfile", "-Command", &command])
        .map_err(|e| format!("调用 PowerShell 失败: {}", e))?;
    if output.status.success() {
        crate::modules::logger::log_info(&format!(
            "[Focus] Windows PowerShell success pid={}",
            pid
        ));
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("窗口聚焦失败: {}", stderr.trim()))
}

#[cfg(target_os = "linux")]
fn focus_window_by_pid(pid: u32) -> Result<(), String> {
    if let Ok(output) = Command::new("wmctrl").arg("-lp").output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let mut parts = line.split_whitespace();
                let win_id = parts.next();
                let _desktop = parts.next();
                let pid_str = parts.next();
                if let (Some(win_id), Some(pid_str)) = (win_id, pid_str) {
                    if pid_str == pid.to_string() {
                        let focus = Command::new("wmctrl").args(["-ia", win_id]).output();
                        if let Ok(focus) = focus {
                            if focus.status.success() {
                                crate::modules::logger::log_info(&format!(
                                    "[Focus] Linux wmctrl success pid={}",
                                    pid
                                ));
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
    }

    crate::modules::logger::log_info(&format!(
        "[Focus] Linux wmctrl not available or failed, trying xdotool pid={}",
        pid
    ));
    let output = Command::new("xdotool")
        .args(["search", "--pid", &pid.to_string(), "windowactivate"])
        .output()
        .map_err(|e| format!("调用 xdotool 失败: {}", e))?;
    if output.status.success() {
        crate::modules::logger::log_info(&format!("[Focus] Linux xdotool success pid={}", pid));
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("窗口聚焦失败: {}", stderr.trim()))
}

pub fn focus_antigravity_instance(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
) -> Result<u32, String> {
    let resolve_start = Instant::now();
    let pid = resolve_antigravity_pid(last_pid, user_data_dir)
        .ok_or_else(|| "实例未运行，无法定位窗口".to_string())?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Antigravity IDE resolve pid={} elapsed={}ms",
        pid,
        resolve_start.elapsed().as_millis()
    ));
    let focus_start = Instant::now();
    focus_window_by_pid(pid)?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Antigravity IDE focus pid={} elapsed={}ms",
        pid,
        focus_start.elapsed().as_millis()
    ));
    Ok(pid)
}

pub fn focus_antigravity_legacy_instance(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
) -> Result<u32, String> {
    let resolve_start = Instant::now();
    let pid = resolve_antigravity_legacy_pid(last_pid, user_data_dir)
        .ok_or_else(|| "实例未运行，无法定位窗口".to_string())?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Antigravity resolve pid={} elapsed={}ms",
        pid,
        resolve_start.elapsed().as_millis()
    ));
    let focus_start = Instant::now();
    focus_window_by_pid(pid)?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Antigravity focus pid={} elapsed={}ms",
        pid,
        focus_start.elapsed().as_millis()
    ));
    Ok(pid)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn resolve_codex_pid_from_entries(
    last_pid: Option<u32>,
    codex_home: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let target = codex_home
        .map(|value| normalize_path_for_compare(value))
        .filter(|value| !value.is_empty());
    // launchd can pass the standard home to the official macOS app. A
    // nonstandard home still belongs to a separately managed instance.
    #[cfg(target_os = "macos")]
    let standard_home = if target.is_none() {
        dirs::home_dir()
            .map(|home| normalize_path_for_compare(&home.join(".codex").to_string_lossy()))
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let standard_home: Option<String> = None;

    let mut matches = Vec::new();
    for (pid, home) in entries {
        match (&target, home.as_ref()) {
            (Some(target_home), Some(home)) => {
                let normalized = normalize_path_for_compare(home);
                if !normalized.is_empty() && &normalized == target_home {
                    matches.push(*pid);
                }
            }
            (None, None) => {
                matches.push(*pid);
            }
            (None, Some(home)) => {
                let normalized = normalize_path_for_compare(home);
                if normalized.is_empty() || standard_home.as_deref() == Some(normalized.as_str()) {
                    matches.push(*pid);
                }
            }
            _ => {}
        }
    }

    // `ps`/`pgrep` may briefly retain zombie entries after a GUI child exits. Never
    // resolve those stale PIDs back into an instance's running state.
    matches.retain(|pid| is_pid_running(*pid));

    if let Some(pid) = last_pid {
        if is_pid_running(pid) && matches.contains(&pid) {
            return Some(pid);
        }
        if is_pid_running(pid) {
            crate::modules::logger::log_warn(&format!(
                "[Codex Resolve] 忽略不匹配的 last_pid={}，target={}，matched_pids={}",
                pid,
                target
                    .as_deref()
                    .map(|value| summarize_text_for_process_log(value, 96))
                    .unwrap_or_else(|| "-".to_string()),
                summarize_pid_list_for_log(&matches)
            ));
        }
    }

    pick_preferred_pid(matches)
}

#[cfg(target_os = "windows")]
pub fn resolve_codex_pid_from_entries(
    last_pid: Option<u32>,
    codex_home: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_codex_windows_target_and_fallback(codex_home)?;
    let matches = collect_matching_pids_by_user_data_dir(entries, &target, allow_none_for_target);

    if let Some(pid) = last_pid {
        if is_pid_running(pid) && matches.contains(&pid) {
            return Some(pid);
        }
        if is_pid_running(pid) && !matches.is_empty() {
            crate::modules::logger::log_warn(&format!(
                "[Codex Resolve] 忽略不匹配的 last_pid={}，target={}，matched_pids={}",
                pid,
                summarize_text_for_process_log(&target, 96),
                summarize_pid_list_for_log(&matches)
            ));
        }
    }

    pick_preferred_pid(matches)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn resolve_codex_pid_from_entries(
    last_pid: Option<u32>,
    _codex_home: Option<&str>,
    _entries: &[(u32, Option<String>)],
) -> Option<u32> {
    last_pid.filter(|pid| is_pid_running(*pid))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn resolve_codex_pid(last_pid: Option<u32>, codex_home: Option<&str>) -> Option<u32> {
    let entries = collect_codex_process_entries();
    resolve_codex_pid_from_entries(last_pid, codex_home, &entries)
}

#[cfg(target_os = "windows")]
pub fn resolve_codex_pid(last_pid: Option<u32>, codex_home: Option<&str>) -> Option<u32> {
    let entries = collect_codex_process_entries();
    resolve_codex_pid_from_entries(last_pid, codex_home, &entries)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn resolve_codex_pid(last_pid: Option<u32>, _codex_home: Option<&str>) -> Option<u32> {
    last_pid.filter(|pid| is_pid_running(*pid))
}

pub fn focus_codex_instance(
    last_pid: Option<u32>,
    codex_home: Option<&str>,
) -> Result<u32, String> {
    let resolve_start = Instant::now();
    let pid = resolve_codex_pid(last_pid, codex_home)
        .ok_or_else(|| "实例未运行，无法定位窗口".to_string())?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Codex resolve pid={} elapsed={}ms",
        pid,
        resolve_start.elapsed().as_millis()
    ));
    let focus_start = Instant::now();
    focus_window_by_pid(pid)?;
    crate::modules::logger::log_info(&format!(
        "[Focus] Codex focus pid={} elapsed={}ms",
        pid,
        focus_start.elapsed().as_millis()
    ));
    Ok(pid)
}

#[cfg(target_os = "windows")]
fn collect_vscode_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries: Vec<(u32, Option<String>)> = Vec::new();
    let process_name = Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Code.exe");
    let script = build_windows_path_filtered_process_probe_script(process_name, expected_exe_path);
    let output = powershell_output(&["-Command", &script]);
    let output = match output {
        Ok(value) => value,
        Err(_) => return entries,
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
            let normalized = normalize_path_for_compare(&value);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        });
        entries.push((pid, dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn collect_vscode_process_entries_from_sysinfo(
    expected_exe_path: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }
    let expected_name = expected.rsplit('\\').next().unwrap_or("code.exe").to_string();

    let (system, snapshot_empty) =
        collect_windows_sysinfo_candidates(|name| name == expected_name || name == "code.exe");
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_line = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");
        if is_helper_command_line(&args_line) || args_line.contains("crashpad_handler") {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

pub fn collect_vscode_process_entries() -> Vec<(u32, Option<String>)> {
    let Some(expected_launch) = resolve_expected_vscode_launch_path_for_match() else {
        return Vec::new();
    };

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch.as_str();
        return resolve_windows_probe_with_sysinfo_first(
            "VSCode",
            strict_process_detect_enabled(),
            || collect_vscode_process_entries_from_sysinfo(expected),
            || collect_vscode_process_entries_from_powershell(expected),
        );
    }

    #[cfg(target_os = "macos")]
    {
        let mut entries = Vec::new();
        let expected_bundle = normalize_macos_app_root(Path::new(&expected_launch));
        let output = Command::new("ps").args(["-axo", "pid,command"]).output();
        if let Ok(output) = output {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines().skip(1) {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
                let pid_str = parts.next().unwrap_or("").trim();
                let cmdline = parts.next().unwrap_or("").trim();
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let lower = cmdline.to_lowercase();
                let bundle = extract_macos_exe_from_cmdline(cmdline)
                    .and_then(|exe| normalize_macos_app_root(Path::new(&exe)));
                if expected_bundle.is_none() || bundle != expected_bundle {
                    continue;
                }
                if lower.contains("crashpad_handler") || is_helper_command_line(&lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(cmdline);
                entries.push((pid, dir));
            }
        }
        return entries;
    }

    #[cfg(target_os = "linux")]
    {
        let mut entries = Vec::new();
        let expected_name = if crate::modules::vscode_paths::vscode_launch_path_is_insiders(
            &expected_launch,
        ) {
            "code-insiders"
        } else {
            "code"
        };
        if let Ok(proc_entries) = std::fs::read_dir("/proc") {
            for entry in proc_entries.flatten() {
                let file_name = entry.file_name();
                let pid_str = file_name.to_string_lossy();
                if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let cmdline_path = format!("/proc/{}/cmdline", pid);
                let cmdline = match std::fs::read(&cmdline_path) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if cmdline.is_empty() {
                    continue;
                }
                let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
                let cmd_lower = cmdline_str.to_lowercase();
                let Ok(exe_path) = std::fs::read_link(format!("/proc/{}/exe", pid)) else {
                    continue;
                };
                if exe_path.file_name().and_then(|name| name.to_str()) != Some(expected_name) {
                    continue;
                }
                if is_helper_command_line(&cmd_lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(&cmdline_str);
                entries.push((pid, dir));
            }
        }
        return entries;
    }
}

pub fn resolve_vscode_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_vscode_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_vscode_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_vscode_process_entries();
    resolve_vscode_pid_from_entries(last_pid, user_data_dir, &entries)
}

fn get_default_vscode_user_data_dir_for_os() -> Option<String> {
    crate::modules::vscode_paths::resolve_preferred_vscode_data_root()
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

#[cfg(target_os = "windows")]
fn collect_codebuddy_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let process_name = Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("CodeBuddy.exe");
    let script = build_windows_path_filtered_process_probe_script(process_name, expected_exe_path);
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output = match output {
        Ok(value) => value,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::TimedOut {
                crate::modules::logger::log_warn("[CodeBuddy Probe] PowerShell 进程探测超时（5s）");
            } else {
                crate::modules::logger::log_warn(&format!(
                    "[CodeBuddy Probe] PowerShell 进程探测失败: {}",
                    err
                ));
            }
            return entries;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[CodeBuddy Probe] PowerShell 进程探测返回非 0 状态: {}, stderr={}",
            output.status,
            stderr.trim()
        ));
        return entries;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
            let normalized = normalize_path_for_compare(&value);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        });
        entries.push((pid, dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn collect_codebuddy_process_entries_from_sysinfo(
    expected_exe_path: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }

    let expected_file_name = windows_probe_name_key(
        Path::new(expected_exe_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("codebuddy.exe"),
    );

    let (system, snapshot_empty) = collect_windows_sysinfo_candidates(|name| {
        name == expected_file_name || name == "codebuddy.exe"
    });
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_line = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");
        if is_helper_command_line(&args_line) || args_line.contains("crashpad_handler") {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

#[cfg(target_os = "windows")]
fn collect_workbuddy_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let process_name = Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("WorkBuddy.exe");
    let script = build_windows_path_filtered_process_probe_script(process_name, expected_exe_path);
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output = match output {
        Ok(value) => value,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::TimedOut {
                crate::modules::logger::log_warn("[WorkBuddy Probe] PowerShell 进程探测超时（5s）");
            } else {
                crate::modules::logger::log_warn(&format!(
                    "[WorkBuddy Probe] PowerShell 进程探测失败：{}",
                    err
                ));
            }
            return entries;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[WorkBuddy Probe] PowerShell 进程探测返回非 0 状态：{}, stderr={}",
            output.status,
            stderr.trim()
        ));
        return entries;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if workbuddy_acp_launcher(&lower) || is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
            let normalized = normalize_path_for_compare(&value);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        });
        entries.push((pid, dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn collect_workbuddy_process_entries_from_sysinfo(
    expected_exe_path: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }

    let expected_file_name = windows_probe_name_key(
        Path::new(expected_exe_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("workbuddy.exe"),
    );

    let (system, snapshot_empty) = collect_windows_sysinfo_candidates(|name| {
        name == expected_file_name || name == "workbuddy.exe"
    });
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_line = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");
        if workbuddy_acp_launcher(&args_line) || is_helper_command_line(&args_line) || args_line.contains("crashpad_handler") {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

#[cfg(target_os = "windows")]
fn collect_named_electron_process_entries_from_powershell(
    expected_exe_path: &str,
    fallback_process_name: &str,
    log_prefix: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let process_name = Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(fallback_process_name);
    let script = build_windows_path_filtered_process_probe_script(process_name, expected_exe_path);
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output = match output {
        Ok(value) => value,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[{} Probe] PowerShell process probe failed: {}",
                log_prefix, err
            ));
            return entries;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[{} Probe] PowerShell process probe returned non-zero: {}, stderr={}",
            log_prefix,
            output.status,
            stderr.trim()
        ));
        return entries;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
            let normalized = normalize_path_for_compare(&value);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        });
        entries.push((pid, dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn collect_named_electron_process_entries_from_sysinfo(
    expected_exe_path: &str,
    fallback_process_name: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }

    let expected_file_name = windows_probe_name_key(
        Path::new(expected_exe_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(fallback_process_name),
    );
    let fallback_file_name = windows_probe_name_key(fallback_process_name);

    let (system, snapshot_empty) = collect_windows_sysinfo_candidates(|name| {
        name == expected_file_name || name == fallback_file_name
    });
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_line = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");
        if is_helper_command_line(&args_line) || args_line.contains("crashpad_handler") {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

#[cfg(target_os = "linux")]
fn collect_named_electron_process_entries_from_proc(app_token: &str) -> Vec<(u32, Option<String>)> {
    let app_token = app_token.to_ascii_lowercase();
    let mut entries = Vec::new();
    if let Ok(proc_entries) = std::fs::read_dir("/proc") {
        for entry in proc_entries.flatten() {
            let file_name = entry.file_name();
            let pid_str = file_name.to_string_lossy();
            if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                continue;
            }
            let pid = match pid_str.parse::<u32>() {
                Ok(value) => value,
                Err(_) => continue,
            };
            let cmdline_path = format!("/proc/{}/cmdline", pid);
            let cmdline = match std::fs::read(&cmdline_path) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if cmdline.is_empty() {
                continue;
            }
            let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
            let cmd_lower = cmdline_str.to_lowercase();
            let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
                .unwrap_or_default();
            if !cmd_lower.contains(&app_token) && !exe_path.contains(&app_token) {
                continue;
            }
            if is_helper_command_line(&cmd_lower) {
                continue;
            }
            let dir = extract_user_data_dir_from_command_line(&cmdline_str);
            entries.push((pid, dir));
        }
    }
    entries
}

pub fn collect_codebuddy_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_codebuddy_launch_path_for_match();
    if expected_launch.is_none() {
        return Vec::new();
    }

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch
            .as_deref()
            .expect("expected launch path must exist");
        return resolve_windows_probe_with_sysinfo_first(
            "CodeBuddy",
            strict_process_detect_enabled(),
            || collect_codebuddy_process_entries_from_sysinfo(expected),
            || collect_codebuddy_process_entries_from_powershell(expected),
        );
    }

    #[cfg(target_os = "macos")]
    {
        let mut entries = Vec::new();
        let output = Command::new("ps").args(["-axo", "pid,command"]).output();
        if let Ok(output) = output {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines().skip(1) {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
                let pid_str = parts.next().unwrap_or("").trim();
                let cmdline = parts.next().unwrap_or("").trim();
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let lower = cmdline.to_lowercase();
                if !lower.contains("codebuddy.app/contents/macos/") {
                    continue;
                }
                if lower.contains("crashpad_handler") || is_helper_command_line(&lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(cmdline);
                entries.push((pid, dir));
            }
        }
        return entries;
    }

    #[cfg(target_os = "linux")]
    {
        let mut entries = Vec::new();
        if let Ok(proc_entries) = std::fs::read_dir("/proc") {
            for entry in proc_entries.flatten() {
                let file_name = entry.file_name();
                let pid_str = file_name.to_string_lossy();
                if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let cmdline_path = format!("/proc/{}/cmdline", pid);
                let cmdline = match std::fs::read(&cmdline_path) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if cmdline.is_empty() {
                    continue;
                }
                let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
                let cmd_lower = cmdline_str.to_lowercase();
                let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
                    .ok()
                    .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
                    .unwrap_or_default();
                if !cmd_lower.contains("codebuddy") && !exe_path.contains("/codebuddy") {
                    continue;
                }
                if is_helper_command_line(&cmd_lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(&cmdline_str);
                entries.push((pid, dir));
            }
        }
        return entries;
    }
}

pub fn collect_codebuddy_cn_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_codebuddy_cn_launch_path_for_match();
    let Some(expected) = expected_launch.as_deref() else { return Vec::new() };

    #[cfg(target_os = "windows")]
    {
        return resolve_windows_probe_with_sysinfo_first(
            "CodeBuddy CN",
            strict_process_detect_enabled(),
            || collect_codebuddy_process_entries_from_sysinfo(expected),
            || collect_codebuddy_process_entries_from_powershell(expected),
        );
    }

    #[cfg(target_os = "macos")]
    {
        let mut entries = Vec::new();
        let output = Command::new("ps").args(["-axo", "pid,command"]).output();
        if let Ok(output) = output {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines().skip(1) {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let mut parts = line.splitn(2, |ch: char| ch.is_whitespace());
                let pid_str = parts.next().unwrap_or("").trim();
                let cmdline = parts.next().unwrap_or("").trim();
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if !codebuddy_cn_main_matches(cmdline, expected) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(cmdline);
                entries.push((pid, dir));
            }
        }
        return entries;
    }

    #[cfg(target_os = "linux")]
    {
        let mut entries = Vec::new();
        if let Ok(proc_entries) = std::fs::read_dir("/proc") {
            for entry in proc_entries.flatten() {
                let file_name = entry.file_name();
                let pid_str = file_name.to_string_lossy();
                if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let cmdline_path = format!("/proc/{}/cmdline", pid);
                let cmdline = match std::fs::read(&cmdline_path) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if cmdline.is_empty() {
                    continue;
                }
                let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
                let cmd_lower = cmdline_str.to_lowercase();
                let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
                    .ok()
                    .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
                    .unwrap_or_default();
                if !cmd_lower.contains("codebuddy") && !exe_path.contains("/codebuddy") {
                    continue;
                }
                if is_helper_command_line(&cmd_lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(&cmdline_str);
                entries.push((pid, dir));
            }
        }
        return entries;
    }
}

pub fn resolve_codebuddy_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_codebuddy_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_codebuddy_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_codebuddy_process_entries();
    resolve_codebuddy_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub fn resolve_codebuddy_cn_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_codebuddy_cn_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_codebuddy_cn_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_codebuddy_cn_process_entries();
    resolve_codebuddy_cn_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub fn collect_qoder_process_entries() -> Vec<(u32, Option<String>)> {
    let Some(expected_launch) = resolve_expected_qoder_launch_path_for_match() else {
        return Vec::new();
    };

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch.as_str();
        return resolve_windows_probe_with_sysinfo_first(
            "Qoder",
            strict_process_detect_enabled(),
            || collect_named_electron_process_entries_from_sysinfo(expected, "Qoder.exe"),
            || {
                collect_named_electron_process_entries_from_powershell(
                    expected,
                    "Qoder.exe",
                    "Qoder",
                )
            },
        );
    }

    #[cfg(target_os = "macos")]
    {
        return collect_qoder_process_entries_macos(&expected_launch);
    }

    #[cfg(target_os = "linux")]
    {
        let mut entries = collect_named_electron_process_entries_from_proc("qoder-ide");
        entries.extend(collect_named_electron_process_entries_from_proc("qoder"));
        if !entries.is_empty() {
            return filter_entries_by_expected_launch_path("Qoder", entries, Some(expected_launch));
        }
        return Vec::new();
    }
}

pub fn collect_trae_process_entries() -> Vec<(u32, Option<String>)> {
    collect_trae_process_entries_for_platform(crate::modules::trae_account::TraePlatformKind::Trae)
}

pub fn collect_trae_process_entries_for_platform(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_trae_launch_path_for_platform_match(platform);
    if expected_launch.is_none() {
        return Vec::new();
    }

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch
            .as_deref()
            .expect("expected launch path must exist");
        return resolve_windows_probe_with_sysinfo_first(
            platform.display_name(),
            strict_process_detect_enabled(),
            || collect_named_electron_process_entries_from_sysinfo(expected, "Trae.exe"),
            || {
                collect_named_electron_process_entries_from_powershell(
                    expected,
                    "Trae.exe",
                    platform.display_name(),
                )
            },
        );
    }

    #[cfg(target_os = "macos")]
    {
        let entries = collect_trae_process_entries_macos_for_platform(platform);
        if !entries.is_empty() {
            return filter_entries_by_expected_launch_path(
                platform.display_name(),
                entries,
                expected_launch,
            );
        }
        return Vec::new();
    }

    #[cfg(target_os = "linux")]
    {
        let entries = collect_named_electron_process_entries_from_proc("trae");
        if !entries.is_empty() {
            return filter_entries_by_expected_launch_path(
                platform.display_name(),
                entries,
                expected_launch,
            );
        }
        return Vec::new();
    }
}

#[cfg(target_os = "macos")]
fn collect_workbuddy_macos_process_entries(expected_launch: &str) -> Vec<(u32, Option<String>)> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let Ok(output) = Command::new("ps")
        .args(["-axww", "-o", "uid=,pid=,command="])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let owner = unsafe { libc::geteuid() };
    let lines = String::from_utf8_lossy(&output.stdout);
    let candidates: Vec<Pid> = lines
        .lines()
        .filter_map(|line| {
            let (pid, command) =
                owned_macos_process_command(line, owner)?.split_once(char::is_whitespace)?;
            if !workbuddy_macos_main_command_matches(command.trim_start(), expected_launch) {
                return None;
            }
            Some(Pid::from_u32(pid.parse().ok()?))
        })
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }

    // ps flattens argument boundaries, including spaces inside --user-data-dir.
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&candidates),
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_exe(UpdateKind::Always),
    );
    candidates
        .into_iter()
        .filter_map(|pid| {
            let process = system.process(pid)?;
            if normalize_path_for_compare(process.exe()?.to_str()?) != expected_launch {
                return None;
            }
            let argv = process.cmd();
            (!argv.is_empty()).then(|| {
                // The managed WorkBuddy launcher puts its profile before extra arguments.
                let profile = macos_profiles_from_argv(argv).next().map(str::to_owned);
                (pid.as_u32(), profile)
            })
        })
        .collect()
}

pub fn collect_workbuddy_process_entries() -> Vec<(u32, Option<String>)> {
    let Some(expected_launch) = resolve_expected_workbuddy_launch_path_for_match() else {
        return Vec::new();
    };

    #[cfg(target_os = "windows")]
    {
        let expected = expected_launch.as_str();
        return resolve_windows_probe_with_sysinfo_first(
            "WorkBuddy",
            strict_process_detect_enabled(),
            || collect_workbuddy_process_entries_from_sysinfo(expected),
            || collect_workbuddy_process_entries_from_powershell(expected),
        );
    }

    #[cfg(target_os = "macos")]
    {
        return collect_workbuddy_macos_process_entries(&expected_launch);
    }

    #[cfg(target_os = "linux")]
    {
        let _ = expected_launch;
        let mut entries = Vec::new();
        if let Ok(proc_entries) = std::fs::read_dir("/proc") {
            for entry in proc_entries.flatten() {
                let file_name = entry.file_name();
                let pid_str = file_name.to_string_lossy();
                if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let cmdline_path = format!("/proc/{}/cmdline", pid);
                let cmdline = match std::fs::read(&cmdline_path) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if cmdline.is_empty() {
                    continue;
                }
                let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
                let cmd_lower = cmdline_str.to_lowercase();
                let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
                    .ok()
                    .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
                    .unwrap_or_default();
                if !cmd_lower.contains("workbuddy") && !exe_path.contains("/workbuddy") {
                    continue;
                }
                if workbuddy_acp_launcher(&cmd_lower) || is_helper_command_line(&cmd_lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(&cmdline_str);
                entries.push((pid, dir));
            }
        }
        return entries;
    }
}

pub fn resolve_workbuddy_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let (target, allow_none_for_target) = resolve_workbuddy_target_and_fallback(user_data_dir)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, entries)
}

pub fn resolve_workbuddy_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_workbuddy_process_entries();
    resolve_workbuddy_pid_from_entries(last_pid, user_data_dir, &entries)
}

/// MiniMax Code 进程探测。
///
/// exe 路径用于识别进程；每个托管实例启动时带独立的 `--user-data-dir`
/// （`<data root>/electron-user-data`），Electron 子进程会把它打印在命令行上，因此
/// 进程条目里的目录字段是**按实例关闭**的唯一可靠句柄。Electron 主进程本身不带该参数
/// （命令行为 `"…\MiniMax Code.exe"`），所以它的目录为 `None`。
pub fn collect_minimax_code_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = match resolve_minimax_code_launch_path() {
        Ok(path) => normalize_path_for_compare(path.to_string_lossy().as_ref()),
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[MiniMax Code Probe] 启动路径未配置或无效，跳过进程探测：{}",
                err
            ));
            return Vec::new();
        }
    };
    if expected_launch.is_empty() {
        return Vec::new();
    }

    #[cfg(target_os = "windows")]
    {
        return resolve_windows_probe_with_sysinfo_first(
            "MiniMax Code",
            strict_process_detect_enabled(),
            || collect_minimax_code_process_entries_from_sysinfo(&expected_launch),
            || collect_minimax_code_process_entries_from_powershell(&expected_launch),
        );
    }

    #[cfg(target_os = "macos")]
    {
        // macOS 没有 PowerShell/sysinfo 的 Windows 专用路径，用 `ps` 读取命令行。
        let mut entries = Vec::new();
        let output = Command::new("ps").args(["-axo", "pid,command"]).output();
        if let Ok(output) = output {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let expected_lower = expected_launch.to_lowercase();
            let canonical_lower = std::fs::canonicalize(&expected_launch)
                .ok()
                .map(|path| path.to_string_lossy().to_lowercase())
                .filter(|path| path != &expected_lower);
            for line in stdout.lines().skip(1) {
                let line = line.trim();
                let Some((pid_str, cmdline)) = line.split_once(char::is_whitespace) else { continue; };
                let Ok(pid) = pid_str.trim().parse::<u32>() else { continue; };
                let cmdline = cmdline.trim();
                let lower = cmdline.to_lowercase();
                if lower.contains("crashpad_handler") || is_helper_command_line(&lower) {
                    continue;
                }
                let matched = |target: &str| lower == target || lower.starts_with(&format!("{target} "));
                if !matched(&expected_lower) && !canonical_lower.as_deref().is_some_and(matched) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                entries.push((pid, dir));
            }
        }
        entries.sort_by_key(|(pid, _)| *pid);
        entries.dedup_by(|a, b| a.0 == b.0);
        entries
    }

    #[cfg(target_os = "linux")]
    {
        let mut entries = Vec::new();
        if let Ok(proc_entries) = std::fs::read_dir("/proc") {
            for entry in proc_entries.flatten() {
                let file_name = entry.file_name();
                let pid_str = file_name.to_string_lossy();
                if !pid_str.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
                let pid = match pid_str.parse::<u32>() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let cmdline = match std::fs::read(format!("/proc/{}/cmdline", pid)) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if cmdline.is_empty() {
                    continue;
                }
                let cmdline_str = String::from_utf8_lossy(&cmdline).replace('\0', " ");
                let cmd_lower = cmdline_str.to_lowercase();
                let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
                    .ok()
                    .and_then(|p| p.to_str().map(|s| s.to_lowercase()))
                    .unwrap_or_default();
                if !cmd_lower.contains("minimax") && !exe_path.contains("minimax code") {
                    continue;
                }
                if is_helper_command_line(&cmd_lower) {
                    continue;
                }
                let dir = extract_user_data_dir_from_command_line(&cmdline_str).and_then(
                    |value| {
                        let normalized = normalize_path_for_compare(&value);
                        if normalized.is_empty() {
                            None
                        } else {
                            Some(normalized)
                        }
                    },
                );
                entries.push((pid, dir));
            }
        }
        entries.sort_by_key(|(pid, _)| *pid);
        entries.dedup_by(|a, b| a.0 == b.0);
        entries
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = expected_launch;
        Vec::new()
    }
}

#[cfg(target_os = "windows")]
fn minimax_code_process_name_from_exe(expected_exe_path: &str) -> String {
    Path::new(expected_exe_path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("MiniMax Code.exe")
        .to_string()
}

#[cfg(target_os = "windows")]
fn collect_minimax_code_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    let process_name = minimax_code_process_name_from_exe(expected_exe_path);
    let script =
        build_windows_path_filtered_process_probe_script(&process_name, expected_exe_path);
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    );
    let output = match output {
        Ok(value) => value,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::TimedOut {
                crate::modules::logger::log_warn(
                    "[MiniMax Code Probe] PowerShell 进程探测超时（5s）",
                );
            } else {
                crate::modules::logger::log_warn(&format!(
                    "[MiniMax Code Probe] PowerShell 进程探测失败：{}",
                    err
                ));
            }
            return entries;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[MiniMax Code Probe] PowerShell 进程探测返回非 0 状态：{}, stderr={}",
            output.status,
            stderr.trim()
        ));
        return entries;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        // Electron 主进程不带 data root，但子进程带 `--user-data-dir`。
        // 它是我们唯一能拿到的 per-instance 句柄，用于按实例关闭。
        let dir = extract_user_data_dir_from_command_line(cmdline).and_then(|value| {
            let normalized = normalize_path_for_compare(&value);
            if normalized.is_empty() {
                None
            } else {
                Some(normalized)
            }
        });
        entries.push((pid, dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn collect_minimax_code_process_entries_from_sysinfo(
    expected_exe_path: &str,
) -> WindowsSysinfoProbeResult {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return WindowsSysinfoProbeResult::default();
    }
    let expected_file_name = windows_probe_name_key(
        Path::new(expected_exe_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("MiniMax Code.exe"),
    );

    let (system, snapshot_empty) = collect_windows_sysinfo_candidates(|name| {
        name == expected_file_name || name == "minimax code.exe"
    });
    if snapshot_empty {
        return WindowsSysinfoProbeResult {
            snapshot_empty: true,
            ..Default::default()
        };
    }

    let mut result = WindowsSysinfoProbeResult::default();
    for (pid, process) in system.processes() {
        let args = process.cmd();
        if args.is_empty() {
            result.missing_cmd += 1;
            continue;
        }
        let args_line = args
            .iter()
            .map(|arg| arg.to_string_lossy().to_lowercase())
            .collect::<Vec<String>>()
            .join(" ");
        if is_helper_command_line(&args_line) || args_line.contains("crashpad_handler") {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual) if actual == expected => {
                let dir = extract_user_data_dir(args).and_then(|value| {
                    let normalized = normalize_path_for_compare(&value);
                    if normalized.is_empty() {
                        None
                    } else {
                        Some(normalized)
                    }
                });
                result.entries.push((pid.as_u32(), dir));
            }
            _ => {}
        }
    }

    result.entries.sort_by_key(|(pid, _)| *pid);
    result.entries.dedup_by(|a, b| a.0 == b.0);
    result
}

/// Confirm absence by process name even when the configured launch path is missing
/// or differs from the running client's path. An empty snapshot is inconclusive.
pub fn minimax_code_client_confirmed_stopped() -> bool {
    let configured_name = resolve_minimax_code_launch_path().ok().and_then(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    });
    let mut system = sysinfo::System::new();
    let count = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    count > 0
        && !system.processes().values().any(|process| {
            let name = process.name().to_string_lossy();
            ["MiniMax Code.exe", "MiniMax Code", "minimax-code"]
                .iter()
                .any(|known| name.eq_ignore_ascii_case(known))
                || configured_name
                    .as_deref()
                    .is_some_and(|configured| name.eq_ignore_ascii_case(configured))
        })
}

/// Resolve only processes belonging to the selected data directory. A process
/// without a managed directory belongs to the default instance. Stored PIDs
/// are hints and must still appear in that instance's current process set.
pub fn resolve_minimax_code_pid(last_pid: Option<u32>, user_data_dir: Option<&str>) -> Option<u32> {
    let entries = collect_minimax_code_process_entries();
    resolve_minimax_code_pid_from_entries(last_pid, user_data_dir, &entries)
}

pub(crate) fn resolve_minimax_code_pid_from_entries(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    entries: &[(u32, Option<String>)],
) -> Option<u32> {
    let default_dir = crate::modules::minimax_code_instance::get_default_minimax_code_user_data_dir().ok()?;
    let target = normalize_path_for_compare(user_data_dir.unwrap_or(default_dir.to_str()?));
    let matches = minimax_code_pids_for_user_data_dirs(entries, &[target]);
    last_pid.filter(|pid| matches.contains(pid)).or_else(|| matches.first().copied())
}

fn get_default_codebuddy_user_data_dir_for_os() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir()?;
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("CodeBuddy")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").ok()?;
        return Some(
            Path::new(&appdata)
                .join("CodeBuddy")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir()?;
        return Some(
            home.join(".config")
                .join("CodeBuddy")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[allow(unreachable_code)]
    None
}

fn get_default_codebuddy_cn_user_data_dir_for_os() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir()?;
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("CodeBuddy CN")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA").ok()?;
        return Some(
            Path::new(&appdata)
                .join("CodeBuddy CN")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[cfg(target_os = "linux")]
    {
        let home = dirs::home_dir()?;
        return Some(
            home.join(".config")
                .join("CodeBuddy CN")
                .to_string_lossy()
                .to_string(),
        );
    }

    #[allow(unreachable_code)]
    None
}

fn get_default_qoder_user_data_dir_for_os() -> Option<String> {
    crate::modules::qoder_instance::get_default_qoder_user_data_dir()
        .ok()
        .map(|value| value.to_string_lossy().to_string())
}

fn get_default_trae_user_data_dir_for_os() -> Option<String> {
    get_default_trae_user_data_dir_for_platform_for_os(
        crate::modules::trae_account::TraePlatformKind::Trae,
    )
}

fn get_default_trae_user_data_dir_for_platform_for_os(
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<String> {
    crate::modules::trae_account::get_default_trae_data_dir_for_platform(platform)
        .ok()
        .map(|value| value.to_string_lossy().to_string())
}

fn get_default_workbuddy_user_data_dir_for_os() -> Option<String> {
    crate::modules::workbuddy_instance::get_default_workbuddy_user_data_dir()
        .ok()
        .map(|value| value.to_string_lossy().to_string())
}

pub fn focus_vscode_instance(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
) -> Result<u32, String> {
    let resolve_start = Instant::now();
    let pid = resolve_vscode_pid(last_pid, user_data_dir)
        .ok_or_else(|| "实例未运行，无法定位窗口".to_string())?;
    crate::modules::logger::log_info(&format!(
        "[Focus] VS Code resolve pid={} elapsed={}ms",
        pid,
        resolve_start.elapsed().as_millis()
    ));
    let focus_start = Instant::now();
    focus_window_by_pid(pid)?;
    crate::modules::logger::log_info(&format!(
        "[Focus] VS Code focus pid={} elapsed={}ms",
        pid,
        focus_start.elapsed().as_millis()
    ));
    Ok(pid)
}

pub fn focus_process_pid(pid: u32) -> Result<u32, String> {
    if pid == 0 || !is_pid_running(pid) {
        return Err("实例未运行，无法定位窗口".to_string());
    }
    focus_window_by_pid(pid)?;
    Ok(pid)
}

pub fn parse_extra_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let last_typographic_close = raw.rfind('”');

    for (index, ch) in raw.char_indices() {
        match (quote, ch) {
            (Some(end), _) if ch == end => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None, '“' | '”') if (current.is_empty() || current.ends_with('='))
                && last_typographic_close.is_some_and(|close| close > index) => {
                // Input methods can paste different opening glyphs for the same double quote.
                quote = Some('”');
            }
            (None, ' ' | '\t') => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }

    if !current.is_empty() {
        args.push(current);
    }

    args
}

fn collect_remaining_pids(entries: &[(u32, Option<String>)]) -> Vec<u32> {
    let mut pids: Vec<u32> = entries.iter().map(|(pid, _)| *pid).collect();
    pids.sort();
    pids.dedup();
    pids
}

fn resolve_entry_user_data_dir_for_matching(
    dir: Option<&String>,
    default_dir: Option<&str>,
) -> Option<String> {
    dir.and_then(|value| normalize_non_empty_path_for_compare(value))
        .or_else(|| default_dir.and_then(normalize_non_empty_path_for_compare))
}

fn entry_matches_target_dirs(
    dir: Option<&String>,
    target_dirs: &HashSet<String>,
    default_dir: Option<&str>,
) -> bool {
    resolve_entry_user_data_dir_for_matching(dir, default_dir)
        .map(|value| target_dirs.contains(&value))
        .unwrap_or(false)
}

fn select_main_pids_by_target_dirs(
    entries: &[(u32, Option<String>)],
    target_dirs: &HashSet<String>,
    default_dir: Option<&str>,
) -> Vec<u32> {
    entries
        .iter()
        .filter_map(|(pid, dir)| {
            entry_matches_target_dirs(dir.as_ref(), target_dirs, default_dir).then_some(*pid)
        })
        .collect()
}

fn filter_entries_by_target_dirs(
    entries: Vec<(u32, Option<String>)>,
    target_dirs: &HashSet<String>,
    default_dir: Option<&str>,
) -> Vec<(u32, Option<String>)> {
    entries
        .into_iter()
        .filter(|(_, dir)| entry_matches_target_dirs(dir.as_ref(), target_dirs, default_dir))
        .collect()
}

fn collect_antigravity_process_entries_for_managed_dirs(
    user_data_dirs: &[String],
    default_dir: Option<&str>,
) -> Vec<(u32, Option<String>)> {
    #[cfg(target_os = "linux")]
    let mut entries = collect_antigravity_process_entries();
    #[cfg(not(target_os = "linux"))]
    let entries = collect_antigravity_process_entries();

    #[cfg(target_os = "linux")]
    {
        let targets: HashSet<String> = user_data_dirs
            .iter()
            .map(|value| normalize_path_for_compare(value))
            .filter(|value| !value.is_empty())
            .collect();
        let default_target = default_dir
            .map(normalize_path_for_compare)
            .filter(|value| !value.is_empty());
        let allow_missing_user_data_dir = default_target
            .as_ref()
            .is_some_and(|target| targets.contains(target));
        let expected_launch = resolve_expected_antigravity_launch_path_for_match();
        if let Ok(store) = crate::modules::instance::load_instance_store() {
            if default_target
                .as_ref()
                .is_some_and(|target| targets.contains(target))
            {
                append_persisted_linux_antigravity_pid(
                    &mut entries,
                    store.default_settings.last_pid,
                    expected_launch.as_deref(),
                    &targets,
                    allow_missing_user_data_dir,
                );
            }
            for instance in store.instances {
                let instance_target = normalize_path_for_compare(&instance.user_data_dir);
                if !instance_target.is_empty() && targets.contains(&instance_target) {
                    append_persisted_linux_antigravity_pid(
                        &mut entries,
                        instance.last_pid,
                        expected_launch.as_deref(),
                        &targets,
                        default_target.as_ref() == Some(&instance_target),
                    );
                }
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (user_data_dirs, default_dir);
    }

    entries
}

fn close_managed_instances_common<CollectEntries, SelectMainPids, CollectRemainingEntries>(
    log_prefix: &str,
    start_message: &str,
    empty_targets_message: &str,
    not_running_message: &str,
    process_display_name: &str,
    failure_message: &str,
    user_data_dirs: &[String],
    timeout_secs: u64,
    close_targets: impl Fn(&[u32], u64) -> Result<(), String>,
    collect_entries: CollectEntries,
    select_main_pids: SelectMainPids,
    collect_remaining_entries: CollectRemainingEntries,
    graceful_close: Option<fn(u32)>,
    graceful_wait_secs: Option<u64>,
    detail_logger: Option<fn(&[u32])>,
) -> Result<(), String>
where
    CollectEntries: Fn() -> Result<Vec<(u32, Option<String>)>, String>,
    SelectMainPids: Fn(&[(u32, Option<String>)], &HashSet<String>) -> Vec<u32>,
    CollectRemainingEntries: Fn(&HashSet<String>) -> Result<Vec<(u32, Option<String>)>, String>,
{
    crate::modules::logger::log_info(start_message);

    let target_dirs: HashSet<String> = user_data_dirs
        .iter()
        .map(|value| normalize_path_for_compare(value))
        .filter(|value| !value.is_empty())
        .collect();
    if target_dirs.is_empty() {
        crate::modules::logger::log_info(empty_targets_message);
        return Ok(());
    }
    crate::modules::logger::log_info(&format!(
        "[{}] target_dirs={}, timeout_secs={}",
        log_prefix,
        summarize_target_dirs_for_log(&target_dirs),
        timeout_secs
    ));

    let entries = collect_entries()?;
    crate::modules::logger::log_info(&format!(
        "[{}] collected_entries={}",
        log_prefix,
        summarize_process_entries_for_log(&entries)
    ));

    let mut pids = select_main_pids(&entries, &target_dirs);
    pids.sort();
    pids.dedup();
    if pids.is_empty() {
        crate::modules::logger::log_info(not_running_message);
        return Ok(());
    }
    crate::modules::logger::log_info(&format!(
        "[{}] matched_main_pids={}",
        log_prefix,
        summarize_pid_list_for_log(&pids)
    ));

    crate::modules::logger::log_info(&format!(
        "准备关闭 {} 个{}主进程...",
        pids.len(),
        process_display_name
    ));

    if let Some(graceful_close_fn) = graceful_close {
        for pid in &pids {
            graceful_close_fn(*pid);
        }
        if let Some(wait_secs) = graceful_wait_secs {
            if wait_pids_exit(&pids, wait_secs) {
                crate::modules::logger::log_info(&format!(
                    "[{}] graceful close finished, targets={}",
                    log_prefix,
                    summarize_pid_list_for_log(&pids)
                ));
                return Ok(());
            }
        }
    }

    if let Err(err) = close_targets(&pids, timeout_secs) {
        crate::modules::logger::log_warn(&format!(
            "[{}] close_pids returned error: {}",
            log_prefix, err
        ));
    }

    let mut remaining_entries = collect_remaining_entries(&target_dirs)?;
    if !remaining_entries.is_empty() {
        let remaining_pids = collect_remaining_pids(&remaining_entries);
        crate::modules::logger::log_warn(&format!(
            "[{}] first remaining pids after close={}",
            log_prefix,
            summarize_pid_list_for_log(&remaining_pids)
        ));
        if let Some(detail_logger_fn) = detail_logger {
            detail_logger_fn(&remaining_pids);
        }
        if !remaining_pids.is_empty() {
            crate::modules::logger::log_warn(&format!(
                "[{}] retry force close for remaining pids={}",
                log_prefix,
                summarize_pid_list_for_log(&remaining_pids)
            ));
            if let Err(err) = close_targets(&remaining_pids, 6) {
                crate::modules::logger::log_warn(&format!(
                    "[{}] retry close_pids returned error: {}",
                    log_prefix, err
                ));
            }
            remaining_entries = collect_remaining_entries(&target_dirs)?;
        }
    }

    if !remaining_entries.is_empty() {
        let remaining_pids = collect_remaining_pids(&remaining_entries);
        if let Some(detail_logger_fn) = detail_logger {
            detail_logger_fn(&remaining_pids);
        }
        crate::modules::logger::log_error(&format!(
            "[{}] still_running_entries={}",
            log_prefix,
            summarize_process_entries_for_log(&remaining_entries)
        ));
        return Err(format!(
            "{} ({})",
            failure_message,
            summarize_pid_list_for_log(&remaining_pids)
        ));
    }

    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod linux_antigravity_layout_tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn write_proc_entry(
        proc_root: &Path,
        pid: u32,
        exe: &Path,
        cmdline: &[u8],
        environ: &[u8],
    ) -> PathBuf {
        let dir = proc_root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        symlink(exe, dir.join("exe")).unwrap();
        std::fs::write(dir.join("cmdline"), cmdline).unwrap();
        std::fs::write(dir.join("environ"), environ).unwrap();
        dir
    }

    #[test]
    fn matches_appimage_main_and_filters_setproctitle_helpers_ls_and_fuse() {
        let tmp = tempfile::tempdir().unwrap();
        let appimage = tmp.path().join("Antigravity.AppImage");
        std::fs::write(&appimage, b"stub").unwrap();
        let mount_dir = tmp.path().join(".mount_AntigrTEST");
        let ls_dir = mount_dir.join("resources/bin");
        std::fs::create_dir_all(&ls_dir).unwrap();
        std::fs::write(mount_dir.join("AppRun"), b"#!/bin/sh\n").unwrap();
        let main_exe = mount_dir.join("antigravity-app");
        let ls_exe = ls_dir.join("language_server");
        std::fs::write(&main_exe, b"bin").unwrap();
        std::fs::write(&ls_exe, b"bin").unwrap();

        let proc_root = tmp.path().join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        let expected = appimage.to_string_lossy().into_owned();
        let env = format!("APPIMAGE={expected}\0APPDIR={}\0", mount_dir.to_string_lossy());

        // Main process with zeroed environ and space-joined setproctitle cmdline.
        let main_cmd = format!("{} --reuse-window\0", main_exe.to_string_lossy());
        let main_dir = write_proc_entry(&proc_root, 100, &main_exe, main_cmd.as_bytes(), &[0u8; 64]);
        let task_dir = main_dir.join("task/100");
        std::fs::create_dir_all(&task_dir).unwrap();
        std::fs::write(task_dir.join("children"), "101 102 103").unwrap();

        // Space-joined setproctitle helpers (actual Linux Chromium behavior).
        let zygote_cmd = format!("{} --type=zygote --no-zygote-sandbox\0", main_exe.to_string_lossy());
        write_proc_entry(&proc_root, 101, &main_exe, zygote_cmd.as_bytes(), &[0u8; 64]);
        let gpu_cmd = format!("{} --type=gpu-process --ozone-platform=wayland\0", main_exe.to_string_lossy());
        write_proc_entry(&proc_root, 102, &main_exe, gpu_cmd.as_bytes(), &[0u8; 64]);
        // Bundled language_server retaining APPIMAGE/APPDIR.
        write_proc_entry(&proc_root, 103, &ls_exe, b"language_server\0--standalone\0", env.as_bytes());
        // FUSE daemon pointing directly to the AppImage file.
        write_proc_entry(&proc_root, 104, &appimage, format!("{expected}\0").as_bytes(), b"");

        assert_eq!(
            collect_antigravity_process_entries_from_proc(&proc_root, &expected),
            vec![(100, None)]
        );

        let mountinfo = "184 75 0:78 / /tmp/.mount_AntigrX ro - fuse.Antigravity.AppImage Antigravity.AppImage ro\n";
        assert!(linux_appimage_mountinfo_matches(
            mountinfo,
            Path::new("/tmp/.mount_AntigrX"),
            "/opt/custom/Antigravity.AppImage",
        ));
    }

    #[test]
    fn resolves_deb_and_tarball_dirs_and_matches_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        for dir_name in ["Antigravity", "Antigravity-x64"] {
            let install_dir = tmp.path().join(dir_name);
            std::fs::create_dir_all(&install_dir).unwrap();
            let bin = install_dir.join("antigravity-app");
            std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
            let mut perms = std::fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&bin, perms).unwrap();
            assert_eq!(
                resolve_linux_antigravity_legacy_exec_path(&install_dir).ok(),
                Some(bin.clone())
            );
            if dir_name == "Antigravity" {
                let alt = tmp.path().join("etc/alternatives/antigravity-app");
                let usr = tmp.path().join("usr/bin/antigravity-app");
                std::fs::create_dir_all(alt.parent().unwrap()).unwrap();
                std::fs::create_dir_all(usr.parent().unwrap()).unwrap();
                symlink(&bin, &alt).unwrap();
                symlink(&alt, &usr).unwrap();
                assert!(antigravity_executable_paths_match(
                    &usr.to_string_lossy(),
                    &bin.to_string_lossy()
                ));
            }
        }
    }
}
