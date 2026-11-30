// Process 模块：Process launch candidate discovery and command execution helpers。
// 通过 include! 保持原 modules::process 作用域和平台分支行为。
use crate::modules::config;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};
#[cfg(not(target_os = "macos"))]
use sysinfo::{Pid, ProcessRefreshKind, System, UpdateKind};

#[cfg(any(target_os = "macos", target_os = "windows"))]
const OPENCODE_APP_NAME: &str = "OpenCode";
#[cfg(target_os = "macos")]
const TRAE_APP_NAME: &str = "Trae";
#[cfg(target_os = "macos")]
const CODEX_APP_PATH: &str = "/Applications/Codex.app/Contents/MacOS/Codex";
#[cfg(target_os = "macos")]
const CODEX_CHATGPT_APP_PATH: &str = "/Applications/ChatGPT.app/Contents/MacOS/ChatGPT";
#[cfg(target_os = "macos")]
const ANTIGRAVITY_APP_PATH: &str = "/Applications/Antigravity IDE.app/Contents/MacOS/Electron";
#[cfg(target_os = "macos")]
const ANTIGRAVITY_LEGACY_APP_PATH: &str =
    "/Applications/Antigravity.app/Contents/MacOS/Antigravity";
#[cfg(any(target_os = "macos", test))]
const ANTIGRAVITY_APP_CONTENTS_MARKER: &str = "antigravity ide.app/contents/";
#[cfg(target_os = "macos")]
const ANTIGRAVITY_LEGACY_APP_CONTENTS_MARKER: &str = "antigravity.app/contents/";
#[cfg(target_os = "macos")]
const ANTIGRAVITY_APP_EXEC_MARKER: &str = "antigravity ide.app/contents/macos/electron";
#[cfg(target_os = "macos")]
const VSCODE_APP_PATH: &str = "/Applications/Visual Studio Code.app";

#[cfg(target_os = "windows")]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(target_os = "windows")]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "windows")]
const WINDOWS_PROCESS_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
pub struct AppLaunchCandidate {
    pub target_type: String,
    pub label: String,
    pub target: String,
    pub source: String,
    pub supports_multi_instance: bool,
}

/// On macOS, extract the executable path from a `ps` command line output.
/// Handles paths with spaces in .app bundles (e.g., "Visual Studio Code.app").
#[cfg(target_os = "macos")]
fn extract_macos_exe_from_cmdline(cmdline: &str) -> Option<String> {
    let lower = cmdline.to_ascii_lowercase();
    // For .app bundles: find the binary after Contents/MacOS/
    if let Some(contents_pos) = lower.find(".app/contents/macos/") {
        let after_macos = contents_pos + ".app/contents/macos/".len();
        // Binary name goes until next whitespace or end
        let rest = &cmdline[after_macos..];
        let end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
        return Some(cmdline[..after_macos + end].to_string());
    }
    // For non-.app executables: first whitespace-delimited token
    cmdline.split_whitespace().next().map(|s| s.to_string())
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn macos_profiles_from_argv(args: &[std::ffi::OsString]) -> impl Iterator<Item = &str> {
    let switch_end = args
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(index, arg)| (*arg == "--").then_some(index))
        .unwrap_or(args.len());
    let switches = args.get(1..switch_end).unwrap_or(&[]);
    switches
        .iter()
        .enumerate()
        .filter_map(move |(index, arg)| {
            let arg = arg.to_str()?;
            if arg == "--user-data-dir" || arg == "-user-data-dir" {
                return switches
                    .get(index + 1)?
                    .to_str()
                    .filter(|path| !path.starts_with('-'));
            }
            arg.strip_prefix("--user-data-dir=")
                .or_else(|| arg.strip_prefix("-user-data-dir="))
        })
        .filter(|path| !path.trim().is_empty())
}

#[cfg(any(target_os = "macos", test))]
fn refine_macos_entries_with_argv<'a>(
    entries: &mut Vec<(u32, Option<String>)>,
    mut read_argv: impl FnMut(u32) -> Option<&'a [std::ffi::OsString]>,
) {
    entries.retain_mut(|(pid, dir)| {
        let Some(cmd) = read_argv(*pid) else {
            return false;
        };
        if !cmd.is_empty() {
            *dir = macos_profiles_from_argv(cmd).last().map(str::to_owned);
        }
        true
    });
}

#[cfg(target_os = "macos")]
fn owned_macos_process_command(line: &str, owner: u32) -> Option<&str> {
    let (uid, tail) = line.trim().split_once(char::is_whitespace)?;
    (uid.parse::<u32>().ok()? == owner).then(|| tail.trim_start())
}

fn strict_process_detect_enabled() -> bool {
    std::env::var("AG_STRICT_PROCESS_DETECT")
        .ok()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn parse_env_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn command_trace_enabled() -> bool {
    if let Ok(value) = std::env::var("COCKPIT_COMMAND_TRACE") {
        if let Some(enabled) = parse_env_bool(&value) {
            return enabled;
        }
    }
    false
}

pub fn summarize_text_for_process_log(text: &str, max_chars: usize) -> String {
    let mut iter = text.chars();
    let mut current = String::new();
    for _ in 0..max_chars {
        let Some(ch) = iter.next() else {
            return text.to_string();
        };
        current.push(ch);
    }
    if iter.next().is_none() {
        text.to_string()
    } else {
        format!("{}...", current)
    }
}

pub fn summarize_pid_list_for_log(pids: &[u32]) -> String {
    let sample_limit = 8usize;
    let sample = pids
        .iter()
        .take(sample_limit)
        .map(u32::to_string)
        .collect::<Vec<_>>();
    format!(
        "count={}, sample=[{}{}]",
        pids.len(),
        sample.join(", "),
        if pids.len() > sample_limit {
            ", ..."
        } else {
            ""
        }
    )
}

fn summarize_target_dirs_for_log(target_dirs: &HashSet<String>) -> String {
    let mut items = target_dirs
        .iter()
        .map(|value| summarize_text_for_process_log(value, 96))
        .collect::<Vec<_>>();
    items.sort();
    let sample_limit = 4usize;
    let sample = items.iter().take(sample_limit).cloned().collect::<Vec<_>>();
    format!(
        "count={}, sample={:?}{}",
        items.len(),
        sample,
        if items.len() > sample_limit {
            "..."
        } else {
            ""
        }
    )
}

fn summarize_process_entries_for_log(entries: &[(u32, Option<String>)]) -> String {
    let sample_limit = 4usize;
    let sample = entries
        .iter()
        .take(sample_limit)
        .map(|(pid, path)| {
            format!(
                "{}|{}",
                pid,
                path.as_deref()
                    .map(|value| summarize_text_for_process_log(value, 96))
                    .unwrap_or_else(|| "-".to_string())
            )
        })
        .collect::<Vec<_>>();
    format!(
        "count={}, sample={:?}{}",
        entries.len(),
        sample,
        if entries.len() > sample_limit {
            "..."
        } else {
            ""
        }
    )
}

fn quote_command_part(part: &str) -> String {
    if part.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quote = part.chars().any(|ch| {
        ch.is_whitespace() || matches!(ch, '"' | '\'' | '$' | '`' | '|' | '&' | ';' | '(' | ')')
    });
    if !needs_quote {
        return part.to_string();
    }
    format!("{:?}", part)
}

fn format_command_preview(command: &Command) -> String {
    let program = quote_command_part(command.get_program().to_string_lossy().as_ref());
    let raw_args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let mut args = Vec::with_capacity(raw_args.len());
    let mut redact_next_bypass = false;
    for arg in raw_args {
        if redact_next_bypass {
            redact_next_bypass = false;
            if parse_chromium_switch(&arg).is_none() {
                args.push("<redacted>".to_string());
                continue;
            }
        }
        if let Some((key, _)) = arg.split_once('=') {
            if key.eq_ignore_ascii_case("NO_PROXY")
                || parse_chromium_switch(&arg)
                    .is_some_and(|(name, _)| chromium_switch_eq(name, "proxy-bypass-list"))
            {
                args.push(format!("{key}=<redacted>"));
                continue;
            }
        } else if parse_chromium_switch(&arg).is_some_and(|(name, inline)| {
            inline.is_none() && chromium_switch_eq(name, "proxy-bypass-list")
        }) {
            redact_next_bypass = true;
        }
        args.push(quote_command_part(&arg));
    }
    let preview = if args.is_empty() {
        program
    } else {
        format!("{} {}", program, args.join(" "))
    };
    summarize_text_for_process_log(&preview, 600)
}

#[cfg(any(target_os = "windows", test))]
fn consume_windows_arg_value_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    let mut in_quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'\r' | b'\n') {
            break;
        }
        match in_quote {
            Some(q) => {
                if b == q {
                    in_quote = None;
                }
                i += 1;
            }
            None => {
                if matches!(b, b' ' | b'\t') {
                    break;
                }
                if matches!(b, b'"' | b'\'') {
                    in_quote = Some(b);
                }
                i += 1;
            }
        }
    }
    i
}

#[cfg(any(target_os = "windows", test))]
fn unquote_windows_arg_for_switch_check(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_quote: Option<char> = None;
    for ch in raw.chars() {
        match in_quote {
            Some(q) if ch == q => in_quote = None,
            None if matches!(ch, '"' | '\'') => in_quote = Some(ch),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(any(target_os = "windows", test))]
fn redact_proxy_bypass_in_text(text: &str) -> String {
    const FLAG: &[u8] = b"proxy-bypass-list";
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        let rest = &text[cursor..];
        let prev_byte = cursor.checked_sub(1).and_then(|idx| bytes.get(idx).copied());
        let boundary_ok = prev_byte.is_none_or(|b| {
            matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'|')
        });
        let outer_quote = prev_byte.filter(|b| matches!(b, b'"' | b'\''));
        let mut matched_flag_end = None;
        let mut matched_closing_quote = false;
        if boundary_ok {
            let prefix_len = if bytes[cursor..].starts_with(b"--") {
                2
            } else if matches!(bytes.get(cursor), Some(b'-' | b'/')) {
                1
            } else {
                0
            };
            if prefix_len > 0 {
                let flag_start = cursor + prefix_len;
                let flag_end = flag_start + FLAG.len();
                if flag_end <= bytes.len()
                    && bytes[flag_start..flag_end].eq_ignore_ascii_case(FLAG)
                {
                    let next_byte = bytes.get(flag_end).copied();
                    if matches!(next_byte, Some(b'=' | b' ' | b'\t')) {
                        matched_flag_end = Some(flag_end);
                    } else if outer_quote.is_some() && next_byte == outer_quote {
                        // Separately quoted switch name, e.g. `"--proxy-bypass-list" "host"`.
                        matched_flag_end = Some(flag_end);
                        matched_closing_quote = true;
                    }
                }
            }
        }
        let Some(flag_end) = matched_flag_end else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            cursor += ch.len_utf8();
            continue;
        };
        out.push_str(&text[cursor..flag_end]);
        cursor = flag_end;

        if matched_closing_quote {
            let quote_end = cursor + 1;
            out.push_str(&text[cursor..quote_end]);
            cursor = quote_end;
        }

        if bytes.get(cursor) == Some(&b'=') {
            out.push('=');
            out.push_str("<redacted>");
            cursor += 1;
            if let Some(quote) = outer_quote.filter(|_| !matched_closing_quote) {
                while cursor < bytes.len()
                    && bytes[cursor] != quote
                    && !matches!(bytes[cursor], b'\r' | b'\n')
                {
                    cursor += 1;
                }
                if bytes.get(cursor) == Some(&quote) {
                    let after_quote = cursor + 1;
                    if bytes
                        .get(after_quote)
                        .is_some_and(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
                    {
                        // Adjacent unquoted/quoted tail belongs to the same Windows arg
                        // (e.g. `"--proxy-bypass-list=localhost";private.corp`).
                        out.push(quote as char);
                        cursor = consume_windows_arg_value_end(bytes, after_quote);
                    }
                }
            } else {
                cursor = consume_windows_arg_value_end(bytes, cursor);
            }
        } else {
            let ws_start = cursor;
            while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t') {
                cursor += 1;
            }
            if cursor == ws_start {
                continue;
            }
            out.push_str(&text[ws_start..cursor]);
            if cursor >= bytes.len() || matches!(bytes[cursor], b'\r' | b'\n') {
                continue;
            }
            let end = consume_windows_arg_value_end(bytes, cursor);
            let token = unquote_windows_arg_for_switch_check(&text[cursor..end]);
            if parse_chromium_switch_for_platform(&token, true).is_none() {
                out.push_str("<redacted>");
                cursor = end;
            }
        }
    }
    out
}

#[cfg(any(target_os = "windows", test))]
fn format_remaining_antigravity_pid_detail_for_log(raw_line: &str) -> String {
    summarize_text_for_process_log(&redact_proxy_bypass_in_text(raw_line.trim()), 240)
}

#[cfg(any(test, target_os = "windows"))]
fn escape_powershell_single_quoted(value: &str) -> String {
    value.replace('\'', "''")
}

#[cfg(target_os = "windows")]
fn build_windows_path_filtered_process_probe_script(
    process_name: &str,
    expected_exe_path: &str,
) -> String {
    let process = escape_powershell_single_quoted(process_name);
    let expected = escape_powershell_single_quoted(expected_exe_path);
    format!(
        r#"$processName='{process}';
$expectedRaw='{expected}';
function Normalize-ExePath([string]$path) {{
  if ([string]::IsNullOrWhiteSpace($path)) {{ return $null }}
  $value = $path.Trim().Trim('"')
  $value = [Environment]::ExpandEnvironmentVariables($value)
  if ($value.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = '\\' + $value.Substring(8)
  }} elseif ($value.StartsWith('\\?\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = $value.Substring(4)
  }}
  $value = $value -replace '/', '\'
  try {{ $value = [System.IO.Path]::GetFullPath($value) }} catch {{}}
  if ($value.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = '\\' + $value.Substring(8)
  }} elseif ($value.StartsWith('\\?\', [System.StringComparison]::OrdinalIgnoreCase)) {{
    $value = $value.Substring(4)
  }}
  return $value.ToLowerInvariant()
}}
function Get-ExePathFromCmdLine([string]$cmdline) {{
  if ([string]::IsNullOrWhiteSpace($cmdline)) {{ return $null }}
  $value = $cmdline.Trim()
  if ($value.StartsWith('"')) {{
    $end = $value.IndexOf('"', 1)
    if ($end -gt 1) {{ return $value.Substring(1, $end - 1) }}
  }}
  $exeMatch = [regex]::Match($value, '^[^""]+?\.exe', [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)
  if ($exeMatch.Success) {{ return $exeMatch.Value.Trim() }}
  $space = $value.IndexOf(' ')
  if ($space -gt 0) {{ return $value.Substring(0, $space) }}
  return $value
}}
$expected = Normalize-ExePath $expectedRaw
if ([string]::IsNullOrWhiteSpace($expected)) {{ exit 0 }}
Get-CimInstance Win32_Process -Filter ("Name='" + $processName + "'") |
  Where-Object {{
    $exe = Normalize-ExePath $_.ExecutablePath
    if (-not $exe) {{ $exe = Normalize-ExePath (Get-ExePathFromCmdLine $_.CommandLine) }}
    $exe -eq $expected
  }} |
  ForEach-Object {{ "$($_.ProcessId)|$($_.CommandLine)" }}"#
    )
}

#[cfg(any(target_os = "windows", test))]
fn truncate_for_trace(text: &str, max_chars: usize) -> String {
    let mut iter = text.chars();
    let mut current = String::new();
    for _ in 0..max_chars {
        let Some(ch) = iter.next() else {
            return text.to_string();
        };
        current.push(ch);
    }
    if iter.next().is_none() {
        text.to_string()
    } else {
        format!("{}...(truncated)", current)
    }
}

#[cfg(any(target_os = "windows", test))]
fn output_bytes_for_trace(bytes: &[u8]) -> String {
    let value = String::from_utf8_lossy(bytes);
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "<empty>".to_string()
    } else {
        truncate_for_trace(&redact_proxy_bypass_in_text(trimmed), 400)
    }
}

fn log_command_trace_exec(command_preview: &str) {
    if !command_trace_enabled() {
        return;
    }
    crate::modules::logger::log_info(&format!("[CmdTrace] EXEC {}", command_preview));
}

#[cfg(target_os = "windows")]
fn log_command_trace_result(
    command_preview: &str,
    result: &std::io::Result<std::process::Output>,
    elapsed: Duration,
) {
    if !command_trace_enabled() {
        return;
    }
    match result {
        Ok(output) => {
            crate::modules::logger::log_info(&format!(
                "[CmdTrace] RESULT elapsed={}ms status={} cmd={}",
                elapsed.as_millis(),
                output.status,
                command_preview
            ));
            crate::modules::logger::log_info(&format!(
                "[CmdTrace] STDOUT cmd={} => {}",
                command_preview,
                output_bytes_for_trace(&output.stdout)
            ));
            crate::modules::logger::log_info(&format!(
                "[CmdTrace] STDERR cmd={} => {}",
                command_preview,
                output_bytes_for_trace(&output.stderr)
            ));
        }
        Err(err) => {
            crate::modules::logger::log_warn(&format!(
                "[CmdTrace] ERROR elapsed={}ms cmd={} err={}",
                elapsed.as_millis(),
                command_preview,
                err
            ));
        }
    }
}

fn log_command_trace_spawn_result(
    command_preview: &str,
    result: &std::io::Result<Child>,
    elapsed: Duration,
) {
    if !command_trace_enabled() {
        return;
    }
    match result {
        Ok(child) => crate::modules::logger::log_info(&format!(
            "[CmdTrace] SPAWN elapsed={}ms pid={} cmd={}",
            elapsed.as_millis(),
            child.id(),
            command_preview
        )),
        Err(err) => crate::modules::logger::log_warn(&format!(
            "[CmdTrace] SPAWN_ERROR elapsed={}ms cmd={} err={}",
            elapsed.as_millis(),
            command_preview,
            err
        )),
    }
}

fn spawn_command_with_trace(cmd: &mut Command) -> std::io::Result<Child> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let spawn_guard = crate::modules::app_lifecycle::acquire_process_spawn_guard(&program)?;
    let preview = format_command_preview(cmd);
    log_command_trace_exec(&preview);
    let start = Instant::now();
    let result = cmd.spawn();
    drop(spawn_guard);
    log_command_trace_spawn_result(&preview, &result, start.elapsed());
    result
}

#[cfg(any(test, target_os = "windows"))]
fn windows_powershell_executable_candidates(system_root: Option<&str>) -> Vec<PathBuf> {
    // Appx/StartApps 探测依赖 Windows PowerShell 模块，因此绝对路径优先于 pwsh。
    let mut candidates = vec![PathBuf::from("powershell.exe")];
    let system_root = system_root
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(r"C:\Windows");
    let system_root = system_root.trim_end_matches(['\\', '/']);
    candidates.push(PathBuf::from(format!(
        r"{}\System32\WindowsPowerShell\v1.0\powershell.exe",
        system_root
    )));
    candidates.push(PathBuf::from("pwsh.exe"));
    candidates
}

#[cfg(target_os = "windows")]
fn windows_powershell_executable_candidates_for_host() -> Vec<PathBuf> {
    let system_root = std::env::var("SystemRoot")
        .ok()
        .or_else(|| std::env::var("windir").ok());
    windows_powershell_executable_candidates(system_root.as_deref())
}

#[cfg(target_os = "windows")]
fn build_powershell_command(executable: &Path, args: &[&str]) -> Command {
    use std::os::windows::process::CommandExt;

    let mut final_args: Vec<String> = vec![
        "-WindowStyle".to_string(),
        "Hidden".to_string(),
        "-NonInteractive".to_string(),
        "-NoProfile".to_string(),
    ];
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        if arg.eq_ignore_ascii_case("-NoProfile") || arg.eq_ignore_ascii_case("-NonInteractive") {
            index += 1;
            continue;
        }
        if arg.eq_ignore_ascii_case("-WindowStyle") {
            index += if index + 1 < args.len() { 2 } else { 1 };
            continue;
        }
        if arg.eq_ignore_ascii_case("-Command") {
            let script = args.get(index + 1).copied().unwrap_or("");
            let wrapped = format!(
                "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; {}",
                script
            );
            final_args.push("-Command".to_string());
            final_args.push(wrapped);
            index += if index + 1 < args.len() { 2 } else { 1 };
            continue;
        }
        final_args.push(arg.to_string());
        index += 1;
    }

    let mut command = Command::new(executable);
    command.creation_flags(CREATE_NO_WINDOW).args(final_args);
    command
}

#[cfg(target_os = "windows")]
fn powershell_output(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut last_error = None;
    for executable in windows_powershell_executable_candidates_for_host() {
        let spawn_guard = crate::modules::app_lifecycle::acquire_process_spawn_guard("PowerShell")?;
        let mut command = build_powershell_command(&executable, args);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let preview = format_command_preview(&command);
        log_command_trace_exec(&preview);
        let start = Instant::now();
        match command.spawn() {
            Ok(child) => {
                drop(spawn_guard);
                let result = child.wait_with_output();
                log_command_trace_result(&preview, &result, start.elapsed());
                return result;
            }
            Err(error) => {
                drop(spawn_guard);
                crate::modules::logger::log_warn(&format!(
                    "[PowerShell] 启动候选失败，尝试下一个: exe={} error={}",
                    executable.display(),
                    error
                ));
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "未找到可用的 PowerShell（powershell.exe / pwsh.exe）",
        )
    }))
}

#[cfg(target_os = "windows")]
fn powershell_output_with_timeout(
    args: &[&str],
    timeout: Duration,
) -> std::io::Result<std::process::Output> {
    let mut last_error = None;
    for executable in windows_powershell_executable_candidates_for_host() {
        let mut command = build_powershell_command(&executable, args);
        let preview = format_command_preview(&command);
        log_command_trace_exec(&preview);
        let start = Instant::now();
        // Drain both pipes while the process runs. Waiting for exit first blocks
        // CIM probes once their output fills a pipe, producing false timeouts.
        // The shared helper also bounds drains held open by descendants and
        // acquires the lifecycle spawn guard itself.
        let result = crate::modules::process_timeout::output_with_timeout(&mut command, timeout);
        log_command_trace_result(&preview, &result, start.elapsed());
        match result {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                last_error = Some(error);
            }
            result => return result,
        }
    }
    Err(last_error.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "未找到可用的 PowerShell（powershell.exe / pwsh.exe）",
        )
    }))
}

