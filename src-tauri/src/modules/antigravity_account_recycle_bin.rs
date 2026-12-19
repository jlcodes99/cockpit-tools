use super::{
    deserialize_account_from_storage, get_accounts_dir, get_data_dir, index_store,
    invalidate_list_accounts_cache, load_account_index_locked, lock_account_index,
    save_account_index_locked, serialize_account_for_storage, Account, AccountSummary,
};
use crate::modules::{
    account_file_crypto::lock_account_file_for_write,
    atomic_write::{remove_file_locked, write_secret_string_atomic},
    secure_account_storage::deserialize_encrypted_snapshot,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
pub struct RecycledAccount {
    id: String,
    account_id: String,
    email: String,
    plan_type: Option<String>,
    deleted_at: i64,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    summary: RecycledAccount,
    encrypted_account: String,
}

fn recycle_dir() -> Result<PathBuf, String> {
    Ok(get_data_dir()?.join("antigravity_account_recycle_bin"))
}

fn recycle_path(id: &str) -> Result<PathBuf, String> {
    Uuid::parse_str(id).map_err(|_| "Invalid recycle entry ID".to_string())?;
    Ok(recycle_dir()?.join(format!("{id}.json")))
}

fn account_path(id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Invalid Antigravity account ID".into());
    }
    Ok(get_accounts_dir()?.join(format!("{id}.json")))
}

fn parse_snapshot(id: &str, content: &str) -> Result<Snapshot, String> {
    let snapshot: Snapshot = serde_json::from_str(content)
        .map_err(|error| format!("Invalid recycled account: {error}"))?;
    if snapshot.summary.id != id {
        return Err("Recycle entry identity mismatch".into());
    }
    Ok(snapshot)
}

fn read_snapshot(id: &str) -> Result<Snapshot, String> {
    let content = fs::read_to_string(recycle_path(id)?)
        .map_err(|error| format!("Cannot read recycled account: {error}"))?;
    parse_snapshot(id, &content)
}

impl Snapshot {
    fn into_account(self) -> Result<Account, String> {
        let account: Account = deserialize_encrypted_snapshot(&self.encrypted_account)?;
        if account.id != self.summary.account_id {
            return Err("Recycled account identity mismatch".into());
        }
        Ok(account)
    }
}

pub(super) fn move_account(id: &str, require_present: bool) -> Result<(), String> {
    let path = account_path(id)?;
    let _index_lock = lock_account_index()?;
    let store = index_store()?;
    let active_match = store.active_contains_account(id)?;
    let legacy = if active_match.is_none() {
        Some(load_account_index_locked()?)
    } else {
        None
    };
    let exists = active_match.unwrap_or_else(|| {
        legacy
            .as_ref()
            .is_some_and(|index| index.accounts.iter().any(|summary| summary.id == id))
    });
    if !exists {
        return if require_present {
            Err(format!("找不到账号 ID: {id}"))
        } else {
            Ok(())
        };
    }

    let file_lock = lock_account_file_for_write(&path)?;
    let content =
        fs::read_to_string(&path).map_err(|error| format!("Cannot read account: {error}"))?;
    let account = deserialize_account_from_storage(&path, &content)?;
    if account.id != id {
        return Err("Account identity mismatch".into());
    }
    let recycle_id = Uuid::new_v4().to_string();
    let snapshot = Snapshot {
        summary: RecycledAccount {
            id: recycle_id.clone(),
            account_id: id.to_string(),
            email: account.email.clone(),
            plan_type: account
                .quota
                .as_ref()
                .and_then(|quota| quota.subscription_tier.clone()),
            deleted_at: chrono::Utc::now().timestamp(),
        },
        encrypted_account: serialize_account_for_storage(&account)?,
    };
    let archive = recycle_path(&recycle_id)?;
    let encoded = serde_json::to_string(&snapshot).map_err(|error| error.to_string())?;
    write_secret_string_atomic(&archive, &encoded)?;

    // A backup can outlive a legacy account file. Remove it while the encrypted
    // snapshot is available, so the account cannot be rediscovered by index repair.
    if let Err(error) =
        remove_file_locked(&path.with_extension("json.bak")).and_then(|_| remove_file_locked(&path))
    {
        remove_file_locked(&archive).map_err(|cleanup| format!("{error}; {cleanup}"))?;
        return Err(error);
    }

    let saved = if let Some(mut index) = legacy {
        index.accounts.retain(|summary| summary.id != id);
        if index.current_account_id.as_deref() == Some(id) {
            index.current_account_id = None;
        }
        save_account_index_locked(&index)
    } else {
        store.remove_active_account(id)
    };
    if let Err(error) = saved {
        // If rollback also fails, the snapshot remains recoverable.
        write_secret_string_atomic(&path, &snapshot.encrypted_account)
            .and_then(|_| remove_file_locked(&archive).map(|_| ()))
            .map_err(|rollback| format!("{error}; {rollback}"))?;
        return Err(error);
    }
    super::active_sync::notify_account_catalog_updated(id);
    invalidate_list_accounts_cache();
    drop(file_lock);

    if get_data_dir()
        .and_then(|data| super::isolated_cli::remove_token(&data, id).map_err(|e| e.to_string()))
        .is_err()
    {
        crate::modules::logger::log_warn("[Antigravity Recycle Bin] Isolated CLI token cleanup failed");
    }
    if let Err(error) = crate::modules::antigravity_proxy::account_deleted(id) {
        crate::modules::logger::log_warn(&format!(
            "[Antigravity Recycle Bin] Account moved; proxy cleanup failed: account={id}, error={error}"
        ));
    }
    use crate::modules::account_groups_store;
    if let Err(error) = account_groups_store::store(account_groups_store::ANTIGRAVITY)
        .and_then(|groups| groups.remove_member(id))
    {
        crate::modules::logger::log_warn(&format!(
            "[Antigravity Recycle Bin] Account moved; group cleanup failed: account={id}, error={error}"
        ));
    }
    Ok(())
}

