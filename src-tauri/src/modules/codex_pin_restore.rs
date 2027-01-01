// Explicit restoration only. Never infer pins from the migration receipts.
use super::{
    collect_instances, project_recovery_error, project_recovery_message,
    verify_project_recovery_stopped,
};
use crate::modules::{codex_account, ssh_server_identity as identity};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{collections::HashSet, path::Path, time::Duration};

#[derive(serde::Serialize)]
pub(crate) struct Candidate {
    id: String,
    title: String,
    snapshot: String,
}

const ORDER: &str = "app-server-pinned-thread-order-v1";
const UNIFIED: &str = "unified-sidebar-pinned-order-v1";

fn saved_ids(home: &Path) -> Result<Vec<String>, String> {
    use std::io::Read;
    for name in [
        ".codex-global-state.json.bak",
        ".codex-global-state.json.bak.bak",
        ".codex-global-state.json",
    ] {
        let file = match std::fs::File::open(home.join(name)) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        let data: serde_json::Value =
            serde_json::from_reader(file.take(32 * 1024 * 1024)).map_err(|e| e.to_string())?;
        if let Some(ids) = data.get("pinned-thread-ids") {
            return serde_json::from_value(ids.clone()).map_err(|e| e.to_string());
        }
    }
    Ok(Vec::new())
}

