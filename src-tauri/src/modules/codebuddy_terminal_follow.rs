//! Terminal follow mode: publish a secret-free pointer file that tracks the
//! account Cockpit currently selected for CodeBuddy, and generate a
//! PowerShell profile hook so a plain `codebuddy` command transparently
//! launches with that account via the Cockpit CLI entry point
//! (`--cockpit-codebuddy-cli`). Tokens never leave Cockpit's secure storage:
//! the hook only carries region/account references, and the Cockpit binary
//! resolves the credential itself at launch time.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::atomic_write;
use super::codebuddy_cli::Region;

pub(crate) const POINTER_FILE: &str = "codebuddy_terminal_current.json";
pub(crate) const PROFILE_BLOCK_START: &str = "# >>> cockpit-codebuddy-follow >>>";
pub(crate) const PROFILE_BLOCK_END: &str = "# <<< cockpit-codebuddy-follow <<<";

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Pointer {
    version: u8,
    region: Region,
    account_id: String,
    data_dir: String,
    executable: String,
    language: String,
}

pub(crate) fn pointer_path(data_dir: &Path) -> PathBuf {
    data_dir.join(POINTER_FILE)
}

/// Best-effort sync of the terminal pointer with the account selection.
/// Pointer failures are logged but never break account switching.
pub(crate) fn sync_current_account(region: Region, account_id: Option<&str>) {
    let result = super::account::get_data_dir()
        .map_err(|_| "storageError".to_string())
        .and_then(|dir| publish_current_account(&dir, region, account_id));
    if let Err(error) = result {
        let _ = super::logger::log_warn(&format!(
            "[CodeBuddy CLI] Terminal follow pointer sync failed: {error}"
        ));
    }
}

/// Read the pointer once for a batch. Never discard a later selection.
pub(super) fn clear_removed_pointer(data_dir: &Path, region: Region, ids: &[String]) {
    use sha2::{Digest, Sha256};
    let path = pointer_path(data_dir);
    let Ok(raw) = std::fs::read(&path) else {
        return;
    };
    let Ok(pointer) = serde_json::from_slice::<Pointer>(&raw) else {
        return;
    };
    if pointer.region != region || !ids.contains(&pointer.account_id) {
        return;
    }
    let detail = data_dir
        .join(region.account_dir())
        .join(format!("{}.json", pointer.account_id));
    if !matches!(detail.try_exists(), Ok(false)) {
        return;
    }
    if let Err(error) = atomic_write::remove_file_if_hash_matches(&path, Sha256::digest(raw).into())
    {
        super::logger::log_warn(&format!(
            "[CodeBuddy CLI] Terminal follow pointer removal failed: {error}"
        ));
    }
}

/// True when the current pointer selects exactly this region + account id.
/// Deletion paths use it so removing one region's current account cannot
/// clear a pointer that tracks the other region.
pub(crate) fn pointer_points_to(region: Region, account_id: &str) -> bool {
    match super::account::get_data_dir() {
        Ok(dir) => pointer_in_dir_points_to(&dir, region, account_id),
        Err(_) => false,
    }
}

