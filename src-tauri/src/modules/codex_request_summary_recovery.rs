//! Recover only confirmed historical quota reroutes. The regular background
//! scheduler serializes this with identity repair and yields between batches.
use super::*;

pub(super) fn repair_batch(conn: &Connection) -> Result<bool, String> {
    if !repair_quota_batch(conn)? {
        return Ok(false);
    }
    repair_usage_status_batch(conn)
}

fn repair_quota_batch(conn: &Connection) -> Result<bool, String> {
    if !table_exists(conn, "request_display_summaries")?
        || !columns(conn, "request_diagnostics")?.contains("attempts_json")
    {
        return Ok(true);
    }
    const VERSION: i64 = 2;
    const ROWS: usize = crate::modules::background_maintenance::BATCH_BYTES as usize
        / (MAX_DISPLAY_BYTES + MAX_ATTEMPTS_BYTES);
    let repair = || -> rusqlite::Result<bool> {
        // Versions 1 and 2 have independent cursors. Reuse the existing high
        // water mark mechanism even when the old identity columns are absent.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS request_summary_session_repair (
            version INTEGER PRIMARY KEY,cursor INTEGER NOT NULL,high_water INTEGER NOT NULL,
            complete INTEGER NOT NULL);",
        )?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO request_summary_session_repair
             SELECT ?1,0,COALESCE(MAX(log_id),0),0 FROM request_display_summaries",
            [VERSION],
        )?;
        let (cursor, high, done): (i64, i64, bool) = tx.query_row(
            "SELECT cursor,high_water,complete FROM request_summary_session_repair WHERE version=?1",
            [VERSION], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        )?;
        if done {
            return Ok(true);
        }
        let mut select = tx.prepare(
            "SELECT s.log_id,
                CASE WHEN s.dispatched=1 AND length(CAST(s.data_json AS BLOB))<=?3 THEN s.data_json END,
                CASE WHEN s.dispatched=1 AND length(CAST(d.attempts_json AS BLOB))<=?4 THEN d.attempts_json END
             FROM request_display_summaries s LEFT JOIN request_diagnostics d ON d.request_id=s.request_id
             WHERE s.log_id>?1 AND s.log_id<=?2 ORDER BY s.log_id LIMIT ?5")?;
        let mut rows = select.query(params![
            cursor,
            high,
            MAX_DISPLAY_BYTES,
            MAX_ATTEMPTS_BYTES,
            ROWS.min(crate::modules::background_maintenance::BATCH_ROWS)
        ])?;
        let mut next = high;
        let mut changes = Vec::new();
        while let Some(row) = rows.next()? {
            next = row.get(0)?;
            let (Ok(display), Ok(attempts)) = (row.get_ref(1)?.as_str(), row.get_ref(2)?.as_str())
            else {
                continue;
            };
            let Ok(mut data) = serde_json::from_str::<Value>(display) else {
                continue;
            };
            if data.get("quotaRouteRecovered").is_some()
                || data["success"] != true
                || !quota_route_recovered(true, &actual_attempts(attempts))
            {
                continue;
            }
            data["quotaRouteRecovered"] = json!(true);
            data["recovered"] = json!(true);
            if let Ok(encoded) = encode_display_data(&data) {
                changes.push((next, encoded));
            }
        }
        drop(rows);
        drop(select);
        for (id, value) in changes {
            tx.execute(
                "UPDATE request_display_summaries SET data_json=?1 WHERE log_id=?2",
                params![value, id],
            )?;
        }
        tx.execute(
            "UPDATE request_summary_session_repair SET cursor=?1,complete=?2 WHERE version=?3",
            params![next, next >= high, VERSION],
        )?;
        tx.commit()?;
        Ok(next >= high)
    };
    repair().map_err(|err| err.to_string())
}

/// Backfill `usageStatus` into summaries written before the field existed,
/// deriving it from the recorded breakdown so old handoff rows stop showing
/// a measured zero in the injected dialog.
fn repair_usage_status_batch(conn: &Connection) -> Result<bool, String> {
    if !table_exists(conn, "request_display_summaries")? {
        return Ok(true);
    }
    const VERSION: i64 = 3;
    let logs = columns(conn, "request_logs")?;
    let usage_columns = usage_status_columns(&logs);
    let repair = || -> rusqlite::Result<bool> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS request_summary_session_repair (
            version INTEGER PRIMARY KEY,cursor INTEGER NOT NULL,high_water INTEGER NOT NULL,
            complete INTEGER NOT NULL);",
        )?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO request_summary_session_repair
             SELECT ?1,0,COALESCE(MAX(log_id),0),0 FROM request_display_summaries",
            [VERSION],
        )?;
        let (cursor, high, done): (i64, i64, bool) = tx.query_row(
            "SELECT cursor,high_water,complete FROM request_summary_session_repair WHERE version=?1",
            [VERSION], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        )?;
        if done {
            return Ok(true);
        }
        let join = if logs.is_empty() {
            ""
        } else {
            "LEFT JOIN request_logs l ON l.id=s.log_id"
        };
        let sql = format!(
            "SELECT s.log_id,
                CASE WHEN length(CAST(s.data_json AS BLOB))<=?3 THEN s.data_json END,
                {usage_columns}
             FROM request_display_summaries s {join}
             WHERE s.log_id>?1 AND s.log_id<=?2 ORDER BY s.log_id LIMIT ?4"
        );
        let mut select = tx.prepare(&sql)?;
        let mut rows = select.query(params![
            cursor,
            high,
            MAX_DISPLAY_BYTES,
            crate::modules::background_maintenance::BATCH_ROWS
        ])?;
        let mut next = high;
        let mut changes = Vec::new();
        while let Some(row) = rows.next()? {
            next = row.get(0)?;
            let Ok(display) = row.get_ref(1)?.as_str() else {
                continue;
            };
            let Ok(mut data) = serde_json::from_str::<Value>(display) else {
                continue;
            };
            if data.get("usageStatus").is_some() {
                continue;
            }
            let tokens = ["inputTokens", "outputTokens", "totalTokens"]
                .map(|name| data[name].as_i64());
            data["usageStatus"] = json!(usage_status(
                data["accountId"].as_str(),
                row.get::<_, Option<i64>>(2)? == Some(1),
                row.get::<_, Option<String>>(3)?.as_deref(),
                row.get::<_, Option<i64>>(4)? == Some(1),
                tokens,
            ));
            if let Ok(encoded) = encode_display_data(&data) {
                changes.push((next, encoded));
            }
        }
        drop(rows);
        drop(select);
        for (id, value) in changes {
            tx.execute(
                "UPDATE request_display_summaries SET data_json=?1 WHERE log_id=?2",
                params![value, id],
            )?;
        }
        tx.execute(
            "UPDATE request_summary_session_repair SET cursor=?1,complete=?2 WHERE version=?3",
            params![next, next >= high, VERSION],
        )?;
        tx.commit()?;
        Ok(next >= high)
    };
    repair().map_err(|err| err.to_string())
}

