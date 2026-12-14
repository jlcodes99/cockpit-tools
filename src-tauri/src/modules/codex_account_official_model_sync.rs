// The models already offered before automatic additions were introduced. A legacy
// list may omit them deliberately. GPT-6.3 Astra is the first new model to add.
const PRE_SYNC_OFFICIAL_MODELS: &[&str] = &[
    "gpt-6.1-sol",
    "gpt-6.2-sol",
    "gpt-6.2-astra",
    "gpt-6.1-terra",
    "gpt-6-astra",
    "gpt-6-sol",
    "gpt-6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
];

const OFFICIAL_MODEL_ORDER_MIGRATION: &str = "official-model-order-gpt-6.3-astra";

pub(crate) fn apply_saved_model_order_to_catalog(
    catalog: &mut serde_json::Value,
    definitions: &[CodexExperimentalModelDefinition],
) {
    let positions: std::collections::HashMap<_, _> = definitions
        .iter()
        .enumerate()
        .map(|(index, model)| (model.model_id.trim().to_ascii_lowercase(), index))
        .collect();
    if let Some(models) = catalog["models"].as_array_mut() {
        models.sort_by_key(|model| {
            model["slug"]
                .as_str()
                .and_then(|id| positions.get(&id.trim().to_ascii_lowercase()).copied())
                .unwrap_or(usize::MAX)
        });
        for (index, model) in models.iter_mut().enumerate() {
            if let Some(model) = model.as_object_mut() {
                model.insert("priority".into(), serde_json::json!(index));
            }
        }
    }
}

fn legacy_seen_official_models() -> std::collections::BTreeSet<String> {
    PRE_SYNC_OFFICIAL_MODELS
        .iter()
        .map(|id| id.to_string())
        .collect()
}

fn serialize_official_model_config(
    config: &ExperimentalModelCatalogConfig,
) -> Result<String, String> {
    let mut content = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    content.push('\n');
    Ok(content)
}

fn official_history_for_save(
    previous: Option<&ExperimentalModelCatalogConfig>,
    models: &[CodexExperimentalModelDefinition],
) -> std::collections::BTreeSet<String> {
    let official = crate::modules::codex_model_catalog::recommended_models();
    let mut seen = match previous {
        Some(config) => config
            .seen_official_models
            .clone()
            .unwrap_or_else(legacy_seen_official_models),
        None => official
            .iter()
            .map(|(id, _)| id.to_ascii_lowercase())
            .collect(),
    };
    // A model explicitly saved before the background pass counts as seen,
    // including one the current save is removing from a legacy list.
    let saved = previous
        .into_iter()
        .flat_map(|config| &config.models)
        .chain(models);
    seen.extend(
        saved
            .map(|model| model.model_id.trim().to_ascii_lowercase())
            .filter(|id| {
                official
                    .iter()
                    .any(|(official_id, _)| official_id.eq_ignore_ascii_case(id))
            }),
    );
    seen
}

fn save_model_definitions_with_official_history(
    base_dir: &Path,
    models: &[CodexExperimentalModelDefinition],
    default_model_id: Option<String>,
    mut migrations: Vec<String>,
) -> Result<(), String> {
    crate::modules::atomic_write::update_string_atomic(
        &experimental_model_config_path(base_dir),
        |current| {
            let previous = current
                .and_then(|text| serde_json::from_str::<ExperimentalModelCatalogConfig>(text).ok());
            if let Some(previous) = &previous {
                for id in &previous.migrations {
                    if !migrations.contains(id) {
                        migrations.push(id.clone());
                    }
                }
            }
            serialize_official_model_config(&ExperimentalModelCatalogConfig {
                version: EXPERIMENTAL_MODEL_CATALOG_CONFIG_VERSION,
                models: models.to_vec(),
                default_model_id,
                migrations,
                seen_official_models: Some(official_history_for_save(previous.as_ref(), models)),
            })
        },
    )
    .map_err(|error| format!("EXPERIMENTAL_MODEL_CATALOG_CONFIG_WRITE_FAILED: {error}"))
}

fn new_official_model_definitions(
    config: &mut ExperimentalModelCatalogConfig,
    official: &[(String, String)],
) -> Vec<CodexExperimentalModelDefinition> {
    let seen = config
        .seen_official_models
        .get_or_insert_with(legacy_seen_official_models);
    official
        .iter()
        .filter_map(|(id, name)| {
            if !seen.insert(id.to_ascii_lowercase())
                || config
                    .models
                    .iter()
                    .any(|model| model.model_id.eq_ignore_ascii_case(id))
            {
                return None;
            }
            Some(CodexExperimentalModelDefinition {
                model_id: id.clone(),
                display_name: model_catalog_display_name(id, name),
                reasoning_efforts: None,
                default_reasoning_effort: None,
                ultra_reasoning_effort: None,
                context_window: None,
                auto_compact_token_limit: None,
            })
        })
        .collect()
}

