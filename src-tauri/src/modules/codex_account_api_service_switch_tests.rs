use super::*;

const LOCAL_BASE: &str = "http://127.0.0.1:4714/v1";
const RELAY_BASE: &str = "https://relay.example.test/v1";

const SERVICE_CONFIG: &str = r#"
preferred_auth_method = "apikey"
model_provider = "codex_local_access"
experimental_realtime_ws_base_url = "http://127.0.0.1:4714/v1"
model_catalog_json = "cockpit-model-catalog.json"

[features]
shell_tool = true

[model_providers.codex_local_access]
name = "Cockpit API"
base_url = "http://127.0.0.1:4714/v1"
wire_api = "responses"
experimental_bearer_token = "agt_codex_fixture"
requires_openai_auth = true
supports_standalone_web_search = true
http_headers = { X-Cockpit-Service-Tier = "client", X-Example = "keep" }
"#;

fn fixture_account(local: bool) -> (CodexAccount, ApiProviderConfig) {
    let mut account = CodexAccount::new(
        if local {
            "codex_local_access_runtime"
        } else {
            "relay-fixture"
        }
        .to_string(),
        "fixture@example.test".to_string(),
        CodexTokens {
            id_token: String::new(),
            access_token: String::new(),
            refresh_token: None,
        },
    );
    account.auth_mode = CodexAuthMode::Apikey;
    account.openai_api_key = Some(
        if local {
            "agt_codex_fixture"
        } else {
            "relay-fixture"
        }
        .into(),
    );
    account.api_provider_mode = CodexApiProviderMode::Custom;
    account.api_supports_websockets = false;
    let base_url = if local { LOCAL_BASE } else { RELAY_BASE };
    account.api_base_url = Some(base_url.into());
    let config = ApiProviderConfig {
        mode: CodexApiProviderMode::Custom,
        base_url: Some(base_url.into()),
        provider_id: Some(
            if local {
                CODEX_RUNTIME_MODEL_PROVIDER_ID
            } else {
                "relay"
            }
            .into(),
        ),
        provider_name: Some("Fixture".into()),
    };
    (account, config)
}

fn write_dynamic_service_fixture(dir: &Path, config: &str) {
    fs::write(get_config_toml_path(dir), config).unwrap();
    fs::write(dir.join("cockpit-model-catalog.json"), r#"{"models":[]}"#).unwrap();
    crate::modules::codex_model_catalog_capabilities::prepare_dynamic_api_service_catalog(
        dir,
        || true,
    )
    .unwrap();
}

fn write_api_key_fixture(dir: &Path, local: bool) -> Document {
    let (account, config) = fixture_account(local);
    write_api_key_runtime_provider_to_config_toml(dir, &account, &config, false, true).unwrap();
    crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(dir)).unwrap()
}

#[test]
fn switching_api_service_to_responses_relay_cleans_managed_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    write_dynamic_service_fixture(path, SERVICE_CONFIG);

    let doc = write_api_key_fixture(path, false);
    let provider = &doc["model_providers"][CODEX_RUNTIME_MODEL_PROVIDER_ID];
    assert_eq!(provider["base_url"].as_str(), Some(RELAY_BASE));
    assert!(provider.get("model_catalog_url").is_none());
    assert!(provider.get("supports_standalone_web_search").is_none());
    assert!(doc.get("preferred_auth_method").is_none());
    assert!(provider["http_headers"]
        .get("X-Cockpit-Service-Tier")
        .is_none());
    assert_eq!(provider["http_headers"]["X-Example"].as_str(), Some("keep"));
    assert!(doc.get("experimental_realtime_ws_base_url").is_none());
    assert!(doc["features"].get("api_key_model_discovery").is_none());
    assert_eq!(doc["features"]["shell_tool"].as_bool(), Some(true));
}

