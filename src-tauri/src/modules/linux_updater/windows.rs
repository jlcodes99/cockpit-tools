//! Keep the updater on the installation that was actually launched.
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, Prefix};
use std::sync::OnceLock;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const PRODUCT: &str = r"Software\jlcodes\Cockpit Tools";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const NAME: &str = "Cockpit Tools";

// The plugin captures installer arguments at registration, before the JS check.
// Never approve a later recovery if the captured argument is absent or stale.
static RECOVERY_ARG: OnceLock<OsString> = OnceLock::new();

pub(super) fn bundle() -> Option<&'static str> {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    match bundle_type() {
        Some(BundleType::Nsis) => Some("nsis"),
        Some(BundleType::Msi) => Some("msi"),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
enum Plan {
    Registered,
    Recover(OsString),
    Manual,
}

fn local_directory(path: &Path) -> Option<&str> {
    let s = path.to_str()?;
    let mut components = path.components();
    if !matches!(components.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || !matches!(components.next(), Some(Component::RootDir))
        || !matches!(components.next(), Some(Component::Normal(_)))
        || !components.all(|c| matches!(c, Component::Normal(_)))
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

fn read_path(key: &RegKey, name: &str) -> io::Result<Option<String>> {
    match key.get_value::<String, _>(name) {
        Ok(value) if value.is_empty() => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn uninstall_location(kind: &str) -> io::Result<String> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = if kind == "nsis" {
        user.open_subkey(UNINSTALL)?.open_subkey(NAME)?
    } else {
        // MSI keys are named by product code, which changes across releases.
        let uninstall = machine.open_subkey(UNINSTALL)?;
        let mut found = None;
        for name in uninstall.enum_keys() {
            let name = name?;
            if !name.starts_with('{') {
                continue;
            }
            let Ok(entry) = uninstall.open_subkey(name) else {
                continue;
            };
            if entry.get_value::<String, _>("DisplayName").ok().as_deref() == Some(NAME)
                && entry.get_value::<u32, _>("WindowsInstaller").ok() == Some(1)
            {
                if found.is_some() {
                    return Err(io::Error::other("Multiple Cockpit Tools registrations"));
                }
                found = Some(entry);
            }
        }
        found.ok_or_else(|| io::Error::other("No Cockpit Tools registration"))?
    };
    if key.get_value::<String, _>("Publisher")? != "jlcodes"
        || key.get_value::<String, _>("DisplayName")? != NAME
    {
        return Err(io::Error::other("Unexpected installer registration"));
    }
    key.get_value("InstallLocation")
}

fn decide(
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
    let saved = match kind {
        "nsis" if msi.is_none() => nsis,
        "msi" if nsis.is_none() => msi,
        _ => return Plan::Manual,
    };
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

fn plan(dir: &Path, kind: &str) -> io::Result<Plan> {
    let product = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PRODUCT);
    let (nsis, msi) = match product {
        Ok(key) => (read_path(&key, "")?, read_path(&key, "InstallDir")?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
        Err(e) => return Err(e),
    };
    Ok(decide(dir, kind, nsis.as_deref(), msi.as_deref(), || {
        // A guess based on directory permissions is not enough for recovery.
        if bundle() != Some(kind) {
            return None;
        }
        uninstall_location(kind).ok()
    }))
}

pub(crate) fn configure(builder: tauri_plugin_updater::Builder) -> tauri_plugin_updater::Builder {
    let (Some(kind), Ok(exe)) = (bundle(), std::env::current_exe()) else {
        return builder;
    };
    let Some(dir) = exe.parent() else {
        return builder;
    };
    if super::is_portable_directory(dir) {
        return builder;
    }
    match plan(dir, kind) {
        Ok(Plan::Recover(arg)) if RECOVERY_ARG.set(arg.clone()).is_ok() => {
            builder.installer_arg(arg)
        }
        _ => builder,
    }
}

fn supported(plan: &Plan, captured: Option<&OsString>) -> bool {
    match plan {
        Plan::Registered => true,
        Plan::Recover(arg) => captured == Some(arg),
        Plan::Manual => false,
    }
}

pub(super) fn install_status(target: Option<&str>) -> (bool, bool) {
    let Ok(exe) = std::env::current_exe() else {
        return (false, false);
    };
    let Some(dir) = exe.parent() else {
        return (false, false);
    };
    if super::is_portable_directory(dir) {
        return (true, false);
    }
    if !exe.is_file() {
        return (false, false);
    }
    let kind = target
        .and_then(|value| value.rsplit('-').next())
        .unwrap_or_default();
    let decision = plan(dir, kind).unwrap_or(Plan::Manual);
    (false, supported(&decision, RECOVERY_ARG.get()))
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
