#[test]
fn explicit_websocket_sync_updates_only_the_owned_oauth_profile_transport() {
    let profile = tempfile::tempdir().unwrap();
    let profile = profile.path();
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    collection.bound_oauth_account_id = Some("oauth-fixture".to_owned());
    let mixed_routing = collection.api_keys[0].model_routing.take();
    let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
    let catalog_path = profile.join(super::CODEX_MANAGED_MODEL_CATALOG_FILE);
    let auth_path = profile.join(CODEX_PROFILE_AUTH_FILE);
    let config = format!(
        r#"model_provider = "codex_local_access"
model = "saved-model"
model_catalog_json = "{}"
[model_providers.codex_local_access]
base_url = "{}"
experimental_bearer_token = "{}"
wire_api = "responses"
requires_openai_auth = true
supports_websockets = false
"#,
        super::CODEX_MANAGED_MODEL_CATALOG_FILE,
        super::build_collection_base_url(&collection),
        collection.api_key
    );
    let auth = r#"{"tokens":{"id_token":"fixture-id"}}"#;
    let catalog = json!({"models":[{"slug":"saved-model","context_window":12345,"prefer_websockets":false}],"revision":1});
    fs::write(&config_path, &config).unwrap();
    fs::write(&auth_path, auth).unwrap();
    fs::write(&catalog_path, catalog.to_string()).unwrap();
    collection.responses_websockets_enabled = true;

    super::sync_owned_oauth_profile_websockets(profile, &collection).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), config);
    super::remember_takeover_ownership(profile).unwrap();

    let mut other_service = collection.clone();
    other_service.port += 1;
    super::sync_owned_oauth_profile_websockets(profile, &other_service).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), config);
    let mut wrong_key = collection.clone();
    wrong_key.api_key = "other-test-key".to_owned();
    super::sync_owned_oauth_profile_websockets(profile, &wrong_key).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), config);

    let edited = config.replace(&collection.api_key, "externally-edited-key");
    fs::write(&config_path, &edited).unwrap();
    super::sync_owned_oauth_profile_websockets(profile, &collection).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), edited);
    fs::write(&config_path, &config).unwrap();

    let cache = profile.join(super::CODEX_MODEL_CACHE_FILE);
    fs::write(&cache, "{}").unwrap();
    super::sync_owned_oauth_profile_websockets(profile, &collection).unwrap();
    let maintained_config = format!("{config}request_max_retries = 1\nstream_max_retries = 2\n");
    let expected = maintained_config.replace("supports_websockets = false", "supports_websockets = true");
    assert_eq!(fs::read_to_string(&config_path).unwrap(), expected);
    let mut expected_catalog = catalog.clone();
    expected_catalog["models"][0]["prefer_websockets"] = json!(true);
    let actual_catalog: Value =
        serde_json::from_str(&fs::read_to_string(&catalog_path).unwrap()).unwrap();
    assert_eq!(actual_catalog, expected_catalog);
    assert!(!cache.exists());
    assert_eq!(fs::read_to_string(&auth_path).unwrap(), auth);

    collection.bound_oauth_account_id = None;
    collection.api_keys[0].model_routing = mixed_routing;
    super::sync_owned_oauth_profile_websockets(profile, &collection).unwrap();
    assert_eq!(fs::read_to_string(&config_path).unwrap(), maintained_config);
    let actual_catalog: Value =
        serde_json::from_str(&fs::read_to_string(&catalog_path).unwrap()).unwrap();
    assert_eq!(actual_catalog, catalog);
}

#[tokio::test]
async fn passive_takeover_repairs_websocket_flags_for_an_absolute_owned_catalog() {
    for owned in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("profile");
        fs::create_dir(&profile).unwrap();
        let mut collection = test_local_access_collection(Vec::new());
        collection.enabled = true;
        collection.responses_websockets_enabled = false;
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        fs::remove_file(profile.join(super::TAKEOVER_OWNERSHIP_FILE)).unwrap();

        let generated_catalog = profile.join(CODEX_LOCAL_ACCESS_MODEL_CATALOG_FILE);
        let catalog = if owned {
            generated_catalog.clone()
        } else {
            directory.path().join(CODEX_LOCAL_ACCESS_MODEL_CATALOG_FILE)
        };
        let stale_catalog = fs::read_to_string(generated_catalog)
            .unwrap()
            .replace("\"prefer_websockets\": false", "\"prefer_websockets\": true");
        fs::write(&catalog, &stale_catalog).unwrap();
        let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
        let mut doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
        doc["model_catalog_json"] = value(catalog.to_str().unwrap());
        doc["model_providers"]["codex_local_access"]["supports_websockets"] = value(true);
        let original_config = doc.to_string();
        fs::write(&config_path, &original_config).unwrap();

        assert!(super::local_access_profile_takeover_needs_sync(&profile, &collection));
        super::ensure_profile_takeover(&profile, &collection).await.unwrap();
        if owned {
            assert!(!super::local_access_profile_takeover_needs_sync(&profile, &collection));
            let repaired = fs::read_to_string(config_path).unwrap().parse::<Document>().unwrap();
            assert_eq!(
                repaired["model_providers"]["codex_local_access"]["supports_websockets"].as_bool(),
                Some(false),
            );
        } else {
            assert_eq!(fs::read_to_string(config_path).unwrap(), original_config);
            assert_eq!(fs::read_to_string(catalog).unwrap(), stale_catalog);
        }
    }
}

