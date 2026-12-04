//! Real quota transport orchestration with a synthetic HTTP/token boundary.
use super::codex_quota::{
    reset_credit_policy, CodexResetCreditsSnapshot, ResetCreditConsumeOutcome,
    ResetCreditConsumeResponse, ResetCreditReceipt,
};
use super::{codex_account, logger};
use crate::models::codex::CodexAccount;
use reset_credit_policy::ResetCreditConsumeError;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{LazyLock, Mutex},
};

#[derive(Clone, Copy, Debug)]
struct StatusCode(u16);
impl StatusCode {
    const UNAUTHORIZED: Self = Self(401);
    fn as_u16(self) -> u16 {
        self.0
    }
    fn is_success(self) -> bool {
        (200..300).contains(&self.0)
    }
}
impl std::fmt::Display for StatusCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
#[derive(Debug, PartialEq)]
enum Method {
    POST,
}
struct HttpResponse {
    status: StatusCode,
    headers: (),
    body: String,
}
const RESET_CREDITS_CONSUME_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume";
fn get_header_value(_: &(), _: &str) -> String {
    "mock".into()
}
fn append_http_error_diagnostics(_: &mut String, _: &(), _: &str) {}
fn mock_reset_credits_payload() -> Option<Value> {
    None
}
fn sync_subscription_expiry_from_current_id_token(_: &mut CodexAccount) {}

#[derive(Default)]
struct TransportState {
    responses: VecDeque<Result<HttpResponse, String>>,
    post_calls: Vec<(Value, String)>,
    get_responses: VecDeque<Result<CodexResetCreditsSnapshot, String>>,
    get_calls: Vec<String>,
    refreshed_account: Option<CodexAccount>,
    refresh_error: Option<String>,
    refresh_calls: usize,
}
static TRANSPORT: LazyLock<Mutex<TransportState>> =
    LazyLock::new(|| Mutex::new(TransportState::default()));
async fn send_codex_api_request(
    account: &CodexAccount,
    method: Method,
    url: &str,
    body: Option<&Value>,
) -> Result<HttpResponse, String> {
    assert_eq!(method, Method::POST);
    assert_eq!(url, RESET_CREDITS_CONSUME_URL);
    let mut state = TRANSPORT.lock().unwrap();
    state.post_calls.push((
        body.unwrap().clone(),
        super::codex_reset_automation::account_identity(account),
    ));
    state
        .responses
        .pop_front()
        .unwrap_or_else(|| Err("missing synthetic HTTP reply".into()))
}
async fn fetch_reset_credits(account: &CodexAccount) -> Result<CodexResetCreditsSnapshot, String> {
    let mut state = TRANSPORT.lock().unwrap();
    state
        .get_calls
        .push(super::codex_reset_automation::account_identity(account));
    state
        .get_responses
        .pop_front()
        .unwrap_or_else(|| Err("missing synthetic GET reply".into()))
}
async fn refresh_account_tokens(account: &mut CodexAccount, _: &str) -> Result<(), String> {
    let mut state = TRANSPORT.lock().unwrap();
    state.refresh_calls += 1;
    if let Some(error) = state.refresh_error.clone() {
        return Err(error);
    }
    if let Some(refreshed) = state.refreshed_account.clone() {
        *account = refreshed;
    }
    account.tokens.access_token = "fresh-synthetic-token".into();
    Ok(())
}

// These are complete current production functions, extracted by build.rs anchors.
include!(concat!(env!("OUT_DIR"), "/quota_transport_helpers.rs"));

