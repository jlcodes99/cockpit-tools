// Codex Local Access：Provider gateway model slots, overrides and sidecar management。
// 通过 include! 保持原 modules::codex_local_access 作用域和私有调用关系。
pub(crate) fn provider_gateway_api_key_id(account_id: &str) -> String {
    format!("provider_gateway_{}", account_id)
}

fn provider_gateway_allows_unlisted_model(
    key: &CodexLocalAccessApiKey,
    gateway: &CodexLocalAccessProviderGateway,
) -> bool {
    key.allowed_models.is_empty()
        && key.inherit_account_pool != Some(true)
        && key.account_pool_id.is_none()
        && matches!(key.account_ids.as_slice(), [id] if key.id == provider_gateway_api_key_id(id))
        && matches!(gateway.wire_api.as_deref(), Some("responses" | "chat_completions"))
        && !gateway.api_key.trim().is_empty()
        && !crate::modules::codex_remote_service::is_known(&gateway.base_url, &gateway.api_key)
}

const MIXED_MODEL_ROUTING_RUNTIME_ID: &str = "mixed_model_routing";

fn mixed_model_routing_api_key_id() -> String {
    native_contract::MIXED_MODEL_ROUTING_CALLER_ID.to_string()
}

fn provider_gateway_runtime_key(profile_dir: &Path, account_id: &str) -> String {
    format!(
        "{}\n{}",
        normalize_profile_dir_key(profile_dir),
        account_id.trim()
    )
}

fn provider_gateway_sidecar_dir(profile_dir: &Path, account_id: &str) -> Result<PathBuf, String> {
    let mut hasher = Sha256::new();
    hasher.update(normalize_profile_dir_key(profile_dir).as_bytes());
    hasher.update([0]);
    hasher.update(account_id.trim().as_bytes());
    let digest = format!("{:x}", hasher.finalize());
    Ok(provider_gateway_sidecars_dir()?.join(digest))
}

fn provider_gateway_state_path(profile_dir: &Path, account_id: &str) -> Result<PathBuf, String> {
    Ok(provider_gateway_sidecar_dir(profile_dir, account_id)?
        .join(CODEX_PROVIDER_GATEWAY_STATE_FILE))
}

fn load_provider_gateway_profile_state(
    profile_dir: &Path,
    account_id: &str,
) -> Result<Option<ProviderGatewayProfileState>, String> {
    let path = provider_gateway_state_path(profile_dir, account_id)?;
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取 Codex provider gateway 状态失败: {}", e))?;
    serde_json::from_str::<ProviderGatewayProfileState>(&content)
        .map(Some)
        .map_err(|e| format!("解析 Codex provider gateway 状态失败: {}", e))
}

fn save_provider_gateway_profile_state(
    profile_dir: &Path,
    account_id: &str,
    state: &ProviderGatewayProfileState,
) -> Result<(), String> {
    let path = provider_gateway_state_path(profile_dir, account_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建 Codex provider gateway 状态目录失败: {}", e))?;
    }
    let content = serde_json::to_string_pretty(state)
        .map_err(|e| format!("序列化 Codex provider gateway 状态失败: {}", e))?;
    write_string_atomic(&path, &content)
        .map_err(|e| format!("写入 Codex provider gateway 状态失败: {}", e))
}

fn provider_gateway_profile_api_key(
    profile_dir: &Path,
    account_id: &str,
) -> Result<String, String> {
    if let Some(state) = load_provider_gateway_profile_state(profile_dir, account_id)? {
        let api_key = state.api_key.trim();
        if !api_key.is_empty() {
            return Ok(api_key.to_string());
        }
    }

    let now = now_ms();
    let state = ProviderGatewayProfileState {
        api_key: generate_local_api_key(),
        port: None,
        created_at: now,
        updated_at: now,
    };
    save_provider_gateway_profile_state(profile_dir, account_id, &state)?;
    Ok(state.api_key)
}

fn provider_gateway_profile_port(profile_dir: &Path, account_id: &str) -> Result<u16, String> {
    if let Some(mut state) = load_provider_gateway_profile_state(profile_dir, account_id)? {
        if let Some(port) = state.port.filter(|port| *port > 0) {
            return Ok(port);
        }
        let port = allocate_random_local_port(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)?;
        state.port = Some(port);
        state.updated_at = now_ms();
        save_provider_gateway_profile_state(profile_dir, account_id, &state)?;
        return Ok(port);
    }

    let now = now_ms();
    let state = ProviderGatewayProfileState {
        api_key: generate_local_api_key(),
        port: Some(allocate_random_local_port(
            CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST,
        )?),
        created_at: now,
        updated_at: now,
    };
    save_provider_gateway_profile_state(profile_dir, account_id, &state)?;
    Ok(state
        .port
        .expect("new provider gateway state must have a port"))
}

// Windows may reserve a previously persisted port after an OS/VM restart.
// WSAEACCES is an unavailable port, not evidence that the port can be reused.
fn provider_gateway_port_probe_allows_reuse(probe: Result<bool, std::io::Error>) -> bool {
    match probe {
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => false,
        other => other.unwrap_or(true),
    }
}

/// 持久端口是否已被本进程之外的进程占用。
///
/// 端口不可绑定、且本进程没有在该端口上托管 sidecar 时，说明它已被其它实例的网关或
/// 外部进程占用；这种端口不能继续复用，否则 sidecar 会 bind 失败，下一次尝试也仍会撞上
/// 同一个端口。
async fn provider_gateway_profile_port_occupied_by_others(
    profile_dir: &Path,
    runtime_id: &str,
) -> bool {
    let Ok(Some(state)) = load_provider_gateway_profile_state(profile_dir, runtime_id) else {
        return false;
    };
    let Some(port) = state.port.filter(|port| *port > 0) else {
        return false;
    };
    if provider_gateway_port_probe_allows_reuse(is_local_access_port_bindable(
        CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST,
        port,
    )) {
        return false;
    }

    // 端口被占用：如果是本进程正在托管的 sidecar（实例仍在运行），保留端口继续复用。
    let runtime_key = provider_gateway_runtime_key(profile_dir, runtime_id);
    if let Some((live_port, _)) = live_provider_gateway_endpoints().await.get(&runtime_key) {
        if *live_port == port {
            return false;
        }
    }
    true
}

/// 启动前放弃已被其它进程占用的持久端口，让网关重新分配一个空闲端口。
///
/// 端口按 profile 持久化是为了让仍然打开的 Codex 实例在宿主重启后继续指向同一个地址，
/// 但端口被他人占用时必须以重新分配为准，不能带着冲突端口去启动 sidecar。
async fn release_occupied_provider_gateway_profile_port(profile_dir: &Path, runtime_id: &str) {
    if !provider_gateway_profile_port_occupied_by_others(profile_dir, runtime_id).await {
        return;
    }
    logger::log_codex_api_warn(&format!(
        "[CodexLocalAccess][provider-gateway] 持久端口不可绑定（被占用或被系统拒绝），放弃该端口并重新分配: profile={}, runtime_id={}",
        profile_dir.display(),
        runtime_id
    ));
    reset_instance_gateway_profile_port(profile_dir, runtime_id);
}

fn persisted_mixed_model_gateway_endpoint(
    profile_dir: &Path,
) -> Result<Option<(GatewayBindEndpoint, String)>, String> {
    let Some(state) =
        load_provider_gateway_profile_state(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)?
    else {
        return Ok(None);
    };
    let Some(port) = state.port.filter(|port| *port > 0) else {
        return Ok(None);
    };
    let api_key = state.api_key.trim();
    if api_key.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        GatewayBindEndpoint {
            bind_host: CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST.to_string(),
            port,
        },
        api_key.to_string(),
    )))
}

async fn persisted_mixed_model_gateway_is_healthy(profile_dir: &Path) -> bool {
    let Ok(Some((endpoint, api_key))) = persisted_mixed_model_gateway_endpoint(profile_dir) else {
        return false;
    };
    probe_sidecar_ready_endpoint(endpoint.port, &api_key, Duration::from_millis(500))
        .await
        .is_ok()
}

#[derive(Debug)]
struct MixedModelProfileFileSnapshot {
    path: PathBuf,
    content: Option<Vec<u8>>,
}

#[derive(Debug)]
struct MixedModelProfileActivationSnapshot {
    files: Vec<MixedModelProfileFileSnapshot>,
    takeover_backup: Option<CodexLocalAccessProfileTakeoverBackup>,
    started_from_mixed_takeover: bool,
}

fn mixed_model_profile_activation_paths(profile_dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for path in [
        profile_config_path(profile_dir),
        profile_auth_path(profile_dir),
        profile_dir.join(CODEX_LOCAL_ACCESS_AUTH_PROJECTION_FILE),
        profile_dir.join(CODEX_LOCAL_ACCESS_MODEL_CATALOG_FILE),
        profile_dir.join(CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE),
        profile_dir.join(CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE),
        profile_dir.join(CODEX_MODEL_CACHE_FILE),
        provider_model_backup_path(profile_dir),
    ] {
        let key = path.to_string_lossy().to_string();
        if seen.insert(key) {
            paths.push(path);
        }
    }
    paths
}

fn capture_mixed_model_profile_activation_snapshot(
    profile_dir: &Path,
    api_key: &str,
) -> Result<MixedModelProfileActivationSnapshot, String> {
    let mut files = Vec::new();
    for path in mixed_model_profile_activation_paths(profile_dir) {
        let content = match fs::read(&path) {
            Ok(content) => Some(content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(format!(
                    "读取混合模型路由启动快照失败({}): {}",
                    path.display(),
                    error
                ));
            }
        };
        files.push(MixedModelProfileFileSnapshot { path, content });
    }

    let profile_key = normalize_profile_dir_key(profile_dir);
    let takeover_backup = load_takeover_backups()?
        .profiles
        .into_iter()
        .find(|backup| backup.profile_dir == profile_key);
    let current_config = read_optional_profile_file(&profile_config_path(profile_dir))?;
    let current_auth = read_optional_profile_file(&profile_auth_path(profile_dir))?;
    let started_from_mixed_takeover = current_config
        .as_deref()
        .is_some_and(|content| is_codex_local_access_config_for_api_key(content, api_key))
        || current_auth
            .as_deref()
            .is_some_and(|content| is_exact_codex_local_access_auth_text(content, api_key));

    Ok(MixedModelProfileActivationSnapshot {
        files,
        takeover_backup,
        started_from_mixed_takeover,
    })
}

fn restore_mixed_model_profile_activation_snapshot(
    profile_dir: &Path,
    snapshot: MixedModelProfileActivationSnapshot,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for file in snapshot.files {
        let result = match file.content {
            Some(content) => {
                let parent_result = file.path.parent().map_or(Ok(()), |parent| {
                    fs::create_dir_all(parent).map_err(|error| {
                        format!("创建启动回滚目录失败({}): {}", parent.display(), error)
                    })
                });
                parent_result.and_then(|()| {
                    crate::modules::atomic_write::write_bytes_atomic(&file.path, &content).map_err(
                        |error| format!("恢复启动快照失败({}): {}", file.path.display(), error),
                    )
                })
            }
            None => match fs::remove_file(&file.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!(
                    "清理启动失败残留失败({}): {}",
                    file.path.display(),
                    error
                )),
            },
        };
        if let Err(error) = result {
            errors.push(error);
        }
    }

    let profile_key = normalize_profile_dir_key(profile_dir);
    match load_takeover_backups().and_then(|mut backups| {
        backups
            .profiles
            .retain(|backup| backup.profile_dir != profile_key);
        if let Some(backup) = snapshot.takeover_backup {
            backups.profiles.push(backup);
        }
        backups.version = CODEX_LOCAL_ACCESS_TAKEOVER_BACKUP_VERSION;
        save_takeover_backups(&backups)
    }) {
        Ok(()) => {}
        Err(error) => errors.push(error),
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn rollback_mixed_model_profile_after_start_failure(
    profile_dir: &Path,
    snapshot: Option<MixedModelProfileActivationSnapshot>,
) -> Result<(), String> {
    if snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.started_from_mixed_takeover)
    {
        restore_mixed_model_gateway_profile(profile_dir)?;
        cleanup_provider_gateway_profile_model_overrides(profile_dir)?;
        return Ok(());
    }
    if let Some(snapshot) = snapshot {
        return restore_mixed_model_profile_activation_snapshot(profile_dir, snapshot);
    }
    if restore_mixed_model_gateway_profile(profile_dir)? {
        cleanup_provider_gateway_profile_model_overrides(profile_dir)?;
    }
    Ok(())
}

fn mixed_model_start_error_with_rollback(profile_dir: &Path, error: String) -> String {
    match rollback_mixed_model_profile_after_start_failure(profile_dir, None) {
        Ok(()) => error,
        Err(rollback_error) => format!("{}; 启动失败回滚也失败: {}", error, rollback_error),
    }
}

pub fn restore_mixed_model_gateway_profile(profile_dir: &Path) -> Result<bool, String> {
    let Some(state) =
        load_provider_gateway_profile_state(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)?
    else {
        return Ok(false);
    };
    let api_key = state.api_key.trim();
    if api_key.is_empty() {
        return Ok(false);
    }

    let config_path = profile_config_path(profile_dir);
    let auth_path = profile_auth_path(profile_dir);
    let current_config = read_optional_profile_file(&config_path)?;
    let current_auth = read_optional_profile_file(&auth_path)?;
    let config_is_mixed = current_config
        .as_deref()
        .is_some_and(|content| is_codex_local_access_config_for_api_key(content, api_key));
    let auth_is_mixed = current_auth
        .as_deref()
        .is_some_and(|content| is_exact_codex_local_access_auth_text(content, api_key));
    if !config_is_mixed && !auth_is_mixed {
        return Ok(false);
    }

    let profile_key = normalize_profile_dir_key(profile_dir);
    let mut backups = load_takeover_backups()?;
    let backup_index = backups
        .profiles
        .iter()
        .position(|backup| backup.profile_dir == profile_key);
    if let Some(index) = backup_index {
        let backup = backups.profiles[index].clone();
        if config_is_mixed {
            let restored = restore_profile_config_toml_from_takeover_backup(
                profile_dir,
                current_config.as_deref(),
                backup.config_toml.as_deref(),
            )?;
            write_optional_profile_file(&config_path, restored.as_deref())?;
        }
        if auth_is_mixed {
            write_optional_profile_file(&auth_path, backup.auth_json.as_deref())?;
        }
        let _ = cleanup_profile_takeover_artifacts(profile_dir)?;
        backups.profiles.remove(index);
        save_takeover_backups(&backups)?;
        return Ok(true);
    }

    cleanup_profile_takeover_without_backup(profile_dir, api_key, false)
}

pub fn profile_uses_mixed_model_gateway(profile_dir: &Path) -> Result<bool, String> {
    let Some(state) =
        load_provider_gateway_profile_state(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)?
    else {
        return Ok(false);
    };
    let api_key = state.api_key.trim();
    if api_key.is_empty() {
        return Ok(false);
    }
    let config = read_optional_profile_file(&profile_config_path(profile_dir))?;
    let auth = read_optional_profile_file(&profile_auth_path(profile_dir))?;
    Ok(config
        .as_deref()
        .is_some_and(|content| is_codex_local_access_config_for_api_key(content, api_key))
        || auth
            .as_deref()
            .is_some_and(|content| is_exact_codex_local_access_auth_text(content, api_key)))
}

fn normalize_provider_gateway_models(models: Vec<&str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    for model in models {
        let model = model.trim();
        if model.is_empty() || !seen.insert(model.to_ascii_lowercase()) {
            continue;
        }
        values.push(model.to_string());
    }
    values
}

fn mixed_route_upstream_models(
    catalog_models: &[String],
    selected_models: Option<&[String]>,
    extra_models: Option<&[String]>,
) -> Vec<String> {
    let selected = selected_models.map(|models| {
        models
            .iter()
            .map(|model| model.trim().to_ascii_lowercase())
            .collect::<HashSet<_>>()
    });
    let mut models = catalog_models
        .iter()
        .filter(|model| {
            selected
                .as_ref()
                .is_none_or(|selected| selected.contains(&model.trim().to_ascii_lowercase()))
        })
        .map(String::as_str)
        .collect::<Vec<_>>();
    models.extend(
        extra_models
            .unwrap_or_default()
            .iter()
            .filter(|model| {
                selected
                    .as_ref()
                    .is_none_or(|selected| selected.contains(&model.trim().to_ascii_lowercase()))
            })
            .map(String::as_str),
    );
    normalize_provider_gateway_models(models)
}

/// 混合模型路由在 Codex 里可见的模型清单：官方订阅模型 + 各已启用路由的「命名空间/上游模型」。
///
/// 该清单只在实例运行时临时写入 profile 的模型目录，与用户是否开启「模型管理」无关，
/// 因此不会持久改变用户的模型目录设置。
fn mixed_model_catalog_definitions(
    routing: &CodexLocalAccessModelRouting,
) -> Vec<(String, String)> {
    let mut definitions: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let official = codex_protocol::build_codex_client_models_response(&supported_codex_model_ids());
    for model in official
        .get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(slug) = model
            .get("slug")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        if model
            .get("visibility")
            .and_then(Value::as_str)
            .is_some_and(|visibility| visibility.eq_ignore_ascii_case("hide"))
        {
            continue;
        }
        let display_name = model
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(slug)
            .to_string();
        if seen.insert(slug.to_ascii_lowercase()) {
            definitions.push((slug.to_string(), display_name));
        }
    }

    // Use the same selected models as the running gateway. A second account
    // discovery here could race a refresh or reintroduce a deselected model.
    for route in &routing.routes {
        let namespace = &route.namespace;
        for upstream in &route.provider_gateway.upstream_models {
            let upstream = upstream.trim();
            if upstream.is_empty() {
                continue;
            }
            let model_id = format!("{}/{}", namespace, upstream);
            if seen.insert(model_id.to_ascii_lowercase()) {
                definitions.push((model_id, format!("{} / {}", namespace, upstream)));
            }
        }
    }

    definitions
}

