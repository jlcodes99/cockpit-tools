//! Synthetic regressions for exact usage carried by non-planner SQLite steps.
use super::*;
use crate::modules::antigravity_token_usage::protobuf::{encode_bytes_field, encode_varint_field};

const TS: u64 = 1_791_000_000;

fn database(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER, metadata BLOB, step_payload BLOB);
         CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);",
    ).unwrap();
    conn
}

fn usage(
    id: Option<&str>,
    input: u64,
    output: u64,
    thinking: u64,
    read: u64,
    write: u64,
) -> Vec<u8> {
    let mut bytes = encode_varint_field(1, 1427);
    bytes.extend(encode_varint_field(2, input));
    bytes.extend(encode_varint_field(3, output + thinking));
    bytes.extend(encode_varint_field(4, write));
    bytes.extend(encode_varint_field(5, read));
    if let Some(id) = id {
        bytes.extend(encode_bytes_field(7, id.as_bytes()));
    }
    bytes.extend(encode_varint_field(9, thinking));
    bytes.extend(encode_varint_field(10, output));
    bytes
}

fn metadata(idx: usize, own_usage: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = encode_bytes_field(1, &encode_varint_field(1, TS + idx as u64));
    if let Some(usage) = own_usage {
        bytes.extend(encode_bytes_field(9, usage));
    }
    bytes
}

fn step(conn: &Connection, idx: usize, kind: i64, status: i32, own_usage: Option<&[u8]>) {
    conn.execute(
        "INSERT INTO steps VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            idx as i64,
            kind,
            status,
            metadata(idx, own_usage),
            b"synthetic readable payload for fallback estimation"
        ],
    )
    .unwrap();
}

fn generation(conn: &Connection, indices: &[usize], own_usage: Option<&[u8]>) {
    let mut inner = encode_varint_field(3, 1427);
    inner.extend(encode_bytes_field(19, b"gemini-4-carbon"));
    if let Some(usage) = own_usage {
        inner.extend(encode_bytes_field(4, usage));
    }
    let mut bytes = encode_bytes_field(1, &inner);
    for &idx in indices {
        bytes.extend(encode_varint_field(2, idx as u64));
    }
    conn.execute("INSERT INTO gen_metadata VALUES (0, ?1)", [bytes])
        .unwrap();
}

fn compact(
    path: &Path,
    rpc: Option<&Path>,
    transcript: Option<&Path>,
) -> (ExactTokenTotals, usize, usize) {
    let (_, _, _, groups, turns, _) = extract_from_sqlite_db_groups(path, rpc, transcript).unwrap();
    let mut exact = ExactTokenTotals::default();
    let mut exact_count = turns.len();
    let mut estimated_count = 0;
    for turn in turns {
        exact.add_assign(&turn.exact);
    }
    for group in groups {
        exact.add_assign(&group.exact);
        exact_count += group.exact_turn_count;
        estimated_count += group.estimated_turn_count;
    }
    (exact, exact_count, estimated_count)
}

fn dashboard_total(scan: &ScanResult) -> u64 {
    let query = super::super::types::DashboardQueryRequest {
        preset: Some("all".into()),
        ..Default::default()
    };
    super::super::aggregator::aggregate_dashboard(scan, Some(&query), Utc::now())
        .summary
        .kpi
        .exact
        .total_tokens
}

#[test]
fn mixed_step_types_preserve_components_status_indices_and_detail() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let db = root.join("conversations/mixed.db");
    let conn = database(&db);
    step(
        &conn,
        0,
        15,
        1,
        Some(&usage(Some("planner"), 100, 10, 2, 20, 3)),
    );
    step(
        &conn,
        3,
        4,
        2,
        Some(&usage(Some("nonplanner"), 200, 30, 5, 40, 7)),
    );
    step(&conn, 7, 22, 3, Some(&usage(None, 0, 0, 0, 50, 0)));
    drop(conn);
    let expected = ExactTokenTotals {
        input_tokens: 300,
        output_tokens: 40,
        thinking_tokens: 7,
        cache_read_tokens: 110,
        cache_write_tokens: 10,
        total_tokens: 467,
    };
    assert_eq!(compact(&db, None, None), (expected, 3, 0));
    let mut scanner = AntigravityScanner::new(Some(root), tmp.path().join("cache"), true);
    let scan = scanner.scan(false, false);
    assert_eq!(dashboard_total(&scan), expected.total_tokens);
    assert_eq!(scan.conversations[0].summary.exact, expected);
    let detail = build_conversation_detail(&scan, "mixed").unwrap();
    assert_eq!(detail.turns.len(), 3);
    assert_eq!(
        detail
            .turns
            .iter()
            .map(|t| t.step_index)
            .collect::<Vec<_>>(),
        [0, 3, 7]
    );
    assert_eq!(
        detail.turns.iter().map(|t| t.status).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let mut detailed = ExactTokenTotals::default();
    for turn in detail.turns {
        assert!(turn.is_exact);
        detailed.add_assign(&turn.exact);
    }
    assert_eq!(detailed, expected);
}

