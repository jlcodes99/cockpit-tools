use super::protobuf::{encode_bytes_field, encode_varint_field};
use super::*;
use rusqlite::Connection;

fn write_conversation(root: &Path, id: &str, messages: &[&str]) {
    fs::create_dir_all(root.join("conversations")).unwrap();
    let db = Connection::open(root.join("conversations").join(format!("{id}.db"))).unwrap();
    db.execute_batch(
        "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, status INTEGER,
                             metadata BLOB, step_payload BLOB);
         CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB);",
    )
    .unwrap();
    for (idx, message) in messages.iter().enumerate() {
        let mut usage = encode_varint_field(1, 1427);
        usage.extend(encode_varint_field(2, 100));
        usage.extend(encode_varint_field(3, 10));
        usage.extend(encode_bytes_field(7, message.as_bytes()));
        let mut metadata = encode_bytes_field(9, &usage);
        metadata.extend(encode_bytes_field(
            1,
            &encode_varint_field(1, 1_791_000_000),
        ));
        db.execute(
            "INSERT INTO steps VALUES (?1, 15, 1, ?2, ?3)",
            rusqlite::params![idx as i64, metadata, b"reply"],
        )
        .unwrap();
    }
}

fn state(primary: &Path, cache: &Path, custom: bool) -> ScannerState {
    ScannerState {
        storage_dir: cache.to_path_buf(),
        custom_data_dir: custom.then(|| primary.to_string_lossy().into_owned()),
        scanner: AntigravityScanner::new(Some(primary.to_path_buf()), cache.to_path_buf(), true),
        cli_scanner: None,
        isolated_scanners: HashMap::new(),
        #[cfg(target_os = "windows")]
        instance_scanners: HashMap::new(),
    }
}

fn sync(state: &mut ScannerState, state_dirs: &[PathBuf], rebuild: bool) -> ScanResult {
    let mut scan = state.scanner.scan_for_merge(rebuild, false);
    let (roots, warnings) = t3_roots::discover_from_state_dirs(state_dirs);
    scan_isolated_roots(
        state,
        &mut scan,
        rebuild,
        (roots, warnings),
        Default::default(),
    );
    finalize_companion_scan(&mut scan);
    scan
}

fn profile(state_dir: &Path, account: &str) -> PathBuf {
    state_dir
        .join("providers/antigravity")
        .join(account)
        .join("antigravity-acp")
}

fn total(scan: &ScanResult) -> u64 {
    let query = DashboardQueryRequest {
        preset: Some("all".into()),
        ..Default::default()
    };
    aggregate_dashboard(scan, Some(&query), Utc::now())
        .summary
        .kpi
        .exact
        .total_tokens
}

#[test]
fn t3_usage_merges_profiles_when_desktop_root_is_missing_and_keeps_detail_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    let a = profile(&t3, "account-a");
    let b = profile(&t3, "account-b");
    write_conversation(&a, "conversation-a", &["message-a"]);
    write_conversation(&b, "conversation-b", &["message-b"]);
    let mut state = state(
        &tmp.path().join("missing-desktop"),
        &tmp.path().join("cache"),
        false,
    );

    let scan = sync(&mut state, &[t3.clone()], false);
    assert!(scan.scan.data_dir_exists);
    assert_eq!(scan.scan.total_db_files, 2);
    assert_eq!(scan.scan.cache_misses, 2);
    assert_eq!(scan.scan.cli_sessions_found, 2);
    assert_eq!(total(&scan), 220);
    for (id, root) in [("conversation-a", &a), ("conversation-b", &b)] {
        assert_eq!(
            scan.companion_data_dirs[id].as_ref(),
            root.canonicalize().unwrap()
        );
        let detail = build_conversation_detail(&scan, id).unwrap();
        assert_eq!(detail.turns[0].exact.total_tokens, 110);
        assert_eq!(detail.summary.client_source, ClientSourceKind::Cli);
        assert!(!root.join("scan-cache-v4.json").exists());
    }
    let cache_paths: Vec<_> = state
        .isolated_scanners
        .values()
        .map(|s| s.cache_file_path())
        .collect();
    assert_ne!(cache_paths[0], cache_paths[1]);
    assert!(cache_paths
        .iter()
        .all(|path| path.starts_with(&state.storage_dir) && path.is_file()));

    let warm = sync(&mut state, &[t3.clone()], false);
    assert_eq!(total(&warm), 220);
    assert_eq!(warm.scan.cache_hits, 2);
    assert_eq!(warm.scan.cache_misses, 0);
    let mut restarted = self::state(
        &tmp.path().join("missing-desktop"),
        &tmp.path().join("cache"),
        false,
    );
    let disk = sync(&mut restarted, &[t3.clone()], false);
    assert_eq!(disk.scan.cache_hits, 2);
    assert_eq!(total(&disk), 220);
    let rebuilt = sync(&mut restarted, &[t3], true);
    assert_eq!(total(&rebuilt), 220);
    assert_eq!(rebuilt.scan.cache_misses, 2);
}

