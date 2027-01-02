use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::modules::codebuddy_cli::{self, Instance, InstanceDraft, LaunchAccount, LaunchTarget};
use crate::modules::codebuddy_terminal_follow as terminal_follow;
use crate::modules::codebuddy_cli_sessions as sessions;

#[tauri::command]
pub(crate) async fn list_codebuddy_cli_sessions(
    account_id: String, search: String, page: u32, unavailable: Option<bool>,
) -> Result<sessions::Page, String> {
    sessions::list(account_id, search, page, unavailable.unwrap_or(false)).await
}

#[tauri::command]
pub(crate) async fn sync_codebuddy_cli_sessions(account_id: String, manual: bool) -> Result<(), String> {
    sessions::sync(account_id, manual).await
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_available() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| codebuddy_cli::find_cli().is_some())
        .await
        .map_err(|_| "cliCheckFailed".into())
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_working_dir(
    account: LaunchAccount,
) -> Result<Option<PathBuf>, String> {
    tauri::async_runtime::spawn_blocking(move || codebuddy_cli::working_dir(&account))
        .await
        .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_list_instances() -> Result<Vec<Instance>, String> {
    tauri::async_runtime::spawn_blocking(codebuddy_cli::list_instances)
        .await
        .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_save_instance(
    draft: InstanceDraft,
) -> Result<Vec<Instance>, String> {
    tauri::async_runtime::spawn_blocking(move || codebuddy_cli::save_instance(draft))
        .await
        .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_remove_instance(id: uuid::Uuid) -> Result<Vec<Instance>, String> {
    tauri::async_runtime::spawn_blocking(move || codebuddy_cli::remove_instance(id))
        .await
        .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_launch(
    target: LaunchTarget,
    terminal: Option<String>,
    custom_command: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let remember_working_dir = target.remembers_working_dir();
        let mut request = codebuddy_cli::prepare_launch(target, custom_command)?;
        request.prepare_recovery()?;
        let command = request_terminal_command(&request)?;
        if remember_working_dir {
            request.remember_working_dir()?;
        }
        open_terminal(&command, terminal)
    })
    .await
    .map_err(|_| "launchFailed")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_launch_command(
    target: LaunchTarget,
    custom_command: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let remember_working_dir = target.remembers_working_dir();
        let request = codebuddy_cli::prepare_launch(target, custom_command)?;
        let command = request_terminal_command(&request)?;
        if remember_working_dir {
            request.remember_working_dir()?;
        }
        Ok(command)
    })
    .await
    .map_err(|_| "launchFailed")?
}

fn request_terminal_command(request: &codebuddy_cli::LaunchRequest) -> Result<String, String> {
    let executable = std::env::current_exe().map_err(|_| "launchFailed")?;
    Ok(terminal_command(&executable, &request.encode()?))
}

fn terminal_command(executable: &Path, encoded: &str) -> String {
    let run_arg = codebuddy_cli::RUN_ARG;
    let executable = executable.to_string_lossy();
    #[cfg(target_os = "windows")]
    {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let script = format!(
            "Start-Process -FilePath {} -ArgumentList '{} {}' -NoNewWindow -Wait",
            super::claude::powershell_quote(&executable),
            run_arg,
            encoded
        );
        let script = STANDARD.encode(
            script
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
        format!("powershell -NoProfile -EncodedCommand {script}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        let quoted = format!("'{}'", executable.replace('\'', "'\"'\"'"));
        format!("{quoted} {run_arg} {encoded}")
    }
}

fn open_terminal(command: &str, terminal: Option<String>) -> Result<(), String> {
    use super::codex_instance::terminal::build_codex_terminal_launch_plan;
    let terminal =
        terminal.unwrap_or_else(|| crate::modules::config::get_user_config().default_terminal);
    let terminal = terminal.trim();
    let plan =
        build_codex_terminal_launch_plan(command, terminal).map_err(|_| "terminalUnsupported")?;
    let mut process = Command::new(&plan.program);
    process.args(&plan.args);
    #[cfg(target_os = "macos")]
    {
        use std::time::Duration;
        let output = crate::modules::process_timeout::output_with_timeout(
            &mut process,
            Duration::from_secs(10),
        )
        .map_err(|_| "terminalFailed")?;
        if !output.status.success() {
            crate::modules::logger::log_warn(&format!(
                "[CodeBuddy CLI] Terminal dispatch failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
            return Err("terminalFailed".into());
        }
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        fn spawn(process: &mut Command) -> std::io::Result<std::process::Child> {
            let program = process.get_program().to_string_lossy().into_owned();
            let _guard = crate::modules::app_lifecycle::acquire_process_spawn_guard(&program)?;
            #[cfg(target_os = "linux")]
            super::linux_terminal::configure(process);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                if super::codex_instance::terminal::is_powershell_program(&program) {
                    // The selected PowerShell is the interactive terminal itself.
                    process.creation_flags(0x00000010);
                } else {
                    process.creation_flags(0x08000000);
                }
            }
            process.spawn()
        }

        let result = spawn(&mut process);
        #[cfg(target_os = "linux")]
        let result = result.or_else(|err| {
            if !terminal.is_empty() && terminal != "system" {
                return Err(err);
            }
            let mut plan = build_codex_terminal_launch_plan(command, "gnome-terminal")
                .map_err(std::io::Error::other)?;
            if let Ok(child) = spawn(Command::new(&plan.program).args(&plan.args)) {
                return Ok(child);
            }
            plan = build_codex_terminal_launch_plan(command, "konsole")
                .map_err(std::io::Error::other)?;
            spawn(Command::new(&plan.program).args(&plan.args))
        });
        let child = result.map_err(|_| "terminalFailed")?;
        #[cfg(target_os = "linux")]
        std::thread::spawn(move || {
            let _ = { child }.wait();
        });
        #[cfg(target_os = "windows")]
        drop(child);
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TerminalFollowStatus {
    pointer_path: Option<String>,
    pointer_present: bool,
    profile_paths: Vec<String>,
    installed_profile_paths: Vec<String>,
}

/// Candidate shell profile paths for the active OS:
/// - Windows: PowerShell 5.1 (`WindowsPowerShell/profile.ps1`) and PowerShell 7+ (`PowerShell/profile.ps1`).
/// - macOS: `~/.zshrc` (default shell) plus existing `~/.bashrc` / `~/.bash_profile`.
/// - Linux/Unix: `~/.bashrc` plus existing `~/.zshrc`.
fn terminal_follow_profile_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "windows")]
    if let Some(documents) = dirs::document_dir() {
        paths.push(documents.join("WindowsPowerShell").join("profile.ps1"));
        paths.push(documents.join("PowerShell").join("profile.ps1"));
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".zshrc"));
        for extra in [".bashrc", ".bash_profile"] {
            let candidate = home.join(extra);
            if candidate.is_file() {
                paths.push(candidate);
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".bashrc"));
        let zshrc = home.join(".zshrc");
        if zshrc.is_file() {
            paths.push(zshrc);
        }
    }
    paths
}

