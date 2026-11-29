#[test]
fn approved_issue_timeout_values_round_trip_to_sidecar_without_changing_service_settings() {
    let _lock = crate::modules::test_support::env_lock()
        .lock().unwrap_or_else(|error| error.into_inner());
    let env = LocalAccessTestDataGuard::new("approved-issue-timeouts");
    let mut collection = test_local_access_collection(Vec::new());
    // Preparing configuration is enough; never launch a process or contact an upstream.
    collection.enabled = false;
    assert_eq!(collection.timeouts.sidecar_stream_open_timeout_ms, 120_000);
    collection.timeouts.sidecar_stream_open_timeout_ms = 1_000;
    collection.timeouts.sidecar_image_stream_open_timeout_ms = 600_000;
    collection.timeouts.upstream_send_retry_attempts = 0;
    collection.timeouts.sidecar_streaming_bootstrap_retries = 0;
    super::normalize_timeouts(&mut collection.timeouts);
    super::save_collection_to_disk(&collection).unwrap();
    let before = fs::read(super::local_access_file_path().unwrap()).unwrap();
    let loaded = super::load_collection_from_disk().unwrap().unwrap();
    assert_eq!(loaded.timeouts.sidecar_stream_open_timeout_ms, 1_000);
    assert_eq!(loaded.timeouts.sidecar_image_stream_open_timeout_ms, 600_000);
    assert_eq!(loaded.timeouts.sidecar_stream_open_max_attempts, 1);
    let mut profile = test_local_access_collection(Vec::new());
    super::apply_provider_gateway_template_settings(&mut profile, &loaded);
    assert_eq!(profile.timeouts.upstream_send_retry_attempts, 0);
    assert_eq!(profile.timeouts.sidecar_streaming_bootstrap_retries, 0);
    assert_eq!(loaded.port, collection.port);
    assert_eq!(loaded.api_key, collection.api_key);
    assert_eq!(serde_json::to_value(&loaded.api_keys).unwrap(), serde_json::to_value(&collection.api_keys).unwrap());
    assert_eq!(loaded.account_ids, collection.account_ids);
    let sidecar_dir = env.data_dir.join("synthetic-sidecar");
    super::prepare_sidecar_launch_config_in_dir_sync(
        &loaded, sidecar_dir.clone(), HashMap::new(), None, HashMap::new(), true, None,
    ).unwrap();
    let config: Value = serde_json::from_str(&fs::read_to_string(super::sidecar_config_path(&sidecar_dir)).unwrap()).unwrap();
    assert_eq!(config["streaming"]["stream-open-timeout-ms"], 1_000);
    assert_eq!(config["streaming"]["image-stream-open-timeout-ms"], 600_000);
    assert_eq!(config["streaming"]["stream-open-max-attempts"], 1);
    assert_eq!(fs::read(super::local_access_file_path().unwrap()).unwrap(), before);
}

fn legacy_availability_collection() -> CodexLocalAccessCollection {
    let collection = test_local_access_collection(Vec::new());
    let mut stored = serde_json::to_value(collection).unwrap();
    stored
        .as_object_mut()
        .unwrap()
        .remove("availabilityDefaultsV1Migrated");
    stored["maxAccountConcurrency"] = json!(2);
    stored["maxRetryIntervalMs"] = json!(3_000);
    stored["activeTimeoutPresetId"] = json!("long_wait");
    stored["timeouts"] = json!({
        "sidecarStreamOpenTimeoutMs": 60_000,
        "sidecarStreamIdleTimeoutMs": 120_000,
        "upstreamSendRetryAttempts": 3,
        "upstreamSendRetryBaseDelayMs": 200,
        "upstreamSendRetryMaxDelayMs": 1_200,
        "singleAccountStatusRetryAttempts": 2,
        "singleAccountStatusRetryBaseDelayMs": 300,
        "singleAccountStatusRetryMaxDelayMs": 1_500,
        "sidecarStreamingBootstrapRetries": 1,
        "websocketHeartbeatIntervalMs": 30_000,
    });
    serde_json::from_value(stored).unwrap()
}

