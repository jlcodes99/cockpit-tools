use std::{
    collections::HashSet,
    fs::{self, File},
    io::{ErrorKind, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use windows::Win32::{
    Foundation::{LocalFree, BOOL, HLOCAL, HWND, LPARAM, WPARAM},
    Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
    UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
};

use crate::modules::gemini_desktop_crypto::{self as crypto, AccountConfig, Keystore};

use super::{installation, process_ids};

const MAX_LOCAL_FILE: u64 = 4 * 1024 * 1024;
const REPARSE_POINT: u32 = 0x400;
const OPEN_REPARSE_POINT: u32 = 0x00200000;
const NATIVE_FLAG: &str = "45864641";
const FLAG_CACHE_AGE_MS: i64 = 14 * 24 * 60 * 60 * 1000;
const SEALED_KEYSTORE_MAGIC: [u8; 8] = [0xee, 0xbe, 0xfe, 0xc0, 0xee, 0xbe, 0xfe, 0xca];
// Gemini's Windows DPAPI format uses an application constant as optional entropy.
// The encrypted key remains tied to the current Windows user's DPAPI context.
const KEYSTORE_ENTROPY: [u8; 32] = [
    0x6a, 0x4f, 0x64, 0x43, 0x35, 0x31, 0x34, 0x6e, 0x6a, 0x6f, 0x6f, 0x70, 0x6a, 0x4d, 0x51, 0x48,
    0x31, 0x41, 0x4a, 0x64, 0x33, 0x39, 0x66, 0x4e, 0x45, 0x6d, 0x69, 0x76, 0x38, 0x4e, 0x31, 0x34,
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlagPointer {
    active_account_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlagCache {
    updated_at_ms: i64,
    flags: serde_json::Map<String, serde_json::Value>,
}

fn flag_cache_name(active: Option<&str>) -> String {
    let active = active.unwrap_or_default().trim();
    if active.is_empty() {
        return "default".into();
    }
    if active.len() <= 64
        && active
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return active.into();
    }
    format!("{:x}", Sha256::digest(active.as_bytes()))[..24].to_owned()
}

fn active_flag_cache_path() -> Option<PathBuf> {
    let dir = dirs::config_dir()?.join("Gemini").join("flags");
    let pointer = file(&dir.join("active_account.json")).ok()?;
    let active = pointer
        .as_deref()
        .map(serde_json::from_slice::<FlagPointer>)
        .transpose()
        .ok()?
        .and_then(|pointer| pointer.active_account_id);
    Some(dir.join(format!("{}.json", flag_cache_name(active.as_deref()))))
}

fn native_sign_in_enabled() -> Option<bool> {
    let path = active_flag_cache_path()?;
    let bytes = file(&path).ok()??;
    flag_cache_state(&bytes, chrono::Utc::now().timestamp_millis())
}

fn flag_cache_state(bytes: &[u8], now: i64) -> Option<bool> {
    let raw: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let flags: FlagCache = serde_json::from_value(raw.clone()).ok()?;
    if flags.updated_at_ms < now - FLAG_CACHE_AGE_MS {
        return None;
    }
    let cached = flags.flags.get(NATIVE_FLAG).and_then(serde_json::Value::as_bool)?;
    if let Some(wiz_str) = raw.get("rawWizPayload").and_then(serde_json::Value::as_str) {
        if let Ok(wiz) = serde_json::from_str::<serde_json::Value>(wiz_str) {
            if let Some(wiz_flag) = wiz
                .get("flags")
                .and_then(|f| f.get(NATIVE_FLAG))
                .and_then(serde_json::Value::as_bool)
            {
                return Some(cached && wiz_flag);
            }
        }
    }
    Some(cached)
}

pub(crate) fn prepare_native_switch() -> Result<(), String> {
    (native_sign_in_enabled() == Some(true))
        .then_some(())
        .ok_or_else(|| "GEMINI_NATIVE_SIGN_IN_UNAVAILABLE".into())
}

pub(super) fn enabled_root(install: &Path) -> Option<PathBuf> {
    let root = install.join("Config");
    let key = fs::symlink_metadata(root.join("keystore")).ok()?;
    (native_sign_in_enabled() == Some(true)
        && checked_dir(&root).ok() == Some(true)
        && key.is_file()
        && key.file_attributes() & REPARSE_POINT == 0)
        .then_some(root)
}

pub(crate) fn is_native_mode_enabled() -> bool {
    app_path()
        .as_deref()
        .and_then(Path::parent)
        .and_then(enabled_root)
        .is_some()
}

pub(crate) fn app_path() -> Option<PathBuf> {
    installation().map(|(launcher, _)| launcher)
}

pub(crate) fn root() -> Result<PathBuf, String> {
    let launcher = app_path().ok_or("GEMINI_DESKTOP_NOT_FOUND")?;
    launcher
        .parent()
        .and_then(enabled_root)
        .ok_or_else(|| "GEMINI_NATIVE_SIGN_IN_UNAVAILABLE".into())
}

pub(crate) fn checked_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && meta.file_attributes() & REPARSE_POINT == 0 => Ok(true),
        Ok(_) => Err("GEMINI_LOCAL_UNSAFE_DIRECTORY".into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("GEMINI_LOCAL_READ: {error}")),
    }
}

pub(crate) fn file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match File::options()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("GEMINI_LOCAL_READ: {error}")),
    };
    let info = file
        .metadata()
        .map_err(|error| format!("GEMINI_LOCAL_READ: {error}"))?;
    if !info.is_file() || info.file_attributes() & REPARSE_POINT != 0 || info.len() > MAX_LOCAL_FILE
    {
        return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_LOCAL_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("GEMINI_LOCAL_READ: {error}"))?;
    if bytes.len() as u64 > MAX_LOCAL_FILE {
        return Err("GEMINI_LOCAL_UNSAFE_FILE".into());
    }
    Ok(Some(bytes))
}