#[test]
fn switching_api_service_preserves_user_catalog_sideband_and_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let config = SERVICE_CONFIG
        .replace(
            "experimental_realtime_ws_base_url = \"http://127.0.0.1:4714/v1\"",
            "experimental_realtime_ws_base_url = \"http://localhost:8811/v1\"",
        )
        .replace("shell_tool = true", "api_key_model_discovery = true")
        .replace(
            "http_headers = { X-Cockpit-Service-Tier = \"client\", X-Example = \"keep\" }",
            "model_catalog_url = \"http://[::1]:4714/v1/models\"\n\
             [model_providers.codex_local_access.http_headers]\n\
             X-Cockpit-Service-Tier = \"manual\"\nX-Example = \"keep\"",
        );
    write_dynamic_service_fixture(path, &config);

    let doc = write_api_key_fixture(path, false);
    let provider = &doc["model_providers"][CODEX_RUNTIME_MODEL_PROVIDER_ID];
    assert_eq!(
        provider["model_catalog_url"].as_str(),
        Some("http://[::1]:4714/v1/models")
    );
    assert_eq!(
        provider["http_headers"]["X-Cockpit-Service-Tier"].as_str(),
        Some("manual")
    );
    assert_eq!(provider["http_headers"]["X-Example"].as_str(), Some("keep"));
    assert_eq!(
        doc["experimental_realtime_ws_base_url"].as_str(),
        Some("http://localhost:8811/v1")
    );
    assert_eq!(
        doc["features"]["api_key_model_discovery"].as_bool(),
        Some(true)
    );
}

#[test]
fn switching_api_service_again_uses_the_recorded_old_loopback_endpoint() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    write_dynamic_service_fixture(path, SERVICE_CONFIG);
    let config_path = get_config_toml_path(path);
    let config = fs::read_to_string(&config_path)
        .unwrap()
        .replace(
            "base_url = \"http://127.0.0.1:4714/v1\"\nwire_api",
            &format!("base_url = \"{RELAY_BASE}\"\nwire_api"),
        )
        .replace("agt_codex_fixture", "relay-fixture")
        .replace("127.0.0.1:4714/v1/models", "localhost:4714/v1/models");
    fs::write(config_path, config).unwrap();
    fs::write(
        path.join(".cockpit_api_takeover.json"),
        serde_json::json!({
            "connection_hash": "previous-managed-connection",
            "managed_realtime_ws_base_url": LOCAL_BASE,
        })
        .to_string(),
    )
    .unwrap();

    let doc = write_api_key_fixture(path, false);
    let provider = &doc["model_providers"][CODEX_RUNTIME_MODEL_PROVIDER_ID];
    assert!(provider.get("model_catalog_url").is_none());
    assert!(doc.get("experimental_realtime_ws_base_url").is_none());
    assert!(doc["features"].get("api_key_model_discovery").is_none());
}

#[test]
fn rewriting_api_service_keeps_the_local_model_discovery_options() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    write_dynamic_service_fixture(path, SERVICE_CONFIG);

    let doc = write_api_key_fixture(path, true);
    let provider = &doc["model_providers"][CODEX_RUNTIME_MODEL_PROVIDER_ID];
    assert_eq!(provider["base_url"].as_str(), Some(LOCAL_BASE));
    assert_eq!(
        provider["model_catalog_url"].as_str(),
        Some("http://127.0.0.1:4714/v1/models")
    );
    assert_eq!(
        doc["experimental_realtime_ws_base_url"].as_str(),
        Some(LOCAL_BASE)
    );
    assert_eq!(
        doc["features"]["api_key_model_discovery"].as_bool(),
        Some(true)
    );
}

#[test]
fn switching_api_service_accepts_a_config_without_a_provider_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(
        get_config_toml_path(path),
        "model_provider = \"codex_local_access\"\n",
    )
    .unwrap();

    let doc = write_api_key_fixture(path, false);
    assert_eq!(
        doc["model_providers"][CODEX_RUNTIME_MODEL_PROVIDER_ID]["base_url"].as_str(),
        Some(RELAY_BASE)
    );
}

