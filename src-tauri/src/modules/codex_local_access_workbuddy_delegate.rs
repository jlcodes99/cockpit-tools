// Explicit WorkBuddy Native DelegateTool configuration and isolated Codex profiles.
// Included in codex_local_access's parent scope; never selects a fallback source.
use crate::models::codex_local_access::CodexLocalAccessWorkbuddyDelegate;

const WORKBUDDY_DELEGATE_PROFILE_OWNER: &str = "cockpit-workbuddy-native-delegate-v1";
const WORKBUDDY_DELEGATE_PROVIDER_ID: &str = "cockpit_workbuddy_native_delegate";
const WORKBUDDY_DELEGATE_PROFILE_MARKER: &str = "cockpit-workbuddy-profile.json";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexWorkbuddyDelegateModel {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexWorkbuddyDelegateCatalog {
    pub models: Vec<CodexWorkbuddyDelegateModel>,
    pub current_model_id: String,
    pub reasoning_efforts: Vec<String>,
    pub current_reasoning_effort: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexWorkbuddyDelegateProfile {
    pub id: String,
    pub api_key_id: String,
    pub workbuddy_account_id: String,
    pub profile_dir: String,
    pub public_model: String,
    pub model_id: String,
    pub reasoning_effort: String,
    pub launch_command: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkbuddyDelegateProfileBackup {
    owner: String,
    profile: CodexWorkbuddyDelegateProfile,
    configuration: CodexLocalAccessWorkbuddyDelegate,
    local_key_sha256: String,
    // The profile is created in a new directory: restore means removing only
    // these unchanged owned files, never overwriting another user's profile.
    config_sha256: String,
    auth_sha256: String,
    config_was_absent: bool,
    auth_was_absent: bool,
}

fn workbuddy_delegate_validate_config(
    config: &CodexLocalAccessWorkbuddyDelegate,
) -> Result<(), String> {
    let valid_id = |value: &str| {
        !value.is_empty()
            && value.len() <= 160
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._/:".contains(&b))
    };
    let automatic_alias = |value: &str| {
        ["auto", "default", "enabled"]
            .iter()
            .any(|alias| value.eq_ignore_ascii_case(alias))
    };
    if config.provider_account_id.trim().is_empty()
        || automatic_alias(&config.model_id)
        || automatic_alias(&config.reasoning_effort)
        || !valid_id(&config.model_id)
        || config.public_model != format!("workbuddy/{}", config.model_id)
        || !valid_id(&config.reasoning_effort)
    {
        return Err("WORKBUDDY_DELEGATE_INVALID_CONFIGURATION".into());
    }
    Ok(())
}

fn workbuddy_delegate_validate_key_scope(
    collection: &CodexLocalAccessCollection,
    key: &CodexLocalAccessApiKey,
    config: &CodexLocalAccessWorkbuddyDelegate,
    model: &str,
) -> Result<(), native_contract::ServiceError> {
    workbuddy_delegate_validate_config(config).map_err(|_| {
        native_error(
            409,
            "workbuddy_delegate_configuration_invalid",
            "WorkBuddy bridge configuration is invalid",
        )
    })?;
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return Err(native_error(
            409,
            "workbuddy_delegate_native_required",
            "WorkBuddy tool bridging requires the Native API service",
        ));
    }
    if key.inherit_account_pool != Some(false)
        || key.account_pool_id.is_some()
        || key.account_ids != [config.provider_account_id.clone()]
        || key.provider_gateway.is_some()
        || key.model_routing.is_some()
        || key.model_prefix.is_some()
        || key.allowed_models != [config.public_model.clone()]
        || key.preferred_account_id.is_some()
        || !key.priority_account_ids.is_empty()
    {
        return Err(native_error(
            409,
            "workbuddy_delegate_scope_invalid",
            "WorkBuddy bridge must use its dedicated fixed-source API key",
        ));
    }
    if model != config.public_model || native_model_for_key(collection, Some(key), model)? != model
    {
        return Err(native_error(
            403,
            "model_not_allowed",
            "Only the exact configured WorkBuddy model is allowed",
        ));
    }
    if service_account_paused(collection, &config.provider_account_id) {
        return Err(native_error(
            403,
            "workbuddy_delegate_source_paused",
            "The configured WorkBuddy source is paused",
        ));
    }
    Ok(())
}

fn workbuddy_delegate_validate_source(
    source: &crate::models::workbuddy::WorkbuddyAccount,
) -> Result<(), String> {
    if source
        .enterprise_id
        .as_deref()
        .is_some_and(|id| !id.trim().is_empty())
    {
        // The installed CLI bootstrap currently accepts only a personal token;
        // without a proven tenant pin, silently selecting its default is unsafe.
        return Err("WORKBUDDY_DELEGATE_ENTERPRISE_UNSUPPORTED".into());
    }
    if source.access_token.trim().is_empty()
        || source.expires_at.is_some_and(|expiry| expiry <= now_ms())
        || source
            .status
            .as_deref()
            .is_some_and(|status| !matches!(status, "normal" | "active" | "ok"))
    {
        return Err("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".into());
    }
    Ok(())
}

fn workbuddy_delegate_source_generation(
    reference: &str,
    source: &crate::models::workbuddy::WorkbuddyAccount,
) -> String {
    // Credential changes invalidate the actor, without storing or exposing the
    // credential itself in a Route, public identifier, profile, or log.
    let credential_hash = format!("{:x}", Sha256::digest(source.access_token.as_bytes()));
    let identity = json!([
        reference,
        source.id,
        source.uid,
        source.enterprise_id,
        source.domain,
        credential_hash
    ]);
    format!("{:x}", Sha256::digest(identity.to_string().as_bytes()))
}

fn workbuddy_delegate_domestic(
    _source: &crate::models::workbuddy::WorkbuddyAccount,
) -> Result<bool, String> {
    // WorkBuddy is the domestic platform; WorkBuddy AI has a separate account
    // module. source.domain is an X-Domain tenant routing value, NOT a region.
    Ok(true)
}

async fn native_workbuddy_delegate_selection(
    host: &NativeHostBridge,
    caller: &native_contract::Caller,
    public_model: &str,
) -> Result<Option<native_contract::WorkbuddyDelegateSelection>, native_contract::ServiceError> {
    let collection = host.collection().await?;
    let Some(key) = native_caller_key(&collection, caller)? else {
        return Ok(None);
    };
    let Some(config) = key.workbuddy_delegate.as_ref() else {
        return Ok(None);
    };
    workbuddy_delegate_validate_key_scope(&collection, key, config, public_model)?;
    let config = config.clone();
    let paused = collection.paused_account_ids.clone();
    let (account, source) = tokio::task::spawn_blocking(move || {
        let loaded_account = codex_account::load_account(&config.provider_account_id);
        let account = loaded_account
            .ok_or_else(|| "WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".to_string())?;
        if account.id != config.provider_account_id {
            return Err("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".into());
        }
        native_workbuddy::validate_reference(&account)?;
        let reference = account.api_credential_ref.as_deref().ok_or("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")?;
        if paused.iter().any(|id| id == reference) || account.requires_reauth {
            return Err("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".into());
        }
        let loaded_source = codex_account::workbuddy_upstream_account(&account);
        let source = loaded_source
            .ok_or_else(|| "WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".to_string())?;
        if source.id != reference {
            return Err("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE".into());
        }
        workbuddy_delegate_validate_source(&source)?;
        Ok::<_, String>((account, source))
    }).await.map_err(|_| native_error(503, "workbuddy_delegate_unavailable", "Unable to read the configured WorkBuddy source"))?
      .map_err(|_| native_error(403, "workbuddy_delegate_source_unavailable", "The configured WorkBuddy source is unavailable; restore it or start a new conversation"))?;
    let config = key.workbuddy_delegate.as_ref().unwrap();
    let mut route = native_workbuddy::route(
        &account,
        codex_account::WORKBUDDY_ACP_BASE_URL,
        config.model_id.clone(),
        None,
    )?;
    route.base_url = "workbuddy-delegate://native".into();
    let domestic = workbuddy_delegate_domestic(&source).map_err(|_| {
        native_error(
            409,
            "workbuddy_delegate_region_unsupported",
            "This WorkBuddy source region is unsupported",
        )
    })?;
    let reference = account.api_credential_ref.as_deref().unwrap_or_default();
    Ok(Some(native_contract::WorkbuddyDelegateSelection {
        route,
        source_generation: workbuddy_delegate_source_generation(reference, &source),
        access_token: source.access_token,
        domestic,
        effort: config.reasoning_effort.clone(),
    }))
}

fn workbuddy_delegate_catalog(config: &CodexLocalAccessWorkbuddyDelegate) -> Value {
    json!({"object":"list", "data":[{
        "id":config.public_model, "object":"model", "created":0, "owned_by":"workbuddy",
        "display_name":format!("WorkBuddy / {}", config.model_id),
        "capabilities":["completion","tools","thinking"],
        "supported_endpoints":["responses"], "supports_websockets":false,
        "supports_images":false, "supports_hosted_tools":false,
        "model_info":{"upstream_id":config.model_id, "input_modalities":["text"],
            "supported_reasoning_efforts":[config.reasoning_effort], "default_reasoning_effort":config.reasoning_effort}
    }]})
}

fn workbuddy_delegate_parse_catalog(raw: &Value) -> Result<CodexWorkbuddyDelegateCatalog, String> {
    let current = raw
        .pointer("/models/currentModelId")
        .and_then(Value::as_str)
        .ok_or("WORKBUDDY_DELEGATE_CATALOG_INVALID")?;
    let available = raw
        .pointer("/models/availableModels")
        .and_then(Value::as_array)
        .ok_or("WORKBUDDY_DELEGATE_CATALOG_INVALID")?;
    let mut models = Vec::new();
    for model in available {
        let Some(id) = model.get("modelId").and_then(Value::as_str) else {
            continue;
        };
        if !models
            .iter()
            .any(|item: &CodexWorkbuddyDelegateModel| item.id == id)
        {
            models.push(CodexWorkbuddyDelegateModel {
                id: id.into(),
                name: model
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .into(),
            });
        }
    }
    if models.is_empty() || !models.iter().any(|model| model.id == current) {
        return Err("WORKBUDDY_DELEGATE_CATALOG_INVALID".into());
    }
    let options = raw
        .get("configOptions")
        .and_then(Value::as_array)
        .ok_or("WORKBUDDY_DELEGATE_EFFORT_UNAVAILABLE")?;
    let effort_options: Vec<_> = options
        .iter()
        .filter(|option| {
            let id = option["id"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let category = option["category"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase();
            matches!(
                category.as_str(),
                "thought_level" | "thinking" | "reasoning" | "effort"
            ) || matches!(
                id.as_str(),
                "thinking" | "thought_level" | "reasoning_effort" | "effort" | "thinkinglevel"
            )
        })
        .collect();
    if effort_options.len() != 1 {
        return Err("WORKBUDDY_DELEGATE_EFFORT_UNAVAILABLE".into());
    }
    let option = effort_options[0];
    let mut efforts = Vec::new();
    fn collect_options(value: &Value, into: &mut Vec<String>) {
        if let Some(items) = value.as_array() {
            for item in items {
                if let Some(value) = item.get("value").and_then(Value::as_str) {
                    if !into.iter().any(|existing| existing == value) {
                        into.push(value.into());
                    }
                } else if let Some(nested) = item.get("options") {
                    collect_options(nested, into);
                }
            }
        }
    }
    collect_options(&option["options"], &mut efforts);
    let selected_model = available
        .iter()
        .find(|model| model["modelId"].as_str() == Some(current))
        .ok_or("WORKBUDDY_DELEGATE_CATALOG_INVALID")?;
    let supported: Vec<&str> = selected_model
        .pointer("/_meta/effortOptions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().or_else(|| item["value"].as_str()))
                .collect()
        })
        .unwrap_or_default();
    // Global CLI config options include aliases such as "enabled" which do not
    // pin an exact effort. Only the selected model's explicit values are valid.
    efforts.retain(|value| {
        supported.contains(&value.as_str())
            && !matches!(value.as_str(), "enabled" | "default" | "auto")
    });
    let current_effort = option
        .get("currentValue")
        .and_then(Value::as_str)
        .filter(|value| efforts.iter().any(|effort| effort == value))
        .map(str::to_owned);
    Ok(CodexWorkbuddyDelegateCatalog {
        models,
        current_model_id: current.into(),
        reasoning_efforts: efforts,
        current_reasoning_effort: current_effort,
    })
}

pub async fn get_workbuddy_delegate_catalog(
    workbuddy_account_id: String,
    model_id: Option<String>,
) -> Result<CodexWorkbuddyDelegateCatalog, String> {
    let source = tokio::task::spawn_blocking(move || {
        use crate::modules::workbuddy_account;

        let source = workbuddy_account::load_account(&workbuddy_account_id)
            .ok_or("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")?;
        workbuddy_delegate_validate_source(&source)?;
        workbuddy_delegate_domestic(&source)?;
        workbuddy_account::prepare_local_auth_key()
            .map_err(|error| format!("WORKBUDDY_DELEGATE_KEY_ERROR: {error}"))?;
        Ok::<_, String>(source)
    })
    .await
    .map_err(|_| "WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")??;
    let raw = match model_id.filter(|model| !model.trim().is_empty()) {
        Some(model) => native_api::workbuddy_delegate_catalog_for_model(source, model).await,
        None => native_api::workbuddy_delegate_catalog_for_source(source).await,
    }
    .map_err(|_| "WORKBUDDY_DELEGATE_CATALOG_UNAVAILABLE".to_string())?;
    workbuddy_delegate_parse_catalog(&raw)
}

fn workbuddy_delegate_profile_root() -> Result<PathBuf, String> {
    Ok(local_access_sidecar_dir()?.join("workbuddy-delegate-profiles"))
}

fn workbuddy_delegate_profile_id_valid(id: &str) -> bool {
    id.strip_prefix("wb-native-")
        .is_some_and(|suffix| suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn workbuddy_delegate_hash(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn workbuddy_delegate_launch_command(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        format!("$env:CODEX_HOME = '{}'; codex", raw.replace('\'', "''"))
    }
    #[cfg(not(windows))]
    {
        format!("CODEX_HOME='{}' codex", raw.replace('\'', "'\"'\"'"))
    }
}

fn workbuddy_delegate_profile_contents(
    config: &CodexLocalAccessWorkbuddyDelegate,
    local_key: &str,
    port: u16,
) -> Result<(String, String), String> {
    workbuddy_delegate_validate_config(config)?;
    if local_key.trim().is_empty() || port == 0 {
        return Err("WORKBUDDY_DELEGATE_PROFILE_INVALID".into());
    }
    let mut doc = toml_edit::Document::new();
    doc["model_provider"] = toml_edit::value(WORKBUDDY_DELEGATE_PROVIDER_ID);
    doc["model"] = toml_edit::value(config.public_model.as_str());
    doc["model_reasoning_effort"] = toml_edit::value(config.reasoning_effort.as_str());
    doc["cli_auth_credentials_store"] = toml_edit::value("file");
    // Codex defaults to a hosted web_search declaration. This provider cannot
    // execute hosted tools; declare that production capability boundary in its
    // isolated profile rather than stripping tools from a client request.
    doc["web_search"] = toml_edit::value("disabled");
    doc["model_providers"] = toml_edit::table();
    let provider = &mut doc["model_providers"][WORKBUDDY_DELEGATE_PROVIDER_ID];
    *provider = toml_edit::table();
    provider["name"] = toml_edit::value("WorkBuddy Native Tool Bridge");
    provider["base_url"] = toml_edit::value(format!("http://127.0.0.1:{port}/v1"));
    provider["wire_api"] = toml_edit::value("responses");
    provider["requires_openai_auth"] = toml_edit::value(false);
    provider["experimental_bearer_token"] = toml_edit::value(local_key);
    provider["supports_websockets"] = toml_edit::value(false);
    for key in LOCAL_ACCESS_CLIENT_RETRY_KEYS {
        provider[key] = toml_edit::value(managed_local_access_client_retry_value(key, false));
    }
    let auth = serde_json::to_string_pretty(&json!({"OPENAI_API_KEY":local_key}))
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_INVALID")?;
    Ok((doc.to_string(), auth))
}

fn workbuddy_delegate_write_profile(
    root: &Path,
    key: &CodexLocalAccessApiKey,
    workbuddy_account_id: &str,
    port: u16,
) -> Result<CodexWorkbuddyDelegateProfile, String> {
    let config = key
        .workbuddy_delegate
        .as_ref()
        .ok_or("WORKBUDDY_DELEGATE_PROFILE_INVALID")?;
    fs::create_dir_all(root).map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    if fs::symlink_metadata(root)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?
        .file_type()
        .is_symlink()
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_UNSAFE".into());
    }
    let id = format!("wb-native-{}", uuid::Uuid::new_v4().simple());
    let dir = root.join(&id);
    fs::create_dir(&dir).map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
            .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    }
    let (config_content, auth_content) =
        workbuddy_delegate_profile_contents(config, &key.key, port)?;
    let profile = CodexWorkbuddyDelegateProfile {
        id,
        api_key_id: key.id.clone(),
        workbuddy_account_id: workbuddy_account_id.into(),
        profile_dir: dir.to_string_lossy().into(),
        public_model: config.public_model.clone(),
        model_id: config.model_id.clone(),
        reasoning_effort: config.reasoning_effort.clone(),
        launch_command: workbuddy_delegate_launch_command(&dir),
    };
    let backup = WorkbuddyDelegateProfileBackup {
        owner: WORKBUDDY_DELEGATE_PROFILE_OWNER.into(),
        profile: profile.clone(),
        configuration: config.clone(),
        local_key_sha256: workbuddy_delegate_hash(&key.key),
        config_sha256: workbuddy_delegate_hash(&config_content),
        auth_sha256: workbuddy_delegate_hash(&auth_content),
        config_was_absent: true,
        auth_was_absent: true,
    };
    write_secret_string_atomic(&dir.join("config.toml"), &config_content)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    write_secret_string_atomic(&dir.join("auth.json"), &auth_content)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    write_secret_string_atomic(
        &dir.join(WORKBUDDY_DELEGATE_PROFILE_MARKER),
        &serde_json::to_string_pretty(&backup)
            .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?,
    )
    .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_WRITE_FAILED")?;
    Ok(profile)
}

fn workbuddy_delegate_read_backup(
    root: &Path,
    id: &str,
) -> Result<(PathBuf, WorkbuddyDelegateProfileBackup), String> {
    if !workbuddy_delegate_profile_id_valid(id) {
        return Err("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED".into());
    }
    let dir = root.join(id);
    if fs::symlink_metadata(root)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?
        .file_type()
        .is_symlink()
        || fs::symlink_metadata(&dir)
            .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?
            .file_type()
            .is_symlink()
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED".into());
    }
    let marker = dir.join(WORKBUDDY_DELEGATE_PROFILE_MARKER);
    if fs::symlink_metadata(&marker)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?
        .file_type()
        .is_symlink()
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED".into());
    }
    let mut backup: WorkbuddyDelegateProfileBackup = serde_json::from_str(
        &fs::read_to_string(marker).map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?,
    )
    .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?;
    if backup.owner != WORKBUDDY_DELEGATE_PROFILE_OWNER
        || backup.profile.id != id
        || Path::new(&backup.profile.profile_dir) != dir
        || !backup.config_was_absent
        || !backup.auth_was_absent
        || backup.profile.public_model != backup.configuration.public_model
        || backup.profile.model_id != backup.configuration.model_id
        || backup.profile.reasoning_effort != backup.configuration.reasoning_effort
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED".into());
    }
    workbuddy_delegate_validate_config(&backup.configuration)?;
    // Never execute or display a command taken verbatim from a mutable marker.
    backup.profile.launch_command = workbuddy_delegate_launch_command(&dir);
    Ok((dir, backup))
}

