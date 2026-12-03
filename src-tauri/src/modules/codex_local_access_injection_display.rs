// Display-only helpers for the injected usage dialog. Call on a blocking worker;
// these helpers never prepare routes, refresh credentials or migrate account files.
const INJECTION_DISPLAY_ACCOUNT_FILE_LIMIT: u64 = 4 * 1024 * 1024;
const INJECTION_DISPLAY_KEY_FILE_LIMIT: u64 = 4096;

/// Authenticate the exact profile bearer without requiring a request-log database.
/// A legacy primary key inherits the global pool only when no client keys exist.
pub(crate) fn injection_gpt_api_key_account_count_for_bearer(
    collection: &CodexLocalAccessCollection,
    bearer: &str,
    data_dir: &Path,
) -> Option<i64> {
    if bearer.trim().is_empty() {
        return None;
    }
    if let Some(key) = collection.api_keys.iter().find(|key| key.key == bearer) {
        if !key.enabled {
            return None;
        }
        return injection_display_count_in_dir(
            data_dir,
            effective_api_key_account_ids(collection, key),
        );
    }
    if collection.api_keys.is_empty() && collection.api_key == bearer {
        return injection_display_count_in_dir(data_dir, collection.account_ids.clone());
    }
    None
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
    Some(effective_api_key_account_ids(collection, key))
}

fn injection_display_count_in_dir(data_dir: &Path, ids: Vec<String>) -> Option<i64> {
    let mut seen = HashSet::new();
    let mut count = 0i64;
    for id in ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        let account = injection_display_read_account(data_dir, &id)?;
        if account.is_api_key_auth() && account_provides_gpt_models(&account) {
            count += 1;
        }
    }
    Some(count)
}

fn injection_display_read_account(data_dir: &Path, id: &str) -> Option<CodexAccount> {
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
            if state.get("deleted").and_then(Value::as_bool)? { return None; }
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
