//! AES-256-GCM envelopes for provider account detail files (#1104).
//!
//! Index/summary files stay plaintext; only per-account detail JSON is encrypted
//! at rest. Legacy plaintext files still load and are rewritten encrypted on the
//! next save (or when rotation is due).

use aes_gcm::{Aes256Gcm, KeyInit};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use super::account_file_crypto::{
    decrypt_envelope, lock_account_file_for_write, read_key, read_or_create_key_at, serialize_with_cipher, SecureAccountEnvelope,
    KEY_FILE, ROTATION_SECONDS,
};

fn key_path() -> Result<PathBuf, String> {
    Ok(crate::modules::account::get_data_dir()?.join(KEY_FILE))
}

fn read_or_create_key() -> Result<[u8; 32], String> {
    let path = key_path()?;
    read_or_create_key_at(&path)
}

fn cipher() -> Result<Aes256Gcm, String> {
    Aes256Gcm::new_from_slice(&read_or_create_key()?)
        .map_err(|e| format!("初始化账号详情加密失败: {}", e))
}

/// Recovery must not create a missing key, rotate credentials or restore a
/// backup over the source file. The caller supplies the key belonging to the
/// account directory, so background work cannot drift to another profile.
pub(crate) fn read_account_file_readonly<T: DeserializeOwned>(
    path: &Path,
    key_path: &Path,
) -> Result<T, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("读取账号详情失败: {}", e))?;
    if let Ok(envelope) = serde_json::from_str::<SecureAccountEnvelope>(&content) {
        let cipher = Aes256Gcm::new_from_slice(&read_key(key_path)?)
            .map_err(|e| format!("初始化账号详情加密失败: {}", e))?;
        return decrypt_envelope(&envelope, cipher);
    }
    serde_json::from_str(&content).map_err(|e| format!("解析账号详情失败: {}", e))
}

/// Reads a detail file whose key belongs to `root`. Shared account stores that
/// accept their own data directory read through this entry point.
pub(super) fn read_at<T: DeserializeOwned>(root: &Path, path: &Path) -> Result<T, String> {
    read_account_file_readonly(path, &local_vault_key_path(root))
}

pub(super) fn read_for_account_list<T: DeserializeOwned>(
    root: &Path,
    path: &Path,
    id: &str,
) -> Option<T> {
    read_for_account_list_observing(root, path, id, |_, _| {})
}

/// The list may show a recovered backup, but it must not become a current
/// routing snapshot. Pair only a primary read with its pre-read file stamp.
pub(super) fn read_for_account_list_observing<T: DeserializeOwned>(
    root: &Path,
    path: &Path,
    id: &str,
    on_current: impl FnOnce(&T, &fs::Metadata),
) -> Option<T> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let key = local_vault_key_path(root);
    match read_account_file_readonly(path, &key) {
        Ok(account) => {
            on_current(&account, &metadata);
            Some(account)
        }
        Err(_) => {
            // Keep the existing backup readable without replacing the detail
            // during account enumeration. Verify that it belongs to this ID.
            let value: serde_json::Value = read_account_file_readonly(
                &crate::modules::atomic_write::build_backup_path(path).ok()?,
                &key,
            )
            .ok()?;
            if value["id"].as_str() != Some(id) {
                return None;
            }
            serde_json::from_value(value).ok()
        }
    }
}

pub fn serialize_account_file<T: Serialize>(kind: &str, account: &T) -> Result<String, String> {
    let plaintext =
        serde_json::to_vec(account).map_err(|e| format!("序列化账号详情失败: {}", e))?;
    serialize_with_cipher(kind, &plaintext, cipher()?)
}

pub(crate) struct LocalVaultCipher([u8; 32]);

impl LocalVaultCipher {
    pub(crate) fn open(root: &Path, initialize: bool) -> Result<Self, String> {
        let path = local_vault_key_path(root);
        let key = if initialize {
            read_or_create_key_at(&path)?
        } else {
            read_key(&path)?
        };
        Ok(Self(key))
    }

    fn cipher(&self, kind: &str) -> Result<Aes256Gcm, String> {
        Aes256Gcm::new_from_slice(&self.fingerprint(b"cockpit-local-vault-encryption:", kind.as_bytes()))
            .map_err(|_| "无法初始化本地密钥库加密".to_string())
    }

    pub(crate) fn seal<T: Serialize>(&self, kind: &str, value: &T) -> Result<String, String> {
        let bytes = serde_json::to_vec(value).map_err(|_| "序列化本地密钥库失败".to_string())?;
        serialize_with_cipher(kind, &bytes, self.cipher(kind)?)
    }

    pub(crate) fn unseal<T: DeserializeOwned>(&self, kind: &str, value: &str) -> Result<T, String> {
        let envelope: SecureAccountEnvelope =
            serde_json::from_str(value).map_err(|_| "本地密钥库格式无效".to_string())?;
        if envelope.kind != kind {
            return Err("本地密钥库类型无效".into());
        }
        decrypt_envelope(&envelope, self.cipher(kind)?)
    }

