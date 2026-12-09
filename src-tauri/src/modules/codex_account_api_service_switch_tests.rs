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