fn provider_gateway_models_for_account(account: &CodexAccount) -> Vec<String> {
    if let Some(catalog)=remote_catalog_for_account(account) {
        return catalog["models"].as_array().into_iter().flatten().filter_map(|m|m["slug"].as_str().map(str::to_owned)).collect();
    }
    let account_catalog = normalize_provider_gateway_models(
        account
            .api_model_catalog
            .iter()
            .map(String::as_str)
            .collect(),
    );
    if !account_catalog.is_empty() {
        return account_catalog;
    }
    if let Some(remote) = crate::modules::codex_remote_service::for_account(account) {
        return normalize_provider_gateway_models(remote.models.iter()
            .filter(|model| !remote.image_models.contains(model)).map(String::as_str).collect());
    }
    let provider_id = account
        .api_provider_id
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let official_endpoint = account
        .api_base_url
        .as_deref()
        .unwrap_or_default()
        .trim();
    let base_url = official_endpoint.to_ascii_lowercase();
    // 官方 DeepSeek 兜底模型只按地址判定：供应商预设是「身份」，第三方中转地址不算官方。
    if codex_account::is_deepseek_account(account) {
        return normalize_provider_gateway_models(vec!["deepseek-flash", "deepseek-v4-pro"]);
    }
    if provider_id == "moonshot" || base_url.contains("api.moonshot.cn") {
        return normalize_provider_gateway_models(vec!["kimi-k2.6"]);
    }
    if provider_id == "zhipu_glm"
        || provider_id == "zhipu_glm_en"
        || base_url.contains("open.bigmodel.cn")
        || base_url.contains("api.z.ai")
    {
        return normalize_provider_gateway_models(vec!["glm-5.1"]);
    }
    static DEFAULT_MODELS: std::sync::OnceLock<std::collections::HashMap<String, Vec<String>>> =
        std::sync::OnceLock::new();
    DEFAULT_MODELS
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../src/utils/codexProviderDefaultModels.json"))
                .expect("valid provider default model catalogs")
        })
        .get(official_endpoint.trim_end_matches('/'))
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn account_has_provider_gateway_models(account: &CodexAccount) -> bool {
    account_requires_provider_gateway(account)
        && !provider_model_slots_for_account(account, &provider_gateway_models_for_account(account))
            .is_empty()
}

fn provider_gateway_default_model_for_account(account: &CodexAccount) -> String {
    provider_gateway_models_for_account(account)
        .into_iter()
        .next()
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderGatewayModelSlot {
    pub(crate) client_model: String,
    pub(crate) upstream_model: String,
}

fn preferred_provider_gateway_slot<'a>(
    account: &CodexAccount,
    slots: &'a [ProviderGatewayModelSlot],
) -> Option<&'a ProviderGatewayModelSlot> {
    let startup = account
        .api_startup_model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(startup) = startup {
        let startup = if is_official_deepseek_account(account) {
            legacy_deepseek_model_id(startup, slots.iter().map(|slot| slot.upstream_model.as_str()))
                .unwrap_or(startup)
        } else {
            startup
        };
        if let Some(slot) = slots.iter().find(|slot| {
            slot.upstream_model.eq_ignore_ascii_case(startup)
                || slot.client_model.eq_ignore_ascii_case(startup)
        }) {
            return Some(slot);
        }
    }
    slots.first()
}

fn is_provider_model_shell_slug(model: &str) -> bool {
    let model = model.trim();
    if model.is_empty() {
        return false;
    }
    CODEX_PROVIDER_MODEL_SHELL_POOL
        .iter()
        .any(|shell| shell.eq_ignore_ascii_case(model))
        || CODEX_PROVIDER_IDENTITY_ONLY_MODEL_IDS
            .iter()
            .any(|shell| shell.eq_ignore_ascii_case(model))
}

/// 是否属于 Codex/GPT 官方模型壳位（含仅身份保留的 id）。
///
/// 这类名字代表客户端会按内置 GPT 元数据生成请求，不能映射到非 GPT 上游。
pub(crate) fn is_codex_provider_shell_model_id(model: &str) -> bool {
    is_provider_model_shell_slug(model)
}

const LEGACY_DEEPSEEK_MODEL_IDS: &[(&str, &str)] = &[
    ("deepseek-flash", "gpt-5.6-luna"),
    // 旧 Flash 目录也使用过同一个 ID。
    ("deepseek-v4-flash", "gpt-5.6-luna"),
    ("deepseek-v4-pro", "gpt-5.6-sol"),
    ("deepseek-v4-flash-vision-exp", "gpt-5.6-terra"),
];

pub(crate) fn is_legacy_deepseek_model_id(model: &str) -> bool {
    LEGACY_DEEPSEEK_MODEL_IDS
        .iter()
        .any(|(_, legacy)| legacy.eq_ignore_ascii_case(model.trim()))
}

/// Resolve an old ID only within a known DeepSeek catalog.
pub(crate) fn legacy_deepseek_model_id<'a>(
    model: &str,
    available: impl Iterator<Item = &'a str> + Clone,
) -> Option<&'a str> {
    LEGACY_DEEPSEEK_MODEL_IDS.iter().find_map(|(upstream, legacy)| {
        if !legacy.eq_ignore_ascii_case(model.trim()) {
            return None;
        }
        available
            .clone()
            .find(|candidate| candidate.eq_ignore_ascii_case(upstream))
    })
}

pub(crate) fn legacy_deepseek_model_aliases(
    models: &[String],
) -> std::collections::BTreeMap<&'static str, &str> {
    LEGACY_DEEPSEEK_MODEL_IDS
        .iter()
        .filter_map(|(_, legacy)| {
            legacy_deepseek_model_id(legacy, models.iter().map(String::as_str))
                .map(|upstream| (*legacy, upstream))
        })
        .collect()
}

/// Allocate client-visible model shells for upstream provider models.
///
/// 1. DeepSeek models keep their upstream IDs, including in mixed catalogs.
/// 2. Upstream IDs that already match an official shell keep identity.
/// 3. Keep the existing pool positions of other models in mixed catalogs.
/// 4. If the shell pool is exhausted, keep the upstream ID so nothing is dropped.
pub(crate) fn allocate_provider_model_slots(models: &[String]) -> Vec<ProviderGatewayModelSlot> {
    let upstream_models =
        normalize_provider_gateway_models(models.iter().map(String::as_str).collect());
    let mut used_shells = HashSet::new();
    let mut slots = Vec::new();
    let mut deferred = Vec::new();

    for upstream_model in upstream_models {
        if is_provider_model_shell_slug(&upstream_model)
            && used_shells.insert(upstream_model.to_ascii_lowercase())
        {
            slots.push(ProviderGatewayModelSlot {
                client_model: upstream_model.clone(),
                upstream_model,
            });
        } else {
            deferred.push(upstream_model);
        }
    }

    let free_shells: Vec<&str> = CODEX_PROVIDER_MODEL_SHELL_POOL
        .iter()
        .copied()
        .filter(|shell| !used_shells.contains(&shell.to_ascii_lowercase()))
        .collect();
    let mut free_shells = free_shells.into_iter();

    for upstream_model in deferred {
        let shell = free_shells.next();
        let client_model = if codex_protocol::is_deepseek_model(&upstream_model) {
            upstream_model.clone()
        } else {
            shell.unwrap_or(&upstream_model).to_string()
        };
        slots.push(ProviderGatewayModelSlot {
            client_model,
            upstream_model,
        });
    }

    slots
}

fn provider_gateway_model_slots(models: &[String]) -> Vec<ProviderGatewayModelSlot> {
    allocate_provider_model_slots(models)
}

/// 直连上游和 CDP 注入使用真实模型 ID，其余账号按目录映射。
pub(crate) fn provider_model_slots_for_account(
    account: &CodexAccount,
    models: &[String],
) -> Vec<ProviderGatewayModelSlot> {
    if account_requires_responses_compatibility_gateway(account)
        && !account.api_sync_model_catalog_to_codex
        && !crate::modules::codex_remote_service::is_known_account(account)
    {
        return Vec::new();
    }
    if !is_official_deepseek_account(account)
        && !codex_account::account_uses_raw_provider_model_ids(account)
    {
        return allocate_provider_model_slots(models);
    }
    raw_provider_model_slots(models)
}

pub(crate) fn raw_provider_model_slots(models: &[String]) -> Vec<ProviderGatewayModelSlot> {
    normalize_provider_gateway_models(models.iter().map(String::as_str).collect())
        .into_iter()
        .map(|model| ProviderGatewayModelSlot {
            client_model: model.clone(),
            upstream_model: model,
        })
        .collect()
}

pub(crate) fn provider_model_slots_need_upstream_rewrite(
    slots: &[ProviderGatewayModelSlot],
) -> bool {
    slots
        .iter()
        .any(|slot| !slot.client_model.eq_ignore_ascii_case(&slot.upstream_model))
}

pub(crate) fn build_provider_model_catalog_json(
    slots: &[ProviderGatewayModelSlot],
) -> Result<String, String> {
    let mut model_ids = slots
        .iter()
        .map(|slot| slot.client_model.clone())
        .collect::<Vec<_>>();
    if !model_ids
        .iter()
        .any(|model| model.eq_ignore_ascii_case(CODEX_AUTO_REVIEW_MODEL_ID))
    {
        model_ids.push(CODEX_AUTO_REVIEW_MODEL_ID.to_string());
    }

    let mut client_models = codex_protocol::build_codex_client_models_response(&model_ids);
    if let Some(models) = client_models
        .get_mut("models")
        .and_then(Value::as_array_mut)
    {
        for model in models {
            let Some(slug) = model
                .get("slug")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let Some(slot) = slots
                .iter()
                .find(|slot| slot.client_model.eq_ignore_ascii_case(&slug))
            else {
                continue;
            };
            let Some(object) = model.as_object_mut() else {
                continue;
            };
            if !slug.eq_ignore_ascii_case(&slot.upstream_model) {
                codex_protocol::apply_routed_gpt_instructions(object, &slot.upstream_model);
            }
            // The shell identifies the route. Only a known upstream can supply
            // reasoning levels and their matching default for the picker.
            if let Some(template) = codex_protocol::known_codex_model_template(&slot.upstream_model)
            {
                for field in ["supported_reasoning_levels", "default_reasoning_level"] {
                    object.insert(field.to_string(), template[field].clone());
                }
            }
            object.insert(
                "display_name".to_string(),
                Value::String(slot.upstream_model.clone()),
            );
            object.insert(
                "description".to_string(),
                Value::String(slot.upstream_model.clone()),
            );
            // Ensure mapped provider models show up in the official picker.
            if !slug.eq_ignore_ascii_case(CODEX_AUTO_REVIEW_MODEL_ID) {
                object.insert("visibility".to_string(), Value::String("list".to_string()));
            }
        }
    }

    let mut catalog = json!({
        "models": client_models
            .get("models")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    });
    codex_protocol::project_public_responses_catalog(&mut catalog);
    serde_json::to_string_pretty(&catalog).map_err(|e| format!("生成 Codex 模型目录失败: {}", e))
}

/// Provider 网关里第三方未知模型的保守兜底上下文窗口。
///
/// 注意它与 `codex_protocol::DEFAULT_CONTEXT_WINDOW`(272000) 语义不同：272000 是
/// 「官方目录缺失时的 Codex 默认窗口」，而这里承接的是第三方 / 中转模型，取值必须
/// 保守，避免把不属于该模型的 1M 级窗口或官方默认窗口上报给客户端。
const FALLBACK_CATALOG_CONTEXT_WINDOW: i64 = 128_000;

fn lookup_explicit_catalog_context_window(
    slot: &ProviderGatewayModelSlot,
    explicit: &HashMap<String, i64>,
) -> Option<i64> {
    for key in [&slot.upstream_model, &slot.client_model] {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(window) = explicit.get(trimmed).copied().or_else(|| {
            explicit.iter().find_map(|(name, value)| {
                name.trim().eq_ignore_ascii_case(trimmed).then_some(*value)
            })
        }) {
            if window > 0 {
                return Some(window);
            }
        }
    }
    None
}

fn is_official_deepseek_catalog_model(model: &str) -> bool {
    LEGACY_DEEPSEEK_MODEL_IDS
        .iter()
        .any(|(upstream, _)| upstream.eq_ignore_ascii_case(model.trim()))
}

fn should_keep_official_catalog_window(slot: &ProviderGatewayModelSlot) -> bool {
    if is_official_deepseek_catalog_model(&slot.upstream_model)
        || is_official_deepseek_catalog_model(&slot.client_model)
    {
        return true;
    }
    slot.client_model
        .trim()
        .eq_ignore_ascii_case(slot.upstream_model.trim())
        && is_provider_model_shell_slug(&slot.client_model)
}

// Match the full ID in the active catalog, never a guessed template or a suffix.
fn official_catalog_model<'a>(catalog: &'a Value, upstream: &str) -> Option<&'a Value> {
    catalog["models"].as_array()?.iter().find(|entry| {
        entry["slug"]
            .as_str()
            .is_some_and(|id| id.eq_ignore_ascii_case(upstream.trim()))
    })
}

// Shell allocation controls the client ID, not the upstream's context budget.
fn apply_provider_upstream_context(model: &mut Value, upstream: &str) -> bool {
    let catalog = crate::modules::codex_model_catalog::snapshot();
    let Some(template) = official_catalog_model(&catalog, upstream) else {
        return false;
    };
    // An unmapped entry already carries its own metadata, possibly supplied
    // by a remote Cockpit service with a key-specific context limit.
    if model["slug"]
        .as_str()
        .is_some_and(|id| id.eq_ignore_ascii_case(upstream.trim()))
        && model["context_window"].as_i64().is_some_and(|n| n > 0)
    {
        return true;
    }
    let Some(fields) = model.as_object_mut() else {
        return false;
    };
    for field in [
        "context_window",
        "max_context_window",
        "auto_compact_token_limit",
    ] {
        fields.insert(field.into(), template[field].clone());
    }
    if let Some(percent) = template.get("effective_context_window_percent") {
        fields.insert("effective_context_window_percent".into(), percent.clone());
    } else {
        fields.remove("effective_context_window_percent");
    }
    codex_protocol::ensure_model_auto_compact_limit(fields);
    true
}

pub(crate) fn decorate_catalog_context_windows(
    catalog_json: &str,
    slots: &[ProviderGatewayModelSlot],
    explicit: &HashMap<String, i64>,
    default_window: Option<i64>,
    account: Option<&CodexAccount>,
) -> Result<String, String> {
    let mut catalog: Value =
        serde_json::from_str(catalog_json).map_err(|e| format!("解析模型目录失败: {}", e))?;
    let Some(models) = catalog.get_mut("models").and_then(Value::as_array_mut) else {
        return Ok(catalog_json.to_string());
    };
    let default_window = default_window.filter(|value| *value > 0);
    for model in models.iter_mut() {
        let slug = model
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if slug.is_empty() {
            continue;
        }
        let slot = slots
            .iter()
            .find(|slot| slot.client_model.eq_ignore_ascii_case(&slug));
        if let Some(account) = account {
            let upstream = slot.map_or(slug.as_str(), |slot| slot.upstream_model.as_str());
            apply_catalog_audio_input(model, codex_account::provider_audio_input(account, upstream));
        }
        let window = if let Some(slot) = slot {
            lookup_explicit_catalog_context_window(slot, explicit).or_else(|| {
                if should_keep_official_catalog_window(slot) {
                    None
                } else if let Some(window) = default_window {
                    Some(window)
                } else if apply_provider_upstream_context(model, &slot.upstream_model) {
                    None
                } else {
                    Some(FALLBACK_CATALOG_CONTEXT_WINDOW)
                }
            })
        } else {
            explicit
                .get(&slug)
                .copied()
                .or_else(|| {
                    explicit.iter().find_map(|(name, value)| {
                        name.trim().eq_ignore_ascii_case(&slug).then_some(*value)
                    })
                })
                .filter(|value| *value > 0)
        };
        let Some(window) = window else {
            continue;
        };
        if let Some(object) = model.as_object_mut() {
            object.insert("context_window".to_string(), json!(window));
            object.insert("max_context_window".to_string(), json!(window));
            // 统一口径：写窗口时必须同时写压缩阈值，避免目录里出现「有窗口无阈值」。
            object.insert(
                "auto_compact_token_limit".to_string(),
                json!(crate::modules::codex_protocol::derived_auto_compact_token_limit(window)),
            );
        }
    }
    serde_json::to_string_pretty(&catalog).map_err(|e| format!("序列化模型目录失败: {}", e))
}