    pub(crate) fn fingerprint(&self, domain: &[u8], value: &[u8]) -> [u8; 32] {
        use ring::hmac::{Context, Key, HMAC_SHA256};
        let key = Key::new(HMAC_SHA256, &self.0);
        let mut context = Context::with_key(&key);
        context.update(domain);
        context.update(value);
        let mut fingerprint = [0; 32];
        fingerprint.copy_from_slice(context.sign().as_ref());
        fingerprint
    }
}

pub(crate) fn local_vault_key_path(root: &Path) -> std::path::PathBuf {
    root.join(KEY_FILE)
}

/// Refresh and import snapshots may predate a completed switch. Merge only this
/// monotonic metadata under the ordinary account-file write lock; credentials
/// and quota fields keep their existing ownership and replacement semantics.
pub(crate) fn write_account_preserving_switch_time<T: Serialize>(
    path: &Path,
    kind: &str,
    account: &T,
) -> Result<(), String> {
    write_account_with_switch_time_check(path, kind, account, |_| Ok(()))
}

fn decode_current_account(current: &str) -> Result<serde_json::Value, String> {
    let current = current.strip_prefix('\u{feff}').unwrap_or(current);
    let envelope: serde_json::Value =
        serde_json::from_str(current).map_err(|error| format!("读取账号切号记录失败: {error}"))?;
    let previous = if envelope.get("ciphertext").is_some() {
        deserialize_encrypted_snapshot::<serde_json::Value>(current)?
    } else {
        envelope
    };
    Ok(previous)
}

/// Patch only the requested field under the same file lock as token writers.
/// The caller holds the platform's index lock and has verified membership.
pub(crate) fn update_stored_tags<T: DeserializeOwned>(
    path: &Path,
    kind: &str,
    id: &str,
    tags: Option<Vec<String>>,
) -> Result<T, String> {
    let _account_lock = lock_account_file_for_write(path)?;
    let mut updated = None;
    crate::modules::atomic_write::update_string_atomic(path, |current| {
        let mut value = decode_current_account(current.ok_or("账号不存在")?)?;
        if value["id"].as_str() != Some(id) {
            return Err("账号详情与索引不一致".into());
        }
        if let Some(tags) = tags {
            value["tags"] = serde_json::json!(tags);
        } else if let Some(fields) = value.as_object_mut() {
            fields.remove("tags");
        }
        let encoded = serialize_account_file(kind, &value)?;
        updated = Some(serde_json::from_value(value).map_err(|e| e.to_string())?);
        Ok(encoded)
    })?;
    updated.ok_or_else(|| "账号不存在".into())
}

pub(crate) fn write_account_with_switch_time_check<T: Serialize>(
    path: &Path,
    kind: &str,
    account: &T,
    validate: impl FnOnce(Option<&serde_json::Value>) -> Result<(), String>,
) -> Result<(), String> {
    let _account_lock = lock_account_file_for_write(path)?;
    let mut next = serde_json::to_value(account).map_err(|error| error.to_string())?;
    crate::modules::atomic_write::update_string_atomic(path, |current| {
        if let Some(current) = current {
            let previous = decode_current_account(current)?;
            validate(Some(&previous))?;
            if previous.get("id") == next.get("id") {
                let timestamp = previous.get("last_switched_at").and_then(serde_json::Value::as_i64).map(super::epoch_time::epoch_seconds)
                    .max(next.get("last_switched_at").and_then(serde_json::Value::as_i64).map(super::epoch_time::epoch_seconds));
                if let Some(timestamp) = timestamp {
                    next["last_switched_at"] = timestamp.into();
                }
            }
        } else {
            validate(None)?;
        }
        serialize_account_file(kind, &next)
    })
}

/// Writes a detail file under `root`, preserving the switch time already stored
/// for the same account. The vault key is taken from `root` so a store that owns
/// its data directory never borrows the desktop profile's key.
pub(super) fn write_at<T: Serialize>(
    root: &Path,
    path: &Path,
    kind: &str,
    account: &T,
    _desktop_fields: &[(&str, &[&str])],
) -> Result<(), String> {
    let _account_lock = lock_account_file_for_write(path)?;
    let mut next = serde_json::to_value(account).map_err(|error| error.to_string())?;
    let previous = match fs::read_to_string(path) {
        Ok(_) => Some(read_account_file_readonly::<serde_json::Value>(
            path,
            &local_vault_key_path(root),
        )?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取待更新账号详情失败: {error}")),
    };
    if let Some(previous) = &previous {
        if previous["id"] != next["id"] {
            return Err("账号 ID 与原详情不一致".into());
        }
        if let Some(timestamp) = previous["last_switched_at"]
            .as_i64()
            .map(super::epoch_time::epoch_seconds)
            .max(next["last_switched_at"].as_i64().map(super::epoch_time::epoch_seconds))
        {
            next["last_switched_at"] = timestamp.into();
        }
    }
    let plaintext = serde_json::to_vec(&next).map_err(|error| error.to_string())?;
    let key = read_or_create_key_at(&local_vault_key_path(root))?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|error| format!("初始化账号详情加密失败: {error}"))?;
    let sealed = serialize_with_cipher(kind, &plaintext, cipher)?;
    crate::modules::atomic_write::write_secret_string_atomic(path, &sealed)
}

