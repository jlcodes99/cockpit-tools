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

pub(in crate::modules::codex_native_api) fn is_prediction(meta: &serde_json::Value) -> bool {
    if let Some(trigger) = meta["turn_trigger"]
        .as_str()
        .or_else(|| meta["turnTrigger"].as_str())
    {
        return trigger == "composer_predictions";
    }
    meta["thread_source"].as_str() == Some("composer_predictions")
        || matches!(
            meta["generation_trigger"].as_str(),
            Some("composer_prediction" | "composer_predictions")
        )
}

/// Only an explicit parent or a non-user fork can supply a preference. Never
/// use a shared session ID. Keep the child's history and billing owner distinct.
pub(in crate::modules::codex_native_api) fn origin<'a>(
    parent: Option<&'a str>,
    metadata: Option<&'a serde_json::Value>,
) -> Option<&'a str> {
    let Some(meta) = metadata else { return parent };
    let source = meta["thread_source"].as_str();
    let fork = meta["forked_from_thread_id"].as_str();
    if fork.is_some() && source == Some("user") {
        return None;
    }
    if is_prediction(meta) {
        if let Some(id) = meta["prediction_source_thread_id"].as_str() {
            return fork.is_none_or(|fork| fork == id).then_some(id);
        }
    }
    parent.or_else(|| fork.filter(|_| source.is_some_and(|s| !s.is_empty() && s != "user")))
}

#[derive(Clone, Debug)]
pub(in crate::modules::codex_native_api) struct Prediction {
    source_account: Option<String>,
}

pub(super) fn prediction(
    conn: &Connection,
    caller: &str,
    is_prediction: bool,
    origin: Option<&str>,
) -> Result<Option<Prediction>, ServiceError> {
    if !is_prediction { return Ok(None); }
    // A scheduling hint may expire or be disabled. The last committed thread
    // binding is only used for the source policy, never to select a destination.
    let source_account = if let Some(thread) = origin {
        conn.query_row(
            "SELECT account FROM native_affinity_v1 WHERE caller=?1 AND kind='thread' AND original=?2",
            params![caller, thread], |row| row.get(0),
        ).optional().map_err(storage)?
    } else { None };
    Ok(Some(Prediction { source_account }))
}

impl Prediction {
    pub(in crate::modules::codex_native_api) async fn check(
        &self, state: &super::super::server::AppState, target: &super::super::contract::Route,
    ) -> Result<(), ServiceError> {
        let allowed = super::super::execution::within(
            state, state.host.composer_prediction_allowed(self.source_account.as_deref(), target),
        ).await?;
        if allowed { return Ok(()) }
        Err(ServiceError::new(400, "composer_prediction_disabled", "Composer predictions are disabled for this channel")
            .with_upstream_not_sent(true)
            .with_error_details(serde_json::json!({"code":"composer_prediction_disabled","retryable":false})))
    }
}

pub(super) fn for_request(
    conn: &Connection,
    caller: &str,
    thread: Option<&str>,
    origin: Option<&str>,
) -> Result<Option<Selection>, ServiceError> {
    let Some(origin) = origin.filter(|id| Some(*id) != thread) else {
        return selected(conn, caller, thread);
    };
    if let Some(id) = thread.and_then(|id| uuid::Uuid::parse_str(id).ok()) {
        let thread = id.to_string();
        let own = read(conn, caller, &thread).map_err(storage)?;
        // A row with a revision and no account is an explicit return to automatic.
        if own.revision > 0 {
            return Ok(own.account.map(|account| Selection { thread, account, revision: own.revision }));
        }
    }
    selected(conn, caller, Some(origin))
}