#[cfg(target_os = "windows")]
fn cmd_output(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new("cmd");
    command.creation_flags(CREATE_NO_WINDOW).args(args);
    let preview = format_command_preview(&command);
    log_command_trace_exec(&preview);
    let start = Instant::now();
    let result = command.output();
    log_command_trace_result(&preview, &result, start.elapsed());
    result
}

#[cfg(target_os = "windows")]
fn powershell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(target_os = "windows")]
fn powershell_array_literal(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| powershell_quote(value))
        .collect::<Vec<String>>()
        .join(",")
}

#[cfg(target_os = "windows")]
fn normalize_windows_candidate_path(raw: &str) -> Option<std::path::PathBuf> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }

    let mut normalized = text.trim_matches('"').trim_matches('\'').trim().to_string();
    let lowered = normalized.to_lowercase();
    if let Some(index) = lowered.find(".exe") {
        normalized.truncate(index + 4);
    }
    let normalized = normalized
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_end_matches(',')
        .trim()
        .to_string();
    if normalized.is_empty() || !can_probe_passive_windows_path(&normalized) {
        return None;
    }

    let path = std::path::PathBuf::from(normalized);
    if path.exists() && path.is_file() {
        Some(path)
    } else {
        None
    }
}

#[cfg(any(test, target_os = "windows"))]
fn score_windows_candidate(
    path: &std::path::Path,
    exe_names_lower: &HashSet<String>,
    keywords_lower: &[String],
) -> Option<i32> {
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    if file_name.is_empty() {
        return None;
    }

    let path_lower = path.to_string_lossy().to_lowercase();
    let has_keyword = keywords_lower
        .iter()
        .any(|keyword| !keyword.is_empty() && path_lower.contains(keyword));

    if exe_names_lower.contains(&file_name) {
        if file_name == "electron.exe" && !has_keyword {
            return None;
        }
        // Qoder CN 的 exe 名与全局版重合（Qoder.exe），只靠名字会把全局客户端算成 CN 候选。
        if file_name == "qoder.exe" && !has_keyword {
            return None;
        }
        let mut score = if file_name == "electron.exe" { 60 } else { 100 };
        if has_keyword {
            score += 5;
        }
        return Some(score);
    }

    // Desktop packages also contain helpers under the same installation path.
    if exe_names_lower.contains("chatgpt.exe") || exe_names_lower.contains("claude.exe") {
        return None;
    }

    let is_exe = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("exe"))
        .unwrap_or(false);
    if is_exe && has_keyword {
        return Some(50);
    }
    None
}

#[cfg(any(test, target_os = "windows"))]
fn is_codex_embedded_backend_executable(path: &std::path::Path) -> bool {
    let normalized = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    normalized.contains("\\windowsapps\\") && normalized.ends_with("\\app\\resources\\codex.exe")
}

#[cfg(target_os = "windows")]
fn parse_windows_exec_candidates(
    app_label: &str,
    exe_names: &[&str],
    display_keywords: &[&str],
    output: std::process::Output,
) -> Option<std::path::PathBuf> {
    let exe_names_lower: HashSet<String> =
        exe_names.iter().map(|value| value.to_lowercase()).collect();
    let keywords_lower: Vec<String> = display_keywords
        .iter()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .collect();

    let mut seen: HashSet<String> = HashSet::new();
    let mut best: Option<(std::path::PathBuf, i32)> = None;
    let mut raw_lines = 0usize;
    let mut scored_candidates = 0usize;
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() || trimmed_line.starts_with("STAGE:") {
            continue;
        }
        raw_lines += 1;
        let Some(path) = normalize_windows_candidate_path(line) else {
            continue;
        };
        // CLI 运行时目录下的辅助进程同样命中 "qoder-cn" 关键字，必须先排除，
        // 否则会被当成桌面端启动路径（resolve_qoder_cn_launch_path 走的就是这条链路）。
        if is_qoder_cn_signature(&exe_names_lower) && is_qoder_cn_cli_runtime_path(&path) {
            continue;
        }
        let dedupe_key = path.to_string_lossy().to_lowercase();
        if !seen.insert(dedupe_key) {
            continue;
        }
        let Some(score) = score_windows_candidate(&path, &exe_names_lower, &keywords_lower) else {
            continue;
        };
        scored_candidates += 1;
        match best.as_ref() {
            Some((_, current_score)) if *current_score >= score => {}
            _ => best = Some((path, score)),
        }
    }

    if let Some((path, score)) = best {
        crate::modules::logger::log_info(&format!(
            "[Path Detect] {} auto detect hit: {}, score={}",
            app_label,
            path.to_string_lossy(),
            score
        ));
        return Some(path);
    }

    let local_appdata = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| "<unset>".to_string());
    let program_files = std::env::var("PROGRAMFILES").unwrap_or_else(|_| "<unset>".to_string());
    let program_files_x86 =
        std::env::var("PROGRAMFILES(X86)").unwrap_or_else(|_| "<unset>".to_string());
    crate::modules::logger::log_warn(&format!(
        "[Path Detect] {} Windows multi-source detect miss: raw_lines={}, unique_candidates={}, scored_candidates={}, local_appdata={}, program_files={}, program_files_x86={}",
        app_label,
        raw_lines,
        seen.len(),
        scored_candidates,
        local_appdata,
        program_files,
        program_files_x86
    ));
    None
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct WindowsAppLaunchSignature {
    label: &'static str,
    exe_names: &'static [&'static str],
    command_names: &'static [&'static str],
    protocol_names: &'static [&'static str],
    display_keywords: &'static [&'static str],
    common_paths: &'static [&'static str],
    supports_multi_instance: bool,
}

#[cfg(target_os = "windows")]
const WINDOWS_RUNNING_APP_CANDIDATE_LIMIT: usize = 20;

#[cfg(target_os = "windows")]
fn windows_app_launch_signature(app: &str) -> Option<WindowsAppLaunchSignature> {
    match app {
        "antigravity" | "antigravity_ide" => Some(WindowsAppLaunchSignature {
            label: "Antigravity IDE",
            exe_names: &["Antigravity IDE.exe", "antigravity-ide.exe"],
            command_names: &["antigravity-ide"],
            protocol_names: &["antigravity-ide", "antigravity ide"],
            display_keywords: &["antigravity ide", "antigravity-ide"],
            common_paths: &[
                "Antigravity IDE\\Antigravity IDE.exe",
                "Antigravity IDE\\antigravity-ide.exe",
            ],
            supports_multi_instance: true,
        }),
        "antigravity_legacy" => Some(WindowsAppLaunchSignature {
            label: "Antigravity",
            exe_names: &["Antigravity.exe", "antigravity.exe", "Electron.exe"],
            command_names: &["antigravity"],
            protocol_names: &["antigravity"],
            display_keywords: &["antigravity"],
            common_paths: &["Antigravity\\Antigravity.exe", "Antigravity\\Electron.exe"],
            supports_multi_instance: true,
        }),
        "codex" => Some(WindowsAppLaunchSignature {
            label: "ChatGPT",
            exe_names: &["ChatGPT.exe"],
            command_names: &["chatgpt", "codex"],
            protocol_names: &["chatgpt", "codex"],
            display_keywords: &["chatgpt", "openai chatgpt"],
            common_paths: &["ChatGPT\\ChatGPT.exe", "OpenAI ChatGPT\\ChatGPT.exe"],
            supports_multi_instance: true,
        }),
        "claude" => Some(WindowsAppLaunchSignature {
            label: "Claude Desktop",
            exe_names: &["Claude.exe"],
            command_names: &["claude"],
            protocol_names: &["claude"],
            display_keywords: &["claude", "anthropic claude"],
            common_paths: &[r"Claude\Claude.exe", r"AnthropicClaude\Claude.exe"],
            supports_multi_instance: true,
        }),
        "vscode" => Some(WindowsAppLaunchSignature {
            label: "Visual Studio Code",
            exe_names: &["Code.exe", "Code - Insiders.exe"],
            command_names: &["code", "code-insiders"],
            protocol_names: &["vscode", "vscode-insiders"],
            display_keywords: &["visual studio code", "vs code", "vscode"],
            common_paths: &[
                "Microsoft VS Code\\Code.exe",
                "VSCode\\Code.exe",
                "Microsoft VS Code Insiders\\Code - Insiders.exe",
            ],
            supports_multi_instance: true,
        }),
        "windsurf" => Some(WindowsAppLaunchSignature {
            // Windsurf 已重命名为 Devin；保留旧路径关键字以兼容旧安装。
            label: "Devin",
            exe_names: &["Devin.exe", "Windsurf.exe", "Electron.exe"],
            command_names: &["devin", "windsurf"],
            protocol_names: &["devin", "windsurf"],
            display_keywords: &["devin", "windsurf", "codeium", "exafunction"],
            common_paths: &[
                "Devin\\Devin.exe",
                "Devin\\Electron.exe",
                "Windsurf\\Windsurf.exe",
                "Windsurf\\Electron.exe",
            ],
            supports_multi_instance: true,
        }),
        "kiro" => Some(WindowsAppLaunchSignature {
            label: "Kiro",
            exe_names: &["Kiro.exe", "Electron.exe"],
            command_names: &["kiro"],
            protocol_names: &["kiro"],
            display_keywords: &["kiro"],
            common_paths: &["Kiro\\Kiro.exe", "Kiro\\Electron.exe"],
            supports_multi_instance: true,
        }),
        "cursor" => Some(WindowsAppLaunchSignature {
            label: "Cursor",
            exe_names: &["Cursor.exe", "Electron.exe"],
            command_names: &["cursor"],
            protocol_names: &["cursor"],
            display_keywords: &["cursor"],
            common_paths: &["Cursor\\Cursor.exe", "Cursor\\Electron.exe"],
            supports_multi_instance: true,
        }),
        "codebuddy" => Some(WindowsAppLaunchSignature {
            label: "CodeBuddy",
            exe_names: &["CodeBuddy.exe"],
            command_names: &["codebuddy"],
            protocol_names: &["codebuddy"],
            display_keywords: &["codebuddy"],
            common_paths: &["CodeBuddy\\CodeBuddy.exe"],
            supports_multi_instance: true,
        }),
        "codebuddy_cn" => Some(WindowsAppLaunchSignature {
            label: "CodeBuddy CN",
            exe_names: &["CodeBuddy CN.exe", "CodeBuddy.exe"],
            command_names: &["codebuddy-cn", "codebuddy"],
            protocol_names: &["codebuddy-cn", "codebuddy"],
            display_keywords: &["codebuddy cn", "codebuddy"],
            common_paths: &[
                "CodeBuddy CN\\CodeBuddy CN.exe",
                "CodeBuddy CN\\CodeBuddy.exe",
            ],
            supports_multi_instance: true,
        }),
        "qoder" => Some(WindowsAppLaunchSignature {
            label: "Qoder",
            exe_names: &["Qoder IDE.exe", "Qoder.exe"],
            command_names: &["qoder", "qoder-ide"],
            protocol_names: &["qoder-ide", "qoder"],
            display_keywords: &["qoder"],
            common_paths: &[r"Qoder IDE\Qoder IDE.exe", r"Qoder\Qoder.exe"],
            supports_multi_instance: true,
        }),
        "qoder_cn" => Some(WindowsAppLaunchSignature {
            label: "Qoder CN",
            exe_names: &[
                "Qoder CN.exe",
                "Qoder.exe",
                "Qoder Launcher.exe",
                "QoderLauncher.exe",
                "Electron.exe",
            ],
            command_names: &["qoder-cn"],
            protocol_names: &["qoder-cn"],
            display_keywords: &["qoder cn", "qoder-cn", "qodercn"],
            common_paths: &[
                r"Qoder CN\Qoder CN.exe",
                r"Qoder CN\Qoder.exe",
                r"Qoder CN\Qoder Launcher.exe",
                r"QoderCN\Qoder CN.exe",
            ],
            supports_multi_instance: false,
        }),
        "zcode" => Some(WindowsAppLaunchSignature {
            label: "ZCode",
            exe_names: &["ZCode.exe"],
            command_names: &["zcode"],
            protocol_names: &["zcode"],
            display_keywords: &["zcode", "z.ai"],
            common_paths: &["ZCode\\ZCode.exe"],
            supports_multi_instance: true,
        }),
        "t3code" => Some(WindowsAppLaunchSignature {
            label: "T3 Code",
            exe_names: &["T3 Code (Beta).exe", "T3 Code.exe", "T3 Code (Nightly).exe", "t3code.exe"],
            command_names: &["t3code", "t3"],
            protocol_names: &["t3code", "t3"],
            display_keywords: &["t3 code", "t3code"],
            common_paths: &[
                "T3 Code (Beta)\\T3 Code (Beta).exe",
                "T3 Code\\T3 Code.exe",
            ],
            supports_multi_instance: true,
        }),
        "trae" => Some(WindowsAppLaunchSignature {
            label: "Trae",
            exe_names: &["Trae.exe"],
            command_names: &["trae"],
            protocol_names: &["trae"],
            display_keywords: &["trae"],
            common_paths: &["Trae\\Trae.exe"],
            supports_multi_instance: true,
        }),
        "trae_solo" => Some(WindowsAppLaunchSignature {
            label: "TraeWork",
            exe_names: &["TRAE SOLO.exe", "Trae.exe", "Electron.exe"],
            command_names: &["trae-solo", "solo"],
            protocol_names: &["solo"],
            display_keywords: &["trae solo", "solo"],
            common_paths: &[
                "TRAE SOLO\\TRAE SOLO.exe",
                "TRAE SOLO\\Trae.exe",
                "TRAE SOLO\\Electron.exe",
            ],
            supports_multi_instance: true,
        }),
        "trae_cn" => Some(WindowsAppLaunchSignature {
            label: "Trae CN",
            exe_names: &["Trae CN.exe", "Trae.exe", "Electron.exe"],
            command_names: &["trae-cn"],
            protocol_names: &["trae-cn"],
            display_keywords: &["trae cn"],
            common_paths: &[
                "Trae CN\\Trae CN.exe",
                "Trae CN\\Trae.exe",
                "Trae CN\\Electron.exe",
            ],
            supports_multi_instance: true,
        }),
        "trae_solo_cn" => Some(WindowsAppLaunchSignature {
            label: "TraeWork CN",
            exe_names: &["TRAE SOLO CN.exe", "Trae.exe", "Electron.exe"],
            command_names: &["trae-solo-cn", "solo-cn"],
            protocol_names: &["solo-cn"],
            display_keywords: &["trae solo cn", "solo cn"],
            common_paths: &[
                "TRAE SOLO CN\\TRAE SOLO CN.exe",
                "TRAE SOLO CN\\Trae.exe",
                "TRAE SOLO CN\\Electron.exe",
            ],
            supports_multi_instance: true,
        }),
        "workbuddy_ai" => Some(WindowsAppLaunchSignature {
            exe_names: &["WorkBuddyAI.exe"],
            command_names: &["workbuddyai"],
            protocol_names: &[],
            display_keywords: &["workbuddy ai"],
            label: "WorkBuddy AI",
            common_paths: &["WorkBuddy AI\\WorkBuddyAI.exe", "workbuddy-ai\\WorkBuddyAI.exe"],
            supports_multi_instance: true,
        }),
        "workbuddy" => Some(WindowsAppLaunchSignature {
            label: "WorkBuddy",
            exe_names: &["WorkBuddy.exe"],
            command_names: &["workbuddy"],
            protocol_names: &["workbuddy"],
            display_keywords: &["workbuddy"],
            common_paths: &["WorkBuddy\\WorkBuddy.exe"],
            supports_multi_instance: true,
        }),
        "minimaxcode" | "minimax_code" => Some(WindowsAppLaunchSignature {
            label: "MiniMax Code",
            exe_names: &["MiniMax Code.exe"],
            command_names: &["minimax code", "minimaxcode"],
            protocol_names: &["minimax"],
            display_keywords: &["minimax code", "minimax"],
            common_paths: &["MiniMax Code\\MiniMax Code.exe"],
            supports_multi_instance: true,
        }),
        "zed" => Some(WindowsAppLaunchSignature {
            label: "Zed",
            exe_names: &["Zed.exe", "zed.exe"],
            command_names: &["zed"],
            protocol_names: &["zed"],
            display_keywords: &["zed"],
            common_paths: &["Zed\\Zed.exe", "Zed\\bin\\zed.exe"],
            supports_multi_instance: true,
        }),
        "opencode" => Some(WindowsAppLaunchSignature {
            label: "OpenCode",
            exe_names: &["OpenCode.exe", "opencode.exe"],
            command_names: &["opencode"],
            protocol_names: &["opencode"],
            display_keywords: &["opencode", "open code"],
            common_paths: &["OpenCode\\OpenCode.exe"],
            supports_multi_instance: true,
        }),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn push_app_launch_candidate(
    candidates: &mut Vec<AppLaunchCandidate>,
    seen: &mut HashSet<String>,
    path: &std::path::Path,
    signature: WindowsAppLaunchSignature,
    source: &str,
) {
    if candidates.len() >= WINDOWS_RUNNING_APP_CANDIDATE_LIMIT || !path.is_file() {
        return;
    }

    let exe_names_lower: HashSet<String> = signature
        .exe_names
        .iter()
        .map(|value| value.to_lowercase())
        .collect();
    let keywords_lower: Vec<String> = signature
        .display_keywords
        .iter()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .collect();
    if score_windows_candidate(path, &exe_names_lower, &keywords_lower).is_none() {
        return;
    }

    // canonicalize 只用于去重：它会加上 \\?\ 前缀并把 junction 解析成真实卷路径
    // （C:\Program Files\WindowsApps\... → \\?\E:\WindowsApps\...），
    // 不能拿它的结果去做展示或写回配置。
    let canonical_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let target = normalize_windows_user_facing_path(&path.to_string_lossy());
    let dedupe_key = canonical_path.to_string_lossy().to_lowercase();
    if !seen.insert(dedupe_key) {
        return;
    }

    let file_name = canonical_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let label = if file_name.is_empty() {
        signature.label.to_string()
    } else {
        format!("{} ({})", signature.label, file_name)
    };

    candidates.push(AppLaunchCandidate {
        target_type: "exe".to_string(),
        label,
        target,
        source: source.to_string(),
        supports_multi_instance: signature.supports_multi_instance,
    });
}

#[cfg(target_os = "windows")]
fn windows_fixed_drive_roots() -> Vec<std::path::PathBuf> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    const DRIVE_FIXED: u32 = 3;

    let drive_mask = unsafe { GetLogicalDrives() };
    let mut roots = Vec::new();
    for index in 0..26u32 {
        if drive_mask & (1 << index) == 0 {
            continue;
        }
        let drive = format!("{}:\\", (b'A' + index as u8) as char);
        let wide = drive
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        if unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) } == DRIVE_FIXED {
            roots.push(std::path::PathBuf::from(drive));
        }
    }
    roots
}

#[cfg(target_os = "windows")]
fn normalize_windows_scan_root(raw: &str) -> Option<std::path::PathBuf> {
    let mut value = raw
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string();
    if value.is_empty() {
        return None;
    }
    if value.len() == 2 && value.as_bytes().get(1) == Some(&b':') {
        value.push('\\');
    }
    let path = std::path::PathBuf::from(value);
    path.is_dir().then_some(path)
}

#[cfg(target_os = "windows")]
fn parse_windows_scan_roots(scan_roots: Option<&str>) -> Vec<std::path::PathBuf> {
    let mut seen = HashSet::new();
    let roots: Vec<std::path::PathBuf> = scan_roots
        .unwrap_or("")
        .split(|ch| matches!(ch, '\n' | '\r' | ';' | ','))
        .filter_map(normalize_windows_scan_root)
        .filter(|root| seen.insert(root.to_string_lossy().to_lowercase()))
        .collect();
    if !roots.is_empty() {
        return roots;
    }

    windows_fixed_drive_roots()
        .into_iter()
        .filter(|root| seen.insert(root.to_string_lossy().to_lowercase()))
        .collect()
}

#[cfg(target_os = "windows")]
fn is_windows_drive_root(path: &std::path::Path) -> bool {
    let value = path.to_string_lossy().replace('/', "\\");
    let trimmed = value.trim_end_matches('\\');
    trimmed.len() == 2
        && trimmed.as_bytes().get(1) == Some(&b':')
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
}

#[cfg(target_os = "windows")]
fn expand_windows_scan_roots(roots: Vec<std::path::PathBuf>) -> Vec<std::path::PathBuf> {
    let mut expanded = Vec::new();
    for root in roots {
        if is_windows_drive_root(&root) {
            expanded.push(root.join("Program Files"));
            expanded.push(root.join("Program Files (x86)"));
            expanded.push(root.join("WindowsApps"));
            let users_dir = root.join("Users");
            if let Ok(entries) = std::fs::read_dir(users_dir) {
                for entry in entries.flatten() {
                    expanded.push(entry.path().join("AppData").join("Local").join("Programs"));
                }
            }
        } else {
            expanded.push(root);
        }
    }

    let mut seen = HashSet::new();
    expanded
        .into_iter()
        .filter(|root| root.is_dir())
        .filter(|root| seen.insert(root.to_string_lossy().to_lowercase()))
        .collect()
}

#[cfg(target_os = "windows")]
fn windows_trae_platform_for_app(
    app: &str,
) -> Option<crate::modules::trae_account::TraePlatformKind> {
    crate::modules::trae_account::TraePlatformKind::parse(Some(app)).ok()
}

#[cfg(target_os = "windows")]
fn windows_trae_candidate_matches_platform(
    path: &std::path::Path,
    platform: crate::modules::trae_account::TraePlatformKind,
) -> bool {
    let expected = platform.app_support_dir_name();
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|value| value.eq_ignore_ascii_case(expected))
            .unwrap_or(false)
    })
}

