use super::common::{match_saved_window, same_path, ssh_route, SavedWindow, SshRoute};
#[cfg(target_os = "macos")]
use super::common::{saved_windows, ActiveTarget};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "macos")]
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const MAX_ANCESTOR_DEPTH: usize = 12;

#[cfg(target_os = "macos")]
pub(super) fn active_targets() -> Vec<ActiveTarget> {
    let Some(windows) = saved_windows() else {
        return Vec::new();
    };
    let configured_app = crate::modules::process::resolve_antigravity_legacy_launch_path().ok();
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let mut targets: Vec<_> = system
        .processes()
        .values()
        .filter_map(|process| {
            target_for_process(process, &system, configured_app.as_deref(), &windows)
        })
        .filter(|target| {
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, target.socks_port)),
                std::time::Duration::from_millis(100),
            )
            .is_ok()
        })
        .collect();
    targets.sort_by(|left, right| left.label.cmp(&right.label).then(left.id.cmp(&right.id)));
    targets.dedup_by(|left, right| left.id == right.id);
    targets
}

#[cfg(target_os = "macos")]
fn target_for_process(
    process: &Process,
    system: &System,
    configured_app: Option<&Path>,
    windows: &[SavedWindow],
) -> Option<ActiveTarget> {
    let ssh = process.exe()?;
    let ancestors = collect_ancestor_exes(process, system);
    let ancestor_refs: Vec<&Path> = ancestors.iter().map(PathBuf::as_path).collect();
    let matched =
        match_process_target(ssh, process.cmd(), &ancestor_refs, configured_app, windows)?;
    Some(ActiveTarget::new(
        matched.id,
        matched.label,
        matched.route.socks_port,
        ssh.to_owned(),
        matched.app,
        matched.route,
    ))
}

#[cfg(target_os = "macos")]
fn collect_ancestor_exes(process: &Process, system: &System) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut seen: Vec<Pid> = vec![process.pid()];
    let mut current_pid = process.parent();
    for _ in 0..MAX_ANCESTOR_DEPTH {
        let Some(pid) = current_pid else {
            break;
        };
        if seen.contains(&pid) {
            break;
        }
        seen.push(pid);
        let Some(ancestor) = system.process(pid) else {
            break;
        };
        let Some(exe) = ancestor.exe() else {
            break;
        };
        result.push(exe.to_owned());
        current_pid = ancestor.parent();
    }
    result
}

struct MatchedTarget {
    id: String,
    label: String,
    app: PathBuf,
    route: SshRoute,
}

fn is_ssh_executable(path: &Path) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ssh"))
}

fn bundle_root_with_contents(exe: &Path) -> Option<PathBuf> {
    let mut prefix = PathBuf::new();
    let mut components = exe.components().peekable();
    while let Some(component) = components.next() {
        prefix.push(component.as_os_str());
        if let Component::Normal(name) = component {
            let is_app = Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
            if is_app
                && matches!(
                    components.peek(),
                    Some(Component::Normal(next)) if next.eq_ignore_ascii_case("contents")
                )
            {
                return Some(prefix);
            }
        }
    }
    None
}

fn antigravity_bundle_root(exe: &Path) -> Option<PathBuf> {
    let bundle = bundle_root_with_contents(exe)?;
    bundle
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("antigravity.app"))
        .then_some(bundle)
}

fn is_main_executable_in_bundle(exe: &Path, bundle: &Path) -> bool {
    let Ok(relative) = exe.strip_prefix(bundle) else {
        return false;
    };
    let mut parts = relative.components();
    let is_dir = |expected: &str, part: Option<Component<'_>>| matches!(part, Some(Component::Normal(name)) if name.eq_ignore_ascii_case(expected));
    is_dir("contents", parts.next())
        && is_dir("macos", parts.next())
        && matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
}

fn is_within_bundle_contents(exe: &Path, bundle: &Path) -> bool {
    let Ok(relative) = exe.strip_prefix(bundle) else {
        return false;
    };
    matches!(
        relative.components().next(),
        Some(Component::Normal(name)) if name.eq_ignore_ascii_case("contents")
    )
}

