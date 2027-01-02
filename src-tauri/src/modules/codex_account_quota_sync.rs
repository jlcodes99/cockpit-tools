// Quota writes merge only the fields owned by this request, under the account
// transaction lock. A reauthorization, workspace change or deletion invalidates it.
static QUOTA_QUERY_COMMITS: std::sync::LazyLock<Mutex<HashMap<String, Instant>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

// A usage response often contains only the number of cards. Keep the most
// recent expiry evidence across those polls, scoped like manual redemption.
#[derive(Clone, PartialEq, Eq)]
struct ResetCreditScope {
    identity: String,
    created_at: i64,
    count: i64,
}

impl ResetCreditScope {
    fn for_account(account: &CodexAccount) -> Option<Self> {
        let count = account.quota.as_ref()?.reset_credits_available?;
        (count > 0 && !account.is_api_key_auth()).then(|| Self {
            identity: crate::modules::codex_reset_automation::account_identity(account),
            created_at: account.created_at,
            count,
        })
    }
}

struct ResetCreditObservation {
    scope: ResetCreditScope,
    available: Option<switch_order::CreditAvailability>,
    started: Instant,
    refresh_at: Option<Instant>, // None while queued or in flight.
}

static RESET_CREDIT_OBSERVATIONS: std::sync::LazyLock<Mutex<HashMap<String, ResetCreditObservation>>> =
    std::sync::LazyLock::new(Default::default);

fn cached_reset_credit_availability(account: &CodexAccount) -> Option<switch_order::CreditAvailability> {
    let scope = ResetCreditScope::for_account(account)?;
    let cache = RESET_CREDIT_OBSERVATIONS.lock().ok()?;
    let entry = cache.get(&account.id)?;
    (entry.scope == scope).then_some(entry.available).flatten()
}

fn reset_credit_order_enabled(account_id: &str, cfg: &crate::modules::config::UserConfig) -> bool {
    cfg.codex_auto_switch_enabled
        && cfg.codex_auto_switch_order.rules.contains(&crate::modules::config::CodexSwitchCriterion::ResetCredit)
        && (normalize_auto_switch_account_scope_mode(&cfg.codex_auto_switch_account_scope_mode)
            != CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED
            || cfg.codex_auto_switch_selected_account_ids.iter().any(|id| id.trim() == account_id))
}

// Match the account card's expiry cache and failed-read backoff. A missing
// detail never changes the quota, its observation timestamp or its error.
const CREDIT_REFRESH: Duration = Duration::from_secs(5 * 3600);
const CREDIT_RETRY: Duration = Duration::from_secs(10 * 60);

pub(crate) fn begin_reset_credit_details(account: &CodexAccount) -> Option<Instant> {
    let scope = ResetCreditScope::for_account(account)?;
    let mut cache = RESET_CREDIT_OBSERVATIONS.lock().ok()?;
    let started = Instant::now();
    let available = cache.get(&account.id).filter(|entry| entry.scope == scope).and_then(|entry| entry.available);
    cache.insert(account.id.clone(), ResetCreditObservation {
        scope, available, started, refresh_at: Some(started + CREDIT_RETRY),
    });
    Some(started)
}

pub(crate) fn remember_reset_credit_details(
    account: &CodexAccount,
    snapshot: &crate::modules::codex_quota::CodexResetCreditsSnapshot,
    started: Instant,
) {
    let Some(scope) = ResetCreditScope::for_account(account) else { return };
    let available = switch_order::CreditAvailability::from_details(
        snapshot.available_count, &snapshot.credits, snapshot.next_expires_at,
    );
    let Ok(mut cache) = RESET_CREDIT_OBSERVATIONS.lock() else { return };
    // Only complete the original registration. A zero count, changed owner
    // or subsequent detail request retires the old response permanently.
    let Some(entry) = cache.get_mut(&account.id)
        .filter(|entry| entry.scope == scope && entry.started == started)
    else { return };
    let delay = available.map_or(CREDIT_RETRY, |value| value.refresh_after(chrono::Utc::now().timestamp()));
    entry.available = available.or(entry.available);
    entry.refresh_at = Some(Instant::now() + delay);
}

