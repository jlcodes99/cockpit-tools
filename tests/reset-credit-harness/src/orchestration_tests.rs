use super::codex_quota::{
    CodexResetCreditsSnapshot, ResetCreditConsumeOutcome as Outcome,
    ResetCreditConsumeResponse as Response, ResetCreditReceipt,
};
use super::*;
use codex_reset_automation::ManualRedemptionOutcome;
use serde_json::{json, Value};

struct Fixture {
    _lock: tokio::sync::MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
}
impl Fixture {
    async fn new() -> Self {
        let lock = FIXTURE_LOCK.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let mut state = STATE.lock().unwrap();
        *state = MockState::default();
        state.data_dir = Some(dir.path().into());
        state.accounts.insert("a".into(), account("owner-a"));
        state.snapshot = Some(Ok(snapshot("early")));
        drop(state);
        Self { _lock: lock, dir }
    }
    fn pending(&self) -> Option<Value> {
        let db = self.dir.path().join("codex_reset_journal.sqlite");
        if !db.exists() {
            return None;
        }
        let conn =
            rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
        use rusqlite::OptionalExtension;
        let value: Option<Option<String>> = conn
            .query_row(
                "SELECT pending FROM reset_accounts WHERE account_id='a'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        value.flatten().map(|v| serde_json::from_str(&v).unwrap())
    }
    fn legacy_pending(&self, credit_id: Option<&str>, owner: &str) {
        let mut pending = json!({"identity":codex_reset_automation::account_identity(&account(owner)),
            "request_id":"saved-request", "reason":"expiry", "evidence":null,
            "unconfirmed_reported":true, "context":null});
        if let Some(id) = credit_id {
            pending["credit_id"] = json!(id);
        }
        std::fs::write(
            self.dir.path().join("codex_reset_automation.json"),
            json!({"pending":{"a":pending}}).to_string(),
        )
        .unwrap();
    }
    fn outcome(&self, outcome: Outcome) {
        STATE.lock().unwrap().outcomes.push_back(Ok(Response {
            outcome,
            receipt: matches!(outcome, Outcome::Reset | Outcome::AlreadyRedeemed).then_some(
                ResetCreditReceipt {
                    credit_id: Some("early".into()),
                    windows_reset: Some(2),
                },
            ),
        }));
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        *STATE.lock().unwrap() = MockState::default();
    }
}
fn account(owner: &str) -> CodexAccount {
    CodexAccount {
        id: "a".into(),
        user_id: Some(owner.into()),
        account_id: Some("workspace".into()),
        organization_id: None,
        ..CodexAccount::default()
    }
}
fn snapshot(earliest: &str) -> CodexResetCreditsSnapshot {
    let now = chrono::Utc::now().timestamp();
    CodexResetCreditsSnapshot::from_raw(json!({"available_count":3,"credits":[
        {"id":"late","status":"available","expires_at":now+2000},
        {"id":"never","status":"available","expires_at":null},
        {"id":earliest,"status":"available","expires_at":now+1000}
    ]}))
}

#[tokio::test]
async fn fresh_redemption_targets_earliest_card_and_persists_before_transport() {
    let f = Fixture::new().await;
    let confirmation =
        serde_json::to_value(codex_reset_automation::confirmation("a").await.unwrap()).unwrap();
    assert_eq!(
        confirmation["credit_ids"],
        json!(["early", "late", "never"])
    );
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
    assert!(f.pending().is_none());
    f.outcome(Outcome::Reset);
    assert_eq!(
        codex_reset_automation::consume_manual(
            "a",
            confirmation["credit_ids"][0].as_str().unwrap()
        )
        .await
        .unwrap(),
        ManualRedemptionOutcome::Redeemed
    );
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 2);
    assert_eq!(state.consume_calls.len(), 1);
    let call = &state.consume_calls[0];
    assert_eq!(call.credit_id.as_deref(), Some("early"));
    assert_eq!(call.body["credit_id"], "early");
    let saved = call.persisted_pending.as_ref().unwrap();
    assert_eq!(saved["request_id"], call.request_id);
    assert_eq!(saved["identity"], call.identity);
    assert_eq!(saved["credit_id"], "early");
    drop(state);
    assert!(f.pending().is_none());
    let history = codex_reset_automation::usage_history("a", None).unwrap();
    assert_eq!(history.records.len(), 1);
    assert_eq!(history.records[0].outcome, "reset");
    assert_eq!(
        history.records[0]
            .receipt
            .as_ref()
            .unwrap()
            .credit_id
            .as_deref(),
        Some("early")
    );
}

