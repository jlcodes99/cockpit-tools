use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    atomic_write,
    gemini_desktop_account::{self as accounts, Index, Store},
};
use crate::models::gemini_desktop::{
    GeminiAuthSource, GeminiDesktopAccount, GeminiDesktopAccountRecord as Record,
    GeminiDesktopSessionStatus, GeminiWindowsLoginStartResponse,
};

const PROFILES_DIR: &str = "gemini_desktop_win_profiles";
const LOGIN_ROLLBACK_DIR: &str = ".login_rollback";
const MANIFEST_FILE: &str = "manifest.json";
const DEFAULT_URL: &str = "https://gemini.google.com/app";
const NATIVE_SIGN_IN_FLAG: &str = "45864641";
const MAX_SNAPSHOT_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DIR_DEPTH: usize = 5;

const SESSION_FILES: &[&str] = &[
    "Local State",
    "Preferences",
    "DIPS",
    "DIPS-wal",
    "DIPS-shm",
    "DIPS-journal",
    "Network/Cookies",
    "Network/Cookies-journal",
    "Network/Cookies-wal",
    "Network/Cookies-shm",
    "Network/Device Bound Sessions",
    "Network/Device Bound Sessions-journal",
    "Network/Device Bound Sessions-wal",
    "Network/Device Bound Sessions-shm",
    "Network/Trust Tokens",
    "Network/Trust Tokens-journal",
    "Network/Trust Tokens-wal",
    "Network/Trust Tokens-shm",
    "Network/Network Persistent State",
    "Network/TransportSecurity",
    "Shared Dictionary/db",
    "Shared Dictionary/db-journal",
    "Shared Dictionary/db-wal",
    "Shared Dictionary/db-shm",
];

const SESSION_DIRS: &[&str] = &["Local Storage", "Session Storage", "IndexedDB", "flags"];

#[derive(Serialize, Deserialize)]
struct SnapshotManifest {
    schema_version: u8,
    account_id: String,
    captured_at: i64,
    active_account_id: Option<String>,
    last_account_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveAccountPointer {
    active_account_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LiveWebSession {
    pub active_account_id: Option<String>,
    pub email: Option<String>,
    pub gaia_id: Option<String>,
    pub has_auth_cookies: bool,
    pub cookies_locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WebSessionIdentity {
    pub email: Option<String>,
    pub gaia_id: Option<String>,
    pub display_name: Option<String>,
    pub profile_photo_url: Option<String>,
}

pub(crate) fn appdata_gemini_dir() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|dir| dir.join("Gemini"))
        .ok_or_else(|| "GEMINI_DESKTOP_APPDATA_UNAVAILABLE".into())
}

pub(crate) fn profiles_root(store_root: &Path) -> PathBuf {
    store_root.join(PROFILES_DIR)
}

pub(crate) fn profile_dir(store_root: &Path, account_id: &str) -> Result<PathBuf, String> {
    Ok(profiles_root(store_root).join(accounts::uuid(account_id)?))
}

fn login_rollback_dir(store_root: &Path) -> PathBuf {
    profiles_root(store_root).join(LOGIN_ROLLBACK_DIR)
}

pub(crate) fn has_saved_profile(store_root: &Path, account_id: &str) -> bool {
    profile_dir(store_root, account_id)
        .map(|dir| dir.join(MANIFEST_FILE).is_file())
        .unwrap_or(false)
}

pub(crate) fn remove_saved_profile(store_root: &Path, account_id: &str) {
    if let Ok(dir) = profile_dir(store_root, account_id) {
        let _ = fs::remove_dir_all(dir);
    }
}

fn is_safe_entry(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}

fn ensure_safe_existing_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && is_safe_entry(&meta) => Ok(true),
        Ok(_) => Err("GEMINI_LOCAL_UNSAFE_DIRECTORY".into()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("GEMINI_LOCAL_READ: {err}")),
    }
}

fn flag_cache_key(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "default".into();
    }
    if trimmed.len() <= 64
        && trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return trimmed.to_owned();
    }
    format!("{:x}", Sha256::digest(trimmed.as_bytes()))[..24].to_owned()
}

pub(crate) fn parse_active_account(appdata: &Path) -> Result<Option<String>, String> {
    let pointer_path = appdata.join("flags").join("active_account.json");
    let meta = match fs::symlink_metadata(&pointer_path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("GEMINI_LOCAL_READ: {err}")),
    };
    if !meta.is_file() || !is_safe_entry(&meta) || meta.len() > 64 * 1024 {
        return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
    }
    let raw = fs::read(&pointer_path).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
    let parsed: ActiveAccountPointer = match serde_json::from_slice(&raw) {
        Ok(parsed) => parsed,
        Err(_) => return Ok(None),
    };
    Ok(parsed
        .active_account_id
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && !id.eq_ignore_ascii_case("default")))
}

fn probe_google_cookies(cookies_path: &Path) -> Result<(bool, bool), String> {
    let meta = match fs::symlink_metadata(cookies_path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok((false, false)),
        Err(err) => return Err(format!("GEMINI_LOCAL_READ: {err}")),
    };
    if !meta.is_file() || !is_safe_entry(&meta) {
        return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
    }
    if meta.len() == 0 {
        return Ok((false, false));
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = match Connection::open_with_flags(cookies_path, flags) {
        Ok(conn) => conn,
        Err(_) => return Ok((false, true)),
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(150));
    let query = "SELECT EXISTS(
        SELECT 1 FROM cookies
        WHERE (host_key LIKE '%google.com')
          AND name IN ('SID', '__Secure-1PSID', '__Secure-3PSID', 'LSID', 'HSID', 'SSID')
    )";
    match conn.query_row(query, [], |row| row.get::<_, i64>(0)) {
        Ok(found) => Ok((found != 0, false)),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if matches!(
                err.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            ) =>
        {
            Ok((false, true))
        }
        Err(_) => Ok((false, false)),
    }
}

