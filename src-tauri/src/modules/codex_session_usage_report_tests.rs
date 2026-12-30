use super::*;

fn make_store() -> (tempfile::TempDir, SessionUsageStore, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let store = SessionUsageStore {
        db_path: temp.path().join("session.db"),
    };
    let conn = store.open_conn().unwrap();
    conn.execute_batch("INSERT INTO session_log_sync VALUES('a','instance',1,1,1),('b','instance',1,1,1);
        INSERT INTO session_usage_projects VALUES('a','s1','project-a','/tmp/a','A'),('b','s2','project-b','/tmp/b','B');
        INSERT INTO session_usage_events VALUES
        ('r1','instance','Instance','s1','alpha',119,100,10,20,'a'),
        ('r2','instance','Instance','s1','alpha',120,10,3,10,'a'),
        ('r3','instance','Instance','s2','beta',123,3,1,1,'b'),
        ('r4','instance','Instance','s2','beta',180,1000,10,100,'b');
        UPDATE session_usage_v1_state SET complete=1;
        INSERT OR REPLACE INTO session_usage_meta VALUES('usage_project_v1_complete','1');").unwrap();
    (temp, store, conn)
}

#[test]
fn session_report_range_exact_endpoints_projects_and_active_rewrite() {
    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (_dir, store, conn) = make_store();
    let mut query = CodexSessionUsageQuery {
        from_timestamp: Some(120),
        to_timestamp: Some(179),
        include_projects: true,
        ..Default::default()
    };
    let report = store.query_for_instances(&query, vec![]).unwrap();
    assert_eq!(
        (
            report.totals.request_count,
            report.totals.total_tokens,
            report.event_count
        ),
        (2, 24, 4)
    );
    assert_eq!(report.by_project.len(), 2);
    query.project_key = Some("project-b".into());
    let filtered = store.query_for_instances(&query, vec![]).unwrap();
    assert_eq!(filtered.totals.total_tokens, 4);
    assert_eq!(filtered.project_options.len(), 2);
    query.project_key = None;
    query.from_timestamp = Some(121);
    query.to_timestamp = Some(180);
    assert_eq!(
        store
            .query_for_instances(&query, vec![])
            .unwrap()
            .totals
            .total_tokens,
        1104
    );
    query.to_timestamp = Some(122);
    assert_eq!(
        store
            .query_for_instances(&query, vec![])
            .unwrap()
            .totals
            .request_count,
        0
    );
    conn.execute_batch(
        "INSERT INTO session_rewrite_events SELECT * FROM session_usage_events WHERE file_path='a';
        INSERT INTO session_rewrite_state VALUES('a',0,2);
        DELETE FROM session_usage_events WHERE file_path='a';",
    )
    .unwrap();
    query.from_timestamp = Some(119);
    query.to_timestamp = Some(120);
    let report = store.query_for_instances(&query, vec![]).unwrap();
    assert_eq!((report.totals.total_tokens, report.event_count), (140, 4));
    query.session_id = Some("s1".into());
    assert_eq!(
        store
            .query_for_instances(&query, vec![])
            .unwrap()
            .totals
            .total_tokens,
        140
    );
}

#[test]
fn session_report_uses_timestamp_indexes_and_noop_sync_keeps_numeric_result() {
    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (_dir, store, conn) = make_store();
    let query = CodexSessionUsageQuery {
        from_timestamp: Some(120),
        to_timestamp: Some(179),
        ..Default::default()
    };
    let sql = session_report_source(&conn, 120, 179);
    assert!(
        !sql.contains("FROM session_usage_events s"),
        "aligned range must use buckets alone"
    );
    let mut plan = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let rows = plan
        .query_map([], |row| row.get::<_, String>(3))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert!(rows.iter().any(|row|row.contains("SEARCH session_usage_v1_buckets") && row.contains("timestamp")), "{rows:?}");
    let report = store.query_for_instances(&query, vec![]).unwrap();
    let cached = store.cached_usage(&query, true).unwrap();
    store.sync(false, &[]).unwrap();
    let updated = store.query_for_instances(&query, vec![]).unwrap();
    assert!(updated.last_synced_at.is_some());
    assert_eq!(updated.totals.total_tokens, report.totals.total_tokens);
    assert!(Arc::ptr_eq(
        &cached,
        &store.cached_usage(&query, true).unwrap()
    ));
    store.sync(true, &[]).unwrap();
    assert_eq!(
        store
            .query_for_instances(&query, vec![])
            .unwrap()
            .totals
            .request_count,
        0
    );
}

#[test]
fn session_checkpoint_batches_resume_and_do_not_replace_newer_fields() {
    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (_dir, _store, conn) = make_store();
    let old = ParserCheckpoint {
        version: 1,
        complete: true,
        byte_offset: 1,
        ..Default::default()
    };
    let json = serde_json::to_string(&old).unwrap();
    for n in 0..70 {
        let key = format!("row-{n}");
        upsert_cursor_on_conn(&conn, &key, "test", 1, 1, 1).unwrap();
        conn.execute(
            "INSERT INTO session_parser_checkpoints VALUES(?1,?2)",
            params![key, json],
        )
        .unwrap();
    }
    let before = load_cursors(&conn).unwrap();
    assert!(is_cursor_unchanged_completed(
        &before["row-65"],
        1,
        1,
        false
    ));
    assert!(!backfill_checkpoint_index(&conn).unwrap());
    assert!(get_meta_i64(&conn, CURSOR_INDEX_CURSOR).is_some_and(|n| (1..=32).contains(&n)));
    let newer = ParserCheckpoint {
        complete: false,
        byte_offset: 42,
        ..Default::default()
    };
    save_parser_checkpoint(&conn, Path::new("row-65"), &newer).unwrap();
    conn.execute(
        "DELETE FROM session_parser_checkpoints WHERE file_path='row-0'",
        [],
    )
    .unwrap();
    while !backfill_checkpoint_index(&conn).unwrap() {}
    let changes = conn.total_changes();
    assert!(backfill_checkpoint_index(&conn).unwrap());
    assert_eq!(conn.total_changes(), changes);
    let indexed = load_cursors(&conn).unwrap();
    assert!(!indexed["row-0"].checkpoint_exists);
    assert!(!indexed["row-65"].checkpoint_complete);
    assert_eq!(indexed["row-65"].checkpoint_byte_offset, 42);
    assert!(is_cursor_unchanged_completed(
        &indexed["row-33"],
        1,
        1,
        false
    ));
}

#[test]
fn rebuild_keeps_previous_report_until_every_source_is_readable() {
    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (temp, store, conn) = make_store();
    let profile = temp.path().join("profile");
    let sessions = profile.join("sessions");
    let instances = [UsageInstance {
        id: "instance".into(),
        name: "Instance".into(),
        data_dir: profile.clone(),
    }];
    let totals = || {
        invalidate_usage_report();
        let report = store
            .query_for_instances(&Default::default(), vec![])
            .unwrap();
        (report.event_count, report.totals.total_tokens)
    };
    let before = totals();
    assert_eq!(before.0, 4);
    assert!(store.sync(true, &instances).is_err());
    assert_eq!(totals(), before);
    std::fs::create_dir(&profile).unwrap();
    std::fs::write(&sessions, b"not a directory").unwrap();
    assert!(store.sync(true, &instances).is_err());
    assert_eq!(totals(), before);
    assert_eq!(store.sync(false, &instances).unwrap().errors.len(), 1);
    std::fs::remove_file(&sessions).unwrap();
    std::fs::create_dir(&sessions).unwrap();
    let file =
        sessions.join("rollout-2026-01-01T00-00-00-0195a10e-1b23-7c45-8d67-89ab0123cdef.jsonl");
    std::fs::write(&file, concat!(
        r#"{"timestamp":"2026-01-01T00:00:00Z","type":"session_meta","payload":{"id":"0195a10e-1b23-7c45-8d67-89ab0123cdef","cwd":"/tmp/project"}}"#, "\n",
        r#"{"timestamp":"2026-01-01T00:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":11,"output_tokens":3,"cached_input_tokens":0,"total_tokens":14},"total_token_usage":{"input_tokens":11,"output_tokens":3,"total_tokens":14}}}}"#, "\n"
    )).unwrap();
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(store.sync(true, &instances).is_err());
    conn.execute_batch("ROLLBACK").unwrap();
    assert_eq!(totals(), before);
    let archive = profile.join("archived_sessions");
    std::fs::write(&archive, b"not a directory").unwrap();
    assert!(store.sync(true, &instances).is_err());
    assert_eq!(totals(), before);
    let partial = store.sync(false, &instances).unwrap();
    assert_eq!((partial.imported, partial.errors.len()), (1, 1));
    std::fs::remove_file(archive).unwrap();
    store.sync(true, &instances).unwrap();
    assert_eq!(totals(), (1, 14));
    assert_eq!(store.sync(false, &instances).unwrap().imported, 0);
    let valid = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{valid}{{\"timestamp\":")).unwrap();
    store.sync(true, &instances).unwrap();
    assert_eq!(totals(), (1, 14));
    std::fs::write(&file, &valid[..valid.len() - 5]).unwrap();
    assert!(store.sync(true, &instances).is_err());
    assert_eq!(totals(), (1, 14));
    std::fs::write(&file, &valid).unwrap();
    let incomplete = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .nth(1)
        .unwrap()
        .to_owned()
        + "\n";
    let orphan =
        sessions.join("rollout-2026-01-01T00-00-00-0195a10e-1b23-7c45-8d67-89ab0123cdee.jsonl");
    std::fs::write(orphan, &incomplete).unwrap();
    assert_eq!(store.sync(true, &instances).unwrap().deferred_files, 1);
    assert_eq!(totals(), (1, 14));
    std::fs::write(file, incomplete).unwrap();
    assert!(store.sync(true, &instances).is_err());
    assert_eq!(totals(), (1, 14));
}

#[test]
fn refresh_imports_appends_with_unchanged_mtime_once() {
    use std::io::Write;

    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let event = |timestamp: &str, input: u64, output: u64| {
        serde_json::json!({"timestamp":timestamp,"type":"event_msg","payload":{
            "type":"token_count","info":{"total_token_usage":{
                "input_tokens":input,"output_tokens":output,"total_tokens":input + output
            }}
        }})
    };
    let first = event("2026-01-01T00:00:00Z", 11, 3);
    let next = event("2026-01-01T00:01:00Z", 17, 4);

    // One changed rollout uses the serial path. Two can be parsed in parallel.
    for count in [1, 2] {
        let (temp, store, _conn) = make_store();
        let sessions = temp.path().join("sessions");
        fs::create_dir(&sessions).unwrap();
        let instances = [UsageInstance {
            id: "instance".into(),
            name: "Instance".into(),
            data_dir: temp.path().to_owned(),
        }];
        let totals = || {
            let report = store
                .query_for_instances(&Default::default(), vec![])
                .unwrap();
            (report.event_count, report.totals.total_tokens)
        };
        let mut files = Vec::new();
        for i in 0..count {
            let id = format!("0195a10e-1b23-7c45-8d67-{i:012}");
            let file = sessions.join(format!("rollout-2026-01-01T00-00-00-{id}.jsonl"));
            let meta = serde_json::json!({"type":"session_meta","payload":{"id":id}});
            fs::write(&file, format!("{meta}\n{first}\n")).unwrap();
            files.push(file);
        }
        store.sync(true, &instances).unwrap();
        assert_eq!(totals(), (count, 14 * count));

        for file in files {
            let modified = fs::metadata(&file).unwrap().modified().unwrap();
            let mut writer = fs::OpenOptions::new().append(true).open(&file).unwrap();
            writeln!(writer, "{next}").unwrap();
            writer.set_modified(modified).unwrap();
            drop(writer);
            assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), modified);
        }
        let refresh = store.sync(false, &instances).unwrap();
        assert!(refresh.errors.is_empty());
        assert_eq!(refresh.deferred_files, 0);
        assert_eq!(refresh.imported, count as u32);
        assert_eq!(totals(), (2 * count, 21 * count));
        assert_eq!(store.sync(false, &instances).unwrap().imported, 0);
        assert_eq!(totals(), (2 * count, 21 * count));
        store.sync(true, &instances).unwrap();
        assert_eq!(totals(), (2 * count, 21 * count));
    }
}

