//! Preserve a verified main process's loopback debugging options on restart.

use super::{
    collect_antigravity_legacy_process_entries,
    collect_antigravity_process_entries_for_managed_dirs, normalize_path_for_compare,
    resolve_antigravity_launch_path, resolve_antigravity_legacy_launch_path,
    select_main_pids_by_target_dirs,
};
use std::{collections::HashSet, net::IpAddr, path::Path};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AntigravityRestartClient {
    Ide,
    Desktop,
}

fn switches(args: &[String]) -> &[String] {
    let end = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    &args[..end]
}

fn parse_switch(arg: &str) -> Option<(String, Option<&str>)> {
    let raw = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-'));
    #[cfg(target_os = "windows")]
    let raw = raw.or_else(|| arg.strip_prefix('/'));
    let raw = raw?;
    let (name, value) = raw
        .split_once('=')
        .map_or((raw, None), |(name, value)| (name, Some(value)));
    #[cfg(target_os = "windows")]
    let name = name.to_ascii_lowercase();
    #[cfg(not(target_os = "windows"))]
    let name = name.to_owned();
    Some((name, value))
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn has_profile_override(args: &[String]) -> bool {
    switches(args)
        .iter()
        .filter_map(|arg| parse_switch(arg))
        .any(|(name, _)| name == "user-data-dir")
}

#[cfg(test)]
#[test]
fn taskbar_grouping_respects_profiles_and_the_positional_separator() {
    assert!(has_profile_override(&["--user-data-dir=C:\\Named".into()]));
    #[cfg(target_os = "windows")]
    assert!(has_profile_override(&["/USER-DATA-DIR".into(), "C:\\Named".into()]));
    assert!(!has_profile_override(&["--".into(), "--user-data-dir=file".into()]));
    assert!(!has_profile_override(&["--remote-debugging-port=4567".into()]));
}

fn has_explicit_debug_or_profile(args: &[String]) -> bool {
    switches(args)
        .iter()
        .filter_map(|arg| parse_switch(arg))
        .any(|(name, _)| {
            matches!(
                name.as_str(),
                "remote-debugging-port"
                    | "remote-debugging-address"
                    | "remote-debugging-pipe"
                    | "user-data-dir"
            )
        })
}

pub(crate) fn merge_antigravity_restart_debug_args(
    mut extra_args: Vec<String>,
    preserved: Vec<String>,
) -> Vec<String> {
    if !preserved.is_empty() && !has_explicit_debug_or_profile(&extra_args) {
        let end = switches(&extra_args).len();
        extra_args.splice(end..end, preserved);
    }
    extra_args
}

fn unique_closing_pid(
    entries: &[(u32, Option<String>)],
    profile: &str,
    default_profile: &str,
) -> Option<u32> {
    let profile = normalize_path_for_compare(profile);
    if profile.is_empty() {
        return None;
    }
    let targets = HashSet::from([profile]);
    let mut pids = select_main_pids_by_target_dirs(entries, &targets, Some(default_profile));
    pids.sort_unstable();
    pids.dedup();
    match pids.as_slice() {
        [pid] if *pid != 0 => Some(*pid),
        _ => None,
    }
}

// An unreadable or contradictory argv must not become an implicit default profile.
fn main_profile_matches(args: &[String], profile: &str, default_profile: &str) -> bool {
    let target = normalize_path_for_compare(profile);
    let mut directory = None;
    let mut args = switches(args).iter();
    while let Some(arg) = args.next() {
        let Some((name, value)) = parse_switch(arg) else {
            continue;
        };
        match name.as_str() {
            "type"
            | "utility-sub-type"
            | "node-ipc"
            | "crashpad-handler"
            | "clientProcessId"
            | "clientprocessid"
            | "ms-enable-electron-run-as-node" => return false,
            "user-data-dir" => {
                let Some(value) = value.or_else(|| args.next().map(String::as_str)) else {
                    return false;
                };
                if value.trim() != value || !Path::new(value).is_absolute() {
                    return false;
                }
                if normalize_path_for_compare(value) != target {
                    return false;
                }
                directory = Some(value);
            }
            _ => {}
        }
    }
    directory.is_some() || target == normalize_path_for_compare(default_profile)
}

fn safe_debug_args(args: &[String], client: AntigravityRestartClient) -> Option<Vec<String>> {
    let switches = switches(args);
    // Older Cockpit launches carry no provenance marker. Treat the exact pair
    // inserted by Composer as temporary even after Cockpit itself has restarted.
    if client == AntigravityRestartClient::Desktop
        && switches.windows(2).any(|pair| {
            pair[0] == "--remote-debugging-address=127.0.0.1"
                && pair[1].starts_with("--remote-debugging-port=")
        })
    {
        return None;
    }
    let mut port = None;
    let mut address = None;
    for (name, value) in switches.iter().filter_map(|arg| parse_switch(arg)) {
        match name.as_str() {
            "remote-debugging-pipe" => return None,
            "remote-debugging-port" => {
                let value = value?;
                if !value.bytes().all(|b| b.is_ascii_digit())
                    || port.replace(value.parse::<u16>().ok()?).is_some()
                {
                    return None;
                }
            }
            "remote-debugging-address" => {
                let value = value?;
                let ip = value
                    .strip_prefix('[')
                    .and_then(|value| value.strip_suffix(']'))
                    .unwrap_or(value);
                if !(value == "localhost" || ip.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()))
                    || address.replace(value).is_some()
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    let mut args = vec![format!("--remote-debugging-port={}", port?)];
    if let Some(address) = address {
        args.push(format!("--remote-debugging-address={address}"));
    }
    Some(args)
}

fn capture_debug_args(
    client: AntigravityRestartClient,
    profile: &str,
    default_profile: &str,
) -> Option<Vec<String>> {
    let launch_path = match client {
        AntigravityRestartClient::Ide => resolve_antigravity_launch_path(),
        AntigravityRestartClient::Desktop => resolve_antigravity_legacy_launch_path(),
    }
    .ok()?;
    let entries = match client {
        AntigravityRestartClient::Ide => collect_antigravity_process_entries_for_managed_dirs(
            &[profile.to_owned()],
            Some(default_profile),
        ),
        AntigravityRestartClient::Desktop => collect_antigravity_legacy_process_entries(),
    };
    let pid = Pid::from_u32(unique_closing_pid(&entries, profile, default_profile)?);
    let own_pid = Pid::from_u32(std::process::id());
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid, own_pid]),
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always)
            .with_user(UpdateKind::Always),
    );
    let process = system.process(pid)?;
    let own_process = system.process(own_pid)?;
    if process.user_id()? != own_process.user_id()? {
        return None;
    }
    #[cfg(target_os = "windows")]
    if process.session_id()? != own_process.session_id()? {
        return None;
    }
    let expected = launch_path.to_str()?;
    let actual = process.exe()?.to_str()?;
    let args = process
        .cmd()
        .get(1..)?
        .iter()
        .map(|arg| arg.to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    #[cfg(target_os = "linux")]
    let executable_matches = super::antigravity_executable_paths_match(expected, actual);
    #[cfg(not(target_os = "linux"))]
    let executable_matches =
        normalize_path_for_compare(expected) == normalize_path_for_compare(actual);
    if !executable_matches || !main_profile_matches(&args, profile, default_profile) {
        return None;
    }
    safe_debug_args(&args, client)
}

