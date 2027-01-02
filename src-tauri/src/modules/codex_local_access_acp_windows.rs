//! Use the last measured ACP window for this exact source and native model.
//! Only the latest capacity per source/model survives request-log rotation.
use super::*;

type Windows = HashMap<String, HashMap<String, i64>>;
static WINDOWS: std::sync::LazyLock<Mutex<Windows>> = std::sync::LazyLock::new(Default::default);
static RESTORED: AtomicBool = AtomicBool::new(false);

fn is_source(account: &str) -> bool {
    account.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
        || account.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
}

// A public model slug and its native ID refer to the same model. Never join
// by display name, reasoning tier or a different provider's namespace.
fn native_id<'a>(account: &str, model: &'a str) -> &'a str {
    let prefix = if account.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX) {
        ANTIGRAVITY_ACP_PREFIX
    } else {
        WORKBUDDY_ACP_PREFIX
    };
    model.strip_prefix(prefix).unwrap_or(model)
}

pub(super) fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS acp_context_windows_v1 (
        account TEXT NOT NULL, model TEXT NOT NULL, capacity INTEGER NOT NULL,
        sample_id INTEGER NOT NULL, PRIMARY KEY(account,model)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS acp_window_backfill_v1 (
        singleton INTEGER PRIMARY KEY, cursor INTEGER NOT NULL);",
    )
}

fn store(
    conn: &Connection,
    id: i64,
    account: &str,
    model: &str,
    size: i64,
) -> rusqlite::Result<bool> {
    let model = native_id(account, model);
    if !is_source(account) || model.is_empty() || size <= 0 {
        return Ok(false);
    }
    Ok(conn.execute(
        "INSERT INTO acp_context_windows_v1(account,model,capacity,sample_id)
        VALUES(?1,?2,?3,?4) ON CONFLICT(account,model) DO UPDATE SET
        capacity=excluded.capacity,sample_id=excluded.sample_id
        WHERE excluded.sample_id > sample_id",
        params![account, model, size, id],
    )? > 0)
}

// Called immediately after INSERT OR IGNORE, inside the request transaction.
// An ignored duplicate must never inherit last_insert_rowid from another row.
pub(super) fn record_insert(
    conn: &Connection,
    event: &CodexLocalAccessUsageEvent,
) -> rusqlite::Result<()> {
    if !event.success || !is_source(&event.account_id) || conn.changes() == 0 {
        return Ok(());
    }
    if let Some(size) = event
        .token_breakdown
        .as_ref()
        .and_then(|b| b.acp.as_ref())
        .and_then(|a| a.context_window)
        .and_then(|n| i64::try_from(n).ok())
    {
        store(
            conn,
            conn.last_insert_rowid(),
            &event.account_id,
            &event.model_id,
            size,
        )?;
    }
    Ok(())
}

fn snapshots(conn: &Connection) -> rusqlite::Result<Windows> {
    let mut result = Windows::new();
    let mut stmt = conn.prepare("SELECT account,model,capacity FROM acp_context_windows_v1")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        result
            .entry(row.get(0)?)
            .or_default()
            .insert(row.get(1)?, row.get(2)?);
    }
    Ok(result)
}

