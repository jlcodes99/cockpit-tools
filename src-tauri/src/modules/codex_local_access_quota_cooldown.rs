// Official quota exhaustion is independent of retryable scheduler failures.
// Keep this small snapshot in memory so state reads and routing never need to
// scan/decrypt accounts while holding the gateway lock.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountQuotaCooldown {
    exhausted: bool,
    reset_at_ms: Option<i64>,
    updated_at_ms: i64,
}

impl AccountQuotaCooldown {
    fn active(&self, now: i64) -> bool {
        self.exhausted && self.reset_at_ms.map(|reset| reset > now).unwrap_or(true)
    }
}

fn json_finite_f64(value: Option<&serde_json::Value>) -> Option<f64> {
    match value? {
        serde_json::Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        serde_json::Value::String(raw) => raw.trim().parse::<f64>().ok().filter(|value| value.is_finite()),
        _ => None,
    }
}

fn json_bool(value: Option<&serde_json::Value>) -> Option<bool> {
    match value? {
        serde_json::Value::Bool(flag) => Some(*flag),
        serde_json::Value::String(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        serde_json::Value::Number(number) => number.as_i64().map(|value| value != 0),
        _ => None,
    }
}

fn object_field<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    object.get(key).or_else(|| {
        object.iter().find_map(|(name, value)| {
            name.eq_ignore_ascii_case(key).then_some(value)
        })
    })
}

fn quota_has_usable_workspace_credits(
    raw: &serde_json::Map<String, serde_json::Value>,
    credits: &serde_json::Map<String, serde_json::Value>,
) -> bool {
    if !["remaining", "balance"]
        .iter()
        .all(|field| object_field(credits, field).is_none_or(serde_json::Value::is_null))
    {
        return false;
    }
    json_bool(object_field(credits, "has_credits")).unwrap_or_else(|| {
        raw.get("ambient_usage")
            .and_then(|usage| usage.pointer("/default/source/kind"))
            .and_then(serde_json::Value::as_str)
            == Some("credits")
    })
}

fn quota_has_usable_credits(quota: &CodexQuota) -> bool {
    let Some(raw) = quota.raw_data.as_ref().and_then(serde_json::Value::as_object) else {
        return false;
    };
    let workspace = matches!(
        object_field(raw, "plan_type").and_then(serde_json::Value::as_str),
        Some("team" | "business")
    );
    let spend = object_field(raw, "spend_control").and_then(serde_json::Value::as_object);
    let credits = object_field(raw, "credits").and_then(serde_json::Value::as_object);
    if workspace
        && (json_bool(spend.and_then(|spend| object_field(spend, "reached"))) == Some(true)
            || json_bool(credits.and_then(|credits| object_field(credits, "overage_limit_reached")))
                == Some(true))
    {
        return false;
    }
    if let Some(limit) = spend
        .and_then(|spend| object_field(spend, "individual_limit"))
        .and_then(serde_json::Value::as_object)
    {
        if json_bool(object_field(limit, "unlimited")).unwrap_or(false) {
            return true;
        }
        if json_finite_f64(object_field(limit, "remaining")).is_some_and(|value| value > 0.0) {
            return true;
        }
        if json_finite_f64(object_field(limit, "remaining_percent")).is_some_and(|value| value > 0.0)
        {
            return true;
        }
        if let (Some(total), Some(used)) = (
            json_finite_f64(object_field(limit, "limit")),
            json_finite_f64(object_field(limit, "used")),
        ) {
            if (total - used) > 0.0 {
                return true;
            }
        }
    }
    let Some(credits) = credits else {
        return false;
    };
    if json_bool(object_field(credits, "unlimited")).unwrap_or(false) {
        return true;
    }
    json_finite_f64(object_field(credits, "remaining")).is_some_and(|value| value > 0.0)
        || json_finite_f64(object_field(credits, "balance")).is_some_and(|value| value > 0.0)
        || (workspace && quota_has_usable_workspace_credits(raw, credits))
}

