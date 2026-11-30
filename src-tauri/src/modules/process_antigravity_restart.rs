use super::*;
use crate::modules::antigravity_shared_switch::SwitchTarget;

const PORT: &str = "remote-debugging-port";
const ADDRESS: &str = "remote-debugging-address";
const PIPE: &str = "remote-debugging-pipe";

pub(crate) fn has_antigravity_debug_switch(args: &[String]) -> bool {
    chromium_switches(args)
        .iter()
        .filter_map(|arg| parse_chromium_switch(arg))
        .any(|(name, _)| {
            [PORT, ADDRESS, PIPE]
                .iter()
                .any(|flag| chromium_switch_eq(name, flag))
        })
}

#[derive(PartialEq, Debug)]
pub(crate) struct SafeDebugArgs {
    pub(crate) port: u16,
    pub(crate) address: Option<String>,
}

impl SafeDebugArgs {
    pub(crate) fn parse(args: &[String]) -> Option<Self> {
        let mut port = None;
        let mut address = None;
        for arg in chromium_switches(args) {
            let Some((name, value)) = parse_chromium_switch(arg) else {
                continue;
            };
            if chromium_switch_eq(name, PIPE) {
                return None;
            }
            if chromium_switch_eq(name, PORT) {
                // Chromium native command-line switches bind values with `=`.
                // Never treat a following positional token as an active CDP port.
                let value = value?;
                if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let parsed = value.parse::<u16>().ok()?;
                if port.replace(parsed).is_some_and(|old| old != parsed) {
                    return None;
                }
            } else if chromium_switch_eq(name, ADDRESS) {
                let value = value?;
                if !matches!(value, "127.0.0.1" | "localhost" | "::1" | "[::1]")
                    || address.replace(value).is_some_and(|old| old != value)
                {
                    return None;
                }
            }
        }
        Some(Self {
            port: port?,
            address: address.map(str::to_owned),
        })
    }

    fn into_args(self) -> Vec<String> {
        let mut args = vec![format!("--{PORT}={}", self.port)];
        if let Some(address) = self.address {
            args.push(format!("--{ADDRESS}={address}"));
        }
        args
    }
}

#[cfg(test)]
pub(crate) fn merge_preserved_debug_args(extra: &[String], preserved: &[String]) -> Vec<String> {
    let mut args = extra.to_vec();
    if !preserved.is_empty() && !has_antigravity_debug_switch(extra) {
        let end = chromium_switches(extra).len();
        args.splice(end..end, preserved.iter().cloned());
    }
    args
}

fn normalize_profile_path_for_compare(raw: &str) -> String {
    let normalized = normalize_path_for_compare(raw);
    let trimmed = normalized.trim_end_matches(std::path::is_separator);
    if trimmed.is_empty() {
        normalized
    } else {
        trimmed.to_owned()
    }
}

fn normalize_os_path_exact_inner(raw: &str, posix_exact: bool) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if posix_exact {
        // On POSIX, leading/trailing spaces are real filename characters and must
        // never be trimmed into a different executable or profile directory.
        let resolved = std::fs::canonicalize(raw)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| raw.to_owned());
        let trimmed = resolved.trim_end_matches('/');
        Some(if trimmed.is_empty() {
            resolved
        } else {
            trimmed.to_owned()
        })
    } else {
        let normalized = normalize_profile_path_for_compare(raw);
        (!normalized.is_empty()).then_some(normalized)
    }
}

pub(crate) fn normalize_profile_key_exact(raw: &str) -> Option<String> {
    normalize_os_path_exact_inner(raw, cfg!(not(target_os = "windows")))
}

fn normalize_os_path_exact(raw: &str) -> Option<String> {
    normalize_os_path_exact_inner(raw, cfg!(not(target_os = "windows")))
}

pub(crate) enum ExtraUserDataDir<'a> {
    None,
    Absolute(&'a str),
    Unresolvable,
}

pub(crate) fn last_extra_user_data_dir(args: &[String]) -> ExtraUserDataDir<'_> {
    let mut result = ExtraUserDataDir::None;
    let mut iter = chromium_switches(args).iter().peekable();
    while let Some(arg) = iter.next() {
        let Some((name, value)) = parse_chromium_switch(arg) else {
            continue;
        };
        if chromium_switch_eq(name, "user-data-dir") {
            let dir = match value {
                Some(value) => Some(value),
                None => iter
                    .peek()
                    .is_some_and(|next| parse_chromium_switch(next).is_none())
                    .then(|| iter.next().map(String::as_str))
                    .flatten(),
            };
            result = match dir {
                Some(dir) if !dir.is_empty() && Path::new(dir).is_absolute() => {
                    ExtraUserDataDir::Absolute(dir)
                }
                _ => ExtraUserDataDir::Unresolvable,
            };
        }
    }
    result
}

pub(crate) fn antigravity_launch_profile_overrides_extra(
    target: SwitchTarget,
    profile: &str,
    managed_macos_desktop: bool,
) -> bool {
    !profile.trim().is_empty()
        && target == SwitchTarget::Desktop
        && (cfg!(target_os = "windows") || managed_macos_desktop)
}

fn launch_profile_matches_snapshot_source(
    source_profile: &str,
    default: Option<&str>,
    extra: &[String],
    profile_overrides_extra: bool,
) -> bool {
    if profile_overrides_extra && !source_profile.trim().is_empty() {
        return true;
    }
    match last_extra_user_data_dir(extra) {
        ExtraUserDataDir::None => true,
        ExtraUserDataDir::Unresolvable => false,
        ExtraUserDataDir::Absolute(override_dir) => {
            let Some(expected) = restart_profile_dir(source_profile, default) else {
                return false;
            };
            let Some(actual) = normalize_os_path_exact(override_dir) else {
                return false;
            };
            let Some(expected) = normalize_os_path_exact(&expected) else {
                return false;
            };
            actual == expected
        }
    }
}

pub(crate) fn merge_preserved_debug_args_for_launch(
    target: SwitchTarget,
    profile: &str,
    extra: &[String],
    preserved: &[String],
    managed_macos_desktop: bool,
) -> Vec<String> {
    let mut args = extra.to_vec();
    if preserved.is_empty() || has_antigravity_debug_switch(extra) {
        return args;
    }
    let profile_overrides_extra =
        antigravity_launch_profile_overrides_extra(target, profile, managed_macos_desktop);
    if !launch_profile_matches_snapshot_source(
        profile,
        default_profile(target).as_deref(),
        extra,
        profile_overrides_extra,
    ) {
        return args;
    }
    let end = chromium_switches(extra).len();
    args.splice(end..end, preserved.iter().cloned());
    args
}

fn extract_main_profile_from_argv(args: &[String]) -> Option<Option<String>> {
    let mut directory: Option<String> = None;
    let mut iter = chromium_switches(args).iter();
    while let Some(arg) = iter.next() {
        let Some((name, value)) = parse_chromium_switch(arg) else {
            continue;
        };
        if [
            "type",
            "utility-sub-type",
            "node-ipc",
            "crashpad-handler",
            "clientProcessId",
            "ms-enable-electron-run-as-node",
        ]
        .iter()
        .any(|flag| chromium_switch_eq(name, flag))
        {
            return None;
        }
        if chromium_switch_eq(name, "user-data-dir") {
            let Some(value) = value.or_else(|| iter.next().map(String::as_str)) else {
                return None;
            };
            if !Path::new(value).is_absolute() {
                return None;
            }
            let Some(normalized) = normalize_os_path_exact(value) else {
                return None;
            };
            if let Some(previous) = directory.as_deref() {
                if previous != normalized {
                    return None;
                }
            } else {
                directory = Some(normalized);
            }
        }
    }
    Some(directory)
}

fn main_profile_matches(args: &[String], profile: &str, default: bool) -> bool {
    let expected = normalize_os_path_exact(profile).unwrap_or_default();
    let Some(directory) = extract_main_profile_from_argv(args) else {
        return false;
    };
    directory.map_or(default, |dir| !expected.is_empty() && dir == expected)
}

fn default_profile(target: SwitchTarget) -> Option<String> {
    match target {
        SwitchTarget::Desktop => {
            crate::modules::antigravity_legacy_instance::get_default_user_data_dir()
                .ok()
                .and_then(|dir| normalize_os_path_exact(&dir.to_string_lossy()))
        }
        SwitchTarget::Ide => crate::modules::instance::get_default_user_data_dir()
            .ok()
            .and_then(|dir| normalize_os_path_exact(&dir.to_string_lossy())),
        SwitchTarget::Cli => None,
    }
}

fn restart_profile_dir(profile: &str, default: Option<&str>) -> Option<String> {
    if profile.trim().is_empty() {
        default.map(str::to_owned)
    } else {
        Some(profile.to_owned())
    }
}

fn restart_profile_match(
    profile: &str,
    default: Option<String>,
    _strict: bool,
) -> Option<(String, bool)> {
    let default_exact = default.as_deref().and_then(normalize_os_path_exact);
    let directory = restart_profile_dir(profile, default_exact.as_deref())?;
    let target = normalize_os_path_exact(&directory)?;
    let allow_none_for_target = default_exact.as_deref() == Some(target.as_str());
    Some((target, allow_none_for_target))
}

#[cfg(any(target_os = "linux", test))]
fn io_error_means_process_exited(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::NotFound {
        return true;
    }
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::ESRCH) {
        return true;
    }
    false
}

#[cfg(any(target_os = "linux", test))]
fn linux_comm_prefix_matches(comm: &str, file_name: &str) -> bool {
    let prefix_len = file_name.len().min(15);
    comm.as_bytes()
        .eq_ignore_ascii_case(&file_name.as_bytes()[..prefix_len])
}

#[cfg(any(target_os = "linux", test))]
fn linux_comm_can_match(comm: &str, expected: &str) -> bool {
    let comm = comm.trim();
    if comm.is_empty() {
        return false;
    }
    if linux_external_runtime(comm) {
        return true;
    }
    let expected_path = Path::new(expected);
    let matches_path = |path: &Path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| linux_comm_prefix_matches(comm, name))
    };
    if matches_path(expected_path) {
        return true;
    }
    expected_path
        .canonicalize()
        .ok()
        .is_some_and(|resolved| matches_path(&resolved))
}

#[cfg(any(target_os = "linux", test))]
fn linux_status_matches_owner_and_target(status: &str, owner_uid: u32, expected: &str) -> bool {
    let mut owner_matches = false;
    let mut comm: Option<&str> = None;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut uids = rest
                .split_whitespace()
                .filter_map(|v| v.parse::<u32>().ok());
            let real = uids.next();
            let effective = uids.next();
            owner_matches = real == Some(owner_uid) || effective == Some(owner_uid);
        } else if let Some(rest) = line.strip_prefix("Name:") {
            comm = Some(rest.trim());
        }
    }
    owner_matches && comm.is_some_and(|name| linux_comm_can_match(name, expected))
}

#[cfg(any(target_os = "linux", test))]
fn linux_unreadable_exe_is_candidate(
    exe_error: &std::io::Error,
    status: Result<&str, &std::io::Error>,
    dir_uid: Option<u32>,
    owner_uid: u32,
    expected: &str,
) -> bool {
    if io_error_means_process_exited(exe_error) {
        return false;
    }
    match status {
        Ok(text) => linux_status_matches_owner_and_target(text, owner_uid, expected),
        Err(error) if io_error_means_process_exited(error) => false,
        Err(_) => dir_uid == Some(owner_uid),
    }
}

#[cfg(target_os = "linux")]
fn linux_restart_candidate_pids(proc_root: &Path, expected: &str) -> Option<Vec<u32>> {
    use std::os::unix::fs::MetadataExt;
    let owner_uid = unsafe { libc::geteuid() };
    let current_pid = std::process::id();
    // Only the top-level numeric directories are visible in readdir. Worker
    // TIDs are listed under each process's task directory.
    Some(
        std::fs::read_dir(proc_root)
            .ok()?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?;
                if !name.bytes().all(|byte| byte.is_ascii_digit())
                    || !entry.file_type().ok()?.is_dir()
                {
                    return None;
                }
                let pid: u32 = name.parse().ok()?;
                if pid == current_pid {
                    return None;
                }
                let proc_dir = entry.path();
                match std::fs::read_link(proc_dir.join("exe")) {
                    Ok(exe) => {
                        let exe = normalize_os_path_exact(exe.to_str()?)?;
                        restart_executable_can_match(expected, &exe).then_some(pid)
                    }
                    Err(exe_error) => {
                        let status = std::fs::read_to_string(proc_dir.join("status"));
                        let dir_uid = std::fs::metadata(&proc_dir).ok().map(|meta| meta.uid());
                        linux_unreadable_exe_is_candidate(
                            &exe_error,
                            status.as_deref(),
                            dir_uid,
                            owner_uid,
                            expected,
                        )
                        .then_some(pid)
                    }
                }
            })
            .collect(),
    )
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_owned_candidates(lines: &str, owner: u32) -> Vec<(u32, String)> {
    lines
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start();
            let (uid_str, rest) = rest.split_once(char::is_whitespace)?;
            if uid_str.parse::<u32>().ok()? != owner {
                return None;
            }
            let rest = rest.trim_start();
            let (pid_str, comm) = match rest.split_once(char::is_whitespace) {
                Some((pid_str, comm)) => (pid_str, comm.trim()),
                None => (rest, ""),
            };
            let pid = pid_str.parse::<u32>().ok()?;
            Some((pid, comm.to_owned()))
        })
        .collect()
}

