//! A failed login must not restore a whole client database. Recompute the
//! post-image on a disposable copy of the existing snapshot, then undo only
//! rows still identical to that post-image. Unrelated edits remain live.
use super::{
    open_session_database, remap_legacy_database_user_id, remap_workbuddy_database_user_id,
    DatabaseWrite,
};
use rusqlite::{Connection, TransactionBehavior};
use std::{fs, path::Path};

pub(super) fn database(
    path: &Path,
    snapshot: &Path,
    source: &str,
    target: &str,
) -> Result<usize, String> {
    // A removed store is an independent edit. Leave its snapshot for
    // inspection, without recreating the database on the next switch.
    if !path.try_exists().map_err(|error| error.to_string())? {
        return Ok(1);
    }
    let parent = snapshot.parent().ok_or("WorkBuddy 恢复快照缺少目录")?;
    let tmp = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let expected = tmp.path().join("expected.db");
    fs::copy(snapshot, &expected).map_err(|e| e.to_string())?;
    let legacy = path.file_name().and_then(|s| s.to_str()) == Some("codebuddy-sessions.vscdb");
    if legacy {
        remap_legacy_database_user_id(&expected, source, target, DatabaseWrite::RecoveryCopy)?;
    } else {
        remap_workbuddy_database_user_id(&expected, source, target, DatabaseWrite::RecoveryCopy)?;
    }

    let mut db = open_session_database(path)?;
    let attach = |file: &Path, name: &str| {
        db.execute(
            &format!("ATTACH DATABASE ?1 AS {name}"),
            [file.to_string_lossy().as_ref()],
        )
        .map_err(|e| e.to_string())
    };
    attach(snapshot, "original")?;
    attach(&expected, "projected")?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let conflicts = if legacy {
        restore_rows(&tx, "ItemTable", "key", &["value"])?
    } else {
        let sessions = restore_rows(&tx, "sessions", "id", &["user_id", "space_id"])?;
        sessions + restore_rows(&tx, "spaces", "id", &["user_id"])?
    };
    tx.commit().map_err(|e| e.to_string())?;
    Ok(conflicts)
}

fn restore_rows(
    db: &Connection,
    table: &str,
    key: &str,
    changed_fields: &[&str],
) -> Result<usize, String> {
    let columns = |schema: &str| -> Result<Vec<String>, String> {
        db.prepare(&format!("PRAGMA {schema}.table_info({table})"))
            .map_err(|e| e.to_string())?
            .query_map([], |r| r.get(1))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    };
    let names = columns("original")?;
    if names.is_empty() {
        return Ok(0);
    }
    if names != columns("main")? || !names.iter().any(|n| n == key) {
        // A client upgrade can replace the table definition between runs.
        return Ok(1);
    }
    let equal = |alias: &str| {
        names
            .iter()
            .map(|name| {
                let name = name.replace('"', "\"\"");
                format!("live.\"{name}\" IS {alias}.\"{name}\"")
            })
            .collect::<Vec<_>>()
            .join(" AND ")
    };
    let fields = changed_fields
        .iter()
        .filter(|field| names.iter().any(|c| c == **field))
        .copied()
        .collect::<Vec<_>>();
    let changed = fields
        .iter()
        .map(|n| format!("o.{n} IS NOT p.{n}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let restore = fields
        .iter()
        .map(|n| format!("{n}=o.{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let rows = format!("original.{table} AS o JOIN projected.{table} AS p ON p.{key}=o.{key}");
    let conflicts = db
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM {rows} LEFT JOIN main.{table} AS live ON live.{key}=o.{key}
          WHERE ({changed}) AND (live.{key} IS NULL OR (NOT ({}) AND NOT ({})))",
                equal("o"),
                equal("p")
            ),
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    db.execute(
        &format!(
            "UPDATE main.{table} AS live SET {restore} FROM {rows}
          WHERE live.{key}=o.{key} AND ({changed}) AND {}",
            equal("p")
        ),
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(conflicts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workbuddy_rollback_changes_only_rows_that_are_still_ours() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("workbuddy.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE sessions(id TEXT PRIMARY KEY,user_id TEXT,transport TEXT,deleted_at INTEGER,title TEXT);
            INSERT INTO sessions VALUES ('before','a','local',NULL,'one'),('edited','a','local',-1,'two'),
                ('original','b','local',NULL,'three'),('cloud','a','cloud',NULL,'remote');").unwrap();
        let folder = root.path().join("backup");
        let snapshot = folder.join("workbuddy.db");
        remap_workbuddy_database_user_id(
            &path,
            "a",
            "b",
            DatabaseWrite::Live(&|| Ok(folder.clone()), None),
        )
        .unwrap();
        db.execute_batch(
            "UPDATE sessions SET title='later' WHERE id='edited';
            INSERT INTO sessions VALUES('new','b','local',NULL,'new');",
        )
        .unwrap();
        for _ in 0..2 {
            assert_eq!(database(&path, &snapshot, "a", "b").unwrap(), 1);
        }
        let rows = db
            .prepare("SELECT id||':'||user_id||':'||title FROM sessions ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                "before:a:one",
                "cloud:a:remote",
                "edited:b:later",
                "new:b:new",
                "original:b:three"
            ]
        );
    }
}
