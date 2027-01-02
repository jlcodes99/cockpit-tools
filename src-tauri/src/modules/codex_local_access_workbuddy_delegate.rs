// Explicit WorkBuddy Native DelegateTool configuration and isolated Codex profiles.
// Included in codex_local_access's parent scope; never selects a fallback source.
use crate::models::codex_local_access::CodexLocalAccessWorkbuddyDelegate;

const WORKBUDDY_DELEGATE_PROFILE_OWNER: &str = "cockpit-workbuddy-native-delegate-v1";
const WORKBUDDY_DELEGATE_PROFILE_MARKER: &str = "cockpit-workbuddy-profile.json";
pub(crate) fn referenced_workbuddy_sources<'a>(
    ids: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, String> {
    // Maintenance only observes bindings. An unreadable configuration must
    // defer retirement without moving the gateway's configuration file.
    let file = match std::fs::File::open(local_access_file_path()?) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let collection: CodexLocalAccessCollection = serde_json::from_reader(std::io::BufReader::new(file))
        .map_err(|error| error.to_string())?;
    Ok(ids
        .into_iter()
        .filter(|id| {
            let member = format!("{WORKBUDDY_ACP_SOURCE_PREFIX}{id}");
            collection.account_ids.contains(&member)
                || collection
                    .account_pools
                    .iter()
                    .any(|pool| pool.account_ids.contains(&member))
                || collection.api_keys.iter().any(|key| {
                    key.account_ids.contains(&member)
                        || key
                            .workbuddy_delegate
                            .as_ref()
                            .is_some_and(|delegate| delegate.provider_account_id == member)
                })
        })
        .map(str::to_owned)
        .collect())
}

const WORKBUDDY_ACP_SOURCE_PREFIX: &str = "workbuddy-oauth:";

fn workbuddy_cli_login_required() -> native_contract::ServiceError {
    native_error(401, "workbuddy_cli_login_required",
        "Sign in to CodeBuddy CLI before using this account.")
        .with_upstream_not_sent(true)
}

fn workbuddy_cli_member_error() -> native_contract::ServiceError {
    native_error(
        403,
        "workbuddy_cli_member_mismatch",
        "This WorkBuddy member is not bound to the standalone CLI",
    )
}

fn standalone_workbuddy_selection(
    cli: Arc<native_api::workbuddy_cli::Binding>,
    member: &str,
    model: &str,
    effort: String,
    shared_catalog: bool,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    if cli.member_id != member {
        return Err(workbuddy_cli_member_error());
    }
    Ok(native_contract::WorkbuddyDelegateSelection {
        image_generation: false,
        acp_tools: Default::default(),
        source_generation: cli.generation.clone(),
        route: native_workbuddy::delegate_route(member, model)?,
        domestic: true,
        access_token: String::new(),
        standalone_cli: Some(cli),
        effort,
        antigravity_source: None,
        shared_model_catalog: shared_catalog,
    })
}

async fn select_workbuddy_acp_source(
    member: &str,
    model: &str,
    effort: String,
    shared_catalog: bool,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    let cli = native_api::workbuddy_cli::binding_for(member)?
        .ok_or_else(workbuddy_cli_login_required)?;
    standalone_workbuddy_selection(cli, member, model, effort, shared_catalog)
}

async fn probe_workbuddy_acp_models(source_id: &str) -> Result<Vec<AcpPoolModel>, String> {
    let models = discover_acp_desktop_models(AcpLaunchPlatform::Workbuddy, source_id).await?;
    if models.is_empty() {
        return Err("WORKBUDDY_DELEGATE_CATALOG_INVALID".into());
    }
    Ok(models)
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_account_label: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkbuddyDelegateProfileBackup {
    owner: String,
    profile: CodexWorkbuddyDelegateProfile,
    configuration: CodexLocalAccessWorkbuddyDelegate,
    local_key_sha256: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    previous_local_key_hashes: Vec<String>,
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
    let antigravity = config.provider_account_id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX);
    let acp_account = antigravity || config.provider_account_id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX);
    let prefix = if antigravity { ANTIGRAVITY_ACP_PREFIX } else { WORKBUDDY_ACP_PREFIX };
    if config.provider_account_id.trim().is_empty()
        || automatic_alias(&config.model_id)
        || automatic_alias(&config.reasoning_effort)
        || !valid_id(&config.model_id)
        || config.public_model != format!("{prefix}{}", config.model_id)
        || !(valid_id(&config.reasoning_effort) || acp_account && config.reasoning_effort.is_empty())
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
            503,
            "workbuddy_delegate_configuration_invalid",
            "WorkBuddy bridge configuration is invalid",
        )
    })?;
    if collection.gateway_mode != CodexLocalAccessGatewayMode::Native {
        return Err(native_error(
            503,
            "workbuddy_delegate_native_required",
            "WorkBuddy tool bridging requires the Native API service",
        ));
    }
    let prefix = acp_desktop_model_prefix(config);
    let model_in_scope = if let Some(catalog) = &key.acp_desktop_catalog {
        catalog.models.iter().any(|item| model.strip_prefix(prefix) == Some(item.id.as_str()))
    } else {
        model == config.public_model
    };
    let valid_allowlist = if let Some(catalog) = &key.acp_desktop_catalog {
        (config.provider_account_id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
            || config.provider_account_id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX))
            && !catalog.models.is_empty()
            && key.allowed_models.iter().map(|slug| slug.strip_prefix(prefix))
                .eq(catalog.models.iter().map(|item| Some(item.id.as_str())))
    } else {
        key.allowed_models == [config.public_model.clone()]
    };
    if key.inherit_account_pool != Some(false)
        || key.account_pool_id.is_some()
        || key.account_ids != [config.provider_account_id.clone()]
        || key.provider_gateway.is_some()
        || key.model_routing.is_some()
        || key.model_prefix.is_some()
        || !valid_allowlist
        || key.preferred_account_id.is_some()
        || !key.priority_account_ids.is_empty()
    {
        return Err(native_error(
            403,
            "workbuddy_delegate_scope_invalid",
            "WorkBuddy bridge must use its dedicated fixed-source API key",
        ));
    }
    let bare_excluded = key.acp_desktop_catalog.is_some() && model.strip_prefix(prefix).is_some_and(|bare| {
        native_excluded(&collection.excluded_models, bare) || native_excluded(&key.excluded_models, bare)
    });
    if !model_in_scope || bare_excluded || native_model_for_key(collection, Some(key), model)? != model
    {
        return Err(native_error(
            403,
            "model_not_allowed",
            "Select a model from this account's verified ACP catalog",
        ));
    }
    if config.provider_account_id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
        && !native_api::workbuddy_cli::eligible_member(&config.provider_account_id)
    {
        return Err(workbuddy_cli_login_required());
    }
    if !config.provider_account_id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
        && !config.provider_account_id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
        && service_account_paused(collection, &config.provider_account_id) {
        return Err(native_error(
            403,
            "workbuddy_delegate_source_paused",
            "The configured WorkBuddy source is paused",
        ));
    }
    Ok(())
}