#[cfg(any(target_os = "macos", test))]
fn macos_unreadable_exe_is_candidate(comm: &str, expected: &str) -> bool {
    let comm = comm.trim();
    if comm.is_empty() {
        return true;
    }
    if normalize_os_path_exact_inner(comm, true).as_deref() == Some(expected) {
        return true;
    }
    let expected_name = Path::new(expected)
        .file_name()
        .and_then(|name| name.to_str());
    let comm_name = Path::new(comm).file_name().and_then(|name| name.to_str());
    expected_name
        .zip(comm_name)
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

#[cfg(target_os = "macos")]
fn macos_restart_candidate_pids(expected: &str) -> Option<Vec<u32>> {
    // Filter by current UID before proc_pidpath or sysinfo KERN_PROCARGS2 so
    // another login session's process never enters the unreadable fail-closed path,
    // while retaining same-user target candidates whose proc_pidpath fails.
    let output = Command::new("ps")
        .args(["-axww", "-o", "uid=,pid=,comm="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let owner = unsafe { libc::geteuid() };
    let current_pid = std::process::id();
    let stdout = String::from_utf8_lossy(&output.stdout);
    Some(
        parse_macos_owned_candidates(&stdout, owner)
            .into_iter()
            .filter_map(|(pid, comm)| {
                if pid == current_pid {
                    return None;
                }
                match macos_process_executable(pid)
                    .as_deref()
                    .and_then(normalize_os_path_exact)
                {
                    Some(exe) => (exe == expected).then_some(pid),
                    None => macos_unreadable_exe_is_candidate(&comm, expected).then_some(pid),
                }
            })
            .collect(),
    )
}

#[cfg(target_os = "windows")]
fn windows_candidate_exe_or_name_matches(
    expected: &str,
    exe: Option<&str>,
    name: &str,
    same_owner: Option<bool>,
) -> bool {
    if same_owner == Some(false) {
        return false;
    }
    if let Some(exe) = exe.filter(|exe| !exe.trim().is_empty()) {
        let normalized = normalize_path_for_compare(exe);
        return restart_executable_can_match(expected, &normalized);
    }
    let name = name.trim();
    if name.is_empty() {
        return true;
    }
    Path::new(expected)
        .file_name()
        .and_then(|expected_name| expected_name.to_str())
        .is_some_and(|expected_name| expected_name.eq_ignore_ascii_case(name))
}

#[cfg(target_os = "windows")]
fn windows_restart_candidate_pids(expected: &str) -> Option<Vec<u32>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let current = sysinfo::get_current_pid().ok()?;
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_user(UpdateKind::OnlyIfNotSet),
    );
    let owner = system.process(current)?.user_id()?;
    Some(
        system
            .processes()
            .iter()
            .filter_map(|(pid, process)| {
                if *pid == current || !restart_process_is_alive(process) {
                    return None;
                }
                let same_owner = process.user_id().map(|uid| uid == owner);
                let exe = process.exe().and_then(Path::to_str);
                let name = process.name().to_string_lossy();
                windows_candidate_exe_or_name_matches(expected, exe, &name, same_owner)
                    .then_some(pid.as_u32())
            })
            .collect(),
    )
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DesktopPortOwnerProbe {
    Found { pid: u32, start_time: Option<u64> },
    ConfirmedAbsent,
    Indeterminate,
}

#[derive(Debug, PartialEq, Eq)]
enum RestartMainProbe {
    Unique(AntigravityRestartTarget, Vec<String>),
    None,
    Indeterminate,
}

/// Limit native argv reads to plausible client processes.
fn probe_restart_main(
    target: SwitchTarget,
    profile: &str,
    closing_pid: Option<u32>,
) -> RestartMainProbe {
    let Some(expected) = (match target {
        SwitchTarget::Desktop => resolve_expected_antigravity_legacy_launch_path_for_match(),
        SwitchTarget::Ide => resolve_expected_antigravity_launch_path_for_match(),
        SwitchTarget::Cli => return RestartMainProbe::None,
    }) else {
        return RestartMainProbe::Indeterminate;
    };
    let Some((dir, default)) = restart_profile_match(
        profile,
        default_profile(target),
        strict_process_detect_enabled(),
    ) else {
        return RestartMainProbe::Indeterminate;
    };
    #[cfg(target_os = "linux")]
    let pids = match linux_restart_candidate_pids(Path::new("/proc"), &expected) {
        Some(pids) => pids,
        None => return RestartMainProbe::Indeterminate,
    };
    #[cfg(target_os = "macos")]
    let pids = match macos_restart_candidate_pids(&expected) {
        Some(pids) => pids,
        None => return RestartMainProbe::Indeterminate,
    };
    #[cfg(target_os = "windows")]
    let pids = match windows_restart_candidate_pids(&expected) {
        Some(pids) => pids,
        None => return RestartMainProbe::Indeterminate,
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    return RestartMainProbe::Indeterminate;
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    unique_profile_main_probe(pids, &expected, &dir, default, closing_pid)
}

fn find_restart_main(
    target: SwitchTarget,
    profile: &str,
    closing_pid: Option<u32>,
) -> Option<(AntigravityRestartTarget, Vec<String>)> {
    match probe_restart_main(target, profile, closing_pid) {
        RestartMainProbe::Unique(identity, argv) => Some((identity, argv)),
        RestartMainProbe::None | RestartMainProbe::Indeterminate => None,
    }
}

pub(crate) fn effective_antigravity_user_data_dir<'a>(
    profile: &'a str,
    args: &'a [String],
    profile_overrides_extra: bool,
) -> Option<&'a str> {
    let blank_profile = profile.trim().is_empty();
    if profile_overrides_extra && !blank_profile {
        return Some(profile);
    }
    match last_extra_user_data_dir(args) {
        ExtraUserDataDir::Absolute(dir) => Some(dir),
        ExtraUserDataDir::None => Some(if blank_profile { "" } else { profile }),
        ExtraUserDataDir::Unresolvable => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedAntigravityLaunchProfile {
    pub(crate) effective_dir: String,
    pub(crate) snapshot_profile: String,
}

/// Resolve the single effective profile directory shared by PID discovery, pre-close snapshot,
/// process close, and launch. When `require_stored_profile` is true (local-credential injection
/// tied to `stored_user_data_dir` / `default_dir`), conflicting or unresolvable `--user-data-dir`
/// overrides in `extra_args` are rejected before closing or initializing any client.
pub(crate) fn resolve_antigravity_launch_profile(
    target: SwitchTarget,
    stored_user_data_dir: &str,
    default_dir: &str,
    extra_args: &[String],
    managed_macos_direct: bool,
    require_stored_profile: bool,
) -> Result<ResolvedAntigravityLaunchProfile, String> {
    let profile_overrides_extra = antigravity_launch_profile_overrides_extra(
        target,
        stored_user_data_dir,
        managed_macos_direct,
    );
    let stored_blank = stored_user_data_dir.trim().is_empty();
    let expected_stored_dir = if stored_blank {
        default_dir
    } else {
        stored_user_data_dir
    };
    let Some(effective) = effective_antigravity_user_data_dir(
        stored_user_data_dir,
        extra_args,
        profile_overrides_extra,
    ) else {
        return Err(
            "启动附加参数包含无效或相对路径的 --user-data-dir，请改为绝对路径或移除后重试"
                .to_string(),
        );
    };
    if effective.trim().is_empty() {
        return Ok(ResolvedAntigravityLaunchProfile {
            effective_dir: default_dir.to_owned(),
            snapshot_profile: String::new(),
        });
    }
    let same_as_stored = normalize_os_path_exact(effective)
        .zip(normalize_os_path_exact(expected_stored_dir))
        .is_some_and(|(actual, expected)| actual == expected);
    if !same_as_stored && require_stored_profile {
        return Err(
            "启动附加参数中的 --user-data-dir 与当前本地凭据注入目录冲突，请移除该参数或改用对应多开实例"
                .to_string(),
        );
    }
    if same_as_stored && stored_blank {
        return Ok(ResolvedAntigravityLaunchProfile {
            effective_dir: default_dir.to_owned(),
            snapshot_profile: String::new(),
        });
    }
    Ok(ResolvedAntigravityLaunchProfile {
        effective_dir: effective.to_owned(),
        snapshot_profile: effective.to_owned(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListeningPortOwnerProbe {
    Owned,
    OwnedByOther,
    NotListening,
    Indeterminate,
}

#[cfg(any(target_os = "linux", test))]
fn linux_proc_net_tcp_listening_inodes(proc_net_tcp: &str, port: u16) -> Vec<u64> {
    let loopback_ne = u32::from_ne_bytes([127, 0, 0, 1]);
    let mut inodes = Vec::new();
    for line in proc_net_tcp.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 || cols[3] != "0A" {
            continue;
        }
        let Some((ip_hex, port_hex)) = cols[1].split_once(':') else {
            continue;
        };
        let Ok(local_port) = u16::from_str_radix(port_hex, 16) else {
            continue;
        };
        if local_port != port {
            continue;
        }
        let Ok(ip_raw) = u32::from_str_radix(ip_hex, 16) else {
            continue;
        };
        // /proc/net/tcp encodes IPv4 address in host byte order representation of network bytes.
        if ip_raw != loopback_ne && ip_raw != 0 {
            continue;
        }
        if let Ok(inode) = cols[9].parse::<u64>() {
            if inode != 0 {
                inodes.push(inode);
            }
        }
    }
    inodes
}

#[cfg(any(target_os = "linux", test))]
fn linux_fd_targets_own_socket_inode<'a>(
    targets: impl IntoIterator<Item = &'a str>,
    inodes: &[u64],
) -> bool {
    targets.into_iter().any(|target| {
        target
            .strip_prefix("socket:[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|raw| raw.parse::<u64>().ok())
            .is_some_and(|inode| inodes.contains(&inode))
    })
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_lsof_tcp_listeners(stdout: &str, port: u16) -> Vec<u32> {
    let suffix_loopback = format!("127.0.0.1:{port}");
    let suffix_wildcard = format!("*:{port}");
    let mut current_pid: Option<u32> = None;
    let mut pids = Vec::new();
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix('p') {
            current_pid = rest.trim().parse::<u32>().ok();
        } else if let Some(name) = line.strip_prefix('n') {
            let name = name.trim();
            if name == suffix_loopback || name == suffix_wildcard {
                if let Some(pid) = current_pid {
                    if !pids.contains(&pid) {
                        pids.push(pid);
                    }
                }
            }
        }
    }
    pids
}

#[cfg(target_os = "windows")]
fn probe_loopback_tcp_listener_owned_by_pid(pid: u32, port: u16) -> ListeningPortOwnerProbe {
    #[repr(C)]
    struct MibTcpRowOwnerPid {
        dw_state: u32,
        dw_local_addr: u32,
        dw_local_port: u32,
        dw_remote_addr: u32,
        dw_remote_port: u32,
        dw_owning_pid: u32,
    }
    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_LISTENER: u32 = 3;
    const MIB_TCP_STATE_LISTEN: u32 = 2;
    const NO_ERROR: u32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            p_tcp_table: *mut u8,
            pdw_size: *mut u32,
            b_order: i32,
            ul_af: u32,
            table_class: u32,
            reserved: u32,
        ) -> u32;
    }

    if pid == 0 || port == 0 {
        return ListeningPortOwnerProbe::NotListening;
    }
    let mut size: u32 = 0;
    let mut buf: Vec<u8> = Vec::new();
    for _ in 0..4 {
        let ptr = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            buf.as_mut_ptr()
        };
        let status = unsafe {
            GetExtendedTcpTable(ptr, &mut size, 0, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            let alloc = (size as usize).max(std::mem::size_of::<u32>());
            buf.resize(alloc, 0);
            continue;
        }
        if status != NO_ERROR || buf.len() < std::mem::size_of::<u32>() {
            return ListeningPortOwnerProbe::Indeterminate;
        }
        let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let header_size = std::mem::size_of::<u32>();
        let row_size = std::mem::size_of::<MibTcpRowOwnerPid>();
        let Some(required) = count
            .checked_mul(row_size)
            .and_then(|bytes| header_size.checked_add(bytes))
        else {
            return ListeningPortOwnerProbe::Indeterminate;
        };
        if buf.len() < required {
            return ListeningPortOwnerProbe::Indeterminate;
        }
        let loopback_ne = u32::from_ne_bytes([127, 0, 0, 1]);
        let mut owned_by_other = false;
        for idx in 0..count {
            let offset = header_size + idx * row_size;
            let row = unsafe {
                std::ptr::read_unaligned(buf.as_ptr().add(offset) as *const MibTcpRowOwnerPid)
            };
            if row.dw_state != MIB_TCP_STATE_LISTEN {
                continue;
            }
            let local_port = u16::from_be((row.dw_local_port & 0xFFFF) as u16);
            if local_port != port {
                continue;
            }
            if row.dw_local_addr != loopback_ne && row.dw_local_addr != 0 {
                continue;
            }
            if row.dw_owning_pid == pid {
                return ListeningPortOwnerProbe::Owned;
            }
            owned_by_other = true;
        }
        return if owned_by_other {
            ListeningPortOwnerProbe::OwnedByOther
        } else {
            ListeningPortOwnerProbe::NotListening
        };
    }
    ListeningPortOwnerProbe::Indeterminate
}

#[cfg(target_os = "linux")]
fn probe_loopback_tcp_listener_owned_by_pid(pid: u32, port: u16) -> ListeningPortOwnerProbe {
    if pid == 0 || port == 0 {
        return ListeningPortOwnerProbe::NotListening;
    }
    let Ok(proc_net_tcp) = std::fs::read_to_string("/proc/net/tcp") else {
        return ListeningPortOwnerProbe::Indeterminate;
    };
    let inodes = linux_proc_net_tcp_listening_inodes(&proc_net_tcp, port);
    if inodes.is_empty() {
        return ListeningPortOwnerProbe::NotListening;
    }
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return ListeningPortOwnerProbe::Indeterminate;
    };
    let mut had_unreadable = false;
    for entry in entries {
        let Ok(entry) = entry else {
            had_unreadable = true;
            continue;
        };
        match std::fs::read_link(entry.path()) {
            Ok(target) => {
                if let Some(target_str) = target.to_str() {
                    if linux_fd_targets_own_socket_inode([target_str], &inodes) {
                        return ListeningPortOwnerProbe::Owned;
                    }
                }
            }
            Err(error) if io_error_means_process_exited(&error) => {}
            Err(_) => {
                had_unreadable = true;
            }
        }
    }
    if had_unreadable {
        ListeningPortOwnerProbe::Indeterminate
    } else {
        ListeningPortOwnerProbe::OwnedByOther
    }
}

#[cfg(target_os = "macos")]
fn probe_loopback_tcp_listener_owned_by_pid(pid: u32, port: u16) -> ListeningPortOwnerProbe {
    if pid == 0 || port == 0 {
        return ListeningPortOwnerProbe::NotListening;
    }
    let Ok(output) = Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-F", "pn"])
        .output()
    else {
        return ListeningPortOwnerProbe::Indeterminate;
    };
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let pids = parse_macos_lsof_tcp_listeners(&stdout, port);
        if pids.contains(&pid) {
            return ListeningPortOwnerProbe::Owned;
        }
        return if pids.is_empty() {
            ListeningPortOwnerProbe::NotListening
        } else {
            ListeningPortOwnerProbe::OwnedByOther
        };
    }
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return ListeningPortOwnerProbe::NotListening;
    }
    ListeningPortOwnerProbe::Indeterminate
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn probe_loopback_tcp_listener_owned_by_pid(_pid: u32, _port: u16) -> ListeningPortOwnerProbe {
    ListeningPortOwnerProbe::Indeterminate
}

pub(crate) fn is_antigravity_desktop_port_listener_owned(pid: u32, port: u16) -> bool {
    probe_loopback_tcp_listener_owned_by_pid(pid, port) == ListeningPortOwnerProbe::Owned
}

fn classify_desktop_port_owner_with_session_and_listener(
    probe: RestartMainProbe,
    port: u16,
    expected_session_token: Option<&str>,
    probe_session: impl FnOnce(u32, Option<u64>) -> ComposerSessionTokenProbe,
    probe_listener: impl FnOnce(u32, u16) -> ListeningPortOwnerProbe,
) -> DesktopPortOwnerProbe {
    match probe {
        RestartMainProbe::Indeterminate => DesktopPortOwnerProbe::Indeterminate,
        RestartMainProbe::None => DesktopPortOwnerProbe::ConfirmedAbsent,
        RestartMainProbe::Unique(identity, argv) => {
            let matches = argv
                .get(1..)
                .and_then(SafeDebugArgs::parse)
                .is_some_and(|debug| {
                    debug.address.as_deref() == Some("127.0.0.1") && debug.port == port
                });
            if !matches {
                return DesktopPortOwnerProbe::ConfirmedAbsent;
            }
            if let Some(expected) = expected_session_token {
                match probe_session(identity.pid, identity.start_time) {
                    ComposerSessionTokenProbe::Present(actual) if actual == expected => {}
                    ComposerSessionTokenProbe::Present(_) | ComposerSessionTokenProbe::Absent => {
                        return DesktopPortOwnerProbe::ConfirmedAbsent;
                    }
                    ComposerSessionTokenProbe::Unreadable => {
                        return DesktopPortOwnerProbe::Indeterminate;
                    }
                }
            }
            match probe_listener(identity.pid, port) {
                ListeningPortOwnerProbe::Owned => DesktopPortOwnerProbe::Found {
                    pid: identity.pid,
                    start_time: identity.start_time,
                },
                ListeningPortOwnerProbe::OwnedByOther => DesktopPortOwnerProbe::ConfirmedAbsent,
                ListeningPortOwnerProbe::NotListening | ListeningPortOwnerProbe::Indeterminate => {
                    DesktopPortOwnerProbe::Indeterminate
                }
            }
        }
    }
}

#[cfg(test)]
fn classify_desktop_port_owner_with_session(
    probe: RestartMainProbe,
    port: u16,
    expected_session_token: Option<&str>,
    probe_session: impl FnOnce(u32, Option<u64>) -> ComposerSessionTokenProbe,
) -> DesktopPortOwnerProbe {
    classify_desktop_port_owner_with_session_and_listener(
        probe,
        port,
        expected_session_token,
        probe_session,
        |_, _| ListeningPortOwnerProbe::Owned,
    )
}

pub(crate) fn probe_antigravity_desktop_port_owner(
    profile: &str,
    port: u16,
    expected_session_token: Option<&str>,
) -> DesktopPortOwnerProbe {
    classify_desktop_port_owner_with_session_and_listener(
        probe_restart_main(SwitchTarget::Desktop, profile, None),
        port,
        expected_session_token,
        probe_antigravity_composer_session_token,
        probe_loopback_tcp_listener_owned_by_pid,
    )
}

pub(crate) fn capture_antigravity_restart_target(
    target: SwitchTarget,
    profile: &str,
    closing_pid: Option<u32>,
) -> Option<AntigravityRestartTarget> {
    let (identity, _) = find_restart_main(target, profile, closing_pid)?;
    identity.start_time.map(|_| identity)
}

pub(crate) fn snapshot_antigravity_restart_debug_args_for_target(
    target: SwitchTarget,
    profile: &str,
    pre_existing: Option<AntigravityRestartTarget>,
) -> Vec<String> {
    let Some(pre_existing) = pre_existing else {
        return Vec::new();
    };
    let Some((current, argv)) = find_restart_main(target, profile, Some(pre_existing.pid)) else {
        return Vec::new();
    };
    if !pre_existing.matches(current) {
        return Vec::new();
    }
    preserved_debug_args(target, profile, current, &argv)
}

pub(crate) fn snapshot_antigravity_restart_debug_args(
    target: SwitchTarget,
    profile: &str,
    closing_pid: u32,
) -> Vec<String> {
    let Some((identity, argv)) = find_restart_main(target, profile, Some(closing_pid)) else {
        return Vec::new();
    };
    preserved_debug_args(target, profile, identity, &argv)
}

fn preserved_debug_args(
    target: SwitchTarget,
    profile: &str,
    identity: AntigravityRestartTarget,
    argv: &[String],
) -> Vec<String> {
    let Some(debug) = SafeDebugArgs::parse(&argv[1..]) else {
        return Vec::new();
    };
    if target == SwitchTarget::Desktop
        && crate::modules::antigravity_composer_status::is_cockpit_managed_debug_args(
            profile,
            identity.pid,
            identity.start_time,
            &debug,
        )
    {
        return Vec::new();
    }
    debug.into_args()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct AntigravityRestartTarget {
    pid: u32,
    start_time: Option<u64>,
}

impl AntigravityRestartTarget {
    pub(crate) fn pid(self) -> u32 {
        self.pid
    }

    fn matches(self, current: Self) -> bool {
        self.start_time.is_some() && self == current
    }
}

pub(crate) fn is_antigravity_restart_target_running(target: AntigravityRestartTarget) -> bool {
    target.start_time.is_some() && antigravity_process_start_time(target.pid) == target.start_time
}

fn process_start_time(process: &sysinfo::Process) -> Option<u64> {
    let started = process.start_time();
    (started != 0).then_some(started)
}

fn restart_process_is_alive(process: &sysinfo::Process) -> bool {
    !matches!(
        process.status(),
        sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead
    )
}

pub(crate) fn antigravity_process_start_time(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    let mut system = sysinfo::System::new();
    let pid = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    let process = system
        .process(pid)
        .filter(|process| restart_process_is_alive(process))?;
    process_start_time(process)
}

/// Use the native existence check to distinguish an exited PID from an
/// unreadable process whose ownership must be retained.
pub(crate) fn antigravity_process_exited(pid: u32) -> Option<bool> {
    #[cfg(unix)]
    {
        if pid == 0 || pid > i32::MAX as u32 {
            return Some(true);
        }
        // Signal 0 checks existence without sending a signal.
        if unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
            return match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::ESRCH) => Some(true),
                Some(libc::EPERM) => Some(false),
                _ => None,
            };
        }
        let mut system = sysinfo::System::new();
        let pid = sysinfo::Pid::from_u32(pid);
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[pid]),
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        Some(
            system
                .process(pid)
                .is_some_and(|process| !restart_process_is_alive(process)),
        )
    }
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT},
            System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        };
        // Wait on a process handle so an access denial is distinct from exit.
        if pid == 0 {
            return Some(true);
        }
        let handle = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
            Ok(handle) => handle,
            Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
                return Some(true)
            }
            Err(_) => return None,
        };
        let status = unsafe { WaitForSingleObject(handle, 0) };
        let _ = unsafe { CloseHandle(handle) };
        match status {
            WAIT_OBJECT_0 => Some(true),
            WAIT_TIMEOUT => Some(false),
            _ => None,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ComposerSessionTokenProbe {
    Present(String),
    Absent,
    Unreadable,
}

const COMPOSER_SESSION_ENV_PREFIX: &str = "COCKPIT_ANTIGRAVITY_COMPOSER_SESSION=";

fn parse_composer_session_token_from_environ(
    environ: &[std::ffi::OsString],
) -> ComposerSessionTokenProbe {
    if environ.is_empty() {
        return ComposerSessionTokenProbe::Unreadable;
    }
    for entry in environ {
        if let Some(value) = entry
            .to_str()
            .and_then(|item| item.strip_prefix(COMPOSER_SESSION_ENV_PREFIX))
        {
            if !value.is_empty() {
                return ComposerSessionTokenProbe::Present(value.to_owned());
            }
        }
    }
    ComposerSessionTokenProbe::Absent
}

pub(crate) fn probe_antigravity_composer_session_token(
    pid: u32,
    expected_start_time: Option<u64>,
) -> ComposerSessionTokenProbe {
    if pid == 0 {
        return ComposerSessionTokenProbe::Unreadable;
    }
    let mut system = sysinfo::System::new();
    let pid = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_environ(sysinfo::UpdateKind::Always),
    );
    let Some(process) = system
        .process(pid)
        .filter(|process| restart_process_is_alive(process))
    else {
        return ComposerSessionTokenProbe::Unreadable;
    };
    if expected_start_time.is_some_and(|expected| process_start_time(process) != Some(expected)) {
        return ComposerSessionTokenProbe::Unreadable;
    }
    parse_composer_session_token_from_environ(process.environ())
}

