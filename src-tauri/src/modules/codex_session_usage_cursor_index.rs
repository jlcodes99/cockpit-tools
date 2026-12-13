// The parser checkpoint contains per-source signatures and can be much larger
// than the fields required to decide whether a rollout needs opening.
const CURSOR_INDEX_CURSOR: &str = "checkpoint_index_v1_rowid";
const CURSOR_INDEX_DONE: &str = "checkpoint_index_v1_complete";
const CURSOR_INDEX_BYTES: usize = 2 * 1024 * 1024;

fn ensure_checkpoint_index(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS session_checkpoint_index_v1 (
        file_path TEXT PRIMARY KEY REFERENCES session_parser_checkpoints(file_path) ON DELETE CASCADE,
        complete INTEGER NOT NULL, compressed INTEGER NOT NULL, version INTEGER NOT NULL,
        is_parent INTEGER NOT NULL, byte_offset INTEGER NOT NULL
    );").map_err(|e|e.to_string())
}

fn save_checkpoint_fields(
    conn: &Connection,
    path: &str,
    checkpoint: &ParserCheckpoint,
) -> Result<(), String> {
    conn.execute("INSERT INTO session_checkpoint_index_v1(file_path,complete,compressed,version,is_parent,byte_offset)
        VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(file_path) DO UPDATE SET
        complete=excluded.complete,compressed=excluded.compressed,version=excluded.version,
        is_parent=excluded.is_parent,byte_offset=excluded.byte_offset",
        params![path,checkpoint.complete,checkpoint.compressed,checkpoint.version,
            checkpoint.parent==ParentResolution::Parent,checkpoint.byte_offset]).map_err(|e|e.to_string())?;
    Ok(())
}

fn schedule_checkpoint_index(path: PathBuf) {
    crate::modules::background_maintenance::schedule(
        format!("session-checkpoint-index:{}", path.display()),
        move || {
            let Ok(_guard) = sync_lock().try_lock() else {
                return Ok(false);
            };
            let conn =
                Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
                    .map_err(|e| e.to_string())?;
            conn.busy_timeout(Duration::from_millis(10))
                .map_err(|e| e.to_string())?;
            backfill_checkpoint_index(&conn)
        },
    );
}

fn backfill_checkpoint_index(conn: &Connection) -> Result<bool, String> {
    if get_meta_i64(conn, CURSOR_INDEX_DONE) == Some(1) {
        return Ok(true);
    }
    let cursor = get_meta_i64(conn, CURSOR_INDEX_CURSOR).unwrap_or(0);
    let mut after = cursor;
    let mut bytes = 0;
    let started = Instant::now();
    let mut updates = Vec::new();
    {
        let mut stmt=conn.prepare(
            "SELECT c.rowid, c.file_path, i.file_path IS NULL, length(CAST(c.state AS BLOB))
             FROM session_parser_checkpoints c LEFT JOIN session_checkpoint_index_v1 i USING(file_path)
             WHERE c.rowid>?1 ORDER BY c.rowid LIMIT 32"
        ).map_err(|e|e.to_string())?;
        let mut rows = stmt.query([cursor]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            if after > cursor && started.elapsed() >= Duration::from_millis(24) {
                break;
            }
            let rowid: i64 = row.get(0).map_err(|e| e.to_string())?;
            let missing: bool = row.get(2).map_err(|e| e.to_string())?;
            if missing {
                let size: usize = row.get(3).map_err(|e| e.to_string())?;
                if size <= CURSOR_INDEX_BYTES && bytes + size > CURSOR_INDEX_BYTES {
                    break;
                }
                bytes += size.min(CURSOR_INDEX_BYTES);
                let path: String = row.get(1).map_err(|e| e.to_string())?;
                let state = if size <= CURSOR_INDEX_BYTES {
                    let json: String = conn
                        .query_row(
                            "SELECT state FROM session_parser_checkpoints WHERE rowid=?1",
                            [rowid],
                            |row| row.get(0),
                        )
                        .map_err(|e| e.to_string())?;
                    serde_json::from_str::<ParserCheckpoint>(&json).ok()
                } else {
                    None
                };
                // An unusable checkpoint is explicitly invalid, not a completed
                // zero-offset scan. The normal rewrite path keeps prior events.
                let fields = state.unwrap_or_else(|| ParserCheckpoint {
                    version: 0,
                    ..Default::default()
                });
                updates.push((rowid, path, fields));
            }
            after = rowid;
        }
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for (rowid, path, state) in updates {
        tx.execute("INSERT OR IGNORE INTO session_checkpoint_index_v1
            SELECT file_path,?3,?4,?5,?6,?7 FROM session_parser_checkpoints WHERE rowid=?1 AND file_path=?2",
            params![rowid,path,state.complete,state.compressed,state.version,state.parent==ParentResolution::Parent,state.byte_offset])
            .map_err(|e|e.to_string())?;
    }
    if after == cursor {
        set_meta(&tx, CURSOR_INDEX_DONE, "1")?;
    } else {
        set_meta(&tx, CURSOR_INDEX_CURSOR, &after.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(after == cursor)
}

const INDEXED_CURSORS: &str = "SELECT s.file_path,s.last_modified,s.last_size,s.last_line_offset,
    i.file_path IS NOT NULL,COALESCE(i.complete,0),COALESCE(i.compressed,0),
    COALESCE(i.version,0),COALESCE(i.is_parent,0),COALESCE(i.byte_offset,0)
    FROM session_log_sync s LEFT JOIN session_checkpoint_index_v1 i USING(file_path)";

// Only unconverted checkpoints still consult JSON. Once the checkpoint index
// is complete the query plan no longer references the original table.
const LEGACY_CURSORS:&str="SELECT s.file_path,s.last_modified,s.last_size,s.last_line_offset,
    i.file_path IS NOT NULL OR c.file_path IS NOT NULL,
    COALESCE(i.complete,CASE WHEN json_valid(c.state) THEN CAST(json_extract(c.state,'$.complete') AS INTEGER) END,0),
    COALESCE(i.compressed,CASE WHEN json_valid(c.state) THEN CAST(json_extract(c.state,'$.compressed') AS INTEGER) END,0),
    COALESCE(i.version,CASE WHEN json_valid(c.state) THEN CAST(json_extract(c.state,'$.version') AS INTEGER) END,0),
    COALESCE(i.is_parent,CASE WHEN json_valid(c.state) THEN json_extract(c.state,'$.parent')='Parent' END,0),
    COALESCE(i.byte_offset,CASE WHEN json_valid(c.state) THEN CAST(json_extract(c.state,'$.byte_offset') AS INTEGER) END,0)
    FROM session_log_sync s LEFT JOIN session_checkpoint_index_v1 i USING(file_path)
    LEFT JOIN session_parser_checkpoints c ON i.file_path IS NULL AND c.file_path=s.file_path";
