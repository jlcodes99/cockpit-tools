use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tauri::Emitter;
use tokio::sync::Mutex as AsyncMutex;

use crate::models::codex::{CodexAccount, CodexAccountSummary};
use crate::modules::{codex_account, codex_oauth, codex_quota, config, logger, tray_layout};

const HOUR: i64 = 3600;
const INDEX_INTERVAL: i64 = 30;
const REQUEST_SPACING: Duration = Duration::from_secs(3);

static ACCOUNT_GATES: LazyLock<Mutex<HashMap<String, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn account_gate(id: &str) -> Arc<AsyncMutex<()>> {
    let mut gates = ACCOUNT_GATES
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(gate) = gates.get(id).and_then(Weak::upgrade) {
        return gate;
    }
    gates.retain(|_, gate| gate.strong_count() > 0);
    let gate = Arc::new(AsyncMutex::new(()));
    gates.insert(id.to_owned(), Arc::downgrade(&gate));
    gate
}

fn phase(id: &str, expiry: Option<&str>) -> i64 {
    expiry
        .and_then(codex_quota::parse_subscription_timestamp)
        .unwrap_or_else(|| {
            let hash = Sha256::digest(id.as_bytes());
            i64::from(u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]))
        })
        .rem_euclid(HOUR)
}

fn next_slot(phase: i64, from: i64, last_hour: Option<i64>) -> i64 {
    let hour = from.div_euclid(HOUR);
    let slot_hour = hour + i64::from(phase < from.rem_euclid(HOUR));
    slot_hour.max(last_hour.map_or(slot_hour, |hour| hour + 1)) * HOUR + phase
}

#[cfg(test)]
mod freeze_tests {
    use super::supports_subscription_query;
    use crate::models::codex::{CodexAccount, CodexTokens};

    #[test]
    fn frozen_account_skips_subscription_query_and_recovers_on_unfreeze() {
        let mut active = CodexAccount::new(
            "fixture-active".into(),
            "active@example.invalid".into(),
            CodexTokens {
                id_token: "fixture-id".into(),
                access_token: "fixture-access".into(),
                refresh_token: Some("fixture-refresh".into()),
            },
        );
        let mut frozen = active.clone();
        frozen.id = "fixture-frozen".into();
        frozen.email = "frozen@example.invalid".into();
        frozen.frozen = true;

        assert!(supports_subscription_query(&active));
        assert!(!supports_subscription_query(&frozen));

        let mixed = [&frozen, &active];
        let eligible: Vec<_> = mixed
            .into_iter()
            .filter(|account| supports_subscription_query(account))
            .map(|account| account.id.as_str())
            .collect();
        assert_eq!(eligible, vec!["fixture-active"]);

        frozen.frozen = false;
        assert!(supports_subscription_query(&frozen));
        active.frozen = true;
        assert!(!supports_subscription_query(&active));
    }
}

// Read the existing lightweight index. Account listing owns repair and migration;
// scheduling only reads the committed index and never scans account details.
fn read_index() -> Result<Vec<CodexAccountSummary>, String> {
    Ok(codex_account::read_saved_account_index()?
        .map(|index| index.accounts)
        .unwrap_or_default())
}

fn supports_subscription_query(account: &CodexAccount) -> bool {
    !account.frozen
        && !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.is_web_session_auth()
        && !codex_account::is_chatgpt_plan_account(account)
        && !codex_account::is_pending_oauth_account(account)
        && !codex_account::is_account_background_auth_blocked(account)
}

fn automatic_refresh_allowed(
    config: &config::UserConfig,
    platform_enabled: impl FnOnce() -> bool,
) -> bool {
    // Skip the platform layout file read entirely while the switch is off.
    config.codex_subscription_refresh_enabled && platform_enabled()
}

fn subscription_refresh_enabled() -> bool {
    automatic_refresh_allowed(&config::get_user_config(), || {
        tray_layout::is_platform_enabled("codex")
    })
}