/// Only inspect the live response obtained for this wakeup.
pub(super) fn wakeup_quota_exhausted(quota: &crate::models::codex::CodexQuota) -> bool {
    let Some(raw) = quota.raw_data.as_ref().and_then(serde_json::Value::as_object) else {
        return false;
    };
    let credits = object_field(raw, "credits").and_then(serde_json::Value::as_object);
    if quota_has_usable_credits(quota)
        || json_bool(credits.and_then(|c| object_field(c, "has_credits"))) == Some(true)
    {
        return false;
    }
    let now = chrono::Utc::now().timestamp();
    let exhausted = |key: &str, present, remaining, reset: Option<i64>| {
        present == Some(true)
            && remaining == 0
            && reset.is_some_and(|at| at > now)
            && raw.get("rate_limit")
                .and_then(|limits| limits.get(key))
                .and_then(|window| window.get("used_percent"))
                .and_then(serde_json::Value::as_f64)
                == Some(100.0)
    };
    exhausted(
        "primary_window",
        quota.hourly_window_present,
        quota.hourly_percentage,
        quota.hourly_reset_time,
    ) || exhausted(
        "secondary_window",
        quota.weekly_window_present,
        quota.weekly_percentage,
        quota.weekly_reset_time,
    )
}

fn account_quota_cooldown(account: &CodexAccount, now: i64) -> Option<AccountQuotaCooldown> {
    account_quota_cooldown_at_floors(account, now, CodexLocalAccessQuotaFloors {
        hourly_percent: Some(0), weekly_percent: Some(0),
    })
}

pub(super) fn known_quota_reset_at(account: &CodexAccount, now: i64) -> Option<i64> {
    account_quota_cooldown(account, now.saturating_mul(1000))?
        .reset_at_ms
        .map(|reset| reset / 1000)
}

fn validate_quota_floors(floors: CodexLocalAccessQuotaFloors) -> Result<(), String> {
    if [floors.hourly_percent, floors.weekly_percent]
        .into_iter()
        .flatten()
        .any(|floor| !(1..=100).contains(&floor))
    {
        return Err("CODEX_LOCAL_ACCESS_INVALID_QUOTA_FLOOR".into());
    }
    Ok(())
}

// Per-account quota floors belong to the account ID independently of shared
// pool membership, matching account_speeds and account_concurrency_limits.
// Only an explicit reset or permanent deletion removes them.
fn normalize_account_quota_floors(collection: &mut CodexLocalAccessCollection) -> bool {
    let len = collection.account_quota_floors.len();
    let mut changed = false;
    collection.account_quota_floors.retain(|_, floors| {
        let previous = *floors;
        match floors.normalized() {
            Some(normalized) => {
                *floors = normalized;
                changed |= previous != normalized;
                true
            }
            None => false,
        }
    });
    changed |= len != collection.account_quota_floors.len();
    let next_default = collection
        .default_account_quota_floor
        .and_then(CodexLocalAccessQuotaFloors::normalized);
    if next_default != collection.default_account_quota_floor {
        collection.default_account_quota_floor = next_default;
        changed = true;
    }
    for pool in &mut collection.account_pools {
        let next_pool_default = pool
            .default_account_quota_floor
            .and_then(CodexLocalAccessQuotaFloors::normalized);
        if next_pool_default != pool.default_account_quota_floor {
            pool.default_account_quota_floor = next_pool_default;
            changed = true;
        }
    }
    changed
}

// The account ID owns these preferences, independently of shared pool membership.
// Only a reset or permanent deletion removes them.
fn normalize_account_concurrency_limits(collection: &mut CodexLocalAccessCollection) -> bool {
    let mut changed = false;
    for limit in collection.account_concurrency_limits.values_mut() {
        let clamped = (*limit).min(MAX_ACCOUNT_CONCURRENCY_LIMIT);
        if clamped != *limit {
            *limit = clamped;
            changed = true;
        }
    }
    changed
}

// Independent key scopes can still route to a non-member. Never activate its
// saved shared-pool preferences until it rejoins the shared pool.
fn restrict_member_preferences_to_pool(collection: &mut CodexLocalAccessCollection) {
    if collection.account_speeds.is_empty()
        && collection.account_concurrency_limits.is_empty()
        && collection.account_quota_floors.is_empty()
    {
        return;
    }
    let members: HashSet<_> = collection.account_ids.iter().collect();
    collection.account_speeds.retain(|id, _| members.contains(id));
    collection.account_concurrency_limits.retain(|id, _| members.contains(id));
    collection.account_quota_floors.retain(|id, _| members.contains(id));
}

