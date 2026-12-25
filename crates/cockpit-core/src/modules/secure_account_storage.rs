use crate::models::codex::CodexAccount;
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
    write_snapshot(root, path, kind, current, &next).map(drop)
}

fn write_snapshot(
    root: &Path,
    path: &Path,
    kind: &str,
    current: Option<Value>,
    next: &Value,
) -> Result<String, String> {
    let key = read_or_create_key_at(&root.join(KEY_FILE))?;
    let seal = |value: &Value| {
        let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
        serialize_with_cipher(kind, &bytes, cipher(&key)?)
    };
    if let Some(previous) = current {
        atomic_write::write_secret_string_atomic(&backup_path(path), &seal(&previous)?)?;
    }
    let written = seal(next)?;
    atomic_write::write_secret_string_atomic(path, &written)?;
    Ok(written)
}

/// The CLI holds the profile transaction lock. Updating the current intent
/// must not leave an older set of login bytes behind as a .bak file.
pub(super) fn write_recovery(
    root: &Path,
    path: &Path,
    record: &impl Serialize,
) -> Result<(), String> {
    let value = serde_json::to_value(record).map_err(|error| error.to_string())?;
    write_snapshot(root, path, "codex-cli-recovery", None, &value).map(drop)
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

/// A CLI switch owns its timestamps, not a desktop account snapshot. Re-read
/// the encrypted document under the same lock used by the desktop writer.
pub(crate) fn touch_codex_switch(
    root: &Path,
    path: &Path,
    selected: &CodexAccount,
    commit_index: impl FnOnce(&CodexAccount) -> Result<(), String>,
) -> Result<CodexAccount, String> {
    update_codex_document(
        root,
        path,
        selected,
        |current, next| {
            current.last_used = selected.last_used;
            next["last_used"] = selected.last_used.into();
            let last_switched = next["last_switched_at"]
                .as_i64()
                .map(super::epoch_time::epoch_seconds);
            next["last_switched_at"] = last_switched
                .unwrap_or_default()
                .max(selected.last_used)
                .into();
            Ok(())
        },
        commit_index,
    )
}

/// A token response can arrive after a desktop edit. Apply the response to
/// the current account and copy only changed authentication fields.
pub(super) fn update_codex_auth(
    root: &Path,
    path: &Path,
    selected: &CodexAccount,
    update: impl FnOnce(&mut CodexAccount),
) -> Result<CodexAccount, String> {
    fn patch(next: &mut Value, before: &Value, after: &Value, fields: &[&str]) {
        for &key in fields {
            if before.get(key) == after.get(key) {
                continue;
            }
            if let Some(value) = after.get(key) {
                next[key] = value.clone();
            } else if let Some(values) = next.as_object_mut() {
                values.remove(key);
            }
        }
    }
    update_codex_document(
        root,
        path,
        selected,
        |current, next| {
            let before = serde_json::to_value(&*current).map_err(|e| e.to_string())?;
            update(current);
            let after = serde_json::to_value(&*current).map_err(|e| e.to_string())?;
            patch(
                &mut next["tokens"],
                &before["tokens"],
                &after["tokens"],
                &["id_token", "access_token", "refresh_token"],
            );
            patch(
                next,
                &before,
                &after,
                &[
                    "email",
                    "user_id",
                    "account_id",
                    "organization_id",
                    "plan_type",
                    "token_generation",
                    "token_updated_at",
                    "token_source_mode",
                    "requires_reauth",
                    "reauth_reason",
                ],
            );
            Ok(())
        },
        |_| Ok(()),
    )
}

fn update_codex_document(
    root: &Path,
    path: &Path,
    selected: &CodexAccount,
    update: impl FnOnce(&mut CodexAccount, &mut Value) -> Result<(), String>,
    commit_index: impl FnOnce(&CodexAccount) -> Result<(), String>,
) -> Result<CodexAccount, String> {
    let _lock = lock_account_file_for_write(path)?;
    use sha2::{Digest, Sha256};
    let original = match fs::read_to_string(path) {
        Ok(contents) => Some(contents),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    let previous: Value = match original.as_deref() {
        Some(contents) => decode(root, contents)?,
        None => super::codex_account_index_store::read_legacy(path)?
            .ok_or("CODEX_ACCOUNT_DETAILS_UNAVAILABLE")?,
    };
    let mut current: CodexAccount =
        serde_json::from_value(previous.clone()).map_err(|e| e.to_string())?;
    if current.id != selected.id
        || current.token_generation != selected.token_generation
        || current.openai_api_key != selected.openai_api_key
        || current.tokens.access_token != selected.tokens.access_token
        || current.tokens.refresh_token != selected.tokens.refresh_token
        || current.tokens.id_token != selected.tokens.id_token
        || current.auth_mode != selected.auth_mode
        || current.api_base_url != selected.api_base_url
        || current.account_id != selected.account_id
        || current.api_provider_id != selected.api_provider_id
        || super::codex_account_index_store::deleted(root, &selected.id)?
    {
        return Err("CODEX_STALE_ACCOUNT".into());
    }
    let mut next = previous.clone();
    update(&mut current, &mut next)?;
    let written = write_snapshot(
        root,
        path,
        "codex",
        original.as_ref().map(|_| previous),
        &next,
    )?;
    if let Err(error) = commit_index(&current) {
        let digest = Sha256::digest(written.as_bytes()).into();
        let restored = match original {
            Some(raw) => {
                atomic_write::write_secret_string_atomic_if_hash_matches(path, digest, || Ok(raw))
            }
            None => atomic_write::remove_file_if_hash_matches(path, digest),
        };
        return match restored {
            Ok(true) => Err(error),
            Ok(false) => Err(format!("{error} · CODEX_STALE_ACCOUNT")),
            Err(rollback) => Err(format!(
                "{error} · CODEX_TIMESTAMP_RESTORE_FAILED: {rollback}"
            )),
        };
    }
    Ok(current)
}

#[cfg(test)]
mod switch_write_tests {
    use super::*;
    #[test]
    fn credential_refresh_merges_into_latest_notes_and_rejects_a_superseded_login() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("fixture.json");
        let mut initial = serde_json::json!({
            "id":"fixture", "email":"fixture@example.invalid", "created_at":1, "last_used":2,
            "tokens":{"access_token":"old","id_token":"","future_field":"untouched"},
            "requires_reauth":true, "reauth_reason":"earlier", "new_desktop_option":42,
            "api_credential_ref":"source", "egress_proxy_client_defaults":true
        });
        let selected: crate::models::codex::CodexAccount =
            serde_json::from_value(initial.clone()).unwrap();
        initial["tags"] = serde_json::json!(["updated"]);
        initial["account_note"] = "changed during refresh".into();
        write_at(tmp.path(), &path, "codex", &initial, &[]).unwrap();
        let saved = update_codex_auth(tmp.path(), &path, &selected, |current| {
            current.tokens.access_token = "renewed".into();
            current.token_generation += 1;
            current.requires_reauth = false;
            current.reauth_reason = None;
        })
        .unwrap();
        assert_eq!(saved.tags.unwrap(), ["updated"]);
        initial["tokens"]["access_token"] = "renewed".into();
        initial["token_generation"] = 1.into();
        initial.as_object_mut().unwrap().remove("requires_reauth");
        initial.as_object_mut().unwrap().remove("reauth_reason");
        assert_eq!(read_at::<Value>(tmp.path(), &path).unwrap(), initial);
        assert!(update_codex_auth(tmp.path(), &path, &selected, |current| {
            current.requires_reauth = true;
        })
        .is_err());
        assert_eq!(read_at::<Value>(tmp.path(), &path).unwrap(), initial);
    }

    #[test]
    fn switching_only_updates_timestamps_and_preserves_desktop_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("fixture.json");
        let initial = serde_json::json!({
            "id":"fixture", "email":"fixture@example.invalid", "created_at":1,"last_used":2,
            "tokens":{"access_token":"dummy","id_token":""}, "account_note":"current",
            "egress_proxy_client_defaults":true, "api_credential_ref":"source",
            "api_credential_kind":"workbuddy_acp", "acp_models":[{"id":"model"}],
            "acp_launch_settings":{"fixture":{}}, "workbuddy_model_catalog_scope":"scope",
            "opencode_go_model_catalog_version":1, "new_desktop_option":42
        });
        write_at(tmp.path(), &path, "codex", &initial, &[]).unwrap();
        let mut account: crate::models::codex::CodexAccount = read_at(tmp.path(), &path).unwrap();
        account.last_used = 10;
        let saved = touch_codex_switch(tmp.path(), &path, &account, |_| Ok(())).unwrap();
        assert_eq!(saved.last_used, 10);
        let actual: Value = read_at(tmp.path(), &path).unwrap();
        let mut expected = initial;
        expected["last_used"] = 10.into();
        expected["last_switched_at"] = 10.into();
        assert_eq!(actual, expected);
        account.last_used = 20;
        let err = touch_codex_switch(tmp.path(), &path, &account, |_| Err("stale index".into()));
        assert_eq!(err.unwrap_err(), "stale index");
        assert_eq!(read_at::<Value>(tmp.path(), &path).unwrap(), expected);
        // A newer external write must not be rolled back along with this switch.
        let newer = serde_json::json!({"id":"fixture","last_used":30,"label":"newer"});
        let err = touch_codex_switch(tmp.path(), &path, &account, |_| {
            fs::write(&path, newer.to_string()).unwrap();
            Err("stale index".into())
        });
        assert!(err.is_err());
        assert_eq!(read_at::<Value>(tmp.path(), &path).unwrap(), newer);
        fs::remove_file(&path).unwrap();
        assert!(touch_codex_switch(tmp.path(), &path, &account, |_| Ok(())).is_err());
        assert!(!path.exists());
    }
}
