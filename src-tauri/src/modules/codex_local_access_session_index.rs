// A small query projection independent of diagnostic bodies. New and updated
// diagnostics maintain it in the same SQLite statement; deletes retain the
// previous retention semantics. Historical rows are filled in bounded batches.
fn ensure_session_query_index(conn: &Connection) -> Result<(), SqliteError> {
    if !diagnostics_table_exists(conn)? {
        return Ok(());
    }
    let present: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('request_diagnostics') WHERE name='client_thread_id')", [], |r| r.get(0))?;
    if !present {
        return Ok(());
    }
    conn.execute_batch("CREATE TABLE IF NOT EXISTS request_session_lookup (
        request_id TEXT PRIMARY KEY, effective_session_id TEXT COLLATE NOCASE NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_request_session_lookup ON request_session_lookup(effective_session_id COLLATE NOCASE,request_id);
        CREATE TABLE IF NOT EXISTS request_session_migration (id INTEGER PRIMARY KEY CHECK(id=1),cursor INTEGER NOT NULL DEFAULT 0,complete INTEGER NOT NULL DEFAULT 0);
        INSERT OR IGNORE INTO request_session_migration(id) VALUES(1);")?;
    for (name, operation) in [
        ("insert", "INSERT"),
        (
            "update",
            "UPDATE OF client_identity_captured,client_thread_id,client_session_id",
        ),
    ] {
        conn.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS request_session_{name} AFTER {operation} ON request_diagnostics BEGIN
            DELETE FROM request_session_lookup WHERE request_id=NEW.request_id;
            INSERT INTO request_session_lookup(request_id,effective_session_id)
            SELECT NEW.request_id,COALESCE(NULLIF(NEW.client_thread_id,''),NULLIF(NEW.client_session_id,''))
            WHERE NEW.client_identity_captured=1 AND COALESCE(NULLIF(NEW.client_thread_id,''),NULLIF(NEW.client_session_id,'')) IS NOT NULL;
            END;"))?;
    }
    conn.execute_batch("CREATE TRIGGER IF NOT EXISTS request_session_delete AFTER DELETE ON request_diagnostics BEGIN
        DELETE FROM request_session_lookup WHERE request_id=OLD.request_id;
        END;")?;
    Ok(())
}

fn session_query_index_ready(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT complete FROM request_session_migration WHERE id=1",
        [],
        |r| r.get::<_, bool>(0),
    )
    .unwrap_or(false)
}

fn backfill_session_query_index(conn: &Connection) -> Result<bool, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let (cursor, complete): (i64, bool) = tx
        .query_row(
            "SELECT cursor,complete FROM request_session_migration WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    if complete {
        return Ok(true);
    }
    let next: Option<i64> = tx.query_row("SELECT MAX(rowid) FROM (SELECT rowid FROM request_diagnostics WHERE rowid>?1 ORDER BY rowid LIMIT 32)", [cursor], |r| r.get(0)).map_err(|e| e.to_string())?;
    if let Some(next) = next {
        tx.execute("INSERT OR REPLACE INTO request_session_lookup(request_id,effective_session_id)
            SELECT request_id,COALESCE(NULLIF(client_thread_id,''),NULLIF(client_session_id,'')) FROM request_diagnostics
            WHERE rowid>?1 AND rowid<=?2 AND client_identity_captured=1
            AND COALESCE(NULLIF(client_thread_id,''),NULLIF(client_session_id,'')) IS NOT NULL", params![cursor,next]).map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE request_session_migration SET cursor=?1 WHERE id=1",
            [next],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "UPDATE request_session_migration SET complete=1 WHERE id=1",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(next.is_none())
}

fn schedule_session_query_backfill() {
    let Ok(path) = local_access_logs_db_path() else {
        return;
    };
    crate::modules::background_maintenance::schedule(
        format!("request-sessions:{}", path.display()),
        move || {
            let Ok(_guard) = local_access_logs_db_write_lock().try_lock() else {
                return Ok(false);
            };
            let conn =
                Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
                    .map_err(|e| e.to_string())?;
            conn.busy_timeout(Duration::from_millis(10))
                .map_err(|e| e.to_string())?;
            with_request_log_sql_budget(
                &conn,
                crate::modules::background_maintenance::BATCH_TIME,
                || backfill_session_query_index(&conn),
            )
        },
    );
}
