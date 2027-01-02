/// 启动时按版本戳重建落后的受管模型目录。
///
/// 目录内容用「旧目录里的模型清单 + 当前生成逻辑」重建，刷新结构/能力字段，
/// 并为未自定义的默认清单补入新型号；展示名沿用旧目录，保留用户模型选择。
pub(crate) fn rebuild_stale_managed_model_catalogs() -> usize {
    let mut rebuilt = 0usize;
    let bindings = provider_repair_bindings();
    let mut dirs = managed_catalog_profile_dirs();
    dirs.extend(bindings.keys().cloned());
    dirs.sort();
    dirs.dedup();
    for base_dir in dirs {
        let catalog_path = base_dir.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
        let check_instance = experimental_model_policy_enabled(&base_dir)
            && experimental_model_config_path(&base_dir).is_file();
        if !catalog_path.is_file() && !check_instance {
            continue;
        }
        let result = (|| {
            let _lease = try_acquire_profile_mutation_lease(&base_dir, "catalog-upgrade")?;
            recover_model_config_import(&base_dir)?;
            if check_instance {
                let owner = read_managed_projection_account_id_from_dir(&base_dir)
                    .or_else(|| bindings.get(&base_dir).cloned());
                let service = owner.as_deref().is_some_and(|id| {
                    crate::modules::codex_instance::is_api_service_bind_account_id(id)
                        || crate::modules::codex_local_access::is_local_access_runtime_account_id(id)
                });
                if !service && !crate::modules::codex_local_access::profile_uses_mixed_model_gateway(&base_dir)? {
                    let account = owner.as_deref().and_then(load_account);
                    if repair_instance_model_catalog_for_launch(&base_dir, account.as_ref())? {
                        return Ok(true);
                    }
                }
            }
            if !catalog_path.is_file() {
                return Ok(false);
            }
            if crate::modules::codex_managed_model_catalog_version::needs_provider_route_check(&catalog_path)
                && repair_provider_route(&base_dir, bindings.get(&base_dir))?
            {
                return Ok(true);
            }
            rebuild_stale_managed_model_catalog(&base_dir)
        })();
        match result {
            Ok(true) => {
                rebuilt += 1;
                logger::log_info(&format!(
                    "[Codex模型目录] 已按当前版本重建模型目录: path={}",
                    catalog_path.display()
                ));
            }
            Ok(false) => {}
            Err(err) => logger::log_warn(&format!(
                "[Codex模型目录] 重建模型目录失败: path={}, error={}",
                catalog_path.display(),
                err
            )),
        }
    }
    rebuilt
}

pub(crate) fn rebuild_stale_managed_model_catalog(base_dir: &Path) -> Result<bool, String> {
    use crate::modules::codex_managed_model_catalog_version::{self as version, CatalogRefresh};
    let catalog_path = base_dir.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    match version::catalog_refresh(&catalog_path) {
        CatalogRefresh::Current => return Ok(false),
        CatalogRefresh::Instructions(existing) => {
            let mut catalog = serde_json::from_str(&existing).map_err(|e| e.to_string())?;
            if !version::refresh_catalog_instructions(&mut catalog) {
                version::write_managed_catalog_meta(&catalog_path)?;
                return Ok(false);
            }
            save_rebuilt_managed_model_catalog(&catalog_path, &existing, &catalog)?;
        }
        CatalogRefresh::Rebuild => rebuild_managed_catalog_from_existing(&catalog_path)?,
    }
    Ok(true)
}

fn managed_catalog_profile_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![get_codex_home()];
    if let Ok(data_dir) = crate::modules::account::get_data_dir() {
        let root = data_dir.join("instances").join("codex");
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                }
            }
        }
    }
    dirs
}

