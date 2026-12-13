//! Bounded provider identity maintenance using the existing summary indexes.
use super::*;
use crate::modules::provider_identity::Merged;
const PROVIDER_MATCH_SQL: &str =
    "SELECT account_id,email,name,created_at,last_used,plan_type,subscription_active_until,
            provider_login,provider_user_id,payload
     FROM summaries WHERE rowid IN (
         SELECT rowid FROM summaries INDEXED BY summary_by_provider_user
            WHERE source=?1 AND provider_user_id=?2
         UNION ALL SELECT rowid FROM summaries INDEXED BY summary_by_provider_login
            WHERE source=?1 AND provider_login=?3
         UNION ALL SELECT rowid FROM summaries INDEXED BY summary_by_id
            WHERE source=?1 AND account_id=?4
         UNION ALL SELECT rowid FROM summaries INDEXED BY summary_missing_identity
            WHERE source=?1 AND payload IS NOT NULL
              AND (?2 IS NOT NULL OR ?3 IS NOT NULL)
              AND json_extract(payload,'$.query_identity.version') IS NOT 1
     ) ORDER BY position";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RetiredProviderDetail {
    id: String,
    hash: [u8; 32],
}

impl<T: IndexDocument> IndexStore<T> {
    // Check before starting another pair. A crash after the index commit may
    // leave the detail in place, and a newer account may already have its ID.
    pub(crate) fn finish_retired_provider_detail<G>(
        &self,
        acquire: impl FnOnce(&str) -> Result<Option<(G, bool)>, String>,
        resolve: impl FnOnce(&str) -> Result<PathBuf, String>,
        restore: impl FnOnce(&str) -> Result<StoredSummary, String>,
    ) -> Result<bool, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(true);
        }
        let mut conn = self.open()?;
        let Some(pending) = read_state(&conn)?.retired_provider_detail else {
            return Ok(true);
        };
        let Some((_lease, bound)) = acquire(&pending.id)? else {
            return Ok(false);
        };
        let mut state = read_state(&conn)?;
        if state.retired_provider_detail.as_ref() != Some(&pending) {
            return Ok(false);
        }
        let active = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM summaries WHERE source=?1 AND account_id=?2)",
                params![state.source, pending.id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(error)?;
        state.retired_provider_detail = None;
        if !active {
            let path = resolve(&pending.id)?;
            let _detail_lock = crate::modules::account_file_crypto::lock_account_file(&path)?;
            if bound {
                // A new binding may have been saved while the host was down.
                // Restore its index entry and clear the marker atomically.
                let row = restore(&pending.id)?;
                if row.id != pending.id {
                    return Err("Provider recovery detail ID mismatch".into());
                }
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(error)?;
                let position: usize = tx.query_row(
                    "SELECT COALESCE(MAX(position)+1,0) FROM summaries WHERE source=?1",
                    [state.source],
                    |row| row.get(0),
                ).map_err(error)?;
                put_summary(&tx, state.source, position, &row)?;
                state.identity_revision = state.identity_revision.wrapping_add(1);
                state.identity_cursor = 0;
                state.identity_maintenance_version = 0;
                state.revision = Some(state.revision.unwrap_or_default().checked_add(1)
                    .ok_or("Account revision overflow")?);
                write_state(&tx, &state)?;
                tx.commit().map_err(error)?;
                return Ok(true);
            }
            remove_retired_detail(&path, pending.hash)?;
        }
        write_state(&conn, &state)?;
        Ok(true)
    }

    pub(crate) fn save_provider_row(
        &self,
        index: &T,
        row: &impl serde::Serialize,
    ) -> Result<(), String> {
        let next = index.storage_state();
        let Some(revision) = next.revision else {
            return self.replace(index);
        };
        let summary = crate::modules::provider_account_index::to_summary(row)?;
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let mut state = read_state(&tx)?;
        // mark_legacy gives the complete JSON document revision zero.
        // A migrated SQLite index can also be at zero, but a candidate
        // subset is only returned from a complete SQLite index.
        if revision == 0 && !state.complete {
            drop(tx);
            return self.replace(index);
        }
        if !state.complete || state.revision != Some(revision) {
            return Err("账号索引已更新，请重试".into());
        }
        let position:usize=tx.query_row(
            "SELECT COALESCE((SELECT position FROM summaries WHERE source=?1 AND account_id=?2 LIMIT 1),
             (SELECT MAX(position)+1 FROM summaries WHERE source=?1),0)",
            params![state.source,summary.id],|row|row.get(0)
        ).map_err(error)?;
        put_summary(&tx, state.source, position, &summary)?;
        if state.identity_revision != next.identity_revision {
            state.identity_revision = next.identity_revision;
            state.identity_maintenance_version = 0;
            state.identity_cursor = 0;
        }
        state.revision = Some(revision.checked_add(1).ok_or("Account revision overflow")?);
        write_state(&tx, &state)?;
        tx.commit().map_err(error)?;
        index.mark_saved(state.revision);
        Ok(())
    }

    /// Read only the summaries that can participate in this upsert. Keep
    /// positions stable so ties have the same ordering as a full index read.
    /// A partial view is valid only for save_provider_row, never replace.
    pub(crate) fn provider_identity_candidates(
        &self,
        subject: Option<String>,
        email: Option<String>,
        generated: &str,
    ) -> Result<Option<T>, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(None);
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        if !state.complete || state.revision.is_none() {
            return Ok(None);
        }
        let mut stmt = tx.prepare(PROVIDER_MATCH_SQL).map_err(error)?;
        let matches = stmt
            .query_map(
                params![state.source, subject, email, generated],
                summary_row,
            )
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        T::from_storage(state, matches).map(Some)
    }

    // Discover and prepare a pair before taking the provider write lease,
    // independent of any unrelated refresh timestamps. Only destructive merges
    // require a complete match across all known fields.
    pub(crate) fn provider_duplicate_batch<G>(
        &self,
        revision: u64,
        acquire: impl FnOnce(Option<&str>) -> Result<Option<G>, String>,
        mut merge: impl FnMut(&str, &str) -> Result<Option<Merged>, String>,
    ) -> Result<bool, String> {
        let mut conn = self.open()?;
        conn.busy_timeout(Duration::from_millis(10))
            .map_err(error)?;
        let mut state = read_state(&conn)?;
        if !state.complete || state.revision != Some(revision) {
            return Ok(false);
        }
        if state.retired_provider_detail.is_some() {
            return Ok(false);
        }
        if state.identity_maintenance_version >= 1 {
            return Ok(true);
        }
        let started = Instant::now();
        let mut pair = None;
        {
            let mut query = conn
                .prepare(
                    "SELECT position,account_id,provider_user_id,provider_login FROM summaries
                 WHERE source=?1 AND position>=?2 ORDER BY position LIMIT ?3",
                )
                .map_err(error)?;
            let mut rows = query
                .query(params![state.source, state.identity_cursor, BATCH_ROWS])
                .map_err(error)?;
            let mut visited = 0;
            while let Some(row) = rows.next().map_err(error)? {
                if visited != 0 && started.elapsed() >= BATCH_TIME {
                    break;
                }
                let pos: usize = row.get(0).map_err(error)?;
                let id: String = row.get(1).map_err(error)?;
                let uid: Option<String> = row.get(2).map_err(error)?;
                let email: Option<String> = row.get(3).map_err(error)?;
                state.identity_cursor = pos + 1;
                visited += 1;
                if uid.is_none() && email.is_none() {
                    continue;
                }
                let field = if uid.is_some() {
                    "provider_user_id"
                } else {
                    "provider_login"
                };
                let key = uid.as_deref().or(email.as_deref());
                let sql = format!(
                    "SELECT account_id FROM summaries WHERE source=?1 AND {field}=?2
                     AND provider_user_id IS ?3 AND provider_login IS ?4
                     AND position<?5 AND account_id<>?6
                     AND (?3 IS NOT NULL OR NOT EXISTS(
                         SELECT 1 FROM summaries known WHERE known.source=?1
                         AND known.provider_login=?4 AND known.provider_user_id IS NOT NULL
                     )) LIMIT 1"
                );
                let peer: Option<String> = conn
                    .prepare_cached(&sql)
                    .map_err(error)?
                    .query_row(params![state.source, key, uid, email, pos, id], |r| {
                        r.get(0)
                    })
                    .optional()
                    .map_err(error)?;
                if let Some(peer) = peer {
                    pair = Some((peer, id));
                    break;
                }
            }
            if visited == 0 {
                state.identity_maintenance_version = 1;
            }
        }
        // Decryption, backups and atomic file replacement are outside SQLite
        // transactions. The old record remains visible if any of them fails.
        let mut replacement = match pair {
            Some((first, second)) => merge(&first, &second)?,
            None => None,
        };
        let retiring = replacement.as_ref().map(|change| change.removed.as_str());
        let Some(_lease) = acquire(retiring)? else {
            return Ok(false);
        };
        let before = read_state(&conn)?;
        if before.revision != Some(revision)
            || before.identity_revision != state.identity_revision
            || before.identity_maintenance_version >= 1
            || before.identity_cursor > state.identity_cursor
        {
            return Ok(false);
        }
        if let Some((path, hash, data)) = replacement
            .as_mut()
            .and_then(|change| change.primary_change.take())
        {
            if !crate::modules::atomic_write::write_secret_string_atomic_if_hash_matches(
                &path,
                hash,
                || Ok(data),
            )? {
                return Err("Primary provider file changed during merge".into());
            }
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let current = read_state(&tx)?;
        if current.revision != Some(revision)
            || current.identity_revision != state.identity_revision
        {
            return Ok(false);
        }
        if let Some(Merged {
            updated,
            removed,
            hash,
            ..
        }) = &replacement
        {
            let pos: usize = tx
                .query_row(
                    "SELECT position FROM summaries WHERE source=?1 AND account_id=?2",
                    params![state.source, updated.id],
                    |r| r.get(0),
                )
                .map_err(error)?;
            put_summary(&tx, state.source, pos, updated)?;
            if removed == &updated.id
                || tx
                    .execute(
                        "DELETE FROM summaries WHERE source=?1 AND account_id=?2",
                        params![state.source, removed],
                    )
                    .map_err(error)?
                    != 1
            {
                return Err("Provider duplicate changed before merge".into());
            }
            state.retired_provider_detail = Some(RetiredProviderDetail {
                id: removed.clone(),
                hash: *hash,
            });
            state.identity_revision = state.identity_revision.wrapping_add(1);
            state.revision = Some(revision.checked_add(1).ok_or("Account revision overflow")?);
        }
        write_state(&tx, &state)?;
        tx.commit().map_err(error)?;
        if let Some(Merged {
            path, hash, _locks, ..
        }) = replacement
        {
            remove_retired_detail(&path, hash)?;
            state.retired_provider_detail = None;
            write_state(&conn, &state)?;
        }
        Ok(state.identity_maintenance_version >= 1)
    }
}