pub(crate) fn inspect_live_session(appdata: &Path) -> Result<Option<LiveWebSession>, String> {
    if !ensure_safe_existing_dir(appdata)? {
        return Ok(None);
    }
    let active_account_id = parse_active_account(appdata)?;
    let (has_auth_cookies, cookies_locked) =
        probe_google_cookies(&appdata.join("Network").join("Cookies"))?;
    let has_local_state = fs::symlink_metadata(appdata.join("Local State"))
        .map(|meta| meta.is_file() && is_safe_entry(&meta))
        .unwrap_or(false);
    if active_account_id.is_none() && !has_auth_cookies && !(cookies_locked && has_local_state) {
        return Ok(None);
    }
    let mut email = None;
    let mut gaia_id = None;
    if let Some(active) = active_account_id.as_deref() {
        if active.contains('@') {
            email = Some(active.to_owned());
        } else if active.len() >= 5 && active.bytes().all(|byte| byte.is_ascii_digit()) {
            gaia_id = Some(active.to_owned());
        }
    }
    Ok(Some(LiveWebSession {
        active_account_id,
        email,
        gaia_id,
        has_auth_cookies,
        cookies_locked,
    }))
}

fn matches_session_identity(account: &GeminiDesktopAccount, session: &LiveWebSession) -> bool {
    if let (Some(left), Some(right)) = (account.gaia_id.as_deref(), session.gaia_id.as_deref()) {
        if !left.is_empty() {
            return left == right;
        }
    }
    if let Some(session_email) = session.email.as_deref() {
        if accounts::email_matches(account.email.as_deref(), Some(session_email)) {
            return true;
        }
    }
    if let Some(raw) = session.active_account_id.as_deref() {
        if account
            .email
            .as_deref()
            .is_some_and(|email| flag_cache_key(email) == raw)
            || account
                .gaia_id
                .as_deref()
                .is_some_and(|gaia| flag_cache_key(gaia) == raw || gaia == raw)
        {
            return true;
        }
    }
    false
}

fn resolve_live_session_owner(index: &Index, session: &LiveWebSession) -> Option<String> {
    if session.active_account_id.is_some() {
        let mut matched = index
            .accounts
            .values()
            .filter(|row| matches_session_identity(&row.view, session));
        if let Some(first) = matched.next() {
            if matched.next().is_none() {
                return Some(first.view.id.clone());
            }
            return None;
        }
        if session.gaia_id.is_some() || session.email.is_some() {
            return None;
        }
    }
    index
        .current_account_id
        .as_ref()
        .filter(|id| index.accounts.contains_key(*id))
        .cloned()
}

fn read_last_account_url(appdata: &Path) -> Option<String> {
    let settings_path = appdata.join("settings.json");
    let raw = fs::read_to_string(settings_path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .get("lastAccountUrl")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://gemini.google.com"))
        .map(str::to_owned)
}

fn write_last_account_url(appdata: &Path, url: Option<&str>) -> Result<(), String> {
    let settings_path = appdata.join("settings.json");
    if !settings_path.exists() && url.is_none() {
        return Ok(());
    }
    let mut root = match fs::read_to_string(&settings_path) {
        Ok(content) => serde_json::from_str::<serde_json::Value>(&content)
            .unwrap_or_else(|_| serde_json::json!({})),
        Err(err) if err.kind() == ErrorKind::NotFound => serde_json::json!({}),
        Err(err) => return Err(format!("GEMINI_LOCAL_READ: {err}")),
    };
    let Some(obj) = root.as_object_mut() else {
        return Ok(());
    };
    let target_url = url
        .filter(|candidate| candidate.starts_with("https://gemini.google.com"))
        .unwrap_or(DEFAULT_URL);
    obj.insert(
        "lastAccountUrl".to_owned(),
        serde_json::Value::String(target_url.to_owned()),
    );
    fs::create_dir_all(appdata).map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    let serialized =
        serde_json::to_string_pretty(&root).map_err(|_| "GEMINI_LOCAL_SETTINGS_INVALID")?;
    atomic_write::write_string_atomic(&settings_path, &serialized)
}

fn copy_regular_file(src: &Path, dst: &Path) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(src) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(format!("GEMINI_LOCAL_READ: {err}")),
    };
    if !meta.is_file() || !is_safe_entry(&meta) || meta.len() > MAX_SNAPSHOT_FILE_BYTES {
        return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    }
    let bytes = fs::read(src).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
    atomic_write::write_bytes_atomic(dst, &bytes)?;
    Ok(true)
}

fn copy_dir_bounded(src: &Path, dst: &Path, depth: usize) -> Result<bool, String> {
    if depth > MAX_DIR_DEPTH {
        return Ok(false);
    }
    if !ensure_safe_existing_dir(src)? {
        return Ok(false);
    }
    fs::create_dir_all(dst).map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    for entry in fs::read_dir(src).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))? {
        let entry = entry.map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
        let child_src = entry.path();
        let meta =
            fs::symlink_metadata(&child_src).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
        if !is_safe_entry(&meta) {
            continue;
        }
        let child_dst = dst.join(entry.file_name());
        if meta.is_dir() {
            let _ = copy_dir_bounded(&child_src, &child_dst, depth + 1)?;
        } else if meta.is_file() && meta.len() <= MAX_SNAPSHOT_FILE_BYTES {
            let _ = copy_regular_file(&child_src, &child_dst)?;
        }
    }
    Ok(true)
}

fn copy_session_tree(src_root: &Path, dst_root: &Path) -> Result<(), String> {
    fs::create_dir_all(dst_root).map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    for rel in SESSION_FILES {
        let _ = copy_regular_file(&src_root.join(rel), &dst_root.join(rel))?;
    }
    for rel in SESSION_DIRS {
        let _ = copy_dir_bounded(&src_root.join(rel), &dst_root.join(rel), 0)?;
    }
    Ok(())
}

fn clear_session_tree(appdata: &Path) -> Result<(), String> {
    if !ensure_safe_existing_dir(appdata)? {
        return Ok(());
    }
    for rel in SESSION_FILES {
        let target = appdata.join(rel);
        match fs::symlink_metadata(&target) {
            Ok(meta) if is_safe_entry(&meta) && meta.is_file() => {
                let _ = fs::remove_file(&target);
            }
            Ok(_) => return Err("GEMINI_LOCAL_UNSAFE_FILE".into()),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(format!("GEMINI_LOCAL_REMOVE: {err}")),
        }
    }
    for rel in SESSION_DIRS {
        let target = appdata.join(rel);
        match fs::symlink_metadata(&target) {
            Ok(meta) if is_safe_entry(&meta) && meta.is_dir() => {
                fs::remove_dir_all(&target).map_err(|err| format!("GEMINI_LOCAL_REMOVE: {err}"))?;
            }
            Ok(_) => return Err("GEMINI_LOCAL_UNSAFE_DIRECTORY".into()),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(format!("GEMINI_LOCAL_REMOVE: {err}")),
        }
    }
    Ok(())
}

