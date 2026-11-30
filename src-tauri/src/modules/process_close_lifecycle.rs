// Process 模块：Managed process close/restart lifecycle and graceful shutdown。
// 通过 include! 保持原 modules::process 作用域和平台分支行为。
pub enum AntigravityCloseMode {
    Restart,
    Stop,
}

/// 关闭受管 Antigravity IDE 实例（按 user-data-dir 匹配，包含默认实例目录）
pub fn close_antigravity_instances(
    user_data_dirs: &[String],
    timeout_secs: u64,
    mode: AntigravityCloseMode,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let _ = timeout_secs;
    let default_dir = crate::modules::instance::get_default_user_data_dir()
        .ok()
        .and_then(|value| normalize_profile_key_exact(&value.to_string_lossy()));
    crate::modules::logger::log_info(&format!(
        "[AG Close] default_dir={}",
        default_dir
            .as_deref()
            .map(|value| summarize_text_for_process_log(value, 96))
            .unwrap_or_else(|| "-".to_string())
    ));
    let collect_dirs = user_data_dirs.to_vec();
    let collect_default_dir = default_dir.clone();
    let remaining_dirs = user_data_dirs.to_vec();
    let remaining_default_dir = default_dir.clone();
    let graceful = matches!(mode, AntigravityCloseMode::Stop);
    close_managed_instances_common_with_normalizer(
        "AG Close",
        "正在关闭受管 Antigravity IDE 实例...",
        "未提供可关闭的 Antigravity IDE 实例目录",
        "受管 Antigravity IDE 实例未在运行，无需关闭",
        "受管 Antigravity IDE ",
        "无法关闭受管 Antigravity IDE 实例进程，请手动关闭后重试",
        user_data_dirs,
        timeout_secs,
        normalize_profile_key_exact,
        close_pids,
        move || {
            collect_antigravity_process_entries_for_managed_dirs(
                &collect_dirs,
                collect_default_dir.as_deref(),
            )
        },
        |entries, target_dirs| {
            select_antigravity_main_pids_by_target_dirs_exact(
                entries,
                target_dirs,
                default_dir.as_deref(),
            )
        },
        |target_dirs| {
            filter_antigravity_entries_by_target_dirs_exact(
                collect_antigravity_process_entries_for_managed_dirs(
                    &remaining_dirs,
                    remaining_default_dir.as_deref(),
                ),
                target_dirs,
                default_dir.as_deref(),
            )
        },
        graceful.then_some(request_antigravity_graceful_close as fn(u32)),
        graceful.then_some(2),
        #[cfg(target_os = "windows")]
        Some(log_antigravity_process_details_for_pids as fn(&[u32])),
        #[cfg(not(target_os = "windows"))]
        None,
    )
}

pub fn close_antigravity_legacy_instances(
    user_data_dirs: &[String],
    default_user_data_dir: &str,
    timeout_secs: u64,
    mode: AntigravityCloseMode,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let _ = timeout_secs;
    let default_dir = normalize_profile_key_exact(default_user_data_dir);
    crate::modules::logger::log_info(&format!(
        "[AG Legacy Close] default_dir={}",
        default_dir
            .as_deref()
            .map(|value| summarize_text_for_process_log(value, 96))
            .unwrap_or_else(|| "-".to_string())
    ));
    let graceful = matches!(mode, AntigravityCloseMode::Stop);
    close_managed_instances_common_with_normalizer(
        "AG Legacy Close",
        "正在关闭受管 Antigravity 实例...",
        "未提供可关闭的 Antigravity 实例目录",
        "受管 Antigravity 实例未在运行，无需关闭",
        "受管 Antigravity ",
        "无法关闭受管 Antigravity 实例进程，请手动关闭后重试",
        user_data_dirs,
        timeout_secs,
        normalize_profile_key_exact,
        close_pids,
        collect_antigravity_legacy_process_entries,
        |entries, target_dirs| {
            select_antigravity_main_pids_by_target_dirs_exact(
                entries,
                target_dirs,
                default_dir.as_deref(),
            )
        },
        |target_dirs| {
            filter_antigravity_entries_by_target_dirs_exact(
                collect_antigravity_legacy_process_entries(),
                target_dirs,
                default_dir.as_deref(),
            )
        },
        graceful.then_some(request_antigravity_graceful_close as fn(u32)),
        graceful.then_some(2),
        #[cfg(target_os = "windows")]
        Some(log_antigravity_process_details_for_pids as fn(&[u32])),
        #[cfg(not(target_os = "windows"))]
        None,
    )?;
    crate::modules::antigravity_composer_status::prune_exited_profiles(user_data_dirs);
    Ok(())
}

fn close_user_data_dir_scoped_instances(
    log_prefix: &str,
    process_display_name: &str,
    failure_message: &str,
    user_data_dirs: &[String],
    timeout_secs: u64,
    default_dir: Option<String>,
    collect_entries: fn() -> Vec<(u32, Option<String>)>,
) -> Result<(), String> {
    crate::modules::logger::log_info(&format!(
        "[{}] default_dir={}",
        log_prefix,
        default_dir
            .as_deref()
            .map(|value| summarize_text_for_process_log(value, 96))
            .unwrap_or_else(|| "-".to_string())
    ));
    close_managed_instances_common(
        log_prefix,
        &format!("Closing {} instances...", process_display_name),
        &format!("No {} instance directories provided", process_display_name),
        &format!("Managed {} instances are not running", process_display_name),
        process_display_name,
        failure_message,
        user_data_dirs,
        timeout_secs,
        close_pids,
        collect_entries,
        |entries, target_dirs| {
            select_main_pids_by_target_dirs(entries, target_dirs, default_dir.as_deref())
        },
        |target_dirs| {
            filter_entries_by_target_dirs(collect_entries(), target_dirs, default_dir.as_deref())
        },
        None,
        None,
        None,
    )
}

pub fn close_codebuddy_instances(
    user_data_dirs: &[String],
    timeout_secs: u64,
) -> Result<(), String> {
    let default_dir = get_default_codebuddy_user_data_dir_for_os()
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    close_user_data_dir_scoped_instances(
        "CodeBuddy Close",
        "CodeBuddy",
        "Unable to close managed CodeBuddy instances; please close them manually and retry",
        user_data_dirs,
        timeout_secs,
        default_dir,
        collect_codebuddy_process_entries,
    )
}

pub fn close_codebuddy_cn_instances(
    user_data_dirs: &[String],
    timeout_secs: u64,
) -> Result<(), String> {
    let default_dir = get_default_codebuddy_cn_user_data_dir_for_os()
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    close_user_data_dir_scoped_instances(
        "CodeBuddy CN Close",
        "CodeBuddy CN",
        "Unable to close managed CodeBuddy CN instances; please close them manually and retry",
        user_data_dirs,
        timeout_secs,
        default_dir,
        collect_codebuddy_cn_process_entries,
    )
}

pub fn close_qoder_instances(user_data_dirs: &[String], timeout_secs: u64) -> Result<(), String> {
    let default_dir = get_unflagged_qoder_user_data_dir()
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    close_user_data_dir_scoped_instances(
        "Qoder Close",
        "Qoder",
        "Unable to close managed Qoder instances; please close them manually and retry",
        user_data_dirs,
        timeout_secs,
        default_dir,
        collect_qoder_process_entries,
    )
}

/// Closes the CN desktop client so its credential files can be replaced. The
/// pid list comes from `qoder_native`, which scopes the match to the CN install
/// directory instead of taking every process that shares the launcher name.
pub(crate) fn close_qoder_cn_client(pids: &[u32], timeout_secs: u64) -> Result<(), String> {
    if pids.is_empty() {
        return Ok(());
    }
    crate::modules::logger::log_info(&format!(
        "[Qoder CN Close] closing selected client pids={pids:?}"
    ));
    close_pids(pids, timeout_secs)
}

pub fn close_trae_instances(user_data_dirs: &[String], timeout_secs: u64) -> Result<(), String> {
    let default_dir = get_default_trae_user_data_dir_for_os()
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    close_user_data_dir_scoped_instances(
        "Trae Close",
        "Trae",
        "Unable to close managed Trae instances; please close them manually and retry",
        user_data_dirs,
        timeout_secs,
        default_dir,
        collect_trae_process_entries,
    )
}

pub fn close_trae_platform_default(platform_id: &str, timeout_secs: u64) -> Result<(), String> {
    let platform = crate::modules::trae_account::TraePlatformKind::parse(Some(platform_id))?;
    let default_dir = get_default_trae_user_data_dir_for_platform_for_os(platform)
        .ok_or_else(|| format!("无法获取 {} 默认数据目录", platform.display_name()))?;
    // close_trae_platform_instances already waits for idle + settle delay.
    close_trae_platform_instances(platform, &[default_dir], timeout_secs)
}

/// Wait until no matching Trae main process is visible (best-effort).
fn wait_trae_platform_idle(
    platform: crate::modules::trae_account::TraePlatformKind,
    user_data_dir: Option<&str>,
    timeout: Duration,
) {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if resolve_trae_pid_for_platform(None, user_data_dir, platform).is_none() {
            return;
        }
        thread::sleep(Duration::from_millis(150));
    }
    crate::modules::logger::log_warn(&format!(
        "[Trae Close] platform={} 在 {:?} 内仍检测到残留主进程，继续启动流程",
        platform.provider_key(),
        timeout
    ));
}

/// Launch Trae on macOS with PID verification and cold-start retries.
#[cfg(target_os = "macos")]
fn launch_trae_macos_with_verification(
    platform: crate::modules::trae_account::TraePlatformKind,
    app_root: &str,
    args: &[String],
    user_data_dir: Option<&str>,
    prefer_new_instance: bool,
) -> Result<u32, String> {
    let probe_timeout = Duration::from_secs(10);
    // Prefer a single clean LaunchServices open. Stacking open -n / open / direct
    // Electron spawns races the single-instance lock and can leave a "flash then die"
    // window when NODE_OPTIONS or other env leaks into the child.
    let attempts: &[(bool, &str)] = if prefer_new_instance {
        &[(false, "open -a"), (true, "open -n -a")]
    } else {
        &[(false, "open -a"), (true, "open -n -a")]
    };

    let mut last_open_pid: Option<u32> = None;
    for (force_new, label) in attempts {
        // Drop any stale singleton locks only when forcing a brand-new process.
        if *force_new {
            clear_trae_singleton_locks(user_data_dir, platform);
        }

        let open_pid = spawn_open_app_with_options(app_root, args, *force_new)
            .map_err(|e| format!("启动 {} 失败: {}", platform.display_name(), e))?;
        last_open_pid = Some(open_pid);
        crate::modules::logger::log_info(&format!(
            "[Trae Start] platform={} 启动命令已发送（{}） open_pid={} app={} args={:?}",
            platform.provider_key(),
            label,
            open_pid,
            app_root,
            args
        ));

        let probe_started = Instant::now();
        while probe_started.elapsed() < probe_timeout {
            if let Some(resolved_pid) = resolve_trae_pid_for_platform(None, user_data_dir, platform)
            {
                crate::modules::logger::log_info(&format!(
                    "[Trae Start] platform={} 已匹配主进程 pid={}（{} 后）",
                    platform.provider_key(),
                    resolved_pid,
                    format_duration_ms(probe_started.elapsed())
                ));
                return Ok(resolved_pid);
            }
            // Also accept loose matches when strict path filter is too harsh.
            if let Some(resolved_pid) =
                resolve_trae_pid_loose_for_platform(None, user_data_dir, platform)
            {
                crate::modules::logger::log_info(&format!(
                    "[Trae Start] platform={} 宽松匹配主进程 pid={}",
                    platform.provider_key(),
                    resolved_pid
                ));
                return Ok(resolved_pid);
            }
            thread::sleep(Duration::from_millis(250));
        }
        crate::modules::logger::log_warn(&format!(
            "[Trae Start] platform={} {} 后 {} 内未匹配到主进程，尝试下一种启动方式",
            platform.provider_key(),
            label,
            format_duration_ms(probe_timeout)
        ));
        thread::sleep(Duration::from_millis(400));
    }

    // Last resort: spawn Electron binary with sanitized env (no NODE_OPTIONS).
    if let Ok(launch_path) = resolve_trae_launch_path_for_platform(platform) {
        let mut cmd = Command::new(&launch_path);
        sanitize_macos_gui_launch_env(&mut cmd);
        apply_managed_proxy_env_to_command(&mut cmd);
        for arg in args {
            let trimmed = arg.trim();
            if !trimmed.is_empty() {
                cmd.arg(trimmed);
            }
        }
        match spawn_detached_unix(&mut cmd) {
            Ok(direct_pid) => {
                crate::modules::logger::log_info(&format!(
                    "[Trae Start] platform={} 直启 Electron 已发送 pid={} path={}",
                    platform.provider_key(),
                    direct_pid,
                    launch_path.display()
                ));
                let probe_started = Instant::now();
                while probe_started.elapsed() < probe_timeout {
                    if let Some(resolved_pid) =
                        resolve_trae_pid_for_platform(None, user_data_dir, platform).or_else(|| {
                            resolve_trae_pid_loose_for_platform(None, user_data_dir, platform)
                        })
                    {
                        return Ok(resolved_pid);
                    }
                    thread::sleep(Duration::from_millis(250));
                }
                last_open_pid = Some(direct_pid);
            }
            Err(err) => {
                crate::modules::logger::log_warn(&format!(
                    "[Trae Start] platform={} 直启 Electron 失败: {}",
                    platform.provider_key(),
                    err
                ));
            }
        }
    }

    Err(format!(
        "启动 {} 失败: 已发送启动命令，但未检测到主进程（最后 open_pid={}）。若开发环境设置了 NODE_OPTIONS=--openssl-legacy-provider，请先去掉后再试；也可手动打开一次 {} 确认应用本身正常。",
        platform.display_name(),
        last_open_pid
            .map(|pid| pid.to_string())
            .unwrap_or_else(|| "-".to_string()),
        platform.display_name()
    ))
}

