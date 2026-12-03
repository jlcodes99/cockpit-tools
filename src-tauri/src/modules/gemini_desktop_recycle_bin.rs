use super::{
    atomic_write,
    gemini_desktop_account::{now, uuid, Store},
    secure_account_storage::LocalVaultCipher,
};
use crate::models::gemini_desktop::{
    GeminiDesktopAccount, GeminiDesktopAccountRecord, GeminiRecycledAccount,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const DIRECTORY: &str = "gemini_desktop_account_recycle_bin";
const KIND: &str = "gemini_desktop_recycled_detail";

#[derive(Serialize, Deserialize)]
struct Entry {
    view: GeminiRecycledAccount,
    sealed: String,
}

fn path(store: &Store, id: &str) -> Result<PathBuf, String> {
    Ok(store
        .root
        .join(DIRECTORY)
        .join(format!("{}.json", uuid(id)?)))
}

fn read(path: &Path, id: &str) -> Result<Entry, String> {
    let contents =
        fs::read_to_string(path).map_err(|error| format!("GEMINI_RECYCLE_READ: {error}"))?;
    let entry: Entry = serde_json::from_str(&contents).map_err(|_| "GEMINI_RECYCLE_INVALID")?;
    if entry.view.recycle_id != id || entry.view.account.id != id {
        return Err("GEMINI_RECYCLE_ID_MISMATCH".into());
    }
    Ok(entry)
}

fn read_detail(store: &Store, id: &str) -> Result<GeminiDesktopAccountRecord, String> {
    let entry = read(&path(store, id)?, id)?;
    let record: GeminiDesktopAccountRecord =
        LocalVaultCipher::open(&store.root, false)?.unseal(KIND, &entry.sealed)?;
    if record.account.id != id {
        return Err("GEMINI_RECYCLE_ID_MISMATCH".into());
    }
    Ok(record)
}

pub(crate) fn remove_accounts(store: &Store, ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let _lock = store.lock()?;
    let mut index = store.index()?;
    if ids.iter().all(|id| !index.accounts.contains_key(id)) {
        return Ok(());
    }
    let vault = LocalVaultCipher::open(&store.root, false)?;
    let mut removed = HashSet::new();
    for id in ids {
        if !index.accounts.contains_key(id) || !removed.insert(id.as_str()) {
            continue;
        }
        let record = store.read_from(&index, id)?;
        let sealed = vault.seal(KIND, &record)?;
        let entry = Entry {
            view: GeminiRecycledAccount {
                recycle_id: id.clone(),
                deleted_at: now(),
                account: record.account,
            },
            sealed,
        };
        let encoded = serde_json::to_string(&entry).map_err(|_| "GEMINI_RECYCLE_INVALID")?;
        atomic_write::write_secret_string_atomic(&path(store, id)?, &encoded)?;
    }
    if removed.is_empty() {
        return Ok(());
    }
    // Staged recycle entries stay invisible until this atomic index update commits.
    index
        .accounts
        .retain(|id, _| !removed.contains(id.as_str()));
    if index
        .current_account_id
        .as_deref()
        .is_some_and(|id| removed.contains(id))
    {
        index.current_account_id = None;
    }
    store.write_index(&index)?;
    for id in removed {
        if let Err(error) = store.remove_detail(id) {
            super::logger::log_warn(&format!("[Gemini Desktop] detail cleanup pending: {error}"));
        }
    }
    Ok(())
}

pub(crate) fn list(store: &Store) -> Result<Vec<GeminiRecycledAccount>, String> {
    let _lock = store.lock()?;
    let index = store.index()?;
    let directory = match fs::read_dir(store.root.join(DIRECTORY)) {
        Ok(directory) => directory,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("GEMINI_RECYCLE_READ: {error}")),
    };
    let mut entries = Vec::new();
    for file in directory {
        let path = file
            .map_err(|error| format!("GEMINI_RECYCLE_READ: {error}"))?
            .path();
        let Some(id) = path.file_stem().and_then(std::ffi::OsStr::to_str) else {
            continue;
        };
        if path.extension().is_some_and(|ext| ext == "json")
            && uuid(id).is_ok()
            && !index.accounts.contains_key(id)
        {
            entries.push(read(&path, id)?.view);
        }
    }
    entries.sort_by(|a, b| {
        b.deleted_at
            .cmp(&a.deleted_at)
            .then_with(|| a.recycle_id.cmp(&b.recycle_id))
    });
    Ok(entries)
}

pub(crate) fn restore(store: &Store, id: &str) -> Result<GeminiDesktopAccount, String> {
    let _lock = store.lock()?;
    let mut index = store.index()?;
    if index.accounts.contains_key(id) {
        return Err("GEMINI_RECYCLE_ALREADY_RESTORED".into());
    }
    let record = read_detail(store, id)?;
    if store.find_identity(&index, &record)?.is_some()
        || record.account.user_alias.as_ref().is_some_and(|alias| {
            index
                .accounts
                .values()
                .any(|row| row.view.user_alias.as_ref() == Some(alias))
        })
    {
        return Err("GEMINI_RECYCLE_ACCOUNT_CONFLICT".into());
    }
    let view = store.save(&mut index, record)?;
    if let Err(error) = atomic_write::remove_file_locked(&path(store, id)?) {
        super::logger::log_warn(&format!(
            "[Gemini Desktop] restored recycle entry cleanup pending: {error}"
        ));
    }
    Ok(view)
}