#[test]
fn t3_usage_prefers_more_complete_duplicate_and_deduplicates_fork_messages() {
    let tmp = tempfile::tempdir().unwrap();
    let desktop = tmp.path().join("antigravity");
    let t3 = tmp.path().join("userdata");
    let a = profile(&t3, "account-a");
    let b = profile(&t3, "account-b");
    write_conversation(&desktop, "shared", &["message-1"]);
    write_conversation(&a, "shared", &["message-1", "message-2"]);
    write_conversation(&b, "fork", &["message-1", "message-3"]);
    write_conversation(&b, "shared", &["message-1"]);
    // Give the fork its real ancestry. Without a parent link or distinct age,
    // either top-level conversation may legitimately own an inherited response.
    Connection::open(b.join("conversation_summaries.db"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE conversation_summaries (
             conversation_id TEXT, title TEXT, preview TEXT, step_count INTEGER,
             last_modified_time TEXT, workspace_uris TEXT,
             status TEXT, project_id TEXT, agent_name TEXT,
             parent_conversation_id TEXT, nesting_depth INTEGER
         );
         INSERT INTO conversation_summaries VALUES ('fork', 'Fork', '', 2, '', '', '', '', '', 'shared', 1);",
        )
        .unwrap();
    let mut state = state(&desktop, &tmp.path().join("cache"), false);
    for rebuild in [false, false, true] {
        let scan = sync(&mut state, &[t3.clone()], rebuild);
        assert_eq!(scan.conversations.len(), 2);
        assert_eq!(total(&scan), 330);
        assert_eq!(
            scan.conversations[scan.index_by_id["fork"]]
                .summary
                .parent_conversation_id,
            "shared"
        );
        let shared = &scan.conversations[scan.index_by_id["shared"]];
        assert_eq!(shared.summary.exact.total_tokens, 220);
        assert_eq!(
            scan.companion_data_dirs["shared"].as_ref(),
            a.canonicalize().unwrap()
        );
        let detail = build_conversation_detail(&scan, "shared").unwrap();
        assert_eq!(detail.turns.len(), 2);
        assert_eq!(detail.turns[1].message_id.as_deref(), Some("message-2"));
        let fork = &scan.conversations[scan.index_by_id["fork"]];
        assert_eq!(fork.summary.exact.total_tokens, 110);
        assert_eq!(scan.scan.cli_sessions_found, 2);
    }
}

#[test]
fn t3_usage_discovers_new_profiles_and_prunes_removed_roots_on_refresh() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    let a = profile(&t3, "account-a");
    write_conversation(&a, "a", &["message-a"]);
    let mut state = state(
        &tmp.path().join("missing"),
        &tmp.path().join("cache"),
        false,
    );
    assert_eq!(total(&sync(&mut state, &[t3.clone()], false)), 110);
    let b = profile(&t3, "account-b");
    write_conversation(&b, "b", &["message-b"]);
    let added = sync(&mut state, &[t3.clone()], false);
    assert_eq!(total(&added), 220);
    assert_eq!(added.scan.cache_hits, 1);
    assert_eq!(added.scan.cache_misses, 1);
    assert_eq!(state.isolated_scanners.len(), 2);
    assert!(a.starts_with(tmp.path()));
    fs::remove_dir_all(&a).unwrap();
    let removed = sync(&mut state, &[t3.clone()], false);
    assert_eq!(state.isolated_scanners.len(), 1);
    assert!(!removed.index_by_id.contains_key("a"));
    assert_eq!(total(&removed), 110);
    assert!(b.starts_with(tmp.path()));
    fs::remove_dir_all(&b).unwrap();
    let empty = sync(&mut state, &[t3], false);
    assert!(state.isolated_scanners.is_empty());
    assert_eq!(total(&empty), 0);
    assert!(!empty.scan.data_dir_exists);
}

#[test]
fn t3_usage_custom_directory_remains_single_root() {
    let tmp = tempfile::tempdir().unwrap();
    let selected = tmp.path().join("selected");
    let t3 = tmp.path().join("userdata");
    write_conversation(&selected, "selected", &["message-selected"]);
    write_conversation(&profile(&t3, "account"), "other", &["message-other"]);
    let mut state = state(&selected, &tmp.path().join("cache"), true);
    let scan = sync(&mut state, &[t3], false);
    assert_eq!(total(&scan), 110);
    assert!(state.isolated_scanners.is_empty());
    assert!(!scan.index_by_id.contains_key("other"));
    // Exercise the production gate too: no real T3/default discovery is performed.
    assert_eq!(total(&scan_with_companions(&mut state, false)), 110);
}