pub(crate) fn decorate_account_catalog_context_windows(
    catalog_json: &str,
    slots: &[ProviderGatewayModelSlot],
    account: &CodexAccount,
    default_window: Option<i64>,
) -> Result<String, String> {
    decorate_catalog_context_windows(
        catalog_json,
        slots,
        &account.api_model_context_windows,
        default_window,
        Some(account),
    )
}

pub(crate) fn read_toml_model_context_window(doc: &Document) -> Option<i64> {
    doc.get("model_context_window")
        .and_then(|item| item.as_integer())
}

pub(crate) fn read_file_model_context_window(path: &std::path::Path) -> Option<i64> {
    let existing = std::fs::read_to_string(path).ok()?;
    if existing.trim().is_empty() {
        return None;
    }
    let doc =
        crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing).ok()?;
    read_toml_model_context_window(&doc)
}

/// Build a Codex client catalog that keeps official shell slugs for display, but copies
/// upstream official model metadata (tools / shell / apply_patch / instructions).
/// The gateway still rewrites the request `model` field back to `slot.upstream_model`.
pub(crate) fn build_official_template_mapped_catalog_json(
    slots: &[ProviderGatewayModelSlot],
    official_catalog_json: &str,
) -> Result<String, String> {
    if slots.is_empty() {
        return Err("模型目录为空".to_string());
    }
    let official: Value = serde_json::from_str(official_catalog_json)
        .map_err(|error| format!("解析官方模型目录失败: {}", error))?;
    let templates: HashMap<String, Value> = official
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| "官方模型目录缺少 models 数组".to_string())?
        .iter()
        .filter_map(|model| {
            let slug = model.get("slug")?.as_str()?.trim();
            if slug.is_empty() {
                return None;
            }
            Some((slug.to_ascii_lowercase(), model.clone()))
        })
        .collect();

    let mut models = Vec::new();
    let mut missing = Vec::new();
    for slot in slots {
        let key = slot.upstream_model.trim().to_ascii_lowercase();
        if let Some(template) = templates.get(&key).or_else(|| {
            codex_protocol::routed_gpt_id(&key).and_then(|upstream| templates.get(upstream))
        }) {
            let mut entry = template.clone();
            if let Some(object) = entry.as_object_mut() {
                object.insert("slug".to_string(), Value::String(slot.client_model.clone()));
                object.insert("visibility".to_string(), Value::String("list".to_string()));
            }
            models.push(entry);
        } else {
            missing.push(slot.clone());
        }
    }
    if models.is_empty() {
        return Err("官方模型目录未匹配到任何上游模型".to_string());
    }
    if !missing.is_empty() {
        let fallback: Value = serde_json::from_str(&build_provider_model_catalog_json(&missing)?)
            .map_err(|error| format!("解析回退模型目录失败: {}", error))?;
        if let Some(fallback_models) = fallback.get("models").and_then(Value::as_array) {
            for model in fallback_models {
                let slug = model
                    .get("slug")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if slug.eq_ignore_ascii_case(CODEX_AUTO_REVIEW_MODEL_ID) {
                    continue;
                }
                models.push(model.clone());
            }
        }
    }
    if !models.iter().any(|model| {
        model
            .get("slug")
            .and_then(Value::as_str)
            .is_some_and(|slug| slug.eq_ignore_ascii_case(CODEX_AUTO_REVIEW_MODEL_ID))
    }) {
        let review_catalog: Value = serde_json::from_str(&build_provider_model_catalog_json(&[])?)
            .map_err(|error| format!("解析内置自动评审模型失败: {}", error))?;
        if let Some(review_models) = review_catalog.get("models").and_then(Value::as_array) {
            for model in review_models {
                if model
                    .get("slug")
                    .and_then(Value::as_str)
                    .is_some_and(|slug| slug.eq_ignore_ascii_case(CODEX_AUTO_REVIEW_MODEL_ID))
                {
                    models.push(model.clone());
                }
            }
        }
    }

    let mut catalog = json!({ "models": models });
    codex_protocol::project_public_responses_catalog(&mut catalog);
    serde_json::to_string_pretty(&catalog)
        .map_err(|error| format!("生成 Codex 模型目录失败: {}", error))
}

fn apply_provider_gateway_model_slots(
    collection: &mut CodexLocalAccessCollection,
    slots: Vec<ProviderGatewayModelSlot>,
) {
    let client_models: HashSet<String> = slots
        .iter()
        .map(|slot| slot.client_model.to_ascii_lowercase())
        .collect();
    let upstream_models: HashSet<String> = slots
        .iter()
        .map(|slot| slot.upstream_model.to_ascii_lowercase())
        .collect();
    collection.model_aliases.retain(|alias| {
        let requested = alias.alias.to_ascii_lowercase();
        // The provider may accept its original model IDs alongside catalog shells.
        // An inherited alias must not redirect either spelling of a declared model.
        !client_models.contains(&requested)
            && !upstream_models.contains(&requested)
            && !upstream_models.contains(&alias.source_model.to_ascii_lowercase())
    });
    collection
        .model_aliases
        .extend(slots.into_iter().map(|slot| CodexLocalAccessModelAlias {
            source_model: slot.upstream_model,
            alias: slot.client_model,
            fork: false,
        }));
    // 这些别名只用于把对话请求改写到 API Key 供应商（客户端模型名 ↔ 上游模型名），
    // 不能写进 sidecar 的 oauth-model-alias：否则经 ChatGPT 账号执行的请求（例如生图转发
    // 用的生图主模型）会被改写成供应商模型名，被 ChatGPT 后端拒绝。
    collection.suppress_oauth_model_alias = true;
}

pub(crate) use crate::modules::codex_client_policy::provider_gateway_wire_api_for_account;

/// 官方 DeepSeek 账号判定与账号模块保持一致：只看地址（第三方中转不算官方）。
fn is_official_deepseek_account(account: &CodexAccount) -> bool {
    codex_account::is_deepseek_account(account)
}

/// 实例网关接管后补回 DeepSeek 的有效参数覆盖，不改写压缩方式。
fn reapply_deepseek_profile_config_overrides(
    profile_dir: &Path,
    account: &CodexAccount,
) -> Result<(), String> {
    if !is_official_deepseek_account(account) {
        return Ok(());
    }
    if crate::modules::codex_account::reapply_deepseek_config_overrides_for_dir(profile_dir)? {
        logger::log_codex_api_info(&format!(
            "[CodexLocalAccess][provider-gateway] 已写回 DeepSeek 参数兼容配置: profile={}",
            profile_dir.display()
        ));
    }
    Ok(())
}

fn account_uses_synced_model_shell_gateway(account: &CodexAccount) -> bool {
    if !account.is_api_key_auth() {
        return false;
    }
    if account.api_provider_mode != CodexApiProviderMode::Custom {
        return false;
    }
    if !account.api_sync_model_catalog_to_codex {
        return false;
    }
    // 直连上游 / CDP 注入：模型清单按上游真实 ID 呈现，不做客户端壳位改写
    // （官方 DeepSeek 与第三方供应商同一语义）。
    if codex_account::account_uses_raw_provider_model_ids(account) {
        return false;
    }
    // Responses path normally talks to upstream directly. When the synced catalog needs
    // official shells for UI display, route through provider gateway so requests can be
    // rewritten back to the real upstream model IDs. DeepSeek official Responses only
    // uses that rewrite; the sidecar keeps Responses passthrough.
    if provider_gateway_wire_api_for_account(account) != "responses" {
        return false;
    }
    let models = provider_gateway_models_for_account(account);
    if models.is_empty() {
        return false;
    }
    provider_model_slots_need_upstream_rewrite(&provider_gateway_model_slots(&models))
}

fn is_chat_completions_api_key_account(account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && matches!(provider_gateway_wire_api_for_account(account).as_str(), "chat_completions" | "anthropic")
}

fn account_requires_responses_compatibility_gateway(account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && account.api_provider_mode == CodexApiProviderMode::Custom
        && !is_local_access_runtime_account_id(&account.id)
        && !codex_account::account_uses_provider_direct_access(account)
        && !codex_account::account_uses_cdp_model_injection(account)
        && provider_gateway_wire_api_for_account(account) == "responses"
        && !account.api_supports_websockets
        && provider_gateway_bound_oauth_account_id_for_account(account).is_some()
        && account
            .api_base_url
            .as_deref()
            .and_then(|url| Url::parse(url.trim()).ok())
            .is_some_and(|url| url.host_str().is_some_and(|host| host != "api.openai.com"))
}

pub fn account_requires_provider_gateway(account: &CodexAccount) -> bool {
    if codex_account::acp_source(account).is_some() { return true; }
    if codex_account::account_uses_provider_direct_access(account) {
        return false;
    }
    if account.is_api_key_auth() && account.api_instance_access_mode.as_deref() == Some("gateway") {
        return true;
    }
    if account.is_api_key_auth() && crate::modules::codex_remote_service::for_account(account)
        .is_some_and(|remote| remote.capabilities.images) {
        return true;
    }
    if codex_account::is_grok_upstream_provider(account) {
        return true;
    }
    if is_chat_completions_api_key_account(account) {
        return true;
    }
    if account_requires_responses_compatibility_gateway(account)
        || account_uses_synced_model_shell_gateway(account)
    {
        return true;
    }
    // 生图转发需要本地网关拦截 gpt-image 请求；账号选了生图账号池时强制启用网关。
    account.is_api_key_auth()
        && !account.api_image_generation_account_ids.is_empty()
        && !codex_account::account_uses_raw_provider_model_ids(account)
}

/// 绑定 OAuth 的 API Key 不再走本地网关生图兼容（与「改前」一致）。
/// 纯 API Key 生图不依赖此路径。
pub fn account_requires_bound_oauth_local_gateway(account: &CodexAccount) -> bool {
    let _ = account;
    false
}

fn provider_gateway_image_generation_mode_for_account(
    _account: &CodexAccount,
    _inherited_mode: CodexLocalAccessImageGenerationMode,
) -> CodexLocalAccessImageGenerationMode {
    // 绑定 OAuth / 供应商网关：默认全开生图（改前逻辑）
    CodexLocalAccessImageGenerationMode::Enabled
}

pub fn is_local_access_runtime_account_id(account_id: &str) -> bool {
    account_id.trim() == CODEX_LOCAL_ACCESS_RUNTIME_ACCOUNT_ID
}

fn is_provider_gateway_eligible_account(account: &CodexAccount) -> bool {
    if codex_account::is_grok_upstream_provider(account) {
        // Grok 供应商账号没有上游 API Key：凭据由绑定的 Grok 平台账号在 sidecar 里提供。
        return true;
    }
    if codex_account::is_zcode_upstream_provider(account) {
        return true;
    }
    if codex_account::acp_source(account).is_some() { return true; }
    account.is_api_key_auth()
        && account
            .openai_api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
}

fn collection_uses_provider_gateway_account(
    collection: &CodexLocalAccessCollection,
    account_id: &str,
) -> bool {
    collection.api_keys.iter().any(|item| {
        (item.workbuddy_delegate.is_some() && item.id == provider_gateway_api_key_id(account_id))
            || (item.provider_gateway.is_some()
            && item
                .account_ids
                .iter()
                .any(|candidate| candidate == account_id))
            || item.model_routing.as_ref().map_or(false, |routing| {
                routing
                    .routes
                    .iter()
                    .any(|r| r.provider_account_id == account_id)
            })
    })
}

/// 该供应商账号在 sidecar 中应使用的原生 provider（无 Provider Gateway 直连）。
///
/// Grok 供应商账号的凭据由 sidecar 的 xai auth 文件提供，因此必须走原生 provider
/// 路由；其它账号仍然直连上游 Base URL，返回 None。
fn native_provider_for_provider_account(account: &CodexAccount) -> Option<String> {
    if codex_account::is_grok_upstream_provider(account) {
        return Some("xai".to_string());
    }
    if codex_account::is_zcode_upstream_provider(account) {
        return Some(codex_account::ZCODE_NATIVE_PROVIDER.to_string());
    }
    None
}

include!("codex_local_access_provider_vision.rs");

fn provider_gateway_for_account(
    account: &CodexAccount,
) -> Result<CodexLocalAccessProviderGateway, String> {
    if codex_account::acp_source(account).is_some() {
        return Err("ACP_LAUNCH_MODEL_CHANGED".into());
    }
    if let Some(catalog)=remote_catalog_for_account(account) {
        let models=catalog["models"].as_array().cloned().unwrap_or_default();
        let upstream_models=models.iter().filter_map(|m|m["slug"].as_str().map(str::to_owned)).collect::<Vec<_>>();
        let model_capabilities=models.iter().filter_map(|m|Some((m["slug"].as_str()?.to_lowercase(),
            CodexLocalAccessProviderGatewayModelCapability{supports_vision:m["input_modalities"].as_array()
                .is_some_and(|values|values.iter().any(|v|v=="image"))}))).collect::<HashMap<_,_>>();
        return Ok(CodexLocalAccessProviderGateway{
            auth_scheme:Some("bearer".into()),base_url:account.api_base_url.clone().ok_or("供应商账号缺少服务地址")?,
            api_key:account.openai_api_key.clone().ok_or("供应商账号缺少上游 API Key")?,
            upstream_model:upstream_models.first().cloned().unwrap_or_default(),upstream_models,
            wire_api:Some("responses".into()),supports_vision:model_capabilities.values().any(|c|c.supports_vision),
            model_capabilities,vision_routing_model:None,
        });
    }
    if codex_account::is_zcode_upstream_provider(account) {
        let source = codex_account::zcode_upstream_account(account)
            .ok_or_else(|| "ZCode 账号还不存在或已删除".to_string())?;
        let is_oauth = source.auth_mode == crate::models::zcode::ZcodeAuthMode::Oauth;
        if is_oauth {
            crate::modules::zcode_account::oauth_inference_session(&source)?;
        } else if source.api_key.as_deref().is_none_or(|key| key.trim().is_empty()) {
            return Err("ZCode 供应商账号缺少可用凭据，请先在 ZCode 页面重新登录".to_string());
        }
        let upstream_models = provider_gateway_models_for_account(account);
        if upstream_models.is_empty() {
            return Err("ZCode 账号还没有可用模型，请先在「模型与能力」中添加".to_string());
        }
        let model_capabilities = upstream_models
            .iter()
            .filter_map(|model| {
                let supports_vision = account.api_model_vision_support.get(model).copied()?;
                Some((
                    model.trim().to_lowercase(),
                    CodexLocalAccessProviderGatewayModelCapability { supports_vision },
                ))
            })
            .collect::<std::collections::HashMap<_, _>>();
        return Ok(CodexLocalAccessProviderGateway {
            auth_scheme: Some(if is_oauth { "bearer" } else { "x-api-key" }.to_string()),
            base_url: if is_oauth {
                crate::modules::zcode_account::ZCODE_PLAN_API_BASE_URL.to_string()
            } else if source.provider.eq_ignore_ascii_case("bigmodel") {
                crate::modules::zcode_account::BIGMODEL_API_BASE_URL.to_string()
            } else {
                crate::modules::zcode_account::ZAI_API_BASE_URL.to_string()
            },
            api_key: String::new(),
            upstream_model: upstream_models.first().cloned().unwrap_or_default(),
            upstream_models,
            wire_api: Some("anthropic".to_string()),
            supports_vision: account.api_supports_vision,
            model_capabilities,
            vision_routing_model: None,
        });
    }
    if codex_account::is_grok_upstream_provider(account) {
        // 真正的上游凭据由 sidecar 的 xai auth 文件（绑定的 Grok 平台账号）提供。
        let upstream_models = provider_gateway_models_for_account(account);
        if upstream_models.is_empty() {
            return Err("Grok 账号还没有可用模型，请先在「模型与能力」中添加".to_string());
        }
        let model_capabilities = upstream_models
            .iter()
            .map(|model| {
                (
                    model.trim().to_lowercase(),
                    CodexLocalAccessProviderGatewayModelCapability {
                        supports_vision: account
                            .api_model_vision_support
                            .get(model)
                            .copied()
                            .unwrap_or(account.api_supports_vision),
                    },
                )
            })
            .collect::<std::collections::HashMap<_, _>>();
        return Ok(CodexLocalAccessProviderGateway {
        auth_scheme: account.api_auth_scheme.clone(),
            base_url: codex_account::GROK_CLI_CHAT_PROXY_BASE_URL.to_string(),
            api_key: String::new(),
            upstream_model: upstream_models.first().cloned().unwrap_or_default(),
            upstream_models,
            wire_api: Some("responses".to_string()),
            supports_vision: account.api_supports_vision,
            model_capabilities,
            vision_routing_model: None,
        });
    }
    let api_key = account
        .openai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "供应商账号缺少上游 API Key".to_string())?;
    let base_url = account
        .api_base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_OPENAI_RESPONSES_BASE_URL);
    let upstream_models = provider_gateway_models_for_account(account);
    let mut model_capabilities = account
        .api_model_vision_support
        .iter()
        .filter_map(|(model, supports_vision)| {
            let model = model.trim().to_lowercase();
            if model.is_empty() {
                None
            } else {
                Some((
                    model,
                    CodexLocalAccessProviderGatewayModelCapability {
                        supports_vision: *supports_vision,
                    },
                ))
            }
        })
        .collect::<std::collections::HashMap<_, _>>();
    // DeepSeek 官方模型的识图默认值不在用户映射里也要生效（例如官方 Flash 默认支持识图），
    // 否则网关会把图片当成不支持而直接省略。
    if is_official_deepseek_account(account) {
        for model in &upstream_models {
            let key = model.trim().to_lowercase();
            if key.is_empty() || model_capabilities.contains_key(&key) {
                continue;
            }
            if codex_account::deepseek_model_effective_vision(account, model) {
                model_capabilities.insert(
                    key,
                    CodexLocalAccessProviderGatewayModelCapability {
                        supports_vision: true,
                    },
                );
            }
        }
    }
    // 供应商记录兜底：旧版本的供应商级/逐模型识图配置可能还没同步进账号记录，
    // 直接按供应商数据补齐逐模型表，避免 sidecar 判定 text-only 后删除图片。
    let provider_vision_entries = load_codex_model_provider_vision_entries();
    let provider_vision =
        codex_model_provider_vision_record_for_account(account, &provider_vision_entries);
    // Only explicit entries or known vision support belong in the snapshot.
    // Default false on the account/gateway is also used when no flag was set.
    let known_vision_models = upstream_models
        .iter()
        .filter(|model| {
            let key = model.trim().to_ascii_lowercase();
            model_capabilities.contains_key(&key)
                || provider_vision.is_some_and(|record| record.model_capabilities.contains_key(&key))
                || codex_account::model_defaults_to_vision_input(model)
        })
        .cloned()
        .collect::<Vec<_>>();
    let gateway_supports_vision = merge_provider_vision_capabilities(
        &mut model_capabilities,
        account,
        provider_vision,
        &known_vision_models,
    );
    // Provider catalogs expose shell aliases to Codex while requests are
    // rewritten to the upstream model. Keep the capability on both names so
    // the /models response and request guard agree for mapped DeepSeek models.
    for slot in allocate_provider_model_slots(&upstream_models) {
        if let Some(capability) = model_capabilities
            .get(&slot.upstream_model.to_lowercase())
            .cloned()
        {
            model_capabilities
                .entry(slot.client_model.to_lowercase())
                .or_insert(capability);
        }
    }
    Ok(CodexLocalAccessProviderGateway {
        auth_scheme: account.api_auth_scheme.clone(),
        base_url: base_url.to_string(),
        api_key: api_key.to_string(),
        upstream_model: upstream_models.first().cloned().unwrap_or_default(),
        upstream_models,
        wire_api: Some(provider_gateway_wire_api_for_account(account)),
        supports_vision: gateway_supports_vision,
        model_capabilities,
        vision_routing_model: account
            .api_vision_routing_model
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
    })
}

