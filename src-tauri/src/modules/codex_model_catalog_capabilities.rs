//! Shared managed-catalog speed capabilities and retirement of the old speed-only catalog.
use serde_json::Value;
use std::path::Path;

pub(crate) const FILE_NAME: &str = "cockpit-native-speed-models.json";
const MANAGED_FILE: &str = "cockpit-model-catalog.json";
const API_PROVIDER: &str = "codex_local_access";
const API_KEY_DISCOVERY: &str = "api_key_model_discovery";
const MANAGED_DISCOVERY_COMMENT: &str = "# Cockpit Tools API Service";

pub(crate) fn remove_managed_api_service_discovery(doc: &mut toml_edit::Document) -> bool {
    let Some(features) = doc.get_mut("features").and_then(|item| item.as_table_like_mut()) else {
        return false;
    };
    let owned = features
        .get(API_KEY_DISCOVERY)
        .and_then(toml_edit::Item::as_value)
        .is_some_and(|value| {
            value.as_bool() == Some(true)
                && value
                    .decor()
                    .suffix()
                    .and_then(toml_edit::RawString::as_str)
                    .is_some_and(|suffix| suffix.trim() == MANAGED_DISCOVERY_COMMENT)
        });
    if owned {
        features.remove(API_KEY_DISCOVERY);
    }
    owned
}

fn managed_catalog_url(doc: &toml_edit::Document) -> Option<String> {
    if doc.get("model_provider")?.as_str()? != API_PROVIDER {
        return None;
    }
    let base = doc.get("model_providers")?.get(API_PROVIDER)?.get("base_url")?.as_str()?;
    api_service_catalog_url(base)
}

fn api_service_catalog_url(base: &str) -> Option<String> {
    let url = reqwest::Url::parse(base).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
        || url.query().is_some() || url.fragment().is_some()
        || !url.username().is_empty() || url.password().is_some()
    {
        return None;
    }
    Some(format!("{}/models", url.as_str().trim_end_matches('/')))
}

pub(crate) fn matches_api_service_catalog_url(catalog_url: &str, base: &str) -> bool {
    let Some(expected) = api_service_catalog_url(base) else {
        return false;
    };
    if catalog_url == expected {
        return true;
    }
    let Some(catalog_base) = catalog_url.strip_suffix("/models") else {
        return false;
    };
    if api_service_catalog_url(catalog_base).as_deref() != Some(catalog_url) {
        return false;
    }
    // Compare equivalent loopback hosts, but require the same scheme, port and path.
    let Ok(mut actual) = reqwest::Url::parse(catalog_url) else {
        return false;
    };
    reqwest::Url::parse(&expected).is_ok_and(|expected| {
        matches!(actual.host_str(), Some("localhost" | "127.0.0.1"))
            && matches!(expected.host_str(), Some("localhost" | "127.0.0.1"))
            && actual.set_host(expected.host_str()).is_ok()
            && actual == expected
    })
}

pub(crate) fn uses_dynamic_api_service_catalog(doc: &toml_edit::Document) -> bool {
    managed_catalog_url(doc).is_some_and(|url| {
        doc.get("model_providers")
            .and_then(|providers| providers.get(API_PROVIDER))
            .and_then(|provider| provider.get("model_catalog_url"))
            .and_then(|value| value.as_str()) == Some(url.as_str())
    })
}

pub(crate) fn prepare_dynamic_api_service_catalog(
    base_dir: &Path,
    supported_client: impl FnOnce() -> bool,
) -> Result<(), String> {
    let mut doc = read_doc(base_dir)?;
    let Some(url) = managed_catalog_url(&doc) else { return Ok(()) };
    let owned_url = uses_dynamic_api_service_catalog(&doc);
    if let Some(reference) = doc.get("model_catalog_json").and_then(|v| v.as_str()) {
        if reference != MANAGED_FILE && Path::new(reference) != base_dir.join(MANAGED_FILE) {
            return Ok(());
        }
    }
    let configured_url = doc["model_providers"][API_PROVIDER].get("model_catalog_url");
    if configured_url.is_some() && !owned_url {
        return Ok(());
    }
    let discovery = doc
        .get("features")
        .and_then(|features| features.get(API_KEY_DISCOVERY))
        .and_then(|flag| flag.as_bool());
    let use_dynamic = base_dir.join(MANAGED_FILE).is_file()
        && !crate::modules::codex_account::has_saved_experimental_model_definitions(base_dir)
        && discovery != Some(false)
        && supported_client();
    if use_dynamic {
        // Desktop can turn off the rollout default at runtime. The bundled app
        // server respects an explicit profile value over that default.
        if discovery.is_none() {
            let mut enabled = toml_edit::Value::from(true);
            enabled.decor_mut().set_suffix(format!(" {MANAGED_DISCOVERY_COMMENT}"));
            let features = doc.entry("features").or_insert_with(toml_edit::table);
            if let Some(inline) = features.as_inline_table() {
                *features = toml_edit::Item::Table(inline.clone().into_table());
            }
            let features = features
                .as_table_mut()
                .ok_or("Codex features 不是 TOML 表")?;
            if features.get(API_KEY_DISCOVERY).is_none() {
                features.insert(API_KEY_DISCOVERY, toml_edit::Item::Value(enabled));
            }
        }
        doc["model_providers"][API_PROVIDER]["model_catalog_url"] = toml_edit::value(url);
        doc.remove("model_catalog_json");
    } else if owned_url {
        remove_managed_api_service_discovery(&mut doc);
        if let Some(table) = doc["model_providers"][API_PROVIDER].as_table_like_mut() {
            table.remove("model_catalog_url");
        }
        if base_dir.join(MANAGED_FILE).is_file() {
            doc["model_catalog_json"] = toml_edit::value(MANAGED_FILE);
        }
    } else {
        return Ok(());
    }
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&base_dir.join("config.toml"), &content)
}