// Descend from a fixed high-water mark so recent models become usable first.
// At most 256 primary keys, 32 payloads of <=16 KiB, one short transaction.
// Zero is the durable completion marker. The cursor commits with the samples.
fn backfill(conn: &Connection) -> rusqlite::Result<(bool, Windows)> {
    let tx = conn.unchecked_transaction()?;
    ensure_schema(&tx)?;
    tx.execute(
        "INSERT OR IGNORE INTO acp_window_backfill_v1
         VALUES(1,(SELECT coalesce(max(id),0) FROM request_logs))",
        [],
    )?;
    let cursor: i64 = tx.query_row(
        "SELECT cursor FROM acp_window_backfill_v1 WHERE singleton=1",
        [],
        |r| r.get(0),
    )?;
    let mut changes = Windows::new();
    if cursor == 0 {
        return Ok((true, changes));
    }
    let upper: i64 = tx.query_row(
        "SELECT coalesce(max(id),0) FROM request_logs WHERE id<=?1",
        [cursor],
        |r| r.get(0),
    )?;
    let mut next = (upper - 256).max(0);
    {
        let mut stmt = tx.prepare(
            "SELECT id, account_id, model_id, token_breakdown_json
        FROM request_logs NOT INDEXED WHERE id>?1 AND id<=?2 AND success=1
        AND (account_id GLOB 'workbuddy-oauth:*' OR account_id GLOB 'antigravity-oauth:*')
        AND length(CAST(token_breakdown_json AS BLOB)) BETWEEN 1 AND 16384
        ORDER BY id DESC LIMIT 32",
        )?;
        let mut rows = stmt.query(params![next, upper])?;
        let mut count = 0;
        while let Some(row) = rows.next()? {
            count += 1;
            let id: i64 = row.get(0)?;
            if count == 32 {
                next = id - 1;
            }
            let raw: String = row.get(3)?;
            let Some(size) = deserialize_token_breakdown_from_db(&raw)
                .and_then(|b| b.acp?.context_window)
                .and_then(|n| i64::try_from(n).ok())
            else {
                continue;
            };
            let account: String = row.get(1)?;
            let model: String = row.get(2)?;
            if store(&tx, id, &account, &model, size)? {
                let key = native_id(&account, &model).to_owned();
                changes.entry(account).or_default().insert(key, size);
            }
        }
    }
    tx.execute(
        "UPDATE acp_window_backfill_v1 SET cursor=?1 WHERE singleton=1",
        [next],
    )?;
    tx.commit()?;
    Ok((next == 0, changes))
}

fn merge_missing(entries: Windows) -> bool {
    let mut changed = false;
    let mut map = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    for (account, models) in entries {
        let current = map.entry(account).or_default();
        for (model, size) in models {
            current.entry(model).or_insert_with(|| {
                changed = true;
                size
            });
        }
    }
    changed
}

pub(super) fn schedule_backfill() {
    let Ok(path) = local_access_logs_db_path() else {
        return;
    };
    crate::modules::background_maintenance::schedule(
        format!("acp-windows:{}", path.display()),
        move || {
            if !path.is_file() {
                return Ok(true);
            }
            let (done, changes) = {
                let Ok(_guard) = local_access_logs_db_write_lock().try_lock() else {
                    return Ok(false);
                };
                let conn =
                    Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
                        .map_err(|e| e.to_string())?;
                conn.busy_timeout(Duration::from_millis(10))
                    .map_err(|e| e.to_string())?;
                if !request_logs_table_exists(&conn).map_err(|e| e.to_string())? {
                    return Ok(true);
                }
                with_request_log_sql_budget(
                    &conn,
                    crate::modules::background_maintenance::BATCH_TIME,
                    || backfill(&conn).map_err(|e| e.to_string()),
                )?
            };
            if merge_missing(changes) {
                refresh_profiles();
            }
            Ok(done)
        },
    );
}