fn forget_member_preferences_at(path: &Path, account_id: &str) -> Result<(), String> {
    crate::modules::atomic_write::update_existing_string_atomic(path, usize::MAX, |current| {
        let mut doc: Value = serde_json::from_str(current).map_err(|error| error.to_string())?;
        let mut changed = false;
        for field in ["accountSpeeds", "accountConcurrencyLimits", "accountQuotaFloors"] {
            if let Some(values) = doc.get_mut(field).and_then(Value::as_object_mut) {
                changed |= values.remove(account_id).is_some();
            }
        }
        if !changed {
            return Ok(None);
        }
        doc["updatedAt"] = json!(now_ms().max(doc["updatedAt"].as_i64().unwrap_or(0)));
        serde_json::to_string_pretty(&doc).map(Some).map_err(|error| error.to_string())
    })
}

pub(crate) async fn delete_recycled_account_with_preferences(recycle_id: String) -> Result<(), String> {
    // Serialize with both per-account settings writes without holding the
    // gateway runtime lock during file I/O.
    let _update = image_configuration_update_lock().lock().await;
    let (removed, result) = tokio::task::spawn_blocking(move || {
        let mut removed = None;
        let result = codex_account::delete_recycled_account(&recycle_id, |id| {
            forget_member_preferences_at(&local_access_file_path()?, id)?;
            removed = Some(id.to_owned());
            crate::modules::config::prediction::forget_deleted_account(id)
        });
        (removed, result)
    }).await.map_err(|error| error.to_string())?;
    if let Some(id) = removed {
        if let Some(collection) = &mut gateway_runtime().lock().await.collection {
            collection.account_speeds.remove(&id);
            collection.account_concurrency_limits.remove(&id);
            collection.account_quota_floors.remove(&id);
            if let Ok(mut coordinator) = quota_reserve_coordinator().lock() {
                coordinator.sync_pool_floors(collection);
            }
        }
    }
    result
}

fn effective_account_concurrency_limit(
    collection: &CodexLocalAccessCollection,
    account_id: &str,
) -> u16 {
    collection
        .account_concurrency_limits
        .get(account_id)
        .copied()
        .unwrap_or(collection.max_account_concurrency)
        .min(MAX_ACCOUNT_CONCURRENCY_LIMIT)
}

#[tokio::test]
async fn pool_member_preferences_survive_removal_restart_and_stale_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("collection.json");
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["a", "b"],
        "maxAccountConcurrency": 2, "createdAt": 1, "updatedAt": 2
    })).unwrap();
    save_collection_to_path(&path, &pool).unwrap();
    persist_account_speed(&path, "a", Some(CodexAppSpeed::Fast)).unwrap();
    let current = persist_account_concurrency_limit(&path, "a", Some(1)).unwrap();
    for removed in ["b", "a"] {
        remove_account_refs_from_collection(&mut pool, &HashSet::from([removed.into()]));
        save_collection_to_path(&path, &pool).unwrap();
        preserve_runtime_collection_fields(&mut pool, &current);
        let disk = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(pool.account_speeds, disk.account_speeds);
        assert_eq!(pool.account_concurrency_limits, disk.account_concurrency_limits);
        assert_eq!(disk.account_speeds["a"], CodexAppSpeed::Fast);
        assert_eq!(disk.account_concurrency_limits["a"], 1);
        let host = NativeHostBridge::for_collection(disk);
        let route = host.routing_collection().await.unwrap();
        assert_eq!(host.collection().await.unwrap().account_speeds["a"], CodexAppSpeed::Fast);
        assert_eq!(route.account_speeds.contains_key("a"), removed == "b");
        assert_eq!(effective_account_concurrency_limit(&route, "a"), if removed == "b" { 1 } else { 2 });
    }
    assert!(persist_account_speed(&path, "a", Some(CodexAppSpeed::Standard)).is_err());
    pool.account_ids = vec!["other".into(), "a".into()];
    save_collection_to_path(&path, &pool).unwrap();
    let saved = load_collection_from_path(&path).unwrap().unwrap();
    let rejoined = NativeHostBridge::for_collection(saved).routing_collection().await.unwrap();
    assert_eq!(rejoined.account_speeds.get("a"), Some(&CodexAppSpeed::Fast));
    assert_eq!(effective_account_concurrency_limit(&rejoined, "a"), 1);
    assert_eq!(effective_account_concurrency_limit(&rejoined, "other"), 2);
    persist_account_speed(&path, "other", Some(CodexAppSpeed::Standard)).unwrap();
    persist_account_concurrency_limit(&path, "other", Some(0)).unwrap();
    forget_member_preferences_at(&path, "a").unwrap();
    save_collection_to_path(&path, &rejoined).unwrap();
    let cleaned = load_collection_from_path(&path).unwrap().unwrap();
    assert!(!cleaned.account_speeds.contains_key("a"));
    assert!(!cleaned.account_concurrency_limits.contains_key("a"));
    assert_eq!(cleaned.account_speeds["other"], CodexAppSpeed::Standard);
    assert_eq!(cleaned.account_concurrency_limits["other"], 0);
    persist_account_speed(&path, "other", None).unwrap();
    let reset = persist_account_concurrency_limit(&path, "other", None).unwrap();
    assert!(reset.account_speeds.is_empty() && reset.account_concurrency_limits.is_empty());
}

