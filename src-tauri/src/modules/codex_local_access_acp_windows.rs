//! Use the last measured ACP window for this exact source and native model.
//! Reuse existing request history on restart. No transcript or second log.
use super::*;

type Windows = HashMap<String, HashMap<String, i64>>;
static WINDOWS: std::sync::LazyLock<Mutex<Windows>> = std::sync::LazyLock::new(Default::default);
static RESTORED: OnceLock<()> = OnceLock::new();

fn is_source(account: &str) -> bool {
    account.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
        || account.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
}

pub(super) fn observe(account: &str, model: &str, usage: &Value) {
    if !is_source(account) || model.is_empty() {
        return;
    }
    if let Some(size) = usage["acp"]["context_window"].as_i64().filter(|v| *v > 0) {
        WINDOWS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(account.to_owned())
            .or_default()
            .insert(model.to_owned(), size);
    }
}

pub(super) fn effective(account: &str, model: &AcpPoolModel) -> Option<i64> {
    WINDOWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(account)
        .and_then(|models| models.get(&model.id))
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

/// Runs on a catalog writer / blocking worker. Never hold the live cache
/// mutex across SQLite I/O or replace newer observations with older rows.
pub(super) fn restore() {
    RESTORED.get_or_init(|| {
        let Ok(path) = local_access_logs_db_path() else {
            return;
        };
        if !path.is_file() {
            return;
        }
        let result = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .and_then(|conn| {
                conn.busy_timeout(Duration::from_millis(50))?;
                recent_windows(&conn)
            });
        match result {
            Ok(entries) => {
                let mut map = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
                for (account, windows) in entries {
                    let active = map.entry(account).or_default();
                    for (model, size) in windows {
                        active.entry(model).or_insert(size);
                    }
                }
            }
            Err(error) => logger::log_warn(&format!(
                "[ACP] Failed to restore recent context windows: {error}"
            )),
        }
    });
}

pub(super) async fn warm() {
    if RESTORED.get().is_none() {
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
        append_acp_pool_catalog(&mut catalog, &pool, None);
        assert_eq!(catalog["models"][0]["context_window"], 960000);
        assert_eq!(catalog["data"][0]["context_window"], 960000);
        let mut key = build_local_access_api_key(None);
        key.inherit_account_pool = Some(false);
        key.account_ids = vec![first.into()];
        append_acp_pool_catalog(&mut catalog, &pool, Some(&key));
        assert_eq!(catalog["models"][0]["context_window"], 1000000);
        assert_eq!(catalog["models"][0]["auto_compact_token_limit"], 900000);
        apply(first, &mut models);
        let mut direct = acp_desktop_model_catalog(WORKBUDDY_ACP_PREFIX, &models);
        assert_eq!(direct["models"][0]["context_window"], 1000000);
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
