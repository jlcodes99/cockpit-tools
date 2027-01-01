use super::*;
use crate::modules::antigravity_token_usage::audit::{
    finalize_companion_scan, merge_companion_scan,
};
use crate::modules::antigravity_token_usage::protobuf::{encode_bytes_field, encode_varint_field};

#[test]
fn preserves_legacy_cache_until_replacement_is_published() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("agy-data");
    std::fs::create_dir(&root).unwrap();
    let mut scanner = AntigravityScanner::new(Some(root), tmp.path().join("cockpit-cache"), true);
    let replacement = scanner.cache_file_path();
    std::fs::create_dir_all(&replacement).expect("block the replacement path");
    let legacy = scanner.legacy_cache_file_paths()[3].clone();
    std::fs::write(&legacy, b"previous cache").expect("write legacy cache");

    scanner.write_scan_cache(HashMap::new(), true);
    assert_eq!(std::fs::read(&legacy).unwrap(), b"previous cache");

    std::fs::remove_dir(&replacement).expect("unblock the replacement path");
    scanner.write_scan_cache(HashMap::new(), true);
    assert!(replacement.is_file());
    assert!(!legacy.exists());
}

#[test]
fn scans_and_merges_instance_databases_without_touching_antigravity_dirs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let data_dir = tmp.path().join("agy-data");
    let cache_dir = tmp.path().join("cockpit-cache");
    let conv_dir = data_dir.join("conversations");
    std::fs::create_dir_all(&conv_dir).expect("conv_dir");

    let db_path = conv_dir.join("conv-1.db");
    {
        let conn = Connection::open(&db_path).expect("open sqlite");
        conn.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER, metadata BLOB, step_payload BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);",
        )
        .expect("create tables");

        let mut ts = Vec::new();
        ts.extend_from_slice(&encode_varint_field(1, 1_731_628_800));
        let mut usage = Vec::new();
        usage.extend_from_slice(&encode_varint_field(1, 1427));
        usage.extend_from_slice(&encode_varint_field(2, 1000));
        usage.extend_from_slice(&encode_varint_field(3, 300));
        usage.extend_from_slice(&encode_varint_field(5, 4000));
        usage.extend_from_slice(&encode_varint_field(7, b"msg-test-1".len() as u64));
        // replace field 7 properly using encode_bytes_field:
        usage.truncate(0);
        usage.extend_from_slice(&encode_varint_field(1, 1427));
        usage.extend_from_slice(&encode_varint_field(2, 1000));
        usage.extend_from_slice(&encode_varint_field(3, 300));
        usage.extend_from_slice(&encode_varint_field(5, 4000));
        usage.extend_from_slice(&encode_bytes_field(7, b"msg-test-1"));
        usage.extend_from_slice(&encode_varint_field(9, 200));
        usage.extend_from_slice(&encode_varint_field(10, 100));

        let mut meta = Vec::new();
        meta.extend_from_slice(&encode_bytes_field(1, &ts));
        meta.extend_from_slice(&encode_bytes_field(9, &usage));

        conn.execute(
            "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (0, 15, 1, ?1, ?2)",
            rusqlite::params![meta, b"hello"],
        )
        .expect("insert step");
    }

    let mut scanner = AntigravityScanner::new(Some(data_dir.clone()), cache_dir.clone(), true);
    let res1 = scanner.scan(false, false);
    assert_eq!(res1.scan.total_db_files, 1);
    assert_eq!(res1.scan.cache_misses, 1);
    assert_eq!(res1.conversations.len(), 1);
    let c = &res1.conversations[0];
    assert_eq!(c.summary.primary_model_id, "gemini-4-carbon-high");
    assert_eq!(c.summary.exact.input_tokens, 1000);
    assert_eq!(c.summary.exact.thinking_tokens, 200);
    assert_eq!(c.summary.exact.output_tokens, 100);
    assert_eq!(c.summary.exact.cache_read_tokens, 4000);
    assert_eq!(c.summary.exact.total_tokens, 5300);

    // Verify on-demand detail extraction recovers full per-turn record including message_id
    let detail = build_conversation_detail(&res1, "conv-1").expect("detail");
    assert_eq!(detail.turns.len(), 1);
    assert_eq!(detail.turns[0].message_id.as_deref(), Some("msg-test-1"));
    assert_eq!(detail.turns[0].exact.total_tokens, 5300);

    // Second scan hits cache and reloads cleanly from disk cache
    let mut scanner2 = AntigravityScanner::new(Some(data_dir.clone()), cache_dir.clone(), true);
    let res2 = scanner2.scan(false, false);
    assert_eq!(res2.scan.cache_hits, 1);
    assert_eq!(res2.scan.cache_misses, 0);
    assert_eq!(res2.conversations[0].summary.exact.total_tokens, 5300);

    // Verify cache was written in `cache_dir` and NOT inside `data_dir`
    assert!(cache_dir.exists());
    assert!(!data_dir.join("scan-cache-v5.json").exists());

    let secondary = tmp.path().join("secondary");
    let secondary_dbs = secondary.join("conversations");
    std::fs::create_dir_all(&secondary_dbs).unwrap();
    std::fs::copy(&db_path, secondary_dbs.join("conv-1.db")).unwrap();
    write_test_usage_db(
        &secondary_dbs.join("conv-2.db"),
        &[(0, 1_731_628_800, "msg-test-2", 1000, 100, 200, 4000)],
    );
    let mut secondary_scanner = AntigravityScanner::new(
        Some(secondary.clone()),
        tmp.path().join("secondary-cache"),
        true,
    );
    let mut aggregate = res2;
    crate::modules::antigravity_token_usage::audit::merge_companion_scan(
        &mut aggregate,
        secondary_scanner.scan_for_merge(false, false),
        ClientSourceKind::Desktop,
    );
    finalize_companion_scan(&mut aggregate);

    assert_eq!(aggregate.conversations.len(), 2);
    assert_eq!(
        aggregate.scan.instance_data_dirs,
        [secondary.to_string_lossy()]
    );
    assert!(aggregate.companion_data_dirs.get("conv-1").is_none());
    let query = super::super::types::DashboardQueryRequest {
        preset: Some("all".into()),
        ..Default::default()
    };
    let dashboard =
        super::super::aggregator::aggregate_dashboard(&aggregate, Some(&query), Utc::now());
    assert_eq!(dashboard.summary.kpi.exact.total_tokens, 10_600);
    assert_eq!(
        build_conversation_detail(&aggregate, "conv-2")
            .unwrap()
            .turns[0]
            .exact
            .total_tokens,
        5300
    );
    assert!(!secondary.join("scan-cache-v5.json").exists());
}

