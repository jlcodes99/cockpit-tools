// Display-only helpers for the injected usage dialog. Call on a blocking worker;
// these helpers never prepare routes, refresh credentials or migrate account files.
const INJECTION_DISPLAY_ACCOUNT_FILE_LIMIT: u64 = 4 * 1024 * 1024;
const INJECTION_DISPLAY_KEY_FILE_LIMIT: u64 = 4096;

// The shared gateway can reject a pinned request before a new quota sample
// arrives. Read the scheduler's own expiry and scope, not a generic HTTP 429.
pub(crate) fn injection_quota_exhausted(account: &CodexAccount, service_port: u16) -> (bool, bool) {
    let host = gateway_runtime().try_lock().ok().and_then(|runtime| {
        if !runtime.running || runtime.collection.as_ref()?.port != service_port {
            return None;
        }
        runtime.native_health_source.as_ref()?.upgrade()
    });
    let (included, reserve) = host.as_ref()
        .and_then(|host| host.cooldowns.try_lock().ok())
        .map(|states| {
            let now = Instant::now();
            (
                native_confirmed_quota_active(&states, &account.id, "", now),
                native_confirmed_quota_active(&states, &account.id, CODEX_GPT_RESERVE_MODEL_ID, now),
            )
        })
        .unwrap_or_default();
    let now = now_ms();
    let sampled = !native_is_chatgpt_plan_account(account)
        && account_quota_cooldown(account, now).is_some_and(|quota| quota.active(now));
    (included || sampled, reserve)
}

/// A pool member carries a platform prefix; only the source ID may be used to
/// read that platform's account file. Never treat the full member ID as a path.
pub(crate) fn injection_acp_member(id: &str) -> Option<(AcpLaunchPlatform, &str)> {
    let (platform, source) = if let Some(source) = id.strip_prefix(WORKBUDDY_ACP_SOURCE_PREFIX) {
        (AcpLaunchPlatform::Workbuddy, source)
    } else {
        (
            AcpLaunchPlatform::Antigravity,
            id.strip_prefix(ANTIGRAVITY_ACP_SOURCE_PREFIX)?,
        )
    };
    (antigravity_acp_model_id(source)
        && !matches!(source, "." | "..")
        && !source.contains(['/', ':']))
    .then_some((platform, source))
}

/// Authenticate the exact profile bearer without requiring a request-log database.
/// A legacy primary key inherits the global pool only when no client keys exist.
pub(crate) fn injection_account_ids_for_bearer(
    collection: &CodexLocalAccessCollection,
    bearer: &str,
) -> Option<Vec<String>> {
    if bearer.trim().is_empty() {
        return None;
    }
    if let Some(key) = collection.api_keys.iter().find(|key| key.key == bearer) {
        if !key.enabled {
            return None;
        }
        return Some(active_service_account_ids(
            collection,
            effective_api_key_account_ids(collection, key),
        ));
    }
    if collection.api_keys.is_empty() && collection.api_key == bearer {
        return Some(active_service_account_ids(
            collection,
            collection.account_ids.clone(),
        ));
    }
    None
}

pub(crate) fn injection_gpt_api_key_account_count_for_bearer(
    collection: &CodexLocalAccessCollection,
    bearer: &str,
    data_dir: &Path,
) -> Option<i64> {
    let ids = injection_account_ids_for_bearer(collection, bearer)?;
    injection_display_count_in_dir(data_dir, ids)
}

/// Count GPT/Codex-capable API Key accounts for an already authenticated key ID.
/// The caller supplies the same data directory used to read the service/logs.
/// Unknown metadata stays unknown; it must not become an apparently empty pool.
pub(crate) fn injection_gpt_api_key_account_count(
    collection: &CodexLocalAccessCollection,
    key_id: &str,
    data_dir: &Path,
) -> Option<i64> {
    let ids = injection_display_account_ids(collection, key_id)?;
    injection_display_count_in_dir(data_dir, ids)
}

fn injection_display_account_ids(
    collection: &CodexLocalAccessCollection,
    key_id: &str,
) -> Option<Vec<String>> {
    if key_id.is_empty() {
        return None;
    }
    let key = collection
        .api_keys
        .iter()
        .find(|key| key.enabled && !key.key.trim().is_empty() && key.id == key_id)?;
    // In particular, inherit_account_pool=false + [] stays empty. Never fall
    // back to the collection's primary key or pool after a failed key lookup.
    Some(active_service_account_ids(
        collection,
        effective_api_key_account_ids(collection, key),
    ))
}

fn injection_display_count_in_dir(data_dir: &Path, ids: Vec<String>) -> Option<i64> {
    let mut seen = HashSet::new();
    let mut count = 0i64;
    for id in ids {
        if injection_acp_member(&id).is_some() || !seen.insert(id.clone()) {
            continue;
        }
        let account = injection_display_read_account(data_dir, &id)?;
        if account.is_api_key_auth() && account_provides_gpt_models(&account) {
            count += 1;
        }
    }
    Some(count)
}

