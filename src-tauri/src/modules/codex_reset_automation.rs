//! Manual reset-card redemption and durable local usage history.
use super::{codex_account, codex_quota, config, logger};
#[cfg(test)]
use crate::models::codex::CodexQuota;
use codex_quota::{ResetCreditConsumeError, ResetCreditConsumeOutcome, ResetCreditReceipt};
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
    // Missing only for pre-upgrade pending requests, whose original POST shape
    // must be replayed unchanged. New requests always save an explicit card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credit_id: Option<String>,
    reason: String,
    evidence: Option<String>,
    #[serde(default)]
    unconfirmed_reported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    context: Option<AttemptContext>,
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
    fn from_quota(quota: Option<&CodexQuota>, now: i64) -> Self {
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
fn begin_redemption(
    d: &mut Document,
    id: &str,
    identity: &str,
    selected_credit_id: Option<&str>,
) -> Result<Pending, String> {
    if let Some(pending) = d
        .pending
        .get(id)
        .filter(|pending| pending.identity == identity)
    {
        // Reuse the saved request_id and credit_id (and keep its original
        // reason/context so legacy unconfirmed attempts retain their source
        // once resolved, e.g. AlreadyRedeemed). Never downgrade a corrupt
        // targeted pending into an untargeted request.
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
    let pending = Pending {
        identity: identity.into(),
        request_id: uuid::Uuid::new_v4().to_string(),
        credit_id: Some(credit_id.into()),
        reason: "manual".into(),
        evidence: None,
        unconfirmed_reported: false,
        context: None,
    };
    d.pending.insert(id.into(), pending.clone());
    d.usage_updates.push(usage_history::UsageUpdate::new(
        id, &pending, "pending", None,
    ));
    Ok(pending)
}
fn finish_redemption(
    d: &mut Document,
    id: &str,
    pending: &Pending,
    result: Result<ResetCreditConsumeOutcome, ResetCreditConsumeError>,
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
    // A known no-op or definitive server rejection closes this attempt without
    // marking the card used, so the next manual click refreshes and selects a
    // live card instead of deadlocking. Ambiguous responses or transport
    // failures keep the exact same idempotency key and card target.
    let (outcome, settle, detail) = match &result {
        Ok(ResetCreditConsumeOutcome::Reset) => ("reset", true, None),
        Ok(ResetCreditConsumeOutcome::AlreadyRedeemed) => ("already_redeemed", true, None),
        Ok(ResetCreditConsumeOutcome::NothingToReset) => ("nothing_to_reset", true, None),
        Ok(ResetCreditConsumeOutcome::NoCredit) => ("no_credit", true, None),
        Err(error) if error.is_definitive_rejection() => {
            ("rejected", true, Some(error.as_message().to_owned()))
        }
        Err(error) => ("unconfirmed", false, Some(error.as_message().to_owned())),
    };
    let mut usage = usage_history::UsageUpdate::new(id, pending, outcome, detail);
    usage.receipt = receipt;
    d.usage_updates.push(usage);
    if settle {
        d.pending.remove(id);
    }
    Ok(())
}
async fn prepare_redemption(id: &str) -> Result<Pending, String> {
    let account_id = id.to_string();
    let (identity, pending) = blocking(move || {
        let account =
            codex_account::load_account(&account_id).ok_or_else(|| message("accountMissing"))?;
        let identity = account_identity(&account);
        // Read saved work first. Retrying an unconfirmed attempt for the same
        // identity must not depend on a still-visible card or a working list
        // endpoint, including legacy untargeted pending requests. A stale
        // pending row from a different identity is not reused and must not
        // permanently block the current identity.
        let document = journal::read(&path()?, Some(&account_id), false)?;
        let has_matching_pending = document
            .pending
            .get(&account_id)
            .is_some_and(|pending| pending.identity == identity);
        let pending = if has_matching_pending {
            Some(update(&account_id, |d| {
                begin_redemption(d, &account_id, &identity, None)
            })?)
        } else {
            None
        };
        Ok((identity, pending))
    })
    .await?;
    if let Some(pending) = pending {
        return Ok(pending);
    }

    let snapshot = codex_quota::fetch_account_reset_credits_for_identity(id, &identity).await?;
    let selected_credit_id =
        codex_quota::select_reset_credit(&snapshot, chrono::Utc::now().timestamp())?;
    let account_id = id.to_string();
    blocking(move || {
        // The account may have changed while awaiting the list response. Check
        // again immediately before the short, synchronous journal transaction.
        let account =
            codex_account::load_account(&account_id).ok_or_else(|| message("accountMissing"))?;
        if account_identity(&account) != identity {
            return Err(message("conflict"));
        }
        update(&account_id, |d| {
            // Return the actual durable pair if another process got here first
            // for this same identity.
            begin_redemption(d, &account_id, &identity, Some(&selected_credit_id))
        })
    })
    .await
}
async fn redeem(id: &str) -> Result<(), String> {
    let pending = tokio::time::timeout(Duration::from_secs(60), prepare_redemption(id))
        .await
        .map_err(|_| message("timeout"))??;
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
    .unwrap_or_else(|_| Err(ResetCreditConsumeError::Ambiguous(message("timeout"))));
    let id = id.to_string();
    let receipt = result
        .as_ref()
        .ok()
        .and_then(|response| response.receipt.clone());
    let result = result.map(|response| response.outcome);
    let saved_result = result.clone();
    blocking(move || {
        update(&id, |d| {
            finish_redemption(d, &id, &pending, saved_result, receipt)
        })
    })
    .await?;
    result
        .map_err(ResetCreditConsumeError::into_message)
        .and_then(ResetCreditConsumeOutcome::into_result)
}
pub async fn consume_manual(id: &str) -> Result<(), String> {
    let _lease = acquire(id)?.ok_or_else(|| message("busy"))?;
    redeem(id).await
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
#[path = "codex_reset_selection_tests.rs"]
mod selection_tests;
#[cfg(test)]
#[path = "codex_reset_automation_tests.rs"]
mod tests;
