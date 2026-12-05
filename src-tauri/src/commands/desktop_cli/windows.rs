use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ};
use winreg::types::{FromRegValue, ToRegValue};
use winreg::{RegKey, RegValue};

pub(super) fn install_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|directory| directory.join("Cockpit Tools").join("bin"))
}

pub(super) fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub(super) fn quote_command(path: &Path) -> String {
    format!("& '{}'", path.to_string_lossy().replace('\'', "''"))
}

pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    let normalized = |path: &Path| {
        path.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    normalized(a) == normalized(b)
}

#[derive(Default)]
pub(super) struct ShellPath {
    directories: Option<Vec<PathBuf>>,
}

impl ShellPath {
    pub(super) fn known(&self) -> bool {
        self.directories.is_some()
    }

    pub(super) fn can_add_to_path(&self) -> bool {
        self.known()
    }

    pub(super) fn first_cli(&self) -> Option<PathBuf> {
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        self.directories
            .as_ref()?
            .iter()
            .filter(|directory| directory.is_absolute())
            .flat_map(|directory| {
                extensions
                    .split(';')
                    .filter(|extension| !extension.is_empty())
                    .map(move |extension| directory.join(format!("cockpit-cli{extension}")))
            })
            .find(|candidate| is_executable(candidate))
    }

    pub(super) fn add_to_path(&self, directory: &Path) -> io::Result<()> {
        if directory
            .as_os_str()
            .encode_wide()
            .any(|unit| unit == u16::from(b';'))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "PATH directory contains ';'",
            ));
        }
        if self
            .directories
            .as_ref()
            .is_some_and(|paths| paths.iter().any(|entry| same_path(entry, directory)))
        {
            return Ok(());
        }
        let (user, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Environment")?;
        let old = path_value(&user)?;
        if split_value(&old)?
            .iter()
            .any(|entry| same_path(entry, directory))
        {
            return Ok(());
        }
        let mut path = OsString::from_reg_value(&old)?;
        if !path.is_empty() {
            path.push(";");
        }
        path.push(directory.as_os_str());
        let mut updated = path.to_reg_value();
        updated.vtype = old.vtype;
        user.set_raw_value("Path", &updated)?;
        // Explorer picks up the updated user environment for new terminals.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("Environment").as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                1000,
                None,
            );
        }
        Ok(())
    }
}

pub(super) async fn read_shell_path() -> ShellPath {
    let directories = tauri::async_runtime::spawn_blocking(registry_paths)
        .await
        .ok()
        .and_then(Result::ok);
    ShellPath { directories }
}

fn registry_paths() -> io::Result<Vec<PathBuf>> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")?;
    let mut directories = split_value(&path_value(&machine)?)?;
    match RegKey::predef(HKEY_CURRENT_USER).open_subkey("Environment") {
        Ok(user) => directories.extend(split_value(&path_value(&user)?)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(directories)
}

fn path_value(key: &RegKey) -> io::Result<RegValue> {
    match key.get_raw_value("Path") {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut value = OsStr::new("").to_reg_value();
            value.vtype = REG_EXPAND_SZ;
            Ok(value)
        }
        value => value,
    }
}

fn split_value(value: &RegValue) -> io::Result<Vec<PathBuf>> {
    let raw = OsString::from_reg_value(value)?;
    let expanded = if value.vtype == REG_EXPAND_SZ {
        expand(&raw)?
    } else {
        raw
    };
    Ok(std::env::split_paths(&expanded).collect())
}

fn expand(raw: &OsStr) -> io::Result<OsString> {
    let input: Vec<u16> = raw.encode_wide().chain(std::iter::once(0)).collect();
    let input = PCWSTR(input.as_ptr());
    let size = unsafe { ExpandEnvironmentStringsW(input, None) } as usize;
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut expanded = vec![0; size];
    let written = unsafe { ExpandEnvironmentStringsW(input, Some(&mut expanded)) } as usize;
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    if written > size {
        return Err(io::Error::other("Environment changed while reading PATH"));
    }
    Ok(OsString::from_wide(&expanded[..written - 1]))
}