/// Resolve only this caller's saved pool. Keep paused members visible, and
/// never expose a dedicated profile's credential as a pool choice.
pub(crate) fn injection_choice_members(
    collection: &CodexLocalAccessCollection,
    key_id: &str,
) -> Option<Vec<String>> {
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return None;
    }
    let mut ids = if collection.api_keys.is_empty() && key_id == NATIVE_PRIMARY_CALLER {
        collection.account_ids.clone()
    } else {
        let key = collection.api_keys.iter().find(|key| {
            key.enabled && !key.key.trim().is_empty() && key.id == key_id
        })?;
        if key.provider_gateway.is_some() || key.workbuddy_delegate.is_some() {
            return None;
        }
        effective_api_key_account_ids(collection, key)
    };
    let mut seen = HashSet::new();
    ids.retain(|id| !is_hidden_chatgpt_plan_member(id) && seen.insert(id.clone()));
    Some(ids)
}

pub(crate) fn injection_display_read_account(data_dir: &Path, id: &str) -> Option<CodexAccount> {
    if id.is_empty()
        || id.len() > 256
        || matches!(id, "." | "..")
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return None;
    }
    // A stale collection must not count an account whose detail remains after
    // deletion. Presence/error is unknown here; this reader never repairs it.
    let tombstone = data_dir
        .join("codex_account_tombstones")
        .join(format!("{id}.json"));
    match fs::symlink_metadata(&tombstone) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Ok(metadata) if metadata.is_file() && metadata.len() <= 4096 => {
            let state: Value = serde_json::from_str(&fs::read_to_string(tombstone).ok()?).ok()?;
            if state.get("deleted").and_then(Value::as_bool)? {
                return None;
            }
        }
        _ => return None,
    }
    let path = data_dir.join("codex_accounts").join(format!("{id}.json"));
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > INJECTION_DISPLAY_ACCOUNT_FILE_LIMIT {
        return None;
    }
    let key_path = data_dir.join("secure-account-storage.key");
    match fs::symlink_metadata(&key_path) {
        Ok(metadata)
            if !metadata.is_file() || metadata.len() > INJECTION_DISPLAY_KEY_FILE_LIMIT =>
        {
            return None;
        }
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return None,
        _ => {}
    }
    let value = crate::modules::secure_account_storage::read_account_file_readonly::<Value>(
        &path, &key_path,
    )
    .ok()?;
    // The normal loader may infer or migrate legacy authentication metadata.
    // A read-only counter must not turn an absent auth mode into OAuth/zero.
    value.get("auth_mode")?.as_str()?;
    let account: CodexAccount = serde_json::from_value(value).ok()?;
    (account.id == id).then_some(account)
}

#[cfg(test)]
mod injection_acp_member_tests {
    use super::*;

    #[test]
    fn rejects_non_source_paths_without_treating_them_as_codex_files() {
        for id in [
            "workbuddy-oauth:",
            "workbuddy-oauth:.",
            "antigravity-oauth:..",
            "workbuddy-oauth:a:b",
            "antigravity-oauth:dir/file",
            "workbuddy-oauth:dir\\file",
            "workbuddy-oauth: a",
            "codex_x",
            "other:wb",
        ] {
            assert!(injection_acp_member(id).is_none(), "{id}");
        }
    }

    #[test]
    fn scoped_pool_count_and_refresh_ignore_paused_members_and_foreign_keys() {
        let data = tempfile::tempdir().unwrap();
        let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled":true,"port":1024,"apiKey":"legacy",
            "accountIds":["workbuddy-oauth:wb","antigravity-oauth:ag","codex_missing","workbuddy-oauth:off"],
            "pausedAccountIds":["workbuddy-oauth:off","codex_missing"],"createdAt":1,"updatedAt":1,
            "apiKeys":[
                {"id":"all","key":"primary","label":"a"},
                {"id":"single","key":"limited","label":"s","inheritAccountPool":false,
                 "accountIds":["antigravity-oauth:ag","workbuddy-oauth:off"]},
                {"id":"blank","key":"empty","label":"e","inheritAccountPool":false,"accountIds":[]},
                {"id":"inactive","key":"disabled","label":"d","enabled":false}
            ]
        })).unwrap();
        assert_eq!(
            injection_account_ids_for_bearer(&collection, "primary").unwrap(),
            ["workbuddy-oauth:wb", "antigravity-oauth:ag"]
        );
        assert_eq!(
            injection_account_ids_for_bearer(&collection, "limited").unwrap(),
            ["antigravity-oauth:ag"]
        );
        assert_eq!(
            injection_account_ids_for_bearer(&collection, "empty"),
            Some(vec![])
        );
        for bearer in ["legacy", "foreign", "disabled", ""] {
            assert_eq!(injection_account_ids_for_bearer(&collection, bearer), None);
        }
        assert_eq!(
            injection_gpt_api_key_account_count_for_bearer(&collection, "primary", data.path()),
            Some(0)
        );
        assert_eq!(
            injection_gpt_api_key_account_count(&collection, "all", data.path()),
            Some(0)
        );
        // An actual missing Codex file still means unknown.
        collection.paused_account_ids.clear();
        assert_eq!(
            injection_gpt_api_key_account_count(&collection, "all", data.path()),
            None
        );
    }
}