/// Decode an immutable encrypted snapshot without restoring backups, rotating
/// storage, or creating a replacement key when the original key is missing.
pub(crate) fn deserialize_encrypted_snapshot<T: DeserializeOwned>(
    content: &str,
) -> Result<T, String> {
    deserialize_encrypted_snapshot_with_rotation(content).map(|(value, _)| value)
}

/// Decode without restoring files or creating a new key. Callers can validate a
/// backup completely before deciding whether it is safe to restore.
pub(crate) fn deserialize_encrypted_snapshot_with_rotation<T: DeserializeOwned>(
    content: &str,
) -> Result<(T, bool), String> {
    let envelope: SecureAccountEnvelope = serde_json::from_str(content)
        .map_err(|error| format!("Invalid encrypted account snapshot: {error}"))?;
    let cipher = Aes256Gcm::new_from_slice(&read_key(&key_path()?)?)
        .map_err(|error| format!("Cannot initialize snapshot decryption: {error}"))?;
    let value = decrypt_envelope(&envelope, cipher)?;
    let needs_rotation = chrono::Utc::now().timestamp() - envelope.encrypted_at > ROTATION_SECONDS;
    Ok((value, needs_rotation))
}

/// Returns `(account, needs_rewrite)` where `needs_rewrite` is true for legacy
/// plaintext files or envelopes past the rotation window.
pub fn deserialize_account_file<T: DeserializeOwned>(
    path: &Path,
    content: &str,
) -> Result<(T, bool), String> {
    deserialize_account_file_with_cipher(path, content, account_file_decryption_cipher)
}

/// Reuse a successfully opened key only while reading one batch of details.
/// Plaintext files do not require a key, and a failed read can be retried by
/// the next file (for example, while the key is being created).
#[derive(Default)]
pub(crate) struct AccountFileBatchDecoder {
    cipher: Option<Aes256Gcm>,
}

impl AccountFileBatchDecoder {
    pub(crate) fn deserialize<T: DeserializeOwned>(
        &mut self,
        path: &Path,
        content: &str,
    ) -> Result<(T, bool), String> {
        deserialize_account_file_with_cipher(path, content, || {
            let cipher = match &self.cipher {
                Some(cipher) => cipher.clone(),
                None => {
                    let cipher = account_file_decryption_cipher()?;
                    self.cipher = Some(cipher.clone());
                    cipher
                }
            };
            Ok(cipher)
        })
    }
}

fn account_file_decryption_cipher() -> Result<Aes256Gcm, String> {
    Aes256Gcm::new_from_slice(&read_key(&key_path()?)?)
        .map_err(|error| format!("初始化账号详情解密失败: {error}"))
}

fn deserialize_account_file_with_cipher<T: DeserializeOwned>(
    path: &Path,
    content: &str,
    decryption_cipher: impl FnOnce() -> Result<Aes256Gcm, String>,
) -> Result<(T, bool), String> {
    if let Ok(envelope) = serde_json::from_str::<SecureAccountEnvelope>(content) {
        let value = decrypt_envelope(&envelope, decryption_cipher()?)?;
        let needs_rotation =
            chrono::Utc::now().timestamp() - envelope.encrypted_at > ROTATION_SECONDS;
        return Ok((value, needs_rotation));
    }

    let value = crate::modules::atomic_write::parse_json_with_auto_restore::<T>(path, content)
        .map_err(|e| format!("解析账号详情失败: {}", e))?;
    Ok((value, true))
}

#[cfg(test)]
mod provider_list_storage_tests {
    use super::*;

    #[test]
    fn provider_list_can_read_its_backup_without_restoring_the_account_file() {
        let dir = tempfile::tempdir().unwrap();
        let primary = dir.path().join("test.json");
        let backup = crate::modules::atomic_write::build_backup_path(&primary).unwrap();
        fs::write(&primary, "invalid").unwrap();
        fs::write(&backup, r#"{"id":"test","email":"test@example.invalid"}"#).unwrap();
        let account = read_for_account_list_observing::<serde_json::Value>(
            dir.path(),
            &primary,
            "test",
            |_, _| panic!("backup is not a current observation"),
        );
        assert_eq!(account.unwrap()["email"], "test@example.invalid");
        assert_eq!(fs::read_to_string(&primary).unwrap(), "invalid");
        assert!(
            read_for_account_list::<serde_json::Value>(dir.path(), &primary, "other").is_none()
        );
        fs::remove_file(&primary).unwrap();
        assert!(read_for_account_list::<serde_json::Value>(dir.path(), &primary, "test").is_none());
    }
}