#[test]
fn provider_route_upgrade_preserves_selection_and_other_settings() {
    use crate::modules::codex_local_access as gateway;
    let astra = "gpt-6.3-astra";
    let (mut account, _) = fixture_account(false);
    account.api_sync_model_catalog_to_codex = true;
    account.api_model_catalog = vec![astra.into(), "vendor-model".into()];
    for (via_gateway, expected) in [(true, "gpt-5.6-sol"), (false, "vendor-model")] {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let path = home.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
        let config = get_config_toml_path(home);
        fs::write(&config, "model = \"gpt-5.6-terra\"\nmodel_catalog_json = \"cockpit-model-catalog.json\"\nmodel_reasoning_effort = \"high\"\n").unwrap();
        fs::write(
            &path,
            r#"{"models":[
          {"slug":"gpt-5.6-sol","display_name":"gpt-6.3-astra","context_window":123456},
          {"slug":"gpt-5.6-terra","display_name":"vendor-model"}
        ]}"#,
        )
        .unwrap();
        assert!(repair_provider_slots(home, &account, via_gateway).unwrap());
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["models"][0]["slug"], astra);
        assert_eq!(saved["models"][0]["context_window"], 123456);
        assert_eq!(saved["models"][1]["slug"], expected);
        let doc = crate::modules::codex_config_format::load_codex_config_doc(&config).unwrap();
        assert_eq!(doc["model"].as_str(), Some(expected));
        assert_eq!(doc["model_reasoning_effort"].as_str(), Some("high"));
        assert!(!repair_provider_slots(home, &account, via_gateway).unwrap());
        assert!(
            !crate::modules::codex_managed_model_catalog_version::needs_provider_route_check(&path)
        );
    }
    let slots = gateway::allocate_provider_model_slots(&[
        astra.into(),
        "gpt-5.6-sol".into(),
        "vendor-model".into(),
    ]);
    assert_eq!(slots[0].client_model, astra);
    assert_eq!(slots[1].client_model, "gpt-5.6-sol");
    assert_eq!(slots[2].client_model, "gpt-5.6-terra");
}

#[test]
fn provider_route_upgrade_leaves_user_catalog_untouched() {
    let (mut account, _) = fixture_account(false);
    account.api_model_catalog = vec!["gpt-6.3-astra".into()];
    let dir = tempfile::tempdir().unwrap();
    let config = get_config_toml_path(dir.path());
    let original = "model_catalog_json = \"custom.json\"\n";
    fs::write(&config, original).unwrap();
    assert!(!repair_provider_slots(dir.path(), &account, false).unwrap());
    assert_eq!(fs::read_to_string(config).unwrap(), original);
}

#[test]
fn provider_route_upgrade_direct_writer_never_publishes_gateway_aliases() {
    let (mut account, config) = fixture_account(false);
    account.api_model_catalog = vec!["vendor-model".into(), "gpt-6.3-astra".into()];
    account.api_sync_model_catalog_to_codex = true;
    account.api_instance_access_mode = Some("gateway".into());
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    write_api_key_runtime_provider_to_config_toml(home, &account, &config, false, true).unwrap();
    sync_or_cleanup_managed_model_catalog_for_dir(home, &account).unwrap();
    assert_eq!(
        configured_provider_base_url(home).as_deref(),
        Some(RELAY_BASE)
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(home.join(CODEX_MANAGED_MODEL_CATALOG_FILE)).unwrap())
            .unwrap();
    for model in &account.api_model_catalog {
        assert!(saved["models"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["display_name"] == *model && row["slug"] == *model));
    }
}

#[test]
fn provider_route_upgrade_invalid_json_keeps_config_retryable() {
    let (mut account, _) = fixture_account(false);
    account.api_model_catalog = vec!["gpt-6.3-astra".into()];
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let config = get_config_toml_path(home);
    let original = "model = \"gpt-5.6-sol\"\nmodel_catalog_json = \"cockpit-model-catalog.json\"\n";
    fs::write(&config, original).unwrap();
    let path = home.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    fs::write(&path, "{").unwrap();
    assert!(repair_provider_slots(home, &account, false).is_err());
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    fs::write(
        &path,
        r#"{"models":[{"slug":"gpt-5.6-sol","display_name":"gpt-6.3-astra"}]}"#,
    )
    .unwrap();
    assert!(repair_provider_slots(home, &account, false).unwrap());
    assert!(fs::read_to_string(config)
        .unwrap()
        .contains("gpt-6.3-astra"));
}