#[tokio::test]
async fn later_available_card_is_sent_when_it_is_explicitly_confirmed() {
    let _f = Fixture::new().await;
    STATE.lock().unwrap().outcomes.push_back(Ok(Response {
        outcome: Outcome::Reset,
        receipt: Some(ResetCreditReceipt {
            credit_id: Some("late".into()),
            windows_reset: Some(2),
        }),
    }));
    assert_eq!(
        codex_reset_automation::consume_manual("a", "late")
            .await
            .unwrap(),
        ManualRedemptionOutcome::Redeemed
    );
    let state = STATE.lock().unwrap();
    assert_eq!(state.consume_calls.len(), 1);
    assert_eq!(state.consume_calls[0].body["credit_id"], "late");
    assert_eq!(
        state.consume_calls[0].persisted_pending.as_ref().unwrap()["credit_id"],
        "late"
    );
}

#[tokio::test]
async fn unavailable_confirmed_card_never_spends_another_card() {
    let f = Fixture::new().await;
    let preview =
        serde_json::to_value(codex_reset_automation::confirmation("a").await.unwrap()).unwrap();
    assert_eq!(preview["credit_ids"][0], "early");
    let now = chrono::Utc::now().timestamp();
    for card in [
        json!({"id":"early", "status":"available", "expires_at":now-1}),
        json!({"id":"early", "status":"redeemed", "expires_at":now+1000}),
        json!({"id":"unrelated", "status":"available", "expires_at":null}),
    ] {
        STATE.lock().unwrap().snapshot =
            Some(Ok(CodexResetCreditsSnapshot::from_raw(json!({"credits":[
                card, {"id":"late", "status":"available", "expires_at":now+2000}
            ]}))));
        assert_eq!(
            codex_reset_automation::consume_manual("a", "early")
                .await
                .unwrap(),
            ManualRedemptionOutcome::CreditUnavailable
        );
        assert!(STATE.lock().unwrap().consume_calls.is_empty());
        assert!(f.pending().is_none());
    }
}

#[tokio::test]
async fn receipt_for_a_different_card_is_recorded_without_retrying() {
    let f = Fixture::new().await;
    f.outcome(Outcome::Reset); // The fixture reports "early" despite confirming "late".
    assert_eq!(
        codex_reset_automation::consume_manual("a", "late")
            .await
            .unwrap(),
        ManualRedemptionOutcome::ReceiptMismatch
    );
    assert_eq!(STATE.lock().unwrap().consume_calls.len(), 1);
    assert!(f.pending().is_none());
    let history = codex_reset_automation::usage_history("a", None).unwrap();
    assert_eq!(
        history.records[0]
            .receipt
            .as_ref()
            .unwrap()
            .credit_id
            .as_deref(),
        Some("early")
    );
}

#[tokio::test]
async fn ambiguous_failure_retries_original_request_and_card_without_refetching() {
    let f = Fixture::new().await;
    STATE
        .lock()
        .unwrap()
        .outcomes
        .push_back(Err("response lost".into()));
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .is_err());
    let pending = f.pending().unwrap();
    assert_eq!(pending["credit_id"], "early");
    assert!(pending["confirmed_card"]["expires_at"].is_i64());
    STATE.lock().unwrap().snapshot = Some(Err("list endpoint unavailable".into()));
    let preview =
        serde_json::to_value(codex_reset_automation::confirmation("a").await.unwrap()).unwrap();
    assert_eq!(preview["credit_ids"], json!(["early"]));
    assert_eq!(preview["retry"], true);
    assert_eq!(preview["confirmed_card"], pending["confirmed_card"]);
    assert_eq!(
        codex_reset_automation::consume_manual("a", "late")
            .await
            .unwrap(),
        ManualRedemptionOutcome::SelectionChanged
    );
    f.outcome(Outcome::AlreadyRedeemed);
    codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap();
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 1);
    assert_eq!(state.consume_calls.len(), 2);
    assert_eq!(
        state.consume_calls[0].request_id,
        state.consume_calls[1].request_id
    );
    assert_eq!(state.consume_calls[0].body, state.consume_calls[1].body);
    drop(state);
    assert!(f.pending().is_none());
    let history = codex_reset_automation::usage_history("a", None).unwrap();
    assert_eq!(history.records.len(), 1);
    assert_eq!(history.records[0].outcome, "already_redeemed");
}