fn workbuddy_delegate_check_profile_unchanged(
    dir: &Path,
    backup: &WorkbuddyDelegateProfileBackup,
) -> Result<(), String> {
    for (name, expected) in [
        ("config.toml", &backup.config_sha256),
        ("auth.json", &backup.auth_sha256),
    ] {
        let path = dir.join(name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err("WORKBUDDY_DELEGATE_PROFILE_CHANGED".into()),
        };
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || workbuddy_delegate_hash(
                &fs::read_to_string(path).map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_CHANGED")?,
            ) != *expected
        {
            return Err("WORKBUDDY_DELEGATE_PROFILE_CHANGED".into());
        }
    }
    Ok(())
}

fn workbuddy_delegate_restore_owned_files(
    root: &Path,
    id: &str,
    expected: &WorkbuddyDelegateProfileBackup,
) -> Result<(), String> {
    // Recheck ownership after any awaited collection transaction. A moved,
    // replaced, modified or symlinked profile is not an authorized target.
    let (dir, backup) = workbuddy_delegate_read_backup(root, id)?;
    if backup.profile.api_key_id != expected.profile.api_key_id
        || backup.configuration != expected.configuration
        || backup.local_key_sha256 != expected.local_key_sha256
        || backup.config_sha256 != expected.config_sha256
        || backup.auth_sha256 != expected.auth_sha256
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_CHANGED".into());
    }
    workbuddy_delegate_check_profile_unchanged(&dir, &backup)?;
    // Never remove the directory: Codex may have added user sessions/state.
    for name in [
        "config.toml",
        "auth.json",
        WORKBUDDY_DELEGATE_PROFILE_MARKER,
    ] {
        match fs::remove_file(dir.join(name)) {
            Ok(()) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err("WORKBUDDY_DELEGATE_PROFILE_RESTORE_FAILED".into()),
        }
    }
    Ok(())
}

