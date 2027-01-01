use super::*;
use std::time::Duration;

const META: &str = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"shared\"},\"timestamp\":\"2026-01-01T00:00:00.120Z\"}\r\n";
const PAGED: &str = r#"{"type":"session_meta","payload":{"id":"shared","history_base":{"thread_id":"parent","end_byte_offset":42}}}"#;
const EVENT_MS: u64 = 1_767_225_600_120;

fn fixture(root: &Path, name: &str, content: &str, modified_ms: u64) -> CodexSyncInstance {
    let data_dir = root.join(name);
    let sessions = data_dir.join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    let path = sessions.join("rollout-thread.jsonl");
    fs::write(&path, content).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(modified_ms))
        .unwrap();
    CodexSyncInstance {
        id: name.into(),
        name: name.into(),
        data_dir,
        last_pid: None,
    }
}

fn snapshot(instance: &CodexSyncInstance) -> ThreadSnapshot {
    let mut snapshots = load_thread_snapshots(instance).unwrap();
    assert_eq!(snapshots.len(), 1);
    snapshots.pop().unwrap()
}

fn assert_no_history_updates(a: &CodexSyncInstance, b: &CodexSyncInstance) {
    let pair = [snapshot(a), snapshot(b)];
    let merged = merge_thread_snapshots(&pair).unwrap();
    for current in &pair {
        assert!(plan_thread_sync(Some(current), &merged).unwrap().is_none());
    }
}

#[test]
fn identical_rollouts_ignore_event_to_mtime_drift_and_mtime_tiebreaks() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", META, EVENT_MS - 1);
    let b = fixture(temp.path(), "b", META, EVENT_MS - 1);
    let one = snapshot(&a);
    assert_eq!(one.freshness.activity_ms, EVENT_MS as i128);
    assert_eq!(one.freshness.rollout_modified_ms, (EVENT_MS - 1) as i128);
    assert!(plan_thread_sync(Some(&one), &one).unwrap().is_none());
    assert_no_history_updates(&a, &b);

    let c = fixture(temp.path(), "c", META, EVENT_MS + 3_600_000);
    assert_no_history_updates(&a, &c);
}

#[test]
fn compressed_current_head_skips_ancestor_and_unchanged_paginated_history() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", PAGED, EVENT_MS);
    let b = fixture(temp.path(), "b", META, EVENT_MS + 1);
    let sessions = b.data_dir.join("sessions");
    let current = sessions.join("rollout-current.jsonl");
    let compressed = current.with_extension("jsonl.zst");
    fs::write(
        &compressed,
        zstd::stream::encode_all(PAGED.as_bytes(), 1).unwrap(),
    )
    .unwrap();
    // The old plain segment shares the ID. Only the stored head is eligible.
    let stored = current.to_str().unwrap();
    let db = rusqlite::Connection::open(b.data_dir.join("state_5.sqlite")).unwrap();
    db.execute("CREATE TABLE threads (id TEXT, rollout_path TEXT)", [])
        .unwrap();
    db.execute("INSERT INTO threads VALUES ('shared', ?1)", [stored])
        .unwrap();
    drop(db);

    assert_eq!(snapshot(&b).rollout_path, compressed);
    assert_no_history_updates(&a, &b);
    assert!(!current.exists());
    // A real transfer of a single paginated segment must still fail.
    assert!(validate_rollout_copy_target(&snapshot(&a), &current, PAGED.as_bytes()).is_err());
}

#[test]
fn missing_or_older_persisted_index_can_be_repaired_without_copying_history() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", PAGED, EVENT_MS);
    let b = fixture(temp.path(), "b", PAGED, EVENT_MS - 3_600_000);
    let entry =
        json!({"id":"shared","thread_name":"source","updated_at":"2026-01-01T00:00:00.120Z"});
    fs::write(a.data_dir.join(SESSION_INDEX_FILE), entry.to_string()).unwrap();
    let target_index = b.data_dir.join(SESSION_INDEX_FILE);
    for missing in [true, false] {
        if !missing {
            let local =
                json!({"id":"shared","thread_name":"previous","updated_at":"2025-12-01T00:00:00Z"});
            fs::write(&target_index, local.to_string()).unwrap();
        }
        let pair = [snapshot(&a), snapshot(&b)];
        let merged = merge_thread_snapshots(&pair).unwrap();
        let item = plan_thread_sync(Some(&pair[1]), &merged).unwrap().unwrap();
        assert!(matches!(item.action, ThreadSyncAction::IndexOnly { .. }));
        sync_thread_plan_to_instance_with_rebuild(&b, &[item], &[], |_| panic!("index only"))
            .unwrap();
        assert_eq!(
            read_session_index_map(&b.data_dir).unwrap()["shared"],
            entry
        );
        assert_eq!(fs::read(&pair[1].rollout_path).unwrap(), PAGED.as_bytes());
        assert_no_history_updates(&a, &b);
    }
}