#[test]
fn missing_ancestor_keeps_new_continuation_usage_without_recounting_history() {
    use std::io::Write;
    let _sync = sync_lock().lock().unwrap_or_else(|e| e.into_inner());
    let (temp, store, _conn) = make_store();
    let profile = temp.path().join("profile");
    let sessions = profile.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let instances = [UsageInstance {
        id: "instance".into(),
        name: "Instance".into(),
        data_dir: profile,
    }];
    let root = "019ff99d-0000-7000-8000-000000000001";
    // UUIDv7 for 2026-12-15 15:05:47.776 UTC. The first two records are
    // historical context copied from a previous machine.
    let leaf = "01a27a3d-0000-7000-8000-000000000002";
    let file = sessions.join(format!("rollout-2026-12-15T23-06-00-{root}_{leaf}.jsonl"));
    let event = |timestamp: &str, input: i64| {
        serde_json::json!({"timestamp":timestamp,"type":"event_msg","payload":{
            "type":"token_count","info":{"total_token_usage":{
                "input_tokens":input,"output_tokens":3,"total_tokens":input+3
            }}
        }}).to_string() + "\n"
    };
    let mut content = serde_json::json!({
        "timestamp":"2026-10-01T00:00:00Z", "type":"session_meta",
        "payload":{"id":root, "forked_from_id":"019e8e4d-0000-7000-8000-000000000003"}
    }).to_string() + "\n";
    content.push_str(&event("2026-10-01T00:05:00Z", 8100));
    content.push_str(&event("2026-12-15T15:05:47.750Z", 8200));
    content.push_str("{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-6.3-astra\"}}\n");
    content.push_str(&event("2026-12-15T15:05:48Z", 8230));
    content.push_str(&event("2026-12-15T15:05:49Z", 8230));
    std::fs::write(&file, content).unwrap();
    let totals = || {
        invalidate_usage_report();
        let report = store.query_for_instances(&Default::default(), vec![]).unwrap();
        (report.event_count, report.totals.total_tokens)
    };
    let first = store.sync(true, &instances).unwrap();
    assert_eq!(first.deferred_files, 0);
    assert_eq!(totals(), (1, 30));
    assert_eq!(store.sync(false, &instances).unwrap().imported, 0);
    let mut writer = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
    writer.write_all(event("2026-12-18T19:41:42Z", 8240).as_bytes()).unwrap();
    assert_eq!(store.sync(false, &instances).unwrap().imported, 1);
    assert_eq!(totals(), (2, 40));
    store.sync(true, &instances).unwrap();
    assert_eq!(totals(), (2, 40));
}