pub async fn create_workbuddy_delegate_profile(
    workbuddy_account_id: String,
    model_id: String,
    reasoning_effort: String,
) -> Result<CodexWorkbuddyDelegateProfile, String> {
    ensure_runtime_loaded_without_start().await?;
    // Fail before launching a metadata CLI when the selected service mode cannot work.
    {
        let runtime = gateway_runtime().lock().await;
        let collection = runtime
            .collection
            .as_ref()
            .ok_or("WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED")?;
        if !collection.enabled || collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
            return Err("WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED".into());
        }
    }
    let catalog =
        get_workbuddy_delegate_catalog(workbuddy_account_id.clone(), Some(model_id.clone()))
            .await?;
    if catalog.current_model_id != model_id
        || !catalog.reasoning_efforts.contains(&reasoning_effort)
    {
        return Err("WORKBUDDY_DELEGATE_MODEL_OR_EFFORT_UNAVAILABLE".into());
    }
    let source_id = workbuddy_account_id.clone();
    let account = tokio::task::spawn_blocking(move || {
        codex_account::upsert_workbuddy_provider_account(&source_id, None)
    })
    .await
    .map_err(|_| "WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")?
    .map_err(|_| "WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")?;
    let config = CodexLocalAccessWorkbuddyDelegate {
        provider_account_id: account.id.clone(),
        public_model: format!("workbuddy/{model_id}"),
        model_id,
        reasoning_effort,
    };
    workbuddy_delegate_validate_config(&config)?;
    let mut key =
        build_local_access_api_key(Some(&format!("WorkBuddy Native: {}", config.model_id)));
    key.inherit_account_pool = Some(false);
    key.account_pool_id = None;
    key.account_ids = vec![account.id];
    key.allowed_models = vec![config.public_model.clone()];
    key.workbuddy_delegate = Some(config);
    let root = workbuddy_delegate_profile_root()?;
    let profile = {
        // Read the latest collection only while holding the runtime lock; never
        // publish a pre-catalog snapshot over intervening key/settings changes.
        let mut runtime = gateway_runtime().lock().await;
        let mut collection = runtime
            .collection
            .clone()
            .ok_or("WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED")?;
        if !collection.enabled || collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
            return Err("WORKBUDDY_DELEGATE_NATIVE_SERVICE_REQUIRED".into());
        }
        workbuddy_delegate_validate_key_scope(
            &collection,
            &key,
            key.workbuddy_delegate.as_ref().unwrap(),
            &key.workbuddy_delegate.as_ref().unwrap().public_model,
        )
        .map_err(|_| "WORKBUDDY_DELEGATE_SCOPE_UNAVAILABLE")?;
        let profile =
            workbuddy_delegate_write_profile(&root, &key, &workbuddy_account_id, collection.port)?;
        normalize_collection_api_keys(&mut collection);
        collection.api_keys.push(key);
        collection.updated_at = now_ms();
        if save_collection_to_disk(&collection).is_err() {
            if let Ok((_, backup)) = workbuddy_delegate_read_backup(&root, &profile.id) {
                let _ = workbuddy_delegate_restore_owned_files(&root, &profile.id, &backup);
            }
            return Err("WORKBUDDY_DELEGATE_CONFIGURATION_WRITE_FAILED".into());
        }
        sync_runtime_collection(&mut runtime, collection);
        profile
    };
    ensure_gateway_matches_runtime()
        .await
        .map_err(|_| "WORKBUDDY_DELEGATE_SERVICE_START_FAILED")?;
    emit_local_access_state_updated();
    Ok(profile)
}