fn wiz_payload_enables_native_sign_in(raw_wiz: Option<&str>) -> bool {
    let Some(raw) = raw_wiz else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|val| val.get("flags")?.get(NATIVE_SIGN_IN_FLAG)?.as_bool())
        .unwrap_or(false)
}

pub(crate) fn sanitize_flags_dir(appdata: &Path) -> Result<(), String> {
    let flags_dir = appdata.join("flags");
    if !ensure_safe_existing_dir(&flags_dir)? {
        return Ok(());
    }
    for entry in fs::read_dir(&flags_dir).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))? {
        let entry = entry.map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json")
            || path.file_name().and_then(|name| name.to_str()) == Some("active_account.json")
        {
            continue;
        }
        let meta =
            fs::symlink_metadata(&path).map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
        if !meta.is_file() || !is_safe_entry(&meta) || meta.len() > MAX_SNAPSHOT_FILE_BYTES {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&content) else {
            continue;
        };
        let server_enabled =
            wiz_payload_enables_native_sign_in(parsed.get("rawWizPayload").and_then(|v| v.as_str()));
        if !server_enabled
            && parsed
                .get("flags")
                .and_then(|f| f.get(NATIVE_SIGN_IN_FLAG))
                .and_then(|v| v.as_bool())
                == Some(true)
        {
            if let Some(flags_map) = parsed.get_mut("flags").and_then(|f| f.as_object_mut()) {
                flags_map.insert(NATIVE_SIGN_IN_FLAG.to_owned(), serde_json::Value::Bool(false));
                if let Ok(updated) = serde_json::to_string_pretty(&parsed) {
                    let _ = atomic_write::write_string_atomic(&path, &updated);
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn save_snapshot(
    appdata: &Path,
    store_root: &Path,
    account_id: &str,
    active_account_id: Option<String>,
) -> Result<i64, String> {
    let target = profile_dir(store_root, account_id)?;
    let root = profiles_root(store_root);
    fs::create_dir_all(&root).map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    let staging = root.join(format!(".staging-{}", Uuid::new_v4()));
    let result = (|| {
        copy_session_tree(appdata, &staging)?;
        let captured_at = accounts::now();
        let manifest = SnapshotManifest {
            schema_version: 1,
            account_id: account_id.to_owned(),
            captured_at,
            active_account_id,
            last_account_url: read_last_account_url(appdata),
        };
        let encoded = serde_json::to_string_pretty(&manifest)
            .map_err(|_| "GEMINI_LOCAL_MANIFEST_INVALID")?;
        atomic_write::write_string_atomic(&staging.join(MANIFEST_FILE), &encoded)?;
        let previous = root.join(format!(".old-{}", Uuid::new_v4()));
        if target.exists() {
            fs::rename(&target, &previous)
                .map_err(|err| format!("GEMINI_LOCAL_SNAPSHOT_COMMIT: {err}"))?;
        }
        if let Err(err) = fs::rename(&staging, &target) {
            if previous.exists() {
                let _ = fs::rename(&previous, &target);
            }
            return Err(format!("GEMINI_LOCAL_SNAPSHOT_COMMIT: {err}"));
        }
        if previous.exists() {
            let _ = fs::remove_dir_all(&previous);
        }
        Ok(captured_at)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

fn read_manifest(snapshot_dir: &Path) -> Result<SnapshotManifest, String> {
    let raw = fs::read_to_string(snapshot_dir.join(MANIFEST_FILE))
        .map_err(|err| format!("GEMINI_LOCAL_READ: {err}"))?;
    serde_json::from_str(&raw).map_err(|_| "GEMINI_LOCAL_MANIFEST_INVALID".into())
}

fn apply_profile_with_rollback(
    appdata: &Path,
    store_root: &Path,
    snapshot_dir: Option<&Path>,
) -> Result<(), String> {
    let root = profiles_root(store_root);
    fs::create_dir_all(&root).map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
    let backup = root.join(format!(".rollback-{}", Uuid::new_v4()));
    let previous_url = read_last_account_url(appdata);
    let had_appdata = ensure_safe_existing_dir(appdata)?;
    if had_appdata {
        copy_session_tree(appdata, &backup)?;
    }
    let apply_result = (|| {
        clear_session_tree(appdata)?;
        if let Some(src) = snapshot_dir {
            let manifest = read_manifest(src)?;
            copy_session_tree(src, appdata)?;
            sanitize_flags_dir(appdata)?;
            write_last_account_url(appdata, manifest.last_account_url.as_deref())?;
        } else {
            fs::create_dir_all(appdata.join("flags"))
                .map_err(|err| format!("GEMINI_LOCAL_DIRECTORY_CREATE: {err}"))?;
            atomic_write::write_string_atomic(
                &appdata.join("flags").join("active_account.json"),
                "{\n  \"activeAccountId\": \"default\"\n}\n",
            )?;
            write_last_account_url(appdata, Some(DEFAULT_URL))?;
        }
        Ok(())
    })();
    if apply_result.is_err() {
        let _ = clear_session_tree(appdata);
        if had_appdata && backup.exists() {
            let _ = copy_session_tree(&backup, appdata);
            let _ = write_last_account_url(appdata, previous_url.as_deref());
        }
    }
    let _ = fs::remove_dir_all(&backup);
    apply_result
}

pub(crate) fn decrypt_chromium_v10_cookie(
    master_key: &[u8; 32],
    host_key: &str,
    encrypted_value: &[u8],
) -> Option<String> {
    if !encrypted_value.starts_with(b"v10") || encrypted_value.len() < 3 + 12 + 16 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(master_key).ok()?;
    let nonce = Nonce::from_slice(&encrypted_value[3..15]);
    let plaintext = cipher.decrypt(nonce, &encrypted_value[15..]).ok()?;
    let domain_digest = Sha256::digest(host_key.as_bytes());
    let body = if plaintext.len() >= 32 && plaintext[..32] == domain_digest[..] {
        &plaintext[32..]
    } else {
        &plaintext[..]
    };
    String::from_utf8(body.to_vec())
        .ok()
        .filter(|val| !val.is_empty())
}

pub(crate) fn parse_list_accounts_response(
    raw: &str,
    preferred_gaia_id: Option<&str>,
) -> Option<WebSessionIdentity> {
    let start = raw.find('[')?;
    let parsed: serde_json::Value = serde_json::from_str(&raw[start..]).ok()?;
    let mut candidates = Vec::new();
    collect_gaia_entries(&parsed, &mut candidates);
    if candidates.is_empty() {
        return None;
    }
    if let Some(target_gaia) = preferred_gaia_id.filter(|id| !id.is_empty()) {
        if let Some(matched) = candidates
            .iter()
            .find(|item| item.gaia_id.as_deref() == Some(target_gaia))
        {
            return Some(matched.clone());
        }
    }
    candidates.into_iter().next()
}

fn collect_gaia_entries(value: &serde_json::Value, out: &mut Vec<WebSessionIdentity>) {
    let Some(arr) = value.as_array() else {
        return;
    };
    if arr.first().and_then(serde_json::Value::as_str) == Some("gaia.l.a") {
        let display_name = arr
            .get(2)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let email = arr
            .get(3)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| s.contains('@'))
            .map(str::to_owned);
        let profile_photo_url = arr
            .get(4)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("https://"))
            .map(str::to_owned);
        let gaia_id = arr
            .get(10)
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                arr.iter().skip(5).find_map(|item| {
                    item.as_str()
                        .filter(|s| s.len() >= 5 && s.bytes().all(|b| b.is_ascii_digit()))
                })
            })
            .map(str::to_owned);
        if email.is_some() || gaia_id.is_some() {
            out.push(WebSessionIdentity {
                email,
                gaia_id,
                display_name,
                profile_photo_url,
            });
        }
        return;
    }
    for child in arr {
        collect_gaia_entries(child, out);
    }
}

fn extract_json_string_after(haystack: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let pos = haystack.find(&needle)?;
    let rest = haystack[pos + needle.len()..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut de = serde_json::Deserializer::from_str(rest);
    String::deserialize(&mut de)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub(crate) fn parse_wiz_identity(html: &str) -> WebSessionIdentity {
    let email = extract_json_string_after(html, "oPEP7c").filter(|s| s.contains('@'));
    let gaia_id = extract_json_string_after(html, "S06Grb")
        .filter(|s| s.len() >= 5 && s.bytes().all(|b| b.is_ascii_digit()));
    WebSessionIdentity {
        email,
        gaia_id,
        display_name: None,
        profile_photo_url: None,
    }
}

pub(crate) fn prepare_clean_login_slot(store: &Store, appdata: &Path) -> Result<bool, String> {
    let _lock = store.lock()?;
    let mut index = store.index()?;
    let rollback = login_rollback_dir(&store.root);

    if let Some(session) = inspect_live_session(appdata)? {
        if !session.cookies_locked && (session.has_auth_cookies || session.active_account_id.is_some())
        {
            if let Some(owner_id) = resolve_live_session_owner(&index, &session) {
                if let Ok(captured) = save_snapshot(
                    appdata,
                    &store.root,
                    &owner_id,
                    session.active_account_id.clone(),
                ) {
                    if let Ok(mut record) = store.read_from(&index, &owner_id) {
                        record.windows_web_session_captured_at = Some(captured);
                        let _ = store.save(&mut index, record);
                    }
                }
            }
            let _ = fs::remove_dir_all(&rollback);
            copy_session_tree(appdata, &rollback)?;
            if let Some(url) = read_last_account_url(appdata) {
                let _ = atomic_write::write_string_atomic(&rollback.join(".last_url"), &url);
            }
        }
    }

    apply_profile_with_rollback(appdata, &store.root, None)?;
    Ok(rollback.exists())
}

pub(crate) fn restore_login_rollback(store_root: &Path, appdata: &Path) {
    let rollback = login_rollback_dir(store_root);
    if !rollback.exists() {
        return;
    }
    let last_url = fs::read_to_string(rollback.join(".last_url"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if clear_session_tree(appdata).is_ok() {
        let _ = copy_session_tree(&rollback, appdata);
        let _ = sanitize_flags_dir(appdata);
        let _ = write_last_account_url(appdata, last_url.as_deref());
    }
    let _ = fs::remove_dir_all(&rollback);
}

pub(crate) fn commit_logged_in_web_session(
    store: &Store,
    appdata: &Path,
    target_id: Option<&str>,
    resolved: WebSessionIdentity,
) -> Result<GeminiDesktopAccount, String> {
    let session = inspect_live_session(appdata)?.ok_or("GEMINI_LOCAL_ACCOUNT_NOT_FOUND")?;
    if session.cookies_locked {
        return Err("GEMINI_LOCAL_STATE_CHANGED_RETRY".into());
    }
    if !session.has_auth_cookies && session.active_account_id.is_none() {
        return Err("GEMINI_LOCAL_ACCOUNT_NOT_FOUND".into());
    }

    let _lock = store.lock()?;
    let mut index = store.index()?;
    let now = accounts::now();

    let email = resolved.email.or_else(|| session.email.clone());
    let gaia_id = resolved.gaia_id.or_else(|| session.gaia_id.clone());
    let hosted_domain = email
        .as_deref()
        .and_then(|addr| addr.split_once('@'))
        .map(|(_, domain)| domain.trim().to_lowercase())
        .filter(|domain| !domain.is_empty() && domain != "gmail.com" && domain != "googlemail.com");
    let display_name = resolved.display_name.or_else(|| {
        if email.is_none() {
            Some(
                gaia_id
                    .as_deref()
                    .or(session.active_account_id.as_deref())
                    .map(|id| format!("Gemini ({id})"))
                    .unwrap_or_else(|| "Gemini Desktop".to_owned()),
            )
        } else {
            None
        }
    });

    let mut incoming = Record {
        account: GeminiDesktopAccount {
            email,
            gaia_id,
            display_name,
            profile_photo_url: resolved.profile_photo_url,
            hosted_domain,
            auth_source: GeminiAuthSource::LocalClient,
            pending_oauth: false,
            needs_reauth: false,
            reauth_reason: None,
            created_at: now,
            last_used_at: Some(now),
            last_switched_at: Some(now),
            ..Default::default()
        },
        windows_web_session_captured_at: Some(now),
        ..Default::default()
    };

    let upserted = store.upsert_in_index(&mut index, incoming.clone(), target_id)?;
    let captured = save_snapshot(
        appdata,
        &store.root,
        &upserted.id,
        session.active_account_id,
    )?;
    incoming = store.read_from(&index, &upserted.id)?;
    incoming.windows_web_session_captured_at = Some(captured);
    incoming.account.pending_oauth = false;
    incoming.account.needs_reauth = false;
    incoming.account.reauth_reason = None;
    incoming.account.last_used_at = Some(now);
    incoming.account.last_switched_at = Some(now);
    index.current_account_id = Some(upserted.id.clone());
    let saved = store.save(&mut index, incoming)?;
    let _ = fs::remove_dir_all(login_rollback_dir(&store.root));
    Ok(saved)
}

pub(crate) fn switch_web_session(
    store: &Store,
    appdata: &Path,
    initial: &Record,
    refreshed: Record,
) -> Result<(GeminiDesktopAccount, String, GeminiDesktopSessionStatus), String> {
    let _lock = store.lock()?;
    let mut index = store.index()?;
    let target_id = initial.account.id.clone();
    let mut current = store.read_from(&index, &target_id)?;
    if !accounts::same_credentials(initial, &current) {
        return Err("GEMINI_ACCOUNT_CHANGED_RETRY".into());
    }

    let live = inspect_live_session(appdata)?;
    let live_owner = live
        .as_ref()
        .and_then(|session| resolve_live_session_owner(&index, session));

    if let (Some(session), Some(owner_id)) = (&live, &live_owner) {
        if !session.cookies_locked && (session.has_auth_cookies || session.active_account_id.is_some())
        {
            let captured_at = save_snapshot(
                appdata,
                &store.root,
                owner_id,
                session.active_account_id.clone(),
            )?;
            if owner_id == &target_id {
                current.windows_web_session_captured_at = Some(captured_at);
            } else if let Ok(mut outgoing) = store.read_from(&index, owner_id) {
                outgoing.windows_web_session_captured_at = Some(captured_at);
                let _ = store.save(&mut index, outgoing)?;
            }
        }
    }

    let live_is_authenticated_target = live_owner.as_deref() == Some(target_id.as_str())
        && live
            .as_ref()
            .is_some_and(|s| s.has_auth_cookies || s.active_account_id.is_some());

    if live_is_authenticated_target {
        sanitize_flags_dir(appdata)?;
    } else if has_saved_profile(&store.root, &target_id) {
        let snapshot = profile_dir(&store.root, &target_id)?;
        apply_profile_with_rollback(appdata, &store.root, Some(&snapshot))?;
        if current.windows_web_session_captured_at.is_none() {
            current.windows_web_session_captured_at = Some(accounts::now());
        }
    } else {
        return Err("GEMINI_WINDOWS_SESSION_AUTH_REQUIRED".into());
    }

    current.access_token = refreshed.access_token;
    current.refresh_token = refreshed.refresh_token;
    current.id_token = refreshed.id_token;
    current.expiry_timestamp = refreshed.expiry_timestamp;
    current.scopes = refreshed.scopes;
    current.account.needs_reauth = false;
    current.account.reauth_reason = None;
    let now = accounts::now();
    current.account.last_switched_at = Some(now);
    current.account.last_used_at = Some(now);
    index.current_account_id = Some(target_id);
    let alias = current
        .account
        .user_alias
        .clone()
        .unwrap_or_else(|| "web".to_owned());
    let saved = store.save(&mut index, current)?;
    Ok((saved, alias, GeminiDesktopSessionStatus::Established))
}

#[cfg(target_os = "windows")]
mod win_runtime {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::{
        sync::LazyLock,
        time::{Duration, Instant},
    };
    use tokio::sync::Mutex;
    use windows::Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::{
            CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };

    const LOGIN_TTL: Duration = Duration::from_secs(600);
    const LIST_ACCOUNTS_URL: &str =
        "https://accounts.google.com/ListAccounts?gpsia=1&source=ogb&mo=1&origin=https://gemini.google.com";
    const AUTH_COOKIE_NAMES: &[&str] = &[
        "SID",
        "HSID",
        "SSID",
        "APISID",
        "SAPISID",
        "__Secure-1PSID",
        "__Secure-3PSID",
        "__Secure-1PAPISID",
        "__Secure-3PAPISID",
        "__Secure-1PSIDTS",
        "__Secure-3PSIDTS",
        "OSID",
        "LSID",
    ];

    enum LoginPhase {
        Waiting,
        Completing,
        Completed(GeminiDesktopAccount),
    }

    struct LoginSession {
        info: GeminiWindowsLoginStartResponse,
        deadline: Instant,
        phase: LoginPhase,
    }

    static ACTIVE_LOGIN: LazyLock<Mutex<Option<LoginSession>>> = LazyLock::new(Default::default);

    fn unseal_dpapi_master_key(local_state_path: &Path) -> Option<[u8; 32]> {
        let raw = fs::read_to_string(local_state_path).ok()?;
        let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let encoded = parsed
            .get("os_crypt")?
            .get("encrypted_key")?
            .as_str()?;
        let decoded = STANDARD.decode(encoded.trim()).ok()?;
        let payload = decoded.strip_prefix(b"DPAPI")?;
        if payload.is_empty() {
            return None;
        }
        let input = CRYPT_INTEGER_BLOB {
            cbData: payload.len() as u32,
            pbData: payload.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
            .ok()?;
            if output.pbData.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let key = <[u8; 32]>::try_from(&slice[..]).ok();
            for byte in slice {
                std::ptr::write_volatile(byte, 0);
            }
            let _ = LocalFree(HLOCAL(output.pbData.cast()));
            key
        }
    }

    fn extract_google_cookie_header(appdata: &Path) -> Option<String> {
        let mut master_key = unseal_dpapi_master_key(&appdata.join("Local State"))?;
        let cookies_path = appdata.join("Network").join("Cookies");
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let result = (|| -> Option<String> {
            let conn = Connection::open_with_flags(&cookies_path, flags).ok()?;
            let _ = conn.busy_timeout(Duration::from_millis(200));
            let mut stmt = conn
                .prepare(
                    "SELECT host_key, name, value, encrypted_value FROM cookies WHERE host_key LIKE '%google.com'",
                )
                .ok()?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Vec<u8>>(3)?,
                    ))
                })
                .ok()?;
            let mut pairs = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for row in rows.flatten() {
                let (host_key, name, plain, enc) = row;
                if !AUTH_COOKIE_NAMES.contains(&name.as_str()) || !seen.insert(name.clone()) {
                    continue;
                }
                let val = if !plain.is_empty() {
                    Some(plain)
                } else {
                    decrypt_chromium_v10_cookie(&master_key, &host_key, &enc)
                };
                if let Some(v) = val.filter(|s| !s.is_empty()) {
                    pairs.push(format!("{name}={v}"));
                }
            }
            (!pairs.is_empty()).then(|| pairs.join("; "))
        })();
        for byte in &mut master_key {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        result
    }

    async fn resolve_identity_online(
        appdata: PathBuf,
        preferred_gaia_id: Option<String>,
    ) -> WebSessionIdentity {
        let cookie_appdata = appdata.clone();
        let Ok(Some(cookie_header)) =
            tokio::task::spawn_blocking(move || extract_google_cookie_header(&cookie_appdata)).await
        else {
            return WebSessionIdentity::default();
        };
        let Ok(http) = crate::modules::gemini_desktop_oauth::client(None).await else {
            return WebSessionIdentity::default();
        };
        let lookup = async {
            if let Ok(resp) = http
                .post(LIST_ACCOUNTS_URL)
                .header(reqwest::header::COOKIE, &cookie_header)
                .header(reqwest::header::ORIGIN, "https://gemini.google.com")
                .header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded;charset=utf-8",
                )
                .body(" ")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(body) = resp.text().await {
                        if let Some(identity) =
                            parse_list_accounts_response(&body, preferred_gaia_id.as_deref())
                        {
                            if identity.email.is_some() {
                                return identity;
                            }
                        }
                    }
                }
            }
            if let Ok(resp) = http
                .get(DEFAULT_URL)
                .header(reqwest::header::COOKIE, &cookie_header)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(html) = resp.text().await {
                        return parse_wiz_identity(&html);
                    }
                }
            }
            WebSessionIdentity::default()
        };
        tokio::time::timeout(Duration::from_secs(5), lookup)
            .await
            .unwrap_or_default()
    }

    async fn rollback_clean_slot() {
        if let Ok(_permit) = crate::modules::gemini_desktop_switch::acquire().await {
            let _ = tokio::task::spawn_blocking(|| {
                let _ = crate::modules::gemini_desktop_client::native::stop_if_running();
                if let (Ok(store), Ok(appdata)) = (Store::open(), appdata_gemini_dir()) {
                    restore_login_rollback(&store.root, &appdata);
                }
            })
            .await;
        }
    }

    pub(crate) async fn start(
        target_account_id: Option<String>,
    ) -> Result<GeminiWindowsLoginStartResponse, String> {
        let _permit = crate::modules::gemini_desktop_switch::begin()?;
        let target_id = target_account_id
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty());
        if let Some(ref id) = target_id {
            let check_id = id.clone();
            accounts::blocking(move |store| store.summary(&check_id).map(|_| ())).await?;
        }

        crate::modules::gemini_desktop_client::probe(|| {
            crate::modules::gemini_desktop_client::native::app_path()
                .map(|_| ())
                .ok_or_else(|| "GEMINI_DESKTOP_NOT_FOUND".to_string())
        })
        .await?;

        let stopped = tokio::task::spawn_blocking(
            crate::modules::gemini_desktop_client::native::stop_if_running,
        );
        tokio::time::timeout(Duration::from_secs(6), stopped)
            .await
            .map_err(|_| "GEMINI_DESKTOP_TERMINATE_TIMEOUT")?
            .map_err(|_| "GEMINI_SWITCH_TASK_FAILED")??;

        accounts::blocking(|store| {
            let appdata = appdata_gemini_dir()?;
            prepare_clean_login_slot(&store, &appdata).map(|_| ())
        })
        .await?;

        if let Err(err) = crate::modules::gemini_desktop_client::open_account_picker().await {
            let _ = accounts::blocking(|store| {
                if let Ok(appdata) = appdata_gemini_dir() {
                    restore_login_rollback(&store.root, &appdata);
                }
                Ok(())
            })
            .await;
            return Err(err);
        }

        let info = GeminiWindowsLoginStartResponse {
            login_id: Uuid::new_v4().to_string(),
            expires_at: accounts::now() + LOGIN_TTL.as_secs() as i64,
            target_account_id: target_id,
        };
        let mut guard = ACTIVE_LOGIN.lock().await;
        *guard = Some(LoginSession {
            info: info.clone(),
            deadline: Instant::now() + LOGIN_TTL,
            phase: LoginPhase::Waiting,
        });
        Ok(info)
    }

    pub(crate) async fn complete(login_id: &str) -> Result<GeminiDesktopAccount, String> {
        let target_account_id = {
            let mut guard = ACTIVE_LOGIN.lock().await;
            let Some(session) = guard.as_mut() else {
                return Err("GEMINI_OAUTH_SESSION_EXPIRED".into());
            };
            if session.info.login_id != login_id {
                return Err("GEMINI_OAUTH_SESSION_EXPIRED".into());
            }
            if Instant::now() >= session.deadline {
                *guard = None;
                drop(guard);
                rollback_clean_slot().await;
                return Err("GEMINI_OAUTH_SESSION_EXPIRED".into());
            }
            match &session.phase {
                LoginPhase::Completed(account) => return Ok(account.clone()),
                LoginPhase::Completing => return Err("GEMINI_OAUTH_EXCHANGE_IN_PROGRESS".into()),
                LoginPhase::Waiting => session.info.target_account_id.clone(),
            }
        };

        let probe_state = tokio::task::spawn_blocking(|| -> Result<(PathBuf, Option<String>, bool, bool), String> {
            let appdata = appdata_gemini_dir()?;
            let active = parse_active_account(&appdata)?;
            let running = !crate::modules::gemini_desktop_client::native::running_pids().is_empty();
            let has_cookies = if active.is_none() && !running {
                probe_google_cookies(&appdata.join("Network").join("Cookies"))?.0
            } else {
                false
            };
            Ok((appdata, active, running, has_cookies))
        })
        .await
        .map_err(|_| "GEMINI_SWITCH_TASK_FAILED".to_string())??;

        let (appdata, active_id, was_running, has_unlocked_cookies) = probe_state;
        if active_id.is_none() && !has_unlocked_cookies {
            if was_running {
                return Err("GEMINI_OAUTH_CALLBACK_PENDING".into());
            }
            {
                let mut guard = ACTIVE_LOGIN.lock().await;
                if guard
                    .as_ref()
                    .is_some_and(|s| s.info.login_id == login_id)
                {
                    *guard = None;
                }
            }
            rollback_clean_slot().await;
            return Err("GEMINI_WINDOWS_LOGIN_WINDOW_CLOSED".into());
        }

        {
            let mut guard = ACTIVE_LOGIN.lock().await;
            let Some(session) = guard.as_mut() else {
                return Err("GEMINI_OAUTH_SESSION_EXPIRED".into());
            };
            if session.info.login_id != login_id {
                return Err("GEMINI_OAUTH_SESSION_EXPIRED".into());
            }
            if matches!(session.phase, LoginPhase::Completing) {
                return Err("GEMINI_OAUTH_EXCHANGE_IN_PROGRESS".into());
            }
            session.phase = LoginPhase::Completing;
        }

        if was_running {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let finalize_result: Result<GeminiDesktopAccount, String> = async {
            let _permit = crate::modules::gemini_desktop_switch::acquire().await?;
            let stopped = tokio::task::spawn_blocking(
                crate::modules::gemini_desktop_client::native::stop_if_running,
            );
            tokio::time::timeout(Duration::from_secs(6), stopped)
                .await
                .map_err(|_| "GEMINI_DESKTOP_TERMINATE_TIMEOUT")?
                .map_err(|_| "GEMINI_SWITCH_TASK_FAILED")??;

            let latest_active = parse_active_account(&appdata)
                .ok()
                .flatten()
                .or(active_id);
            let resolved = resolve_identity_online(appdata.clone(), latest_active).await;
            let commit_appdata = appdata.clone();
            let saved = accounts::blocking(move |store| {
                match commit_logged_in_web_session(
                    &store,
                    &commit_appdata,
                    target_account_id.as_deref(),
                    resolved,
                ) {
                    Ok(account) => Ok(account),
                    Err(err) => {
                        restore_login_rollback(&store.root, &commit_appdata);
                        Err(err)
                    }
                }
            })
            .await?;

            let _ = crate::modules::gemini_desktop_client::launch().await;
            Ok(saved)
        }
        .await;

        let mut guard = ACTIVE_LOGIN.lock().await;
        match &finalize_result {
            Ok(account) => {
                if let Some(session) = guard
                    .as_mut()
                    .filter(|s| s.info.login_id == login_id)
                {
                    session.phase = LoginPhase::Completed(account.clone());
                }
            }
            Err(_) => {
                if guard
                    .as_ref()
                    .is_some_and(|s| s.info.login_id == login_id)
                {
                    *guard = None;
                }
            }
        }
        finalize_result
    }

    pub(crate) async fn cancel(login_id: Option<&str>) -> Result<(), String> {
        let should_rollback = {
            let mut guard = ACTIVE_LOGIN.lock().await;
            let matches = match (guard.as_ref(), login_id) {
                (Some(session), Some(expected)) => {
                    session.info.login_id == expected
                        && !matches!(session.phase, LoginPhase::Completing | LoginPhase::Completed(_))
                }
                (Some(session), None) => {
                    !matches!(session.phase, LoginPhase::Completing | LoginPhase::Completed(_))
                }
                (None, _) => false,
            };
            if matches {
                *guard = None;
            }
            matches
        };
        if should_rollback {
            rollback_clean_slot().await;
        }
        Ok(())
    }
}