// Walks the parent chain from immediate parent upward looking for the
// Antigravity.app main executable. Electron helpers live under
// `<Bundle>.app/Contents/Frameworks/...`, so intermediate processes are only
// accepted when they stay inside the same Antigravity bundle. Any external
// ancestor (such as `/bin/zsh`, Terminal.app, iTerm2, VS Code, or launchd)
// immediately disqualifies the SSH process.
fn resolve_antigravity_main_from_ancestors(
    ancestors: &[&Path],
    configured_app: Option<&Path>,
) -> Option<PathBuf> {
    let configured_bundle = configured_app.and_then(|app| {
        let bundle = bundle_root_with_contents(app)?;
        is_main_executable_in_bundle(app, &bundle).then_some(bundle)
    });
    let mut expected_bundle: Option<PathBuf> = None;
    for &exe in ancestors.iter().take(MAX_ANCESTOR_DEPTH) {
        if let Some(cfg_app) = configured_app {
            if same_path(exe, cfg_app) {
                let bundle_matches = match (&expected_bundle, &configured_bundle) {
                    (None, _) => true,
                    (Some(expected), Some(cfg_bundle)) => same_path(expected, cfg_bundle),
                    (Some(_), None) => false,
                };
                if bundle_matches {
                    return Some(exe.to_owned());
                }
                return None;
            }
        }
        if let Some(bundle) = antigravity_bundle_root(exe) {
            if let Some(expected) = &expected_bundle {
                if !same_path(expected, &bundle) {
                    return None;
                }
            }
            if is_main_executable_in_bundle(exe, &bundle) {
                return Some(exe.to_owned());
            }
            expected_bundle.get_or_insert(bundle);
            continue;
        }
        if let Some(cfg_bundle) = &configured_bundle {
            if is_within_bundle_contents(exe, cfg_bundle) {
                if let Some(expected) = &expected_bundle {
                    if !same_path(expected, cfg_bundle) {
                        return None;
                    }
                }
                expected_bundle.get_or_insert_with(|| cfg_bundle.clone());
                continue;
            }
        }
        return None;
    }
    None
}