pub fn list_workbuddy_delegate_profiles() -> Result<Vec<CodexWorkbuddyDelegateProfile>, String> {
    let root = workbuddy_delegate_profile_root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }
    if fs::symlink_metadata(&root)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_READ_FAILED")?
        .file_type()
        .is_symlink()
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_UNSAFE".into());
    }
    let mut profiles = Vec::new();
    for entry in fs::read_dir(&root)
        .map_err(|_| "WORKBUDDY_DELEGATE_PROFILE_READ_FAILED")?
        .flatten()
    {
        let id = entry.file_name().to_string_lossy().into_owned();
        if let Ok((_, backup)) = workbuddy_delegate_read_backup(&root, &id) {
            profiles.push(backup.profile);
        }
    }
    Ok(profiles)
}

fn workbuddy_delegate_revoke_owned_key(
    collection: &mut CodexLocalAccessCollection,
    backup: &WorkbuddyDelegateProfileBackup,
) -> Result<bool, String> {
    let Some(key) = collection
        .api_keys
        .iter_mut()
        .find(|key| key.id == backup.profile.api_key_id)
    else {
        // Already deleted is already revoked; it does not authorize modifying
        // any replacement key with a different identity.
        return Ok(false);
    };
    let config = key
        .workbuddy_delegate
        .as_ref()
        .ok_or("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED")?;
    if *config != backup.configuration
        || workbuddy_delegate_hash(&key.key) != backup.local_key_sha256
    {
        return Err("WORKBUDDY_DELEGATE_PROFILE_NOT_OWNED".into());
    }
    if !key.enabled {
        return Ok(false);
    }
    key.enabled = false;
    key.updated_at = now_ms();
    collection.updated_at = now_ms();
    Ok(true)
}