fn profile_block_state(path: &Path) -> (bool, Option<String>) {
    match terminal_follow::read_profile_preserving(path) {
        Ok((content, _)) => {
            let installed = content.contains(terminal_follow::PROFILE_BLOCK_START);
            (installed, Some(path.to_string_lossy().to_string()))
        }
        Err(_) => (false, None),
    }
}

fn read_pointer_state() -> (Option<String>, bool) {
    let Ok(data_dir) = crate::modules::account::get_data_dir() else {
        return (None, false);
    };
    let path = terminal_follow::pointer_path(&data_dir);
    let present = path.is_file();
    (
        Some(path.to_string_lossy().to_string()),
        present,
    )
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_terminal_follow_status()
-> Result<TerminalFollowStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let (pointer_path, pointer_present) = read_pointer_state();
        let mut profile_paths = Vec::new();
        let mut installed = Vec::new();
        for path in terminal_follow_profile_paths() {
            let (is_installed, display) = profile_block_state(&path);
            profile_paths.push(display.unwrap_or_else(|| path.to_string_lossy().to_string()));
            if is_installed {
                installed.push(path.to_string_lossy().to_string());
            }
        }
        Ok(TerminalFollowStatus {
            pointer_path,
            pointer_present,
            profile_paths,
            installed_profile_paths: installed,
        })
    })
    .await
    .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_terminal_follow_install() -> Result<TerminalFollowStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let block = {
            let Ok(data_dir) = crate::modules::account::get_data_dir() else {
                return Err("storageError".to_string());
            };
            let executable = std::env::current_exe().map_err(|_| "launchFailed".to_string())?;
            terminal_follow::host_profile_block(
                &terminal_follow::pointer_path(&data_dir),
                &executable,
            )
        };
        for path in terminal_follow_profile_paths() {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|_| "storageError")?;
            }
            // Fail-closed: a missing file is a new document; anything else
            // (read failure, non-decodable encoding, unterminated managed
            // block) aborts install instead of destroying user content.
            let (existing, encoding) = terminal_follow::read_profile_preserving(&path)
                .map_err(|code| code.to_string())?;
            let Some(updated) = terminal_follow::apply_profile_block(&existing, &block) else {
                return Err("profileMarkerCorrupt".to_string());
            };
            if updated != existing {
                terminal_follow::write_profile_preserving(&path, &updated, encoding)
                    .map_err(|code| code.to_string())?;
            }
        }
        // Install is not a switch: a valid existing pointer (i.e. the user's
        // last explicit choice) is never rewritten. Without one, publish only
        // from an unambiguous single-region selection; two regions with
        // recorded currents wait for the next explicit switch.
        if let Some((region, id)) = terminal_follow::pointer_restore_decision(
            crate::modules::provider_current_state::get_current_account_id("codebuddy")
                .unwrap_or(None)
                .as_deref(),
            crate::modules::provider_current_state::get_current_account_id("codebuddy_cn")
                .unwrap_or(None)
                .as_deref(),
            terminal_follow::pointer_is_valid(),
        ) {
            terminal_follow::sync_current_account(region, Some(&id));
        }
        codebuddy_cli_terminal_follow_status_inner()
    })
    .await
    .map_err(|_| "storageError")?
}