fn apply_provider_gateway_template_settings(
    collection: &mut CodexLocalAccessCollection,
    template: &CodexLocalAccessCollection,
) {
    collection.multi_agent = template.multi_agent.clone();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.client_base_url_host = template.client_base_url_host;
    collection.image_generation_mode = template.image_generation_mode;
    collection.image_generation_model = template.image_generation_model.clone();
    collection.image_generation_models = template.image_generation_models.clone();
    collection.image_generation_deleted_models = template.image_generation_deleted_models.clone();
    collection.image_generation_model_catalog_revision =
        template.image_generation_model_catalog_revision;
    collection.image_generation_main_model =
        normalize_image_generation_main_model(template.image_generation_main_model.clone())
            .unwrap_or(None);
    collection.upstream_proxy_url = template.upstream_proxy_url.clone();
    collection.routing_strategy = template.routing_strategy;
    collection.model_aliases = template.model_aliases.clone();
    collection.model_pricings = template.model_pricings.clone();
    collection.excluded_models = template.excluded_models.clone();
    collection.session_affinity = template.session_affinity;
    collection.session_identity_mapping_enabled = template.session_identity_mapping_enabled;
    collection.session_affinity_ttl_ms = template.session_affinity_ttl_ms;
    collection.session_affinity_default_enabled_migrated =
        template.session_affinity_default_enabled_migrated;
    collection.max_retry_credentials = template.max_retry_credentials;
    collection.max_retry_interval_ms = template.max_retry_interval_ms;
    collection.max_account_concurrency = template.max_account_concurrency;
    // Dormant shared-pool preferences do not configure independent profiles.
    let shared_members: HashSet<_> = template.account_ids.iter().collect();
    collection.account_concurrency_limits = collection.account_ids.iter()
        .filter(|id| shared_members.contains(*id))
        .filter_map(|id| template.account_concurrency_limits.get(id).map(|limit| (id.clone(), *limit)))
        .collect();
    normalize_account_concurrency_limits(collection);
    collection.account_concurrency_default_migrated = template.account_concurrency_default_migrated;
    collection.account_concurrency_wait_ms = template.account_concurrency_wait_ms;
    collection.timeouts = template.timeouts.clone();
    collection.active_timeout_preset_id = template.active_timeout_preset_id.clone();
    collection.timeout_presets = template.timeout_presets.clone();
    collection.disable_cooling = template.disable_cooling;
    collection.debug_logs = template.debug_logs;
    collection.request_payload_logging = template.request_payload_logging;
}

fn provider_gateway_bound_oauth_account_id_for_account(account: &CodexAccount) -> Option<String> {
    if !account.is_api_key_auth() {
        return None;
    }
    normalize_optional_account_ref(account.bound_oauth_account_id.as_deref())
}

/// 生图转发账号池：OAuth 保持原资格，API Key 必须支持当前图片模型。
pub(crate) fn image_generation_accounts_for_account(
    account: &CodexAccount,
    collection: &CodexLocalAccessCollection,
) -> Vec<CodexAccount> {
    if !account.is_api_key_auth() {
        return Vec::new();
    }
    let mut resolved = Vec::new();
    let mut seen = HashSet::new();
    for raw_id in &account.api_image_generation_account_ids {
        let Some(account_id) = normalize_optional_account_ref(Some(raw_id.as_str())) else {
            continue;
        };
        if !seen.insert(account_id.clone()) {
            continue;
        }
        let candidate = if account_id == account.id {
            account.clone()
        } else {
            let Some(candidate) = codex_account::load_account(&account_id) else {
                continue;
            };
            candidate
        };
        if !image_generation_source_is_ready(
            &candidate,
            collection,
            account
                .api_image_generation_account_models
                .get(&candidate.id)
                .map(String::as_str),
        ) {
            continue;
        }
        resolved.push(candidate);
    }
    resolved
}

fn normalize_mixed_model_namespace(namespace: &str) -> Result<String, String> {
    let namespace = namespace.trim().to_ascii_lowercase();
    if namespace == "__provider_gateway__" {
        // Legacy builds could persist the internal Provider Gateway marker in
        // the user-facing route namespace. Keep the marker reserved, but
        // migrate that exact value to a normal namespace at the validation
        // boundary so the configuration can be repaired and saved.
        return Ok("api".to_string());
    }
    if !(2..=32).contains(&namespace.len()) {
        return Err("模型路由命名空间长度必须为 2-32 个字符".to_string());
    }
    let mut chars = namespace.chars();
    let Some(first) = chars.next() else {
        return Err("模型路由命名空间不能为空".to_string());
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err("模型路由命名空间必须以小写字母或数字开头".to_string());
    }
    if chars.any(|ch| !ch.is_ascii_lowercase() && !ch.is_ascii_digit() && ch != '_' && ch != '-') {
        return Err("模型路由命名空间只能包含小写字母、数字、下划线和连字符".to_string());
    }
    if ["official", "subscription", "openai", "codex", "oauth"]
        .iter()
        .any(|reserved| namespace == *reserved)
    {
        return Err(format!("模型路由命名空间 {} 为保留名称", namespace));
    }
    Ok(namespace)
}

pub fn validate_mixed_model_routing_config(
    bind_account_id: Option<&str>,
    routing: &CodexInstanceModelRouting,
) -> Result<CodexInstanceModelRouting, String> {
    if !routing.enabled {
        return Ok(routing.clone());
    }
    if routing.version != 1 {
        return Err(format!("不支持的混合模型路由版本: {}", routing.version));
    }
    let oauth_account_id = bind_account_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| codex_account::oauth_account_id_for_runtime_binding(Some(value)))
        .ok_or(
            "启用混合模型路由前必须绑定直接登录的 OAuth 订阅账号：请先把该实例的绑定账号改为 OAuth 订阅账号，或关闭第三方 API 路由后重试",
        )?;
    let _ = validate_local_access_bound_oauth_account(&oauth_account_id)?;

    let mut seen_namespaces = HashSet::new();
    let mut normalized_routes = Vec::with_capacity(routing.routes.len());
    let mut enabled_count = 0usize;
    for route in &routing.routes {
        let id = route.id.trim();
        if id.is_empty() {
            return Err("模型路由缺少 route id".to_string());
        }
        let legacy_internal_namespace = route
            .namespace
            .trim()
            .eq_ignore_ascii_case("__provider_gateway__");
        let base_namespace = normalize_mixed_model_namespace(&route.namespace)?;
        let mut namespace = base_namespace.clone();
        if legacy_internal_namespace {
            let mut suffix = 2;
            while seen_namespaces.contains(&namespace) {
                namespace = format!("{base_namespace}-{suffix}");
                suffix += 1;
            }
        }
        if !seen_namespaces.insert(namespace.clone()) {
            return Err(format!("模型路由命名空间重复: {}", namespace));
        }
        let provider_account_id = route.provider_account_id.trim();
        if provider_account_id.is_empty() {
            return Err(format!("模型路由 {} 尚未选择 API 账号", namespace));
        }
        if provider_account_id == oauth_account_id {
            return Err(format!("模型路由 {} 不能使用订阅 OAuth 账号", namespace));
        }
        let provider_account = codex_account::load_account(provider_account_id)
            .ok_or_else(|| format!("模型路由 {} 的 API 账号不存在", namespace))?;
        if !provider_account.is_api_key_auth() {
            return Err(format!("模型路由 {} 必须绑定 API Key 账号", namespace));
        }
        let _gateway = provider_gateway_for_account(&provider_account)?;
        let selected_models = route.selected_models.as_ref().map(|models| {
            normalize_provider_gateway_models(models.iter().map(String::as_str).collect())
        });
        if route.enabled && selected_models.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!("模型路由 {} 至少需要选择一个上游模型", namespace));
        }
        let extra_models = route.extra_models.as_ref().map(|models| {
            normalize_provider_gateway_models(models.iter().map(String::as_str).collect())
        });
        if route.enabled {
            enabled_count += 1;
        }
        normalized_routes.push(CodexInstanceApiRoute {
            id: id.to_string(),
            namespace,
            provider_account_id: provider_account_id.to_string(),
            enabled: route.enabled,
            selected_models,
            extra_models,
        });
    }
    if enabled_count == 0 {
        return Err("混合模型路由至少需要一个已启用的 API 路由".to_string());
    }
    let mut catalog = routing.catalog.clone();
    if let Some(edits) = &mut catalog {
        edits.models = codex_account::normalize_experimental_model_definitions(std::mem::take(
            &mut edits.models,
        ))?;
    }
    Ok(CodexInstanceModelRouting {
        enabled: true,
        version: 1,
        routes: normalized_routes,
        catalog,
    })
}

fn build_mixed_model_gateway_collection_for_profile(
    profile_dir: &Path,
    oauth_account: &CodexAccount,
    routing: &CodexInstanceModelRouting,
) -> Result<(CodexLocalAccessCollection, String), String> {
    let routing = validate_mixed_model_routing_config(Some(&oauth_account.id), routing)?;
    let mut collection = new_empty_local_access_collection()?;
    if let Some(template) = load_collection_from_disk()? {
        apply_provider_gateway_template_settings(&mut collection, &template);
    }

    collection.enabled = true;
    collection.port = provider_gateway_profile_port(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)?;
    collection.access_scope = CodexLocalAccessScope::Localhost;
    collection.client_base_url_host = CodexLocalAccessClientBaseUrlHost::default();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.responses_websockets_enabled = false;
    collection.account_ids = vec![oauth_account.id.clone()];
    collection.custom_routing_rules.clear();
    collection.account_model_rules.clear();
    collection.api_keys.clear();
    collection.bound_oauth_account_id = Some(oauth_account.id.clone());

    let mut routes = Vec::new();
    for route in routing.routes.iter().filter(|route| route.enabled) {
        let provider_account = codex_account::load_account(&route.provider_account_id)
            .ok_or_else(|| format!("模型路由 {} 的 API 账号不存在", route.namespace))?;
        let mut provider_gateway = provider_gateway_for_account(&provider_account)?;
        provider_gateway.upstream_models = mixed_route_upstream_models(
            &provider_gateway.upstream_models,
            route.selected_models.as_deref(),
            route.extra_models.as_deref(),
        );
        routes.push(CodexLocalAccessModelRoute {
            id: route.id.clone(),
            namespace: route.namespace.clone(),
            provider_account_id: route.provider_account_id.clone(),
            provider_gateway,
            native_provider: native_provider_for_provider_account(&provider_account),
        });
    }

    let key = provider_gateway_profile_api_key(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)?;
    let now = now_ms();
    collection.api_key = key.clone();
    collection.api_keys.push(CodexLocalAccessApiKey {
        workbuddy_delegate: None,
        acp_desktop_catalog: None,
        switch_notice_mode: Default::default(),
        max_reasoning_effort: None,
        id: mixed_model_routing_api_key_id(),
        label: "Mixed Model Routing".to_string(),
        key: key.clone(),
        provider_gateway: None,
        model_routing: Some(CodexLocalAccessModelRouting {
            default_route: "oauth".to_string(),
            failure_policy: "strict".to_string(),
            routes,
        }),
        inherit_account_pool: Some(false),
        account_pool_id: None,
        account_ids: vec![oauth_account.id.clone()],
        priority_account_ids: Vec::new(),
        preferred_account_id: Some(oauth_account.id.clone()),
        model_prefix: None,
        allowed_models: Vec::new(),
        excluded_models: Vec::new(),
        token_limit: None,
        token_used: 0,
        budget: Default::default(),
        budget_usage: Default::default(),
        enabled: true,
        created_at: now,
        updated_at: now,
        last_used_at: None,
    });
    collection.updated_at = now;
    // This profile's OAuth account and each route have already been validated above.
    // API Service membership rules (including its Free-account restriction) must not
    // erase the mixed gateway's client key scope. A second account-index snapshot
    // can also omit an account while it is being reauthorized. Keep the explicit
    // OAuth scope; sidecar preparation still excludes unusable upstream credentials.
    let changed = sanitize_collection_structure(&mut collection)?;
    if changed {
        collection.updated_at = now_ms();
    }
    Ok((collection, key))
}

fn build_provider_gateway_collection_for_profile(
    profile_dir: &Path,
    account: &CodexAccount,
) -> Result<
    (
        CodexLocalAccessCollection,
        String,
        Option<CodexLocalAccessProviderGateway>,
    ),
    String,
