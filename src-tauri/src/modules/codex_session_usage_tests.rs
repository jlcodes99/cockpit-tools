use super::*;
use serde_json::json;
include!("codex_session_usage_checkpoint_tests.rs");
include!("codex_session_usage_details_tests.rs");

fn daily_cost_test_connection() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch("CREATE TABLE session_usage_events (
        timestamp INTEGER, model TEXT, input_tokens INTEGER, cached_input_tokens INTEGER,
        output_tokens INTEGER, instance_id TEXT
    ); CREATE TEMP VIEW session_usage_report AS SELECT *,1 AS request_count FROM session_usage_events;").unwrap();
    connection
}

#[test]
fn daily_cost_sums_models_and_preserves_time_and_instance_filters() {
    let conn = daily_cost_test_connection();
    let noon = Local
        .with_ymd_and_hms(2026, 10, 3, 12, 0, 0)
        .single()
        .unwrap()
        .timestamp();
    let next_day = Local
        .with_ymd_and_hms(2026, 10, 4, 12, 0, 0)
        .single()
        .unwrap()
        .timestamp();
    for (timestamp, model, instance) in [
        (noon, "gpt-5.4", "a"),
        (noon + 1, "gpt-5.4-mini", "a"),
        (next_day, "gpt-5.4", "a"),
        (noon, "gpt-5.4", "b"),
    ] {
        conn.execute(
            "INSERT INTO session_usage_events VALUES (?1, ?2, 1000000, 200000, 100000, ?3)",
            rusqlite::params![timestamp, model, instance],
        )
        .unwrap();
    }
    let params = vec![
        rusqlite::types::Value::Integer(noon),
        rusqlite::types::Value::Integer(next_day),
        rusqlite::types::Value::Text("a".into()),
    ];
    let rows = query_day_breakdown(
        &conn,
        "WHERE timestamp >= ?1 AND timestamp < ?2 AND instance_id = ?3",
        &params,
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.key, "2026-10-03");
    assert_eq!(row.request_count, 2);
    assert_eq!(row.total_tokens, 2200000);
    let expected = ["gpt-5.4", "gpt-5.4-mini"]
        .into_iter()
        .map(|model| {
            crate::modules::codex_local_access::estimate_known_model_token_cost_usd(
                model, 1000000, 200000, 100000,
            )
            .unwrap()
        })
        .sum::<f64>();
    assert!((row.estimated_cost_usd.unwrap() - expected).abs() < 1e-10);
}

#[test]
fn daily_cost_distinguishes_unpriced_models_from_real_zero() {
    let conn = daily_cost_test_connection();
    let noon = Local
        .with_ymd_and_hms(2026, 10, 3, 12, 0, 0)
        .single()
        .unwrap()
        .timestamp();
    conn.execute(
        "INSERT INTO session_usage_events VALUES (?1, 'gpt-5.4', 0, 0, 0, 'a')",
        [noon],
    )
    .unwrap();
    assert_eq!(
        query_day_breakdown(&conn, "", &[]).unwrap()[0].estimated_cost_usd,
        Some(0.0)
    );
    conn.execute("INSERT INTO session_usage_events VALUES (?1, 'unpriced-future-model', 500, 0, 20, 'a')", [noon]).unwrap();
    let row = &query_day_breakdown(&conn, "", &[]).unwrap()[0];
    assert_eq!(row.estimated_cost_usd, None);
    assert_eq!(row.request_count, 2);
    assert_eq!(row.total_tokens, 520);
}

const PARENT_ID: &str = "00000000-0000-4000-8000-000000000001";
const CHILD_ID: &str = "00000000-0000-4000-8000-000000000002";