#[test]
fn deleted_config_keeps_provider_routes_out_of_the_first_launch() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let auth = dir.join("auth.json");
    fs::write(&auth, "{}").unwrap();
    fs::write(dir.join(crate::modules::codex_config_format::DELETED_CONFIG), "1").unwrap();
    for local in [true, false] {
        let (account, _) = fixture_account(local);
        write_prepared_account_bundle_to_dir(dir, &account).unwrap();
        assert!(!dir.join("config.toml").exists());
        assert_eq!(fs::read_to_string(&auth).unwrap(), "{}");
    }
    let (mut builtin, _) = fixture_account(false);
    builtin.api_provider_mode = CodexApiProviderMode::OpenaiBuiltin;
    builtin.api_base_url = None;
    write_prepared_account_bundle_to_dir(dir, &builtin).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(auth).unwrap()).unwrap();
    assert_eq!(saved["OPENAI_API_KEY"], "relay-fixture");
    assert!(!dir.join("config.toml").exists());
}

const INSTANCE_MODELS: [&str; 6] = [
    "gpt-6.3-astra",
    "gpt-6.2-sol",
    "gpt-6.2-astra",
    "gpt-6.1-terra",
    "gpt-6.1-sol",
    "gpt-6-astra",
];

fn save_instance_models(home: &Path) {
    let models = INSTANCE_MODELS
        .iter()
        .map(|id| CodexExperimentalModelDefinition {
            model_id: id.to_string(),
            display_name: id.to_string(),
            reasoning_efforts: None,
            default_reasoning_effort: None,
            ultra_reasoning_effort: None,
            context_window: None,
            auto_compact_token_limit: None,
        })
        .collect();
    save_model_catalog_for_base_dir_preserving_context(
        home,
        true,
        models,
        Some(INSTANCE_MODELS[1].into()),
    )
    .unwrap();
}

fn visible_catalog_models(home: &Path) -> Vec<String> {
    let doc =
        crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(home))
            .unwrap();
    let reference = doc["model_catalog_json"].as_str().unwrap();
    assert!(catalog_ref_targets_cockpit_managed_file(reference, home));
    let catalog: serde_json::Value =
        serde_json::from_slice(&fs::read(home.join(reference)).unwrap()).unwrap();
    catalog["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|model| model["visibility"] == "list")
        .map(|model| model["slug"].as_str().unwrap().to_string())
        .collect()
}

fn assert_instance_models(home: &Path) {
    assert_eq!(visible_catalog_models(home), INSTANCE_MODELS);
    let doc =
        crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(home))
            .unwrap();
    assert_eq!(doc["model"].as_str(), Some(INSTANCE_MODELS[1]));
    let quick = read_quick_config_from_config_toml(home).unwrap();
    assert!(quick.experimental_model_catalog_enabled);
    assert_eq!(quick.experimental_model_catalog_source, "instance");
}

fn project_catalog_account(home: &Path, account: &CodexAccount) {
    write_managed_projection_to_dir(home, account).unwrap();
    sync_or_cleanup_managed_model_catalog_for_dir(home, account).unwrap();
}

#[test]
fn api_key_inherits_instance_models_repairs_missing_catalog_and_respects_disable() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    save_instance_models(home);
    let (mut account, mut provider) = fixture_account(false);
    account.api_provider_mode = CodexApiProviderMode::OpenaiBuiltin;
    // HTTP-only relays use an explicit bearer provider instead of openai_base_url.
    account.api_supports_websockets = true;
    provider.mode = CodexApiProviderMode::OpenaiBuiltin;
    provider.provider_id = None;
    provider.provider_name = None;
    write_api_key_runtime_provider_to_config_toml(home, &account, &provider, false, true).unwrap();
    project_catalog_account(home, &account);
    assert_instance_models(home);
    let doc = crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(home))
        .unwrap();
    assert!(doc.get("model_provider").is_none());
    assert_eq!(
        configured_provider_base_url(home).as_deref(),
        Some(RELAY_BASE)
    );

    // 1.7.0 saved custom order before the official ordering migration existed.
    let mut saved = read_experimental_model_catalog_config(home).unwrap();
    saved.migrations.retain(|id| id != OFFICIAL_MODEL_ORDER_MIGRATION);
    fs::write(experimental_model_config_path(home), serde_json::to_vec(&saved).unwrap()).unwrap();
    // Existing installations can have both the reference and the file missing.
    cleanup_managed_model_catalog_for_dir(home).unwrap();
    assert!(!experimental_model_catalog_path(home).exists());
    let pending = read_quick_config_from_config_toml(home).unwrap();
    assert!(pending.experimental_model_catalog_enabled);
    assert_eq!(pending.experimental_model_catalog_source, "pending");
    assert!(repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap());
    assert_instance_models(home);
    assert!(!repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap());
    let path = experimental_model_catalog_path(home);
    let mut stale: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    stale["models"].as_array_mut().unwrap().reverse();
    fs::write(path, serde_json::to_vec(&stale).unwrap()).unwrap();
    assert!(repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap());
    assert_instance_models(home);

    save_model_catalog_for_base_dir_preserving_context(home, false, vec![], None).unwrap();
    project_catalog_account(home, &account);
    repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap();
    let quick = read_quick_config_from_config_toml(home).unwrap();
    assert!(!quick.experimental_model_catalog_enabled);
    assert_eq!(quick.experimental_model_catalog_source, "native");
    assert!(!experimental_model_catalog_path(home).exists());
    let doc =
        crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(home))
            .unwrap();
    assert!(doc.get("model_catalog_json").is_none());
}