#[test]
fn nonplanner_only_database_without_generation_table_is_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("only.db");
    let conn = database(&db);
    step(&conn, 0, 2, 1, Some(&usage(Some("only"), 90, 10, 0, 0, 0)));
    conn.execute_batch("DROP TABLE gen_metadata").unwrap();
    drop(conn);
    let (total, count, estimated) = compact(&db, None, None);
    assert_eq!((total.total_tokens, count, estimated), (100, 1, 0));
    let turns = extract_from_sqlite_db_full_turns(&db, None, None).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].message_id.as_deref(), Some("only"));
}

#[test]
fn nonplanner_absent_zero_model_only_and_malformed_usage_never_fall_back() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("ineligible.db");
    let conn = database(&db);
    step(&conn, 0, 2, 1, None);
    step(&conn, 1, 4, 1, Some(&usage(Some("zero"), 0, 0, 0, 0, 0)));
    step(&conn, 2, 22, 1, Some(&encode_varint_field(1, 1427)));
    step(&conn, 3, 2, 1, Some(&[0xff]));
    conn.execute("UPDATE steps SET metadata=NULL WHERE idx=0", [])
        .unwrap();
    // Large, readable user/tool content must not become an estimated LLM turn.
    conn.execute(
        "UPDATE steps SET step_payload=?1 WHERE idx=2",
        [vec![b'x'; 2 * 1024 * 1024]],
    )
    .unwrap();
    generation(
        &conn,
        &[0, 1, 2, 3],
        Some(&usage(None, 9000, 1000, 0, 0, 0)),
    );
    drop(conn);
    let rpc = tmp.path().join("usage.jsonl");
    let transcript = tmp.path().join("transcript.jsonl");
    let rpc_text = (0..4).map(|idx| serde_json::json!({"recordType":"usage","stepIndex":idx,"inputTokens":5000,"outputTokens":1000}).to_string()).collect::<Vec<_>>().join("\n");
    let transcript_text = (0..4).map(|idx| serde_json::json!({"type":"PLANNER_RESPONSE","step_index":idx,"input_tokens":6000,"output_tokens":2000}).to_string()).collect::<Vec<_>>().join("\n");
    assert_eq!(parse_rpc_usage_jsonl_content(&rpc_text).len(), 4);
    assert_eq!(
        parse_transcript_jsonl_content(&transcript_text).turns.len(),
        4
    );
    std::fs::write(&rpc, rpc_text).unwrap();
    std::fs::write(&transcript, transcript_text).unwrap();
    assert_eq!(
        compact(&db, Some(&rpc), Some(&transcript)),
        (ExactTokenTotals::default(), 0, 0)
    );
    assert!(
        extract_from_sqlite_db_full_turns(&db, Some(&rpc), Some(&transcript))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn generation_usage_mapped_to_many_nonplanner_steps_is_never_inherited() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("mapped.db");
    let conn = database(&db);
    step(&conn, 0, 15, 1, None); // Existing planner generation fallback remains valid.
    step(&conn, 1, 2, 1, None);
    step(&conn, 2, 4, 1, None);
    // No message ID: deduplication cannot hide incorrect inherited charges.
    let own = encode_varint_field(2, 30);
    step(&conn, 3, 22, 1, Some(&own));
    generation(&conn, &[0, 1, 2, 3], Some(&usage(None, 1000, 100, 0, 0, 0)));
    drop(conn);
    let (total, count, estimated) = compact(&db, None, None);
    assert_eq!((total.total_tokens, count, estimated), (1130, 2, 0));
    let turns = extract_from_sqlite_db_full_turns(&db, None, None).unwrap();
    assert_eq!(
        turns.iter().map(|t| t.step_index).collect::<Vec<_>>(),
        [0, 3]
    );
    assert_eq!(turns[1].exact.total_tokens, 30);
    assert_eq!(turns[1].raw_model_enum.as_deref(), Some("1427"));
    assert_eq!(turns[1].response_model.as_deref(), Some("gemini-4-carbon"));
}

