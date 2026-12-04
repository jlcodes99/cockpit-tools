use aes_gcm::{Aes256Gcm, KeyInit};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use super::{
    account,
    account_file_crypto::{
        decrypt_envelope, lock_account_file_for_write, read_key, read_or_create_key_at,
        restore_legacy_antigravity_token, serialize_with_cipher, SecureAccountEnvelope, KEY_FILE,
    },
    atomic_write,
};

fn cipher(key: &[u8; 32]) -> Result<Aes256Gcm, String> {
    Aes256Gcm::new_from_slice(key).map_err(|error| format!("初始化账号详情加密失败: {error}"))
}

fn decode<T: DeserializeOwned>(root: &Path, content: &str) -> Result<T, String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut value: Value =
        serde_json::from_str(content).map_err(|error| format!("解析账号详情失败: {error}"))?;
    if value.get("ciphertext").is_some() {
        let envelope: SecureAccountEnvelope = serde_json::from_value(value)
            .map_err(|error| format!("解析账号详情密文失败: {error}"))?;
        return decrypt_envelope(&envelope, cipher(&read_key(&root.join(KEY_FILE))?)?);
    }
    if value.get("token_encrypted").is_some() {
        restore_legacy_antigravity_token(root, &mut value)?;
    }
    serde_json::from_value(value).map_err(|error| format!("解析账号详情失败: {error}"))
}

pub(crate) fn decode_account_snapshot<T: DeserializeOwned>(content: &str) -> Result<T, String> {
    decode(&account::get_data_dir()?, content)
}

fn backup_path(path: &Path) -> PathBuf {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".bak");
    backup.into()
}

pub(super) fn read_at<T: DeserializeOwned>(root: &Path, path: &Path) -> Result<T, String> {
    let content = fs::read_to_string(path).map_err(|error| format!("读取账号详情失败: {error}"))?;
    decode(root, &content).or_else(|error| {
        // Keep recovery reads non-mutating. A missing primary is an absence, not an old backup.
        let recovered = || {
            let backup = fs::read_to_string(backup_path(path)).ok()?;
            let value: Value = decode(root, &backup).ok()?;
            let id = path.file_stem()?.to_str()?;
            if value["id"].as_str() != Some(id) {
                return None;
            }
            serde_json::from_value(value).ok()
        };
        recovered().ok_or(error)
    })
}

pub(crate) fn read_account_file<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    read_at(&account::get_data_dir()?, path)
}

pub(super) fn write_at<T: Serialize>(
    root: &Path,
    path: &Path,
    kind: &str,
    account: &T,
    desktop_fields: &[(&str, &[&str])],
) -> Result<(), String> {
    let _lock = lock_account_file_for_write(path)?;
    let mut next = serde_json::to_value(account).map_err(|error| error.to_string())?;
    let current: Option<Value> = match fs::read_to_string(path) {
        Ok(content) => Some(decode(root, &content)?),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取待更新账号详情失败: {error}")),
    };
    if let Some(previous) = &current {
        if previous["id"] != next["id"] {
            return Err("账号 ID 与原详情不一致".into());
        }
        // The guard exists so a clock skew cannot move the stamp backwards, but it
        // compares raw values: a millisecond leftover is always larger than any
        // second-based write, so the field would stay pinned at the stale value
        // forever. Normalize both sides before taking the maximum.
        if let Some(timestamp) = previous["last_switched_at"]
            .as_i64()
            .map(super::epoch_time::epoch_seconds)
            .max(next["last_switched_at"].as_i64().map(super::epoch_time::epoch_seconds))
        {
            next["last_switched_at"] = timestamp.into();
        }
        for (parent, fields) in desktop_fields {
            let Some(previous) = previous.pointer(parent).and_then(Value::as_object) else {
                continue;
            };
            let Some(next) = next.pointer_mut(parent).and_then(Value::as_object_mut) else {
                continue;
            };
            for field in *fields {
                if let Some(value) = previous.get(*field) {
                    next.entry(*field).or_insert_with(|| value.clone());
                }
            }
        }
    }
    let key = read_or_create_key_at(&root.join(KEY_FILE))?;
    let seal = |value: &Value| {
        let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
        serialize_with_cipher(kind, &bytes, cipher(&key)?)
    };
    if let Some(previous) = current {
        atomic_write::write_secret_string_atomic(&backup_path(path), &seal(&previous)?)?;
    }
    atomic_write::write_secret_string_atomic(path, &seal(&next)?)
}

pub(crate) fn write_account_file<T: Serialize>(
    path: &Path,
    kind: &str,
    account: &T,
) -> Result<(), String> {
    write_account_file_preserving_fields(path, kind, account, &[])
}

pub(crate) fn write_account_file_preserving_fields<T: Serialize>(
    path: &Path,
    kind: &str,
    account: &T,
    desktop_fields: &[(&str, &[&str])],
) -> Result<(), String> {
    write_at(
        &account::get_data_dir()?,
        path,
        kind,
        account,
        desktop_fields,
    )
}