pub(crate) async fn start_windows_login(
    target_account_id: Option<String>,
) -> Result<GeminiWindowsLoginStartResponse, String> {
    #[cfg(target_os = "windows")]
    {
        win_runtime::start(target_account_id).await
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = target_account_id;
        Err("GEMINI_WINDOWS_LOGIN_UNSUPPORTED".into())
    }
}

pub(crate) async fn complete_windows_login(login_id: &str) -> Result<GeminiDesktopAccount, String> {
    #[cfg(target_os = "windows")]
    {
        win_runtime::complete(login_id).await
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = login_id;
        Err("GEMINI_WINDOWS_LOGIN_UNSUPPORTED".into())
    }
}

pub(crate) async fn cancel_windows_login(login_id: Option<&str>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_runtime::cancel(login_id).await
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = login_id;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_cookies_db(appdata: &Path, cookie_name: &str, value: &[u8]) {
        let net = appdata.join("Network");
        fs::create_dir_all(&net).unwrap();
        let conn = Connection::open(net.join("Cookies")).unwrap();
        conn.execute_batch(
            "CREATE TABLE cookies (host_key TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL DEFAULT '', encrypted_value BLOB NOT NULL);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies (host_key, name, value, encrypted_value) VALUES (?1, ?2, '', ?3)",
            rusqlite::params![".google.com", cookie_name, value],
        )
        .unwrap();
    }

    fn write_active_pointer(appdata: &Path, active_id: &str) {
        let flags = appdata.join("flags");
        fs::create_dir_all(&flags).unwrap();
        fs::write(
            flags.join("active_account.json"),
            format!("{{\"activeAccountId\":\"{active_id}\"}}"),
        )
        .unwrap();
    }

    #[test]
    fn login_flow_backs_up_previous_session_rolls_back_on_cancel_and_commits_on_complete() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            root: temp.path().join("cockpit"),
        };
        fs::create_dir_all(&store.root).unwrap();
        let appdata = temp.path().join("AppData/Roaming/Gemini");
        fs::create_dir_all(&appdata).unwrap();
        fs::write(
            appdata.join("settings.json"),
            r#"{"shortcut":"Alt+G","lastAccountUrl":"https://gemini.google.com/u/0/app"}"#,
        )
        .unwrap();

        // Authorize Alice via client login and commit into Cockpit vault.
        write_active_pointer(&appdata, "100001");
        create_cookies_db(&appdata, "__Secure-1PSID", b"alice_cookie_blob");
        fs::write(appdata.join("Local State"), b"alice_dpapi_key").unwrap();

        let alice = commit_logged_in_web_session(
            &store,
            &appdata,
            None,
            WebSessionIdentity {
                email: Some("alice@example.com".into()),
                gaia_id: Some("100001".into()),
                display_name: Some("Alice".into()),
                profile_photo_url: None,
            },
        )
        .unwrap();
        assert_eq!(alice.email.as_deref(), Some("alice@example.com"));
        assert!(alice.has_local_snapshot);

        // Start a second login, then cancel -> Alice's session is restored intact.
        assert!(prepare_clean_login_slot(&store, &appdata).unwrap());
        assert!(!appdata.join("Network/Cookies").exists());
        restore_login_rollback(&store.root, &appdata);
        assert_eq!(
            fs::read(appdata.join("Local State")).unwrap(),
            b"alice_dpapi_key"
        );

        // Start a second login and complete as Bob -> Bob is committed, Alice remains in vault.
        assert!(prepare_clean_login_slot(&store, &appdata).unwrap());
        write_active_pointer(&appdata, "200002");
        create_cookies_db(&appdata, "__Secure-1PSID", b"bob_cookie_blob");
        fs::write(appdata.join("Local State"), b"bob_dpapi_key").unwrap();

        let bob = commit_logged_in_web_session(
            &store,
            &appdata,
            None,
            WebSessionIdentity {
                email: Some("bob@example.com".into()),
                gaia_id: Some("200002".into()),
                display_name: Some("Bob".into()),
                profile_photo_url: None,
            },
        )
        .unwrap();
        assert_ne!(alice.id, bob.id);
        assert!(bob.has_local_snapshot);
        assert!(!login_rollback_dir(&store.root).exists());

        // Switch back to Alice -> replaces %APPDATA%\Gemini with Alice's snapshot immediately.
        let read_alice = store.read(&alice.id).unwrap();
        let (_, _, status_a) =
            switch_web_session(&store, &appdata, &read_alice, read_alice.clone()).unwrap();
        assert_eq!(status_a, GeminiDesktopSessionStatus::Established);
        assert_eq!(
            fs::read(appdata.join("Local State")).unwrap(),
            b"alice_dpapi_key"
        );

        // Switch back to Bob -> replaces %APPDATA%\Gemini with Bob's snapshot immediately.
        let read_bob = store.read(&bob.id).unwrap();
        let (_, _, status_b) =
            switch_web_session(&store, &appdata, &read_bob, read_bob.clone()).unwrap();
        assert_eq!(status_b, GeminiDesktopSessionStatus::Established);
        assert_eq!(
            fs::read(appdata.join("Local State")).unwrap(),
            b"bob_dpapi_key"
        );

        // An account without a saved Windows snapshot refuses to wipe the client into an empty login.
        let mut unauth = Record::default();
        unauth.account.email = Some("unauth@example.com".into());
        unauth.account.gaia_id = Some("300003".into());
        let acc_unauth = store.upsert(unauth, None).unwrap();
        let read_unauth = store.read(&acc_unauth.id).unwrap();
        let err = switch_web_session(&store, &appdata, &read_unauth, read_unauth.clone()).unwrap_err();
        assert_eq!(err, "GEMINI_WINDOWS_SESSION_AUTH_REQUIRED");
        assert_eq!(
            fs::read(appdata.join("Local State")).unwrap(),
            b"bob_dpapi_key"
        );
    }

    #[test]
    fn decrypts_chromium_v10_cookies_with_and_without_domain_sha256_prefix() {
        let master_key = [0x42u8; 32];
        let cipher = Aes256Gcm::new_from_slice(&master_key).unwrap();
        let nonce_bytes = [0x11u8; 12];
        let nonce = Nonce::from_slice(&nonce_bytes);
        let host = ".google.com";

        let mut prefixed_plain = Sha256::digest(host.as_bytes()).to_vec();
        prefixed_plain.extend_from_slice(b"sid_value_130");
        let ct_prefixed = cipher.encrypt(nonce, prefixed_plain.as_ref()).unwrap();
        let mut blob_prefixed = b"v10".to_vec();
        blob_prefixed.extend_from_slice(&nonce_bytes);
        blob_prefixed.extend_from_slice(&ct_prefixed);
        assert_eq!(
            decrypt_chromium_v10_cookie(&master_key, host, &blob_prefixed).as_deref(),
            Some("sid_value_130")
        );

        let ct_legacy = cipher.encrypt(nonce, b"sid_value_legacy".as_ref()).unwrap();
        let mut blob_legacy = b"v10".to_vec();
        blob_legacy.extend_from_slice(&nonce_bytes);
        blob_legacy.extend_from_slice(&ct_legacy);
        assert_eq!(
            decrypt_chromium_v10_cookie(&master_key, host, &blob_legacy).as_deref(),
            Some("sid_value_legacy")
        );
    }

    #[test]
    fn parses_google_list_accounts_and_wiz_html_identity_payloads() {
        let list_raw = r#")]}'
["gaia.l.a.r",[["gaia.l.a",1,"First User","first@gmail.com","https://lh3.googleusercontent.com/a/1",1,1,0,null,1,"111111"],["gaia.l.a",1,"Second User","second@workspace.org","https://lh3.googleusercontent.com/a/2",1,0,0,null,1,"222222"]]]"#;
        let second = parse_list_accounts_response(list_raw, Some("222222")).unwrap();
        assert_eq!(second.email.as_deref(), Some("second@workspace.org"));
        assert_eq!(second.display_name.as_deref(), Some("Second User"));
        assert_eq!(second.gaia_id.as_deref(), Some("222222"));

        let html = r#"<script>window.WIZ_global_data = {"S06Grb":"999888777","oPEP7c":"wiz.user@gmail.com"};</script>"#;
        let wiz = parse_wiz_identity(html);
        assert_eq!(wiz.email.as_deref(), Some("wiz.user@gmail.com"));
        assert_eq!(wiz.gaia_id.as_deref(), Some("999888777"));
    }

    #[test]
    fn sanitizes_stale_experimental_native_flag_unless_server_wiz_payload_enables_it() {
        let temp = tempfile::tempdir().unwrap();
        let appdata = temp.path().join("Gemini");
        let flags_dir = appdata.join("flags");
        fs::create_dir_all(&flags_dir).unwrap();
        fs::write(
            flags_dir.join("default.json"),
            r#"{"updatedAtMs":100,"rawWizPayload":"{\"flags\":{\"45864641\":false}}","flags":{"45864641":true,"keep":1}}"#,
        )
        .unwrap();
        sanitize_flags_dir(&appdata).unwrap();
        let cleaned: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(flags_dir.join("default.json")).unwrap())
                .unwrap();
        assert_eq!(cleaned["flags"]["45864641"], false);
        assert_eq!(cleaned["flags"]["keep"], 1);
    }
}