#[test]
fn nonplanner_duplicate_ids_deduplicate_but_no_id_records_remain_independent() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("duplicates.db");
    let conn = database(&db);
    let same = usage(Some("shared-response"), 100, 10, 0, 0, 0);
    step(&conn, 0, 4, 1, Some(&same));
    step(&conn, 1, 15, 1, Some(&same));
    step(&conn, 2, 22, 1, Some(&same));
    step(&conn, 3, 2, 1, Some(&usage(None, 100, 10, 0, 0, 0)));
    step(&conn, 4, 2, 1, Some(&usage(None, 100, 10, 0, 0, 0)));
    drop(conn);
    let (total, count, estimated) = compact(&db, None, None);
    assert_eq!((total.total_tokens, count, estimated), (330, 3, 0));
    // Detail keeps source rows (including inherited duplicate evidence), as before.
    let detail = extract_from_sqlite_db_full_turns(&db, None, None).unwrap();
    assert_eq!(detail.len(), 5);
    assert_eq!(detail.iter().filter(|t| t.message_id.is_none()).count(), 2);
}

#[test]
fn duplicate_nonplanner_responses_across_conversations_are_owned_once() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    for id in ["first", "second"] {
        let conn = database(&root.join("conversations").join(format!("{id}.db")));
        step(
            &conn,
            0,
            4,
            1,
            Some(&usage(Some("inherited"), 100, 10, 0, 0, 0)),
        );
    }
    let mut scanner = AntigravityScanner::new(Some(root), tmp.path().join("cache"), true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.conversations.len(), 2);
    assert_eq!(dashboard_total(&scan), 110);
    assert_eq!(
        scan.conversations
            .iter()
            .map(|c| c.summary.exact_turn_count)
            .sum::<usize>(),
        1
    );
}

#[test]
fn planner_rpc_transcript_and_payload_fallbacks_remain_planner_only() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("fallbacks.db");
    let conn = database(&db);
    for idx in 0..6 {
        step(&conn, idx, if idx < 3 { 15 } else { 4 }, 1, None);
    }
    drop(conn);
    let rpc = tmp.path().join("usage.jsonl");
    let transcript = tmp.path().join("transcript.jsonl");
    std::fs::write(&rpc, "{\"stepIndex\":0,\"inputTokens\":90,\"outputTokens\":10}\n{\"stepIndex\":3,\"inputTokens\":900,\"outputTokens\":100}").unwrap();
    std::fs::write(&transcript, "{\"type\":\"PLANNER_RESPONSE\",\"step_index\":1,\"input_tokens\":180,\"output_tokens\":20}\n{\"type\":\"PLANNER_RESPONSE\",\"step_index\":4,\"input_tokens\":1800,\"output_tokens\":200}").unwrap();
    let (total, count, estimated) = compact(&db, Some(&rpc), Some(&transcript));
    assert_eq!((total.total_tokens, count, estimated), (300, 2, 1));
    let turns = extract_from_sqlite_db_full_turns(&db, Some(&rpc), Some(&transcript)).unwrap();
    assert_eq!(
        turns.iter().map(|t| t.step_index).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(!turns[2].is_exact);
    assert!(turns[2].estimated.total_tokens > 0);
}

#[test]
fn nonplanner_usage_survives_warm_disk_and_rebuild_scans() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let conn = database(&root.join("conversations/cached.db"));
    step(
        &conn,
        0,
        4,
        1,
        Some(&usage(Some("cached"), 100, 10, 2, 30, 4)),
    );
    drop(conn);
    let cache = tmp.path().join("cache");
    let mut scanner = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    let cold = scanner.scan(false, false);
    assert_eq!((cold.scan.cache_hits, cold.scan.cache_misses), (0, 1));
    assert_eq!(dashboard_total(&cold), 146);
    let warm = scanner.scan(false, false);
    assert_eq!((warm.scan.cache_hits, warm.scan.cache_misses), (1, 0));
    assert_eq!(dashboard_total(&warm), 146);
    assert!(scanner.cache_file_path().is_file());
    let mut restarted = AntigravityScanner::new(Some(root), cache, true);
    let disk = restarted.scan(false, false);
    assert_eq!((disk.scan.cache_hits, disk.scan.cache_misses), (1, 0));
    assert_eq!(dashboard_total(&disk), 146);
    let rebuilt = restarted.scan(true, false);
    assert_eq!(rebuilt.scan.cache_misses, 1);
    assert_eq!(dashboard_total(&rebuilt), 146);
    assert_eq!(
        build_conversation_detail(&rebuilt, "cached").unwrap().turns[0]
            .exact
            .total_tokens,
        146
    );
}