fn persist_account_concurrency_limit(
    path: &Path,
    account_id: &str,
    max_concurrency: Option<u16>,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(
            current.ok_or("本地接入集合尚未创建")?,
        ).map_err(|error| error.to_string())?;
        if !collection.account_ids.iter().any(|id| id == account_id) {
            return Err("CODEX_LOCAL_ACCESS_CONCURRENCY_LIMIT_ACCOUNT_UNAVAILABLE".into());
        }
        if let Some(limit) = max_concurrency {
            collection
                .account_concurrency_limits
                .insert(account_id.to_owned(), limit.min(MAX_ACCOUNT_CONCURRENCY_LIMIT));
        } else {
            collection.account_concurrency_limits.remove(account_id);
        }
        collection.updated_at = collection.updated_at.max(now_ms());
        let content = serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())?;
        published = Some(collection);
        Ok(content)
    })?;
    published.ok_or_else(|| "CODEX_LOCAL_ACCESS_CONCURRENCY_LIMIT_STORAGE".into())
}

fn persist_account_quota_floor(
    path: &Path,
    account_id: &str,
    floors: CodexLocalAccessQuotaFloors,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(
            current.ok_or("本地接入集合尚未创建")?,
        ).map_err(|error| error.to_string())?;
        if !collection.account_ids.iter().any(|id| id == account_id)
            || (!floors.is_empty() && collection.official_account_bindings.contains_key(account_id))
        {
            return Err("CODEX_LOCAL_ACCESS_QUOTA_FLOOR_ACCOUNT_UNAVAILABLE".into());
        }
        if floors.is_empty() {
            collection.account_quota_floors.remove(account_id);
        } else {
            collection.account_quota_floors.insert(account_id.to_owned(), floors);
        }
        collection.updated_at = collection.updated_at.max(now_ms());
        let content = serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())?;
        published = Some(collection);
        Ok(content)
    })?;
    published.ok_or_else(|| "CODEX_LOCAL_ACCESS_QUOTA_FLOOR_STORAGE".into())
}

fn persist_default_account_quota_floor(
    path: &Path,
    floors: CodexLocalAccessQuotaFloors,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(
            current.ok_or("本地接入集合尚未创建")?,
        ).map_err(|error| error.to_string())?;
        collection.default_account_quota_floor = floors.normalized();
        collection.updated_at = collection.updated_at.max(now_ms());
        let content = serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())?;
        published = Some(collection);
        Ok(content)
    })?;
    published.ok_or_else(|| "CODEX_LOCAL_ACCESS_QUOTA_FLOOR_STORAGE".into())
}