impl IdentityStore {
    /// ACP owns a separate continuation store but follows the same channel choice.
    pub(in crate::modules::codex_native_api) fn acp_thread_choice(
        &self,
        caller: &str,
        thread: Option<&str>,
        origin: Option<&str>,
        inherit: bool,
        is_prediction: bool,
    ) -> Result<(Option<Selection>, Option<Prediction>), ServiceError> {
        if thread.is_none() && (!is_prediction || origin.is_none()) {
            return Ok((None, is_prediction.then_some(Prediction { source_account: None })));
        }
        let db = self.checkpoint_reader()?;
        let snapshot = db.unchecked_transaction().map_err(storage)?;
        Ok((for_request(&snapshot, caller, thread, origin.filter(|_| inherit))?,
            prediction(&snapshot, caller, is_prediction, origin)?))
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
    fn derived_request_and_acp_share_only_explicit_same_caller_choices() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let mut db = Connection::open(path).unwrap();
        let parent = uuid::Uuid::new_v4().to_string();
        let child = uuid::Uuid::new_v4().to_string();
        set(&mut db, "key", &parent, 0, Some("A")).unwrap();
        let check = |meta: serde_json::Value, expected: Option<&str>| {
            let body = json!({"client_metadata":{"x-codex-turn-metadata":meta.to_string()}});
            let ctx = store.inspect("key", &Default::default(), &body).unwrap();
            assert_eq!(ctx.thread_choice.as_ref().map(|s| s.account.as_str()), expected);
            let from = origin(meta["parent_thread_id"].as_str(), Some(&meta));
            let acp = store.acp_thread_choice("key", Some(&child), from, true, is_prediction(&meta)).unwrap().0;
            assert_eq!(acp.as_ref().map(|s| s.account.as_str()), expected);
            assert_eq!(store.acp_thread_choice("other", Some(&child), from, true, is_prediction(&meta)).unwrap().0, None);
            assert_eq!(store.acp_thread_choice("key", None, from, false, is_prediction(&meta)).unwrap().0, None);
        };
        let spawn = json!({"session_id":parent,"thread_id":child,"parent_thread_id":parent});
        check(spawn.clone(), Some("A"));
        check(json!({"thread_id":child, "forked_from_thread_id":parent, "thread_source":"composer_predictions"}), Some("A"));
        check(json!({"thread_id":child, "forked_from_thread_id":parent, "thread_source":"user"}), None);
        check(json!({"thread_id":child, "session_id":parent}), None);
        check(json!({"thread_id":child, "parent_thread_id":"not-a-uuid"}), None);
        set(&mut db, "key", &child, 0, Some("B")).unwrap();
        check(spawn.clone(), Some("B"));
        check(json!({"thread_id":child, "parent_thread_id":child}), Some("B"));
        set(&mut db, "key", &child, 1, None).unwrap();
        check(spawn, None);
    }

    #[test]
    fn prediction_fork_reads_only_the_same_callers_explicit_source_choice() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path.clone()).unwrap();
        let mut db = Connection::open(path).unwrap();
        let source = uuid::Uuid::new_v4().to_string();
        let fork = uuid::Uuid::new_v4().to_string();
        set(&mut db, "k", &source, 0, Some("API")).unwrap().unwrap();
        let inspect = |caller: &str, meta: &serde_json::Value| {
            let body = json!({"client_metadata":{"x-codex-turn-metadata":meta.to_string()}});
            let context = store.inspect(caller, &Default::default(), &body).unwrap();
            assert_eq!(context.thread_id.as_deref(), Some(fork.as_str()));
            context.thread_choice.map(|choice| choice.account)
        };
        let mut meta = json!({"session_id":source,"thread_id":fork,"forked_from_thread_id":source});
        assert_eq!(inspect("k", &meta), None);
        meta["prediction_source_thread_id"] = json!(source);
        assert_eq!(inspect("k", &meta), None);
        meta["turn_trigger"] = json!("composer_predictions");
        assert_eq!(inspect("k", &meta).as_deref(), Some("API"));
        assert_eq!(inspect("other", &meta), None);
        assert_eq!(read(&db, "k", &fork).unwrap(), ThreadChoice::default());
        meta["forked_from_thread_id"] = json!("other");
        assert_eq!(inspect("k", &meta), None);
        meta.as_object_mut().unwrap().remove("forked_from_thread_id");
        assert_eq!(inspect("k", &meta).as_deref(), Some("API"));
        set(&mut db, "k", &fork, 0, Some("B")).unwrap().unwrap();
        assert_eq!(inspect("k", &meta).as_deref(), Some("B"));
        set(&mut db, "k", &fork, 1, None).unwrap().unwrap();
        assert_eq!(inspect("k", &meta), None);
        set(&mut db, "k", &source, 1, None).unwrap().unwrap();
        assert_eq!(inspect("k", &meta), None);
    }

    #[test]
    fn prediction_detection_recognizes_orca_generation_trigger_in_client_metadata() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("identity.sqlite");
        let store = IdentityStore::open(path).unwrap();
        let parent = uuid::Uuid::new_v4().to_string();
        let child = uuid::Uuid::new_v4().to_string();

        // Canonical x-codex-turn-metadata without turn_trigger + flat client_metadata.generation_trigger
        let body = json!({
            "client_metadata": {
                "session_id": child,
                "thread_id": child,
                "generation_trigger": "composer_prediction",
                "x-codex-turn-metadata": json!({
                    "session_id": child,
                    "thread_id": child
                }).to_string()
            }
        });
        let ctx = store.inspect("k", &Default::default(), &body).unwrap();
        assert!(ctx.prediction.is_some());
        assert!(super::super::acp_choice_context(&Default::default(), &body, None).unwrap().3);

        // Explicit non-prediction turn_trigger in canonical metadata must still win.
        let other_body = json!({
            "client_metadata": {
                "session_id": parent,
                "thread_id": child,
                "generation_trigger": "composer_prediction",
                "x-codex-turn-metadata": json!({
                    "session_id": parent,
                    "thread_id": child,
                    "thread_source": "composer_predictions",
                    "turn_trigger": "other_sample"
                }).to_string()
            }
        });
        let other_ctx = store.inspect("k", &Default::default(), &other_body).unwrap();
        assert!(other_ctx.prediction.is_none());
        assert!(!super::super::acp_choice_context(&Default::default(), &other_body, None).unwrap().3);
    }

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
}