/// Loose PID match: trust ps cmdline under the platform .app, ignore strict exe-path filter.
#[cfg(target_os = "macos")]
fn resolve_trae_pid_loose_for_platform(
    last_pid: Option<u32>,
    user_data_dir: Option<&str>,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<u32> {
    let entries = collect_trae_process_entries_macos_for_platform(platform);
    if entries.is_empty() {
        return None;
    }
    let (target, allow_none_for_target) =
        resolve_trae_target_and_fallback_for_platform(user_data_dir, platform)?;
    resolve_pid_from_entries_by_user_data_dir(last_pid, &target, allow_none_for_target, &entries)
}

#[cfg(not(target_os = "macos"))]
fn resolve_trae_pid_loose_for_platform(
    _last_pid: Option<u32>,
    _user_data_dir: Option<&str>,
    _platform: crate::modules::trae_account::TraePlatformKind,
) -> Option<u32> {
    None
}

fn clear_trae_singleton_locks(
    user_data_dir: Option<&str>,
    platform: crate::modules::trae_account::TraePlatformKind,
) {
    let Some(dir) = user_data_dir
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            get_default_trae_user_data_dir_for_platform_for_os(platform)
                .map(std::path::PathBuf::from)
        })
    else {
        return;
    };
    for name in ["SingletonLock", "SingletonCookie", "SingletonSocket"] {
        let path = dir.join(name);
        if path.exists() || path.symlink_metadata().is_ok() {
            match std::fs::remove_file(&path) {
                Ok(()) => crate::modules::logger::log_info(&format!(
                    "[Trae Start] 已清理残留锁: {}",
                    path.display()
                )),
                Err(err) => crate::modules::logger::log_warn(&format!(
                    "[Trae Start] 清理残留锁失败: path={}, err={}",
                    path.display(),
                    err
                )),
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn format_duration_ms(duration: Duration) -> String {
    format!("{}ms", duration.as_millis())
}

pub fn close_trae_platform_instances(
    platform: crate::modules::trae_account::TraePlatformKind,
    user_data_dirs: &[String],
    timeout_secs: u64,
) -> Result<(), String> {
    let default_dir = get_default_trae_user_data_dir_for_platform_for_os(platform)
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    let log_prefix = format!("{} Close", platform.display_name());
    close_managed_instances_common(
        &log_prefix,
        &format!("Closing {} instances...", platform.display_name()),
        &format!(
            "No {} instance directories provided",
            platform.display_name()
        ),
        &format!(
            "Managed {} instances are not running",
            platform.display_name()
        ),
        platform.display_name(),
        &format!(
            "Unable to close managed {} instances; please close them manually and retry",
            platform.display_name()
        ),
        user_data_dirs,
        timeout_secs,
        close_pids,
        || collect_trae_process_entries_for_platform(platform),
        |entries, target_dirs| {
            select_main_pids_by_target_dirs(entries, target_dirs, default_dir.as_deref())
        },
        |target_dirs| {
            filter_entries_by_target_dirs(
                collect_trae_process_entries_for_platform(platform),
                target_dirs,
                default_dir.as_deref(),
            )
        },
        None,
        None,
        None,
    )?;
    // Wait for the targeted profiles to fully disappear before inject/start.
    for dir in user_data_dirs {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        wait_trae_platform_idle(platform, Some(trimmed), Duration::from_secs(3));
    }
    thread::sleep(Duration::from_millis(350));
    Ok(())
}

/// Close the MiniMax Code instance(s) belonging to `user_data_dirs`.
///
/// Every managed instance is launched with its own Electron `--user-data-dir`
/// (`<data root>/electron-user-data`), and Electron's child processes **do** carry that
/// path on their command line. That gives us a per-instance handle the data root alone
/// cannot provide: we close only the processes whose userData dir matches, so starting
/// instance B no longer kills instance A.
///
/// A main process without a user-data marker belongs to the default instance.
/// Targeted shutdown never falls back to closing unrelated instances.
pub fn close_minimax_code_instances(
    user_data_dirs: &[String],
    timeout_secs: u64,
) -> Result<(), String> {
    let normalized: Vec<String> = user_data_dirs
        .iter()
        .map(|dir| normalize_path_for_compare(dir.trim()))
        .filter(|value| !value.is_empty())
        .collect();

    if normalized.is_empty() {
        return crate::modules::minimax_code_account::close_minimax_code_instances(timeout_secs);
    }

    let entries = collect_minimax_code_process_entries();
    let target_pids = minimax_code_pids_for_user_data_dirs(&entries, &normalized);
    if target_pids.is_empty() {
        if entries.is_empty() && !minimax_code_client_confirmed_stopped() {
            crate::modules::logger::log_warn(
                "[MiniMax Code Close] 精确路径未匹配到进程，但系统仍检测到 MiniMax Code 运行或进程探测不可信，拒绝静默跳过关闭",
            );
            return Err("检测到 MiniMax Code 仍在运行，但未能匹配其进程路径。请先完全退出 MiniMax Code（含托盘图标）或在设置中核对启动路径后再切号".to_string());
        }
        crate::modules::logger::log_info(
            "[MiniMax Code Close] 未匹配到目标实例的 Electron userData 目录，无需关闭",
        );
        return Ok(());
    }

    crate::modules::logger::log_info(&format!(
        "[MiniMax Code Close] 按实例关闭 target_dirs={} pids={}",
        normalized.join(", "),
        summarize_pid_list_for_log(&target_pids)
    ));
    for pid in target_pids {
        close_pid(pid, timeout_secs)?;
    }
    // Remaining processes can belong to other independent instances.
    // Never widen a targeted close into an application-wide termination.
    Ok(())
}

/// 从进程条目里挑出属于目标 Electron userData 目录的 PID。
fn minimax_code_pids_for_user_data_dirs(
    entries: &[(u32, Option<String>)],
    user_data_dirs: &[String],
) -> Vec<u32> {
    let mut pids = Vec::new();
    for (pid, dir) in entries {
        let default_dir = crate::modules::minimax_code_instance::get_default_minimax_code_user_data_dir().ok();
        let normalized = match dir.as_deref() {
            Some(dir) => normalize_path_for_compare(dir),
            None => default_dir.map(|path| normalize_path_for_compare(&path.to_string_lossy())).unwrap_or_default(),
        };
        if normalized.is_empty() {
            continue;
        }
        if user_data_dirs.iter().any(|target| {
            normalized == *target
                || normalized.starts_with(&format!("{target}\\"))
                || normalized.starts_with(&format!("{target}/"))
        }) {
            pids.push(*pid);
        }
    }
    pids.sort_unstable();
    pids.dedup();
    pids
}

pub fn close_workbuddy_instances(
    user_data_dirs: &[String],
    timeout_secs: u64,
) -> Result<(), String> {
    let default_dir = get_default_workbuddy_user_data_dir_for_os()
        .map(|value| normalize_path_for_compare(&value))
        .filter(|value| !value.is_empty());
    // Official processes expose Electron userData (`.../app`) in cmdline.
    let normalized: Vec<String> = user_data_dirs
        .iter()
        .filter_map(|dir| {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                return None;
            }
            crate::modules::workbuddy_instance::resolve_workbuddy_runtime_dirs(trimmed)
                .ok()
                .map(|(_, electron)| electron.to_string_lossy().to_string())
                .or_else(|| Some(trimmed.to_string()))
        })
        .collect();
    close_user_data_dir_scoped_instances(
        "WorkBuddy Close",
        "WorkBuddy",
        "Unable to close managed WorkBuddy instances; please close them manually and retry",
        &normalized,
        timeout_secs,
        default_dir,
        collect_workbuddy_process_entries,
    )
}

fn request_antigravity_graceful_close(pid: u32) {
    if pid == 0 || !is_pid_running(pid) {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"System Events\" to set frontmost of (first process whose unix id is {}) to true\n\
tell application \"System Events\" to keystroke \"q\" using command down",
            pid
        );
        match Command::new("osascript").args(["-e", &script]).output() {
            Ok(output) => {
                if output.status.success() {
                    crate::modules::logger::log_info(&format!(
                        "[AG Close] 已发送优雅退出请求 pid={}",
                        pid
                    ));
                } else {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    crate::modules::logger::log_warn(&format!(
                        "[AG Close] 优雅退出失败 pid={} err={}",
                        pid,
                        stderr.trim()
                    ));
                }
            }
            Err(err) => {
                crate::modules::logger::log_warn(&format!(
                    "[AG Close] 调用 osascript 失败 pid={} err={}",
                    pid, err
                ));
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        crate::modules::logger::log_info(&format!(
            "[AG Close] graceful taskkill start pid={}",
            pid
        ));
        let output = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match output {
            Ok(value) => {
                if value.status.success() {
                    crate::modules::logger::log_info(&format!(
                        "[AG Close] graceful taskkill success pid={} status={}",
                        pid, value.status
                    ));
                } else {
                    crate::modules::logger::log_warn(&format!(
                        "[AG Close] graceful taskkill failed pid={} status={}",
                        pid, value.status
                    ));
                }
            }
            Err(err) => {
                crate::modules::logger::log_warn(&format!(
                    "[AG Close] graceful taskkill error pid={} err={}",
                    pid, err
                ));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("kill")
            .args(["-15", &pid.to_string()])
            .output();
    }
}

pub fn close_pid(pid: u32, timeout_secs: u64) -> Result<(), String> {
    if pid == 0 {
        return Err("PID 无效，无法关闭进程".to_string());
    }
    if !is_pid_running(pid) {
        return Ok(());
    }

    let close_error = send_close_signal(pid);
    if wait_pids_exit(&[pid], timeout_secs) {
        Ok(())
    } else {
        Err(crate::modules::windows_operation::format_error(
            "stop_process",
            "无法关闭实例进程",
            close_error
                .as_deref()
                .unwrap_or("目标进程在等待超时后仍在运行"),
            None,
            &[pid],
            true,
            true,
            true,
        ))
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn request_desktop_graceful_close(pid: u32, log_prefix: &str) -> bool {
    if pid == 0 {
        return true;
    }
    let Ok(native_pid) = i32::try_from(pid) else {
        crate::modules::logger::log_warn(&format!(
            "[{log_prefix}] graceful native terminate invalid pid={}",
            pid
        ));
        return false;
    };
    if !is_pid_running(pid) {
        return true;
    }

    objc2::rc::autoreleasepool(|_| {
        let Some(application) =
            objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(
                native_pid,
            )
        else {
            crate::modules::logger::log_warn(&format!(
                "[{log_prefix}] graceful native terminate application unavailable pid={}",
                pid
            ));
            return false;
        };
        // Send a normal quit request to this PID only. The caller still waits for
        // actual process exit and falls back to its precise process cleanup.
        let requested = application.terminate();
        if requested {
            crate::modules::logger::log_info(&format!(
                "[{log_prefix}] graceful native terminate requested pid={}",
                pid
            ));
        } else {
            crate::modules::logger::log_warn(&format!(
                "[{log_prefix}] graceful native terminate rejected pid={}",
                pid
            ));
        }
        requested
    })
}

/// Request a normal Windows app shutdown before falling back to force close.
#[cfg(target_os = "windows")]
fn request_desktop_graceful_close(pid: u32, log_prefix: &str) -> bool {
    if pid == 0 || !is_pid_running(pid) {
        return true;
    }

    use crate::modules::windows_operation::{taskkill_accepted_or_targets_exited, taskkill_args};

    crate::modules::logger::log_info(&format!(
        "[{log_prefix}] graceful taskkill start pid={}",
        pid
    ));
    let output = crate::modules::process_timeout::output_with_timeout(
        Command::new("taskkill").args(taskkill_args(&[pid], false, false)),
        Duration::from_secs(10),
    );
    match output {
        Ok(value) => {
            if taskkill_accepted_or_targets_exited(value.status.success(), || is_pid_running(pid)) {
                crate::modules::logger::log_info(&format!(
                    "[{log_prefix}] graceful taskkill success pid={} status={}",
                    pid, value.status
                ));
                true
            } else {
                crate::modules::logger::log_warn(&format!(
                    "[{log_prefix}] graceful taskkill failed pid={} status={}",
                    pid, value.status
                ));
                false
            }
        }
        Err(_) if !is_pid_running(pid) => true,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[{log_prefix}] graceful taskkill error pid={} err={}",
                pid, err
            ));
            false
        }
    }
}

fn send_close_signal(pid: u32) -> Option<String> {
    send_close_signal_with_tree(pid, true)
}

fn send_close_signal_with_tree(pid: u32, include_tree: bool) -> Option<String> {
    if pid == 0 || !is_pid_running(pid) {
        return None;
    }

    #[cfg(not(target_os = "windows"))]
    let _ = include_tree;

    #[cfg(target_os = "windows")]
    {
        use crate::modules::windows_operation::{taskkill_accepted_or_targets_exited, taskkill_args};
        use std::os::windows::process::CommandExt;

        crate::modules::logger::log_info(&format!("[AG Close] taskkill start pid={}", pid));
        let mut command = Command::new("taskkill");
        command.args(taskkill_args(&[pid], true, include_tree));
        let output = if include_tree {
            command.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output()
        } else {
            crate::modules::process_timeout::output_with_timeout(&mut command, Duration::from_secs(10))
        };
        match output {
            Ok(value) => {
                if taskkill_accepted_or_targets_exited(value.status.success(), || is_pid_running(pid)) {
                    crate::modules::logger::log_info(&format!(
                        "[AG Close] taskkill success pid={} status={}",
                        pid, value.status
                    ));
                    return None;
                } else {
                    let stderr = String::from_utf8_lossy(&value.stderr);
                    let stdout = String::from_utf8_lossy(&value.stdout);
                    crate::modules::logger::log_warn(&format!(
                        "[AG Close] taskkill failed pid={} status={} stderr={} stdout={}",
                        pid,
                        value.status,
                        stderr.trim(),
                        stdout.trim()
                    ));
                    return Some(format_kill_command_failure(
                        pid,
                        "taskkill",
                        value.status,
                        &value.stderr,
                        &value.stdout,
                    ));
                }
            }
            Err(_) if !is_pid_running(pid) => return None,
            Err(err) => {
                crate::modules::logger::log_warn(&format!(
                    "[AG Close] taskkill error pid={} err={}",
                    pid, err
                ));
                return Some(format!("pid {}: taskkill failed: {}", pid, err));
            }
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let result = Command::new("kill")
            .args(["-15", &pid.to_string()])
            .output();
        return match result {
            Ok(output) if output.status.success() => None,
            Ok(output) => Some(format_kill_command_failure(
                pid,
                "kill",
                output.status,
                &output.stderr,
                &output.stdout,
            )),
            Err(error) => Some(format!("pid {}: kill failed: {}", pid, error)),
        };
    }
}

#[cfg(target_os = "windows")]
fn log_antigravity_process_details_for_pids(pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let mut unique = pids.to_vec();
    unique.sort();
    unique.dedup();
    let pid_list = unique
        .iter()
        .map(|pid| pid.to_string())
        .collect::<Vec<String>>()
        .join(",");
    let script = format!(
        "$ids=@({}); Get-CimInstance Win32_Process -Filter \"Name='Antigravity IDE.exe' OR Name='Antigravity.exe'\" | Where-Object {{$ids -contains $_.ProcessId}} | ForEach-Object {{ \"$($_.ProcessId)|$($_.ParentProcessId)|$($_.CommandLine)\" }}",
        pid_list
    );
    match powershell_output(&["-Command", &script]) {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if stdout.trim().is_empty() {
                crate::modules::logger::log_warn(&format!(
                    "[AG Close] remaining pid details not found for {}",
                    summarize_pid_list_for_log(&unique)
                ));
            } else {
                for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
                    crate::modules::logger::log_warn(&format!(
                        "[AG Close] remaining_pid_detail {}",
                        format_remaining_antigravity_pid_detail_for_log(line)
                    ));
                }
            }
        }
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[AG Close] read remaining pid details failed: {}",
                err
            ));
        }
    }
}