async fn native_workbuddy_delegate_selection(
    collection: &CodexLocalAccessCollection,
    key: &CodexLocalAccessApiKey,
    config: &CodexLocalAccessWorkbuddyDelegate,
    public_model: &str,
    requested_effort: Option<&str>,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    workbuddy_delegate_validate_key_scope(collection, key, config, public_model)?;
    let (model_id, effort, capabilities) = if let Some(catalog) = &key.acp_desktop_catalog {
        let model = catalog.models.iter()
            .find(|item| public_model.strip_prefix(acp_desktop_model_prefix(config)) == Some(item.id.as_str()))
            .ok_or_else(|| native_error(403, "model_not_allowed", "Model is unavailable for this ACP account"))?;
        (model.id.as_str(), acp_desktop_select_effort(key, model, requested_effort)?, model.tool_capabilities)
    } else {
        (config.model_id.as_str(), config.reasoning_effort.clone(), Default::default())
    };
    if let Some(source_id) = config.provider_account_id.strip_prefix(ANTIGRAVITY_ACP_SOURCE_PREFIX) {
        let mut selection = select_antigravity_source(source_id, public_model, false).await?;
        selection.acp_tools = capabilities;
        selection.effort = effort;
        return Ok(selection);
    }
    if config.provider_account_id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX) {
        let mut selection = select_workbuddy_acp_source(&config.provider_account_id, model_id, effort, false).await?;
        selection.acp_tools = capabilities;
        return Ok(selection);
    }
    // Previously issued keys name the Codex account rather than the
    // platform member. Resolve that reference once, then use the same actor.
    let legacy_id = config.provider_account_id.clone();
    let reference = tokio::task::spawn_blocking(move || {
        let account = codex_account::load_account(&legacy_id)?;
        let (AcpLaunchPlatform::Workbuddy,source) = codex_account::acp_source(&account)? else {return None;};
        (account.id == legacy_id && !account.requires_reauth).then(||source.to_owned())
    }).await.map_err(|_|native_error(503,"workbuddy_delegate_unavailable","Could not read the linked account"))?
        .ok_or_else(workbuddy_cli_login_required)?;
    if collection.paused_account_ids.contains(&reference){
        return Err(native_error(403,"workbuddy_delegate_source_paused","The configured WorkBuddy source is paused"));
    }
    let mut selection=select_workbuddy_acp_source(&format!("{WORKBUDDY_ACP_SOURCE_PREFIX}{reference}"),model_id,effort,false).await?;
    selection.acp_tools=capabilities;
    // Keep the existing conversation owner for pre-upgrade external clients.
    selection.route.account_id=config.provider_account_id.clone();
    Ok(selection)
}

fn workbuddy_delegate_catalog(config: &CodexLocalAccessWorkbuddyDelegate) -> Value {
    let owner = if config.public_model.starts_with(ANTIGRAVITY_ACP_PREFIX) { "antigravity" } else { "workbuddy" };
    json!({"object":"list", "data":[{
        "id":config.public_model, "object":"model", "created":0, "owned_by":owner,
        "display_name":config.public_model,
        "capabilities":["completion","tools","thinking"],
        "supported_endpoints":["responses"], "supports_websockets":true,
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

async fn load_workbuddy_delegate_catalog(
    workbuddy_account_id: String,
    model_id: Option<String>,
) -> Result<Value, String> {
    let member = format!("{WORKBUDDY_ACP_SOURCE_PREFIX}{workbuddy_account_id}");
    let cli = native_api::workbuddy_cli::catalog_binding(&member)
        .map_err(|e| e.code.to_owned())?
        .ok_or("workbuddy_cli_login_required")?;
    native_api::standalone_workbuddy_catalog(cli, model_id).await
}

fn workbuddy_delegate_profile_root() -> Result<PathBuf, String> {
    Ok(local_access_sidecar_dir()?.join("workbuddy-delegate-profiles"))
}

fn workbuddy_delegate_profile_id_valid(id: &str) -> bool {
    id.strip_prefix("wb-native-")
        .is_some_and(|suffix| suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn workbuddy_delegate_hash(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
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
    let backup: WorkbuddyDelegateProfileBackup = serde_json::from_str(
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
    Ok((dir, backup))
}