#[test]
fn v4_cache_with_unchanged_fingerprint_is_not_reused_and_is_cleaned_after_publish() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let conn = database(&root.join("conversations/upgrade.db"));
    step(
        &conn,
        0,
        4,
        1,
        Some(&usage(Some("newly-visible"), 100, 10, 0, 0, 0)),
    );
    drop(conn);
    let cache = tmp.path().join("cache");
    let mut old = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    old.scan(false, false);
    // Seed a structurally valid old cache, with the same DB fingerprint but no
    // non-planner evidence, as produced before this fix.
    old.telemetry_cache
        .get_mut("upgrade")
        .unwrap()
        .exact_turns
        .clear();
    old.write_legacy_cache_fixture(4, 2);
    let current = old.cache_file_path();
    let legacy = old.legacy_cache_file_paths()[2].clone();
    std::fs::remove_file(&current).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), cache, true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.scan.cache_misses, 1);
    assert_eq!(dashboard_total(&scan), 110);
    assert!(!legacy.exists());
    assert!(scanner.cache_file_path().is_file());
}

#[test]
fn obsolete_schema_at_v5_path_is_rejected_even_with_matching_source_fingerprint() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("data");
    let conn = database(&root.join("conversations/schema.db"));
    step(
        &conn,
        0,
        4,
        1,
        Some(&usage(Some("schema"), 100, 10, 0, 0, 0)),
    );
    drop(conn);
    let cache = tmp.path().join("cache");
    let mut old = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    old.scan(false, false);
    old.telemetry_cache
        .get_mut("schema")
        .unwrap()
        .exact_turns
        .clear();
    old.write_legacy_cache_fixture(4, 3);
    std::fs::remove_file(old.cache_file_path()).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), cache, true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.scan.cache_misses, 1);
    assert_eq!(dashboard_total(&scan), 110);
}

fn rpc_file(root: &Path, id: &str) -> PathBuf {
    let dir = root.join(".token-monitor/rpc-cache/v1").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("usage.jsonl")
}

fn rpc_record(step: usize, input_tokens: usize) -> String {
    format!(
        "{{\"recordType\":\"usage\",\"stepIndex\":{step},\"inputTokens\":{input_tokens},\"model\":\"gemini-4-carbon\",\"timestamp\":\"2026-06-02T10:00:00Z\"}}\n"
    )
}

#[test]
fn large_jsonl_continues_after_unparseable_rows_and_reports_incomplete_usage() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let rpc = rpc_file(&root, "sample");
    use std::io::Write;
    let mut output = File::create(rpc).unwrap();
    output.write_all(rpc_record(0, 12).as_bytes()).unwrap();
    output
        .write_all(&vec![b'x'; super::super::jsonl::MAX_LINE_BYTES + 1])
        .unwrap();
    output.write_all(b"\n\xff\xfe\n").unwrap();
    output.write_all(rpc_record(1, 7).as_bytes()).unwrap();
    drop(output);
    let mut scanner = AntigravityScanner::new(Some(root), temp.path().join("cache"), false);
    let scan = scanner.scan(false, false);
    assert_eq!(dashboard_total(&scan), 19);
    assert!(scan
        .scan
        .warnings
        .iter()
        .any(|warning| warning.contains("oversized or invalid UTF-8")));
}

