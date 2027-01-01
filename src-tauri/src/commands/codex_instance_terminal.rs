//! Terminal launch plans shared by Codex command previews and execution.

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodexTerminalLaunchPlan {
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
    pub(super) display_command: String,
    pub(super) terminal_name: String,
}

#[cfg(target_os = "macos")]
pub(super) fn macos_loopback_bypass_prefix() -> String {
    let loopback = crate::modules::codex_protocol::merge_local_no_proxy("");
    let entries = format!(r#""${{NO_PROXY:+$NO_PROXY,}}${{no_proxy:+$no_proxy,}}{loopback}""#);
    format!("NO_PROXY={entries} no_proxy={entries} ")
}

fn escape_applescript(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

/// Whether Windows Terminal (`wt.exe`) is reachable on `PATH`.
///
/// Win11 ships `wt.exe` under `%LOCALAPPDATA%\Microsoft\WindowsApps` (on PATH by default).
/// Cockpit's `Command::spawn` uses `CreateProcess` directly and bypasses the OS default-terminal
/// redirection, so for `default_terminal = "system"` we probe for `wt.exe` and route through
/// Windows Terminal when available.
///
/// Compiled on all targets so shared helpers (and macOS/Linux CI) type-check; non-Windows always
/// returns false.
fn windows_terminal_available() -> bool {
    #[cfg(target_os = "windows")]
    {
        return windows_terminal_available_on_paths(std::env::var_os("PATH"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn windows_terminal_available_on_paths(path: Option<std::ffi::OsString>) -> bool {
    #[cfg(target_os = "windows")]
    {
        let candidates = ["wt.exe", "wt"];
        let paths = path.as_deref();
        return std::env::split_paths(paths.unwrap_or_default())
            .any(|dir| candidates.iter().any(|name| dir.join(name).is_file()));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        false
    }
}

fn resolve_windows_pwsh_executable(
    path: Option<std::ffi::OsString>,
    local_app_data: Option<std::ffi::OsString>,
    program_files: Option<std::ffi::OsString>,
) -> Option<std::path::PathBuf> {
    if let Some(candidate) =
        std::env::split_paths(path.as_deref().unwrap_or_else(|| std::ffi::OsStr::new("")))
            .map(|dir| dir.join("pwsh.exe"))
            .find(|candidate| candidate.is_file())
    {
        return Some(candidate);
    }
    if let Some(root) = local_app_data.as_deref() {
        let candidate = std::path::Path::new(root)
            .join("Microsoft")
            .join("WindowsApps")
            .join("pwsh.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(root) = program_files.as_deref() {
        let candidate = std::path::Path::new(root)
            .join("PowerShell")
            .join("7")
            .join("pwsh.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn windows_pwsh_executable() -> Option<std::path::PathBuf> {
    resolve_windows_pwsh_executable(
        std::env::var_os("PATH"),
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("ProgramFiles"),
    )
}

#[cfg(target_os = "windows")]
pub(crate) fn windows_pwsh_available() -> bool {
    windows_pwsh_executable().is_some()
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn is_powershell_program(program: &str) -> bool {
    let name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    matches!(name.as_str(), "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe")
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn format_terminal_display_command(program: &str, args: &[String]) -> String {
    std::iter::once(program.to_string())
        .chain(args.iter().map(|arg| {
            if arg.is_empty() {
                "\"\"".to_string()
            } else if arg
                .chars()
                .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '&' | '|' | ';'))
            {
                format!("\"{}\"", arg.replace('"', "\\\""))
            } else {
                arg.clone()
            }
        }))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn build_windows_codex_terminal_launch_plan(
    command: &str,
    terminal: &str,
) -> CodexTerminalLaunchPlan {
    let available = terminal.trim().eq_ignore_ascii_case("system") && windows_terminal_available();
    build_windows_codex_terminal_launch_plan_with_availability(command, terminal, available)
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn build_windows_codex_terminal_launch_plan_with_availability(
    command: &str,
    terminal: &str,
    windows_terminal_is_available: bool,
) -> CodexTerminalLaunchPlan {
    let normalized = terminal.trim().to_ascii_lowercase();
    // `system` honors OS default: prefer Windows Terminal when installed, else PowerShell.
    let use_windows_terminal =
        (normalized == "system" && windows_terminal_is_available) || normalized == "wt";
    let (program, args, terminal_name) = if normalized == "pwsh" {
        (
            "pwsh",
            vec![
                "-NoExit".to_string(),
                "-Command".to_string(),
                command.to_string(),
            ],
            "PowerShell Core",
        )
    } else if normalized == "powershell" {
        (
            "powershell",
            vec![
                "-NoExit".to_string(),
                "-Command".to_string(),
                command.to_string(),
            ],
            "PowerShell",
        )
    } else if normalized == "cmd" {
        let encoded = encode_powershell_command(command);
        (
            "cmd",
            vec![
                "/C".to_string(),
                "start".to_string(),
                "".to_string(),
                "powershell".to_string(),
                "-NoExit".to_string(),
                "-EncodedCommand".to_string(),
                encoded,
            ],
            "Command Prompt",
        )
    } else if use_windows_terminal {
        (
            "wt",
            vec![
                "powershell".to_string(),
                "-NoExit".to_string(),
                "-Command".to_string(),
                command.to_string(),
            ],
            "Windows Terminal",
        )
    } else {
        (
            "powershell",
            vec![
                "-NoExit".to_string(),
                "-Command".to_string(),
                command.to_string(),
            ],
            "PowerShell",
        )
    };
    let program = if normalized == "pwsh" {
        windows_pwsh_executable()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| program.to_string())
    } else {
        program.to_string()
    };

    CodexTerminalLaunchPlan {
        display_command: format_terminal_display_command(&program, &args),
        program,
        args,
        terminal_name: terminal_name.to_string(),
    }
}

fn build_macos_codex_terminal_launch_plan(
    command: &str,
    terminal: &str,
) -> Result<CodexTerminalLaunchPlan, String> {
    let normalized = terminal.trim();
    let is_iterm = normalized.to_ascii_lowercase().contains("iterm");
    let is_ghostty = normalized.eq_ignore_ascii_case("Ghostty");
    let is_terminal_app =
        normalized.is_empty() || normalized == "system" || normalized == "Terminal";
    let (terminal_name, script) = if is_iterm {
        (
            "iTerm2",
            format!(
                "tell application \"iTerm\"
                    activate
                    if not (exists window 1) then
                        create window with default profile
                        tell current session of current window
                            write text \"{}\"
                        end tell
                    else
                        tell current window
                            create tab with default profile
                            tell current session
                                write text \"{}\"
                            end tell
                        end tell
                    end if
                end tell",
                escape_applescript(command),
                escape_applescript(command)
            ),
        )
    } else if is_ghostty {
        // Ghostty executes the surface command with `exec -l`; the launch
        // expression needs a shell to interpret `cd`, `&&` and env assignments.
        let shell_command = format!("/bin/bash -lc '{}'", command.replace('\'', "'\\''"));
        (
            "Ghostty",
            format!(
                "tell application \"Ghostty\"
                    activate
                    set cfg to new surface configuration
                    set command of cfg to \"{}\"
                    new window with configuration cfg
                end tell",
                escape_applescript(&shell_command)
            ),
        )
    } else if is_terminal_app {
        (
            "Terminal.app",
            format!(
                "tell application \"Terminal\"
                    activate
                    do script \"{}\"
                end tell",
                escape_applescript(command)
            ),
        )
    } else {
        return Err(format!(
            "当前终端暂不支持直接执行：{}。请改用 Terminal、iTerm2 或 Ghostty。",
            normalized
        ));
    };

    Ok(CodexTerminalLaunchPlan {
        program: "osascript".to_string(),
        args: vec!["-e".to_string(), script],
        display_command: format!("{} → {}", terminal_name, command),
        terminal_name: terminal_name.to_string(),
    })
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub(crate) fn resolve_linux_terminal_launch(
    terminal: &str,
    shell_command: &str,
) -> (String, Vec<String>) {
    let normalized = terminal.trim();
    let use_system_terminal = normalized.is_empty() || normalized.eq_ignore_ascii_case("system");
    let program = if use_system_terminal {
        "x-terminal-emulator"
    } else {
        normalized
    };
    let args = match program {
        "gnome-terminal" => vec!["--", "bash", "-lc", shell_command],
        "kitty" => vec!["bash", "-lc", shell_command],
        "xfce4-terminal" => vec!["-x", "bash", "-lc", shell_command],
        _ => vec!["-e", "bash", "-lc", shell_command],
    };
    (
        program.to_string(),
        args.into_iter().map(str::to_string).collect(),
    )
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn build_linux_codex_terminal_launch_plan(
    command: &str,
    terminal: &str,
) -> CodexTerminalLaunchPlan {
    let normalized = terminal.trim();
    let use_system_terminal = normalized.is_empty() || normalized.eq_ignore_ascii_case("system");
    let shell_command = format!("{}; exec bash", command);
    let (program, args) = resolve_linux_terminal_launch(terminal, &shell_command);
    let terminal_name = if use_system_terminal {
        "系统终端".to_string()
    } else {
        program.clone()
    };

    CodexTerminalLaunchPlan {
        display_command: format_terminal_display_command(&program, &args),
        program,
        args,
        terminal_name,
    }
}

#[cfg(test)]
mod terminal_escaping_tests {
    use super::{escape_applescript, resolve_linux_terminal_launch};

    #[test]
    fn escapes_cr_in_applescript_and_preserves_custom_linux_terminals() {
        assert_eq!(escape_applescript("a\rb\nc\"d\\e"), r#"a\rb\nc\"d\\e"#);
        let (prog, args) = resolve_linux_terminal_launch("gnome-terminal", "echo hi; exec bash");
        assert_eq!(prog, "gnome-terminal");
        assert_eq!(args[0], "--");
        let (custom, custom_args) = resolve_linux_terminal_launch("my-term", "echo hi; exec bash");
        assert_eq!(custom, "my-term");
        assert_eq!(custom_args[0], "-e");
    }
}

pub(crate) fn build_codex_terminal_launch_plan(
    command: &str,
    terminal: &str,
) -> Result<CodexTerminalLaunchPlan, String> {
    #[cfg(target_os = "macos")]
    {
        return build_macos_codex_terminal_launch_plan(command, terminal);
    }

    #[cfg(target_os = "windows")]
    {
        return Ok(build_windows_codex_terminal_launch_plan(command, terminal));
    }

    #[cfg(target_os = "linux")]
    {
        return Ok(build_linux_codex_terminal_launch_plan(command, terminal));
    }

    #[allow(unreachable_code)]
    Err("Codex CLI 终端执行仅支持 macOS、Windows 和 Linux".to_string())
}

pub(super) fn execute_codex_terminal_command(
    command: &str,
    terminal: &str,
) -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    use std::process::Command;

    let plan = build_codex_terminal_launch_plan(command, terminal)?;

    #[cfg(target_os = "macos")]
    {
        let output = crate::modules::process_timeout::output_with_timeout(
            Command::new(&plan.program).args(&plan.args),
            std::time::Duration::from_secs(10),
        )
        .map_err(|e| format!("打开终端失败 ({}): {}", plan.terminal_name, e))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("终端执行失败: {}", stderr.trim()));
        }
        return Ok(format!("已在 {} 执行 Codex CLI 命令", plan.terminal_name));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let flags = if is_powershell_program(&plan.program) {
            0x00000010 // The user selected an interactive PowerShell window.
        } else {
            0x08000000
        };
        let child = Command::new(&plan.program)
            .args(&plan.args)
            .creation_flags(flags)
            .spawn()
            .map_err(|e| format!("打开终端失败 ({}): {}", plan.terminal_name, e))?;
        drop(child);
        return Ok(format!("已在 {} 执行 Codex CLI 命令", plan.terminal_name));
    }

    #[cfg(target_os = "linux")]
    {
        use crate::commands::linux_terminal::command as terminal_command;

        let shell_command = format!("{}; exec bash", command);
        let use_system_terminal = terminal.is_empty() || terminal.eq_ignore_ascii_case("system");
        let launch_result = terminal_command(&plan.program)
            .args(&plan.args)
            .spawn()
            .or_else(|_| {
                if use_system_terminal {
                    terminal_command("gnome-terminal")
                        .args(["--", "bash", "-lc", &shell_command])
                        .spawn()
                } else {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "指定终端未找到",
                    ))
                }
            })
            .or_else(|_| {
                if use_system_terminal {
                    terminal_command("konsole")
                        .args(["-e", "bash", "-lc", &shell_command])
                        .spawn()
                } else {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "指定终端未找到",
                    ))
                }
            })
            .or_else(|_| terminal_command("sh").args(["-lc", command]).spawn());

        let mut child =
            launch_result.map_err(|error| format!("执行 Codex CLI 命令失败: {}", error))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        return Ok(format!("已在 {} 执行 Codex CLI 命令", plan.terminal_name));
    }

    #[allow(unreachable_code)]
    Err("Codex CLI 终端执行仅支持 macOS、Windows 和 Linux".to_string())
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn powershell_quote(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('\'');
    for ch in value.chars() {
        escaped.push(ch);
        if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            escaped.push(ch);
        }
    }
    escaped.push('\'');
    escaped
}

#[cfg(test)]
#[test]
fn powershell_quotes_keep_unicode_paths_and_embedded_quotes_literal() {
    assert_eq!(powershell_quote("目录/O’Neil's"), "'目录/O’’Neil''s'");
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn encode_powershell_command(command: &str) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.encode(
        command
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    )
}

#[cfg(target_os = "windows")]
pub(super) fn powershell_cli_script(setup: &[String], binary: &str, script: &str) -> String {
    use std::path::Path;
    let mut commands = setup.to_vec();
    if let Some(dir) = Path::new(binary).parent().filter(|dir| dir.is_absolute()) {
        commands.push(format!(
            "$env:Path = {} + ';' + $env:Path",
            powershell_quote(&dir.to_string_lossy())
        ));
    }
    commands.push(script.to_owned());
    let encoded = encode_powershell_command(&commands.join("\n"));
    format!("powershell -NoProfile -EncodedCommand {encoded}")
}

#[cfg(test)]
mod windows_terminal_encoding_tests {
    use super::{
        build_windows_codex_terminal_launch_plan_with_availability, encode_powershell_command,
    };
    use base64::{engine::general_purpose::STANDARD, Engine};

    fn decode_utf16le_base64(encoded: &str) -> String {
        let bytes = STANDARD.decode(encoded).unwrap();
        let units = bytes
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect::<Vec<_>>();
        String::from_utf16(&units).unwrap()
    }

    #[test]
    fn encodes_cmd_launch_preserving_unicode_and_keeps_terminal_choices() {
        let command = "cd 'C:\\软件\\O''Brien\\user'; echo 'ok'";
        let cmd_plan =
            build_windows_codex_terminal_launch_plan_with_availability(command, "cmd", false);
        assert_eq!(cmd_plan.program, "cmd");
        let idx = cmd_plan
            .args
            .iter()
            .position(|arg| arg == "-EncodedCommand")
            .expect("cmd plan should use -EncodedCommand");
        assert_eq!(decode_utf16le_base64(&cmd_plan.args[idx + 1]), command);
        assert_eq!(
            encode_powershell_command(command),
            cmd_plan.args[idx + 1]
        );

        let pwsh_plan =
            build_windows_codex_terminal_launch_plan_with_availability(command, "pwsh", false);
        assert_eq!(pwsh_plan.terminal_name, "PowerShell Core");
        assert!(pwsh_plan.args.contains(&"-Command".to_string()));

        let ps_plan = build_windows_codex_terminal_launch_plan_with_availability(
            command,
            "powershell",
            false,
        );
        assert_eq!(ps_plan.program, "powershell");

        let wt_plan =
            build_windows_codex_terminal_launch_plan_with_availability(command, "wt", true);
        assert_eq!(wt_plan.program, "wt");

        let sys_wt_plan =
            build_windows_codex_terminal_launch_plan_with_availability(command, "system", true);
        assert_eq!(sys_wt_plan.program, "wt");
    }
}
