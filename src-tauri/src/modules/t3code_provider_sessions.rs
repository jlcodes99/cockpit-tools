//! Read-only access to T3 Code's indexed session projection and command receipts.

use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

pub(super) fn open(state_dir: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(
        state_dir.join("statev2.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(Duration::from_millis(100))?;
    Ok(connection)
}

pub(super) fn attached_sessions(
    db: &Connection,
    instance_id: &str,
    driver: &str,
) -> rusqlite::Result<Vec<(String, String)>> {
    let mut statement = db.prepare(
        "SELECT s.provider_session_id, b.thread_id
         FROM orchestration_v2_projection_provider_sessions AS s
         JOIN orchestration_v2_projection_provider_session_bindings AS b
           ON b.provider_session_id = s.provider_session_id
         WHERE s.provider_instance_id = ?1 AND s.driver = ?2
           AND s.status IN ('starting', 'ready', 'running', 'waiting')",
    )?;
    let rows = statement.query_map(params![instance_id, driver], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    rows.collect()
}

pub(super) fn has_active_runs(db: &Connection, instance_id: &str) -> rusqlite::Result<bool> {
    // Include the recovery index predicate so SQLite can use the partial index.
    db.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM orchestration_v2_projection_runs
            WHERE provider_instance_id = ?1
              AND status IN ('queued', 'preparing', 'starting', 'running', 'waiting')
              AND status <> 'queued'
        )",
        [instance_id],
        |row| row.get(0),
    )
}

pub(super) fn detach_receipts(
    db: &Connection,
    effects: &[String],
) -> rusqlite::Result<Vec<Option<String>>> {
    let mut statement =
        db.prepare("SELECT status FROM orchestration_v2_effect_outbox WHERE effect_id = ?1")?;
    effects
        .iter()
        .map(|effect| statement.query_row([effect], |row| row.get(0)).optional())
        .collect()
}