#[test]
fn t3_usage_does_not_rescan_the_primary_root_as_a_companion() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    let root = profile(&t3, "account");
    write_conversation(&root, "same", &["same-message"]);
    let mut state = state(&root, &tmp.path().join("cache"), false);
    let scan = sync(&mut state, &[t3.clone(), t3], false);
    assert!(state.isolated_scanners.is_empty());
    assert_eq!(scan.scan.total_db_files, 1);
    assert_eq!(total(&scan), 110);
    assert!(scan.companion_data_dirs.is_empty());
}

#[test]
fn t3_usage_selects_all_copies_before_deduplicating_inherited_responses() {
    let tmp = tempfile::tempdir().unwrap();
    let desktop = tmp.path().join("antigravity");
    let t3 = tmp.path().join("userdata");
    let root = profile(&t3, "account");
    write_conversation(&desktop, "base", &["m1"]);
    write_conversation(&desktop, "fork", &["m1", "m2"]);
    write_conversation(&root, "base", &["m1", "m2"]);
    write_conversation(&root, "fork", &["m1", "m2", "m3"]);
    let mut state = state(&desktop, &tmp.path().join("cache"), false);
    for rebuild in [false, false, true] {
        let scan = sync(&mut state, &[t3.clone()], rebuild);
        assert_eq!(total(&scan), 330);
        assert_eq!(scan.scan.cli_sessions_found, 2);
        assert_eq!(
            build_conversation_detail(&scan, "base")
                .unwrap()
                .turns
                .len(),
            2
        );
        assert_eq!(
            build_conversation_detail(&scan, "fork")
                .unwrap()
                .turns
                .len(),
            3
        );
    }
}

#[test]
fn t3_usage_finalization_preserves_single_root_deduplication() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("antigravity");
    write_conversation(&root, "base", &["m1", "m1"]);
    write_conversation(&root, "fork", &["m1", "m2"]);
    let mut state = state(&root, &tmp.path().join("cache"), false);
    let old = state.scanner.scan(false, false);
    let new = sync(&mut state, &[], false);
    assert_eq!(total(&old), 220);
    assert_eq!(total(&new), total(&old));
    for id in ["base", "fork"] {
        assert_eq!(
            new.conversations[new.index_by_id[id]].summary.exact,
            old.conversations[old.index_by_id[id]].summary.exact
        );
    }
}

#[test]
fn t3_usage_deduplication_coalesces_raw_model_aliases_before_subtracting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("antigravity");
    write_conversation(&root, "base", &["shared"]);
    write_conversation(&root, "fork", &["unique", "shared"]);
    let db = Connection::open(root.join("conversations/fork.db")).unwrap();
    let mut usage = encode_varint_field(1, 1670); // Same canonical model as 1427.
    usage.extend(encode_varint_field(2, 1000));
    usage.extend(encode_varint_field(3, 10));
    usage.extend(encode_bytes_field(7, b"shared"));
    let mut metadata = encode_bytes_field(9, &usage);
    metadata.extend(encode_bytes_field(
        1,
        &encode_varint_field(1, 1_791_000_000),
    ));
    db.execute("UPDATE steps SET metadata=?1 WHERE idx=1", [metadata])
        .unwrap();
    drop(db);
    let mut state = state(&root, &tmp.path().join("cache"), false);
    let baseline = state.scanner.scan(false, false);
    assert_eq!(total(&baseline), 220);
    let merged = sync(&mut state, &[], false);
    assert_eq!(total(&merged), 220);
    assert_eq!(
        merged.conversations[merged.index_by_id["fork"]]
            .summary
            .exact
            .total_tokens,
        110
    );
}

#[test]
fn t3_usage_without_message_ids_does_not_merge_unrelated_responses() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    write_conversation(&profile(&t3, "a"), "a", &[""]);
    write_conversation(&profile(&t3, "b"), "b", &[""]);
    let mut state = state(
        &tmp.path().join("missing"),
        &tmp.path().join("cache"),
        false,
    );
    assert_eq!(total(&sync(&mut state, &[t3], false)), 220);
}

#[test]
fn t3_usage_removing_best_copy_restores_remaining_detail_source() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    let a = profile(&t3, "a");
    let b = profile(&t3, "b");
    write_conversation(&a, "shared", &["m1"]);
    write_conversation(&b, "shared", &["m1", "m2"]);
    let mut state = state(
        &tmp.path().join("missing"),
        &tmp.path().join("cache"),
        false,
    );
    assert_eq!(total(&sync(&mut state, &[t3.clone()], false)), 220);
    assert!(b.starts_with(tmp.path()));
    fs::remove_dir_all(&b).unwrap();
    let scan = sync(&mut state, &[t3], false);
    assert_eq!(total(&scan), 110);
    assert_eq!(
        scan.companion_data_dirs["shared"].as_ref(),
        a.canonicalize().unwrap()
    );
    assert_eq!(
        build_conversation_detail(&scan, "shared")
            .unwrap()
            .turns
            .len(),
        1
    );
}