#[cfg(any(target_os = "linux", test))]
fn linux_external_runtime(exe: &str) -> bool {
    let Some(name) = Path::new(exe).file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.split(['-', '_', '.']).any(|segment| {
        segment == "electron"
            || segment.strip_prefix("electron").is_some_and(|version| {
                !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit())
            })
    })
}

#[cfg(any(target_os = "linux", test))]
fn linux_runtime_launch_matches<'a>(
    exe: &str,
    argv: impl IntoIterator<Item = &'a [u8]>,
    expected: &str,
) -> bool {
    if !linux_external_runtime(exe) {
        return false;
    }
    let mut args = argv.into_iter().skip(1).take_while(|arg| *arg != b"--");
    let mut entry = None;
    while let Some(arg) = args.next() {
        let Some(switch) = arg.strip_prefix(b"--") else {
            continue;
        };
        let mut parts = switch.splitn(2, |byte| *byte == b'=');
        let name = parts.next().unwrap_or_default();
        let value = parts.next();
        if matches!(name, b"app" | b"application") {
            if entry.is_some() {
                return false;
            }
            entry = value.or_else(|| args.next());
        } else if value.is_none()
            && matches!(
                name,
                b"user-data-dir"
                    | b"profile"
                    | b"extensions-dir"
                    | b"remote-debugging-port"
                    | b"remote-debugging-address"
                    | b"proxy-server"
                    | b"proxy-pac-url"
                    | b"proxy-bypass-list"
            )
        {
            args.next();
        }
    }
    let Some(entry) = entry else {
        return false;
    };
    #[cfg(unix)]
    let entry = {
        use std::os::unix::ffi::OsStrExt;
        Path::new(std::ffi::OsStr::from_bytes(entry))
    };
    #[cfg(not(unix))]
    let entry = match std::str::from_utf8(entry) {
        Ok(entry) => Path::new(entry),
        Err(_) => return false,
    };
    linux_install_entry_matches(entry, Path::new(expected))
}