// The disk catalog is shared with other writers. Only patch capacities in a
// profile still using this exact listener, preserving order and manual overrides.
// Only a busy profile needs a later pass. A mismatched binding, a missing
// catalog or a permanent I/O failure must never start a retry loop.
fn refresh_catalog(profile: &Path, collection: &CodexLocalAccessCollection) -> Result<bool, String> {
    let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    if !path.is_file() {
        return Ok(false);
    }
    let _lease = match codex_account::try_profile_lease(profile, "acp-context-window")? {
        codex_account::ProfileLeaseAttempt::Acquired(lease) => lease,
        codex_account::ProfileLeaseAttempt::Busy(_) => return Ok(true),
    };
    let config =
        std::fs::read_to_string(profile_config_path(profile)).map_err(|e| e.to_string())?;
    let url = build_collection_base_url(collection);
    let active = inspect_local_access_profile_config(&config, &url, &collection.api_key, false)?;
    if !active.token_matched
        || active.model_provider.as_deref() != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        || !profile_base_url_matches(active.base_url.as_deref(), &url)
    {
        return Ok(false);
    }
    let key = collection
        .api_keys
        .iter()
        .find(|k| k.enabled && k.key == collection.api_key);
    let mut sizes = HashMap::<String, i64>::new();
    if let Some((config, catalog)) = key.and_then(|k| {
        Some((
            k.workbuddy_delegate.as_ref()?,
            k.acp_desktop_catalog.as_ref()?,
        ))
    }) {
        let prefix = acp_desktop_model_prefix(config);
        for model in &catalog.models {
            if let Some(size) = effective(&config.provider_account_id, model) {
                sizes.insert(format!("{prefix}{}", model.id).trim().to_ascii_lowercase(), size);
            }
        }
    } else {
        for (slug, member, model) in acp_pool_display_models(collection, key) {
            if let Some(size) = effective(member, model) {
                sizes
                    .entry(slug.trim().to_ascii_lowercase())
                    .and_modify(|s| *s = (*s).min(size))
                    .or_insert(size);
            }
        }
    }
    if sizes.is_empty() {
        return Ok(false);
    }
    let overrides = codex_account::read_enabled_profile_model_definitions(profile)?;
    let mut changed = false;
    crate::modules::atomic_write::update_existing_string_atomic(
        &path,
        crate::modules::codex_model_catalog::MAX_CATALOG_BYTES,
        |raw| {
            let mut catalog: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
            let before = catalog.clone();
            for row in catalog.get_mut("models").and_then(Value::as_array_mut).into_iter().flatten() {
                let capacity = row["slug"].as_str()
                    .and_then(|id| sizes.get(&id.trim().to_ascii_lowercase())).copied();
                apply_acp_window(row, capacity);
            }
            codex_account::apply_model_context_config_to_catalog(&mut catalog, &overrides);
            changed = before != catalog;
            if changed {
                serde_json::to_string_pretty(&catalog)
                    .map(Some)
                    .map_err(|e| e.to_string())
            } else {
                Ok(None)
            }
        },
    )?;
    if changed {
        invalidate_codex_model_cache(profile)?;
        crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)?;
    }
    Ok(false)
}

fn refresh_profiles() {
    #[cfg(not(test))]
    {
        static PENDING: AtomicU64 = AtomicU64::new(0);
        if PENDING.fetch_add(1, Ordering::AcqRel) != 0 {
            return;
        }
        tauri::async_runtime::spawn(async {
            let mut deferred = false;
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let pending = PENDING.load(Ordering::Acquire);
                let hosts = provider_gateway_runtime_store()
                    .lock()
                    .await
                    .values()
                    .filter_map(|r| r.native_binding_source.clone())
                    .collect::<Vec<_>>();
                let global = gateway_runtime()
                    .lock()
                    .await
                    .collection
                    .as_ref()
                    .filter(|c| {
                        c.enabled
                            && c.gateway_mode == CodexLocalAccessGatewayMode::Native
                            && (!c.antigravity_account_models.is_empty()
                                || !c.workbuddy_account_models.is_empty())
                    })
                    .cloned();
                let result = tokio::task::spawn_blocking(move || {
                    let mut busy = false;
                    let mut sync = |profile: &Path, c: &CodexLocalAccessCollection| {
                        match refresh_catalog(profile, c) {
                            Ok(occupied) => busy |= occupied,
                            Err(error) => logger::log_warn(&format!(
                                "[ACP] Context catalog refresh failed: {error}"
                            )),
                        }
                    };
                    for host in hosts.into_iter().filter_map(|source| source.upgrade()) {
                        if let (Some(dir), Some(collection)) =
                            (&host.profile_dir, &host.collection_override)
                        {
                            if collection
                                .api_keys
                                .iter()
                                .any(|k| k.acp_desktop_catalog.is_some())
                            {
                                sync(dir, collection);
                            }
                        }
                    }
                    if let Some(c) = global {
                        for profile in collect_local_access_profile_takeover_dirs() {
                            sync(&profile, &c);
                        }
                    }
                    busy
                })
                .await;
                match result {
                    Ok(true) if !deferred && PENDING.load(Ordering::Acquire) == pending => {
                        // The same capacity won't trigger observe() a second time.
                        // Re-read current bindings after one more coalescing interval.
                        deferred = true;
                        continue;
                    }
                    Err(error) => logger::log_warn(&format!("[ACP] Context refresh task: {error}")),
                    _ => {}
                }
                deferred = false;
                if PENDING.fetch_sub(pending, Ordering::AcqRel) == pending {
                    break;
                }
            }
        });
    }
}