#[test]
fn account_catalog_survives_instance_save_launch_and_disable() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    save_instance_models(home);
    let (mut account, provider) = fixture_account(false);
    account.api_model_catalog = vec!["vendor-model".into()];
    account.api_sync_model_catalog_to_codex = true;
    account.api_instance_access_mode = Some("direct".into());
    write_api_key_runtime_provider_to_config_toml(home, &account, &provider, false, true).unwrap();
    project_catalog_account(home, &account);
    let expected = visible_catalog_models(home);
    assert!(expected.iter().any(|model| model == "vendor-model"));
    assert!(expected
        .iter()
        .all(|id| !INSTANCE_MODELS.contains(&id.as_str())));
    save_instance_models(home);
    repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap();
    assert_eq!(visible_catalog_models(home), expected);
    let quick = read_quick_config_from_config_toml(home).unwrap();
    assert!(quick.experimental_model_catalog_enabled);
    assert_eq!(quick.experimental_model_catalog_source, "account");
    save_model_catalog_for_base_dir_preserving_context(home, false, vec![], None).unwrap();
    assert_eq!(visible_catalog_models(home), expected);
}

#[test]
fn cdp_without_catalog_sync_suspends_instance_models_until_subscription_returns() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    save_instance_models(home);
    let (mut account, provider) = fixture_account(false);
    account.api_model_catalog = vec!["injected-model".into()];
    account.api_sync_model_catalog_to_codex = false;
    account.api_instance_access_mode = Some("cdp".into());
    write_api_key_runtime_provider_to_config_toml(home, &account, &provider, false, true).unwrap();
    project_catalog_account(home, &account);
    repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap();
    let quick = read_quick_config_from_config_toml(home).unwrap();
    assert!(quick.experimental_model_catalog_enabled);
    assert_eq!(quick.experimental_model_catalog_source, "account");
    assert!(!experimental_model_catalog_path(home).exists());
    let doc =
        crate::modules::codex_config_format::load_codex_config_doc(&get_config_toml_path(home))
            .unwrap();
    assert!(doc.get("model_catalog_json").is_none());

    let subscription = CodexAccount::new(
        "subscription-fixture".into(),
        "subscription@example.test".into(),
        account.tokens,
    );
    project_catalog_account(home, &subscription);
    assert_instance_models(home);
}

#[test]
fn direct_launch_discovery_preserves_instance_models_until_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (mut account, provider) = fixture_account(false);
    account.api_instance_access_mode = Some("direct".into());
    account.api_wire_api = Some("responses".into());
    assert!(!crate::modules::codex_local_access::account_requires_provider_gateway(&account));
    save_instance_models(home);
    write_api_key_runtime_provider_to_config_toml(home, &account, &provider, false, true).unwrap();
    project_catalog_account(home, &account);
    repair_instance_model_catalog_for_launch(home, Some(&account)).unwrap();
    for refreshed in [false, true] {
        let launch = crate::modules::codex_provider_discovered_models::fixture_launch_models(
            &account, refreshed,
        );
        let mut temporary = account.clone();
        assert!(launch.apply_to(&mut temporary));
        assert_eq!(temporary.api_model_catalog[0], if refreshed {
            "refreshed-vendor-model"
        } else {
            "cached-vendor-model"
        });
        assert!(!publish_direct_launch_discovery(home, &temporary).unwrap());
        assert_instance_models(home);
    }
    save_model_catalog_for_base_dir_preserving_context(home, false, vec![], None).unwrap();
    let launch = crate::modules::codex_provider_discovered_models::fixture_launch_models(
        &account, true,
    );
    assert!(launch.apply_to(&mut account));
    assert!(publish_direct_launch_discovery(home, &account).unwrap());
    assert_eq!(visible_catalog_models(home), ["refreshed-vendor-model"]);
}

