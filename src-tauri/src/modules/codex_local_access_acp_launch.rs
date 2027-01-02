// Source accounts live in their own stores. The Codex account is a stable
// reference. A profile's preferences and gateway belong to that instance.
pub use crate::models::codex_local_access::AcpLaunchSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AcpLaunchPlatform {
    Workbuddy,
    Antigravity,
}

impl AcpLaunchPlatform {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Workbuddy => "CodeBuddy CLI",
            Self::Antigravity => "Antigravity",
        }
    }
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Workbuddy => "workbuddy",
            Self::Antigravity => "antigravity",
        }
    }
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Workbuddy => "workbuddy_acp",
            Self::Antigravity => "antigravity_acp",
        }
    }
    fn source_prefix(self) -> &'static str {
        match self {
            Self::Workbuddy => WORKBUDDY_ACP_SOURCE_PREFIX,
            Self::Antigravity => ANTIGRAVITY_ACP_SOURCE_PREFIX,
        }
    }
    fn model_prefix(self) -> &'static str {
        match self {
            Self::Workbuddy => WORKBUDDY_ACP_PREFIX,
            Self::Antigravity => ANTIGRAVITY_ACP_PREFIX,
        }
    }
    pub(crate) fn account_id(self, source: &str) -> String {
        format!(
            "codex_{}_{:x}",
            self.slug(),
            md5::compute(source.trim().as_bytes())
        )
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpLaunchPreview {
    models: Vec<AcpPoolModel>,
    settings: AcpLaunchSettings,
}

fn acp_profile_key(profile: &Path) -> String {
    let key = normalize_profile_dir_key(profile);
    if key == normalize_profile_dir_key(&codex_account::get_codex_home()) {
        "default".into()
    } else {
        workbuddy_delegate_hash(&key)
    }
}

fn acp_instance_preferences(account: &CodexAccount, profile: &Path) -> AcpLaunchSettings {
    let key = acp_profile_key(profile);
    account
        .acp_launch_settings
        .get(&key)
        .cloned()
        .unwrap_or_else(|| {
            if key != "default" {
                AcpLaunchSettings::default()
            } else {
                AcpLaunchSettings {
                    oauth_account_id: account.bound_oauth_account_id.clone(),
                    image_account_ids: account.api_image_generation_account_ids.clone(),
                    image_account_models: account.api_image_generation_account_models.clone(),
                    ..Default::default()
                }
            }
        })
}

pub(crate) fn profile_binding_oauth(binding: Option<&str>, profile: &Path) -> Option<String> {
    if let Some(id) = binding {
        let id = crate::modules::codex_instance::parse_provider_gateway_bind_account_id(id)
            .unwrap_or_else(|| id.to_owned());
        if id.starts_with("codex_workbuddy_") || id.starts_with("codex_antigravity_") {
            if let Some(account) = codex_account::load_account(&id) {
                return acp_instance_preferences(&account, profile).oauth_account_id;
            }
        }
    }
    codex_account::oauth_account_id_for_runtime_binding(binding).or_else(|| {
        binding
            .is_none()
            .then(|| codex_account::oauth_account_id_for_runtime_dir(profile))
            .flatten()
    })
}

pub(crate) fn release_detached_acp_gateways(detached: Vec<(PathBuf, String)>) {
    tauri::async_runtime::spawn(async move {
        let _guard = provider_gateway_lifecycle_lock().lock().await;
        for (profile, id) in detached {
            let runtime_key = provider_gateway_runtime_key(&profile, &id);
            if codex_account::load_account(&id).is_some() {
                continue;
            }
            if let Some(endpoint) = stop_provider_gateway_runtime(&runtime_key).await {
                let _ = wait_for_gateway_port_release(&endpoint.bind_host, endpoint.port).await;
            }
            clear_instance_gateway_profile_state(&profile, &id);
            set_instance_gateway_recovery_error(&runtime_key, None);
            acp_catalog_cache()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        }
    });
}

type AcpCatalogCell = std::sync::Arc<tokio::sync::OnceCell<Vec<AcpPoolModel>>>;
#[derive(Default)]
struct AcpCatalogSlot {
    current: AcpCatalogCell,
    previous: Option<Vec<AcpPoolModel>>,
}

impl AcpCatalogSlot {
    fn begin_refresh(&mut self) -> AcpCatalogCell {
        // Keep the last usable result while refreshing, including before the first save.
        if let Some(models) = self.current.get() {
            self.previous = Some(models.clone());
            self.current = Default::default();
        }
        self.current.clone()
    }

    fn models(&self) -> Option<&Vec<AcpPoolModel>> {
        self.current.get().or(self.previous.as_ref())
    }
}

fn acp_catalog_cache() -> &'static std::sync::Mutex<HashMap<String, AcpCatalogSlot>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, AcpCatalogSlot>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn cached_acp_models(id: &str, account: Option<&CodexAccount>) -> Vec<AcpPoolModel> {
    acp_catalog_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
        .and_then(|slot| slot.models().cloned())
        .or_else(|| account.map(|a| a.acp_models.clone()))
        .unwrap_or_default()
}

