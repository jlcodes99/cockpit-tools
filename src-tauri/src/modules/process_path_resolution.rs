// Process 模块：Application path resolution, platform signatures and persisted path guards。
// 通过 include! 保持原 modules::process 作用域和平台分支行为。
#[cfg(test)]
mod app_path_config_guard_tests {
    use super::{app_path_matches_snapshot, normalize_windows_user_facing_path};

    #[test]
    fn detected_path_only_replaces_the_snapshot_it_was_detected_for() {
        assert!(app_path_matches_snapshot("", ""));
        assert!(app_path_matches_snapshot(" /old/path ", "/old/path"));
        assert!(!app_path_matches_snapshot("/manual/path", ""));
        assert!(!app_path_matches_snapshot("/new/path", "/old/path"));
    }

    #[test]
    fn strips_windows_extended_path_prefix_for_user_facing_paths() {
        assert_eq!(
            normalize_windows_user_facing_path(r"\\?\C:\Program Files\WindowsApps\ChatGPT.exe"),
            r"C:\Program Files\WindowsApps\ChatGPT.exe"
        );
        assert_eq!(
            normalize_windows_user_facing_path(r"\\?\UNC\server\share\app.exe"),
            r"\\server\share\app.exe"
        );
        assert_eq!(
            normalize_windows_user_facing_path(r"C:\Apps\Codex\ChatGPT.exe"),
            r"C:\Apps\Codex\ChatGPT.exe"
        );
        assert_eq!(
            normalize_windows_user_facing_path(r#"  "\\?\D:\Codex\ChatGPT.exe"  "#),
            r"D:\Codex\ChatGPT.exe"
        );
        assert_eq!(normalize_windows_user_facing_path("   "), "");
    }
}

#[cfg(test)]
mod linux_antigravity_path_tests {
    use super::{
        antigravity_executable_paths_match, antigravity_install_root_from_path,
        first_linux_antigravity_executable, is_linux_antigravity_process_candidate,
        linux_antigravity_discovery_paths, normalize_path_for_compare,
        persisted_linux_antigravity_identity_matches, resolve_linux_antigravity_exec_path,
    };
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    struct PathTestDir(PathBuf);

