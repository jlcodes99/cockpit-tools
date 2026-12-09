use super::*;

fn api_key_relay_account() -> CodexAccount {
    let mut account = CodexAccount::new(
        "acct-relay".to_string(),
        "relay@example.com".to_string(),
        CodexTokens {
            id_token: String::new(),
            access_token: String::new(),
            refresh_token: None,
        },
    );
    account.auth_mode = CodexAuthMode::Apikey;
    account.openai_api_key = Some("sk-test-relay-key".to_string());
    account.api_base_url = Some("https://relay.example.com/v1".to_string());
    account.api_provider_mode = CodexApiProviderMode::Custom;
    account.api_supports_websockets = false;
    account
}

fn chatgpt_account() -> CodexAccount {
    let mut account = CodexAccount::new(
        "acct-chatgpt".to_string(),
        "chatgpt@example.com".to_string(),
        CodexTokens {
            id_token: String::new(),
            access_token: "access-token".to_string(),
            refresh_token: Some("refresh-token".to_string()),
        },
    );
    account.auth_mode = CodexAuthMode::OAuth;
    account
}

#[test]
fn builtin_openai_relay_keeps_builtin_provider_and_points_base_url_at_relay() {
    let dir = tempfile::tempdir().unwrap();
    let base_dir = dir.path();
    // Existing remote config records the built-in openai provider (old chats).
    fs::write(
        get_config_toml_path(base_dir),
        "model_provider = \"openai\"\n",
    )
    .unwrap();

    let account = api_key_relay_account();
    let applied = apply_builtin_openai_relay_projection(base_dir, &account).unwrap();
    assert!(applied);

    let config = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(
        config.contains("openai_base_url = \"https://relay.example.com/v1\""),
        "config must point openai_base_url at the relay: {config}"
    );
    assert!(
        !config.contains("model_provider"),
        "model_provider must stay unset so Codex uses the built-in openai provider: {config}"
    );
    assert!(
        !config.contains("codex_local_access"),
        "no custom provider reference may remain: {config}"
    );
}

#[test]
fn builtin_openai_relay_replaces_previous_custom_provider_projection() {
    let dir = tempfile::tempdir().unwrap();
    let base_dir = dir.path();
    // A previous sync projected the custom bearer provider.
    fs::write(
        get_config_toml_path(base_dir),
        "model_provider = \"codex_local_access\"\n\
         \n\
         [model_providers.codex_local_access]\n\
         name = \"Relay\"\n\
         base_url = \"https://relay.example.com/v1\"\n\
         wire_api = \"responses\"\n\
         requires_openai_auth = false\n\
         supports_websockets = false\n",
    )
    .unwrap();

    let account = api_key_relay_account();
    let applied = apply_builtin_openai_relay_projection(base_dir, &account).unwrap();
    assert!(applied);

    let config = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(config.contains("openai_base_url = \"https://relay.example.com/v1\""));
    assert!(!config.contains("model_provider = \"codex_local_access\""));
}

#[test]
fn builtin_openai_relay_clears_relay_url_for_chatgpt_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let base_dir = dir.path();
    fs::write(
        get_config_toml_path(base_dir),
        "openai_base_url = \"https://relay.example.com/v1\"\n",
    )
    .unwrap();

    let account = chatgpt_account();
    let applied = apply_builtin_openai_relay_projection(base_dir, &account).unwrap();
    assert!(!applied);

    // Full remote bundle projection for ChatGPT must actually remove the relay URL.
    let bundle = build_projection_bundle_for_remote(
        &account,
        Some("openai_base_url = \"https://relay.example.com/v1\"\n"),
        None,
        true,
    )
    .unwrap();
    let config_file = bundle
        .files
        .iter()
        .find(|file| file.relative_path == CODEX_CONFIG_FILE_NAME)
        .expect("bundle must contain config.toml");
    assert!(
        !config_file.content.contains("openai_base_url"),
        "switching back to ChatGPT must clear openai_base_url: {}",
        config_file.content
    );
    assert!(config_file
        .content
        .contains("cli_auth_credentials_store = \"file\""));
}

#[test]
fn builtin_openai_relay_skips_default_openai_base_url() {
    let dir = tempfile::tempdir().unwrap();
    let base_dir = dir.path();
    fs::write(
        get_config_toml_path(base_dir),
        "model_provider = \"openai\"\n",
    )
    .unwrap();

    let mut account = api_key_relay_account();
    account.api_base_url = Some("https://api.openai.com/v1".to_string());
    account.api_provider_mode = CodexApiProviderMode::OpenaiBuiltin;
    let applied = apply_builtin_openai_relay_projection(base_dir, &account).unwrap();
    assert!(!applied);

    let config = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(!config.contains("openai_base_url"));
}

