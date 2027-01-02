// Included by codex_account.rs. A route can expose more levels than the
// generic template. Keep the user's choice separate from inherited capabilities.
fn profile_effort_template<'a>(
    catalog: Option<&'a serde_json::Value>,
    id: &str,
) -> Option<&'a serde_json::Value> {
    if id.to_ascii_lowercase().starts_with("gpt-") {
        return None;
    }
    catalog?["models"].as_array()?.iter().find(|entry| {
        entry["slug"]
            .as_str()
            .is_some_and(|slug| slug.eq_ignore_ascii_case(id))
    })
}

fn catalog_efforts(entry: &serde_json::Value) -> Vec<String> {
    entry["supported_reasoning_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|level| level["effort"].as_str().map(str::to_owned))
        .collect()
}

fn unsupported_default_effort(id: &str, selected: &str, levels: &[String]) -> String {
    let detail = serde_json::json!({"model":id,"selected":selected,"supported":levels});
    format!("EXPERIMENTAL_MODEL_CATALOG_DEFAULT_REASONING_INVALID {detail}")
}

// Seed the intermediate catalog with the profile's actual level list. Live
// route metadata is applied afterwards and remains authoritative.
fn inherit_catalog_default_levels(
    catalog: &mut serde_json::Value,
    source: &serde_json::Value,
    definitions: &[CodexExperimentalModelDefinition],
) {
    for definition in definitions {
        if definition.reasoning_efforts.is_some() || definition.default_reasoning_effort.is_none() {
            continue;
        }
        let Some(entry) = profile_effort_template(Some(source), &definition.model_id) else {
            continue;
        };
        let Some(levels) = entry["supported_reasoning_levels"]
            .as_array()
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        if let Some(target) = catalog["models"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .find(|model| {
                model["slug"]
                    .as_str()
                    .is_some_and(|id| id.eq_ignore_ascii_case(&definition.model_id))
            })
        {
            target["supported_reasoning_levels"] = serde_json::Value::Array(levels.clone());
        }
    }
}

fn normalize_reasoning_efforts(
    efforts: Option<Vec<String>>,
) -> Result<Option<Vec<String>>, String> {
    let Some(efforts) = efforts else {
        return Ok(None);
    };
    let mut normalized = Vec::new();
    for effort in efforts {
        let effort = effort.trim().to_ascii_lowercase();
        if !CODEX_REASONING_EFFORTS.contains(&effort.as_str()) {
            return Err("EXPERIMENTAL_MODEL_CATALOG_REASONING_EFFORT_INVALID".to_string());
        }
        if !normalized.contains(&effort) {
            normalized.push(effort);
        }
    }
    if normalized.is_empty() {
        return Ok(None);
    }
    normalized.sort_by_key(|effort| {
        CODEX_REASONING_EFFORTS
            .iter()
            .position(|candidate| candidate == &effort.as_str())
            .unwrap()
    });
    Ok(Some(normalized))
}

/// Use the same rendered catalog metadata as the client, including template limits.
pub(crate) fn model_reasoning_efforts(
    models: &[CodexExperimentalModelDefinition],
) -> HashMap<String, Vec<String>> {
    let definitions = models
        .iter()
        .map(|model| {
            (
                model.model_id.clone(),
                model.display_name.clone(),
                model.reasoning_efforts.clone(),
            )
        })
        .collect::<Vec<_>>();
    let catalog = crate::modules::codex_protocol::build_codex_client_models_response_with_model_definitions_and_reasoning(&definitions);
    catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model["slug"].as_str()?;
            let efforts = model["supported_reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["effort"].as_str().map(str::to_owned))
                .collect();
            Some((id.to_string(), efforts))
        })
        .collect()
}

pub(crate) fn model_reasoning_efforts_for_profile(
    base_dir: &Path,
    models: &[CodexExperimentalModelDefinition],
) -> HashMap<String, Vec<String>> {
    let mut result = model_reasoning_efforts(models);
    // Validation also runs while migrating the catalog. Inspect the saved input
    // directly so this lookup cannot start the migration again.
    let saved_definitions = read_experimental_model_catalog_config(base_dir)
        .map(|config| config.models)
        .unwrap_or_default();
    let catalog = fs::read_to_string(experimental_model_catalog_path(base_dir))
        .ok()
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok());
    for model in models {
        if let Ok(Some(explicit)) = normalize_reasoning_efforts(model.reasoning_efforts.clone()) {
            result.insert(model.model_id.clone(), explicit);
            continue;
        }
        // Official GPT metadata comes from the bundled source, rather than a previously
        // narrowed user override. Skip disk catalog if this model previously saved custom
        // reasoning efforts so switching back to "follow official" never locks in stale levels.
        if model.model_id.to_ascii_lowercase().starts_with("gpt-")
            || saved_definitions.iter().any(|saved| {
                saved.model_id.eq_ignore_ascii_case(&model.model_id)
                    && saved
                        .reasoning_efforts
                        .as_ref()
                        .is_some_and(|efforts| !efforts.is_empty())
            })
        {
            continue;
        }
        let Some(entry) = profile_effort_template(catalog.as_ref(), &model.model_id) else {
            continue;
        };
        let efforts = catalog_efforts(entry);
        if !efforts.is_empty() {
            result.insert(model.model_id.clone(), efforts);
        }
    }
    result
}

