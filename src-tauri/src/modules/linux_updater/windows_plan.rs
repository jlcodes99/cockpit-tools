//! Pure Windows installer decisions. Validate drive paths lexically on every host.
//! Never resolve an arbitrary registry path on the filesystem.
use std::ffi::OsString;
use std::path::Path;
use std::sync::Mutex;

// The plugin captures installer arguments at registration, before the JS check.
// Never approve a later recovery if the captured argument is absent or stale.
pub(super) struct RegisteredUpdater {
    recovery_arg: Option<OsString>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Plan {
    Registered,
    Recover(OsString),
    Manual,
}

fn local_directory(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let bytes = s.as_bytes();
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'/' | b'\\')
        || s.trim_end_matches(['\\', '/']).len() <= 3
        || s.contains(['"', '\r', '\n', '\0'])
        || s[2..].contains(':')
        || s.split(['\\', '/']).any(|part| part.ends_with([' ', '.']))
    {
        return None;
    }
    Some(s.trim_end_matches(['\\', '/']))
}

// Compare only with the running path. Do not follow an arbitrary path from
// the registry (in particular, never probe network shares or WSL mounts).
fn same_dir(current: &str, saved: &str) -> bool {
    local_directory(Path::new(saved)).is_some_and(|path| {
        path.replace('/', "\\")
            .eq_ignore_ascii_case(&current.replace('/', "\\"))
    })
}

pub(super) fn decide(
    dir: &Path,
    kind: &str,
    nsis: Option<&str>,
    msi: Option<&str>,
    fallback: impl FnOnce() -> Option<String>,
) -> Plan {
    let Some(current) = local_directory(dir) else {
        return Plan::Manual;
    };
    // NSIS reads the unnamed value. WiX prefers InstallDir, but can also
    // import the NSIS value. Never cross installer types to recover a path.
    let (saved, other) = match kind {
        "nsis" => (nsis, msi),
        "msi" => (msi, nsis),
        _ => return Plan::Manual,
    };
    if other.is_some_and(|path| saved.is_none() || !same_dir(current, path)) {
        return Plan::Manual;
    }
    if let Some(path) = saved {
        return if same_dir(current, path) {
            Plan::Registered
        } else {
            Plan::Manual
        };
    }
    let Some(location) = fallback() else {
        return Plan::Manual;
    };
    // Tauri's NSIS uninstall entry wraps InstallLocation in double quotes.
    let unquoted = location
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(&location);
    if !same_dir(current, unquoted) {
        return Plan::Manual;
    }
    // Only the executable's own directory can become an argument. NSIS
    // requires /D last and unquoted. The plugin joins MSI arguments with spaces.
    let arg = if kind == "nsis" {
        format!("/D={current}")
    } else {
        format!("INSTALLDIR=\"{current}\"")
    };
    Plan::Recover(arg.into())
}

// Only register once, even when a manual check overlaps the startup probe.
// Directory detection runs on the blocking worker and outside the registration lock.
pub(super) fn register(
    state: &Mutex<Option<RegisteredUpdater>>,
    plan: &Plan,
    install: impl FnOnce(Option<&OsString>) -> Result<(), String>,
) -> Result<bool, String> {
    let mut state = state.lock().map_err(|error| error.to_string())?;
    if state.is_none() {
        let recovery_arg = match plan {
            Plan::Recover(arg) => Some(arg.clone()),
            _ => None,
        };
        install(recovery_arg.as_ref())?;
        *state = Some(RegisteredUpdater { recovery_arg });
    }
    Ok(supported(
        plan,
        state.as_ref().and_then(|item| item.recovery_arg.as_ref()),
    ))
}