#[tokio::test]
async fn gateway_discovery_never_promotes_instance_models_to_account_models() {
    use crate::modules::{codex_local_access as gateway, codex_provider_discovered_models as discovery};
    let (mut account, _) = fixture_account(false);
    account.api_instance_access_mode = Some("gateway".into());
    account.api_wire_api = Some("responses".into());
    assert!(gateway::account_requires_provider_gateway(&account));
    assert!(!gateway::account_has_provider_gateway_models(&account));
    let default = tempfile::tempdir().unwrap();
    let extra = tempfile::tempdir().unwrap();
    save_instance_models(default.path());
    for refreshed in [false, true] {
        let launch = discovery::fixture_launch_models(&account, refreshed);
        let mut managed = account.clone();
        assert!(!launch.apply_for_launch(default.path(), &mut managed).await.unwrap());
        assert!(managed.api_model_catalog.is_empty());
        assert!(!gateway::account_has_provider_gateway_models(&managed));
        assert_instance_models(default.path());

        // This same account can still use discovery in an instance without a saved list.
        let mut other = account.clone();
        assert!(launch.apply_for_launch(extra.path(), &mut other).await.unwrap());
        assert!(gateway::account_has_provider_gateway_models(&other));
        assert_eq!(other.api_model_catalog[0], if refreshed {
            "refreshed-vendor-model"
        } else {
            "cached-vendor-model"
        });
    }
}

#[test]
fn provider_catalog_rebuild_keeps_provider_order_limits_and_reasoning() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    save_instance_models(home);
    let common = INSTANCE_MODELS[1];
    let mut saved = read_experimental_model_catalog_config(home).unwrap();
    saved.models[1].context_window = Some(123456);
    saved.models[1].auto_compact_token_limit = Some(111111);
    saved.models[1].reasoning_efforts = Some(vec!["high".into()]);
    saved.models[1].default_reasoning_effort = Some("high".into());
    fs::write(experimental_model_config_path(home), serde_json::to_vec(&saved).unwrap()).unwrap();

    let (mut account, provider) = fixture_account(false);
    account.api_instance_access_mode = Some("direct".into());
    account.api_model_catalog = vec!["vendor-model".into(), common.into()];
    account.api_sync_model_catalog_to_codex = true;
    account.api_model_context_windows.insert(common.into(), 64000);

    // Use the same provider on a clean profile as the oracle. The vendor's
    // template may legitimately have its own low or high default.
    let clean = tempfile::tempdir().unwrap();
    write_api_key_runtime_provider_to_config_toml(clean.path(), &account, &provider, false, true)
        .unwrap();
    project_catalog_account(clean.path(), &account);
    let baseline: serde_json::Value = serde_json::from_slice(
        &fs::read(experimental_model_catalog_path(clean.path())).unwrap(),
    ).unwrap();
    assert_ne!(baseline["models"][1]["supported_reasoning_levels"].as_array().unwrap().len(), 1);

    write_api_key_runtime_provider_to_config_toml(home, &account, &provider, false, true).unwrap();
    project_catalog_account(home, &account);
    let path = experimental_model_catalog_path(home);
    let read = || serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap();
    let before = read();
    assert_eq!(visible_catalog_models(home), ["vendor-model", common]);
    let shared = &before["models"][1];
    assert_eq!(shared["context_window"], 64000);
    assert_eq!(shared["default_reasoning_level"], baseline["models"][1]["default_reasoning_level"]);
    assert_eq!(shared["supported_reasoning_levels"], baseline["models"][1]["supported_reasoning_levels"]);
    assert_eq!(before["models"], baseline["models"]);
    crate::modules::codex_managed_model_catalog_version::remove_managed_catalog_meta(&path);
    assert!(rebuild_stale_managed_model_catalog(home).unwrap());
    assert_eq!(read()["models"], before["models"]);
    assert!(!rebuild_stale_managed_model_catalog(home).unwrap());
}
