#[cfg(target_os = "macos")]
fn workbuddy_bundle_is_international(path: &Path) -> bool {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    std::iter::once(resolved.as_path())
        .chain((resolved != path).then_some(path))
        .any(|path| {
            let Some(bundle) = path.ancestors().find(|candidate| {
                candidate
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
            }) else {
                return false;
            };
            let manifest = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok();
            manifest
                .as_ref()
                .and_then(plist::Value::as_dictionary)
                .and_then(|manifest| manifest.get("CFBundleIdentifier"))
                .and_then(plist::Value::as_string)
                == Some("com.workbuddy.workbuddy-ai")
        })
}

#[cfg(any(target_os = "windows", test))]
const WORKBUDDY_PRODUCT_MANIFEST: &str = "resources/app.asar.unpacked/cli/product.json";

/// The product manifest sits at the product root, but the installation tree
/// also ships vendored helpers (CLI wrappers, sandbox binaries, upgraders)
/// several directories below that root. Looking only at the executable's
/// direct parent therefore misses the manifest of every nested helper and
/// lets the international (AI) build pass as the domestic one.
#[cfg(any(target_os = "windows", test))]
const WORKBUDDY_PRODUCT_MANIFEST_MAX_DEPTH: usize = 10;

#[cfg(any(target_os = "windows", test))]
fn workbuddy_product_manifest(executable: &Path) -> Option<std::path::PathBuf> {
    let parent = executable.parent()?;
    parent
        .ancestors()
        .take(WORKBUDDY_PRODUCT_MANIFEST_MAX_DEPTH)
        .map(|ancestor| ancestor.join(WORKBUDDY_PRODUCT_MANIFEST))
        .find(|candidate| candidate.is_file())
}

#[cfg(any(target_os = "windows", test))]
fn workbuddy_product_is_international(executable: &Path) -> bool {
    use std::io::{BufReader, Read};

    #[derive(Default, serde::Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct Product {
        is_oversea: bool,
        product_name: String,
        application_name: String,
    }
    let Some(metadata) = workbuddy_product_manifest(executable) else {
        return false;
    };
    let Ok(file) = std::fs::File::open(metadata) else {
        return false;
    };
    let product: Result<Product, _> =
        serde_json::from_reader(BufReader::new(file.take(1024 * 1024)));
    product.is_ok_and(|product| {
        product.is_oversea
            || product.product_name.eq_ignore_ascii_case("WorkBuddy AI")
            || product
                .application_name
                .eq_ignore_ascii_case("workbuddy-ai")
    })
}

fn workbuddy_install_is_international(executable: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return workbuddy_bundle_is_international(executable);
    #[cfg(target_os = "windows")]
    {
        let resolved =
            std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_path_buf());
        return workbuddy_product_is_international(&resolved);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = executable;
        false
    }
}

pub(crate) const WORKBUDDY_NODE_PATH_PREFIX: &str = "WORKBUDDY_NODE_APP_PATH:";

#[cfg(target_os = "windows")]
fn is_workbuddy_node_runtime(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("node.exe"))
}

#[cfg(target_os = "windows")]
pub(crate) fn validate_workbuddy_app_path(path: &Path) -> Result<(), String> {
    if is_workbuddy_node_runtime(path) {
        return Err(format!("{WORKBUDDY_NODE_PATH_PREFIX}{}", path.display()));
    }
    Ok(())
}

pub(crate) fn format_workbuddy_app_path_error(error: String, locale: &str) -> String {
    match error.strip_prefix(WORKBUDDY_NODE_PATH_PREFIX) {
        Some(path) => crate::modules::i18n::translate(
            locale,
            "workbuddy.errors.nodeAppPath",
            &[("path", path)],
        ),
        None => error,
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_workbuddy_desktop_executable(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.eq_ignore_ascii_case("WorkBuddy.exe") || name.eq_ignore_ascii_case("WorkBuddy-app.exe")
    })
}

