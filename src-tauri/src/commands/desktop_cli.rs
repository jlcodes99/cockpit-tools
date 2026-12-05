use serde::Serialize;

#[cfg(target_os = "macos")]
#[path = "desktop_cli/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "desktop_cli/windows.rs"]
mod platform;

#[cfg(any(target_os = "macos", windows))]
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CliStatus {
    supported: bool,
    bundled: bool,
    installed: bool,
    update_available: bool,
    on_path: Option<bool>,
    can_add_to_path: bool,
    host_ready: bool,
    install_path: Option<String>,
    shadowed_by: Option<String>,
    verification_command: Option<String>,
    skill_command: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum McpConfigFormat {
    Codex,
    Json,
}

#[tauri::command]
pub(crate) fn desktop_cli_mcp_config(format: McpConfigFormat) -> Result<String, String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let executable = CliPaths::resolve()?.installed;
        let environment = ["COCKPIT_TOOLS_PROFILE", "COCKPIT_TOOLS_DATA_DIR"]
            .into_iter()
            .filter_map(|key| {
                std::env::var(key)
                    .ok()
                    .filter(|value| !value.is_empty())
                    .map(|value| (key, value))
            })
            .collect();
        format_mcp_config(executable.to_string_lossy().as_ref(), format, environment)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = format;
        Err("unsupported_platform".into())
    }
}

#[cfg(any(target_os = "macos", windows))]
fn format_mcp_config(
    command: &str,
    format: McpConfigFormat,
    environment: std::collections::BTreeMap<&str, String>,
) -> Result<String, String> {
    match format {
        McpConfigFormat::Codex => {
            let mut config = format!(
                "[mcp_servers.cockpit-tools]\ncommand = {}\nargs = [\"mcp\"]\n",
                toml_edit::Value::from(command)
            );
            if !environment.is_empty() {
                config.push_str("\n[mcp_servers.cockpit-tools.env]\n");
                for (key, value) in environment {
                    config.push_str(&format!("{key} = {}\n", toml_edit::Value::from(value)));
                }
            }
            Ok(config)
        }
        McpConfigFormat::Json => {
            let mut server = serde_json::json!({ "command": command, "args": ["mcp"] });
            if !environment.is_empty() {
                server["env"] = serde_json::json!(environment);
            }
            serde_json::to_string_pretty(
                &serde_json::json!({ "mcpServers": { "cockpit-tools": server } }),
            )
            .map_err(|error| error.to_string())
        }
    }
}

#[tauri::command]
pub(crate) async fn desktop_cli_export_skill(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;

    const SKILL: &str = include_str!("../../../skills/cockpit-local/SKILL.md");
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name("SKILL.md")
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        crate::modules::atomic_write::write_string_atomic(&path, SKILL)?;
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(any(target_os = "macos", windows))]
const CLI_NAME: &str = if cfg!(windows) {
    "cockpit-cli.exe"
} else {
    "cockpit-cli"
};

#[cfg(any(target_os = "macos", windows))]
const BUNDLED_CLI_NAME: &str = if cfg!(windows) {
    "cockpit-cli-bundled.exe"
} else {
    "cockpit-cli-bundled"
};

#[tauri::command]
pub(crate) async fn desktop_cli_status() -> Result<CliStatus, String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let paths = CliPaths::resolve()?;
        let shell = platform::read_shell_path().await;
        tauri::async_runtime::spawn_blocking(move || paths.status(&shell))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    Ok(CliStatus::default())
}

#[tauri::command]
pub(crate) async fn desktop_cli_install() -> Result<CliStatus, String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let paths = CliPaths::resolve()?;
        tauri::async_runtime::spawn_blocking(move || paths.install())
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        desktop_cli_status().await
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    Err("unsupported_platform".into())
}