#[test]
fn builtin_openai_relay_projection_bundle_writes_relay_config() {
    let account = api_key_relay_account();
    let bundle = build_projection_bundle_for_remote(
        &account,
        Some("model_provider = \"openai\"\n"),
        None,
        true,
    )
    .unwrap();

    let config_file = bundle
        .files
        .iter()
        .find(|file| file.relative_path == CODEX_CONFIG_FILE_NAME)
        .expect("bundle must contain config.toml");
    assert!(config_file
        .content
        .contains("openai_base_url = \"https://relay.example.com/v1\""));
    assert!(config_file
        .content
        .contains("cli_auth_credentials_store = \"file\""));
    assert!(!config_file.content.contains("model_provider"));
    assert!(
        !config_file.content.contains("codex_local_access"),
        "must not leave unused codex_local_access provider table: {}",
        config_file.content
    );
    assert!(
        !config_file.content.contains("experimental_bearer_token"),
        "must not leave duplicate bearer token in config.toml: {}",
        config_file.content
    );
    // auth.json still carries the API key for the built-in provider's bearer.
    let auth_file = bundle
        .files
        .iter()
        .find(|file| file.relative_path == "auth.json")
        .expect("bundle must contain auth.json");
    assert!(auth_file.content.contains("sk-test-relay-key"));
}

#[test]
fn builtin_openai_relay_skips_chat_completions_wire_api() {
    let mut account = api_key_relay_account();
    account.api_wire_api = Some("chat_completions".to_string());
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        get_config_toml_path(dir.path()),
        "model_provider = \"openai\"\n",
    )
    .unwrap();

    let applied = apply_builtin_openai_relay_projection(dir.path(), &account).unwrap();
    assert!(
        !applied,
        "built-in openai only supports Responses API; chat_completions must not use relay projection"
    );
}

#[test]
fn remote_projection_forces_file_credentials_store_even_when_remote_uses_auto_or_keyring() {
    let account = chatgpt_account();
    for remote_cfg in [
        None,
        Some("cli_auth_credentials_store = \"auto\"\n"),
        Some("cli_auth_credentials_store = \"keyring\"\n"),
    ] {
        let bundle = build_projection_bundle_for_remote(&account, remote_cfg, None, false)
            .expect("remote bundle must succeed without touching local OS keychain");
        let config_file = bundle
            .files
            .iter()
            .find(|file| file.relative_path == CODEX_CONFIG_FILE_NAME)
            .expect("bundle must contain config.toml");
        assert!(
            config_file
                .content
                .contains("cli_auth_credentials_store = \"file\""),
            "remote config must force file credential store: {}",
            config_file.content
        );
        let auth_file = bundle
            .files
            .iter()
            .find(|file| file.relative_path == "auth.json")
            .expect("bundle must contain auth.json");
        assert!(auth_file.content.contains("access-token"));
    }
}

#[test]
fn local_api_service_to_third_party_key_and_oauth_cleans_loopback_catalog_residue() {
    let dir = tempfile::tempdir().unwrap();
    let base_dir = dir.path();
    fs::write(
        get_config_toml_path(base_dir),
        r#"cli_auth_credentials_store = "file"
preferred_auth_method = "apikey"
forced_login_method = "api"
experimental_realtime_ws_base_url = "http://127.0.0.1:4714/v1"
model_provider = "codex_local_access"

[features]
api_key_model_discovery = true # Cockpit Tools API Service

[model_providers.codex_local_access]
name = "Cockpit Api"
base_url = "http://localhost:4714/v1"
wire_api = "responses"
requires_openai_auth = true
experimental_bearer_token = "agt_codex_local"
supports_websockets = true
supports_standalone_web_search = true
http_headers = { x-cockpit-service-tier = "client" }
model_catalog_url = "http://localhost:4714/v1/models"
"#,
    )
    .unwrap();

    let relay = api_key_relay_account();
    write_account_bundle_to_dir(base_dir, &relay).unwrap();
    let after_relay = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(after_relay.contains("base_url = \"https://relay.example.com/v1\""));
    assert!(!after_relay.contains("model_catalog_url"), "must clear loopback catalog url: {after_relay}");
    assert!(!after_relay.contains("x-cockpit-service-tier"), "must clear tier header: {after_relay}");
    assert!(!after_relay.contains("experimental_realtime_ws_base_url"), "must clear loopback realtime ws: {after_relay}");
    assert!(!after_relay.contains("api_key_model_discovery"), "must clear managed discovery: {after_relay}");
    assert!(!after_relay.contains("preferred_auth_method"), "must clear preferred_auth_method: {after_relay}");

    let oauth = chatgpt_account();
    write_account_bundle_to_dir(base_dir, &oauth).unwrap();
    let after_oauth = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(!after_oauth.contains("codex_local_access"), "must clear managed provider on OAuth switch: {after_oauth}");
    assert!(!after_oauth.contains("model_catalog_url"));
    assert!(!after_oauth.contains("experimental_realtime_ws_base_url"));
}

#[test]
fn builtin_openai_relay_disabled_bundle_keeps_standard_projection() {
    let dir = tempfile::tempdir().unwrap();
    let account = api_key_relay_account();
    let bundle = build_projection_bundle_for_remote(&account, Some(""), None, false).unwrap();

    let config_file = bundle
        .files
        .iter()
        .find(|file| file.relative_path == CODEX_CONFIG_FILE_NAME)
        .expect("bundle must contain config.toml");
    assert!(
        config_file
            .content
            .contains("model_provider = \"codex_local_access\""),
        "standard projection must keep the custom bearer provider: {}",
        config_file.content
    );
    assert!(!config_file.content.contains("openai_base_url"));
}
