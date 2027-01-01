use crate::models::remote_environment::{
    RemoteConnectionTestResult, RemoteEnvironment, RemoteSshAuth, RemoteSshConnection,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

const CONNECTION_TIMEOUT_SECS: u64 = 12;
const TEST_TIMEOUT_SECS: u64 = 20;
pub(crate) const REMOTE_CMD_TIMEOUT_SECS: u64 = 45;

pub(crate) struct RemoteFileUpload {
    pub path: String,
    pub content: String,
    pub mode: u32,
}

pub(crate) fn sanitize_error(error: impl ToString) -> String {
    let mut value = error.to_string();
    for marker in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "experimental_bearer_token",
        "access_token",
        "refresh_token",
        "id_token",
        "accessToken",
        "refreshToken",
    ] {
        value = redact_secret_values(&value, marker);
    }
    value
}

fn redact_secret_values(value: &str, marker: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut remaining = value;
    while let Some(index) = remaining.find(marker) {
        let (before, matched_and_after) = remaining.split_at(index);
        output.push_str(before);
        output.push_str(marker);

        let after_marker = &matched_and_after[marker.len()..];
        let Some((delimiter_end, quote)) = secret_value_start(after_marker) else {
            remaining = after_marker;
            continue;
        };
        output.push_str(&after_marker[..delimiter_end]);

        let value_start = delimiter_end;
        let value_end = secret_value_end(&after_marker[value_start..], quote);
        output.push_str("[redacted]");
        remaining = &after_marker[value_start + value_end..];
    }
    output.push_str(remaining);
    output
}

fn secret_value_start(value: &str) -> Option<(usize, Option<char>)> {
    let mut chars = value.char_indices().peekable();
    let mut end = 0;
    while let Some((index, ch)) = chars.peek().copied() {
        if ch.is_whitespace() || ch == '"' || ch == '\'' {
            end = index + ch.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    let (_, delimiter) = chars.next()?;
    if delimiter != '=' && delimiter != ':' {
        return None;
    }
    end += delimiter.len_utf8();
    while let Some((index, ch)) = chars.peek().copied() {
        if ch.is_whitespace() {
            end = index + ch.len_utf8();
            chars.next();
        } else {
            break;
        }
    }
    if let Some((index, quote @ ('"' | '\''))) = chars.peek().copied() {
        return Some((index + quote.len_utf8(), Some(quote)));
    }
    Some((end, None))
}

fn secret_value_end(value: &str, quote: Option<char>) -> usize {
    match quote {
        Some(quote) => value.find(quote).unwrap_or(value.len()),
        None => value
            .find(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';' || ch == '}')
            .unwrap_or(value.len()),
    }
}

pub(crate) fn sha256_hex(content: &[u8]) -> String {
    let digest = Sha256::digest(content);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    hex
}

pub(crate) fn build_ssh_args(connection: &RemoteSshConnection, connect_timeout_secs: u64) -> Vec<String> {
    let connect_timeout = connect_timeout_secs.clamp(3, 30);
    let mut args = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "NumberOfPasswordPrompts=0".to_string(),
        "-o".to_string(),
        format!("ConnectTimeout={connect_timeout}"),
        "-o".to_string(),
        "ServerAliveInterval=5".to_string(),
        "-o".to_string(),
        "ServerAliveCountMax=2".to_string(),
        "-o".to_string(),
        "ClearAllForwardings=yes".to_string(),
    ];

    match connection {
        RemoteSshConnection::SshConfigHost {
            host_alias,
            config_file,
        } => {
            if let Some(path) = config_file.as_deref().filter(|p| !p.trim().is_empty()) {
                args.push("-F".to_string());
                args.push(path.to_string());
            }
            args.push("--".to_string());
            args.push(host_alias.clone());
        }
        RemoteSshConnection::Direct {
            host,
            port,
            username,
            auth,
        } => {
            args.push("-p".to_string());
            args.push(port.to_string());
            if let RemoteSshAuth::PrivateKeyFile { path } = auth {
                args.push("-o".to_string());
                args.push("IdentitiesOnly=yes".to_string());
                args.push("-i".to_string());
                args.push(path.clone());
            }
            args.push("--".to_string());
            args.push(format!("{username}@{host}"));
        }
    }

    args
}

async fn run_command_output(
    mut command: Command,
    duration: Duration,
    stdin_payload: Option<String>,
) -> Result<Output, String> {
    command
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_payload.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }

    timeout(duration, async {
        let mut child = command
            .spawn()
            .map_err(|e| format!("ssh_binary_missing: {e}"))?;
        if let Some(payload) = stdin_payload {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| "ssh_connection_failed: stdin unavailable".to_string())?;
            stdin
                .write_all(payload.as_bytes())
                .await
                .map_err(|e| format!("ssh_connection_failed: {e}"))?;
            drop(stdin);
        }
        child
            .wait_with_output()
            .await
            .map_err(|e| format!("ssh_connection_failed: {e}"))
    })
    .await
    .map_err(|_| "ssh_connection_failed: SSH command timed out".to_string())?
}

