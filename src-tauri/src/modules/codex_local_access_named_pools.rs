use crate::models::codex_local_access::CodexLocalAccessAccountPool;

/// Materialize pool membership into the ordinary per-key routing scope.
/// The gateway and downgrade paths can use account_ids without resolving a name.
fn apply_named_account_pool_scopes(collection: &mut CodexLocalAccessCollection) -> bool {
    let pools = &collection.account_pools;
    let mut changed = false;
    for key in &mut collection.api_keys {
        let Some(pool_id) = key.account_pool_id.as_deref() else {
            continue;
        };
        let ids = pools
            .iter()
            .find(|pool| pool.id == pool_id)
            .map_or(&[][..], |pool| pool.account_ids.as_slice());
        if key.inherit_account_pool != Some(false) || key.account_ids != ids {
            key.inherit_account_pool = Some(false);
            key.account_ids = ids.to_vec();
            changed = true;
        }
        let previous = key.priority_account_ids.len();
        key.priority_account_ids.retain(|id| ids.contains(id));
        changed |= previous != key.priority_account_ids.len();
    }
    changed
}

fn save_named_pool_settings_at_path(
    path: &Path,
    fallback: &CodexLocalAccessCollection,
    change: impl FnOnce(&mut CodexLocalAccessCollection) -> Result<(), String>,
) -> Result<CodexLocalAccessCollection, String> {
    let mut published = None;
    update_string_atomic(path, |current| {
        let mut collection = match current {
            Some(raw) => serde_json::from_str::<CodexLocalAccessCollection>(raw)
                .map_err(|error| format!("读取账号池配置失败: {error}"))?,
            None => fallback.clone(),
        };
        normalize_collection_api_keys(&mut collection);
        change(&mut collection)?;
        normalize_collection_api_keys(&mut collection);
        normalize_account_quota_floors(&mut collection);
        collection.account_pool_revision = collection
            .account_pool_revision
            .checked_add(1)
            .ok_or("ACCOUNT_POOL_REVISION_EXHAUSTED")?;
        collection.updated_at = now_ms().max(collection.updated_at);
        let raw = serde_json::to_string_pretty(&collection)
            .map_err(|error| format!("保存账号池配置失败: {error}"))?;
        published = Some(collection);
        Ok(raw)
    })?;
    published.ok_or_else(|| "账号池配置未保存".into())
}

async fn change_named_account_pools(
    change: impl FnOnce(&mut CodexLocalAccessCollection) -> Result<(), String> + Send + 'static,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    tokio::task::spawn_blocking(move || {
        let path = local_access_file_path()?;
        // Serialize the disk transaction and runtime publication. Older full
        // settings snapshots are rejected by the account-pool revision.
        let mut runtime = gateway_runtime().blocking_lock();
        let current = runtime.collection.as_ref().ok_or("本地接入集合尚未创建")?;
        let collection = save_named_pool_settings_at_path(&path, current, change)?;
        let affected_ids: HashSet<String> = current
            .account_ids
            .iter()
            .chain(collection.account_ids.iter())
            .chain(current.account_pools.iter().flat_map(|pool| pool.account_ids.iter()))
            .chain(collection.account_pools.iter().flat_map(|pool| pool.account_ids.iter()))
            .cloned()
            .collect();
        sync_runtime_collection(&mut runtime, collection);
        drop(runtime);
        let accounts: Vec<CodexAccount> = affected_ids
            .iter()
            .filter_map(|id| codex_account::load_account(id))
            .collect();
        let mut runtime = gateway_runtime().blocking_lock();
        sync_runtime_quota_cooldowns(&mut runtime, &accounts, now_ms());
        Ok::<_, String>(())
    })
    .await
    .map_err(|error| error.to_string())??;
    emit_local_access_state_updated();
    // The native request handler reads the published collection on each request.
    snapshot_state_without_gateway_reload().await
}