#[tauri::command]
pub(crate) async fn desktop_cli_add_to_path() -> Result<CliStatus, String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        let paths = CliPaths::resolve()?;
        let shell = platform::read_shell_path().await;
        tauri::async_runtime::spawn_blocking(move || {
            if !platform::is_executable(&paths.installed) {
                return Err(io::Error::new(io::ErrorKind::NotFound, "cockpit-cli"));
            }
            shell.add_to_path(paths.directory())
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        desktop_cli_status().await
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    Err("unsupported_platform".into())
}

#[cfg(any(target_os = "macos", windows))]
struct CliPaths {
    bundled: Option<PathBuf>,
    installed: PathBuf,
}

#[cfg(any(target_os = "macos", windows))]
impl CliPaths {
    fn resolve() -> Result<Self, String> {
        let directory = platform::install_dir().ok_or("cli_install_directory_unavailable")?;
        let bundled = if tauri::is_dev() {
            None
        } else {
            Some(
                std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .with_file_name(BUNDLED_CLI_NAME),
            )
        };
        Ok(Self {
            bundled,
            installed: directory.join(CLI_NAME),
        })
    }

    fn directory(&self) -> &Path {
        self.installed
            .parent()
            .expect("CLI path has an installation directory")
    }

    fn status(&self, shell: &platform::ShellPath) -> Result<CliStatus, String> {
        let bundled = self
            .bundled
            .as_deref()
            .filter(|path| platform::is_executable(path));
        let installed = platform::is_executable(&self.installed);
        let update_available = match (installed, bundled) {
            (true, Some(source)) => {
                !same_binary(source, &self.installed).map_err(|e| e.to_string())?
            }
            _ => false,
        };
        let resolved = shell.first_cli();
        let (on_path, shadowed_by) = match resolved {
            Some(path) if platform::same_path(&path, &self.installed) => (Some(true), None),
            Some(path) => (Some(false), Some(path.to_string_lossy().into_owned())),
            None => (shell.known().then_some(false), None),
        };
        let verification_command = installed.then(|| {
            let command = if on_path == Some(true) {
                "cockpit-cli".into()
            } else {
                platform::quote_command(&self.installed)
            };
            format!("{command} doctor --json")
        });
        let skill_command =
            installed.then(|| format!("{} skill", platform::quote_command(&self.installed)));
        Ok(CliStatus {
            supported: true,
            bundled: bundled.is_some(),
            installed,
            update_available,
            on_path,
            can_add_to_path: shell.can_add_to_path(),
            host_ready: host_ready(),
            install_path: Some(self.installed.to_string_lossy().into_owned()),
            shadowed_by,
            verification_command,
            skill_command,
        })
    }

    fn install(&self) -> io::Result<()> {
        let source = self
            .bundled
            .as_deref()
            .filter(|path| platform::is_executable(path))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "bundled cockpit-cli"))?;
        fs::create_dir_all(self.directory())?;
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory().join(".install.lock"))?;
        fs2::FileExt::try_lock_exclusive(&lock)?;
        match fs::symlink_metadata(&self.installed) {
            Ok(metadata) if !metadata.is_file() => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    self.installed.display().to_string(),
                ));
            }
            Ok(_)
                if platform::is_executable(&self.installed)
                    && same_binary(source, &self.installed)? =>
            {
                return Ok(())
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        let temporary = tempfile::NamedTempFile::new_in(self.directory())?;
        fs::copy(source, temporary.path())?;
        temporary.as_file().sync_all()?;
        temporary.persist(&self.installed)?;
        Ok(())
    }
}

#[cfg(any(target_os = "macos", windows))]
fn same_binary(first: &Path, second: &Path) -> io::Result<bool> {
    use sha2::{Digest, Sha256};

    let mut first = fs::File::open(first)?;
    let mut second = fs::File::open(second)?;
    if first.metadata()?.len() != second.metadata()?.len() {
        return Ok(false);
    }
    let mut first_hash = Sha256::new();
    let mut second_hash = Sha256::new();
    io::copy(&mut first, &mut first_hash)?;
    io::copy(&mut second, &mut second_hash)?;
    Ok(first_hash.finalize() == second_hash.finalize())
}