pub async fn restore_workbuddy_delegate_profile(profile_id: String) -> Result<(), String> {
    ensure_runtime_loaded_without_start().await?;
    let root = workbuddy_delegate_profile_root()?;
    let (_, backup) = workbuddy_delegate_read_backup(&root, &profile_id)?;
    {
        let mut runtime = gateway_runtime().lock().await;
        let mut collection = runtime
            .collection
            .clone()
            .ok_or("WORKBUDDY_DELEGATE_CONFIGURATION_UNAVAILABLE")?;
        if workbuddy_delegate_revoke_owned_key(&mut collection, &backup)? {
            // Revoke first. A user's changes to profile files must never prevent
            // withdrawal of a matching owned key's authorization.
            save_collection_to_disk(&collection)
                .map_err(|_| "WORKBUDDY_DELEGATE_CONFIGURATION_WRITE_FAILED")?;
            sync_runtime_collection(&mut runtime, collection);
        }
    }
    emit_local_access_state_updated();
    // Changed files, symlinks or replaced ownership are preserved. The marker
    // remains visible for a later retry, but the matching key is already off.
    workbuddy_delegate_restore_owned_files(&root, &profile_id, &backup)
        .map_err(|_| "WORKBUDDY_DELEGATE_KEY_REVOKED_FILES_PRESERVED".to_string())?;
    Ok(())
}
