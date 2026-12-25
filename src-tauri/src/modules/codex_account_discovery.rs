//! Append-only startup discovery. Index reads never infer deletions from a
//! directory listing. Committed IDs are the checkpoint after an interruption.
use super::{
    account_is_tombstoned, account_summary_from_account, load_account_checked, CodexIndexStore,
    CODEX_ACCOUNT_MUTATION_LOCK,
};
use crate::modules::{
    account,
    antigravity_account_index_store::{StoredSummary, BATCH_BYTES, BATCH_ROWS, BATCH_TIME},
    atomic_write,
    codex_account_index_store::{self as store, LEGACY_COMPLETE},
    logger, secure_account_storage,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};
use tauri::Emitter;

fn error(e: impl std::fmt::Display) -> String {
    format!("Codex 账号详情补录失败: {e}")
}

fn stamp(dir: &Path) -> Result<Option<String>, String> {
    match fs::metadata(dir) {
        Ok(metadata) => Ok(Some(
            metadata
                .modified()
                .map_err(error)?
                .duration_since(UNIX_EPOCH)
                .map_err(error)?
                .as_nanos()
                .to_string(),
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(error(e)),
    }
}

pub(super) struct Scan {
    root: PathBuf,
    folders: Vec<PathBuf>,
    current: Option<(fs::ReadDir, PathBuf, String)>,
    pending: Vec<String>,
    changed: bool,
    retry: bool,
}

impl Scan {
    pub(super) fn new() -> Result<Self, String> {
        let root = account::get_data_dir()?;
        let mut folders = vec![root.join("codex_accounts")];
        if !root.join(LEGACY_COMPLETE).try_exists().map_err(error)? {
            if let Some(old) = store::legacy_root()?.filter(|p| p != &root) {
                folders.push(old.join("codex_accounts"));
            }
        }
        Ok(Self {
            root,
            folders,
            current: None,
            pending: Vec::new(),
            changed: false,
            retry: false,
        })
    }

    fn import_legacy(&self, id: &str) -> Result<(), String> {
        let path = self.root.join("codex_accounts").join(format!("{id}.json"));
        if path.try_exists().map_err(error)? || account_is_tombstoned(id) {
            return Ok(());
        }
        let Some(value) = store::read_legacy(&path)? else {
            return Ok(());
        };
        // Validate through the normal compatibility reader. A current write
        // always wins, including one arriving between validation and install.
        let Some(account) = load_account_checked(id)?.filter(|a| a.id == id) else {
            return Err(error("旧账号详情不可读"));
        };
        let raw = if serde_json::from_value::<crate::models::codex::CodexAccount>(value.clone())
            .is_ok()
        {
            value
        } else {
            crate::modules::codex_account_proxy::storage_value(&account)?
        };
        let content = secure_account_storage::serialize_account_file("codex", &raw)?;
        let Some(_guard) = CODEX_ACCOUNT_MUTATION_LOCK.try_lock().ok() else {
            return Err(error("账号正在更新"));
        };
        if !account_is_tombstoned(id) && !path.try_exists().map_err(error)? {
            atomic_write::write_secret_string_atomic_if_absent(&path, &content)?;
        }
        Ok(())
    }

    pub(super) fn advance(&mut self, store: &CodexIndexStore) -> Result<bool, String> {
        let checkpoint = self.root.join("codex-account-discovery-v1");
        if self.current.is_none() {
            let Some(dir) = self.folders.pop() else {
                if self.changed {
                    if let Some(app) = crate::get_app_handle() {
                        let _ = app.emit(
                            "accounts:changed",
                            serde_json::json!({"platformId":"codex","reason":"refresh"}),
                        );
                    }
                }
                return Ok(true);
            };
            let Some(version) = stamp(&dir)? else {
                return Ok(false);
            };
            if dir == self.root.join("codex_accounts")
                && fs::read_to_string(&checkpoint).ok().as_ref() == Some(&version)
            {
                return Ok(false);
            }
            self.current = Some((fs::read_dir(&dir).map_err(error)?, dir, version));
            self.retry = false;
        }
        let (entries, dir, version) = self.current.as_mut().unwrap();
        let legacy = dir.parent() != Some(self.root.as_path());
        let start = Instant::now();
        if self.pending.is_empty() {
            let mut ids = Vec::new();
            let mut end = false;
            for _ in 0..BATCH_ROWS {
                let Some(entry) = entries.next() else {
                    end = true;
                    break;
                };
                let entry = entry.map_err(error)?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("json")
                    && entry.file_type().map_err(error)?.is_file()
                {
                    if let Some(id) = path.file_stem().and_then(|s| s.to_str()) {
                        ids.push(id.to_owned());
                    }
                }
                if start.elapsed() >= BATCH_TIME {
                    break;
                }
            }
            if ids.is_empty() && end {
                if !self.retry && stamp(dir)?.as_ref() == Some(version) {
                    let output = if legacy {
                        self.root.join(LEGACY_COMPLETE)
                    } else {
                        checkpoint
                    };
                    atomic_write::write_string_atomic(&output, version)?;
                }
                self.current = None;
                return Ok(false);
            }
            self.pending = if legacy {
                ids
            } else {
                match store.missing_recovery_ids(&ids) {
                    Ok(missing) => missing,
                    Err(e) => {
                        self.retry = true;
                        return Err(e);
                    }
                }
            };
        }
        let mut bytes = 0u64;
        let mut staged = Vec::new();
        while let Some(id) = self.pending.last().cloned() {
            let source = self.current.as_ref().unwrap().1.join(format!("{id}.json"));
            let size = fs::metadata(source).map(|v| v.len()).unwrap_or_default();
            if bytes > 0
                && (bytes.saturating_add(size) > BATCH_BYTES || start.elapsed() >= BATCH_TIME)
            {
                break;
            }
            self.pending.pop();
            if account_is_tombstoned(&id) {
                continue;
            }
            if size > BATCH_BYTES {
                // Leave oversized historical inputs available through the normal
                // reader without allocating them on the maintenance worker.
                self.retry = true;
                logger::log_warn("[Codex Account] large detail deferred during discovery");
                continue;
            }
            bytes += size;
            if legacy {
                if let Err(e) = self.import_legacy(&id) {
                    self.retry = true;
                    logger::log_warn(&format!("[Codex Account] {e}"));
                }
                continue;
            }
            match load_account_checked(&id) {
                Ok(Some(a)) if a.id == id => {
                    let s = account_summary_from_account(&a);
                    staged.push(StoredSummary {
                        id: s.id,
                        email: s.email,
                        created_at: s.created_at,
                        last_used: s.last_used,
                        plan_type: s.plan_type,
                        subscription_active_until: s.subscription_active_until,
                        ..Default::default()
                    });
                }
                _ => {
                    self.retry = true;
                    logger::log_warn("[Codex Account] unreadable detail deferred during discovery");
                }
            }
        }
        if !staged.is_empty() {
            let Ok(_guard) = CODEX_ACCOUNT_MUTATION_LOCK.try_lock() else {
                self.pending.extend(staged.into_iter().map(|s| s.id));
                return Ok(false);
            };
            staged.retain(|row| !account_is_tombstoned(&row.id));
            if let Err(e) = store.recover_details_batch(&staged, false) {
                self.pending.extend(staged.into_iter().map(|s| s.id));
                return Err(e);
            }
            self.changed = true;
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::codex::{CodexAccount, CodexTokens};
    use crate::modules::codex_account;

    fn make(id: &str) -> CodexAccount {
        CodexAccount::new(
            id.to_owned(),
            format!("{id}@example.invalid"),
            CodexTokens {
                access_token: "fixture".into(),
                id_token: String::new(),
                refresh_token: None,
            },
        )
    }

    // Windows Known Folders ignores HOME. Never simulate a Windows production
    // profile by redirecting HOME alone.
    #[cfg(unix)]
    #[test]
    fn discovery_resumes_legacy_copy_with_a_live_index_and_does_not_overwrite_new_logins() {
        let Some(root) = crate::modules::account_storage_tests::isolated_root(concat!(
            module_path!(), "::discovery_resumes_legacy_copy_with_a_live_index_and_does_not_overwrite_new_logins"
        ), true) else { return };
        let old = store::legacy_root()
            .unwrap()
            .unwrap()
            .join("codex_accounts");
        assert!(old.starts_with(root.parent().unwrap()));
        fs::create_dir_all(&old).unwrap();
        let primary = root.join("codex_accounts");
        fs::create_dir_all(&primary).unwrap();
        let mut current = make("current");
        current.email = "newer@example.invalid".into();
        codex_account::save_account(&current).unwrap();
        let mut index = crate::models::codex::CodexAccountIndex::new();
        index.current_account_id = Some(current.id.clone());
        index.accounts.push(account_summary_from_account(&current));
        codex_account::save_account_index(&index).unwrap();
        for id in std::iter::once("current".to_owned()).chain((0..39).map(|i| format!("old-{i}"))) {
            fs::write(
                old.join(format!("{id}.json")),
                serde_json::to_string(&make(&id)).unwrap(),
            )
            .unwrap();
        }
        let corrupt = old.join("repair.json");
        fs::write(&corrupt, "{").unwrap();
        assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 1);
        assert!(!primary.join("old-1.json").exists());
        let index_store = super::super::codex_index_store().unwrap();
        let mut first = Scan::new().unwrap();
        assert!(!first.advance(&index_store).unwrap());
        drop(first);
        let finish = || {
            let mut scan = Scan::new().unwrap();
            for _ in 0..150 {
                if scan.advance(&index_store).unwrap() {
                    return;
                }
            }
            panic!("discovery did not make progress");
        };
        finish();
        assert!(!root.join(LEGACY_COMPLETE).exists());
        assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 40);
        assert_eq!(
            codex_account::load_account("current").unwrap().email,
            current.email
        );
        assert!(!fs::read_to_string(primary.join("old-1.json"))
            .unwrap()
            .contains("old-1@example.invalid"));
        codex_account::remove_account("old-2").unwrap();
        fs::write(&corrupt, serde_json::to_string(&make("repair")).unwrap()).unwrap();
        finish();
        assert!(root.join(LEGACY_COMPLETE).exists());
        assert!(codex_account::load_account("old-2").is_none());
        assert!(!primary.join("old-2.json").exists());
        assert!(old.join("old-2.json").exists());
        assert!(primary.join("repair.json").exists());
        assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 40);
        assert_eq!(
            codex_account::load_account_index()
                .current_account_id
                .as_deref(),
            Some("current")
        );
        let revision = index_store.active_revision().unwrap();
        finish();
        assert_eq!(index_store.active_revision().unwrap(), revision);
    }

    #[test]
    fn discovery_budget_never_limits_an_indexed_account_or_blocks_the_next_detail() {
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::discovery_budget_never_limits_an_indexed_account_or_blocks_the_next_detail"
        )) else {
            return;
        };
        let mut large = make("active");
        large.account_note = Some("n".repeat(BATCH_BYTES as usize + 1));
        codex_account::save_account(&large).unwrap();
        let mut index = crate::models::codex::CodexAccountIndex::new();
        index.current_account_id = Some(large.id.clone());
        index.accounts.push(account_summary_from_account(&large));
        codex_account::save_account_index(&index).unwrap();
        let deferred = root.join("codex_accounts/later.json");
        fs::File::create(&deferred)
            .unwrap()
            .set_len(BATCH_BYTES + 1)
            .unwrap();
        codex_account::save_account(&make("next")).unwrap();
        let store = super::super::codex_index_store().unwrap();
        let mut scan = Scan::new().unwrap();
        while !scan.advance(&store).unwrap() {}
        let rows = codex_account::list_accounts_checked().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows.iter().find(|a| a.id == "active").unwrap().account_note,
            large.account_note
        );
        assert_eq!(fs::metadata(&deferred).unwrap().len(), BATCH_BYTES + 1);
        assert!(!root.join("codex-account-discovery-v1").exists());
        // Replacing the unreadable input makes it eligible on the next pass.
        fs::write(&deferred, serde_json::to_vec(&make("later")).unwrap()).unwrap();
        let mut next = Scan::new().unwrap();
        while !next.advance(&store).unwrap() {}
        assert!(codex_account::load_account_index()
            .accounts
            .iter()
            .any(|a| a.id == "later"));
    }

    #[test]
    fn discovery_recovers_new_details_without_reviving_deletions_or_losing_current() {
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::discovery_recovers_new_details_without_reviving_deletions_or_losing_current"
        )) else {
            return;
        };
        codex_account::save_account(&make("current")).unwrap();
        codex_account::save_account(&make("deleted")).unwrap();
        let mut index = codex_account::load_account_index();
        index.current_account_id = Some("current".into());
        codex_account::save_account_index(&index).unwrap();
        codex_account::remove_account("deleted").unwrap();
        let dir = root.join("codex_accounts");
        fs::write(
            dir.join("deleted.json"),
            serde_json::to_vec(&make("deleted")).unwrap(),
        )
        .unwrap();
        let hidden = root.join("hidden");
        fs::rename(dir.join("current.json"), &hidden).unwrap();
        for i in 0..35 {
            codex_account::save_account(&make(&format!("new-{i}"))).unwrap();
        }
        let store = super::super::codex_index_store().unwrap();
        let mut scan = Scan::new().unwrap();
        let mut steps = 0;
        while !scan.advance(&store).unwrap() {
            steps += 1;
            assert!(steps < 80);
        }
        assert!(steps >= 2);
        let index = codex_account::load_account_index();
        assert_eq!(index.accounts.len(), 36);
        assert_eq!(index.current_account_id.as_deref(), Some("current"));
        assert!(!index.accounts.iter().any(|a| a.id == "deleted"));
        assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 35);
        fs::rename(hidden, dir.join("current.json")).unwrap();
        assert_eq!(codex_account::list_accounts_checked().unwrap().len(), 36);
        let revision = store.active_revision().unwrap();
        let mut again = Scan::new().unwrap();
        while !again.advance(&store).unwrap() {}
        assert_eq!(store.active_revision().unwrap(), revision);
    }
}