fn sync_official_client_catalog_order(
    base_dir: &Path,
    additions: &[CodexExperimentalModelDefinition],
    definitions: &[CodexExperimentalModelDefinition],
) -> Result<(), String> {
    let path = experimental_model_catalog_path(base_dir);
    let new_definitions = additions
        .iter()
        .map(|model| (model.model_id.clone(), model.display_name.clone()))
        .collect::<Vec<_>>();
    let mut new_catalog =
        crate::modules::codex_protocol::build_codex_client_models_response_with_model_definitions(
            &new_definitions,
        );
    crate::modules::codex_model_catalog_capabilities::supplement(&mut new_catalog)?;
    let mut present = false;
    crate::modules::atomic_write::update_existing_string_atomic(
        &path,
        crate::modules::codex_model_catalog::MAX_CATALOG_BYTES,
        |current| {
            present = true;
            let mut catalog: serde_json::Value =
                serde_json::from_str(current).map_err(|error| error.to_string())?;
            let models = catalog["models"]
                .as_array_mut()
                .ok_or("受管模型目录缺少模型列表")?;
            for model in new_catalog["models"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned()
            {
                let slug = model["slug"].as_str().ok_or("新增模型缺少模型 ID")?;
                if models.iter().any(|existing| {
                    existing["slug"]
                        .as_str()
                        .is_some_and(|id| id.eq_ignore_ascii_case(slug))
                }) {
                    continue;
                }
                models.push(model);
            }
            apply_saved_model_order_to_catalog(&mut catalog, definitions);
            serde_json::to_string_pretty(&catalog)
                .map(Some)
                .map_err(|error| error.to_string())
        },
    )?;
    if !present {
        return Err("已启用的 Codex 受管模型目录缺失".to_string());
    }
    crate::modules::codex_local_access::invalidate_codex_model_cache(base_dir)?;
    crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(&path)
}

fn sync_official_models_for_profile(
    base_dir: &Path,
    official: &[(String, String)],
) -> Result<bool, String> {
    if !experimental_model_policy_enabled(base_dir)
        || !has_saved_experimental_model_definitions(base_dir)
    {
        return Ok(false);
    }
    let path = experimental_model_config_path(base_dir);
    let mut added = false;
    crate::modules::atomic_write::update_existing_string_atomic(
        &path,
        crate::modules::codex_model_catalog::MAX_CATALOG_BYTES,
        |current| {
            let config_path = get_config_toml_path(base_dir);
            let source = fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
            let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&source)
                .map_err(|error| error.to_string())?;
            let provider = doc
                .get(CODEX_CONFIG_MODEL_PROVIDER_KEY)
                .and_then(|value| value.as_str());
            let reference = doc
                .get(CODEX_CONFIG_MODEL_CATALOG_JSON_KEY)
                .and_then(|value| value.as_str());
            if !matches!(provider, None | Some("openai"))
                || !doc_uses_chatgpt_models(&doc)
                || !reference.is_some_and(|value| {
                    catalog_ref_targets_profile_file(
                        value,
                        base_dir,
                        CODEX_MANAGED_MODEL_CATALOG_FILE,
                    )
                })
            {
                return Ok(None);
            }
            let mut config: ExperimentalModelCatalogConfig =
                serde_json::from_str(current).map_err(|error| error.to_string())?;
            if config.version != EXPERIMENTAL_MODEL_CATALOG_CONFIG_VERSION {
                return Ok(None);
            }
            let reorder = !config
                .migrations
                .iter()
                .any(|id| id == OFFICIAL_MODEL_ORDER_MIGRATION);
            let seen_count = config.seen_official_models.as_ref().map(|seen| seen.len());
            let additions = new_official_model_definitions(&mut config, official);
            if !reorder && seen_count == config.seen_official_models.as_ref().map(|seen| seen.len())
            {
                return Ok(None);
            }
            config.models.splice(..0, additions.iter().cloned());
            if reorder {
                use crate::modules::codex_model_catalog::{
                    recommended_model_rank, RECOMMENDED_FRONTIER_MODELS,
                };
                // The rollout order covers the frontier models and GPT-5.6 Luna.
                config.models.sort_by_key(|model| {
                    if let Some(rank) = recommended_model_rank(&model.model_id)
                        .filter(|rank| *rank <= RECOMMENDED_FRONTIER_MODELS.len())
                    {
                        rank + 1
                    } else if additions.iter().any(|new| new.model_id == model.model_id) {
                        0
                    } else {
                        usize::MAX
                    }
                });
                config
                    .migrations
                    .push(OFFICIAL_MODEL_ORDER_MIGRATION.into());
            }
            let updated = serialize_official_model_config(&config)?;
            if reorder || !additions.is_empty() {
                // Publish the rendered entries before marking them seen. If anything
                // fails in between, the next pass can finish without duplicating them.
                sync_official_client_catalog_order(base_dir, &additions, &config.models)?;
                added = true;
            }
            Ok(Some(updated))
        },
    )?;
    Ok(added)
}