> {
    let mut collection = new_empty_local_access_collection()?;
    // A plain ACP conversation has its own catalog, source and client proxy.
    // Only a selected image service needs the shared image model settings.
    if codex_account::acp_source(account).is_none()
        || !account.api_image_generation_account_ids.is_empty()
    {
        if let Some(template) = load_collection_from_disk()? {
            apply_provider_gateway_template_settings(&mut collection, &template);
        }
    }

    collection.enabled = true;
    // 端口写入 profile 级 state.json：宿主重启自愈时可以复用同一个端口，
    // 已经运行中的 Codex 实例不会因为端口变化而失联。
    collection.port = provider_gateway_profile_port(profile_dir, &account.id)?;
    collection.access_scope = CodexLocalAccessScope::Localhost;
    collection.client_base_url_host = CodexLocalAccessClientBaseUrlHost::default();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    // The remote Cockpit service owns upstream identity mapping. Mapping twice
    // loses the client's thread identity before A can record its Key view.
    let is_remote_service = crate::modules::codex_remote_service::is_known_account(account);
    if is_remote_service {
        collection.session_identity_mapping_enabled = false;
    }
    if is_remote_service
        || (account_requires_responses_compatibility_gateway(account)
            && !is_official_deepseek_account(account)
            && !account_uses_synced_model_shell_gateway(account))
    {
        // A previously direct provider does not inherit API Service model rules.
        collection.model_aliases.clear();
        collection.excluded_models.clear();
    }
    collection.image_generation_mode = provider_gateway_image_generation_mode_for_account(
        account,
        collection.image_generation_mode,
    );
    collection.account_ids.clear();
    collection.custom_routing_rules.clear();
    collection.account_model_rules.clear();
    collection.api_keys.clear();
    collection.bound_oauth_account_id =
        provider_gateway_bound_oauth_account_id_for_account(account);
    // 对话和生图分别按角色调度；对话账号自身也可成为明确选定的图片来源。
    let image_accounts = image_generation_accounts_for_account(account, &collection);
    // Keep the declared image scope even when its source is temporarily unreadable or the
    // selected actual model is unavailable. An empty scope would silently fall back to chat.
    let declared_image_account_ids =
        normalize_account_id_list(account.api_image_generation_account_ids.clone());
    collection.image_generation_account_ids = declared_image_account_ids.clone();
    // Migrate old per-source candidates without changing the user's selected full model.
    merge_discovered_image_models(
        &mut collection,
        account
            .api_image_generation_account_models
            .values()
            .cloned()
            .collect(),
    );
    collection.image_generation_account_models =
        account.api_image_generation_account_models.clone();
    collection
        .image_generation_account_models
        .retain(|id, _| collection.image_generation_account_ids.contains(id));
    collection.image_generation_account_policies.clear();
    if !collection.image_generation_account_ids.is_empty() {
        collection.image_generation_account_policies.insert(
            account.id.clone(),
            CodexLocalAccessImageGenerationPolicy::Disabled,
        );
        for image_account in &image_accounts {
            collection.image_generation_account_policies.insert(
                image_account.id.clone(),
                CodexLocalAccessImageGenerationPolicy::Enabled,
            );
        }
    }

    if !is_provider_gateway_eligible_account(account) {
        return Err("该供应商账号不符合本地网关使用条件".to_string());
    }

    if codex_account::acp_source(account).is_some() {
        let key = provider_gateway_profile_api_key(profile_dir, &account.id)?;
        configure_acp_listener(&mut collection, account, &key)?;
        return Ok((collection, key, None));
    }
    let provider_gateway = provider_gateway_for_account(account)?;
    if !is_remote_service {
        let slots = provider_model_slots_for_account(account, &provider_gateway.upstream_models);
        apply_provider_gateway_model_slots(&mut collection, slots);
    }
    let key = provider_gateway_profile_api_key(profile_dir, &account.id)?;
    let now = now_ms();
    collection.api_key = key.clone();
    // Grok 供应商账号的凭据来自绑定的 Grok 平台账号：sidecar 里作为 xai 原生账号
    // 参与调度，因此这里不写 Provider Gateway（那是直连上游 Base URL 的路径）。
    let uses_grok_upstream = codex_account::is_grok_upstream_provider(account);
    collection.api_keys.push(CodexLocalAccessApiKey {
        workbuddy_delegate: None,
        acp_desktop_catalog: None,
        switch_notice_mode: Default::default(),
        max_reasoning_effort: None,
        id: provider_gateway_api_key_id(&account.id),
        label: format!("Provider Gateway: {}", account.email),
        key: key.clone(),
        provider_gateway: if uses_grok_upstream {
            None
        } else {
            Some(provider_gateway.clone())
        },
        model_routing: None,
        inherit_account_pool: Some(false),
        account_pool_id: None,
        account_ids: vec![account.id.clone()],
        priority_account_ids: Vec::new(),
        preferred_account_id: None,
        model_prefix: None,
        allowed_models: Vec::new(),
        excluded_models: Vec::new(),
        token_limit: None,
        token_used: 0,
        budget: Default::default(),
        budget_usage: Default::default(),
        enabled: true,
        created_at: now,
        updated_at: now,
        last_used_at: None,
    });
    collection.updated_at = now;
    let (changed, _) = sanitize_collection(&mut collection)?;
    collection.image_generation_account_ids = declared_image_account_ids;
    collection.image_generation_account_models =
        account.api_image_generation_account_models.clone();
    collection
        .image_generation_account_models
        .retain(|id, _| collection.image_generation_account_ids.contains(id));
    if changed {
        collection.updated_at = now_ms();
    }
    if account.api_image_generation_account_ids.is_empty() {
        if let Some(remote) = crate::modules::codex_remote_service::for_account(account).filter(|remote| remote.capabilities.images) {
            if let Some(model) = remote.image_models.first() {
                collection.image_generation_model = model.clone();
                collection.image_generation_account_ids = vec![account.id.clone()];
                collection.image_generation_account_models.insert(account.id.clone(), model.clone());
                collection.image_generation_account_policies.insert(account.id.clone(), CodexLocalAccessImageGenerationPolicy::Enabled);
            }
        }
    }
    Ok((collection, key, Some(provider_gateway)))
}

fn build_bound_oauth_local_gateway_collection_for_profile(
    profile_dir: &Path,
    account: &CodexAccount,
) -> Result<(CodexLocalAccessCollection, String), String> {
    let mut collection = new_empty_local_access_collection()?;
    if let Some(template) = load_collection_from_disk()? {
        apply_provider_gateway_template_settings(&mut collection, &template);
    }

    collection.enabled = true;
    // 同 provider gateway：复用 profile 级持久端口，保证宿主重启后端点不变。
    collection.port = provider_gateway_profile_port(profile_dir, &account.id)?;
    collection.access_scope = CodexLocalAccessScope::Localhost;
    collection.client_base_url_host = CodexLocalAccessClientBaseUrlHost::default();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.image_generation_mode = provider_gateway_image_generation_mode_for_account(
        account,
        collection.image_generation_mode,
    );
    collection.account_ids.clear();
    collection.custom_routing_rules.clear();
    collection.account_model_rules.clear();
    collection.api_keys.clear();
    collection.bound_oauth_account_id =
        provider_gateway_bound_oauth_account_id_for_account(account);

    if !account_requires_bound_oauth_local_gateway(account) {
        return Err("该 API Key 账号不需要绑定 OAuth 本地网关".to_string());
    }

    let key = provider_gateway_profile_api_key(profile_dir, &account.id)?;
    let now = now_ms();
    collection.api_key = key.clone();
    collection.api_keys.push(CodexLocalAccessApiKey {
        workbuddy_delegate: None,
        acp_desktop_catalog: None,
        switch_notice_mode: Default::default(),
        max_reasoning_effort: None,
        id: provider_gateway_api_key_id(&account.id),
        label: format!("Bound OAuth Local Gateway: {}", account.email),
        key: key.clone(),
        provider_gateway: None,
        model_routing: None,
        inherit_account_pool: Some(false),
        account_pool_id: None,
        account_ids: vec![account.id.clone()],
        priority_account_ids: Vec::new(),
        preferred_account_id: None,
        model_prefix: None,
        allowed_models: Vec::new(),
        excluded_models: Vec::new(),
        token_limit: None,
        token_used: 0,
        budget: Default::default(),
        budget_usage: Default::default(),
        enabled: true,
        created_at: now,
        updated_at: now,
        last_used_at: None,
    });
    collection.updated_at = now;
    let (changed, _) = sanitize_collection(&mut collection)?;
    if changed {
        collection.updated_at = now_ms();
    }
    Ok((collection, key))
}

#[derive(Debug, Clone)]
pub struct CodexModelProviderGatewayChatTestRequest {
    pub run_id: String,
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub api_key_id: Option<String>,
    pub api_key_name: Option<String>,
    pub api_key: String,
    pub wire_api: String,
    pub auth_scheme: Option<String>,
    pub model_catalog: Vec<String>,
    pub model_id: String,
    pub prompt: String,
}

#[derive(Debug, Clone)]
pub struct CodexModelProviderGatewayChatTestResult {
    pub duration_ms: u64,
    pub first_text_ms: Option<u64>,
    pub reply: String,
}

fn push_unique_model_id(values: &mut Vec<String>, seen: &mut HashSet<String>, model: &str) {
    let model = model.trim();
    if model.is_empty() {
        return;
    }
    if seen.insert(model.to_ascii_lowercase()) {
        values.push(model.to_string());
    }
}

fn model_provider_gateway_test_models(model_id: &str, model_catalog: &[String]) -> Vec<String> {
    let mut values = Vec::new();
    let mut seen = HashSet::new();
    push_unique_model_id(&mut values, &mut seen, model_id);
    for model in model_catalog {
        push_unique_model_id(&mut values, &mut seen, model);
    }
    values
}

fn model_provider_gateway_test_account_id(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> String {
    format!(
        "model_provider_test_{}",
        stable_uuid_from_text(&format!(
            "{}\n{}\n{}",
            request.run_id.trim(),
            request.provider_id.trim(),
            request.api_key_id.as_deref().unwrap_or_default().trim()
        ))
    )
}

fn build_model_provider_gateway_test_account(
    request: &CodexModelProviderGatewayChatTestRequest,
    account_id: String,
    models: Vec<String>,
) -> CodexAccount {
    let provider_name = request.provider_name.trim();
    let mut account = CodexAccount::new_api_key(
        account_id,
        format!("{}@model-provider-test.local", request.provider_id.trim()),
        request.api_key.trim().to_string(),
        CodexApiProviderMode::Custom,
        Some(request.base_url.trim().to_string()),
        Some(request.provider_id.trim().to_string()),
        Some(provider_name.to_string()),
        models,
    );
    account.api_wire_api = Some(request.wire_api.trim().to_string());
    account.api_auth_scheme = request.auth_scheme.clone();
    account.account_name = Some(format!(
        "Model Provider Test: {}",
        if provider_name.is_empty() {
            request.provider_id.trim()
        } else {
            provider_name
        }
    ));
    account
}

fn provider_gateway_test_api_key_id(request: &CodexModelProviderGatewayChatTestRequest) -> String {
    let source = format!(
        "{}\n{}\n{}",
        request.run_id.trim(),
        request.provider_id.trim(),
        request.model_id.trim()
    );
    format!("model_provider_test_{}", stable_uuid_from_text(&source))
}

fn provider_gateway_test_api_key_label(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> String {
    let provider = request.provider_name.trim();
    let key_label = request
        .api_key_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| request.api_key_id.as_deref().map(str::trim))
        .filter(|value| !value.is_empty());
    match (provider.is_empty(), key_label) {
        (false, Some(key_label)) => format!("Model Provider Test: {} / {}", provider, key_label),
        (false, None) => format!("Model Provider Test: {}", provider),
        (true, Some(key_label)) => format!("Model Provider Test: {}", key_label),
        (true, None) => "Model Provider Test".to_string(),
    }
}

fn model_provider_test_uses_provider_gateway(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> bool {
    matches!(request.wire_api.trim(), "chat_completions" | "anthropic")
}

fn model_provider_direct_test_client_model() -> String {
    crate::modules::codex_wakeup::DEFAULT_WAKEUP_MODEL.to_string()
}

fn build_model_provider_gateway_test_collection(
    request: &CodexModelProviderGatewayChatTestRequest,
    account: &CodexAccount,
    provider_gateway: Option<CodexLocalAccessProviderGateway>,
    client_model_id: &str,
) -> Result<CodexLocalAccessCollection, String> {
    let mut collection = new_empty_local_access_collection()?;
    if let Some(template) = load_collection_from_disk()? {
        apply_provider_gateway_template_settings(&mut collection, &template);
    }

    let now = now_ms();
    collection.enabled = true;
    collection.port = allocate_random_local_port(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)?;
    collection.access_scope = CodexLocalAccessScope::Localhost;
    collection.client_base_url_host = CodexLocalAccessClientBaseUrlHost::default();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.account_ids.clear();
    collection.custom_routing_rules.clear();
    collection.account_model_rules.clear();
    collection.api_keys.clear();
    collection.model_aliases.clear();
    collection.excluded_models.clear();
    collection.bound_oauth_account_id = None;
    collection.api_key = generate_local_api_key();
    if provider_gateway.is_none() && !client_model_id.eq_ignore_ascii_case(request.model_id.trim()) {
        collection.model_aliases.push(CodexLocalAccessModelAlias {
            source_model: request.model_id.trim().to_string(),
            alias: client_model_id.trim().to_string(),
            fork: false,
        });
    }
    collection.api_keys.push(CodexLocalAccessApiKey {
        workbuddy_delegate: None,
        acp_desktop_catalog: None,
        switch_notice_mode: Default::default(),
        max_reasoning_effort: None,
        id: provider_gateway_test_api_key_id(request),
        label: provider_gateway_test_api_key_label(request),
        key: collection.api_key.clone(),
        provider_gateway,
        model_routing: None,
        inherit_account_pool: Some(false),
        account_pool_id: None,
        account_ids: vec![account.id.clone()],
        priority_account_ids: Vec::new(),
        preferred_account_id: None,
        model_prefix: None,
        allowed_models: vec![client_model_id.trim().to_string()],
        excluded_models: Vec::new(),
        token_limit: None,
        token_used: 0,
        budget: Default::default(),
        budget_usage: Default::default(),
        enabled: true,
        created_at: now,
        updated_at: now,
        last_used_at: None,
    });
    collection.updated_at = now;
    Ok(collection)
}

fn extract_provider_gateway_test_output_text(body: &Value) -> Option<String> {
    if let Some(text) = body
        .get("output_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(text.to_string());
    }
    let mut parts = Vec::new();
    if let Some(items) = body.get("output").and_then(Value::as_array) {
        for item in items {
            if let Some(content) = item.get("content").and_then(Value::as_array) {
                for part in content {
                    if let Some(text) = part
                        .get("text")
                        .or_else(|| part.get("content"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                    {
                        parts.push(text.to_string());
                    }
                }
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(""))
    }
}

fn extract_provider_gateway_test_error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| {
                    error
                        .get("message")
                        .or_else(|| error.get("detail"))
                        .or_else(|| error.get("code"))
                })
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(1000).collect::<String>())
}

fn add_model_provider_test_header(
    builder: reqwest::RequestBuilder,
    name: &'static str,
    value: &str,
) -> reqwest::RequestBuilder {
    let value = value.trim();
    if value.is_empty() {
        return builder;
    }
    match HeaderValue::from_str(value) {
        Ok(value) => builder.header(HeaderName::from_static(name), value),
        Err(_) => builder,
    }
}

fn add_model_provider_test_header_b64(
    builder: reqwest::RequestBuilder,
    name: &'static str,
    value: &str,
) -> reqwest::RequestBuilder {
    let value = value.trim();
    if value.is_empty() {
        return builder;
    }
    let encoded = general_purpose::STANDARD.encode(value.as_bytes());
    add_model_provider_test_header(builder, name, &encoded)
}

async fn stop_temporary_provider_gateway_sidecar(
    mut child: Child,
    mut task: tokio::task::JoinHandle<()>,
    bind_host: String,
    port: u16,
    sidecar_dir: PathBuf,
) {
    match timeout(GATEWAY_SHUTDOWN_TIMEOUT, child.kill()).await {
        Ok(Ok(())) => {
            let _ = child.wait().await;
        }
        Ok(Err(error)) => {
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess][provider-gateway-test] 停止临时 sidecar 失败: {}",
                error
            ));
        }
        Err(_) => {
            logger::log_codex_api_warn(
                "[CodexLocalAccess][provider-gateway-test] 停止临时 sidecar 超时",
            );
        }
    }
    tokio::select! {
        result = &mut task => {
            let _ = result;
        }
        _ = tokio::time::sleep(GATEWAY_SHUTDOWN_TIMEOUT) => {
            logger::log_codex_api_warn("[CodexLocalAccess][provider-gateway-test] 停止临时 sidecar 监听任务超时，已中止");
            task.abort();
        }
    }
    if let Err(error) = wait_for_gateway_port_release(&bind_host, port).await {
        logger::log_codex_api_warn(&format!(
            "[CodexLocalAccess][provider-gateway-test] 等待临时端口释放失败: bind={}:{} error={}",
            bind_host, port, error
        ));
    }
    if sidecar_dir.exists() {
        if let Err(error) = std::fs::remove_dir_all(&sidecar_dir) {
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess][provider-gateway-test] 清理临时 sidecar 目录失败: dir={} error={}",
                sidecar_dir.display(),
                error
            ));
        }
    }
}

pub async fn run_model_provider_gateway_chat_test(
    request: CodexModelProviderGatewayChatTestRequest,
) -> Result<CodexModelProviderGatewayChatTestResult, String> {
    let run_id = request.run_id.trim().to_string();
    if is_model_provider_chat_test_cancelled(&run_id) {
        return Err(MODEL_PROVIDER_CHAT_TEST_CANCELLED_ERROR.to_string());
    }
    let model_id = request.model_id.trim();
    if model_id.is_empty() {
        return Err("测试模型不能为空".to_string());
    }
    if request.api_key.trim().is_empty() {
        return Err("供应商缺少 API Key".to_string());
    }

    let models = model_provider_gateway_test_models(model_id, &request.model_catalog);
    let account_id = model_provider_gateway_test_account_id(&request);
    let account = build_model_provider_gateway_test_account(&request, account_id, models);
    let uses_provider_gateway = model_provider_test_uses_provider_gateway(&request);
    let client_model_id = if uses_provider_gateway
        || is_official_deepseek_account(&account)
        || codex_protocol::is_deepseek_model(model_id)
    {
        model_id.to_string()
    } else {
        model_provider_direct_test_client_model()
    };
    let provider_gateway = if uses_provider_gateway {
        Some(provider_gateway_for_account(&account)?)
    } else {
        None
    };
    let collection = build_model_provider_gateway_test_collection(
        &request,
        &account,
        provider_gateway,
        &client_model_id,
    )?;
    native_run_model_provider_chat_test(request, collection, account, client_model_id).await
}

fn write_local_access_profile_model_override(
    profile_dir: &Path,
    model: &str,
) -> Result<(), String> {
    let model = model.trim();
    if model.is_empty() {
        return Ok(());
    }
    let config_path = profile_config_path(profile_dir);
    let mut doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    doc["model"] = value(model);
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
}

fn official_catalog_json_for_provider_gateway(
    account: &CodexAccount,
) -> Result<Option<String>, String> {
    if let Some(catalog)=remote_catalog_for_account(account) {
        return serde_json::to_string(&catalog).map(Some).map_err(|e|e.to_string());
    }
    if is_official_deepseek_account(account)
        && provider_gateway_wire_api_for_account(account) == "responses"
    {
        Ok(Some(
            codex_account::deepseek_official_catalog_json_for_account(account)?,
        ))
    } else {
        Ok(None)
    }
}

