use std::path::{Path, PathBuf};
use std::process::Command;

const LAUNCHER: &str = "Gemini.exe";
const SWITCH_ACCOUNT: &str = "--switch-account";

#[cfg(target_os = "windows")]
#[path = "gemini_desktop_windows_native.rs"]
pub(crate) mod native;

fn launcher_in(install_dir: &Path) -> Option<PathBuf> {
    let launcher = install_dir.join(LAUNCHER);
    (install_dir.is_absolute() && launcher.is_file()).then_some(launcher)
}

fn launcher_command(launcher: &Path, switch_account: bool) -> Result<Command, String> {
    let install_dir = launcher.parent().ok_or("GEMINI_DESKTOP_NOT_FOUND")?;
    let mut command = Command::new(launcher);
    command.current_dir(install_dir);
    if switch_account {
        command.arg(SWITCH_ACCOUNT);
    }
    Ok(command)
}

fn is_installed_process(path: &Path, install_dir: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if !path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(LAUNCHER))
    {
        return false;
    }
    let same_path =
        |left: &Path, right: &Path| left.as_os_str().eq_ignore_ascii_case(right.as_os_str());
    same_path(parent, install_dir)
        || (parent
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("app-"))
            && parent
                .parent()
                .is_some_and(|root| same_path(root, install_dir)))
}

#[cfg(target_os = "windows")]
use crate::models::gemini_desktop::{
    GeminiDesktopAuthFlow, GeminiDesktopClientInfo, GeminiDesktopStatus,
};

#[cfg(target_os = "windows")]
fn read_registration(name: &str) -> Option<String> {
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
        },
    };

    let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Gemini");
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let name = PCWSTR(name.as_ptr());
    let mut bytes = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS || bytes < 2 || bytes > 65536 || bytes % 2 != 0 {
        return None;
    }
    let mut value = vec![0u16; bytes as usize / 2];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = value.iter().position(|&unit| unit == 0)?;
    String::from_utf16(&value[..end])
        .ok()
        .filter(|value| !value.trim().is_empty())
}

#[cfg(target_os = "windows")]
fn installation() -> Option<(PathBuf, Option<String>)> {
    if let Some(launcher) = read_registration("InstallLocation")
        .map(|path| PathBuf::from(path.trim().trim_matches('"')))
        .and_then(|path| launcher_in(&path))
    {
        return Some((launcher, read_registration("DisplayVersion")));
    }
    let default_dir = dirs::data_local_dir()?.join("Google").join("Gemini");
    launcher_in(&default_dir).map(|launcher| (launcher, None))
}

#[cfg(target_os = "windows")]
pub(super) fn status() -> GeminiDesktopStatus {
    if installation().is_some() {
        GeminiDesktopStatus::Available
    } else {
        GeminiDesktopStatus::NotFound
    }
}

#[cfg(target_os = "windows")]
pub(super) fn info() -> GeminiDesktopClientInfo {
    let installed = installation();
    let app_path = installed
        .as_ref()
        .map(|(path, _)| path.to_string_lossy().into_owned());
    let running = installed
        .as_ref()
        .and_then(|(path, _)| path.parent())
        .is_some_and(is_running);
    let native_config = installed
        .as_ref()
        .and_then(|(launcher, _)| launcher.parent())
        .and_then(native::enabled_root)
        .and_then(|root| native::config(&root).ok().map(|(_, config)| config));
    let stored_aliases = native_config
        .as_ref()
        .map(native::aliases)
        .unwrap_or_default();
    let is_installed = installed.is_some();
    let auth_flow = if native_config.is_some() {
        GeminiDesktopAuthFlow::Oauth
    } else {
        GeminiDesktopAuthFlow::WindowsClient
    };
    GeminiDesktopClientInfo {
        status: if is_installed {
            GeminiDesktopStatus::Available
        } else {
            GeminiDesktopStatus::NotFound
        },
        auth_flow,
        native_account_management: is_installed,
        account_picker: false,
        app_path,
        version: installed.and_then(|(_, version)| version),
        running,
        active_user_alias: native_config.and_then(|config| config.active),
        stored_aliases,
    }
}

#[cfg(target_os = "windows")]
fn is_running(install_dir: &Path) -> bool {
    !process_ids(install_dir).1.is_empty()
}

#[cfg(target_os = "windows")]
fn process_ids(install_dir: &Path) -> (sysinfo::System, Vec<sysinfo::Pid>) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let pids: Vec<_> = system
        .processes_by_exact_name(LAUNCHER.as_ref())
        .map(|process| process.pid())
        .collect();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    );
    let matched = pids
        .into_iter()
        .filter(|&pid| {
            system
                .process(pid)
                .and_then(|process| process.exe())
                .is_some_and(|path| is_installed_process(path, install_dir))
        })
        .collect();
    (system, matched)
}

#[cfg(target_os = "windows")]
pub(super) fn launch() -> Result<(), String> {
    launch_client(false)
}

#[cfg(target_os = "windows")]
pub(super) fn open_account_picker() -> Result<(), String> {
    launch_client(true)
}

#[cfg(target_os = "windows")]
fn launch_client(switch_account: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    // The registered launcher selects the installed app-* directory and forwards its arguments.
    let (launcher, _) = installation().ok_or("GEMINI_DESKTOP_NOT_FOUND")?;
    launcher_command(&launcher, switch_account)?
        .creation_flags(0x08000000)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("GEMINI_DESKTOP_LAUNCH_FAILED: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_stable_installed_launcher_and_matches_only_its_processes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let active = root.join("app-1.21.1").join(LAUNCHER);
        std::fs::create_dir(active.parent().unwrap()).unwrap();
        std::fs::write(&active, b"fixture").unwrap();
        assert!(launcher_in(root).is_none());
        let launcher = root.join(LAUNCHER);
        std::fs::write(&launcher, b"fixture").unwrap();
        assert_eq!(launcher_in(root), Some(launcher.clone()));
        assert!(is_installed_process(&launcher, root));
        assert!(is_installed_process(&active, root));
        assert!(!is_installed_process(
            &root.join("app-1.21.1/GeminiAppLauncher.exe"),
            root
        ));
        assert!(!is_installed_process(
            &root.join("unrelated/app-1.21.1").join(LAUNCHER),
            root
        ));
    }

    #[test]
    fn account_switching_opens_the_official_picker_without_account_data() {
        let root = tempfile::tempdir().unwrap();
        let launcher = root.path().join(LAUNCHER);
        let picker = launcher_command(&launcher, true).unwrap();
        assert_eq!(picker.get_program(), launcher.as_os_str());
        assert_eq!(picker.get_current_dir(), Some(root.path()));
        assert_eq!(picker.get_args().collect::<Vec<_>>(), ["--switch-account"]);
        assert_eq!(
            launcher_command(&launcher, false)
                .unwrap()
                .get_args()
                .count(),
            0
        );
    }
}
