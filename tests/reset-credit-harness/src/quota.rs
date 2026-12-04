use crate::models::codex::CodexResetCredit;
use reset_credit_policy::ResetCreditConsumeError;
use serde::{Deserialize, Serialize};
#[path = "../../../src-tauri/src/modules/codex_reset_credit_policy.rs"]
pub(crate) mod reset_credit_policy;
include!(concat!(env!("OUT_DIR"), "/quota_pure_helpers.rs"));

#[derive(Clone, Debug, Serialize)]
pub struct CodexResetCreditsSnapshot {
    pub available_count: Option<i64>,
    pub credits: Vec<CodexResetCredit>,
    pub next_expires_at: Option<i64>,
    #[serde(skip)]
    pub(crate) selection: Result<Vec<reset_credit_policy::ResetCreditCandidate>, ()>,
}
impl CodexResetCreditsSnapshot {
    pub fn from_raw(payload: serde_json::Value) -> Self {
        Self {
            available_count: payload.get("available_count").and_then(|v| v.as_i64()),
            credits: vec![],
            next_expires_at: None,
            selection: reset_credit_policy::parse_candidates(&payload),
        }
    }
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResetCreditConsumeOutcome {
    Reset,
    NothingToReset,
    NoCredit,
    AlreadyRedeemed,
}
impl ResetCreditConsumeOutcome {
    pub fn into_result(self) -> Result<(), String> {
        use super::codex_reset_automation::message;
        match self {
            Self::Reset | Self::AlreadyRedeemed => Ok(()),
            Self::NothingToReset => Err(message("nothingToReset")),
            Self::NoCredit => Err(message("noCredits")),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResetCreditReceipt {
    pub credit_id: Option<String>,
    pub windows_reset: Option<u32>,
}
#[derive(Clone, Debug)]
pub struct ResetCreditConsumeResponse {
    pub outcome: ResetCreditConsumeOutcome,
    pub receipt: Option<ResetCreditReceipt>,
}
pub async fn fetch_account_reset_credits_for_identity(
    id: &str,
    expected: &str,
) -> Result<CodexResetCreditsSnapshot, String> {
    let (entered, release) = {
        let mut s = super::STATE.lock().unwrap();
        s.fetch_calls.push((id.into(), expected.into()));
        (s.fetch_entered.clone(), s.fetch_release.clone())
    };
    if let Some(entered) = entered {
        entered.notify_one();
    }
    if let Some(release) = release {
        release.notified().await;
    }
    let mut s = super::STATE.lock().unwrap();
    if let Some(account) = s.after_fetch_account.take() {
        s.accounts.insert(id.into(), account);
    }
    s.snapshot
        .clone()
        .unwrap_or_else(|| Err("No mock snapshot configured".into()))
}
pub(crate) async fn consume_reset_credit_with_request_id(
    id: &str,
    request: &str,
    expected: &str,
    credit: Option<&str>,
) -> Result<ResetCreditConsumeResponse, ResetCreditConsumeError> {
    let body = reset_credit_policy::consume_body(request, credit)
        .map_err(|_| super::codex_reset_automation::message("selectionUnavailable"))?;
    let (entered, release) = {
        let mut s = super::STATE.lock().unwrap();
        // Real quota transport performs this identity check before POST as well.
        let account = s
            .accounts
            .get(id)
            .ok_or_else(|| "missing mock account".to_owned())?;
        if super::codex_reset_automation::account_identity(account) != expected {
            return Err(super::codex_reset_automation::message("conflict").into());
        }
        let dir = s
            .data_dir
            .clone()
            .ok_or_else(|| "missing fixture TempDir".to_owned())?;
        let db = dir.join("codex_reset_journal.sqlite");
        let conn =
            rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| e.to_string())?;
        let pending: Option<String> = conn
            .query_row(
                "SELECT pending FROM reset_accounts WHERE account_id=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        s.consume_calls.push(super::ConsumeCall {
            account_id: id.into(),
            request_id: request.into(),
            identity: expected.into(),
            credit_id: credit.map(str::to_owned),
            body,
            persisted_pending: pending.map(|v| serde_json::from_str(&v).unwrap()),
        });
        (s.consume_entered.clone(), s.consume_release.clone())
    };
    if let Some(entered) = entered {
        entered.notify_one();
    }
    if let Some(release) = release {
        release.notified().await;
    }
    super::STATE
        .lock()
        .unwrap()
        .outcomes
        .pop_front()
        .unwrap_or_else(|| {
            Err(ResetCreditConsumeError::Unconfirmed(
                "No mock outcome configured".into(),
            ))
        })
}