#[cfg(target_os = "windows")]
fn is_qoder_cn_cli_runtime_path(path: &std::path::Path) -> bool {
    // ~/.qoder-cn 是 Qoder CN CLI 的数据目录，其 .bin 下会有 runtime-info.exe 等辅助进程，
    // 它们同样命中 "qoder-cn" 关键字，但绝不能作为桌面端启动路径。
    let normalized = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    normalized.contains("\\.qoder-cn\\")
}

/// 只有 Qoder CN 的签名表里才有 `Qoder CN.exe`。
/// exe 安装目录扫描（签名探测 / 设置页候选列表）拿不到 app key，用签名反推即可。
#[cfg(target_os = "windows")]
fn is_qoder_cn_signature(exe_names_lower: &HashSet<String>) -> bool {
    exe_names_lower.contains("qoder cn.exe")
}

#[cfg(target_os = "windows")]
fn running_app_candidate_matches(
    app: &str,
    path: &std::path::Path,
    signature: WindowsAppLaunchSignature,
) -> bool {
    if app == "codex" && is_codex_embedded_backend_executable(path) {
        return false;
    }
    if app == "qoder_cn" && is_qoder_cn_cli_runtime_path(path) {
        return false;
    }

    if app == "workbuddy" && is_workbuddy_node_runtime(path) {
        return false;
    }

    #[cfg(target_os = "windows")]
    if let Some(platform) = windows_trae_platform_for_app(app) {
        if !windows_trae_candidate_matches_platform(path, platform) {
            return false;
        }
    }

    let exe_names_lower = signature
        .exe_names
        .iter()
        .map(|value| value.to_lowercase())
        .collect();
    let keywords_lower = signature
        .display_keywords
        .iter()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .collect::<Vec<String>>();
    score_windows_candidate(path, &exe_names_lower, &keywords_lower).is_some()
        && (app != "workbuddy" || !workbuddy_install_is_international(path))
}

#[cfg(target_os = "windows")]
fn scan_windows_app_launch_targets(
    app: &str,
    _scan_roots: Option<&str>,
) -> Result<Vec<AppLaunchCandidate>, String> {
    let started_at = Instant::now();
    let Some(signature) = windows_app_launch_signature(app) else {
        return Err("未知应用类型".to_string());
    };

    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    let mut system = System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );

    for process in system.processes().values() {
        let path = process
            .exe()
            .map(std::path::PathBuf::from)
            .or_else(|| process.cmd().first().map(std::path::PathBuf::from));
        let Some(path) = path else {
            continue;
        };
        if !running_app_candidate_matches(app, &path, signature) {
            continue;
        }
        push_app_launch_candidate(
            &mut candidates,
            &mut seen,
            &path,
            signature,
            "running_process",
        );
    }

    if app == "claude" {
        let remaining = Duration::from_millis(1500).saturating_sub(started_at.elapsed());
        if !remaining.is_zero() {
            let mut registered = Vec::new();
            crate::modules::claude_instance::scan_windows_start_apps_for_claude(
                &mut registered,
                &mut seen,
                remaining,
            );
            candidates.extend(registered.into_iter().map(|candidate| AppLaunchCandidate {
                target_type: candidate.target_type,
                label: candidate.label,
                target: candidate.target,
                source: candidate.source,
                supports_multi_instance: candidate.supports_multi_instance,
            }));
        }
    }

    candidates.sort_by_key(|candidate| {
        let priority = if candidate.target_type == "windows_app" {
            0
        } else if app == "codex" {
            let file_name = std::path::Path::new(&candidate.target)
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if file_name.eq_ignore_ascii_case("ChatGPT.exe") {
                0
            } else {
                1
            }
        } else {
            1
        };
        (priority, candidate.target.to_ascii_lowercase())
    });
    crate::modules::logger::log_info(&format!(
        "[Path Detect] running app probe: app={}, candidates={}, elapsed={}ms",
        app,
        candidates.len(),
        started_at.elapsed().as_millis()
    ));

    Ok(candidates)
}

pub fn scan_app_launch_targets(
    app: &str,
    scan_roots: Option<&str>,
) -> Result<Vec<AppLaunchCandidate>, String> {
    #[cfg(target_os = "windows")]
    {
        return scan_windows_app_launch_targets(app, scan_roots);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, scan_roots);
        Ok(Vec::new())
    }
}

#[cfg(target_os = "windows")]
fn decode_utf16le(bytes: &[u8]) -> String {
    // Skip UTF-16 LE BOM if present
    let bytes = if bytes.starts_with(&[0xFF, 0xFE]) {
        &bytes[2..]
    } else {
        bytes
    };
    let mut words = Vec::with_capacity(bytes.len() / 2);
    let mut iter = bytes.iter().copied();
    while let Some(lo) = iter.next() {
        let hi = iter.next().unwrap_or(0);
        words.push(u16::from_le_bytes([lo, hi]));
    }
    String::from_utf16_lossy(&words)
}

