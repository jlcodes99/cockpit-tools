fn provider_repair_bindings() -> HashMap<PathBuf, String> {
    use crate::modules::codex_instance;
    let mut bindings = HashMap::new();
    if let Some(id) = load_account_index().current_account_id {
        bindings.insert(get_codex_home(), id.clone());
        if let Some(dir) = configured_codex_wsl_config_dir() {
            bindings.insert(dir, id);
        }
    }
    if let Ok(store) = codex_instance::load_instance_store() {
        let mut add = |dir, id: Option<String>| {
            if let Some(id) = id {
                let id = codex_instance::parse_provider_gateway_bind_account_id(&id).unwrap_or(id);
                bindings.insert(dir, id);
            }
        };
        if let Ok(dir) = codex_instance::get_default_codex_home() {
            add(dir, store.default_settings.bind_account_id);
        }
        for instance in store.instances {
            add(
                PathBuf::from(instance.user_data_dir),
                instance.bind_account_id,
            );
        }
    }
    bindings
}

fn repair_provider_route(home: &Path, binding: Option<&String>) -> Result<bool, String> {
    use crate::modules::codex_local_access as gateway;
    let projected = read_managed_projection_account_id_from_dir(home);
    let owner = projected
        .as_ref()
        .filter(|id| !gateway::is_local_access_runtime_account_id(id))
        .or(binding);
    let Some(account) = owner.and_then(|id| load_account(id)) else {
        return Ok(false);
    };
    if !account.is_api_key_auth()
        || account.api_model_catalog.is_empty()
        || is_deepseek_account(&account)
        || account_uses_cdp_model_injection(&account)
        || crate::modules::codex_remote_service::is_known_account(&account)
    {
        return Ok(false);
    }
    let via_gateway = gateway::profile_uses_provider_gateway_account(home, &account.id);
    if !via_gateway {
        let matches = configured_provider_base_url(home)
            .zip(account.api_base_url.clone())
            .is_some_and(|(url, upstream)| {
                url.trim_end_matches('/') == upstream.trim_end_matches('/')
            });
        if !matches || !account_syncs_model_catalog_to_codex(&account) {
            return Ok(false);
        }
    }
    let changed = repair_provider_slots(home, &account, via_gateway)?;
    let path = home.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    if !changed
        && !crate::modules::codex_managed_model_catalog_version::managed_catalog_needs_rebuild(
            &path,
        )
    {
        crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)?;
    }
    Ok(changed)
}

fn repair_provider_slots(
    home: &Path,
    account: &CodexAccount,
    via_gateway: bool,
) -> Result<bool, String> {
    use crate::modules::codex_local_access as gateway;
    let config = get_config_toml_path(home);
    let Some(before) = model_config_read_file(&config)? else {
        return Ok(false);
    };
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&before)
        .map_err(|e| e.to_string())?;
    if doc.get("model_catalog_json").and_then(Item::as_str)
        != Some(CODEX_MANAGED_MODEL_CATALOG_FILE)
    {
        return Ok(false);
    }
    let path = home.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    let Some(original) = model_config_read_file(&path)? else {
        return Ok(false);
    };
    let mut catalog: serde_json::Value =
        serde_json::from_str(&original).map_err(|e| e.to_string())?;
    let models = normalize_api_model_catalog(account.api_model_catalog.clone());
    let slots = if via_gateway {
        gateway::provider_model_slots_for_account(account, &models)
    } else {
        gateway::raw_provider_model_slots(&models)
    };
    let targets: HashMap<_, _> = slots
        .iter()
        .map(|s| (s.upstream_model.as_str(), s.client_model.as_str()))
        .collect();
    // Only migrate a provider catalog with a legacy alias. A raw list may be
    // intentional, even on an endpoint that accepts both spellings.
    if !catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|row| {
            row["slug"]
                .as_str()
                .is_some_and(gateway::is_codex_provider_shell_model_id)
                && row["slug"] != row["display_name"]
                && row["display_name"]
                    .as_str()
                    .is_some_and(|name| targets.contains_key(name))
        })
    {
        return Ok(false);
    }
    let mut changed = false;
    let mut selection = None;
    for row in catalog["models"].as_array_mut().into_iter().flatten() {
        let (Some(old), Some(upstream)) = (row["slug"].as_str(), row["display_name"].as_str())
        else {
            continue;
        };
        let Some(&new) = targets.get(upstream) else {
            continue;
        };
        if old == new || (old != upstream && !gateway::is_codex_provider_shell_model_id(old)) {
            continue;
        }
        changed = true;
        if doc.get("model").and_then(Item::as_str) == Some(old) {
            selection = Some(new);
        }
        row["slug"] = serde_json::Value::String(new.to_owned());
    }
    if !changed {
        return Ok(false);
    }
    // Aliases can move to another model when Astra frees a slot. Commit the
    // selection and catalog together, comparing both against the original files.
    let mut changes = vec![ModelConfigFileChange {
        name: CODEX_MANAGED_MODEL_CATALOG_FILE.into(),
        before: Some(original),
        after: Some(serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())?),
    }];
    if let Some(model) = selection {
        doc["model"] = value(model);
        let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
        changes.push(ModelConfigFileChange {
            name: CODEX_CONFIG_FILE_NAME.into(),
            before: Some(before),
            after: Some(content),
        });
    }
    let size = serde_json::to_vec(&changes)
        .map_err(|e| e.to_string())?
        .len();
    if size + 128 > MODEL_CONFIG_MAX_BYTES * 5 {
        return Err("MODEL_CONFIG_TOO_LARGE".into());
    }
    gateway::invalidate_codex_model_cache(home)?;
    commit_model_config_files(home, changes)?;
    crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)?;
    Ok(true)
}