fn write_provider_gateway_model_catalog(
    profile_dir: &Path,
    slots: &[ProviderGatewayModelSlot],
) -> Result<(), String> {
    write_provider_gateway_model_catalog_with_templates(profile_dir, slots, None, None)
}

fn write_provider_gateway_model_catalog_with_templates(
    profile_dir: &Path,
    slots: &[ProviderGatewayModelSlot],
    official_catalog_json: Option<&str>,
    account: Option<&CodexAccount>,
) -> Result<(), String> {
    let config_path = profile_config_path(profile_dir);
    let content =
        render_provider_gateway_model_catalog(profile_dir, slots, official_catalog_json, account)?;
    let content = crate::modules::codex_model_catalog_capabilities::decorate(&content)?;
    let catalog_path = profile_dir.join(CODEX_PROVIDER_MODEL_CATALOG_FILE);
    write_string_atomic(&catalog_path, &content)
        .map_err(|e| format!("写入 Codex 模型目录失败: {}", e))?;
    // A fresh slot mapping must not be rebuilt from its shell slug on startup.
    if let Err(error) =
        crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(
            &catalog_path,
        )
    {
        logger::log_codex_api_warn(&format!(
            "[Codex模型目录] 写入供应商模型目录版本戳失败: {error}"
        ));
    }
    invalidate_codex_model_cache(profile_dir)?;

    let mut doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    doc["model_catalog_json"] = value(CODEX_PROVIDER_MODEL_CATALOG_FILE);
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)?;
    codex_account::cleanup_legacy_managed_model_catalogs(profile_dir);
    Ok(())
}

fn render_provider_gateway_model_catalog(
    profile_dir: &Path,
    slots: &[ProviderGatewayModelSlot],
    official_catalog_json: Option<&str>,
    account: Option<&CodexAccount>,
) -> Result<String, String> {
    let remote_catalog = account.and_then(remote_catalog_for_account);
    let raw = if let Some(catalog) = remote_catalog {
        serde_json::to_string(&catalog).map_err(|error| error.to_string())?
    } else if let Some(official_catalog_json) = official_catalog_json {
        build_official_template_mapped_catalog_json(slots, official_catalog_json)?
    } else {
        build_provider_model_catalog_json(slots)?
    };
    let default_window = read_file_model_context_window(&profile_config_path(profile_dir));
    let Some(account) = account else {
        return decorate_catalog_context_windows(&raw, slots, &HashMap::new(), default_window, None);
    };
    let catalog = decorate_account_catalog_context_windows(&raw, slots, account, default_window)?;
    if !account.is_api_key_auth() || native_is_chatgpt_plan_account(account)
        || codex_account::is_grok_upstream_provider(account)
        || crate::modules::codex_remote_service::is_known_account(account)
    {
        return Ok(catalog);
    }
    crate::modules::codex_provider_tool_search::warm(account);
    let mut catalog: Value =
        serde_json::from_str(&catalog).map_err(|error| format!("解析模型目录失败: {error}"))?;
    for model in catalog["models"].as_array_mut().into_iter().flatten() {
        let Some(slug) = model["slug"].as_str() else { continue };
        let upstream = slots.iter().find(|slot| slot.client_model.eq_ignore_ascii_case(slug))
            .map_or(slug, |slot| slot.upstream_model.as_str());
        let declared = (provider_gateway_wire_api_for_account(account) == "responses")
            .then_some(account.api_responses_tools.as_deref()).flatten();
        let code_mode = declared == Some("code_mode_only")
            && codex_protocol::known_codex_model_template(upstream)
                .is_some_and(|t| t["tool_mode"] == "code_mode_only");
        if let Some(flag) = matches!(declared, Some("search" | "code_mode_only")).then_some(true)
            .or_else(|| provider_tool_search(
            account.api_base_url.as_deref().unwrap_or_default(),
            account.openai_api_key.as_deref().unwrap_or_default(),
            account.api_wire_api.as_deref().unwrap_or("responses"), upstream,
        )) {
            model["supports_search_tool"] = json!(flag);
        }
        if code_mode {
            model["tool_mode"] = json!("code_mode_only");
        }
    }
    serde_json::to_string_pretty(&catalog).map_err(|error| format!("序列化模型目录失败: {error}"))
}

pub(crate) fn apply_provider_gateway_catalog_reset_defaults(
    profile_dir: &Path,
    account: &CodexAccount,
    config: &mut crate::models::codex::CodexQuickConfig,
) -> Result<(), String> {
    let slots =
        provider_model_slots_for_account(account, &provider_gateway_models_for_account(account));
    if slots.is_empty() {
        return Ok(());
    }
    let official = official_catalog_json_for_provider_gateway(account)?;
    let content =
        render_provider_gateway_model_catalog(profile_dir, &slots, official.as_deref(), Some(account))?;
    let catalog = serde_json::from_str(&content).map_err(|error| error.to_string())?;
    let models = codex_account::catalog_model_definitions(&catalog, false, true);
    let default_model = preferred_provider_gateway_slot(account, &slots)
        .and_then(|slot| models.iter().find(|model| model.model_id == slot.client_model))
        .or_else(|| models.first())
        .map(|model| model.model_id.clone());
    config.experimental_model_catalog_reset_models = models;
    config.experimental_model_catalog_reset_default_model_id = default_model;
    Ok(())
}

fn provider_model_backup_path(profile_dir: &Path) -> PathBuf {
    crate::modules::backup_storage::behavior_backup_dir(
        "codex",
        &crate::modules::backup_storage::scope_for_path(profile_dir),
        "provider-model",
    )
    .map(|dir| dir.join(CODEX_PROVIDER_MODEL_BACKUP_FILE))
    .unwrap_or_else(|_| profile_dir.join(CODEX_PROVIDER_MODEL_BACKUP_FILE))
}

#[derive(Debug, Default)]
struct ProviderModelOverrideState {
    previous_model: Option<String>,
    managed_models: HashSet<String>,
    previous_web_search: Option<Option<String>>,
}

fn read_provider_model_backup(profile_dir: &Path) -> Option<ProviderModelOverrideState> {
    let content = std::fs::read_to_string(provider_model_backup_path(profile_dir)).ok()?;
    let parsed = serde_json::from_str::<Value>(&content).ok()?;
    let previous_model = parsed
        .get("previous_model")
        .or_else(|| parsed.get("model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let managed_models = parsed
        .get("managed_models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    Some(ProviderModelOverrideState {
        previous_model,
        managed_models,
        previous_web_search: parsed
            .get("previous_web_search")
            .filter(|mode| mode.is_null() || mode.is_string())
            .map(|mode| mode.as_str().map(str::to_owned)),
    })
}

pub(crate) fn profile_declares_provider_gateway_model(profile_dir: &Path, model: &str) -> bool {
    read_provider_model_backup(profile_dir)
        .is_some_and(|state| state.managed_models.contains(&model.trim().to_ascii_lowercase()))
}

/// An override backup may outlive its gateway. Only a selected Cockpit runtime
/// with mapped models owns the picker. Mixed routing composes its own list
/// with the instance settings and uses the same backup for rollback.
pub(crate) fn profile_has_provider_gateway_models(profile_dir: &Path) -> Result<bool, String> {
    if !read_provider_model_backup(profile_dir).is_some_and(|state| !state.managed_models.is_empty()) {
        return Ok(false);
    }
    let active = read_optional_profile_file(&profile_config_path(profile_dir))?
        .as_deref()
        .is_some_and(is_cockpit_managed_local_access_config);
    Ok(active && !profile_uses_mixed_model_gateway(profile_dir)?)
}

#[test]
fn provider_gateway_model_ownership_requires_active_mapping() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path();
    let config = profile_config_path(profile);
    std::fs::write(
        &config,
        format!(
            r#"model_provider = "{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}"
[model_providers.{CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID}]
base_url = "http://127.0.0.1:1455/v1"
experimental_bearer_token = "agt_codex_fixture"
"#
        ),
    )
    .unwrap();
    save_provider_model_backup(profile, Some("original"), &[]).unwrap();
    assert!(!profile_has_provider_gateway_models(profile).unwrap());
    save_provider_model_backup(profile, Some("original"), &["mapped".into()]).unwrap();
    assert!(profile_has_provider_gateway_models(profile).unwrap());
    let original = std::fs::read(&config).unwrap();
    std::fs::write(&config, [0xff]).unwrap();
    assert!(profile_has_provider_gateway_models(profile).is_err());
    std::fs::write(&config, original).unwrap();
    std::fs::write(&config, "openai_base_url = 'https://example.invalid/v1'").unwrap();
    assert!(!profile_has_provider_gateway_models(profile).unwrap());
    delete_provider_model_backup(profile).unwrap();
}

fn save_provider_model_backup(
    profile_dir: &Path,
    previous_model: Option<&str>,
    provider_models: &[String],
) -> Result<(), String> {
    let previous_model = previous_model
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let managed_models =
        normalize_provider_gateway_models(provider_models.iter().map(String::as_str).collect());
    if previous_model.is_none() && managed_models.is_empty() {
        return delete_provider_model_backup(profile_dir);
    }
    let content = serde_json::to_string_pretty(&json!({
        "previous_model": previous_model,
        "managed_models": managed_models,
    }))
    .map_err(|e| format!("生成 Codex provider 模型备份失败: {}", e))?;
    write_string_atomic(&provider_model_backup_path(profile_dir), &content)
        .map_err(|e| format!("写入 Codex provider 模型备份失败: {}", e))
}

fn delete_provider_model_backup(profile_dir: &Path) -> Result<(), String> {
    let path = provider_model_backup_path(profile_dir);
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("删除 Codex provider 模型备份失败: {}", e))?;
    }
    Ok(())
}

fn backup_current_profile_model_before_provider_gateway(
    profile_dir: &Path,
    provider_models: &[String],
) -> Result<(), String> {
    let config_path = profile_config_path(profile_dir);
    let doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    if !config_path.exists() && doc.as_table().is_empty() {
        return save_provider_model_backup(profile_dir, None, provider_models);
    }
    let current_model = doc
        .get("model")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    save_provider_model_backup(profile_dir, current_model, provider_models)
}

fn prepare_provider_gateway_web_search(
    profile_dir: &Path,
    account: &CodexAccount,
) -> Result<(), String> {
    if native_wire_api(account).ok() != Some(native_contract::WireApi::Chat) {
        return Ok(());
    }
    let config_path = profile_config_path(profile_dir);
    let mut doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    let previous = doc.get("web_search").and_then(|mode| mode.as_str());
    if previous == Some("disabled") {
        return Ok(());
    }
    // Codex advertises hosted search even for ordinary turns. A Chat-only
    // instance cannot serve that Responses tool. Capture the original mode
    // before modifying the profile so leaving this gateway restores it.
    update_string_atomic(&provider_model_backup_path(profile_dir), |current| {
        let mut backup: serde_json::Map<String, Value> =
            serde_json::from_str(current.unwrap_or("{}")).map_err(|error| error.to_string())?;
        backup.entry("previous_web_search").or_insert_with(|| json!(previous));
        serde_json::to_string_pretty(&backup).map_err(|error| error.to_string())
    })?;
    doc["web_search"] = value("disabled");
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
}

pub fn cleanup_provider_gateway_profile_model_overrides(profile_dir: &Path) -> Result<(), String> {
    let override_state = read_provider_model_backup(profile_dir);
    let has_legacy_provider_catalog = [
        CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE,
        CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE,
    ]
    .iter()
    .any(|file_name| profile_dir.join(file_name).is_file());
    let has_legacy_provider_catalog_reference =
        std::fs::read_to_string(profile_config_path(profile_dir))
            .ok()
            .and_then(|content| {
                crate::modules::codex_config_format::read_codex_config_doc_from_str(&content).ok()
            })
            .and_then(|doc| {
                doc.get("model_catalog_json")
                    .and_then(|item| item.as_str())
                    .map(str::trim)
                    .map(str::to_string)
            })
            .is_some_and(|catalog| {
                catalog.eq_ignore_ascii_case(CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE)
                    || catalog.eq_ignore_ascii_case(CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE)
            });
    if override_state.is_none()
        && !has_legacy_provider_catalog
        && !has_legacy_provider_catalog_reference
    {
        return Ok(());
    }

    let catalog_path = profile_dir.join(CODEX_PROVIDER_MODEL_CATALOG_FILE);
    let override_state = override_state.unwrap_or_default();
    let previous_model = override_state.previous_model;
    let mut managed_models = override_state.managed_models;
    for file_name in [
        CODEX_MANAGED_MODEL_CATALOG_FILE,
        CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE,
        CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE,
    ] {
        if let Ok(content) = std::fs::read_to_string(profile_dir.join(file_name)) {
            if let Ok(parsed) = serde_json::from_str::<Value>(&content) {
                if let Some(models) = parsed.get("models").and_then(Value::as_array) {
                    for model in models {
                        if let Some(slug) = model.get("slug").and_then(Value::as_str) {
                            let slug = slug.trim();
                            if !slug.is_empty() {
                                managed_models.insert(slug.to_ascii_lowercase());
                            }
                        }
                    }
                }
            }
        }
    }

    let config_path = profile_config_path(profile_dir);
    let mut doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    if config_path.exists() {
        let mut changed = false;
        if let Some(previous) = override_state.previous_web_search {
            if doc.get("web_search").and_then(|mode| mode.as_str()) == Some("disabled") {
                if let Some(previous) = previous {
                    doc["web_search"] = value(previous);
                } else {
                    doc.remove("web_search");
                }
                changed = true;
            }
        }
        let uses_managed_catalog = doc
            .get("model_catalog_json")
            .and_then(|item| item.as_str())
            .is_some_and(is_cockpit_managed_model_catalog_name);
        if uses_managed_catalog {
            doc.remove("model_catalog_json");
            changed = true;
        }
        if let Some(previous_model) = previous_model.as_deref() {
            doc["model"] = value(previous_model);
            changed = true;
        } else {
            let current_model = doc
                .get("model")
                .and_then(|item| item.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_ascii_lowercase);
            if let Some(model) = current_model {
                if managed_models.contains(&model) {
                    doc.remove("model");
                    changed = true;
                }
            }
        }
        if changed {
            let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
            crate::modules::codex_config_format::write_codex_config_toml_atomic(
                &config_path,
                &content,
            )
            .map_err(|e| format!("写入 Codex config.toml 失败: {}", e))?;
        }
    }

    if catalog_path.exists() {
        std::fs::remove_file(&catalog_path)
            .map_err(|e| format!("删除 Codex provider 模型目录失败: {}", e))?;
    }
    codex_account::cleanup_legacy_managed_model_catalogs(profile_dir);
    delete_provider_model_backup(profile_dir)?;
    codex_account::reapply_experimental_model_policy_if_enabled(profile_dir)?;
    Ok(())
}

async fn write_provider_gateway_profile_takeover_with_provider_name(
    profile_dir: &Path,
    collection: &CodexLocalAccessCollection,
    key: &str,
    preserve_catalog: bool,
    provider_name: Option<&str>,
    prepared_oauth: Option<&CodexAccount>,
) -> Result<(), String> {
    if preserve_catalog {
        write_local_access_profile_credentials(
            profile_dir,
            collection,
            Some(key),
            provider_name,
            prepared_oauth,
        )
        .await?;
        Ok(())
    } else {
        write_local_access_profile_takeover_with_provider_name(
            profile_dir,
            collection,
            Some(key),
            false,
            provider_name,
            prepared_oauth,
        )
        .await
    }
}

pub async fn activate_provider_gateway_for_dir(
    profile_dir: &Path,
    account_id: &str,
) -> Result<(), String> {
    activate_provider_gateway_for_dir_with_prepared_oauth(profile_dir, account_id, None).await
}

// Switch and binding transactions hold the OAuth token lock through both profile writes.
pub(crate) async fn activate_provider_gateway_for_dir_with_prepared_oauth(
    profile_dir: &Path,
    account_id: &str,
    prepared_oauth: Option<&CodexAccount>,
) -> Result<(), String> {
    let account_id = account_id.trim().to_owned();
    if account_id.is_empty() {
        return Err("供应商网关账号不能为空".to_string());
    }

    let profile_dir = profile_dir.to_path_buf();
    let prepared_oauth = prepared_oauth.cloned();
    let runtime = tokio::runtime::Handle::current();
    codex_account::spawn_profile_write(move || {
        let profile_dir = profile_dir.as_path();
        let account = codex_account::load_account(&account_id)
            .ok_or_else(|| format!("供应商网关账号不存在: {}", account_id))?;
        let account = if codex_account::acp_source(&account).is_some() {
            acp_account_for_profile(profile_dir, &account)
        } else { account };
        let (collection, key, provider_gateway) =
            build_provider_gateway_collection_for_profile(profile_dir, &account)?;
        let Some(provider_gateway) = provider_gateway else {
            save_profile_takeover_backup(profile_dir, &key)?;
            runtime.block_on(write_local_access_profile_credentials(
                profile_dir, &collection, Some(&key), account.api_provider_name.as_deref(), prepared_oauth.as_ref(),
            ))?;
            return write_acp_instance_catalog(profile_dir, &account);
        };
        let model_slots = provider_model_slots_for_account(&account, &provider_gateway.upstream_models);
        save_profile_takeover_backup(profile_dir, &key)?;
        runtime.block_on(write_provider_gateway_profile_takeover_with_provider_name(
            profile_dir,
            &collection,
            &key,
            model_slots.is_empty() && account_requires_responses_compatibility_gateway(&account),
            account.api_provider_name.as_deref(),
            prepared_oauth.as_ref(),
        ))?;
        cleanup_provider_gateway_profile_model_overrides(profile_dir)?;
        backup_current_profile_model_before_provider_gateway(
            profile_dir,
            &model_slots
                .iter()
                .map(|slot| slot.client_model.clone())
                .collect::<Vec<_>>(),
        )?;
        if let Some(default_slot) = preferred_provider_gateway_slot(&account, &model_slots) {
            write_local_access_profile_model_override(profile_dir, &default_slot.client_model)?;
        }
        if !model_slots.is_empty() {
            write_provider_gateway_model_catalog_with_templates(
                profile_dir,
                &model_slots,
                official_catalog_json_for_provider_gateway(&account)?.as_deref(),
                Some(&account),
            )?;
        } else {
            codex_account::reapply_experimental_model_policy_if_enabled(profile_dir)?;
        }
        reapply_deepseek_profile_config_overrides(profile_dir, &account)?;
        prepare_provider_gateway_web_search(profile_dir, &account)?;
        if !crate::modules::codex_remote_service::is_known_account(&account)
            && model_slots.iter().any(|slot| codex_protocol::deepseek_model_template(&slot.upstream_model).is_some())
        {
            ensure_profile_max_reasoning_effort(profile_dir)?;
        }
        Ok(())
    })
    .await
    .map_err(|error| format!("准备实例供应商网关配置失败: {error}"))?
}