#[test]
fn create_and_append_keep_original_bytes_and_converge() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", META, EVENT_MS - 1);
    let original = snapshot(&a);
    let new = plan_thread_sync(None, &original).unwrap().unwrap();
    assert!(matches!(new.action, ThreadSyncAction::Create));
    let mut b = a.clone();
    b.data_dir = temp.path().join("b");
    let path = resolve_target_rollout_path(&original, &b.data_dir, None).unwrap();
    let action = validate_rollout_copy_target(&original, &path, META.as_bytes()).unwrap();
    copy_prepared_rollout(&original, &path, META.as_bytes(), action, || Ok(())).unwrap();
    // The new copy gets a fallback catalog entry. It must not bounce back to
    // the unindexed source as another "update" on the next run.
    upsert_session_index_entries(&b.data_dir, &[new]).unwrap();
    assert_eq!(snapshot(&b).freshness.rollout_modified_ms, EVENT_MS as i128);
    assert_no_history_updates(&a, &b);

    let full = format!("{META}{{\"type\":\"event_msg\",\"payload\":{{\"text\":\"你好\"}}}}\r\n");
    fs::write(&original.rollout_path, &full).unwrap();
    let pair = [snapshot(&a), snapshot(&b)];
    let merged = merge_thread_snapshots(&pair).unwrap();
    let item = plan_thread_sync(Some(&pair[1]), &merged).unwrap().unwrap();
    assert!(matches!(item.action, ThreadSyncAction::Update(ref p) if p == &path));
    let bytes = rollout_snapshot_bytes(&item.snapshot).unwrap();
    let action = validate_rollout_copy_target(&item.snapshot, &path, &bytes).unwrap();
    assert!(matches!(action, RolloutCopyAction::Append(_)));
    copy_prepared_rollout(&item.snapshot, &path, &bytes, action, || Ok(())).unwrap();
    upsert_session_index_entries(&b.data_dir, &[item]).unwrap();
    assert_eq!(fs::read(path).unwrap(), full.as_bytes());
    assert_no_history_updates(&a, &b);
}

#[test]
fn workspace_repair_is_independent_of_rollout_time() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", META, EVENT_MS - 1);
    let mut one = snapshot(&a);
    one.workspace_root = Some(temp.path().to_str().unwrap().to_owned());
    assert!(plan_thread_sync(Some(&one), &one).unwrap().is_none());
    let expected = [one];
    assert_eq!(
        find_missing_thread_workspace_roots(&a.data_dir, &expected)
            .unwrap()
            .len(),
        1
    );
    assert!(update_global_state_thread_workspaces(&a.data_dir, &expected).unwrap());
    assert!(find_missing_thread_workspace_roots(&a.data_dir, &expected)
        .unwrap()
        .is_empty());
    assert!(!update_global_state_thread_workspaces(&a.data_dir, &expected).unwrap());
}

#[test]
fn equal_size_and_mtime_never_mask_a_fork() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a", &format!("{META}{{\"n\":1}}\n"), EVENT_MS);
    let b = fixture(temp.path(), "b", &format!("{META}{{\"n\":2}}\n"), EVENT_MS);
    assert!(merge_thread_snapshots(&[snapshot(&a), snapshot(&b)]).is_err());
}

#[test]
fn planned_index_repair_does_not_revert_a_newer_title_or_changed_history() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "source", META, EVENT_MS);
    let b = fixture(temp.path(), "target", META, EVENT_MS);
    let source = json!({"id":"shared","thread_name":"source","updated_at":"2026-01-02T00:00:00Z"});
    fs::write(a.data_dir.join(SESSION_INDEX_FILE), source.to_string()).unwrap();
    let pair = [snapshot(&a), snapshot(&b)];
    let merged = merge_thread_snapshots(&pair).unwrap();
    let plan = [plan_thread_sync(Some(&pair[1]), &merged).unwrap().unwrap()];
    let index = b.data_dir.join(SESSION_INDEX_FILE);
    let newer = json!({"id":"shared","thread_name":"edited","updated_at":"2026-01-03T00:00:00Z"})
        .to_string();
    fs::write(&index, &newer).unwrap();
    assert!(upsert_session_index_entries(&b.data_dir, &plan).is_err());
    assert_eq!(fs::read_to_string(&index).unwrap(), newer);
    fs::remove_file(&index).unwrap();
    fs::write(&pair[1].rollout_path, META.replace("120Z", "121Z")).unwrap();
    assert!(upsert_session_index_entries(&b.data_dir, &plan).is_err());
    assert!(!index.exists());
}

#[test]
fn targeted_restore_selects_complete_history_without_merging_forks() {
    let temp = tempfile::tempdir().unwrap();
    let short = fixture(temp.path(), "metadata", META, EVENT_MS + 1000);
    let full = format!("{META}{}\n", json!({"type":"event_msg","payload":{"message":"body"}}));
    let long = fixture(temp.path(), "full", &full, EVENT_MS);
    let short = snapshot(&short);
    let path = snapshot(&long).rollout_path;
    let compressed = zstd::encode_all(full.as_bytes(), 1).unwrap();
    fs::write(path.with_extension("jsonl.zst"), compressed).unwrap();
    fs::remove_file(&path).unwrap();
    let long = snapshot(&long);
    for candidates in [vec![short.clone(), long.clone()], vec![long.clone(), short.clone()]] {
        let selected = select_restore_source(candidates).unwrap();
        assert_eq!(rollout_snapshot_bytes(&selected).unwrap(), full.as_bytes());
    }
    let fork = fixture(temp.path(), "fork", &format!("{META}{}\n", json!({"type":"event_msg","payload":{"message":"different branch"}})), EVENT_MS + 2000);
    let selected = select_restore_source(vec![long, snapshot(&fork)]).unwrap();
    assert_eq!(rollout_snapshot_bytes(&selected).unwrap(), full.as_bytes());
    let ids = HashSet::from(["unrelated".into()]);
    assert!(load_selected_snapshots(&fork, Some(&ids)).unwrap().is_empty());
}