#[tokio::test]
async fn legacy_pending_without_a_card_is_preserved_and_cannot_redeem() {
    let f = Fixture::new().await;
    f.legacy_pending(None, "owner-a");
    let error = codex_reset_automation::confirmation("a")
        .await
        .err()
        .unwrap();
    assert_eq!(error, codex_reset_automation::message("legacyPending"));
    let error = codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap_err();
    assert_eq!(error, codex_reset_automation::message("legacyPending"));
    let state = STATE.lock().unwrap();
    assert!(state.fetch_calls.is_empty());
    assert!(state.consume_calls.is_empty());
}

#[tokio::test]
async fn different_identity_pending_is_rejected_without_fetch_or_spending() {
    let f = Fixture::new().await;
    f.legacy_pending(Some("original-card"), "old-owner");
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap_err()
        .contains("conflict"));
    let state = STATE.lock().unwrap();
    assert!(state.fetch_calls.is_empty());
    assert!(state.consume_calls.is_empty());
    drop(state);
    // Depending on journal initialization, pending still lives in preserved legacy JSON.
    let raw: Value = serde_json::from_str(
        &std::fs::read_to_string(f.dir.path().join("codex_reset_automation.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(raw["pending"]["a"]["credit_id"], "original-card");
}

#[tokio::test]
async fn identity_change_during_fetch_aborts_before_pending_or_transport() {
    let f = Fixture::new().await;
    STATE.lock().unwrap().after_fetch_account = Some(account("changed-owner"));
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap_err()
        .contains("conflict"));
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
    assert!(f.pending().is_none());
}

#[tokio::test]
async fn unavailable_or_unreliable_candidates_never_fall_back_to_untargeted_redemption() {
    let f = Fixture::new().await;
    for payload in [
        json!({"available_count":2}),
        json!({"available_count":1,"credits":[{"id":"broken","status":"available","expires_at":"bad"}]}),
        json!({"available_count":0,"credits":[]}),
        json!({"available_count":1,"credits":[{"id":"expired","status":"available","expires_at":1}]}),
    ] {
        STATE.lock().unwrap().snapshot = Some(Ok(CodexResetCreditsSnapshot::from_raw(payload)));
        let result = codex_reset_automation::consume_manual("a", "early").await;
        assert!(result.is_err() || result.unwrap() == ManualRedemptionOutcome::CreditUnavailable);
        assert!(f.pending().is_none());
    }
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
}

#[tokio::test]
async fn fetch_error_never_creates_a_spendable_pending_request() {
    let f = Fixture::new().await;
    STATE.lock().unwrap().snapshot = Some(Err("network unavailable".into()));
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .is_err());
    assert!(f.pending().is_none());
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
}

#[tokio::test]
async fn explicit_no_credit_settles_attempt_and_next_click_refreshes_and_gets_new_request() {
    let f = Fixture::new().await;
    f.outcome(Outcome::NoCredit);
    assert_eq!(
        codex_reset_automation::consume_manual("a", "early")
            .await
            .unwrap(),
        ManualRedemptionOutcome::CreditUnavailable
    );
    assert!(f.pending().is_none());
    STATE.lock().unwrap().snapshot = Some(Ok(snapshot("new-card")));
    STATE.lock().unwrap().outcomes.push_back(Ok(Response {
        outcome: Outcome::Reset,
        receipt: None,
    }));
    assert_eq!(
        codex_reset_automation::consume_manual("a", "new-card")
            .await
            .unwrap(),
        ManualRedemptionOutcome::Redeemed
    );
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 2);
    assert_ne!(
        state.consume_calls[0].request_id,
        state.consume_calls[1].request_id
    );
    assert_eq!(
        state.consume_calls[1].credit_id.as_deref(),
        Some("new-card")
    );
}