pub async fn refresh_acp_models(
    platform: AcpLaunchPlatform,
    source_id: String,
) -> Result<Vec<AcpPoolModel>, String> {
    let id = platform.account_id(&source_id);
    let cell = {
        let mut cache = acp_catalog_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        cache.entry(id).or_default().begin_refresh()
    };
    let models = cell
        .get_or_try_init(|| async {
            let models = discover_acp_desktop_models(platform, &source_id).await?;
            if models.is_empty() {
                return Err("ACP_LAUNCH_NO_MODELS".to_owned());
            }
            Ok::<_, String>(models)
        })
        .await?;
    acp_windows::warm().await;
    let mut display = acp_desktop_display_models(platform, models.clone());
    acp_windows::apply(&format!("{}{source_id}", platform.source_prefix()), &mut display);
    Ok(display)
}

fn check_acp_login(platform: AcpLaunchPlatform, id: &str) -> Result<(), String> {
    if platform == AcpLaunchPlatform::Workbuddy {
        let login = native_api::workbuddy_cli::accounts::get(id);
        if login.is_none_or(|a| a.needs_login) {
            return Err("workbuddy_cli_login_required".into());
        }
    }
    Ok(())
}

pub async fn acp_preview(
    platform: AcpLaunchPlatform,
    source_id: String,
    instance_id: String,
) -> Result<AcpLaunchPreview, String> {
    tokio::task::spawn_blocking(move || {
        check_acp_login(platform, &source_id)?;
        let id = platform.account_id(&source_id);
        let account = codex_account::load_account(&id);
        let dir = crate::modules::codex_instance::profile_dir_for_instance(&instance_id)?;
        let settings = account
            .as_ref()
            .map(|a| acp_instance_preferences(a, &dir))
            .unwrap_or_default();
        let mut models = cached_acp_models(&id, account.as_ref());
        acp_windows::restore();
        acp_windows::apply(&format!("{}{source_id}", platform.source_prefix()), &mut models);
        Ok(AcpLaunchPreview {
            settings,
            models: acp_desktop_display_models(platform, models),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

pub async fn save_acp_launch(
    platform: AcpLaunchPlatform,
    source_id: String,
    instance_id: String,
    mut settings: AcpLaunchSettings,
    launch_cli: bool,
) -> Result<CodexAccount, String> {
    tokio::task::spawn_blocking(move || {
        check_acp_login(platform, &source_id)?;
        let profile = crate::modules::codex_instance::profile_dir_for_instance(&instance_id)?;
        settings.working_dir = acp_working_directory(settings.working_dir, launch_cli)?;
        let id = platform.account_id(&source_id);
        let account = codex_account::load_account(&id);
        let models = cached_acp_models(&id, account.as_ref());
        let mut visible = acp_desktop_display_models(platform, models.clone());
        retain_acp_launch_models(&mut visible, settings.visible_model_ids.as_deref());
        let selected = visible
            .iter()
            .find(|m| Some(&m.id) == settings.model_id.as_ref())
            .or_else(|| {
                if settings.model_id.is_none() || settings.visible_model_ids.is_some() {
                    visible.first()
                } else {
                    None
                }
            })
            .ok_or("ACP_LAUNCH_MODEL_CHANGED")?;
        settings.model_id = Some(selected.id.clone());
        if !settings
            .reasoning_effort
            .as_ref()
            .is_some_and(|effort| selected.reasoning_efforts.contains(effort))
        {
            settings.reasoning_effort = selected.default_reasoning_effort.clone();
        }
        if let Some(id) = settings.oauth_account_id.as_deref() {
            validate_local_access_bound_oauth_account(id)?;
        }
        settings
            .image_account_models
            .retain(|id, _| settings.image_account_ids.contains(id));
        codex_account::upsert_acp_account(
            platform,
            &source_id,
            models,
            Some((acp_profile_key(&profile), settings)),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

fn retain_acp_launch_models(models: &mut Vec<AcpPoolModel>, visible_ids: Option<&[String]>) {
    if let Some(ids) = visible_ids {
        // A withdrawn set should not strand an instance after an upstream change.
        if models.iter().any(|model| ids.contains(&model.id)) {
            models.retain(|model| ids.contains(&model.id));
        }
    }
}

fn acp_working_directory(input: Option<String>, launch_cli: bool) -> Result<Option<String>, String> {
    let directory = input.filter(|path| !path.trim().is_empty());
    if launch_cli && directory.as_ref().is_some_and(|path| !Path::new(path).is_dir()) {
        return Err("ACP_LAUNCH_INVALID_DIRECTORY".into());
    }
    Ok(directory)
}

#[cfg(test)]
#[test]
fn acp_working_directory_allows_empty_or_existing_folders() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().to_string_lossy().into_owned();
    assert_eq!(acp_working_directory(Some(folder.clone()), true), Ok(Some(folder)));
    assert_eq!(acp_working_directory(Some(" ".into()), true), Ok(None));
    let file = root.path().join("file");
    std::fs::write(&file, "fixture").unwrap();
    for path in [file, root.path().join("missing")] {
        let saved = Some(path.to_string_lossy().into_owned());
        assert_eq!(acp_working_directory(saved.clone(), false), Ok(saved.clone()));
        assert_eq!(acp_working_directory(saved, true), Err("ACP_LAUNCH_INVALID_DIRECTORY".into()));
    }
}

// Apply only the settings for the selected home. The account kept in the
// store stays independent of other running clients using the same source.
fn acp_account_for_profile(profile: &Path, account: &CodexAccount) -> CodexAccount {
    let mut copy = account.clone();
    let options = acp_instance_preferences(account, profile);
    copy.bound_oauth_account_id = options.oauth_account_id;
    copy.api_image_generation_account_ids = options.image_account_ids;
    copy.api_image_generation_account_models = options.image_account_models;
    copy
}

fn configure_acp_listener(
    collection: &mut CodexLocalAccessCollection,
    account: &CodexAccount,
    key: &str,
) -> Result<(), String> {
    let (platform, source) =
        codex_account::acp_source(account).ok_or("ACP_LAUNCH_PROFILE_OUTDATED")?;
    let models = &account.acp_models;
    let model = models.first().ok_or("ACP_LAUNCH_NO_MODELS")?;
    let config = CodexLocalAccessWorkbuddyDelegate {
        provider_account_id: format!("{}{source}", platform.source_prefix()),
        public_model: format!("{}{}", platform.model_prefix(), model.id),
        model_id: model.id.clone(),
        reasoning_effort: model.default_reasoning_effort.clone().unwrap_or_default(),
    };
    let mut grant = build_local_access_api_key(Some(platform.name()));
    grant.id = provider_gateway_api_key_id(&account.id);
    grant.key = key.into();
    grant.inherit_account_pool = Some(false);
    grant.account_ids = vec![config.provider_account_id.clone()];
    grant.allowed_models = models
        .iter()
        .map(|m| format!("{}{}", platform.model_prefix(), m.id))
        .collect();
    grant.acp_desktop_catalog = Some(AcpDesktopCatalog {
        revision: 1,
        models: models.clone(),
    });
    grant.workbuddy_delegate = Some(config);
    collection.api_key = key.into();
    collection.api_keys = vec![grant];
    collection.model_aliases.clear();
    collection.excluded_models.clear();
    collection.session_identity_mapping_enabled = false;
    collection.responses_websockets_enabled = false;
    if collection.image_generation_account_ids.is_empty() {
        collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Disabled;
    }
    Ok(())
}

fn render_acp_catalog(
    platform: AcpLaunchPlatform,
    models: Vec<AcpPoolModel>,
    settings: &AcpLaunchSettings,
    images: bool,
) -> Result<(Value, String), String> {
    let mut models = acp_desktop_display_models(platform, models);
    retain_acp_launch_models(&mut models, settings.visible_model_ids.as_deref());
    let index = models
        .iter()
        .position(|m| Some(&m.id) == settings.model_id.as_ref())
        .unwrap_or(0);
    let selected = models.get_mut(index).ok_or("ACP_LAUNCH_NO_MODELS")?;
    if Some(&selected.id) == settings.model_id.as_ref() {
        if let Some(effort) = settings
            .reasoning_effort
            .as_ref()
            .filter(|v| selected.reasoning_efforts.contains(v))
        {
            selected.default_reasoning_effort = Some(effort.clone());
        }
    }
    let slug = format!("{}{}", platform.model_prefix(), selected.id);
    let mut catalog = acp_desktop_model_catalog(platform.model_prefix(), &models);
    if let Some(entries) = catalog["models"].as_array_mut() {
        for model in entries {
            model["supports_image_generation"] = json!(images);
        }
    }
    Ok((catalog, slug))
}

fn write_acp_instance_catalog(profile: &Path, account: &CodexAccount) -> Result<(), String> {
    let (platform, source) = codex_account::acp_source(account).ok_or("ACP_LAUNCH_PROFILE_OUTDATED")?;
    let settings = acp_instance_preferences(account, profile);
    let mut models = account.acp_models.clone();
    acp_windows::restore();
    acp_windows::apply(&format!("{}{source}", platform.source_prefix()), &mut models);
    let (mut catalog, slug) = render_acp_catalog(
        platform,
        models,
        &settings,
        !settings.image_account_ids.is_empty(),
    )?;
    if codex_account::has_saved_experimental_model_definitions(profile) {
        let overrides = codex_account::read_enabled_profile_model_definitions(profile)?;
        codex_account::apply_model_context_config_to_catalog(&mut catalog, &overrides);
    }
    let catalog_path = profile.join(CODEX_PROVIDER_MODEL_CATALOG_FILE);
    let model_ids = account
        .acp_models
        .iter()
        .map(|m| format!("{}{}", platform.model_prefix(), m.id))
        .collect::<Vec<_>>();
    backup_current_profile_model_before_provider_gateway(profile, &model_ids)?;
    let config_path = profile_config_path(profile);
    let mut config = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    let provider = config
        .get("model_provider")
        .and_then(|v| v.as_str())
        .ok_or("ACP_LAUNCH_PROFILE_OUTDATED")?
        .to_owned();
    let table = config["model_providers"][&provider]
        .as_table_mut()
        .ok_or("ACP_LAUNCH_PROFILE_OUTDATED")?;
    if platform == AcpLaunchPlatform::Workbuddy {
        set_provider_header_value(table, WORKBUDDY_EFFORT_HEADER, toml_edit::Value::from("1"));
    }
    codex_account::configure_acp_image_headers(table, !settings.image_account_ids.is_empty());
    table["supports_websockets"] = toml_edit::value(false);
    config["model_catalog_json"] = toml_edit::value(CODEX_PROVIDER_MODEL_CATALOG_FILE);
    config["model"] = toml_edit::value(slug);
    // Per-model defaults prevent a global effort invalidating another model.
    config.remove("model_reasoning_effort");
    if config
        .get("tools")
        .and_then(|t| t.get("update_plan"))
        .is_none()
    {
        config["tools"]["update_plan"]["enabled"] = toml_edit::value(true);
    }
    let catalog_changed = crate::modules::atomic_write::write_secret_string_atomic_if_changed(
        &catalog_path,
        &catalog.to_string(),
    )?;
    if catalog_changed {
        invalidate_codex_model_cache(profile)?;
    }
    // This profile shares the managed catalog filename. A stale stamp would
    // let the generic startup rebuild restore the template's original rank.
    use crate::modules::codex_managed_model_catalog_version as version;
    if catalog_changed || version::managed_catalog_needs_rebuild(&catalog_path) {
        if let Err(error) = version::write_managed_catalog_meta(&catalog_path) {
            logger::log_codex_api_warn(&format!("[Codex模型目录] 写入 ACP 模型目录版本戳失败: {error}"));
        }
    }
    crate::modules::atomic_write::write_secret_string_atomic_if_changed(
        &config_path,
        &config.to_string(),
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn configure_fixture_acp_profile(profile: &Path, slug: &str) -> Result<(), String> {
    let (prefix, id) = slug.split_once('/').unwrap();
    let platform = if prefix == "workbuddy" {
        AcpLaunchPlatform::Workbuddy
    } else {
        AcpLaunchPlatform::Antigravity
    };
    let mut account = acp_instance_tests::fixture(platform);
    account.acp_models[1].id = id.into();
    account.acp_launch_settings.insert(
        acp_profile_key(profile),
        AcpLaunchSettings {
            model_id: Some(id.into()),
            reasoning_effort: Some("high".into()),
            ..Default::default()
        },
    );
    write_acp_instance_catalog(profile, &account)
}

#[cfg(test)]
mod acp_instance_tests {
    use super::*;

    #[test]
    fn acp_launch_catalog_shows_only_selected_models_for_both_platforms() {
        for platform in [AcpLaunchPlatform::Workbuddy, AcpLaunchPlatform::Antigravity] {
            let models = fixture(platform).acp_models;
            let mut settings = AcpLaunchSettings {
                model_id: Some("alpha".into()),
                visible_model_ids: Some(vec!["beta".into()]),
                ..Default::default()
            };
            let (catalog, slug) = render_acp_catalog(platform, models.clone(), &settings, false).unwrap();
            assert_eq!(slug, format!("{}beta", platform.model_prefix()));
            assert_eq!(catalog["models"].as_array().unwrap().len(), 1);
            let model = &catalog["models"][0];
            assert_eq!(model["base_instructions"], ACP_CODEX_INSTRUCTIONS);
            assert_eq!(model["model_messages"]["instructions_template"], ACP_CODEX_INSTRUCTIONS);
            settings.visible_model_ids = Some(vec!["removed-upstream".into()]);
            let (catalog, _) = render_acp_catalog(platform, models.clone(), &settings, false).unwrap();
            assert_eq!(catalog["models"].as_array().unwrap().len(), models.len());
        }
    }

    pub(super) fn fixture(platform: AcpLaunchPlatform) -> CodexAccount {
        let id = platform.account_id("fixture");
        let mut account = CodexAccount::new_api_key(
            id,
            "fixture@example.invalid".into(),
            String::new(),
            crate::models::codex::CodexApiProviderMode::Custom,
            None,
            Some(platform.kind().into()),
            None,
            vec![],
        );
        account.openai_api_key = None;
        account.api_credential_kind = Some(platform.kind().into());
        account.api_credential_ref = Some("fixture".into());
        account.acp_models = ["alpha", "beta"]
            .into_iter()
            .map(|id| AcpPoolModel {
                context_window: None,
                id: id.into(),
                name: id.to_uppercase(),
                reasoning_efforts: vec!["low".into(), "high".into()],
                default_reasoning_effort: Some("low".into()),
                supports_images: true,
                supports_embedded_context: true,
                tool_capabilities: Default::default(),
            })
            .collect();
        account
    }

    #[test]
    fn acp_pending_or_failed_refresh_keeps_unsaved_models() {
        let mut slot = AcpCatalogSlot::default();
        let initial = slot.begin_refresh();
        assert!(std::sync::Arc::ptr_eq(&initial, &slot.begin_refresh()));
        initial
            .set(fixture(AcpLaunchPlatform::Workbuddy).acp_models)
            .unwrap();
        let next = slot.begin_refresh();
        assert!(!std::sync::Arc::ptr_eq(&initial, &next));
        assert_eq!(slot.models().unwrap()[0].id, "alpha");
        assert!(std::sync::Arc::ptr_eq(&next, &slot.begin_refresh()));
        let mut updated = slot.models().unwrap().clone();
        updated.remove(0);
        next.set(updated).unwrap();
        assert_eq!(slot.models().unwrap()[0].id, "beta");
    }

    #[test]
    fn acp_two_instances_keep_separate_oauth_image_and_model_choices_without_global_service() {
        let root = tempfile::tempdir().unwrap();
        for platform in [AcpLaunchPlatform::Workbuddy, AcpLaunchPlatform::Antigravity] {
            let mut account = fixture(platform);
            let a = root.path().join("one");
            let b = root.path().join("two");
            let first = AcpLaunchSettings {
                model_id: Some("beta".into()),
                reasoning_effort: Some("high".into()),
                oauth_account_id: Some("login".into()),
                image_account_ids: vec!["image".into()],
                working_dir: Some("/repo".into()),
                ..Default::default()
            };
            account
                .acp_launch_settings
                .insert(acp_profile_key(&a), first.clone());
            account
                .acp_launch_settings
                .insert(acp_profile_key(&b), AcpLaunchSettings::default());
            let account: CodexAccount =
                serde_json::from_value(serde_json::to_value(&account).unwrap()).unwrap();
            assert_eq!(acp_instance_preferences(&account, &a), first);
            let scoped = acp_account_for_profile(&a, &account);
            assert_eq!(scoped.bound_oauth_account_id.as_deref(), Some("login"));
            assert_eq!(scoped.api_image_generation_account_ids, ["image"]);
            assert_eq!(
                acp_account_for_profile(&b, &account).bound_oauth_account_id,
                None
            );
            assert!(acp_account_for_profile(&b, &account)
                .api_image_generation_account_ids
                .is_empty());
            let mut collection = new_empty_local_access_collection().unwrap();
            collection.enabled = true;
            collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
            collection.excluded_models = vec!["beta".into()];
            configure_acp_listener(&mut collection, &account, "fixture-key").unwrap();
            let key = &collection.api_keys[0];
            assert_eq!(key.key, "fixture-key");
            assert_eq!(
                key.account_ids,
                [format!("{}fixture", platform.source_prefix())]
            );
            assert!(account_requires_provider_gateway(&account));
            assert!(collection.account_ids.is_empty());
            let cfg = key.workbuddy_delegate.as_ref().unwrap();
            let visible = || acp_desktop_visible_models(&collection, key, cfg);
            if matches!(platform, AcpLaunchPlatform::Workbuddy) {
                use native_api::workbuddy_cli::{Binding, TEST_PROFILES};
                let error = TEST_PROFILES.sync_scope(vec![], visible).unwrap_err();
                assert_eq!((error.status, error.code), (401, "workbuddy_cli_login_required"));
                assert!(error.upstream_not_sent);
                let cli = Binding::fixture("workbuddy-oauth:fixture");
                assert_eq!(TEST_PROFILES.sync_scope(vec![cli], visible).unwrap().len(), 2);
            } else {
                assert_eq!(visible().unwrap().len(), 2);
            }
            let (models, slug) =
                render_acp_catalog(platform, account.acp_models.clone(), &first, true).unwrap();
            assert_eq!(slug, format!("{}beta", platform.model_prefix()));
            assert_eq!(models["models"][1]["default_reasoning_level"], "high");
            assert_eq!(models["models"][0]["default_reasoning_level"], "low");
            assert_eq!(models["models"][0]["supports_image_generation"], true);
            assert_eq!(
                collection.image_generation_mode,
                CodexLocalAccessImageGenerationMode::Disabled
            );
        }
    }

    #[test]
    fn acp_writes_catalog_without_overwriting_identity_or_personal_preferences() {
        // Backup and restore must resolve the same root while proxy fixtures swap it.
        let _data_dir = crate::modules::account::TEST_DATA_DIR_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let path = home.join("config.toml");
        let auth = home.join("auth.json");
        fs::write(&auth, r#"{"tokens":{"id_token":"local-identity"}}"#).unwrap();
        fs::write(
            &path,
            r#"model_provider="fixture"
model="previous"
web_search="disabled"
[tools.update_plan]
enabled=false
[model_providers.fixture]
name="local"
requires_openai_auth=true
experimental_bearer_token="local-only"
"#,
        )
        .unwrap();
        let mut account = fixture(AcpLaunchPlatform::Workbuddy);
        account.acp_launch_settings.insert(
            acp_profile_key(home),
            AcpLaunchSettings {
                model_id: Some("beta".into()),
                reasoning_effort: Some("high".into()),
                image_account_ids: vec!["images".into()],
                ..Default::default()
            },
        );
        write_acp_instance_catalog(home, &account).unwrap();
        assert!(!codex_account::rebuild_stale_managed_model_catalog(home).unwrap());
        let doc = crate::modules::codex_config_format::load_codex_config_doc(&path).unwrap();
        assert_eq!(doc["model"].as_str(), Some("workbuddy/beta"));
        assert_eq!(doc["web_search"].as_str(), Some("disabled"));
        assert_eq!(
            doc["tools"]["update_plan"]["enabled"].as_bool(),
            Some(false)
        );
        assert_eq!(
            doc["model_providers"]["fixture"]["requires_openai_auth"].as_bool(),
            Some(true)
        );
        assert!(!doc
            .to_string()
            .contains("x-agtools-disable-image-generation"));
        assert_eq!(
            fs::read_to_string(&auth).unwrap(),
            r#"{"tokens":{"id_token":"local-identity"}}"#
        );
        cleanup_provider_gateway_profile_model_overrides(home).unwrap();
        let restored = crate::modules::codex_config_format::load_codex_config_doc(&path).unwrap();
        assert_eq!(restored["model"].as_str(), Some("previous"));
    }

    #[test]
    fn acp_pool_migration_is_idempotent_and_leaves_dedicated_keys_and_other_sources_alone() {
        let account = fixture(AcpLaunchPlatform::Workbuddy);
        let mut collection = new_empty_local_access_collection().unwrap();
        collection.account_ids = vec!["other".into(), account.id.clone()];
        let mut key = build_local_access_api_key(None);
        key.account_ids = vec![account.id.clone()];
        key.inherit_account_pool = Some(false);
        collection.api_keys = vec![key];
        assert!(migrate_acp_pool_references(
            &mut collection,
            std::slice::from_ref(&account)
        ));
        assert_eq!(collection.account_ids, ["other", "workbuddy-oauth:fixture"]);
        assert_eq!(
            collection.api_keys[0].account_ids,
            ["workbuddy-oauth:fixture"]
        );
        assert!(!migrate_acp_pool_references(
            &mut collection,
            std::slice::from_ref(&account)
        ));
        remove_account_refs_from_collection(&mut collection, &HashSet::from([account.id]));
        assert!(collection
            .account_ids
            .contains(&"workbuddy-oauth:fixture".to_owned()));
    }
}
