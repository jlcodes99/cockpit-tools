use super::*;
use std::fs;

fn fixture(profile: &Path, version: i64) -> Connection {
    let db = Connection::open(profile.join(HISTORY_DB)).unwrap();
    db.execute_batch(include_str!("schema_v9.test.sql"))
        .unwrap();
    for revision in 1..=version {
        db.execute("INSERT INTO _sqlx_migrations VALUES(?1, 1)", [revision])
            .unwrap();
    }
    if version >= 10 {
        db.execute_batch("ALTER TABLE thread_turns ADD COLUMN client_turn_id TEXT")
            .unwrap();
    }
    if version >= 11 {
        db.execute_batch(
            "ALTER TABLE thread_history_projection_state ADD COLUMN items_revision TEXT;
             ALTER TABLE thread_history_projection_state ADD COLUMN items_revision_byte_offset INTEGER;",
        ).unwrap();
    }
    db
}

#[test]
fn accepts_complete_v9_through_v11_but_not_unfinished_or_unknown_migrations() {
    for version in 9..=11 {
        let profile = tempfile::tempdir().unwrap();
        let db = fixture(profile.path(), version);
        storage::schema(&db).unwrap();
        db.execute("DROP INDEX idx_thread_realtime_session_observed", [])
            .unwrap();
        assert!(storage::schema(&db).is_err());
    }
    for invalid in [
        "DELETE FROM _sqlx_migrations WHERE version=10",
        "UPDATE _sqlx_migrations SET success=0 WHERE version=11",
        "INSERT INTO _sqlx_migrations VALUES (12,1)",
        "ALTER TABLE thread_turns DROP COLUMN client_turn_id",
        "ALTER TABLE thread_history_projection_state DROP COLUMN items_revision",
        "ALTER TABLE thread_history_projection_state DROP COLUMN items_revision_byte_offset;
         ALTER TABLE thread_history_projection_state ADD COLUMN items_revision_byte_offset TEXT",
        "DELETE FROM _sqlx_migrations WHERE version=11",
    ] {
        let profile = tempfile::tempdir().unwrap();
        let db = fixture(profile.path(), 11);
        db.execute_batch(invalid).unwrap();
        assert!(storage::schema(&db).is_err(), "{invalid}");
    }
}

#[test]
fn v11_preview_and_repair_keep_client_turn_and_revision_in_the_backup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let db = fixture(root, 11);
    let id = uuid::Uuid::new_v4().to_string();
    fs::create_dir(root.join("sessions")).unwrap();
    let rollout = root
        .join("sessions")
        .join(format!("rollout-2026-12-20T00-00-00-{id}.jsonl"));
    let line = serde_json::json!({"type":"session_meta","ordinal":0,"payload":{"id":id}})
        .to_string()
        + "\n";
    fs::write(&rollout, &line).unwrap();
    db.execute(
        "INSERT INTO thread_history_projection_state VALUES (?1,99999,1,'v11',42)",
        [&id],
    )
    .unwrap();
    db.execute(
        "INSERT INTO thread_turns (thread_id,turn_id,rollout_ordinal,status,client_turn_id)
                VALUES (?1,'turn',0,'completed','cli-turn')",
        [&id],
    )
    .unwrap();
    let plan = scan(root, None, &|_, _| {}).unwrap();
    assert_eq!(plan.candidate_count(), 1);
    let read = |conn: &Connection| {
        conn.query_row(
            "SELECT client_turn_id,items_revision,items_revision_byte_offset FROM thread_turns
         JOIN thread_history_projection_state USING(thread_id) WHERE thread_id=?1",
            [&id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()
        .unwrap()
    };
    let expected = Some(("cli-turn".to_owned(), "v11".to_owned(), 42));
    assert_eq!(read(&db), expected);
    let backup = root.join("snapshot");
    assert_eq!(apply(root, &plan, &backup).unwrap(), 1);
    assert_eq!(read(&db), None);
    let saved = Connection::open(backup.join("history-projection.sqlite")).unwrap();
    assert_eq!(read(&saved), expected);
    assert_eq!(fs::read_to_string(rollout).unwrap(), line);
}