fn persist_account_speed(
    path: &Path,
    account_id: &str,
    speed: Option<CodexAppSpeed>,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(
            current.ok_or("本地接入集合尚未创建")?,
        ).map_err(|error| error.to_string())?;
        if !collection.account_ids.iter().any(|id| id == account_id) {
            return Err("CODEX_LOCAL_ACCESS_MEMBER_SPEED_ACCOUNT_UNAVAILABLE".into());
        }
        if let Some(speed) = speed {
            collection.account_speeds.insert(account_id.to_owned(), speed);
        } else {
            collection.account_speeds.remove(account_id);
        }
        collection.updated_at = collection.updated_at.max(now_ms());
        let content = serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())?;
        published = Some(collection);
        Ok(content)
    })?;
    published.ok_or_else(|| "CODEX_LOCAL_ACCESS_MEMBER_SPEED_STORAGE".into())
}

/// Resolves an account's effective quota floor with strict precedence:
/// per-account explicit override > named pool default > global default.
fn resolve_account_quota_floors(
    collection: &CodexLocalAccessCollection,
    account_id: &str,
) -> Option<CodexLocalAccessQuotaFloors> {
    let in_shared_pool = collection.account_ids.iter().any(|id| id == account_id);
    if in_shared_pool {
        if let Some(floors) = collection
            .account_quota_floors
            .get(account_id)
            .copied()
            .and_then(CodexLocalAccessQuotaFloors::normalized)
        {
            return Some(floors);
        }
    }
    if let Some(pool_floors) = collection.account_pools.iter().find_map(|pool| {
        pool.account_ids
            .iter()
            .any(|id| id == account_id)
            .then_some(pool.default_account_quota_floor)
            .flatten()
            .and_then(CodexLocalAccessQuotaFloors::normalized)
    }) {
        return Some(pool_floors);
    }
    if in_shared_pool {
        return collection
            .default_account_quota_floor
            .and_then(CodexLocalAccessQuotaFloors::normalized);
    }
    None
}