pub(crate) async fn run_ssh(
    env: &RemoteEnvironment,
    timeout_secs: u64,
    remote_args: &[&str],
    stdin_payload: Option<String>,
) -> Result<String, String> {
    let mut command = Command::new("ssh");
    command.args(build_ssh_args(
        &env.connection,
        timeout_secs.min(CONNECTION_TIMEOUT_SECS),
    ));
    command.args(remote_args);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x0800_0000);

    let output = run_command_output(command, Duration::from_secs(timeout_secs), stdin_payload).await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let category = if stderr.to_ascii_lowercase().contains("permission denied") {
            "ssh_auth_failed"
        } else {
            "ssh_connection_failed"
        };
        return Err(format!(
            "{category}: {}",
            sanitize_error(if stderr.is_empty() {
                format!("exit status {}", output.status)
            } else {
                stderr
            })
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

// A Windows OpenSSH login can be healthy while the POSIX agent helpers
// cannot run. Probe only that case, never retry an SSH/authentication failure.
fn missing_remote_sh(error: &str) -> bool {
    let Some(stderr) = error.strip_prefix("ssh_connection_failed: ") else { return false };
    let lower = stderr.trim().to_ascii_lowercase();
    lower.starts_with("'sh' ") || lower.starts_with("\"sh\" ")
        || (lower.starts_with("sh :") && lower.contains("commandnotfoundexception"))
}

fn windows_shell_result(output: &str) -> Option<RemoteConnectionTestResult> {
    let version = output.lines().map(str::trim).find(|line| {
        line.starts_with("Microsoft Windows [") && line.ends_with(']')
            && line.contains(|c: char| c.is_ascii_digit())
    })?;
    Some(RemoteConnectionTestResult {
        ok: true,
        hostname: None,
        os: Some("Windows".to_string()),
        arch: None,
        message: version.to_string(),
    })
}

pub(crate) async fn test_connection(
    env: &RemoteEnvironment,
) -> Result<RemoteConnectionTestResult, String> {
    let script = r#"set -eu
printf 'OK\t%s\t%s\t%s\n' "$(hostname 2>/dev/null || echo unknown)" "$(uname -s 2>/dev/null || echo unknown)" "$(uname -m 2>/dev/null || echo unknown)"
"#;
    let output = match run_ssh(env, TEST_TIMEOUT_SECS, &["sh", "-s"], Some(script.to_string())).await {
        Ok(output) => output,
        Err(error) if missing_remote_sh(&error) => {
            let version = run_ssh(env, CONNECTION_TIMEOUT_SECS, &["cmd.exe", "/d", "/c", "ver"], None).await?;
            return windows_shell_result(&version).ok_or(error);
        }
        Err(error) => return Err(error),
    };
    let line = output
        .lines()
        .find(|line| line.starts_with("OK\t"))
        .ok_or_else(|| "ssh_connection_failed: unexpected test output".to_string())?;
    let parts: Vec<&str> = line.split('\t').collect();
    let hostname = parts.get(1).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let os = parts.get(2).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let arch = parts.get(3).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let summary = format!(
        "{} ({} {})",
        hostname.as_deref().unwrap_or("remote"),
        os.as_deref().unwrap_or("unknown"),
        arch.as_deref().unwrap_or("")
    )
    .trim()
    .to_string();
    Ok(RemoteConnectionTestResult {
        ok: true,
        hostname,
        os,
        arch,
        message: summary,
    })
}

/// Batch read remote files (supports `~` expansion) returning map of logical key -> Option<content>.
pub(crate) async fn read_remote_files(
    env: &RemoteEnvironment,
    files: &[(&str, &str)],
) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut spec = String::new();
    for (key, path) in files {
        spec.push_str(&format!("{key}\t{}\n", STANDARD.encode(path.as_bytes())));
    }

    let script = format!(
        r#"set -eu
decode_b64() {{
  if printf '%s' "$1" | base64 -d 2>/dev/null; then
    return 0
  fi
  printf '%s' "$1" | base64 -D
}}
encode_b64() {{
  base64 < "$1" | tr -d '\r\n'
}}
expand_tilde() {{
  case "$1" in
    "~") printf '%s' "$HOME" ;;
    "~/"*) printf '%s' "$HOME/${{1#\~/}}" ;;
    *) printf '%s' "$1" ;;
  esac
}}
while IFS='	' read -r key path_b64; do
  [ -n "$key" ] || continue
  raw_path="$(decode_b64 "$path_b64")"
  target="$(expand_tilde "$raw_path")"
  if [ -f "$target" ]; then
    printf 'FILE\t%s\t%s\n' "$key" "$(encode_b64 "$target")"
  else
    printf 'MISSING\t%s\n' "$key"
  fi
