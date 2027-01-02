//! Inspect the running Windows installation and configure the Tauri updater.
use super::windows_plan::{decide, register, Plan, RegisteredUpdater};
use std::io;
use std::path::Path;
use std::sync::Mutex;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

const PRODUCT: &str = r"Software\jlcodes\Cockpit Tools";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const NAME: &str = "Cockpit Tools";

static UPDATER: Mutex<Option<RegisteredUpdater>> = Mutex::new(None);

pub(super) fn bundle() -> Option<&'static str> {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    match bundle_type() {
        Some(BundleType::Nsis) => Some("nsis"),
        Some(BundleType::Msi) => Some("msi"),
        _ => None,
    }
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

fn detect_installation(target: Option<&str>) -> (bool, Plan) {
    let Ok(exe) = std::env::current_exe() else {
        return (false, Plan::Manual);
    };
    let Some(dir) = exe.parent() else {
        return (false, Plan::Manual);
    };
    if super::is_portable_directory(dir) {
        return (true, Plan::Manual);
    }
    if !exe.is_file() {
        return (false, Plan::Manual);
    }
    let kind = target
        .and_then(|value| value.rsplit('-').next())
        .unwrap_or_default();
    (false, plan(dir, kind).unwrap_or(Plan::Manual))
}

pub(super) fn install_status(
    app: &tauri::AppHandle,
    target: Option<&str>,
) -> Result<(bool, bool), String> {
    let (portable, decision) = detect_installation(target);
    let safe = register(&UPDATER, &decision, |arg| {
        let mut updater = tauri_plugin_updater::Builder::new();
        if let Some(arg) = arg {
            updater = updater.installer_arg(arg.clone());
        }
        app.plugin(updater.build())
            .map_err(|error| error.to_string())
    })?;
    Ok((portable, safe))
}