#[test]
fn legacy_summary_repairs_rate_recovery_from_bounded_verified_attempts() {
    let conn = Connection::open_in_memory().unwrap();
    ensure_schema(&conn).unwrap();
    conn.execute_batch(
        "
        CREATE TABLE request_diagnostics(request_id TEXT PRIMARY KEY, attempts_json TEXT,
            client_identity_captured INTEGER, client_session_id TEXT, client_thread_id TEXT);
        CREATE TABLE request_summary_session_repair (
            version INTEGER PRIMARY KEY,cursor INTEGER,high_water INTEGER,complete INTEGER);
        INSERT INTO request_summary_session_repair VALUES(1,5,5,1);
    ",
    )
    .unwrap();
    for id in 1..=40 {
        let transport = if id == 2 { "preflight" } else { "http" };
        let attempts = json!([
            {"accountId":"a","transport":transport,"status":429,"sequence":1},
            {"accountId":"b","transport":"http","status":200,"sequence":2}
        ]);
        let payload = json!({"success": id != 3, "recovered": id == 5, "untouched":id});
        conn.execute(
            "INSERT INTO request_display_summaries
            (log_id,request_id,timestamp,api_key_id,client_instance_id,dispatched,data_json)
            VALUES(?1,?2,1,'k','i',1,?3)",
            params![id, id.to_string(), payload.to_string()],
        )
        .unwrap();
        if id != 5 {
            let raw = if id == 4 {
                "x".repeat(65537)
            } else {
                attempts.to_string()
            };
            conn.execute(
                "INSERT INTO request_diagnostics(request_id,attempts_json)
                VALUES(?1,?2)",
                params![id.to_string(), raw],
            )
            .unwrap();
        }
    }
    for _ in 0..12 {
        if repair_session_scope_batch(&conn).unwrap() {
            break;
        }
    }
    let row = |id: i64| -> Value {
        let raw = conn
            .query_row(
                "SELECT data_json FROM request_display_summaries WHERE log_id=?1",
                [id],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    };
    for id in [1, 40] {
        assert_eq!(row(id)["quotaRouteRecovered"], true);
        assert_eq!(row(id)["recovered"], true);
        assert_eq!(row(id)["untouched"], id);
    }
    for id in [2, 3, 4, 5] {
        assert_ne!(row(id)["quotaRouteRecovered"], true);
    }
    assert_eq!(row(5)["recovered"], true);
    let before = conn.total_changes();
    assert!(repair_session_scope_batch(&conn).unwrap());
    assert_eq!(before, conn.total_changes());
}

#[test]
fn legacy_summary_backfills_usage_status_from_recorded_breakdown() {
    let conn = Connection::open_in_memory().unwrap();
    ensure_schema(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE request_logs(id INTEGER PRIMARY KEY, token_breakdown_json TEXT);
         INSERT INTO request_logs VALUES
           (1,'{\"quality\":\"unknown\",\"acp\":{\"tool_handoff\":true}}'),
           (2,'{\"quality\":\"complete\"}');",
    )
    .unwrap();
    for (id, payload) in [
        (1, json!({"accountId":"antigravity-oauth:example","inputTokens":0,"outputTokens":0,"totalTokens":0})),
        (2, json!({"accountId":"antigravity-oauth:example","inputTokens":0,"outputTokens":0,"totalTokens":0})),
        (3, json!({"accountId":"antigravity-oauth:example","inputTokens":0,"outputTokens":0,"totalTokens":0,"usageStatus":"turn"})),
    ] {
        conn.execute(
            "INSERT INTO request_display_summaries
             (log_id,request_id,timestamp,api_key_id,client_instance_id,dispatched,data_json)
             VALUES(?1,?2,1,'k','i',1,?3)",
            params![id, id.to_string(), payload.to_string()],
        )
        .unwrap();
    }
    for _ in 0..12 {
        if repair_session_scope_batch(&conn).unwrap() {
            break;
        }
    }
    let status = |id: i64| -> Value {
        let raw: String = conn
            .query_row(
                "SELECT data_json FROM request_display_summaries WHERE log_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<Value>(&raw).unwrap()["usageStatus"].clone()
    };
    assert_eq!(status(1), "turn");
    assert_eq!(status(2), Value::Null);
    assert_eq!(status(3), "turn");
}