async fn refresh_due_account(id: &str, scheduled_at: i64) -> Result<Option<i64>, String> {
    // A manual refresh already in progress serves this slot. Don't queue behind it.
    let Ok(_gate) = account_gate(id).try_lock_owned() else {
        return Ok(None);
    };
    let account_id = id.to_owned();
    let Some(mut account) = tokio::task::spawn_blocking(move || {
        if !subscription_refresh_enabled() {
            return None;
        }
        codex_account::load_account(&account_id)
    })
    .await
    .map_err(|error| error.to_string())?
    else {
        return Ok(None);
    };
    if !supports_subscription_query(&account)
        || account
            .subscription_query_last_attempt_at
            .is_some_and(|attempt| {
                attempt >= scheduled_at
                    || (attempt.div_euclid(HOUR) == scheduled_at.div_euclid(HOUR)
                        && account
                            .subscription_query_last_success_at
                            .is_some_and(|success| {
                                success >= attempt
                                    && account.subscription_query_last_error.is_none()
                            }))
            })
    {
        return Ok(None);
    }
    // A usable access token is enough. Renew an expired one through the
    // ownership-aware path, off the runtime threads that serve the UI.
    if codex_oauth::is_token_expired(&account.tokens.access_token) {
        let id = id.to_owned();
        let runtime = tokio::runtime::Handle::current();
        account = tokio::task::spawn_blocking(move || {
            runtime.block_on(codex_account::prepare_account_for_quota_query(&id))
        })
        .await
        .map_err(|error| error.to_string())??;
        if !supports_subscription_query(&account) {
            return Ok(None);
        }
    }
    let account = codex_quota::query_and_save_subscription(account).await?;
    Ok(Some(phase(
        id,
        account.subscription_active_until.as_deref(),
    )))
}

pub(crate) async fn run() {
    let mut reload_at = chrono::Utc::now().timestamp() + 1;
    let mut next_request = tokio::time::Instant::now();
    let mut last_hours = HashMap::new();
    let mut schedule: BinaryHeap<Reverse<(i64, String)>> = BinaryHeap::new();

    loop {
        let now = chrono::Utc::now().timestamp();
        if now >= reload_at {
            // After a long suspension, skip missed slots instead of starting a batch.
            if now - reload_at >= HOUR {
                schedule.clear();
            }
            reload_at = now + INDEX_INTERVAL;
            last_hours.retain(|_, hour| *hour >= now.div_euclid(HOUR) - 1);
            match tokio::task::spawn_blocking(|| {
                subscription_refresh_enabled().then(read_index).transpose()
            })
            .await
            {
                Ok(Ok(None)) => schedule.clear(),
                Ok(Ok(Some(accounts))) => {
                    let pending: HashMap<_, _> = schedule
                        .drain()
                        .map(|Reverse((due, id))| (id, due))
                        .collect();
                    schedule = accounts
                        .into_iter()
                        .map(|account| {
                            let phase =
                                phase(&account.id, account.subscription_active_until.as_deref());
                            // Keep an unchanged slot even if a collision delayed it across an hour.
                            let due = pending
                                .get(&account.id)
                                .copied()
                                .filter(|due| due.rem_euclid(HOUR) == phase)
                                .unwrap_or_else(|| {
                                    next_slot(phase, now, last_hours.get(&account.id).copied())
                                });
                            Reverse((due, account.id))
                        })
                        .collect();
                }
                Ok(Err(error)) => {
                    logger::log_warn(&format!("[Codex Subscription] Account index: {error}"))
                }
                Err(error) => {
                    logger::log_warn(&format!("[Codex Subscription] Account index task: {error}"))
                }
            }
            continue;
        }
        if let Some(Reverse((due, _))) = schedule.peek() {
            if *due <= now && next_request <= tokio::time::Instant::now() {
                let Some(Reverse((due, id))) = schedule.pop() else {
                    continue;
                };
                let hour = now.div_euclid(HOUR);
                if last_hours.insert(id.clone(), hour) == Some(hour) {
                    continue;
                }
                let result = refresh_due_account(&id, due).await;
                let next_phase = result
                    .as_ref()
                    .ok()
                    .copied()
                    .flatten()
                    .unwrap_or_else(|| due.rem_euclid(HOUR));
                schedule.push(Reverse(((hour + 1) * HOUR + next_phase, id.clone())));
                if !matches!(result, Ok(None)) {
                    next_request = tokio::time::Instant::now() + REQUEST_SPACING;
                }
                if let Err(error) = result {
                    logger::log_warn(&format!("[Codex Subscription] {id}: {error}"));
                }
                continue;
            }
        }
        let next_slot_at = schedule.peek().map_or(reload_at, |Reverse((due, _))| *due);
        let now_utc = chrono::Utc::now();
        let now = tokio::time::Instant::now();
        let until = |timestamp: i64| {
            let millis = (timestamp * 1000_i64 - now_utc.timestamp_millis()).max(0);
            now + Duration::from_millis(millis as u64)
        };
        tokio::time::sleep_until(until(next_slot_at).max(next_request).min(until(reload_at))).await;
    }
}

