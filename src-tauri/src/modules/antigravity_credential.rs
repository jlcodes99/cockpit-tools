#[path = "antigravity_desktop_storage.rs"]
mod desktop_storage;

use super::antigravity_switch_diagnostics as diag;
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
    scope: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct StoredAntigravityCredentialPayload {
    token: Option<StoredAntigravityCredentialToken>,
    auth_method: Option<String>,
    id_token_email: Option<String>,
    id_token: Option<String>,
    #[serde(default)]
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
    pub id_token: Option<String>,
    pub scope: Option<String>,
    pub unified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntigravityCredentialObservation {
    pub refresh_token: String,
    pub verified_email: Option<String>,
    pub fingerprint: String,
}

impl AntigravitySystemCredential {
    /// Extract a verified email for account matching while rejecting bare
    /// metadata-only `id_token_email`, missing/false `email_verified`, and
    /// chimeras where `id_token` and `id_token_email` disagree.
    pub fn verified_email(&self) -> Option<String> {
        let jwt = self.id_token.as_deref()?;
        let jwt_email = decode_verified_id_token_email_claim(jwt).ok().flatten()?;
        if let Some(meta_email) = normalize_non_empty(self.id_token_email.as_deref()) {
            if !jwt_email.eq_ignore_ascii_case(&meta_email) {
                return None;
            }
        }
        Some(jwt_email)
    }

    pub fn is_unified_oauth(&self) -> bool {
        (self.unified && id_token_client_id(self.id_token.as_deref()).as_deref() != Some(PERSONAL_OAUTH_CLIENT_ID))
            || uses_cloud_client(self.id_token.as_deref())
            || crate::modules::oauth::scope_has_flexible_api(self.scope.as_deref())
    }
}

fn id_token_claims(id_token: &str) -> Result<serde_json::Value, ()> {
    use base64::{
        engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
        Engine as _,
    };

    let payload_b64 = id_token.split('.').nth(1).ok_or(())?;
    let decoded = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .or_else(|_| URL_SAFE.decode(payload_b64))
        .map_err(|_| ())?;
    serde_json::from_slice(&decoded).map_err(|_| ())
}

const PERSONAL_OAUTH_CLIENT_ID: &str =
    "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com";
const CLOUD_OAUTH_CLIENT_ID: &str =
    "884354919052-36trc1jjb3tguiac32ov6cod268c5blh.apps.googleusercontent.com";

// Treat claims only as a routing hint, never as proof of identity.
// Older sessions may have no ID token or audience.
fn id_token_client_id(id_token: Option<&str>) -> Option<String> {
    let claims = id_token.and_then(|jwt| id_token_claims(jwt).ok())?;
    normalize_non_empty(claims["azp"].as_str())
        .or_else(|| normalize_non_empty(claims["aud"].as_str()))
}

pub(crate) fn uses_cloud_client(id_token: Option<&str>) -> bool {
    id_token.and_then(|jwt| id_token_claims(jwt).ok()).is_some_and(|claims| {
        ["azp", "aud"].iter().any(|key| claims[*key].as_str() == Some(CLOUD_OAUTH_CLIENT_ID))
    })
}

fn has_unified_oauth_client_conflict(payload: &serde_json::Value) -> bool {
    if uses_cloud_client(payload["id_token"].as_str()) {
        return true;
    }
    if payload["token"]["scope"].as_str().is_some_and(|scope| {
        scope
            .split_whitespace()
            .any(|s| s == "https://www.googleapis.com/auth/flexible-api")
    }) {
        return true;
    }
    // `agy` / unified OAuth (`flexible-api`, PKCE client 884354919052-...)
    // stores `"unified": true` via Go's `oauth2.Token` without `id_token` or
    // `token.scope`. Reject overwriting `"unified": true` unless the stored
    // `id_token` explicitly identifies the personal OAuth client.
    if payload.get("unified").and_then(serde_json::Value::as_bool) == Some(true)
        && id_token_client_id(payload["id_token"].as_str()).as_deref()
            != Some(PERSONAL_OAUTH_CLIENT_ID)
    {
        return true;
    }
    false
}

fn decode_verified_id_token_email_claim(id_token: &str) -> Result<Option<String>, ()> {
    let payload = id_token_claims(id_token)?;
    if payload
        .get("email_verified")
        .and_then(serde_json::Value::as_bool)
        != Some(true)
    {
        return Err(());
    }
    Ok(normalize_non_empty(
        payload.get("email").and_then(serde_json::Value::as_str),
    ))
}

pub(crate) fn token_fingerprint(value: &str) -> String {
    use sha2::{Digest, Sha256};

    format!("{:x}", Sha256::digest(value.as_bytes()))
}

pub(crate) fn observation_fingerprint(refresh_token: &str, verified_email: Option<&str>) -> String {
    let email = verified_email.map(str::trim).unwrap_or("");
    token_fingerprint(&format!("{refresh_token}\n{}", email.to_ascii_lowercase()))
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
    let token = payload.token.ok_or("ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE")?;
    let refresh_token = normalize_non_empty(token.refresh_token.as_deref())
        .ok_or_else(|| "Antigravity 系统凭据缺少 refresh_token".to_string())?;

    Ok(AntigravitySystemCredential {
        access_token: normalize_non_empty(token.access_token.as_deref()),
        refresh_token,
        token_type: normalize_non_empty(token.token_type.as_deref()),
        expiry: normalize_non_empty(token.expiry.as_deref()),
        auth_method: normalize_non_empty(payload.auth_method.as_deref()),
        id_token_email: normalize_non_empty(payload.id_token_email.as_deref()),
        id_token: normalize_non_empty(payload.id_token.as_deref()),
        scope: normalize_non_empty(token.scope.as_deref()),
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

pub(crate) fn build_unified_credential_payload(account: &Account) -> Result<String, String> {
    let mut payload = serde_json::to_value(credential_payload(account))
        .map_err(|e| format!("序列化 Antigravity 统一凭据失败: {}", e))?;
    payload["unified"] = serde_json::json!(true);
    serde_json::to_string(&payload)
        .map_err(|e| format!("序列化 Antigravity 统一凭据失败: {}", e))
}

pub(super) const CLI_TOKEN_FILE: &str = "antigravity-oauth-token";
pub(super) const CLI_UNIFIED_TOKEN_FILE: &str = "antigravity-oauth-token-unified";
pub(super) const CLI_UNIFIED_SESSION_FILE: &str = "antigravity-oauth-token-unified-session";

/// This profile belongs to an isolated CLI, never the shared desktop.
pub(super) fn write_cli_profile_token(
    profile: &std::path::Path,
    account: &Account,
) -> std::io::Result<()> {
    let unified = account.token.is_unified_oauth();
    let payload = if unified {
        build_unified_credential_payload(account)
    } else {
        build_antigravity_credential_payload(account)
    }.map_err(std::io::Error::other)?;
    let (active, inactive) = if unified {
        (CLI_UNIFIED_TOKEN_FILE, CLI_TOKEN_FILE)
    } else {
        (CLI_TOKEN_FILE, CLI_UNIFIED_TOKEN_FILE)
    };
    super::antigravity_login_files::publish(vec![
        (profile.join(active), Some(payload)),
        (profile.join(CLI_UNIFIED_SESSION_FILE), unified.then(String::new)),
        (profile.join(inactive), None),
    ], || Ok(())).map_err(std::io::Error::other)
}

pub fn write_antigravity_system_credential(account: &Account) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
        desktop_storage::switch(&home.join(".gemini"), account, CliSync::Skip)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if account.token.is_unified_oauth() {
        desktop_storage::switch(&dirs::home_dir().ok_or("无法获取 Home 目录")?.join(".gemini"), account, CliSync::Skip)
    } else {
        write_antigravity_credentials(account, CliSync::Skip)
    }
}

#[cfg(any(test, target_os = "windows"))]
pub(crate) fn instance_uses_unified(dir: &std::path::Path) -> Result<bool, String> {
    Ok(desktop_storage::instance_file(dir)? != dir.join(DESKTOP_FALLBACK_FILE))
}

#[cfg(any(test, target_os = "windows"))]
pub(crate) fn write_antigravity_instance_credential(
    gemini_dir: &std::path::Path,
    account: &Account,
) -> Result<(), String> {
    desktop_storage::write_instance(gemini_dir, account)
}

#[cfg(any(test, target_os = "windows"))]
pub(crate) fn read_antigravity_instance_credential(
    dir: &std::path::Path,
) -> Result<Option<AntigravitySystemCredential>, String> {
    read_antigravity_credential_file(&desktop_storage::instance_file(dir)?)
}

pub fn write_antigravity_desktop_switch_credentials(
    account: &Account,
    desktop_is_shared: bool,
) -> Result<(), String> {
    if desktop_is_shared || account.token.is_unified_oauth() {
        let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return desktop_storage::switch(&home.join(".gemini"), account, CliSync::IfInitialized);
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        if account.token.is_unified_oauth() {
            return desktop_storage::switch(&home.join(".gemini"), account, CliSync::IfInitialized);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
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
    let dir = dirs::home_dir().ok_or("无法获取 Home 目录")?.join(".gemini");
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return desktop_storage::switch(&dir, account, CliSync::Always);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if account.token.is_unified_oauth() {
        return desktop_storage::switch(&dir, account, CliSync::Always);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    switch_shared_desktop(
        &dir,
        account,
        || read_system_secret_for(UNIFIED_USER),
        |text| write_system_payload_for(UNIFIED_USER, text),
        || write_antigravity_credentials(account, CliSync::Always),
    )
}

#[derive(Clone, Copy)]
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

    #[cfg(target_os = "windows")]
    validate_windows_credential_size(payload_json.len())?;
    crate::modules::logger::log_info("[Antigravity 2.0] 写入系统凭据");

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
    use crate::modules::atomic_write::replace_secret_string_if_matches as replace;
    diag::event(format_args!("stage=credential store=personal bytes={} cli={}", payload_json.len(), cli_session.is_some()));
    let mut saved = Vec::new();
    let result = (|| {
        for path in [Some(fallback_path), cli_session].into_iter().flatten() {
            let store = if path == fallback_path { "desktop_file" } else { "cli_file" };
            diag::event(format_args!("stage=write store={store}"));
            let previous = match std::fs::read_to_string(path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            };
            if !replace(path, previous.as_deref(), Some(payload_json))? {
                return Err("ANTIGRAVITY_SWITCH_BUSY".into());
            }
            saved.push((path, previous));
            if std::fs::read_to_string(path).map_err(|e| e.to_string())? != payload_json {
                return Err("ANTIGRAVITY_SWITCH_BUSY".into());
            }
            diag::event(format_args!("stage=readback store={store} matched=true"));
        }
        write_system(payload_json)
    })();
    if let Err(mut error) = result {
        for (path, previous) in saved.into_iter().rev() {
            let rollback = replace(path, Some(payload_json), previous.as_deref());
            let status = match &rollback { Ok(true) => "restored", Ok(false) => "changed", Err(_) => "failed" };
            diag::event(format_args!("stage=rollback store={} status={status}", if path == fallback_path {"desktop_file"} else {"cli_file"}));
            if let Err(e) = rollback {
                error.push_str(&format!(" (rollback: {e})"));
            }
        }
        return Err(error);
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

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
// Commit the legacy Credential Manager entry last. An error writing a file
// or a full credential store must not leave agy using a different account.
fn sync_shared_desktop_stores(
    dir: &std::path::Path,
    account: &Account,
    write_system: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    write_antigravity_credential_payload(
        &build_antigravity_credential_payload(account)?,
        &dir.join(DESKTOP_FALLBACK_FILE),
        initialized_cli_session_path(dir)?.as_deref(),
        write_system,
    )
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn switch_shared_desktop(
    gemini_dir: &std::path::Path,
    account: &Account,
    read: impl Fn() -> Result<Option<String>, String>,
    write: impl Fn(&str) -> Result<(), String>,
    sync_existing: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let unified = unified_session(gemini_dir)?;
    diag::event(format_args!("stage=route unified_marker={unified}"));
    if !unified {
        return sync_existing();
    }

    switch_unified(account, read()?, read, |_, next| write(next), sync_existing)
}

fn switch_unified(
    account: &Account,
    initial: Option<String>,
    read: impl Fn() -> Result<Option<String>, String>,
    write: impl Fn(&str, &str) -> Result<(), String>,
    sync_existing: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    // A marker alone is not enough to create a new shared Google session.
    let invalid = "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE";
    diag::event(format_args!("stage=read store=unified"));
    let current_raw = initial.ok_or_else(|| {
        diag::event(format_args!("stage=read store=unified status=missing"));
        invalid
    })?;
    let current = normalize_antigravity_credential_secret(&current_raw).map_err(|_| invalid)?;
    let mut payload: serde_json::Value = serde_json::from_str(&current).map_err(|_| {
        diag::event(format_args!("stage=read store=unified status=invalid_json"));
        invalid
    })?;
    let unified = account.token.is_unified_oauth();
    if !unified && has_unified_oauth_client_conflict(&payload) {
        diag::event(format_args!("stage=read store=unified status=oauth_client_conflict"));
        return Err(invalid.into());
    }
    if payload
        .get("auth_method")
        .is_some_and(|method| method != "consumer")
    {
        diag::event(format_args!("stage=read store=unified status=unsupported_method"));
        return Err(invalid.into());
    }
    // A signed-out Desktop can keep its unified slot with an explicit null token.
    // Rebuild only from a matching unified grant, never from a legacy token.
    if unified && payload.get("token").is_some_and(serde_json::Value::is_null) {
        payload["token"] = serde_json::json!({});
    }
    let token = payload
        .get_mut("token")
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| {
            diag::event(format_args!("stage=read store=unified status=missing_token_object"));
            invalid
        })?;
    let replacement: serde_json::Value =
        serde_json::to_value(credential_payload(account)).map_err(|_| invalid)?;
    // Keep client-owned fields, but never carry the previous account's ID token forward.
    for key in ["access_token", "refresh_token", "token_type", "expiry"] {
        token.insert(key.into(), replacement["token"][key].clone());
    }
    if token.contains_key("expires_in") {
        token.insert("expires_in".into(), account.token.expires_in.into());
    }
    if unified {
        token.remove("scope");
        payload["unified"] = true.into();
    }
    payload["id_token_email"] = account.email.trim().into();
    if unified && replacement["id_token"].is_null() {
        payload.as_object_mut().ok_or(invalid)?.remove("id_token");
    } else {
        payload["id_token"] = replacement["id_token"].clone();
    }
    // The existing slot was identified as personal above. Without an ID
    // token, carrying over unified=true would misclassify our own next read.
    if !unified && payload["unified"] == true && payload["id_token"].is_null() {
        payload["unified"] = serde_json::Value::Bool(false);
    }
    let updated = payload.to_string();
    diag::event(format_args!("stage=write store=unified bytes={}", updated.len()));

    let normalized_matches_updated = |raw: Option<&str>| -> bool {
        raw.and_then(|text| normalize_antigravity_credential_secret(text).ok())
            .as_deref()
            == Some(updated.as_str())
    };

    write(&current_raw, &updated)?;
    let result = read().and_then(|observed| {
        let matched = normalized_matches_updated(observed.as_deref());
        diag::event(format_args!("stage=readback store=unified matched={matched}"));
        if !matched {
            return Err(invalid.into());
        }
        sync_existing()
    });
    if let Err(error) = result {
        // Never undo a newer login written by the desktop itself.
        let latest = read().map_err(|e| format!("{error} (rollback: {e})"))?;
        if normalized_matches_updated(latest.as_deref()) {
            diag::event(format_args!("stage=rollback store=unified"));
            write(&updated, &current_raw).map_err(|e| format!("{error} (rollback: {e})"))?;
        }
        return Err(error);
    }
    Ok(())
}

fn write_antigravity_system_payload(payload_json: &str) -> Result<(), String> {
    write_verified_personal_payload(
        payload_json,
        read_antigravity_system_credential_secret,
        |text| write_system_payload_for(LEGACY_USER, text),
    )
}

fn write_verified_personal_payload(
    payload: &str,
    read: impl Fn() -> Result<Option<String>, String>,
    write: impl Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    let read_normalized = || {
        read()?.as_deref().map(normalize_antigravity_credential_secret).transpose()
    };
    diag::event(format_args!("stage=read store=system"));
    let previous = read_normalized()?;
    diag::event(format_args!("stage=write store=system bytes={}", payload.len()));
    write(payload)?;
    let observed = read_normalized();
    let status = match &observed {
        Ok(Some(v)) if v == payload => "match",
        Ok(Some(_)) => "mismatch",
        Ok(None) => "absent",
        Err(_) => "unreadable",
    };
    diag::event(format_args!("stage=readback store=system status={status}"));
    match observed {
        Ok(Some(value)) if value == payload => Ok(()),
        // A different value can be a concurrent login. Never overwrite it.
        Ok(_) => Err("ANTIGRAVITY_SWITCH_BUSY".into()),
        Err(error) => {
            if let Some(previous) = previous {
                let latest = read_normalized().map_err(|e| format!("{error} (rollback: {e})"))?;
                if latest.as_deref() == Some(payload) {
                    diag::event(format_args!("stage=rollback store=system"));
                    write(&previous).map_err(|e| format!("{error} (rollback: {e})"))?;
                }
            }
            Err(error)
        }
    }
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
    Ok(read_windows_credential_record(user)?.map(|(secret, _)| secret))
}

#[cfg(target_os = "windows")]
fn read_windows_credential_record(user: &str) -> Result<Option<(String, u64)>, String> {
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
        let last_written = ((credential.last_written.dw_high_date_time as u64) << 32)
            | (credential.last_written.dw_low_date_time as u64);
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
            Ok(Some((secret, last_written)))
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
    let dir = dirs::home_dir().ok_or("无法获取 Home 目录")?.join(".gemini");
    let route = desktop_storage::resolve(&dir)?;
    if !route.file_only {
        let user = if route.unified { UNIFIED_USER } else { LEGACY_USER };
        if let Some(secret) = read_system_secret_for(user)? {
            return Ok(Some(secret));
        }
    }
    match std::fs::read_to_string(route.file(&dir)) {
        Ok(secret) => Ok(Some(secret)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取 Antigravity 桌面凭据文件失败: {error}")),
    }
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

pub fn read_antigravity_desktop_credential() -> Result<Option<AntigravitySystemCredential>, String>
{
    let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return desktop_storage::read(&home.join(".gemini"), read_system_secret_for);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if unified_session(&home.join(".gemini"))? {
        return read_system_secret_for(UNIFIED_USER)?
            .as_deref()
            .map(parse_antigravity_system_credential)
            .transpose();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    read_desktop_credential(
        &home.join(".gemini").join(DESKTOP_FALLBACK_FILE),
        read_antigravity_system_credential,
    )
}

pub fn read_preferred_antigravity_credential() -> Result<Option<AntigravitySystemCredential>, String>
{
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return read_antigravity_desktop_credential();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if let Some(credential) = read_antigravity_desktop_credential()? {
        return Ok(Some(credential));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    read_antigravity_system_credential()
}

fn observation_from_credential(
    credential: AntigravitySystemCredential,
) -> AntigravityCredentialObservation {
    let verified_email = credential.verified_email();
    let fingerprint = observation_fingerprint(&credential.refresh_token, verified_email.as_deref());
    AntigravityCredentialObservation {
        refresh_token: credential.refresh_token,
        verified_email,
        fingerprint,
    }
}

pub(crate) enum LiveAntigravityCredentialSource {
    System(AntigravitySystemCredential, String),
    StateDb {
        refresh_token: String,
        fingerprint: String,
    },
}

/// Observe the live Antigravity credential without triggering interactive OS prompts
/// (for example macOS `/usr/bin/security` Keychain dialogs during background polling),
/// returning the exact selected source so watcher and importer never diverge.
pub(crate) fn read_live_antigravity_credential_source_silent(
) -> Result<Option<LiveAntigravityCredentialSource>, String> {
    let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
    let gemini_dir = home.join(".gemini");
    let system_source = |cred: AntigravitySystemCredential| {
        let verified_email = cred.verified_email();
        let fingerprint = observation_fingerprint(&cred.refresh_token, verified_email.as_deref());
        LiveAntigravityCredentialSource::System(cred, fingerprint)
    };
    #[cfg(target_os = "windows")]
    {
        let route = desktop_storage::resolve(&gemini_dir)?;
        let credential = desktop_storage::read_selected(&gemini_dir, route, read_windows_secret)?;
        if credential.is_some() || route.unified || route.file_only {
            return Ok(credential.map(system_source));
        }
        if let Ok(db_path) = crate::modules::antigravity_paths::legacy_state_db_path() {
            if let Some(refresh_token) = read_legacy_token_if_present(
                &db_path,
                &LAST_DESKTOP_MISS,
                || {
                    let path = crate::modules::config::get_user_config().antigravity_legacy_app_path;
                    let (version, _) = crate::commands::system::cached_antigravity_switch_versions();
                    format!("{path}|{}", version.unwrap_or_default())
                },
                crate::modules::antigravity_legacy_instance::detected_auth_mode,
            ) {
                let fingerprint = observation_fingerprint(&refresh_token, None);
                return Ok(Some(LiveAntigravityCredentialSource::StateDb {
                    refresh_token,
                    fingerprint,
                }));
            }
        }
        return Ok(None);
    }

    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        {
            let route = desktop_storage::resolve(&gemini_dir)?;
            if route.unified || route.file_only {
                return Ok(read_antigravity_credential_file(&route.file(&gemini_dir))?
                    .map(system_source));
            }
        }
        let modified_at = |path: &std::path::Path| {
            std::fs::metadata(path)
                .ok()
                .and_then(|meta| meta.modified().ok())
        };
        let fallback_path = gemini_dir.join(DESKTOP_FALLBACK_FILE);
        let fallback_mtime = modified_at(&fallback_path);
        let db_path = crate::modules::db::get_db_path().ok();
        let db_mtime = db_path.as_deref().and_then(|path| {
            let wal = path.with_extension("vscdb-wal");
            match (modified_at(path), modified_at(&wal)) {
                (Some(main_ts), Some(wal_ts)) => Some(main_ts.max(wal_ts)),
                (main_ts, wal_ts) => main_ts.or(wal_ts),
            }
        });
        let prefer_db_over_fallback = !crate::commands::system::antigravity_ide_uses_shared_credentials()
            && matches!((db_mtime, fallback_mtime), (Some(db), Some(fb)) if db > fb);

        if prefer_db_over_fallback {
            if let Some(refresh_token) = db_path
                .as_deref()
                .and_then(read_state_db_refresh_token_from_path_silent)
            {
                let fingerprint = observation_fingerprint(&refresh_token, None);
                return Ok(Some(LiveAntigravityCredentialSource::StateDb {
                    refresh_token,
                    fingerprint,
                }));
            }
        }
        if let Some(cred) = read_antigravity_credential_file(&fallback_path)? {
            return Ok(Some(system_source(cred)));
        }
        Ok(db_path
            .as_deref()
            .and_then(read_state_db_refresh_token_from_path_silent)
            .map(|refresh_token| {
                let fingerprint = observation_fingerprint(&refresh_token, None);
                LiveAntigravityCredentialSource::StateDb {
                    refresh_token,
                    fingerprint,
                }
            }))
    }
}

/// Observe the live Antigravity credential without triggering interactive OS prompts
/// (for example macOS `/usr/bin/security` Keychain dialogs during background polling).
pub fn read_live_antigravity_credential_silent(
) -> Result<Option<AntigravityCredentialObservation>, String> {
    Ok(read_live_antigravity_credential_source_silent()?.map(|source| match source {
        LiveAntigravityCredentialSource::System(cred, _) => observation_from_credential(cred),
        LiveAntigravityCredentialSource::StateDb {
            refresh_token,
            fingerprint,
        } => AntigravityCredentialObservation {
            refresh_token,
            verified_email: None,
            fingerprint,
        },
    }))
}

fn read_state_db_refresh_token_from_path_silent(db_path: &std::path::Path) -> Option<String> {
    use base64::{engine::general_purpose, Engine as _};
    use rusqlite::{Connection, OpenFlags, OptionalExtension};

    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let state_data: Option<String> = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = ?",
            ["antigravityUnifiedStateSync.oauthToken"],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let encoded = state_data?.trim().to_string();
    if encoded.is_empty() {
        return None;
    }
    let blob = general_purpose::STANDARD.decode(&encoded).ok()?;
    crate::utils::protobuf::extract_refresh_token_from_unified_oauth_token(&blob)
}

fn agy_powertools_candidate_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".config").join("agy-powertools"));
    }
    if let Some(config) = dirs::config_dir() {
        dirs.push(config.join("agy-powertools"));
    }
    if let Some(data_local) = dirs::data_local_dir() {
        dirs.push(data_local.join("agy-powertools"));
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

fn file_modified_within_seconds(path: &std::path::Path, max_age_secs: u64) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    match metadata.modified().and_then(|mtime| {
        std::time::SystemTime::now()
            .duration_since(mtime)
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "clock"))
    }) {
        Ok(elapsed) => elapsed.as_secs() <= max_age_secs,
        Err(_) => true,
    }
}

pub(crate) fn is_external_switch_pending_in_dirs(dirs: &[std::path::PathBuf]) -> bool {
    const PENDING_SWITCH_MAX_AGE_SECS: u64 = 120;

    for dir in dirs {
        let pending_file = dir.join("pending-switch.json");
        if file_modified_within_seconds(&pending_file, PENDING_SWITCH_MAX_AGE_SECS) {
            return true;
        }
        let accounts_file = dir.join("accounts.json");
        if file_modified_within_seconds(&accounts_file, PENDING_SWITCH_MAX_AGE_SECS) {
            if let Ok(content) = std::fs::read_to_string(&accounts_file) {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&content) {
                    if parsed
                        .get("pendingSwitch")
                        .is_some_and(|value| !value.is_null())
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn is_external_switch_pending() -> bool {
    is_external_switch_pending_in_dirs(&agy_powertools_candidate_dirs())
}

fn path_stamp(path: &std::path::Path) -> String {
    match std::fs::metadata(path) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("1:{}:{modified}", meta.len())
        }
        Err(_) => "0".to_string(),
    }
}

#[cfg(target_os = "windows")]
fn windows_credential_stamp(user: &str) -> String {
    match read_windows_credential_record(user) {
        Ok(Some((secret, last_written))) => {
            if let Ok(cred) = parse_antigravity_system_credential(&secret) {
                let verified = cred.verified_email();
                return format!(
                    "parsed:{}",
                    observation_fingerprint(&cred.refresh_token, verified.as_deref())
                );
            }
            format!("raw:{last_written}:{}", token_fingerprint(&secret))
        }
        Ok(None) => "none".to_string(),
        Err(_) => "err".to_string(),
    }
}

// A stamp only signals a potential change. Never discover the installation here.
// The actual credential read below still verifies the version before using a legacy DB.
#[cfg(any(windows, test))]
fn legacy_db_stamp(db: &std::path::Path) -> Option<String> {
    db.is_file().then(|| {
        format!(
            "ldb={}|lwal={}",
            path_stamp(db),
            path_stamp(&db.with_extension("vscdb-wal"))
        )
    })
}

// Uninstalling Desktop can leave a profile behind. Back off only silent reads,
// never launch, switch or explicit path discovery. No credential is cached.
#[cfg(any(windows, test))]
type DesktopMiss = std::sync::Mutex<Option<(String, std::time::Instant)>>;
#[cfg(windows)]
static LAST_DESKTOP_MISS: DesktopMiss = std::sync::Mutex::new(None);

#[cfg(any(windows, test))]
fn read_legacy_token_if_present(
    db: &std::path::Path,
    last_miss: &DesktopMiss,
    installation_key: impl FnOnce() -> String,
    resolve_mode: impl FnOnce()
        -> Option<super::antigravity_legacy_instance::AntigravityDesktopAuthMode>,
) -> Option<String> {
    use super::antigravity_legacy_instance::AntigravityDesktopAuthMode;
    use std::time::{Duration, Instant};

    let stamp = legacy_db_stamp(db)?;
    let key = format!("{}|{stamp}", installation_key());
    let recent_miss = last_miss
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|(previous, at)| previous == &key && at.elapsed() < Duration::from_secs(300));
    if recent_miss {
        return None;
    }
    let mode = resolve_mode();
    *last_miss.lock().unwrap_or_else(|e| e.into_inner()) =
        mode.is_none().then(|| (key, Instant::now()));
    if mode != Some(AntigravityDesktopAuthMode::LegacyStateDb) {
        return None;
    }
    read_state_db_refresh_token_from_path_silent(db)
}

/// Build a cheap change stamp for 2-second Antigravity external-switch polling
/// without spawning external Keychain tools or making network calls.
pub fn read_antigravity_watch_stamp() -> String {
    let mut parts = Vec::new();
    let pending = is_external_switch_pending();
    parts.push(format!("pending={}", if pending { 1 } else { 0 }));

    if let Some(home) = dirs::home_dir() {
        let gemini_dir = home.join(".gemini");
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        desktop_storage::append_stamp(&gemini_dir, &mut parts);
        #[cfg(target_os = "windows")]
        if let Ok(route) = desktop_storage::resolve(&gemini_dir) {
            if !route.file_only {
                let user = if route.unified { UNIFIED_USER } else { LEGACY_USER };
                parts.push(format!("keyring={}", windows_credential_stamp(user)));
            }
        }

        parts.push(format!(
            "u={}",
            path_stamp(&gemini_dir.join("antigravity-unified-session"))
        ));
        parts.push(format!(
            "f={}",
            path_stamp(&gemini_dir.join(DESKTOP_FALLBACK_FILE))
        ));
        parts.push(format!(
            "c={}",
            path_stamp(&gemini_dir.join("antigravity-cli").join(CLI_TOKEN_FILE))
        ));
    }

    for dir in agy_powertools_candidate_dirs() {
        parts.push(format!(
            "ptp={}",
            path_stamp(&dir.join("pending-switch.json"))
        ));
        parts.push(format!("pta={}", path_stamp(&dir.join("accounts.json"))));
    }

    #[cfg(target_os = "windows")]
    if let Ok(db) = crate::modules::antigravity_paths::legacy_state_db_path() {
        parts.extend(legacy_db_stamp(&db));
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(db_path) = crate::modules::db::get_db_path() {
            parts.push(format!("db={}", path_stamp(&db_path)));
            parts.push(format!(
                "dbw={}",
                path_stamp(&db_path.with_extension("vscdb-wal"))
            ));
        }
    }

    parts.join("|")
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn read_desktop_credential(
    fallback_path: &std::path::Path,
    read_system: impl FnOnce() -> Result<Option<AntigravitySystemCredential>, String>,
) -> Result<Option<AntigravitySystemCredential>, String> {
    if let Some(credential) = read_system()? {
        return Ok(Some(credential));
    }
    read_antigravity_credential_file(fallback_path)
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
    #[test]
    fn absent_windows_profile_never_probes_version_and_new_db_and_wal_change_stamp() {
        use super::super::antigravity_legacy_instance::AntigravityDesktopAuthMode;
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.vscdb");
        let stamp = || super::legacy_db_stamp(&db);
        let miss = super::DesktopMiss::default();
        let check = |resolve: fn() -> Option<AntigravityDesktopAuthMode>| {
            super::read_legacy_token_if_present(&db, &miss, String::new, resolve)
        };
        for _ in 0..8 {
            assert!(stamp().is_none());
            assert!(check(|| panic!("version probe")).is_none());
        }
        std::fs::write(&db, []).unwrap();
        assert!(check(|| None).is_none());
        for _ in 0..8 {
            assert!(check(|| panic!("repeated discovery")).is_none());
        }
        let before = stamp();
        assert!(before.is_some());
        std::fs::write(db.with_extension("vscdb-wal"), b"changed").unwrap();
        assert_ne!(stamp(), before);
        let mut checked = false;
        assert!(
            super::read_legacy_token_if_present(&db, &miss, String::new, || {
                checked = true;
                Some(AntigravityDesktopAuthMode::SystemCredential)
            })
            .is_none()
        );
        assert!(checked);
    }

    #[test]
    fn legacy_watch_rechecks_after_install_change_and_reads_only_confirmed_legacy_tokens() {
        use super::super::antigravity_legacy_instance::AntigravityDesktopAuthMode::*;
        use crate::utils::protobuf::{create_oauth_info, create_unified_topic_entry};
        use base64::{engine::general_purpose::STANDARD, Engine};

        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("state.vscdb");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute("CREATE TABLE ItemTable(key TEXT, value TEXT)", [])
            .unwrap();
        let entry = create_unified_topic_entry(
            "oauthTokenInfoSentinelKey",
            &create_oauth_info("test", "legacy-refresh", 123),
        );
        conn.execute(
            "INSERT INTO ItemTable VALUES ('antigravityUnifiedStateSync.oauthToken', ?)",
            [STANDARD.encode(entry)],
        )
        .unwrap();
        drop(conn);

        let miss = super::DesktopMiss::default();
        let read = |path: &str, mode| {
            super::read_legacy_token_if_present(&db, &miss, || path.to_owned(), || mode)
        };
        assert_eq!(read("old", None), None);
        assert_eq!(
            read("new", Some(LegacyStateDb)).as_deref(),
            Some("legacy-refresh")
        );
        assert_eq!(read("new", Some(SystemCredential)), None);
        assert_eq!(read("new", None), None);
        miss.lock().unwrap().as_mut().unwrap().1 -= std::time::Duration::from_secs(301);
        assert_eq!(
            read("new", Some(LegacyStateDb)).as_deref(),
            Some("legacy-refresh")
        );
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


    use super::*;

    pub(super) fn account_with_id_token(id_token: Option<&str>) -> crate::models::Account {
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
    fn personal_switch_does_not_overwrite_cloud_or_flexible_tokens() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let claims = URL_SAFE_NO_PAD.encode(br#"{"aud":"884354919052-36trc1jjb3tguiac32ov6cod268c5blh.apps.googleusercontent.com"}"#);
        let unknown_claims = URL_SAFE_NO_PAD.encode(br#"{"aud":"other-client.apps.googleusercontent.com"}"#);
        let cloud_azp_claims = URL_SAFE_NO_PAD.encode(serde_json::json!({
            "azp": CLOUD_OAUTH_CLIENT_ID,
            "aud": PERSONAL_OAUTH_CLIENT_ID,
        }).to_string());
        for original in [
            serde_json::json!({"token": {}, "id_token": format!("a.{claims}.c")}),
            serde_json::json!({"token":{"scope":"https://www.googleapis.com/auth/flexible-api"}}),
            serde_json::json!({
                "token": {
                    "access_token": "old-access",
                    "token_type": "Bearer",
                    "refresh_token": "old-refresh",
                    "expiry": "2026-12-20T00:00:00Z"
                },
                "auth_method": "consumer",
                "unified": true,
                "id_token_email": "alice@example.test",
                "tier_display_name": "Pro"
            }),
            serde_json::json!({"token": {}, "unified": true, "id_token": format!("a.{unknown_claims}.c")}),
            serde_json::json!({"token": {}, "unified": true, "id_token": "not-a-jwt"}),
            serde_json::json!({"token": {}, "unified": true, "id_token": format!("a.{cloud_azp_claims}.c")}),
        ] {
            let result = switch_shared_desktop(
                dir.path(),
                &account_with_id_token(None),
                || Ok(Some(original.to_string())),
                |_| panic!("overwrote a different OAuth client"),
                || panic!("unexpected file sync"),
            );
            assert_eq!(result.unwrap_err(), "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE");
        }
    }

    #[test]
    fn personal_switch_allows_personal_client_unified_and_non_unified_slots() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let personal_azp = jwt_with_claims(&serde_json::json!({
            "azp": PERSONAL_OAUTH_CLIENT_ID,
        }));
        let personal_aud = jwt_with_claims(&serde_json::json!({
            "aud": PERSONAL_OAUTH_CLIENT_ID,
        }));
        for original in [
            serde_json::json!({
                "token": {"refresh_token": "old-refresh"},
                "auth_method": "consumer",
                "unified": true,
                "id_token": personal_azp,
            }),
            serde_json::json!({
                "token": {"refresh_token": "old-refresh"},
                "auth_method": "consumer",
                "unified": true,
                "id_token": personal_aud,
            }),
            serde_json::json!({
                "token": {"refresh_token": "old-refresh"},
                "auth_method": "consumer",
                "unified": false,
            }),
        ] {
            let slot = std::cell::RefCell::new(original.to_string());
            let synced = std::cell::Cell::new(false);
            switch_shared_desktop(
                dir.path(),
                &account_with_id_token(None),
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
            let updated: serde_json::Value = serde_json::from_str(&slot.borrow()).unwrap();
            assert_eq!(updated["token"]["refresh_token"], "fixture-refresh");
            assert!(!has_unified_oauth_client_conflict(&updated));
            assert_eq!(updated["id_token_email"], "fixture@example.com");
        }
    }

    #[test]
    fn personal_readback_failure_restores_files_and_preserves_concurrent_login() {
        use std::cell::{Cell, RefCell};
        let dir = tempfile::tempdir().unwrap();
        let fallback = dir.path().join(DESKTOP_FALLBACK_FILE);
        let cli = cli_session_path(dir.path());
        std::fs::write(&fallback, "old").unwrap();
        for concurrent in [false, true] {
            let slot = RefCell::new("old".to_owned());
            let reads = Cell::new(0);
            let result = write_antigravity_credential_payload("new", &fallback, Some(&cli), |text| {
                write_verified_personal_payload(text, || {
                    reads.set(reads.get() + 1);
                    if reads.get() == 2 {
                        if concurrent {
                            slot.replace("external".into());
                        } else {
                            return Err("read failed".into());
                        }
                    }
                    Ok(Some(slot.borrow().clone()))
                }, |value| {
                    slot.replace(value.into());
                    Ok(())
                })
            });
            assert!(result.is_err());
            assert_eq!(*slot.borrow(), if concurrent { "external" } else { "old" });
            assert_eq!(std::fs::read_to_string(&fallback).unwrap(), "old");
            assert!(!cli.exists());
        }
    }

    #[test]
    fn personal_switch_file_failure_skips_system_write() {
        let dir = tempfile::tempdir().unwrap();
        let fallback = dir.path().join(DESKTOP_FALLBACK_FILE);
        assert!(write_antigravity_credential_payload("new", &fallback, Some(dir.path()),
            |_| panic!("system write before file sync")).is_err());
        assert!(!fallback.exists());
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

    fn jwt_with_claims(claims: &serde_json::Value) -> String {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let body = URL_SAFE_NO_PAD.encode(claims.to_string());
        format!("{header}.{body}.sig")
    }

    #[test]
    fn verified_email_rejects_chimeras_and_unverified_jwt() {
        let valid_jwt = jwt_with_claims(&serde_json::json!({
            "email": "Alice@Example.test",
            "email_verified": true
        }));
        let matching = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "alice@example.test",
            "id_token": valid_jwt,
        }).to_string())
        .unwrap();
        assert_eq!(matching.verified_email().as_deref(), Some("Alice@Example.test"));

        let jwt_only_no_verified_claim = jwt_with_claims(&serde_json::json!({
            "email": "Alice@Example.test",
        }));
        let unverified_no_claim = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "alice@example.test",
            "id_token": jwt_only_no_verified_claim,
        }).to_string())
        .unwrap();
        assert_eq!(unverified_no_claim.verified_email(), None);

        let jwt_only = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token": valid_jwt,
        }).to_string())
        .unwrap();
        assert_eq!(jwt_only.verified_email().as_deref(), Some("Alice@Example.test"));

        // Bare metadata-only `id_token_email` without a verified `id_token` JWT is untrusted.
        let meta_only = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "alice@example.test",
        }).to_string())
        .unwrap();
        assert_eq!(meta_only.verified_email(), None);

        let chimera = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "bob@example.test",
            "id_token": valid_jwt,
        }).to_string())
        .unwrap();
        assert_eq!(chimera.verified_email(), None);

        let unverified_jwt = jwt_with_claims(&serde_json::json!({
            "email": "alice@example.test",
            "email_verified": false
        }));
        let unverified = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "alice@example.test",
            "id_token": unverified_jwt,
        }).to_string())
        .unwrap();
        assert_eq!(unverified.verified_email(), None);

        let malformed_jwt = parse_antigravity_system_credential(&serde_json::json!({
            "token": { "refresh_token": "rt-1" },
            "id_token_email": "alice@example.test",
            "id_token": "not-a-jwt",
        }).to_string())
        .unwrap();
        assert_eq!(malformed_jwt.verified_email(), None);
    }

    #[test]
    fn external_switch_pending_detects_active_files_and_clears() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = vec![dir.path().to_path_buf()];
        assert!(!is_external_switch_pending_in_dirs(&dirs));

        let pending_file = dir.path().join("pending-switch.json");
        std::fs::write(&pending_file, r#"{"target":"acct-1"}"#).unwrap();
        assert!(is_external_switch_pending_in_dirs(&dirs));

        std::fs::remove_file(&pending_file).unwrap();
        assert!(!is_external_switch_pending_in_dirs(&dirs));

        let accounts_file = dir.path().join("accounts.json");
        std::fs::write(&accounts_file, r#"{"pendingSwitch":{"id":"acct-1"}}"#).unwrap();
        assert!(is_external_switch_pending_in_dirs(&dirs));

        std::fs::write(&accounts_file, r#"{"pendingSwitch":null}"#).unwrap();
        assert!(!is_external_switch_pending_in_dirs(&dirs));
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

    #[test]
    fn unified_account_switch_updates_cloud_slot_and_cli_profile_format() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("antigravity-unified-session"), "").unwrap();
        let mut account = account_with_id_token(None);
        account.token.oauth_client_key =
            Some(crate::modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.into());
        account.token.granted_scopes = Some(crate::modules::oauth::FLEXIBLE_API_SCOPE.into());
        let slot = std::cell::RefCell::new(
            serde_json::json!({
                "token": {"refresh_token": "old", "scope": crate::modules::oauth::FLEXIBLE_API_SCOPE},
                "auth_method": "consumer",
                "writer_id": "keep-me"
            })
            .to_string(),
        );
        switch_shared_desktop(
            dir.path(),
            &account,
            || Ok(Some(slot.borrow().clone())),
            |value| {
                slot.replace(value.to_string());
                Ok(())
            },
            || Ok(()),
        )
        .unwrap();
        let updated: serde_json::Value = serde_json::from_str(&slot.borrow()).unwrap();
        assert_eq!(updated["unified"], true);
        assert_eq!(updated["writer_id"], "keep-me");
        assert_eq!(updated["token"]["refresh_token"], "fixture-refresh");

        // Persisted `unified: true` without id_token or token.scope must still block legacy overwrite.
        let legacy = account_with_id_token(None);
        let err = switch_shared_desktop(
            dir.path(),
            &legacy,
            || Ok(Some(slot.borrow().clone())),
            |_| panic!("legacy account must not overwrite persisted unified slot"),
            || Ok(()),
        )
        .unwrap_err();
        assert_eq!(err, "ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE");
        let after: serde_json::Value = serde_json::from_str(&slot.borrow()).unwrap();
        assert_eq!(after["unified"], true);
        assert_eq!(after["token"]["refresh_token"], "fixture-refresh");

        let cli = dir.path().join("cli");
        std::fs::create_dir_all(&cli).unwrap();
        write_cli_profile_token(&cli, &account).unwrap();
        assert!(cli.join(CLI_UNIFIED_TOKEN_FILE).is_file());
        assert!(cli.join(CLI_UNIFIED_SESSION_FILE).is_file());
        assert!(!cli.join(CLI_TOKEN_FILE).exists());

        write_cli_profile_token(&cli, &legacy).unwrap();
        assert!(cli.join(CLI_TOKEN_FILE).is_file());
        assert!(!cli.join(CLI_UNIFIED_TOKEN_FILE).exists());
        assert!(!cli.join(CLI_UNIFIED_SESSION_FILE).exists());
    }
}