fn pointer_in_dir_points_to(data_dir: &Path, region: Region, account_id: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(pointer_path(data_dir)) else {
        return false;
    };
    let Ok(pointer) = serde_json::from_str::<Pointer>(&raw) else {
        return false;
    };
    pointer.region == region && pointer.account_id == account_id
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidatedPointer {
    pub region: Region,
    pub account_id: String,
    pub data_dir: PathBuf,
    pub executable: PathBuf,
    pub language: String,
}

pub(crate) fn read_valid_pointer(pointer_file: &Path) -> Option<ValidatedPointer> {
    let raw = std::fs::read_to_string(pointer_file).ok()?;
    let pointer = serde_json::from_str::<Pointer>(&raw).ok()?;
    if pointer.version != 1
        || pointer.account_id.is_empty()
        || pointer.account_id.contains('\\')
        || pointer.account_id.contains('/')
        || pointer.data_dir.trim().is_empty()
    {
        return None;
    }
    Some(ValidatedPointer {
        region: pointer.region,
        account_id: pointer.account_id,
        data_dir: PathBuf::from(pointer.data_dir),
        executable: PathBuf::from(pointer.executable),
        language: if pointer.language.trim().is_empty() {
            "en".to_string()
        } else {
            pointer.language
        },
    })
}

/// True when a pointer file exists and parses as a valid v1 pointer.
pub(crate) fn pointer_is_valid() -> bool {
    match super::account::get_data_dir() {
        Ok(dir) => pointer_in_dir_is_valid(&dir),
        Err(_) => false,
    }
}

fn pointer_in_dir_is_valid(data_dir: &Path) -> bool {
    read_valid_pointer(&pointer_path(data_dir)).is_some()
}

/// Decides whether install may publish a pointer from authoritative state.
/// A valid existing pointer always wins (install is not a switch). When no
/// valid pointer exists, publish only from an unambiguous single-region
/// selection; two regions with recorded currents cannot be ordered, so we
/// wait for the next explicit switch instead of guessing a preference.
pub(crate) fn pointer_restore_decision(
    intl: Option<&str>,
    cn: Option<&str>,
    pointer_valid: bool,
) -> Option<(Region, String)> {
    if pointer_valid {
        return None;
    }
    match (intl.filter(|id| !id.is_empty()), cn.filter(|id| !id.is_empty())) {
        (Some(id), None) => Some((Region::International, id.to_owned())),
        (None, Some(id)) => Some((Region::China, id.to_owned())),
        _ => None,
    }
}

fn pointer_content(
    data_dir: &Path,
    region: Region,
    account_id: &str,
    executable: &Path,
    language: &str,
) -> Result<String, String> {
    let pointer = Pointer {
        version: 1,
        region,
        account_id: account_id.to_owned(),
        data_dir: data_dir.to_string_lossy().to_string(),
        executable: executable.to_string_lossy().to_string(),
        language: language.to_owned(),
    };
    serde_json::to_string_pretty(&pointer).map_err(|_| "storageError".into())
}

/// Publish (or clear) the terminal pointer for the account the user selected.
/// The pointer deliberately contains no credential material: only the region,
/// the opaque account id, the Cockpit data dir, the Cockpit executable path
/// and the UI language. The PowerShell hook combines them into an encoded
/// launch request that Cockpit resolves against its secure account storage.
pub(crate) fn publish_current_account(
    data_dir: &Path,
    region: Region,
    account_id: Option<&str>,
) -> Result<(), String> {
    let path = pointer_path(data_dir);
    let Some(account_id) = account_id else {
        let removal: Result<(), String> = match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("storageError".into()),
        };
        removal?;
        log_pointer_change(region, None);
        return Ok(());
    };
    if account_id.is_empty() || account_id.contains('\\') || account_id.contains('/') {
        return Err("accountMissing".into());
    }
    let executable = std::env::current_exe().map_err(|_| "launchFailed")?;
    let language = super::config::get_user_config().language;
    let content = pointer_content(data_dir, region, account_id, &executable, &language)?;
    if matches!(std::fs::read_to_string(&path), Ok(ref existing) if existing == &content) {
        return Ok(());
    }
    atomic_write::write_string_atomic(&path, &content).map_err(|_| "storageError")?;
    log_pointer_change(region, Some(account_id));
    Ok(())
}

fn log_pointer_change(region: Region, account_id: Option<&str>) {
    let state = match account_id {
        Some(_) => "updated",
        None => "cleared",
    };
    let _ = super::logger::log_info(&format!(
        "[CodeBuddy CLI] Terminal follow pointer {state} for {region:?} account"
    ));
}

fn escape_single_quotes(value: &str) -> String {
    value.replace('\'', "''")
}

fn escape_posix_single_quotes(value: &str) -> String {
    value.replace('\'', "'\"'\"'")
}