#[test]
fn append_replacement_and_partial_tail_keep_unique_rpc_steps_across_restart() {
    use std::io::{Seek, SeekFrom, Write};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let rpc = rpc_file(&root, "sample");
    let first = rpc_record(0, 11);
    let mut writer = File::create(&rpc).unwrap();
    writer.write_all(first.as_bytes()).unwrap();
    writer
        .write_all(b"{\"recordType\":\"usage\",\"stepIndex\":1,\"inputTokens\":")
        .unwrap();
    drop(writer);

    let cache = temp.path().join("cache");
    let mut initial = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    assert_eq!(dashboard_total(&initial.scan(false, false)), 11);
    let checkpoint =
        load_jsonl_checkpoint(&initial.cache_file_path(), "sample", JsonlKind::Rpc).unwrap();
    let prefix: JsonlCheckpoint<RpcUsage> = serde_json::from_slice(&checkpoint).unwrap();
    assert_eq!(prefix.anchor.offset, first.len() as u64);

    let mut writer = std::fs::OpenOptions::new().append(true).open(&rpc).unwrap();
    writer.write_all(b"2}\n").unwrap();
    writer.write_all(rpc_record(0, 10).as_bytes()).unwrap();
    drop(writer);

    let mut restart = AntigravityScanner::new(Some(root), cache, true);
    assert_eq!(dashboard_total(&restart.scan(false, false)), 12);

    let mut writer = std::fs::OpenOptions::new().write(true).open(&rpc).unwrap();
    let latest_bytes = rpc_record(0, 10);
    writer
        .seek(SeekFrom::End(-(latest_bytes.len() as i64)))
        .unwrap();
    writer.write_all(rpc_record(0, 71).as_bytes()).unwrap();
    writer.write_all(rpc_record(2, 5).as_bytes()).unwrap();
    writer.sync_all().unwrap();
    drop(writer);
    assert_eq!(dashboard_total(&restart.scan(false, false)), 78);
}

#[test]
fn newer_jsonl_writes_update_only_changed_conversations_and_retry_without_losing_totals() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let stable = rpc_file(&root, "stable");
    let changing = rpc_file(&root, "changing");
    std::fs::write(&stable, rpc_record(0, 11)).unwrap();
    std::fs::write(&changing, rpc_record(0, 100)).unwrap();

    let cache = temp.path().join("cache");
    let mut scanner = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 111);

    let writer = Connection::open(scanner.cache_file_path()).unwrap();
    writer
        .execute_batch(
            "CREATE TABLE touched(id TEXT);
        CREATE TRIGGER log_updates AFTER UPDATE ON conversation BEGIN
          INSERT INTO touched VALUES (NEW.id);
        END;",
        )
        .unwrap();
    std::fs::write(&changing, rpc_record(0, 140) + &rpc_record(1, 2)).unwrap();
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 153);
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 153);
    let touched = writer
        .query_row("SELECT group_concat(id) FROM touched", [], |row| {
            row.get::<_, String>(0)
        })
        .unwrap();
    assert_eq!(touched, "changing");
    let mut restarted = AntigravityScanner::new(Some(root), cache, true);
    assert_eq!(dashboard_total(&restarted.scan(false, false)), 153);
}

#[test]
fn imports_healthy_v5_cache_and_removes_it_only_after_writing_the_new_cache() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let db = database(&root.join("conversations/cache-v5.db"));
    step(
        &db,
        0,
        4,
        1,
        Some(&usage(Some("cache-v5"), 85, 15, 0, 0, 0)),
    );
    drop(db);
    let cache = temp.path().join("cache");
    let mut old = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    assert_eq!(dashboard_total(&old.scan(false, false)), 100);
    old.write_legacy_cache_fixture(5, 3);
    let current = old.cache_file_path();
    let legacy = old.legacy_cache_file_paths()[3].clone();
    std::fs::remove_file(&current).unwrap();
    std::fs::create_dir(&current).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), cache, true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.scan.cache_hits, 1);
    assert_eq!(dashboard_total(&scan), 100);
    assert!(legacy.is_file());
    std::fs::remove_dir(&current).unwrap();
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 100);
    assert!(current.is_file());
    assert!(!legacy.exists());
}