pub(crate) fn config(root: &Path) -> Result<(Option<Vec<u8>>, AccountConfig), String> {
    let raw = file(&root.join("account_config"))?;
    let config = AccountConfig::parse(raw.as_deref().unwrap_or_default())?;
    Ok((raw, config))
}

pub(crate) fn alias(value: &str) -> bool {
    value.strip_prefix("user").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.len() <= 10 && suffix.bytes().all(|byte| byte.is_ascii_digit())
    })
}

pub(crate) fn aliases(config: &AccountConfig) -> Vec<String> {
    let mut seen = HashSet::new();
    config
        .stored
        .iter()
        .filter_map(|entry| entry.alias.as_deref())
        .chain(config.active.as_deref())
        .filter(|value| alias(value) && seen.insert(*value))
        .map(str::to_owned)
        .collect()
}

fn sealed_keystore_payload(data: &[u8]) -> Result<&[u8], String> {
    if !data.starts_with(&SEALED_KEYSTORE_MAGIC) {
        return Err("GEMINI_WINDOWS_KEYSTORE_FORMAT".into());
    }
    let header_len = data
        .get(8..12)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or("GEMINI_WINDOWS_KEYSTORE_FORMAT")? as usize;
    let payload_offset = 12usize
        .checked_add(header_len)
        .ok_or("GEMINI_WINDOWS_KEYSTORE_FORMAT")?;
    let header = data
        .get(12..payload_offset)
        .ok_or("GEMINI_WINDOWS_KEYSTORE_FORMAT")?;
    let payload = data
        .get(payload_offset..)
        .filter(|value| !value.is_empty())
        .ok_or("GEMINI_WINDOWS_KEYSTORE_FORMAT")?;
    let (mut format, mut sealed_len) = (None, None);
    for field in crypto::fields(header) {
        let field = field?;
        match field.number {
            1 => format = field.integer(),
            2 => sealed_len = field.integer(),
            _ => {}
        }
    }
    if format != Some(1) || sealed_len != Some(payload.len() as u64) {
        return Err("GEMINI_WINDOWS_KEYSTORE_FORMAT".into());
    }
    Ok(payload)
}