fn run(home: &Path, selected: Option<(String, Vec<String>)>) -> Result<Vec<Candidate>, String> {
    let ids = saved_ids(home)?;
    if ids.is_empty() && selected.is_none() {
        return Ok(vec![]);
    }
    let desktop = home.join(".codex-global-state.sqlite");
    let path = [
        home.join("state_5.sqlite"),
        home.join("sqlite/state_5.sqlite"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or("CODEX_PROJECT_SCHEMA_UNSUPPORTED")?;
    if !desktop.is_file() {
        return Err("CODEX_PROJECT_SCHEMA_UNSUPPORTED".into());
    }
    let flags = if selected.is_some() {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let mut db = Connection::open_with_flags(path, flags).map_err(|e| e.to_string())?;
    db.busy_timeout(Duration::from_millis(400))
        .map_err(|e| e.to_string())?;
    db.execute(
        "ATTACH DATABASE ?1 AS desktop",
        [desktop.to_string_lossy().as_ref()],
    )
    .map_err(|e| e.to_string())?;
    restore(&mut db, &ids, selected).map_err(|e| e.to_string())
}

fn restore(
    db: &mut Connection,
    ids: &[String],
    selected: Option<(String, Vec<String>)>,
) -> rusqlite::Result<Vec<Candidate>> {
    let tx = db.transaction_with_behavior(if selected.is_some() {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    })?;
    let owner: String = tx.query_row(
        "SELECT json_extract(value,'$') FROM desktop.settings WHERE scope='global' AND key=?1",
        [identity::RENDERER_OWNER],
        |r| r.get(0),
    )?;
    if owner.is_empty() || owner == identity::SIGNED_OUT_OWNER {
        return Err(rusqlite::Error::InvalidQuery);
    }
    use sha2::{Digest, Sha256};
    let snapshot = format!("{:x}", Sha256::digest(owner.as_bytes()));
    let scope = identity::scoped_owner_atoms_key(&owner);
    let section: String = tx.query_row(
        "SELECT min(id) FROM thread_sections WHERE name='Pinned' HAVING count(*)=1",
        [],
        |r| r.get(0),
    )?;
    let read = |scope: &str, key: &str| {
        tx.query_row(
            "SELECT value FROM desktop.settings WHERE scope=?1 AND key=?2",
            [scope, key],
            |r| r.get::<_, String>(0),
        )
        .optional()
    };
    let parse = |key| -> rusqlite::Result<Vec<String>> {
        let raw = read(&scope, key)?.unwrap_or_else(|| "[]".into());
        serde_json::from_str(&raw).map_err(|_| rusqlite::Error::InvalidQuery)
    };
    let mut order = parse(ORDER)?;
    let mut unified = parse(UNIFIED)?;
    let hosts: serde_json::Value = serde_json::from_str(
        &read("global", "thread-project-membership-host-ids")?.unwrap_or_else(|| "{}".into()),
    )
    .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let mut listed: HashSet<String> = order
        .iter()
        .cloned()
        .chain(
            unified
                .iter()
                .filter_map(|s| s.strip_prefix("codex:thread:local:").map(str::to_owned)),
        )
        .collect();
    let mut rows = vec![];
    {
        let mut lookup=tx.prepare("SELECT substr(title,1,160) FROM threads WHERE id=? AND archived=0 AND thread_section_id IS NULL AND is_pinned=0 AND source IN ('vscode','cli') AND has_user_event=1 AND coalesce(thread_source,'user')='user'")?;
        for id in ids {
            if hosts[id] != "local" || !listed.insert(id.clone()) {
                continue;
            }
            if let Some(title) = lookup.query_row([id], |r| r.get(0)).optional()? {
                rows.push(Candidate {
                    id: id.clone(),
                    title,
                    snapshot: snapshot.clone(),
                });
            }
        }
    }
    let Some((expected, selected)) = selected else {
        return Ok(rows);
    };
    let wanted: HashSet<_> = selected.into_iter().collect();
    rows.retain(|r| wanted.contains(&r.id));
    if expected != snapshot || rows.is_empty() || rows.len() != wanted.len() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    {
        let mut existing = tx.prepare("SELECT id FROM threads WHERE thread_section_id=? AND archived=0 ORDER BY section_position,id")?;
        for id in existing.query_map([&section], |r| r.get::<_, String>(0))? {
            let id = id?;
            if hosts[&id] != "local" {
                continue;
            }
            let key = format!("codex:thread:local:{id}");
            if !order.contains(&id) {
                order.push(id);
            }
            if !unified.contains(&key) {
                unified.push(key);
            }
        }
    }
    let mut position: i64 = tx.query_row(
        "SELECT coalesce(max(section_position),0) FROM threads WHERE thread_section_id=?",
        [&section],
        |r| r.get(0),
    )?;
    let now = chrono::Utc::now().timestamp_millis();
    for row in &rows {
        position = position
            .checked_add(1_000_000)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        let n=tx.execute("UPDATE threads SET thread_section_id=?1,section_position=?2,section_entered_at_ms=?3 WHERE id=?4 AND thread_section_id IS NULL AND archived=0",params![section,position,now,row.id])?;
        if n != 1 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        order.push(row.id.clone());
        unified.push(format!("codex:thread:local:{}", row.id));
    }
    for (key, items) in [(ORDER, order), (UNIFIED, unified)] {
        tx.execute("INSERT INTO desktop.settings(scope,key,value) VALUES (?1,?2,?3) ON CONFLICT(scope,key) DO UPDATE SET value=excluded.value",params![scope,key,serde_json::json!(items).to_string()])?;
    }
    tx.commit()?;
    Ok(rows)
}

#[tauri::command]
pub(crate) async fn codex_restore_backup_pins(
    instance_id: String,
    selected: Option<(String, Vec<String>)>,
) -> Result<Vec<Candidate>, String> {
    tokio::task::spawn_blocking(move || {
        let instance = collect_instances()?
            .into_iter()
            .find(|i| i.id == instance_id)
            .ok_or_else(|| project_recovery_message("projectsChanged", &[]))?;
        let _lease = if selected.is_some() {
            let lease = codex_account::try_acquire_profile_mutation_lease(
                &instance.data_dir,
                "pin-restore",
            )?;
            verify_project_recovery_stopped(&instance, true)?;
            Some(lease)
        } else {
            None
        };
        run(&instance.data_dir, selected).map_err(project_recovery_error)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[test]
fn preview_and_restore_only_verified_unassigned_local_threads_in_backup_order() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let desktop = Connection::open(home.join(".codex-global-state.sqlite")).unwrap();
    desktop.execute_batch(r#"CREATE TABLE settings(scope TEXT,key TEXT,value TEXT,PRIMARY KEY(scope,key));
    INSERT INTO settings VALUES ('global','electron-renderer-content-owner','"user"'),
    ('global','thread-project-membership-host-ids','{"a":"local","b":"local","c":"local","archived":"local","custom":"local","remote":"ssh"}'),
    ('global','app-server-migrated-pinned-thread-ids-by-host','{"local":["a","b","c"]}'),
    ('electron-owner-atoms:user','unified-sidebar-pinned-order-v1','["codex:project:p"]');"#).unwrap();
    let db = Connection::open(home.join("state_5.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE thread_sections(id TEXT,name TEXT);INSERT INTO thread_sections VALUES ('p','Pinned');
    CREATE TABLE threads(id TEXT PRIMARY KEY,title TEXT DEFAULT 'Title',archived INTEGER DEFAULT 0,thread_section_id TEXT,is_pinned INTEGER DEFAULT 0,source TEXT DEFAULT 'vscode',has_user_event INTEGER DEFAULT 1,thread_source TEXT DEFAULT 'user',section_position INTEGER,section_entered_at_ms INTEGER);
    INSERT INTO threads(id) VALUES ('a'),('b'),('c'),('archived'),('custom'),('remote');
    UPDATE threads SET archived=1 WHERE id='archived';UPDATE threads SET thread_section_id='other' WHERE id='custom';").unwrap();
    std::fs::write(
        home.join(".codex-global-state.json.bak"),
        r#"{"pinned-thread-ids":["b","a","b","archived","custom","remote"]}"#,
    )
    .unwrap();
    let rows = run(home, None).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["b", "a"]
    );
    let snapshot = rows[0].snapshot.clone();
    assert!(run(home, Some(("changed".into(), vec!["a".into()]))).is_err());
    assert!(run(
        home,
        Some((snapshot.clone(), vec!["a".into(), "custom".into()]))
    )
    .is_err());
    assert_eq!(run(home, None).unwrap().len(), 2);
    desktop.execute_batch("CREATE TRIGGER reject_write BEFORE INSERT ON settings BEGIN SELECT RAISE(ABORT,'busy');END;").unwrap();
    assert!(run(home, Some((snapshot.clone(), vec!["a".into()]))).is_err());
    assert_eq!(run(home, None).unwrap().len(), 2);
    desktop.execute_batch("DROP TRIGGER reject_write;").unwrap();
    db.execute(
        "UPDATE threads SET thread_section_id='p',section_position=10 WHERE id='c'",
        [],
    )
    .unwrap();
    run(home, Some((snapshot, vec!["a".into(), "b".into()]))).unwrap();
    assert!(run(home, None).unwrap().is_empty());
    let pins: String = desktop
        .query_row("SELECT value FROM settings WHERE key=?", [UNIFIED], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        pins,
        r#"["codex:project:p","codex:thread:local:c","codex:thread:local:b","codex:thread:local:a"]"#
    );
}