fn rebuild_managed_catalog_from_existing(catalog_path: &Path) -> Result<(), String> {
    use serde_json::Value as JsonValue;

    let existing =
        fs::read_to_string(catalog_path).map_err(|e| format!("读取现有模型目录失败: {}", e))?;
    let parsed: JsonValue =
        serde_json::from_str(&existing).map_err(|e| format!("解析现有模型目录失败: {}", e))?;
    let old_models = parsed
        .get("models")
        .and_then(JsonValue::as_array)
        .cloned()
        .unwrap_or_default();
    let mut model_ids = old_models
        .iter()
        .filter_map(|model| {
            model
                .get("slug")
                .and_then(JsonValue::as_str)
                .map(str::to_string)
        })
        .collect::<Vec<_>>();
    if model_ids.is_empty() {
        return Err("现有模型目录没有可重建的模型条目".to_string());
    }
    // Gateway slugs can be aliases. Regenerating from their names would apply
    // unrelated client defaults and discard the provider's per-model capabilities.
    if catalog_path.parent().map(profile_has_dedicated_model_source).transpose()? == Some(true) {
        let mut provider = parsed;
        crate::modules::codex_managed_model_catalog_version::refresh_catalog_instructions(
            &mut provider,
        );
        crate::modules::codex_model_catalog_capabilities::supplement(&mut provider)?;
        return save_rebuilt_managed_model_catalog(catalog_path, &existing, &provider);
    }
    let configured = catalog_path.parent().map(read_experimental_model_definitions).unwrap_or_default();
    let customized = catalog_path.parent().is_some_and(has_saved_experimental_model_definitions);
    if !customized && catalog_path.parent().is_some_and(experimental_model_policy_enabled)
        && is_previous_gpt_6_2_default_catalog(model_ids.iter().map(|id| id.to_ascii_lowercase())) {
        model_ids.splice(0..0, crate::modules::codex_model_catalog::GPT_6_2_MODELS.map(str::to_string));
    }
    let previous_ids = SHIPPED_VISIBLE_CODEX_MODEL_IDS.iter()
        .filter(|id| ![GPT_6_1_TERRA_MODEL_ID, "gpt-reserve"].contains(id))
        .map(|id| id.to_string()).collect::<HashSet<_>>();
    let existing_ids = model_ids.iter().map(|id| id.to_ascii_lowercase())
        .filter(|id| id != "gpt-reserve" && !crate::modules::codex_model_catalog::GPT_6_2_MODELS.contains(&id.as_str()))
        .collect::<HashSet<_>>();
    if existing_ids == previous_ids && configured.iter().any(|model| model.model_id == GPT_6_1_TERRA_MODEL_ID) {
        let insert_at = model_ids.iter().position(|id| id.eq_ignore_ascii_case(GPT_6_ASTRA_MODEL_ID))
            .map(|index| index + 1).unwrap_or(0);
        model_ids.insert(insert_at, GPT_6_1_TERRA_MODEL_ID.into());
    }
    let mut rebuilt =
        crate::modules::codex_protocol::build_codex_client_models_response(&model_ids);
    if let Some(new_models) = rebuilt.get_mut("models").and_then(JsonValue::as_array_mut) {
        for model in new_models.iter_mut() {
            let Some(slug) = model
                .get("slug")
                .and_then(JsonValue::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let Some(old) = old_models
                .iter()
                .find(|item| item.get("slug").and_then(JsonValue::as_str) == Some(slug.as_str()))
            else {
                continue;
            };
            for field in ["display_name", "description"] {
                if let Some(value) = old.get(field).filter(|value| value.is_string()) {
                    model[field] = value.clone();
                }
            }
            if customized {
                if let Some(priority) = old.get("priority").filter(|value| value.is_i64()) {
                    model["priority"] = priority.clone();
                }
            }
            let name = old["display_name"].as_str().unwrap_or_default().to_ascii_lowercase();
            let known_name = match name.as_str() {
                "deepseek-v4.1-flash" | "deepseek-v4-flash" => "deepseek-flash",
                "deepseek-v4-pro" => "deepseek-v4-pro",
                "deepseek-v4-flash-vision-exp" => "deepseek-v4-flash-vision-exp",
                _ => "",
            };
            let template = crate::modules::codex_protocol::deepseek_model_template(&slug)
                .or_else(|| old["description"].as_str().and_then(crate::modules::codex_protocol::deepseek_model_template))
                .or_else(|| crate::modules::codex_protocol::deepseek_model_template(known_name));
            if let Some(template) = template {
                let customized = configured.iter().any(|item| item.model_id.eq_ignore_ascii_case(&slug) && item.reasoning_efforts.as_ref().is_some_and(|efforts| !efforts.is_empty()));
                let levels = if customized && old["supported_reasoning_levels"].is_array() { &old["supported_reasoning_levels"] } else { &template["supported_reasoning_levels"] };
                model["supported_reasoning_levels"] = levels.clone();
                let old_default = old["default_reasoning_level"].as_str();
                model["default_reasoning_level"] = if customized
                    && levels.as_array().is_some_and(|items| {
                        items.iter().any(|item| item["effort"].as_str() == old_default)
                    })
                {
                    old["default_reasoning_level"].clone()
                } else {
                    template["default_reasoning_level"].clone()
                };
            }
            // Preserve provider-supplied modalities when rebuilding from disk.
            // For an attached API service the current key's route wins below.
            if let Some(modalities) = old.get("input_modalities").filter(|value| value.is_array()) {
                model["input_modalities"] = modalities.clone();
            }
            if let Some(original) = old.get("supports_image_detail_original").and_then(JsonValue::as_bool) {
                model["supports_image_detail_original"] = serde_json::json!(original);
            }
            // Rebuilding capabilities must retain the profile's per-model limits.
            let upgrade_sol_defaults = crate::modules::codex_model_catalog::uses_legacy_sol_context(old)
                && !configured.iter().any(|definition| {
                    definition.model_id.eq_ignore_ascii_case(&slug)
                        && (definition.context_window.is_some()
                            || definition.auto_compact_token_limit.is_some())
                });
            if !upgrade_sol_defaults {
                for field in [
                    "context_window",
                    "max_context_window",
                    "auto_compact_token_limit",
                ] {
                    if let Some(value) = old
                        .get(field)
                        .filter(|value| value.as_u64().is_some_and(|n| n > 0))
                    {
                        model[field] = value.clone();
                    }
                }
            }
            if let Some(definition) = configured.iter().find(|definition| {
                definition.model_id.eq_ignore_ascii_case(&slug)
            }) {
                apply_ultra_reasoning_override(model, definition);
            }
        }
    }
    if let Some(profile) = catalog_path.parent() {
        match fs::read_to_string(get_config_toml_path(profile)) {
            Ok(text) => {
                let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&text)
                    .map_err(|error| error.to_string())?;
                inherit_catalog_default_levels(&mut rebuilt, &parsed, &configured);
                crate::modules::codex_local_access::apply_attached_catalog_route_capabilities(
                    &doc, &mut rebuilt, experimental_model_policy_enabled(profile).then_some(configured.as_slice()),
                )?;
                if experimental_model_policy_enabled(profile) {
                    apply_model_context_config_to_catalog(&mut rebuilt, &configured);
                    apply_model_reasoning_config_to_catalog(&mut rebuilt, &configured)?;
                    if customized || experimental_model_catalog_has_migration(profile, OFFICIAL_MODEL_ORDER_MIGRATION) {
                        apply_saved_model_order_to_catalog(&mut rebuilt, &configured);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    save_rebuilt_managed_model_catalog(catalog_path, &existing, &rebuilt)
}

fn save_rebuilt_managed_model_catalog(
    catalog_path: &Path,
    existing: &str,
    rebuilt: &serde_json::Value,
) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let mut content = serde_json::to_string_pretty(rebuilt)
        .map_err(|e| format!("序列化重建后的模型目录失败: {}", e))?;
    content.push('\n');
    let expected_hash: [u8; 32] = Sha256::digest(existing.as_bytes()).into();
    if !crate::modules::atomic_write::write_string_atomic_if_hash_matches(
        catalog_path, expected_hash, || Ok(content),
    )? {
        return Err("CODEX_MANAGED_CATALOG_CHANGED".into());
    }
    if let Some(profile) = catalog_path.parent() {
        crate::modules::codex_local_access::invalidate_codex_model_cache(profile)?;
    }
    crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(catalog_path)
}