#[test]
fn transcript_append_preserves_planner_totals_and_reclassifies_the_old_terminal_row() {
    use std::io::Write;

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("transcript.jsonl");
    std::fs::write(&path, concat!(
        "{\"type\":\"USER_INPUT\",\"step_index\":0,\"created_at\":\"2026-06-02T10:00:00Z\"}\n",
        "{\"type\":\"PLANNER_RESPONSE\",\"step_index\":1,\"input_tokens\":15,\"output_tokens\":2}\n",
        "{\"type\":\"TOOL_RESPONSE\",\"step_index\":100}\n"
    )).unwrap();
    let first = scan_jsonl(&path, JsonlKind::Transcript, None, true).unwrap();
    assert_eq!(first.usage.step_count, 101);
    assert_eq!(first.usage.turns.len(), 1);

    let mut writer = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    writeln!(writer, "{{\"type\":\"PLANNER_RESPONSE\",\"step_index\":2,\"input_tokens\":29,\"output_tokens\":3}}").unwrap();
    drop(writer);
    let prior = first
        .checkpoint
        .expect("completed prefix should be reusable");
    let resumed = scan_jsonl(&path, JsonlKind::Transcript, Some(&prior), true).unwrap();
    let full = scan_jsonl(&path, JsonlKind::Transcript, None, false).unwrap();
    assert_eq!(resumed.usage.step_count, 4);
    assert_eq!(resumed.usage.turns, full.usage.turns);
    assert_eq!(
        resumed
            .usage
            .turns
            .iter()
            .map(|turn| turn.exact.total_tokens)
            .sum::<u64>(),
        49
    );
}

#[test]
fn rebuild_preserves_the_last_usage_of_an_unreadable_conversation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let path = root.join("conversations/unreadable.db");
    let db = database(&path);
    step(&db, 0, 4, 1, Some(&usage(Some("fixture"), 57, 3, 0, 0, 0)));
    drop(db);
    let cache = temp.path().join("cache");
    let mut scanner = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 60);
    std::fs::write(&path, "temporarily unreadable conversation").unwrap();

    let mut restarted = AntigravityScanner::new(Some(root), cache, true);
    let rebuilt = restarted.scan(true, false);
    assert_eq!(dashboard_total(&rebuilt), 60);
    assert_eq!(rebuilt.scan.cache_hits, 0);
    assert!(!rebuilt.scan.warnings.is_empty());
}

#[test]
fn partial_rpc_fallback_cannot_replace_sqlite_totals_or_prevent_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let path = root.join("conversations/partial.db");
    let cache = temp.path().join("cache");
    let open = || AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    let db = database(&path);
    step(&db, 0, 4, 1, Some(&usage(Some("fixture"), 57, 3, 0, 0, 0)));
    drop(db);
    assert_eq!(dashboard_total(&open().scan(false, false)), 60);

    let rpc = root.join(".token-monitor/rpc-cache/v1/partial");
    std::fs::create_dir_all(&rpc).unwrap();
    std::fs::write(rpc.join("usage.jsonl"),
        r#"{"recordType":"usage","stepIndex":0,"inputTokens":7}"#).unwrap();
    std::fs::write(&path, "temporarily unreadable conversation").unwrap();
    for rebuild in [true, false] {
        let scan = open().scan(rebuild, false);
        assert_eq!(dashboard_total(&scan), 60);
        assert!(!scan.scan.warnings.is_empty());
        assert_eq!(scan.scan.cache_hits, 0);
    }

    std::fs::remove_file(&path).unwrap();
    let db = database(&path);
    step(&db, 0, 4, 1, Some(&usage(Some("recovered"), 78, 2, 0, 0, 0)));
    drop(db);
    let mut scanner = open();
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 80);
    assert_eq!(scanner.scan(false, false).scan.cache_hits, 1);
}

#[test]
fn inaccessible_directory_keeps_disk_totals_until_a_complete_scan() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    let path = root.join("conversations/fixture.db");
    let cache = temp.path().join("cache");
    let open = || AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
    let db = database(&path);
    step(&db, 0, 4, 1, Some(&usage(Some("fixture"), 57, 3, 0, 0, 0)));
    drop(db);
    let mut scanner = open();
    assert_eq!(dashboard_total(&scanner.scan(false, false)), 60);

    // A non-directory is a deterministic enumeration failure on every OS,
    // including test runners that can bypass filesystem permissions.
    let directory = path.parent().unwrap();
    let offline = root.join("offline");
    std::fs::rename(directory, &offline).unwrap();
    std::fs::write(directory, "unavailable").unwrap();
    let partial = scanner.scan(false, false);
    assert_eq!(dashboard_total(&partial), 60);
    assert!(partial.scan.discovery_error.is_some());
    assert!(!partial.scan.warnings.is_empty());
    let retried = open().scan(true, false);
    assert_eq!(dashboard_total(&retried), 60);
    assert!(retried.scan.discovery_error.is_some());

    std::fs::remove_file(directory).unwrap();
    std::fs::rename(offline, directory).unwrap();
    let mut restarted = open();
    let recovered = restarted.scan(false, false);
    assert!(recovered.scan.discovery_error.is_none());
    assert_eq!(recovered.scan.cache_hits, 1);
    assert_eq!(dashboard_total(&recovered), 60);
    std::fs::remove_file(path).unwrap();
    assert_eq!(dashboard_total(&restarted.scan(false, false)), 0);
}

