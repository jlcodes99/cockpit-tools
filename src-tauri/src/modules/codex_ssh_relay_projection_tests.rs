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

    // The standard OAuth projection (write_account_bundle_to_dir) removes the
    // relay URL; the relay projection itself must not touch the config.
    let config = fs::read_to_string(get_config_toml_path(base_dir)).unwrap();
    assert!(config.contains("openai_base_url"));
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
    let dir = tempfile::tempdir().unwrap();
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
    assert!(!config_file.content.contains("model_provider"));
    // auth.json still carries the API key for the built-in provider's bearer.
    let auth_file = bundle
        .files
        .iter()
        .find(|file| file.relative_path == "auth.json")
        .expect("bundle must contain auth.json");
    assert!(auth_file.content.contains("sk-test-relay-key"));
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
