use crate::models::Account;

pub(super) const DESKTOP_FALLBACK_FILE: &str = "jetski-standalone-oauth-token";

#[derive(serde::Serialize)]
struct AntigravityCredentialToken {
    access_token: String,
    token_type: String,
    refresh_token: String,
    expiry: String,
}

#[derive(serde::Serialize)]
struct AntigravityCredentialPayload {
    token: AntigravityCredentialToken,
    auth_method: String,
    id_token_email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id_token: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct StoredAntigravityCredentialToken {
    access_token: Option<String>,
    refresh_token: Option<String>,
    token_type: Option<String>,
    expiry: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct StoredAntigravityCredentialPayload {
    token: StoredAntigravityCredentialToken,
    auth_method: Option<String>,
    id_token_email: Option<String>,
    unified: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct AntigravitySystemCredential {
    pub access_token: Option<String>,
    pub refresh_token: String,
    pub token_type: Option<String>,
    pub expiry: Option<String>,
    pub auth_method: Option<String>,
    pub id_token_email: Option<String>,
    pub unified: bool,
}

fn normalize_non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

pub(super) fn normalize_antigravity_credential_secret(secret: &str) -> Result<String, String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Err("Antigravity 系统凭据为空".to_string());
    }
    #[cfg(target_os = "macos")]
    if let Some(encoded) = trimmed.strip_prefix("go-keyring-base64:") {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let decoded = STANDARD
            .decode(encoded)
            .map_err(|_| "Antigravity Keychain 凭据编码无效".to_string())?;
        return String::from_utf8(decoded)
            .map_err(|_| "Antigravity Keychain 凭据不是有效 UTF-8".to_string());
    }
    Ok(trimmed.to_string())
}

pub(super) fn parse_antigravity_system_credential(
    secret: &str,
) -> Result<AntigravitySystemCredential, String> {
    let payload_json = normalize_antigravity_credential_secret(secret)?;
    let payload: StoredAntigravityCredentialPayload = serde_json::from_str(&payload_json)
        .map_err(|e| format!("解析 Antigravity 系统凭据失败: {}", e))?;
    let refresh_token = normalize_non_empty(payload.token.refresh_token.as_deref())
        .ok_or_else(|| "Antigravity 系统凭据缺少 refresh_token".to_string())?;

    Ok(AntigravitySystemCredential {
        access_token: normalize_non_empty(payload.token.access_token.as_deref()),
        refresh_token,
        token_type: normalize_non_empty(payload.token.token_type.as_deref()),
        expiry: normalize_non_empty(payload.token.expiry.as_deref()),
        auth_method: normalize_non_empty(payload.auth_method.as_deref()),
        id_token_email: normalize_non_empty(payload.id_token_email.as_deref()),
        unified: payload.unified.unwrap_or(false),
    })
}

fn credential_payload(account: &Account) -> AntigravityCredentialPayload {
    let expiry = chrono::DateTime::from_timestamp(account.token.expiry_timestamp, 0)
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339_opts(chrono::SecondsFormat::Micros, true);

    AntigravityCredentialPayload {
        token: AntigravityCredentialToken {
            access_token: account.token.access_token.clone(),
            token_type: "Bearer".to_string(),
            refresh_token: account.token.refresh_token.clone(),
            expiry,
        },
        auth_method: "consumer".to_string(),
        id_token_email: account.email.trim().to_string(),
        id_token: account.token.id_token.clone(),
    }
}

pub(super) fn build_antigravity_credential_payload(account: &Account) -> Result<String, String> {
    serde_json::to_string(&credential_payload(account))
        .map_err(|e| format!("序列化 Antigravity 系统凭据失败: {}", e))
}

pub(super) const CLI_TOKEN_FILE: &str = "antigravity-oauth-token";

/// Publish only the file-backed CLI credential, with no keychain or backup copy.
pub(super) fn write_cli_profile_token(
    profile: &std::path::Path,
    account: &Account,
) -> std::io::Result<()> {
    let mut payload = serde_json::to_value(credential_payload(account))?;
    payload["id_token_email"] = serde_json::json!(account.email);
    let mut file = tempfile::NamedTempFile::new_in(profile)?;
    serde_json::to_writer(&mut file, &payload)?;
    file.persist(profile.join(CLI_TOKEN_FILE))
        .map_err(|error| error.error)?;
    Ok(())
}

pub fn write_antigravity_system_credential(account: &Account) -> Result<(), String> {
    write_antigravity_credentials(account, CliSync::Skip)
}

#[cfg(any(test, target_os = "windows"))]
pub(crate) fn write_antigravity_instance_credential(
    gemini_dir: &std::path::Path,
    account: &Account,
) -> Result<(), String> {
    let payload = build_antigravity_credential_payload(account)?;
    crate::modules::atomic_write::write_secret_string_atomic(
        &gemini_dir.join(DESKTOP_FALLBACK_FILE),
        &payload,
    )
}

pub fn write_antigravity_desktop_switch_credentials(
    account: &Account,
    desktop_is_shared: bool,
) -> Result<(), String> {
    if desktop_is_shared {
        let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
        return switch_shared_desktop(
            &home.join(".gemini"),
            account,
            || read_system_secret_for(UNIFIED_USER),
            |payload| write_system_payload_for(UNIFIED_USER, payload),
            || {
                sync_shared_desktop_stores(
                    &home.join(".gemini"),
                    account,
                    write_antigravity_system_payload,
                )
            },
        );
    }
    write_antigravity_credentials(account, CliSync::IfInitialized)
}

pub(crate) fn write_antigravity_cli_switch_credentials(account: &Account) -> Result<(), String> {
    write_antigravity_credentials(account, CliSync::Always)
}

enum CliSync {
    Skip,
    IfInitialized,
    Always,
}

fn write_antigravity_credentials(account: &Account, sync_cli: CliSync) -> Result<(), String> {
    let payload_json = build_antigravity_credential_payload(account)?;
    let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
    // Standalone 2.13.0 / 2.25.0's compositeTokenStorage falls back to this file when
    // Keyring is unavailable. This is distinct from Gemini CLI / agy storage.
    let gemini_dir = home.join(".gemini");
    let fallback_path = gemini_dir.join(DESKTOP_FALLBACK_FILE);
    let cli_session = match sync_cli {
        CliSync::Skip => None,
        CliSync::IfInitialized => initialized_cli_session_path(&gemini_dir)?,
        CliSync::Always => Some(cli_session_path(&gemini_dir.join("antigravity-cli"))),
    };

    crate::modules::logger::log_info(&format!(
        "[Antigravity 2.0] 写入系统凭据: {}",
        account.email
    ));

    write_antigravity_credential_payload(
        &payload_json,
        &fallback_path,
        cli_session.as_deref(),
        write_antigravity_system_payload,
    )?;
    crate::modules::logger::log_info("[Antigravity 2.0] 系统凭据与桌面回退凭据写入完成");
    Ok(())
}

fn initialized_cli_session_path(
    gemini_dir: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, String> {
    let directory = gemini_dir.join("antigravity-cli");
    match std::fs::metadata(&directory) {
        Ok(metadata) if metadata.is_dir() => Ok(Some(cli_session_path(&directory))),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", directory.display())),
    }
}

fn cli_session_path(directory: &std::path::Path) -> std::path::PathBuf {
    directory.join("antigravity-oauth-token")
}

fn write_antigravity_credential_payload(
    payload_json: &str,
    fallback_path: &std::path::Path,
    cli_session: Option<&std::path::Path>,
    write_system: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    write_system(payload_json)?;
    // Use the same payload in both stores: an old fallback must not resurrect a
    // previous account after a Keyring timeout. Never report a partial sync as success.
    crate::modules::atomic_write::write_secret_string_atomic(fallback_path, payload_json).map_err(
        |error| format!("系统凭据已写入，但同步 Antigravity 桌面回退凭据失败，请重试切号: {error}"),
    )?;
    if let Some(path) = cli_session {
        crate::modules::atomic_write::write_secret_string_atomic(path, payload_json)
            .map_err(|error| format!("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: agy: {error}"))?;
    }
    Ok(())
}

#[cfg(any(test, target_os = "windows"))]
fn validate_windows_credential_size(size: usize) -> Result<(), String> {
    const CRED_MAX_CREDENTIAL_BLOB_SIZE: usize = 5 * 512;
    if size > CRED_MAX_CREDENTIAL_BLOB_SIZE {
        return Err("ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE".to_string());
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn windows_credential_write_error(error: std::io::Error) -> String {
    const ERROR_NOT_ENOUGH_MEMORY: i32 = 8;
    if error.raw_os_error() == Some(ERROR_NOT_ENOUGH_MEMORY) {
        return "ANTIGRAVITY_WINDOWS_CREDENTIAL_STORE_CAPACITY".to_string();
    }
    format!("写入 Windows Credential Manager 失败: {error}")
}

const LEGACY_USER: &str = "antigravity";
const UNIFIED_USER: &str = "antigravity-unified";

pub(crate) fn unified_session(gemini_dir: &std::path::Path) -> Result<bool, String> {
    match gemini_dir.join("antigravity-unified-session").metadata() {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("antigravity-unified-session: {e}")),
    }
}

// Commit the legacy Credential Manager entry last. An error writing a file
// or a full credential store must not leave agy using a different account.
fn sync_shared_desktop_stores(
    dir: &std::path::Path,
    account: &Account,
    write_system: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    use crate::modules::atomic_write::replace_secret_string_if_matches as replace;
    let payload = build_antigravity_credential_payload(account)?;
    #[cfg(any(test, target_os = "windows"))]
    validate_windows_credential_size(payload.len())?;
    let mut saved = Vec::new();
    let paths = [
        Some(dir.join(DESKTOP_FALLBACK_FILE)),
        initialized_cli_session_path(dir)?,
    ];
    let result = (|| {
        for path in paths.into_iter().flatten() {
            let previous = match std::fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            };
            if !replace(&path, previous.as_deref(), Some(&payload))? {
                return Err("ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE".into());
            }
            saved.push((path, previous));
        }
        write_system(&payload)
    })();
    if let Err(mut error) = result {
        for (path, previous) in saved.into_iter().rev() {
            if let Err(e) = replace(&path, Some(&payload), previous.as_deref()) {
                error.push_str(&format!(" (rollback: {e})"));
            }
        }
        return Err(error);
    }
    Ok(())
}

fn switch_shared_desktop(
    gemini_dir: &std::path::Path,
    account: &Account,
    read: impl Fn() -> Result<Option<String>, String>,
    write: impl Fn(&str) -> Result<(), String>,
    sync_existing: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !unified_session(gemini_dir)? {
        return sync_existing();
    }

    // A marker alone is not enough to create a new shared Google session.
    let invalid = "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE";
    let current_raw = read()?.ok_or(invalid)?;
    let current = normalize_antigravity_credential_secret(&current_raw).map_err(|_| invalid)?;
    let mut payload: serde_json::Value = serde_json::from_str(&current).map_err(|_| invalid)?;
    if payload
        .get("auth_method")
        .is_some_and(|method| method != "consumer")
    {
        return Err(invalid.into());
    }
    let token = payload
        .get_mut("token")
        .and_then(|v| v.as_object_mut())
        .ok_or(invalid)?;
    let replacement: serde_json::Value =
        serde_json::to_value(credential_payload(account)).map_err(|_| invalid)?;
    // Keep client-owned fields, but never carry the previous account's ID token forward.
    for key in ["access_token", "refresh_token", "token_type", "expiry"] {
        token.insert(key.into(), replacement["token"][key].clone());
    }
    if token.contains_key("expires_in") {
        token.insert("expires_in".into(), account.token.expires_in.into());
    }
    payload["id_token_email"] = account.email.trim().into();
    payload["id_token"] = replacement["id_token"].clone();
    let updated = payload.to_string();
    #[cfg(any(test, target_os = "windows"))]
    validate_windows_credential_size(updated.len())?;

    let normalized_matches_updated = |raw: Option<&str>| -> bool {
        raw.and_then(|text| normalize_antigravity_credential_secret(text).ok())
            .as_deref()
            == Some(updated.as_str())
    };

    write(&updated)?;
    let result = read().and_then(|observed| {
        if !normalized_matches_updated(observed.as_deref()) {
            return Err(invalid.into());
        }
        sync_existing()
    });
    if let Err(error) = result {
        // Never undo a newer login written by the desktop itself.
        let latest = read().map_err(|e| format!("{error} (rollback: {e})"))?;
        if normalized_matches_updated(latest.as_deref()) {
            write(&current).map_err(|e| format!("{error} (rollback: {e})"))?;
        }
        return Err(error);
    }
    Ok(())
}

fn write_antigravity_system_payload(payload_json: &str) -> Result<(), String> {
    write_system_payload_for(LEGACY_USER, payload_json)
}

fn write_system_payload_for(user: &str, payload_json: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    write_antigravity_keychain_payload(
        user,
        payload_json,
        std::ffi::OsStr::new("security"),
        std::time::Duration::from_secs(15),
    )?;

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;

        #[repr(C)]
        struct FileTime {
            dw_low_date_time: u32,
            dw_high_date_time: u32,
        }

        #[repr(C)]
        struct CredentialW {
            flags: u32,
            cred_type: u32,
            target_name: *const u16,
            comment: *const u16,
            last_written: FileTime,
            credential_blob_size: u32,
            credential_blob: *const u8,
            persist: u32,
            attribute_count: u32,
            attributes: *const std::ffi::c_void,
            target_alias: *const u16,
            user_name: *const u16,
        }

        #[link(name = "advapi32")]
        extern "system" {
            fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        }

        const CRED_TYPE_GENERIC: u32 = 1;
        const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

        let target_wide: Vec<u16> = OsStr::new(&format!("gemini:{user}"))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let user_wide: Vec<u16> = OsStr::new(user)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let secret = payload_json.as_bytes();
        validate_windows_credential_size(secret.len())?;

        let credential = CredentialW {
            flags: 0,
            cred_type: CRED_TYPE_GENERIC,
            target_name: target_wide.as_ptr(),
            comment: ptr::null(),
            last_written: FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: secret.len() as u32,
            credential_blob: secret.as_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null(),
            target_alias: ptr::null(),
            user_name: user_wide.as_ptr(),
        };

        unsafe {
            // CredWriteW replaces an existing target without deleting it first.
            if CredWriteW(&credential, 0) == 0 {
                return Err(windows_credential_write_error(
                    std::io::Error::last_os_error(),
                ));
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::Command;

        let mut command = Command::new("secret-tool");
        command.args([
            "store",
            "--label=gemini",
            "service",
            "gemini",
            "username",
            user,
        ]);
        let output = crate::modules::process_timeout::output_with_input_timeout(
            &mut command,
            payload_json.as_bytes(),
            std::time::Duration::from_secs(15),
        )
        .map_err(|e| format!("执行 Linux secret-tool 写入命令失败: {}", e))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Linux secret-tool 写入失败: {}", stderr.trim()));
        }
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn write_antigravity_keychain_payload(
    user: &str,
    payload_json: &str,
    program: &std::ffi::OsStr,
    timeout: std::time::Duration,
) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::process::Command;

    let keychain_value = format!("go-keyring-base64:{}", STANDARD.encode(payload_json));
    // Update the credential in place and preserve its existing access policy.
    // Passing -A (or -T) also calls SecKeychainItemSetAccess, which prompts for
    // authorization on every switch even when the password update is allowed.
    let mut command = Command::new(program);
    command.args([
        "add-generic-password",
        "-U",
        "-s",
        "gemini",
        "-a",
        user,
        "-w",
        &keychain_value,
    ]);
    let output = crate::modules::process_timeout::output_with_timeout(&mut command, timeout)
        .map_err(|e| format!("执行 macOS Keychain 写入命令失败: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("写入 macOS Keychain 失败: {}", stderr.trim()));
    }
    Ok(())
}

fn read_system_secret_for(user: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        read_windows_secret(user)
    }
    #[cfg(target_os = "macos")]
    {
        read_macos_secret(user)
    }
    #[cfg(target_os = "linux")]
    {
        read_linux_secret(user)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = user;
        Ok(None)
    }
}

fn read_antigravity_system_credential_secret() -> Result<Option<String>, String> {
    read_system_secret_for(LEGACY_USER)
}

#[cfg(target_os = "windows")]
fn read_windows_secret(user: &str) -> Result<Option<String>, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *const u16,
        comment: *const u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *const u8,
        persist: u32,
        attribute_count: u32,
        attributes: *const std::ffi::c_void,
        target_alias: *const u16,
        user_name: *const u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredReadW(
            target_name: *const u16,
            type_: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredFree(buffer: *mut std::ffi::c_void);
    }

    const CRED_TYPE_GENERIC: u32 = 1;
    const ERROR_NOT_FOUND: i32 = 1168;

    let target_wide: Vec<u16> = OsStr::new(&format!("gemini:{user}"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut credential_ptr: *mut CredentialW = ptr::null_mut();

    unsafe {
        if CredReadW(
            target_wide.as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut credential_ptr,
        ) == 0
        {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
                return Ok(None);
            }
            return Err(format!(
                "读取 Windows Credential Manager Antigravity 凭据失败: {}",
                error
            ));
        }

        if credential_ptr.is_null() {
            return Ok(None);
        }

        let credential = &*credential_ptr;
        let secret = if credential.credential_blob.is_null() || credential.credential_blob_size == 0
        {
            String::new()
        } else {
            let bytes = std::slice::from_raw_parts(
                credential.credential_blob,
                credential.credential_blob_size as usize,
            );
            String::from_utf8_lossy(bytes).trim().to_string()
        };
        CredFree(credential_ptr.cast());

        if secret.is_empty() {
            Ok(None)
        } else {
            Ok(Some(secret))
        }
    }
}

#[cfg(target_os = "macos")]
fn read_macos_secret(user: &str) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("/usr/bin/security");
    command.args(["find-generic-password", "-s", "gemini", "-a", user, "-w"]);
    let output = crate::modules::process_timeout::output_with_timeout(
        &mut command,
        std::time::Duration::from_secs(15),
    )
    .map_err(|error| format!("执行 macOS Keychain 读取失败: {error}"))?;
    if output.status.success() {
        return String::from_utf8(output.stdout)
            .map(|text| {
                let trimmed = text.trim().to_string();
                (!trimmed.is_empty()).then_some(trimmed)
            })
            .map_err(|_| "Antigravity Keychain 凭据不是有效 UTF-8".to_string());
    }
    if output.status.code() == Some(44) {
        return Ok(None);
    }
    Err(format!(
        "读取 Antigravity Keychain 凭据失败: {}",
        output.status
    ))
}

#[cfg(target_os = "linux")]
fn read_linux_secret(user: &str) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("secret-tool");
    command.args(["lookup", "service", "gemini", "username", user]);
    let output = match crate::modules::process_timeout::output_with_timeout(
        &mut command,
        std::time::Duration::from_secs(15),
    ) {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("执行 Linux secret-tool 读取失败: {error}")),
    };
    if output.status.success() {
        return String::from_utf8(output.stdout)
            .map(Some)
            .map_err(|_| "Antigravity Linux 系统凭据不是有效 UTF-8".to_string());
    }
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(None);
    }
    Err(format!(
        "读取 Antigravity Linux 系统凭据失败: {}",
        output.status
    ))
}