fn write_test_usage_db(db_path: &Path, rows: &[(usize, u64, &str, u64, u64, u64, u64)]) {
    let conn = Connection::open(db_path).expect("open sqlite");
    conn.execute_batch(
        "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER, metadata BLOB, step_payload BLOB);
         CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);",
    )
    .expect("create tables");

    for &(idx, ts_secs, msg_id, input, output, thinking, cache_read) in rows {
        let ts = encode_varint_field(1, ts_secs);
        let mut usage = encode_varint_field(1, 1427);
        usage.extend_from_slice(&encode_varint_field(2, input));
        usage.extend_from_slice(&encode_varint_field(3, output + thinking));
        usage.extend_from_slice(&encode_varint_field(5, cache_read));
        if !msg_id.is_empty() {
            usage.extend_from_slice(&encode_bytes_field(7, msg_id.as_bytes()));
        }
        usage.extend_from_slice(&encode_varint_field(9, thinking));
        usage.extend_from_slice(&encode_varint_field(10, output));

        let mut meta = Vec::new();
        meta.extend_from_slice(&encode_bytes_field(1, &ts));
        meta.extend_from_slice(&encode_bytes_field(9, &usage));

        conn.execute(
            "INSERT INTO steps (idx, step_type, status, metadata, step_payload) VALUES (?1, 15, 1, ?2, ?3)",
            rusqlite::params![idx as i64, meta, b"hello"],
        )
        .expect("insert step");
    }
}