#[cfg(target_os = "windows")]
fn log_vscode_process_details_for_pids(pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let mut unique = pids.to_vec();
    unique.sort();
    unique.dedup();
    let pid_list = unique
        .iter()
        .map(|pid| pid.to_string())
        .collect::<Vec<String>>()
        .join(",");
    let script = format!(
        "$ids=@({}); Get-CimInstance Win32_Process -Filter \"Name='Code.exe'\" | Where-Object {{$ids -contains $_.ProcessId}} | ForEach-Object {{ \"$($_.ProcessId)|$($_.ParentProcessId)|$($_.CommandLine)\" }}",
        pid_list
    );
    match powershell_output(&["-Command", &script]) {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if stdout.trim().is_empty() {
                crate::modules::logger::log_warn(&format!(
                    "[VSCode Close] remaining pid details not found for {}",
                    summarize_pid_list_for_log(&unique)
                ));
            } else {
                for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
                    crate::modules::logger::log_warn(&format!(
                        "[VSCode Close] remaining_pid_detail {}",
                        summarize_text_for_process_log(line.trim(), 240)
                    ));
                }
            }
        }
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[VSCode Close] read remaining pid details failed: {}",
                err
            ));
        }
    }
}

fn wait_pids_exit(pids: &[u32], timeout_secs: u64) -> bool {
    if pids.is_empty() {
        return true;
    }
    let start = std::time::Instant::now();
    loop {
        let mut any_alive = false;
        for pid in pids {
            if *pid != 0 && is_pid_running(*pid) {
                any_alive = true;
                break;
            }
        }
        if !any_alive {
            return true;
        }
        if start.elapsed() >= Duration::from_secs(timeout_secs) {
            return false;
        }
        thread::sleep(Duration::from_millis(120));
    }
}

fn collect_running_pids(pids: &[u32]) -> Vec<u32> {
    let mut remaining: Vec<u32> = pids
        .iter()
        .copied()
        .filter(|pid| *pid != 0 && is_pid_running(*pid))
        .collect();
    remaining.sort();
    remaining.dedup();
    remaining
}

fn close_pids(pids: &[u32], timeout_secs: u64) -> Result<(), String> {
    close_pids_with_signal(pids, timeout_secs, send_close_signal)
}

fn close_pids_with_signal(
    pids: &[u32],
    timeout_secs: u64,
    send_signal: fn(u32) -> Option<String>,
) -> Result<(), String> {
    if pids.is_empty() {
        return Ok(());
    }
    let mut targets: Vec<u32> = pids
        .iter()
        .copied()
        .filter(|pid| *pid != 0 && is_pid_running(*pid))
        .collect();
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        return Ok(());
    }
    crate::modules::logger::log_info(&format!(
        "[ClosePids] targets={}, timeout_secs={}",
        summarize_pid_list_for_log(&targets),
        timeout_secs
    ));

    let close_errors = targets
        .iter()
        .filter_map(|pid| send_signal(*pid))
        .collect::<Vec<_>>();

    if wait_pids_exit(&targets, timeout_secs) {
        crate::modules::logger::log_info(&format!(
            "[ClosePids] all exited, targets={}",
            summarize_pid_list_for_log(&targets)
        ));
        Ok(())
    } else {
        let remaining: Vec<u32> = targets
            .iter()
            .copied()
            .filter(|pid| is_pid_running(*pid))
            .collect();
        crate::modules::logger::log_error(&format!(
            "[ClosePids] timeout, remaining={}",
            summarize_pid_list_for_log(&remaining)
        ));
        let original_reason = if close_errors.is_empty() {
            format!(
                "目标进程在等待超时后仍在运行: pids={}",
                summarize_pid_list_for_log(&remaining)
            )
        } else {
            close_errors.join(" | ")
        };
        Err(crate::modules::windows_operation::format_error(
            "stop_process",
            "无法关闭实例进程",
            &original_reason,
            None,
            &remaining,
            true,
            true,
            true,
        ))
    }
}

fn is_legacy_platform_adapter_executable(executable: &str) -> bool {
    let executable = executable.trim();
    if executable.is_empty()
        || !executable.contains("/platform-packages/")
        || !executable.contains("/current/adapter/")
    {
        return false;
    }

    let Some(file_name) = Path::new(executable)
        .file_name()
        .map(|value| value.to_string_lossy())
    else {
        return false;
    };

    file_name.starts_with("cockpit-") && file_name.ends_with("-adapter")
}

fn orphaned_legacy_platform_adapter_pid_from_ps_line(line: &str, current_pid: u32) -> Option<u32> {
    let mut parts = line.split_whitespace();
    let pid = parts.next()?.parse::<u32>().ok()?;
    let ppid = parts.next()?.parse::<u32>().ok()?;
    let executable = parts.next()?;

    if pid == 0 || pid == current_pid || ppid != 1 {
        return None;
    }
    is_legacy_platform_adapter_executable(executable).then_some(pid)
}

pub fn close_orphaned_legacy_platform_adapter_processes(
    timeout_secs: u64,
) -> Result<usize, String> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("ps")
            .args(["-axo", "pid=,ppid=,command="])
            .output()
            .map_err(|err| format!("扫描旧平台 adapter 进程失败: {}", err))?;
        if !output.status.success() {
            return Err(format!(
                "扫描旧平台 adapter 进程失败: status={}, stderr={}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }

        let current_pid = std::process::id();
        let mut pids: Vec<u32> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| orphaned_legacy_platform_adapter_pid_from_ps_line(line, current_pid))
            .collect();
        pids.sort();
        pids.dedup();
        if pids.is_empty() {
            return Ok(0);
        }

        crate::modules::logger::log_info(&format!(
            "[LegacyAdapterCleanup] closing orphaned legacy platform adapters: {}",
            summarize_pid_list_for_log(&pids)
        ));
        close_pids(&pids, timeout_secs)?;
        Ok(pids.len())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = timeout_secs;
        Ok(0)
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn close_processes_by_exact_exe_paths(
    exe_paths: &[std::path::PathBuf],
    timeout_secs: u64,
) -> Result<usize, String> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<(String, String, String)> = Vec::new();
        let mut expected_paths = HashSet::new();
        let mut process_names = HashSet::new();
        for path in exe_paths {
            let raw_path = path.to_string_lossy().to_string();
            let normalized = normalize_path_for_compare(&raw_path);
            if normalized.is_empty() {
                continue;
            }
            let Some(file_name) = path
                .file_name()
                .map(|value| value.to_string_lossy().trim().to_string())
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            expected_paths.insert(normalized.clone());
            process_names.insert(file_name.to_ascii_lowercase());
            candidates.push((raw_path, normalized, file_name));
        }

        if candidates.is_empty() {
            return Ok(0);
        }

        let current_pid = std::process::id();
        let mut pids = Vec::new();
        for (raw_path, _, process_name) in &candidates {
            let script = build_windows_path_filtered_process_probe_script(process_name, raw_path);
            match powershell_output_with_timeout(
                &["-NoProfile", "-Command", &script],
                WINDOWS_PROCESS_PROBE_TIMEOUT,
            ) {
                Ok(output) if output.status.success() => {
                    for line in String::from_utf8_lossy(&output.stdout).lines() {
                        let line = line.trim();
                        if line.is_empty() {
                            continue;
                        }
                        let mut parts = line.splitn(2, '|');
                        let pid_str = parts.next().unwrap_or("").trim();
                        let Ok(pid) = pid_str.parse::<u32>() else {
                            continue;
                        };
                        if pid != current_pid {
                            pids.push(pid);
                        }
                    }
                }
                Ok(output) => {
                    crate::modules::logger::log_warn(&format!(
                        "[CloseByExe] PowerShell probe failed: name={} status={} stderr={}",
                        process_name,
                        output.status,
                        String::from_utf8_lossy(&output.stderr).trim()
                    ));
                }
                Err(err) => {
                    crate::modules::logger::log_warn(&format!(
                        "[CloseByExe] PowerShell probe error: name={} err={}",
                        process_name, err
                    ));
                }
            }
        }

        let mut system = System::new();
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        for (pid, process) in system.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == current_pid {
                continue;
            }
            let process_name = process.name().to_string_lossy().to_ascii_lowercase();
            if !process_names.contains(&process_name) {
                continue;
            }
            let (resolved_exe, _) = resolve_windows_process_exe_for_match(process);
            if let Some(resolved_exe) = resolved_exe {
                if expected_paths.contains(&resolved_exe) {
                    pids.push(pid_u32);
                }
            }
        }

        pids.sort();
        pids.dedup();
        if pids.is_empty() {
            return Ok(0);
        }
        crate::modules::logger::log_info(&format!(
            "[CloseByExe] closing exact-path processes: targets={}, paths={:?}",
            summarize_pid_list_for_log(&pids),
            candidates
                .iter()
                .map(|(_, normalized, _)| summarize_text_for_process_log(normalized, 160))
                .collect::<Vec<_>>()
        ));
        close_pids(&pids, timeout_secs)?;
        Ok(pids.len())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (exe_paths, timeout_secs);
        Ok(0)
    }
}