#[cfg(any(target_os = "linux", test))]
fn lexical_normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

#[cfg(any(target_os = "linux", test))]
fn linux_exact_binary_is_cli<'a>(
    argv: impl IntoIterator<Item = &'a [u8]>,
    expected: &str,
    cwd: Option<&Path>,
) -> bool {
    use std::path::Component;
    let expected_path = Path::new(expected);
    let Some(root) = linux_antigravity_install_root_for_match(expected_path)
        .or_else(|| expected_path.parent().map(Path::to_path_buf))
    else {
        return false;
    };
    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let resolved_root = resolve(&root);
    let cli = resolve(&resolved_root.join("resources/app")).join("out/cli.js");
    let raw_cli = lexical_normalize_path(&root.join("resources/app/out/cli.js"));
    let mut args = argv.into_iter().skip(1).take_while(|arg| *arg != b"--");
    while let Some(arg) = args.next() {
        if let Some(switch) = arg.strip_prefix(b"--").or_else(|| arg.strip_prefix(b"-")) {
            let mut parts = switch.splitn(2, |byte| *byte == b'=');
            let name = parts.next().unwrap_or_default();
            if parts.next().is_none()
                && matches!(
                    name,
                    b"user-data-dir"
                        | b"profile"
                        | b"extensions-dir"
                        | b"remote-debugging-port"
                        | b"remote-debugging-address"
                        | b"proxy-server"
                        | b"proxy-pac-url"
                        | b"proxy-bypass-list"
                )
            {
                args.next();
            }
            continue;
        }
        #[cfg(unix)]
        let entry = {
            use std::os::unix::ffi::OsStrExt;
            Path::new(std::ffi::OsStr::from_bytes(arg))
        };
        #[cfg(not(unix))]
        let entry = match std::str::from_utf8(arg) {
            Ok(arg) => Path::new(arg),
            Err(_) => continue,
        };
        if entry.is_absolute() || entry.has_root() {
            if entry.components().any(|part| part == Component::ParentDir) {
                continue;
            }
            if lexical_normalize_path(entry) == raw_cli || resolve(entry) == cli {
                return true;
            }
        } else if let Some(base) = cwd.filter(|dir| dir.is_absolute() || dir.has_root()) {
            let joined = base.join(entry);
            if lexical_normalize_path(&joined) == raw_cli || resolve(&joined) == cli {
                return true;
            }
        }
    }
    false
}

#[cfg(any(target_os = "linux", test))]
fn linux_install_entry_matches(entry: &Path, expected_path: &Path) -> bool {
    use std::path::Component;
    if !(entry.is_absolute() || entry.has_root())
        || entry.components().any(|part| part == Component::ParentDir)
    {
        return false;
    }
    let Some(root) = linux_antigravity_install_root_for_match(expected_path)
        .or_else(|| expected_path.parent().map(Path::to_path_buf))
    else {
        return false;
    };
    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let root = resolve(&root);
    let app = root.join("resources/app");
    let resolved_app = resolve(&app);
    let cli = resolved_app.join("out/cli.js");
    let resolved_entry = resolve(entry);
    if !resolved_entry.starts_with(&root)
        || resolved_entry == cli
        || entry.ends_with("resources/app/out/cli.js")
    {
        return false;
    }
    if resolved_entry == resolved_app || resolved_entry == resolve(&root.join("resources/app.asar"))
    {
        return true;
    }
    if !resolved_entry.starts_with(&resolved_app) {
        return false;
    }
    #[derive(serde::Deserialize)]
    struct Package {
        main: PathBuf,
    }
    let main = std::fs::read(resolved_app.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Package>(&bytes).ok())
        .map(|package| package.main);
    main.is_some_and(|main| {
        main.is_relative()
            && !main.components().any(|part| part == Component::ParentDir)
            && resolve(&resolved_app.join(main)) == resolved_entry
    })
}

#[cfg(any(target_os = "linux", test))]
fn linux_restart_executable_paths_match(expected: &str, actual: &str) -> bool {
    let Some(expected) = normalize_os_path_exact_inner(expected, true) else {
        return false;
    };
    let Some(actual) = normalize_os_path_exact_inner(actual, true) else {
        return false;
    };
    if expected == actual {
        return true;
    }
    let Some(expected_root) = linux_antigravity_install_root_for_match(Path::new(&expected)) else {
        return false;
    };
    let Some(actual_root) = linux_antigravity_install_root_for_match(Path::new(&actual)) else {
        return false;
    };
    normalize_os_path_exact_inner(&expected_root.to_string_lossy(), true)
        == normalize_os_path_exact_inner(&actual_root.to_string_lossy(), true)
}

fn restart_executable_can_match(expected: &str, exe: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux_restart_executable_paths_match(expected, exe) || linux_external_runtime(exe)
    }
    #[cfg(not(target_os = "linux"))]
    {
        exe == expected
    }
}

#[derive(Debug)]
enum RestartCandidate {
    Exited,
    Unrelated,
    Unreadable,
    Alive(AntigravityRestartTarget, Vec<String>),
}

fn missing_restart_candidate(exited: Option<bool>) -> RestartCandidate {
    if exited == Some(true) {
        RestartCandidate::Exited
    } else {
        RestartCandidate::Unreadable
    }
}

#[cfg(any(not(target_os = "linux"), test))]
fn antigravity_cli_entry_candidates(expected: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(any(target_os = "linux", test))]
    if let Some(root) = linux_antigravity_install_root_for_match(expected) {
        candidates.push(
            root.join("resources")
                .join("app")
                .join("out")
                .join("cli.js"),
        );
    }
    if let Some(parent) = expected.parent() {
        candidates.push(
            parent
                .join("resources")
                .join("app")
                .join("out")
                .join("cli.js"),
        );
        if let Some(contents) = parent.parent() {
            candidates.push(
                contents
                    .join("Resources")
                    .join("app")
                    .join("out")
                    .join("cli.js"),
            );
        }
    }
    candidates
}

#[cfg(any(not(target_os = "linux"), test))]
fn exact_binary_is_cli(args: &[String], expected: &str) -> bool {
    use std::path::Component;
    let candidates = antigravity_cli_entry_candidates(Path::new(expected));
    if candidates.is_empty() {
        return false;
    }
    let normalized_candidates: Vec<String> = candidates
        .iter()
        .map(|path| normalize_path_for_compare(&path.to_string_lossy()))
        .filter(|path| !path.is_empty())
        .collect();
    let mut iter = chromium_switches(args).iter();
    while let Some(arg) = iter.next() {
        if let Some((name, value)) = parse_chromium_switch(arg) {
            if value.is_none()
                && [
                    "user-data-dir",
                    "profile",
                    "extensions-dir",
                    "remote-debugging-port",
                    "remote-debugging-address",
                    "proxy-server",
                    "proxy-pac-url",
                    "proxy-bypass-list",
                ]
                .iter()
                .any(|flag| chromium_switch_eq(name, flag))
            {
                iter.next();
            }
            continue;
        }
        let entry = Path::new(arg);
        if !(entry.is_absolute() || entry.has_root())
            || entry.components().any(|part| part == Component::ParentDir)
        {
            continue;
        }
        let normalized_entry = normalize_path_for_compare(arg);
        if candidates.iter().any(|candidate| candidate == entry)
            || normalized_candidates
                .iter()
                .any(|candidate| candidate == &normalized_entry)
        {
            return true;
        }
    }
    false
}

#[cfg(any(not(target_os = "linux"), test))]
fn read_non_linux_argv(
    cmd: &[std::ffi::OsString],
    expected: &str,
    exited: impl FnOnce() -> Option<bool>,
) -> Result<Vec<String>, RestartCandidate> {
    if cmd.first().is_none_or(|arg| arg.is_empty()) {
        return Err(missing_restart_candidate(exited()));
    }
    let argv: Vec<String> = cmd
        .iter()
        .map(|arg| {
            arg.to_str()
                .map(str::to_owned)
                .ok_or(RestartCandidate::Unreadable)
        })
        .collect::<Result<_, _>>()?;
    if exact_binary_is_cli(&argv[1..], expected) {
        return Err(RestartCandidate::Unrelated);
    }
    Ok(argv)
}

#[cfg(any(target_os = "linux", test))]
fn verify_linux_generation_after_proc_read(
    before_start_time: Option<u64>,
    after_start_time: Option<u64>,
    exited: impl FnOnce() -> Option<bool>,
) -> Result<(), RestartCandidate> {
    let Some(before) = before_start_time else {
        return Err(missing_restart_candidate(exited()));
    };
    match after_start_time {
        Some(after) if after == before => Ok(()),
        Some(_) => Err(RestartCandidate::Exited),
        None => Err(missing_restart_candidate(exited())),
    }
}