#[cfg(target_os = "windows")]
fn reg_query_value(key: &str, value_name: &str) -> Option<String> {
    let cmd = if value_name == "(Default)" {
        format!("reg query \"{}\" /ve", key)
    } else {
        format!("reg query \"{}\" /v {}", key, value_name)
    };
    let output = cmd_output(&["/u", "/c", &cmd]).ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = decode_utf16le(&output.stdout);
    let value_name_lower = value_name.to_lowercase();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let matches_name = if value_name == "(Default)" {
            trimmed.starts_with("(Default)")
        } else {
            trimmed.to_lowercase().starts_with(&value_name_lower)
        };
        if !matches_name {
            continue;
        }
        if let Some(pos) = trimmed.find("REG_") {
            let after = &trimmed[pos..];
            if let Some(ws_idx) = after.find(char::is_whitespace) {
                let value = after[ws_idx..].trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn detect_vscode_exec_path_by_registry() -> Option<std::path::PathBuf> {
    let exe_names = ["Code.exe", "Code - Insiders.exe"];
    let app_path_roots = [
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths",
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths",
        "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\App Paths",
    ];
    for root in app_path_roots {
        for exe in exe_names {
            let key = format!("{}\\{}", root, exe);
            if let Some(value) = reg_query_value(&key, "(Default)") {
                if let Some(path) = normalize_windows_candidate_path(&value) {
                    crate::modules::logger::log_info(&format!(
                        "[Path Detect] vscode registry hit: {}",
                        path.to_string_lossy()
                    ));
                    return Some(path);
                }
            }
            if let Some(path_root) = reg_query_value(&key, "Path") {
                let candidate = std::path::PathBuf::from(path_root).join(exe);
                if can_probe_passive_windows_path(&candidate.to_string_lossy())
                    && candidate.exists()
                {
                    crate::modules::logger::log_info(&format!(
                        "[Path Detect] vscode registry hit: {}",
                        candidate.to_string_lossy()
                    ));
                    return Some(candidate);
                }
            }
        }
    }

    let uninstall_roots = [
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        "HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ];
    let keywords = ["visual studio code", "vs code", "vscode"];
    for root in uninstall_roots {
        let cmd = format!("reg query \"{}\" /s /v DisplayName", root);
        let output = match cmd_output(&["/u", "/c", &cmd]) {
            Ok(o) => o,
            Err(_) => continue,
        };
        if !output.status.success() {
            continue;
        }
        let stdout = decode_utf16le(&output.stdout);
        let mut current_key: Option<String> = None;
        let mut matched_keys: Vec<String> = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("HKEY_") {
                current_key = Some(trimmed.to_string());
                continue;
            }
            if !trimmed.to_lowercase().starts_with("displayname") {
                continue;
            }
            if let Some(pos) = trimmed.find("REG_") {
                let after = &trimmed[pos..];
                if let Some(ws_idx) = after.find(char::is_whitespace) {
                    let value = after[ws_idx..].trim().to_lowercase();
                    if keywords.iter().any(|kw| value.contains(kw)) {
                        if let Some(key) = current_key.as_ref() {
                            matched_keys.push(key.clone());
                        }
                    }
                }
            }
        }
        for key in matched_keys {
            for value_name in ["DisplayIcon", "UninstallString"] {
                if let Some(value) = reg_query_value(&key, value_name) {
                    if let Some(path) = normalize_windows_candidate_path(&value) {
                        crate::modules::logger::log_info(&format!(
                            "[Path Detect] vscode registry hit: {}",
                            path.to_string_lossy()
                        ));
                        return Some(path);
                    }
                }
            }
            if let Some(install_root) = reg_query_value(&key, "InstallLocation") {
                for exe in exe_names {
                    let candidate = std::path::PathBuf::from(&install_root).join(exe);
                    if can_probe_passive_windows_path(&candidate.to_string_lossy())
                        && candidate.exists()
                    {
                        crate::modules::logger::log_info(&format!(
                            "[Path Detect] vscode registry hit: {}",
                            candidate.to_string_lossy()
                        ));
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

#[cfg(target_os = "windows")]
const WINDOWS_EXEC_CANDIDATE_FUNCTIONS: &str = r#"
function Normalize-Candidate([string]$raw) {
  if ([string]::IsNullOrWhiteSpace($raw)) { return $null }
  $text = $raw.Trim()
  if ($text -match '(?i)(?<p>[A-Za-z]:\\.+?\.exe)') {
    $text = $matches['p']
  }
  $text = $text.Trim().Trim('"').Trim("'")
  if ([string]::IsNullOrWhiteSpace($text)) { return $null }
  return $text
}

function Test-WslCandidate([string]$candidate) {
  $path = $candidate.Replace('/', '\')
  if ($path.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {
    $path = '\\' + $path.Substring(8)
  }
  foreach ($hostName in @('\\wsl.localhost', '\\wsl$')) {
    if ($path.Equals($hostName, [System.StringComparison]::OrdinalIgnoreCase) -or
        $path.StartsWith(($hostName + '\'), [System.StringComparison]::OrdinalIgnoreCase)) {
      return $true
    }
  }
  return $false
}

function Get-RunningWslNames {
  $process = New-Object System.Diagnostics.Process
  $process.StartInfo.FileName = 'wsl.exe'
  $process.StartInfo.Arguments = '--list --running --quiet'
  $process.StartInfo.UseShellExecute = $false
  $process.StartInfo.CreateNoWindow = $true
  $process.StartInfo.RedirectStandardOutput = $true
  $process.StartInfo.RedirectStandardError = $true
  $process.StartInfo.StandardOutputEncoding = [System.Text.Encoding]::Unicode
  try {
    if (-not $process.Start()) { return @{ Success = $false; Names = @() } }
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit(2000)) {
      $process.Kill()
      return @{ Success = $false; Names = @() }
    }
    if ($process.ExitCode -ne 0 -or -not $stdout.Wait(500)) {
      return @{ Success = $false; Names = @() }
    }
    return @{ Success = $true; Names = @($stdout.Result -split "`n") }
  } catch {
    return @{ Success = $false; Names = @() }
  } finally {
    $process.Dispose()
  }
}

function Test-RunningWslCandidate([string]$candidate) {
  if (-not (Test-WslCandidate $candidate)) { return $true }
  $path = $candidate.Replace('/', '\')
  if ($path.StartsWith('\\?\UNC\', [System.StringComparison]::OrdinalIgnoreCase)) {
    $path = '\\' + $path.Substring(8)
  }
  $parts = $path.Split('\')
  if ($parts.Length -lt 4 -or [string]::IsNullOrWhiteSpace($parts[3])) { return $false }
  if (-not $script:wslStatusQueried) {
    $script:wslStatusQueried = $true
    $probe = Get-RunningWslNames
    $script:wslRunningNames = @($probe.Names)
    $script:wslStatusReady = $probe.Success
  }
  if (-not $script:wslStatusReady) { return $false }
  foreach ($name in $script:wslRunningNames) {
    if (($name -replace "`0", '').Trim().Equals($parts[3], [System.StringComparison]::OrdinalIgnoreCase)) {
      return $true
    }
  }
  return $false
}

function Emit-Candidate([string]$raw) {
  $candidate = Normalize-Candidate $raw
  if ([string]::IsNullOrWhiteSpace($candidate)) { return }
  if (-not (Test-RunningWslCandidate $candidate)) { return }
  if (Test-Path -LiteralPath $candidate) { Write-Output $candidate }
}
"#;

#[cfg(target_os = "windows")]
pub fn detect_windows_exec_path_by_signatures(
    app_label: &str,
    exe_names: &[&str],
    command_names: &[&str],
    protocol_names: &[&str],
    display_keywords: &[&str],
) -> Option<std::path::PathBuf> {
    if exe_names.is_empty() {
        return None;
    }

    let script = build_windows_exec_path_scan_script(
        exe_names,
        command_names,
        protocol_names,
        display_keywords,
    );

    let output =
        match powershell_output_with_timeout(&["-Command", &script], WINDOWS_PROCESS_PROBE_TIMEOUT)
        {
            Ok(value) => value,
            Err(err) => {
                crate::modules::logger::log_warn(&format!(
                    "[Path Detect] {} PowerShell detect failed: {}",
                    app_label, err
                ));
                return None;
            }
        };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        crate::modules::logger::log_warn(&format!(
            "[Path Detect] {} PowerShell command failed(-Command): status={}, stdout_head={}, stderr_head={}",
            app_label,
            output.status,
            stdout.chars().take(400).collect::<String>(),
            stderr.chars().take(400).collect::<String>()
        ));
        return None;
    }

    parse_windows_exec_candidates(app_label, exe_names, display_keywords, output)
}

#[cfg(target_os = "windows")]
fn build_windows_exec_path_scan_script(
    exe_names: &[&str],
    command_names: &[&str],
    protocol_names: &[&str],
    display_keywords: &[&str],
) -> String {
    let exe_array = powershell_array_literal(exe_names);
    let command_array = powershell_array_literal(command_names);
    let protocol_array = powershell_array_literal(protocol_names);
    let keyword_array = powershell_array_literal(display_keywords);
    let candidate_functions = WINDOWS_EXEC_CANDIDATE_FUNCTIONS;

    format!(
        r#"$ErrorActionPreference='SilentlyContinue'
Write-Output 'STAGE:BEGIN'
$exeNames=@({exe_array})
$commandNames=@({command_array})
$protocolNames=@({protocol_array})
$keywords=@({keyword_array})
{candidate_functions}

Write-Output 'STAGE:APP_PATHS'
$appPathRoots=@(
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths',
  'HKLM:\Software\Microsoft\Windows\CurrentVersion\App Paths',
  'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths'
)
foreach ($root in $appPathRoots) {{
  foreach ($exe in $exeNames) {{
    $keyPath = Join-Path $root $exe
    $entry = Get-ItemProperty -Path $keyPath -ErrorAction SilentlyContinue
    if ($entry) {{
      Emit-Candidate $entry.'(default)'
      if ($entry.Path) {{
        Emit-Candidate (Join-Path $entry.Path $exe)
      }}
    }}
  }}
}}

Write-Output 'STAGE:UNINSTALL'
$uninstallRoots=@(
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
foreach ($root in $uninstallRoots) {{
  Get-ItemProperty -Path $root -ErrorAction SilentlyContinue | ForEach-Object {{
    $display = [string]$_.DisplayName
    $displayLower = $display.ToLowerInvariant()
    $hit = $false
    foreach ($kw in $keywords) {{
      if ([string]::IsNullOrWhiteSpace($kw)) {{ continue }}
      if ($displayLower.Contains($kw.ToLowerInvariant())) {{
        $hit = $true
        break
      }}
    }}
    if (-not $hit) {{ return }}
    Emit-Candidate $_.DisplayIcon
    Emit-Candidate $_.UninstallString
    $install = [string]$_.InstallLocation
    if (-not [string]::IsNullOrWhiteSpace($install)) {{
      foreach ($exe in $exeNames) {{
        Emit-Candidate (Join-Path $install $exe)
      }}
    }}
  }}
}}

Write-Output 'STAGE:CLASSES'
$classRoots=@('HKCU:\Software\Classes','HKLM:\Software\Classes')
foreach ($protocol in $protocolNames) {{
  if ([string]::IsNullOrWhiteSpace($protocol)) {{ continue }}
  foreach ($classRoot in $classRoots) {{
    $commandPath = Join-Path (Join-Path $classRoot $protocol) 'shell\open\command'
    Emit-Candidate ((Get-ItemProperty -Path $commandPath -ErrorAction SilentlyContinue).'(default)')
  }}
}}

Write-Output 'STAGE:SHORTCUTS'
$shortcutRoots=@(
  "$env:ProgramData\Microsoft\Windows\Start Menu\Programs",
  "$env:APPDATA\Microsoft\Windows\Start Menu\Programs",
  "$env:USERPROFILE\Desktop",
  "$env:PUBLIC\Desktop"
)
$shell = $null
try {{ $shell = New-Object -ComObject WScript.Shell }} catch {{}}
if ($shell) {{
  foreach ($root in $shortcutRoots) {{
    if (-not (Test-RunningWslCandidate $root) -or -not (Test-Path -LiteralPath $root)) {{ continue }}
    Get-ChildItem -Path $root -Filter *.lnk -Recurse -ErrorAction SilentlyContinue | ForEach-Object {{
      try {{
        $shortcut = $shell.CreateShortcut($_.FullName)
        Emit-Candidate $shortcut.TargetPath
      }} catch {{}}
    }}
  }}
}}

Write-Output 'STAGE:COMMANDS'
foreach ($commandName in $commandNames) {{
  if ([string]::IsNullOrWhiteSpace($commandName)) {{ continue }}
  $command = Get-Command $commandName -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($command) {{
    Emit-Candidate $command.Source
    Emit-Candidate $command.Definition
  }}
}}
Write-Output 'STAGE:END'
exit 0
"#
    )
}

fn should_detach_child() -> bool {
    if let Ok(value) = std::env::var("COCKPIT_CHILD_LOGS") {
        let lowered = value.trim().to_lowercase();
        if matches!(lowered.as_str(), "1" | "true" | "yes" | "on") {
            return false;
        }
    }
    if let Ok(value) = std::env::var("COCKPIT_CHILD_DETACH") {
        let lowered = value.trim().to_lowercase();
        if matches!(lowered.as_str(), "0" | "false" | "no" | "off") {
            return false;
        }
    }
    true
}

#[cfg(target_os = "macos")]
fn sanitize_macos_gui_launch_env(cmd: &mut Command) {
    // Avoid inheriting Cockpit bundle identity into child GUI apps.
    cmd.env_remove("__CFBundleIdentifier");
    cmd.env_remove("XPC_SERVICE_NAME");
    // Electron / Chromium rejects several Node flags. Cockpit dev shells often
    // set NODE_OPTIONS=--openssl-legacy-provider; if that leaks into `open -a`
    // or a direct Electron spawn, Trae/VS Code-based apps flash and exit with:
    //   electron: --openssl-legacy-provider is not allowed in NODE_OPTIONS
    cmd.env_remove("NODE_OPTIONS");
    cmd.env_remove("NODE_PATH");
    cmd.env_remove("NODE_ENV");
    cmd.env_remove("npm_config_prefix");
    cmd.env_remove("npm_config_devdir");
    cmd.env_remove("ELECTRON_RUN_AS_NODE");
    cmd.env_remove("ELECTRON_NO_ASAR");
    cmd.env_remove("ELECTRON_FORCE_WINDOW_MENU_BAR");
    cmd.env_remove("ELECTRON_NO_ATTACH_CONSOLE");
    // Default Codex instances must resolve their own ~/.codex and Electron data directory.
    // Managed instances pass both values explicitly through `open --env` after this cleanup.
    cmd.env_remove("CODEX_HOME");
    cmd.env_remove("CODEX_ELECTRON_USER_DATA_PATH");
}

#[cfg(target_os = "linux")]
fn sanitize_linux_gui_launch_env(cmd: &mut Command) {
    for key in [
        "NODE_OPTIONS",
        "NODE_PATH",
        "NODE_ENV",
        "npm_config_prefix",
        "npm_config_devdir",
        "ELECTRON_RUN_AS_NODE",
        "ELECTRON_NO_ASAR",
        "CODEX_HOME",
        "CODEX_ELECTRON_USER_DATA_PATH",
    ] {
        cmd.env_remove(key);
    }
}

fn managed_proxy_env_pairs() -> Vec<(&'static str, String)> {
    managed_proxy_env_pairs_for_launch(false)
}

fn managed_proxy_env_pairs_for_launch(bypass_loopback: bool) -> Vec<(&'static str, String)> {
    let config = config::get_user_config();
    if config.global_proxy_enabled && config.global_proxy_url.trim().is_empty() {
        crate::modules::logger::log_warn("[Proxy] 全局代理已启用，但代理地址为空，跳过注入");
    }
    let inherited = [
        "http_proxy",
        "https_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "all_proxy",
        "ALL_PROXY",
    ]
    .map(|key| std::env::var(key).unwrap_or_default());
    build_managed_proxy_env_pairs(
        config.global_proxy_enabled,
        &config.global_proxy_url,
        &config.global_proxy_no_proxy,
        &inherited,
        &std::env::var("no_proxy").unwrap_or_default(),
        &std::env::var("NO_PROXY").unwrap_or_default(),
        bypass_loopback,
    )
}

fn build_managed_proxy_env_pairs(
    enabled: bool,
    proxy_url: &str,
    configured_no_proxy: &str,
    inherited_proxies: &[String],
    inherited_lower: &str,
    inherited_upper: &str,
    bypass_loopback: bool,
) -> Vec<(&'static str, String)> {
    let mut pairs = Vec::new();
    let proxy_url = proxy_url.trim();
    if enabled && !proxy_url.is_empty() {
        pairs.extend([
            ("http_proxy", proxy_url.to_string()),
            ("https_proxy", proxy_url.to_string()),
            ("HTTP_PROXY", proxy_url.to_string()),
            ("HTTPS_PROXY", proxy_url.to_string()),
            ("all_proxy", proxy_url.to_string()),
            ("ALL_PROXY", proxy_url.to_string()),
        ]);
    }
    // macOS can supply a system proxy without any proxy environment variables.
    if !bypass_loopback
        && pairs.is_empty()
        && !inherited_proxies
            .iter()
            .any(|value| !value.trim().is_empty())
    {
        return pairs;
    }

    let no_proxy = merged_launch_no_proxy(configured_no_proxy, inherited_lower, inherited_upper);
    if !no_proxy.is_empty() {
        pairs.push(("no_proxy", no_proxy.clone()));
        pairs.push(("NO_PROXY", no_proxy));
    }

    pairs
}

fn merged_launch_no_proxy(configured: &str, current_lower: &str, current_upper: &str) -> String {
    let seed = [current_lower, current_upper, configured]
        .into_iter()
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join(",");
    crate::modules::codex_protocol::merge_local_no_proxy(&seed)
}

fn log_managed_proxy_injection(mode: &str, cmd: &Command, pairs: &[(&'static str, String)]) {
    if pairs.is_empty() {
        return;
    }

    let proxy_url = pairs
        .iter()
        .find_map(|(key, value)| (*key == "http_proxy").then_some(value.as_str()))
        .unwrap_or("");
    let no_proxy = pairs
        .iter()
        .find_map(|(key, value)| (*key == "no_proxy").then_some(value.as_str()))
        .unwrap_or("");
    let keys = pairs
        .iter()
        .map(|(key, _)| *key)
        .collect::<Vec<&str>>()
        .join(",");

    let label = if proxy_url.is_empty() {
        "已注入本机直连白名单"
    } else {
        "已注入全局代理"
    };

    crate::modules::logger::log_info(&format!(
        "[Proxy] {} mode={} program={} proxy_url={} no_proxy={} keys={}",
        label,
        mode,
        cmd.get_program().to_string_lossy(),
        if proxy_url.is_empty() {
            "<none>"
        } else {
            "<configured; credentials redacted>"
        },
        if no_proxy.is_empty() {
            "<empty>"
        } else {
            "<configured; hosts redacted>"
        },
        keys
    ));
}

pub fn apply_managed_proxy_env_to_command(cmd: &mut Command) {
    let pairs = managed_proxy_env_pairs();
    if pairs.is_empty() {
        return;
    }
    log_managed_proxy_injection("env", cmd, &pairs);
    for (key, value) in pairs {
        cmd.env(key, value);
    }
}

/// Antigravity 启动代理注入：账号自定义出口优先，未配置时回落全局代理。
pub fn antigravity_launch_proxy_pairs(
    egress_proxy_url: Option<&str>,
) -> Vec<(&'static str, String)> {
    match egress_proxy_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(url) => account_proxy_env_pairs(url),
        None => managed_proxy_env_pairs(),
    }
}

fn valid_proxy_hostname(host: &str) -> bool {
    let name = host.strip_suffix('.').unwrap_or(host);
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
}

/// Build a single Chromium endpoint. Never copy an unparsed URL into argv.
fn antigravity_chromium_proxy(raw: &str) -> Option<String> {
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let (_, authority) = raw.split_once("://")?;
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if authority.is_empty()
        || authority.contains(['/', '@', '\\', '?', '#'])
        || authority.ends_with(':')
    {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    let scheme = match url.scheme() {
        "socks5h" => "socks5",
        scheme @ ("http" | "https" | "socks4" | "socks5") => scheme,
        _ => return None,
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
    {
        return None;
    }
    let host = url.host()?;
    if matches!(host, url::Host::Domain(name) if !valid_proxy_hostname(name)) {
        return None;
    }
    let port = url.port_or_known_default().filter(|p| *p != 0)?;
    Some(format!(
        "{scheme}://{}:{port}",
        host.to_string().to_ascii_lowercase()
    ))
}

fn chromium_arg_for_platform(arg: &str, windows_rules: bool) -> &str {
    if windows_rules {
        arg.trim()
    } else {
        arg
    }
}

pub(crate) fn chromium_switches(args: &[String]) -> &[String] {
    chromium_switches_for_platform(args, cfg!(windows))
}

fn chromium_switches_for_platform(args: &[String], windows_rules: bool) -> &[String] {
    &args[..args
        .iter()
        .position(|arg| chromium_arg_for_platform(arg, windows_rules) == "--")
        .unwrap_or(args.len())]
}

fn parse_chromium_switch(arg: &str) -> Option<(&str, Option<&str>)> {
    parse_chromium_switch_for_platform(arg, cfg!(windows))
}

fn parse_chromium_switch_for_platform(
    arg: &str,
    windows_rules: bool,
) -> Option<(&str, Option<&str>)> {
    let arg = chromium_arg_for_platform(arg, windows_rules);
    if arg == "--" {
        return None;
    }
    let (switch, slash) = match arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) {
        Some(switch) => (switch, false),
        None if windows_rules => (arg.strip_prefix('/')?, true),
        None => return None,
    };
    let (name, value) = switch
        .split_once('=')
        .map_or((switch, None), |(key, value)| (key, Some(value)));
    if name.is_empty()
        || (slash
            && !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    {
        return None;
    }
    Some((name, value))
}

fn chromium_switch_eq(actual: &str, expected: &str) -> bool {
    chromium_switch_eq_for_platform(actual, expected, cfg!(windows))
}

fn chromium_switch_eq_for_platform(
    actual: &str,
    expected: &str,
    case_insensitive_and_slash: bool,
) -> bool {
    if case_insensitive_and_slash {
        actual.eq_ignore_ascii_case(expected)
    } else {
        actual == expected
    }
}

fn antigravity_bypass_rule(value: &str, chromium: bool) -> Option<String> {
    let value = value.trim_matches([' ', '\t']);
    if value.is_empty() || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    if value == "*" {
        return Some(value.to_owned());
    }
    let value = value.to_ascii_lowercase();
    if chromium && matches!(value.as_str(), "<local>" | "<-loopback>") {
        return Some(value);
    }
    // Keep a Chromium exception's scheme and port constraints intact.
    let (prefix, authority) = if let Some((scheme, host)) = value.split_once("://") {
        let mut bytes = scheme.bytes();
        if !chromium
            || !bytes.next().is_some_and(|c| c.is_ascii_alphabetic())
            || !bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
        {
            return None;
        }
        (&value[..scheme.len() + 3], host)
    } else {
        ("", value.as_str())
    };
    let (host, port) = split_antigravity_bypass_port(authority, chromium)?;
    if !port.is_empty() && host.contains('/') {
        return None;
    }
    let host = antigravity_bypass_host(host, chromium)?;
    Some(format!("{prefix}{host}{port}"))
}

fn split_antigravity_bypass_port(authority: &str, allow_zero: bool) -> Option<(&str, &str)> {
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') || host.ends_with(']') => {
            if !port.bytes().all(|c| c.is_ascii_digit())
                || !port
                    .parse::<u16>()
                    .is_ok_and(|port| allow_zero || port != 0)
            {
                return None;
            }
            Some((host, &authority[host.len()..]))
        }
        _ => Some((authority, "")),
    }
}

fn antigravity_bypass_host(value: &str, chromium: bool) -> Option<String> {
    use std::net::IpAddr;
    if let Ok(network) = value.parse::<ipnet::IpNet>() {
        return Some(network.to_string());
    }
    let literal = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(value);
    if let Ok(address) = literal.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(_) if literal == value => Some(address.to_string()),
            IpAddr::V6(_) => Some(format!("[{address}]")),
            _ => None,
        };
    }
    if chromium {
        return (!value.is_empty()
            && value.bytes().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'*' | b'?')
            }))
        .then(|| {
            if value.starts_with('.') {
                format!("*{value}")
            } else {
                value.to_owned()
            }
        });
    }
    let suffix = value.strip_prefix("*.").or_else(|| value.strip_prefix('.'));
    let host = suffix.unwrap_or(value);
    valid_proxy_hostname(host).then(|| {
        let prefix = if suffix.is_some() { "*." } else { "" };
        format!("{prefix}{}", host.to_ascii_lowercase())
    })
}

fn push_antigravity_bypass_rules(bypass: &mut Vec<String>, raw: &str, chromium: bool) {
    // Global/inherited NO_PROXY follows the comma-separated contract, while explicit
    // Chromium `--proxy-bypass-list` flags also delimit rules with semicolons.
    for value in raw.split(|c| c == ',' || (chromium && c == ';')) {
        let Some(rule) = antigravity_bypass_rule(value, chromium) else {
            continue;
        };
        if !chromium {
            let (host, port) =
                split_antigravity_bypass_port(value.trim(), false).unwrap_or_default();
            let host = host.strip_prefix('.').unwrap_or(host);
            if valid_proxy_hostname(host) && host.parse::<std::net::IpAddr>().is_err() {
                let host = host.to_ascii_lowercase();
                let exact = format!("{host}{port}");
                if !bypass.contains(&exact) {
                    bypass.push(exact);
                }
                if !matches!(host.as_str(), "localhost" | "localhost.") {
                    let subdomains = format!("*.{host}{port}");
                    if !bypass.contains(&subdomains) {
                        bypass.push(subdomains);
                    }
                }
                continue;
            }
        }
        if !bypass.contains(&rule) {
            bypass.push(rule);
        }
    }
}

fn is_unambiguous_antigravity_bypass_rule(rule: &str) -> bool {
    if rule.is_empty() || rule.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = rule.to_ascii_lowercase();
    let (_, authority) = rule.split_once("://").unwrap_or(("", rule));
    let ip = rule
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(rule);
    matches!(lower.as_str(), "*" | "<local>" | "<-loopback>")
        || rule.starts_with("*.")
        || (rule.starts_with('.') && rule[1..].contains('.'))
        || rule.contains("://")
        || ip.parse::<std::net::IpAddr>().is_ok()
        || rule.parse::<ipnet::IpNet>().is_ok()
        || split_antigravity_bypass_port(authority, false).is_some_and(|(_, port)| !port.is_empty())
}

fn is_separate_antigravity_proxy_value(name: &str, value: &str) -> bool {
    let value = value.trim();
    if value.starts_with(['/', '\\', '-'])
        || value.starts_with("./")
        || value.starts_with("../")
        || value.as_bytes().get(1) == Some(&b':')
            && matches!(value.as_bytes().get(2), Some(b'/' | b'\\'))
        || value.to_ascii_lowercase().ends_with(".code-workspace")
    {
        return false;
    }
    if chromium_switch_eq(name, "proxy-bypass-list") {
        if value.is_empty() {
            return false;
        }
        let parts: Vec<&str> = value.split([',', ';']).map(str::trim).collect();
        return parts
            .iter()
            .all(|part| antigravity_bypass_rule(part, true).is_some())
            && parts
                .iter()
                .any(|part| is_unambiguous_antigravity_bypass_rule(part));
    }
    if chromium_switch_eq(name, "proxy-pac-url") && value.contains("://") {
        return url::Url::parse(value).is_ok_and(|url| url.has_host() || url.scheme() == "file");
    }
    value.split([',', ';']).all(|rule| {
        let rule = rule.trim();
        let endpoint = match rule.split_once('=') {
            Some(("http" | "https" | "socks", endpoint)) => endpoint,
            Some(_) => return false,
            None => rule,
        };
        endpoint.eq_ignore_ascii_case("direct://")
            || if endpoint.contains("://") {
                url::Url::parse(endpoint)
                    .is_ok_and(|url| url.has_host() && matches!(url.path(), "" | "/"))
            } else {
                endpoint.rsplit_once(':').is_some_and(|(host, port)| {
                    (valid_proxy_hostname(host)
                        || host
                            .strip_prefix('[')
                            .and_then(|host| host.strip_suffix(']'))
                            .is_some_and(|host| host.parse::<std::net::Ipv6Addr>().is_ok()))
                        && port.parse::<u16>().is_ok()
                })
            }
    })
}

fn is_separate_antigravity_user_data_dir_value(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && parse_chromium_switch(value).is_none()
        && !trimmed.to_ascii_lowercase().ends_with(".code-workspace")
        && Path::new(trimmed).is_absolute()
}

#[cfg(test)]
fn antigravity_proxy_args<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    global_enabled: bool,
    global_url: &str,
    global_no_proxy: &str,
) -> (Vec<String>, &'a [String]) {
    antigravity_proxy_args_with_profile_strip(
        args,
        account_url,
        global_enabled,
        global_url,
        global_no_proxy,
        false,
    )
}

fn antigravity_chromium_proxy_for_electron(
    url: &str,
    account_is_cockpit_router: bool,
) -> Option<String> {
    let endpoint = antigravity_chromium_proxy(url)?;
    if account_is_cockpit_router {
        if let Some(port) = endpoint
            .strip_prefix("http://127.0.0.1:")
            .and_then(|raw| raw.parse::<u16>().ok())
            .filter(|&port| port > 0)
        {
            // Cockpit's local per-account router accepts both SOCKS5 and HTTP CONNECT, but
            // rejects plain absolute-URI HTTP proxy requests with 400. Point Electron's
            // --proxy-server at the SOCKS5 ingress so both http:// and https:// targets work,
            // while keeping http://127.0.0.1:<port> in proxy env vars for CLI/HTTP CONNECT tools.
            return Some(format!("socks5://127.0.0.1:{port}"));
        }
    }
    Some(endpoint)
}

#[cfg(test)]
fn antigravity_proxy_args_with_profile_strip<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    global_enabled: bool,
    global_url: &str,
    global_no_proxy: &str,
    strip_managed_user_data_dir: bool,
) -> (Vec<String>, &'a [String]) {
    antigravity_proxy_args_with_options(
        args,
        account_url,
        false,
        global_enabled,
        global_url,
        global_no_proxy,
        strip_managed_user_data_dir,
    )
}

fn antigravity_proxy_args_with_options<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    account_is_cockpit_router: bool,
    global_enabled: bool,
    global_url: &str,
    global_no_proxy: &str,
    strip_managed_user_data_dir: bool,
) -> (Vec<String>, &'a [String]) {
    let (raw_switches, positional) = args.split_at(chromium_switches(args).len());
    let account = account_url.map(str::trim).filter(|url| !url.is_empty());
    let endpoint = match account {
        Some(url) => antigravity_chromium_proxy_for_electron(url, account_is_cockpit_router),
        None => global_enabled
            .then_some(global_url.trim())
            .and_then(antigravity_chromium_proxy),
    };
    let preserve_blank_args = account.is_some() && endpoint.is_none();
    let value_routes = ["proxy-server", "proxy-pac-url"];
    let boolean_routes = ["no-proxy-server", "proxy-auto-detect"];
    let bypass_name = "proxy-bypass-list";
    let has_route = raw_switches.iter().any(|arg| {
        parse_chromium_switch(arg).is_some_and(|(name, _)| {
            value_routes
                .iter()
                .chain(&boolean_routes)
                .any(|flag| chromium_switch_eq(name, flag))
        })
    });
    let inject_endpoint =
        endpoint.filter(|_| !preserve_blank_args && (account.is_some() || !has_route));

    // Single pass over the original switches so stripping `--user-data-dir` and
    // stripping conflicting proxy switches never make an unrelated positional
    // argument appear adjacent to a different switch.
    let mut bypass = vec!["localhost".to_owned(), "127.0.0.1".into(), "[::1]".into()];
    let mut last_user_bypass: Option<String> = None;
    let mut kept = Vec::with_capacity(raw_switches.len() + 2);
    let mut iter = raw_switches.iter().peekable();
    while let Some(arg) = iter.next() {
        if !preserve_blank_args && arg.trim().is_empty() {
            continue;
        }
        let Some((name, inline)) = parse_chromium_switch(arg) else {
            kept.push(arg.clone());
            continue;
        };
        if strip_managed_user_data_dir && chromium_switch_eq(name, "user-data-dir") {
            if inline.is_none()
                && iter
                    .peek()
                    .is_some_and(|next| is_separate_antigravity_user_data_dir_value(next))
            {
                iter.next();
            }
            continue;
        }
        if inject_endpoint.is_some() {
            let is_bypass = chromium_switch_eq(name, bypass_name);
            if is_bypass
                || value_routes
                    .iter()
                    .any(|flag| chromium_switch_eq(name, flag))
            {
                let separate = if inline.is_none()
                    && iter
                        .peek()
                        .is_some_and(|v| is_separate_antigravity_proxy_value(name, v))
                {
                    iter.next().map(String::as_str)
                } else {
                    None
                };
                if account.is_none() && is_bypass {
                    // Chromium applies the last value for repeated switches.
                    last_user_bypass = Some(inline.or(separate).unwrap_or("").to_owned());
                }
                continue;
            }
            if boolean_routes
                .iter()
                .any(|flag| chromium_switch_eq(name, flag))
            {
                continue;
            }
        }
        kept.push(arg.clone());
    }
    if let Some(endpoint) = inject_endpoint {
        if account.is_none() {
            if let Some(raw) = last_user_bypass.as_deref() {
                push_antigravity_bypass_rules(&mut bypass, raw, true);
            }
            push_antigravity_bypass_rules(&mut bypass, global_no_proxy, false);
        }
        kept.push(format!("--proxy-server={endpoint}"));
        kept.push(format!("--{bypass_name}={}", bypass.join(";")));
    }
    (kept, positional)
}

const ANTIGRAVITY_PROXY_ENV_KEYS: [&str; 6] = [
    "http_proxy",
    "https_proxy",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
];

struct AntigravityLaunchProxyPlan<'a> {
    switches: Vec<String>,
    positional: &'a [String],
    env_pairs: Vec<(&'static str, String)>,
    env_overrides: Vec<(&'static str, Option<String>)>,
}

fn build_antigravity_proxy_env_overrides(
    account_or_global_active: bool,
    env_pairs: &[(&'static str, String)],
    inherited_proxies: &[String],
    inherited_lower: &str,
    inherited_upper: &str,
) -> Vec<(&'static str, Option<String>)> {
    let mut overrides: Vec<(&'static str, Option<String>)> = Vec::with_capacity(8);
    for (idx, key) in ANTIGRAVITY_PROXY_ENV_KEYS.iter().enumerate() {
        let value = if account_or_global_active {
            env_pairs
                .iter()
                .find_map(|(k, v)| (*k == *key).then(|| v.clone()))
        } else {
            inherited_proxies
                .get(idx)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        overrides.push((*key, value));
    }
    for (key, inherited) in [("no_proxy", inherited_lower), ("NO_PROXY", inherited_upper)] {
        let value = env_pairs
            .iter()
            .find_map(|(k, v)| (*k == key).then(|| v.clone()))
            .or_else(|| {
                (!account_or_global_active)
                    .then(|| inherited.trim())
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
            });
        overrides.push((key, value));
    }
    overrides
}

#[cfg(test)]
fn plan_antigravity_launch_proxy_from_snapshot<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    global_enabled: bool,
    global_url: &str,
    global_no_proxy: &str,
    inherited_proxies: &[String],
    inherited_lower: &str,
    inherited_upper: &str,
    strip_managed_user_data_dir: bool,
) -> AntigravityLaunchProxyPlan<'a> {
    plan_antigravity_launch_proxy_from_snapshot_with_router(
        args,
        account_url,
        false,
        global_enabled,
        global_url,
        global_no_proxy,
        inherited_proxies,
        inherited_lower,
        inherited_upper,
        strip_managed_user_data_dir,
    )
}

fn plan_antigravity_launch_proxy_from_snapshot_with_router<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    account_is_cockpit_router: bool,
    global_enabled: bool,
    global_url: &str,
    global_no_proxy: &str,
    inherited_proxies: &[String],
    inherited_lower: &str,
    inherited_upper: &str,
    strip_managed_user_data_dir: bool,
) -> AntigravityLaunchProxyPlan<'a> {
    let account = account_url.map(str::trim).filter(|url| !url.is_empty());
    let global_active = account.is_none() && global_enabled && !global_url.trim().is_empty();
    // When an in-app global proxy is active, derive both CLI bypass rules and child
    // env vars strictly from the committed config snapshot so a concurrent save
    // before sync_global_proxy_env() cannot leak a stale process NO_PROXY value.
    let (effective_inherited_lower, effective_inherited_upper) = if global_active {
        ("", "")
    } else {
        (inherited_lower, inherited_upper)
    };
    let no_proxy = merged_launch_no_proxy(
        global_no_proxy,
        effective_inherited_lower,
        effective_inherited_upper,
    );
    let (switches, positional) = antigravity_proxy_args_with_options(
        args,
        account,
        account_is_cockpit_router,
        global_enabled,
        global_url,
        &no_proxy,
        strip_managed_user_data_dir,
    );
    let env_pairs = match account {
        Some(url) => account_proxy_env_pairs(url),
        None => build_managed_proxy_env_pairs(
            global_enabled,
            global_url,
            global_no_proxy,
            inherited_proxies,
            effective_inherited_lower,
            effective_inherited_upper,
            false,
        ),
    };
    let env_overrides = build_antigravity_proxy_env_overrides(
        account.is_some() || global_active,
        &env_pairs,
        inherited_proxies,
        effective_inherited_lower,
        effective_inherited_upper,
    );
    AntigravityLaunchProxyPlan {
        switches,
        positional,
        env_pairs,
        env_overrides,
    }
}

#[derive(Clone)]
struct AntigravityProxyConfigSnapshot {
    account_url: Option<String>,
    account_is_cockpit_router: bool,
    global_enabled: bool,
    global_url: String,
    global_no_proxy: String,
    inherited_proxies: [String; 6],
    inherited_lower: String,
    inherited_upper: String,
}

fn is_cockpit_router_account_url(
    account_url: Option<&str>,
    owns_port: impl FnOnce(u16) -> bool,
) -> bool {
    let Some(url) = account_url.map(str::trim).filter(|url| !url.is_empty()) else {
        return false;
    };
    let Some(endpoint) = antigravity_chromium_proxy(url) else {
        return false;
    };
    endpoint
        .strip_prefix("http://127.0.0.1:")
        .and_then(|raw| raw.parse::<u16>().ok())
        .is_some_and(owns_port)
}

fn snapshot_antigravity_proxy_config_from(
    cfg: &config::UserConfig,
    account_url: Option<&str>,
    inherited_env: &[(&'static str, Option<String>)],
) -> AntigravityProxyConfigSnapshot {
    snapshot_antigravity_proxy_config_from_with_router(
        cfg,
        account_url,
        inherited_env,
        crate::modules::codex_proxy_desktop_router::owns_listening_port,
    )
}

fn snapshot_antigravity_proxy_config_from_with_router(
    cfg: &config::UserConfig,
    account_url: Option<&str>,
    inherited_env: &[(&'static str, Option<String>)],
    owns_router_port: impl FnOnce(u16) -> bool,
) -> AntigravityProxyConfigSnapshot {
    let account_active = account_url.map(str::trim).is_some_and(|url| !url.is_empty());
    let account_is_cockpit_router = is_cockpit_router_account_url(account_url, owns_router_port);
    let global_active =
        !account_active && cfg.global_proxy_enabled && !cfg.global_proxy_url.trim().is_empty();
    if !account_active && cfg.global_proxy_enabled && cfg.global_proxy_url.trim().is_empty() {
        crate::modules::logger::log_warn("[Proxy] 全局代理已启用，但代理地址为空，跳过注入");
    }
    let lookup = |target_key: &str| -> String {
        inherited_env
            .iter()
            .find_map(|(k, v)| (*k == target_key).then(|| v.as_deref().unwrap_or_default()))
            .unwrap_or_default()
            .to_string()
    };
    let (inherited_proxies, inherited_lower, inherited_upper) = if account_active || global_active {
        (Default::default(), String::new(), String::new())
    } else {
        (
            ANTIGRAVITY_PROXY_ENV_KEYS.map(lookup),
            lookup("no_proxy"),
            lookup("NO_PROXY"),
        )
    };
    AntigravityProxyConfigSnapshot {
        account_url: account_url.map(str::to_owned),
        account_is_cockpit_router,
        global_enabled: cfg.global_proxy_enabled,
        global_url: cfg.global_proxy_url.clone(),
        global_no_proxy: cfg.global_proxy_no_proxy.clone(),
        inherited_proxies,
        inherited_lower,
        inherited_upper,
    }
}

fn snapshot_antigravity_proxy_config(account_url: Option<&str>) -> AntigravityProxyConfigSnapshot {
    let cfg = config::get_user_config();
    // Read Cockpit's startup-captured inherited proxy env rather than live process env so a
    // concurrent global-proxy disable cannot freeze stale HTTP_PROXY/NO_PROXY before
    // sync_global_proxy_env() restores the startup environment.
    snapshot_antigravity_proxy_config_from(&cfg, account_url, config::inherited_proxy_env_snapshot())
}

fn plan_antigravity_launch_proxy_from_config_snapshot<'a>(
    args: &'a [String],
    snapshot: &AntigravityProxyConfigSnapshot,
    strip_managed_user_data_dir: bool,
) -> AntigravityLaunchProxyPlan<'a> {
    plan_antigravity_launch_proxy_from_snapshot_with_router(
        args,
        snapshot.account_url.as_deref(),
        snapshot.account_is_cockpit_router,
        snapshot.global_enabled,
        &snapshot.global_url,
        &snapshot.global_no_proxy,
        &snapshot.inherited_proxies,
        &snapshot.inherited_lower,
        &snapshot.inherited_upper,
        strip_managed_user_data_dir,
    )
}

#[cfg(test)]
fn plan_antigravity_launch_proxy<'a>(
    args: &'a [String],
    account_url: Option<&str>,
    strip_managed_user_data_dir: bool,
) -> AntigravityLaunchProxyPlan<'a> {
    let snapshot = snapshot_antigravity_proxy_config(account_url);
    plan_antigravity_launch_proxy_from_config_snapshot(args, &snapshot, strip_managed_user_data_dir)
}

#[cfg(test)]
fn antigravity_launch_args<'a>(
    args: &'a [String],
    account_url: Option<&str>,
) -> (Vec<String>, &'a [String]) {
    let plan = plan_antigravity_launch_proxy(args, account_url, false);
    (plan.switches, plan.positional)
}

#[cfg(any(target_os = "windows", test))]
const WINDOWS_MAX_COMMAND_LINE_UTF16: usize = 32_767;

#[cfg(any(target_os = "windows", test))]
fn windows_quoted_arg_utf16_len(arg: &str, force_quotes: bool) -> usize {
    let quote = force_quotes
        || arg.is_empty()
        || arg.contains(|ch: char| matches!(ch, ' ' | '\t' | '"'));
    if !quote {
        return arg.encode_utf16().count();
    }
    let mut len = 1; // opening '"'
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
                len += 1;
            }
            '"' => {
                len += backslashes + 2;
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                len += ch.len_utf16();
            }
        }
    }
    len + backslashes + 1
}

#[cfg(any(target_os = "windows", test))]
fn windows_command_line_utf16_len(program: &Path, args: &[String]) -> usize {
    let program = program.to_string_lossy();
    let mut len = windows_quoted_arg_utf16_len(&program, true);
    for arg in args {
        len += 1 + windows_quoted_arg_utf16_len(arg, false);
    }
    len + 1
}

#[cfg(any(target_os = "windows", test))]
fn ensure_windows_command_line_within_limit(
    program: &Path,
    args: &[String],
) -> Result<(), String> {
    let total = windows_command_line_utf16_len(program, args);
    if total > WINDOWS_MAX_COMMAND_LINE_UTF16 {
        return Err(format!(
            "Windows 启动命令行长度 ({total} UTF-16) 超过 CreateProcessW 上限 ({WINDOWS_MAX_COMMAND_LINE_UTF16})；请精简全局代理 NO_PROXY 绕过列表或启动附加参数后重试"
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "windows", test))]
fn build_windows_antigravity_ide_launch_args(
    user_data_dir: &str,
    switches: Vec<String>,
    positional: &[String],
) -> Vec<String> {
    let user_data_dir = user_data_dir.trim();
    let mut args = Vec::with_capacity(switches.len() + positional.len() + 3);
    if !user_data_dir.is_empty() {
        args.push("--user-data-dir".to_string());
        args.push(user_data_dir.to_string());
    }
    args.push("--reuse-window".to_string());
    args.extend(switches);
    args.extend_from_slice(positional);
    args
}

#[cfg(any(target_os = "windows", test))]
fn build_windows_antigravity_legacy_launch_args(
    user_data_dir: &str,
    switches: Vec<String>,
    positional: &[String],
) -> Vec<String> {
    let user_data_dir = user_data_dir.trim();
    let mut args = Vec::with_capacity(switches.len() + positional.len() + 1);
    if user_data_dir.is_empty() {
        args.push("--reuse-window".to_string());
        args.extend(switches);
    } else {
        args.extend(switches);
        args.push(format!("--user-data-dir={user_data_dir}"));
    }
    args.extend_from_slice(positional);
    args
}

#[cfg(any(target_os = "macos", test))]
fn build_macos_managed_antigravity_launch_args(
    user_data_dir: &str,
    switches: Vec<String>,
    positional: &[String],
) -> Vec<String> {
    let user_data_dir = user_data_dir.trim();
    let mut args = Vec::with_capacity(switches.len() + positional.len() + 1);
    args.extend(switches);
    if !user_data_dir.is_empty() {
        args.push(format!("--user-data-dir={user_data_dir}"));
    }
    args.extend_from_slice(positional);
    args
}

fn resolve_non_overriding_launch_user_data_dir<'a>(
    user_data_dir: &'a str,
    extra_args: &'a [String],
) -> (bool, Option<&'a str>) {
    match last_extra_user_data_dir(extra_args) {
        ExtraUserDataDir::Absolute(override_dir) => (true, Some(override_dir)),
        ExtraUserDataDir::None => {
            let trimmed = user_data_dir.trim();
            (false, (!trimmed.is_empty()).then_some(trimmed))
        }
        ExtraUserDataDir::Unresolvable => (false, None),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn resolve_unix_desktop_launch_user_data_dir<'a>(
    user_data_dir: &'a str,
    extra_args: &'a [String],
) -> (bool, Option<&'a str>) {
    resolve_non_overriding_launch_user_data_dir(user_data_dir, extra_args)
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn build_unix_antigravity_launch_args(
    user_data_dir: Option<&str>,
    include_reuse_window: bool,
    switches: Vec<String>,
    positional: &[String],
) -> Vec<String> {
    let mut args = Vec::with_capacity(switches.len() + positional.len() + 3);
    if let Some(dir) = user_data_dir.filter(|dir| !dir.is_empty()) {
        args.push("--user-data-dir".to_string());
        args.push(dir.to_string());
    }
    if include_reuse_window {
        args.push("--reuse-window".to_string());
    }
    args.extend(switches);
    args.extend_from_slice(positional);
    args
}

#[cfg(any(target_os = "linux", test))]
const LINUX_MAX_ARG_STRLEN_BYTES: usize = 131_072;

#[cfg(any(target_os = "linux", test))]
fn ensure_linux_launch_within_limit_with_caps(
    program: &Path,
    args: &[String],
    env_overrides: &[(&'static str, Option<String>)],
    composer_session: Option<&str>,
    inherited_non_proxy_env_bytes: usize,
    max_arg_strlen: usize,
    max_total_bytes: usize,
) -> Result<(), String> {
    let ptr_size = std::mem::size_of::<usize>();
    let program_bytes = program.as_os_str().len().saturating_add(1);
    if program_bytes > max_arg_strlen {
        return Err(format!(
            "Linux 启动程序路径长度 ({program_bytes} 字节) 超过单参数上限 ({max_arg_strlen} 字节)"
        ));
    }
    let mut total_bytes = inherited_non_proxy_env_bytes
        .saturating_add(program_bytes)
        .saturating_add(ptr_size.saturating_mul(3));
    for arg in args {
        let arg_bytes = arg.len().saturating_add(1);
        if arg_bytes > max_arg_strlen {
            if arg.starts_with("--proxy-bypass-list=") {
                return Err(format!(
                    "Linux 启动参数 --proxy-bypass-list 长度 ({arg_bytes} 字节) 超过单参数上限 ({max_arg_strlen} 字节)；请精简全局代理 NO_PROXY 绕过列表或启动附加参数后重试"
                ));
            }
            return Err(format!(
                "Linux 启动参数长度 ({arg_bytes} 字节) 超过单参数上限 ({max_arg_strlen} 字节)；请精简启动附加参数或代理配置后重试"
            ));
        }
        total_bytes = total_bytes
            .saturating_add(arg_bytes)
            .saturating_add(ptr_size);
    }
    for (key, value) in env_overrides {
        if let Some(val) = value {
            let env_bytes = key.len().saturating_add(1).saturating_add(val.len()).saturating_add(1);
            if env_bytes > max_arg_strlen {
                return Err(format!(
                    "Linux 代理环境变量 {key} 长度 ({env_bytes} 字节) 超过单参数上限 ({max_arg_strlen} 字节)；请精简全局代理配置后重试"
                ));
            }
            total_bytes = total_bytes
                .saturating_add(env_bytes)
                .saturating_add(ptr_size);
        }
    }
    if let Some(session) = composer_session {
        let session_bytes = "COCKPIT_ANTIGRAVITY_COMPOSER_SESSION"
            .len()
            .saturating_add(1)
            .saturating_add(session.len())
            .saturating_add(1);
        if session_bytes > max_arg_strlen {
            return Err(format!(
                "Linux 会话环境变量长度 ({session_bytes} 字节) 超过单参数上限 ({max_arg_strlen} 字节)"
            ));
        }
        total_bytes = total_bytes
            .saturating_add(session_bytes)
            .saturating_add(ptr_size);
    }
    if total_bytes > max_total_bytes {
        return Err(format!(
            "Linux 启动参数与环境变量总长度 ({total_bytes} 字节) 超过上限 ({max_total_bytes} 字节)；请精简全局代理 NO_PROXY 绕过列表或启动附加参数后重试"
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn linux_exec_arg_limits() -> (usize, usize) {
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let max_arg_strlen = if page_size > 0 {
        (page_size as usize).saturating_mul(32)
    } else {
        LINUX_MAX_ARG_STRLEN_BYTES
    };
    let mut rlimit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    let max_total = if unsafe { libc::getrlimit(libc::RLIMIT_STACK, &mut rlimit) } == 0 {
        if rlimit.rlim_cur == libc::RLIM_INFINITY {
            6 * 1024 * 1024
        } else {
            ((rlimit.rlim_cur / 4) as usize).clamp(max_arg_strlen, 6 * 1024 * 1024)
        }
    } else {
        2 * 1024 * 1024
    };
    (max_arg_strlen, max_total)
}

#[cfg(target_os = "linux")]
fn linux_current_non_proxy_env_bytes() -> usize {
    use std::os::unix::ffi::OsStrExt;
    let ptr_size = std::mem::size_of::<usize>();
    std::env::vars_os()
        .filter(|(key, _)| {
            let Some(name) = key.to_str() else {
                return true;
            };
            !matches!(
                name,
                "http_proxy"
                    | "https_proxy"
                    | "HTTP_PROXY"
                    | "HTTPS_PROXY"
                    | "all_proxy"
                    | "ALL_PROXY"
                    | "no_proxy"
                    | "NO_PROXY"
                    | "COCKPIT_ANTIGRAVITY_COMPOSER_SESSION"
            )
        })
        .map(|(k, v)| {
            k.as_bytes()
                .len()
                .saturating_add(1)
                .saturating_add(v.as_bytes().len())
                .saturating_add(1)
                .saturating_add(ptr_size)
        })
        .sum()
}

#[cfg(target_os = "linux")]
fn ensure_linux_launch_within_limit(
    program: &Path,
    args: &[String],
    env_overrides: &[(&'static str, Option<String>)],
    composer_session: Option<&str>,
) -> Result<(), String> {
    let (max_arg_strlen, max_total_bytes) = linux_exec_arg_limits();
    ensure_linux_launch_within_limit_with_caps(
        program,
        args,
        env_overrides,
        composer_session,
        linux_current_non_proxy_env_bytes(),
        max_arg_strlen,
        max_total_bytes,
    )
}

#[cfg(any(target_os = "macos", test))]
const MACOS_MAX_EXEC_ARGS_BYTES: usize = 1_048_576;

#[cfg(any(target_os = "macos", test))]
fn build_macos_open_command_args(
    app_root: &str,
    args: &[String],
    env_overrides: &[(&'static str, Option<String>)],
) -> Vec<String> {
    let mut open_args = Vec::with_capacity(env_overrides.len() * 2 + args.len() + 4);
    for (key, value) in env_overrides {
        if let Some(val) = value {
            open_args.push("--env".to_string());
            open_args.push(format!("{key}={val}"));
        }
    }
    open_args.push("-n".to_string());
    open_args.push("-a".to_string());
    open_args.push(app_root.to_string());
    if !args.is_empty() {
        open_args.push("--args".to_string());
        open_args.extend(args.iter().cloned());
    }
    open_args
}

#[cfg(any(target_os = "macos", test))]
fn ensure_macos_launch_within_limit_with_cap(
    program: &Path,
    open_app_root: Option<&str>,
    require_client_pid: bool,
    args: &[String],
    env_overrides: &[(&'static str, Option<String>)],
    composer_session: Option<&str>,
    inherited_non_proxy_env_bytes: usize,
    max_total_bytes: usize,
) -> Result<(), String> {
    let ptr_size = std::mem::size_of::<usize>();
    let use_open = open_app_root.is_some()
        && !macos_proxy_env_requires_direct_exec(require_client_pid, composer_session, env_overrides);
    let (exec_program_bytes, exec_args, exec_env_overrides): (
        usize,
        std::borrow::Cow<'_, [String]>,
        &[(&'static str, Option<String>)],
    ) = if let Some(app_root) = open_app_root.filter(|_| use_open) {
        (
            "open".len(),
            std::borrow::Cow::Owned(build_macos_open_command_args(app_root, args, env_overrides)),
            &[],
        )
    } else {
        (
            program.as_os_str().len(),
            std::borrow::Cow::Borrowed(args),
            env_overrides,
        )
    };
    let mut total_bytes = inherited_non_proxy_env_bytes
        .saturating_add(exec_program_bytes)
        .saturating_add(1)
        .saturating_add(ptr_size.saturating_mul(3));
    for arg in exec_args.iter() {
        total_bytes = total_bytes
            .saturating_add(arg.len())
            .saturating_add(1)
            .saturating_add(ptr_size);
    }
    for (key, value) in exec_env_overrides {
        if let Some(val) = value {
            let entry_bytes = key
                .len()
                .saturating_add(1)
                .saturating_add(val.len())
                .saturating_add(1)
                .saturating_add(ptr_size);
            total_bytes = total_bytes.saturating_add(entry_bytes);
        }
    }
    if !use_open {
        if let Some(session) = composer_session {
            total_bytes = total_bytes
                .saturating_add("COCKPIT_ANTIGRAVITY_COMPOSER_SESSION".len())
                .saturating_add(1)
                .saturating_add(session.len())
                .saturating_add(1)
                .saturating_add(ptr_size);
        }
    }
    if total_bytes > max_total_bytes {
        return Err(format!(
            "macOS 启动参数与环境变量总长度 ({total_bytes} 字节) 超过 ARG_MAX 上限 ({max_total_bytes} 字节)；请精简全局代理 NO_PROXY 绕过列表或启动附加参数后重试"
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn ensure_macos_launch_within_limit(
    program: &Path,
    open_app_root: Option<&str>,
    require_client_pid: bool,
    args: &[String],
    env_overrides: &[(&'static str, Option<String>)],
    composer_session: Option<&str>,
) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let ptr_size = std::mem::size_of::<usize>();
    let host_arg_max = unsafe { libc::sysconf(libc::_SC_ARG_MAX) };
    let max_total_bytes = if host_arg_max > 0 {
        host_arg_max as usize
    } else {
        MACOS_MAX_EXEC_ARGS_BYTES
    };
    let inherited_bytes: usize = std::env::vars_os()
        .filter(|(key, _)| {
            let Some(name) = key.to_str() else {
                return true;
            };
            !matches!(
                name,
                "http_proxy"
                    | "https_proxy"
                    | "HTTP_PROXY"
                    | "HTTPS_PROXY"
                    | "all_proxy"
                    | "ALL_PROXY"
                    | "no_proxy"
                    | "NO_PROXY"
                    | "COCKPIT_ANTIGRAVITY_COMPOSER_SESSION"
            )
        })
        .map(|(k, v)| {
            k.as_bytes()
                .len()
                .saturating_add(1)
                .saturating_add(v.as_bytes().len())
                .saturating_add(1)
                .saturating_add(ptr_size)
        })
        .sum();
    ensure_macos_launch_within_limit_with_cap(
        program,
        open_app_root,
        require_client_pid,
        args,
        env_overrides,
        composer_session,
        inherited_bytes,
        max_total_bytes,
    )
}

fn apply_antigravity_proxy_env_overrides_to_command(
    cmd: &mut Command,
    overrides: &[(&'static str, Option<String>)],
    pairs: &[(&'static str, String)],
) {
    log_managed_proxy_injection("antigravity-env", cmd, pairs);
    for (key, value) in overrides {
        match value {
            Some(val) => {
                cmd.env(key, val);
            }
            None => {
                cmd.env_remove(key);
            }
        }
    }
}

#[cfg(test)]
mod antigravity_electron_proxy_tests {
    use super::*;

    #[test]
    fn synced_global_proxy_replaces_startup_wildcard_for_both_clients() {
        const CHILD: &str = "COCKPIT_TEST_SYNCED_GLOBAL_PROXY";
        if let Some(result) = std::env::var_os(CHILD) {
            assert_eq!(std::env::var("NO_PROXY").unwrap(), "*");
            let config = config::UserConfig {
                global_proxy_enabled: true,
                global_proxy_url: "http://127.0.0.1:19009".into(),
                global_proxy_no_proxy: String::new(),
                codex_proxy_direct_hosts: vec!["direct.example".into()],
                ..Default::default()
            };
            config::save_user_config(&config).unwrap();
            let local = crate::modules::codex_protocol::merge_local_no_proxy("");
            let codex_bypass = format!("{local},direct.example");
            let mut codex = Command::new("codex");
            apply_effective_proxy_env_to_command(&mut codex, &CodexLaunchProxy::Inherit);
            for key in ["no_proxy", "NO_PROXY"] {
                assert_eq!(std::env::var(key).unwrap(), local);
            }
            // Windows may collapse differently cased keys into one command override.
            let overrides: Vec<_> = codex
                .get_envs()
                .filter(|(key, _)| key.eq_ignore_ascii_case(std::ffi::OsStr::new("NO_PROXY")))
                .collect();
            assert!(!overrides.is_empty());
            for (_, value) in overrides {
                assert_eq!(value.unwrap().to_str(), Some(codex_bypass.as_str()));
            }
            let (flags, _) = antigravity_launch_args(&[], None);
            let bypass = flags
                .iter()
                .find_map(|flag| flag.strip_prefix("--proxy-bypass-list="))
                .unwrap();
            assert!(bypass
                .split(';')
                .all(|rule| rule != "*" && !rule.contains("direct.example")));
            std::fs::write(result, "verified").unwrap();
            return;
        }

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let result = root.join("verified");
        let test = concat!(
            module_path!(),
            "::synced_global_proxy_replaces_startup_wildcard_for_both_clients"
        );
        let (_, test) = test.split_once("::").unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.join("data"))
            .env("NO_PROXY", "*")
            .env("no_proxy", "*")
            .env(CHILD, &result)
            .args(["--exact", test])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(result).unwrap(), "verified");
    }

    #[test]
    fn no_proxy_port_constraints_survive_chromium_conversion() {
        for domain in ["intranet.example:8443", ".intranet.example:8443"] {
            let no_proxy = format!(
                "{domain},10.0.0.1:65535,[::1]:1,intranet.example:0,10.0.0.1:65536,[::1]:+1"
            );
            let (args, _) = antigravity_proxy_args(&[], None, true, "http://proxy:80", &no_proxy);
            assert_eq!(
                args[1],
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];intranet.example:8443;*.intranet.example:8443;10.0.0.1:65535;[::1]:1"
            );
        }
    }

    #[test]
    fn bare_bypass_switch_preserves_relative_files_in_both_proxy_modes() {
        for account in [Some("http://account:80"), None] {
            for file in [
                "README.md",
                "notes.txt",
                ".env",
                "docs/report,final.txt",
                "docs/report;final.txt",
                "notes, draft.txt",
                "notes; draft.txt",
                "report,final.txt",
                "report;final.txt",
            ] {
                let args = ["--proxy-bypass-list", file].map(String::from);
                let (flags, _) =
                    antigravity_proxy_args(&args, account, true, "http://proxy:80", "");
                assert_eq!(flags.len(), 3, "{file}");
                assert_eq!(flags[0], file, "{file}");
            }
        }
    }

    #[test]
    fn bare_bypass_switch_consumes_unambiguous_rules() {
        for value in [
            "*.one.example,two.example",
            "127.0.0.0/8;two.example",
            "*",
            "<local>",
            "<-loopback>",
            "127.0.0.0/8",
            "2001:db8::/32",
            "10.0.0.1",
            "::1",
            "[::1]",
            ".corp.example",
            "*.corp.example",
            "intranet.example:8443",
            "[::1]:8443",
            "https://intranet.example",
        ] {
            let args = ["--proxy-bypass-list", value].map(String::from);
            let (flags, _) = antigravity_proxy_args(&args, None, true, "http://proxy:80", "");
            assert_eq!(flags.len(), 2, "{value}");
        }
    }

    #[test]
    fn switch_tokens_and_case_are_platform_specific() {
        for windows in [false, true] {
            assert_eq!(parse_chromium_switch_for_platform("--", windows), None);
            assert_eq!(
                parse_chromium_switch_for_platform("-type=renderer", windows),
                Some(("type", Some("renderer")))
            );
            assert_eq!(
                parse_chromium_switch_for_platform("/No-Proxy-Server", windows),
                windows.then_some(("No-Proxy-Server", None))
            );
            assert_eq!(
                parse_chromium_switch_for_platform("/proxy-server=http://proxy:80", windows),
                windows.then_some(("proxy-server", Some("http://proxy:80")))
            );
            for path in ["/", "/tmp/demo.code-workspace", r"/tmp\demo", "/\u{4e2d}"] {
                assert_eq!(parse_chromium_switch_for_platform(path, windows), None);
            }
            assert_eq!(
                chromium_switch_eq_for_platform("TYPE", "type", windows),
                windows
            );
        }
    }

    #[test]
    fn alternate_switch_prefixes_follow_platform_chromium_rules() {
        for prefix in if cfg!(windows) {
            &["-", "/"][..]
        } else {
            &["-"][..]
        } {
            for route in ["no-proxy-server", "proxy-server=http://old:8080"] {
                let args = [
                    format!("{prefix}{route}"),
                    "-remote-debugging-port=9333".into(),
                ];
                assert_eq!(
                    antigravity_proxy_args(&args, None, true, "http://global:80", "").0,
                    args,
                );
                assert_eq!(
                    antigravity_proxy_args(&args, Some("http://account:80"), true, "", "").0,
                    [
                        "-remote-debugging-port=9333",
                        "--proxy-server=http://account:80",
                        "--proxy-bypass-list=localhost;127.0.0.1;[::1]",
                    ],
                );
            }
        }
    }

    #[test]
    fn missing_proxy_values_leave_workspace_paths_intact() {
        for path in [
            "/tmp/demo.code-workspace",
            r"C:\tmp\demo.txt",
            r"\\server\share\demo.txt",
            "./demo.txt",
            "../demo.txt",
            "demo.CODE-WORKSPACE",
        ] {
            for flag in ["--proxy-server", "--proxy-pac-url", "--proxy-bypass-list"] {
                let args = [flag, path].map(String::from);
                let (flags, _) =
                    antigravity_proxy_args(&args, Some("http://account:80"), false, "", "");
                assert_eq!(
                    flags,
                    [
                        path,
                        "--proxy-server=http://account:80",
                        "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
                    ],
                );
            }
        }
        for (flag, value) in [
            ("-proxy-server", "http=proxy:8080;https=secure:8443"),
            ("-proxy-server", "direct://"),
            ("-proxy-pac-url", "https://proxy.example/route.pac"),
            ("-proxy-bypass-list", "127.0.0.0/8;*.example"),
        ] {
            let args = [flag, value, "workspace"].map(String::from);
            let (flags, _) =
                antigravity_proxy_args(&args, Some("http://account:80"), false, "", "");
            assert_eq!(flags.len(), 3);
            assert_eq!(flags[0], "workspace");
        }
    }

    #[test]
    fn no_proxy_domains_expand_and_inherited_rules_share_the_environment_source() {
        let args = ["--proxy-bypass-list=exact.example;*.native.example"].map(String::from);
        for configured in ["corp.example", ".corp.example"] {
            let effective = merged_launch_no_proxy(configured, ".lower.example", "upper.example");
            let env = build_managed_proxy_env_pairs(
                true,
                "http://proxy:80",
                configured,
                &[],
                ".lower.example",
                "upper.example",
                false,
            );
            assert!(env
                .iter()
                .any(|(key, value)| *key == "NO_PROXY" && *value == effective));
            let (flags, _) =
                antigravity_proxy_args(&args, None, true, "http://proxy:80", &effective);
            assert_eq!(
                flags[1],
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];exact.example;*.native.example;lower.example;*.lower.example;upper.example;*.upper.example;corp.example;*.corp.example;127.0.0.0/8;::1/128",
            );
        }
    }

    #[test]
    fn follow_preserves_trimmed_no_proxy_and_chromium_wildcards() {
        let args = ["--proxy-bypass-list=*.corp.example"].map(String::from);
        let (flags, _) = antigravity_proxy_args(
            &args,
            None,
            true,
            "http://proxy:80",
            "localhost, intranet.example",
        );
        assert_eq!(
            flags[1],
            "--proxy-bypass-list=localhost;127.0.0.1;[::1];*.corp.example;intranet.example;*.intranet.example"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_proxy_switch_names_are_case_insensitive() {
        for route in ["--PROXY-SERVER=http://Manual:8080", "--NO-PROXY-SERVER"] {
            let args = [route, "--PROXY-BYPASS-LIST=*.Corp.Example"].map(String::from);
            assert_eq!(
                antigravity_proxy_args(&args, None, true, "http://proxy:80", "").0,
                args
            );
            assert_eq!(
                antigravity_proxy_args(&args, Some("http://account:80"), true, "", "*").0,
                [
                    "--proxy-server=http://account:80",
                    "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
                ]
            );
        }
        let args = ["--PROXY-BYPASS-LIST=*.Corp.Example"].map(String::from);
        assert_eq!(
            antigravity_proxy_args(&args, None, true, "http://proxy:80", "").0,
            [
                "--proxy-server=http://proxy:80",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];*.corp.example"
            ]
        );
    }

    #[test]
    fn wildcard_bypasses_apply_only_when_following_the_global_proxy() {
        for (raw_args, global_no_proxy) in [
            (vec![], "*"),
            (vec!["--proxy-bypass-list=*".to_owned()], ""),
            (vec!["--proxy-bypass-list=*.corp.example;*".to_owned()], "*"),
        ] {
            let (flags, _) =
                antigravity_proxy_args(&raw_args, None, true, "http://proxy:80", global_no_proxy);
            assert_eq!(flags[1].split(';').filter(|rule| *rule == "*").count(), 1);
            assert_eq!(
                antigravity_proxy_args(
                    &raw_args,
                    Some("http://account:80"),
                    true,
                    "http://proxy:80",
                    global_no_proxy
                )
                .0,
                [
                    "--proxy-server=http://account:80",
                    "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
                ]
            );
        }
    }

    #[test]
    fn only_converts_unambiguous_public_endpoints() {
        for (raw, canonical) in [
            ("http://127.0.0.1:7901", "http://127.0.0.1:7901"),
            ("HTTPS://Proxy.Example/", "https://proxy.example:443"),
            ("socks5h://[::1]:1080", "socks5://[::1]:1080"),
            ("socks4://proxy:1080", "socks4://proxy:1080"),
        ] {
            assert_eq!(antigravity_chromium_proxy(raw).as_deref(), Some(canonical));
        }
        for raw in [
            "",
            " proxy",
            "http://",
            "http://proxy:",
            "http://@proxy",
            "http://user:pass@127.0.0.1:7897",
            "http://user@proxy",
            "http://proxy?q",
            "http://proxy/#fragment",
            "http://proxy/..",
            "http://proxy/path",
            "http://proxy:0",
            "http://proxy:65536",
            "http://pro\nxy",
            "http://proxy ",
            "file://proxy",
            "socks5://proxy",
            "socks5://a;b:1",
        ] {
            assert_eq!(antigravity_chromium_proxy(raw), None);
        }
    }

    #[test]
    fn binding_replaces_routing_and_preserves_positional_arguments() {
        let args = [
            " ",
            "--no-proxy-server",
            "workspace",
            "--proxy-bypass-list=*",
            "--proxy-server",
            "http://old",
            "--proxy-pac-url=old",
            "--proxy-auto-detect",
            "--",
            "",
            "--proxy-server=filename",
            "path with spaces",
        ]
        .map(String::from);
        let (flags, tail) =
            antigravity_proxy_args(&args, Some("socks5h://proxy:1080"), false, "", "*");
        assert_eq!(
            flags,
            [
                "workspace",
                "--proxy-server=socks5://proxy:1080",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
            ]
        );
        assert_eq!(tail, &args[8..]);
    }

    #[test]
    fn follow_combines_valid_bypass_rules_with_no_proxy_domain_suffixes() {
        let separate = [
            "--proxy-bypass-list",
            "a.test; *;*.all.test;[::1];https://proxy.test:443",
            "--",
            "--no-proxy-server",
        ]
        .map(String::from);
        let (flags, tail) = antigravity_proxy_args(
            &separate,
            Some(" "),
            true,
            "http://127.0.0.1:7901",
            "A.test,*.suffix.test,.corp,10.0.0.0/8,2001:db8::1,bad host,foo\nbar,\rback,tail\0",
        );
        assert_eq!(
            flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];a.test;*;*.all.test;https://proxy.test:443;*.a.test;*.suffix.test;corp;*.corp;10.0.0.0/8;[2001:db8::1]"
            ]
        );
        assert_eq!(tail, &separate[2..]);

        let inline = [
            "--proxy-bypass-list=B.test; <local>;\t<-loopback>;https://.corp.example:443;[::2]:80",
            "--",
            "--no-proxy-server",
        ]
        .map(String::from);
        let (flags, tail) = antigravity_proxy_args(
            &inline,
            Some(" "),
            true,
            "http://127.0.0.1:7901",
            "A.test",
        );
        assert_eq!(
            flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];b.test;<local>;<-loopback>;https://*.corp.example:443;[::2]:80;a.test;*.a.test"
            ]
        );
        assert_eq!(tail, &inline[1..]);
    }

    #[test]
    fn repeated_bypass_switch_uses_last_value_per_chromium_precedence() {
        let args = [
            "--proxy-bypass-list=*",
            "--proxy-bypass-list=corp.example",
        ]
        .map(String::from);
        let (flags, _) = antigravity_proxy_args(&args, None, true, "http://127.0.0.1:7901", "");
        assert_eq!(
            flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];corp.example"
            ]
        );

        let cleared = ["--proxy-bypass-list=*", "--proxy-bypass-list"].map(String::from);
        let (flags, _) = antigravity_proxy_args(&cleared, None, true, "http://127.0.0.1:7901", "");
        assert_eq!(
            flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
            ]
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn proxy_bypass_domains_with_helper_substrings_stay_detected_as_main_process() {
        let (flags, _) = antigravity_proxy_args(
            &[],
            None,
            true,
            "http://127.0.0.1:7901",
            "gpu.example,helper.example,sandbox.example,renderer.example",
        );
        let joined = flags.join(" ");
        assert!(joined.contains("gpu.example"));
        #[cfg(target_os = "windows")]
        let (name, exe) = (
            "antigravity ide.exe",
            r"c:\programs\antigravity ide\antigravity ide.exe",
        );
        #[cfg(not(target_os = "windows"))]
        let (name, exe) = ("antigravity-ide", "/opt/antigravity-ide/antigravity-ide");
        let main_cmd = format!(r#""{exe}" {joined}"#).to_lowercase();
        assert!(is_antigravity_main_process(name, exe, Some(&main_cmd)));
        let helper_cmd = format!(r#""{exe}" --type=gpu-process {joined}"#).to_lowercase();
        assert!(!is_antigravity_main_process(name, exe, Some(&helper_cmd)));
    }

    #[test]
    fn follow_respects_explicit_routes_and_unusable_urls_stay_in_env() {
        for flag in [
            "--proxy-server",
            "--proxy-pac-url=x",
            "--no-proxy-server",
            "--proxy-auto-detect",
        ] {
            let args = [flag, "value", "--proxy-bypass-list=custom.test"].map(String::from);
            assert_eq!(
                antigravity_proxy_args(&args, None, true, "http://proxy:80", "").0,
                args
            );
        }
        let args = ["--proxy-bypass-list=*"].map(String::from);
        for (account, enabled, global) in [
            (None, false, "http://proxy:80"),
            (None, true, ""),
            (None, true, "http://user:pass@127.0.0.1:7897"),
        ] {
            assert_eq!(
                antigravity_proxy_args(&args, account, enabled, global, "").0,
                args
            );
        }
        for account in ["http://user:pass@127.0.0.1:7897", "oops"] {
            let args = [
                "--proxy-server=http://old:8080",
                "--proxy-pac-url",
                "https://pac.example/config.pac",
                "--proxy-bypass-list=*",
                "--no-proxy-server",
                "  ",
            ]
            .map(String::from);
            assert_eq!(
                antigravity_proxy_args(&args, Some(account), true, "http://valid:80", "*").0,
                args,
            );
        }
    }

    #[test]
    fn windows_chromium_whitespace_padding_recognizes_separator_and_switches() {
        let padded = [
            " --no-proxy-server ".to_owned(),
            " my workspace ".to_owned(),
            " -- ".to_owned(),
            " trailing ".to_owned(),
        ];
        assert_eq!(chromium_switches_for_platform(&padded, true), &padded[..2]);
        assert_eq!(chromium_switches_for_platform(&padded, false), &padded[..]);
        assert_eq!(
            parse_chromium_switch_for_platform(" --no-proxy-server ", true),
            Some(("no-proxy-server", None))
        );
        assert_eq!(
            parse_chromium_switch_for_platform(" --no-proxy-server ", false),
            None
        );

        if cfg!(windows) {
            let (switches, positional) =
                antigravity_proxy_args(&padded, Some("http://127.0.0.1:7901"), false, "", "");
            assert_eq!(
                switches,
                [
                    " my workspace ",
                    "--proxy-server=http://127.0.0.1:7901",
                    "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
                ]
            );
            assert_eq!(positional, [" -- ", " trailing "]);

            let (follow_switches, follow_positional) =
                antigravity_proxy_args(&padded, None, true, "http://127.0.0.1:7901", "");
            assert_eq!(follow_switches, [" --no-proxy-server ", " my workspace "]);
            assert_eq!(follow_positional, [" -- ", " trailing "]);
        }
    }

    #[test]
    fn global_no_proxy_semicolon_does_not_promote_embedded_wildcard() {
        let (flags, _) = antigravity_proxy_args(
            &[],
            None,
            true,
            "http://127.0.0.1:7901",
            "example.test;*,corp.test",
        );
        assert_eq!(
            flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];corp.test;*.corp.test"
            ]
        );
        let (wildcard_flags, _) = antigravity_proxy_args(
            &[],
            None,
            true,
            "http://127.0.0.1:7901",
            "corp.test, * ",
        );
        assert_eq!(
            wildcard_flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];corp.test;*.corp.test;*"
            ]
        );
        let (chromium_flags, _) = antigravity_proxy_args(
            &["--proxy-bypass-list=example.test;*.corp.test".into()],
            None,
            true,
            "http://127.0.0.1:7901",
            "",
        );
        assert_eq!(
            chromium_flags,
            [
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];example.test;*.corp.test"
            ]
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_custom_desktop_launch_args_enforce_single_managed_profile() {
        let profile_a = r"C:\Profiles\A";
        let profile_b = r"C:\Profiles\B";
        let same_extra = [
            format!("--user-data-dir={profile_a}"),
            "--disable-gpu".into(),
            "--".into(),
            "workspace".into(),
        ];
        let (switches, positional) =
            antigravity_proxy_args_with_profile_strip(&same_extra, None, false, "", "", true);
        let built_same =
            build_windows_antigravity_legacy_launch_args(profile_a, switches, positional);
        assert_eq!(
            built_same,
            [
                "--disable-gpu",
                r"--user-data-dir=C:\Profiles\A",
                "--",
                "workspace"
            ]
        );

        let conflicting_extra = [
            "--user-data-dir".into(),
            profile_b.into(),
            format!("--user-data-dir={profile_b}"),
            "--remote-debugging-port=9222".into(),
            "--".into(),
            "--user-data-dir=C:\\KeepPositional".into(),
        ];
        let (switches, positional) =
            antigravity_proxy_args_with_profile_strip(&conflicting_extra, None, false, "", "", true);
        let built_conflict =
            build_windows_antigravity_legacy_launch_args(profile_a, switches, positional);
        assert_eq!(
            built_conflict,
            [
                "--remote-debugging-port=9222",
                r"--user-data-dir=C:\Profiles\A",
                "--",
                r"--user-data-dir=C:\KeepPositional"
            ]
        );

        // Removing a proxy switch between a bare `--user-data-dir` and a positional file
        // must not cause the positional file to be swallowed as a profile directory.
        let adjacent_extra = [
            "--user-data-dir".into(),
            "--no-proxy-server".into(),
            "notes.txt".into(),
        ];
        let (switches, positional) = antigravity_proxy_args_with_profile_strip(
            &adjacent_extra,
            Some("http://127.0.0.1:7901"),
            false,
            "",
            "",
            true,
        );
        let built_adjacent =
            build_windows_antigravity_legacy_launch_args(profile_a, switches, positional);
        assert_eq!(
            built_adjacent,
            [
                "notes.txt",
                "--proxy-server=http://127.0.0.1:7901",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]",
                r"--user-data-dir=C:\Profiles\A",
            ]
        );

        // A workspace argument immediately following a bare `--user-data-dir` must
        // survive on both Windows custom Desktop and macOS managed Desktop launches.
        let workspace_extra = ["--user-data-dir".into(), "demo.code-workspace".into()];
        let (switches, positional) = antigravity_proxy_args_with_profile_strip(
            &workspace_extra,
            None,
            false,
            "",
            "",
            true,
        );
        assert_eq!(
            build_windows_antigravity_legacy_launch_args(profile_a, switches.clone(), positional),
            ["demo.code-workspace", r"--user-data-dir=C:\Profiles\A"]
        );
        assert_eq!(
            build_macos_managed_antigravity_launch_args("/Users/demo/ProfileA", switches, positional),
            ["demo.code-workspace", "--user-data-dir=/Users/demo/ProfileA"]
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn posix_managed_desktop_launch_args_enforce_single_managed_profile() {
        let profile_a = "/Users/demo/ProfileA";
        let profile_b = "/Users/demo/ProfileB";
        let conflicting_extra = [
            "--user-data-dir".into(),
            profile_b.into(),
            format!("--user-data-dir={profile_b}"),
            "--remote-debugging-port=9222".into(),
            "--".into(),
            "--user-data-dir=/Users/demo/KeepPositional".into(),
        ];
        let (switches, positional) =
            antigravity_proxy_args_with_profile_strip(&conflicting_extra, None, false, "", "", true);
        let built = build_macos_managed_antigravity_launch_args(profile_a, switches, positional);
        assert_eq!(
            built,
            [
                "--remote-debugging-port=9222",
                "--user-data-dir=/Users/demo/ProfileA",
                "--",
                "--user-data-dir=/Users/demo/KeepPositional",
            ]
        );

        let workspace_extra = ["--user-data-dir".into(), "demo.code-workspace".into()];
        let (switches, positional) = antigravity_proxy_args_with_profile_strip(
            &workspace_extra,
            None,
            false,
            "",
            "",
            true,
        );
        assert_eq!(
            build_macos_managed_antigravity_launch_args(profile_a, switches, positional),
            ["demo.code-workspace", "--user-data-dir=/Users/demo/ProfileA"]
        );
    }

    #[test]
    fn managed_desktop_launch_args_strip_host_absolute_profile_override() {
        let profile_a = std::env::temp_dir()
            .join("cockpit-profile-a")
            .to_string_lossy()
            .into_owned();
        let profile_b = std::env::temp_dir()
            .join("cockpit-profile-b")
            .to_string_lossy()
            .into_owned();
        let conflicting_extra = [
            "--user-data-dir".into(),
            profile_b.clone(),
            format!("--user-data-dir={profile_b}"),
            "--remote-debugging-port=9222".into(),
            "--".into(),
            "--user-data-dir=keep-positional".into(),
        ];
        let (switches, positional) =
            antigravity_proxy_args_with_profile_strip(&conflicting_extra, None, false, "", "", true);
        assert_eq!(
            build_windows_antigravity_legacy_launch_args(&profile_a, switches.clone(), positional),
            [
                "--remote-debugging-port=9222",
                &format!("--user-data-dir={profile_a}"),
                "--",
                "--user-data-dir=keep-positional",
            ]
        );
        assert_eq!(
            build_macos_managed_antigravity_launch_args(&profile_a, switches, positional),
            [
                "--remote-debugging-port=9222",
                &format!("--user-data-dir={profile_a}"),
                "--",
                "--user-data-dir=keep-positional",
            ]
        );
    }

    #[test]
    fn active_global_proxy_plan_ignores_stale_process_env_no_proxy() {
        let plan = plan_antigravity_launch_proxy_from_snapshot(
            &[],
            None,
            true,
            "http://127.0.0.1:7890",
            "corp.example",
            &[],
            "*",
            "*",
            false,
        );
        let bypass = plan
            .switches
            .iter()
            .find_map(|flag| flag.strip_prefix("--proxy-bypass-list="))
            .unwrap();
        assert!(bypass.split(';').all(|rule| rule != "*"));
        assert!(bypass.split(';').any(|rule| rule == "corp.example"));
        assert!(bypass.split(';').any(|rule| rule == "*.corp.example"));
        for key in ["no_proxy", "NO_PROXY"] {
            let env_value = &plan.env_pairs.iter().find(|(k, _)| *k == key).unwrap().1;
            assert!(env_value.split(',').all(|rule| rule.trim() != "*"));
            assert!(env_value.split(',').any(|rule| rule.trim() == "corp.example"));
        }

        // Falling back to inherited proxy env when global proxy is disabled still
        // preserves inherited NO_PROXY entries.
        let inherited = plan_antigravity_launch_proxy_from_snapshot(
            &[],
            None,
            false,
            "",
            "",
            &["http://127.0.0.1:8080".into()],
            "",
            "env.example",
            false,
        );
        assert!(inherited.switches.is_empty());
        let env_value = &inherited
            .env_pairs
            .iter()
            .find(|(k, _)| *k == "NO_PROXY")
            .unwrap()
            .1;
        assert!(env_value.split(',').any(|rule| rule.trim() == "env.example"));
    }

    #[test]
    fn oversized_global_no_proxy_exceeds_windows_command_line_limit() {
        let domains: String = (0..1000)
            .map(|i| format!("n{i:04}.example.test"))
            .collect::<Vec<_>>()
            .join(",");
        let plan = plan_antigravity_launch_proxy_from_snapshot(
            &[],
            None,
            true,
            "http://127.0.0.1:7890",
            &domains,
            &[],
            "",
            "",
            false,
        );
        let bypass = plan
            .switches
            .iter()
            .find_map(|flag| flag.strip_prefix("--proxy-bypass-list="))
            .unwrap();
        assert!(bypass.contains("n0000.example.test;*.n0000.example.test"));
        assert!(bypass.contains("n0999.example.test;*.n0999.example.test"));

        let program = Path::new(r"C:\Program Files\Antigravity\Antigravity.exe");
        let ide_args = build_windows_antigravity_ide_launch_args(
            "",
            plan.switches.clone(),
            plan.positional,
        );
        let desktop_args = build_windows_antigravity_legacy_launch_args(
            "",
            plan.switches,
            plan.positional,
        );
        let ide_err = ensure_windows_command_line_within_limit(program, &ide_args).unwrap_err();
        let desktop_err =
            ensure_windows_command_line_within_limit(program, &desktop_args).unwrap_err();
        assert!(ide_err.contains("NO_PROXY") && ide_err.contains("32767"));
        assert!(desktop_err.contains("NO_PROXY") && desktop_err.contains("32767"));

        // Exact boundary check at 32,767 UTF-16 units (including terminating NUL).
        let base_len = windows_command_line_utf16_len(program, &[]);
        let exact_fit = vec!["a".repeat(WINDOWS_MAX_COMMAND_LINE_UTF16 - base_len - 1)];
        assert_eq!(
            windows_command_line_utf16_len(program, &exact_fit),
            WINDOWS_MAX_COMMAND_LINE_UTF16
        );
        assert!(ensure_windows_command_line_within_limit(program, &exact_fit).is_ok());

        let one_over = vec!["a".repeat(WINDOWS_MAX_COMMAND_LINE_UTF16 - base_len)];
        assert_eq!(
            windows_command_line_utf16_len(program, &one_over),
            WINDOWS_MAX_COMMAND_LINE_UTF16 + 1
        );
        assert!(ensure_windows_command_line_within_limit(program, &one_over).is_err());
    }

    #[test]
    fn helper_command_line_keeps_crashpad_bypass_domain_and_filters_crashpad_binaries() {
        assert!(!is_antigravity_helper_command_line(
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity --proxy-bypass-list=localhost;crashpad_handler.corp",
        ));
        assert!(!is_antigravity_helper_command_line(
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity --user-data-dir /Users/me/crashpad_handler",
        ));
        assert!(is_antigravity_helper_command_line(
            "/Applications/Antigravity.app/Contents/MacOS/crashpad_handler --monitor-self",
        ));
        assert!(is_antigravity_helper_command_line(
            "/Applications/Antigravity IDE.app/Contents/MacOS/chrome_crashpad_handler --no-rate-limit",
        ));
        assert!(is_antigravity_helper_command_line(
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity --crashpad-handler",
        ));
        assert!(is_antigravity_helper_command_line(
            r#""C:\Program Files\Antigravity\chrome_crashpad_handler.exe" --no-rate-limit"#,
        ));
    }

    #[test]
    fn underscore_account_proxy_hostname_injects_electron_proxy_and_replaces_no_proxy() {
        assert_eq!(
            antigravity_chromium_proxy("http://corp_proxy:8080").as_deref(),
            Some("http://corp_proxy:8080")
        );
        let (switches, _) = antigravity_proxy_args(
            &["--no-proxy-server".into(), "workspace".into()],
            Some("http://corp_proxy:8080"),
            false,
            "",
            "",
        );
        assert_eq!(
            switches,
            [
                "workspace",
                "--proxy-server=http://corp_proxy:8080",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
            ]
        );
    }

    #[test]
    fn single_launch_proxy_snapshot_aligns_cli_and_env_pairs() {
        let plan = plan_antigravity_launch_proxy_from_snapshot(
            &[],
            None,
            true,
            "http://127.0.0.1:8888",
            "corp.internal",
            &[],
            "",
            "",
            false,
        );
        assert_eq!(
            plan.switches,
            [
                "--proxy-server=http://127.0.0.1:8888",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1];corp.internal;*.corp.internal;127.0.0.0/8;::1/128"
            ]
        );
        assert!(plan
            .env_pairs
            .iter()
            .any(|(k, v)| *k == "HTTP_PROXY" && v == "http://127.0.0.1:8888"));
        assert!(plan
            .env_pairs
            .iter()
            .any(|(k, v)| *k == "NO_PROXY" && v.contains("corp.internal")));
    }

    #[test]
    fn windows_diagnostic_logs_redact_proxy_bypass_list_values() {
        let secret = "private-bypass.corp.internal";
        let detail_line = format!(
            r#"1234|567|"C:\Apps\Antigravity.exe" --proxy-bypass-list=localhost;{secret} --user-data-dir=C:\A"#
        );
        let detail_logged = format_remaining_antigravity_pid_detail_for_log(&detail_line);
        assert!(!detail_logged.contains(secret), "{detail_logged}");
        assert!(
            detail_logged.contains("--proxy-bypass-list=<redacted>"),
            "{detail_logged}"
        );

        let trace_stdout = format!(
            r#"1234|"C:\Apps\Antigravity.exe" --proxy-bypass-list "{secret}" --reuse-window"#
        );
        let trace_logged = output_bytes_for_trace(trace_stdout.as_bytes());
        assert!(!trace_logged.contains(secret), "{trace_logged}");
        assert!(
            trace_logged.contains("--proxy-bypass-list <redacted>"),
            "{trace_logged}"
        );

        let quoted_inline = format!(
            r#""C:\Apps\Antigravity.exe" "--proxy-bypass-list=localhost;{secret}" /PROXY-BYPASS-LIST="{secret}""#
        );
        let redacted = redact_proxy_bypass_in_text(&quoted_inline);
        assert!(!redacted.contains(secret), "{redacted}");

        // Start-of-string hit (flag_start == 0) must not underflow.
        assert_eq!(
            redact_proxy_bypass_in_text(&format!("--proxy-bypass-list=localhost;{secret}")),
            "--proxy-bypass-list=<redacted>"
        );

        // Multi-byte UTF-8 unrelated flags must never panic on byte-offset checks.
        let utf8_line = r#"1234|567|"C:\Apps\Antigravity.exe" --user-data-dir=/项目目录 --中文中文中文"#;
        assert_eq!(redact_proxy_bypass_in_text(utf8_line), utf8_line);

        // Separately quoted switch name must redact the following value in both log paths.
        let quoted_switch = format!(
            r#"1234|567|Antigravity.exe "--proxy-bypass-list" "{secret}" --reuse-window"#
        );
        let detail_quoted = format_remaining_antigravity_pid_detail_for_log(&quoted_switch);
        assert!(!detail_quoted.contains(secret), "{detail_quoted}");
        assert!(
            detail_quoted.contains(r#""--proxy-bypass-list" <redacted>"#),
            "{detail_quoted}"
        );
        let trace_quoted = output_bytes_for_trace(quoted_switch.as_bytes());
        assert!(!trace_quoted.contains(secret), "{trace_quoted}");
        assert!(
            trace_quoted.contains(r#""--proxy-bypass-list" <redacted>"#),
            "{trace_quoted}"
        );

        // Windows adjacent quoted + unquoted segments belong to one argument and must
        // all be redacted together without leaking trailing unquoted hosts.
        for mixed in [
            format!(r#"Antigravity.exe --proxy-bypass-list="localhost";{secret} --reuse-window"#),
            format!(r#"Antigravity.exe "--proxy-bypass-list=localhost";{secret} --reuse-window"#),
            format!(r#"Antigravity.exe "--proxy-bypass-list"={secret} --reuse-window"#),
            format!(r#"Antigravity.exe "--proxy-bypass-list"="a b";{secret} --reuse-window"#),
            format!(r#"Antigravity.exe --proxy-bypass-list "localhost";{secret} --reuse-window"#),
            format!(r#"Antigravity.exe --proxy-bypass-list=localhost;"a b";{secret} --reuse-window"#),
        ] {
            let mixed_detail = format_remaining_antigravity_pid_detail_for_log(&mixed);
            assert!(!mixed_detail.contains(secret), "{mixed_detail}");
            assert!(mixed_detail.contains("--reuse-window"), "{mixed_detail}");
            let mixed_trace = output_bytes_for_trace(mixed.as_bytes());
            assert!(!mixed_trace.contains(secret), "{mixed_trace}");
            assert!(mixed_trace.contains("--reuse-window"), "{mixed_trace}");
        }
    }

    #[test]
    fn inherited_proxy_snapshot_produces_explicit_set_and_remove_overrides() {
        let inherited_proxies = [
            String::new(),
            String::new(),
            String::new(),
            "http://127.0.0.1:1111".to_string(),
            String::new(),
            String::new(),
        ];
        let plan = plan_antigravity_launch_proxy_from_snapshot(
            &[],
            None,
            false,
            "",
            "",
            &inherited_proxies,
            "",
            "env.example",
            false,
        );
        assert_eq!(plan.env_overrides.len(), 8);
        assert!(plan
            .env_overrides
            .iter()
            .any(|(k, v)| *k == "HTTPS_PROXY" && v.as_deref() == Some("http://127.0.0.1:1111")));
        assert!(plan
            .env_overrides
            .iter()
            .any(|(k, v)| *k == "HTTP_PROXY" && v.is_none()));
        assert!(plan
            .env_overrides
            .iter()
            .any(|(k, v)| *k == "NO_PROXY" && v.as_deref().is_some_and(|val| val.contains("env.example"))));
    }

    #[test]
    fn macos_open_env_routes_credentialed_no_proxy_to_direct_exec() {
        let safe_overrides = vec![
            ("HTTP_PROXY", Some("http://127.0.0.1:7890".to_string())),
            (
                "NO_PROXY",
                Some("localhost,127.0.0.1,[::1],*.corp.local,10.0.0.0/8".to_string()),
            ),
        ];
        assert!(!macos_proxy_env_requires_direct_exec(
            false,
            None,
            &safe_overrides
        ));

        for raw in [
            "http://user:pass@proxy.example",
            "user:pass@proxy.example",
            "corp.example?token=secret",
        ] {
            let dirty_upper = vec![("NO_PROXY", Some(raw.to_string()))];
            let dirty_lower = vec![("no_proxy", Some(raw.to_string()))];
            assert!(
                macos_proxy_env_requires_direct_exec(false, None, &dirty_upper),
                "expected direct exec for NO_PROXY={raw}"
            );
            assert!(
                macos_proxy_env_requires_direct_exec(false, None, &dirty_lower),
                "expected direct exec for no_proxy={raw}"
            );
        }
    }

    #[test]
    fn macos_ide_native_argv_refinement_preserves_spaced_profile_and_stops_at_separator() {
        let mut entries = vec![
            (101, Some("/tmp/Work".to_string())),
            (102, Some("/tmp/after".to_string())),
            (103, Some("/tmp/exited".to_string())),
        ];
        let ide_spaced = [
            "/Applications/Antigravity IDE.app/Contents/MacOS/Antigravity IDE",
            "--user-data-dir=/tmp/Work Profile",
            "--remote-debugging-port=9222",
        ]
        .map(std::ffi::OsString::from);
        let after_sep = [
            "/Applications/Antigravity IDE.app/Contents/MacOS/Antigravity IDE",
            "--user-data-dir",
            "--",
            "--user-data-dir=/tmp/after",
        ]
        .map(std::ffi::OsString::from);
        refine_macos_entries_with_argv(&mut entries, |pid| match pid {
            101 => Some(&ide_spaced),
            102 => Some(&after_sep),
            _ => None,
        });
        assert_eq!(
            entries,
            vec![(101, Some("/tmp/Work Profile".to_string())), (102, None)]
        );
    }

    #[test]
    fn disabling_global_proxy_before_env_restore_does_not_freeze_disabled_proxy() {
        const CHILD: &str = "COCKPIT_TEST_CONCURRENT_GLOBAL_PROXY_DISABLE";
        if let Some(result) = std::env::var_os(CHILD) {
            // Startup environment has no proxy; config::get_user_config() initializes
            // INHERITED_PROXY_ENV before any global proxy mutation.
            let initial = config::get_user_config();
            assert!(!initial.global_proxy_enabled);
            let enabled = config::UserConfig {
                global_proxy_enabled: true,
                global_proxy_url: "http://127.0.0.1:19888".into(),
                global_proxy_no_proxy: "internal.example".into(),
                ..Default::default()
            };
            config::save_user_config(&enabled).unwrap();
            assert_eq!(std::env::var("HTTP_PROXY").unwrap(), "http://127.0.0.1:19888");

            // Simulate the race window where user_config already has global_proxy_enabled=false
            // while process env still holds the old proxy before sync_global_proxy_env() runs.
            let disabled = config::UserConfig {
                global_proxy_enabled: false,
                global_proxy_url: "http://127.0.0.1:19888".into(),
                global_proxy_no_proxy: "internal.example".into(),
                ..Default::default()
            };
            let snapshot = snapshot_antigravity_proxy_config_from(
                &disabled,
                None,
                config::inherited_proxy_env_snapshot(),
            );
            let plan = plan_antigravity_launch_proxy_from_config_snapshot(&[], &snapshot, false);
            assert!(plan
                .env_overrides
                .iter()
                .all(|(_, value)| value.is_none()));
            assert!(plan.switches.is_empty());
            std::fs::write(result, "verified").unwrap();
            return;
        }

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let result = root.join("verified");
        let test = concat!(
            module_path!(),
            "::disabling_global_proxy_before_env_restore_does_not_freeze_disabled_proxy"
        );
        let (_, test) = test.split_once("::").unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.join("data"))
            .env(CHILD, &result)
            .args(["--exact", test])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(result).unwrap(), "verified");
    }

    #[test]
    fn unix_desktop_launch_emits_single_effective_user_data_dir_matching_composer() {
        let (profile_a, profile_b) = if cfg!(windows) {
            (r"C:\profiles\A", r"C:\profiles\B")
        } else {
            ("/profiles/A", "/profiles/B")
        };
        let extra = vec![
            format!("--user-data-dir={profile_b}"),
            "--remote-debugging-address=127.0.0.1".to_string(),
            "--remote-debugging-port=54321".to_string(),
        ];
        let (strip, effective_dir) =
            resolve_unix_desktop_launch_user_data_dir(profile_a, &extra);
        assert!(strip);
        assert_eq!(effective_dir, Some(profile_b));
        let snapshot = AntigravityProxyConfigSnapshot {
            account_url: None,
            account_is_cockpit_router: false,
            global_enabled: false,
            global_url: String::new(),
            global_no_proxy: String::new(),
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let plan = plan_antigravity_launch_proxy_from_config_snapshot(&extra, &snapshot, strip);
        let args = build_unix_antigravity_launch_args(
            effective_dir,
            true,
            plan.switches,
            plan.positional,
        );
        assert_eq!(
            args,
            vec![
                "--user-data-dir",
                profile_b,
                "--reuse-window",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=54321",
            ]
        );
        // Only one --user-data-dir is emitted so Composer's strict profile probe accepts it.
        assert_eq!(
            args.iter()
                .filter(|arg| *arg == "--user-data-dir" || arg.starts_with("--user-data-dir="))
                .count(),
            1
        );
        assert_eq!(
            effective_antigravity_user_data_dir(profile_a, &extra, false),
            Some(profile_b)
        );
    }

    #[test]
    fn linux_validation_rejects_expanded_proxy_bypass_arg_exceeding_max_arg_strlen() {
        // 4,000 hosts fit inside a single 128 KiB NO_PROXY env var (~88 KB),
        // but expanding each domain into host;*.host pushes --proxy-bypass-list past 128 KiB.
        let raw_no_proxy: String = (0..4000)
            .map(|i| format!("node{i:04}.example.test"))
            .collect::<Vec<_>>()
            .join(",");
        assert!(
            "NO_PROXY=".len() + raw_no_proxy.len() + 1 < LINUX_MAX_ARG_STRLEN_BYTES,
            "raw NO_PROXY env value must fit under Linux 128 KiB single-arg limit"
        );
        let snapshot = AntigravityProxyConfigSnapshot {
            account_url: None,
            account_is_cockpit_router: false,
            global_enabled: true,
            global_url: "http://127.0.0.1:7890".into(),
            global_no_proxy: raw_no_proxy,
            inherited_proxies: Default::default(),
            inherited_lower: String::new(),
            inherited_upper: String::new(),
        };
        let plan = plan_antigravity_launch_proxy_from_config_snapshot(&[], &snapshot, false);
        let args = build_unix_antigravity_launch_args(None, true, plan.switches, plan.positional);
        let err = ensure_linux_launch_within_limit_with_caps(
            Path::new("/opt/Antigravity/antigravity"),
            &args,
            &plan.env_overrides,
            None,
            4096,
            LINUX_MAX_ARG_STRLEN_BYTES,
            2 * 1024 * 1024,
        )
        .expect_err("expanded --proxy-bypass-list must be rejected before closing client");
        assert!(err.contains("--proxy-bypass-list"), "unexpected err: {err}");
        assert!(err.contains("NO_PROXY"), "unexpected err: {err}");

        // Verify macOS LaunchServices `open --env ... -n -a ... --args ...` accounts for the
        // extra `open` flags and rejects oversized NO_PROXY before closing running clients.
        let app_root = "/Applications/Antigravity.app";
        let open_args = build_macos_open_command_args(app_root, &args, &plan.env_overrides);
        assert!(open_args.iter().any(|arg| arg == "--env"));
        assert!(open_args.iter().any(|arg| arg == "--args"));
        let exact_open_bytes: usize = "open".len()
            + 1
            + std::mem::size_of::<usize>() * 3
            + open_args
                .iter()
                .map(|a| a.len() + 1 + std::mem::size_of::<usize>())
                .sum::<usize>();
        let macos_err = ensure_macos_launch_within_limit_with_cap(
            Path::new("/Applications/Antigravity.app/Contents/MacOS/Antigravity"),
            Some(app_root),
            false,
            &args,
            &plan.env_overrides,
            None,
            0,
            exact_open_bytes - 1,
        )
        .expect_err("oversized macOS open command must fail pre-close validation");
        assert!(macos_err.contains("ARG_MAX"), "unexpected err: {macos_err}");
        assert!(ensure_macos_launch_within_limit_with_cap(
            Path::new("/Applications/Antigravity.app/Contents/MacOS/Antigravity"),
            Some(app_root),
            false,
            &args,
            &plan.env_overrides,
            None,
            0,
            exact_open_bytes,
        )
        .is_ok());

        // Linux helper token check must stop at `--` so a literal `--type=renderer`
        // positional argument does not hide a real main IDE process from close.
        let linux_main_with_positional_helper = [
            "/opt/Antigravity IDE/antigravity-ide",
            "--remote-debugging-port=9222",
            "--",
            "--type=renderer",
        ]
        .map(String::from);
        assert!(!is_linux_chromium_helper_tokens(
            &linux_main_with_positional_helper
        ));
        let linux_real_helper = [
            "/opt/Antigravity IDE/antigravity-ide",
            "--type=renderer",
            "--",
            "file.txt",
        ]
        .map(String::from);
        assert!(is_linux_chromium_helper_tokens(&linux_real_helper));
    }

    #[test]
    fn cockpit_router_account_proxy_uses_socks5_for_electron_and_http_for_env() {
        let cfg = config::UserConfig::default();
        let router_snapshot = snapshot_antigravity_proxy_config_from_with_router(
            &cfg,
            Some("http://127.0.0.1:45123"),
            &[],
            |port| port == 45123,
        );
        let router_plan =
            plan_antigravity_launch_proxy_from_config_snapshot(&[], &router_snapshot, false);
        assert!(router_plan
            .switches
            .contains(&"--proxy-server=socks5://127.0.0.1:45123".to_string()));
        assert!(router_plan
            .env_overrides
            .iter()
            .any(|(k, v)| *k == "HTTP_PROXY" && v.as_deref() == Some("http://127.0.0.1:45123")));
        assert!(router_plan
            .env_overrides
            .iter()
            .any(|(k, v)| *k == "HTTPS_PROXY" && v.as_deref() == Some("http://127.0.0.1:45123")));

        // An external user HTTP proxy on localhost (not owned by Cockpit's router) keeps http://.
        let external_snapshot = snapshot_antigravity_proxy_config_from_with_router(
            &cfg,
            Some("http://127.0.0.1:7890"),
            &[],
            |port| port == 45123,
        );
        let external_plan =
            plan_antigravity_launch_proxy_from_config_snapshot(&[], &external_snapshot, false);
        assert!(external_plan
            .switches
            .contains(&"--proxy-server=http://127.0.0.1:7890".to_string()));
    }

    #[test]
    fn windows_command_line_profile_extraction_stops_at_separator_and_keeps_two_profiles_isolated() {
        let default_with_positional =
            r#""C:\Program Files\Antigravity\Antigravity.exe" -- --user-data-dir=C:\profiles\B"#;
        let real_profile_b =
            r#""C:\Program Files\Antigravity\Antigravity.exe" --user-data-dir=C:\profiles\B"#;
        let entries = vec![
            (
                1001,
                extract_antigravity_user_data_dir_from_command_line(default_with_positional),
            ),
            (
                1002,
                extract_antigravity_user_data_dir_from_command_line(real_profile_b),
            ),
        ];
        assert_eq!(entries[0].1, None);
        assert_eq!(entries[1].1.as_deref(), Some(r"C:\profiles\B"));

        let target_b = normalize_profile_key_exact(r"C:\profiles\B").unwrap();
        let matched = collect_matching_antigravity_pids_exact(&entries, &target_b, false);
        assert_eq!(matched, vec![1002]);

        // Windows Chromium slash/single-dash/case-insensitive switches work for Antigravity
        // while keeping the shared Codex extractor's original first-match contract untouched.
        let dual_dir_cmd =
            r#""C:\Program Files\App\app.exe" --user-data-dir=C:\first --user-data-dir=C:\second"#;
        assert_eq!(
            extract_user_data_dir_from_command_line(dual_dir_cmd).as_deref(),
            Some(r"C:\first")
        );
        assert_eq!(
            extract_antigravity_user_data_dir_from_command_line(dual_dir_cmd).as_deref(),
            Some(r"C:\second")
        );
        if cfg!(windows) {
            let slash_cmd =
                r#""C:\Program Files\Antigravity\Antigravity.exe" /user-data-dir=C:\profiles\B"#;
            let single_dash_cmd =
                r#""C:\Program Files\Antigravity\Antigravity.exe" -USER-DATA-DIR "C:\profiles\B""#;
            assert_eq!(
                extract_antigravity_user_data_dir_from_command_line(slash_cmd).as_deref(),
                Some(r"C:\profiles\B")
            );
            assert_eq!(
                extract_antigravity_user_data_dir_from_command_line(single_dash_cmd).as_deref(),
                Some(r"C:\profiles\B")
            );
        }

        // Exact profile matching keeps trailing-space POSIX profiles isolated during close.
        let exact_entries = vec![
            (201, Some("/tmp/profile".to_string())),
            (202, Some("/tmp/profile ".to_string())),
        ];
        if !cfg!(windows) {
            let spaced_target = normalize_profile_key_exact("/tmp/profile ").unwrap();
            let clean_target = normalize_profile_key_exact("/tmp/profile").unwrap();
            assert_ne!(spaced_target, clean_target);
            let spaced_set = HashSet::from([spaced_target.clone()]);
            assert_eq!(
                select_antigravity_main_pids_by_target_dirs_exact(&exact_entries, &spaced_set, None),
                vec![202]
            );
            assert_eq!(
                collect_matching_antigravity_pids_exact(&exact_entries, &clean_target, false),
                vec![201]
            );
        }
    }

    #[test]
    fn windows_desktop_probe_supports_electron_exe_and_rejects_helpers() {
        assert_eq!(
            windows_antigravity_legacy_process_name_for_expected_exe(
                r"C:\Apps\Antigravity\Electron.exe"
            ),
            "Electron.exe"
        );
        assert_eq!(
            windows_antigravity_legacy_process_name_for_expected_exe(
                r"C:\Apps\Antigravity\AntigravityDesktop.exe"
            ),
            "AntigravityDesktop.exe"
        );
        assert_eq!(
            windows_antigravity_legacy_process_name_for_expected_exe(
                r"C:\Program Files\Antigravity\Antigravity.exe"
            ),
            "Antigravity.exe"
        );
        assert_eq!(
            parse_windows_antigravity_legacy_probe_line(
                r#"4210|"C:\Apps\Antigravity\Electron.exe" --user-data-dir=C:\profiles\work"#,
                "Electron.exe",
            ),
            Some((4210, Some(r"C:\profiles\work".to_string())))
        );
        assert_eq!(
            parse_windows_antigravity_legacy_probe_line(
                r#"4213|"C:\Program Files\Antigravity\Antigravity" --user-data-dir=C:\profiles\noext"#,
                "Antigravity.exe",
            ),
            Some((4213, Some(r"C:\profiles\noext".to_string())))
        );
        assert_eq!(
            parse_windows_antigravity_legacy_probe_line(
                r#"4211|"C:\Apps\Antigravity\Electron.exe" --type=renderer --user-data-dir=C:\profiles\work"#,
                "Electron.exe",
            ),
            None
        );
        assert_eq!(
            parse_windows_antigravity_legacy_probe_line(
                r#"4212|"C:\Program Files\Antigravity IDE\Antigravity IDE.exe" --user-data-dir=C:\profiles\ide"#,
                "Antigravity.exe",
            ),
            None
        );
    }

    #[test]
    fn unix_single_dash_user_data_dir_isolates_custom_profile_from_default_close() {
        let macos_argv = [
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity",
            "-user-data-dir=/profiles/isolated",
            "--remote-debugging-port=9222",
        ]
        .map(std::ffi::OsString::from);
        assert_eq!(
            macos_profiles_from_argv(&macos_argv).last(),
            Some("/profiles/isolated")
        );
        let macos_split_argv = [
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity",
            "-user-data-dir",
            "/profiles/isolated-split",
        ]
        .map(std::ffi::OsString::from);
        assert_eq!(
            macos_profiles_from_argv(&macos_split_argv).last(),
            Some("/profiles/isolated-split")
        );

        let linux_tokens = [
            "/opt/antigravity/antigravity",
            "-user-data-dir=/profiles/isolated",
        ]
        .map(String::from);
        assert_eq!(
            extract_user_data_dir_from_tokens(&linux_tokens).as_deref(),
            Some("/profiles/isolated")
        );
        let linux_split_tokens = [
            "/opt/antigravity/antigravity",
            "-user-data-dir",
            "/profiles/isolated-split",
        ]
        .map(String::from);
        assert_eq!(
            extract_user_data_dir_from_tokens(&linux_split_tokens).as_deref(),
            Some("/profiles/isolated-split")
        );

        // When default instance is closed/resolved, a custom profile launched with
        // single-dash `-user-data-dir` must NOT collapse to `None` and be treated as default.
        let default_key = normalize_profile_key_exact("/profiles/default").unwrap();
        let entries = vec![
            (301, None),
            (302, extract_user_data_dir_from_tokens(&linux_tokens)),
        ];
        assert_eq!(
            collect_matching_antigravity_pids_exact(&entries, &default_key, true),
            vec![301]
        );
    }
}

fn account_proxy_env_pairs(proxy_url: &str) -> Vec<(&'static str, String)> {
    let proxy_url = proxy_url.trim();
    if proxy_url.is_empty() {
        return Vec::new();
    }

    let mut pairs = vec![
        ("http_proxy", proxy_url.to_string()),
        ("https_proxy", proxy_url.to_string()),
        ("HTTP_PROXY", proxy_url.to_string()),
        ("HTTPS_PROXY", proxy_url.to_string()),
        ("all_proxy", proxy_url.to_string()),
        ("ALL_PROXY", proxy_url.to_string()),
    ];
    let no_proxy = crate::modules::codex_protocol::merge_local_no_proxy("");
    if !no_proxy.is_empty() {
        pairs.push(("no_proxy", no_proxy.clone()));
        pairs.push(("NO_PROXY", no_proxy));
    }
    pairs
}

pub fn apply_effective_proxy_env_to_command(cmd: &mut Command, launch_proxy: &CodexLaunchProxy) {
    if matches!(launch_proxy, CodexLaunchProxy::ClientDefaults) { return; }
    let pairs = match launch_proxy {
        CodexLaunchProxy::Inherit => {
            let direct_hosts = config::get_codex_proxy_direct_hosts();
            proxy_env_with_direct_hosts(
                managed_proxy_env_pairs_for_launch(!direct_hosts.is_empty()),
                &direct_hosts,
            )
        }
        _ => launch_proxy.env_overrides(),
    };
    log_managed_proxy_injection("account-env", cmd, &pairs);
    for (key, value) in pairs {
        cmd.env(key, value);
    }
}

#[cfg(test)]
mod account_egress_proxy_tests {
    use super::*;

    #[test]
    fn antigravity_launch_proxy_pairs_prefer_account_egress_and_fall_back_to_global() {
        let pairs = antigravity_launch_proxy_pairs(Some(" socks5://127.0.0.1:19009 "));
        for key in ["http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
            assert!(pairs.iter().any(|(name, value)| *name == key && value == "socks5://127.0.0.1:19009"));
        }
        for key in ["no_proxy", "NO_PROXY"] {
            let value = &pairs.iter().find(|(name, _)| *name == key).expect("no_proxy injected").1;
            assert!(value.contains("localhost") && value.contains("127.0.0.1"));
        }
        // 空值回落全局代理：与受管注入取同一数据源，结果一致。
        assert_eq!(
            antigravity_launch_proxy_pairs(None).len(),
            managed_proxy_env_pairs().len()
        );
        assert_eq!(
            antigravity_launch_proxy_pairs(Some("   ")).len(),
            antigravity_launch_proxy_pairs(None).len()
        );
    }

    #[test]
    fn proxy_env_preserves_local_gateway_bypass() {
        assert!(account_proxy_env_pairs("  ").is_empty());
        let pairs = account_proxy_env_pairs(" socks5://127.0.0.1:1080 ");
        for key in [
            "http_proxy",
            "https_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ] {
            assert!(pairs
                .iter()
                .any(|(name, value)| *name == key && value == "socks5://127.0.0.1:1080"));
        }
        for key in ["no_proxy", "NO_PROXY"] {
            let value = &pairs.iter().find(|(name, _)| *name == key).unwrap().1;
            assert!(value.contains("localhost"));
            assert!(value.contains("127.0.0.1"));
        }
    }

    #[test]
    fn global_proxy_launch_args_respect_enabled_state_and_protocol() {
        for (enabled, proxy) in [
            (false, "http://127.0.0.1:7897"),
            (true, "  "),
            (true, "http://user:secret@127.0.0.1:7897"),
        ] {
            let mut args = vec!["--other".to_string()];
            append_global_electron_proxy_args_from_config(&mut args, enabled, proxy, &[]);
            assert_eq!(args, vec!["--other"]);
        }
        for (proxy, expected) in [
            ("http://127.0.0.1:7897", "http://127.0.0.1:7897"),
            ("socks5h://127.0.0.1:7897", "socks5://127.0.0.1:7897"),
        ] {
            let mut args = vec!["--other".to_string()];
            append_global_electron_proxy_args_from_config(&mut args, true, proxy, &[]);
            assert_eq!(
                args,
                vec![
                    "--other".to_string(),
                    format!("--proxy-server={expected}"),
                    "--proxy-bypass-list=localhost;127.0.0.1;[::1]".to_string()
                ]
            );
        }
    }

    #[test]
    fn bound_account_proxy_cannot_be_bypassed_by_extra_arguments() {
        let mut args = [
            "--proxy-server=http://127.0.0.1:8080",
            "--proxy-bypass-list=*",
            "--no-proxy-server",
            "--proxy-pac-url",
            "http://pac.invalid",
            "--other",
        ]
        .map(str::to_string)
        .to_vec();
        append_electron_proxy_args(&mut args, "socks5://127.0.0.1:1080");
        assert_eq!(
            args,
            vec![
                "--other",
                "--proxy-server=socks5://127.0.0.1:1080",
                "--proxy-bypass-list=localhost;127.0.0.1;[::1]"
            ]
        );
        let mut args = Vec::new();
        append_electron_proxy_args(&mut args, "socks5h://127.0.0.1:1080");
        assert_eq!(args[0], "--proxy-server=socks5://127.0.0.1:1080");
        assert!(args[1].contains("127.0.0.1"));
    }
}

pub fn append_global_electron_proxy_args(args: &mut Vec<String>) {
    let config = config::get_user_config();
    append_global_electron_proxy_args_from_config(
        args,
        config.global_proxy_enabled,
        &config.global_proxy_url,
        &config.codex_proxy_direct_hosts,
    );
}

fn append_global_electron_proxy_args_from_config(
    args: &mut Vec<String>,
    enabled: bool,
    proxy_url: &str,
    direct_hosts: &[String],
) {
    if !enabled || proxy_url.trim().is_empty() {
        return;
    }
    // Chromium does not support credentials in --proxy-server. Keep the existing
    // environment-only behavior for those URLs instead of exposing credentials.
    if let Ok(url) = url::Url::parse(proxy_url.trim()) {
        if !url.username().is_empty() || url.password().is_some() {
            return;
        }
    }
    append_electron_proxy_args_with_direct_hosts(args, proxy_url, direct_hosts);
}

#[cfg(test)]
pub fn append_electron_proxy_args(args: &mut Vec<String>, proxy_url: &str) {
    append_electron_proxy_args_with_direct_hosts(args, proxy_url, &[]);
}

fn append_electron_proxy_args_with_direct_hosts(
    args: &mut Vec<String>,
    proxy_url: &str,
    direct_hosts: &[String],
) {
    let proxy_url = proxy_url.trim();
    if proxy_url.is_empty() {
        return;
    }
    let extra_direct_hosts = super::codex_proxy_direct_hosts::extract_from_electron_args(args);
    let merged_direct_hosts =
        super::codex_proxy_direct_hosts::merge_rules(direct_hosts, &extra_direct_hosts);
    clear_electron_proxy_args(args);
    let chromium_proxy_url = proxy_url.replace("socks5h://", "socks5://");
    args.push(format!("--proxy-server={chromium_proxy_url}"));
    args.push(format!(
        "--proxy-bypass-list={}",
        super::codex_proxy_direct_hosts::chromium_rules(&merged_direct_hosts)
    ));
}

fn clear_electron_proxy_args(args: &mut Vec<String>) {
    let mut cleaned = Vec::with_capacity(args.len());
    let mut iter = args.drain(..).peekable();
    while let Some(arg) = iter.next() {
        let name = arg.trim_start().split('=').next().unwrap_or("");
        if [
            "--proxy-server",
            "--proxy-pac-url",
            "--proxy-bypass-list",
            "--no-proxy-server",
            "--proxy-auto-detect",
        ]
        .contains(&name)
        {
            if !arg.contains('=')
                && ["--proxy-server", "--proxy-pac-url", "--proxy-bypass-list"].contains(&name)
                && iter.peek().is_some_and(|next| !next.starts_with('-'))
            {
                iter.next();
            }
            continue;
        }
        cleaned.push(arg);
    }
    drop(iter);
    *args = cleaned;
}

#[cfg(target_os = "macos")]
pub fn append_managed_proxy_env_to_open_args(cmd: &mut Command) {
    let pairs = managed_proxy_env_pairs();
    if pairs.is_empty() {
        return;
    }
    log_managed_proxy_injection("open-arg", cmd, &pairs);
    for (key, value) in pairs {
        cmd.arg("--env").arg(format!("{}={}", key, value));
    }
}

#[cfg(target_os = "macos")]
pub fn append_effective_proxy_env_to_open_args(cmd: &mut Command, launch_proxy: &CodexLaunchProxy) {
    let pairs = match launch_proxy {
        CodexLaunchProxy::Inherit => proxy_env_with_direct_hosts(
            managed_proxy_env_pairs_for_launch(true),
            &config::get_codex_proxy_direct_hosts(),
        ),
        _ => launch_proxy.env_overrides(),
    };
    log_managed_proxy_injection("account-open-arg", cmd, &pairs);
    for (key, value) in pairs {
        cmd.arg("--env").arg(format!("{}={}", key, value));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn append_managed_proxy_env_to_open_args(_cmd: &mut Command) {}

#[cfg(not(target_os = "macos"))]
pub fn append_effective_proxy_env_to_open_args(
    _cmd: &mut Command,
    _launch_proxy: &CodexLaunchProxy,
) {
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn spawn_detached_unix(cmd: &mut Command) -> Result<u32, String> {
    use std::os::unix::process::CommandExt;
    if should_detach_child() {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    spawn_command_with_trace(cmd)
        .map(background_child_pid)
        .map_err(|e| format!("启动失败: {}", e))
}

pub(crate) fn background_child_pid(child: Child) -> u32 {
    let pid = child.id();
    // Unix keeps an exited child in the process table until its parent waits.
    #[cfg(unix)]
    if let Err(error) = std::thread::Builder::new()
        .name("cockpit-child-wait".into())
        .spawn(move || {
            let mut child = child;
            if let Err(error) = child.wait() {
                crate::modules::logger::log_warn(&format!(
                    "[Process] 回收已启动的子进程失败 pid={pid}: {error}"
                ));
            }
        })
    {
        crate::modules::logger::log_warn(&format!(
            "[Process] 无法启动子进程回收线程 pid={pid}: {error}"
        ));
    }
    pid
}

/// Strip Windows extended-length path prefixes (`\\?\` / `\\?\UNC\`) for user-facing paths.
///
/// These prefixes are a Win32 technical form (long path / verbatim path). They should not be
/// shown in settings UI or stored as the primary user-facing app path.
pub fn normalize_windows_user_facing_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return String::new();
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with(r"\\?\unc\") {
        let rest: String = trimmed.chars().skip(r"\\?\UNC\".chars().count()).collect();
        format!(r"\\{rest}")
    } else if lower.starts_with(r"\\?\") {
        trimmed.chars().skip(r"\\?\".chars().count()).collect()
    } else {
        trimmed.to_string()
    }
}

fn normalize_custom_path(value: Option<&str>) -> Option<String> {
    let normalized = normalize_windows_user_facing_path(value.unwrap_or(""));
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

const APP_PATH_NOT_FOUND_PREFIX: &str = "APP_PATH_NOT_FOUND:";

fn app_path_missing_error(app: &str) -> String {
    format!("{}{}", APP_PATH_NOT_FOUND_PREFIX, app)
}

#[cfg(target_os = "macos")]
fn normalize_macos_app_root(path: &Path) -> Option<String> {
    let path_str = path.to_string_lossy();
    if let Some(app_idx) = path_str.find(".app") {
        return Some(path_str[..app_idx + 4].to_string());
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_macos_exec_path(path_str: &str, binary_name: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if let Some(app_root) = normalize_macos_app_root(&path) {
        let exec_path = std::path::PathBuf::from(&app_root)
            .join("Contents")
            .join("MacOS")
            .join(binary_name);
        if exec_path.exists() {
            return Some(exec_path);
        }
    }
    if path.exists() {
        return Some(path);
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn resolve_macos_exec_path(path_str: &str, _binary_name: &str) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path_str);
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

fn app_path_matches_snapshot(current: &str, expected: &str) -> bool {
    current.trim() == expected.trim()
}

fn update_app_path_in_config(app: &str, path: &Path, expected_current: &str) {
    let normalized = {
        #[cfg(target_os = "macos")]
        {
            normalize_macos_app_root(path)
                .unwrap_or_else(|| normalize_windows_user_facing_path(&path.to_string_lossy()))
        }
        #[cfg(not(target_os = "macos"))]
        {
            normalize_windows_user_facing_path(&path.to_string_lossy())
        }
    };
    let _ = config::patch_user_config(|current| {
        let configured_path = match app {
            "antigravity" => &mut current.antigravity_app_path,
            "antigravity_legacy" => &mut current.antigravity_legacy_app_path,
            "codex" => &mut current.codex_app_path,
            "zed" => &mut current.zed_app_path,
            "vscode" => &mut current.vscode_app_path,
            "opencode" => &mut current.opencode_app_path,
            "codebuddy" => &mut current.codebuddy_app_path,
            "codebuddy_cn" => &mut current.codebuddy_cn_app_path,
            "qoder" => &mut current.qoder_app_path,
            "qoder_cn" => &mut current.qoder_cn_app_path,
            "zcode" => &mut current.zcode_app_path,
            "t3code" => &mut current.t3code_app_path,
            "trae" => &mut current.trae_app_path,
            "trae_solo" => &mut current.trae_solo_app_path,
            "trae_cn" => &mut current.trae_cn_app_path,
            "trae_solo_cn" => &mut current.trae_solo_cn_app_path,
            "workbuddy" => &mut current.workbuddy_app_path,
            "minimaxcode" | "minimax_code" => &mut current.minimax_code_app_path,
            _ => return Ok(()),
        };
        if app_path_matches_snapshot(configured_path, expected_current)
            && *configured_path != normalized
        {
            *configured_path = normalized;
        }
        Ok(())
    });
}

#[cfg(all(test, target_os = "windows"))]
mod windows_launch_candidate_tests {
    use super::*;

    fn qoder_cn_signature() -> WindowsAppLaunchSignature {
        windows_app_launch_signature("qoder_cn").expect("qoder_cn signature")
    }

    #[test]
    fn qoder_cn_cli_runtime_helper_is_not_a_launch_candidate() {
        let signature = qoder_cn_signature();
        let helper = std::path::Path::new(
            r"C:\Users\coder\.qoder-cn\.bin\umid-win32-x64-48d1294f147c9d89\runtime-info.exe",
        );
        assert!(!running_app_candidate_matches("qoder_cn", helper, signature));
    }

    #[test]
    fn qoder_cn_versioned_desktop_exe_is_a_launch_candidate() {
        let signature = qoder_cn_signature();
        let desktop = std::path::Path::new(
            r"C:\Users\coder\AppData\Local\Programs\Qoder CN\.qoder-versions\0.5.12\Qoder CN.exe",
        );
        assert!(running_app_candidate_matches("qoder_cn", desktop, signature));
    }
}