// One bounded worker, never a task per account. Queue identifiers only and
// re-read account ownership before issuing the GET off the quota transaction.
static RESET_CREDIT_QUERIES: std::sync::LazyLock<tokio::sync::mpsc::Sender<(String, Instant)>> =
    std::sync::LazyLock::new(|| {
        let (sender, mut receiver) = tokio::sync::mpsc::channel::<(String, Instant)>(128);
        tauri::async_runtime::spawn(async move {
            while let Some((id, started)) = receiver.recv().await {
                if refresh_reset_credit_details(&id, started).await {
                    continue;
                }
                if let Ok(mut cache) = RESET_CREDIT_OBSERVATIONS.lock() {
                    if let Some(entry) = cache.get_mut(&id).filter(|entry| entry.started == started) {
                        entry.refresh_at = Some(Instant::now() + CREDIT_RETRY);
                    }
                }
            }
        });
        sender
    });

async fn refresh_reset_credit_details(id: &str, started: Instant) -> bool {
    if !reset_credit_order_enabled(id, &crate::modules::config::get_user_config()) {
        return false;
    }
    let lookup = id.to_string();
    let account = match tokio::task::spawn_blocking(move || load_account_checked(&lookup)).await {
        Ok(Ok(Some(account))) => account,
        Ok(Ok(None)) => return false,
        _ => {
            logger::log_warn("[Codex AutoSwitch] reset credit account read failed");
            return false;
        }
    };
    let scope = ResetCreditScope::for_account(&account);
    let current = RESET_CREDIT_OBSERVATIONS.lock().is_ok_and(|cache| {
        cache.get(id).is_some_and(|entry| entry.started == started && scope.as_ref() == Some(&entry.scope))
    });
    if !current {
        return false;
    }
    let request = crate::modules::codex_quota::fetch_reset_credits(&account);
    match tokio::time::timeout(Duration::from_secs(20), request).await {
        Ok(Ok(snapshot)) => {
            remember_reset_credit_details(&account, &snapshot, started);
            return true;
        }
        Ok(Err(_)) => logger::log_warn("[Codex AutoSwitch] reset credit detail request failed"),
        Err(_) => logger::log_warn("[Codex AutoSwitch] reset credit detail request timed out"),
    }
    false
}

fn observe_reset_credit_summary(account: &CodexAccount, original: &CodexAccount, started: Instant, query_enabled: bool) {
    let scope = ResetCreditScope::for_account(account);
    let inline = account.quota.as_ref().and_then(switch_order::CreditAvailability::from_quota);
    let mut cache = match RESET_CREDIT_OBSERVATIONS.lock() {
        Ok(cache) => cache,
        Err(_) => return,
    };
    let Some(scope) = scope else {
        cache.remove(&account.id);
        return;
    };
    if cache.get(&account.id).is_some_and(|entry| entry.scope != scope) {
        cache.remove(&account.id);
    }
    let entry = cache.get(&account.id);
    if entry.is_some_and(|entry| entry.started > started) {
        return;
    }
    let now = Instant::now();
    let at = chrono::Utc::now().timestamp();
    let available = inline.or_else(|| {
        // After restarting, the last persisted usage can still provide a valid
        // expiry even if the new usage response has only a count.
        if entry.is_some() || ResetCreditScope::for_account(original).as_ref() != Some(&scope) {
            return None;
        }
        switch_order::CreditAvailability::from_quota(original.quota.as_ref()?)
            .filter(|value| value.available(at))
    });
    if let Some(available) = available {
        cache.insert(account.id.clone(), ResetCreditObservation {
            scope, available: Some(available), started, refresh_at: Some(now + available.refresh_after(at)),
        });
        return;
    }
    if !query_enabled || entry.is_some_and(|entry| entry.refresh_at.is_none_or(|at| at > now))
    {
        return;
    }
    let available = entry.and_then(|entry| entry.available);
    if RESET_CREDIT_QUERIES.try_send((account.id.clone(), now)).is_ok() {
        cache.insert(account.id.clone(), ResetCreditObservation {
            scope, available, started: now, refresh_at: None,
        });
    } else {
        logger::log_warn("[Codex AutoSwitch] reset credit detail queue full, deferred to next quota refresh");
    }
}

// A new workspace cannot inherit remaining allowance or a failure from a
// different workspace. Resolving a missing ID for the first time is not a move.
fn discard_previous_workspace_quota(account: &mut CodexAccount, previous: Option<&str>) {
    if previous.is_some() && previous != account.account_id.as_deref() {
        account.quota = None;
        account.quota_error = None;
        account.usage_updated_at = None;
    }
}