fn write_planner_transcript(root: &Path, text: &str) -> PathBuf {
    let path = root.join("brain/fixture/.system_generated/logs/transcript.jsonl");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn sqlite_planner_picks_up_a_late_transcript_without_a_db_write() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let db = database(&root.join("conversations/fixture.db"));
    step(&db, 0, 15, 1, None);
    drop(db);
    let mut scanner = AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
    let cold = scanner.scan(false, false);
    assert_eq!(cold.conversations[0].summary.estimated_turn_count, 1);
    assert_eq!(dashboard_total(&cold), 0);
    assert_eq!(scanner.scan(false, false).scan.cache_hits, 1);

    write_planner_transcript(
        &root,
        r#"{"type":"PLANNER_RESPONSE","step_index":0,"input_tokens":90,"output_tokens":10}"#,
    );
    let refreshed = scanner.scan(false, false);
    let detail = build_conversation_detail(&refreshed, "fixture").unwrap();
    assert_eq!(detail.turns[0].exact.total_tokens, 100);
    let mut fresh = AntigravityScanner::new(Some(root), temp.path().join("fresh"), false);
    let rebuilt = fresh.scan(true, false);
    assert_eq!(dashboard_total(&rebuilt), 100);
    assert_eq!(dashboard_total(&refreshed), dashboard_total(&rebuilt));
    assert_eq!(refreshed.conversations[0].summary.estimated_turn_count, 0);
    assert_eq!(scanner.scan(false, false).scan.cache_hits, 1);
}

#[test]
fn sqlite_planner_rechecks_transcript_changes_across_disk_cache_restarts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let db = database(&root.join("conversations/fixture.db"));
    step(&db, 0, 15, 1, None);
    step(&db, 1, 15, 1, None);
    drop(db);
    let first = r#"{"type":"PLANNER_RESPONSE","step_index":0,"input_tokens":100}"#;
    let second = r#"{"type":"PLANNER_RESPONSE","step_index":1,"input_tokens":200}"#;
    let path = write_planner_transcript(&root, first);
    let open = || AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
    assert_eq!(dashboard_total(&open().scan(false, false)), 100);
    assert_eq!(open().scan(false, false).scan.cache_hits, 1);

    std::fs::write(&path, format!("{first}\n{second}\n")).unwrap();
    let updated = open().scan(false, false);
    assert_eq!(open().scan(false, false).scan.cache_hits, 1);

    std::fs::remove_file(&path).unwrap();
    let removed = open().scan(false, false);
    assert_eq!(
        (dashboard_total(&updated), dashboard_total(&removed)),
        (300, 0)
    );
    assert_eq!(updated.conversations[0].summary.exact_turn_count, 2);
    assert_eq!(removed.conversations[0].summary.estimated_turn_count, 2);
}

#[test]
fn sqlite_planner_rechecks_a_cached_estimate_without_a_transcript_marker_once() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let db = database(&root.join("conversations/fixture.db"));
    step(&db, 0, 15, 1, None);
    drop(db);
    let open = || AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
    assert_eq!(dashboard_total(&open().scan(false, false)), 0);

    // Simulate a v6 cache written before SQLite transcript dependencies were tracked.
    let cache = Connection::open(open().cache_file_path()).unwrap();
    let payload: Vec<u8> = cache
        .query_row(
            "SELECT payload FROM conversation WHERE id='fixture'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut row: ScanCacheRow = serde_json::from_slice(&payload).unwrap();
    assert_eq!(row.entry.sqlite_needs_transcript.take(), Some(true));
    cache
        .execute(
            "UPDATE conversation SET payload=?1 WHERE id='fixture'",
            [serde_json::to_vec(&row).unwrap()],
        )
        .unwrap();
    drop(cache);

    write_planner_transcript(
        &root,
        r#"{"type":"PLANNER_RESPONSE","step_index":0,"input_tokens":90}"#,
    );
    assert_eq!(dashboard_total(&open().scan(false, false)), 90);
    assert_eq!(open().scan(false, false).scan.cache_hits, 1);
}