#[tokio::test]
async fn same_account_concurrent_click_is_rejected_before_second_fetch() {
    let _f = Fixture::new().await;
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    {
        let mut s = STATE.lock().unwrap();
        s.fetch_entered = Some(entered.clone());
        s.fetch_release = Some(release.clone());
        s.outcomes.push_back(Ok(Response {
            outcome: Outcome::Reset,
            receipt: None,
        }));
    }
    let task = tokio::spawn(codex_reset_automation::consume_manual("a", "early"));
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap_err()
        .contains("busy"));
    release.notify_one();
    task.await.unwrap().unwrap();
    assert_eq!(STATE.lock().unwrap().fetch_calls.len(), 1);
}

#[tokio::test]
async fn saved_targeted_pending_retries_original_card_even_when_new_snapshot_is_unavailable() {
    let f = Fixture::new().await;
    f.legacy_pending(Some("saved-card"), "owner-a");
    STATE.lock().unwrap().snapshot = Some(Err("GET must not occur".into()));
    STATE.lock().unwrap().outcomes.push_back(Ok(Response {
        outcome: Outcome::AlreadyRedeemed,
        receipt: None,
    }));
    assert_eq!(
        codex_reset_automation::consume_manual("a", "saved-card")
            .await
            .unwrap(),
        ManualRedemptionOutcome::Redeemed
    );
    let state = STATE.lock().unwrap();
    assert!(state.fetch_calls.is_empty());
    assert_eq!(state.consume_calls[0].request_id, "saved-request");
    assert_eq!(
        state.consume_calls[0].credit_id.as_deref(),
        Some("saved-card")
    );
}

#[tokio::test]
async fn corrupt_saved_target_is_never_downgraded_to_unspecified_redemption() {
    let f = Fixture::new().await;
    f.legacy_pending(Some(" "), "owner-a");
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .is_err());
    let state = STATE.lock().unwrap();
    assert!(state.fetch_calls.is_empty());
    assert!(state.consume_calls.is_empty());
}

#[tokio::test(start_paused = true)]
async fn timeout_retains_durable_request_and_target_for_safe_manual_retry() {
    let f = Fixture::new().await;
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    {
        let mut state = STATE.lock().unwrap();
        state.consume_entered = Some(entered.clone());
        state.consume_release = Some(release);
    }
    let task = tokio::spawn(codex_reset_automation::consume_manual("a", "early"));
    entered.notified().await;
    tokio::time::advance(std::time::Duration::from_secs(61)).await;
    assert!(task.await.unwrap().unwrap_err().contains("timeout"));
    let pending = f.pending().unwrap();
    assert_eq!(pending["credit_id"], "early");
    {
        let mut state = STATE.lock().unwrap();
        state.consume_entered = None;
        state.consume_release = None;
    }
    f.outcome(Outcome::AlreadyRedeemed);
    codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap();
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 1);
    assert_eq!(state.consume_calls.len(), 2);
    assert_eq!(state.consume_calls[0].body, state.consume_calls[1].body);
}

#[tokio::test]
async fn pending_created_during_fetch_cannot_replace_the_confirmed_card() {
    let f = Fixture::new().await;
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    {
        let mut state = STATE.lock().unwrap();
        state.fetch_entered = Some(entered.clone());
        state.fetch_release = Some(release.clone());
    }
    let task = tokio::spawn(codex_reset_automation::consume_manual("a", "early"));
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    let pending = json!({"identity":codex_reset_automation::account_identity(&account("owner-a")),
        "request_id":"other-process-request", "credit_id":"other-process-card",
        "reason":"manual", "evidence":null, "unconfirmed_reported":false,"context":null});
    let conn = rusqlite::Connection::open(f.dir.path().join("codex_reset_journal.sqlite")).unwrap();
    conn.execute(
        "INSERT INTO reset_accounts(account_id,pending,modified) VALUES('a',?1,1)
        ON CONFLICT(account_id) DO UPDATE SET pending=excluded.pending,modified=1",
        [pending.to_string()],
    )
    .unwrap();
    drop(conn);
    release.notify_one();
    assert_eq!(
        task.await.unwrap().unwrap(),
        ManualRedemptionOutcome::SelectionChanged
    );
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 1);
    assert!(state.consume_calls.is_empty());
    drop(state);
    assert_eq!(f.pending().unwrap()["credit_id"], "other-process-card");
}