pub(crate) fn capture_antigravity_restart_debug_args(
    client: AntigravityRestartClient,
    profile: &str,
) -> Vec<String> {
    let default_profile = match client {
        AntigravityRestartClient::Ide => crate::modules::instance::get_default_user_data_dir(),
        AntigravityRestartClient::Desktop => {
            crate::modules::antigravity_paths::legacy_default_user_data_dir()
        }
    };
    let Ok(default_profile) = default_profile else {
        return Vec::new();
    };
    let Some(default_profile) = default_profile.to_str() else {
        return Vec::new();
    };
    capture_debug_args(client, profile, default_profile).unwrap_or_default()
}

pub(crate) async fn antigravity_restart_args(
    client: AntigravityRestartClient,
    profile: String,
    extra_args: Vec<String>,
) -> Vec<String> {
    if has_explicit_debug_or_profile(&extra_args) {
        return extra_args;
    }
    let preserved = tokio::task::spawn_blocking(move || {
        capture_antigravity_restart_debug_args(client, &profile)
    })
    .await
    .unwrap_or_default();
    merge_antigravity_restart_debug_args(extra_args, preserved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn only_valid_loopback_debug_switches_are_preserved() {
        let args = strings(&[
            "--remote-debugging-port=9222",
            "--remote-debugging-address=[::1]",
            "--proxy-server=old-proxy",
            "--",
            "--remote-debugging-address=0.0.0.0",
        ]);
        assert_eq!(
            safe_debug_args(&args, AntigravityRestartClient::Ide),
            Some(args[..2].to_vec())
        );
        for invalid in [
            strings(&["--remote-debugging-port", "9222"]),
            strings(&["--remote-debugging-port=65536"]),
            strings(&[
                "--remote-debugging-port=9222",
                "--remote-debugging-address=0.0.0.0",
            ]),
            strings(&[
                "--remote-debugging-port=9222",
                "--remote-debugging-port=9333",
            ]),
            strings(&["--remote-debugging-port=9222", "--remote-debugging-pipe"]),
        ] {
            assert!(safe_debug_args(&invalid, AntigravityRestartClient::Ide).is_none());
        }
    }

    #[test]
    fn explicit_debug_or_profile_switches_take_priority() {
        let inherited = strings(&["--remote-debugging-port=9222"]);
        for flag in [
            "--remote-debugging-pipe",
            "--remote-debugging-address=localhost",
            "--user-data-dir",
        ] {
            let extra = strings(&[flag, "--", "file"]);
            assert_eq!(
                merge_antigravity_restart_debug_args(extra.clone(), inherited.clone()),
                extra
            );
        }
        let extra = strings(&["--", "file"]);
        assert_eq!(
            merge_antigravity_restart_debug_args(extra, inherited),
            strings(&["--remote-debugging-port=9222", "--", "file"])
        );
    }

    #[test]
    fn composer_generated_debug_pair_is_never_inherited_by_desktop() {
        let args = strings(&[
            "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=49152",
        ]);
        assert!(safe_debug_args(&args, AntigravityRestartClient::Desktop).is_none());
        let args = strings(&[
            "--remote-debugging-port=9222",
            "--remote-debugging-address=127.0.0.1",
        ]);
        assert_eq!(
            safe_debug_args(&args, AntigravityRestartClient::Desktop),
            Some(args)
        );
    }

    #[test]
    fn restart_requires_one_closing_main_process_for_the_actual_profile() {
        let root = tempfile::tempdir().unwrap();
        let default = root.path().join("default");
        let managed = root.path().join("managed profile");
        let default = default.to_str().unwrap();
        let managed = managed.to_str().unwrap();
        let mut entries = vec![(42, None), (43, Some(managed.into()))];
        assert_eq!(unique_closing_pid(&entries, managed, default), Some(43));
        entries.push((44, Some(managed.into())));
        assert_eq!(unique_closing_pid(&entries, managed, default), None);
        assert!(!main_profile_matches(&[], managed, default));
        assert!(main_profile_matches(
            &strings(&["--user-data-dir", managed]),
            managed,
            default
        ));
        assert!(!main_profile_matches(
            &strings(&["--user-data-dir", managed, "--type=renderer"]),
            managed,
            default
        ));
        assert!(!main_profile_matches(
            &strings(&["--user-data-dir", default]),
            managed,
            default
        ));
        assert!(!main_profile_matches(
            &strings(&["--user-data-dir"]),
            default,
            default
        ));
    }
}