pub(crate) fn is_reference(base_dir: &Path, reference: &str) -> bool {
    reference.trim() == FILE_NAME || Path::new(reference.trim()) == base_dir.join(FILE_NAME)
}

fn read_doc(base_dir: &Path) -> Result<toml_edit::Document, String> {
    let text = std::fs::read_to_string(base_dir.join("config.toml")).map_err(|e| e.to_string())?;
    crate::modules::codex_config_format::read_codex_config_doc_from_str(&text)
        .map_err(|e| e.to_string())
}

pub(crate) fn decorate(catalog_json: &str) -> Result<String, String> {
    let mut catalog: Value = serde_json::from_str(catalog_json).map_err(|e| e.to_string())?;
    if supplement(&mut catalog)? {
        serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())
    } else {
        Ok(catalog_json.to_owned())
    }
}

pub(crate) fn remove_legacy_references(base_dir: &Path, doc: &mut toml_edit::Document) -> bool {
    let mut changed = false;
    if doc
        .get("model_catalog_json")
        .and_then(|v| v.as_str())
        .is_some_and(|v| is_reference(base_dir, v))
    {
        doc.remove("model_catalog_json");
        changed = true;
    }
    if let Some(profiles) = doc.get_mut("profiles").and_then(|v| v.as_table_like_mut()) {
        for (_, item) in profiles.iter_mut() {
            if let Some(profile) = item.as_table_like_mut() {
                if profile
                    .get("model_catalog_json")
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| is_reference(base_dir, v))
                {
                    profile.remove("model_catalog_json");
                    changed = true;
                }
            }
        }
    }
    changed
}

pub(crate) fn remove_unreferenced_catalog(path: &Path) -> bool {
    crate::modules::atomic_write::remove_file_locked(path).unwrap_or_else(|error| {
        crate::modules::logger::log_warn(&format!(
            "[Codex模型目录] 已解除引用，暂未删除 {}: {error}", path.display()
        ));
        false
    })
}

fn references_catalog(doc: &toml_edit::Document, matches: impl Fn(&str) -> bool) -> bool {
    doc.get("model_catalog_json").and_then(|v| v.as_str()).is_some_and(&matches)
        || doc.get("profiles").and_then(|v| v.as_table_like()).is_some_and(|profiles| {
            profiles.iter().any(|(_, profile)| {
                profile.get("model_catalog_json").and_then(|v| v.as_str()).is_some_and(&matches)
            })
        })
}

/// Commit config before deleting the old file so an interrupted cleanup is retryable.
pub(crate) fn clear_reference(base_dir: &Path) -> Result<toml_edit::Document, String> {
    let config = base_dir.join("config.toml");
    let mut doc = if config.try_exists().map_err(|e| e.to_string())? {
        read_doc(base_dir)?
    } else {
        toml_edit::Document::new()
    };
    if remove_legacy_references(base_dir, &mut doc) {
        let text = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
        crate::modules::codex_config_format::write_codex_config_toml_atomic(&config, &text)?;
    }
    remove_unreferenced_catalog(&base_dir.join(FILE_NAME));
    Ok(doc)
}