#[test]
fn deduplicates_inherited_message_ids_across_forked_and_companion_conversations() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("antigravity");
    let cache_dir = tmp.path().join("cockpit-cache");
    let conv_dir = root.join("conversations");
    std::fs::create_dir_all(&conv_dir).expect("conv_dir");

    // Parent + top-level fork (empty parent_conversation_id) + child fork linked via conversation_parents
    let sum_db = Connection::open(root.join("conversation_summaries.db")).expect("summaries");
    sum_db
        .execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT, title TEXT, preview TEXT, step_count INTEGER,
                last_modified_time TEXT, workspace_uris TEXT, status TEXT, project_id TEXT,
                agent_name TEXT, parent_conversation_id TEXT, nesting_depth INTEGER
             );
             CREATE TABLE conversation_parents (
                conversation_id TEXT, parent_id TEXT
             );
             INSERT INTO conversation_summaries VALUES
               ('conv-parent', 'Parent Chat', '', 2, '2026-12-01T10:00:00.000Z', 'file:///E:/proj', '', '', '', '', 0),
               ('conv-top-fork', 'Top-level Fork', '', 3, '2026-12-02T10:00:00.000Z', 'file:///E:/proj', '', '', '', '', 0);
             INSERT INTO conversation_parents VALUES
               ('conv-child-fork', 'conv-parent');",
        )
        .expect("insert summaries");

    // Parent has 2 turns in minute 1_731_628_800..810 (5300 + 2000 = 7300)
    write_test_usage_db(
        &conv_dir.join("conv-parent.db"),
        &[
            (0, 1_731_628_800, "msg-shared-1", 1000, 100, 200, 4000),
            (1, 1_731_628_810, "msg-shared-2", 500, 100, 0, 1400),
        ],
    );
    // Child fork copies both parent turns AND adds 1 new turn in the SAME minute bucket (+1500)
    write_test_usage_db(
        &conv_dir.join("conv-child-fork.db"),
        &[
            (0, 1_731_628_800, "msg-shared-1", 1000, 100, 200, 4000),
            (1, 1_731_628_810, "msg-shared-2", 500, 100, 0, 1400),
            (2, 1_731_628_820, "msg-child-new", 400, 100, 0, 1000),
        ],
    );
    // Top-level fork (no parent_id in summaries) copies both parent turns, adding 0 new turns
    write_test_usage_db(
        &conv_dir.join("conv-top-fork.db"),
        &[
            (0, 1_731_628_800, "msg-shared-1", 1000, 100, 200, 4000),
            (1, 1_731_628_810, "msg-shared-2", 500, 100, 0, 1400),
        ],
    );

    let mut scanner = AntigravityScanner::new(Some(root.clone()), cache_dir.clone(), true);
    let res1 = scanner.scan(false, false);

    let parent = &res1.conversations[res1.index_by_id["conv-parent"]];
    let child = &res1.conversations[res1.index_by_id["conv-child-fork"]];
    let top_fork = &res1.conversations[res1.index_by_id["conv-top-fork"]];

    assert_eq!(parent.summary.exact.total_tokens, 7300);
    assert_eq!(parent.summary.exact_turn_count, 2);
    assert_eq!(child.summary.parent_conversation_id, "conv-parent");
    assert_eq!(child.summary.exact.total_tokens, 1500);
    assert_eq!(child.summary.exact_turn_count, 1);
    assert_eq!(top_fork.summary.exact.total_tokens, 0);
    assert_eq!(top_fork.summary.exact_turn_count, 0);

    // Conversation detail still recovers full on-disk turns for any fork
    let fork_detail = build_conversation_detail(&res1, "conv-top-fork").expect("detail");
    assert_eq!(fork_detail.turns.len(), 2);

    // Add a brand-new fork while existing DBs hit warm v4 disk cache
    write_test_usage_db(
        &conv_dir.join("conv-late-fork.db"),
        &[
            (0, 1_731_628_800, "msg-shared-1", 1000, 100, 200, 4000),
            (1, 1_731_628_900, "msg-late-new", 200, 100, 0, 600),
        ],
    );
    let mut scanner2 = AntigravityScanner::new(Some(root), cache_dir, true);
    let mut res2 = scanner2.scan(false, false);
    assert_eq!(res2.scan.cache_hits, 3);
    assert_eq!(res2.scan.cache_misses, 1);
    assert_eq!(
        res2.conversations[res2.index_by_id["conv-late-fork"]]
            .summary
            .exact
            .total_tokens,
        900
    );

    // Cross-root companion merge must also deduplicate shared message_ids across distinct conv IDs
    let companion = tmp.path().join("secondary");
    let companion_convs = companion.join("conversations");
    std::fs::create_dir_all(&companion_convs).unwrap();
    write_test_usage_db(
        &companion_convs.join("conv-companion-fork.db"),
        &[
            (0, 1_731_628_800, "msg-shared-1", 1000, 100, 200, 4000),
            (1, 1_731_629_000, "msg-companion-new", 300, 50, 0, 450),
        ],
    );
    let mut comp_scanner =
        AntigravityScanner::new(Some(companion), tmp.path().join("comp-cache"), false);
    res2 = scanner2.scan_for_merge(false, false);
    merge_companion_scan(
        &mut res2,
        comp_scanner.scan_for_merge(false, false),
        ClientSourceKind::Desktop,
    );
    finalize_companion_scan(&mut res2);
    let comp_conv = &res2.conversations[res2.index_by_id["conv-companion-fork"]];
    assert_eq!(comp_conv.summary.exact.total_tokens, 800);
    assert_eq!(comp_conv.summary.exact_turn_count, 1);

    let query = super::super::types::DashboardQueryRequest {
        preset: Some("all".into()),
        ..Default::default()
    };
    let dashboard = super::super::aggregator::aggregate_dashboard(&res2, Some(&query), Utc::now());
    // 7300 (parent) + 1500 (child) + 0 (top-fork) + 900 (late-fork) + 800 (companion) = 10,500
    assert_eq!(dashboard.summary.kpi.exact.total_tokens, 10_500);
    assert_eq!(dashboard.summary.kpi.exact_turns, 5);
}