#[cfg(any(target_os = "linux", test))]
fn read_linux_argv(
    raw: std::io::Result<Vec<u8>>,
    expected: &str,
    external_runtime: Option<&str>,
    cwd: Option<&Path>,
) -> Result<Vec<String>, RestartCandidate> {
    match raw {
        Ok(raw) => {
            let terminated = raw.strip_suffix(b"\0");
            let argv = terminated.unwrap_or(&raw).split(|byte| *byte == 0);
            if let Some(exe) = external_runtime {
                if !linux_runtime_launch_matches(exe, argv.clone(), expected) {
                    return Err(RestartCandidate::Unrelated);
                }
            } else if linux_exact_binary_is_cli(argv.clone(), expected, cwd) {
                return Err(RestartCandidate::Unrelated);
            }
            if terminated.is_none() {
                return Err(RestartCandidate::Unreadable);
            }
            let decoded: Vec<String> = argv
                .map(|arg| {
                    std::str::from_utf8(arg)
                        .map(str::to_owned)
                        .map_err(|_| RestartCandidate::Unreadable)
                })
                .collect::<Result<_, _>>()?;
            if let Some(exe) = external_runtime {
                if !is_linux_antigravity_process_candidate_from_tokens(
                    &decoded,
                    &exe.to_ascii_lowercase(),
                    false,
                ) || !linux_antigravity_external_runtime_matches_expected_launch(
                    &decoded, expected,
                ) {
                    return Err(RestartCandidate::Unrelated);
                }
            }
            Ok(decoded)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(RestartCandidate::Exited),
        #[cfg(unix)]
        Err(error) if error.raw_os_error() == Some(libc::ESRCH) => Err(RestartCandidate::Exited),
        Err(_) => Err(RestartCandidate::Unreadable),
    }
}

fn read_restart_candidate(
    expected: &str,
    exe: Option<&str>,
    identity: AntigravityRestartTarget,
    read_argv: impl FnOnce(&str) -> Result<Vec<String>, RestartCandidate>,
) -> RestartCandidate {
    let Some(exe) = exe.filter(|exe| !exe.is_empty()) else {
        return RestartCandidate::Unreadable;
    };
    if !restart_executable_can_match(expected, exe) {
        return RestartCandidate::Unrelated;
    }
    let argv = match read_argv(exe) {
        Ok(argv) if argv.first().is_some_and(|arg| !arg.is_empty()) => argv,
        Ok(_) => return RestartCandidate::Unreadable,
        Err(state) => return state,
    };
    RestartCandidate::Alive(identity, argv)
}

fn select_profile_main_probe(
    candidates: impl IntoIterator<Item = RestartCandidate>,
    profile: &str,
    default: bool,
    closing_pid: Option<u32>,
) -> RestartMainProbe {
    let mut main = None;
    for candidate in candidates {
        match candidate {
            RestartCandidate::Exited | RestartCandidate::Unrelated => {}
            RestartCandidate::Unreadable => return RestartMainProbe::Indeterminate,
            RestartCandidate::Alive(identity, argv) => {
                let Some(tail) = argv.get(1..) else {
                    return RestartMainProbe::Indeterminate;
                };
                if main_profile_matches(tail, profile, default) {
                    if main.is_some() || closing_pid.is_some_and(|pid| identity.pid != pid) {
                        return RestartMainProbe::Indeterminate;
                    }
                    main = Some((identity, argv));
                }
            }
        }
    }
    match main {
        Some((identity, argv)) => RestartMainProbe::Unique(identity, argv),
        None => RestartMainProbe::None,
    }
}

#[cfg(test)]
fn select_profile_main(
    candidates: impl IntoIterator<Item = RestartCandidate>,
    profile: &str,
    default: bool,
    closing_pid: Option<u32>,
) -> Option<(AntigravityRestartTarget, Vec<String>)> {
    match select_profile_main_probe(candidates, profile, default, closing_pid) {
        RestartMainProbe::Unique(identity, argv) => Some((identity, argv)),
        RestartMainProbe::None | RestartMainProbe::Indeterminate => None,
    }
}

fn collect_restart_candidates(
    candidates: Vec<u32>,
    expected: &str,
) -> Option<Vec<RestartCandidate>> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(current) = sysinfo::get_current_pid() else {
        return None;
    };
    // On macOS sysinfo can query KERN_PROCARGS2 even when only exe is requested.
    // Use proc_pidpath to drop unrelated helpers before asking for any of their argv.
    #[cfg(target_os = "macos")]
    let candidates = candidates.into_iter().filter(|pid| {
        macos_process_executable(*pid)
            .as_deref()
            .and_then(normalize_os_path_exact)
            .is_none_or(|exe| exe == expected)
    });
    let mut pids: Vec<_> = candidates
        .into_iter()
        .map(Pid::from_u32)
        .filter(|pid| *pid != current)
        .collect();
    if pids.is_empty() {
        return Some(Vec::new());
    }
    pids.push(current);
    let mut system = System::new();
    let details = ProcessRefreshKind::nothing().with_user(UpdateKind::Always);
    #[cfg(not(target_os = "macos"))]
    let details = details.with_exe(UpdateKind::Always);
    #[cfg(not(target_os = "linux"))]
    let details = details.with_cmd(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, details);
    let owner = system.process(current).and_then(|p| p.user_id())?;
    Some(
        pids.into_iter()
            .filter(|pid| *pid != current)
            .map(|pid| {
                let Some(process) = system.process(pid) else {
                    return missing_restart_candidate(antigravity_process_exited(pid.as_u32()));
                };
                #[cfg(target_os = "linux")]
                if process.thread_kind().is_some() {
                    return RestartCandidate::Unrelated;
                }
                if !restart_process_is_alive(process) {
                    return RestartCandidate::Exited;
                }
                if process.user_id().is_some_and(|uid| uid != owner) {
                    return RestartCandidate::Unrelated;
                }
                #[cfg(target_os = "macos")]
                let exe = macos_process_executable(pid.as_u32());
                #[cfg(not(target_os = "macos"))]
                let exe = process.exe().and_then(Path::to_str);
                let exe = exe.as_deref().and_then(normalize_os_path_exact);
                if exe.is_none() {
                    return missing_restart_candidate(antigravity_process_exited(pid.as_u32()));
                }
                let identity = AntigravityRestartTarget {
                    pid: pid.as_u32(),
                    start_time: process_start_time(process),
                };
                read_restart_candidate(expected, exe.as_deref(), identity, |_exe| {
                    if process.user_id().is_none() {
                        return Err(missing_restart_candidate(antigravity_process_exited(
                            pid.as_u32(),
                        )));
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let raw = std::fs::read(format!("/proc/{pid}/cmdline"));
                        let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
                        if raw
                            .as_ref()
                            .is_ok_and(|bytes| bytes.is_empty() || bytes[0] == 0)
                            && antigravity_process_exited(pid.as_u32()) == Some(true)
                        {
                            return Err(RestartCandidate::Exited);
                        }
                        verify_linux_generation_after_proc_read(
                            identity.start_time,
                            antigravity_process_start_time(pid.as_u32()),
                            || antigravity_process_exited(pid.as_u32()),
                        )?;
                        // Always verify app identity whenever the executable is a generic
                        // Electron binary, even if expected itself points to /usr/bin/electron.
                        let runtime = (!linux_restart_executable_paths_match(expected, _exe)
                            || linux_external_runtime(_exe))
                        .then_some(_exe);
                        read_linux_argv(raw, expected, runtime, cwd.as_deref())
                    }
                    #[cfg(not(target_os = "linux"))]
                    read_non_linux_argv(process.cmd(), expected, || {
                        antigravity_process_exited(pid.as_u32())
                    })
                })
            })
            .collect(),
    )
}