pub fn read_antigravity_system_credential() -> Result<Option<AntigravitySystemCredential>, String> {
    let Some(secret) = read_antigravity_system_credential_secret()? else {
        return Ok(None);
    };
    parse_antigravity_system_credential(&secret).map(Some)
}

pub(super) fn read_antigravity_desktop_credential_raw() -> Result<Option<String>, String> {
    let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
    let gemini_dir = home.join(".gemini");
    if unified_session(&gemini_dir)? {
        if let Some(secret) = read_system_secret_for(UNIFIED_USER)? {
            return Ok(Some(secret));
        }
    }
    if let Some(secret) = read_antigravity_system_credential_secret()? {
        return Ok(Some(secret));
    }
    match std::fs::read_to_string(gemini_dir.join(DESKTOP_FALLBACK_FILE)) {
        Ok(secret) => Ok(Some(secret)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取 Antigravity 桌面凭据文件失败: {error}")),
    }
}

pub fn read_antigravity_desktop_credential() -> Result<Option<AntigravitySystemCredential>, String>
{
    let Some(secret) = read_antigravity_desktop_credential_raw()? else {
        return Ok(None);
    };
    parse_antigravity_system_credential(&secret).map(Some)
}

/// Synchronize Antigravity desktop profile metadata (`credential-user-scope` cleanup and
/// `agy.onboarding.lastLoginUsername` in `app_storage.json`) after switching the shared account.
pub(crate) fn sync_desktop_profile_state(
    profile_dir: &std::path::Path,
    email: &str,
) -> Result<(), String> {
    let trimmed_email = email.trim();
    if trimmed_email.is_empty() {
        return Ok(());
    }
    match std::fs::symlink_metadata(profile_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "拒绝在符号链接目录上同步桌面登录状态: {}",
                    profile_dir.display()
                ));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("读取 Antigravity 桌面目录失败: {err}")),
    }

    let scope_path = profile_dir.join("credential-user-scope");
    match std::fs::symlink_metadata(&scope_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "拒绝删除符号链接 credential-user-scope: {}",
                    scope_path.display()
                ));
            }
            if meta.is_file() {
                std::fs::remove_file(&scope_path)
                    .map_err(|err| format!("清理 credential-user-scope 失败: {err}"))?;
            } else if meta.is_dir() {
                std::fs::remove_dir_all(&scope_path)
                    .map_err(|err| format!("清理 credential-user-scope 目录失败: {err}"))?;
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("读取 credential-user-scope 失败: {err}")),
    }

    let storage_path = profile_dir.join("app_storage.json");
    match std::fs::symlink_metadata(&storage_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "拒绝修改符号链接 app_storage.json: {}",
                    storage_path.display()
                ));
            }
            crate::modules::atomic_write::update_existing_string_atomic(
                &storage_path,
                4 * 1024 * 1024,
                |current| {
                    let mut root = if current.trim().is_empty() {
                        serde_json::Map::new()
                    } else {
                        match serde_json::from_str::<serde_json::Value>(current)
                            .map_err(|err| format!("解析 app_storage.json 失败: {err}"))?
                        {
                            serde_json::Value::Object(map) => map,
                            _ => return Err("app_storage.json 根节点不是 JSON 对象".to_string()),
                        }
                    };
                    if root
                        .get("agy.onboarding.lastLoginUsername")
                        .and_then(|value| value.as_str())
                        == Some(trimmed_email)
                    {
                        return Ok(None);
                    }
                    root.insert(
                        "agy.onboarding.lastLoginUsername".to_string(),
                        serde_json::Value::String(trimmed_email.to_string()),
                    );
                    serde_json::to_string_pretty(&serde_json::Value::Object(root))
                        .map(Some)
                        .map_err(|err| format!("序列化 app_storage.json 失败: {err}"))
                },
            )?;
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("读取 app_storage.json 失败: {err}")),
    }
    Ok(())
}