#[test]
fn legacy_availability_defaults_are_upgraded_and_persisted_only_once() {
    let mut collection = legacy_availability_collection();
    assert!(!collection.availability_defaults_v1_migrated);

    assert!(super::sanitize_collection_structure(&mut collection).unwrap());
    assert!(collection.availability_defaults_v1_migrated);
    assert_eq!(collection.max_account_concurrency, 4);
    assert_eq!(collection.max_retry_interval_ms, 10_000);
    let expected = CodexLocalAccessTimeouts {
        websocket_heartbeat_interval_ms: 30_000,
        ..CodexLocalAccessTimeouts::default()
    };
    assert_eq!(collection.timeouts, expected);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("collection.json");
    // An explicit edit to a value that matched an old default survives the next load.
    collection.max_account_concurrency = 2;
    collection.max_retry_interval_ms = 3_000;
    collection.timeouts.sidecar_stream_idle_timeout_ms = 120_000;
    super::save_collection_to_path(&path, &collection).unwrap();
    let mut reloaded = super::load_collection_from_path(&path).unwrap().unwrap();

    assert!(reloaded.availability_defaults_v1_migrated);
    super::sanitize_collection_structure(&mut reloaded).unwrap();
    assert_eq!(reloaded.max_account_concurrency, 2);
    assert_eq!(reloaded.max_retry_interval_ms, 3_000);
    assert_eq!(reloaded.timeouts.sidecar_stream_idle_timeout_ms, 120_000);
}

#[test]
fn legacy_availability_migration_preserves_timeout_overrides_and_other_presets() {
    let mut collection = legacy_availability_collection();
    collection.max_account_concurrency = 0;
    collection.max_retry_interval_ms = 6_000;
    collection.timeouts.sidecar_stream_open_timeout_ms = 90_000;
    collection.timeouts.upstream_send_retry_max_delay_ms = 300;
    collection.timeouts.single_account_status_retry_max_delay_ms = 600;
    collection.timeouts.sidecar_streaming_bootstrap_retries = 0;

    super::sanitize_collection_structure(&mut collection).unwrap();
    assert_eq!(collection.max_account_concurrency, 0);
    assert_eq!(collection.max_retry_interval_ms, 6_000);
    assert_eq!(collection.timeouts.sidecar_stream_open_timeout_ms, 90_000);
    assert_eq!(collection.timeouts.sidecar_stream_idle_timeout_ms, 300_000);
    assert_eq!(collection.timeouts.upstream_send_retry_base_delay_ms, 200);
    assert_eq!(collection.timeouts.upstream_send_retry_max_delay_ms, 300);
    assert_eq!(collection.timeouts.single_account_status_retry_base_delay_ms, 300);
    assert_eq!(collection.timeouts.single_account_status_retry_max_delay_ms, 600);
    assert_eq!(collection.timeouts.sidecar_streaming_bootstrap_retries, 0);

    for preset in [super::BUILTIN_TIMEOUT_PRESET_SHORT_WAIT_ID, "custom"] {
        let mut collection = legacy_availability_collection();
        let timeouts = collection.timeouts.clone();
        collection.active_timeout_preset_id = preset.into();
        if preset == "custom" {
            collection.timeout_presets.push(super::CodexLocalAccessTimeoutPreset {
                id: preset.into(),
                name: "Custom".into(),
                timeouts: timeouts.clone(),
                created_at: 1,
                updated_at: 1,
            });
        }

        super::sanitize_collection_structure(&mut collection).unwrap();
        assert!(collection.availability_defaults_v1_migrated);
        assert_eq!(collection.max_account_concurrency, 4);
        assert_eq!(collection.max_retry_interval_ms, 10_000);
        assert_eq!(collection.active_timeout_preset_id, preset);
        assert_eq!(collection.timeouts, timeouts);
    }
}