fn workbuddy_desktop_path(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    if !is_workbuddy_desktop_executable(path) {
        return false;
    }
    !workbuddy_install_is_international(path)
}

// Repair a previously saved helper only from a running, unambiguous desktop.
// An unrelated installation or an ACP child must never become the launch target.
#[cfg(target_os = "windows")]
fn running_workbuddy_desktop_path() -> Option<PathBuf> {
    let default_dir = normalize_path_for_compare(&get_default_workbuddy_user_data_dir_for_os()?);
    let (snapshot, _) =
        collect_windows_sysinfo_candidates(|name| is_workbuddy_desktop_executable(Path::new(name)));
    let mut candidates = snapshot.processes().values().filter_map(|process| {
        let exe = process.exe().filter(|p| p.is_absolute())?;
        workbuddy_default_session_process(exe, process.cmd(), &default_dir).then_some(exe)
    });
    let path = candidates.next()?;
    candidates
        .all(|other| other == path)
        .then(|| path.to_path_buf())
}

fn select_workbuddy_launch_path(
    custom: Option<&str>,
    detect: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Result<std::path::PathBuf, String> {
    if let Some(custom) = custom {
        #[cfg(target_os = "windows")]
        {
            let path = Path::new(custom);
            validate_workbuddy_app_path(path)?;
            // An update may have already removed the incorrectly saved helper.
            if !is_workbuddy_desktop_executable(path) {
                return running_workbuddy_desktop_path()
                    .or_else(detect)
                    .ok_or_else(|| app_path_missing_error("workbuddy"));
            }
        }
        let executable = resolve_workbuddy_macos_exec_path(custom)
            .ok_or_else(|| app_path_missing_error("workbuddy"))?;
        if workbuddy_desktop_path(&executable) {
            return Ok(executable);
        }
    }
    detect().ok_or_else(|| app_path_missing_error("workbuddy"))
}

#[cfg(target_os = "macos")]
fn workbuddy_macos_main_command_matches(cmdline: &str, expected: &str) -> bool {
    let Some(executable) = extract_macos_exe_from_cmdline(cmdline) else {
        return false;
    };
    if executable != expected
        && (!executable
            .to_ascii_lowercase()
            .contains(".app/contents/macos/")
            || normalize_path_for_compare(&executable) != expected)
    {
        return false;
    }
    let arguments = &cmdline[executable.len()..];
    if workbuddy_acp_launcher(arguments) {
        return false;
    }
    !arguments
        .split_whitespace()
        .any(|arg| arg.starts_with("--type="))
}

// ELECTRON_RUN_AS_NODE uses the same executable as the desktop, without --type.
fn workbuddy_acp_launcher(command: &str) -> bool {
    let path = command.replace('\\', "/").to_ascii_lowercase();
    (path.contains("/providers/cockpit/workbuddy/") && path.contains("/launch.cjs"))
        || path.contains("/launcher.cjs")
}

#[test]
fn workbuddy_acp_children_are_not_desktop_sessions() {
    assert!(workbuddy_acp_launcher(
        r#"WorkBuddy.exe "C:\User Data\providers\cockpit\workbuddy\id\launch.cjs""#
    ));
    assert!(workbuddy_acp_launcher(
        "/Applications/WorkBuddy /tmp/profile/launcher.cjs"
    ));
    assert!(!workbuddy_acp_launcher(
        "/Applications/WorkBuddy --user-data-dir=/tmp/desktop"
    ));
}

#[cfg(test)]
mod workbuddy_product_manifest_tests {
    use super::*;

    fn write_product_manifest(root: &Path, body: &str) {
        let dir = root.join("resources/app.asar.unpacked/cli");
        std::fs::create_dir_all(&dir).expect("create product dir");
        std::fs::write(dir.join("product.json"), body).expect("write product.json");
    }

    fn write_vendor_binary(root: &Path, name: &str) -> PathBuf {
        let dir = root.join("resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11");
        std::fs::create_dir_all(&dir).expect("create vendor dir");
        let binary = dir.join(name);
        std::fs::write(&binary, b"").expect("write vendor binary");
        binary
    }

    #[test]
    fn nested_vendor_binary_is_recognized_as_the_international_product() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.12.5");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(
            &root,
            r#"{"productName":"WorkBuddy AI","applicationName":"workbuddy-ai","isOversea":true}"#,
        );
        let binary = write_vendor_binary(&root, "betterleaks.exe");

        assert!(workbuddy_product_is_international(&binary));
        #[cfg(target_os = "windows")]
        assert!(workbuddy_install_is_international(&binary));
    }

    #[test]
    fn nested_vendor_binary_of_the_domestic_product_stays_domestic() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(
            &root,
            r#"{"productName":"WorkBuddy","applicationName":"WorkBuddy"}"#,
        );
        let binary = write_vendor_binary(&root, "betterleaks.exe");

        assert!(!workbuddy_product_is_international(&binary));
        #[cfg(target_os = "windows")]
        assert!(!workbuddy_install_is_international(&binary));
    }

    #[test]
    fn desktop_binary_beside_the_manifest_resolves_to_that_manifest() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(&root, r#"{"productName":"WorkBuddy"}"#);
        let binary = root.join("WorkBuddy-app.exe");
        std::fs::write(&binary, b"").expect("write desktop binary");
        let expected = root.join("resources/app.asar.unpacked/cli/product.json");

        assert_eq!(
            workbuddy_product_manifest(&binary).as_deref(),
            Some(expected.as_path())
        );
        assert!(!workbuddy_product_is_international(&binary));
    }

    #[test]
    fn manifest_beyond_the_search_depth_is_not_picked_up() {
        let temp = tempfile::tempdir().expect("temp dir");
        let root = temp.path().join("versions/5.13.2");
        std::fs::create_dir_all(&root).expect("create version dir");
        write_product_manifest(&root, r#"{"productName":"WorkBuddy AI","isOversea":true}"#);
        let deep = root.join(
            "resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11/nested/deeper/deepest/extra1/extra2/tool.exe",
        );
        std::fs::create_dir_all(deep.parent().expect("vendor dir")).expect("create vendor dir");
        std::fs::write(&deep, b"").expect("write vendor binary");

        assert!(!workbuddy_product_is_international(&deep));
    }
}