done <<'__COCKPIT_REMOTE_READ__'
{spec}__COCKPIT_REMOTE_READ__
"#
    );

    let output = run_ssh(env, REMOTE_CMD_TIMEOUT_SECS, &["sh", "-s"], Some(script))
        .await
        .map_err(|e| format!("ssh_remote_read_failed: {}", sanitize_error(e)))?;

    let mut result = BTreeMap::new();
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("FILE\t") {
            if let Some((key, b64)) = rest.split_once('\t') {
                let bytes = STANDARD
                    .decode(b64.trim())
                    .map_err(|e| format!("ssh_remote_read_failed: invalid base64 for {key}: {e}"))?;
                let text = String::from_utf8(bytes)
                    .map_err(|e| format!("ssh_remote_read_failed: non-utf8 content for {key}: {e}"))?;
                result.insert(key.to_string(), Some(text));
            }
        } else if let Some(key) = line.strip_prefix("MISSING\t") {
            result.insert(key.trim().to_string(), None);
        }
    }
    Ok(result)
}

/// Stage every file before replacing any target. Roll back failed commits on the remote host.
pub(crate) async fn write_remote_files_atomic(
    env: &RemoteEnvironment,
    uploads: &[RemoteFileUpload],
) -> Result<(), String> {
    if uploads.is_empty() {
        return Ok(());
    }
    let (script, expected_hashes) = build_upload_script(uploads);
    let output = run_ssh(env, REMOTE_CMD_TIMEOUT_SECS, &["sh", "-s"], Some(script))
        .await
        .map_err(|e| format!("ssh_remote_write_failed: {}", sanitize_error(e)))?;

    for (idx, path, hash) in expected_hashes {
        let marker = format!("VERIFIED\t{idx}\t{hash}");
        if !output.lines().any(|line| line.trim() == marker) {
            return Err(format!(
                "ssh_remote_verify_failed: missing verification for {path}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn normalize_remote_script_newlines(script: &str) -> String {
    script.replace("\r\n", "\n").replace('\r', "\n")
}

fn build_upload_script(uploads: &[RemoteFileUpload]) -> (String, Vec<(usize, String, String)>) {
    let mut spec = String::new();
    let mut expected_hashes = Vec::with_capacity(uploads.len());
    for (idx, file) in uploads.iter().enumerate() {
        let hash = sha256_hex(file.content.as_bytes());
        expected_hashes.push((idx, file.path.clone(), hash.clone()));
        spec.push_str(&format!(
            "{idx}\t{:o}\t{hash}\t{}\t{}\n",
            file.mode,
            STANDARD.encode(file.path.as_bytes()),
            STANDARD.encode(file.content.as_bytes()),
        ));
    }

    let script = normalize_remote_script_newlines(include_str!("write_files.sh"))
        .replace("__UPLOAD_ROWS__", &spec);

    (script, expected_hashes)
}

#[cfg(all(test, unix))]
#[path = "upload_tests.rs"]
mod upload_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_connection_test_distinguishes_the_remote_shell_from_authentication() {
        assert!(missing_remote_sh("ssh_connection_failed: 'sh' is not recognized as an internal or external command"));
        assert!(missing_remote_sh("ssh_connection_failed: 'sh' 不是内部或外部命令"));
        assert!(missing_remote_sh("ssh_connection_failed: sh : missing\nCommandNotFoundException"));
        assert!(!missing_remote_sh("ssh_auth_failed: Permission denied"));
        assert!(!missing_remote_sh("ssh_connection_failed: SSH command timed out"));
        assert!(!missing_remote_sh("ssh_connection_failed: host key verification failed"));
        assert!(windows_shell_result("Windows SSH welcome").is_none());
        let result = windows_shell_result("\r\nMicrosoft Windows [Version 10.0.26100.1]\r\n").unwrap();
        assert_eq!(result.os.as_deref(), Some("Windows"));
        assert!(result.ok && result.arch.is_none());
    }

    #[test]
    fn normalizes_crlf_remote_shell_scripts() {
        assert_eq!(
            normalize_remote_script_newlines("set -eu\r\numask 077\r\n"),
            "set -eu\numask 077\n"
        );
        assert_eq!(normalize_remote_script_newlines("a\rb\r\nc"), "a\nb\nc");
    }

    #[test]
    fn build_upload_script_contains_no_carriage_returns() {
        let uploads = [RemoteFileUpload {
            path: "~/.codex/auth.json".into(),
            content: "{\"ok\":true}\r\n".into(),
            mode: 0o600,
        }];
        let (script, hashes) = build_upload_script(&uploads);
        assert_eq!(hashes.len(), 1);
        assert!(script.starts_with("set -eu\n"));
        assert!(!script.contains('\r'));
    }

    #[test]
    fn redacts_tokens_and_keys_in_errors() {
        let raw = r#"failed with {"access_token":"secret-abc","refresh_token":"rt-xyz"} OPENAI_API_KEY=sk-12345"#;
        let sanitized = sanitize_error(raw);
        assert!(!sanitized.contains("secret-abc"));
        assert!(!sanitized.contains("rt-xyz"));
        assert!(!sanitized.contains("sk-12345"));
        assert!(sanitized.contains("[redacted]"));
    }

    #[test]
    fn builds_ssh_args_for_config_host_and_direct() {
        let args = build_ssh_args(
            &RemoteSshConnection::SshConfigHost {
                host_alias: "gpu-dev".into(),
                config_file: Some("/tmp/my_ssh_config".into()),
            },
            10,
        );
        assert!(args.windows(2).any(|w| w == ["-F", "/tmp/my_ssh_config"]));
        assert_eq!(args.last().map(String::as_str), Some("gpu-dev"));

        let args = build_ssh_args(
            &RemoteSshConnection::Direct {
                host: "10.0.0.5".into(),
                port: 2222,
                username: "ubuntu".into(),
                auth: RemoteSshAuth::PrivateKeyFile {
                    path: "/keys/id_ed25519".into(),
                },
            },
            10,
        );
        assert!(args.windows(2).any(|w| w == ["-p", "2222"]));
        assert!(args.windows(2).any(|w| w == ["-i", "/keys/id_ed25519"]));
        assert!(args.windows(2).any(|w| w == ["-o", "IdentitiesOnly=yes"]));
        assert_eq!(args.last().map(String::as_str), Some("ubuntu@10.0.0.5"));
    }
}