#[tokio::test]
async fn explicit_routing_sync_repairs_owned_oauth_default_without_claiming_other_profiles() {
    let directory = tempfile::tempdir().unwrap();
    let profile = directory.path();
    let mut collection = test_local_access_collection(Vec::new());
    collection.enabled = true;
    collection.responses_websockets_enabled = false;
    write_local_access_profile_takeover(profile, &collection, None, true)
        .await
        .unwrap();

    let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
    let mut doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
    doc["model_providers"]["codex_local_access"]["requires_openai_auth"] = value(true);
    fs::write(&config_path, doc.to_string()).unwrap();
    let auth_path = profile.join(CODEX_PROFILE_AUTH_FILE);
    let oauth_auth = r#"{"auth_mode":"chatgpt","tokens":{"access_token":"fixture-access","refresh_token":"fixture-refresh","id_token":"fixture-id","account_id":"fixture-account"}}"#;
    fs::write(&auth_path, oauth_auth).unwrap();
    collection.bound_oauth_account_id = Some("fixture-account".into());
    super::remember_takeover_ownership(profile).unwrap();

    let mut dirs = Vec::new();
    super::add_owned_default_for_routing_sync(&mut dirs, profile.to_path_buf(), true, &collection);
    assert!(dirs.is_empty(), "development must not maintain the shared default profile");
    let mut foreign_collection = collection.clone();
    foreign_collection.api_key = "another-environment".into();
    super::add_owned_default_for_routing_sync(
        &mut dirs, profile.to_path_buf(), false, &foreign_collection,
    );
    assert!(dirs.is_empty(), "an unrelated gateway must not claim this profile");
    super::add_owned_default_for_routing_sync(&mut dirs, profile.to_path_buf(), false, &collection);
    assert_eq!(dirs, vec![profile.to_path_buf()]);

    collection.responses_websockets_enabled = true;
    super::maintain_local_access_takeover_dirs(dirs, &collection).await.unwrap();
    let doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
    assert_eq!(
        doc["model_providers"]["codex_local_access"]["supports_websockets"].as_bool(),
        Some(true),
    );
    assert!(super::profile_model_catalog_websocket_preference_matches(
        profile, doc["model_catalog_json"].as_str(), true,
    ));
    assert_eq!(fs::read_to_string(&auth_path).unwrap(), oauth_auth);
}

#[tokio::test]
async fn passive_takeover_realtime_fills_missing_sideband_for_pool_and_mixed_keys() {
    for mixed in [false, true] {
        let profile = make_temp_dir("passive-takeover-realtime-missing");
        let mut collection = realtime_mixed_test_collection();
        collection.enabled = true;
        if !mixed {
            collection.api_keys[0].model_routing = None;
        }
        write_local_access_profile_takeover(&profile, &collection, None, true).await.unwrap();
        assert!(!super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection,
        ));
        let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
        let mut doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
        doc.remove("experimental_realtime_ws_base_url");
        fs::write(&config_path, doc.to_string()).unwrap();
        assert!(super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection,
        ));
        super::maintain_local_access_profile(&profile, &collection).unwrap();
        let doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
        assert_eq!(doc["experimental_realtime_ws_base_url"].as_str(), Some(super::build_collection_base_url(&collection).as_str()));
        assert!(!super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection,
        ));
        fs::remove_dir_all(profile).unwrap();
    }
}

