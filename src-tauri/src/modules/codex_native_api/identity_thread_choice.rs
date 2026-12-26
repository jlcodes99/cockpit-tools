//! A user's explicit choice is independent of both the scheduler's expiring
//! affinity and the original owner of any response, tool or encrypted item.
use super::{storage, IdentityStore, ServiceError};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ThreadChoice {
    pub account: Option<String>,
    pub revision: i64,
}

pub(super) fn initialize(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS native_thread_choice_v1 (
            caller TEXT NOT NULL, thread TEXT NOT NULL, account TEXT,
            revision INTEGER NOT NULL, PRIMARY KEY(caller,thread)
        ) WITHOUT ROWID;",
    )
}

pub(crate) fn read(
    conn: &Connection,
    caller: &str,
    thread: &str,
) -> rusqlite::Result<ThreadChoice> {
    conn.query_row(
        "SELECT account,revision FROM native_thread_choice_v1 WHERE caller=?1 AND thread=?2",
        params![caller, thread],
        |row| {
            Ok(ThreadChoice {
                account: row.get(0)?,
                revision: row.get(1)?,
            })
        },
    )
    .optional()
    .map(Option::unwrap_or_default)
}

// The dialog and gateway may run in different processes. Compare the revision
// inside a short transaction. In particular an old write must not overwrite a
// later switch back to automatic. Re-delivering the same selection is harmless.
pub(crate) fn set(
    conn: &mut Connection,
    caller: &str,
    thread: &str,
    expected: i64,
    account: Option<&str>,
) -> rusqlite::Result<Option<ThreadChoice>> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = read(&tx, caller, thread)?;
    if current.account.as_deref() == account {
        return Ok(Some(current));
    }
    if current.revision != expected {
        return Ok(None);
    }
    tx.execute(
        "INSERT INTO native_thread_choice_v1(caller,thread,account,revision) VALUES(?1,?2,?3,1)
         ON CONFLICT(caller,thread) DO UPDATE SET account=excluded.account,revision=revision+1",
        params![caller, thread, account],
    )?;
    let result = read(&tx, caller, thread)?;
    tx.commit()?;
    Ok(Some(result))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::modules::codex_native_api) struct Selection {
    thread: String,
    account: String,
    revision: i64,
}

pub(super) fn selected(
    conn: &Connection,
    caller: &str,
    thread: Option<&str>,
) -> Result<Option<Selection>, ServiceError> {
    let Some(id) = thread.and_then(|id| uuid::Uuid::parse_str(id).ok()) else {
        return Ok(None);
    };
    let thread = id.to_string();
    let choice = read(conn, caller, &thread).map_err(storage)?;
    Ok(choice.account.map(|account| Selection {
        thread,
        account,
        revision: choice.revision,
    }))
}

/// Resolve a thread's explicit choice, inheriting from an explicitly named
/// ancestor when the thread itself has none. Derived requests (a spawn
/// parent's subagent, or a non-user fork such as thread/sample) follow the
/// choice the user pinned on the originating thread instead of being
/// auto-assigned to another billing channel. An explicit automatic row on
/// the thread itself (pinned before, then switched back) blocks
/// inheritance. Callers must never pass a shared root session ID as an
/// ancestor; only explicit parent/fork identities belong here.
pub(super) fn selected_with_inheritance(
    conn: &Connection,
    caller: &str,
    thread: Option<&str>,
    parent_thread: Option<&str>,
    forked_from_thread: Option<&str>,
) -> Result<Option<Selection>, ServiceError> {
    if let Some(id) = thread.and_then(|id| uuid::Uuid::parse_str(id).ok()) {
        let own = read(conn, caller, &id.to_string()).map_err(storage)?;
        if own.revision > 0 {
            return Ok(own.account.map(|account| Selection {
                thread: id.to_string(),
                account,
                revision: own.revision,
            }));
        }
    }
    for ancestor in [parent_thread, forked_from_thread] {
        if ancestor.is_some() && ancestor != thread {
            if let Some(selection) = selected(conn, caller, ancestor)? {
                return Ok(Some(selection));
            }
        }
    }
    Ok(None)
}

impl IdentityStore {
    /// ACP uses its own continuation store, so it has no Responses read transaction.
    pub(in crate::modules::codex_native_api) fn acp_thread_choice(
        &self,
        caller: &str,
        thread: &str,
    ) -> Result<Option<Selection>, ServiceError> {
        selected(&self.checkpoint_reader()?, caller, Some(thread))
    }
}