struct Fixture {
    _guard: tokio::sync::MutexGuard<'static, ()>,
}
impl Fixture {
    async fn new() -> Self {
        let guard = super::FIXTURE_LOCK.lock().await;
        *super::STATE.lock().unwrap() = super::MockState::default();
        super::STATE
            .lock()
            .unwrap()
            .accounts
            .insert("a".into(), account("owner"));
        *TRANSPORT.lock().unwrap() = TransportState::default();
        Self { _guard: guard }
    }
    fn reply(&self, status: u16, body: &str) {
        TRANSPORT
            .lock()
            .unwrap()
            .responses
            .push_back(Ok(HttpResponse {
                status: StatusCode(status),
                headers: (),
                body: body.into(),
            }));
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        *super::STATE.lock().unwrap() = super::MockState::default();
        *TRANSPORT.lock().unwrap() = TransportState::default();
    }
}
fn account(owner: &str) -> CodexAccount {
    CodexAccount {
        id: "a".into(),
        user_id: Some(owner.into()),
        account_id: Some("workspace".into()),
        ..Default::default()
    }
}
fn identity() -> String {
    super::codex_reset_automation::account_identity(&account("owner"))
}
fn snapshot() -> CodexResetCreditsSnapshot {
    CodexResetCreditsSnapshot::from_raw(
        json!({"available_count":1,"credits":[{"id":"card","status":"available","expires_at":4000000000_i64}]}),
    )
}

#[tokio::test]
async fn post_401_refresh_retries_exact_body_and_identity_and_parses_real_receipt() {
    let f = Fixture::new().await;
    f.reply(401, "{}");
    f.reply(
        200,
        r#"{"code":"reset","credit":{"id":"actual-card"},"windows_reset":2}"#,
    );
    let result =
        consume_reset_credit_with_request_id("a", "request-1", &identity(), Some("selected-card"))
            .await
            .unwrap();
    assert_eq!(result.outcome, ResetCreditConsumeOutcome::Reset);
    assert_eq!(
        result.receipt.unwrap().credit_id.as_deref(),
        Some("actual-card")
    );
    let state = TRANSPORT.lock().unwrap();
    assert_eq!(state.refresh_calls, 1);
    assert_eq!(state.post_calls.len(), 2);
    assert_eq!(state.post_calls[0], state.post_calls[1]);
    assert_eq!(
        state.post_calls[0].0,
        json!({"redeem_request_id":"request-1","credit_id":"selected-card"})
    );
}

#[tokio::test]
async fn post_401_refresh_identity_change_aborts_second_post() {
    let f = Fixture::new().await;
    f.reply(401, "{}");
    TRANSPORT.lock().unwrap().refreshed_account = Some(account("other-owner"));
    assert!(
        consume_reset_credit_with_request_id("a", "req", &identity(), Some("card"))
            .await
            .unwrap_err()
            .into_message()
            .contains("conflict")
    );
    let state = TRANSPORT.lock().unwrap();
    assert_eq!(state.post_calls.len(), 1);
    assert_eq!(state.refresh_calls, 1);
}

#[tokio::test]
async fn expired_token_refresh_identity_change_aborts_before_any_post() {
    let _f = Fixture::new().await;
    super::STATE
        .lock()
        .unwrap()
        .accounts
        .get_mut("a")
        .unwrap()
        .tokens
        .access_token = "expired".into();
    TRANSPORT.lock().unwrap().refreshed_account = Some(account("other-owner"));
    assert!(
        consume_reset_credit_with_request_id("a", "req", &identity(), Some("card"))
            .await
            .unwrap_err()
            .into_message()
            .contains("conflict")
    );
    assert!(TRANSPORT.lock().unwrap().post_calls.is_empty());
}

