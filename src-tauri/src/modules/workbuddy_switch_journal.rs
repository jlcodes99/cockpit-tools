//! Only WorkBuddy switches that move local history use this journal. A step
//! is durable before its write and is replayed in reverse if login fails.
//! Login bytes and session paths use the host's encrypted local vault.
use super::{rollback, workbuddy_account, WORKBUDDY_TRANSFER_LOCK};
use crate::modules::{
    account, account_file_crypto, atomic_write, backup_storage, logger,
    secure_account_storage::LocalVaultCipher,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const KIND: &str = "workbuddy-local-switch-v1";

fn error(e: impl std::fmt::Display) -> String {
    crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "workbuddy.recovery.failed",
        &[("error", &e.to_string())],
    )
}

#[derive(Serialize, Deserialize)]
enum Step {
    Database {
        path: PathBuf,
        snapshot: PathBuf,
        source: String,
        target: String,
    },
    Text {
        path: PathBuf,
        before: Option<String>,
        written: [u8; 32],
    },
    Tree {
        path: PathBuf,
        old: Option<PathBuf>,
        staging: PathBuf,
        written: [u8; 32],
    },
    Login {
        path: PathBuf,
        before: Option<String>,
        marker: Option<Vec<u8>>,
        written: [u8; 32],
    },
}

pub(crate) struct Journal {
    file: PathBuf,
    db: Connection,
    cipher: LocalVaultCipher,
    source: String,
    target: String,
    _lock: fs::File,
}

fn directory(root: &Path) -> PathBuf {
    root.join("workbuddy-switches")
}

fn journal_path(root: &Path, login: &Path) -> PathBuf {
    directory(root).join(format!("{}.sqlite", backup_storage::scope_for_path(login)))
}

fn text(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(error(e)),
    }
}