fn unique_profile_main_probe(
    candidates: Vec<u32>,
    expected: &str,
    profile: &str,
    default: bool,
    closing_pid: Option<u32>,
) -> RestartMainProbe {
    let Some(candidates) = collect_restart_candidates(candidates, expected) else {
        return RestartMainProbe::Indeterminate;
    };
    if candidates.is_empty() {
        return RestartMainProbe::None;
    }
    select_profile_main_probe(candidates, profile, default, closing_pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(pid: u32) -> AntigravityRestartTarget {
        AntigravityRestartTarget {
            pid,
            start_time: Some(123),
        }
    }

    fn alive(pid: u32, exe: &str, flags: &[&str]) -> RestartCandidate {
        RestartCandidate::Alive(
            identity(pid),
            std::iter::once(exe)
                .chain(flags.iter().copied())
                .map(str::to_owned)
                .collect(),
        )
    }

    fn select_profile_debug_args(
        candidates: impl IntoIterator<Item = RestartCandidate>,
        profile: &str,
        default: bool,
        closing_pid: Option<u32>,
    ) -> Option<(AntigravityRestartTarget, SafeDebugArgs)> {
        let (identity, argv) = select_profile_main(candidates, profile, default, closing_pid)?;
        Some((identity, SafeDebugArgs::parse(&argv[1..])?))
    }

    #[test]
    fn linux_runtime_aligns_with_close_path_and_rejects_positional_entries() {
        let expected = "/opt/Antigravity IDE/bin/antigravity-ide";
        let entry = "/opt/Antigravity IDE/resources/app.asar";
        let app_switch = format!("--app={entry}");
        let profile_path = std::env::temp_dir().join("managed profile");
        let profile_dir = profile_path.to_str().unwrap();
        let profile_switch = format!("--user-data-dir={profile_dir}");
        let matches = |exe, args: &[&str]| {
            let argv = std::iter::once("/usr/bin/electron")
                .chain(args.iter().copied())
                .map(str::as_bytes);
            linux_runtime_launch_matches(exe, argv, expected)
        };
        assert!(matches("/usr/bin/electron", &[&app_switch]));
        assert!(matches("/usr/bin/electron", &["--app", entry]));
        assert!(matches(
            "/usr/bin/electron",
            &["--application=/opt/Antigravity IDE/resources/app"]
        ));
        assert!(!matches("/usr/bin/unrelated", &[&app_switch]));
        assert!(!matches("/usr/bin/node", &[&app_switch]));
        for args in [
            vec![entry],
            vec!["/opt/Antigravity IDE"],
            vec!["--app=/opt/Antigravity IDE"],
            vec!["--", &app_switch],
            vec!["--", entry],
            vec!["--app=/opt/Antigravity IDE/resources/../unrelated.asar"],
            vec!["--user-data-dir", &app_switch],
        ] {
            assert!(!matches("/usr/bin/electron", &args), "{args:?}");
        }

        // Same fixture verified across snapshot and close/detection stages.
        let valid_raw = format!(
            "/usr/bin/electron\0{app_switch}\0{profile_switch}\0--remote-debugging-port=9222\0"
        );
        let valid_tokens = linux_proc_cmdline_args(valid_raw.as_bytes());
        assert!(is_linux_antigravity_process_candidate_from_tokens(
            &valid_tokens,
            "/usr/bin/electron",
            false,
        ));
        assert!(linux_antigravity_external_runtime_matches_expected_launch(
            &valid_tokens,
            expected,
        ));
        assert_eq!(
            extract_user_data_dir_from_tokens(&valid_tokens).as_deref(),
            Some(profile_dir)
        );
        let valid_argv = read_linux_argv(
            Ok(valid_raw.into_bytes()),
            expected,
            Some("/usr/bin/electron"),
            None,
        )
        .unwrap();
        let (selected, debug) = select_profile_debug_args(
            [RestartCandidate::Alive(identity(7), valid_argv)],
            &normalize_path_for_compare(profile_dir),
            false,
            Some(7),
        )
        .unwrap();
        assert_eq!(selected.pid, 7);
        assert_eq!(debug.port, 9222);

        // Non-standard Electron runtime binary names (e.g. electron-bin) must align
        // across discovery/close matching and restart snapshots.
        let custom_runtime = "/opt/runtime/electron-bin";
        assert!(linux_external_runtime(custom_runtime));
        let custom_raw = format!(
            "{custom_runtime}\0--app={entry}\0{profile_switch}\0--remote-debugging-port=9225\0"
        );
        let custom_tokens = linux_proc_cmdline_args(custom_raw.as_bytes());
        assert!(is_linux_antigravity_process_candidate_from_tokens(
            &custom_tokens,
            custom_runtime,
            false,
        ));
        assert!(linux_antigravity_external_runtime_matches_expected_launch(
            &custom_tokens,
            expected,
        ));
        let custom_argv = read_linux_argv(
            Ok(custom_raw.into_bytes()),
            expected,
            Some(custom_runtime),
            None,
        )
        .unwrap();
        let (selected_custom, debug_custom) = select_profile_debug_args(
            [RestartCandidate::Alive(identity(8), custom_argv)],
            &normalize_path_for_compare(profile_dir),
            false,
            Some(8),
        )
        .unwrap();
        assert_eq!(selected_custom.pid, 8);
        assert_eq!(debug_custom.port, 9225);

        let positional_raw =
            format!("/usr/bin/electron\0{entry}\0{profile_switch}\0--remote-debugging-port=9222\0");
        let positional_tokens = linux_proc_cmdline_args(positional_raw.as_bytes());
        assert!(!linux_antigravity_external_runtime_matches_expected_launch(
            &positional_tokens,
            expected,
        ));
        assert!(matches!(
            read_linux_argv(
                Ok(positional_raw.into_bytes()),
                expected,
                Some("/usr/bin/electron"),
                None,
            ),
            Err(RestartCandidate::Unrelated)
        ));
    }

    #[test]
    fn proc_cmdline_exit_is_skipped_but_permission_and_encoding_fail_closed() {
        use std::io::{Error, ErrorKind};
        let good = || alive(1, "antigravity", &["--remote-debugging-port=9222"]);
        let failed = |raw| {
            read_restart_candidate("antigravity", Some("antigravity"), identity(2), |_| {
                read_linux_argv(raw, "antigravity", None, None)
            })
        };
        assert!(select_profile_main(
            [good(), failed(Err(Error::from(ErrorKind::NotFound)))],
            "default",
            true,
            None,
        )
        .is_some());
        #[cfg(unix)]
        assert!(select_profile_main(
            [good(), failed(Err(Error::from_raw_os_error(libc::ESRCH)))],
            "default",
            true,
            None,
        )
        .is_some());
        for failure in [
            Err(Error::from(ErrorKind::PermissionDenied)),
            Ok(vec![0xff, 0]),
        ] {
            assert!(
                select_profile_main([good(), failed(failure)], "default", true, None).is_none()
            );
        }
    }

    #[test]
    fn unrelated_electron_with_non_utf8_arguments_does_not_hide_the_main_process() {
        let expected = "/opt/Antigravity IDE/bin/antigravity-ide";
        let electron = |raw: &[u8]| match read_linux_argv(
            Ok(raw.to_vec()),
            expected,
            Some("/usr/bin/electron"),
            None,
        ) {
            Ok(argv) => RestartCandidate::Alive(identity(2), argv),
            Err(state) => state,
        };
        let main = || alive(1, expected, &["--remote-debugging-port=9222"]);
        for raw in [
            b"electron\0/tmp/unrelated.asar\0\xff\0".as_slice(),
            b"electron\0--app=/tmp/unrelated.asar\0\xff",
        ] {
            assert_eq!(
                select_profile_debug_args([electron(raw), main()], "default", true, Some(1))
                    .unwrap()
                    .1
                    .port,
                9222
            );
        }
        let unreadable =
            electron(b"electron\0--app=/opt/Antigravity IDE/resources/app.asar\0\xff\0");
        assert!(select_profile_main([unreadable, main()], "default", true, Some(1)).is_none());
    }

    #[test]
    fn linux_exact_client_binary_ignores_cli_entrypoint_alongside_gui() {
        let install = tempfile::tempdir().unwrap();
        let app = install.path().join("resources").join("app");
        std::fs::create_dir_all(app.join("out")).unwrap();
        let cli = app.join("out").join("cli.js");
        std::fs::write(&cli, "").unwrap();
        let expected = install.path().join("antigravity-ide");
        let expected_str = expected.to_str().unwrap();

        let cli_raw = format!("{expected_str}\0{}\0--status\0", cli.display());
        let cli_candidate =
            match read_linux_argv(Ok(cli_raw.into_bytes()), expected_str, None, None) {
                Ok(argv) => RestartCandidate::Alive(identity(2), argv),
                Err(state) => state,
            };
        assert!(matches!(cli_candidate, RestartCandidate::Unrelated));

        // Relative CLI entry resolved against the candidate's cwd must also be ignored.
        let rel_cli_raw = format!("{expected_str}\0resources/app/out/cli.js\0--wait\0");
        let rel_cli_candidate = match read_linux_argv(
            Ok(rel_cli_raw.into_bytes()),
            expected_str,
            None,
            Some(install.path()),
        ) {
            Ok(argv) => RestartCandidate::Alive(identity(3), argv),
            Err(state) => state,
        };
        assert!(matches!(rel_cli_candidate, RestartCandidate::Unrelated));

        let gui_raw = format!("{expected_str}\0--remote-debugging-port=9222\0");
        let gui_candidate =
            match read_linux_argv(Ok(gui_raw.into_bytes()), expected_str, None, None) {
                Ok(argv) => RestartCandidate::Alive(identity(1), argv),
                Err(state) => state,
            };
        let (selected, debug) = select_profile_debug_args(
            [cli_candidate, rel_cli_candidate, gui_candidate],
            "default",
            true,
            Some(1),
        )
        .unwrap();
        assert_eq!(selected.pid, 1);
        assert_eq!(debug.port, 9222);
    }

    #[test]
    fn linux_pid_reuse_between_identity_and_cmdline_read_discards_argv() {
        assert!(
            verify_linux_generation_after_proc_read(Some(100), Some(100), || Some(false)).is_ok()
        );
        assert!(matches!(
            verify_linux_generation_after_proc_read(Some(100), Some(200), || Some(false)),
            Err(RestartCandidate::Exited)
        ));
        assert!(matches!(
            verify_linux_generation_after_proc_read(Some(100), None, || Some(true)),
            Err(RestartCandidate::Exited)
        ));
        assert!(matches!(
            verify_linux_generation_after_proc_read(Some(100), None, || None),
            Err(RestartCandidate::Unreadable)
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_proc_enumeration_ignores_workers_with_identical_exe_and_argv() {
        use std::os::unix::fs::symlink;

        let proc = tempfile::tempdir().unwrap();
        let expected = "/opt/Antigravity/antigravity";
        let main = proc.path().join("123");
        let worker = main.join("task/124");
        std::fs::create_dir_all(&worker).unwrap();
        for entry in [&main, &worker] {
            symlink(expected, entry.join("exe")).unwrap();
            std::fs::write(
                entry.join("cmdline"),
                b"/opt/Antigravity/antigravity\0--remote-debugging-port=9222\0",
            )
            .unwrap();
        }
        let pids = linux_restart_candidate_pids(proc.path(), expected).unwrap();
        let candidates = pids.into_iter().map(|pid| {
            read_restart_candidate(expected, Some(expected), identity(pid), |_| {
                read_linux_argv(
                    std::fs::read(proc.path().join(format!("{pid}/cmdline"))),
                    expected,
                    None,
                    None,
                )
            })
        });
        let (selected, debug) =
            select_profile_debug_args(candidates, "default", true, None).unwrap();
        assert_eq!(selected.pid, 123);
        assert_eq!(debug.port, 9222);
    }

    #[test]
    fn linux_generic_electron_as_expected_path_rejects_unrelated_electron_apps() {
        let expected = "/usr/bin/electron";
        let raw = b"/usr/bin/electron\0/opt/notes/app.asar\0--remote-debugging-port=9333\0";
        assert!(linux_external_runtime(expected));
        assert!(matches!(
            read_linux_argv(Ok(raw.to_vec()), expected, Some(expected), None),
            Err(RestartCandidate::Unrelated)
        ));
    }

    #[test]
    fn non_linux_exact_client_binary_ignores_cli_entrypoint_alongside_gui() {
        let install = tempfile::tempdir().unwrap();
        let app = install.path().join("resources").join("app");
        std::fs::create_dir_all(app.join("out")).unwrap();
        let cli = app.join("out").join("cli.js");
        std::fs::write(&cli, "").unwrap();
        let expected = install.path().join("Antigravity IDE.exe");
        let expected_str = expected.to_str().unwrap();

        let cli_cmd = [
            std::ffi::OsString::from(expected_str),
            cli.as_os_str().to_os_string(),
            std::ffi::OsString::from("--wait"),
        ];
        let cli_candidate =
            read_restart_candidate(expected_str, Some(expected_str), identity(2), |_| {
                read_non_linux_argv(&cli_cmd, expected_str, || Some(false))
            });
        assert!(matches!(cli_candidate, RestartCandidate::Unrelated));

        let gui_cmd = [
            std::ffi::OsString::from(expected_str),
            std::ffi::OsString::from("--remote-debugging-port=9222"),
        ];
        let gui_candidate =
            read_restart_candidate(expected_str, Some(expected_str), identity(1), |_| {
                read_non_linux_argv(&gui_cmd, expected_str, || Some(false))
            });
        let (selected, debug) =
            select_profile_debug_args([cli_candidate, gui_candidate], "default", true, Some(1))
                .unwrap();
        assert_eq!(selected.pid, 1);
        assert_eq!(debug.port, 9222);
    }

    #[test]
    fn macos_owned_pid_filter_excludes_other_users_before_argv_reads() {
        let lines = " 502 10 /usr/bin/a\n 501 11 /Applications/Antigravity.app/Contents/MacOS/Antigravity\n 502 12 /usr/bin/b\n 501 13\n";
        let pids: Vec<u32> = parse_macos_owned_candidates(lines, 501)
            .into_iter()
            .map(|(pid, _)| pid)
            .collect();
        assert_eq!(pids, vec![11, 13]);
    }

    #[test]
    fn a_missing_refresh_entry_or_empty_argv_is_skipped_only_after_confirmed_exit() {
        for (exited, selected) in [(Some(true), true), (Some(false), false), (None, false)] {
            let candidates = [
                missing_restart_candidate(exited),
                alive(1, "antigravity", &["--remote-debugging-port=9222"]),
            ];
            assert_eq!(
                select_profile_main(candidates, "default", true, Some(1)).is_some(),
                selected,
            );
            let empty_argv =
                read_restart_candidate("antigravity", Some("antigravity"), identity(2), |_| {
                    read_non_linux_argv(&[], "antigravity", || exited)
                });
            assert_eq!(
                select_profile_main(
                    [
                        empty_argv,
                        alive(1, "antigravity", &["--remote-debugging-port=9222"])
                    ],
                    "default",
                    true,
                    Some(1),
                )
                .is_some(),
                selected,
            );
        }
    }

    #[test]
    fn a_replacement_process_cannot_reuse_the_saved_identity_but_argv_is_read_fresh() {
        let previous = identity(42);
        let main = |current| {
            RestartCandidate::Alive(
                current,
                ["antigravity", "-remote-debugging-port=9333"]
                    .map(String::from)
                    .to_vec(),
            )
        };
        let selected = |current| {
            let (current, argv) =
                select_profile_main([main(current)], "default", true, Some(previous.pid))?;
            previous
                .matches(current)
                .then(|| SafeDebugArgs::parse(&argv[1..]).unwrap().port)
        };
        assert_eq!(selected(previous), Some(9333));
        assert_eq!(selected(identity(43)), None);
        assert_eq!(
            selected(AntigravityRestartTarget {
                start_time: Some(124),
                ..previous
            }),
            None
        );
        assert_eq!(
            selected(AntigravityRestartTarget {
                start_time: None,
                ..previous
            }),
            None
        );
    }

    #[test]
    fn exited_renderer_does_not_hide_the_live_main_but_unreadable_candidates_do() {
        let exe = "antigravity";
        let main = || alive(1, exe, &["--remote-debugging-port=9222"]);
        let candidates = [
            main(),
            RestartCandidate::Exited,
            RestartCandidate::Unrelated,
        ];
        let (identity, debug) =
            select_profile_debug_args(candidates, "default", true, Some(1)).unwrap();
        assert_eq!(
            identity,
            AntigravityRestartTarget {
                pid: 1,
                start_time: Some(123)
            }
        );
        assert_eq!(debug.port, 9222);
        assert!(select_profile_debug_args(
            [main(), RestartCandidate::Unreadable],
            "default",
            true,
            Some(1),
        )
        .is_none());
        assert!(select_profile_debug_args(
            [main(), RestartCandidate::Exited],
            "default",
            true,
            Some(2),
        )
        .is_none());
        assert!(
            select_profile_debug_args([main(), alive(2, exe, &[])], "default", true, Some(1),)
                .is_none()
        );
    }

    #[test]
    fn strict_detection_matches_default_main_with_or_without_an_explicit_profile() {
        let path = std::env::temp_dir().join("Antigravity default");
        let path = path.to_str().unwrap();
        let (profile, default) = restart_profile_match(" \t", Some(path.into()), true).unwrap();
        let exe = "antigravity";
        let explicit = format!("--user-data-dir={path}");
        for flags in [
            vec!["--remote-debugging-port=9222"],
            vec!["--remote-debugging-port=9222", &explicit],
        ] {
            assert_eq!(
                select_profile_debug_args([alive(1, exe, &flags)], &profile, default, Some(1))
                    .unwrap()
                    .1
                    .port,
                9222,
            );
        }
        assert!(restart_profile_match("", None, true).is_none());
    }

    #[test]
    fn spaced_macos_bundle_executable_rejects_different_bundled_helpers_without_argv() {
        let expected = "/Applications/Antigravity.app/Contents/MacOS/Antigravity App";
        let preview = "/Applications/Antigravity.app/Contents/MacOS/Antigravity";
        let helper = "/Applications/Antigravity.app/Contents/Frameworks/Helper";
        let port = ["--remote-debugging-port=9222"];
        assert_eq!(
            select_profile_debug_args(
                [
                    alive(1, expected, &port),
                    read_restart_candidate(expected, Some(helper), identity(2), |_| {
                        panic!("a different bundled executable must not need argv");
                    }),
                    read_restart_candidate(expected, Some(preview), identity(3), |_| {
                        panic!("a different bundled executable must not need argv");
                    }),
                ],
                "default",
                true,
                Some(1),
            )
            .unwrap()
            .1
            .port,
            9222
        );
    }

    #[test]
    fn debug_switch_casing_follows_the_platform() {
        let args = [
            "--REMOTE-DEBUGGING-PORT=0",
            "--Remote-Debugging-Address=localhost",
        ]
        .map(String::from);
        assert_eq!(has_antigravity_debug_switch(&args), cfg!(windows));
        if cfg!(windows) {
            assert_eq!(
                SafeDebugArgs::parse(&args).unwrap().into_args(),
                [
                    "--remote-debugging-port=0",
                    "--remote-debugging-address=localhost"
                ]
            );
            assert_eq!(
                merge_preserved_debug_args(&args, &["--remote-debugging-port=9222".into()]),
                args
            );
            let pipe =
                ["--remote-debugging-port=9222", "--REMOTE-DEBUGGING-PIPE"].map(String::from);
            assert!(SafeDebugArgs::parse(&pipe).is_none());
        } else {
            assert!(SafeDebugArgs::parse(&args).is_none());
        }
    }

    #[test]
    fn restores_only_debug_switches_before_separator() {
        let args = [
            "--user-data-dir",
            "dir",
            "--updated",
            "--no-proxy-server",
            "--remote-debugging-port=0",
            "--remote-debugging-address=localhost",
            "--proxy-server=x",
            "workspace",
            "--",
            "--remote-debugging-pipe",
        ]
        .map(String::from);
        assert_eq!(
            SafeDebugArgs::parse(&args).unwrap().into_args(),
            [
                "--remote-debugging-port=0",
                "--remote-debugging-address=localhost"
            ]
        );
        for address in ["127.0.0.1", "localhost", "::1", "[::1]"] {
            let args = [
                "--remote-debugging-port=65535",
                "--remote-debugging-port=65535",
                &format!("--remote-debugging-address={address}"),
            ]
            .map(String::from);
            assert_eq!(SafeDebugArgs::parse(&args).unwrap().port, 65535);
        }
    }

    #[test]
    fn malformed_or_ambiguous_debug_switches_discard_the_group() {
        for raw in [
            "--remote-debugging-port=1 --remote-debugging-port=2",
            "--remote-debugging-address=localhost",
            "--remote-debugging-port=0 --remote-debugging-address=0.0.0.0",
            "--remote-debugging-port=0 --remote-debugging-address=localhost --remote-debugging-address=::1",
            "--remote-debugging-port=0 --remote-debugging-pipe",
            "--remote-debugging-port=65536",
            "--remote-debugging-port=-1",
            "--remote-debugging-port=+1",
            "--remote-debugging-port",
            "--remote-debugging-port=",
            "--remote-debugging-port 9222",
            "--remote-debugging-port=9222 --remote-debugging-address localhost",
            "--remote-debugging-port=0x10",
            "-- --remote-debugging-port=9222",
        ] {
            let args: Vec<_> = raw.split_whitespace().map(str::to_owned).collect();
            assert_eq!(SafeDebugArgs::parse(&args), None, "{raw}");
        }
    }

    #[test]
    fn explicit_debug_configuration_wins_as_a_group() {
        let preserved = ["--remote-debugging-port=0".into()];
        for flag in [PORT, ADDRESS, PIPE] {
            let args = [format!("--{flag}"), "--".into(), "file".into()];
            assert_eq!(merge_preserved_debug_args(&args, &preserved), args);
        }
        let args = ["--reuse-window", "--", "--remote-debugging-pipe"].map(String::from);
        assert_eq!(
            merge_preserved_debug_args(&args, &preserved),
            [
                "--reuse-window",
                "--remote-debugging-port=0",
                "--",
                "--remote-debugging-pipe"
            ]
        );
    }

    #[test]
    fn restart_requires_a_unique_main_process_and_matching_profile() {
        let profile = std::env::temp_dir().join("profile with spaces");
        let other = std::env::temp_dir().join("other profile");
        let dir = normalize_path_for_compare(profile.to_str().unwrap());
        let args = [
            "-user-data-dir".into(),
            profile.to_string_lossy().into_owned(),
        ];
        let conflicting = [
            "--user-data-dir".into(),
            other.to_string_lossy().into_owned(),
        ];
        assert!(main_profile_matches(&args, &dir, false));
        assert!(!main_profile_matches(&args, "wrong-profile", true));
        // Repeated identical normalized absolute profile is unambiguous.
        assert!(main_profile_matches(
            &[args.clone(), args.clone()].concat(),
            &dir,
            false
        ));
        // Conflicting profile flags remain rejected.
        assert!(!main_profile_matches(
            &[args.clone(), conflicting].concat(),
            &dir,
            false
        ));
        assert!(main_profile_matches(&[], &dir, true));
        assert!(!main_profile_matches(&[], &dir, false));
        assert!(!main_profile_matches(
            &["-type=renderer".into()],
            &dir,
            true
        ));
        assert!(!main_profile_matches(
            &["--user-data-dir".into()],
            &dir,
            true
        ));
    }

    #[test]
    fn preserved_debug_args_are_not_merged_when_extra_args_redirect_profile() {
        let default_dir = std::env::temp_dir().join("ag-default-profile");
        let profile_a = std::env::temp_dir().join("ag-profile-a");
        let profile_b = std::env::temp_dir().join("ag-profile-b");
        let default_str = default_dir.to_string_lossy().into_owned();
        let a_str = profile_a.to_string_lossy().into_owned();
        let b_str = profile_b.to_string_lossy().into_owned();

        assert!(launch_profile_matches_snapshot_source(
            "",
            Some(&default_str),
            &["--disable-gpu".into()],
            false,
        ));
        assert!(!launch_profile_matches_snapshot_source(
            "",
            Some(&default_str),
            &[format!("--user-data-dir={b_str}")],
            false,
        ));
        assert!(launch_profile_matches_snapshot_source(
            "",
            Some(&default_str),
            &[format!("--user-data-dir={default_str}")],
            false,
        ));
        assert!(!launch_profile_matches_snapshot_source(
            &a_str,
            Some(&default_str),
            &["--user-data-dir".into(), b_str.clone()],
            false,
        ));
        assert!(!launch_profile_matches_snapshot_source(
            &a_str,
            Some(&default_str),
            &["--user-data-dir=relative/profile".into()],
            false,
        ));
        assert!(!launch_profile_matches_snapshot_source(
            &a_str,
            Some(&default_str),
            &["--user-data-dir".into()],
            false,
        ));
        // Managed Desktop (Windows named / macOS managed) forces profile A and strips overrides.
        assert!(launch_profile_matches_snapshot_source(
            &a_str,
            Some(&default_str),
            &[format!("--user-data-dir={b_str}")],
            true,
        ));
    }

    #[test]
    fn linux_first_pass_preserves_unreadable_same_user_target_candidates_for_fail_closed() {
        let expected = "/opt/Antigravity/antigravity-desktop";
        let perm_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let gone_err = std::io::Error::new(std::io::ErrorKind::NotFound, "exited");
        let matching_status = "Name:\tantigravity-des\nUid:\t1000\t1000\t1000\t1000\n";
        let electron_status = "Name:\telectron32\nUid:\t1000\t1000\t1000\t1000\n";
        let other_user_status = "Name:\tantigravity-des\nUid:\t1001\t1001\t1001\t1001\n";
        let unrelated_status = "Name:\tfirefox\nUid:\t1000\t1000\t1000\t1000\n";

        assert!(!linux_unreadable_exe_is_candidate(
            &gone_err,
            Ok(matching_status),
            Some(1000),
            1000,
            expected,
        ));
        assert!(linux_unreadable_exe_is_candidate(
            &perm_err,
            Ok(matching_status),
            Some(0),
            1000,
            expected,
        ));
        assert!(linux_unreadable_exe_is_candidate(
            &perm_err,
            Ok(electron_status),
            Some(0),
            1000,
            expected,
        ));
        assert!(!linux_unreadable_exe_is_candidate(
            &perm_err,
            Ok(other_user_status),
            Some(1001),
            1000,
            expected,
        ));
        assert!(!linux_unreadable_exe_is_candidate(
            &perm_err,
            Ok(unrelated_status),
            Some(1000),
            1000,
            expected,
        ));
        let denied_status = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert!(linux_unreadable_exe_is_candidate(
            &perm_err,
            Err(&denied_status),
            Some(1000),
            1000,
            expected,
        ));
        assert!(!linux_unreadable_exe_is_candidate(
            &perm_err,
            Err(&denied_status),
            Some(1001),
            1000,
            expected,
        ));
        // When an unreadable candidate joins a readable main process, selection fails closed.
        assert_eq!(
            select_profile_main_probe(
                [
                    alive(1, expected, &["--remote-debugging-port=9222"]),
                    RestartCandidate::Unreadable,
                ],
                "default",
                true,
                None,
            ),
            RestartMainProbe::Indeterminate
        );
    }

    #[test]
    fn macos_first_pass_retains_unreadable_same_name_candidates() {
        let mac_expected = "/Applications/Antigravity.app/Contents/MacOS/Antigravity";
        let ps = concat!(
            "  501 100 /Applications/Antigravity.app/Contents/MacOS/Antigravity\n",
            "  501 101 /Applications/Antigravity.app/Contents/MacOS/Antigravity\n",
            "  501 102 /Applications/Safari.app/Contents/MacOS/Safari\n",
            "  502 103 /Applications/Antigravity.app/Contents/MacOS/Antigravity\n",
        );
        let owned = parse_macos_owned_candidates(ps, 501);
        assert_eq!(owned.len(), 3);
        let mac_kept: Vec<u32> = owned
            .into_iter()
            .filter_map(|(pid, comm)| {
                let exe = (pid == 100).then_some(mac_expected);
                match exe {
                    Some(exe) => (exe == mac_expected).then_some(pid),
                    None => macos_unreadable_exe_is_candidate(&comm, mac_expected).then_some(pid),
                }
            })
            .collect();
        assert_eq!(mac_kept, vec![100, 101]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_first_pass_retains_unreadable_same_name_candidates() {
        let win_expected = r"c:\apps\antigravity\antigravity.exe";
        assert!(windows_candidate_exe_or_name_matches(
            win_expected,
            Some(r"C:\Apps\Antigravity\Antigravity.exe"),
            "Antigravity.exe",
            Some(true),
        ));
        assert!(windows_candidate_exe_or_name_matches(
            win_expected,
            None,
            "Antigravity.exe",
            Some(true),
        ));
        assert!(windows_candidate_exe_or_name_matches(
            win_expected,
            None,
            "Antigravity.exe",
            None,
        ));
        assert!(!windows_candidate_exe_or_name_matches(
            win_expected,
            None,
            "Antigravity.exe",
            Some(false),
        ));
        assert!(!windows_candidate_exe_or_name_matches(
            win_expected,
            None,
            "svchost.exe",
            Some(true),
        ));
    }

    #[test]
    fn posix_exact_paths_do_not_trim_trailing_spaces_for_profiles_or_executables() {
        let clean = normalize_os_path_exact_inner("/tmp/ag", true).unwrap();
        let trailing_space = normalize_os_path_exact_inner("/tmp/ag ", true).unwrap();
        assert_eq!(clean, "/tmp/ag");
        assert_eq!(trailing_space, "/tmp/ag ");
        assert_ne!(clean, trailing_space);
        assert_eq!(
            normalize_os_path_exact_inner("/tmp/ag/", true).as_deref(),
            Some("/tmp/ag")
        );

        // Two POSIX executables differing only by a trailing space stay distinct in
        // both first-pass candidate matching and second-pass candidate verification.
        let exe_a = normalize_os_path_exact_inner("/opt/ag/antigravity-ide", true).unwrap();
        let exe_b = normalize_os_path_exact_inner("/opt/ag/antigravity-ide ", true).unwrap();
        assert_ne!(exe_a, exe_b);
        assert!(!restart_executable_can_match(&exe_a, &exe_b));
        assert!(!linux_restart_executable_paths_match(&exe_a, &exe_b));
        assert!(linux_restart_executable_paths_match(
            "/opt/ag/bin/antigravity-ide",
            "/opt/ag/antigravity-ide",
        ));
        assert!(!linux_restart_executable_paths_match(
            "/opt/ag /bin/antigravity-ide",
            "/opt/ag/antigravity-ide",
        ));
        assert!(matches!(
            read_restart_candidate(&exe_a, Some(&exe_b), identity(1), |_| {
                panic!("mismatched trailing-space executable must not read argv");
            }),
            RestartCandidate::Unrelated
        ));

        // Unresolvable relative `--user-data-dir` returns None instead of mapping to default.
        assert_eq!(
            effective_antigravity_user_data_dir(
                "",
                &["--user-data-dir=relative/dir".into()],
                false
            ),
            None
        );

        #[cfg(unix)]
        {
            let root = tempfile::tempdir().unwrap();
            let dir_a = root.path().join("ag");
            let dir_b = root.path().join("ag ");
            std::fs::create_dir(&dir_a).unwrap();
            std::fs::create_dir(&dir_b).unwrap();
            let target = normalize_os_path_exact(dir_a.to_str().unwrap()).unwrap();
            let args_b = [format!("--user-data-dir={}", dir_b.to_str().unwrap())];
            assert!(!main_profile_matches(&args_b, &target, false));
            assert_eq!(
                effective_antigravity_user_data_dir("", &args_b, false),
                Some(dir_b.to_str().unwrap())
            );

            let bin_a = root.path().join("antigravity-ide");
            let bin_b = root.path().join("antigravity-ide ");
            std::fs::write(&bin_a, b"").unwrap();
            std::fs::write(&bin_b, b"").unwrap();
            let norm_a = normalize_os_path_exact(bin_a.to_str().unwrap()).unwrap();
            let norm_b = normalize_os_path_exact(bin_b.to_str().unwrap()).unwrap();
            assert_ne!(norm_a, norm_b);
            assert!(!restart_executable_can_match(&norm_a, &norm_b));
        }
    }

    #[test]
    fn strict_mode_default_pid_match_target_still_requires_explicit_directory() {
        let default_dir = std::env::temp_dir().join("Antigravity default");
        let default_str = default_dir.to_string_lossy().into_owned();
        assert!(build_user_data_dir_match_target(None, Some(default_str.clone()), false).is_none());
        let explicit =
            build_user_data_dir_match_target(Some(&default_str), Some(default_str.clone()), false);
        assert_eq!(
            explicit,
            Some((normalize_path_for_compare(&default_str), true))
        );
    }

    #[test]
    fn composer_session_token_probe_reads_live_process_environment() {
        let pid = std::process::id();
        let start_time = antigravity_process_start_time(pid);
        assert_eq!(
            probe_antigravity_composer_session_token(pid, start_time),
            ComposerSessionTokenProbe::Absent
        );
        assert_eq!(
            parse_composer_session_token_from_environ(&[]),
            ComposerSessionTokenProbe::Unreadable
        );
        assert_eq!(
            parse_composer_session_token_from_environ(&[
                std::ffi::OsString::from("PATH=/usr/bin"),
                std::ffi::OsString::from("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION=session-abc"),
            ]),
            ComposerSessionTokenProbe::Present("session-abc".into())
        );

        let unique = RestartMainProbe::Unique(
            identity(77),
            vec![
                "Antigravity".into(),
                "--remote-debugging-address=127.0.0.1".into(),
                "--remote-debugging-port=54321".into(),
            ],
        );
        assert_eq!(
            classify_desktop_port_owner_with_session(
                RestartMainProbe::Unique(
                    identity(77),
                    vec![
                        "Antigravity".into(),
                        "--remote-debugging-address=127.0.0.1".into(),
                        "--remote-debugging-port=54321".into(),
                    ],
                ),
                54321,
                Some("tok-expected"),
                |_, _| ComposerSessionTokenProbe::Present("tok-expected".into()),
            ),
            DesktopPortOwnerProbe::Found {
                pid: 77,
                start_time: Some(123),
            }
        );
        assert_eq!(
            classify_desktop_port_owner_with_session(
                unique,
                54321,
                Some("tok-expected"),
                |_, _| ComposerSessionTokenProbe::Absent,
            ),
            DesktopPortOwnerProbe::ConfirmedAbsent
        );
        assert_eq!(
            classify_desktop_port_owner_with_session(
                RestartMainProbe::Unique(
                    identity(77),
                    vec![
                        "Antigravity".into(),
                        "--remote-debugging-address=127.0.0.1".into(),
                        "--remote-debugging-port=54321".into(),
                    ],
                ),
                54321,
                Some("tok-expected"),
                |_, _| ComposerSessionTokenProbe::Unreadable,
            ),
            DesktopPortOwnerProbe::Indeterminate
        );
    }

    #[test]
    fn linux_profile_extraction_stops_at_separator_matching_restart_snapshot() {
        let tokens = [
            "/opt/ag/antigravity-ide",
            "--remote-debugging-port=9222",
            "--",
            "--user-data-dir=/tmp/positional-not-profile",
        ]
        .map(String::from);
        assert_eq!(extract_user_data_dir_from_tokens(&tokens), None);
        assert!(main_profile_matches(
            &tokens[1..],
            "/home/u/.config/Antigravity",
            true
        ));

        let explicit_tokens = [
            "/opt/ag/antigravity-ide",
            "--user-data-dir=/tmp/first",
            "--user-data-dir=/tmp/second",
            "--",
            "--user-data-dir=/tmp/after-sep",
        ]
        .map(String::from);
        assert_eq!(
            extract_user_data_dir_from_tokens(&explicit_tokens).as_deref(),
            Some("/tmp/second")
        );

        // A bare `--user-data-dir` immediately preceding `--` must never swallow `--`
        // or match a positional `--user-data-dir=...` argument after `--`.
        let bare_before_sep = [
            "/opt/ag/antigravity-ide",
            "--user-data-dir",
            "--",
            "--user-data-dir=/profiles/B",
        ]
        .map(String::from);
        assert_eq!(extract_user_data_dir_from_tokens(&bare_before_sep), None);
        let matched_b = collect_matching_pids_by_user_data_dir(
            &[(42, extract_user_data_dir_from_tokens(&bare_before_sep))],
            &normalize_path_for_compare("/profiles/B"),
            false,
        );
        assert!(matched_b.is_empty());

        let actual_then_bare_before_sep = [
            "/opt/ag/antigravity-ide",
            "--user-data-dir=/tmp/actual",
            "--user-data-dir",
            "--",
            "--user-data-dir=/tmp/other",
        ]
        .map(String::from);
        assert_eq!(
            extract_user_data_dir_from_tokens(&actual_then_bare_before_sep).as_deref(),
            Some("/tmp/actual")
        );
    }

    #[cfg(unix)]
    #[test]
    fn posix_symlink_to_trailing_space_profile_matches_exact_directory_only() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let clean_dir = root.path().join("ag");
        let space_dir = root.path().join("ag ");
        let link = root.path().join("current");
        std::fs::create_dir(&clean_dir).unwrap();
        std::fs::create_dir(&space_dir).unwrap();
        symlink(&space_dir, &link).unwrap();

        let link_str = link.to_str().unwrap();
        let (target, allow_none) = restart_profile_match(link_str, None, true).unwrap();
        assert!(!allow_none);
        assert_eq!(
            target,
            normalize_os_path_exact(space_dir.to_str().unwrap()).unwrap()
        );

        let space_args = [format!("--user-data-dir={}", space_dir.to_str().unwrap())];
        let clean_args = [format!("--user-data-dir={}", clean_dir.to_str().unwrap())];
        assert!(main_profile_matches(&space_args, &target, false));
        assert!(!main_profile_matches(&clean_args, &target, false));
        assert_eq!(
            effective_antigravity_user_data_dir(space_dir.to_str().unwrap(), &[], true),
            Some(space_dir.to_str().unwrap())
        );
    }

    #[test]
    fn port_owner_probe_requires_verified_client_pid_to_own_listening_socket() {
        let unique = || {
            RestartMainProbe::Unique(
                identity(77),
                vec![
                    "Antigravity".into(),
                    "--remote-debugging-address=127.0.0.1".into(),
                    "--remote-debugging-port=54321".into(),
                ],
            )
        };
        // Even if the client is running with matching argv and session token, another
        // process holding the listening port must be classified as ConfirmedAbsent.
        assert_eq!(
            classify_desktop_port_owner_with_session_and_listener(
                unique(),
                54321,
                Some("tok:54321"),
                |_, _| ComposerSessionTokenProbe::Present("tok:54321".into()),
                |_, _| ListeningPortOwnerProbe::OwnedByOther,
            ),
            DesktopPortOwnerProbe::ConfirmedAbsent
        );
        // If no process is listening yet, defer via Indeterminate instead of returning Found.
        assert_eq!(
            classify_desktop_port_owner_with_session_and_listener(
                unique(),
                54321,
                Some("tok:54321"),
                |_, _| ComposerSessionTokenProbe::Present("tok:54321".into()),
                |_, _| ListeningPortOwnerProbe::NotListening,
            ),
            DesktopPortOwnerProbe::Indeterminate
        );
        assert_eq!(
            classify_desktop_port_owner_with_session_and_listener(
                unique(),
                54321,
                Some("tok:54321"),
                |_, _| ComposerSessionTokenProbe::Present("tok:54321".into()),
                |_, _| ListeningPortOwnerProbe::Owned,
            ),
            DesktopPortOwnerProbe::Found {
                pid: 77,
                start_time: Some(123),
            }
        );

        // Verify Linux /proc/net/tcp + fd inode parser and macOS lsof listener parser.
        let sample_proc_tcp = concat!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n",
            "   0: 0100007F:D431 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 98765 1 0000000000000000 100 0 0 10 0\n",
            "   1: 0100007F:2406 00000000:0000 01 00000000:00000000 00:00000000 00000000  1000        0 11111 1 0000000000000000 100 0 0 10 0\n",
        );
        let inodes = linux_proc_net_tcp_listening_inodes(sample_proc_tcp, 54321);
        assert_eq!(inodes, vec![98765]);
        assert!(linux_fd_targets_own_socket_inode(
            ["pipe:[12]", "socket:[98765]"],
            &inodes
        ));
        assert!(!linux_fd_targets_own_socket_inode(
            ["socket:[11111]"],
            &inodes
        ));

        let sample_lsof = "p77\nn127.0.0.1:54321\np88\nn192.168.1.2:54321\n";
        assert_eq!(parse_macos_lsof_tcp_listeners(sample_lsof, 54321), vec![77]);

        #[cfg(target_os = "windows")]
        {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let bound_port = listener.local_addr().unwrap().port();
            assert_eq!(
                probe_loopback_tcp_listener_owned_by_pid(std::process::id(), bound_port),
                ListeningPortOwnerProbe::Owned
            );
            assert_eq!(
                probe_loopback_tcp_listener_owned_by_pid(u32::MAX - 1, bound_port),
                ListeningPortOwnerProbe::OwnedByOther
            );
            drop(listener);
            assert_eq!(
                probe_loopback_tcp_listener_owned_by_pid(std::process::id(), bound_port),
                ListeningPortOwnerProbe::NotListening
            );
        }
    }

    #[test]
    fn resolve_launch_profile_aligns_shared_overrides_and_rejects_conflicting_local_overrides() {
        let (default_dir, stored_dir, override_dir) = if cfg!(windows) {
            (
                r"C:\Users\demo\AppData\Roaming\Antigravity",
                r"C:\profiles\ManagedA",
                r"C:\profiles\OverrideB",
            )
        } else {
            (
                "/home/demo/.config/Antigravity",
                "/profiles/ManagedA",
                "/profiles/OverrideB",
            )
        };
        let extra = vec![format!("--user-data-dir={override_dir}")];

        // Shared credentials (or unbound) IDE aligns effective_dir and snapshot_profile to override_dir.
        let shared = resolve_antigravity_launch_profile(
            SwitchTarget::Ide,
            stored_dir,
            default_dir,
            &extra,
            false,
            false,
        )
        .unwrap();
        assert_eq!(shared.effective_dir, override_dir);
        assert_eq!(shared.snapshot_profile, override_dir);

        // Local-credential injection rejects conflicting --user-data-dir overrides before closing.
        let conflict = resolve_antigravity_launch_profile(
            SwitchTarget::Ide,
            stored_dir,
            default_dir,
            &extra,
            false,
            true,
        );
        assert!(conflict.is_err());

        // Default local-credential Desktop switch rejects conflicting --user-data-dir override.
        let default_conflict = resolve_antigravity_launch_profile(
            SwitchTarget::Desktop,
            "",
            default_dir,
            &extra,
            false,
            true,
        );
        assert!(default_conflict.is_err());

        // Relative/unresolvable --user-data-dir is rejected before closing.
        let relative = resolve_antigravity_launch_profile(
            SwitchTarget::Ide,
            "",
            default_dir,
            &["--user-data-dir=relative/path".to_string()],
            false,
            false,
        );
        assert!(relative.is_err());
    }
}