fn provider_gateway_sidecar_parent_pid(persistent_after_host_exit: bool) -> u32 {
    if persistent_after_host_exit {
        0
    } else {
        std::process::id()
    }
}

async fn stop_spawned_provider_gateway_sidecar(
    mut child: Child,
    mut task: tokio::task::JoinHandle<()>,
    bind_host: &str,
    port: u16,
) {
    match timeout(GATEWAY_SHUTDOWN_TIMEOUT, child.kill()).await {
        Ok(Ok(())) => {
            let _ = child.wait().await;
        }
        Ok(Err(error)) => logger::log_codex_api_warn(&format!(
            "[CodexLocalAccess][provider-gateway] 启动回滚停止 sidecar 失败: {}",
            error
        )),
        Err(_) => logger::log_codex_api_warn(
            "[CodexLocalAccess][provider-gateway] 启动回滚停止 sidecar 超时",
        ),
    }
    tokio::select! {
        result = &mut task => {
            let _ = result;
        }
        _ = tokio::time::sleep(GATEWAY_SHUTDOWN_TIMEOUT) => {
            task.abort();
        }
    }
    if let Err(error) = wait_for_gateway_port_release(bind_host, port).await {
        logger::log_codex_api_warn(&format!(
            "[CodexLocalAccess][provider-gateway] 启动回滚等待端口释放失败: bind={}:{} error={}",
            bind_host, port, error
        ));
    }
}

pub async fn stop_provider_gateways_for_profile(profile_dir: &Path) {
    let _guard = provider_gateway_lifecycle_lock().lock().await;
    stop_provider_gateways_for_profile_locked(profile_dir).await;
}

async fn stop_persisted_mixed_model_gateway(profile_dir: &Path) -> Option<GatewayBindEndpoint> {
    match stop_persisted_profile_writer_checked(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID).await {
        Ok(endpoint) => endpoint,
        Err(error) => {
            logger::log_codex_api_warn(&format!("[CodexLocalAccess][mixed-model-routing] {error}"));
            None
        }
    }
}

async fn stop_provider_gateways_for_profile_locked(profile_dir: &Path) {
    if let Err(error) = stop_provider_gateways_for_profile_checked(profile_dir).await {
        logger::log_codex_api_warn(&format!("[CodexLocalAccess][provider-gateway] {error}"));
    }
}

async fn stop_provider_gateways_for_profile_checked(profile_dir: &Path) -> Result<(), String> {
    let profile_prefix = format!("{}\n", normalize_profile_dir_key(profile_dir));
    let runtime_keys = {
        let runtimes = provider_gateway_runtime_store().lock().await;
        runtimes
            .keys()
            .filter(|key| key.starts_with(&profile_prefix))
            .cloned()
            .collect::<Vec<_>>()
    };
    for runtime_key in runtime_keys {
        let (endpoint, stopped) =
            stop_provider_gateway_runtime_checked(&runtime_key, "profile_restart").await;
        stopped?;
        if let Some(endpoint) = endpoint {
            wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await?;
        }
    }
    stop_persisted_profile_writer_checked(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID).await?;
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn has_running_persisted_mixed_model_gateway() -> bool {
    let default_running = crate::modules::codex_instance::load_default_settings()
        .ok()
        .zip(crate::modules::codex_instance::get_default_codex_home().ok())
        .is_some_and(|(settings, profile_dir)| {
            persisted_mixed_model_gateway_endpoint(&profile_dir)
                .ok()
                .flatten()
                .is_some()
                && crate::modules::process::resolve_codex_pid(settings.last_pid, None).is_some()
        });
    if default_running {
        return true;
    }
    crate::modules::codex_instance::load_instance_store()
        .ok()
        .is_some_and(|store| {
            store.instances.into_iter().any(|instance| {
                if persisted_mixed_model_gateway_endpoint(Path::new(&instance.user_data_dir))
                    .ok()
                    .flatten()
                    .is_none()
                {
                    return false;
                }
                let running = crate::modules::process::resolve_codex_pid(
                    instance.last_pid,
                    Some(&instance.user_data_dir),
                )
                .is_some();
                running
                    && persisted_mixed_model_gateway_endpoint(Path::new(&instance.user_data_dir))
                        .ok()
                        .flatten()
                        .is_some()
            })
        })
}

async fn stop_all_provider_gateways_for_app_shutdown(
    mut update_recovery: Option<&mut HashSet<String>>,
) -> Vec<GatewayBindEndpoint> {
    let _guard = provider_gateway_lifecycle_lock().lock().await;
    let mut preserve_mixed_profiles = HashSet::new();
    let mut configured_profiles = HashMap::new();
    if let Ok(default_settings) = crate::modules::codex_instance::load_default_settings() {
        if let Ok(profile_dir) = crate::modules::codex_instance::get_default_codex_home() {
            configured_profiles
                .insert(normalize_profile_dir_key(&profile_dir), profile_dir.clone());
        }
        if crate::modules::codex_instance::get_default_codex_home()
            .ok()
            .is_some_and(|dir| {
                persisted_mixed_model_gateway_endpoint(&dir)
                    .ok()
                    .flatten()
                    .is_some()
            })
            && crate::modules::process::resolve_codex_pid(default_settings.last_pid, None).is_some()
        {
            if let Ok(profile_dir) = crate::modules::codex_instance::get_default_codex_home() {
                preserve_mixed_profiles.insert(normalize_profile_dir_key(&profile_dir));
            }
        }
    }
    if let Ok(store) = crate::modules::codex_instance::load_instance_store() {
        for instance in store.instances {
            let profile_dir = PathBuf::from(&instance.user_data_dir);
            configured_profiles.insert(normalize_profile_dir_key(&profile_dir), profile_dir);
            let running =
                persisted_mixed_model_gateway_endpoint(Path::new(&instance.user_data_dir))
                    .ok()
                    .flatten()
                    .is_some()
                    && crate::modules::process::resolve_codex_pid(
                        instance.last_pid,
                        Some(&instance.user_data_dir),
                    )
                    .is_some();
            if running {
                preserve_mixed_profiles.insert(normalize_profile_dir_key(Path::new(
                    &instance.user_data_dir,
                )));
            }
        }
    }
    let runtime_keys = {
        let runtimes = provider_gateway_runtime_store().lock().await;
        runtimes
            .keys()
            .filter(|runtime_key| {
                let Some((profile_key, runtime_id)) = runtime_key.rsplit_once('\n') else {
                    return true;
                };
                let preserve = runtime_id == MIXED_MODEL_ROUTING_RUNTIME_ID
                    && preserve_mixed_profiles.contains(profile_key)
                    && runtimes.get(*runtime_key).is_none_or(|runtime| runtime.native_handle.is_none());
                if preserve {
                    logger::log_codex_api_info(&format!(
                        "[CodexLocalAccess][mixed-model-routing] Codex 仍在运行，应用退出后保留 sidecar: profile={}",
                        profile_key
                    ));
                }
                !preserve
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    if !runtime_keys.is_empty() {
        logger::log_codex_api_info(&format!(
            "[CodexLocalAccess][provider-gateway] 应用关闭前停止全部 sidecar: count={}",
            runtime_keys.len()
        ));
    }

    let mut endpoints = Vec::new();
    for runtime_key in runtime_keys {
        if let Some(endpoint) =
            stop_provider_gateway_runtime_for_reason(&runtime_key, "app_shutdown").await
        {
            if let Some(keys) = update_recovery.as_deref_mut() {
                keys.insert(runtime_key);
            }
            endpoints.push(endpoint);
        }
    }
    for (profile_key, profile_dir) in configured_profiles {
        if preserve_mixed_profiles.contains(&profile_key) {
            continue;
        }
        if let Some(endpoint) = stop_persisted_mixed_model_gateway(&profile_dir).await {
            endpoints.push(endpoint);
        }
    }
    endpoints
}

pub async fn mixed_model_gateway_runtime_is_healthy(profile_dir: &Path) -> bool {
    let runtime_key = provider_gateway_runtime_key(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID);
    let collection = {
        let mut runtimes = provider_gateway_runtime_store().lock().await;
        runtimes.get_mut(&runtime_key).and_then(|runtime| {
            let child_running = native_provider_runtime_alive(runtime);
            child_running.then(|| runtime.collection.clone()).flatten()
        })
    };
    if let Some(collection) = collection {
        if probe_sidecar_ready_once(&collection, Duration::from_millis(500))
            .await
            .is_ok()
        {
            return true;
        }
    }
    persisted_mixed_model_gateway_is_healthy(profile_dir).await
}

pub async fn mixed_model_gateway_runtime_is_managed(profile_dir: &Path) -> bool {
    let runtime_key = provider_gateway_runtime_key(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID);
    let mut runtimes = provider_gateway_runtime_store().lock().await;
    runtimes
        .get_mut(&runtime_key)
        .is_some_and(|runtime| native_provider_runtime_alive(runtime))
}

// Do not publish a new profile endpoint until the sidecar emits a valid ready event.
// The exact snapshot restores ordinary/bound OAuth profiles too, including existing takeovers.
async fn activate_provider_gateway_profile<
    T,
    Start,
    StartFuture,
    Publish,
    PublishFuture,
    Cleanup,
    CleanupFuture,
>(
    profile_dir: &Path,
    api_key: &str,
    start: Start,
    publish: Publish,
    cleanup: Cleanup,
) -> Result<T, String>
where
    Start: FnOnce() -> StartFuture,
    StartFuture: std::future::Future<Output = Result<T, String>>,
    Publish: FnOnce() -> PublishFuture,
    PublishFuture: std::future::Future<Output = Result<(), String>>,
    Cleanup: FnOnce(T) -> CleanupFuture,
    CleanupFuture: std::future::Future<Output = ()>,
{
    // Model caches can be large; snapshot/rollback file IO must not occupy the async runtime.
    let snapshot_dir = profile_dir.to_path_buf();
    let snapshot_key = api_key.to_string();
    let snapshot = tauri::async_runtime::spawn_blocking(move || {
        capture_mixed_model_profile_activation_snapshot(&snapshot_dir, &snapshot_key)
    })
    .await
    .map_err(|error| format!("准备供应商网关启动快照失败: {}", error))??;
    let started = start().await?;
    if let Err(error) = publish().await {
        cleanup(started).await;
        let rollback_dir = profile_dir.to_path_buf();
        let rollback_result = tauri::async_runtime::spawn_blocking(move || {
            restore_mixed_model_profile_activation_snapshot(&rollback_dir, snapshot)
        })
        .await
        .map_err(|error| format!("恢复供应商网关启动快照失败: {}", error))
        .and_then(|result| result);
        return match rollback_result {
            Ok(()) => Err(error),
            Err(rollback_error) => {
                Err(format!("{}; 启动失败回滚也失败: {}", error, rollback_error))
            }
        };
    }
    Ok(started)
}

pub(crate) fn profile_uses_provider_gateway_account(profile_dir: &Path, account_id: &str) -> bool {
    let Ok(Some(state)) = load_provider_gateway_profile_state(profile_dir, account_id) else {
        return false;
    };
    let Some(base_url) = codex_account::configured_provider_base_url(profile_dir) else {
        return false;
    };
    let Ok(url) = Url::parse(&base_url) else {
        return false;
    };
    state.port.is_some()
        && url.port() == state.port
        && url.host_str().is_some_and(is_loopback_http_host)
}

pub async fn ensure_provider_gateway_for_dir(
    profile_dir: &Path,
    account_id: &str,
) -> Result<(), String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err("供应商网关账号不能为空".to_string());
    }

    let mut account = codex_account::load_account(account_id)
        .ok_or_else(|| format!("供应商网关账号不存在: {}", account_id))?;
    super::codex_provider_discovered_models::apply_cached(profile_dir, &mut account).await?;
    ensure_provider_gateway_for_account(profile_dir, &account).await
}

pub(crate) async fn ensure_provider_gateway_for_account(
    profile_dir: &Path,
    account: &CodexAccount,
) -> Result<(), String> {
    let _guard = provider_gateway_lifecycle_lock().lock().await;
    let account_id = account.id.as_str();
    // 持久端口可能已被其它实例/进程占用：先放弃该端口，下面的构建会重新分配一个空闲端口，
    // 避免带着冲突端口启动 sidecar 失败后，后续每次尝试都继续失败。
    stop_profile_writer_before_port_reassignment(profile_dir, account_id).await?;
    release_occupied_provider_gateway_profile_port(profile_dir, account_id).await;
    let scoped;
    let account = if codex_account::acp_source(account).is_some() {
        scoped = acp_account_for_profile(profile_dir,account);
        &scoped
    } else { account };
    let (collection, key, provider_gateway) =
        build_provider_gateway_collection_for_profile(profile_dir, account)?;
    let model_slots = provider_gateway.map(|gateway| provider_model_slots_for_account(account,&gateway.upstream_models)).unwrap_or_default();
    let runtime_key = provider_gateway_runtime_key(profile_dir, account_id);
    let (endpoint, stopped) =
        stop_provider_gateway_runtime_checked(&runtime_key, "configuration_rebuild").await;
    stopped?;
    if let Some(endpoint) = endpoint {
        wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await?;
    }

    native_ensure_provider_profile(profile_dir, account, collection, &key, &model_slots).await
}

pub async fn ensure_mixed_model_gateway_for_dir(
    profile_dir: &Path,
    oauth_account_id: &str,
    routing: &CodexInstanceModelRouting,
) -> Result<(), String> {
    ensure_mixed_model_gateway_for_dir_if_current(profile_dir, oauth_account_id, routing, || true)
        .await
}

pub(crate) async fn fallback_mixed_model_gateway_if_current(
    profile_dir: &Path,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    let _guard = provider_gateway_lifecycle_lock().lock().await;
    if !is_current() {
        return Ok(());
    }
    stop_provider_gateways_for_profile_locked(profile_dir).await;
    if !is_current() {
        return Ok(());
    }
    restore_mixed_model_gateway_profile(profile_dir)?;
    cleanup_provider_gateway_profile_model_overrides(profile_dir)
}

pub(crate) async fn ensure_mixed_model_gateway_for_dir_if_current(
    profile_dir: &Path,
    oauth_account_id: &str,
    routing: &CodexInstanceModelRouting,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    if !routing.enabled || !is_current() {
        return Ok(());
    }
    let oauth_account_id = oauth_account_id.trim();
    if oauth_account_id.is_empty() {
        return Err("混合模型路由缺少 OAuth 订阅账号".to_string());
    }

    let oauth_account = validate_local_access_bound_oauth_account(oauth_account_id)?;
    let routing = validate_mixed_model_routing_config(Some(oauth_account_id), routing)?;
    let _guard = provider_gateway_lifecycle_lock().lock().await;
    if !is_current() {
        return Ok(());
    }
    // 混合模型路由的端口同样按 profile 持久化：被其它进程占用时先放弃，
    // 让下面的构建重新分配一个空闲端口，而不是直接以 bind 失败告终。
    stop_profile_writer_before_port_reassignment(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)
        .await?;
    release_occupied_provider_gateway_profile_port(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID)
        .await;
    let (collection, key) =
        build_mixed_model_gateway_collection_for_profile(profile_dir, &oauth_account, &routing)?;
    stop_provider_gateways_for_profile_checked(profile_dir).await?;
    if !is_current() {
        return Ok(());
    }
    let runtime_key = provider_gateway_runtime_key(profile_dir, MIXED_MODEL_ROUTING_RUNTIME_ID);

    native_ensure_mixed_profile(profile_dir, &oauth_account.id, collection, &key, &routing, is_current).await
}

pub async fn ensure_bound_oauth_local_gateway_for_dir(
    profile_dir: &Path,
    account_id: &str,
) -> Result<(), String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err("绑定 OAuth 本地网关账号不能为空".to_string());
    }

    let _guard = provider_gateway_lifecycle_lock().lock().await;
    let account = codex_account::load_account(account_id)
        .ok_or_else(|| format!("绑定 OAuth 本地网关账号不存在: {}", account_id))?;
    // 同 provider gateway：持久端口被其它进程占用时先放弃，改用新的空闲端口。
    stop_profile_writer_before_port_reassignment(profile_dir, account_id).await?;
    release_occupied_provider_gateway_profile_port(profile_dir, account_id).await;
    let (collection, key) =
        build_bound_oauth_local_gateway_collection_for_profile(profile_dir, &account)?;
    let runtime_key = provider_gateway_runtime_key(profile_dir, account_id);
    let (endpoint, stopped) =
        stop_provider_gateway_runtime_checked(&runtime_key, "configuration_rebuild").await;
    stopped?;
    if let Some(endpoint) = endpoint {
        wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await?;
    }

    native_ensure_bound_profile(profile_dir, &account, collection, &key).await
}