pub(crate) fn publish(original: &CodexAccount, account: &CodexAccount) {
    let Some(app) = crate::get_app_handle() else {
        return;
    };
    let payload = serde_json::json!({
        "id": account.id,
        "previous_account_id": original.account_id,
        "account_id": account.account_id,
        "organization_id": account.organization_id,
        "token_generation": account.token_generation,
        "plan_type": account.plan_type,
        "usage_updated_at": account.usage_updated_at,
        "subscription_active_until": account.subscription_active_until,
        "subscription_query_last_attempt_at": account.subscription_query_last_attempt_at,
        "subscription_query_last_success_at": account.subscription_query_last_success_at,
        "subscription_query_last_error": account.subscription_query_last_error,
    });
    if let Err(error) = app.emit("codex:subscription-updated", payload) {
        logger::log_warn(&format!("[Codex Subscription] Update event: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::automatic_refresh_allowed;
    use crate::modules::config::UserConfig;

    #[test]
    fn automatic_refresh_requires_config_and_platform() {
        let mut config = UserConfig::default();
        assert!(automatic_refresh_allowed(&config, || true));
        assert!(!automatic_refresh_allowed(&config, || false));

        config.codex_subscription_refresh_enabled = false;
        assert!(!automatic_refresh_allowed(&config, || true));
        assert!(!automatic_refresh_allowed(&config, || false));
    }

    #[test]
    fn disabled_config_skips_platform_check() {
        let mut config = UserConfig::default();
        config.codex_subscription_refresh_enabled = false;
        assert!(!automatic_refresh_allowed(&config, || {
            panic!("platform layout must not be read while the switch is off")
        }));
    }

    #[test]
    fn auth_blocked_account_skips_subscription_query_and_recovers_after_reauth() {
        use super::supports_subscription_query;
        use crate::models::codex::{CodexAccount, CodexQuotaErrorInfo, CodexTokens};

        let make = |id: &str| {
            CodexAccount::new(
                id.into(),
                format!("{id}@example.invalid"),
                CodexTokens {
                    id_token: "fixture-id".into(),
                    access_token: "fixture-access".into(),
                    refresh_token: Some("fixture-refresh".into()),
                },
            )
        };

        let healthy = make("healthy");
        let mut reauth = make("reauth");
        reauth.requires_reauth = true;
        reauth.reauth_reason = Some("Token 刷新失败: error_code=invalid_grant".into());

        let mut deactivated = make("deactivated");
        deactivated.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("account_deactivated".into()),
            message: "API 返回错误 403 Forbidden [error_code:account_deactivated]".into(),
            timestamp: 1,
        });

        assert!(supports_subscription_query(&healthy));
        assert!(!supports_subscription_query(&reauth));
        assert!(!supports_subscription_query(&deactivated));

        // Simulate re-login clearing reauth flags and old terminal error.
        reauth.requires_reauth = false;
        reauth.reauth_reason = None;
        deactivated.quota_error = None;
        assert!(supports_subscription_query(&reauth));
        assert!(supports_subscription_query(&deactivated));
    }
}