fn write_jsonl(path: &Path, values: &[JsonValue]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let contents = values
        .iter()
        .map(JsonValue::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(path, contents).unwrap();
}

fn rollout_path(dir: &Path, thread_id: &str) -> PathBuf {
    dir.join(format!("rollout-2026-07-10T03-00-00-{thread_id}.jsonl"))
}

fn session_meta_at(
    thread_id: &str,
    forked_from_id: Option<&str>,
    timestamp: &str,
) -> JsonValue {
    json!({
        "timestamp": timestamp,
        "type": "session_meta",
        "payload": {
            "id": thread_id,
            "forked_from_id": forked_from_id,
        }
    })
}

fn session_meta(thread_id: &str) -> JsonValue {
    session_meta_at(thread_id, None, "2026-07-10T03:00:00Z")
}

fn turn_context(model: &str) -> JsonValue {
    json!({
        "timestamp": "2026-07-10T03:00:01Z",
        "type": "turn_context",
        "payload": { "model": model }
    })
}

fn token_count_total(input: u64, cached: u64, output: u64, timestamp: &str) -> JsonValue {
    json!({
        "timestamp": timestamp,
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "total_token_usage": {
                    "input_tokens": input,
                    "cached_input_tokens": cached,
                    "output_tokens": output,
                    "reasoning_output_tokens": 0,
                    "total_tokens": input + output
                }
            }
        }
    })
}

fn token_count_with_last(
    total_input: u64,
    total_cached: u64,
    total_output: u64,
    last_input: u64,
    last_cached: u64,
    last_output: u64,
    limit_id: &str,
    timestamp: &str,
) -> JsonValue {
    json!({
        "timestamp": timestamp,
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "total_token_usage": {
                    "input_tokens": total_input,
                    "cached_input_tokens": total_cached,
                    "output_tokens": total_output,
                    "reasoning_output_tokens": 0,
                    "total_tokens": total_input + total_output
                },
                "last_token_usage": {
                    "input_tokens": last_input,
                    "cached_input_tokens": last_cached,
                    "output_tokens": last_output,
                    "reasoning_output_tokens": 0,
                    "total_tokens": last_input + last_output
                }
            },
            "rate_limits": { "limit_id": limit_id }
        }
    })
}

fn make_temp_dir(prefix: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{}", std::process::id(), unique));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn nonzero_deltas(parsed: &ParsedCodexFile) -> Vec<(u64, u64, u64)> {
    parsed
        .token_events
        .iter()
        .filter(|event| !event.delta.is_zero())
        .map(|event| {
            (
                event.delta.input,
                event.delta.cached_input,
                event.delta.output,
            )
        })
        .collect()
}

#[test]
fn normalize_model_strips_provider_and_date() {
    assert_eq!(
        normalize_codex_model("OpenAI/GPT-5.4-2026-03-05"),
        "gpt-5.4"
    );
    assert_eq!(normalize_codex_model("gpt-5.4-20260305"), "gpt-5.4");
}