#[tokio::test]
async fn passive_takeover_realtime_preserves_explicit_call_override() {
    for mixed in [false, true] {
        let profile = make_temp_dir("passive-takeover-realtime-call-override");
        let mut collection = realtime_mixed_test_collection();
        collection.enabled = true;
        if !mixed {
            collection.api_keys[0].model_routing = None;
        }
        let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
        fs::write(&config_path, "experimental_realtime_webrtc_call_base_url = \"https://voice.example.test/v1\"\n").unwrap();
        write_local_access_profile_takeover(&profile, &collection, None, true).await.unwrap();
        let doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
        assert_eq!(doc["experimental_realtime_webrtc_call_base_url"].as_str(), Some("https://voice.example.test/v1"));
        assert!(doc.get("experimental_realtime_ws_base_url").is_none());
        assert!(!super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection,
        ));
        collection.port += 1;
        super::maintain_local_access_profile(&profile, &collection).unwrap();
        let doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
        assert_eq!(doc["experimental_realtime_webrtc_call_base_url"].as_str(), Some("https://voice.example.test/v1"));
        assert!(doc.get("experimental_realtime_ws_base_url").is_none());
        assert_eq!(doc["model_providers"]["codex_local_access"]["base_url"].as_str(), Some(super::build_collection_base_url(&collection).as_str()));
        assert!(!super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection,
        ));
        fs::remove_dir_all(profile).unwrap();
    }
}

#[tokio::test]
async fn passive_takeover_realtime_migrates_only_managed_sideband() {
    for mixed in [false, true] {
        for custom in [false, true] {
            let profile = make_temp_dir("passive-takeover-realtime-migrate");
            let mut collection = realtime_mixed_test_collection();
            collection.enabled = true;
            if !mixed {
                collection.api_keys[0].model_routing = None;
            }
            write_local_access_profile_takeover(&profile, &collection, None, true).await.unwrap();
            let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
            let mut doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
            assert_eq!(doc["experimental_realtime_ws_base_url"].as_str(), Some(super::build_collection_base_url(&collection).as_str()));
            if custom {
                doc["experimental_realtime_ws_base_url"] = toml_edit::value("https://voice.example.test/v1");
                fs::write(&config_path, doc.to_string()).unwrap();
            }
            assert!(!super::local_access_profile_takeover_needs_sync(
                &profile,
                &collection,
            ));
            collection.port += 1;
            super::maintain_local_access_profile(&profile, &collection).unwrap();
            let doc = fs::read_to_string(&config_path).unwrap().parse::<Document>().unwrap();
            let next_base = super::build_collection_base_url(&collection);
            let expected_sideband = if custom { "https://voice.example.test/v1" } else { next_base.as_str() };
            assert_eq!(doc["experimental_realtime_ws_base_url"].as_str(), Some(expected_sideband));
            assert_eq!(doc["model_providers"]["codex_local_access"]["base_url"].as_str(), Some(next_base.as_str()));
            assert!(!super::local_access_profile_takeover_needs_sync(
                &profile,
                &collection,
            ));
            fs::remove_dir_all(profile).unwrap();
        }
    }
}

#[tokio::test]
async fn passive_takeover_preserves_user_selection_and_settings() {
    let profile = make_temp_dir("passive-takeover-settings");
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
    let mut doc = fs::read_to_string(&config_path)
        .unwrap()
        .parse::<Document>()
        .unwrap();
    doc["model"] = toml_edit::value("user-model");
    doc["model_context_window"] = toml_edit::value(123456);
    doc["model_auto_compact_token_limit"] = toml_edit::value(111111);
    fs::write(&config_path, doc.to_string()).unwrap();
    collection.port += 1;
    collection.api_key = "rotated-test-key".into();
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    let doc = fs::read_to_string(&config_path)
        .unwrap()
        .parse::<Document>()
        .unwrap();
    assert_eq!(doc["model"].as_str(), Some("user-model"));
    assert_eq!(doc["model_context_window"].as_integer(), Some(123456));
    assert_eq!(
        doc["model_auto_compact_token_limit"].as_integer(),
        Some(111111)
    );
    assert_eq!(
        doc["model_providers"]["codex_local_access"]["base_url"].as_str(),
        Some(super::build_collection_base_url(&collection).as_str())
    );
    assert_eq!(
        doc["model_providers"]["codex_local_access"]["experimental_bearer_token"].as_str(),
        Some("rotated-test-key")
    );
    let auth: Value =
        serde_json::from_str(&fs::read_to_string(profile.join(CODEX_PROFILE_AUTH_FILE)).unwrap())
            .unwrap();
    assert_eq!(auth["OPENAI_API_KEY"].as_str(), Some("rotated-test-key"));
    // An unchanged reconciliation must not invalidate an official cache.
    fs::write(profile.join(CODEX_MODEL_CACHE_FILE), "cache sentinel").unwrap();
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_MODEL_CACHE_FILE)).unwrap(),
        "cache sentinel"
    );
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn passive_takeover_never_reclaims_user_edited_connection() {
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    for edit in ["provider", "base_url", "key", "catalog", "removed"] {
        let profile = make_temp_dir(&format!("passive-takeover-{edit}"));
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        let config_path = profile.join(CODEX_PROFILE_CONFIG_FILE);
        let mut doc = fs::read_to_string(&config_path)
            .unwrap()
            .parse::<Document>()
            .unwrap();
        match edit {
            "provider" => doc["model_provider"] = toml_edit::value("user-provider"),
            "base_url" => {
                doc["model_providers"]["codex_local_access"]["base_url"] =
                    toml_edit::value("https://user.example/v1")
            }
            "key" => {
                doc["model_providers"]["codex_local_access"]["experimental_bearer_token"] =
                    toml_edit::value("user-key")
            }
            "catalog" => doc["model_catalog_json"] = toml_edit::value("user-models.json"),
            _ => {
                doc.remove("model_provider");
            }
        }
        let changed = doc.to_string();
        fs::write(&config_path, &changed).unwrap();
        super::maintain_local_access_profile(&profile, &collection).unwrap();
        assert_eq!(fs::read_to_string(&config_path).unwrap(), changed, "{edit}");
        assert!(!super::cleanup_profile_takeover_without_backup(
            &profile,
            &collection.api_key,
            true
        )
        .unwrap());
        assert_eq!(
            fs::read_to_string(&config_path).unwrap(),
            changed,
            "disable {edit}"
        );
        fs::remove_dir_all(profile).unwrap();
    }
}