fn match_process_target(
    ssh: &Path,
    cmd: &[OsString],
    ancestors: &[&Path],
    configured_app: Option<&Path>,
    windows: &[SavedWindow],
) -> Option<MatchedTarget> {
    if !is_ssh_executable(ssh) {
        return None;
    }
    let app = resolve_antigravity_main_from_ancestors(ancestors, configured_app)?;
    let route = ssh_route(cmd)?;
    let (id, label) = match_saved_window(&route, windows)?;
    Some(MatchedTarget {
        id,
        label,
        app,
        route,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_antigravity_main_executable(exe: &Path) -> bool {
        antigravity_bundle_root(exe)
            .is_some_and(|bundle| is_main_executable_in_bundle(exe, &bundle))
    }

    #[test]
    fn accepts_only_the_main_executable_inside_an_antigravity_bundle() {
        for exe in [
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity",
            "/Users/dev/Applications/antigravity.app/contents/macos/electron",
            "/opt/Antigravity.app/Contents/MacOS/Electron",
            "/Users/开发者/My Apps/Antigravity.app/Contents/MacOS/Antigravity",
        ] {
            assert!(is_antigravity_main_executable(Path::new(exe)), "{exe}");
        }
        for exe in [
            "/Applications/Antigravity.app/Contents/Frameworks/Antigravity Helper.app/Contents/MacOS/Antigravity Helper",
            "/Applications/Antigravity.app/Contents/Frameworks/Squirrel.framework/Versions/A/Squirrel",
            "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
            "/Applications/Antigravity IDE.app/Contents/MacOS/Electron",
            "/usr/bin/ssh",
            "/Applications/Antigravity.app/Contents/MacOS",
            "/Applications/Antigravity.app/Contents/MacOS/nested/extra",
        ] {
            assert!(!is_antigravity_main_executable(Path::new(exe)), "{exe}");
        }
    }

    #[test]
    fn recognizes_standard_and_custom_openssh_paths_and_rejects_others() {
        for ssh in [
            "/usr/bin/ssh",
            "/opt/homebrew/bin/ssh",
            "/opt/homebrew/Cellar/openssh/10.3p1/bin/ssh",
            "/usr/local/bin/ssh",
            "/Users/开发者/custom bin/ssh",
        ] {
            assert!(is_ssh_executable(Path::new(ssh)), "{ssh}");
        }
        for other in [
            "ssh",
            "/usr/bin/scp",
            "/usr/bin/sftp",
            "/usr/bin/ssh.exe",
            "/bin/zsh",
        ] {
            assert!(!is_ssh_executable(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn verifies_ancestor_chain_and_blocks_terminal_and_other_apps() {
        let main = Path::new("/Applications/Antigravity.app/Contents/MacOS/Antigravity");
        let helper = Path::new(
            "/Applications/Antigravity.app/Contents/Frameworks/Antigravity Helper (Plugin).app/Contents/MacOS/Antigravity Helper (Plugin)",
        );
        let zsh = Path::new("/bin/zsh");
        let launchd = Path::new("/sbin/launchd");

        assert_eq!(
            resolve_antigravity_main_from_ancestors(&[main, launchd], None),
            Some(main.to_path_buf())
        );
        assert_eq!(
            resolve_antigravity_main_from_ancestors(&[helper, main, launchd], None),
            Some(main.to_path_buf())
        );
        assert_eq!(
            resolve_antigravity_main_from_ancestors(&[zsh, helper, main, launchd], None),
            None
        );
        for external in [
            vec![
                Path::new("/bin/zsh"),
                Path::new("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal"),
            ],
            vec![
                Path::new("/bin/zsh"),
                Path::new("/Applications/iTerm.app/Contents/MacOS/iTerm2"),
            ],
            vec![
                Path::new("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)"),
                Path::new("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"),
            ],
            vec![
                Path::new("/Applications/Antigravity IDE.app/Contents/MacOS/Electron"),
            ],
            vec![Path::new("/Applications/Codex.app/Contents/MacOS/Codex")],
            vec![launchd],
        ] {
            assert_eq!(resolve_antigravity_main_from_ancestors(&external, None), None);
        }
        let other_main =
            Path::new("/Users/dev/Applications/Antigravity.app/Contents/MacOS/Antigravity");
        assert_eq!(
            resolve_antigravity_main_from_ancestors(&[helper, other_main], None),
            None
        );
        let custom_main = Path::new("/Users/dev/Apps/MyAntigravity.app/Contents/MacOS/Antigravity");
        let custom_helper = Path::new(
            "/Users/dev/Apps/MyAntigravity.app/Contents/Frameworks/Antigravity Helper.app/Contents/MacOS/Antigravity Helper",
        );
        assert_eq!(
            resolve_antigravity_main_from_ancestors(
                &[custom_helper, custom_main],
                Some(custom_main)
            ),
            Some(custom_main.to_path_buf())
        );
        assert_eq!(
            resolve_antigravity_main_from_ancestors(
                &[zsh, custom_helper, custom_main],
                Some(custom_main)
            ),
            None
        );
    }

    #[test]
    fn matches_macos_ssh_process_against_saved_windows() {
        let main = Path::new("/Applications/Antigravity.app/Contents/MacOS/Electron");
        let helper = Path::new(
            "/Applications/Antigravity.app/Contents/Frameworks/Antigravity Helper.app/Contents/MacOS/Antigravity Helper",
        );
        let windows = vec![
            SavedWindow {
                host: "prod-box".into(),
                config_file: None,
            },
            SavedWindow {
                host: "dev@example.com:2222".into(),
                config_file: Some(PathBuf::from("/Users/开发者/ssh 配置/config")),
            },
        ];
        let cmd = [
            "/usr/bin/ssh",
            "-F",
            "/Users/开发者/ssh 配置/config",
            "-T",
            "-D",
            "127.0.0.1:51234",
            "-p",
            "2222",
            "--",
            "dev@example.com",
            "sh",
            "-s",
        ]
        .map(OsString::from);

        let matched = match_process_target(
            Path::new("/opt/homebrew/bin/ssh"),
            &cmd,
            &[helper, main],
            None,
            &windows,
        )
        .unwrap();
        assert_eq!(matched.app, main);
        assert_eq!(matched.route.socks_port, 51234);
        assert_eq!(
            matched.label,
            "dev@example.com:2222 (/Users/开发者/ssh 配置/config)"
        );

        let unsaved_cmd = [
            "/usr/bin/ssh",
            "-T",
            "-D",
            "127.0.0.1:51235",
            "--",
            "unknown-box",
            "sh",
            "-s",
        ]
        .map(OsString::from);
        assert!(match_process_target(
            Path::new("/usr/bin/ssh"),
            &unsaved_cmd,
            &[main],
            None,
            &windows,
        )
        .is_none());
    }
}