#[test]
fn workspace_change_drops_old_quota_but_not_an_unchanged_or_newly_discovered_id() {
    let mut account = CodexAccount::new("fixture".into(), "a@example.invalid".into(), CodexTokens {
        id_token: String::new(), access_token: String::new(), refresh_token: None,
    });
    account.account_id = Some("current".into());
    account.usage_updated_at = Some(123);
    account.quota = Some(serde_json::from_value(serde_json::json!({
        "hourly_percentage": 80, "weekly_percentage": 35,
    })).unwrap());
    discard_previous_workspace_quota(&mut account, None);
    discard_previous_workspace_quota(&mut account, Some("current"));
    assert_eq!(account.quota.as_ref().unwrap().weekly_percentage, 35);
    assert_eq!(account.usage_updated_at, Some(123));
    discard_previous_workspace_quota(&mut account, Some("different"));
    assert!(account.quota.is_none());
    assert!(account.usage_updated_at.is_none());
}

fn save_account_after_workspace_update(
    account: &mut CodexAccount,
    previous: Option<&str>,
) -> Result<(), String> {
    discard_previous_workspace_quota(account, previous);
    save_account_with_tombstone_guard(account)?;
    if previous != account.account_id.as_deref() {
        crate::modules::codex_local_access::invalidate_routing_quota_observation(&account.id);
    }
    Ok(())
}

fn quota_request_identity_matches(current: &CodexAccount, original: &CodexAccount) -> bool {
    current.token_generation == original.token_generation
        && current.created_at == original.created_at
        && current.auth_mode == original.auth_mode
        && (!original.is_api_key_auth()
            || (current.openai_api_key == original.openai_api_key
                && current.api_base_url == original.api_base_url
                && current.api_provider_id == original.api_provider_id
                && current.api_provider_mode == original.api_provider_mode
                && current.api_credential_ref == original.api_credential_ref))
        && current.tokens.access_token == original.tokens.access_token
        && current.agent_identity == original.agent_identity
        && current.account_id == original.account_id
        && current.organization_id == original.organization_id
}

fn remember_quota_commit(current: &CodexAccount, query_started: Instant) {
    if let Ok(mut commits) = QUOTA_QUERY_COMMITS.lock() {
        commits.retain(|_, at| at.elapsed() < Duration::from_secs(600));
        commits.insert(current.id.clone(), query_started);
    }
}

fn empty_usage_quota() -> crate::models::codex::CodexQuota {
    crate::models::codex::CodexQuota {
        hourly_percentage: 0,
        hourly_reset_time: None,
        hourly_sampled_at_ms: None,
        weekly_sampled_at_ms: None,
        early_primary_reset: None,
        hourly_window_minutes: None,
        hourly_window_present: Some(false),
        weekly_percentage: 0,
        weekly_reset_time: None,
        weekly_window_minutes: None,
        weekly_window_present: Some(false),
        reset_credits_available: None,
        reset_credits: Vec::new(),
        reset_credits_next_expires_at: None,
        raw_data: None,
    }
}

include!("codex_account_gateway_quota.rs");

pub(crate) fn save_provider_usage_snapshot(
    original: &CodexAccount,
    summary: Option<serde_json::Value>,
    query_started: Instant,
) -> Result<(), String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK.lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?;
    let Some(mut current) = load_account_checked(&original.id)? else { return Ok(()); };
    if !current.is_api_key_auth()
        || current.openai_api_key != original.openai_api_key
        || current.token_generation != original.token_generation
        || current.api_base_url != original.api_base_url
        || current.api_provider_id != original.api_provider_id
        || current.api_provider_mode != original.api_provider_mode
    {
        return Ok(());
    }
    if QUOTA_QUERY_COMMITS.lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?
        .get(&current.id).is_some_and(|last| *last > query_started) {
        return Ok(());
    }
    let quota = current.quota.get_or_insert_with(empty_usage_quota);
    let mut raw = quota.raw_data.take().and_then(|value| match value {
        serde_json::Value::Object(raw) => Some(raw),
        _ => None,
    }).unwrap_or_default();
    if let Some(summary) = summary {
        raw.insert("provider_usage".into(), summary);
        raw.remove("provider_usage_query_failed");
        current.usage_updated_at = Some(chrono::Utc::now().timestamp());
        current.quota_error = None;
    } else {
        raw.insert("provider_usage_query_failed".into(), true.into());
    }
    quota.raw_data = Some(serde_json::Value::Object(raw));
    save_account_with_tombstone_guard(&current)?;
    remember_quota_commit(&current, query_started);
    crate::modules::codex_quota_sync::publish(&current);
    Ok(())
}