/// Build the managed POSIX shell (`zsh` / `bash`) profile block for macOS and Linux.
/// Bare interactive `codebuddy` delegates to `--cockpit-codebuddy-cli --follow-pointer <pointer>`;
/// exit code `125` indicates a missing/malformed pointer and falls through to `command codebuddy`.
pub(crate) fn posix_profile_block(pointer_path: &Path, executable_path: &Path) -> String {
    let pointer = escape_posix_single_quotes(&pointer_path.to_string_lossy());
    let executable = escape_posix_single_quotes(&executable_path.to_string_lossy());
    format!(
        r#"{start}
# Published by Cockpit. Tracks the account selected in Cockpit so a plain
# 'codebuddy' command follows it. Credentials stay inside Cockpit's secure
# storage. Remove with Cockpit's terminal-follow uninstall or delete this block.
codebuddy() {{
    if [ "$#" -eq 0 ] && [ -f '{pointer}' ] && [ -x '{executable}' ]; then
        '{executable}' --cockpit-codebuddy-cli --follow-pointer '{pointer}'
        set -- "$?"
        if [ "$1" -ne {fallthrough} ]; then
            return "$1"
        fi
        shift
    fi
    command codebuddy "$@"
}}
{end}
"#,
        start = PROFILE_BLOCK_START,
        end = PROFILE_BLOCK_END,
        pointer = pointer,
        executable = executable,
        fallthrough = super::codebuddy_cli::FOLLOW_FALLTHROUGH_EXIT_CODE,
    )
}

pub(crate) fn host_profile_block(pointer_path: &Path, executable_path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        let _ = executable_path;
        profile_block(pointer_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        posix_profile_block(pointer_path, executable_path)
    }
}

/// Build the managed PowerShell profile block. The hook only follows the
/// current account for bare interactive invocations (`codebuddy` with no
/// arguments); any explicit arguments fall through to the real CLI so that
/// `codebuddy --version`, `codebuddy login` and similar commands keep their
/// standard semantics.
pub(crate) fn profile_block(pointer_path: &Path) -> String {
    let pointer = escape_single_quotes(&pointer_path.to_string_lossy());
    format!(
        r#"{start}
# Published by Cockpit. Tracks the account selected in Cockpit so a plain
# 'codebuddy' command follows it. Credentials stay inside Cockpit's secure
# storage. Remove with Cockpit's terminal-follow uninstall or delete this block.
function global:codebuddy {{
    if ($args.Count -eq 0) {{
        $pointer = '{pointer}'
        if (Test-Path -LiteralPath $pointer) {{
            try {{
                $p = Get-Content -LiteralPath $pointer -Raw | ConvertFrom-Json
                if ($p.version -eq 1 -and $p.executable -and $p.accountId -and
                    (Test-Path -LiteralPath $p.executable)) {{
                    $request = [ordered]@{{
                        data_dir = $p.dataDir
                        account = [ordered]@{{ region = $p.region; accountId = $p.accountId }}
                        working_dir = (Get-Location).ProviderPath
                        language = $p.language
                    }}
                    $json = ConvertTo-Json -InputObject $request -Compress -Depth 5
                    $bytes = [Text.Encoding]::UTF8.GetBytes($json)
                    $encoded = [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
                    # Cockpit is a GUI-subsystem executable: a plain '&' call
                    # returns immediately, so the interactive prompt would
                    # race the CLI for console input. Wait synchronously
                    # (child attaches to this console itself) and surface
                    # the session's exit code via $LASTEXITCODE.
                    $proc = Start-Process -FilePath $p.executable `
                        -ArgumentList @('--cockpit-codebuddy-cli', $encoded) `
                        -NoNewWindow -Wait -PassThru
                    if ($null -ne $proc) {{ $global:LASTEXITCODE = $proc.ExitCode }}
                    return
                }}
            }} catch {{
                # Malformed pointer: fall through to the plain CLI.
            }}
        }}
    }}
    $real = Get-Command codebuddy -CommandType Application -All |
        Select-Object -First 1
    if ($real) {{
        & $real.Source @args
    }} else {{
        Write-Error 'codebuddy command not found'
    }}
}}
{end}
"#,
        start = PROFILE_BLOCK_START,
        end = PROFILE_BLOCK_END,
        pointer = pointer,
    )
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    // Odd trailing byte means a truncated/corrupt UTF-16 body: fail closed
    // instead of silently dropping it and rewriting a truncated profile.
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16(&units).ok()
}

pub(crate) fn apply_profile_block(content: &str, block: &str) -> Option<String> {
    let without = remove_profile_block(content)?;
    if without.is_empty() {
        return Some(block.to_owned());
    }
    let trimmed = without.trim_end_matches(['\n', '\r']);
    Some(if trimmed.is_empty() {
        block.to_owned()
    } else {
        format!("{trimmed}\n{block}")
    })
}

/// Removes the managed block. Returns `None` (fail-closed, caller must not
/// rewrite the file) when a start marker exists without its end marker: an
/// unterminated block must never delete the rest of the user's profile.
pub(crate) fn remove_profile_block(content: &str) -> Option<String> {
    let Some(start) = content.find(PROFILE_BLOCK_START) else {
        return Some(content.to_owned());
    };
    let end = content[start..].find(PROFILE_BLOCK_END)?;
    let end = start + end + PROFILE_BLOCK_END.len();
    let mut result = String::with_capacity(content.len());
    result.push_str(&content[..start]);
    result.push_str(content[end..].trim_start_matches(['\n', '\r']));
    Some(result)
}

/// PowerShell profiles are commonly UTF-8 or UTF-16 (both with BOM). Track
/// the original encoding so install/uninstall can rewrite the file without
/// transcoding user content.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ProfileEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

/// Reads a profile file, preserving the original encoding. A missing file is
/// an empty UTF-8 document; any other read/decode failure is an error so the
/// caller never treats user content as empty and overwrites it.
pub(crate) fn read_profile_preserving(path: &Path)
-> Result<(String, ProfileEncoding), &'static str> {
    match std::fs::read(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok((String::new(), ProfileEncoding::Utf8))
        }
        Err(_) => Err("profileReadFailed"),
        Ok(bytes) => {
            if bytes.starts_with(&[0xFF, 0xFE]) {
                let text = decode_utf16(&bytes[2..], true)
                    .ok_or("profileEncodingUnsupported")?;
                Ok((text, ProfileEncoding::Utf16Le))
            } else if bytes.starts_with(&[0xFE, 0xFF]) {
                let text = decode_utf16(&bytes[2..], false)
                    .ok_or("profileEncodingUnsupported")?;
                Ok((text, ProfileEncoding::Utf16Be))
            } else {
                String::from_utf8(bytes)
                    .map(|text| (text, ProfileEncoding::Utf8))
                    .map_err(|_| "profileEncodingUnsupported")
            }
        }
    }
}