#[test]
fn sqlite_planner_ignores_transcript_changes_when_db_and_rpc_cover_all_steps() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let db = database(&root.join("conversations/fixture.db"));
    step(&db, 0, 15, 1, Some(&usage(None, 90, 10, 0, 0, 0)));
    step(&db, 1, 15, 1, None);
    drop(db);
    std::fs::write(rpc_file(&root, "fixture"), rpc_record(1, 200)).unwrap();
    let open = || AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
    assert_eq!(dashboard_total(&open().scan(false, false)), 300);

    write_planner_transcript(
        &root,
        r#"{"type":"PLANNER_RESPONSE","step_index":1,"input_tokens":999}"#,
    );
    let warm = open().scan(false, false);
    assert_eq!(warm.scan.cache_hits, 1);
    assert_eq!(dashboard_total(&warm), 300);
}

#[test]
fn sqlite_planner_preserves_exact_totals_when_its_supplement_cannot_be_read() {
    for rpc in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("data");
        let db = database(&root.join("conversations/fixture.db"));
        step(&db, 0, 15, 1, None);
        drop(db);
        let path = if rpc {
            rpc_file(&root, "fixture")
        } else {
            root.join("brain/fixture/.system_generated/logs/transcript.jsonl")
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let record = |tokens| {
            if rpc {
                format!("{{\"stepIndex\":0,\"inputTokens\":{tokens},\"outputTokens\":10}}\n")
            } else {
                format!("{{\"type\":\"PLANNER_RESPONSE\",\"step_index\":0,\"input_tokens\":{tokens},\"output_tokens\":10}}\n")
            }
        };
        std::fs::write(&path, record(90)).unwrap();
        let open = || AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
        let mut scanner = open();
        assert_eq!(dashboard_total(&scanner.scan(false, false)), 100);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let interrupted = scanner.scan(true, false);
        assert_eq!(dashboard_total(&interrupted), 100);
        assert!(!interrupted.scan.warnings.is_empty());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, record(80)).unwrap();
        let mut restarted = open();
        assert_eq!(dashboard_total(&restarted.scan(false, false)), 90);
        assert_eq!(restarted.scan(false, false).scan.cache_hits, 1);
    }
}

#[test]
fn generation_tier_overrides_stale_known_enum_in_summary_detail_and_disk_cache() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("data");
    let db = database(&root.join("conversations/tier.db"));
    // The step alone would resolve to Carbon High. The generation says Neon Medium.
    step(&db, 0, 15, 1, Some(&usage(Some("tier"), 20, 3, 0, 0, 0)));
    let mut inner = encode_varint_field(3, 1533);
    inner.extend(encode_bytes_field(19, b"gemini-4-neon"));
    inner.extend(encode_bytes_field(21, b"Gemini Neon (Medium)"));
    let mut bytes = encode_bytes_field(1, &inner);
    bytes.extend(encode_varint_field(2, 0));
    db.execute("INSERT INTO gen_metadata VALUES (0, ?1)", [bytes]).unwrap();
    drop(db);

    let open = || AntigravityScanner::new(Some(root.clone()), temp.path().join("cache"), true);
    let check = |scan: &ScanResult| {
        assert_eq!(scan.conversations[0].summary.primary_model_id, "gemini-4-neon-medium");
        let detail = build_conversation_detail(scan, "tier").unwrap();
        assert_eq!(detail.turns[0].model_id, "gemini-4-neon-medium");
        assert_eq!(dashboard_total(scan), 23);
    };
    check(&open().scan(false, false));

    // A cache from before the f21 reader must be refreshed exactly once.
    let cache = Connection::open(open().cache_file_path()).unwrap();
    let data: Vec<u8> = cache.query_row(
        "SELECT payload FROM conversation WHERE id='tier'", [], |row| row.get(0),
    ).unwrap();
    let mut row: ScanCacheRow = serde_json::from_slice(&data).unwrap();
    row.entry.fp.generation_model_version = 0;
    cache.execute("UPDATE conversation SET payload=?1 WHERE id='tier'",
        [serde_json::to_vec(&row).unwrap()]).unwrap();
    drop(cache);
    let refreshed = open().scan(false, false);
    assert_eq!(refreshed.scan.cache_misses, 1);
    check(&refreshed);
    let warm = open().scan(false, false);
    assert_eq!(warm.scan.cache_hits, 1);
    check(&warm);
}