pub(crate) fn save_refreshed_quota(
    original: &CodexAccount,
    mut quota: crate::models::codex::CodexQuota,
    plan_type: Option<String>,
    query_started: Instant,
) -> Result<CodexAccount, String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?;
    let mut current =
        load_account(&original.id).ok_or_else(|| "CODEX_STALE_ACCOUNT".to_string())?;
    if !quota_request_identity_matches(&current, original) {
        return Err("CODEX_STALE_QUOTA_REQUEST".to_string());
    }
    if QUOTA_QUERY_COMMITS
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?
        .get(&original.id)
        .is_some_and(|last| *last > query_started)
    {
        return Err("CODEX_STALE_QUOTA_REQUEST".to_string());
    }
    let observed_at = chrono::Utc::now().timestamp_millis();
    let now = observed_at / 1000;
    let previous = current.quota.as_ref().filter(|_| !current.is_api_key_auth());
    let recovery = previous
        .and_then(|previous| crate::modules::codex_quota_recovery::Recovery::detect(previous, &quota));
    quota.early_primary_reset = previous.and_then(|q| quota.early_reset_since(q, now));
    let early_reset = quota.early_primary_reset.is_some()
        && quota.early_primary_reset != previous.and_then(|q| q.early_primary_reset);
    quota.hourly_sampled_at_ms = (quota.hourly_window_present != Some(false))
        .then(|| quota.hourly_sampled_at_ms.unwrap_or(observed_at));
    quota.weekly_sampled_at_ms = (quota.weekly_window_present != Some(false))
        .then(|| quota.weekly_sampled_at_ms.unwrap_or(observed_at));
    current.replace_quota_preserving_team_history(quota, now);
    current.quota_error = None;
    current.usage_updated_at = Some(now);
    if plan_type.is_some() && current.plan_type == original.plan_type {
        current.plan_type = plan_type;
    }
    save_account_with_tombstone_guard(&current)?;
    remember_quota_commit(&current, query_started);
    // Commit and notification have the same order, even if two callers await
    // different blocking workers. Emitting only queues a small local UI event.
    crate::modules::codex_quota_sync::publish(&current);
    crate::modules::codex_quota_history::record(&current, observed_at);
    if let Some(recovery) = recovery {
        recovery.enqueue();
    }
    if current.plan_type != original.plan_type {
        if let Err(error) = update_account_plan_type_in_index(
            &current.id,
            &current.plan_type,
            &current.subscription_active_until,
        ) {
            logger::log_warn(&format!(
                "[Codex Quota Sync] plan index update failed: {error}"
            ));
        }
    }
    drop(_guard);
    if early_reset {
        crate::modules::codex_wakeup_scheduler::notify_early_reset();
    }
    let query_enabled = current.quota.as_ref().is_some_and(|quota| {
        quota.reset_credits_available.is_some_and(|n| n > 0)
            && quota.reset_credits.is_empty() && quota.reset_credits_next_expires_at.is_none()
    }) && reset_credit_order_enabled(&current.id, &crate::modules::config::get_user_config());
    observe_reset_credit_summary(&current, original, query_started, query_enabled);
    crate::modules::codex_quota_sync::notify_committed_quota(&current.id);
    Ok(current)
}