fn tree_hash(root: &Path) -> Result<[u8; 32], String> {
    fn visit(dir: &Path, hash: &mut Sha256) -> Result<(), String> {
        let mut entries = fs::read_dir(dir)
            .map_err(error)?
            .map(|entry| entry.map(|v| v.file_name()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?;
        entries.sort();
        for name in entries {
            let path = dir.join(&name);
            let info = fs::symlink_metadata(&path).map_err(error)?;
            let bytes = name.as_encoded_bytes();
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
            if info.is_dir() {
                hash.update(b"D");
                visit(&path, hash)?;
                hash.update(b"E");
            } else if info.is_file() {
                hash.update(b"F");
                hash.update(info.len().to_le_bytes());
                std::io::copy(&mut fs::File::open(path).map_err(error)?, hash).map_err(error)?;
            } else {
                return Err(error("会话目录包含链接，保留现有内容"));
            }
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    visit(root, &mut hash)?;
    Ok(hash.finalize().into())
}

impl Journal {
    /// A crash may have left the login and history at different steps.
    /// Resolve it before selecting a source, even when sharing is now off.
    pub(super) fn recover_login(login: &Path) -> Result<(), String> {
        let root = account::get_data_dir()?;
        let file = journal_path(&root, login);
        if file.try_exists().map_err(error)? {
            Self::open(&root, file, "", "")?.resume()?;
        }
        Ok(())
    }

    pub(super) fn start(login: &Path, source: &str, target: &str) -> Result<Self, String> {
        let root = account::get_data_dir()?;
        let file = journal_path(&root, login);
        fs::create_dir_all(directory(&root)).map_err(error)?;
        if file.try_exists().map_err(error)? {
            Self::open(&root, file.clone(), "", "")?.resume()?;
        }
        Self::open(&root, file, source, target)
    }

    fn open(root: &Path, file: PathBuf, source: &str, target: &str) -> Result<Self, String> {
        let guard = account_file_crypto::lock_account_file_for_write(&file)?;
        let cipher = LocalVaultCipher::open(root, !file.exists())?;
        let db = Connection::open(&file).map_err(error)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS operations(
            seq INTEGER PRIMARY KEY, payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS committed (complete INTEGER PRIMARY KEY);",
        )
        .map_err(error)?;
        Ok(Self {
            file,
            db,
            cipher,
            source: source.into(),
            target: target.into(),
            _lock: guard,
        })
    }

    fn record(&self, step: Step) -> Result<(), String> {
        let sealed = self.cipher.seal(KIND, &step)?;
        self.db
            .execute("INSERT INTO operations(payload) VALUES(?1)", [sealed])
            .map_err(error)?;
        Ok(())
    }

    pub(super) fn database(&self, path: &Path, snapshot: &Path) -> Result<(), String> {
        self.record(Step::Database {
            path: path.into(),
            snapshot: snapshot.into(),
            source: self.source.clone(),
            target: self.target.clone(),
        })
    }

    pub(crate) fn tree(
        &self,
        path: &Path,
        staging: &Path,
        old: Option<&Path>,
    ) -> Result<(), String> {
        self.record(Step::Tree {
            path: path.into(),
            staging: staging.into(),
            old: old.map(Into::into),
            written: tree_hash(staging)?,
        })
    }

    pub(crate) fn write_text(&self, path: &Path, value: &str) -> Result<(), String> {
        let before = text(path)?;
        self.record(Step::Text {
            path: path.into(),
            before: before.clone(),
            written: Sha256::digest(value.as_bytes()).into(),
        })?;
        if !atomic_write::replace_private_string_if_matches(path, before.as_deref(), Some(value))? {
            return Err(error("会话索引在写入期间已更新"));
        }
        Ok(())
    }

    pub(crate) fn login(
        &self,
        path: &Path,
        before: Option<&str>,
        value: &str,
    ) -> Result<(), String> {
        let marker = match fs::read(workbuddy_account::workbuddy_logout_marker_path(path)) {
            Ok(data) => Some(data),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(error(e)),
        };
        self.record(Step::Login {
            path: path.into(),
            before: before.map(str::to_owned),
            marker,
            written: Sha256::digest(value.as_bytes()).into(),
        })
    }

    /// Consume only one step at a time. Already restored steps are harmless
    /// on a second pass, including a crash during the rollback itself.
    fn reconcile(&self, abort: bool) -> Result<usize, String> {
        let mut committed = self
            .db
            .query_row("SELECT EXISTS(SELECT 1 FROM committed)", [], |r| {
                r.get::<_, bool>(0)
            })
            .map_err(error)?;
        let mut cursor = i64::MAX;
        let mut conflicts = 0;
        let mut failure = None;
        loop {
            let row: Option<(i64, String)> = self
                .db
                .query_row(
                    "SELECT seq,payload FROM operations WHERE seq<?1 ORDER BY seq DESC LIMIT 1",
                    [cursor],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(error)?;
            let Some((seq, raw)) = row else { break };
            let step: Step = self.cipher.unseal(KIND, &raw)?;
            if cursor == i64::MAX && !abort && !committed {
                // Process exit after the verified login but before marking
                // completion must not send sessions back to the previous user.
                if let Step::Login { path, written, .. } = &step {
                    committed = text(path)?.is_some_and(|s| {
                        <[u8; 32]>::from(Sha256::digest(s.as_bytes())) == *written
                    }) && !workbuddy_account::workbuddy_logout_marker_path(path)
                        .try_exists()
                        .map_err(error)?;
                    if committed {
                        self.mark_committed()?;
                    }
                }
            }
            cursor = seq;
            match step.finish(committed) {
                Ok(0) => {
                    self.db
                        .execute("DELETE FROM operations WHERE seq=?1", [seq])
                        .map_err(error)?;
                }
                Ok(count) => conflicts += count,
                Err(e) => {
                    failure.get_or_insert(e);
                }
            }
        }
        if let Some(e) = failure {
            return Err(format!("{e} · {}", self.file.display()));
        }
        if conflicts == 0 {
            self.db
                .execute("DELETE FROM committed", [])
                .map_err(error)?;
        }
        Ok(conflicts)
    }

    fn close(self, abort: bool) -> Result<Option<String>, String> {
        let conflicts = self.reconcile(abort)?;
        drop(self.db);
        if conflicts == 0 {
            fs::remove_file(&self.file).map_err(error)?;
            return Ok(None);
        }
        // A later user edit is final. Archive the old evidence instead of
        // replaying that conflict at every subsequent launch or switch.
        let archived = self
            .file
            .with_extension(format!("{}.conflict", uuid::Uuid::new_v4()));
        fs::rename(&self.file, &archived).map_err(error)?;
        Ok(Some(crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "workbuddy.recovery.conflicts",
            &[
                ("count", &conflicts.to_string()),
                ("path", &archived.to_string_lossy()),
            ],
        )))
    }

    fn resume(self) -> Result<(), String> {
        if let Some(message) = self.close(false)? {
            logger::log_warn(&message);
        }
        Ok(())
    }

    fn mark_committed(&self) -> Result<(), String> {
        self.db
            .execute("INSERT OR IGNORE INTO committed VALUES(1)", [])
            .map(|_| ())
            .map_err(error)
    }

    pub(super) fn finish(self, success: bool) -> Result<(), String> {
        if success {
            self.mark_committed()?;
        }
        match self.close(!success)? {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }
}

impl Step {
    fn finish(&self, committed: bool) -> Result<usize, String> {
        if let Self::Tree {
            path,
            old,
            staging,
            written,
        } = self
        {
            if committed {
                if let Some(old) = old.as_ref().filter(|v| v.exists()) {
                    fs::remove_dir_all(old).map_err(error)?;
                }
                return Ok(0);
            }
            if staging.try_exists().map_err(error)? {
                if tree_hash(staging)? != *written {
                    return Ok(1);
                }
                fs::remove_dir_all(staging).map_err(error)?;
            }
            if let Some(old) = old {
                if !old.try_exists().map_err(error)? {
                    return Ok(0);
                }
            }
            if path.try_exists().map_err(error)? {
                if tree_hash(path)? != *written {
                    return Ok(1);
                }
                fs::rename(path, staging).map_err(error)?;
            }
            if let Some(old) = old {
                fs::rename(old, path).map_err(error)?;
            }
            if staging.try_exists().map_err(error)? {
                fs::remove_dir_all(staging).map_err(error)?;
            }
            return Ok(0);
        }
        if committed {
            return Ok(0);
        }
        match self {
            Self::Database {
                path,
                snapshot,
                source,
                target,
            } => rollback::database(path, snapshot, source, target),
            Self::Login {
                path,
                before,
                written,
                ..
            }
            | Self::Text {
                path,
                before,
                written,
            } => {
                let current = text(path)?;
                if current != *before {
                    if current
                        .as_ref()
                        .map(|s| <[u8; 32]>::from(Sha256::digest(s.as_bytes())))
                        != Some(*written)
                        || !atomic_write::replace_private_string_if_matches(
                            path,
                            current.as_deref(),
                            before.as_deref(),
                        )?
                    {
                        return Ok(1);
                    }
                }
                if let Self::Login {
                    marker: Some(bytes),
                    ..
                } = self
                {
                    let marker = workbuddy_account::workbuddy_logout_marker_path(path);
                    if !marker.try_exists().map_err(error)? {
                        use std::io::Write;
                        let mut file = fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(marker)
                            .map_err(error)?;
                        file.write_all(bytes).map_err(error)?;
                    }
                }
                Ok(0)
            }
            Self::Tree { .. } => unreachable!(),
        }
    }
}

pub(crate) fn schedule_recovery() -> Result<(), String> {
    let root = account::get_data_dir()?;
    let path = directory(&root);
    if !path.try_exists().map_err(error)? {
        return Ok(());
    }
    let mut files = fs::read_dir(path).map_err(error)?;
    crate::modules::background_maintenance::schedule(
        "workbuddy-switch-recovery".into(),
        move || {
            let Ok(_guard) = WORKBUDDY_TRANSFER_LOCK.try_lock() else {
                return Ok(false);
            };
            let Some(entry) = files.next() else {
                return Ok(true);
            };
            let path = entry.map_err(error)?.path();
            if path.extension().and_then(|s| s.to_str()) == Some("sqlite") && path.is_file() {
                let result = Journal::open(&root, path, "", "").and_then(Journal::resume);
                if let Err(e) = result {
                    logger::log_warn(&format!("[WorkBuddy Session Transfer] {e}"));
                }
            }
            Ok(false)
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        remap_legacy_database_user_id, remap_workbuddy_database_user_id, DatabaseWrite,
    };
    use super::*;

    fn login(file: &Path, uid: &str) {
        let value = serde_json::json!({"account":{"uid":uid,"enterpriseId":"team","email":format!("{uid}@test.invalid")},
            "auth":{"accessToken":format!("test-{uid}")}});
        fs::write(file, value.to_string()).unwrap();
    }

    #[test]
    fn no_rollback_is_registered_for_a_rejected_sqlite_write_and_removed_stores_stay_removed() {
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(), "::no_rollback_is_registered_for_a_rejected_sqlite_write_and_removed_stores_stay_removed"
        )) else { return };
        let path = root.join("sessions.db");
        let auth = root.join("login");
        let mut db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE sessions(id TEXT PRIMARY KEY,user_id TEXT,transport TEXT,deleted_at INTEGER);
            INSERT INTO sessions VALUES('s','a','local',NULL)").unwrap();
        let journal = Journal::start(&auth, "a", "b").unwrap();
        let stale = super::super::sqlite_data_version(&db).unwrap() - 1;
        assert!(super::super::remap_with_sqlite_snapshot(
            &mut db,
            &path,
            DatabaseWrite::Live(&|| Ok(root.join("outdated")), Some(&journal)),
            stale,
            |tx| tx.execute("UPDATE sessions SET user_id='b'", []),
        )
        .is_err());
        assert_eq!(
            journal
                .db
                .query_row("SELECT count(*) FROM operations", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        db.execute("UPDATE sessions SET user_id='b'", []).unwrap();
        journal.finish(false).unwrap();
        assert_eq!(
            db.query_row("SELECT user_id FROM sessions", [], |row| row
                .get::<_, String>(0))
                .unwrap(),
            "b"
        );
        drop(db);
        let journal = Journal::start(&auth, "a", "b").unwrap();
        let backup = root.join("original");
        fs::copy(&path, &backup).unwrap();
        journal.database(&path, &backup).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(journal.finish(false).unwrap_err().contains(".conflict"));
        assert!(!path.exists());
        assert!(backup.exists());
        Journal::recover_login(&auth).unwrap();
        assert!(!journal_path(&root, &auth).exists());
    }

    #[test]
    fn workbuddy_transfer_recovers_deletion_login_failure_restart_and_renewal() {
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::workbuddy_transfer_recovers_deletion_login_failure_restart_and_renewal"
        )) else {
            return;
        };
        for action in ["delete", "overlap", "interrupted", "refresh", "after-login"] {
            let dir = root.join(action);
            fs::create_dir_all(&dir).unwrap();
            let auth = dir.join("workbuddy-desktop.info");
            login(&auth, action);
            let original = workbuddy_account::import_payload_from_auth_file(&auth, true)
                .unwrap()
                .unwrap();
            let target = workbuddy_account::upsert_account(original.clone()).unwrap();
            login(&auth, "source");
            let before = workbuddy_account::prepare_switch_login(&target, &auth).unwrap();
            let dbpath = dir.join("workbuddy.db");
            let db = Connection::open(&dbpath).unwrap();
            db.execute_batch(
                "CREATE TABLE sessions(id TEXT PRIMARY KEY,user_id TEXT,deleted_at INTEGER);
                INSERT INTO sessions VALUES ('one','source',-1);",
            )
            .unwrap();
            let pins = dir.join("pins.json");
            let old = dir.join("old");
            let staging = dir.join("staging");
            let tree = dir.join("history");
            fs::create_dir(&tree).unwrap();
            fs::write(tree.join("content"), "before").unwrap();
            fs::create_dir(&staging).unwrap();
            fs::write(staging.join("content"), "after").unwrap();
            let journal = Journal::start(&auth, "source", action).unwrap();
            journal.tree(&tree, &staging, Some(&old)).unwrap();
            fs::rename(&tree, &old).unwrap();
            fs::rename(staging, &tree).unwrap();
            journal.write_text(&pins, "moved").unwrap();
            remap_workbuddy_database_user_id(
                &dbpath,
                "source",
                action,
                DatabaseWrite::Live(&|| Ok(dir.join("backup")), Some(&journal)),
            )
            .unwrap();
            match action {
                "interrupted" => {
                    drop(journal);
                    Journal::recover_login(&auth).unwrap();
                    Journal::recover_login(&auth).unwrap();
                }
                "after-login" => {
                    workbuddy_account::commit_switch_login(&target, &auth, before, &journal)
                        .unwrap();
                    drop(journal);
                    Journal::recover_login(&auth).unwrap();
                    Journal::recover_login(&auth).unwrap();
                }
                "refresh" => {
                    let mut refresh = original;
                    refresh.access_token = "fresh-credential".into();
                    workbuddy_account::upsert_account_with_target(refresh, Some(&target.id))
                        .unwrap();
                    workbuddy_account::commit_switch_login(&target, &auth, before, &journal)
                        .unwrap();
                    journal.finish(true).unwrap();
                    let current = workbuddy_account::import_payload_from_auth_file(&auth, true)
                        .unwrap()
                        .unwrap();
                    assert_eq!(current.access_token, "fresh-credential");
                }
                _ => {
                    if action == "delete" {
                        workbuddy_account::remove_account(&target.id).unwrap();
                    } else {
                        login(&auth, "different");
                    }
                    assert!(workbuddy_account::commit_switch_login(
                        &target, &auth, before, &journal
                    )
                    .is_err());
                    let outcome = journal.finish(false);
                    if action == "overlap" {
                        assert!(fs::read_to_string(&auth).unwrap().contains("different"));
                        assert!(outcome.is_err());
                        Journal::start(&auth, "source", action)
                            .unwrap()
                            .finish(false)
                            .unwrap();
                    } else {
                        outcome.unwrap();
                    }
                }
            }
            let success = matches!(action, "refresh" | "after-login");
            assert_eq!(pins.exists(), success);
            assert_eq!(
                fs::read_to_string(tree.join("content")).unwrap(),
                if success { "after" } else { "before" }
            );
            let uid: String = db
                .query_row("SELECT user_id FROM sessions", [], |r| r.get(0))
                .unwrap();
            assert_eq!(uid, if success { action } else { "source" });
        }
    }

    #[test]
    fn workbuddy_transfer_legacy_rollback_preserves_newer_editor_state() {
        let Some(root) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::workbuddy_transfer_legacy_rollback_preserves_newer_editor_state"
        )) else {
            return;
        };
        let dbpath = root.join("codebuddy-sessions.vscdb");
        let db = Connection::open(&dbpath).unwrap();
        db.execute_batch(r#"CREATE TABLE ItemTable(key TEXT PRIMARY KEY,value TEXT);
            INSERT INTO ItemTable VALUES ('session:one','{"userId":"a"}'),('session:two','{"userId":"a"}');"#).unwrap();
        let journal = Journal::start(&root.join("login"), "a", "b").unwrap();
        remap_legacy_database_user_id(
            &dbpath,
            "a",
            "b",
            DatabaseWrite::Live(&|| Ok(root.join("legacy")), Some(&journal)),
        )
        .unwrap();
        db.execute(
            r#"UPDATE ItemTable SET value='{"userId":"b","changed":true}' WHERE key='session:two'"#,
            [],
        )
        .unwrap();
        assert!(journal.finish(false).is_err());
        let values = db
            .prepare("SELECT value FROM ItemTable ORDER BY key")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            values,
            [r#"{"userId":"a"}"#, r#"{"userId":"b","changed":true}"#]
        );
    }
}