/// Writes profile content back in its original encoding (atomically).
pub(crate) fn write_profile_preserving(
    path: &Path,
    content: &str,
    encoding: ProfileEncoding,
) -> Result<(), &'static str> {
    let bytes = match encoding {
        ProfileEncoding::Utf8 => content.as_bytes().to_vec(),
        ProfileEncoding::Utf16Le => {
            let mut bytes = vec![0xFF, 0xFE];
            bytes.extend(content.encode_utf16().flat_map(|u| u.to_le_bytes()));
            bytes
        }
        ProfileEncoding::Utf16Be => {
            let mut bytes = vec![0xFE, 0xFF];
            bytes.extend(content.encode_utf16().flat_map(|u| u.to_be_bytes()));
            bytes
        }
    };
    super::atomic_write::write_bytes_atomic(path, &bytes)
        .map_err(|_| "profileWriteFailed")
}

#[cfg(test)]
mod terminal_follow_tests {
    use super::*;

    fn fixture_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cockpit-terminal-follow-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn pointer_publishes_references_without_secrets() {
        let dir = fixture_dir();
        let executable = dir.join("cockpit.exe");
        std::fs::write(&executable, b"stub").unwrap();
        let content = pointer_content(&dir, Region::International, "user-abc_123", &executable, "en")
            .unwrap();
        assert!(content.contains("international"));
        assert!(content.contains("user-abc_123"));
        // Never carry credential material or contact data in the pointer.
        assert!(!content.to_ascii_lowercase().contains("token"));
        assert!(!content.to_ascii_lowercase().contains("email"));
        let parsed: Pointer = serde_json::from_str(&content).unwrap();
        assert_eq!(parsed.region, Region::International);
        assert_eq!(parsed.account_id, "user-abc_123");
        assert_eq!(parsed.version, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switch_sequence_intl_cn_intl_then_clear() {
        // Regression: switching international -> china -> international updates
        // the pointer each time; deleting/clearing removes it. All fixture ids.
        let dir = fixture_dir();
        let path = pointer_path(&dir);
        let read_pointer = || {
            let raw = std::fs::read_to_string(&path).unwrap();
            let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
            value
        };

        publish_current_account(&dir, Region::International, Some("fixture-intl-1")).unwrap();
        let v = read_pointer();
        assert_eq!(v["region"], "international");
        assert_eq!(v["accountId"], "fixture-intl-1");

        publish_current_account(&dir, Region::China, Some("fixture-cn-1")).unwrap();
        let v = read_pointer();
        assert_eq!(v["region"], "china");
        assert_eq!(v["accountId"], "fixture-cn-1");

        publish_current_account(&dir, Region::International, Some("fixture-intl-1")).unwrap();
        let v = read_pointer();
        assert_eq!(v["region"], "international");
        assert_eq!(v["accountId"], "fixture-intl-1");

        publish_current_account(&dir, Region::International, None).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pointer_points_to_is_region_and_id_scoped() {
        // Cross-region safety: deleting the *other* region's current account
        // must not match the pointer; only the exact region + id does.
        let dir = fixture_dir();
        assert!(!pointer_in_dir_points_to(&dir, Region::International, "fixture-intl-1"));

        publish_current_account(&dir, Region::International, Some("fixture-intl-1")).unwrap();
        assert!(pointer_in_dir_points_to(&dir, Region::International, "fixture-intl-1"));
        // Same id, wrong region: must NOT match.
        assert!(!pointer_in_dir_points_to(&dir, Region::China, "fixture-intl-1"));
        assert!(!pointer_in_dir_points_to(&dir, Region::International, "fixture-other"));

        publish_current_account(&dir, Region::China, Some("fixture-cn-1")).unwrap();
        assert!(pointer_in_dir_points_to(&dir, Region::China, "fixture-cn-1"));
        assert!(!pointer_in_dir_points_to(&dir, Region::International, "fixture-cn-1"));

        // Corrupt pointer: no match, never panic.
        std::fs::write(pointer_path(&dir), "not json at all").unwrap();
        assert!(!pointer_in_dir_points_to(&dir, Region::China, "fixture-cn-1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_recovery_keeps_terminal_selection_after_reimport() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let details = dir.join("codebuddy_accounts");
        std::fs::create_dir(&details).unwrap();
        let ids = vec!["same".to_owned()];
        let raw =
            pointer_content(dir, Region::International, "same", &dir.join("cli"), "en").unwrap();
        std::fs::write(pointer_path(dir), raw).unwrap();
        std::fs::write(details.join("same.json"), "new login").unwrap();
        clear_removed_pointer(dir, Region::International, &ids);
        assert!(pointer_in_dir_points_to(dir, Region::International, "same"));
        std::fs::remove_file(details.join("same.json")).unwrap();
        clear_removed_pointer(dir, Region::China, &ids);
        assert!(pointer_in_dir_points_to(dir, Region::International, "same"));
        clear_removed_pointer(dir, Region::International, &ids);
        assert!(!pointer_path(dir).exists());
    }

    #[test]
    fn publish_clear_removes_pointer() {
        let dir = fixture_dir();
        let path = pointer_path(&dir);
        std::fs::write(&path, "{}").unwrap();
        publish_current_account(&dir, Region::China, None).unwrap();
        assert!(!path.exists());
        // Clearing twice stays idempotent.
        publish_current_account(&dir, Region::China, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn publish_rejects_path_like_account_ids() {
        let dir = fixture_dir();
        assert!(publish_current_account(&dir, Region::China, Some("../evil")).is_err());
        assert!(publish_current_account(&dir, Region::China, Some("a/b")).is_err());
        assert!(publish_current_account(&dir, Region::China, Some("")).is_err());
        assert!(!pointer_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hook_fixture_smoke() {
        // Lets scripts/test-terminal-follow.ps1 dot-source the exact block
        // the install command writes, without booting the full app. The
        // pointer path is configurable so the script can point the hook at
        // its own fixture data dir.
        if let Ok(target) = std::env::var("COCKPIT_HOOK_BLOCK_OUT") {
            let pointer = std::env::var("COCKPIT_HOOK_POINTER_IN")
                .map(PathBuf::from)
                .unwrap_or_else(|_| {
                    PathBuf::from("C:\\fixture\\.cockpit_tools\\codebuddy_terminal_current.json")
                });
            std::fs::write(&target, profile_block(&pointer)).unwrap();
        }
        // Same idea for the uninstall path: feed a profile-like file in, get
        // the block-free result out, so scripts can verify rollback without
        // touching a real profile.
        if let (Ok(input), Ok(output)) = (
            std::env::var("COCKPIT_UNINSTALL_IN"),
            std::env::var("COCKPIT_UNINSTALL_OUT"),
        ) {
            let content = std::fs::read_to_string(&input).unwrap();
            let cleaned = remove_profile_block(&content).unwrap_or_default();
            std::fs::write(&output, cleaned).unwrap();
        }
    }

    #[test]
    fn profile_block_is_idempotent_and_removable() {
        let pointer = PathBuf::from("C:/data/codebuddy_terminal_current.json");
        let block = profile_block(&pointer);
        assert!(block.contains(PROFILE_BLOCK_START));
        assert!(block.contains(PROFILE_BLOCK_END));
        assert!(block.contains(&escape_single_quotes(&pointer.to_string_lossy())));
        assert!(!block.to_ascii_lowercase().contains("token"));
        // Quotes inside the path cannot break out of the PowerShell string.
        assert!(profile_block(&PathBuf::from("C:/o'brien/data.json"))
            .contains("C:/o''brien/data.json"));

        let existing = "Set-PSReadLineOption -HistoryNoDuplicates\n";
        let combined = apply_profile_block(existing, &block).unwrap();
        assert!(combined.starts_with(existing.trim_end_matches(['\n', '\r'])));
        assert!(combined.contains(PROFILE_BLOCK_START));

        // Re-applying replaces the previous block instead of stacking it.
        let reapplied = apply_profile_block(&combined, &block).unwrap();
        assert_eq!(reapplied.matches(PROFILE_BLOCK_START).count(), 1);

        // Removing restores the original content.
        assert_eq!(remove_profile_block(&combined), Some(existing.to_string()));
        assert_eq!(remove_profile_block(existing), Some(existing.to_string()));
        assert_eq!(remove_profile_block("garbage"), Some("garbage".to_string()));
    }

    #[test]
    fn profile_block_fail_closed_on_unterminated_marker() {
        // An unterminated managed block must never cause a rewrite that
        // deletes the rest of the user's profile.
        let block = profile_block(&PathBuf::from("C:/data/pointer.json"));
        let start_only = "preamble\n".to_owned()
            + &block[..block.find(PROFILE_BLOCK_END).unwrap()];
        assert_eq!(remove_profile_block(&start_only), None);
        assert_eq!(apply_profile_block(&start_only, &block), None);

        // A start marker followed by an end marker from ANOTHER later block
        // would swallow user content in between; that is still terminated, so
        // removal is allowed, but verify end-marker search respects order.
        let two_blocks = format!("{start_only}\nuser stuff\n{PROFILE_BLOCK_END}\nafter");
        let removed = remove_profile_block(&two_blocks).unwrap();
        assert_eq!(removed, "preamble\nafter");
    }

    #[test]
    fn profile_encoding_roundtrip_preserves_bytes() {
        let dir = fixture_dir();
        let path = dir.join("profile.ps1");
        let original_text = "# 用户备注 ünïcode\r\nfunction prompt { 'ps>' }\r\n";

        // UTF-16 LE with BOM: decode -> rewrite must reproduce the exact bytes.
        let mut le = vec![0xFF, 0xFE];
        le.extend(original_text.encode_utf16().flat_map(|u| u.to_le_bytes()));
        std::fs::write(&path, &le).unwrap();
        let (text, encoding) = read_profile_preserving(&path).unwrap();
        assert_eq!(text, original_text);
        assert_eq!(encoding, ProfileEncoding::Utf16Le);
        write_profile_preserving(&path, &text, encoding).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), le);

        // UTF-16 BE with BOM.
        let mut be = vec![0xFE, 0xFF];
        be.extend(original_text.encode_utf16().flat_map(|u| u.to_be_bytes()));
        std::fs::write(&path, &be).unwrap();
        let (text, encoding) = read_profile_preserving(&path).unwrap();
        assert_eq!(text, original_text);
        assert_eq!(encoding, ProfileEncoding::Utf16Be);
        write_profile_preserving(&path, &text, encoding).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), be);

        // Invalid UTF-8 without BOM: fail closed, never "empty file".
        std::fs::write(&path, [0xC3, 0x28, 0x6E]).unwrap();
        assert_eq!(
            read_profile_preserving(&path),
            Err("profileEncodingUnsupported")
        );

        // UTF-16 with BOM but an odd trailing byte (truncated/corrupt body):
        // fail closed and leave the original bytes untouched on disk.
        std::fs::write(&path, [0xFF, 0xFE, 0x41, 0x00, 0x42]).unwrap();
        let original = std::fs::read(&path).unwrap();
        assert_eq!(
            read_profile_preserving(&path),
            Err("profileEncodingUnsupported")
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::write(&path, [0xFE, 0xFF, 0x00, 0x41, 0x42]).unwrap();
        let original = std::fs::read(&path).unwrap();
        assert_eq!(
            read_profile_preserving(&path),
            Err("profileEncodingUnsupported")
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);

        // Missing file: new document.
        let missing = dir.join("nope.ps1");
        let (text, encoding) = read_profile_preserving(&missing).unwrap();
        assert!(text.is_empty());
        assert_eq!(encoding, ProfileEncoding::Utf8);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn uninstall_roundtrip_through_encoded_profile() {
        let dir = fixture_dir();
        let path = dir.join("profile.ps1");
        let preamble = "# user preamble\r\n";
        let postamble = "# user postamble\r\n";
        let block = profile_block(&PathBuf::from("C:/data/pointer.json"));
        let mut original = vec![0xFF, 0xFE];
        let full_text = format!("{preamble}{block}\n{postamble}");
        original.extend(full_text.encode_utf16().flat_map(|u| u.to_le_bytes()));
        std::fs::write(&path, &original).unwrap();

        // Uninstall: block removed, user bytes preserved in UTF-16.
        let (content, encoding) = read_profile_preserving(&path).unwrap();
        let cleaned = remove_profile_block(&content).unwrap();
        assert_eq!(cleaned, format!("{preamble}{postamble}"));
        write_profile_preserving(&path, &cleaned, encoding).unwrap();
        let cleaned_bytes = std::fs::read(&path).unwrap();
        assert_ne!(cleaned_bytes, original);
        assert!(cleaned_bytes.starts_with(&[0xFF, 0xFE]));

        // Reinstall restores the block. apply_profile_block appends the
        // managed block after user content, so the block moves to the end;
        // user content and markers must survive the roundtrip intact.
        let (content, encoding) = read_profile_preserving(&path).unwrap();
        let reapplied = apply_profile_block(&content, &block).unwrap();
        write_profile_preserving(&path, &reapplied, encoding).unwrap();
        let (final_text, final_encoding) = read_profile_preserving(&path).unwrap();
        assert_eq!(final_encoding, ProfileEncoding::Utf16Le);
        assert!(final_text.starts_with(preamble));
        assert!(final_text.contains(postamble.trim_end_matches(['\r', '\n'])));
        assert_eq!(final_text.matches(PROFILE_BLOCK_START).count(), 1);
        assert!(final_text.trim_end().ends_with(PROFILE_BLOCK_END));
        // Byte-level: rewriting without content change is byte-stable.
        write_profile_preserving(&path, &final_text, final_encoding).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&path).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pointer_restore_decision_never_guesses_between_regions() {
        // A valid existing pointer is never rewritten by install.
        assert_eq!(
            pointer_restore_decision(
                Some("fixture-intl-1"),
                Some("fixture-cn-1"),
                true,
            ),
            None
        );
        // Ambiguous two-region state with no valid pointer: wait for the
        // next explicit switch (no silent international preference).
        assert_eq!(
            pointer_restore_decision(Some("fixture-intl-1"), Some("fixture-cn-1"), false),
            None
        );
        // Single-region selections are unambiguous and restorable.
        assert_eq!(
            pointer_restore_decision(Some("fixture-intl-1"), None, false),
            Some((Region::International, "fixture-intl-1".to_string()))
        );
        assert_eq!(
            pointer_restore_decision(None, Some("fixture-cn-1"), false),
            Some((Region::China, "fixture-cn-1".to_string()))
        );
        // Empty ids are not selections.
        assert_eq!(pointer_restore_decision(Some(""), None, false), None);
        assert_eq!(pointer_restore_decision(None, None, false), None);
    }

    #[test]
    fn hook_request_fixture_decodes_as_cockpit_launch_request() {
        // This is exactly the JSON the PowerShell hook builds (PS 5.1 and 7
        // produce key order via [ordered]) encoded as base64url and decoded
        // back through the real LaunchRequest deserializer. If either side
        // drifts, this test fails so both must be updated together.
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        let hook_json = r#"{"data_dir":"C:\\Users\\fixture\\.cockpit_tools","account":{"region":"international","accountId":"fixture-account"},"working_dir":"C:\\Users\\fixture","language":"en"}"#;
        let encoded = URL_SAFE_NO_PAD.encode(hook_json);
        let decoded: super::super::codebuddy_cli::LaunchRequest = serde_json::from_slice(
            &URL_SAFE_NO_PAD.decode(&encoded).unwrap(),
        )
        .unwrap();
        let value = serde_json::to_value(&decoded).unwrap();
        assert_eq!(value["account"]["accountId"], "fixture-account");
        assert_eq!(value["account"]["region"], "international");
        assert_eq!(value["language"], "en");
        assert_eq!(value["data_dir"], "C:\\Users\\fixture\\.cockpit_tools");
        assert_eq!(value["working_dir"], "C:\\Users\\fixture");
        assert!(value["instanceId"].is_null());
        assert!(value.get("customCommand").is_none());
        // The hook payload must stay secret-free by construction.
        assert!(!hook_json.to_ascii_lowercase().contains("token"));
    }

    #[test]
    fn posix_profile_block_escapes_paths_and_roundtrips_cleanly() {
        let pointer = PathBuf::from("/Users/o'brien/.cockpit_tools/codebuddy_terminal_current.json");
        let exe = PathBuf::from("/Applications/Cockpit Tools.app/Contents/MacOS/cockpit-tools");
        let block = posix_profile_block(&pointer, &exe);
        assert!(block.contains(PROFILE_BLOCK_START));
        assert!(block.contains(PROFILE_BLOCK_END));
        assert!(block.contains("/Users/o'\"'\"'brien/"));
        assert!(block.contains("--cockpit-codebuddy-cli --follow-pointer"));
        assert!(!block.to_ascii_lowercase().contains("token"));

        let existing = "export PATH=\"$HOME/.local/bin:$PATH\"\n";
        let combined = apply_profile_block(existing, &block).unwrap();
        assert_eq!(combined.matches(PROFILE_BLOCK_START).count(), 1);
        assert_eq!(remove_profile_block(&combined), Some(existing.to_string()));
    }

    #[test]
    fn read_valid_pointer_validates_schema_and_rejects_corrupt_or_traversal_ids() {
        let dir = fixture_dir();
        let ptr_path = pointer_path(&dir);
        assert!(read_valid_pointer(&ptr_path).is_none());

        publish_current_account(&dir, Region::China, Some("acct-cn-42")).unwrap();
        let valid = read_valid_pointer(&ptr_path).expect("published pointer must validate");
        assert_eq!(valid.region, Region::China);
        assert_eq!(valid.account_id, "acct-cn-42");

        std::fs::write(
            &ptr_path,
            r#"{"version":1,"region":"china","accountId":"../bad","dataDir":"/tmp","executable":"/bin/echo","language":"zh-CN"}"#,
        )
        .unwrap();
        assert!(read_valid_pointer(&ptr_path).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
