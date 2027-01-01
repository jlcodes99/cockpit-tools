use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::codex::{CodexExperimentalModelDefinition, CodexQuickConfig};
use crate::modules;

pub(super) const PENDING_MODEL_CATALOG_FILE: &str = ".cockpit-pending-model-catalog.json";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PendingModelCatalog {
    pub(super) enabled: bool,
    models: Vec<CodexExperimentalModelDefinition>,
    default_model_id: Option<String>,
}

impl PendingModelCatalog {
    pub(super) fn apply_to_view(&self, config: &mut CodexQuickConfig) {
        if config.experimental_model_catalog_source != "account" {
            config.experimental_model_catalog_source = "pending".into();
        }
        config.experimental_model_catalog_enabled = self.enabled;
        config.experimental_model_catalog_models = self.models.clone();
        config.experimental_model_catalog_default_model_id = self.default_model_id.clone();
    }
}

pub(super) fn read_pending_model_catalog(
    profile: &Path,
) -> Result<Option<PendingModelCatalog>, String> {
    match std::fs::read(profile.join(PENDING_MODEL_CATALOG_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| format!("读取待生效模型配置失败: {}", error)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("读取待生效模型配置失败: {}", error)),
    }
}

pub(super) fn quick_config_with_pending(
    profile: &Path,
    mut config: CodexQuickConfig,
) -> Result<CodexQuickConfig, String> {
    if let Some(draft) = read_pending_model_catalog(profile)? {
        draft.apply_to_view(&mut config);
    }
    Ok(config)
}

// Use the same cross-process lease as launch and deferred edits. Only an explicit,
// successful live catalog save supersedes a draft. Routing lives in the instance store.
pub(super) fn save_live_quick_config(
    profile: &Path,
    changes_catalog: bool,
    save: impl FnOnce() -> Result<CodexQuickConfig, String>,
) -> Result<CodexQuickConfig, String> {
    let _lease = modules::codex_account::try_acquire_profile_mutation_lease(
        profile,
        "save-live-model-settings",
    )?;
    let saved = save()?;
    if changes_catalog {
        modules::atomic_write::remove_file_locked(&profile.join(PENDING_MODEL_CATALOG_FILE))?;
        Ok(saved)
    } else {
        quick_config_with_pending(profile, saved)
    }
}

// The instance editor can submit context and a staged catalog together. Update
// the staged list without activating it before the corresponding routing change.
// The caller holds the profile lease, including during compensation on failure.
pub(super) fn save_instance_quick_config_with_pending(
    profile: &Path,
    window: Option<i64>,
    compact: Option<i64>,
    enabled: Option<bool>,
    models: Option<Vec<CodexExperimentalModelDefinition>>,
    default_model_id: Option<String>,
) -> Result<CodexQuickConfig, String> {
    let Some(previous) = read_pending_model_catalog(profile)? else {
        return modules::codex_account::save_quick_config_for_base_dir_with_default(
            profile,
            window,
            compact,
            enabled,
            models,
            default_model_id,
        );
    };
    let edit = enabled.is_some() || models.is_some();
    if edit {
        save_pending_model_catalog(
            profile,
            enabled.unwrap_or(previous.enabled),
            models.unwrap_or_else(|| previous.models.clone()),
            default_model_id,
        )?;
    }
    match modules::codex_account::save_quick_config_for_base_dir_with_default(
        profile, window, compact, None, None, None,
    ) {
        Ok(saved) => quick_config_with_pending(profile, saved),
        Err(error) => {
            if edit {
                restore_pending_model_catalog(profile, Some(&previous))?;
            }
            Err(error)
        }
    }
}

pub(super) fn save_pending_model_catalog(
    profile: &Path,
    enabled: bool,
    models: Vec<CodexExperimentalModelDefinition>,
    default_model_id: Option<String>,
) -> Result<CodexQuickConfig, String> {
    let mut config = modules::codex_account::read_quick_config_from_config_toml(profile)?;
    if !config.experimental_model_catalog_available {
        return Err("当前实例不支持受管模型目录".to_string());
    }
    let models = if enabled {
        let models = modules::codex_account::normalize_experimental_model_definitions_for_profile(
            Some(profile),
            models,
        )?;
        modules::codex_account::validate_profile_reasoning_efforts(profile, &models)?;
        models
    } else {
        models
    };
    let default_model_id = default_model_id.filter(|id| {
        enabled
            && models
                .iter()
                .any(|model| model.model_id.eq_ignore_ascii_case(id))
    });
    let draft = PendingModelCatalog {
        enabled,
        models,
        default_model_id,
    };
    let content = serde_json::to_string_pretty(&draft).map_err(|error| error.to_string())?;
    modules::atomic_write::write_string_atomic(
        &profile.join(PENDING_MODEL_CATALOG_FILE),
        &content,
    )?;
    draft.apply_to_view(&mut config);
    Ok(config)
}