pub(crate) fn delete(store: &Store, ids: &[String]) -> Result<(), String> {
    let _lock = store.lock()?;
    let index = store.index()?;
    let paths = ids
        .iter()
        .map(|id| {
            if index.accounts.contains_key(id) {
                return Err("GEMINI_RECYCLE_ENTRY_ACTIVE".into());
            }
            path(store, id)
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (id, target) in ids.iter().zip(paths) {
        // Remove an orphaned encrypted detail left by interrupted cleanup first.
        store.remove_detail(id)?;
        #[cfg(target_os = "windows")]
        super::gemini_desktop_windows_web::remove_saved_profile(&store.root, id);
        atomic_write::remove_file_locked(&target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delete_restore_and_permanently_remove_encrypted_detail() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            root: temp.path().to_owned(),
        };
        let mut record = GeminiDesktopAccountRecord::default();
        record.account.email = Some("fixture@example.com".into());
        record.refresh_token = Some("recycle_test_token".into());
        let account = store.upsert(record, None).unwrap();
        let ids = [account.id.clone()];
        remove_accounts(&store, &ids).unwrap();
        assert!(store.list().unwrap().is_empty());
        let recycled = list(&store).unwrap();
        assert_eq!(recycled[0].account.id, account.id);
        assert!(!fs::read_to_string(path(&store, &account.id).unwrap())
            .unwrap()
            .contains("recycle_test_token"));
        assert_eq!(restore(&store, &account.id).unwrap().id, account.id);
        assert!(list(&store).unwrap().is_empty());
        assert!(delete(&store, &ids).is_err());
        assert_eq!(
            store.read(&account.id).unwrap().refresh_token.as_deref(),
            Some("recycle_test_token")
        );
        remove_accounts(&store, &ids).unwrap();
        delete(&store, &ids).unwrap();
        assert!(list(&store).unwrap().is_empty());
        assert!(restore(&store, &account.id).is_err());
    }
}

#[cfg(test)]
mod transaction_tests {
    use super::*;

    fn create_account(store: &Store, gaia_id: &str) -> GeminiDesktopAccount {
        let mut record = GeminiDesktopAccountRecord {
            refresh_token: Some(format!("fixture_{gaia_id}")),
            ..Default::default()
        };
        record.account.gaia_id = Some(gaia_id.to_owned());
        record.account.email = Some(format!("{gaia_id}@example.test"));
        store.upsert(record, None).unwrap()
    }

    #[test]
    fn restore_keeps_the_recycle_entry_when_the_same_identity_has_been_reimported() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            root: temp.path().to_owned(),
        };
        let original = create_account(&store, "identity");
        remove_accounts(&store, std::slice::from_ref(&original.id)).unwrap();
        let replacement = create_account(&store, "identity");
        assert_ne!(replacement.id, original.id);
        let error = restore(&store, &original.id).unwrap_err();
        assert_eq!(error, "GEMINI_RECYCLE_ACCOUNT_CONFLICT");
        assert_eq!(list(&store).unwrap()[0].recycle_id, original.id);
        assert_eq!(store.list().unwrap()[0].id, replacement.id);
    }

    #[test]
    fn staged_entry_is_hidden_until_account_deletion_commits() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            root: temp.path().to_owned(),
        };
        let account = create_account(&store, "identity");
        let record = store.read(&account.id).unwrap();
        let entry = Entry {
            view: GeminiRecycledAccount {
                recycle_id: account.id.clone(),
                deleted_at: 1,
                account: account.clone(),
            },
            sealed: LocalVaultCipher::open(&store.root, false)
                .unwrap()
                .seal(KIND, &record)
                .unwrap(),
        };
        let target = path(&store, &account.id).unwrap();
        atomic_write::write_secret_string_atomic(&target, &serde_json::to_string(&entry).unwrap())
            .unwrap();
        assert!(list(&store).unwrap().is_empty());
        assert!(delete(&store, std::slice::from_ref(&account.id)).is_err());
        assert_eq!(
            store.read(&account.id).unwrap().refresh_token,
            record.refresh_token
        );
        remove_accounts(&store, std::slice::from_ref(&account.id)).unwrap();
        assert_eq!(list(&store).unwrap()[0].recycle_id, account.id);
    }

    #[test]
    fn resetting_host_current_on_delete_does_not_promote_another_account() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            root: temp.path().to_owned(),
        };
        let active = create_account(&store, "active");
        let other = create_account(&store, "other");
        let mut index = store.index().unwrap();
        index.current_account_id = Some(active.id.clone());
        store.write_index(&index).unwrap();
        remove_accounts(&store, std::slice::from_ref(&active.id)).unwrap();
        assert_eq!(store.list().unwrap()[0].id, other.id);
        assert!(store.index().unwrap().current_account_id.is_none());
        restore(&store, &active.id).unwrap();
        assert!(store.index().unwrap().current_account_id.is_none());
    }
}
