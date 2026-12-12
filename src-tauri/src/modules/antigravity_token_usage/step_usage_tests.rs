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
    let (_, _, _, groups, turns) = extract_from_sqlite_db_groups(path, rpc, transcript).unwrap();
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
    let cached: serde_json::Value =
        serde_json::from_slice(&std::fs::read(scanner.cache_file_path()).unwrap()).unwrap();
    assert_eq!(cached["schemaVersion"], 5);
    assert!(scanner
        .cache_file_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("scan-cache-v5-"));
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
    old.persist_disk_cache();
    let current = old.cache_file_path();
    let mut bytes: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&current).unwrap()).unwrap();
    bytes["schemaVersion"] = serde_json::json!(4);
    let legacy = old.legacy_cache_file_paths()[2].clone();
    std::fs::write(&legacy, serde_json::to_vec(&bytes).unwrap()).unwrap();
    assert!(current.starts_with(tmp.path()));
    std::fs::remove_file(&current).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), cache, true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.scan.cache_misses, 1);
    assert_eq!(dashboard_total(&scan), 110);
    assert!(!legacy.exists());
    assert!(scanner.cache_file_path().is_file());
}

#[test]
fn wrong_schema_at_v5_path_is_rejected_even_with_matching_source_fingerprint() {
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
    old.persist_disk_cache();
    let current = old.cache_file_path();
    let mut bytes: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&current).unwrap()).unwrap();
    bytes["schemaVersion"] = serde_json::json!(4);
    std::fs::write(&current, serde_json::to_vec(&bytes).unwrap()).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), cache, true);
    let scan = scanner.scan(false, false);
    assert_eq!(scan.scan.cache_misses, 1);
    assert_eq!(dashboard_total(&scan), 110);
}