pub(super) fn restore_pending_model_catalog(
    profile: &Path,
    previous: Option<&PendingModelCatalog>,
) -> Result<(), String> {
    let path = profile.join(PENDING_MODEL_CATALOG_FILE);
    match previous {
        Some(previous) => modules::atomic_write::write_string_atomic(
            &path,
            &serde_json::to_string_pretty(previous).map_err(|error| error.to_string())?,
        ),
        None => modules::atomic_write::remove_file_locked(&path).map(|_| ()),
    }
}

pub(super) fn apply_pending_model_catalog(profile: &Path) -> Result<(), String> {
    let Some(draft) = read_pending_model_catalog(profile)? else {
        return Ok(());
    };
    modules::codex_account::save_model_catalog_for_base_dir_preserving_context(
        profile,
        draft.enabled,
        draft.models,
        draft.default_model_id,
    )?;
    modules::atomic_write::remove_file_locked(&profile.join(PENDING_MODEL_CATALOG_FILE))?;
    Ok(())
}

#[cfg(test)]
mod pending_catalog_tests {
    use super::*;
    use modules::codex_account as account;

    const A: &str = "gpt-6.2-sol";
    const B: &str = "gpt-6.1-terra";

    fn list(id: &str) -> Vec<CodexExperimentalModelDefinition> {
        vec![serde_json::from_value(serde_json::json!({
            "model_id": id, "display_name": id
        }))
        .unwrap()]
    }

    fn stage(profile: &Path) {
        save_pending_model_catalog(profile, true, list(A), Some(A.into())).unwrap();
        let current = account::read_quick_config_from_config_toml(profile).unwrap();
        let view = quick_config_with_pending(profile, current).unwrap();
        assert_eq!(view.experimental_model_catalog_source, "pending");
        assert_eq!(view.experimental_model_catalog_models[0].model_id, A);
    }

    #[test]
    fn live_save_or_disable_supersedes_draft_at_next_launch() {
        for enabled in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let profile = dir.path();
            stage(profile);
            save_live_quick_config(profile, true, || {
                account::save_model_catalog_for_base_dir_preserving_context(
                    profile,
                    enabled,
                    list(B),
                    Some(B.into()),
                )
            })
            .unwrap();
            assert!(read_pending_model_catalog(profile).unwrap().is_none());
            apply_pending_model_catalog(profile).unwrap();
            let current = account::read_quick_config_from_config_toml(profile).unwrap();
            assert_eq!(current.experimental_model_catalog_enabled, enabled);
            if enabled {
                assert_eq!(current.experimental_model_catalog_models, list(B));
                assert_eq!(
                    current
                        .experimental_model_catalog_default_model_id
                        .as_deref(),
                    Some(B)
                );
            }
        }
    }

    #[test]
    fn context_only_and_failed_live_save_keep_pending_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path();
        stage(profile);
        let view = save_live_quick_config(profile, false, || {
            account::save_quick_config_for_base_dir_with_default(
                profile,
                Some(80_000),
                Some(60_000),
                None,
                None,
                None,
            )
        })
        .unwrap();
        assert_eq!(view.experimental_model_catalog_source, "pending");
        assert!(save_live_quick_config(profile, true, || {
            account::save_model_catalog_for_base_dir_preserving_context(profile, true, vec![], None)
        })
        .is_err());
        assert_eq!(
            read_pending_model_catalog(profile).unwrap().unwrap().models,
            list(A)
        );
        apply_pending_model_catalog(profile).unwrap();
        let current = account::read_quick_config_from_config_toml(profile).unwrap();
        assert_eq!(current.experimental_model_catalog_models, list(A));
        assert_eq!(current.detected_model_context_window, Some(80_000));
    }

    #[test]
    fn staged_route_edit_rolls_back_failure_and_excludes_concurrent_live_save() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path();
        let _lease = account::try_acquire_profile_mutation_lease(profile, "test-route").unwrap();
        stage(profile);
        assert!(save_live_quick_config(profile, true, || panic!("busy profile")).is_err());
        assert!(save_instance_quick_config_with_pending(
            profile,
            Some(-1),
            None,
            Some(true),
            Some(list(B)),
            Some(B.into()),
        )
        .is_err());
        assert_eq!(
            read_pending_model_catalog(profile).unwrap().unwrap().models,
            list(A)
        );
        let view = save_instance_quick_config_with_pending(
            profile,
            Some(80_000),
            None,
            Some(true),
            Some(list(B)),
            Some(B.into()),
        )
        .unwrap();
        assert_eq!(view.experimental_model_catalog_source, "pending");
        assert!(
            !account::read_quick_config_from_config_toml(profile)
                .unwrap()
                .experimental_model_catalog_enabled
        );
        apply_pending_model_catalog(profile).unwrap();
        let current = account::read_quick_config_from_config_toml(profile).unwrap();
        assert_eq!(current.experimental_model_catalog_models, list(B));
    }
}