pub(crate) fn save_subscription_refresh(
    original: &CodexAccount,
    refreshed: &CodexAccount,
) -> Result<CodexAccount, String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?;
    let mut current =
        load_account(&original.id).ok_or_else(|| "CODEX_STALE_ACCOUNT".to_string())?;
    let clears_subscription_date = original.subscription_active_until.is_some()
        && refreshed.subscription_active_until.is_none();
    if !quota_request_identity_matches(&current, original)
        || current.subscription_active_until != original.subscription_active_until
        || current.subscription_query_last_attempt_at != original.subscription_query_last_attempt_at
        || (clears_subscription_date
            && current.plan_type != original.plan_type
            && current.plan_type != refreshed.plan_type)
    {
        return Err("CODEX_STALE_QUOTA_REQUEST".to_string());
    }
    let previous_plan = current.plan_type.clone();
    let previous_error = current.subscription_query_last_error.clone();
    let previous_requires_reauth = current.requires_reauth;
    current.account_id = refreshed.account_id.clone();
    if current.plan_type == original.plan_type {
        current.plan_type = refreshed.plan_type.clone();
    }
    current.subscription_active_until = refreshed.subscription_active_until.clone();
    current.subscription_query_last_attempt_at = refreshed.subscription_query_last_attempt_at;
    current.subscription_query_last_success_at = refreshed.subscription_query_last_success_at;
    current.subscription_query_next_retry_at = refreshed.subscription_query_next_retry_at;
    current.subscription_query_last_error = refreshed.subscription_query_last_error.clone();
    let newly_revoked = refreshed.requires_reauth
        && (!original.requires_reauth
            || (refreshed.reauth_reason != original.reauth_reason
                && refreshed
                    .reauth_reason
                    .as_deref()
                    .is_some_and(is_server_revoked_refresh_error)
                && !original
                    .reauth_reason
                    .as_deref()
                    .is_some_and(is_server_revoked_refresh_error)));
    if newly_revoked {
        current.requires_reauth = true;
        current.reauth_reason = refreshed.reauth_reason.clone();
    }

    save_account_after_workspace_update(&mut current, original.account_id.as_deref())?;
    if current.plan_type != previous_plan
        || current.subscription_active_until != original.subscription_active_until
    {
        update_account_plan_type_in_index(
            &current.id,
            &current.plan_type,
            &current.subscription_active_until,
        )?;
    }
    if current.plan_type != previous_plan
        || current.subscription_active_until != original.subscription_active_until
        || current.subscription_query_last_error != previous_error
        || current.account_id != original.account_id
        || current.requires_reauth != previous_requires_reauth
    {
        super::codex_subscription_refresh::publish(original, &current);
    }
    Ok(current)
}

pub(crate) fn save_quota_sync_failure(
    original: &CodexAccount,
    message: String,
    query_started: Instant,
) -> Result<(), String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?;
    let Some(mut current) = load_account(&original.id) else {
        return Ok(());
    };
    if !quota_request_identity_matches(&current, original)
        || QUOTA_QUERY_COMMITS
            .lock()
            .map_err(|_| "CODEX_QUOTA_WRITE_LOCK_POISONED".to_string())?
            .get(&original.id)
            .is_some_and(|at| *at > query_started)
    {
        return Ok(());
    }
    if crate::modules::codex_quota::write_quota_error(&mut current, message) {
        save_account_with_tombstone_guard(&current)?;
        remember_quota_commit(&current, query_started);
        crate::modules::codex_quota_sync::publish(&current);
        crate::modules::codex_local_access::schedule_auto_remove_reauth_account_if_needed(
            &current,
            "quota_sync",
        );
    }
    Ok(())
}

/// A custom group interval still works when platform refresh is disabled.
/// Explicitly disabled groups always win, including overlapping legacy groups.
pub(crate) fn quota_sync_refresh_allowed_ids(
    platform_enabled: bool,
) -> (bool, HashSet<String>, HashSet<String>) {
    let mut custom = HashSet::new();
    let mut disabled = HashSet::new();
    for group in load_codex_account_group_records() {
        match group.policy() {
            CodexGroupQuotaRefreshPolicy::Disabled => disabled.extend(group.account_ids),
            CodexGroupQuotaRefreshPolicy::Minutes(_) => custom.extend(group.account_ids),
            CodexGroupQuotaRefreshPolicy::Inherit => {}
        }
    }
    (platform_enabled, custom, disabled)
}

impl CodexQuotaRuntimeSnapshot {
    pub(crate) fn quota_activity_profiles(
        &self,
        accounts: &[CodexAccount],
    ) -> Vec<(PathBuf, String)> {
        let mut dirs = HashSet::new();
        // CLI activity can exist without a desktop process. Configured homes
        // are observed too, but start idle until new local activity is seen.
        dirs.insert(get_codex_home());
        for (_, home) in self.process_entries() {
            dirs.insert(
                home.as_ref()
                    .map(PathBuf::from)
                    .unwrap_or_else(get_codex_home),
            );
        }
        if let Ok(store) = crate::modules::codex_instance::load_instance_store() {
            for instance in store.instances {
                dirs.insert(PathBuf::from(instance.user_data_dir));
            }
        }
        dirs.into_iter()
            .filter_map(|dir| {
                let id = oauth_account_id_for_runtime_snapshot(&dir, accounts)?;
                Some((dir, id))
            })
            .collect()
    }
}