#[tauri::command]
pub(crate) async fn codebuddy_cli_terminal_follow_uninstall()
-> Result<TerminalFollowStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        for path in terminal_follow_profile_paths() {
            let (existing, encoding) = match terminal_follow::read_profile_preserving(&path) {
                Ok(pair) => pair,
                // NotFound means no profile yet; anything else fails closed.
                Err("profileReadFailed") | Err("profileEncodingUnsupported") => {
                    return Err("profileReadFailed".to_string());
                }
                Err(_) => continue,
            };
            let Some(updated) = terminal_follow::remove_profile_block(&existing) else {
                return Err("profileMarkerCorrupt".to_string());
            };
            if updated != existing {
                terminal_follow::write_profile_preserving(&path, &updated, encoding)
                    .map_err(|code| code.to_string())?;
            }
        }
        codebuddy_cli_terminal_follow_status_inner()
    })
    .await
    .map_err(|_| "storageError")?
}

fn codebuddy_cli_terminal_follow_status_inner() -> Result<TerminalFollowStatus, String> {
    let (pointer_path, pointer_present) = read_pointer_state();
    let mut profile_paths = Vec::new();
    let mut installed = Vec::new();
    for path in terminal_follow_profile_paths() {
        let (is_installed, display) = profile_block_state(&path);
        profile_paths.push(display.unwrap_or_else(|| path.to_string_lossy().to_string()));
        if is_installed {
            installed.push(path.to_string_lossy().to_string());
        }
    }
    Ok(TerminalFollowStatus {
        pointer_path,
        pointer_present,
        profile_paths,
        installed_profile_paths: installed,
    })
}