pub fn list() -> Result<Vec<RecycledAccount>, String> {
    let entries = match fs::read_dir(recycle_dir()?) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Cannot list recycled accounts: {error}")),
    };
    let mut accounts = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or("Invalid recycle entry filename")?;
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Cannot read recycled account: {error}")),
        };
        accounts.push(parse_snapshot(id, &content)?.summary);
    }
    accounts.sort_by(|left, right| {
        right
            .deleted_at
            .cmp(&left.deleted_at)
            .then(left.id.cmp(&right.id))
    });
    Ok(accounts)
}

pub fn restore(id: &str) -> Result<(), String> {
    let _index_lock = lock_account_index()?;
    let archive = recycle_path(id)?;
    let mut account = read_snapshot(id)?.into_account()?;
    let path = account_path(&account.id)?;
    let mut index = load_account_index_locked()?;
    let _file_lock = lock_account_file_for_write(&path)?;

    // Imports can reuse a legacy account's email with a different storage ID.
    if index.accounts.iter().any(|summary| {
        summary.id != account.id
            && summary
                .email
                .trim()
                .eq_ignore_ascii_case(account.email.trim())
    }) {
        return Err("This account already exists; its recycled copy was kept".into());
    }
    let recreated = match fs::read_to_string(&path) {
        Ok(content) => {
            let (current, _) = super::decode_account_storage_snapshot(&content)?;
            if current.id != account.id || current.storage_generation.as_deref() != Some(id) {
                return Err("This account already exists; its recycled copy was kept".into());
            }
            // Resume an interrupted restore without overwriting subsequent edits.
            account = current;
            false
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            account.storage_generation = Some(id.to_string());
            write_secret_string_atomic(&path, &serialize_account_for_storage(&account)?)?;
            if index.current_account_id.as_deref() == Some(&account.id) {
                index.current_account_id = None;
            }
            true
        }
        Err(error) => return Err(format!("Cannot read active account: {error}")),
    };
    if !index
        .accounts
        .iter()
        .any(|summary| summary.id == account.id)
    {
        index.accounts.push(AccountSummary {
            id: account.id.clone(),
            email: account.email,
            name: account.name,
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }
    if let Err(error) = save_account_index_locked(&index) {
        if recreated {
            remove_file_locked(&path).map_err(|rollback| format!("{error}; {rollback}"))?;
        }
        return Err(error);
    }
    super::active_sync::notify_account_catalog_updated(&account.id);
    if let Err(error) = remove_file_locked(&archive) {
        crate::modules::logger::log_warn(&format!(
            "[Antigravity Recycle Bin] Account restored; snapshot cleanup failed: entry={id}, error={error}"
        ));
    }
    Ok(())
}

pub fn delete(id: &str) -> Result<(), String> {
    let _index_lock = lock_account_index()?;
    let archive = recycle_path(id)?;
    let content = match fs::read_to_string(&archive) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Cannot read recycled account: {error}")),
    };
    let account_id = parse_snapshot(id, &content)?.summary.account_id;
    let path = account_path(&account_id)?;
    if !path.try_exists().map_err(|error| error.to_string())? {
        // A process can stop after removing the detail and before committing the index.
        let store = index_store()?;
        match store.active_contains_account(&account_id)? {
            Some(true) => {
                store.remove_active_account(&account_id)?;
                invalidate_list_accounts_cache();
            }
            Some(false) => {}
            None => {
                let mut index = load_account_index_locked()?;
                let previous_len = index.accounts.len();
                index.accounts.retain(|summary| summary.id != account_id);
                if index.accounts.len() != previous_len {
                    if index.current_account_id.as_deref() == Some(&account_id) {
                        index.current_account_id = None;
                    }
                    save_account_index_locked(&index)?;
                }
            }
        }
    }
    remove_file_locked(&archive)?;
    Ok(())
}

pub fn export(ids: &[String], path: &str) -> Result<(), String> {
    if ids.is_empty() {
        return Err("No recycled accounts selected".into());
    }
    let path = Path::new(path);
    let filename = path.file_name().ok_or("Invalid export filename")?;
    let parent = path
        .parent()
        .ok_or("Invalid export directory")?
        .canonicalize()
        .map_err(|error| format!("Cannot access export directory: {error}"))?;
    let data_dir = get_data_dir()?
        .canonicalize()
        .map_err(|error| format!("Cannot resolve account storage directory: {error}"))?;
    if parent.starts_with(data_dir) {
        return Err("Choose an export location outside the application data directory".into());
    }

    let mut seen = HashSet::new();
    let mut accounts = Vec::with_capacity(ids.len());
    for id in ids {
        if seen.insert(id) {
            accounts.push(read_snapshot(id)?.into_account()?);
        }
    }
    let content = crate::modules::import::serialize_accounts_for_export(accounts)?;
    write_secret_string_atomic(&parent.join(filename), &content)
}