#[tokio::test]
async fn successful_post_followed_by_settlement_write_failure_keeps_original_pair_for_retry() {
    let f = Fixture::new().await;
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    {
        let mut state = STATE.lock().unwrap();
        state.consume_entered = Some(entered.clone());
        state.consume_release = Some(release.clone());
    }
    f.outcome(Outcome::Reset);
    let task = tokio::spawn(codex_reset_automation::consume_manual("a", "early"));
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    let conn = rusqlite::Connection::open(f.dir.path().join("codex_reset_journal.sqlite")).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_settlement BEFORE UPDATE ON reset_usage_history
        WHEN NEW.outcome != 'pending' BEGIN SELECT RAISE(ABORT, 'fixture settlement failure'); END;").unwrap();
    release.notify_one();
    assert!(task.await.unwrap().is_err());
    let saved = f.pending().unwrap();
    assert_eq!(saved["credit_id"], "early");
    conn.execute_batch("DROP TRIGGER reject_settlement;")
        .unwrap();
    drop(conn);
    {
        let mut state = STATE.lock().unwrap();
        state.consume_entered = None;
        state.consume_release = None;
        state.snapshot = Some(Err("retry must not GET".into()));
    }
    f.outcome(Outcome::AlreadyRedeemed);
    codex_reset_automation::consume_manual("a", "early")
        .await
        .unwrap();
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 1);
    assert_eq!(state.consume_calls.len(), 2);
    assert_eq!(state.consume_calls[0].body, state.consume_calls[1].body);
    drop(state);
    assert!(f.pending().is_none());
}

#[tokio::test]
async fn journal_write_failure_prevents_transport_and_preserves_pending_history_atomicity() {
    let f = Fixture::new().await;
    codex_reset_automation::usage_history("a", None).unwrap();
    let conn = rusqlite::Connection::open(f.dir.path().join("codex_reset_journal.sqlite")).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_usage BEFORE INSERT ON reset_usage_history BEGIN SELECT RAISE(ABORT, 'fixture disk failure'); END;").unwrap();
    drop(conn);
    assert!(codex_reset_automation::consume_manual("a", "early")
        .await
        .is_err());
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
    assert!(f.pending().is_none());
    assert!(codex_reset_automation::usage_history("a", None)
        .unwrap()
        .records
        .is_empty());
}

#[tokio::test]
async fn agent_retries_the_same_selected_card_and_returns_the_saved_receipt() {
    let f = Fixture::new().await;
    let request = uuid::Uuid::new_v4();
    STATE
        .lock()
        .unwrap()
        .outcomes
        .push_back(Err("fixture timeout".into()));
    assert_eq!(
        codex_reset_automation::consume_requested("a", request)
            .await
            .err()
            .as_deref(),
        Some("RESET_CARD_UNCONFIRMED")
    );
    assert_eq!(f.pending().unwrap()["credit_id"], "early");
    assert_eq!(
        codex_reset_automation::consume_requested("a", uuid::Uuid::new_v4())
            .await
            .err()
            .as_deref(),
        Some("RESET_CARD_PENDING_REDEMPTION")
    );
    STATE.lock().unwrap().snapshot = Some(Ok(snapshot("replacement")));
    f.outcome(Outcome::Reset);
    let first = codex_reset_automation::consume_requested("a", request)
        .await
        .unwrap();
    assert_eq!(first.status, "reset");
    let replay = codex_reset_automation::consume_requested("a", request)
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap(),
        serde_json::to_value(replay).unwrap()
    );
    let state = STATE.lock().unwrap();
    assert_eq!(state.fetch_calls.len(), 1);
    assert_eq!(state.consume_calls.len(), 2);
    assert!(state
        .consume_calls
        .iter()
        .all(|call| call.request_id == request.to_string()
            && call.credit_id.as_deref() == Some("early")));
}

#[tokio::test]
async fn agent_replay_after_no_credit_does_not_redeem_newly_available_credit() {
    let _f = Fixture::new().await;
    let request = uuid::Uuid::new_v4();
    STATE.lock().unwrap().snapshot = Some(Ok(CodexResetCreditsSnapshot::from_raw(
        json!({"available_count":0,"credits":[]}),
    )));
    assert_eq!(
        codex_reset_automation::consume_requested("a", request)
            .await
            .unwrap()
            .status,
        "no_credit"
    );
    STATE.lock().unwrap().snapshot = Some(Ok(snapshot("new")));
    assert_eq!(
        codex_reset_automation::consume_requested("a", request)
            .await
            .unwrap()
            .status,
        "no_credit"
    );
    assert!(STATE.lock().unwrap().consume_calls.is_empty());
}