fn supported(plan: &Plan, captured: Option<&OsString>) -> bool {
    match plan {
        Plan::Registered => true,
        Plan::Recover(arg) => captured == Some(arg),
        Plan::Manual => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = r"D:\工具\Cockpit Tools";
    const OTHER: &str = r"C:\Program Files\Cockpit Tools";

    #[test]
    fn normal_installs_do_not_need_extra_arguments() {
        for (kind, nsis, msi) in [
            ("nsis", Some(r"d:\工具\COCKPIT Tools\"), None),
            ("msi", None, Some("D:/工具/Cockpit Tools/")),
            ("nsis", Some(DIR), Some(DIR)),
            ("msi", Some(DIR), Some(DIR)),
        ] {
            let plan = decide(Path::new(DIR), kind, nsis, msi, || {
                panic!("unexpected fallback")
            });
            assert_eq!(plan, Plan::Registered);
            assert!(supported(&plan, None));
        }
    }

    #[test]
    fn moved_install_never_uses_default_or_overrides_a_conflict() {
        for (kind, nsis, msi) in [
            ("nsis", Some(OTHER), None),
            ("msi", None, Some(OTHER)),
            ("nsis", Some(DIR), Some(OTHER)),
            ("msi", Some(OTHER), Some(DIR)),
            ("msi", Some(DIR), None),
            ("nsis", None, Some(DIR)),
            ("unknown", Some(DIR), None),
        ] {
            assert_eq!(
                decide(Path::new(DIR), kind, nsis, msi, || Some(DIR.into())),
                Plan::Manual
            );
        }
    }

    #[test]
    fn missing_location_requires_matching_uninstall_registration() {
        for kind in ["msi", "nsis"] {
            for fallback in [
                None,
                Some(OTHER),
                Some(r"D:\工具\Cockpit Tools-old"),
                Some(""),
            ] {
                assert_eq!(
                    decide(Path::new(DIR), kind, None, None, || fallback
                        .map(str::to_owned)),
                    Plan::Manual
                );
            }
        }
    }

    #[test]
    fn nsis_uses_unquoted_final_directory_with_spaces() {
        let plan = decide(Path::new(DIR), "nsis", None, None, || {
            Some(format!("\"{DIR}\""))
        });
        assert_eq!(plan, Plan::Recover(OsString::from(format!("/D={DIR}"))));
    }

    #[test]
    fn msi_quotes_only_the_property_value() {
        let plan = decide(Path::new(DIR), "msi", None, None, || {
            Some(format!("{DIR}\\"))
        });
        assert_eq!(
            plan,
            Plan::Recover(OsString::from(format!("INSTALLDIR=\"{DIR}\"")))
        );
    }

    #[test]
    fn registration_is_retryable_and_preserves_the_captured_directory() {
        let state = Mutex::new(None);
        let current = Plan::Recover(OsString::from(format!("/D={DIR}")));
        assert!(register(&state, &current, |_| Err("failed".into())).is_err());
        assert!(register(&state, &current, |arg| {
            assert_eq!(arg, Some(&OsString::from(format!("/D={DIR}"))));
            Ok(())
        })
        .unwrap());
        let other = Plan::Recover(OsString::from(format!("/D={OTHER}")));
        assert!(!register(&state, &other, |_| panic!("registered twice")).unwrap());
        assert!(register(&state, &current, |_| panic!("registered twice")).unwrap());
        assert!(!register(&state, &Plan::Manual, |_| panic!("registered twice")).unwrap());
    }

    #[test]
    fn missing_record_after_startup_does_not_approve_unbound_recovery() {
        let plan = decide(Path::new(DIR), "nsis", None, None, || Some(DIR.into()));
        assert!(!supported(&plan, None));
        assert!(!supported(&plan, Some(&OsString::from("/D=C:\\Other"))));
        assert!(supported(&plan, Some(&OsString::from(format!("/D={DIR}")))));
        assert!(!supported(
            &Plan::Manual,
            Some(&OsString::from(format!("/D={DIR}")))
        ));
    }

    #[test]
    fn reject_root_relative_unc_and_malformed_paths() {
        for dir in [
            r"D:\",
            "D:",
            "D:folder",
            "D:////",
            "1:/apps",
            "relative",
            r"\\server\share\Cockpit Tools",
            r"\\?\D:\Apps",
            r"D:\Apps\..\Other",
            r#"D:\Apps" test"#,
            r"D:\Apps:alternate",
            r"D:\Apps.",
            "D:\\Apps\n",
        ] {
            assert_eq!(
                decide(Path::new(dir), "nsis", None, None, || Some(dir.into())),
                Plan::Manual,
                "{dir}"
            );
        }
    }

    #[test]
    fn updater_config_accepts_windows_installer_arguments() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
        let config: tauri_plugin_updater::Config =
            serde_json::from_value(json["plugins"]["updater"].clone()).unwrap();
        assert!(config.windows.unwrap().installer_args.is_empty());
    }
}