fn write_summaries(root: &Path) {
    std::fs::create_dir_all(root.join("conversations")).unwrap();
    let db = Connection::open(root.join("conversation_summaries.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE conversation_summaries (
            conversation_id TEXT, title TEXT, preview TEXT, step_count INTEGER,
            last_modified_time TEXT, workspace_uris TEXT
         );
         INSERT INTO conversation_summaries VALUES
           ('desktop-only', 'Desktop', '', 0, '', ''),
           ('cli-only', 'CLI', '', 0, '', ''),
           ('both', 'Shared', '', 0, '', ''),
           ('summary-only', 'Unknown source', '', 0, '', '');",
    )
    .unwrap();
}

fn write_conversation(root: &Path, id: &str, with_usage: bool) {
    let db = Connection::open(root.join("conversations").join(format!("{id}.db"))).unwrap();
    db.execute_batch(
        "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER,
                             metadata BLOB, step_payload BLOB);
         CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);",
    )
    .unwrap();
    if with_usage {
        let mut usage = encode_varint_field(1, 1427);
        usage.extend(encode_varint_field(2, 100));
        usage.extend(encode_varint_field(3, 10));
        let metadata = encode_bytes_field(9, &usage);
        db.execute(
            "INSERT INTO steps VALUES (0, 15, 1, ?1, ?2)",
            rusqlite::params![metadata, b"reply"],
        )
        .unwrap();
    }
}

