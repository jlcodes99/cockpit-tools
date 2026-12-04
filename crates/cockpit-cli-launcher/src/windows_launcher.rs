use std::{
    env, io,
    path::Path,
    process::{Command, Stdio},
};
use windows_sys::Win32::{
    System::Console::SetConsoleCtrlHandler,
    UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    },
};
use winreg::{
    enums::*,
    types::{FromRegValue, ToRegValue},
    RegKey,
};

pub fn run() -> io::Result<i32> {
    let executable = env::current_exe()?;
    let directory = executable
        .parent()
        .ok_or_else(|| io::Error::other("launcher has no parent directory"))?;
    let mut args = env::args_os().skip(1).peekable();

    if let Some(add) = match args.peek().and_then(|arg| arg.to_str()) {
        Some("--install-shell-path") => Some(true),
        Some("--remove-shell-path") => Some(false),
        _ => None,
    } {
        args.next();
        if args.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unexpected installer arguments",
            ));
        }
        update_user_path(directory, add)?;
        return Ok(0);
    }

    // The child attaches to the same console and handles Ctrl+C. Keep this process waiting
    // for its exit status rather than letting its default console handler exit independently.
    unsafe { SetConsoleCtrlHandler(None, 1) };
    let install_dir = directory
        .parent()
        .ok_or_else(|| io::Error::other("launcher is not in the installation's bin directory"))?;
    let app = ["cockpit-tools.exe", "Cockpit Tools.exe"]
        .into_iter()
        .map(|name| install_dir.join(name))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Cockpit Tools is missing from this installation",
            )
        })?;
    let status = Command::new(app)
        .arg("--cockpit-cli")
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    Ok(status.code().unwrap_or(1))
}

fn update_user_path(directory: &Path, add: bool) -> io::Result<()> {
    let directory = directory
        .to_str()
        .ok_or_else(|| io::Error::other("installation path is not valid Unicode"))?;
    if directory.contains(';') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "installation path contains a semicolon",
        ));
    }
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let key = match user.open_subkey_with_flags("Environment", KEY_QUERY_VALUE | KEY_SET_VALUE) {
        Ok(key) => key,
        Err(error) if error.kind() == io::ErrorKind::NotFound && add => {
            user.create_subkey("Environment")?.0
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let (path, value_type) = match key.get_raw_value("Path") {
        Ok(raw) => (String::from_reg_value(&raw)?, raw.vtype),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (String::new(), REG_EXPAND_SZ),
        Err(error) => return Err(error),
    };
    if let Some(next) = changed_path(&path, directory, add) {
        let mut value = next.to_reg_value();
        value.vtype = value_type;
        key.set_raw_value("Path", &value)?;
        let environment: Vec<_> = "Environment\0".encode_utf16().collect();
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                environment.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                1000,
                std::ptr::null_mut(),
            );
        }
    }
    Ok(())
}

fn changed_path(path: &str, directory: &str, add: bool) -> Option<String> {
    let matches_directory = |entry: &str| {
        entry
            .trim()
            .trim_matches('"')
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(directory.trim_end_matches(['\\', '/']))
    };
    let present = path.split(';').any(matches_directory);
    match (add, present) {
        (true, false) => Some(if path.is_empty() {
            directory.to_owned()
        } else {
            format!("{path};{directory}")
        }),
        (false, true) => Some(
            path.split(';')
                .filter(|entry| !matches_directory(entry))
                .collect::<Vec<_>>()
                .join(";"),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_registration_is_idempotent_and_preserves_other_entries() {
        let directory = r"C:\Program Files\Cockpit Tools";
        let existing = r"%USERPROFILE%\bin;D:\tools";
        let installed = changed_path(existing, directory, true).unwrap();
        assert_eq!(installed, format!("{existing};{directory}"));
        assert_eq!(changed_path(&installed, directory, true), None);
        assert_eq!(
            changed_path(&installed, &directory.to_ascii_lowercase(), false).as_deref(),
            Some(existing)
        );
        assert_eq!(changed_path(existing, directory, false), None);
    }
}