#[cfg(target_os = "windows")]
pub fn normalize_actual_path_case(path: &std::path::Path) -> std::path::PathBuf {
    use std::fs;
    if let Ok(canonical) = fs::canonicalize(path) {
        let path_str = canonical.to_string_lossy().to_string();
        let stripped = if path_str.to_lowercase().starts_with("\\\\?\\unc\\") {
            format!("\\\\{}", &path_str[8..])
        } else if path_str.to_lowercase().starts_with("\\\\?\\") {
            path_str[4..].to_string()
        } else {
            path_str
        };
        std::path::PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// 启动 Antigravity IDE
pub fn start_antigravity() -> Result<u32, String> {
    start_antigravity_with_args("", &[])
}

/// 启动 Antigravity IDE（支持 user-data-dir 与附加参数）
pub fn start_antigravity_with_args(
    user_data_dir: &str,
    extra_args: &[String],
) -> Result<u32, String> {
    start_antigravity_with_args_proxy(user_data_dir, extra_args, None)
}

#[derive(Clone)]
pub struct PreparedAntigravityLaunch {
    target: crate::modules::antigravity_shared_switch::SwitchTarget,
    user_data_dir: String,
    launch_path: std::path::PathBuf,
    extra_args: Vec<String>,
    proxy_snapshot: AntigravityProxyConfigSnapshot,
    composer_attachment_enabled: bool,
    managed_macos_direct: bool,
}

impl PreparedAntigravityLaunch {
    pub fn with_extra_args(&self, extra_args: &[String]) -> Result<Self, String> {
        let mut updated = self.clone();
        updated.extra_args = extra_args.to_vec();
        updated.validate_for_platform()?;
        Ok(updated)
    }

    pub fn with_egress_proxy_url(&self, egress_proxy_url: Option<&str>) -> Result<Self, String> {
        let mut updated = self.clone();
        updated.proxy_snapshot = snapshot_antigravity_proxy_config(egress_proxy_url);
        updated.validate_for_platform()?;
        Ok(updated)
    }

    fn validate_for_platform(&self) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let strip_managed_user_data_dir = antigravity_launch_profile_overrides_extra(
                self.target,
                &self.user_data_dir,
                self.managed_macos_direct,
            );
            let composer_args = (self.target
                == crate::modules::antigravity_shared_switch::SwitchTarget::Desktop
                && crate::modules::antigravity_composer_status::will_attach_debug_args_with_enabled(
                    &self.user_data_dir,
                    &self.extra_args,
                    self.composer_attachment_enabled,
                    strip_managed_user_data_dir,
                ))
            .then(|| {
                let mut merged = self.extra_args.clone();
                let end = chromium_switches(&merged).len();
                merged.splice(
                    end..end,
                    [
                        "--remote-debugging-port=65535".to_string(),
                        "--remote-debugging-address=127.0.0.1".to_string(),
                    ],
                );
                merged
            });
            let effective_extra = composer_args.as_deref().unwrap_or(&self.extra_args);
            let final_args = match self.target {
                crate::modules::antigravity_shared_switch::SwitchTarget::Ide => {
                    let (strip_ide_dir, effective_dir) = resolve_non_overriding_launch_user_data_dir(
                        &self.user_data_dir,
                        effective_extra,
                    );
                    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                        effective_extra,
                        &self.proxy_snapshot,
                        strip_ide_dir,
                    );
                    build_windows_antigravity_ide_launch_args(
                        effective_dir.unwrap_or(""),
                        plan.switches,
                        plan.positional,
                    )
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Desktop => {
                    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                        effective_extra,
                        &self.proxy_snapshot,
                        strip_managed_user_data_dir,
                    );
                    build_windows_antigravity_legacy_launch_args(
                        &self.user_data_dir,
                        plan.switches,
                        plan.positional,
                    )
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Cli => return Ok(()),
            };
            ensure_windows_command_line_within_limit(&self.launch_path, &final_args)
        }
        #[cfg(target_os = "linux")]
        {
            let strip_managed_user_data_dir = antigravity_launch_profile_overrides_extra(
                self.target,
                &self.user_data_dir,
                self.managed_macos_direct,
            );
            let will_attach = self.target
                == crate::modules::antigravity_shared_switch::SwitchTarget::Desktop
                && crate::modules::antigravity_composer_status::will_attach_debug_args_with_enabled(
                    &self.user_data_dir,
                    &self.extra_args,
                    self.composer_attachment_enabled,
                    strip_managed_user_data_dir,
                );
            let composer_args = will_attach.then(|| {
                let mut merged = self.extra_args.clone();
                let end = chromium_switches(&merged).len();
                merged.splice(
                    end..end,
                    [
                        "--remote-debugging-address=127.0.0.1".to_string(),
                        "--remote-debugging-port=65535".to_string(),
                    ],
                );
                merged
            });
            let effective_extra = composer_args.as_deref().unwrap_or(&self.extra_args);
            let (strip_dir, launch_dir) = match self.target {
                crate::modules::antigravity_shared_switch::SwitchTarget::Desktop => {
                    resolve_unix_desktop_launch_user_data_dir(&self.user_data_dir, effective_extra)
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Ide => {
                    resolve_non_overriding_launch_user_data_dir(
                        &self.user_data_dir,
                        effective_extra,
                    )
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Cli => return Ok(()),
            };
            let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                effective_extra,
                &self.proxy_snapshot,
                strip_dir,
            );
            let final_args = build_unix_antigravity_launch_args(
                launch_dir,
                true,
                plan.switches,
                plan.positional,
            );
            let session_placeholder =
                will_attach.then_some("00000000-0000-4000-8000-000000000000:65535");
            ensure_linux_launch_within_limit(
                &self.launch_path,
                &final_args,
                &plan.env_overrides,
                session_placeholder,
            )
        }
        #[cfg(target_os = "macos")]
        {
            let strip_managed_user_data_dir = antigravity_launch_profile_overrides_extra(
                self.target,
                &self.user_data_dir,
                self.managed_macos_direct,
            );
            let will_attach = self.target
                == crate::modules::antigravity_shared_switch::SwitchTarget::Desktop
                && crate::modules::antigravity_composer_status::will_attach_debug_args_with_enabled(
                    &self.user_data_dir,
                    &self.extra_args,
                    self.composer_attachment_enabled,
                    strip_managed_user_data_dir,
                );
            let composer_args = will_attach.then(|| {
                let mut merged = self.extra_args.clone();
                let end = chromium_switches(&merged).len();
                merged.splice(
                    end..end,
                    [
                        "--remote-debugging-address=127.0.0.1".to_string(),
                        "--remote-debugging-port=65535".to_string(),
                    ],
                );
                merged
            });
            let effective_extra = composer_args.as_deref().unwrap_or(&self.extra_args);
            let (strip_dir, final_args) = match self.target {
                crate::modules::antigravity_shared_switch::SwitchTarget::Desktop
                    if self.managed_macos_direct =>
                {
                    let strip = !self.user_data_dir.trim().is_empty();
                    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                        effective_extra,
                        &self.proxy_snapshot,
                        strip,
                    );
                    let args = build_macos_managed_antigravity_launch_args(
                        &self.user_data_dir,
                        plan.switches,
                        plan.positional,
                    );
                    return ensure_macos_launch_within_limit(
                        &self.launch_path,
                        None,
                        true,
                        &args,
                        &plan.env_overrides,
                        will_attach.then_some("00000000-0000-4000-8000-000000000000:65535"),
                    );
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Desktop => {
                    let app_root = normalize_macos_app_root(&self.launch_path)
                        .ok_or_else(|| app_path_missing_error("antigravity_legacy"))?;
                    let (strip, launch_dir) = resolve_unix_desktop_launch_user_data_dir(
                        &self.user_data_dir,
                        effective_extra,
                    );
                    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                        effective_extra,
                        &self.proxy_snapshot,
                        strip,
                    );
                    let args = build_unix_antigravity_launch_args(
                        launch_dir,
                        false,
                        plan.switches,
                        plan.positional,
                    );
                    return ensure_macos_launch_within_limit(
                        &self.launch_path,
                        Some(&app_root),
                        will_attach,
                        &args,
                        &plan.env_overrides,
                        will_attach.then_some("00000000-0000-4000-8000-000000000000:65535"),
                    );
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Ide => {
                    resolve_non_overriding_launch_user_data_dir(
                        &self.user_data_dir,
                        effective_extra,
                    )
                }
                crate::modules::antigravity_shared_switch::SwitchTarget::Cli => return Ok(()),
            };
            let app_root = normalize_macos_app_root(&self.launch_path)
                .ok_or_else(|| app_path_missing_error("antigravity"))?;
            let plan = plan_antigravity_launch_proxy_from_config_snapshot(
                effective_extra,
                &self.proxy_snapshot,
                strip_dir,
            );
            let args = build_unix_antigravity_launch_args(
                final_args,
                false,
                plan.switches,
                plan.positional,
            );
            ensure_macos_launch_within_limit(
                &self.launch_path,
                Some(&app_root),
                false,
                &args,
                &plan.env_overrides,
                None,
            )
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = antigravity_launch_profile_overrides_extra(
                self.target,
                &self.user_data_dir,
                self.managed_macos_direct,
            );
            Ok(())
        }
    }
}

fn prepare_antigravity_launch_with_resolver(
    target: crate::modules::antigravity_shared_switch::SwitchTarget,
    user_data_dir: &str,
    extra_args: &[String],
    proxy_snapshot: AntigravityProxyConfigSnapshot,
    composer_attachment_enabled: bool,
    managed_macos_direct: bool,
    resolve_path: impl FnOnce(
        crate::modules::antigravity_shared_switch::SwitchTarget,
    ) -> Result<std::path::PathBuf, String>,
) -> Result<PreparedAntigravityLaunch, String> {
    let raw_launch_path = resolve_path(target)?;
    #[cfg(target_os = "windows")]
    let launch_path = normalize_actual_path_case(&raw_launch_path);
    #[cfg(not(target_os = "windows"))]
    let launch_path = raw_launch_path;
    let prepared = PreparedAntigravityLaunch {
        target,
        user_data_dir: user_data_dir.to_string(),
        launch_path,
        extra_args: extra_args.to_vec(),
        proxy_snapshot,
        composer_attachment_enabled,
        managed_macos_direct,
    };
    prepared.validate_for_platform()?;
    Ok(prepared)
}

/// 关闭正在运行的客户端之前一次性解析启动路径、代理配置快照并校验 Windows 命令行长度。
pub fn prepare_antigravity_launch(
    target: crate::modules::antigravity_shared_switch::SwitchTarget,
    user_data_dir: &str,
    extra_args: &[String],
    egress_proxy_url: Option<&str>,
    managed_macos_direct: bool,
) -> Result<PreparedAntigravityLaunch, String> {
    let proxy_snapshot = snapshot_antigravity_proxy_config(egress_proxy_url);
    let composer_attachment_enabled =
        crate::modules::antigravity_composer_status::needs_cdp_attachment(
            &config::get_user_config(),
        );
    prepare_antigravity_launch_with_resolver(
        target,
        user_data_dir,
        extra_args,
        proxy_snapshot,
        composer_attachment_enabled,
        managed_macos_direct,
        |kind| match kind {
            crate::modules::antigravity_shared_switch::SwitchTarget::Ide => {
                resolve_antigravity_launch_path()
            }
            crate::modules::antigravity_shared_switch::SwitchTarget::Desktop => {
                resolve_antigravity_legacy_launch_path()
            }
            crate::modules::antigravity_shared_switch::SwitchTarget::Cli => {
                Err("不支持的启动目标".to_string())
            }
        },
    )
}

/// 按关闭前校验并冻结的 `PreparedAntigravityLaunch` 启动客户端，避免关停后丢失运行期发现路径或配置漂移。
pub fn start_antigravity_prepared(prepared: &PreparedAntigravityLaunch) -> Result<u32, String> {
    match prepared.target {
        crate::modules::antigravity_shared_switch::SwitchTarget::Ide => {
            start_antigravity_ide_prepared(prepared)
        }
        crate::modules::antigravity_shared_switch::SwitchTarget::Desktop => {
            let profile_overrides_extra = antigravity_launch_profile_overrides_extra(
                prepared.target,
                &prepared.user_data_dir,
                prepared.managed_macos_direct,
            );
            crate::modules::antigravity_composer_status::launch_with_enabled(
                &prepared.user_data_dir,
                &prepared.extra_args,
                prepared.composer_attachment_enabled,
                profile_overrides_extra,
                |args, composer_session| {
                    #[cfg(target_os = "macos")]
                    if prepared.managed_macos_direct {
                        return start_managed_antigravity_process_prepared(
                            prepared,
                            args,
                            composer_session,
                        );
                    }
                    start_antigravity_legacy_process_prepared(prepared, args, composer_session)
                },
            )
        }
        crate::modules::antigravity_shared_switch::SwitchTarget::Cli => {
            Err("不支持的启动目标".to_string())
        }
    }
}

/// 启动 Antigravity IDE，注入账号自定义出口代理（None = 回落全局代理）。
pub fn start_antigravity_with_args_proxy(
    user_data_dir: &str,
    extra_args: &[String],
    egress_proxy_url: Option<&str>,
) -> Result<u32, String> {
    let prepared = prepare_antigravity_launch(
        crate::modules::antigravity_shared_switch::SwitchTarget::Ide,
        user_data_dir,
        extra_args,
        egress_proxy_url,
        false,
    )?;
    start_antigravity_prepared(&prepared)
}

fn start_antigravity_ide_prepared(prepared: &PreparedAntigravityLaunch) -> Result<u32, String> {
    crate::modules::logger::log_info("正在启动 Antigravity IDE...");

    let launch_path = &prepared.launch_path;
    let user_data_dir = prepared.user_data_dir.as_str();
    let (strip_ide_dir, effective_dir) =
        resolve_non_overriding_launch_user_data_dir(user_data_dir, &prepared.extra_args);
    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
        &prepared.extra_args,
        &prepared.proxy_snapshot,
        strip_ide_dir,
    );

    #[cfg(target_os = "macos")]
    {
        let app_root = normalize_macos_app_root(launch_path)
            .ok_or_else(|| app_path_missing_error("antigravity"))?;

        let args = build_unix_antigravity_launch_args(
            effective_dir,
            false,
            plan.switches,
            plan.positional,
        );
        ensure_macos_launch_within_limit(
            launch_path,
            Some(&app_root),
            false,
            &args,
            &plan.env_overrides,
            None,
        )?;
        let spawn_result = spawn_open_app_with_antigravity_proxy(
            &app_root,
            launch_path,
            &args,
            &plan.env_pairs,
            &plan.env_overrides,
            false,
            None,
        );
        let pid = spawn_result.map_err(|e| format!("启动 Antigravity IDE 失败: {}", e))?;
        crate::modules::logger::log_info("Antigravity IDE 启动命令已发送");
        if let Some(target_dir) = effective_dir {
            let probe_started = Instant::now();
            let timeout = Duration::from_secs(6);
            while probe_started.elapsed() < timeout {
                if let Some(resolved_pid) = resolve_antigravity_pid(None, Some(target_dir)) {
                    return Ok(resolved_pid);
                }
                thread::sleep(Duration::from_millis(200));
            }
            crate::modules::logger::log_warn(&format!(
                "[AG Start] 启动后 6s 内未匹配到实例 PID，回退启动进程 pid={}",
                pid
            ));
        }
        return Ok(pid);
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let final_args = build_windows_antigravity_ide_launch_args(
            effective_dir.unwrap_or(""),
            plan.switches,
            plan.positional,
        );
        ensure_windows_command_line_within_limit(launch_path, &final_args)?;
        let mut cmd = Command::new(launch_path);
        if let Some(parent) = launch_path.parent() {
            cmd.current_dir(parent);
        }
        apply_antigravity_proxy_env_overrides_to_command(
            &mut cmd,
            &plan.env_overrides,
            &plan.env_pairs,
        );
        if should_detach_child() {
            cmd.creation_flags(0x08000000 | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS); // CREATE_NO_WINDOW | detached
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        } else {
            cmd.creation_flags(0x08000000);
        }
        cmd.args(&final_args);
        let child = spawn_command_with_trace(&mut cmd)
            .map_err(|e| format!("启动 Antigravity IDE 失败: {}", e))?;
        crate::modules::logger::log_info(&format!(
            "Antigravity IDE 已启动: {}",
            launch_path.to_string_lossy()
        ));
        return Ok(child.id());
    }

    #[cfg(target_os = "linux")]
    {
        let final_args = build_unix_antigravity_launch_args(
            effective_dir,
            true,
            plan.switches,
            plan.positional,
        );
        ensure_linux_launch_within_limit(launch_path, &final_args, &plan.env_overrides, None)?;
        let mut cmd = Command::new(launch_path);
        apply_antigravity_proxy_env_overrides_to_command(
            &mut cmd,
            &plan.env_overrides,
            &plan.env_pairs,
        );
        if should_detach_child() {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        cmd.args(&final_args);
        let pid = spawn_detached_unix(&mut cmd)
            .map_err(|e| format!("启动 Antigravity IDE 失败: {}", e))?;
        crate::modules::logger::log_info(&format!(
            "Antigravity IDE 已启动: {}",
            launch_path.to_string_lossy()
        ));
        return Ok(pid);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    Err("不支持的操作系统".to_string())
}

#[cfg(target_os = "macos")]
pub(crate) fn start_managed_antigravity_on_macos(
    user_data_dir: &str,
    extra_args: &[String],
) -> Result<u32, String> {
    let prepared = prepare_antigravity_launch(
        crate::modules::antigravity_shared_switch::SwitchTarget::Desktop,
        user_data_dir,
        extra_args,
        None,
        true,
    )?;
    start_antigravity_prepared(&prepared)
}

#[cfg(target_os = "macos")]
fn start_managed_antigravity_process_prepared(
    prepared: &PreparedAntigravityLaunch,
    extra_args: &[String],
    composer_session: Option<&str>,
) -> Result<u32, String> {
    let user_data_dir = prepared.user_data_dir.as_str();
    let user_data_dir_trimmed = user_data_dir.trim();
    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
        extra_args,
        &prepared.proxy_snapshot,
        !user_data_dir_trimmed.is_empty(),
    );
    let mut cmd = Command::new(&prepared.launch_path);
    sanitize_macos_gui_launch_env(&mut cmd);
    apply_antigravity_proxy_env_overrides_to_command(&mut cmd, &plan.env_overrides, &plan.env_pairs);
    if let Some(token) = composer_session {
        cmd.env("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION", token);
    }
    cmd.env_remove("JETSKI_OAUTH_TOKEN");
    cmd.args(build_macos_managed_antigravity_launch_args(
        user_data_dir,
        plan.switches,
        plan.positional,
    ));
    spawn_detached_unix(&mut cmd)
}

pub fn start_antigravity_legacy_with_args(
    user_data_dir: &str,
    extra_args: &[String],
) -> Result<u32, String> {
    start_antigravity_legacy_with_args_proxy(user_data_dir, extra_args, None)
}

/// 启动 Antigravity 桌面端，注入账号自定义出口代理（None = 回落全局代理）。
pub fn start_antigravity_legacy_with_args_proxy(
    user_data_dir: &str,
    extra_args: &[String],
    egress_proxy_url: Option<&str>,
) -> Result<u32, String> {
    let prepared = prepare_antigravity_launch(
        crate::modules::antigravity_shared_switch::SwitchTarget::Desktop,
        user_data_dir,
        extra_args,
        egress_proxy_url,
        false,
    )?;
    start_antigravity_prepared(&prepared)
}

fn start_antigravity_legacy_process_prepared(
    prepared: &PreparedAntigravityLaunch,
    extra_args: &[String],
    composer_session: Option<&str>,
) -> Result<u32, String> {
    crate::modules::logger::log_info("正在启动 Antigravity...");

    let launch_path = &prepared.launch_path;
    let user_data_dir = prepared.user_data_dir.as_str();
    let strip_managed_user_data_dir = antigravity_launch_profile_overrides_extra(
        crate::modules::antigravity_shared_switch::SwitchTarget::Desktop,
        user_data_dir,
        false,
    );
    let plan = plan_antigravity_launch_proxy_from_config_snapshot(
        extra_args,
        &prepared.proxy_snapshot,
        strip_managed_user_data_dir,
    );

    #[cfg(target_os = "macos")]
    {
        let managed_debug = composer_session.is_some();
        let app_root = normalize_macos_app_root(launch_path)
            .ok_or_else(|| app_path_missing_error("antigravity_legacy"))?;
        let (strip_unix_dir, effective_dir) =
            resolve_unix_desktop_launch_user_data_dir(user_data_dir, extra_args);
        let unix_plan = if strip_unix_dir {
            plan_antigravity_launch_proxy_from_config_snapshot(
                extra_args,
                &prepared.proxy_snapshot,
                true,
            )
        } else {
            plan
        };
        let args = build_unix_antigravity_launch_args(
            effective_dir,
            false,
            unix_plan.switches,
            unix_plan.positional,
        );
        ensure_macos_launch_within_limit(
            launch_path,
            Some(&app_root),
            managed_debug,
            &args,
            &unix_plan.env_overrides,
            composer_session,
        )?;
        let spawn_result = spawn_open_app_with_antigravity_proxy(
            &app_root,
            launch_path,
            &args,
            &unix_plan.env_pairs,
            &unix_plan.env_overrides,
            managed_debug,
            composer_session,
        );
        let pid = spawn_result.map_err(|e| format!("启动 Antigravity 失败: {}", e))?;
        crate::modules::logger::log_info("Antigravity 启动命令已发送");
        if !managed_debug {
            if let Some(target_dir) = effective_dir {
                let probe_started = Instant::now();
                let timeout = Duration::from_secs(6);
                while probe_started.elapsed() < timeout {
                    if let Some(resolved_pid) =
                        resolve_antigravity_legacy_pid(None, Some(target_dir))
                    {
                        return Ok(resolved_pid);
                    }
                    thread::sleep(Duration::from_millis(200));
                }
                crate::modules::logger::log_warn(&format!(
                    "[AG Legacy Start] 启动后 6s 内未匹配到实例 PID，回退启动进程 pid={}",
                    pid
                ));
            }
        }
        return Ok(pid);
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let final_args = build_windows_antigravity_legacy_launch_args(
            user_data_dir,
            plan.switches,
            plan.positional,
        );
        ensure_windows_command_line_within_limit(launch_path, &final_args)?;
        let mut cmd = Command::new(launch_path);
        if let Some(parent) = launch_path.parent() {
            cmd.current_dir(parent);
        }
        apply_antigravity_proxy_env_overrides_to_command(
            &mut cmd,
            &plan.env_overrides,
            &plan.env_pairs,
        );
        if let Some(token) = composer_session {
            cmd.env("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION", token);
        }
        if should_detach_child() {
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        } else {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.args(&final_args);
        let child = spawn_command_with_trace(&mut cmd)
            .map_err(|e| format!("启动 Antigravity 失败: {}", e))?;
        crate::modules::logger::log_info(&format!(
            "Antigravity 已启动: {}",
            launch_path.to_string_lossy()
        ));
        return Ok(child.id());
    }

    #[cfg(target_os = "linux")]
    {
        let (strip_unix_dir, effective_dir) =
            resolve_unix_desktop_launch_user_data_dir(user_data_dir, extra_args);
        let unix_plan = if strip_unix_dir {
            plan_antigravity_launch_proxy_from_config_snapshot(
                extra_args,
                &prepared.proxy_snapshot,
                true,
            )
        } else {
            plan
        };
        let final_args = build_unix_antigravity_launch_args(
            effective_dir,
            true,
            unix_plan.switches,
            unix_plan.positional,
        );
        ensure_linux_launch_within_limit(
            launch_path,
            &final_args,
            &unix_plan.env_overrides,
            composer_session,
        )?;
        let mut cmd = Command::new(launch_path);
        apply_antigravity_proxy_env_overrides_to_command(
            &mut cmd,
            &unix_plan.env_overrides,
            &unix_plan.env_pairs,
        );
        if let Some(token) = composer_session {
            cmd.env("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION", token);
        }
        if should_detach_child() {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        cmd.args(&final_args);
        let pid =
            spawn_detached_unix(&mut cmd).map_err(|e| format!("启动 Antigravity 失败: {}", e))?;
        crate::modules::logger::log_info(&format!(
            "Antigravity 已启动: {}",
            launch_path.to_string_lossy()
        ));
        return Ok(pid);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = composer_session;
        Err("不支持的操作系统".to_string())
    }
}

#[cfg(test)]
mod prepared_antigravity_launch_tests {
    use super::*;

    #[test]
    fn prepared_launch_retains_pre_close_discovered_bundle_path_after_process_exits() {
        let discovered = PathBuf::from("/Users/demo/Applications/Work Antigravity IDE.app/Contents/MacOS/Electron");
        let snapshot = AntigravityProxyConfigSnapshot {
            account_url: Some("http://127.0.0.1:7890".into()),
            account_is_cockpit_router: false,
            global_enabled: false,
            global_url: String::new(),
            global_no_proxy: String::new(),
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let mut running_probe_available = true;
        let prepared = prepare_antigravity_launch_with_resolver(
            crate::modules::antigravity_shared_switch::SwitchTarget::Ide,
            "",
            &["--disable-gpu".into()],
            snapshot,
            false,
            false,
            |_| {
                if running_probe_available {
                    Ok(discovered.clone())
                } else {
                    Err(app_path_missing_error("antigravity"))
                }
            },
        )
        .unwrap();

        // Simulate the running client closing so any fresh path probe now returns empty.
        running_probe_available = false;
        assert!(!running_probe_available);
        assert_eq!(prepared.launch_path, discovered);

        let updated = prepared
            .with_extra_args(&["--disable-gpu".into(), "--remote-debugging-port=9222".into()])
            .unwrap();
        assert_eq!(updated.launch_path, discovered);
        assert_eq!(
            updated.extra_args,
            ["--disable-gpu", "--remote-debugging-port=9222"]
        );
    }

    #[test]
    fn prepared_launch_freezes_validated_proxy_snapshot_against_later_oversized_config() {
        let ide_program = if cfg!(target_os = "macos") {
            PathBuf::from("/Applications/Antigravity IDE.app/Contents/MacOS/Electron")
        } else if cfg!(windows) {
            PathBuf::from(r"C:\Program Files\Antigravity IDE\Antigravity IDE.exe")
        } else {
            PathBuf::from("/usr/bin/antigravity-ide")
        };
        let desktop_program = if cfg!(target_os = "macos") {
            PathBuf::from("/Applications/Antigravity.app/Contents/MacOS/Electron")
        } else if cfg!(windows) {
            PathBuf::from(r"C:\Program Files\Antigravity\Antigravity.exe")
        } else {
            PathBuf::from("/usr/bin/antigravity")
        };
        let valid_snapshot = AntigravityProxyConfigSnapshot {
            account_url: None,
            account_is_cockpit_router: false,
            global_enabled: true,
            global_url: "http://127.0.0.1:7890".into(),
            global_no_proxy: "corp.example".into(),
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let prepared = prepare_antigravity_launch_with_resolver(
            crate::modules::antigravity_shared_switch::SwitchTarget::Ide,
            "",
            &["--remote-debugging-port=9222".into()],
            valid_snapshot,
            false,
            false,
            |_| Ok(ide_program.clone()),
        )
        .unwrap();

        // Even if global NO_PROXY later expands past platform command-line limits before
        // launch runs, the frozen PreparedAntigravityLaunch still produces the validated short command.
        assert_eq!(prepared.proxy_snapshot.global_no_proxy, "corp.example");
        let plan = plan_antigravity_launch_proxy_from_config_snapshot(
            &prepared.extra_args,
            &prepared.proxy_snapshot,
            false,
        );
        let final_args = build_windows_antigravity_ide_launch_args(
            &prepared.user_data_dir,
            plan.switches,
            plan.positional,
        );
        assert!(ensure_windows_command_line_within_limit(&prepared.launch_path, &final_args).is_ok());

        let oversized_domains: String = (0..1000)
            .map(|i| format!("n{i:04}.example.test"))
            .collect::<Vec<_>>()
            .join(",");
        let oversized_snapshot = AntigravityProxyConfigSnapshot {
            account_url: None,
            account_is_cockpit_router: false,
            global_enabled: true,
            global_url: "http://127.0.0.1:7890".into(),
            global_no_proxy: oversized_domains,
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let fresh_result = prepare_antigravity_launch_with_resolver(
            crate::modules::antigravity_shared_switch::SwitchTarget::Ide,
            "",
            &[],
            oversized_snapshot,
            false,
            false,
            |_| Ok(ide_program.clone()),
        );
        if cfg!(windows) {
            assert!(fresh_result.is_err());
        }

        // Desktop PreparedAntigravityLaunch freezes composer_attachment_enabled so a
        // later Composer toggle cannot push a near-limit command over platform limits.
        let desktop_snapshot = AntigravityProxyConfigSnapshot {
            account_url: None,
            account_is_cockpit_router: false,
            global_enabled: false,
            global_url: String::new(),
            global_no_proxy: String::new(),
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let desktop_prepared = prepare_antigravity_launch_with_resolver(
            crate::modules::antigravity_shared_switch::SwitchTarget::Desktop,
            "",
            &[],
            desktop_snapshot,
            false,
            false,
            |_| Ok(desktop_program.clone()),
        )
        .unwrap();
        assert!(!desktop_prepared.composer_attachment_enabled);
    }
}

#[cfg(target_os = "macos")]
pub fn collect_codex_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_codex_launch_path_for_match();
    if expected_launch.is_none() {
        return Vec::new();
    }

    let mut result = Vec::new();
    let mut pids: Vec<u32> = Vec::new();
    if let Ok(output) = Command::new("pgrep")
        .args(["-f", "(ChatGPT|Codex)\\.app/Contents/MacOS/(ChatGPT|Codex)"])
        .output()
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let Ok(pid) = line.trim().parse::<u32>() {
                    pids.push(pid);
                }
            }
        }
    }

    if pids.is_empty() {
        let output = Command::new("ps")
            .args(["-Eww", "-o", "pid=,command="])
            .output();
        let output = match output {
            Ok(value) => value,
            Err(_) => return result,
        };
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
            let lower = cmdline.to_lowercase();
            if !is_codex_macos_main_process_command_line(&lower) {
                continue;
            }
            pids.push(pid);
        }
    }

    pids.sort();
    pids.dedup();

    for pid in pids {
        let output = Command::new("ps")
            .args(["-Eww", "-p", &pid.to_string(), "-o", "command="])
            .output();
        let output = match output {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !output.status.success() {
            continue;
        }
        let cmdline = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if cmdline.is_empty() {
            continue;
        }
        let lower = cmdline.to_lowercase();
        if !is_codex_macos_main_process_command_line(&lower) {
            continue;
        }
        let tokens = split_command_tokens(&cmdline);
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
        let is_helper = args_lower.contains("--type=")
            || args_lower.contains("helper")
            || args_lower.contains("renderer")
            || args_lower.contains("gpu")
            || args_lower.contains("crashpad")
            || args_lower.contains("utility")
            || args_lower.contains("audio")
            || args_lower.contains("sandbox");
        if is_helper {
            continue;
        }
        let mut codex_home = extract_env_value_from_tokens(&env_tokens, "CODEX_HOME");
        if codex_home.is_none() {
            codex_home = env_tokens
                .iter()
                .find_map(|token| token.strip_prefix("CODEX_HOME="))
                .map(|value| value.to_string());
        }
        if codex_home.is_none() {
            codex_home = extract_env_value(&cmdline, "CODEX_HOME");
        }
        if let Some(ref home) = codex_home {
            crate::modules::logger::log_info(&format!(
                "[Codex Instances] pid={} CODEX_HOME={}",
                pid, home
            ));
        }
        result.push((pid, codex_home));
    }
    filter_entries_by_expected_launch_path("Codex", result, expected_launch)
        .into_iter()
        .filter(|(pid, _)| is_pid_running(*pid))
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn collect_codex_process_tree_entries() -> Result<Vec<CodexProcessTreeEntry>, String> {
    let output = crate::modules::process_timeout::output_with_timeout(
        Command::new("ps").args(["-axww", "-o", "pid=,ppid=,command="]),
        Duration::from_secs(5),
    )
    .map_err(|_| "CODEX_PROCESS_SCAN_FAILED")?;
    if !output.status.success() {
        return Err("CODEX_PROCESS_SCAN_FAILED".into());
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut pid_parts = line.trim().splitn(2, |ch: char| ch.is_whitespace());
            let pid = pid_parts.next()?.trim().parse::<u32>().ok()?;
            let remainder = pid_parts.next()?.trim_start();
            let mut parent_parts = remainder.splitn(2, |ch: char| ch.is_whitespace());
            let parent_pid = parent_parts.next()?.trim().parse::<u32>().ok()?;
            let command_line = parent_parts.next()?.trim().to_string();
            if command_line.is_empty() {
                return None;
            }
            Some(CodexProcessTreeEntry {
                pid,
                parent_pid,
                command_line,
            })
        })
        .collect())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn collect_codex_direct_app_server_pids_for_roots(root_pids: &[u32]) -> Result<Vec<u32>, String> {
    #[cfg(target_os = "macos")]
    let Some(app_root) = resolve_codex_launch_path()
        .ok()
        .and_then(|path| resolve_macos_app_root_from_launch_path(&path))
        .or_else(|| resolve_macos_app_root_from_config("codex"))
    else {
        return Err("CODEX_PROCESS_SCAN_FAILED".into());
    };
    #[cfg(target_os = "macos")]
    let expected_resource_executable = Path::new(&app_root)
        .join("Contents")
        .join("Resources")
        .join("codex")
        .to_string_lossy()
        .to_string();
    #[cfg(target_os = "linux")]
    let Some(expected_resource_executable) = resolve_codex_launch_path().ok().and_then(|path| {
        let resolved = std::fs::canonicalize(&path).unwrap_or(path);
        resolved
            .parent()
            .map(|parent| parent.join("resources").join("codex"))
            .filter(|candidate| candidate.is_file())
            .map(|candidate| candidate.to_string_lossy().to_string())
    }) else {
        return Err("CODEX_PROCESS_SCAN_FAILED".into());
    };
    Ok(select_codex_direct_app_server_descendants(
        &collect_codex_process_tree_entries()?,
        root_pids,
        &expected_resource_executable,
    ))
}

/// 查找指定 Codex profile 对应的官方 direct `app-server` 子进程。
///
/// 官方桌面端负责启动 app-server，Cockpit 无法接管它的 stdio；这里提供只读的
/// 进程归属查询，供认证诊断记录 PID、网络连接和实例关系。
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn collect_codex_app_server_pids_for_profile(profile_dir: &Path) -> Vec<u32> {
    let profile_key = normalize_path_for_compare(&profile_dir.to_string_lossy());
    let default_profile_key = dirs::home_dir()
        .map(|home| home.join(".codex"))
        .map(|path| normalize_path_for_compare(&path.to_string_lossy()));
    let root_pids = collect_codex_process_entries()
        .into_iter()
        .filter_map(|(pid, codex_home)| {
            let matches_profile = codex_home
                .as_deref()
                .map(normalize_path_for_compare)
                .is_some_and(|home| home == profile_key)
                || (codex_home.is_none()
                    && default_profile_key.as_deref() == Some(profile_key.as_str()));
            matches_profile.then_some(pid)
        })
        .collect::<Vec<_>>();
    if root_pids.is_empty() {
        return Vec::new();
    }
    collect_codex_direct_app_server_pids_for_roots(&root_pids).unwrap_or_else(|error| {
        crate::modules::logger::log_warn(&format!(
            "[Codex Diagnostic] app-server scan failed: {error}"
        ));
        Vec::new()
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn collect_codex_app_server_pids_for_profile(_profile_dir: &Path) -> Vec<u32> {
    Vec::new()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn close_captured_codex_direct_app_servers(
    captured_pids: &[u32],
    timeout_secs: u64,
) -> Result<(), String> {
    let remaining = collect_running_pids(captured_pids);
    if remaining.is_empty() {
        return Ok(());
    }
    crate::modules::logger::log_warn(&format!(
        "[Codex Close] direct app-server remained after main process exit; closing captured pids={}",
        summarize_pid_list_for_log(&remaining)
    ));
    let mut close_errors = remaining
        .iter()
        .filter_map(|pid| send_close_signal(*pid))
        .collect::<Vec<_>>();
    if wait_pids_exit(&remaining, timeout_secs.clamp(1, 5)) {
        return Ok(());
    }

    // app-server can keep draining work after SIGTERM. The desktop has already exited,
    // so finish stopping only its captured children before writing the new credentials.
    let remaining = collect_running_pids(&remaining);
    crate::modules::logger::log_warn(&format!(
        "[Codex Close] direct app-server did not exit after SIGTERM; sending SIGKILL to pids={}",
        summarize_pid_list_for_log(&remaining)
    ));
    for pid in &remaining {
        if unsafe { libc::kill(*pid as libc::pid_t, libc::SIGKILL) } != 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) {
                close_errors.push(format!("pid {pid}: SIGKILL failed: {error}"));
            }
        }
    }
    if wait_pids_exit(&remaining, timeout_secs.clamp(1, 5)) {
        crate::modules::logger::log_info(
            "[Codex Close] captured direct app-server processes exited after SIGKILL",
        );
        return Ok(());
    }

    let remaining = collect_running_pids(&remaining);
    if remaining.is_empty() {
        return Ok(());
    }
    let reason = if close_errors.is_empty() {
        "目标进程在等待超时后仍在运行".to_string()
    } else {
        close_errors.join(" | ")
    };
    Err(format!(
        "failed to close Codex direct app-server before auth switch: {}",
        crate::modules::windows_operation::format_error(
            "stop_process",
            "无法关闭实例进程",
            &reason,
            None,
            &remaining,
            true,
            true,
            true,
        )
    ))
}

#[cfg(all(test, target_os = "macos"))]
#[path = "process_codex_app_server_close_tests.rs"]
mod codex_app_server_close_tests;

#[cfg(target_os = "windows")]
fn collect_codex_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    try_collect_codex_process_entries_from_powershell(expected_exe_path).unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn codex_process_probe_script(expected_exe_path: &str) -> String {
    let expected = escape_powershell_single_quoted(expected_exe_path);
    format!(
        r#"$ErrorActionPreference = 'Stop';
$expectedRaw='{expected}';
function Normalize-ExePath([string]$path) {{
  if ([string]::IsNullOrWhiteSpace($path)) {{ return $null }}
  $value = $path.Trim().Trim('"')
  $value = [Environment]::ExpandEnvironmentVariables($value)
  if ($value.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = '\\' + $value.Substring(8)
  }} elseif ($value.StartsWith('\\?\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = $value.Substring(4)
  }}
  $value = $value -replace '/', '\'
  try {{ $value = [System.IO.Path]::GetFullPath($value) }} catch {{}}
  if ($value.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = '\\' + $value.Substring(8)
  }} elseif ($value.StartsWith('\\?\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = $value.Substring(4)
  }}
  return $value.ToLowerInvariant()
}}
function Get-ExePathFromCmdLine([string]$cmdline) {{
  if ([string]::IsNullOrWhiteSpace($cmdline)) {{ return $null }}
  $value = $cmdline.Trim()
  if ($value.StartsWith('"')) {{
    $end = $value.IndexOf('"', 1)
    if ($end -gt 1) {{ return $value.Substring(1, $end - 1) }}
  }}
  $exeMatch = [regex]::Match($value, '^[^""]+?\.exe', [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
  if ($exeMatch.Success) {{ return $exeMatch.Value.Trim() }}
  $space = $value.IndexOf(' ')
  if ($space -gt 0) {{ return $value.Substring(0, $space) }}
  return $value
}}
$expected = Normalize-ExePath $expectedRaw
if ([string]::IsNullOrWhiteSpace($expected)) {{ throw 'Invalid Codex executable path' }}
function Get-WindowsAppsFamily([string]$path) {{
  if (-not $path) {{ return $null }}
  $lower = $path.ToLowerInvariant()
  $marker = '\windowsapps\'
  $at = $lower.IndexOf($marker)
  if ($at -lt 0) {{ return $null }}
  $after = $lower.Substring($at + $marker.Length)
  $packageDir = ($after -split '\\')[0]
  $family = ($packageDir -split '_')[0]
  if ([string]::IsNullOrWhiteSpace($family)) {{ return $null }}
  return $family
}}
function Test-CodexExeMatch([string]$exe, [string]$expected) {{
  if (-not $exe -or -not $expected) {{ return $false }}
  if ($exe -eq $expected) {{ return $true }}
  $exeFamily = Get-WindowsAppsFamily $exe
  $expectedFamily = Get-WindowsAppsFamily $expected
  if (-not $exeFamily -or -not $expectedFamily) {{ return $false }}
  if ($exeFamily -ne $expectedFamily) {{ return $false }}
  $exeFile = Split-Path -Leaf $exe
  $expectedFile = Split-Path -Leaf $expected
  if (-not $exeFile) {{ return $false }}
  return ($exeFile.ToLowerInvariant() -eq $expectedFile.ToLowerInvariant())
}}
$rows = foreach ($process in (Get-CimInstance Win32_Process -Filter "Name='ChatGPT.exe'")) {{
  $path = $process.ExecutablePath
  if (-not $path) {{ $path = Get-ExePathFromCmdLine $process.CommandLine }}
  if (-not $path -or $path -notmatch '^(?:[a-z]:[\\/]|[\\/]{{2}})') {{
    $reason = 'Could not identify a potential Codex process'
  }} else {{
    $exe = Normalize-ExePath $path
    if (-not (Test-CodexExeMatch $exe $expected)) {{ continue }}
    if (-not [string]::IsNullOrWhiteSpace($process.CommandLine)) {{
      "$($process.ProcessId)|$($process.ParentProcessId)|$($process.CommandLine)"
      continue
    }}
    $reason = 'Could not read the command line of a Codex process'
  }}
  # CIM may capture a process as it exits, after its identity becomes unreadable.
  # A failed query or a process still present remains an incomplete probe.
  if (Get-CimInstance Win32_Process -Filter "ProcessId=$($process.ProcessId)") {{
    if ($reason -eq 'Could not identify a potential Codex process' -and (Get-WindowsAppsFamily $expected)) {{
      "unidentified|$($process.ProcessId)"
      continue
    }}
    throw $reason
  }}
}}
$bytes = [System.Text.Encoding]::UTF8.GetBytes(($rows -join "`n"))
[Console]::OpenStandardOutput().Write($bytes, 0, $bytes.Length)"#
    )
}

#[cfg(target_os = "windows")]
fn try_collect_codex_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Result<Vec<(u32, Option<String>)>, String> {
    let mut entries: Vec<(u32, Option<String>)> = Vec::new();
    let script = codex_process_probe_script(expected_exe_path);
    let output = match powershell_output_with_timeout(
        &["-NoProfile", "-Command", &script],
        WINDOWS_PROCESS_PROBE_TIMEOUT,
    ) {
        Ok(value) => value,
        Err(err) => {
            let reason = if err.kind() == std::io::ErrorKind::TimedOut {
                "PowerShell 进程探测超时（5 秒）".to_string()
            } else {
                format!("无法运行 PowerShell 进程探测: {err}")
            };
            crate::modules::logger::log_warn(&format!("[Codex Probe] {reason}"));
            return Err(reason);
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        crate::modules::logger::log_warn(&format!(
            "[Codex Probe] PowerShell 进程探测返回非 0 状态: {}, stderr={}",
            output.status,
            stderr.trim()
        ));
        return Err(format!("PowerShell 无法读取 Windows 进程列表（{}）", output.status));
    }

    let stdout = std::str::from_utf8(&output.stdout)
        .map_err(|error| format!("Windows 进程探测输出编码错误: {error}"))?;
    let mut main_entries: Vec<(u32, Option<String>)> = Vec::new();
    let mut child_user_data_by_parent: HashMap<u32, String> = HashMap::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(pid) = line.strip_prefix("unidentified|") {
            let pid = pid.parse::<u32>().map_err(|_| "Windows 进程探测返回不完整的记录")?;
            if windows_pid_is_other_packaged_app(pid, expected_exe_path) {
                continue;
            }
            return Err("Windows 进程探测返回不完整的记录".into());
        }
        let mut parts = line.splitn(3, '|');
        let pid = parts.next().and_then(|part| part.trim().parse::<u32>().ok());
        let parent_pid = parts.next().and_then(|part| part.trim().parse::<u32>().ok());
        let cmdline = parts.next().map(str::trim);
        let (Some(pid), Some(parent_pid), Some(cmdline)) = (pid, parent_pid, cmdline) else {
            return Err("Windows 进程探测返回不完整的记录".into());
        };
        let tokens = split_command_tokens(cmdline);
        if tokens.is_empty() {
            return Err("Windows 进程探测返回空命令行".into());
        }
        let dir = extract_user_data_dir_from_command_line(cmdline);
        if is_windows_codex_helper(expected_exe_path, tokens.iter().skip(1).map(String::as_str)) {
            if let Some(dir) = dir {
                child_user_data_by_parent.entry(parent_pid).or_insert(dir);
            }
            continue;
        }
        main_entries.push((pid, dir));
    }

    for (pid, dir) in main_entries {
        let resolved_dir = dir.or_else(|| child_user_data_by_parent.get(&pid).cloned());
        entries.push((pid, resolved_dir));
    }

    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    Ok(entries)
}

/// 把 Windows 路径统一成小写反斜杠形式，便于跨写法比较（`/` 与 `\` 都接受）。
#[cfg(any(test, target_os = "windows"))]
fn normalized_windows_exe_text(path: &str) -> String {
    path.trim().replace('/', "\\").to_ascii_lowercase()
}

/// 从商店包路径里取出包族名（`\WindowsApps\` 之后、`_版本` 之前的部分）。
///
/// `C:\Program Files\WindowsApps\OpenAI.Codex_26.908.4834.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe`
/// 会得到 `openai.codex`；非商店路径返回 `None`。
#[cfg(any(test, target_os = "windows"))]
fn windowsapps_package_family(path: &str) -> Option<String> {
    let lower = normalized_windows_exe_text(path);
    let after = lower.split(r"\windowsapps\").nth(1)?;
    let package_dir = after.split('\\').next()?;
    let family = package_dir.split('_').next()?.trim();
    if family.is_empty() {
        return None;
    }
    Some(family.to_string())
}

#[cfg(any(test, target_os = "windows"))]
fn is_other_windows_package(expected_exe: &str, observed_family: &str) -> bool {
    let Some(expected) = windowsapps_package_family(expected_exe) else {
        return false;
    };
    observed_family
        .rsplit_once('_')
        .is_some_and(|(name, publisher)| {
            !name.is_empty() && !publisher.is_empty() && !name.eq_ignore_ascii_case(&expected)
        })
}

#[cfg(target_os = "windows")]
fn windows_pid_is_other_packaged_app(pid: u32, expected_exe: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    if windowsapps_package_family(expected_exe).is_none() {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let family = read_windows_process_package_family(handle, pid);
        let _ = CloseHandle(handle);
        family.is_ok_and(|family| is_other_windows_package(expected_exe, &family))
    }
}

/// 判断进程实际可执行路径是否匹配期望的 Codex 启动路径。
///
/// 商店版 Codex 更新后会换新的包目录，客户端也可能自行从新目录重启，此时「配置路径」
/// 与「实际进程路径」只是同一个包的不同版本目录。若仍按全路径严格比对，会出现
/// 「客户端明明起来了，Cockpit 却说没启动 / 已关闭」的误判（真实 PID 拿不到时会回退到
/// spawn 出来的壳进程），官方登录流程更会因此直接判定登录失败。
///
/// 因此商店包路径额外放宽为：**同一个包族 + 同一个可执行文件名**。非商店路径仍要求完全一致。
#[cfg(any(test, target_os = "windows"))]
fn is_matching_codex_windows_exe(actual: &str, expected: &str) -> bool {
    if actual.is_empty() || expected.is_empty() {
        return false;
    }
    let actual = normalized_windows_exe_text(actual);
    let expected = normalized_windows_exe_text(expected);
    if actual == expected {
        return true;
    }
    let actual_family = windowsapps_package_family(&actual);
    let expected_family = windowsapps_package_family(&expected);
    let (Some(actual_family), Some(expected_family)) = (actual_family, expected_family) else {
        return false;
    };
    if actual_family != expected_family {
        return false;
    }
    let actual_file = actual.rsplit('\\').next().unwrap_or(actual.as_str());
    let expected_file = expected.rsplit('\\').next().unwrap_or(expected.as_str());
    !actual_file.is_empty() && actual_file == expected_file
}

#[cfg(target_os = "windows")]
fn collect_codex_process_entries_from_sysinfo_fallback(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    collect_codex_process_snapshot_from_sysinfo(expected_exe_path).0
}

/// The native snapshot is authoritative only when all possible Codex processes
/// have readable identities. Missing command lines must never turn a managed
/// instance into a default instance or make a running client look stopped.
#[cfg(target_os = "windows")]
fn collect_codex_process_snapshot_from_sysinfo(
    expected_exe_path: &str,
) -> (Vec<(u32, Option<String>)>, bool) {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return (Vec::new(), false);
    }

    let mut complete = true;
    let mut entries: Vec<(u32, Option<String>)> = Vec::new();
    let mut system = System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );
    let current_pid = std::process::id();
    let mut main_entries: Vec<(u32, Option<String>)> = Vec::new();
    let mut child_user_data_by_parent: HashMap<u32, String> = HashMap::new();
    for (pid, process) in system.processes() {
        let pid_u32 = pid.as_u32();
        if pid_u32 == current_pid {
            continue;
        }

        let name = process.name().to_string_lossy().to_lowercase();
        let exe_path = process
            .exe()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_lowercase();
        if name != "chatgpt.exe" && !exe_path.ends_with("\\chatgpt.exe") {
            continue;
        }
        let (resolved_exe, _) = resolve_windows_process_exe_for_match(process);
        let resolved_exe = resolved_exe.unwrap_or_default();
        if resolved_exe.is_empty() {
            complete &= windows_pid_is_other_packaged_app(pid_u32, &expected);
            continue;
        }
        if !is_matching_codex_windows_exe(&resolved_exe, &expected) {
            continue;
        }

        let args = process.cmd();
        if args.is_empty() {
            complete = false;
            continue;
        }
        let dir = extract_user_data_dir(args);
        if is_windows_codex_helper(&resolved_exe, args.iter().skip(1).filter_map(|arg| arg.to_str())) {
            if let (Some(parent_pid), Some(dir)) = (process.parent(), dir) {
                child_user_data_by_parent
                    .entry(parent_pid.as_u32())
                    .or_insert(dir);
            }
            continue;
        }

        main_entries.push((pid_u32, dir));
    }

    for (pid, dir) in main_entries {
        let resolved_dir = dir.or_else(|| child_user_data_by_parent.get(&pid).cloned());
        entries.push((pid, resolved_dir));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    (entries, complete)
}

#[cfg(target_os = "windows")]
fn collect_codex_main_process_entries_from_sysinfo_fast(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let expected = normalize_path_for_compare(expected_exe_path);
    if expected.is_empty() {
        return Vec::new();
    }

    let mut entries = Vec::new();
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

        let name = process.name().to_string_lossy().to_ascii_lowercase();
        if name != "chatgpt.exe" {
            continue;
        }
        let (resolved_exe, _) = resolve_windows_process_exe_for_match(process);
        let resolved_exe = resolved_exe.unwrap_or_default();
        if !is_matching_codex_windows_exe(&resolved_exe, &expected) {
            continue;
        }

        let args = process.cmd();
        if args.is_empty()
            || is_windows_codex_helper(&resolved_exe, args.iter().skip(1).filter_map(|arg| arg.to_str()))
        {
            continue;
        }

        entries.push((pid_u32, extract_user_data_dir(process.cmd())));
    }
    entries.sort_by_key(|(pid, _)| *pid);
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

#[cfg(target_os = "windows")]
fn codex_process_started_at_or_after(pid: u32, min_epoch_secs: u64) -> Option<bool> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    let process = system.process(Pid::from(pid as usize))?;
    Some(process.start_time() >= min_epoch_secs)
}

#[cfg(any(test, target_os = "windows"))]
fn merge_codex_process_entries(
    primary: Vec<(u32, Option<String>)>,
    fallback: Vec<(u32, Option<String>)>,
) -> Vec<(u32, Option<String>)> {
    let mut by_pid: HashMap<u32, Option<String>> = HashMap::new();
    for (pid, dir) in primary.into_iter().chain(fallback) {
        match by_pid.get_mut(&pid) {
            Some(existing) => {
                if existing.is_none() && dir.is_some() {
                    *existing = dir;
                }
            }
            None => {
                by_pid.insert(pid, dir);
            }
        }
    }
    let mut entries = by_pid.into_iter().collect::<Vec<_>>();
    entries.sort_by_key(|(pid, _)| *pid);
    entries
}

#[cfg(any(test, target_os = "windows"))]
fn complete_native_codex_entries_or_probe(
    native_entries: Vec<(u32, Option<String>)>,
    complete: bool,
    probe: impl FnOnce() -> Vec<(u32, Option<String>)>,
) -> Vec<(u32, Option<String>)> {
    if complete {
        native_entries
    } else {
        merge_codex_process_entries(probe(), native_entries)
    }
}

#[cfg(target_os = "windows")]
fn collect_codex_process_entries_complete() -> Vec<(u32, Option<String>)> {
    try_collect_codex_process_entries_complete().unwrap_or_else(|err| {
        crate::modules::logger::log_warn(&format!("[Codex Probe] 完整 PID 匹配失败: {}", err));
        Vec::new()
    })
}

#[cfg(any(test, target_os = "windows"))]
fn fresh_codex_entries_or_probe(
    native_entries: Vec<(u32, Option<String>)>,
    complete: bool,
    probe: impl FnOnce() -> Result<Vec<(u32, Option<String>)>, String>,
) -> Result<Vec<(u32, Option<String>)>, String> {
    if complete {
        return Ok(native_entries);
    }
    let entries = probe().map_err(|reason| format!("CODEX_PROCESS_PROBE_FAILED: {reason}"))?;
    Ok(merge_codex_process_entries(entries, native_entries))
}

#[cfg(target_os = "windows")]
fn try_collect_codex_process_entries_complete() -> Result<Vec<(u32, Option<String>)>, String> {
    let launch_path = resolve_codex_launch_path().map_err(|err| {
        crate::modules::logger::log_warn(&format!(
            "[Codex Probe] 启动路径未配置或无效，跳过完整 PID 匹配: {}",
            err
        ));
        err
    })?;
    let expected = launch_path.to_string_lossy().to_string();
    let (native_entries, complete) = collect_codex_process_snapshot_from_sysinfo(&expected);
    // Destructive operations and startup verification always read fresh state.
    fresh_codex_entries_or_probe(native_entries, complete, || {
        try_collect_codex_process_entries_from_powershell(&expected)
    })
}

#[cfg(target_os = "windows")]
pub fn collect_codex_process_entries() -> Vec<(u32, Option<String>)> {
    let launch_path = match resolve_codex_launch_path() {
        Ok(path) => path,
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[Codex Probe] 启动路径未配置或无效，跳过 PID 匹配: {}",
                err
            ));
            return Vec::new();
        }
    };
    let expected = launch_path.to_string_lossy().to_string();
    let (native_entries, complete) = collect_codex_process_snapshot_from_sysinfo(&expected);
    static STATUS_CACHE: std::sync::LazyLock<codex_probe_cache::StatusProbeCache> =
        std::sync::LazyLock::new(codex_probe_cache::StatusProbeCache::default);
    complete_native_codex_entries_or_probe(native_entries, complete, || {
        STATUS_CACHE.get_or_probe(&expected, || {
            try_collect_codex_process_entries_from_powershell(&expected).ok()
        })
    })
}

#[cfg(target_os = "linux")]
fn linux_process_env_value(pid: u32, key: &str) -> Option<String> {
    let bytes = std::fs::read(format!("/proc/{}/environ", pid)).ok()?;
    let prefix = format!("{}=", key);
    bytes.split(|byte| *byte == 0).find_map(|entry| {
        let entry = String::from_utf8_lossy(entry);
        entry
            .strip_prefix(&prefix)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

#[cfg(target_os = "linux")]
pub fn collect_codex_process_entries() -> Vec<(u32, Option<String>)> {
    let expected_launch = resolve_expected_codex_launch_path_for_match();
    if expected_launch.is_none() {
        return Vec::new();
    }

    let mut system = System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let current_pid = std::process::id();
    let mut entries = Vec::new();
    for (pid, process) in system.processes() {
        let pid = pid.as_u32();
        if pid == current_pid {
            continue;
        }
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        let executable = process
            .exe()
            .map(|path| normalize_path_for_compare(&path.to_string_lossy()))
            .unwrap_or_default();
        if name != "chatgpt" && !executable.ends_with("/chatgpt") {
            continue;
        }
        let command_line = process
            .cmd()
            .iter()
            .map(|value| value.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        let lower = command_line.to_ascii_lowercase();
        if is_helper_command_line(&lower) || lower.contains("crashpad_handler") {
            continue;
        }
        entries.push((pid, linux_process_env_value(pid, "CODEX_HOME")));
    }

    filter_entries_by_expected_launch_path("Codex", entries, expected_launch)
        .into_iter()
        .filter(|(pid, _)| is_pid_running(*pid))
        .collect()
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn collect_codex_process_entries() -> Vec<(u32, Option<String>)> {
    Vec::new()
}

/// 判断 Codex 是否在运行（仅 macOS）
#[cfg(target_os = "macos")]
pub fn is_codex_running() -> bool {
    #[cfg(target_os = "macos")]
    {
        !collect_codex_process_entries().is_empty()
    }

    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// 启动 Codex 桌面实例（支持独立 CODEX_HOME、Electron user-data 与附加参数）。
pub fn start_codex_with_args(codex_home: &str, extra_args: &[String]) -> Result<u32, String> {
    start_codex_with_args_and_env(codex_home, extra_args, &[])
}

/// 启动 Codex 桌面实例，并在 `CODEX_HOME` / Electron user-data 之外附加环境变量。
///
/// `extra_env` 用于官方客户端临时登录时的主进程注入（`NODE_OPTIONS=--require=<hook>`），
/// 让官方实例把授权跳转交给我们展示而不是打开浏览器；其余调用方传空数组即可。
pub fn start_codex_with_args_and_env(
    codex_home: &str,
    extra_args: &[String],
    extra_env: &[(String, String)],
) -> Result<u32, String> {
    start_codex_with_args_and_env_and_egress(
        codex_home, extra_args, extra_env, &CodexLaunchProxy::Inherit,
    )
}

/// 启动 Codex 桌面实例，并按账号覆盖全局出口代理。
pub fn start_codex_with_args_and_env_and_egress(
    codex_home: &str,
    extra_args: &[String],
    extra_env: &[(String, String)],
    launch_proxy: &CodexLaunchProxy,
) -> Result<u32, String> {
    #[cfg(target_os = "macos")]
    {
        let app_root = resolve_codex_launch_path()
            .ok()
            .and_then(|p| resolve_macos_app_root_from_launch_path(&p))
            .or_else(|| resolve_macos_app_root_from_config("codex"));
        let app_root = app_root.ok_or_else(|| app_path_missing_error("codex"))?;

        let codex_home_trimmed = codex_home.trim();
        let args = build_codex_app_launch_args(extra_args);

        // 通过 LaunchServices 启动 GUI 应用，避免直接执行 ChatGPT 主程序时
        // 被 macOS 以 Cockpit Tools 为 responsible process，导致偶发长时间停在
        // dyld/AppKit 初始化阶段。当前 macOS 的 `open` 支持 --env，因此
        // CODEX_HOME 与独立 Electron user-data-dir 都可以随启动请求传入。
        if !codex_home_trimmed.is_empty() {
            if resolve_codex_launch_path().is_ok() {
                let app_user_data_dir =
                    crate::modules::codex_instance::get_macos_app_user_data_dir(Path::new(
                        codex_home_trimmed,
                    ))?;
                std::fs::create_dir_all(&app_user_data_dir).map_err(|e| {
                    format!(
                        "创建 Codex macOS 实例运行目录失败 ({}): {}",
                        app_user_data_dir.to_string_lossy(),
                        e
                    )
                })?;

                let app_user_data_dir_string = app_user_data_dir.to_string_lossy().to_string();
                let mut launch_args = args.clone();
                launch_args.push(format!("--user-data-dir={}", app_user_data_dir_string));
                let mut env_pairs: Vec<(String, String)> = vec![
                    ("CODEX_HOME".to_string(), codex_home_trimmed.to_string()),
                    (
                        "CODEX_ELECTRON_USER_DATA_PATH".to_string(),
                        app_user_data_dir_string.clone(),
                    ),
                ];
                env_pairs.extend(extra_env.iter().cloned());
                let env_refs: Vec<(&str, &str)> = env_pairs
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str()))
                    .collect();
                let open_pid = spawn_open_app_with_options_and_env_and_egress(
                    &app_root,
                    &launch_args,
                    true,
                    &env_refs,
                    Some(launch_proxy),
                )
                .map_err(|e| format!("启动 Codex 失败: {}", e))?;
                crate::modules::logger::log_info(&format!(
                    "[Codex Start] macOS managed instance using open -n -a with --env and --user-data-dir; launcher_pid={} codex_home={} electron_user_data={} app_root={}",
                    open_pid,
                    summarize_text_for_process_log(codex_home_trimmed, 96),
                    app_user_data_dir_string,
                    app_root
                ));
                // 轮询获取真实 PID
                let probe_started = Instant::now();
                let timeout = Duration::from_secs(6);
                while probe_started.elapsed() < timeout {
                    if let Some(resolved_pid) = resolve_codex_pid(None, Some(codex_home_trimmed)) {
                        return Ok(resolved_pid);
                    }
                    thread::sleep(Duration::from_millis(200));
                }
                return Err(format!(
                    "Codex 实例启动超时，未找到真实主进程（open launcher pid={}）",
                    open_pid
                ));
            }
            return Err(app_path_missing_error("codex"));
        }

        let open_pid = spawn_open_app_with_options_and_env_and_egress(
            &app_root,
            &args,
            true,
            &[],
            Some(launch_proxy),
        )
        .map_err(|e| format!("启动 Codex 失败: {}", e))?;
        crate::modules::logger::log_info("Codex 启动命令已发送（open -n -a）");
        // 轮询获取真实 PID
        let probe_started = Instant::now();
        let timeout = Duration::from_secs(6);
        while probe_started.elapsed() < timeout {
            if let Some(resolved_pid) = resolve_codex_pid(None, None) {
                return Ok(resolved_pid);
            }
            thread::sleep(Duration::from_millis(200));
        }
        crate::modules::logger::log_warn(&format!(
            "[Codex Start] 启动后 6s 内未匹配到实例 PID，回退 open pid={}",
            open_pid
        ));
        return Ok(open_pid);
    }

    #[cfg(target_os = "windows")]
    {
        let codex_home_trimmed = codex_home.trim();
        if codex_home_trimmed.is_empty() {
            return Err("实例目录为空，无法启动".to_string());
        }

        let resolved_launch_path = resolve_codex_launch_path()?;
        let app_user_data_dir = crate::modules::codex_instance::get_windows_app_user_data_dir(
            Path::new(codex_home_trimmed),
        )?;
        std::fs::create_dir_all(&app_user_data_dir).map_err(|e| {
            format!(
                "创建 Codex Windows 实例运行目录失败 ({}): {}",
                app_user_data_dir.to_string_lossy(),
                e
            )
        })?;
        let mut effective_extra_env: Vec<(String, String)> = extra_env.to_vec();
        effective_extra_env.extend(
            launch_proxy.env_overrides()
                .into_iter()
                .map(|(key, value)| (key.to_string(), value)),
        );

        return launch_windows_codex_managed_instance(
            &resolved_launch_path,
            codex_home_trimmed,
            &app_user_data_dir,
            extra_args,
            &effective_extra_env,
        );
    }

    #[cfg(target_os = "linux")]
    {
        let codex_home_trimmed = codex_home.trim();
        if codex_home_trimmed.is_empty() {
            return Err("实例目录为空，无法启动".to_string());
        }
        let launch_path = resolve_codex_launch_path()?;
        let app_user_data_dir = crate::modules::codex_instance::get_linux_app_user_data_dir(
            Path::new(codex_home_trimmed),
        )?;
        std::fs::create_dir_all(&app_user_data_dir).map_err(|error| {
            format!(
                "创建 Codex Linux 实例运行目录失败 ({}): {}",
                app_user_data_dir.display(),
                error
            )
        })?;

        let mut command = Command::new(&launch_path);
        if !matches!(launch_proxy, CodexLaunchProxy::Direct) {
            apply_effective_proxy_env_to_command(&mut command, launch_proxy);
        }
        sanitize_linux_gui_launch_env(&mut command);
        command
            .env("CODEX_HOME", codex_home_trimmed)
            .env("CODEX_ELECTRON_USER_DATA_PATH", &app_user_data_dir)
            .arg(format!("--user-data-dir={}", app_user_data_dir.display()));
        for (key, value) in extra_env {
            command.env(key, value);
        }
        if matches!(launch_proxy, CodexLaunchProxy::Direct) {
            apply_effective_proxy_env_to_command(&mut command, launch_proxy);
        }
        for arg in build_codex_app_launch_args(extra_args) {
            command.arg(arg);
        }
        if should_detach_child() {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        let spawned_pid = spawn_detached_unix(&mut command)
            .map_err(|error| format!("启动 Codex 失败: {}", error))?;
        crate::modules::logger::log_info(&format!(
            "[Codex Start] Linux managed desktop instance launched: launch_path={} codex_home={} electron_user_data={} pid={}",
            launch_path.display(),
            summarize_text_for_process_log(codex_home_trimmed, 96),
            app_user_data_dir.display(),
            spawned_pid
        ));

        let probe_started = Instant::now();
        while probe_started.elapsed() < Duration::from_secs(10) {
            if let Some(pid) = resolve_codex_pid(None, Some(codex_home_trimmed)) {
                return Ok(pid);
            }
            thread::sleep(Duration::from_millis(200));
        }
        if is_pid_running(spawned_pid) {
            crate::modules::logger::log_warn(&format!(
                "[Codex Start] Linux 实例启动后未读取到 CODEX_HOME，回退 spawn pid={}",
                spawned_pid
            ));
            return Ok(spawned_pid);
        }
        return Err("Codex Linux 实例启动超时，未找到真实主进程".to_string());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (codex_home, extra_args, extra_env, launch_proxy);
        Err("当前系统不支持 Codex 应用多开".to_string())
    }
}

/// 组装 Windows 下直启 Codex 实例的命令（独立 CODEX_HOME + Electron user-data-dir）。
#[cfg(target_os = "windows")]
fn build_windows_codex_instance_command(
    launch_path: &Path,
    codex_home: &str,
    app_user_data_dir: &Path,
    extra_args: &[String],
    extra_env: &[(String, String)],
) -> Command {
    use std::os::windows::process::CommandExt;

    let mut cmd = Command::new(launch_path);
    apply_managed_proxy_env_to_command(&mut cmd);
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    cmd.env_remove("CODEX_CLI_PATH");
    cmd.env("CODEX_HOME", codex_home);
    cmd.env("CODEX_ELECTRON_USER_DATA_PATH", app_user_data_dir);
    if should_detach_child() {
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    for arg in build_codex_windows_profile_args(extra_args, Some(app_user_data_dir)) {
        cmd.arg(arg);
    }
    cmd
}