fn official_model_sync_profile_dirs() -> Result<Vec<PathBuf>, String> {
    let store = crate::modules::codex_instance::load_instance_store()?;
    let default_home = get_codex_home();
    let mut paths = Vec::new();
    if !store
        .default_settings
        .model_routing
        .is_some_and(|routing| routing.enabled)
    {
        paths.push(default_home);
    }
    paths.extend(store.instances.into_iter().filter_map(|instance| {
        let path = instance.user_data_dir.trim();
        (!path.is_empty()
            && !instance
                .model_routing
                .is_some_and(|routing| routing.enabled))
        .then(|| PathBuf::from(path))
    }));
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub(crate) fn schedule_official_model_sync() {
    static WORKER: std::sync::OnceLock<tokio::sync::watch::Sender<()>> = std::sync::OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (sender, mut receiver) = tokio::sync::watch::channel(());
        tokio::spawn(async move {
            while receiver.changed().await.is_ok() {
                sync_official_models_in_background().await;
            }
        });
        sender
    });
    worker.send_replace(());
}

async fn sync_official_models_in_background() {
    let paths = match tokio::task::spawn_blocking(official_model_sync_profile_dirs).await {
        Ok(Ok(paths)) => paths,
        Ok(Err(error)) => {
            logger::log_warn(&format!("[Codex模型目录] 读取实例列表失败: {error}"));
            return;
        }
        Err(error) => {
            logger::log_warn(&format!("[Codex模型目录] 读取实例任务失败: {error}"));
            return;
        }
    };
    let official = std::sync::Arc::new(crate::modules::codex_model_catalog::recommended_models());
    let mut changed = false;
    for batch in paths.chunks(8) {
        let batch = batch.to_vec();
        let official = official.clone();
        match tokio::task::spawn_blocking(move || {
            let mut changed = false;
            for base_dir in batch {
                match sync_official_models_for_profile(&base_dir, &official) {
                    Ok(added) => changed |= added,
                    Err(error) => logger::log_warn(&format!(
                        "[Codex模型目录] 同步新模型失败: path={}, error={error}",
                        base_dir.display()
                    )),
                }
            }
            changed
        })
        .await
        {
            Ok(added) => changed |= added,
            Err(error) => logger::log_warn(&format!("[Codex模型目录] 同步新模型任务失败: {error}")),
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    if changed {
        if let Err(error) = tokio::task::spawn_blocking(
            crate::modules::codex_local_access::refresh_api_service_experimental_model_ids,
        )
        .await
        {
            logger::log_warn(&format!("[Codex模型目录] 更新共享模型列表失败: {error}"));
        }
        crate::modules::codex_local_access::emit_local_access_state_updated();
    }
}

#[cfg(test)]
mod official_model_sync_tests {
    use super::*;

    const ASTRA: &str = "gpt-6.3-astra";

    fn official() -> Vec<(String, String)> {
        [("gpt-6.2-sol", "GPT-6.2 Sol"), (ASTRA, "GPT-6.3 Astra")]
            .map(|(id, name)| (id.to_string(), name.to_string()))
            .to_vec()
    }

    fn profile() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(experimental_model_policy_path(dir.path()), "enabled\n").unwrap();
        fs::write(
            user_customized_model_catalog_marker_path(dir.path()),
            "customized\n",
        )
        .unwrap();
        fs::write(get_config_toml_path(dir.path()), format!(
            "model = \"gpt-6.2-astra\"\nmodel_catalog_json = \"{CODEX_MANAGED_MODEL_CATALOG_FILE}\"\n"
        )).unwrap();
        fs::write(experimental_model_config_path(dir.path()), serde_json::json!({
            "version": EXPERIMENTAL_MODEL_CATALOG_CONFIG_VERSION,
            "models": [
                { "model_id": "my-alias", "display_name": "My alias" },
                { "model_id": "gpt-6.2-astra", "display_name": "My Astra", "context_window": 12345,
                  "reasoning_efforts": ["low", "high"], "default_reasoning_effort": "high" }
            ],
            "default_model_id": "gpt-6.2-astra",
            "migrations": ["example-migration"],
        }).to_string()).unwrap();
        fs::write(
            experimental_model_catalog_path(dir.path()),
            serde_json::json!({
                "models": [
                    { "slug": "my-alias", "priority": 100 },
                    { "slug": "gpt-6.2-astra", "priority": 101, "context_window": 12345 }
                ]
            })
            .to_string(),
        )
        .unwrap();
        dir
    }

    fn rendered(base_dir: &Path) -> serde_json::Value {
        serde_json::from_str(
            &fs::read_to_string(experimental_model_catalog_path(base_dir)).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn adds_at_the_top_once_and_preserves_model_settings() {
        let dir = profile();
        let base_dir = dir.path();
        let before = read_experimental_model_catalog_config(base_dir).unwrap();
        let old_catalog = rendered(base_dir);
        let toml = fs::read(get_config_toml_path(base_dir)).unwrap();
        let candidates = official();
        std::thread::scope(|scope| {
            let first =
                scope.spawn(|| sync_official_models_for_profile(base_dir, &candidates).unwrap());
            let second =
                scope.spawn(|| sync_official_models_for_profile(base_dir, &candidates).unwrap());
            assert_ne!(first.join().unwrap(), second.join().unwrap());
        });
        let after = read_experimental_model_catalog_config(base_dir).unwrap();
        assert_eq!(after.models.len(), before.models.len() + 1);
        assert_eq!(after.models[0].model_id, ASTRA);
        assert_eq!(after.models[1], before.models[1]);
        assert_eq!(after.models[2], before.models[0]);
        assert_eq!(after.default_model_id, before.default_model_id);
        assert!(after
            .migrations
            .iter()
            .any(|id| id == OFFICIAL_MODEL_ORDER_MIGRATION));
        assert_eq!(fs::read(get_config_toml_path(base_dir)).unwrap(), toml);
        let catalog = rendered(base_dir);
        let models = catalog["models"].as_array().unwrap();
        assert_eq!(models[0]["slug"], ASTRA);
        assert_eq!(models[0]["priority"], 0);
        assert_eq!(models[0]["context_window"], 272_000);
        assert_eq!(
            models[1]["context_window"],
            old_catalog["models"][1]["context_window"]
        );
        assert_eq!(models[2]["slug"], old_catalog["models"][0]["slug"]);
        let bytes = fs::read(experimental_model_config_path(base_dir)).unwrap();
        assert!(!sync_official_models_for_profile(base_dir, &candidates).unwrap());
        assert_eq!(
            fs::read(experimental_model_config_path(base_dir)).unwrap(),
            bytes
        );
    }

    #[test]
    fn user_removal_survives_save_and_later_catalog_changes() {
        let dir = profile();
        let base_dir = dir.path();
        assert!(sync_official_models_for_profile(base_dir, &official()).unwrap());
        let mut config = read_experimental_model_catalog_config(base_dir).unwrap();
        config.models.retain(|model| model.model_id != ASTRA);
        save_model_definitions_with_official_history(
            base_dir,
            &config.models,
            config.default_model_id,
            config.migrations,
        )
        .unwrap();
        let mut later = official();
        later.push(("gpt-7-example".to_string(), "Future model".to_string()));
        assert!(sync_official_models_for_profile(base_dir, &later).unwrap());
        let config = read_experimental_model_catalog_config(base_dir).unwrap();
        assert_eq!(
            config
                .models
                .iter()
                .map(|model| model.model_id.as_str())
                .collect::<Vec<_>>(),
            ["gpt-7-example", "gpt-6.2-astra", "my-alias"]
        );
    }

    #[test]
    fn manually_added_model_is_not_replaced_and_removed_old_models_stay_removed() {
        let dir = profile();
        let base_dir = dir.path();
        let mut config = read_experimental_model_catalog_config(base_dir).unwrap();
        let mut custom = config.models[1].clone();
        custom.model_id = ASTRA.to_ascii_uppercase();
        config.models.push(custom.clone());
        fs::write(
            experimental_model_config_path(base_dir),
            serialize_official_model_config(&config).unwrap(),
        )
        .unwrap();
        assert!(sync_official_models_for_profile(base_dir, &official()).unwrap());
        let config = read_experimental_model_catalog_config(base_dir).unwrap();
        assert_eq!(config.models.len(), 3);
        assert_eq!(config.models.first(), Some(&custom));
        assert!(config.seen_official_models.unwrap().contains(ASTRA));
    }

    #[test]
    fn first_sync_aligns_with_the_official_order_and_keeps_later_user_edits() {
        let dir = profile();
        let base_dir = dir.path();
        let expected = [
            ASTRA,
            "gpt-6.2-sol",
            "gpt-6.2-astra",
            "gpt-6.1-terra",
            "gpt-6.1-sol",
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-luna",
            "my-alias",
            "gpt-5.6-sol",
            "another-alias",
        ];
        let initial = [
            "my-alias",
            "gpt-6.1-sol",
            "gpt-5.6-sol",
            "gpt-6.2-sol",
            "another-alias",
            "gpt-6.2-astra",
            "gpt-6.1-terra",
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-luna",
        ];
        let bundled = crate::modules::codex_model_catalog::bundled_recommended_models();
        assert_eq!(
            bundled
                .iter()
                .take(9)
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            expected[..9]
        );
        let mut config = read_experimental_model_catalog_config(base_dir).unwrap();
        config.models = initial
            .iter()
            .map(|id| {
                let mut model = config.models[0].clone();
                model.model_id = (*id).into();
                model.display_name = (*id).into();
                model
            })
            .collect();
        config.default_model_id = Some("gpt-6.2-sol".into());
        fs::write(
            experimental_model_config_path(base_dir),
            serialize_official_model_config(&config).unwrap(),
        )
        .unwrap();
        fs::write(experimental_model_catalog_path(base_dir), serde_json::json!({
            "models": initial.iter().rev().map(|id| serde_json::json!({"slug": id})).collect::<Vec<_>>()
        }).to_string()).unwrap();
        assert!(sync_official_models_for_profile(base_dir, &official()).unwrap());
        let read_ids = |models: &[CodexExperimentalModelDefinition]| {
            models
                .iter()
                .filter(|model| model.model_id != "gpt-reserve")
                .map(|model| model.model_id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read_ids(&read_experimental_model_definitions(base_dir)),
            expected
        );
        let catalog = rendered(base_dir);
        assert_eq!(
            catalog["models"]
                .as_array()
                .unwrap()
                .iter()
                .map(|model| model["slug"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
        let mut config = read_experimental_model_catalog_config(base_dir).unwrap();
        assert_eq!(config.default_model_id.as_deref(), Some("gpt-6.2-sol"));
        config.models.swap(2, 4);
        let new_order = read_ids(&config.models);
        persist_experimental_model_definitions(
            base_dir,
            config.models,
            config.default_model_id.as_deref(),
        )
        .unwrap();
        assert!(!sync_official_models_for_profile(base_dir, &official()).unwrap());
        assert_eq!(
            read_ids(&read_experimental_model_definitions(base_dir)),
            new_order
        );
    }

    #[test]
    fn retries_missing_catalog_and_deduplicates_after_interrupted_write() {
        let dir = profile();
        let base_dir = dir.path();
        let store_path = experimental_model_config_path(base_dir);
        let catalog_path = experimental_model_catalog_path(base_dir);
        let saved = fs::read(&store_path).unwrap();
        let old_catalog = fs::read(&catalog_path).unwrap();
        fs::remove_file(&catalog_path).unwrap();
        assert!(sync_official_models_for_profile(base_dir, &official()).is_err());
        assert_eq!(fs::read(&store_path).unwrap(), saved);
        fs::write(&catalog_path, old_catalog).unwrap();
        assert!(sync_official_models_for_profile(base_dir, &official()).unwrap());
        // Simulate the rendered file having reached disk just before interruption.
        fs::write(&store_path, saved).unwrap();
        assert!(sync_official_models_for_profile(base_dir, &official()).unwrap());
        assert_eq!(
            rendered(base_dir)["models"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|model| model["slug"] == ASTRA)
                .count(),
            1
        );
    }

    #[test]
    fn skips_provider_and_disabled_profiles_without_recreating_deleted_files() {
        let dir = profile();
        let base_dir = dir.path();
        let config_path = get_config_toml_path(base_dir);
        let contents = fs::read_to_string(&config_path).unwrap();
        fs::write(
            &config_path,
            format!("model_provider = \"codex_local_access\"\n{contents}"),
        )
        .unwrap();
        assert!(!sync_official_models_for_profile(base_dir, &official()).unwrap());
        fs::write(&config_path, contents).unwrap();
        let path = experimental_model_config_path(base_dir);
        fs::remove_file(&path).unwrap();
        assert!(!sync_official_models_for_profile(base_dir, &official()).unwrap());
        assert!(!path.exists());
        fs::remove_file(experimental_model_policy_path(base_dir)).unwrap();
        assert!(!sync_official_models_for_profile(base_dir, &official()).unwrap());
    }
}