fn remove_retired_detail(path: &Path, hash: [u8; 32]) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    if !meta.is_file()
        || meta.len() > BATCH_BYTES
        || !crate::modules::atomic_write::remove_file_if_hash_matches(path, hash)?
    {
        crate::modules::logger::log_warn(
            "[Provider Index] Retained a changed duplicate detail after retirement",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::workbuddy::{WorkbuddyAccount, WorkbuddyAccountIndex};
    use crate::modules::{account_query_identity::backup_duplicate, provider_account_index};
    use std::fs;

    fn account(id: &str, uid: Option<&str>, tenant: &str) -> WorkbuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id":id,"email":"u@e.test","uid":uid,"enterprise_id":tenant,"access_token":"must-never-be-indexed","created_at":1,"last_used":2
        })).unwrap()
    }

    #[test]
    fn provider_identity_import_reads_missing_rows_once_and_yields_to_a_newer_write() {
        use crate::modules::account_query_identity::BackfillCursor;
        use std::{cell::Cell, sync::Mutex};

        let dir = tempfile::tempdir().unwrap();
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(
            &dir.path().join("workbuddy_accounts.json"),
        )
        .unwrap();
        let mut index = WorkbuddyAccountIndex::new();
        let path = |id: &str| Ok(dir.path().join(format!("{id}.json")));
        for n in 0..75 {
            let id = format!("user{n}");
            fs::write(path(&id).unwrap(), b"fixture").unwrap();
            let mut row = account(&id, Some(&id), "a").summary();
            row.query_identity = None;
            index.accounts.push(row);
        }
        store.replace(&index).unwrap();
        let exact = store
            .provider_identity_candidates(None, None, "user0")
            .unwrap()
            .unwrap();
        assert_eq!(exact.accounts.len(), 1);
        let lock = Mutex::new(());
        let newer = account("user0", Some("new"), "a").summary();
        let changed = Cell::new(false);
        BackfillCursor::prepare_import(&store, &lock, path, |id| {
            if !changed.replace(true) {
                let _guard = lock.try_lock().unwrap();
                let _writer = store.try_lock_writes().unwrap().unwrap();
                store.save_provider_row(&exact, &newer).unwrap();
            }
            Some(account(id, Some(id), "a").summary())
        })
        .unwrap();
        let reads = Cell::new(0);
        for _ in 0..2 {
            BackfillCursor::prepare_import(&store, &lock, path, |id| {
                reads.set(reads.get() + 1);
                Some(account(id, Some(id), "a").summary())
            })
            .unwrap();
        }
        assert_eq!(reads.get(), 74);
        let IndexRead::Active(active) = store.load().unwrap() else {
            panic!()
        };
        assert_eq!(active.accounts[0], newer);
        assert!(active
            .accounts
            .iter()
            .all(|row| row.query_identity.is_some()));
    }

    #[test]
    fn provider_identity_first_import_before_legacy_migration_preserves_all_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workbuddy_accounts.json");
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(&path).unwrap();
        let mut original = WorkbuddyAccountIndex::new();
        original
            .accounts
            .push(account("bound", Some("a"), "org").summary());
        let json = serde_json::to_vec(&original).unwrap();
        fs::write(&path, &json).unwrap();
        let IndexRead::Legacy(mut index) = store.load().unwrap() else {
            panic!("expected unmigrated JSON");
        };
        assert_eq!(index.storage_state().revision, Some(0));
        let added = account("added", Some("b"), "org").summary();
        index.accounts.push(added.clone());
        store.save_provider_row(&index, &added).unwrap();
        let IndexRead::Active(active) = store.load().unwrap() else {
            panic!("expected active SQLite index");
        };
        assert_eq!(active.accounts, index.accounts);
        assert_eq!(fs::read(path).unwrap(), json);
    }

    #[test]
    fn provider_identity_partial_writes_preserve_other_tenants_and_reject_stale_updates() {
        let dir = tempfile::tempdir().unwrap();
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(
            &dir.path().join("workbuddy_accounts.json"),
        )
        .unwrap();
        let mut index = WorkbuddyAccountIndex::new();
        let mut placeholder = account("bound", None, "b");
        placeholder.email = "unknown".into();
        index.accounts = vec![
            account("first", Some("u"), "a").summary(),
            account("other", Some("u"), "b").summary(),
            placeholder.summary(),
        ];
        store.replace(&index).unwrap();
        let select = || {
            store
                .provider_identity_candidates(
                    Some("1:au".into()),
                    Some("1:au@e.test".into()),
                    "first",
                )
                .unwrap()
                .unwrap()
        };
        let current = select();
        let stale = select();
        assert_eq!(current.accounts, index.accounts[..1]);
        let mut updated = account("first", Some("u"), "a");
        updated.last_used = 22;
        store
            .save_provider_row(&current, &updated.summary())
            .unwrap();
        assert!(store.save_provider_row(&stale, &stale.accounts[0]).is_err());
        let addition = account("added", Some("new"), "c").summary();
        let empty = store
            .provider_identity_candidates(None, None, "added")
            .unwrap()
            .unwrap();
        assert!(empty.accounts.is_empty());
        store.save_provider_row(&empty, &addition).unwrap();
        let IndexRead::Active(read) = store.load().unwrap() else {
            panic!()
        };
        index.accounts[0] = updated.summary();
        index.accounts.push(addition);
        assert_eq!(read.accounts, index.accounts);
    }

    #[test]
    fn provider_identity_batches_resume_skip_conflicts_and_preserve_details_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(
            &dir.path().join("workbuddy_accounts.json"),
        )
        .unwrap();
        let mut index = WorkbuddyAccountIndex::new();
        for n in 0..70 {
            index
                .accounts
                .push(account(&format!("row{n}"), Some(&format!("u{n}")), "a").summary());
        }
        for (id, uid, tenant) in [
            ("missing", None, "a"),
            ("missing-too", None, "a"),
            ("other", Some("u2"), "b"),
            ("dup", Some("u2"), "a"),
        ] {
            index.accounts.push(account(id, uid, tenant).summary());
        }
        store.replace(&index).unwrap();
        let rev = store.active_revision().unwrap().unwrap();
        let ids = store
            .provider_identity_candidates(Some("1:au2".into()), None, "unused")
            .unwrap()
            .unwrap();
        assert_eq!(
            ids.accounts
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["row2", "dup"]
        );
        let db = store.open().unwrap();
        let mut plan = db
            .prepare(&format!("EXPLAIN QUERY PLAN {PROVIDER_MATCH_SQL}"))
            .unwrap();
        let steps = plan
            .query_map(params![0, "1:au2", "1:au@e.test", "dup"], |row| {
                row.get::<_, String>(3)
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        for index in [
            "summary_by_provider_user",
            "summary_by_provider_login",
            "summary_by_id",
            "summary_missing_identity",
        ] {
            assert!(
                steps
                    .iter()
                    .any(|step| step.contains("SEARCH") && step.contains(index)),
                "{steps:?}"
            );
        }
        assert!(
            !steps.iter().any(|step| step.contains("SCAN summaries")),
            "{steps:?}"
        );
        let inspect = || read_state(&store.open().unwrap()).unwrap();
        for _ in 0..2 {
            assert!(!store
                .provider_duplicate_batch(rev, |_| Ok(Some(())), |_, _| panic!("premature merge"))
                .unwrap());
        }
        let pos = inspect().identity_cursor;
        assert!(pos > 0 && pos <= 64);
        let candidate = dir.path().join("dup.json");
        fs::write(&candidate, "original").unwrap();
        let mut failed = false;
        for _ in 0..80 {
            if store
                .provider_duplicate_batch(
                    rev,
                    |_| Ok(Some(())),
                    |a, b| {
                        assert_eq!((a, b), ("row2", "dup"));
                        Err("simulated detail failure".into())
                    },
                )
                .is_err()
            {
                failed = true;
                break;
            }
        }
        assert!(failed);
        assert_eq!(fs::read_to_string(&candidate).unwrap(), "original");
        assert_eq!(store.active_revision().unwrap(), Some(rev));
        let make_merge = |_: &str, _: &str| {
            let hash = backup_duplicate(&candidate)?;
            Ok(Some(Merged {
                updated: provider_account_index::to_summary(&index.accounts[2])?,
                primary_change: None,
                removed: "dup".into(),
                path: candidate.clone(),
                hash,
                _locks: [
                    fs::File::open(&candidate).unwrap(),
                    fs::File::open(&candidate).unwrap(),
                ],
            }))
        };
        // Binding B after the merge was prepared must veto retirement before
        // either the primary detail or the account index can be replaced.
        assert!(!store.provider_duplicate_batch(rev, |candidate| {
            assert_eq!(candidate, Some("dup"));
            Ok(None::<()>)
        }, make_merge).unwrap());
        assert_eq!(fs::read_to_string(&candidate).unwrap(), "original");
        assert_eq!(store.active_revision().unwrap(), Some(rev));
        store.open().unwrap().execute_batch("CREATE TRIGGER interrupt BEFORE DELETE ON summaries BEGIN SELECT RAISE(ABORT, 'disk error'); END;").unwrap();
        assert!(store
            .provider_duplicate_batch(rev, |_| Ok(Some(())), make_merge)
            .is_err());
        assert_eq!(fs::read_to_string(&candidate).unwrap(), "original");
        assert_eq!(store.active_revision().unwrap(), Some(rev));
        store
            .open()
            .unwrap()
            .execute_batch("DROP TRIGGER interrupt")
            .unwrap();
        assert!(!store
            .provider_duplicate_batch(rev, |_| Ok(Some(())), make_merge)
            .unwrap());
        assert!(!candidate.exists());
        assert!(store
            .provider_duplicate_batch(rev + 1, |_| Ok(Some(())), |_, _| panic!("replayed"))
            .unwrap());
        assert!(store
            .provider_duplicate_batch(rev + 1, |_| Ok(Some(())), |_, _| panic!("replayed"))
            .unwrap());
        let IndexRead::Active(read) = store.load().unwrap() else {
            panic!()
        };
        assert_eq!(read.accounts.len(), index.accounts.len() - 1);
        assert_eq!(read.identity_maintenance_version, 1);
        assert_eq!(read.accounts, index.accounts[..index.accounts.len() - 1]);
        assert!(!serde_json::to_string(&read)
            .unwrap()
            .contains("must-never-be-indexed"));
    }

    #[test]
    fn provider_identity_retirement_resumes_but_preserves_a_reused_id() {
        use sha2::{Digest, Sha256};

        let dir = tempfile::tempdir().unwrap();
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(
            &dir.path().join("workbuddy_accounts.json"),
        )
        .unwrap();
        let mut index = WorkbuddyAccountIndex::new();
        index
            .accounts
            .push(account("reused", Some("a"), "t").summary());
        store.replace(&index).unwrap();
        let conn = store.open().unwrap();
        let mut state = read_state(&conn).unwrap();
        for id in ["retired", "reused", "newly-bound"] {
            let path = dir.path().join(format!("{id}.json"));
            fs::write(&path, b"same account detail").unwrap();
            state.retired_provider_detail = Some(RetiredProviderDetail {
                id: id.into(),
                hash: Sha256::digest(b"same account detail").into(),
            });
            write_state(&conn, &state).unwrap();
            assert!(!store
                .finish_retired_provider_detail(|_| Ok(None::<((), bool)>), |_| panic!(), |_| panic!())
                .unwrap());
            assert!(path.exists());
            assert!(store
                .finish_retired_provider_detail(
                    |candidate| Ok(Some(((), candidate == "newly-bound"))),
                    |_| Ok(path.clone()),
                    |candidate| provider_account_index::to_summary(&account(candidate, Some("new"), "t").summary()),
                )
                .unwrap());
            assert_eq!(path.exists(), id != "retired");
            if id == "newly-bound" {
                let IndexRead::Active(recovered) = store.load().unwrap() else {
                    panic!("missing recovered index");
                };
                assert!(recovered.accounts.iter().any(|row| row.id == id));
            }
            assert!(read_state(&conn).unwrap().retired_provider_detail.is_none());
        }
    }

    #[test]
    fn provider_identity_stale_cursor_and_bound_pair_cannot_remove_records() {
        let dir = tempfile::tempdir().unwrap();
        let store = provider_account_index::store::<WorkbuddyAccountIndex>(
            &dir.path().join("workbuddy_accounts.json"),
        )
        .unwrap();
        let mut index = WorkbuddyAccountIndex::new();
        index.accounts = vec![
            account("bound", Some("a"), "t").summary(),
            account("current", Some("a"), "t").summary(),
        ];
        store.replace(&index).unwrap();
        let rev = store.active_revision().unwrap().unwrap();
        assert!(!store
            .provider_duplicate_batch(rev + 1, |_| Ok(Some(())), |_, _| panic!())
            .unwrap());
        let mut count = 0;
        assert!(!store
            .provider_duplicate_batch(
                rev,
                |_| Ok(Some(())),
                |_, _| {
                    count += 1;
                    Ok(None)
                }
            )
            .unwrap());
        assert_eq!(count, 1);
        assert!(store
            .provider_duplicate_batch(rev, |_| Ok(Some(())), |_, _| panic!())
            .unwrap());
        let IndexRead::Active(read) = store.load().unwrap() else {
            panic!()
        };
        assert_eq!(read.accounts, index.accounts);
    }
}