include!("codex_local_access_grok_auth_sync.rs");

/// Also used after source-account deletion: unavailable credentials are removed from every
/// active auth directory before the delete command reports success. Keep provider settings so
/// users can remove the orphan member or reauthorize the source account without losing them.
pub async fn sync_grok_upstream_auth_files(grok_account_id: String) -> Result<(), String> {
    let result =
        sync_grok_upstream_auth_files_once(grok_account_id.clone(), GROK_AUTH_SYNC_LOCK_TIMEOUT)
            .await;
    if result.is_err() {
        // Deletion still reports revocation failure, but cleanup must not depend on a user retry.
        sync_grok_upstream_auth_files_in_background(grok_account_id);
    }
    result
}

async fn sync_grok_upstream_auth_files_once(
    grok_account_id: String,
    lock_timeout: Duration,
) -> Result<(), String> {
    let grok_account_id = grok_account_id.trim().to_string();
    if grok_account_id.is_empty() {
        return Ok(());
    }
    // A gateway may already have prepared its auth file but not entered the runtime store yet.
    // Snapshot only after such launches complete; do not hold the runtime-state lock during I/O.
    let _lifecycle = tokio::time::timeout(lock_timeout, provider_gateway_lifecycle_lock().lock())
        .await
        .map_err(|_| "等待 Grok 网关凭据同步超时，请重试".to_string())?;
    let mut targets = {
        let runtimes = provider_gateway_runtime_store().lock().await;
        runtimes
            .values()
            .filter_map(|runtime| Some((runtime.collection.clone()?, runtime.sidecar_dir.clone()?)))
            .collect::<Vec<_>>()
    };
    let global_collection = gateway_runtime().lock().await.collection.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut errors = Vec::new();
        match local_access_sidecar_dir() {
            Ok(base_dir) => {
                if let Some(collection) = global_collection {
                    targets.push((collection, base_dir.clone()));
                }
                match load_collection_from_disk() {
                    Ok(Some(collection)) => targets.push((collection, base_dir)),
                    Ok(None) => {}
                    Err(error) => errors.push(error),
                }
            }
            Err(error) => errors.push(error),
        }
        for (collection, sidecar_dir) in targets {
            for account_id in effective_sidecar_account_ids(&collection) {
                let path = sidecar_auths_dir(&sidecar_dir)
                    .join(codex_account::grok_sidecar_auth_file_name(&account_id));
                let Some(account) = codex_account::load_account(&account_id) else {
                    // Do not report successful revocation if a persisted proxy cannot be read
                    // while its runtime xAI credential still exists.
                    match path.try_exists() {
                        Ok(false) => {}
                        Ok(true) => errors.push(format!(
                            "无法读取 Grok 供应商账号以同步凭据: {}",
                            account_id
                        )),
                        Err(error) => errors.push(format!(
                            "读取 Grok sidecar 凭据失败: {}: {}",
                            path.display(),
                            error
                        )),
                    }
                    continue;
                };
                if !codex_account::is_grok_upstream_provider(&account) {
                    continue;
                }
                if account.upstream_grok_account_id.as_deref().map(str::trim)
                    != Some(grok_account_id.as_str())
                {
                    continue;
                }
                match path.try_exists() {
                    Ok(false) => continue,
                    Ok(true) => {}
                    Err(error) => {
                        errors.push(format!(
                            "读取 Grok sidecar 凭据失败: {}: {}",
                            path.display(),
                            error
                        ));
                        continue;
                    }
                };
                let default_proxy_url = sidecar_effective_proxy_signature(&collection)
                    .ok()
                    .and_then(|signature| signature.proxy_url);
                let grok_proxy_url =
                    match sidecar_proxy_url_for_account(&account, default_proxy_url.as_deref()) {
                        Ok(proxy_url) => proxy_url,
                        Err(error) => {
                            errors.push(error);
                            continue;
                        }
                    };
                if let Err(error) =
                    prepare_grok_sidecar_auth_file(&account, &path, grok_proxy_url.as_deref())
                {
                    errors.push(error);
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    })
    .await
    .map_err(|error| format!("同步 Grok sidecar 凭据任务失败: {}", error))?
}

pub fn reload_provider_gateway_for_profile_in_background(
    profile_dir: PathBuf,
    account_id: String,
    reason: &'static str,
) {
    let account_id = account_id.trim().to_string();
    if account_id.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let runtime_key = provider_gateway_runtime_key(&profile_dir, &account_id);
        let is_running = {
            let runtimes = provider_gateway_runtime_store().lock().await;
            runtimes.contains_key(&runtime_key)
        };
        if !is_running {
            return;
        }
        let result = match codex_account::load_account(&account_id) {
            Some(account) if account_requires_provider_gateway(&account) => {
                ensure_provider_gateway_for_dir(&profile_dir, &account_id).await
            }
            Some(account) if account_requires_bound_oauth_local_gateway(&account) => {
                ensure_bound_oauth_local_gateway_for_dir(&profile_dir, &account_id).await
            }
            Some(_) => Ok(()),
            None => Err(format!("账号不存在: {}", account_id)),
        };
        match result {
            Ok(()) => logger::log_codex_api_info(&format!(
                "[CodexLocalAccess][provider-gateway] sidecar 重载完成: reason={}, profile={}, account_id={}",
                reason,
                profile_dir.display(),
                account_id
            )),
            Err(error) => logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess][provider-gateway] sidecar 重载失败: reason={}, profile={}, account_id={}, error={}",
                reason,
                profile_dir.display(),
                account_id,
                error
            )),
        }
    });
}

#[cfg(test)]
mod provider_catalog_reasoning_tests {
    use super::*;

    const ASTRA: &str = "gpt-6.3-astra";

    fn slot(client: &str, upstream: &str) -> ProviderGatewayModelSlot {
        ProviderGatewayModelSlot {
            client_model: client.into(),
            upstream_model: upstream.into(),
        }
    }

    fn render(client: &str, upstream: &str) -> Value {
        let text = build_provider_model_catalog_json(&[slot(client, upstream)]).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn provider_windows_follow_the_upstream_without_changing_the_client_id() {
        for (client, upstream, window, max) in [
            (ASTRA, ASTRA, 272_000, 872_000),
            ("gpt-5.6-luna", ASTRA, 272_000, 872_000),
            ("gpt-5.6-sol", "gpt-6.2-sol", 500_000, 872_000),
            ("gpt-5.6-sol", "vendor/gpt-6.3-astra", 128_000, 128_000),
            ("gpt-5.6-sol", "gpt-6.3-astra-preview", 128_000, 128_000),
        ] {
            let slots = [slot(client, upstream)];
            let raw = build_provider_model_catalog_json(&slots).unwrap();
            let text =
                decorate_catalog_context_windows(&raw, &slots, &HashMap::new(), None, None).unwrap();
            let catalog: Value = serde_json::from_str(&text).unwrap();
            let row = &catalog["models"][0];
            assert_eq!(row["slug"], client);
            assert_eq!(row["display_name"], upstream);
            assert_eq!(row["context_window"], window, "{upstream}");
            assert_eq!(row["max_context_window"], max, "{upstream}");
            assert_eq!(
                row["auto_compact_token_limit"],
                window * 9 / 10,
                "{upstream}"
            );
        }
    }

    #[test]
    fn provider_windows_keep_explicit_limits_and_refresh_old_disk_catalog_on_activation() {
        let profile = tempfile::tempdir().unwrap();
        let path = profile.path().join(CODEX_PROVIDER_MODEL_CATALOG_FILE);
        let slots = [slot("gpt-5.6-luna", ASTRA)];
        let raw = build_provider_model_catalog_json(&slots).unwrap();
        for (explicit, expected) in [
            (HashMap::new(), 160_000),
            (HashMap::from([(ASTRA.to_owned(), 128_000)]), 128_000),
            (
                HashMap::from([("gpt-5.6-luna".to_owned(), 200_000)]),
                200_000,
            ),
        ] {
            let text =
                decorate_catalog_context_windows(&raw, &slots, &explicit, Some(160_000), None).unwrap();
            let catalog: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(catalog["models"][0]["context_window"], expected);
            assert_eq!(
                catalog["models"][0]["auto_compact_token_limit"],
                expected * 9 / 10
            );
        }
        let old =
            decorate_catalog_context_windows(&raw, &slots, &HashMap::new(), Some(128_000), None).unwrap();
        let cache = profile.path().join(CODEX_MODEL_CACHE_FILE);
        std::fs::write(&cache, &old).unwrap();
        std::fs::write(&path, old).unwrap();
        crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)
            .unwrap();
        for _ in 0..2 {
            write_provider_gateway_model_catalog(profile.path(), &slots).unwrap();
            assert!(!cache.exists());
            let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(saved["models"][0]["context_window"], 272_000);
            assert_eq!(saved["models"][0]["auto_compact_token_limit"], 244_800);
            assert!(!codex_account::rebuild_stale_managed_model_catalog(profile.path()).unwrap());
        }
    }

    #[test]
    fn provider_windows_match_the_native_models_endpoint_for_chat_shells() {
        let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["chat"],
            "createdAt": 1, "updatedAt": 1
        }))
        .unwrap();
        let mut account = CodexAccount::new_api_key(
            "chat".into(),
            "fixture@example.invalid".into(),
            "chat-search-test".into(),
            CodexApiProviderMode::Custom,
            Some("http://127.0.0.1:1/v1".into()),
            None,
            None,
            vec![ASTRA.into()],
        );
        account.api_wire_api = Some("chat_completions".into());
        let mut key = build_local_access_api_key(None);
        key.provider_gateway = Some(
            serde_json::from_value(json!({
                "apiKey": "chat-search-test", "baseUrl": "http://127.0.0.1:1/v1",
                "upstreamModel": ASTRA, "wireApi": "chat_completions"
            }))
            .unwrap(),
        );
        let slots = allocate_provider_model_slots(&account.api_model_catalog);
        apply_provider_gateway_model_slots(&mut pool, slots.clone());
        let profile = tempfile::tempdir().unwrap();
        for (window, search) in [(272_000, false), (272_000, true), (128_000, true)] {
            crate::modules::codex_provider_tool_search::fixture(
                "http://127.0.0.1:1/v1", "chat-search-test", "chat_completions",
                json!({"data":[{"id":ASTRA, "supports_search_tool":search}]}),
            );
            if window == 128_000 {
                account
                    .api_model_context_windows
                    .insert(ASTRA.into(), window);
            }
            let text =
                render_provider_gateway_model_catalog(profile.path(), &slots, None, Some(&account))
                    .unwrap();
            let disk: Value = serde_json::from_str(&text).unwrap();
            let live = native_catalog(&pool, Some(&key), std::slice::from_ref(&account)).unwrap();
            let shell = &slots[0].client_model;
            let row = live["models"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["slug"] == shell.as_str())
                .unwrap();
            for entry in [row, &disk["models"][0]] {
                assert_eq!(entry["context_window"], window);
                assert_eq!(entry["max_context_window"], if window == 272_000 { 872_000 } else { window });
                assert_eq!(entry["auto_compact_token_limit"], window * 9 / 10);
                assert_eq!(entry["supports_search_tool"], search);
            }
        }
        account.api_wire_api = Some("responses".into());
        key.provider_gateway.as_mut().unwrap().wire_api = Some("responses".into());
        for (setting, supports_search, mode) in [
            (None, false, "direct"),
            (Some("search"), true, "direct"),
            (Some("code_mode_only"), true, "code_mode_only"),
            (None, false, "direct"),
        ] {
            account.api_responses_tools = setting.map(str::to_owned);
            let disk: Value = serde_json::from_str(
                &render_provider_gateway_model_catalog(profile.path(), &slots, None, Some(&account)).unwrap()
            ).unwrap();
            let live = native_catalog(&pool, Some(&key), std::slice::from_ref(&account)).unwrap();
            for catalog in [&disk, &live] {
                let row = catalog["models"].as_array().unwrap().iter()
                    .find(|row| row["slug"] == slots[0].client_model).unwrap();
                assert_eq!(row["supports_search_tool"], supports_search);
                assert_eq!(row["tool_mode"], mode);
            }
        }
    }

    #[test]
    fn mapped_astra_uses_its_own_reasoning_levels_and_keeps_the_shell() {
        let template = codex_protocol::known_codex_model_template(ASTRA).unwrap();
        assert!(template["supported_reasoning_levels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|level| level["effort"] == "persistent"));

        for client in ["gpt-5.6-luna", "gpt-5.6-terra"] {
            let catalog = render(client, ASTRA);
            let model = &catalog["models"][0];
            assert_eq!(model["slug"], client);
            assert_eq!(model["display_name"], ASTRA);
            assert_eq!(model["description"], ASTRA);
            assert_eq!(model["visibility"], "list");
            for field in ["supported_reasoning_levels", "default_reasoning_level"] {
                assert_eq!(model[field], template[field], "{client}: {field}");
            }
            let original = render(client, client);
            for field in ["priority", "context_window", "service_tiers", "tool_mode"] {
                assert_eq!(model[field], original["models"][0][field], "{field}");
            }
            assert_eq!(catalog["models"][1], original["models"][1]);
        }
    }

    #[test]
    fn namespaced_gpt_uses_upstream_instructions_without_changing_the_wire_id() {
        let upstream = "渠道/gpt-6.3-astra";
        let astra = codex_protocol::known_codex_model_template(ASTRA).unwrap();
        let slot = allocate_provider_model_slots(&[upstream.into()]).remove(0);
        assert_eq!(slot.upstream_model, upstream);
        for client in [upstream, slot.client_model.as_str()] {
            let catalog = render(client, upstream);
            let row = &catalog["models"][0];
            assert_eq!(row["slug"], client);
            assert_eq!(row["display_name"], upstream);
            for field in ["base_instructions", "model_messages"] {
                assert!(row.get(field) == astra.get(field), "wrong {field} for {client}");
            }
        }
        for other in ["vendor/gpt-6.3-astra-preview", "vendor/nested/gpt-6.3-astra"] {
            let row = render(other, other);
            assert!(row["models"][0]["model_messages"] != astra["model_messages"]);
        }
    }

    #[test]
    fn other_upstreams_do_not_inherit_astra_reasoning() {
        let client = "gpt-5.6-terra";
        let shell = render(client, client);
        for upstream in ["gpt-6.3-astra-preview", "vendor/gpt-6.3-astra", "custom"] {
            let catalog = render(client, upstream);
            for field in ["supported_reasoning_levels", "default_reasoning_level"] {
                assert_eq!(catalog["models"][0][field], shell["models"][0][field]);
            }
        }
        let luna = render(client, "gpt-6-luna");
        let template = codex_protocol::known_codex_model_template("gpt-6-luna").unwrap();
        assert_eq!(
            luna["models"][0]["supported_reasoning_levels"],
            template["supported_reasoning_levels"]
        );
    }

    #[test]
    fn explicit_provider_reasoning_limits_take_precedence() {
        let client = "gpt-5.6-luna";
        let levels = json!([{"effort":"high","description":"Provider high"}]);
        let official = json!({"models":[{
            "slug": ASTRA, "supported_reasoning_levels": levels,
            "default_reasoning_level": "high"
        }]});
        let text = build_official_template_mapped_catalog_json(
            &[slot(client, ASTRA)],
            &official.to_string(),
        )
        .unwrap();
        let catalog: Value = serde_json::from_str(&text).unwrap();
        let model = &catalog["models"][0];
        assert_eq!(model["slug"], client);
        assert_eq!(model["supported_reasoning_levels"], levels);
        assert_eq!(model["default_reasoning_level"], "high");
    }

    #[test]
    fn startup_keeps_the_last_provider_mapping_on_disk() {
        let profile = tempfile::tempdir().unwrap();
        for (client, upstream) in [
            ("gpt-5.6-luna", ASTRA),
            ("gpt-5.6-terra", ASTRA),
            ("gpt-5.6-terra", "gpt-6-luna"),
        ] {
            write_provider_gateway_model_catalog(profile.path(), &[slot(client, upstream)])
                .unwrap();
            assert!(!codex_account::rebuild_stale_managed_model_catalog(profile.path()).unwrap());
            let file = profile.path().join(CODEX_PROVIDER_MODEL_CATALOG_FILE);
            let catalog: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            let model = &catalog["models"][0];
            assert_eq!(model["slug"], client);
            assert_eq!(model["display_name"], upstream);
            let template = codex_protocol::known_codex_model_template(upstream).unwrap();
            for field in ["supported_reasoning_levels", "default_reasoning_level"] {
                assert_eq!(model[field], template[field], "{upstream}: {field}");
            }
        }
    }
}