#[cfg(test)]
mod workbuddy_desktop_executable_tests {
    use super::*;

    #[test]
    fn only_the_desktop_shell_counts_as_a_workbuddy_client() {
        assert!(is_workbuddy_desktop_executable(std::path::Path::new(
            r"C:/Program Files/WorkBuddy/WorkBuddy.exe"
        )));
        assert!(is_workbuddy_desktop_executable(std::path::Path::new(
            r"C:/Program Files/WorkBuddy/versions/5.13.2/WorkBuddy-app.exe"
        )));
    }

    #[test]
    fn vendored_helpers_and_the_ai_build_are_not_workbuddy_clients() {
        for path in [
            r"C:/Apps/WorkBuddyAI/versions/5.12.5/resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11/betterleaks.exe",
            r"C:/Program Files/WorkBuddy/versions/5.13.2/resources/app.asar.unpacked/cli/vendor/sandbox/5.13.15/sandbox-cli.exe",
            r"C:/Program Files/WorkBuddy/versions/5.13.2/resources/app.asar.unpacked/cli/vendor/ripgrep/x64-win32/rg.exe",
            r"C:/Apps/WorkBuddyAI/versions/5.12.5/WorkBuddyAI.exe",
            r"C:/Apps/WorkBuddyAI/versions/5.12.5/WorkBuddyAI-app.exe",
            r"C:/Program Files/WorkBuddy/versions/5.13.2/node.exe",
        ] {
            assert!(
                !is_workbuddy_desktop_executable(std::path::Path::new(path)),
                "must not be treated as the WorkBuddy client: {path}"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn running_app_candidates_never_offer_a_vendored_helper() {
        let signature = windows_app_launch_signature("workbuddy").expect("workbuddy signature");
        let vendor = std::path::Path::new(
            r"C:/Apps/WorkBuddyAI/versions/5.12.5/resources/app.asar.unpacked/cli/vendor/sandbox/5.12.11/betterleaks.exe",
        );
        let desktop =
            std::path::Path::new(r"C:/Program Files/WorkBuddy/versions/5.13.2/WorkBuddy-app.exe");
        let ai = std::path::Path::new(r"C:/Apps/WorkBuddyAI/versions/5.12.5/WorkBuddyAI.exe");

        assert!(!running_app_candidate_matches(
            "workbuddy",
            vendor,
            signature
        ));
        assert!(running_app_candidate_matches(
            "workbuddy",
            desktop,
            signature
        ));
        assert!(!running_app_candidate_matches("workbuddy", ai, signature));
    }
}

// The desktop and ACP can run the same binary. Only the default desktop
// can own the OAuth session in the default profile.
#[cfg(any(target_os = "windows", test))]
fn workbuddy_default_session_process(
    exe: &Path,
    args: &[std::ffi::OsString],
    default_dir: &str,
) -> bool {
    if args.is_empty() || !is_workbuddy_desktop_executable(exe) {
        return false;
    }
    let command = args
        .iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    if workbuddy_acp_launcher(&command) || is_helper_command_line(&command) {
        return false;
    }
    if let Some(dir) = extract_user_data_dir(args) {
        if normalize_path_for_compare(&dir) != default_dir {
            return false;
        }
    }
    !workbuddy_install_is_international(exe)
}

pub fn workbuddy_desktop_is_running() -> bool {
    #[cfg(target_os = "windows")]
    {
        // A launcher and its versioned shell have different paths. Limit this
        // path-independent check to session ownership, never closing or focusing.
        if let Some(default_dir) = get_default_workbuddy_user_data_dir_for_os() {
            let default_dir = normalize_path_for_compare(&default_dir);
            let (snapshot, empty) = collect_windows_sysinfo_candidates(|name| {
                is_workbuddy_desktop_executable(Path::new(name))
            });
            if !empty {
                let mut incomplete = false;
                for process in snapshot.processes().values() {
                    if let Some(exe) = process.exe().filter(|_| !process.cmd().is_empty()) {
                        if workbuddy_default_session_process(exe, process.cmd(), &default_dir) {
                            return true;
                        }
                    } else {
                        incomplete = true;
                    }
                }
                if !incomplete {
                    return false;
                }
            }
        }
    }
    resolve_workbuddy_pid(None, None).is_some()
}

#[test]
fn workbuddy_session_owner_excludes_acp_and_other_profiles() {
    let exe = Path::new("workbuddy/versions/5.13.2/WorkBuddy-app.exe");
    let default = normalize_path_for_compare("/profiles/workbuddy/app");
    let owns = |extra: &str| {
        let args = [exe.as_os_str().to_owned(), extra.into()];
        workbuddy_default_session_process(exe, &args, &default)
    };
    assert!(owns("--user-data-dir=/profiles/workbuddy/app"));
    assert!(owns("--start-minimized"));
    assert!(!owns("--user-data-dir=/profiles/another/app"));
    assert!(!owns("--type=renderer"));
    assert!(!owns("/providers/cockpit/workbuddy/id/launch.cjs"));
    assert!(!owns("/tmp/profile/launcher.cjs"));
    assert!(!workbuddy_default_session_process(exe, &[], &default));
}

// Compare normalized image paths. Only the official launcher can represent
// its own versions/<version>/WorkBuddy-app.exe. A pinned version stays exact.
#[cfg(any(target_os = "windows", test))]
fn workbuddy_windows_shell_matches(expected: &Path, actual: &Path) -> bool {
    if expected == actual {
        return is_workbuddy_desktop_executable(actual);
    }
    let Some(root) = expected.parent() else {
        return false;
    };
    let Some(version_dir) = actual.parent() else {
        return false;
    };
    expected
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("workbuddy.exe"))
        && actual
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("workbuddy-app.exe"))
        && version_dir.parent() == Some(root.join("versions").as_path())
        && !workbuddy_product_is_international(actual)
}

#[test]
fn workbuddy_launcher_only_matches_its_own_versioned_shell() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    let launcher = path.join("WorkBuddy.exe");
    let shell = path.join("versions/5.13.2/WorkBuddy-app.exe");
    assert!(workbuddy_windows_shell_matches(&launcher, &shell));
    assert!(workbuddy_windows_shell_matches(&shell, &shell));
    for other in [
        "other/versions/5.13.2/WorkBuddy-app.exe",
        "vendor/5.13/WorkBuddy-app.exe",
        "versions/5.13.2/WorkBuddyAI-app.exe",
        "versions/5.13.2/vendor/WorkBuddy-app.exe",
    ] {
        assert!(!workbuddy_windows_shell_matches(
            &launcher,
            &path.join(other)
        ));
    }
    assert!(!workbuddy_windows_shell_matches(
        &shell,
        &path.join("versions/5.12/WorkBuddy-app.exe")
    ));
    let cli = path.join("versions/5.13.2/resources/app.asar.unpacked/cli");
    std::fs::create_dir_all(&cli).unwrap();
    std::fs::write(cli.join("product.json"), r#"{"isOversea":true}"#).unwrap();
    assert!(!workbuddy_windows_shell_matches(&launcher, &shell));
}

#[cfg(target_os = "windows")]
fn collect_workbuddy_process_entries_from_powershell(
    expected_exe_path: &str,
) -> Vec<(u32, Option<String>)> {
    let mut entries = Vec::new();
    // Both the launcher and its versioned shell are candidates. Compare
    // their actual image paths in Rust, using the same rule as sysinfo.
    let script = r#"[Console]::OutputEncoding = [Text.Encoding]::UTF8
Get-CimInstance Win32_Process -Filter "Name='WorkBuddy.exe' OR Name='WorkBuddy-app.exe'" |
  Where-Object { $_.ExecutablePath -and $_.CommandLine } |
  ForEach-Object { "$($_.ProcessId)|$($_.ExecutablePath)|$($_.CommandLine)" }"#;
    let output = powershell_output_with_timeout(
        &["-NoProfile", "-Command", script],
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
        let mut parts = line.splitn(3, '|');
        let pid_str = parts.next().unwrap_or("").trim();
        let exe = parts.next().unwrap_or("").trim();
        if exe.is_empty()
            || !workbuddy_windows_shell_matches(
                Path::new(expected_exe_path),
                Path::new(&normalize_path_for_compare(exe)),
            )
        {
            continue;
        }
        let cmdline = parts.next().unwrap_or("").trim();
        let pid = match pid_str.parse::<u32>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let lower = cmdline.to_lowercase();
        if workbuddy_acp_launcher(&lower)
            || is_helper_command_line(&lower)
            || lower.contains("crashpad_handler")
        {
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

    let (system, snapshot_empty) =
        collect_windows_sysinfo_candidates(|name| is_workbuddy_desktop_executable(Path::new(name)));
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
        if workbuddy_acp_launcher(&args_line)
            || is_helper_command_line(&args_line)
            || args_line.contains("crashpad_handler")
        {
            continue;
        }

        match result.verified_exe(process.exe()) {
            Some(actual)
                if workbuddy_windows_shell_matches(Path::new(&expected), Path::new(&actual)) =>
            {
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