#[test]
fn passive_takeover_does_not_claim_missing_or_unbound_profile() {
    let profile = make_temp_dir("passive-takeover-unbound");
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    assert!(!profile.join(CODEX_PROFILE_CONFIG_FILE).exists());
    let config = "model_provider = \"user-provider\"\n";
    fs::write(profile.join(CODEX_PROFILE_CONFIG_FILE), config).unwrap();
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        config
    );
    assert!(!profile.join(super::TAKEOVER_OWNERSHIP_FILE).exists());
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn passive_takeover_disabled_service_and_other_profiles_are_unchanged() {
    let first = make_temp_dir("passive-takeover-first");
    let second = make_temp_dir("passive-takeover-second");
    let mut collection = realtime_mixed_test_collection();
    write_local_access_profile_takeover(&first, &collection, None, true)
        .await
        .unwrap();
    write_local_access_profile_takeover(&second, &collection, None, true)
        .await
        .unwrap();
    let first_before = fs::read_to_string(first.join(CODEX_PROFILE_CONFIG_FILE)).unwrap();
    let second_before = fs::read_to_string(second.join(CODEX_PROFILE_CONFIG_FILE)).unwrap();
    collection.port += 1;
    collection.enabled = false;
    super::maintain_local_access_profile(&first, &collection).unwrap();
    assert_eq!(
        fs::read_to_string(first.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        first_before
    );
    collection.enabled = true;
    super::maintain_local_access_profile(&first, &collection).unwrap();
    assert_ne!(
        fs::read_to_string(first.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        first_before
    );
    assert_eq!(
        fs::read_to_string(second.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        second_before
    );
    fs::remove_dir_all(first).unwrap();
    fs::remove_dir_all(second).unwrap();
}

#[test]
fn passive_takeover_marker_failure_rolls_back_connection() {
    let profile = make_temp_dir("passive-takeover-rollback");
    let config = "model = \"original\"\n";
    let auth = "{\"OPENAI_API_KEY\":\"original-key\"}";
    fs::write(profile.join(CODEX_PROFILE_CONFIG_FILE), config).unwrap();
    fs::write(profile.join(CODEX_PROFILE_AUTH_FILE), auth).unwrap();
    let marker_path = profile.join(super::TAKEOVER_OWNERSHIP_FILE);
    fs::write(&marker_path, "original ownership").unwrap();
    let error = super::persist_takeover_connection(
        &profile,
        config,
        Some(auth),
        "model = \"changed\"\n",
        Some("{}"),
        || {
            fs::write(&marker_path, "partial ownership").unwrap();
            Err("injected marker failure".to_string())
        },
    )
    .unwrap_err();
    assert!(error.contains("injected marker failure"));
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        config
    );
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_PROFILE_AUTH_FILE)).unwrap(),
        auth
    );
    assert_eq!(fs::read_to_string(marker_path).unwrap(), "original ownership");
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn passive_takeover_legacy_profile_requires_exact_connection_before_adoption() {
    let profile = make_temp_dir("passive-takeover-legacy");
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    fs::remove_file(profile.join(super::TAKEOVER_OWNERSHIP_FILE)).unwrap();
    collection.port += 1;
    let before = fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE)).unwrap();
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        before
    );
    assert!(!profile.join(super::TAKEOVER_OWNERSHIP_FILE).exists());
    collection.port -= 1;
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    assert!(profile.join(super::TAKEOVER_OWNERSHIP_FILE).exists());
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn passive_takeover_disable_does_not_restore_over_user_auth() {
    let profile = make_temp_dir("passive-takeover-user-auth");
    let collection = realtime_mixed_test_collection();
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    let user_auth = "{\"auth_mode\":\"apikey\",\"OPENAI_API_KEY\":\"user-new-key\"}";
    fs::write(profile.join(CODEX_PROFILE_AUTH_FILE), user_auth).unwrap();
    let backup = CodexLocalAccessProfileTakeoverBackup {
        profile_dir: profile.to_string_lossy().to_string(),
        auth_json: Some("{\"OPENAI_API_KEY\":\"old-key\"}".into()),
        config_toml: Some("model_provider = \"old-provider\"\n".into()),
        created_at: 0,
        updated_at: 0,
    };
    assert!(restore_profile_takeover_backup(&backup, &collection.api_key, true).unwrap());
    assert_eq!(
        fs::read_to_string(profile.join(CODEX_PROFILE_AUTH_FILE)).unwrap(),
        user_auth
    );
    fs::remove_dir_all(profile).unwrap();
}