fn unseal_keystore(data: &[u8]) -> Result<Keystore, String> {
    let payload = sealed_keystore_payload(data)?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: payload.len() as u32,
        pbData: payload.as_ptr().cast_mut(),
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: KEYSTORE_ENTROPY.len() as u32,
        pbData: KEYSTORE_ENTROPY.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|_| "GEMINI_WINDOWS_KEYSTORE_ACCESS")?;
        if output.pbData.is_null() {
            return Err("GEMINI_WINDOWS_KEYSTORE_ACCESS".into());
        }
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let keys = Keystore::parse(bytes);
        for byte in bytes {
            std::ptr::write_volatile(byte, 0);
        }
        let _ = LocalFree(HLOCAL(output.pbData.cast()));
        keys
    }
}

pub(crate) async fn keys() -> Result<Keystore, String> {
    super::super::probe(|| {
        let data = file(&root()?.join("keystore"))?.ok_or("GEMINI_NATIVE_SIGN_IN_UNAVAILABLE")?;
        unseal_keystore(&data)
    })
    .await
}

pub(crate) fn snapshot_origin(root: &Path) -> Result<String, String> {
    let path = root
        .canonicalize()
        .map_err(|_| "GEMINI_LOCAL_ORIGIN_UNAVAILABLE")?;
    let key = file(&root.join("keystore"))?.ok_or("GEMINI_LOCAL_ORIGIN_UNAVAILABLE")?;
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update(key);
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn running_pids() -> Vec<sysinfo::Pid> {
    app_path()
        .as_deref()
        .and_then(Path::parent)
        .map(|install| process_ids(install).1)
        .unwrap_or_default()
}

pub(crate) fn stop_if_running() -> Result<(), String> {
    let launcher = app_path().ok_or("GEMINI_DESKTOP_NOT_FOUND")?;
    let install = launcher.parent().ok_or("GEMINI_DESKTOP_NOT_FOUND")?;
    let (_, ids) = process_ids(install);
    if ids.is_empty() {
        return Ok(());
    }
    unsafe extern "system" fn close_window(hwnd: HWND, data: LPARAM) -> BOOL {
        let ids = unsafe { &*(data.0 as *const Vec<sysinfo::Pid>) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if ids.contains(&sysinfo::Pid::from_u32(pid)) {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        BOOL(1)
    }
    let _ = unsafe { EnumWindows(Some(close_window), LPARAM(&ids as *const _ as isize)) };
    std::thread::sleep(Duration::from_millis(650));
    let (system, remaining) = process_ids(install);
    for pid in remaining {
        if let Some(process) = system.process(pid) {
            if !process.kill() {
                return Err("GEMINI_DESKTOP_TERMINATE_FAILED".into());
            }
        }
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while !process_ids(install).1.is_empty() {
        if Instant::now() >= deadline {
            return Err("GEMINI_DESKTOP_TERMINATE_TIMEOUT".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_key_envelope_is_bounded_and_checks_format_and_size() {
        let mut payload = SEALED_KEYSTORE_MAGIC.to_vec();
        payload.extend(4u32.to_le_bytes());
        payload.extend([8, 1, 16, 3, 1, 2, 3]);
        assert_eq!(sealed_keystore_payload(&payload).unwrap(), &[1, 2, 3]);
        payload.pop();
        assert!(sealed_keystore_payload(&payload).is_err());
        assert!(sealed_keystore_payload(&payload[..10]).is_err());
    }

    #[test]
    fn windows_flags_only_resolve_to_the_official_safe_file_name() {
        assert_eq!(flag_cache_name(None), "default");
        assert_eq!(flag_cache_name(Some(" user1 ")), "user1");
        let unsafe_name = flag_cache_name(Some("../default"));
        assert_eq!(unsafe_name.len(), 24);
        assert!(unsafe_name.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn flag_cache_rejects_local_override_when_server_wiz_payload_disables_native_sign_in() {
        let now = 100;
        let poisoned = r#"{"updatedAtMs":100,"rawWizPayload":"{\"flags\":{\"45864641\":false}}","flags":{"45864641":true}}"#;
        assert_eq!(flag_cache_state(poisoned.as_bytes(), now), Some(false));
        let genuine = r#"{"updatedAtMs":100,"rawWizPayload":"{\"flags\":{\"45864641\":true}}","flags":{"45864641":true}}"#;
        assert_eq!(flag_cache_state(genuine.as_bytes(), now), Some(true));
    }
}