pub(in crate::modules::codex_native_api) async fn resolve(
    state: &super::super::server::AppState,
    caller: &super::super::contract::Caller,
    choice: Option<Selection>,
) -> Result<Option<String>, ServiceError> {
    let Some(choice) = choice else {
        return Ok(None);
    };
    if !super::super::execution::within(
        state,
        state.host.thread_choice_removed(caller, &choice.account),
    )
    .await?
    {
        return Ok(Some(choice.account));
    }

    // Remove the preference only. Response ownership and pending receipts
    // remain subject to the normal continuation checks. A newer dialog wins.
    let identity = state.identity.clone();
    let caller = caller.id.clone();
    super::super::blocking::run_prepared(state, move || {
        let mut db = identity.connection.lock().map_err(storage)?;
        match set(&mut db, &caller, &choice.thread, choice.revision, None).map_err(storage)? {
            Some(_) => Ok(None),
            None => Ok(read(&db, &caller, &choice.thread).map_err(storage)?.account),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_dialogs_and_duplicate_deliveries_preserve_the_latest_choice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let mut first = Connection::open(&path).unwrap();
        initialize(&first).unwrap();
        let mut other = Connection::open(&path).unwrap();
        let thread = uuid::Uuid::new_v4().to_string();
        assert_eq!(read(&first, "k", &thread).unwrap(), ThreadChoice::default());
        let one = set(&mut first, "k", &thread, 0, Some("A"))
            .unwrap()
            .unwrap();
        assert_eq!(
            set(&mut other, "k", &thread, 0, Some("A")).unwrap(),
            Some(one)
        );
        assert!(set(&mut other, "k", &thread, 0, Some("B"))
            .unwrap()
            .is_none());
        assert_eq!(
            selected(&other, "k", Some(&thread))
                .unwrap()
                .as_ref()
                .map(|choice| choice.account.as_str()),
            Some("A")
        );
        assert_eq!(
            selected(&other, "another-key", Some(&thread)).unwrap(),
            None
        );
        assert_eq!(
            selected(&other, "k", Some(&uuid::Uuid::new_v4().to_string())).unwrap(),
            None
        );
        assert_eq!(
            set(&mut first, "k", &thread, 1, None)
                .unwrap()
                .unwrap()
                .revision,
            2
        );
        assert!(set(&mut other, "k", &thread, 0, Some("A"))
            .unwrap()
            .is_none());
        assert_eq!(read(&other, "k", &thread).unwrap().account, None);
    }

    #[test]
    fn derived_threads_inherit_the_originating_threads_explicit_choice() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("identity.sqlite")).unwrap();
        initialize(&conn).unwrap();
        let parent = uuid::Uuid::new_v4().to_string();
        let child = uuid::Uuid::new_v4().to_string();
        let fork = uuid::Uuid::new_v4().to_string();
        set(&mut conn, "k", &parent, 0, Some("pinned-api"))
            .unwrap()
            .unwrap();

        // Spawn child and derived fork both follow the parent's pin.
        for thread in [&child, &fork] {
            let inherited =
                selected_with_inheritance(&conn, "k", Some(thread), Some(&parent), None)
                    .unwrap()
                    .unwrap();
            assert_eq!(inherited.account, "pinned-api");
            assert_eq!(inherited.thread, parent);
        }
        let inherited = selected_with_inheritance(&conn, "k", Some(&fork), None, Some(&parent))
            .unwrap()
            .unwrap();
        assert_eq!(inherited.account, "pinned-api");

        // The thread's own pin wins over the ancestor's.
        set(&mut conn, "k", &child, 0, Some("own-team"))
            .unwrap()
            .unwrap();
        let own = selected_with_inheritance(&conn, "k", Some(&child), Some(&parent), None)
            .unwrap()
            .unwrap();
        assert_eq!(own.account, "own-team");

        // Switching the child back to automatic leaves a row that blocks
        // inheritance instead of silently re-inheriting the parent pin.
        set(&mut conn, "k", &child, 1, None).unwrap().unwrap();
        assert_eq!(
            selected_with_inheritance(&conn, "k", Some(&child), Some(&parent), None).unwrap(),
            None
        );

        // No ancestor, a non-UUID ancestor, the thread itself, and another
        // caller never inherit.
        assert_eq!(
            selected_with_inheritance(&conn, "k", Some(&fork), None, None).unwrap(),
            None
        );
        assert_eq!(
            selected_with_inheritance(&conn, "k", Some(&fork), Some("not-a-uuid"), None).unwrap(),
            None
        );
        assert_eq!(
            selected_with_inheritance(&conn, "k", Some(&fork), Some(&fork), None).unwrap(),
            None
        );
        assert_eq!(
            selected_with_inheritance(&conn, "other", Some(&fork), Some(&parent), None).unwrap(),
            None
        );
    }
}