fn takeover_restore_oauth_account(label: &str) -> CodexAccount {
    let account_id = format!("takeover-{label}");
    let email = format!("{label}@takeover.example.test");
    let mut account = CodexAccount::new(
        account_id.clone(),
        email.clone(),
        CodexTokens {
            id_token: make_test_jwt(json!({
                "email": email, "exp": 4_102_444_800i64,
                "https://api.openai.com/auth": { "chatgpt_account_id": account_id }
            })),
            access_token: make_test_jwt(json!({"sub": label, "exp": 4_102_444_800i64})),
            refresh_token: Some(format!("refresh-{label}")),
        },
    );
    account.account_id = Some(account_id);
    account
}

#[tokio::test]
async fn passive_takeover_restores_owned_oauth_without_replaying_old_refresh_tokens() {
    let _lock = crate::modules::test_support::env_lock().lock().unwrap();
    let _env = LocalAccessTestDataGuard::new("takeover-oauth-restore");
    for scenario in [
        "different",
        "rotated",
        "same",
        "newer-backup-owner",
        "legacy-marker",
        "external",
        "unknown-owner",
    ] {
        let profile = make_temp_dir(&format!("takeover-oauth-{scenario}"));
        let mut original = takeover_restore_oauth_account(&format!("original-{scenario}"));
        let owner = if scenario == "same" {
            original.clone()
        } else {
            takeover_restore_oauth_account(&format!("owner-{scenario}"))
        };
        for account in [&original, &owner] {
            codex_account::save_account(account).unwrap();
        }
        // Built-in OAuth does not need a provider table and may leave a fresh
        // profile without config.toml. Model an existing user's configured profile.
        fs::write(
            profile.join(CODEX_PROFILE_CONFIG_FILE),
            "model = \"gpt-5.5\"\n",
        )
        .unwrap();
        codex_account::write_account_bundle_to_dir(&profile, &original).unwrap();
        let backup = CodexLocalAccessProfileTakeoverBackup {
            profile_dir: profile.to_string_lossy().to_string(),
            auth_json: Some(fs::read_to_string(profile.join(CODEX_PROFILE_AUTH_FILE)).unwrap()),
            config_toml: Some(fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE)).unwrap()),
            created_at: 0,
            updated_at: 0,
        };
        let mut collection = realtime_mixed_test_collection();
        collection.bound_oauth_account_id = Some(owner.id.clone());
        collection.account_ids = vec![owner.id.clone()];
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        let auth_path = profile.join(CODEX_PROFILE_AUTH_FILE);
        let mut live: Value =
            serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();
        if matches!(scenario, "rotated" | "same") {
            live["tokens"]["refresh_token"] = json!("rotated-live-refresh");
            live["tokens"]["access_token"] = json!(make_test_jwt(
                json!({"sub": "rotated", "exp": 4_102_448_400i64})
            ));
            fs::write(&auth_path, serde_json::to_string_pretty(&live).unwrap()).unwrap();
        }
        if scenario == "external" {
            let external = takeover_restore_oauth_account("external-login");
            // Simulate official login: replace only auth.json, leaving the old projection stale.
            live["tokens"]["id_token"] = json!(external.tokens.id_token);
            live["tokens"]["access_token"] = json!(external.tokens.access_token);
            live["tokens"]["refresh_token"] = json!(external.tokens.refresh_token);
            live["tokens"]["account_id"] = json!(external.account_id);
            fs::write(&auth_path, serde_json::to_string_pretty(&live).unwrap()).unwrap();
        }
        if scenario == "newer-backup-owner" {
            original.token_generation += 1;
            original.token_updated_at = Some(chrono::Utc::now().timestamp() + 1);
            original.tokens.refresh_token = Some("newer-stored-refresh".to_string());
            original.tokens.access_token =
                make_test_jwt(json!({"sub": "newer-original", "exp": 4_102_452_000i64}));
            codex_account::save_account(&original).unwrap();
        }
        if scenario == "legacy-marker" {
            fs::remove_file(profile.join(super::TAKEOVER_OWNERSHIP_FILE)).unwrap();
        }
        if scenario == "unknown-owner" {
            let projection_path = profile.join(super::CODEX_LOCAL_ACCESS_AUTH_PROJECTION_FILE);
            let mut projection: Value =
                serde_json::from_str(&fs::read_to_string(&projection_path).unwrap()).unwrap();
            projection
                .as_object_mut()
                .unwrap()
                .remove("credential_account_id");
            fs::write(projection_path, projection.to_string()).unwrap();
        }
        // Ensure the fixture's original identity is discoverable without relying on index repair.
        let mut index = codex_account::load_account_index();
        if !index.accounts.iter().any(|entry| entry.id == original.id) {
            index
                .accounts
                .push(crate::models::codex::CodexAccountSummary {
                    id: original.id.clone(),
                    email: original.email.clone(),
                    plan_type: None,
                    subscription_active_until: None,
                    created_at: 0,
                    last_used: 0,
                });
            codex_account::save_account_index(&index).unwrap();
        }
        let before_restore = fs::read_to_string(&auth_path).unwrap();
        assert!(restore_profile_takeover_backup(&backup, &collection.api_key, true).unwrap());
        let after: Value = serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();
        let expected_refresh = match scenario {
            "same" => "rotated-live-refresh",
            "newer-backup-owner" => "newer-stored-refresh",
            "external" | "unknown-owner" => {
                assert_eq!(
                    fs::read_to_string(&auth_path).unwrap(),
                    before_restore,
                    "{scenario}"
                );
                fs::remove_dir_all(profile).unwrap();
                continue;
            }
            _ => original.tokens.refresh_token.as_deref().unwrap(),
        };
        assert_eq!(
            after["tokens"]["refresh_token"], expected_refresh,
            "{scenario}"
        );
        assert_eq!(
            after["tokens"]["account_id"],
            original.account_id.as_deref().unwrap(),
            "{scenario}"
        );
        if matches!(scenario, "rotated" | "same") {
            assert_eq!(
                codex_account::load_account(&owner.id)
                    .unwrap()
                    .tokens
                    .refresh_token
                    .as_deref(),
                Some("rotated-live-refresh")
            );
        }
        assert!(!profile.join(super::TAKEOVER_OWNERSHIP_FILE).exists());
        fs::remove_dir_all(profile).unwrap();
    }
}