pub(super) fn observe(account: &str, model: &str, usage: &Value) {
    if !is_source(account) || model.is_empty() {
        return;
    }
    if let Some(size) = usage["acp"]["context_window"].as_i64().filter(|v| *v > 0) {
        let previous = WINDOWS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(account.to_owned())
            .or_default()
            .insert(native_id(account, model).to_owned(), size);
        if previous != Some(size) {
            refresh_profiles();
        }
    }
}

pub(super) fn effective(account: &str, model: &AcpPoolModel) -> Option<i64> {
    WINDOWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(account)
        .and_then(|models| models.get(native_id(account, &model.id)))
        .copied()
        .or_else(|| model.context_window.filter(|w| *w > 0))
}

pub(super) fn apply(account: &str, models: &mut [AcpPoolModel]) {
    for model in models {
        model.context_window = effective(account, model);
    }
}

fn recent_windows(conn: &Connection) -> rusqlite::Result<Windows> {
    // Seek by integer primary key. Bound both the rows visited and bytes read,
    // even when no ACP caller appears in the recent request history.
    // NOT INDEXED keeps SQLite on the primary key range rather than using
    // the success index to sort every successful request in the database.
    let mut query = conn.prepare(
        "SELECT account_id, model_id, token_breakdown_json FROM request_logs NOT INDEXED
         WHERE id > (SELECT max(id) FROM request_logs) - 1024
           AND success=1 AND (account_id GLOB ?1 OR account_id GLOB ?2)
           AND length(CAST(token_breakdown_json AS BLOB)) BETWEEN 1 AND 16384
         ORDER BY id DESC",
    )?;
    let mut rows = query.query(params![
        format!("{ANTIGRAVITY_ACP_SOURCE_PREFIX}*"),
        format!("{WORKBUDDY_ACP_SOURCE_PREFIX}*"),
    ])?;
    let mut latest = Windows::new();
    while let Some(row) = rows.next()? {
        let account: String = row.get(0)?;
        let model: String = row.get(1)?;
        let model = native_id(&account, &model).to_owned();
        let known = latest.entry(account).or_default();
        if model.is_empty() || known.contains_key(&model) {
            continue;
        }
        let raw: String = row.get(2)?;
        if let Some(size) = deserialize_token_breakdown_from_db(&raw)
            .and_then(|entry| entry.acp?.context_window)
            .and_then(|size| i64::try_from(size).ok())
            .filter(|size| *size > 0)
        {
            known.insert(model, size);
        }
    }
    Ok(latest)
}

fn load_windows(conn: &Connection) -> rusqlite::Result<Windows> {
    let initialized = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='acp_window_backfill_v1')",
        [], |row| row.get::<_,bool>(0),
    )?;
    if !initialized {
        return recent_windows(conn);
    }
    let mut saved = snapshots(conn)?;
    let complete = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM acp_window_backfill_v1 WHERE cursor=0)",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if !complete {
        for (account, models) in recent_windows(conn)? {
            let entries = saved.entry(account).or_default();
            for (model, capacity) in models {
                entries.entry(model).or_insert(capacity);
            }
        }
    }
    Ok(saved)
}

/// Runs on a catalog writer / blocking worker. Never hold the live cache
/// mutex across SQLite I/O or replace newer observations with older rows.
pub(super) fn restore() {
    static READING: Mutex<()> = Mutex::new(());
    if RESTORED.load(Ordering::Acquire) {
        return;
    }
    let _reader = READING.lock().unwrap_or_else(|e| e.into_inner());
    if RESTORED.load(Ordering::Acquire) {
        return;
    }
    let Ok(path) = local_access_logs_db_path() else {
        return;
    };
    if !path.is_file() {
        return;
    }
    let result = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|conn| {
            conn.busy_timeout(Duration::from_millis(50))?;
            load_windows(&conn)
        });
    match result {
        Ok(entries) => {
            let changed = merge_missing(entries);
            RESTORED.store(true, Ordering::Release);
            if changed {
                refresh_profiles();
            }
        }
        Err(error) => {
            logger::log_warn(&format!("[ACP] Failed to restore context windows: {error}"))
        }
    }
}