#[tokio::test]
async fn legacy_unspecified_request_stays_unspecified_across_401_retry() {
    let f = Fixture::new().await;
    f.reply(401, "{}");
    f.reply(200, r#"{"code":"already_redeemed"}"#);
    consume_reset_credit_with_request_id("a", "legacy-request", &identity(), None)
        .await
        .unwrap();
    let state = TRANSPORT.lock().unwrap();
    assert_eq!(state.post_calls.len(), 2);
    for call in &state.post_calls {
        assert_eq!(call.0, json!({"redeem_request_id":"legacy-request"}));
    }
}

#[tokio::test]
async fn post_rejections_settle_only_known_failures_and_never_match_401_in_the_body() {
    let f = Fixture::new().await;
    let cases = [
        (400, "{}", true),
        (404, "{}", true),
        (422, "{}", true),
        (409, r#"{"detail":"selected_credit_unavailable"}"#, true),
        (409, r#"{"error":{"code":"credit_expired"}}"#, true),
        (409, r#"{"detail":{"code":"redeem_in_progress"}}"#, false),
        (409, r#"{"code":"unknown_credit_unavailable"}"#, false),
        (503, r#"{"code":"ticket_401"}"#, false),
    ];
    for (status, body, rejected) in cases {
        f.reply(status, body);
        let result =
            consume_reset_credit_with_request_id("a", "req", &identity(), Some("card")).await;
        assert_eq!(
            matches!(result, Err(ResetCreditConsumeError::Rejected(_))),
            rejected
        );
        assert!(result.is_err());
    }
    let state = TRANSPORT.lock().unwrap();
    assert_eq!(state.post_calls.len(), cases.len());
    assert_eq!(state.refresh_calls, 0);
    assert!(state
        .post_calls
        .iter()
        .all(|call| call.0["credit_id"] == "card"));
}

#[tokio::test]
async fn success_http_without_valid_outcome_is_not_redemption_success() {
    let f = Fixture::new().await;
    for reply in [r#"{}"#, r#"{"code":"unknown"}"#, "not-json"] {
        f.reply(200, reply);
        assert!(
            consume_reset_credit_with_request_id("a", "req", &identity(), Some("card"))
                .await
                .is_err()
        );
    }
    assert_eq!(TRANSPORT.lock().unwrap().post_calls.len(), 3);
}

#[tokio::test]
async fn malformed_target_or_initial_identity_mismatch_never_reaches_transport() {
    let _f = Fixture::new().await;
    assert!(
        consume_reset_credit_with_request_id("a", "req", &identity(), Some(" "))
            .await
            .is_err()
    );
    assert!(
        consume_reset_credit_with_request_id("a", "req", "wrong-identity", Some("card"))
            .await
            .is_err()
    );
    assert!(TRANSPORT.lock().unwrap().post_calls.is_empty());
}

#[tokio::test]
async fn get_401_refresh_retries_same_identity() {
    let _f = Fixture::new().await;
    {
        let mut state = TRANSPORT.lock().unwrap();
        state.get_responses.push_back(Err("HTTP 401".into()));
        state.get_responses.push_back(Ok(snapshot()));
    }
    fetch_account_reset_credits_for_identity("a", &identity())
        .await
        .unwrap();
    let state = TRANSPORT.lock().unwrap();
    assert_eq!(state.refresh_calls, 1);
    assert_eq!(state.get_calls, vec![identity(), identity()]);
}

#[tokio::test]
async fn get_401_refresh_identity_change_aborts_second_get() {
    let _f = Fixture::new().await;
    {
        let mut state = TRANSPORT.lock().unwrap();
        state.get_responses.push_back(Err("HTTP 401".into()));
        state.refreshed_account = Some(account("other-owner"));
    }
    assert!(fetch_account_reset_credits_for_identity("a", &identity())
        .await
        .unwrap_err()
        .contains("conflict"));
    assert_eq!(TRANSPORT.lock().unwrap().get_calls.len(), 1);
}

#[tokio::test]
async fn get_identity_mismatch_before_or_after_expired_token_refresh_never_calls_get() {
    let _f = Fixture::new().await;
    assert!(
        fetch_account_reset_credits_for_identity("a", "wrong-identity")
            .await
            .is_err()
    );
    super::STATE
        .lock()
        .unwrap()
        .accounts
        .get_mut("a")
        .unwrap()
        .tokens
        .access_token = "expired".into();
    TRANSPORT.lock().unwrap().refreshed_account = Some(account("other-owner"));
    assert!(fetch_account_reset_credits_for_identity("a", &identity())
        .await
        .is_err());
    assert!(TRANSPORT.lock().unwrap().get_calls.is_empty());
}

#[tokio::test]
async fn token_refresh_failure_does_not_trigger_a_second_post() {
    let f = Fixture::new().await;
    f.reply(401, "{}");
    TRANSPORT.lock().unwrap().refresh_error = Some("synthetic refresh failed".into());
    assert!(
        consume_reset_credit_with_request_id("a", "req", &identity(), Some("card"))
            .await
            .is_err()
    );
    assert_eq!(TRANSPORT.lock().unwrap().post_calls.len(), 1);
}