#[tokio::test]
async fn passive_takeover_explicit_oauth_binding_refreshes_only_owned_profiles() {
    let owned = make_temp_dir("passive-takeover-explicit-owned");
    let user = make_temp_dir("passive-takeover-explicit-user");
    let mut previous = realtime_mixed_test_collection();
    previous.enabled = true;
    write_local_access_profile_takeover(&owned, &previous, None, true)
        .await
        .unwrap();
    let custom_config = "model_provider = \"user-provider\"\n";
    fs::write(user.join(CODEX_PROFILE_CONFIG_FILE), custom_config).unwrap();
    let mut next = previous.clone();
    next.port += 1;
    super::refresh_owned_takeovers_after_explicit_oauth_binding(
        vec![owned.clone(), user.clone()],
        &previous,
        &next,
    )
    .await
    .unwrap();
    assert!(super::inspect_local_access_profile_attachment(&owned, Some(&next)).attached);
    assert_eq!(
        fs::read_to_string(user.join(CODEX_PROFILE_CONFIG_FILE)).unwrap(),
        custom_config
    );
    assert!(!user.join(CODEX_PROFILE_AUTH_FILE).exists());
    fs::remove_dir_all(owned).unwrap();
    fs::remove_dir_all(user).unwrap();
}
#[tokio::test]
async fn realtime_full_retakeover_moves_managed_sideband_with_provider() {
    let profile = make_temp_dir("realtime-full-retakeover");
    let mut collection = realtime_mixed_test_collection();
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    collection.port += 1;
    for _ in 0..2 {
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        let doc = fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE))
            .unwrap()
            .parse::<Document>()
            .unwrap();
        let next_base = super::build_collection_base_url(&collection);
        assert_eq!(
            doc["model_providers"]["codex_local_access"]["base_url"].as_str(),
            Some(next_base.as_str())
        );
        assert_eq!(
            doc["experimental_realtime_ws_base_url"].as_str(),
            Some(next_base.as_str())
        );
        let marker: Value = serde_json::from_str(
            &fs::read_to_string(profile.join(super::TAKEOVER_OWNERSHIP_FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            marker["managed_realtime_ws_base_url"].as_str(),
            Some(next_base.as_str())
        );
    }
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn realtime_full_retakeover_preserves_user_loopback_remote_and_call_overrides() {
    for custom in [
        "http://localhost:19998/v1",
        "https://voice.example.test/v1",
        "call",
    ] {
        let profile = make_temp_dir("realtime-retakeover-user-voice");
        let mut collection = realtime_mixed_test_collection();
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        let path = profile.join(CODEX_PROFILE_CONFIG_FILE);
        let mut doc = fs::read_to_string(&path)
            .unwrap()
            .parse::<Document>()
            .unwrap();
        let original_sideband = if custom == "call" {
            doc["experimental_realtime_webrtc_call_base_url"] = value("http://localhost:19997/v1");
            doc["experimental_realtime_ws_base_url"]
                .as_str()
                .unwrap()
                .to_string()
        } else {
            doc["experimental_realtime_ws_base_url"] = value(custom);
            custom.to_string()
        };
        fs::write(&path, doc.to_string()).unwrap();
        collection.port += 1;
        write_local_access_profile_takeover(&profile, &collection, None, true)
            .await
            .unwrap();
        super::maintain_local_access_profile(&profile, &collection).unwrap();
        assert!(!super::local_access_profile_takeover_needs_sync(
            &profile,
            &collection
        ));
        let doc = fs::read_to_string(&path)
            .unwrap()
            .parse::<Document>()
            .unwrap();
        assert_eq!(
            doc["experimental_realtime_ws_base_url"].as_str(),
            Some(original_sideband.as_str())
        );
        if custom == "call" {
            assert_eq!(
                doc["experimental_realtime_webrtc_call_base_url"].as_str(),
                Some("http://localhost:19997/v1")
            );
        }
        let marker: Value = serde_json::from_str(
            &fs::read_to_string(profile.join(super::TAKEOVER_OWNERSHIP_FILE)).unwrap(),
        )
        .unwrap();
        assert!(marker.get("managed_realtime_ws_base_url").is_none());
        assert!(super::cleanup_profile_takeover_without_backup(
            &profile,
            &collection.api_key,
            true
        )
        .unwrap());
        let doc = fs::read_to_string(&path)
            .unwrap()
            .parse::<Document>()
            .unwrap();
        assert_eq!(
            doc["experimental_realtime_ws_base_url"].as_str(),
            Some(original_sideband.as_str())
        );
        fs::remove_dir_all(profile).unwrap();
    }
}

// Simulate a previous partial connection update while preserving the value
// Cockpit had explicitly recorded as its own. No live profile is used.
async fn recorded_stale_realtime_fixture(
    label: &str,
) -> (PathBuf, CodexLocalAccessCollection, String) {
    let profile = make_temp_dir(label);
    let mut collection = realtime_mixed_test_collection();
    collection.enabled = true;
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    let old_base = super::build_collection_base_url(&collection);
    collection.port += 1;
    let path = profile.join(CODEX_PROFILE_CONFIG_FILE);
    let mut doc = fs::read_to_string(&path)
        .unwrap()
        .parse::<Document>()
        .unwrap();
    doc["model_providers"]["codex_local_access"]["base_url"] =
        value(super::build_collection_base_url(&collection));
    fs::write(&path, doc.to_string()).unwrap();
    let marker_path = profile.join(super::TAKEOVER_OWNERSHIP_FILE);
    let mut marker: Value =
        serde_json::from_str(&fs::read_to_string(&marker_path).unwrap()).unwrap();
    marker["connection_hash"] = json!(super::takeover_connection_hash(&doc).unwrap());
    assert_eq!(
        marker["managed_realtime_ws_base_url"].as_str(),
        Some(old_base.as_str())
    );
    fs::write(marker_path, serde_json::to_string(&marker).unwrap()).unwrap();
    (profile, collection, old_base)
}

#[tokio::test]
async fn realtime_recorded_stale_sideband_reconciles_without_provider_change() {
    let (profile, collection, _) =
        recorded_stale_realtime_fixture("realtime-recorded-stale-reconcile").await;
    assert!(super::local_access_profile_takeover_needs_sync(
        &profile,
        &collection
    ));
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    let doc = fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE))
        .unwrap()
        .parse::<Document>()
        .unwrap();
    let next_base = super::build_collection_base_url(&collection);
    assert_eq!(
        doc["experimental_realtime_ws_base_url"].as_str(),
        Some(next_base.as_str())
    );
    assert!(!super::local_access_profile_takeover_needs_sync(
        &profile,
        &collection
    ));
    assert_eq!(
        super::recorded_takeover_ownership_matches(&profile, &doc).unwrap(),
        Some(true)
    );
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn realtime_recorded_stale_sideband_full_retakeover_recovers() {
    let (profile, collection, _) =
        recorded_stale_realtime_fixture("realtime-recorded-stale-retakeover").await;
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    let doc = fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE))
        .unwrap()
        .parse::<Document>()
        .unwrap();
    assert_eq!(
        doc["experimental_realtime_ws_base_url"].as_str(),
        Some(super::build_collection_base_url(&collection).as_str())
    );
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn realtime_legacy_unrecorded_stale_sideband_is_never_claimed() {
    let (profile, collection, old_base) =
        recorded_stale_realtime_fixture("realtime-legacy-stale").await;
    let marker_path = profile.join(super::TAKEOVER_OWNERSHIP_FILE);
    let mut marker: Value =
        serde_json::from_str(&fs::read_to_string(&marker_path).unwrap()).unwrap();
    marker
        .as_object_mut()
        .unwrap()
        .remove("managed_realtime_ws_base_url");
    fs::write(&marker_path, serde_json::to_string(&marker).unwrap()).unwrap();
    assert!(!super::local_access_profile_takeover_needs_sync(
        &profile,
        &collection
    ));
    super::maintain_local_access_profile(&profile, &collection).unwrap();
    write_local_access_profile_takeover(&profile, &collection, None, true)
        .await
        .unwrap();
    assert!(
        super::cleanup_profile_takeover_without_backup(&profile, &collection.api_key, true)
            .unwrap()
    );
    let doc = fs::read_to_string(profile.join(CODEX_PROFILE_CONFIG_FILE))
        .unwrap()
        .parse::<Document>()
        .unwrap();
    assert_eq!(
        doc["experimental_realtime_ws_base_url"].as_str(),
        Some(old_base.as_str())
    );
    fs::remove_dir_all(profile).unwrap();
}