    impl PathTestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "cockpit-tools-linux-antigravity-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create path test directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for PathTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_executable(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create executable parent");
        }
        std::fs::write(path, b"launcher").expect("write executable");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
                .expect("mark test file executable");
        }
    }

    #[test]
    fn install_root_resolves_root_antigravity_executable() {
        let install = PathTestDir::new("root-layout");
        let executable = install.path().join("antigravity-ide");
        write_executable(&executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(install.path()).expect("resolve root layout"),
            executable
        );
    }

    #[test]
    fn install_root_resolves_bin_antigravity_launcher() {
        let install = PathTestDir::new("bin-layout");
        let executable = install.path().join("bin").join("antigravity-ide");
        write_executable(&executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(install.path()).expect("resolve bin layout"),
            executable
        );
    }

    #[test]
    fn install_root_prefers_root_launcher_when_both_layouts_exist() {
        let install = PathTestDir::new("both-layouts-space-含");
        let root_executable = install.path().join("antigravity-ide");
        let bin_executable = install.path().join("bin").join("antigravity-ide");
        write_executable(&root_executable);
        write_executable(&bin_executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(install.path()).expect("resolve root launcher"),
            root_executable
        );
    }

    #[test]
    fn bin_directory_resolves_to_install_root() {
        let install = PathTestDir::new("bin-directory");
        let bin = install.path().join("bin");
        write_executable(&bin.join("antigravity-ide"));

        assert_eq!(
            antigravity_install_root_from_path(&bin).expect("resolve bin directory root"),
            install.path().to_path_buf()
        );
    }

    #[test]
    fn configured_executable_file_is_preserved() {
        let install = PathTestDir::new("custom-file");
        let executable = install.path().join("custom-antigravity-launcher");
        write_executable(&executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(&executable).expect("keep configured executable"),
            executable
        );
    }

    #[test]
    fn directory_without_supported_executable_is_rejected() {
        let install = PathTestDir::new("empty-layout");

        let error = resolve_linux_antigravity_exec_path(install.path())
            .expect_err("reject directory without a launcher");

        assert!(error.contains("antigravity-ide"));
        assert!(error.contains("bin"));
    }

    #[test]
    fn missing_path_is_rejected_without_falling_back_to_current_directory() {
        let install = PathTestDir::new("missing-path");
        let missing = install.path().join("does-not-exist");

        let error = resolve_linux_antigravity_exec_path(&missing)
            .expect_err("reject missing launcher path");

        assert!(error.contains("does not exist"));
    }

    #[test]
    fn discovery_skips_invalid_candidate_before_valid_executable() {
        let install = PathTestDir::new("candidate-fallback");
        let invalid = install.path().join("invalid-directory");
        let executable = install.path().join("valid launcher");
        std::fs::create_dir_all(&invalid).expect("create invalid candidate directory");
        write_executable(&executable);

        assert_eq!(
            first_linux_antigravity_executable([invalid, executable.clone()]),
            Some(executable)
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_executable_linux_launcher_is_rejected() {
        let install = PathTestDir::new("non-executable");
        let executable = install.path().join("antigravity-ide");
        std::fs::write(&executable, b"launcher").expect("write non-executable launcher");

        let error = resolve_linux_antigravity_exec_path(&executable)
            .expect_err("reject launcher without an executable bit");

        assert!(error.contains("not executable"));
    }

    #[cfg(unix)]
    #[test]
    fn non_executable_root_launcher_falls_back_to_executable_bin_launcher() {
        use std::os::unix::fs::PermissionsExt;

        let install = PathTestDir::new("non-executable-root-fallback");
        let root_executable = install.path().join("antigravity-ide");
        let bin_executable = install.path().join("bin").join("antigravity-ide");
        std::fs::write(&root_executable, b"launcher").expect("write root launcher");
        std::fs::set_permissions(&root_executable, std::fs::Permissions::from_mode(0o644))
            .expect("remove root launcher execute bits");
        write_executable(&bin_executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(install.path())
                .expect("fall back to executable bin launcher"),
            bin_executable
        );
    }

    #[test]
    fn discovery_includes_user_local_share_install_root() {
        let home = Path::new("/home/cockpit-test");

        let candidates = linux_antigravity_discovery_paths(Some(home), None);

        assert!(candidates.contains(&home.join(".local/share/antigravity-ide")));
    }

    #[test]
    fn discovery_appends_path_entries_once_and_skips_empty_entries() {
        let first = PathTestDir::new("path-first");
        let second = PathTestDir::new("path-second");
        let path_env = std::env::join_paths([
            first.path().as_os_str(),
            second.path().as_os_str(),
            first.path().as_os_str(),
            Path::new("").as_os_str(),
        ])
        .expect("build test PATH");

        let candidates = linux_antigravity_discovery_paths(
            Some(Path::new("/home/cockpit-test")),
            Some(path_env.as_os_str()),
        );
        let first_candidate = first.path().join("antigravity-ide");
        let second_candidate = second.path().join("antigravity-ide");
        assert_eq!(
            candidates
                .iter()
                .filter(|candidate| **candidate == first_candidate)
                .count(),
            1
        );
        assert_eq!(
            candidates
                .iter()
                .filter(|candidate| **candidate == second_candidate)
                .count(),
            1
        );
        assert!(candidates
            .iter()
            .all(|candidate| candidate != Path::new("antigravity-ide")));
        assert!(
            candidates
                .iter()
                .position(|candidate| *candidate == first_candidate)
                .expect("first PATH candidate")
                < candidates
                    .iter()
                    .position(|candidate| *candidate == second_candidate)
                    .expect("second PATH candidate")
        );
    }

    #[test]
    fn legacy_linux_layout_uses_the_shared_antigravity_resolver() {
        let install = PathTestDir::new("legacy-layout");
        let executable = install.path().join("bin").join("antigravity-ide");
        write_executable(&executable);

        assert_eq!(
            resolve_linux_antigravity_exec_path(install.path())
                .expect("resolve legacy Linux layout"),
            executable
        );
    }

    #[cfg(unix)]
    #[test]
    fn relative_symlink_to_executable_is_preserved() {
        let install = PathTestDir::new("relative-link-space-含");
        let target = install.path().join("real launcher");
        let link = install.path().join("launcher-link");
        write_executable(&target);
        std::os::unix::fs::symlink(target.file_name().expect("target name"), &link)
            .expect("create relative executable symlink");

        assert_eq!(
            resolve_linux_antigravity_exec_path(&link).expect("resolve symlink launcher"),
            link
        );
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_is_rejected() {
        let install = PathTestDir::new("broken-link");
        let link = install.path().join("broken-launcher");
        std::os::unix::fs::symlink("missing-launcher", &link)
            .expect("create broken launcher symlink");

        let error =
            resolve_linux_antigravity_exec_path(&link).expect_err("reject broken launcher symlink");

        assert!(error.contains("does not exist"));
    }

    #[test]
    fn root_and_bin_launchers_match_only_within_the_same_install_root() {
        assert!(antigravity_executable_paths_match(
            "/opt/Antigravity Install/bin/antigravity-ide",
            "/opt/Antigravity Install/antigravity-ide",
        ));
        assert!(antigravity_executable_paths_match(
            "/opt/Antigravity Install/antigravity-ide",
            "/opt/Antigravity Install/bin/antigravity-ide",
        ));
        assert!(!antigravity_executable_paths_match(
            "/opt/Antigravity Install/bin/antigravity-ide",
            "/opt/Other Install/antigravity-ide",
        ));
        assert!(!antigravity_executable_paths_match(
            "/opt/Antigravity Install/bin/antigravity-ide",
            "/opt/Antigravity Install/electron",
        ));
    }

    #[test]
    fn persisted_external_runtime_requires_a_managed_user_data_dir() {
        let allowed = HashSet::from([normalize_path_for_compare("/work/profiles/managed")]);

        assert!(persisted_linux_antigravity_identity_matches(
            "/work/install/bin/antigravity-ide",
            "/work/runtime/real-electron",
            Some("/work/profiles/managed"),
            &allowed,
            false,
        ));
        assert!(!persisted_linux_antigravity_identity_matches(
            "/work/install/bin/antigravity-ide",
            "/work/runtime/real-electron",
            None,
            &allowed,
            false,
        ));
        assert!(!persisted_linux_antigravity_identity_matches(
            "/work/install/bin/antigravity-ide",
            "/work/runtime/real-electron",
            Some("/work/profiles/unrelated"),
            &allowed,
            false,
        ));
        assert!(persisted_linux_antigravity_identity_matches(
            "/work/install/bin/antigravity-ide",
            "/work/install/antigravity-ide",
            None,
            &allowed,
            false,
        ));
        assert!(persisted_linux_antigravity_identity_matches(
            "/work/install/bin/antigravity-ide",
            "/work/runtime/real-electron",
            None,
            &allowed,
            true,
        ));
    }

    #[test]
    fn exact_configured_executable_wins_over_ordinary_path_words() {
        for word in [
            "tools",
            "audio",
            "plugin-build",
            "renderer-cache",
            "gpu-work",
            "utility-apps",
            "sandbox-data",
        ] {
            let path = format!("/opt/{word}/Antigravity.AppImage");
            assert!(is_linux_antigravity_process_candidate(
                &format!("{path} --reuse-window"),
                &path.to_ascii_lowercase(),
                true,
            ));
        }
    }

    #[test]
    fn structured_chromium_helper_arguments_are_still_rejected() {
        for args in [
            "--type=renderer",
            "--type utility",
            "--utility-sub-type=network.mojom.NetworkService",
            "--node-ipc",
            "--clientProcessId=42",
        ] {
            assert!(
                !is_linux_antigravity_process_candidate(
                    &format!("/opt/Custom/Antigravity.AppImage {args}"),
                    "/opt/custom/antigravity.appimage",
                    true,
                ),
                "helper argument was admitted: {args}"
            );
        }
    }
}

#[cfg(all(test, unix))]
mod canonical_path_comparison_tests {
    use super::normalize_path_for_compare;

    #[test]
    fn canonicalized_symlink_and_target_paths_compare_equal() {
        let root =
            std::env::temp_dir().join(format!("cockpit-tools-path-compare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create comparison test directory");
        let target = root.join("antigravity-ide");
        let link = root.join("antigravity-link");
        std::fs::write(&target, b"launcher").expect("write comparison target");
        std::os::unix::fs::symlink(&target, &link).expect("create comparison symlink");

        assert_eq!(
            normalize_path_for_compare(&target.to_string_lossy()),
            normalize_path_for_compare(&link.to_string_lossy())
        );

        let _ = std::fs::remove_dir_all(&root);
    }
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
    resolve_macos_antigravity_bundle_executable(bundle, metadata, desktop)
}

#[cfg(target_os = "macos")]
fn resolve_macos_antigravity_bundle_executable(
    bundle: &Path,
    metadata: Option<&plist::Dictionary>,
    desktop: bool,
) -> Option<PathBuf> {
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

#[cfg(any(target_os = "macos", test))]
fn parse_macos_antigravity_ps_candidate(line: &str, owner: u32) -> Option<(u32, &str)> {
    let (uid, tail) = line.trim().split_once(char::is_whitespace)?;
    if uid.parse::<u32>().ok()? != owner {
        return None;
    }
    let (pid, command) = tail.trim_start().split_once(char::is_whitespace)?;
    let pid = pid.parse::<u32>().ok()?;
    let command = command.trim_start();
    let lower = command.to_ascii_lowercase();
    if !lower.contains(ANTIGRAVITY_APP_CONTENTS_MARKER)
        || !lower.contains(".app/contents/macos/")
        || lower.contains("antigravity tools.app/contents/")
        || is_antigravity_helper_command_line(command)
    {
        return None;
    }
    Some((pid, command))
}

#[cfg(target_os = "macos")]
fn macos_antigravity_running_executable(
    executable: &Path,
    command: &str,
    desktop: bool,
) -> Option<PathBuf> {
    let lower_cmd = command.to_ascii_lowercase();
    if lower_cmd.contains("antigravity tools.app/contents/")
        || is_antigravity_helper_command_line(command)
    {
        return None;
    }
    if !executable.is_absolute() || !executable.is_file() {
        return None;
    }
    let bundle = executable.ancestors().find(|ancestor| {
        ancestor
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    })?;
    if executable.parent() != Some(bundle.join("Contents").join("MacOS").as_path()) {
        return None;
    }
    let bundle_name = bundle.file_name()?.to_str()?.to_ascii_lowercase();
    if bundle_name == "antigravity tools.app"
        || (!desktop && !bundle_name.ends_with("antigravity ide.app"))
        || (desktop && bundle_name != "antigravity.app")
    {
        return None;
    }
    let target = if desktop {
        "antigravity"
    } else {
        "antigravity_ide"
    };
    let info = plist::Value::from_file(bundle.join("Contents").join("Info.plist")).ok();
    let metadata = info.as_ref().and_then(plist::Value::as_dictionary);
    if antigravity_macos_bundle_target(bundle, metadata) != Some(target) {
        return None;
    }
    let resolved = resolve_macos_antigravity_bundle_executable(bundle, metadata, desktop)?;
    (normalize_path_for_compare(&resolved.to_string_lossy())
        == normalize_path_for_compare(&executable.to_string_lossy()))
    .then_some(resolved)
}

#[cfg(target_os = "macos")]
fn find_macos_antigravity_process_exe_from_ps(
    lines: &str,
    owner: u32,
    desktop: bool,
    mut resolve_pid: impl FnMut(u32) -> Option<String>,
) -> Option<PathBuf> {
    lines.lines().find_map(|line| {
        let (pid, command) = parse_macos_antigravity_ps_candidate(line, owner)?;
        let executable = resolve_pid(pid)?;
        macos_antigravity_running_executable(Path::new(&executable), command, desktop)
    })
}

#[cfg(target_os = "macos")]
fn find_macos_antigravity_process_exe(desktop: bool) -> Option<PathBuf> {
    // Use ps filtered to the current UID to avoid sysinfo TCC dialogs and
    // other login sessions, then verify the real path via proc_pidpath.
    let output = Command::new("ps")
        .args(["-axww", "-o", "uid=,pid=,command="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let owner = unsafe { libc::geteuid() };
    let stdout = String::from_utf8_lossy(&output.stdout);
    find_macos_antigravity_process_exe_from_ps(&stdout, owner, desktop, macos_process_executable)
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

#[cfg(any(target_os = "macos", test))]
fn macos_open_env_value_safe_for_argv(key: &str, value: &str) -> bool {
    if matches!(
        key,
        "http_proxy"
            | "https_proxy"
            | "HTTP_PROXY"
            | "HTTPS_PROXY"
            | "all_proxy"
            | "ALL_PROXY"
    ) {
        return antigravity_chromium_proxy(value).is_some();
    }
    if matches!(key, "no_proxy" | "NO_PROXY") {
        // Keep any URL/credential-bearing or non-host NO_PROXY value out of `open --env` argv.
        return !value.is_empty()
            && !value.contains("://")
            && value.chars().all(|ch| {
                ch.is_ascii_alphanumeric()
                    || matches!(
                        ch,
                        '.' | '-' | '_' | ':' | '[' | ']' | '/' | ',' | ';' | '*' | ' '
                    )
            });
    }
    false
}

#[cfg(any(target_os = "macos", test))]
fn macos_proxy_env_requires_direct_exec(
    require_client_pid: bool,
    composer_session: Option<&str>,
    env_overrides: &[(&'static str, Option<String>)],
) -> bool {
    require_client_pid
        || composer_session.is_some()
        || env_overrides.iter().any(|(key, value)| {
            value
                .as_deref()
                .is_some_and(|val| !macos_open_env_value_safe_for_argv(key, val))
        })
}

/// macOS `open -n -a` 启动 Antigravity，显式注入出口代理（账号代理优先，回落全局）。
#[cfg(target_os = "macos")]
pub(crate) fn spawn_open_app_with_antigravity_proxy(
    app_root: &str,
    executable: &Path,
    args: &[String],
    pairs: &[(&'static str, String)],
    env_overrides: &[(&'static str, Option<String>)],
    require_client_pid: bool,
    composer_session: Option<&str>,
) -> Result<u32, String> {
    // LaunchServices takes --env values on its command line. Keep private or
    // unrecognized proxy/no_proxy values in the environment of the bundle executable.
    // Composer ownership needs the client PID and session token env var.
    let mut cmd = if macos_proxy_env_requires_direct_exec(
        require_client_pid,
        composer_session,
        env_overrides,
    ) {
        let mut cmd = Command::new(executable);
        sanitize_macos_gui_launch_env(&mut cmd);
        apply_antigravity_proxy_env_overrides_to_command(&mut cmd, env_overrides, pairs);
        if let Some(token) = composer_session {
            cmd.env("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION", token);
        }
        cmd.args(args);
        cmd
    } else {
        let mut cmd = Command::new("open");
        sanitize_macos_gui_launch_env(&mut cmd);
        log_managed_proxy_injection("antigravity-open-arg", &cmd, pairs);
        // Strip managed proxy env vars from `open`'s own envp so LaunchServices receives
        // them strictly via `--env KEY=VAL` without duplicating long values in both argv and envp.
        for (key, _) in env_overrides {
            cmd.env_remove(key);
        }
        cmd.args(build_macos_open_command_args(app_root, args, env_overrides));
        cmd
    };
    spawn_detached_unix(&mut cmd).map_err(|e| format!("启动失败: {}", e))
}

fn find_antigravity_process_exe() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        find_macos_antigravity_process_exe(false)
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

#[cfg(target_os = "macos")]
fn is_codex_macos_main_process_command_line(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("chatgpt.app/contents/macos/chatgpt")
        || lower_cmdline.contains("codex.app/contents/macos/codex")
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

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
fn resolve_linux_antigravity_exec_path(path: &Path) -> Result<std::path::PathBuf, String> {
    if path.is_file() {
        if is_linux_executable_file(path) {
            return Ok(path.to_path_buf());
        }
        return Err(format!(
            "Linux Antigravity executable is not executable: {}",
            path.display()
        ));
    }

    if path.is_dir() {
        for relative in ["antigravity-ide", "bin/antigravity-ide"] {
            let candidate = path.join(relative);
            if is_linux_executable_file(&candidate) {
                return Ok(candidate);
            }
        }
        return Err(format!(
            "Linux Antigravity install directory does not contain an executable antigravity-ide or bin/antigravity-ide: {}",
            path.display()
        ));
    }

    Err(format!(
        "Linux Antigravity path does not exist: {}",
        path.display()
    ))
}

#[cfg(any(target_os = "linux", test))]
fn first_linux_antigravity_executable(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find_map(|candidate| resolve_linux_antigravity_exec_path(&candidate).ok())
}

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
fn antigravity_executable_paths_match(expected: &str, actual: &str) -> bool {
    let expected = normalize_path_for_compare(expected);
    let actual = normalize_path_for_compare(actual);
    if expected.is_empty() || actual.is_empty() {
        return false;
    }
    if expected == actual {
        return true;
    }

    let Some(expected_root) = linux_antigravity_install_root_for_match(Path::new(&expected)) else {
        return false;
    };
    let Some(actual_root) = linux_antigravity_install_root_for_match(Path::new(&actual)) else {
        return false;
    };
    normalize_path_for_compare(&expected_root.to_string_lossy())
        == normalize_path_for_compare(&actual_root.to_string_lossy())
}

#[cfg(any(target_os = "linux", test))]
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
        #[cfg(any(target_os = "linux", test))]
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
        if let Some(path) = resolve_macos_antigravity_custom_path(&path, false) {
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
        if let Some(path) =
            resolve_macos_antigravity_custom_path(Path::new(ANTIGRAVITY_LEGACY_APP_PATH), true)
        {
            return Some(path);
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
        let candidates = [
            "/usr/bin/antigravity",
            "/opt/antigravity/antigravity",
            "/usr/share/antigravity/antigravity",
        ]
        .map(PathBuf::from);
        if let Some(executable) = first_linux_antigravity_executable(candidates) {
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
#[cfg(any(test, target_os = "windows"))]
const CODEX_STORE_GUI_RELATIVE_EXE: &str = r"app\ChatGPT.exe";

/// 只接受商店版 Codex 桌面端的主界面程序 `ChatGPT.exe`。
///
/// 同一个包目录里还有 `app\Codex.exe`（另一个 GUI 二进制，不是启动入口）与
/// `app\resources\codex.exe`（CLI），都不能当官方桌面端的启动路径。
#[cfg(any(test, target_os = "windows"))]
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
#[cfg(any(test, target_os = "windows"))]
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

#[cfg(any(test, target_os = "windows"))]
fn is_usable_codex_windows_gui_path(path: &Path) -> bool {
    is_chatgpt_store_gui_exe(path) && windows_executable_has_gui_subsystem(path)
}

/// 读取 `AppxManifest.xml` 中桌面主程序的 `Executable`，不假定 Application Id。
#[cfg(any(test, target_os = "windows"))]
fn appx_manifest_gui_executable(install_location: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(install_location.join("AppxManifest.xml")).ok()?;
    appx_manifest_gui_executable_from_text(&String::from_utf8_lossy(&bytes))
}

#[cfg(any(test, target_os = "windows"))]
fn appx_manifest_gui_executable_from_text(text: &str) -> Option<String> {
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
                        && is_chatgpt_store_gui_exe(Path::new(&executable))
                        && !executable.contains(':')
                        && !executable.starts_with(['/', '\\'])
                        && !executable.split(['/', '\\']).any(|part| part == "..")
                    {
                        if matched.is_some() {
                            return None;
                        }
                        matched = Some(executable);
                    }
                }
            }
            Event::Eof => return matched,
            _ => {}
        }
    }
}

/// 在给定 `InstallLocation` 下解析商店版桌面端主程序，只返回 `ChatGPT.exe`。
#[cfg(any(test, target_os = "windows"))]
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

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(test, target_os = "windows"))]
fn normalized_windows_path_text(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase()
}

#[cfg(any(test, target_os = "windows"))]
fn is_windowsapps_launch_path(path: &Path) -> bool {
    normalized_windows_path_text(path).contains("\\windowsapps\\")
}

#[cfg(any(test, target_os = "windows"))]
fn is_legacy_codex_store_launch_path(path: &Path) -> bool {
    let normalized = normalized_windows_path_text(path);
    normalized.ends_with("\\codex.exe") && normalized.contains("\\windowsapps\\openai.codex_")
}

#[cfg(any(test, target_os = "windows"))]
fn is_chatgpt_windows_launch_path(path: &Path) -> bool {
    normalized_windows_path_text(path).ends_with("\\chatgpt.exe")
}

#[cfg(any(test, target_os = "macos"))]
fn normalized_macos_codex_path_text(path: &Path) -> String {
    path.to_string_lossy()
        .trim()
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

#[cfg(any(test, target_os = "macos"))]
fn is_official_legacy_codex_macos_path(path: &Path) -> bool {
    matches!(
        normalized_macos_codex_path_text(path).as_str(),
        "/applications/codex.app" | "/applications/codex.app/contents/macos/codex"
    )
}

#[cfg(any(test, target_os = "macos"))]
fn is_official_chatgpt_macos_path(path: &Path) -> bool {
    matches!(
        normalized_macos_codex_path_text(path).as_str(),
        "/applications/chatgpt.app" | "/applications/chatgpt.app/contents/macos/chatgpt"
    )
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn should_migrate_legacy_codex_launch_path(current: &Path, detected: &Path) -> bool {
    let mut should_migrate = false;

    #[cfg(any(test, target_os = "windows"))]
    {
        should_migrate |=
            is_legacy_codex_store_launch_path(current) && is_chatgpt_windows_launch_path(detected);
    }

    #[cfg(any(test, target_os = "macos"))]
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
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn should_probe_legacy_codex_launch_path(current: &Path) -> bool {
    let mut should_probe = false;

    #[cfg(any(test, target_os = "windows"))]
    {
        should_probe |= is_legacy_codex_store_launch_path(current);
    }

    #[cfg(any(test, target_os = "macos"))]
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
    inspect_preview_desktop_path_with_detection(app, &current, || detect_preview_desktop_path(app))
}

fn inspect_preview_desktop_path_with_detection(
    app: &str,
    current: &config::UserConfig,
    detect: impl FnOnce() -> Option<PathBuf>,
) -> Option<DesktopLaunchPath> {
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
    let resolved_path = configured_executable.or_else(detect);
    Some(DesktopLaunchPath {
        configured_path,
        resolved_path,
        uses_configured_path,
    })
}

#[cfg(test)]
#[test]
fn macos_ps_candidate_filters_by_uid_and_excludes_helpers() {
    assert_eq!(
        parse_macos_antigravity_ps_candidate(
            " 502 10 /Users/other/Antigravity IDE.app/Contents/MacOS/Electron",
            501
        ),
        None
    );
    assert_eq!(
        parse_macos_antigravity_ps_candidate(
            " 501 11 /Applications/Antigravity Tools.app/Contents/MacOS/Antigravity Tools",
            501
        ),
        None
    );
    assert_eq!(
        parse_macos_antigravity_ps_candidate(
            " 501 14 /Applications/Antigravity Preview.app/Contents/MacOS/Electron",
            501
        ),
        None
    );
    assert_eq!(
        parse_macos_antigravity_ps_candidate(
            " 501 12 /Users/me/Work Antigravity IDE.app/Contents/MacOS/Antigravity App --type=renderer",
            501
        ),
        None
    );
    assert_eq!(
        parse_macos_antigravity_ps_candidate(
            " 501 13 /Users/me/Work Antigravity IDE.app/Contents/MacOS/Antigravity App --proxy-bypass-list=localhost;gpu.example --reuse-window",
            501
        ),
        Some((
            13,
            "/Users/me/Work Antigravity IDE.app/Contents/MacOS/Antigravity App --proxy-bypass-list=localhost;gpu.example --reuse-window"
        ))
    );
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn empty_antigravity_app_path_discovers_the_full_bundle_executable() {
    let directory = tempfile::tempdir().unwrap();
    let bundle = directory.path().join("Antigravity IDE.app");
    let executable = bundle.join("Contents").join("MacOS").join("Antigravity App");
    std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
    std::fs::write(&executable, "").unwrap();
    std::fs::write(bundle.join("Contents").join("MacOS").join("Antigravity"), "").unwrap();
    let mut metadata = plist::Dictionary::new();
    metadata.insert("CFBundleExecutable".into(), "Antigravity App".into());
    plist::Value::Dictionary(metadata)
        .to_file_xml(bundle.join("Contents").join("Info.plist"))
        .unwrap();

    let config = config::UserConfig {
        antigravity_app_path: String::new(),
        ..Default::default()
    };
    let command = "/Applications/Antigravity IDE.app/Contents/MacOS/Antigravity App --remote-debugging-port=9222";
    let resolved = inspect_preview_desktop_path_with_detection("antigravity", &config, || {
        macos_antigravity_running_executable(&executable, command, false)
    })
    .unwrap();
    assert!(resolved.configured_path.is_none());
    assert!(!resolved.uses_configured_path);
    assert_eq!(resolved.resolved_path, Some(executable));
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn macos_ide_process_discovery_respects_uid_and_prefixed_bundle_id() {
    let directory = tempfile::tempdir().unwrap();
    let other_user_bundle = directory.path().join("Antigravity IDE.app");
    let other_user_exe = other_user_bundle
        .join("Contents")
        .join("MacOS")
        .join("Electron");
    std::fs::create_dir_all(other_user_exe.parent().unwrap()).unwrap();
    std::fs::write(&other_user_exe, "").unwrap();

    let desktop_bundle = directory.path().join("Antigravity.app");
    let desktop_exe = desktop_bundle
        .join("Contents")
        .join("MacOS")
        .join("Antigravity");
    std::fs::create_dir_all(desktop_exe.parent().unwrap()).unwrap();
    std::fs::write(&desktop_exe, "").unwrap();
    let mut desktop_meta = plist::Dictionary::new();
    desktop_meta.insert("CFBundleIdentifier".into(), "com.google.antigravity".into());
    desktop_meta.insert("CFBundleExecutable".into(), "Antigravity".into());
    plist::Value::Dictionary(desktop_meta)
        .to_file_xml(desktop_bundle.join("Contents").join("Info.plist"))
        .unwrap();

    let custom_ide_bundle = directory.path().join("Work Antigravity IDE.app");
    let custom_ide_exe = custom_ide_bundle
        .join("Contents")
        .join("MacOS")
        .join("Antigravity App");
    std::fs::create_dir_all(custom_ide_exe.parent().unwrap()).unwrap();
    std::fs::write(&custom_ide_exe, "").unwrap();
    let mut ide_meta = plist::Dictionary::new();
    ide_meta.insert(
        "CFBundleIdentifier".into(),
        "com.google.antigravity-ide".into(),
    );
    ide_meta.insert("CFBundleExecutable".into(), "Antigravity App".into());
    plist::Value::Dictionary(ide_meta)
        .to_file_xml(custom_ide_bundle.join("Contents").join("Info.plist"))
        .unwrap();

    let lines = concat!(
        " 502 10 /Users/other/Antigravity IDE.app/Contents/MacOS/Electron\n",
        " 501 11 /Applications/Antigravity.app/Contents/MacOS/Antigravity\n",
        " 501 12 /Users/me/Work Antigravity IDE.app/Contents/MacOS/Antigravity App --type=renderer\n",
        " 501 13 /Users/me/Work Antigravity IDE.app/Contents/MacOS/Antigravity App --reuse-window\n",
    );
    let resolved = find_macos_antigravity_process_exe_from_ps(lines, 501, false, |pid| match pid {
        10 => Some(other_user_exe.to_string_lossy().into_owned()),
        11 => Some(desktop_exe.to_string_lossy().into_owned()),
        12 | 13 => Some(custom_ide_exe.to_string_lossy().into_owned()),
        _ => None,
    });
    assert_eq!(resolved, Some(custom_ide_exe));
}

fn resolve_antigravity_configured_path(custom: &str, legacy: bool) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        resolve_macos_antigravity_custom_path(Path::new(custom), legacy)
    }

    #[cfg(target_os = "linux")]
    {
        let executable = resolve_linux_antigravity_exec_path(Path::new(custom)).ok()?;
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

fn resolve_antigravity_launch_path() -> Result<std::path::PathBuf, String> {
    inspect_preview_desktop_path("antigravity")
        .and_then(|path| path.resolved_path)
        .ok_or_else(|| app_path_missing_error("antigravity"))
}

pub fn ensure_antigravity_launch_path_configured() -> Result<(), String> {
    resolve_antigravity_launch_path().map(|_| ())
}

fn resolve_antigravity_legacy_launch_path() -> Result<std::path::PathBuf, String> {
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

#[cfg(any(target_os = "linux", test))]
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

/// Antigravity-only Chromium `--user-data-dir` extractor matching Electron/Chromium
/// switch semantics (stops at `--`, handles Windows `/user-data-dir`, `-user-data-dir`,
/// case-insensitivity, takes the last effective value, and preserves POSIX trailing spaces).
fn extract_antigravity_user_data_dir_from_command_line(command_line: &str) -> Option<String> {
    let args = parse_extra_args(command_line);
    let switches = chromium_switches(&args);
    let mut matched: Option<String> = None;
    let mut index = 0;
    while index < switches.len() {
        if let Some((name, inline)) = parse_chromium_switch(&switches[index]) {
            if chromium_switch_eq(name, "user-data-dir") {
                if let Some(val) = inline {
                    if !val.trim().is_empty() {
                        matched = Some(val.to_string());
                    }
                } else if let Some(next) = switches.get(index + 1) {
                    if is_separate_antigravity_user_data_dir_value(next) && !next.trim().is_empty()
                    {
                        matched = Some(next.clone());
                        index += 1;
                    }
                }
            }
        }
        index += 1;
    }
    matched
}

#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
fn extract_env_value(command_line: &str, key: &str) -> Option<String> {
    let needle = format!("{}=", key);
    let pos = command_line.find(&needle)?;
    let rest = &command_line[pos + needle.len()..];
    parse_env_value(rest)
}

pub(super) fn normalize_path_for_compare(raw: &str) -> String {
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

#[cfg(any(target_os = "macos", test))]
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

#[cfg(any(target_os = "windows", test))]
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

#[cfg(test)]
mod process_path_resolution_tests {
    use super::{is_windows_codex_helper, macos_user_data_dir_from_ps};

    #[test]
    fn windows_codex_helper_matches_flags_and_executable_names_only() {
        let exe = r"D:\sandbox\audio-app\ChatGPT.exe";
        assert!(!is_windows_codex_helper(
            exe,
            [r"D:\projects\gpu renderer", "--no-sandbox"].into_iter(),
        ));
        assert!(!is_windows_codex_helper(
            exe,
            ["--file=report --type=renderer"].into_iter()
        ));
        assert!(is_windows_codex_helper(
            exe,
            ["--type=renderer"].into_iter()
        ));
        assert!(is_windows_codex_helper(
            exe,
            ["--utility-sub-type=network"].into_iter()
        ));
        assert!(is_windows_codex_helper(
            r"D:\app\crashpad_handler.exe",
            std::iter::empty()
        ));
    }

    #[test]
    fn macos_profile_argument_preserves_spaces_and_detects_the_last_override() {
        assert_eq!(macos_user_data_dir_from_ps("--no-sandbox"), None);
        assert_eq!(
            macos_user_data_dir_from_ps("--file=/tmp/--user-data-dir=ignored"),
            None
        );
        assert_eq!(
            macos_user_data_dir_from_ps(
                "--user-data-dir=/tmp/default --user-data-dir /tmp/Managed Claude --no-sandbox"
            )
            .as_deref(),
            Some("/tmp/Managed Claude"),
        );
    }
}

fn is_antigravity_helper_command_line(cmdline: &str) -> bool {
    let args = parse_extra_args(cmdline);
    let helper_flags = [
        "type",
        "utility-sub-type",
        "clientprocessid",
        "node-ipc",
        "crashpad-handler",
        "ms-enable-electron-run-as-node",
    ];
    let mut seen_switch = false;
    for arg in chromium_switches(&args) {
        if let Some((name, _)) = parse_chromium_switch(arg) {
            seen_switch = true;
            if helper_flags
                .iter()
                .any(|flag| name.eq_ignore_ascii_case(flag))
            {
                return true;
            }
            continue;
        }
        let normalized = arg.replace('\\', "/").to_ascii_lowercase();
        if normalized.contains("/resources/app/extensions/")
            || normalized.contains(".app/contents/frameworks/")
        {
            return true;
        }
        if !seen_switch {
            let basename = normalized.rsplit('/').next().unwrap_or("");
            if basename == "crashpad_handler"
                || basename == "crashpad_handler.exe"
                || basename.ends_with("_crashpad_handler")
                || basename.ends_with("_crashpad_handler.exe")
            {
                return true;
            }
        }
    }
    false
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

#[cfg(any(target_os = "linux", test))]
fn is_linux_chromium_helper_tokens(tokens: &[String]) -> bool {
    for token in tokens {
        if token == "--" {
            break;
        }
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

#[cfg(any(target_os = "linux", test))]
fn linux_proc_cmdline_args(raw: &[u8]) -> Vec<String> {
    raw.split(|byte| *byte == 0)
        .filter(|arg| !arg.is_empty())
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect()
}

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
fn extract_user_data_dir_from_tokens(tokens: &[String]) -> Option<String> {
    let end = tokens
        .iter()
        .position(|token| token == "--")
        .unwrap_or(tokens.len());
    let switches = &tokens[..end];
    let mut index = 0;
    let mut last = None;
    while index < switches.len() {
        let token = switches[index].as_str();
        if let Some(rest) = token
            .strip_prefix("--user-data-dir=")
            .or_else(|| token.strip_prefix("-user-data-dir="))
        {
            if !rest.trim().is_empty() {
                last = Some(rest.to_string());
            }
        } else if token == "--user-data-dir" || token == "-user-data-dir" {
            if let Some(value) = switches.get(index + 1) {
                if !value.trim().is_empty() && !value.starts_with('-') {
                    last = Some(value.to_string());
                    index += 1;
                }
            }
        }
        index += 1;
    }
    last
}

#[cfg(any(target_os = "linux", test))]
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