pub(super) fn read_antigravity_credential_file(
    fallback_path: &std::path::Path,
) -> Result<Option<AntigravitySystemCredential>, String> {
    match std::fs::read_to_string(fallback_path) {
        Ok(secret) => parse_antigravity_system_credential(&secret).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取 Antigravity 桌面凭据文件失败: {error}")),
    }
}

#[cfg(test)]
mod instance_credential_tests {
    use super::*;

    fn account_with_id_token(id_token: Option<&str>) -> crate::models::Account {
        let mut token = crate::models::TokenData::new(
            "fixture-access".into(),
            "fixture-refresh".into(),
            3600,
            Some("fixture@example.com".into()),
            None,
            None,
        );
        token.expiry_timestamp = 1_800_000_000;
        token.id_token = id_token.map(str::to_owned);
        crate::models::Account::new(
            "fixture-account".into(),
            "fixture@example.com".into(),
            token,
        )
    }

    #[test]
    fn legacy_desktop_never_touches_the_unified_slot() {
        let dir = tempfile::tempdir().unwrap();
        let result = switch_shared_desktop(
            dir.path(),
            &account_with_id_token(None),
            || panic!("unexpected read"),
            |_| panic!("unexpected write"),
            || Err("legacy".into()),
        );
        assert_eq!(result.unwrap_err(), "legacy");
    }

