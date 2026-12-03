//! Manual reset-card redemption and durable local usage history.
use super::{codex_account, codex_quota, config, logger};
#[cfg(test)]
use crate::models::codex::CodexQuota;
use codex_quota::{
    reset_credit_policy, CodexResetCreditsSnapshot, ResetCreditConsumeOutcome,
    ResetCreditConsumeResponse, ResetCreditReceipt,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::Emitter;

#[path = "codex_reset_journal_store.rs"]
mod journal;
#[path = "codex_reset_journal_legacy.rs"]
mod legacy;
#[path = "codex_reset_usage_history.rs"]
mod usage_history;
pub use usage_history::UsagePage;

pub(crate) const FILE: &str = "codex_reset_automation.json";
const EVENT: &str = "codex:reset-automation-updated";
static STORAGE: Mutex<()> = Mutex::new(());
static ACTIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Retained for read-only decoding of historical automatic attempt records.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub enabled: bool,
    pub expiry_enabled: bool,
    pub before_seconds: u64,
    pub quota_enabled: bool,
    pub remaining_percent: u8,
    pub prefer_usage_credits: bool,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            enabled: false,
            expiry_enabled: true,
            before_seconds: 3600,
            quota_enabled: true,
            remaining_percent: 5,
            prefer_usage_credits: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub account_id: String,
    pub at: i64,
    pub reason: String,
    pub status: String,
    pub detail: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pending {
    identity: String,
    request_id: String,
    // Pre-upgrade requests may have no confirmed card. Preserve them in the journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credit_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirmed_card: Option<ConfirmedCard>,
    reason: String,
    evidence: Option<String>,
    #[serde(default)]
    unconfirmed_reported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context: Option<AttemptContext>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct ConfirmedCard {
    expires_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AttemptContext {
    rule: Rule,
    before: ResetObservation,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResetObservation {
    available_count: Option<i64>,
    next_expires_at: Option<i64>,
    available_card_ids: Vec<String>,
    hourly: Option<WindowObservation>,
    weekly: Option<WindowObservation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct WindowObservation {
    remaining: i32,
    resets_at: Option<i64>,
}

#[cfg(test)]
impl ResetObservation {
    fn from_quota(quota: Option<&crate::models::codex::CodexQuota>, now: i64) -> Self {
        let window = |remaining, present, resets_at: Option<i64>| {
            (present != Some(false)
                && (present == Some(true) || resets_at.is_some())
                && resets_at.is_none_or(|at| at > now)
                && (0..=100).contains(&remaining))
            .then_some(WindowObservation {
                remaining,
                resets_at,
            })
        };
        Self {
            available_count: quota.and_then(|q| q.reset_credits_available),
            next_expires_at: None,
            available_card_ids: Vec::new(),
            hourly: quota.and_then(|q| {
                window(
                    q.hourly_percentage,
                    q.hourly_window_present,
                    q.hourly_reset_time,
                )
            }),
            weekly: quota.and_then(|q| {
                window(
                    q.weekly_percentage,
                    q.weekly_window_present,
                    q.weekly_reset_time,
                )
            }),
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Document {
    revision: u64,
    pending: HashMap<String, Pending>,
    records: Vec<Record>,
    // Only live redemption transactions populate this. Legacy records are not backfilled.
    #[serde(skip)]
    usage_updates: Vec<usage_history::UsageUpdate>,
}
pub(crate) fn message(key: &str) -> String {
    super::i18n::translate(
        &config::get_user_config().language,
        &format!("codex.resetAutomation.{key}"),
        &[],
    )
}
fn path() -> Result<PathBuf, String> {
    Ok(config::get_data_dir()?.join(FILE))
}

fn publish_update() {
    if let Some(app) = crate::get_app_handle() {
        let _ = app.emit(EVENT, ());
    }
}

fn update<T>(
    account_id: &str,
    edit: impl FnOnce(&mut Document) -> Result<T, String>,
) -> Result<T, String> {
    let path = path()?;
    let result = journal::update_account(&path, account_id, edit)?;
    journal::schedule(&path);
    publish_update();
    Ok(result)
}
pub(crate) struct Lease(String);
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            active.remove(&self.0);
        }
    }
}
pub(crate) fn acquire(id: &str) -> Result<Option<Lease>, String> {
    if !ACTIVE
        .lock()
        .map_err(|_| message("busy"))?
        .insert(id.into())
    {
        return Ok(None);
    }
    Ok(Some(Lease(id.into())))
}
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}
pub(crate) fn account_identity(account: &crate::models::codex::CodexAccount) -> String {
    serde_json::json!([account.user_id, account.account_id, account.organization_id]).to_string()
}
#[cfg(test)]
fn begin_redemption(
    d: &mut Document,
    id: &str,
    identity: &str,
    selected_credit_id: Option<&str>,
) -> Result<Pending, String> {
    begin_redemption_with_request(d, id, identity, selected_credit_id, None)
}

fn begin_redemption_with_request(
    d: &mut Document,
    id: &str,
    identity: &str,
    selected_credit_id: Option<&str>,
    request_id: Option<&str>,
) -> Result<Pending, String> {
    if let Some(pending) = d.pending.get(id) {
        if request_id.is_some_and(|requested| requested != pending.request_id) {
            return Err("RESET_CARD_PENDING_REDEMPTION".into());
        }
        // Do not overwrite another identity's unresolved transaction or attach a
        // freshly selected card to a request which may already have been sent.
        if pending.identity != identity {
            return Err(message("conflict"));
        }
        if pending
            .credit_id
            .as_deref()
            .is_some_and(|card| card.is_empty() || card.trim() != card)
        {
            return Err(message("selectionUnavailable"));
        }
        let pending = pending.clone();
        d.usage_updates.push(usage_history::UsageUpdate::new(
            id, &pending, "pending", None,
        ));
        return Ok(pending);
    }
    let credit_id = selected_credit_id
        .filter(|card| !card.is_empty() && card.trim() == *card)
        .ok_or_else(|| message("selectionUnavailable"))?;
    let request_id = request_id.map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
    let pending = manual_request(identity, request_id, Some(credit_id.into()));
    d.pending.insert(id.into(), pending.clone());
    d.usage_updates.push(usage_history::UsageUpdate::new(
        id, &pending, "pending", None,
    ));
    Ok(pending)
}

fn manual_request(identity: &str, request_id: String, credit_id: Option<String>) -> Pending {
    Pending {
        identity: identity.into(),
        request_id,
        credit_id,
        confirmed_card: None,
        reason: "manual".into(),
        evidence: None,
        unconfirmed_reported: false,
        context: None,
    }
}

fn finish_redemption(
    d: &mut Document,
    id: &str,
    pending: &Pending,
    result: Result<ResetCreditConsumeOutcome, String>,
    receipt: Option<ResetCreditReceipt>,
) -> Result<(), String> {
    let _current = d
        .pending
        .get(id)
        .filter(|current| {
            current.request_id == pending.request_id
                && current.identity == pending.identity
                && current.credit_id == pending.credit_id
        })
        .ok_or_else(|| message("conflict"))?;
    // A known no-op closes this attempt without marking the card used. An
    // ambiguous response or transport failure keeps the same idempotency key.
    let outcome = result.as_ref().map_or("unconfirmed", |outcome| {
        if receipt_mismatch(receipt.as_ref(), pending.credit_id.as_deref()) {
            "receipt_mismatch"
        } else {
            redemption_status(*outcome)
        }
    });
    let mut usage =
        usage_history::UsageUpdate::new(id, pending, outcome, result.as_ref().err().cloned());
    usage.receipt = receipt;
    d.usage_updates.push(usage);
    if result.is_ok() {
        d.pending.remove(id);
    }
    Ok(())
}
fn redemption_status(outcome: ResetCreditConsumeOutcome) -> &'static str {
    match outcome {
        ResetCreditConsumeOutcome::Reset => "reset",
        ResetCreditConsumeOutcome::AlreadyRedeemed => "already_redeemed",
        ResetCreditConsumeOutcome::NothingToReset => "nothing_to_reset",
        ResetCreditConsumeOutcome::NoCredit => "no_credit",
    }
}

#[derive(Serialize)]
pub struct ResetCreditConfirmation {
    snapshot: Option<CodexResetCreditsSnapshot>,
    credit_ids: Vec<String>,
    retry: bool,
    confirmed_card: Option<ConfirmedCard>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ManualRedemptionOutcome {
    Redeemed,
    CreditUnavailable,
    SelectionChanged,
    ReceiptMismatch,
}

fn read_pending(id: &str) -> Result<(String, Option<Pending>), String> {
    let account = codex_account::load_account(id).ok_or_else(|| message("accountMissing"))?;
    let identity = account_identity(&account);
    let pending = journal::read(&path()?, Some(id), false)?.pending.remove(id);
    Ok((identity, pending))
}

fn pending_credit<'a>(pending: &'a Pending, identity: &str) -> Result<&'a str, String> {
    if pending.identity != identity {
        return Err(message("conflict"));
    }
    let credit_id = pending
        .credit_id
        .as_deref()
        .ok_or_else(|| message("legacyPending"))?;
    if credit_id.is_empty() || credit_id.trim() != credit_id {
        return Err(message("selectionUnavailable"));
    }
    Ok(credit_id)
}

pub async fn confirmation(id: &str) -> Result<ResetCreditConfirmation, String> {
    let account_id = id.to_owned();
    let (identity, pending) = blocking(move || read_pending(&account_id)).await?;
    if let Some(pending) = pending {
        let credit_id = pending_credit(&pending, &identity)?;
        return Ok(ResetCreditConfirmation {
            snapshot: None,
            credit_ids: vec![credit_id.to_owned()],
            retry: true,
            confirmed_card: pending.confirmed_card,
        });
    }
    let snapshot = codex_quota::fetch_account_reset_credits_for_identity(id, &identity).await?;
    let candidates = snapshot
        .selection
        .as_ref()
        .map_err(|_| message("selectionUnavailable"))?;
    let credit_ids =
        reset_credit_policy::ordered_credit_ids(candidates, chrono::Utc::now().timestamp());
    if credit_ids.is_empty() && snapshot.available_count.is_some_and(|count| count > 0) {
        return Err(message("selectionUnavailable"));
    }
    Ok(ResetCreditConfirmation {
        snapshot: Some(snapshot),
        credit_ids,
        retry: false,
        confirmed_card: None,
    })
}

async fn prepare_redemption(
    id: &str,
    selected_credit_id: Option<&str>,
    requested: Option<(&str, &str)>,
) -> Result<Result<Pending, ManualRedemptionOutcome>, String> {
    let account_id = id.to_owned();
    let (identity, pending) = blocking(move || read_pending(&account_id)).await?;
    if requested.is_some_and(|(_, expected)| expected != identity) {
        return Err(message("conflict"));
    }
    let (credit_id, confirmed_card) = if let Some(pending) = &pending {
        if requested.is_some_and(|(request_id, _)| request_id != pending.request_id) {
            return Err("RESET_CARD_PENDING_REDEMPTION".into());
        }
        let credit = pending_credit(pending, &identity)?;
        if selected_credit_id.is_some_and(|selected| selected != credit) {
            return Ok(Err(ManualRedemptionOutcome::SelectionChanged));
        }
        (credit.to_owned(), None)
    } else {
        let snapshot = codex_quota::fetch_account_reset_credits_for_identity(id, &identity).await?;
        let candidates = snapshot
            .selection
            .as_ref()
            .map_err(|_| message("selectionUnavailable"))?;
        let now = chrono::Utc::now().timestamp();
        let automatic = selected_credit_id
            .is_none()
            .then(|| {
                reset_credit_policy::ordered_credit_ids(candidates, now)
                    .into_iter()
                    .next()
            })
            .flatten();
        let selection = selected_credit_id.or(automatic.as_deref());
        let Some(card) = reset_credit_policy::live_candidates(candidates, now)
            .find(|card| Some(card.id.as_str()) == selection)
        else {
            if selection.is_none() && snapshot.available_count.is_some_and(|count| count > 0) {
                return Err(message("selectionUnavailable"));
            }
            return Ok(Err(ManualRedemptionOutcome::CreditUnavailable));
        };
        (
            card.id.clone(),
            Some(ConfirmedCard {
                expires_at: card.expires_at,
            }),
        )
    };

    let account_id = id.to_owned();
    let request_id = requested.map(|(request_id, _)| request_id.to_owned());
    blocking(move || {
        let account =
            codex_account::load_account(&account_id).ok_or_else(|| message("accountMissing"))?;
        if account_identity(&account) != identity {
            return Err(message("conflict"));
        }
        update(&account_id, |d| {
            let current = d.pending.get(&account_id);
            if let Some(previous) = &pending {
                if !current.is_some_and(|current| current.request_id == previous.request_id) {
                    return Ok(Err(ManualRedemptionOutcome::SelectionChanged));
                }
            }
            if let Some(current) = current {
                if pending_credit(current, &identity)? != credit_id {
                    return Ok(Err(ManualRedemptionOutcome::SelectionChanged));
                }
            }
            let is_new = current.is_none();
            let mut pending = begin_redemption_with_request(
                d,
                &account_id,
                &identity,
                Some(&credit_id),
                request_id.as_deref(),
            )?;
            if is_new {
                pending.confirmed_card = confirmed_card;
                d.pending.insert(account_id.clone(), pending.clone());
            }
            Ok(Ok(pending))
        })
    })
    .await
}

async fn redeem_pending(id: &str, pending: Pending) -> Result<ResetCreditConsumeResponse, String> {
    let result = tokio::time::timeout(
        Duration::from_secs(60),
        codex_quota::consume_reset_credit_with_request_id(
            id,
            &pending.request_id,
            &pending.identity,
            pending.credit_id.as_deref(),
        ),
    )
    .await
    .unwrap_or_else(|_| Err(message("timeout")));
    let id = id.to_owned();
    let receipt = result
        .as_ref()
        .ok()
        .and_then(|response| response.receipt.clone());
    let saved_result = result
        .as_ref()
        .map(|response| response.outcome)
        .map_err(Clone::clone);
    blocking(move || {
        update(&id, |d| {
            finish_redemption(d, &id, &pending, saved_result, receipt)
        })
    })
    .await?;
    result
}

pub async fn consume_manual(id: &str, credit_id: &str) -> Result<ManualRedemptionOutcome, String> {
    if credit_id.is_empty() || credit_id.trim() != credit_id {
        return Err(message("selectionUnavailable"));
    }
    let _lease = acquire(id)?.ok_or_else(|| message("busy"))?;
    let pending = match tokio::time::timeout(
        Duration::from_secs(60),
        prepare_redemption(id, Some(credit_id), None),
    )
    .await
    .map_err(|_| message("timeout"))??
    {
        Ok(pending) => pending,
        Err(outcome) => return Ok(outcome),
    };
    let result = redeem_pending(id, pending).await?;
    match result.outcome {
        ResetCreditConsumeOutcome::NoCredit => Ok(ManualRedemptionOutcome::CreditUnavailable),
        _ if receipt_mismatch(result.receipt.as_ref(), Some(credit_id)) => {
            Ok(ManualRedemptionOutcome::ReceiptMismatch)
        }
        outcome => outcome
            .into_result()
            .map(|()| ManualRedemptionOutcome::Redeemed),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RedemptionReceipt {
    pub redemption_id: String,
    pub status: String,
    pub receipt: Option<ResetCreditReceipt>,
}

pub(crate) async fn consume_requested(
    id: &str,
    redemption_id: uuid::Uuid,
) -> Result<RedemptionReceipt, String> {
    let _lease = acquire(id)?.ok_or("RESET_CARD_BUSY")?;
    let account_id = id.to_owned();
    let redemption_id = redemption_id.to_string();
    let request_id = redemption_id.clone();
    let (identity, completed) = blocking(move || {
        let account =
            codex_account::load_account_checked(&account_id)?.ok_or("account_not_found")?;
        if account.is_api_key_auth() {
            return Err("RESET_CARD_UNSUPPORTED_ACCOUNT".into());
        }
        let identity = account_identity(&account);
        let completed =
            journal::completed_redemption(&path()?, &account_id, &identity, &request_id)?;
        Ok((identity, completed))
    })
    .await?;
    if let Some(completed) = completed {
        return Ok(completed);
    }
    let pending = match tokio::time::timeout(
        Duration::from_secs(60),
        prepare_redemption(id, None, Some((&redemption_id, &identity))),
    )
    .await
    .map_err(|_| message("timeout"))??
    {
        Ok(pending) => pending,
        Err(ManualRedemptionOutcome::CreditUnavailable) => {
            let account_id = id.to_owned();
            let request = manual_request(&identity, redemption_id.clone(), None);
            blocking(move || {
                update(&account_id, |d| {
                    if d.pending.contains_key(&account_id) {
                        return Err("RESET_CARD_PENDING_REDEMPTION".into());
                    }
                    d.usage_updates.push(usage_history::UsageUpdate::new(
                        &account_id,
                        &request,
                        "no_credit",
                        None,
                    ));
                    Ok(())
                })
            })
            .await?;
            return Ok(RedemptionReceipt {
                redemption_id,
                status: "no_credit".into(),
                receipt: None,
            });
        }
        Err(_) => return Err("RESET_CARD_PENDING_REDEMPTION".into()),
    };
    let credit_id = pending.credit_id.clone();
    let result = redeem_pending(id, pending)
        .await
        .map_err(|_| "RESET_CARD_UNCONFIRMED")?;
    Ok(RedemptionReceipt {
        redemption_id,
        status: if receipt_mismatch(result.receipt.as_ref(), credit_id.as_deref()) {
            "receipt_mismatch"
        } else {
            redemption_status(result.outcome)
        }
        .into(),
        receipt: result.receipt,
    })
}

fn receipt_mismatch(receipt: Option<&ResetCreditReceipt>, expected: Option<&str>) -> bool {
    expected.is_some_and(|expected| {
        receipt
            .and_then(|receipt| receipt.credit_id.as_deref())
            .is_some_and(|actual| actual != expected)
    })
}
pub fn usage_history(id: &str, cursor: Option<i64>) -> Result<UsagePage, String> {
    let account = codex_account::load_account(id).ok_or_else(|| message("accountMissing"))?;
    journal::usage_history(&path()?, id, &account_identity(&account), cursor)
}
fn schedule_migration_at(path: &Path) -> Result<bool, String> {
    if path.try_exists().map_err(|error| error.to_string())? {
        journal::schedule(path);
        Ok(true)
    } else {
        Ok(false)
    }
}
pub(crate) fn schedule_migration() {
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        if let Err(error) = blocking(|| {
            schedule_migration_at(&path()?)?;
            Ok(())
        })
        .await
        {
            logger::log_warn(&format!("[Codex Reset Migration] {error}"));
        }
    });
}
#[cfg(test)]
fn record(d: &mut Document, id: &str, reason: &str, status: &str, detail: Option<String>) {
    d.records.insert(
        0,
        Record {
            id: uuid::Uuid::new_v4().to_string(),
            account_id: id.into(),
            at: chrono::Utc::now().timestamp(),
            reason: reason.into(),
            status: status.into(),
            detail,
        },
    );
    journal::retain_activity_records(&mut d.records);
}

#[cfg(test)]
#[path = "codex_reset_selection_tests.rs"]
mod selection_tests;
#[cfg(test)]
#[path = "codex_reset_automation_tests.rs"]
mod tests;