const ULTRA_REASONING_INVALID: &str = "EXPERIMENTAL_MODEL_CATALOG_ULTRA_REASONING_INVALID";

fn supports_ultra_reasoning_override<'a>(
    effort: &str,
    levels: impl Iterator<Item = &'a str> + Clone,
) -> bool {
    effort != "ultra"
        && levels.clone().any(|level| level == "ultra")
        && levels.into_iter().any(|level| level == effort)
}

fn validate_ultra_reasoning_override(
    model: &CodexExperimentalModelDefinition,
    efforts: Option<&Vec<String>>,
) -> Result<(), String> {
    if model
        .ultra_reasoning_effort
        .as_deref()
        .is_some_and(|effort| {
            !efforts.is_some_and(|levels| {
                supports_ultra_reasoning_override(effort, levels.iter().map(String::as_str))
            })
        })
    {
        return Err(ULTRA_REASONING_INVALID.to_string());
    }
    Ok(())
}

pub(crate) fn validate_profile_reasoning_efforts(
    base_dir: &Path,
    models: &[CodexExperimentalModelDefinition],
) -> Result<(), String> {
    let efforts = model_reasoning_efforts_for_profile(base_dir, models);
    for model in models {
        validate_ultra_reasoning_override(model, efforts.get(&model.model_id))?;
        if let Some(default) = model.default_reasoning_effort.as_ref() {
            if !efforts
                .get(&model.model_id)
                .is_some_and(|efforts| efforts.contains(default))
            {
                return Err(unsupported_default_effort(
                    &model.model_id,
                    default,
                    efforts
                        .get(&model.model_id)
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn normalize_experimental_model_definitions(
    models: Vec<CodexExperimentalModelDefinition>,
) -> Result<Vec<CodexExperimentalModelDefinition>, String> {
    normalize_experimental_model_definitions_for_profile(None, models)
}

/// Preserve the effective input-order fallback before sorting old custom selections.
/// Namespaced provider models use their profile's actual template when available.
pub(crate) fn normalize_experimental_model_definitions_for_profile(
    base_dir: Option<&Path>,
    models: Vec<CodexExperimentalModelDefinition>,
) -> Result<Vec<CodexExperimentalModelDefinition>, String> {
    let profile_catalog = base_dir
        .and_then(|dir| fs::read_to_string(experimental_model_catalog_path(dir)).ok())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
    normalize_experimental_model_definitions_with_template(models, profile_catalog.as_ref())
}

pub(crate) fn normalize_experimental_model_definitions_with_template(
    models: Vec<CodexExperimentalModelDefinition>,
    profile_catalog: Option<&serde_json::Value>,
) -> Result<Vec<CodexExperimentalModelDefinition>, String> {
    if models.is_empty() {
        return Err("EXPERIMENTAL_MODEL_CATALOG_MODELS_REQUIRED".to_string());
    }
    let mut seen = HashSet::new();
    let mut normalized = Vec::with_capacity(models.len());
    for model in models {
        let model_id = model.model_id.as_str();
        let display_name = model.display_name.trim();
        if !is_valid_model_catalog_id(model_id) {
            return Err("EXPERIMENTAL_MODEL_CATALOG_MODEL_ID_INVALID".to_string());
        }
        if display_name.is_empty() || display_name.chars().count() > 100 {
            return Err("EXPERIMENTAL_MODEL_CATALOG_DISPLAY_NAME_INVALID".to_string());
        }
        let key = model_id.to_ascii_lowercase();
        if !seen.insert(key) {
            return Err("EXPERIMENTAL_MODEL_CATALOG_MODEL_ID_DUPLICATE".to_string());
        }
        if model.context_window.is_some_and(|value| value <= 0)
            || (model.context_window.is_none() && model.auto_compact_token_limit.is_some())
        {
            return Err("EXPERIMENTAL_MODEL_CATALOG_CONTEXT_WINDOW_INVALID".to_string());
        }
        if model
            .auto_compact_token_limit
            .is_some_and(|value| value <= 0)
        {
            return Err("EXPERIMENTAL_MODEL_CATALOG_AUTO_COMPACT_INVALID".to_string());
        }
        // 统一口径：给了上下文窗口就必须带压缩阈值；调用方只给窗口时按 90% 派生，
        // 但显式给出的阈值必须严格小于窗口。
        if let (Some(window), Some(compact)) =
            (model.context_window, model.auto_compact_token_limit)
        {
            if compact >= window {
                return Err("EXPERIMENTAL_MODEL_CATALOG_AUTO_COMPACT_RANGE_INVALID".to_string());
            }
        }
        let reasoning_efforts = normalize_reasoning_efforts(model.reasoning_efforts.clone())?;
        let mut default_reasoning_effort = model
            .default_reasoning_effort
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase);
        if default_reasoning_effort.is_none() && reasoning_efforts.is_some() {
            let bundled = crate::modules::codex_protocol::build_codex_client_models_response(&[
                model_id.to_string(),
            ]);
            let template =
                profile_effort_template(profile_catalog, model_id).unwrap_or(&bundled["models"][0]);
            let selected = model
                .reasoning_efforts
                .as_ref()
                .into_iter()
                .flatten()
                .map(|effort| effort.trim().to_ascii_lowercase())
                .filter(|effort| CODEX_REASONING_EFFORTS.contains(&effort.as_str()))
                .collect::<Vec<_>>();
            if !template["default_reasoning_level"]
                .as_str()
                .is_some_and(|default| selected.iter().any(|effort| effort == default))
            {
                default_reasoning_effort = selected.first().cloned();
            }
        }
        let ultra_reasoning_effort = model
            .ultra_reasoning_effort
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase);
        if ultra_reasoning_effort
            .as_deref()
            .is_some_and(|effort| effort == "ultra" || !CODEX_REASONING_EFFORTS.contains(&effort))
        {
            return Err(ULTRA_REASONING_INVALID.to_string());
        }
        let definition = CodexExperimentalModelDefinition {
            model_id: model_id.to_string(),
            display_name: display_name.to_string(),
            reasoning_efforts,
            default_reasoning_effort,
            ultra_reasoning_effort,
            context_window: model.context_window,
            auto_compact_token_limit: model.context_window.map(|window| {
                model.auto_compact_token_limit.unwrap_or_else(|| {
                    crate::modules::codex_protocol::derived_auto_compact_token_limit(window)
                })
            }),
        };
        if let Some(default) = definition.default_reasoning_effort.as_ref() {
            let inherited = profile_effort_template(profile_catalog, model_id)
                .filter(|_| definition.reasoning_efforts.is_none())
                .map(catalog_efforts)
                .filter(|levels| !levels.is_empty());
            let levels = inherited.unwrap_or_else(|| {
                model_reasoning_efforts(std::slice::from_ref(&definition))
                    .remove(model_id)
                    .unwrap_or_default()
            });
            if !CODEX_REASONING_EFFORTS.contains(&default.as_str()) || !levels.contains(default) {
                return Err(unsupported_default_effort(model_id, default, &levels));
            }
        }
        normalized.push(definition);
    }
    Ok(normalized)
}

pub(crate) fn apply_model_reasoning_config_to_catalog(
    catalog: &mut serde_json::Value,
    definitions: &[CodexExperimentalModelDefinition],
) -> Result<(), String> {
    for entry in catalog["models"].as_array_mut().into_iter().flatten() {
        let Some(definition) = definitions.iter().find(|definition| {
            entry["slug"]
                .as_str()
                .is_some_and(|id| id.eq_ignore_ascii_case(&definition.model_id))
        }) else {
            continue;
        };
        if let Some(efforts) = definition.reasoning_efforts.as_ref() {
            let levels = entry["supported_reasoning_levels"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let selected = CODEX_REASONING_EFFORTS
                .iter()
                .filter(|effort| efforts.iter().any(|value| value == **effort))
                .map(|effort| {
                    levels
                        .iter()
                        .find(|level| level["effort"].as_str() == Some(effort))
                        .cloned()
                        .unwrap_or_else(|| {
                            crate::modules::codex_protocol::canonical_reasoning_level_entry(effort)
                        })
                })
                .collect::<Vec<_>>();
            if !selected.is_empty() {
                entry["supported_reasoning_levels"] = serde_json::json!(selected);
                if !selected
                    .iter()
                    .any(|level| level["effort"] == entry["default_reasoning_level"])
                {
                    entry["default_reasoning_level"] = selected[0]["effort"].clone();
                }
            }
        }
        if let Some(default) = definition.default_reasoning_effort.as_ref() {
            let supported = entry["supported_reasoning_levels"]
                .as_array()
                .is_some_and(|levels| {
                    levels
                        .iter()
                        .any(|level| level["effort"].as_str() == Some(default))
                });
            if !supported {
                return Err(unsupported_default_effort(
                    &definition.model_id,
                    default,
                    &catalog_efforts(entry),
                ));
            }
            entry["default_reasoning_level"] = serde_json::json!(default);
        }
        apply_ultra_reasoning_override(entry, definition);
    }
    Ok(())
}

fn apply_ultra_reasoning_override(
    entry: &mut serde_json::Value,
    definition: &CodexExperimentalModelDefinition,
) {
    let Some(effort) = definition.ultra_reasoning_effort.as_deref() else {
        return;
    };
    let levels = entry["supported_reasoning_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|level| level["effort"].as_str());
    if supports_ultra_reasoning_override(effort, levels) {
        entry["multi_agent_reasoning_effort"] = serde_json::json!(effort);
    }
}
