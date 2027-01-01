//! Batch deletion for providers backed by one index and one detail per ID.
//! The staging directory is on the same filesystem as the details. The
//! commit bit changes in the SQLite transaction that publishes the new index.
use super::{
    account_file_crypto::lock_account_file_for_write,
    antigravity_account_index_store::{IndexDocument, IndexStore},
    atomic_write::with_path_write_lock,
};
use std::{
    collections::HashSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
};

fn io(error: std::io::Error) -> String {
    format!("账号详情删除失败: {error}")
}

fn paths(dir: &Path, id: &str) -> Result<(PathBuf, PathBuf), String> {
    let name = format!("{id}.json");
    if id.is_empty()
        || id.contains(['/', '\\'])
        || Path::new(&name).file_name() != Some(name.as_ref())
    {
        return Err("账号 ID 非法".into());
    }
    Ok((
        dir.join(name),
        dir.join(".pending-delete").join(format!("{id}.pending")),
    ))
}

fn detail_present(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() || metadata.is_symlink() => Ok(true),
        Ok(_) => Err(format!("账号详情不是普通文件: {}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(e)),
    }
}

fn stage(dir: &Path, id: &str) -> Result<(), String> {
    let (original, pending) = paths(dir, id)?;
    let _account = lock_account_file_for_write(&original)?;
    with_path_write_lock(&original, || {
        if detail_present(&original)? {
            fs::rename(&original, &pending).map_err(io)?;
        }
        Ok(())
    })
}

fn finish<T: IndexDocument>(
    store: &IndexStore<T>,
    dir: &Path,
    ids: &[String],
    committed: bool,
) -> Result<(), String> {
    if committed {
        use super::codebuddy_cli::Region;
        let region = match dir.file_name().and_then(|name| name.to_str()) {
            Some("codebuddy_accounts") => Some(Region::International),
            Some("codebuddy_cn_accounts") => Some(Region::China),
            _ => None,
        };
        if let (Some(region), Some(root)) = (region, dir.parent()) {
            super::codebuddy_terminal_follow::clear_removed_pointer(root, region, ids);
        }
    }
    for id in ids {
        let (original, pending) = paths(dir, id)?;
        if !detail_present(&pending)? {
            continue;
        }
        if committed {
            // A new login with the same ID may already have its own detail.
            fs::remove_file(&pending).map_err(io)?;
        } else {
            let _account = lock_account_file_for_write(&original)?;
            with_path_write_lock(&original, || {
                if detail_present(&original)? {
                    // The user logged in again before recovery. Keep their new
                    // login active and the original bytes out of the live index.
                    let backup = dir.join(format!("{}.delete-conflict", uuid::Uuid::new_v4()));
                    fs::rename(&pending, &backup).map_err(io)?;
                    super::logger::log_warn(&format!(
                        "[Account Delete] 已保留新登录，旧详情另存于 {}",
                        backup.display()
                    ));
                    return Ok(());
                }
                fs::rename(&pending, &original).map_err(io)
            })?;
        }
    }
    fs::remove_dir(dir.join(".pending-delete")).map_err(io)?;
    store.finish_detail_delete()
}

fn pending(dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(dir.join(".pending-delete")) {
        Ok(entry) if entry.is_dir() => Ok(true),
        Ok(_) => Err("账号删除暂存目录异常".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io(e)),
    }
}

fn recover_locked<T: IndexDocument>(store: &IndexStore<T>, dir: &Path) -> Result<(), String> {
    if !pending(dir)? {
        return Ok(());
    }
    let (ids, committed) = store.pending_detail_delete()?;
    finish(store, dir, &ids, committed)
}

pub(crate) fn recover<T: IndexDocument>(store: &IndexStore<T>) -> Result<bool, String> {
    let dir = store.legacy_path().with_extension("");
    if pending(&dir)? {
        let Some(_writer) = store.try_lock_writes()? else {
            return Ok(false);
        };
        recover_locked(store, &dir)?;
    }
    Ok(true)
}

pub(super) fn remove<T: IndexDocument>(
    lock: &Mutex<()>,
    store: IndexStore<T>,
    account_ids: &[String],
    update: impl FnOnce(&HashSet<&str>) -> Result<T, String>,
) -> Result<(), String> {
    if account_ids.is_empty() {
        return Ok(());
    }
    let dir = store.legacy_path().with_extension("");
    let mut selected = HashSet::new();
    let ids: Vec<_> = account_ids
        .iter()
        .filter(|id| selected.insert(id.as_str()))
        .cloned()
        .collect();
    for id in &ids {
        detail_present(&paths(&dir, id)?.0)?;
    }

    let guard = lock.lock().map_err(|_| "获取账号写入锁失败")?;
    let _writer = store.lock_writes()?;
    recover_locked(&store, &dir)?;
    let index = update(&selected)?;
    fs::create_dir_all(&dir).map_err(io)?;
    store.begin_detail_delete(&ids)?;
    fs::create_dir(dir.join(".pending-delete")).map_err(io)?;
    let result = ids
        .iter()
        .try_for_each(|id| stage(&dir, id))
        .and_then(|_| store.commit_detail_delete(&index, &ids));
    if let Err(error) = result {
        // Also re-read the marker after an ambiguous SQLite commit failure.
        return match recover_locked(&store, &dir) {
            Ok(()) => Err(error),
            Err(recovery) => Err(format!("{error}；待恢复: {recovery}")),
        };
    }
    drop(guard);
    finish(&store, &dir, &ids, true).map_err(|error| {
        super::i18n::translate(
            &super::config::get_user_config().language,
            "common.accountDeletePending",
            &[("count", &ids.len().to_string()), ("error", &error)],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::github_copilot::GitHubCopilotAccountIndex;

    #[test]
    fn interrupted_detail_delete_distinguishes_commit_and_reimport() {
        let root = tempfile::tempdir().unwrap();
        let store = super::super::provider_account_index::store::<GitHubCopilotAccountIndex>(
            &root.path().join("github_copilot_accounts.json"),
        )
        .unwrap();
        let dir = store.legacy_path().with_extension("");
        fs::create_dir(&dir).unwrap();
        let ids = vec!["a".to_string()];
        let (original, staged) = paths(&dir, "a").unwrap();
        fs::write(&original, "before").unwrap();
        let start = || {
            store.begin_detail_delete(&ids).unwrap();
            fs::create_dir(dir.join(".pending-delete")).unwrap();
            stage(&dir, "a").unwrap();
        };
        start();
        assert!(staged.exists());
        assert!(recover(&store).unwrap());
        assert_eq!(fs::read_to_string(&original).unwrap(), "before");
        start();
        store
            .commit_detail_delete(&GitHubCopilotAccountIndex::new(), &ids)
            .unwrap();
        fs::write(&original, "new login").unwrap();
        assert!(recover(&store).unwrap());
        assert_eq!(fs::read_to_string(&original).unwrap(), "new login");
        assert!(!staged.exists());
        start();
        fs::write(&original, "concurrent").unwrap();
        assert!(recover(&store).unwrap());
        assert_eq!(fs::read_to_string(&original).unwrap(), "concurrent");
        assert!(!pending(&dir).unwrap());
        let backup = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".delete-conflict")
            })
            .unwrap();
        assert_eq!(fs::read_to_string(backup.path()).unwrap(), "new login");
        start();
        assert!(recover(&store).unwrap());
        assert_eq!(fs::read_to_string(&original).unwrap(), "concurrent");
    }
}
