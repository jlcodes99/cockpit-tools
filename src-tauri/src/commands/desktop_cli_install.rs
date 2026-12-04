#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CliInstallStatus {
    Available,
    Installed,
    Conflict,
    Unavailable,
}

#[tauri::command]
pub(crate) fn get_desktop_cli_install_status() -> CliInstallStatus {
    #[cfg(target_os = "macos")]
    if let Some(app) = macos::installed_app_executable() {
        return macos::status(&app);
    }
    CliInstallStatus::Unavailable
}

#[tauri::command]
pub(crate) async fn install_desktop_cli_command() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return tauri::async_runtime::spawn_blocking(macos::install)
        .await
        .map_err(|error| error.to_string())?;

    #[cfg(not(target_os = "macos"))]
    Err("unsupported_platform".to_owned())
}

#[cfg(target_os = "macos")]
mod macos {
    use super::CliInstallStatus;
    use std::{
        fs, io,
        os::unix::fs::symlink,
        path::{Path, PathBuf},
        process::Command,
    };

    const COMMAND_DIR: &str = "/usr/local/bin";
    const COMMAND_PATH: &str = "/usr/local/bin/cockpit-cli";
    const APPLE_SILICON_BREW_COMMAND: &str = "/opt/homebrew/bin/cockpit-cli";
    const INSTALL_SCRIPT: &str = r#"
on run argv
    do shell script ("/bin/mkdir -p /usr/local/bin && test ! -e /usr/local/bin/cockpit-cli && test ! -L /usr/local/bin/cockpit-cli && /bin/ln -sh " & quoted form of (item 1 of argv) & " /usr/local/bin/cockpit-cli") with administrator privileges
end run
"#;

    pub(super) fn installed_app_executable() -> Option<PathBuf> {
        let executable = std::env::current_exe().ok()?.canonicalize().ok()?;
        let executable_dir = executable.parent()?;
        let contents = executable_dir.parent()?;
        let bundle = contents.parent()?;
        let applications = fs::canonicalize("/Applications").ok()?;
        (executable_dir.file_name()? == "MacOS"
            && contents.file_name()? == "Contents"
            && bundle.extension()? == "app"
            && bundle.parent()? == applications)
            .then_some(executable)
    }

    fn link_status(command: &Path, executable: &Path) -> CliInstallStatus {
        match fs::symlink_metadata(command) {
            Ok(info) if info.file_type().is_symlink() => match command.canonicalize() {
                Ok(target) if target == executable => CliInstallStatus::Installed,
                _ => CliInstallStatus::Conflict,
            },
            Ok(_) => CliInstallStatus::Conflict,
            Err(error) if error.kind() == io::ErrorKind::NotFound => CliInstallStatus::Available,
            Err(_) => CliInstallStatus::Unavailable,
        }
    }

    pub(super) fn status(executable: &Path) -> CliInstallStatus {
        match link_status(Path::new(APPLE_SILICON_BREW_COMMAND), executable) {
            CliInstallStatus::Available => link_status(Path::new(COMMAND_PATH), executable),
            status => status,
        }
    }

    pub(super) fn install() -> Result<(), String> {
        let executable = installed_app_executable().ok_or("unavailable")?;
        match status(&executable) {
            CliInstallStatus::Installed => return Ok(()),
            CliInstallStatus::Conflict => return Err("conflict".to_owned()),
            CliInstallStatus::Unavailable => return Err("unavailable".to_owned()),
            CliInstallStatus::Available => {}
        }

        match fs::create_dir_all(COMMAND_DIR).and_then(|_| symlink(&executable, COMMAND_PATH)) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err("conflict".to_owned())
            }
            Err(error) => return Err(error.to_string()),
        }

        let result = Command::new("/usr/bin/osascript")
            .args(["-e", INSTALL_SCRIPT])
            .arg(&executable)
            .output()
            .map_err(|error| error.to_string())?;
        if result.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&result.stderr).trim().to_owned())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn does_not_replace_other_commands_or_dangling_links() {
            let directory = tempfile::tempdir().unwrap();
            let command = directory.path().join("cockpit-cli");
            let app = directory.path().join("Cockpit Tools");
            fs::write(&app, "fixture").unwrap();
            let app = app.canonicalize().unwrap();
            assert!(matches!(
                link_status(&command, &app),
                CliInstallStatus::Available
            ));
            symlink(directory.path().join("missing-app"), &command).unwrap();
            assert!(matches!(
                link_status(&command, &app),
                CliInstallStatus::Conflict
            ));
            fs::remove_file(&command).unwrap();
            symlink(&app, &command).unwrap();
            assert!(matches!(
                link_status(&command, &app),
                CliInstallStatus::Installed
            ));
        }
    }
}