fn configured_pool_quota_floors(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> Option<CodexLocalAccessQuotaFloors> {
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || collection.official_account_bindings.contains_key(&account.id)
    {
        return None;
    }
    resolve_account_quota_floors(collection, &account.id)
}

fn pool_account_quota_cooldown(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
    now: i64,
) -> Option<AccountQuotaCooldown> {
    account_quota_cooldown_at_floors(account, now, effective_pool_floors(collection, account))
}

fn effective_pool_floors(
    collection: &CodexLocalAccessCollection, account: &CodexAccount,
) -> CodexLocalAccessQuotaFloors {
    let floors = configured_pool_quota_floors(collection, account).unwrap_or_default();
    CodexLocalAccessQuotaFloors {
        hourly_percent: floors.hourly_percent.or(Some(0)),
        weekly_percent: floors.weekly_percent.or(Some(0)),
    }
}

fn account_quota_cooldown_at_floors(
    account: &CodexAccount, now: i64, floors: CodexLocalAccessQuotaFloors,
) -> Option<AccountQuotaCooldown> {
    if account.is_api_key_auth() {
        return None;
    }
    let observed = observed_pool_floor(&account.id, floors, now);
    let saved = stored_quota_at_floors(account, now, floors);
    if let Some(mut live) = observed {
        if let Some(block) = saved.filter(|q| q.exhausted) {
            live.reset_at_ms = live.reset_at_ms.zip(block.reset_at_ms).map(|(a,b)| a.max(b));
        }
        return Some(live);
    }
    saved
}

fn stored_quota_at_floors(
    account: &CodexAccount, now: i64, floors: CodexLocalAccessQuotaFloors,
) -> Option<AccountQuotaCooldown> {
    let quota = account.quota.as_ref()?;
    let updated_at_ms = account.usage_updated_at.unwrap_or_default().saturating_mul(1000);
    let can_use_credits = quota_has_usable_credits(quota);
    let has_presence_flags =
        quota.hourly_window_present.is_some() || quota.weekly_window_present.is_some();
    let windows = [
        (quota.hourly_percentage, quota.hourly_window_present, quota.hourly_reset_time, floors.hourly_percent),
        (quota.weekly_percentage, quota.weekly_window_present, quota.weekly_reset_time, floors.weekly_percent),
    ];
    let mut exhausted = false;
    let mut reset_at_ms = Some(0_i64);
    for (remaining, present, reset_at, floor) in windows {
        let Some(floor) = floor else { continue; };
        if (floor == 0 && can_use_credits)
            || !(0..=floor).contains(&remaining)
            || (has_presence_flags && present != Some(true)) {
            continue;
        }
        let reset = reset_at.filter(|value| *value > 0).map(|value| value.saturating_mul(1000));
        if reset.is_some_and(|value| value <= now) {
            continue;
        }
        exhausted = true;
        reset_at_ms = match (reset_at_ms, reset) {
            (Some(current), Some(next)) => Some(current.max(next)),
            _ => None,
        };
    }
    Some(AccountQuotaCooldown {
        exhausted,
        reset_at_ms: if exhausted { reset_at_ms } else { None },
        updated_at_ms,
    })
}

fn sync_runtime_quota_cooldowns(runtime: &mut GatewayRuntime, accounts: &[CodexAccount], now: i64) {
    let Some(collection) = runtime.collection.as_ref() else { return; };
    let allowed: HashSet<String> = effective_sidecar_account_ids(collection).into_iter().collect();
    runtime.account_quota_cooldowns.retain(|id, _| allowed.contains(id));
    for account in accounts.iter().filter(|account| allowed.contains(&account.id)) {
        if account.is_api_key_auth() {
            runtime.account_quota_cooldowns.remove(&account.id);
            continue;
        }
        // Missing/failed quota queries must not erase a previously confirmed
        // exhausted snapshot. New accounts with no snapshot remain unknown.
        // Never turn transient, in-memory gateway evidence into a persistent
        // cooldown that could outlive a disabled or edited floor.
        let Some(next) = stored_quota_at_floors(account, now, effective_pool_floors(collection, account))
            else { continue; };
        if runtime.account_quota_cooldowns.get(&account.id)
            .is_some_and(|current| current.updated_at_ms > next.updated_at_ms) {
            continue;
        }
        runtime.account_quota_cooldowns.insert(account.id.clone(), next);
    }
}

fn is_quota_cooldown_reason(reason: &str) -> bool {
    reason.trim().to_ascii_lowercase().contains("quota")
}

fn account_recovery_blocked_by_quota(runtime: &GatewayRuntime, account_id: &str, now: i64) -> bool {
    runtime.account_quota_cooldowns.get(account_id).is_some_and(|quota| quota.active(now))
        || runtime.model_cooldowns.iter().any(|(key, cooldown)| {
            key.starts_with(&format!("{}{}", account_id, COOLDOWN_KEY_SEPARATOR))
                && cooldown.next_retry_at_ms > now
                && is_quota_cooldown_reason(&cooldown.reason)
        })
        || runtime.account_health.get(account_id).is_some_and(|health| {
            sidecar_scheduler_blocks_account(Some(health), now)
                && health.sidecar_scheduler_reason.as_deref().is_some_and(is_quota_cooldown_reason)
        })
}

fn mark_quota_cooldowns_recovered(runtime: &mut GatewayRuntime, account_ids: &[String], now: i64) {
    for account_id in account_ids
        .iter()
        .map(|account_id| account_id.trim())
        .filter(|account_id| !account_id.is_empty())
    {
        runtime.account_quota_cooldowns.insert(
            account_id.to_string(),
            AccountQuotaCooldown {
                exhausted: false,
                reset_at_ms: None,
                updated_at_ms: now,
            },
        );
    }
}

fn clear_runtime_quota_cooldowns(runtime: &mut GatewayRuntime, account_ids: &[String]) {
    for account_id in account_ids
        .iter()
        .map(|account_id| account_id.trim())
        .filter(|account_id| !account_id.is_empty())
    {
        runtime.account_quota_cooldowns.remove(account_id);
    }
}

async fn account_quota_blocks_dispatch(account_id: &str, model: &str) -> bool {
    if model.trim().eq_ignore_ascii_case(CODEX_GPT_RESERVE_MODEL_ID) {
        return false;
    }
    let runtime = gateway_runtime().lock().await;
    runtime.account_quota_cooldowns.get(account_id).is_some_and(|quota| quota.active(now_ms()))
}