#[test]
fn t3_usage_reports_corrupt_root_without_hiding_healthy_usage() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    let bad = profile(&t3, "bad");
    let good = profile(&t3, "good");
    fs::create_dir_all(bad.join("conversations")).unwrap();
    fs::write(bad.join("conversations/broken.db"), b"not a sqlite db").unwrap();
    write_conversation(&good, "good", &["good-message"]);
    let mut state = state(
        &tmp.path().join("missing"),
        &tmp.path().join("cache"),
        false,
    );
    let scan = sync(&mut state, &[t3], false);
    assert_eq!(total(&scan), 110);
    assert!(scan
        .scan
        .warnings
        .iter()
        .any(|warning| warning.contains("broken")));
}

#[test]
fn t3_directory_failure_keeps_scanners_until_discovery_recovers() {
    let tmp = tempfile::tempdir().unwrap();
    let t3 = tmp.path().join("userdata");
    write_conversation(&profile(&t3, "good"), "good", &["message"]);
    let mut state = state(
        &tmp.path().join("missing"),
        &tmp.path().join("cache"),
        false,
    );
    let dirs = [t3.clone()];
    assert_eq!(total(&sync(&mut state, &dirs, false)), 110);
    let providers = t3.join("providers");
    let backup = t3.join("saved-providers");
    fs::rename(&providers, &backup).unwrap();
    fs::write(&providers, b"not a directory").unwrap();
    assert!(sync(&mut state, &dirs, true).scan.discovery_error.is_some());
    assert_eq!(state.isolated_scanners.len(), 1);
    fs::remove_file(providers.clone()).unwrap();
    fs::rename(backup, providers).unwrap();
    let restored = sync(&mut state, &dirs, false);
    assert!(restored.scan.discovery_error.is_none());
    assert_eq!(total(&restored), 110);
}

#[test]
fn orca_slots_merge_with_t3_and_use_the_winning_store_for_details_and_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let orca = tmp.path().join("orca");
    let gemini = tmp.path().join(".gemini");
    let t3 = tmp.path().join("t3");
    let slot = orca.join("agy-sessions").join("a".repeat(32));
    let fallback = gemini.join("sessions").join("b".repeat(32));
    let cache = tmp.path().join("cache");
    write_conversation(&profile(&t3, "profile"), "migrated", &["first"]);
    write_conversation(&slot, "migrated", &["first", "second"]);
    write_conversation(&fallback, "other", &["third"]);
    let desktop = gemini.join("antigravity");
    let sync_slots = |state: &mut ScannerState, rebuild| {
        let mut scan = state.scanner.scan_for_merge(rebuild, false);
        scan_isolated_roots(
            state,
            &mut scan,
            rebuild,
            t3_roots::discover_from_state_dirs(std::slice::from_ref(&t3)),
            orca_roots::discover_from_dirs(Some(&orca), Some(&gemini)),
        );
        finalize_companion_scan(&mut scan);
        scan
    };
    let mut scanners = state(&desktop, &cache, false);
    for (rebuild, hits) in [(false, 0), (false, 3), (true, 0)] {
        let scan = sync_slots(&mut scanners, rebuild);
        assert_eq!(total(&scan), 330);
        assert_eq!(scan.scan.cli_sessions_found, 2);
        assert_eq!(scan.scan.total_db_files, 3);
        assert_eq!(scan.scan.cache_hits, hits);
        assert_eq!(
            scan.companion_data_dirs["migrated"].as_ref(),
            slot.canonicalize().unwrap()
        );
        assert_eq!(
            build_conversation_detail(&scan, "migrated")
                .unwrap()
                .turns
                .len(),
            2
        );
    }
    for dir in [&slot, &fallback] {
        let scanner = &scanners.isolated_scanners[&dir.canonicalize().unwrap()];
        assert!(scanner
            .cache_file_path()
            .starts_with(cache.join("orca_cache")));
        assert!(scanner.cache_file_path().is_file());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }
    let mut restarted = state(&desktop, &cache, false);
    assert_eq!(sync_slots(&mut restarted, false).scan.cache_hits, 3);
    fs::rename(&slot, tmp.path().join("retired")).unwrap();
    let after = sync_slots(&mut restarted, false);
    assert_eq!(total(&after), 220);
    assert_eq!(restarted.isolated_scanners.len(), 2);
    let mut custom = state(&fallback, &cache, true);
    assert_eq!(total(&sync_slots(&mut custom, false)), 110);
    assert!(custom.isolated_scanners.is_empty());
}