fn upsert_named_account_pool(
    collection: &mut CodexLocalAccessCollection,
    pool_id: Option<&str>,
    label: &str,
    account_ids: Vec<String>,
) -> Result<(), String> {
    upsert_named_account_pool_with_quota_floor(collection, pool_id, label, account_ids, None)
}

fn upsert_named_account_pool_with_quota_floor(
    collection: &mut CodexLocalAccessCollection,
    pool_id: Option<&str>,
    label: &str,
    account_ids: Vec<String>,
    default_account_quota_floor: Option<CodexLocalAccessQuotaFloors>,
) -> Result<(), String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("请输入账号池名称".into());
    }
    if let Some(floors) = default_account_quota_floor {
        validate_quota_floors(floors)?;
    }
    let mut pool = CodexLocalAccessAccountPool {
        id: String::new(),
        label: label.to_owned(),
        account_ids: normalize_account_id_list(account_ids),
        default_account_quota_floor: default_account_quota_floor
            .and_then(CodexLocalAccessQuotaFloors::normalized),
    };
    if let Some(id) = pool_id {
        let existing = collection
            .account_pools
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or("账号池不存在")?;
        pool.id = existing.id.clone();
        *existing = pool;
    } else {
        pool.id = uuid::Uuid::new_v4().to_string();
        collection.account_pools.push(pool);
    }
    Ok(())
}

fn add_key_with_named_account_pool(
    collection: &mut CodexLocalAccessCollection,
    label: Option<&str>,
    pool_id: &str,
) -> Result<(), String> {
    let pool = collection
        .account_pools
        .iter()
        .find(|pool| pool.id == pool_id)
        .ok_or("账号池不存在")?;
    let mut key = build_local_access_api_key(label);
    key.account_pool_id = Some(pool.id.clone());
    key.inherit_account_pool = Some(false);
    key.account_ids.clone_from(&pool.account_ids);
    collection.api_keys.push(key);
    Ok(())
}

fn delete_named_account_pool(
    collection: &mut CodexLocalAccessCollection,
    pool_id: &str,
) -> Result<(), String> {
    let index = collection
        .account_pools
        .iter()
        .position(|pool| pool.id == pool_id)
        .ok_or("账号池不存在")?;
    collection.account_pools.remove(index);
    for key in &mut collection.api_keys {
        if key.account_pool_id.as_deref() == Some(pool_id) {
            // Keep the last explicit scope, including if the pool was empty.
            key.account_pool_id = None;
        }
    }
    Ok(())
}

pub async fn save_local_access_account_pool(
    pool_id: Option<String>,
    label: String,
    account_ids: Vec<String>,
    default_account_quota_floor: Option<CodexLocalAccessQuotaFloors>,
) -> Result<CodexLocalAccessState, String> {
    change_named_account_pools(move |collection| {
        upsert_named_account_pool_with_quota_floor(
            collection,
            pool_id.as_deref(),
            &label,
            account_ids,
            default_account_quota_floor,
        )
    })
    .await
}

pub async fn delete_local_access_account_pool(
    pool_id: String,
) -> Result<CodexLocalAccessState, String> {
    change_named_account_pools(move |collection| delete_named_account_pool(collection, &pool_id))
        .await
}

pub async fn create_local_access_api_key_in_pool(
    label: Option<String>,
    pool_id: String,
) -> Result<CodexLocalAccessState, String> {
    change_named_account_pools(move |collection| {
        add_key_with_named_account_pool(collection, label.as_deref(), &pool_id)
    })
    .await
}

pub async fn detach_local_access_api_key_from_pool(
    key_id: String,
) -> Result<CodexLocalAccessState, String> {
    change_named_account_pools(move |collection| {
        let key = collection
            .api_keys
            .iter_mut()
            .find(|key| key.id == key_id)
            .ok_or("API Key 不存在")?;
        key.account_pool_id = None;
        Ok(())
    })
    .await
}