#[test]
fn prefers_last_token_usage_and_skips_duplicate_snapshots() {
    let dir = make_temp_dir("codex-usage-last");
    let file = rollout_path(&dir, PARENT_ID);
    let replay = token_count_with_last(
        87_709_262,
        83_563_008,
        240_919,
        151_258,
        147_200,
        87,
        "codex_bengalfox",
        "2026-07-10T03:00:03Z",
    );
    write_jsonl(
        &file,
        &[
            session_meta(PARENT_ID),
            turn_context("openai/gpt-5.4"),
            token_count_with_last(
                76_780_408,
                73_010_432,
                243_036,
                175_074,
                169_728,
                6_827,
                "codex",
                "2026-07-10T03:00:02Z",
            ),
            replay.clone(),
            token_count_with_last(
                76_962_538,
                73_180_160,
                243_258,
                182_130,
                169_728,
                222,
                "codex",
                "2026-07-10T03:00:04Z",
            ),
            replay,
        ],
    );

    let parsed = parse_codex_file(&file, Some(PARENT_ID.to_string())).unwrap();
    assert_eq!(
        nonzero_deltas(&parsed),
        vec![
            (175_074, 169_728, 6_827),
            (151_258, 147_200, 87),
            (182_130, 169_728, 222),
        ]
    );
    assert!(parsed.token_events[3].delta.is_zero());
    assert_eq!(parsed.token_events[0].model, "gpt-5.4");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn cross_limit_identical_snapshot_is_not_double_counted() {
    let dir = make_temp_dir("codex-usage-cross-limit");
    let file = rollout_path(&dir, PARENT_ID);
    write_jsonl(
        &file,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_with_last(1_000, 0, 10, 100, 0, 10, "codex", "2026-07-10T03:00:02Z"),
            token_count_with_last(
                1_000,
                0,
                10,
                100,
                0,
                10,
                "codex_bengalfox",
                "2026-07-10T03:00:03Z",
            ),
        ],
    );
    let parsed = parse_codex_file(&file, Some(PARENT_ID.to_string())).unwrap();
    assert_eq!(nonzero_deltas(&parsed), vec![(100, 0, 10)]);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn falls_back_to_cumulative_delta_when_last_missing() {
    let dir = make_temp_dir("codex-usage-delta");
    let file = rollout_path(&dir, PARENT_ID);
    write_jsonl(
        &file,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_total(17_934, 9_600, 454, "2026-07-10T03:00:02Z"),
            token_count_total(36_722, 27_904, 804, "2026-07-10T03:00:03Z"),
            token_count_total(36_722, 27_904, 804, "2026-07-10T03:00:04Z"),
        ],
    );
    let parsed = parse_codex_file(&file, Some(PARENT_ID.to_string())).unwrap();
    assert_eq!(
        nonzero_deltas(&parsed),
        vec![(17_934, 9_600, 454), (18_788, 18_304, 350)]
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn parent_fork_replay_is_skipped_and_only_new_usage_is_stored() {
    let dir = make_temp_dir("codex-usage-fork");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let sessions = home.join("sessions").join("2026").join("07").join("10");
    let parent = sessions.join(format!("rollout-2026-07-10T03-00-00-{PARENT_ID}.jsonl"));
    let child = sessions.join(format!("rollout-2026-07-10T03-10-00-{CHILD_ID}.jsonl"));
    write_jsonl(
        &parent,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_with_last(1_000, 0, 20, 1_000, 0, 20, "codex", "2026-07-10T03:00:02Z"),
        ],
    );
    write_jsonl(
        &child,
        &[
            session_meta_at(CHILD_ID, Some(PARENT_ID), "2026-07-10T03:10:00Z"),
            turn_context("gpt-5.4"),
            token_count_with_last(1_000, 0, 20, 1_000, 0, 20, "codex", "2026-07-10T03:00:02Z"),
            token_count_with_last(1_400, 0, 35, 400, 0, 15, "codex", "2026-07-10T03:10:05Z"),
        ],
    );

    let store = SessionUsageStore::open_path(db_path);
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert_eq!(sync.imported, 2);
    let report = store.query(&CodexSessionUsageQuery::default()).unwrap();
    assert_eq!(report.totals.input_tokens, 1_400);
    assert_eq!(report.totals.output_tokens, 35);
    assert_eq!(report.totals.request_count, 2);
    assert_eq!(report.by_model.len(), 1);
    assert_eq!(report.by_model[0].key, "gpt-5.4");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn paginated_fork_counts_own_usage_without_local_parent() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let sessions = home.join("sessions");
    let child = rollout_path(&sessions, CHILD_ID);
    let parent = rollout_path(&sessions, PARENT_ID);
    let mut meta = session_meta_at(CHILD_ID, Some(PARENT_ID), "2026-07-10T03:10:00Z");
    meta["ordinal"] = json!(25);
    meta["payload"]["history_mode"] = json!("paginated");
    meta["payload"]["history_base"] = json!({
        "thread_id": PARENT_ID, "end_ordinal_exclusive": 25, "end_byte_offset": 41904,
    });
    write_jsonl(&child, &[meta]);
    let store = SessionUsageStore::open_path(temp.path().join("usage.sqlite"));
    let instances = [UsageInstance {
        id: DEFAULT_INSTANCE_ID.into(), name: DEFAULT_INSTANCE_NAME.into(), data_dir: home,
    }];
    assert_eq!(store.sync(false, &instances).unwrap().imported, 0);
    store.open_conn().unwrap().execute(
        "UPDATE session_parser_checkpoints SET state=json_set(state,'$.version',1,'$.parent','Parent')",
        [],
    ).unwrap();
    use std::io::Write;
    let mut stream = fs::OpenOptions::new().append(true).open(&child).unwrap();
    writeln!(stream, "{}", turn_context("gpt-5.6-sol")).unwrap();
    writeln!(stream, "{}", token_count_with_last(
        30, 6, 12, 11, 3, 5, "codex", "2026-07-10T03:10:05Z",
    )).unwrap();
    drop(stream);
    let result = store.sync(false, &instances).unwrap();
    assert_eq!(result.imported, 1);
    assert_eq!(result.deferred_files, 0);
    let query = CodexSessionUsageQuery::default();
    let report = store.query(&query).unwrap();
    assert_eq!(report.totals.input_tokens, 11);
    assert_eq!(report.totals.output_tokens, 5);
    assert_eq!(report.totals.total_tokens, 16);
    assert_eq!(report.totals.request_count, 1);

    write_jsonl(&parent, &[
        session_meta(PARENT_ID),
        turn_context("gpt-5.6-sol"),
        token_count_with_last(9, 1, 3, 9, 1, 3, "codex", "2026-07-10T03:00:02Z"),
        token_count_with_last(19, 3, 7, 10, 2, 4, "codex", "2026-07-10T03:00:03Z"),
    ]);
    store.sync(false, &instances).unwrap();
    store.sync(false, &instances).unwrap();
    let report = store.query(&query).unwrap();
    assert_eq!(report.totals.input_tokens, 30);
    assert_eq!(report.totals.cached_input_tokens, 6);
    assert_eq!(report.totals.output_tokens, 12);
    assert_eq!(report.totals.total_tokens, 42);
    assert_eq!(report.totals.request_count, 3);
}

#[test]
fn paginated_fork_treats_an_inherited_cumulative_snapshot_as_baseline() {
    let temp = tempfile::tempdir().unwrap();
    let child = rollout_path(temp.path(), CHILD_ID);
    let mut meta = session_meta_at(CHILD_ID, Some(PARENT_ID), "2026-07-10T03:10:00Z");
    meta["ordinal"] = json!(25);
    meta["payload"]["history_mode"] = json!("paginated");
    meta["payload"]["history_base"] = json!({
        "thread_id": PARENT_ID, "end_ordinal_exclusive": 25, "end_byte_offset": 41904,
    });
    write_jsonl(&child, &[
        meta,
        token_count_total(1_400, 100, 35, "2026-07-10T03:10:05Z"),
        token_count_total(1_460, 120, 46, "2026-07-10T03:11:05Z"),
    ]);
    let parsed = parse_codex_file(&child, Some(CHILD_ID.to_string())).unwrap();
    assert_eq!(nonzero_deltas(&parsed), vec![(60, 20, 11)]);
}

#[test]
fn lookup_cached_rollout_token_stats_preserves_latest_totals_and_validates_freshness() {
    use std::io::Write;
    let dir = make_temp_dir("codex-usage-cached-rollout-stats");
    let home = dir.join("home");
    let plain = rollout_path(&home.join("sessions"), PARENT_ID);
    let compressed = rollout_path(&home.join("sessions"), CHILD_ID).with_extension("jsonl.zst");
    let mut latest_total = token_count_total(1_200, 200, 180, "2026-07-10T03:00:04Z");
    latest_total["payload"]["info"]["total_token_usage"]["total_tokens"] = json!(1_500);
    write_jsonl(
        &plain,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_total(1_000, 200, 150, "2026-07-10T03:00:02Z"),
            token_count_total(1_600, 350, 240, "2026-07-10T03:00:03Z"),
            latest_total,
        ],
    );
    write_compressed_jsonl(
        &compressed,
        &[
            session_meta(CHILD_ID),
            turn_context("gpt-5.4"),
            token_count_total(500, 100, 80, "2026-07-10T03:00:04Z"),
        ],
    );
    let store = SessionUsageStore::open_path(dir.join("usage.sqlite"));
    let instances = [UsageInstance {
        id: DEFAULT_INSTANCE_ID.into(),
        name: DEFAULT_INSTANCE_NAME.into(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert!(sync.errors.is_empty());
    assert_eq!(sync.imported, 3);

    let conn = store.open_conn().unwrap();
    let mut cached = HashMap::new();
    lookup_cached_rollout_token_stats_from_conn(
        &conn,
        &[plain.clone(), compressed.clone()],
        &mut cached,
    );
    assert_eq!(cached.get(&plain), Some(&(1_200, 180, 1_500)));
    assert_eq!(cached.get(&compressed), Some(&(500, 80, 580)));

    // Appending invalidates the cached entry immediately.
    let mut append = std::fs::OpenOptions::new().append(true).open(&plain).unwrap();
    writeln!(
        append,
        "{}",
        token_count_total(2_000, 400, 300, "2026-07-10T03:00:05Z")
    )
    .unwrap();
    let mut refreshed = HashMap::new();
    lookup_cached_rollout_token_stats_from_conn(
        &conn,
        &[plain.clone(), compressed.clone()],
        &mut refreshed,
    );
    assert!(!refreshed.contains_key(&plain));
    assert_eq!(refreshed.get(&compressed), Some(&(500, 80, 580)));

    // Older checkpoints lack the exact display totals and must leave the rollout fallback available.
    conn.execute(
        "UPDATE session_parser_checkpoints SET state = json_remove(state, '$.latest_token_totals')",
        [],
    )
    .unwrap();
    let mut legacy = HashMap::new();
    lookup_cached_rollout_token_stats_from_conn(&conn, &[compressed], &mut legacy);
    assert!(legacy.is_empty());
    drop(conn);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn single_pass_query_aggregates_match_breakdowns_and_costs() {
    let dir = make_temp_dir("codex-usage-single-pass");
    let home = dir.join("home");
    let file = rollout_path(&home.join("sessions"), PARENT_ID);
    let first_ts = Local
        .with_ymd_and_hms(2026, 7, 10, 12, 5, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let second_ts = Local
        .with_ymd_and_hms(2026, 7, 10, 13, 5, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let meta_ts = Local
        .with_ymd_and_hms(2026, 7, 10, 12, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    write_jsonl(
        &file,
        &[
            json!({
                "timestamp": meta_ts.to_rfc3339(),
                "type": "session_meta",
                "payload": { "id": PARENT_ID, "cwd": "/work/demo", "title": "Demo" }
            }),
            turn_context("gpt-5.4"),
            token_count_with_last(
                1_000_000,
                200_000,
                100_000,
                1_000_000,
                200_000,
                100_000,
                "codex",
                &first_ts.to_rfc3339(),
            ),
            turn_context("gpt-5.4-mini"),
            token_count_with_last(
                2_000_000,
                400_000,
                200_000,
                1_000_000,
                200_000,
                100_000,
                "codex",
                &second_ts.to_rfc3339(),
            ),
        ],
    );
    let store = SessionUsageStore::open_path(dir.join("usage.sqlite"));
    let instances = [UsageInstance {
        id: DEFAULT_INSTANCE_ID.into(),
        name: DEFAULT_INSTANCE_NAME.into(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert!(sync.errors.is_empty());
    assert_eq!(sync.imported, 2);

    let from = Local
        .with_ymd_and_hms(2026, 7, 10, 0, 0, 0)
        .single()
        .unwrap()
        .timestamp();
    let to = Local
        .with_ymd_and_hms(2026, 7, 10, 23, 59, 59)
        .single()
        .unwrap()
        .timestamp();
    let report = store
        .query(&CodexSessionUsageQuery {
            from_timestamp: Some(from),
            to_timestamp: Some(to),
            include_projects: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(report.totals.request_count, 2);
    assert_eq!(report.totals.input_tokens, 2_000_000);
    assert_eq!(report.totals.cached_input_tokens, 400_000);
    assert_eq!(report.totals.output_tokens, 200_000);
    assert_eq!(report.totals.total_tokens, 2_200_000);
    assert_eq!(report.by_model.len(), 2);
    assert_eq!(report.by_instance.len(), 1);
    assert_eq!(report.by_project.len(), 1);
    assert_eq!(report.by_project[0].key, "/work/demo");
    assert_eq!(report.by_day.len(), 1);
    assert_eq!(report.by_hour.len(), 2);
    assert!(report.by_project[0].estimated_cost_usd.is_some());
    assert!((report.by_project[0].estimated_cost_usd.unwrap() - report.totals.estimated_cost_usd).abs() < 1e-10);
    assert!((report.by_day[0].estimated_cost_usd.unwrap() - report.totals.estimated_cost_usd).abs() < 1e-10);

    // Second sync on unchanged file must take fast skip path with 0 imports.
    let second = store.sync(false, &instances).unwrap();
    assert_eq!(second.imported, 0);
    assert_eq!(second.skipped, 0);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn continuation_rollout_is_counted_as_parent_fork_not_deferred() {
    let dir = make_temp_dir("codex-usage-continuation");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let sessions = home.join("sessions").join("2026").join("07").join("10");
    let parent = sessions.join(format!("rollout-2026-07-10T03-00-00-{PARENT_ID}.jsonl"));
    // Continuation/branch form: the filename carries root UUID + `_` + leaf UUID while
    // session_meta.id is the root. This used to be deferred and dropped entirely (#2897).
    let child = sessions.join(format!(
        "rollout-2026-07-10T03-10-00-{PARENT_ID}_{CHILD_ID}.jsonl"
    ));
    write_jsonl(
        &parent,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_with_last(1_000, 0, 20, 1_000, 0, 20, "codex", "2026-07-10T03:00:02Z"),
        ],
    );
    write_jsonl(
        &child,
        &[
            session_meta_at(PARENT_ID, None, "2026-07-10T03:10:00Z"),
            turn_context("gpt-5.4"),
            // replayed parent context: identical snapshot to the parent's only event
            token_count_with_last(1_000, 0, 20, 1_000, 0, 20, "codex", "2026-07-10T03:00:02Z"),
            // new usage after the branch point
            token_count_with_last(1_400, 0, 35, 400, 0, 15, "codex", "2026-07-10T03:10:05Z"),
        ],
    );

    let store = SessionUsageStore::open_path(db_path);
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    // The parent turn and the continuation's new turn are imported; the replayed parent
    // context inside the continuation is skipped, so nothing is double counted.
    assert_eq!(sync.imported, 2);
    let report = store.query(&CodexSessionUsageQuery::default()).unwrap();
    assert_eq!(report.totals.input_tokens, 1_400);
    assert_eq!(report.totals.output_tokens, 35);
    assert_eq!(report.totals.request_count, 2);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn continuation_rollout_counts_fully_when_root_missing() {
    let dir = make_temp_dir("codex-usage-continuation-orphan");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let sessions = home.join("sessions").join("2026").join("07").join("10");
    // Only the continuation exists; the root rollout is absent, so there is nothing to
    // dedup against and the turn must still be counted (not dropped).
    let child = sessions.join(format!(
        "rollout-2026-07-10T03-10-00-{PARENT_ID}_{CHILD_ID}.jsonl"
    ));
    write_jsonl(
        &child,
        &[
            session_meta_at(PARENT_ID, None, "2026-07-10T03:10:00Z"),
            turn_context("gpt-5.4"),
            token_count_with_last(1_400, 0, 35, 400, 0, 15, "codex", "2026-07-10T03:10:05Z"),
        ],
    );

    let store = SessionUsageStore::open_path(db_path);
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert_eq!(sync.imported, 1);
    let report = store.query(&CodexSessionUsageQuery::default()).unwrap();
    assert_eq!(report.totals.input_tokens, 400);
    assert_eq!(report.totals.request_count, 1);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn genuine_filename_meta_mismatch_is_still_deferred() {
    let dir = make_temp_dir("codex-usage-mismatch");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let sessions = home.join("sessions").join("2026").join("07").join("10");
    // Single-UUID filename whose id disagrees with session_meta.id and is not a
    // root_leaf continuation: still treated as corrupt and dropped.
    let file = sessions.join(format!("rollout-2026-07-10T03-00-00-{PARENT_ID}.jsonl"));
    write_jsonl(
        &file,
        &[
            session_meta(CHILD_ID),
            turn_context("gpt-5.4"),
            token_count_with_last(1_400, 0, 35, 400, 0, 15, "codex", "2026-07-10T03:00:02Z"),
        ],
    );

    let store = SessionUsageStore::open_path(db_path);
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert_eq!(sync.imported, 0);
    let report = store.query(&CodexSessionUsageQuery::default()).unwrap();
    assert_eq!(report.totals.request_count, 0);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn incremental_sync_does_not_double_count_unchanged_files() {
    let dir = make_temp_dir("codex-usage-incr");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let file = home
        .join("sessions")
        .join("2026")
        .join("07")
        .join("10")
        .join(format!("rollout-2026-07-10T03-00-00-{PARENT_ID}.jsonl"));
    write_jsonl(
        &file,
        &[
            session_meta(PARENT_ID),
            turn_context("gpt-5.4"),
            token_count_with_last(100, 0, 10, 100, 0, 10, "codex", "2026-07-10T03:00:02Z"),
        ],
    );
    let store = SessionUsageStore::open_path(db_path);
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    assert_eq!(store.sync(false, &instances).unwrap().imported, 1);
    assert_eq!(store.sync(false, &instances).unwrap().imported, 0);
    let report = store.query(&CodexSessionUsageQuery::default()).unwrap();
    assert_eq!(report.totals.request_count, 1);
    assert_eq!(report.totals.input_tokens, 100);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn parallel_lpt_sync_and_snapshot_query_match_sql_across_filters() {
    let dir = make_temp_dir("codex-usage-parallel-snapshot");
    let db_path = dir.join("usage.sqlite");
    let home = dir.join("home");
    let sessions = home.join("sessions").join("2026").join("07").join("10");
    let third_id = "019c0000-0000-7000-8000-000000000003";

    let t1 = Local
        .with_ymd_and_hms(2026, 7, 10, 10, 15, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let t2 = Local
        .with_ymd_and_hms(2026, 7, 10, 11, 20, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let t3 = Local
        .with_ymd_and_hms(2026, 7, 10, 12, 25, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);

    let parent_file = sessions.join(format!("rollout-2026-07-10T10-00-00-{PARENT_ID}.jsonl"));
    let child_file = sessions.join(format!("rollout-2026-07-10T11-00-00-{CHILD_ID}.jsonl"));
    let compressed_file =
        sessions.join(format!("rollout-2026-07-10T12-00-00-{third_id}.jsonl.zst"));

    write_jsonl(
        &parent_file,
        &[
            json!({
                "timestamp": t1.to_rfc3339(),
                "type": "session_meta",
                "payload": { "id": PARENT_ID, "cwd": "/work/alpha", "title": "Alpha" }
            }),
            turn_context("gpt-5.4"),
            token_count_with_last(
                1_000_000,
                200_000,
                100_000,
                1_000_000,
                200_000,
                100_000,
                "codex",
                &t1.to_rfc3339(),
            ),
        ],
    );
    write_jsonl(
        &child_file,
        &[
            json!({
                "timestamp": t2.to_rfc3339(),
                "type": "session_meta",
                "payload": {
                    "id": CHILD_ID,
                    "cwd": "/work/alpha",
                    "title": "Alpha Fork",
                    "forked_from_id": PARENT_ID
                }
            }),
            turn_context("gpt-5.4"),
            // Replayed parent event: must be deduplicated even under parallel parsing.
            token_count_with_last(
                1_000_000,
                200_000,
                100_000,
                1_000_000,
                200_000,
                100_000,
                "codex",
                &t1.to_rfc3339(),
            ),
            token_count_with_last(
                1_500_000,
                250_000,
                140_000,
                500_000,
                50_000,
                40_000,
                "codex",
                &t2.to_rfc3339(),
            ),
        ],
    );
    let compressed_plain = dir.join("third.jsonl");
    write_jsonl(
        &compressed_plain,
        &[
            json!({
                "timestamp": t3.to_rfc3339(),
                "type": "session_meta",
                "payload": { "id": third_id, "cwd": "/work/beta", "title": "Beta" }
            }),
            turn_context("gpt-5.4-mini"),
            token_count_with_last(
                300_000,
                100_000,
                60_000,
                300_000,
                100_000,
                60_000,
                "codex",
                &t3.to_rfc3339(),
            ),
        ],
    );
    fs::create_dir_all(compressed_file.parent().unwrap()).unwrap();
    let compressed_bytes =
        zstd::stream::encode_all(fs::read(&compressed_plain).unwrap().as_slice(), 1).unwrap();
    fs::write(&compressed_file, compressed_bytes).unwrap();

    let store = SessionUsageStore::open_path(db_path.clone());
    let instances = vec![UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: home,
    }];
    let sync = store.sync(false, &instances).unwrap();
    assert!(sync.errors.is_empty());
    assert_eq!(sync.files_scanned, 3);
    assert_eq!(sync.imported, 3);

    // Complete rollup backfill so snapshot can be loaded cleanly.
    let conn = store.open_conn().unwrap();
    while !SESSION_USAGE_ROLLUP.batch(&conn).unwrap() {}
    let snapshot = load_usage_bucket_snapshot(&conn, &db_path)
        .unwrap()
        .expect("rollup ready snapshot");
    assert_eq!(snapshot.db_path, db_path);
    assert!(snapshot.revision > 0);
    assert_eq!(snapshot.event_count, 3);

    let from = Local
        .with_ymd_and_hms(2026, 7, 10, 0, 0, 0)
        .single()
        .unwrap()
        .timestamp();
    let to = Local
        .with_ymd_and_hms(2026, 7, 10, 23, 59, 59)
        .single()
        .unwrap()
        .timestamp();

    let queries = [
        CodexSessionUsageQuery {
            from_timestamp: Some(from),
            to_timestamp: Some(to),
            include_projects: true,
            ..Default::default()
        },
        CodexSessionUsageQuery {
            from_timestamp: Some(from),
            to_timestamp: Some(to),
            model: Some("gpt-5.4".to_string()),
            include_projects: true,
            ..Default::default()
        },
        CodexSessionUsageQuery {
            from_timestamp: Some(from),
            to_timestamp: Some(to),
            project_key: Some("/work/beta".to_string()),
            include_projects: true,
            ..Default::default()
        },
    ];

    for query in &queries {
        assert!(snapshot_covers_query(&snapshot, query));
        let sql_report = store.query(query).unwrap();
        let snap_report = query_report_from_snapshot(&snapshot, query, &instances);
        assert_eq!(snap_report.totals.input_tokens, sql_report.totals.input_tokens);
        assert_eq!(
            snap_report.totals.cached_input_tokens,
            sql_report.totals.cached_input_tokens
        );
        assert_eq!(snap_report.totals.output_tokens, sql_report.totals.output_tokens);
        assert_eq!(snap_report.totals.total_tokens, sql_report.totals.total_tokens);
        assert_eq!(snap_report.totals.request_count, sql_report.totals.request_count);
        assert!(
            (snap_report.totals.estimated_cost_usd - sql_report.totals.estimated_cost_usd)
                .abs()
                < 1e-10
        );
        assert_eq!(snap_report.by_model.len(), sql_report.by_model.len());
        assert_eq!(snap_report.by_project.len(), sql_report.by_project.len());
        assert_eq!(snap_report.by_day.len(), sql_report.by_day.len());
        assert_eq!(snap_report.by_hour.len(), sql_report.by_hour.len());
        assert_eq!(snap_report.model_options.len(), sql_report.model_options.len());
        assert_eq!(snap_report.project_options.len(), sql_report.project_options.len());
    }

    // Mid-minute boundary before max_updated_at must decline snapshot and use SQL exact path.
    assert!(!snapshot_covers_query(
        &snapshot,
        &CodexSessionUsageQuery {
            from_timestamp: Some(from + 17),
            to_timestamp: Some(t1.timestamp() + 13),
            ..Default::default()
        }
    ));

    fs::remove_dir_all(&dir).ok();
}