#[cfg(any(target_os = "macos", windows))]
fn host_ready() -> bool {
    use crate::modules::{automation_protocol, config};

    let Some(port) = config::get_actual_port() else {
        return false;
    };
    config::get_server_status_path()
        .ok()
        .and_then(|path| fs::File::open(path).ok())
        .and_then(|file| {
            serde_json::from_reader::<_, config::ServerStatus>(io::Read::take(file, 16 * 1024)).ok()
        })
        .is_some_and(|status| {
            status.pid == std::process::id()
                && status.ws_port == port
                && status.automation_version == automation_protocol::VERSION
                && !status.auth_token.is_empty()
        })
}

#[cfg(all(test, any(target_os = "macos", windows)))]
mod tests {
    use super::*;

    #[test]
    fn mcp_config_preserves_paths_and_the_desktop_profile_in_both_formats() {
        let command = r"C:\Users\Example User\Cockpit Tools\bin\cockpit-cli.exe";
        let directory = r"D:\Cockpit Data\Work";
        let environment = std::collections::BTreeMap::from([
            ("COCKPIT_TOOLS_PROFILE", "dev".to_owned()),
            ("COCKPIT_TOOLS_DATA_DIR", directory.to_owned()),
        ]);

        let codex =
            format_mcp_config(command, McpConfigFormat::Codex, environment.clone()).unwrap();
        let codex: toml_edit::Document = codex.parse().unwrap();
        let server = &codex["mcp_servers"]["cockpit-tools"];
        assert_eq!(server["command"].as_str(), Some(command));
        assert_eq!(
            server["args"].as_array().unwrap().get(0).unwrap().as_str(),
            Some("mcp")
        );
        assert_eq!(
            server["env"]["COCKPIT_TOOLS_DATA_DIR"].as_str(),
            Some(directory)
        );

        let json = format_mcp_config(command, McpConfigFormat::Json, environment).unwrap();
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        let server = &json["mcpServers"]["cockpit-tools"];
        assert_eq!(server["command"], command);
        assert_eq!(server["args"][0], "mcp");
        assert_eq!(server["env"]["COCKPIT_TOOLS_PROFILE"], "dev");
        assert_eq!(server["env"]["COCKPIT_TOOLS_DATA_DIR"], directory);
    }

    fn write_binary(path: &Path, content: &[u8]) {
        fs::write(path, content).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn installs_and_updates_the_user_copy_with_a_valid_executable() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = directory.path().join(BUNDLED_CLI_NAME);
        let paths = CliPaths {
            installed: directory.path().join("bin").join(CLI_NAME),
            bundled: Some(bundled.clone()),
        };
        assert!(paths.install().is_err());
        write_binary(&bundled, b"old");
        paths.install().unwrap();
        paths.install().unwrap();
        assert!(platform::is_executable(&paths.installed));
        assert!(same_binary(&bundled, &paths.installed).unwrap());

        write_binary(&bundled, b"new");
        assert!(!same_binary(&bundled, &paths.installed).unwrap());
        paths.install().unwrap();
        assert!(platform::is_executable(&paths.installed));
        assert_eq!(fs::read(&paths.installed).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn leaves_a_foreign_symbolic_link_and_its_target_intact() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = directory.path().join(BUNDLED_CLI_NAME);
        let foreign = directory.path().join("foreign");
        let paths = CliPaths {
            installed: directory.path().join(CLI_NAME),
            bundled: Some(bundled.clone()),
        };
        write_binary(&bundled, b"bundled");
        write_binary(&foreign, b"foreign");
        std::os::unix::fs::symlink(&foreign, &paths.installed).unwrap();

        assert_eq!(
            paths.install().unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_link(&paths.installed).unwrap(), foreign);
        assert_eq!(fs::read(&foreign).unwrap(), b"foreign");
    }
}