/// Startup maintenance, independent of authentication and Fast adaptation.
/// A saved managed policy wins over the obsolete speed snapshot; otherwise return to
/// the existing provider/native model source without creating a new managed catalog.
pub(crate) fn prepare_managed_catalog(base_dir: &Path) -> Result<(), String> {
    if base_dir.join("config.toml").is_file() {
        let doc = read_doc(base_dir)?;
        if references_catalog(&doc, |value| is_reference(base_dir, value)) {
            crate::modules::codex_account::reapply_experimental_model_policy_if_enabled(base_dir)?;
        }
    }
    let doc = clear_reference(base_dir)?;
    // A dynamic API service may switch back to its static file for older clients.
    if !uses_dynamic_api_service_catalog(&doc)
        && !references_catalog(&doc, |value| {
            crate::modules::codex_account::catalog_ref_targets_profile_file(value, base_dir, MANAGED_FILE)
        })
    {
        return Ok(());
    }
    let path = base_dir.join(MANAGED_FILE);
    if path.is_file() {
        if let Err(error) = crate::modules::codex_account::rebuild_stale_managed_model_catalog(base_dir) {
            crate::modules::logger::log_warn(&format!("[Codex模型目录] 启动校验未重建目录: {error}"));
        }
        let mut changed = false;
        crate::modules::atomic_write::update_string_atomic(&path, |current| {
            let current = current.ok_or("受管模型目录已被移除")?;
            let decorated = decorate(current)?;
            changed = decorated != current;
            Ok(decorated)
        })?;
        if changed {
            crate::modules::codex_local_access::invalidate_codex_model_cache(base_dir)?;
        }
    }
    Ok(())
}

/// Supplement supported managed models without changing their set, order or other capabilities.
pub(crate) fn supplement(catalog: &mut Value) -> Result<bool, String> {
    let templates = crate::modules::codex_protocol::build_codex_client_models_response(
        &crate::modules::codex_protocol::managed_codex_model_ids(),
    );
    let models = catalog
        .get_mut("models")
        .and_then(Value::as_array_mut)
        .ok_or("受管模型目录缺少 models")?;
    let mut changed = false;
    for model in models {
        let Some(slug) = model.get("slug").and_then(Value::as_str) else {
            continue;
        };
        let template = templates["models"].as_array().and_then(|models| {
            models
                .iter()
                .find(|model| model["slug"].as_str() == Some(slug))
        });
        let Some(official) = template.and_then(|entry| entry["service_tiers"].as_array()) else {
            continue;
        };
        let Some(object) = model.as_object_mut() else {
            continue;
        };
        for tier in official {
            let (id, speed) = match tier["id"].as_str() {
                Some("priority") => ("priority", "fast"),
                Some("ultrafast") => ("ultrafast", "ultrafast"),
                _ => continue,
            };
            let tiers = object
                .entry("additional_speed_tiers")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .ok_or("受管 additional_speed_tiers 格式错误")?;
            if !tiers.iter().any(|v| v == speed) {
                tiers.push(Value::String(speed.into()));
                changed = true;
            }
            let tiers = object
                .entry("service_tiers")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .ok_or("受管 service_tiers 格式错误")?;
            if !tiers.iter().any(|v| v["id"] == id || v["id"] == speed) {
                tiers.push(tier.clone());
                changed = true;
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod speed_catalog_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn launch_ignores_only_unreferenced_catalog_failures() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let config = home.join("config.toml");
        let catalog = home.join(MANAGED_FILE);
        // A directory at the old file path makes remove_file fail on every OS.
        std::fs::create_dir(home.join(FILE_NAME)).unwrap();
        std::fs::write(&catalog, "{broken").unwrap();
        std::fs::write(&config, format!("model_catalog_json = '{FILE_NAME}'\n")).unwrap();
        prepare_managed_catalog(home).unwrap();
        assert!(read_doc(home).unwrap().get("model_catalog_json").is_none());
        assert!(home.join(FILE_NAME).is_dir());
        assert_eq!(std::fs::read_to_string(&catalog).unwrap(), "{broken");

        std::fs::write(&config, "model_catalog_json = 'custom.json'\n").unwrap();
        prepare_managed_catalog(home).unwrap();
        assert_eq!(read_doc(home).unwrap()["model_catalog_json"].as_str(), Some("custom.json"));

        for prefix in ["", "profile = 'work'\n[profiles.work]\n"] {
            std::fs::write(&config, format!("{prefix}model_catalog_json = '{MANAGED_FILE}'\n")).unwrap();
            assert!(prepare_managed_catalog(home).is_err());
        }
    }

    #[test]
    fn restore_missing_supported_tiers_without_overwriting_user_metadata() {
        let mut catalog = json!({"models":[
            {"slug":"gpt-6.2-sol","service_tiers":[{"id":"ultrafast","name":"Custom"}]},
            {"slug":"gpt-6.3-astra","service_tiers":[]},
            {"slug":"other","service_tiers":[]}
        ]});
        assert!(supplement(&mut catalog).unwrap());
        let models = &catalog["models"];
        assert_eq!(models[0]["service_tiers"][0]["name"], "Custom");
        assert_eq!(models[0]["service_tiers"][1]["id"], "priority");
        assert_eq!(models[0]["additional_speed_tiers"], json!(["fast", "ultrafast"]));
        assert_eq!(models[1]["additional_speed_tiers"], json!(["fast"]));
        assert_eq!(models[1]["service_tiers"][0]["id"], "priority");
        assert_eq!(models[2], json!({"slug":"other","service_tiers":[]}));
        assert!(!supplement(&mut catalog).unwrap());
    }
}