#[tokio::test]
async fn realtime_recorded_stale_disable_cleans_and_restores_only_owned_voice() {
    for restore in [false, true] {
        for edited in [false, true] {
            let (profile, collection, _) =
                recorded_stale_realtime_fixture("realtime-stale-disable").await;
            let path = profile.join(CODEX_PROFILE_CONFIG_FILE);
            if edited {
                let mut doc = fs::read_to_string(&path)
                    .unwrap()
                    .parse::<Document>()
                    .unwrap();
                doc["experimental_realtime_ws_base_url"] = value("http://localhost:19996/v1");
                fs::write(&path, doc.to_string()).unwrap();
            }
            if restore {
                let backup = CodexLocalAccessProfileTakeoverBackup {
                    profile_dir: profile.to_string_lossy().to_string(),
                    auth_json: None,
                    config_toml: Some(
                        "experimental_realtime_ws_base_url = \"http://localhost:19995/v1\"\n"
                            .to_string(),
                    ),
                    created_at: 0,
                    updated_at: 0,
                };
                assert!(
                    super::restore_profile_takeover_backup(&backup, &collection.api_key, true)
                        .unwrap()
                );
            } else {
                assert!(super::cleanup_profile_takeover_without_backup(
                    &profile,
                    &collection.api_key,
                    true
                )
                .unwrap());
            }
            let doc = fs::read_to_string(&path)
                .unwrap()
                .parse::<Document>()
                .unwrap();
            let expected = if edited {
                Some("http://localhost:19996/v1")
            } else if restore {
                Some("http://localhost:19995/v1")
            } else {
                None
            };
            assert_eq!(
                doc.get("experimental_realtime_ws_base_url")
                    .and_then(|item| item.as_str()),
                expected
            );
            assert!(!profile.join(super::TAKEOVER_OWNERSHIP_FILE).exists());
            fs::remove_dir_all(profile).unwrap();
        }
    }
}