pub(super) async fn warm() {
    if !RESTORED.load(Ordering::Acquire) {
        let _ = timeout(
            Duration::from_millis(250),
            tokio::task::spawn_blocking(restore),
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acp_window_restore_is_bounded_and_keeps_the_latest_success_per_source_and_model() {
        let db = Connection::open_in_memory().unwrap();
        db.execute(
            "CREATE TABLE request_logs(id INTEGER PRIMARY KEY,account_id TEXT,model_id TEXT,
            success INTEGER,token_breakdown_json TEXT)",
            [],
        )
        .unwrap();
        for (id, source, model, success, window) in [
            (1, "workbuddy-oauth:a", "old", 1, 100),
            (2000, "workbuddy-oauth:a", "common", 1, 64000),
            (2001, "workbuddy-oauth:a", "common", 1, 1000000),
            (2002, "workbuddy-oauth:a", "common", 0, 42000),
            (2003, "workbuddy-oauth:b", "common", 1, 960000),
            (2004, "antigravity-oauth:a", "common", 1, 1048576),
            (2005, "ordinary", "common", 1, 7000),
        ] {
            db.execute(
                "INSERT INTO request_logs VALUES(?1,?2,?3,?4,?5)",
                params![
                    id,
                    source,
                    model,
                    success,
                    json!({"acp":{"context_window":window}}).to_string()
                ],
            )
            .unwrap();
        }
        let sizes = recent_windows(&db).unwrap();
        assert_eq!(sizes.len(), 3);
        assert_eq!(sizes["workbuddy-oauth:a"].len(), 1);
        assert_eq!(sizes["workbuddy-oauth:a"]["common"], 1000000);
        assert_eq!(sizes["workbuddy-oauth:b"]["common"], 960000);
        assert_eq!(sizes["antigravity-oauth:a"]["common"], 1048576);
    }

    #[test]
    fn acp_window_resumes_old_rows_without_overwriting_live_capacity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("requests.sqlite");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE request_logs(id INTEGER PRIMARY KEY AUTOINCREMENT, account_id TEXT,model_id TEXT,success INTEGER,token_breakdown_json TEXT);").unwrap();
        let account = "antigravity-oauth:history";
        for id in 1..=65 {
            let name = if id == 1 {
                "antigravity/gemini-pro-orchestrator".to_string()
            } else {
                format!("model-{id}")
            };
            db.execute(
                "INSERT INTO request_logs VALUES(?1,?2,?3,1,?4)",
                params![
                    id,
                    account,
                    name,
                    json!({"acp":{"context_window":1048576}}).to_string()
                ],
            )
            .unwrap();
        }
        db.execute_batch("INSERT INTO request_logs VALUES (4000,'ordinary','x',1,'');
            INSERT INTO request_logs VALUES(4001,'antigravity-oauth:history','invalid',1,'not JSON');
            INSERT INTO request_logs VALUES(4002,'antigravity-oauth:history','large',1,zeroblob(17000));").unwrap();
        assert!(!backfill(&db).unwrap().0);
        assert!(!backfill(&db).unwrap().0);
        assert_eq!(snapshots(&db).unwrap()[account].len(), 32);
        drop(db);
        let db = Connection::open(&path).unwrap();
        store(&db, 4003, account, "model-2", 300000).unwrap();
        while !backfill(&db).unwrap().0 {}
        db.execute("DELETE FROM request_logs", []).unwrap();
        let saved = load_windows(&db).unwrap();
        assert_eq!(saved[account]["gemini-pro-orchestrator"], 1048576);
        assert_eq!(saved[account]["model-2"], 300000);
        assert_eq!(saved[account].len(), 65);
        assert_eq!(backfill(&db).unwrap(), (true, Windows::new()));
    }

    #[test]
    fn acp_window_live_event_is_atomic_and_duplicates_do_not_change_it() {
        let db = Connection::open_in_memory().unwrap();
        ensure_schema(&db).unwrap();
        db.execute_batch("CREATE TABLE request_logs(id INTEGER PRIMARY KEY);")
            .unwrap();
        let mut event = CodexLocalAccessUsageEvent {
            account_id: "workbuddy-oauth:live".into(),
            model_id: "workbuddy/hy4std".into(),
            success: true,
            token_breakdown: native_usage_capture(&json!({"acp":{"context_window":960000}}))
                .token_breakdown,
            ..Default::default()
        };
        {
            let tx = db.unchecked_transaction().unwrap();
            tx.execute("INSERT INTO request_logs VALUES (1)", [])
                .unwrap();
            record_insert(&tx, &event).unwrap();
            assert_eq!(snapshots(&tx).unwrap()[&event.account_id]["hy4std"], 960000);
        }
        assert!(snapshots(&db).unwrap().is_empty());
        db.execute("INSERT INTO request_logs VALUES (2)", [])
            .unwrap();
        record_insert(&db, &event).unwrap();
        db.execute("INSERT INTO request_logs VALUES (3)", [])
            .unwrap();
        db.execute("INSERT OR IGNORE INTO request_logs VALUES (2)", [])
            .unwrap();
        event.token_breakdown =
            native_usage_capture(&json!({"acp":{"context_window":42}})).token_breakdown;
        record_insert(&db, &event).unwrap();
        assert_eq!(snapshots(&db).unwrap()[&event.account_id]["hy4std"], 960000);
    }

    #[test]
    fn acp_window_refresh_only_updates_the_attached_catalog_and_preserves_other_models() {
        let temp = tempfile::tempdir().unwrap();
        let profile = temp.path();
        let account = "antigravity-oauth:window-fixture";
        let id = "gemini-pro-orchestrator";
        let slug = format!("antigravity/{id}");
        let mut pool = new_empty_local_access_collection().unwrap();
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        pool.api_key = "fixture-key".into();
        pool.account_ids = vec![account.to_owned()];
        let models = workbuddy_desktop_models(&json!({"models":{"availableModels":[
            {"modelId":id},{"modelId":"gemini-pro-orchestrator-argon","max_output_tokens":32000}
        ]}}));
        pool.antigravity_account_models
            .insert(account.into(), models.clone());
        let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
        let config=format!("model_provider=\"{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}\"\n[model_providers.{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}]\nbase_url=\"{}\"\nexperimental_bearer_token=\"fixture-key\"\n",build_collection_base_url(&pool));
        std::fs::write(profile_config_path(profile), &config).unwrap();
        let initial = json!({"models":[{"slug":slug.to_uppercase(),"context_window":272000,"auto_compact_token_limit":244800},
            {"slug":"antigravity/gemini-pro-orchestrator-argon","context_window":272000},
            {"slug":"workbuddy/other","context_window":12345}]});
        observe(account, id, &json!({"acp":{"context_window":1048576}}));
        for direct in [false, true] {
            if direct {
                let mut key = build_local_access_api_key(None);
                key.key = pool.api_key.clone();
                key.workbuddy_delegate = Some(CodexLocalAccessWorkbuddyDelegate {
                    provider_account_id: account.into(),
                    model_id: id.into(),
                    public_model: slug.clone(),
                    reasoning_effort: "high".into(),
                });
                key.acp_desktop_catalog = Some(AcpDesktopCatalog {
                    revision: 1,
                    models: models.clone(),
                });
                pool.api_keys = vec![key];
                pool.antigravity_account_models.clear();
            }
            std::fs::write(&path, initial.to_string()).unwrap();
            let lease = codex_account::try_acquire_profile_mutation_lease(profile, "instance-start").unwrap();
            assert!(refresh_catalog(profile, &pool).unwrap());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), initial.to_string());
            drop(lease);
            assert!(!refresh_catalog(profile, &pool).unwrap());
            let updated: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let row = &updated["models"][0];
            assert_eq!(row["context_window"], 1048576);
            assert_eq!(row["max_context_window"], 1048576);
            assert_eq!(row["effective_context_window_percent"], 100);
            assert_eq!(row["auto_compact_token_limit"], 943718);
            assert!(row["auto_compact_token_limit"].as_i64().unwrap() > 351892);
            assert_eq!(updated["models"][1], initial["models"][1]);
            assert_eq!(updated["models"][2], initial["models"][2]);
            assert_eq!(
                std::fs::read_to_string(profile_config_path(profile)).unwrap(),
                config
            );
        }
        std::fs::write(&path, initial.to_string()).unwrap();
        std::fs::write(
            profile_config_path(profile),
            config.replace("fixture-key", "changed"),
        )
        .unwrap();
        assert!(!refresh_catalog(profile, &pool).unwrap());
        assert_eq!(std::fs::read_to_string(path).unwrap(), initial.to_string());
    }

    #[test]
    fn acp_window_first_use_accepts_exact_capacity_only() {
        for (entry, expected) in [
            (json!({"contextWindow":"1048576"}), Some(1048576)),
            (json!({"_meta":{"context_length":960000}}), Some(960000)),
            (
                json!({"model_info":{"max_context_window":300000}}),
                Some(300000),
            ),
            (
                json!({"context_window":64000,"max_context_window":1000000}),
                Some(64000),
            ),
            (json!({"max_output_tokens":32000,"context_window":0}), None),
        ] {
            assert_eq!(AcpPoolModel::advertised_window(&entry), expected);
        }
    }

    #[test]
    fn acp_window_catalogs_respect_member_scope_and_explicit_limits() {
        let first = "workbuddy-oauth:window-probe-a";
        let second = "workbuddy-oauth:window-probe-b";
        let mut models = workbuddy_desktop_models(&json!({"models":{"availableModels":[
            {"modelId":"probe","_meta":{"contextWindow":128000}},
            {"modelId":"other","_meta":{"contextWindow":64000}}
        ]}}));
        observe(first, "probe", &json!({"acp":{"context_window":1000000}}));
        observe(second, "probe", &json!({"acp":{"context_window":960000}}));
        observe(first, "probe", &json!({"acp":{"context_window":0}}));
        let mut pool = new_empty_local_access_collection().unwrap();
        pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
        pool.account_ids = vec![first.into(), second.into()];
        for id in &pool.account_ids {
            pool.workbuddy_account_models
                .insert(id.clone(), models.clone());
        }
        let mut catalog = json!({"models":[],"data":[]});
        use crate::modules::codex_native_api::workbuddy_cli::{Binding, TEST_PROFILES};
        let profiles = || vec![Binding::fixture(first), Binding::fixture(second)];
        TEST_PROFILES.sync_scope(profiles(), || append_acp_pool_catalog(&mut catalog, &pool, None));
        assert_eq!(catalog["models"][0]["context_window"], 960000);
        assert_eq!(catalog["data"][0]["context_window"], 960000);
        let mut key = build_local_access_api_key(None);
        key.inherit_account_pool = Some(false);
        key.account_ids = vec![first.into()];
        TEST_PROFILES.sync_scope(profiles(), || append_acp_pool_catalog(&mut catalog, &pool, Some(&key)));
        assert_eq!(catalog["models"][0]["context_window"], 1000000);
        assert_eq!(catalog["models"][0]["auto_compact_token_limit"], 900000);
        apply(first, &mut models);
        let mut direct = acp_desktop_model_catalog(WORKBUDDY_ACP_PREFIX, &models);
        assert_eq!(direct["models"][0]["context_window"], 1000000);
        assert_eq!(direct["models"][0]["effective_context_window_percent"], 100);
        assert_eq!(catalog["models"][0]["effective_context_window_percent"], 100);
        let mut unknown = json!({"context_window":272000});
        apply_acp_window(&mut unknown, None);
        assert!(unknown.get("effective_context_window_percent").is_none());
        assert_eq!(direct["models"][1]["context_window"], 64000);
        for target in [&mut catalog, &mut direct] {
            codex_protocol::apply_model_context_overrides(
                target,
                &[("workbuddy/probe".into(), Some(500000), Some(400000))],
            );
            assert_eq!(target["models"][0]["max_context_window"], 500000);
            assert_eq!(target["models"][0]["auto_compact_token_limit"], 400000);
        }
    }
}
