// Retired built-in selections are distinct from user-supplied provider models.
// API-key providers can still legitimately expose this model through their API.
pub(crate) fn is_retired_gpt55_model(model: &str) -> bool {
    let model = model.trim().to_ascii_lowercase();
    model == "gpt-5.5" || model.starts_with("gpt-5.5-") || model.starts_with("gpt-5.5(")
}

fn is_retired_builtin_codex_model(model: &str) -> bool {
    is_retired_gpt55_model(model) || crate::modules::codex_wakeup::is_codex_model_before_5_5(model)
}

fn without_retired_gpt55_models(
    base_dir: &Path,
    mut models: Vec<CodexExperimentalModelDefinition>,
) -> Vec<CodexExperimentalModelDefinition> {
    if !profile_uses_chatgpt_models(base_dir) {
        return models;
    }
    let had_retired = models
        .iter()
        .any(|item| is_retired_gpt55_model(&item.model_id));
    models.retain(|item| !is_retired_gpt55_model(&item.model_id));
    if had_retired && models.is_empty() {
        models.extend(
            default_experimental_model_definitions(base_dir)
                .into_iter()
                .filter(|item| item.model_id == DEFAULT_CODEX_MODEL_ID),
        );
    }
    models
}

fn profile_uses_chatgpt_models(base_dir: &Path) -> bool {
    match fs::read_to_string(get_config_toml_path(base_dir)) {
        Ok(source) => crate::modules::codex_config_format::read_codex_config_doc_from_str(&source)
            .map(|doc| doc_uses_chatgpt_models(&doc))
            .unwrap_or(false),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

fn migrate_retired_gpt55_catalog(base_dir: &Path) -> Result<bool, String> {
    if !profile_uses_chatgpt_models(base_dir) {
        return Ok(false);
    }
    let Some(config) = read_experimental_model_catalog_config(base_dir) else {
        return Ok(false);
    };
    if config.version < EXPERIMENTAL_MODEL_CATALOG_CONFIG_VERSION {
        // Preserve the existing migration for older catalog schema versions.
        return Ok(false);
    }
    if !config
        .models
        .iter()
        .any(|item| is_retired_gpt55_model(&item.model_id))
        && !config
            .default_model_id
            .as_deref()
            .is_some_and(is_retired_gpt55_model)
    {
        return Ok(false);
    }
    let models = without_retired_gpt55_models(base_dir, config.models);
    let default = config.default_model_id.as_deref().map(|model| {
        if is_retired_gpt55_model(model) {
            models
                .iter()
                .find(|item| item.model_id == DEFAULT_CODEX_MODEL_ID)
                .or_else(|| models.first())
                .map(|item| item.model_id.as_str())
                .unwrap_or(DEFAULT_CODEX_MODEL_ID)
        } else {
            model
        }
    });
    persist_experimental_model_definitions(base_dir, models.clone(), default)?;
    Ok(true)
}

fn doc_uses_chatgpt_models(doc: &Document) -> bool {
    if doc
        .get(CODEX_CONFIG_FORCED_LOGIN_METHOD_KEY)
        .and_then(|item| item.as_str())
        .is_some_and(|method| method.eq_ignore_ascii_case(CODEX_FORCED_LOGIN_METHOD_API))
    {
        return false;
    }
    if doc
        .get(CODEX_CONFIG_OPENAI_BASE_URL_KEY)
        .and_then(|item| item.as_str())
        .is_some_and(|url| !url.trim().is_empty())
    {
        return false;
    }
    if doc
        .get(CODEX_CONFIG_MODEL_PROVIDERS_KEY)
        .and_then(|providers| providers.get("openai"))
        .and_then(|provider| provider.get("requires_openai_auth"))
        .and_then(|item| item.as_bool())
        == Some(false)
    {
        return false;
    }
    match doc
        .get(CODEX_CONFIG_MODEL_PROVIDER_KEY)
        .and_then(|item| item.as_str())
    {
        None | Some("openai") | Some("codex_local_access") => true,
        _ => false,
    }
}

fn migrate_retired_chatgpt_default_in_doc(base_dir: &Path, doc: &mut Document) -> bool {
    let Some(model) = doc
        .get("model")
        .and_then(|item| item.as_str())
        .filter(|model| is_retired_gpt55_model(model))
    else {
        return false;
    };
    if !doc_uses_chatgpt_models(doc) {
        return false;
    }
    let is_local_gateway = doc.get(CODEX_CONFIG_MODEL_PROVIDER_KEY).and_then(|item| item.as_str())
        == Some("codex_local_access");
    if is_local_gateway
        && crate::modules::codex_local_access::profile_declares_provider_gateway_model(base_dir, model)
    {
        return false;
    }
    doc["model"] = value(DEFAULT_CODEX_MODEL_ID);
    true
}

fn migrate_retired_chatgpt_default_for_dir(base_dir: &Path) -> Result<bool, String> {
    let path = get_config_toml_path(base_dir);
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("Read model configuration: {error}")),
    };
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&source)
        .map_err(|error| format!("Parse model configuration: {error}"))?;
    if !migrate_retired_chatgpt_default_in_doc(base_dir, &mut doc) {
        return Ok(false);
    }
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    // Invalidate before persisting so a failed cleanup leaves the old selection
    // eligible for retry instead of permanently retaining a stale model cache.
    crate::modules::codex_local_access::invalidate_codex_model_cache(base_dir)?;
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&path, &content)
        .map_err(|error| format!("Write model configuration: {error}"))?;
    Ok(true)
}