    #[test]
    fn unified_switch_replaces_identity_and_preserves_client_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        for id in [None, Some("new-id")] {
            let slot = std::cell::RefCell::new(
                serde_json::json!({
                    "token": {"refresh_token":"old", "expires_in":1, "extra":true},
                    "id_token":"old-id", "id_token_email":"old@example.com", "client":42
                })
                .to_string(),
            );
            let synced = std::cell::Cell::new(false);
            switch_shared_desktop(
                dir.path(),
                &account_with_id_token(id),
                || Ok(Some(slot.borrow().clone())),
                |value| {
                    slot.replace(value.to_string());
                    Ok(())
                },
                || {
                    synced.set(true);
                    Ok(())
                },
            )
            .unwrap();
            assert!(synced.get());
            let value: serde_json::Value = serde_json::from_str(&slot.borrow()).unwrap();
            assert_eq!(value["client"], 42);
            assert_eq!(value["token"]["extra"], true);
            assert_eq!(value["token"]["expires_in"], 3600);
            assert_eq!(value["token"]["refresh_token"], "fixture-refresh");
            assert_eq!(value["token"]["access_token"], "fixture-access");
            assert_eq!(value["id_token_email"], "fixture@example.com");
            assert_eq!(value["id_token"].as_str(), id);
        }
    }

    #[test]
    fn unified_preflight_failure_leaves_existing_stores_untouched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        for old in [
            None,
            Some("invalid".into()),
            Some("{}".into()),
            Some(r#"{"auth_method":"unknown","token":{}}"#.into()),
            Some(serde_json::json!({"token":{}, "extra":"x".repeat(2560)}).to_string()),
        ] {
            assert!(switch_shared_desktop(
                dir.path(),
                &account_with_id_token(None),
                || Ok(old.clone()),
                |_| panic!("unexpected write"),
                || panic!("unexpected sync"),
            )
            .is_err());
        }
    }

    #[test]
    fn desktop_switch_preserves_project_and_conversation_files() {
        let root = tempfile::tempdir().unwrap();
        let account = account_with_id_token(None);
        let files = ["antigravity/conversations/thread.pb", "antigravity/brain/thread/task.md",
            "antigravity/projects.json"];
        for path in files {
            let file = root.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, path).unwrap();
        }
        for unified in [false, true] {
            if unified {
                std::fs::write(root.path().join("antigravity-unified-session"), "").unwrap();
            }
            let slot = std::cell::RefCell::new(r#"{"token":{"refresh_token":"old"}}"#.to_owned());
            switch_shared_desktop(
                root.path(),
                &account,
                || Ok(Some(slot.borrow().clone())),
                |value| {
                    slot.replace(value.to_owned());
                    Ok(())
                },
                || sync_shared_desktop_stores(root.path(), &account, |_| Ok(())),
            )
            .unwrap();
            for path in files {
                assert_eq!(std::fs::read_to_string(root.path().join(path)).unwrap(), path);
            }
        }
    }

    #[test]
    fn unified_switch_propagates_partial_failure() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let current = || Ok(Some(r#"{"token":{"refresh_token":"old"}}"#.into()));
        let account = account_with_id_token(None);
        let original = r#"{"token":{"refresh_token":"old"}}"#;
        let slot = std::cell::RefCell::new(original.to_string());
        let fallback = dir.path().join(DESKTOP_FALLBACK_FILE);
        std::fs::write(&fallback, original).unwrap();
        let cli = dir.path().join("antigravity-cli");
        std::fs::create_dir(&cli).unwrap();
        for concurrent in [false, true] {
            let error = switch_shared_desktop(
                dir.path(),
                &account,
                || Ok(Some(slot.borrow().clone())),
                |text| {
                    slot.replace(text.to_owned());
                    Ok(())
                },
                || {
                    sync_shared_desktop_stores(dir.path(), &account, |_| {
                        if concurrent {
                            slot.replace("new login".to_owned());
                            std::fs::write(&fallback, "new login").unwrap();
                        }
                        Err("legacy".into())
                    })
                },
            )
            .unwrap_err();
            let expected = if concurrent { "new login" } else { original };
            assert_eq!(error, "legacy");
            assert_eq!(*slot.borrow(), expected);
            assert_eq!(std::fs::read_to_string(&fallback).unwrap(), expected);
            assert!(!cli_session_path(&cli).exists());
        }
        let error = switch_shared_desktop(
            dir.path(),
            &account,
            current,
            |_| Err("denied".into()),
            || panic!("unexpected sync"),
        )
        .unwrap_err();
        assert!(error.contains("denied"));
    }

    #[test]
    fn unified_switch_rejects_stale_readback() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let error = switch_shared_desktop(
            dir.path(),
            &account_with_id_token(None),
            || Ok(Some(r#"{"token":{"refresh_token":"old"}}"#.into())),
            |_| Ok(()),
            || Ok(()),
        )
        .unwrap_err();
        assert_eq!(error, "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE");
    }

    #[test]
    fn switching_an_instance_only_replaces_its_own_token_file() {
        let root = tempfile::tempdir().unwrap();
        let default = root.path().join("default");
        let other = root.path().join("other");
        let target = root.path().join("target");
        let mut account = account_with_id_token(Some("before"));
        for dir in [&default, &other, &target] {
            write_antigravity_instance_credential(dir, &account).unwrap();
        }

        account.token.refresh_token = "fixture-replacement".into();
        write_antigravity_instance_credential(&target, &account).unwrap();

        for (dir, expected) in [
            (&default, "fixture-refresh"),
            (&other, "fixture-refresh"),
            (&target, "fixture-replacement"),
        ] {
            let payload = std::fs::read_to_string(dir.join(DESKTOP_FALLBACK_FILE)).unwrap();
            let token = parse_antigravity_system_credential(&payload).unwrap();
            assert_eq!(token.refresh_token, expected);
        }
    }

    #[test]
    fn credential_payload_includes_id_token_email_and_parses_unified_fields() {
        let account = account_with_id_token(Some("hdr.pay.sig"));
        let json = build_antigravity_credential_payload(&account).unwrap();
        let parsed_val: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed_val["id_token_email"], "fixture@example.com");

        let parsed = parse_antigravity_system_credential(
            r#"{"token":{"refresh_token":"1//r"},"auth_method":"consumer","id_token_email":"  user@example.com ","unified":true}"#,
        )
        .unwrap();
        assert_eq!(parsed.id_token_email.as_deref(), Some("user@example.com"));
        assert!(parsed.unified);
    }

    #[test]
    fn sync_desktop_profile_state_clears_scope_and_updates_last_login_username() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("credential-user-scope"), "old-scope").unwrap();
        std::fs::write(
            dir.path().join("app_storage.json"),
            r#"{"agy.onboarding.lastLoginUsername":"old@example.com","otherFlag":true}"#,
        )
        .unwrap();

        sync_desktop_profile_state(dir.path(), "new@example.com").unwrap();
        assert!(!dir.path().join("credential-user-scope").exists());
        let storage: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("app_storage.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(storage["agy.onboarding.lastLoginUsername"], "new@example.com");
        assert_eq!(storage["otherFlag"], true);
    }

    #[test]
    fn unified_switch_normalizes_whitespace_around_readback() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let slot = std::cell::RefCell::new(
            "  {\"token\":{\"refresh_token\":\"old\"},\"auth_method\":\"consumer\"}\n".to_string(),
        );
        switch_shared_desktop(
            dir.path(),
            &account_with_id_token(None),
            || Ok(Some(format!("  {} \n", slot.borrow()))),
            |value| {
                slot.replace(value.to_string());
                Ok(())
            },
            || Ok(()),
        )
        .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(slot.borrow().trim()).unwrap();
        assert_eq!(parsed["id_token_email"], "fixture@example.com");
    }
}