#[test]
fn keeps_cli_usage_and_its_turn_details_when_the_desktop_has_only_a_summary() {
    let sandbox = tempfile::tempdir().unwrap();
    let desktop = sandbox.path().join("antigravity");
    let cli = sandbox.path().join("antigravity-cli");
    write_summaries(&desktop);
    write_summaries(&cli);
    write_conversation(&desktop, "desktop-only", false);
    write_conversation(&cli, "cli-only", true);
    write_conversation(&desktop, "both", true);
    write_conversation(&cli, "both", true);
    let mut desktop =
        AntigravityScanner::new(Some(desktop), sandbox.path().join("desktop-cache"), false);
    let mut cli = AntigravityScanner::new(Some(cli), sandbox.path().join("cli-cache"), false);

    let desktop_only = desktop.scan(true, true);
    assert!(!desktop_only.index_by_id.contains_key("cli-only"));
    let desktop_zero = &desktop_only.conversations[desktop_only.index_by_id["desktop-only"]];
    assert_eq!(desktop_zero.summary.exact.total_tokens, 0);
    assert_eq!(desktop_zero.summary.data_source, DataSourceKind::SqliteDb);

    let cli_only = cli.scan(true, true);
    assert!(!cli_only.index_by_id.contains_key("desktop-only"));
    let cli_row = &cli_only.conversations[cli_only.index_by_id["cli-only"]];
    assert_eq!(cli_row.summary.client_source, ClientSourceKind::Cli);
    let expected = cli_row.summary.exact.total_tokens;
    assert!(expected > 0);
    assert!(cli_only.index_by_id.contains_key("summary-only"));

    let mut merged = desktop.scan_for_merge(true, false);
    assert_eq!(
        merged.conversations[merged.index_by_id["cli-only"]]
            .summary
            .turn_count,
        0
    );
    merge_companion_scan(
        &mut merged,
        cli.scan_for_merge(true, false),
        ClientSourceKind::Cli,
    );
    finalize_companion_scan(&mut merged);
    let merged_cli = &merged.conversations[merged.index_by_id["cli-only"]];
    assert_eq!(merged_cli.summary.client_source, ClientSourceKind::Cli);
    assert_eq!(merged_cli.summary.exact.total_tokens, expected);
    let details = build_conversation_detail(&merged, "cli-only").unwrap();
    assert_eq!(details.turns[0].exact.total_tokens, expected);
    assert_eq!(merged.conversations.len(), 4);
    let shared = &merged.conversations[merged.index_by_id["both"]];
    assert_eq!(shared.summary.client_source, ClientSourceKind::Desktop);
    assert_eq!(shared.summary.exact.total_tokens, expected);
}

#[test]
fn deleted_usage_survives_rebuild_restart_and_restoration_without_double_counting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("antigravity");
    let cache = tmp.path().join("cache");
    let dir = root.join("conversations");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("example.db");
    let rows = [(0, 1_731_628_800, "sample", 1000, 100, 200, 4000)];
    let scan = |keep, rebuild| {
        let mut scanner = AntigravityScanner::new(Some(root.clone()), cache.clone(), true);
        scanner.retain_deleted = keep;
        scanner.scan(rebuild, true).conversations.iter()
            .map(|row| row.summary.exact.total_tokens).sum::<u64>()
    };
    write_test_usage_db(&file, &rows);
    assert_eq!(scan(true, false), 5300);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(scan(true, true), 5300);
    assert_eq!(scan(true, false), 5300);
    write_test_usage_db(&file, &rows);
    assert_eq!(scan(true, false), 5300);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(scan(false, false), 0);
    assert_eq!(scan(true, false), 0);
}
