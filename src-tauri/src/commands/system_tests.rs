// System commands 测试：配置 patch、备份与路径行为。
// 测试作为原 tests 模块内部实现被 include。
    use super::{
        antigravity_metadata_root_matches_target_with_product_metadata,
        antigravity_product_json_target, apply_codex_quota_alert_thresholds,
        apply_general_config_updates, lock_general_config_transaction,
        normalize_antigravity_metadata_root, read_antigravity_product_json_metadata, UserConfig,
    };
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn antigravity_family_quota_config_patch_round_trips_independent_rules() {
        let mut config = UserConfig::default();
        config.auto_switch_window_thresholds_enabled = true;
        config.auto_switch_five_hour_threshold = 7;
        config.auto_switch_weekly_threshold = 12;
        let updates = serde_json::json!({
            "auto_switch_claude_enabled": false,
            "auto_switch_claude_threshold": 30,
            "auto_switch_antigravity_enabled": true,
            "auto_switch_antigravity_threshold": 8,
        });
        apply_general_config_updates(&mut config, updates.as_object().unwrap()).unwrap();
        let restored: UserConfig = serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert!(!restored.auto_switch_claude_enabled);
        assert!(restored.auto_switch_antigravity_enabled);
        assert_eq!(restored.auto_switch_claude_threshold, Some(30));
        assert_eq!(restored.auto_switch_antigravity_threshold, Some(8));
        assert!(restored.auto_switch_window_thresholds_enabled);
        assert_eq!(restored.auto_switch_five_hour_threshold, 7);
        assert_eq!(restored.auto_switch_weekly_threshold, 12);
        let reset = serde_json::json!({"auto_switch_claude_enabled": true, "auto_switch_claude_threshold": null});
        apply_general_config_updates(&mut config, reset.as_object().unwrap()).unwrap();
        assert!(config.auto_switch_claude_enabled);
        assert_eq!(config.auto_switch_claude_threshold, None);
        assert_eq!(config.auto_switch_antigravity_threshold, Some(8));
        let clamped = serde_json::json!({"auto_switch_claude_threshold": 200, "auto_switch_antigravity_threshold": -1});
        apply_general_config_updates(&mut config, clamped.as_object().unwrap()).unwrap();
        assert_eq!(config.auto_switch_claude_threshold, Some(100));
        assert_eq!(config.auto_switch_antigravity_threshold, Some(0));
        let invalid = serde_json::json!({"auto_switch_antigravity_threshold": "20"});
        assert!(apply_general_config_updates(&mut config, invalid.as_object().unwrap()).is_err());
        assert_eq!(config.auto_switch_antigravity_threshold, Some(0));
    }

    #[test]
    fn token_refresh_backup_round_trips_json_and_zip() {
        const FIXTURE_DIR: &str = "COCKPIT_TOKEN_REFRESH_BACKUP_TEST_DIR";
        let Some(root) = std::env::var_os(FIXTURE_DIR).map(PathBuf::from) else {
            let root = tempfile::tempdir().unwrap();
            let (_, module) = module_path!().split_once("::").unwrap();
            let test = format!("{module}::token_refresh_backup_round_trips_json_and_zip");
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &test])
                .env(FIXTURE_DIR, root.path())
                .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.path())
                .status()
                .unwrap();
            assert!(status.success(), "backup fixture subprocess failed");
            return;
        };

        let backup_dir = root.join("configured-backups");
        crate::modules::config::patch_user_config(|config| {
            config.backup_directory = backup_dir.to_string_lossy().into_owned();
            Ok(())
        })
        .unwrap();
        let file_name = concat!(
            "cockpit_auto_backup_accounts_2026-11-16_19-30-00_token-refresh-",
            "5a34bc89-b507-4631-816b-0c8584cd0945.json",
        );
        let content = r#"{"accounts":{"platforms":{"codex":{"exported_data":[{"id":"fixture","tokens":{"refresh_token":"rotated-fixture"}}]}}}}"#;
        let path = super::write_managed_backup_file(file_name.into(), content.into()).unwrap();
        assert_eq!(Path::new(&path), backup_dir.join(file_name));

        let files = super::list_auto_backup_files_sync().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_name, file_name);
        assert_eq!(files[0].platforms.len(), 1);
        assert_eq!(files[0].platforms[0].platform, "codex");
        assert_eq!(files[0].platforms[0].account_count, 1);
        let archive = files[0].archive_file_name.as_deref().unwrap();
        assert_eq!(super::read_auto_backup_file(file_name.into()).unwrap(), content);
        assert_eq!(super::read_auto_backup_file(archive.into()).unwrap(), content);
    }

    #[test]
    fn antigravity_desktop_path_and_ide_path_patch_independently() {
        let mut config = UserConfig::default();
        let settings = serde_json::json!({
            "antigravity_app_path": "/Applications/Antigravity IDE.app",
            "antigravity_legacy_app_path": "/Applications/Antigravity.app",
        });
        apply_general_config_updates(&mut config, settings.as_object().unwrap()).unwrap();
        let clear_desktop = serde_json::json!({"antigravity_legacy_app_path": ""});
        apply_general_config_updates(&mut config, clear_desktop.as_object().unwrap()).unwrap();
        assert!(config.antigravity_legacy_app_path.is_empty());
        assert_eq!(config.antigravity_app_path, "/Applications/Antigravity IDE.app");
    }

    #[test]
    fn antigravity_desktop_defaults_patch_keeps_existing_configuration_compatible() {
        let mut previous = serde_json::to_value(UserConfig::default()).unwrap();
        previous
            .as_object_mut()
            .unwrap()
            .remove("antigravity_desktop_quota_capsule_enabled");
        let mut config: UserConfig = serde_json::from_value(previous).unwrap();
        assert!(config.antigravity_desktop_quota_capsule_enabled);

        let custom = serde_json::json!({
            "antigravity_desktop_chinese_enabled": true,
            "antigravity_desktop_layout": "knowledge_work",
            "antigravity_desktop_permission": "turbo",
            "antigravity_legacy_app_path": "/Applications/Antigravity.app",
        });
        apply_general_config_updates(&mut config, custom.as_object().unwrap()).unwrap();

        let restored = serde_json::json!({
            "antigravity_desktop_chinese_enabled": false,
            "antigravity_desktop_layout": "software_engineering",
            "antigravity_desktop_permission": "request_review",
            "antigravity_desktop_quota_capsule_enabled": false,
        });
        apply_general_config_updates(&mut config, restored.as_object().unwrap()).unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        for (field, value) in restored.as_object().unwrap() {
            assert_eq!(saved.get(field), Some(value));
        }
        assert_eq!(config.antigravity_legacy_app_path, "/Applications/Antigravity.app");
        let reloaded: UserConfig = serde_json::from_value(saved).unwrap();
        assert!(!reloaded.antigravity_desktop_quota_capsule_enabled);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn workbuddy_general_settings_reject_new_node_paths_without_blocking_other_changes() {
        let previous = r"C:\WorkBuddy\resources\node.exe";
        let mut config = UserConfig {
            workbuddy_app_path: previous.into(),
            ..UserConfig::default()
        };
        let unrelated = serde_json::json!({"workbuddy_auto_refresh_minutes": 30});
        apply_general_config_updates(&mut config, unrelated.as_object().unwrap()).unwrap();
        assert_eq!(config.workbuddy_auto_refresh_minutes, 30);
        assert_eq!(config.workbuddy_app_path, previous);

        let other_node = r"D:\WorkBuddy\resources\NODE.EXE";
        let invalid = serde_json::json!({"workbuddy_app_path": other_node});
        let error = apply_general_config_updates(&mut config, invalid.as_object().unwrap())
            .unwrap_err();
        assert!(error.contains(other_node));
        assert_eq!(config.workbuddy_app_path, previous);

        for path in [r"C:\WorkBuddy\WorkBuddy.exe", ""] {
            let update = serde_json::json!({"workbuddy_app_path": path});
            apply_general_config_updates(&mut config, update.as_object().unwrap()).unwrap();
            assert_eq!(config.workbuddy_app_path, path);
        }
    }

    struct MetadataTestDir(PathBuf);

    impl MetadataTestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "cockpit-tools-antigravity-metadata-{}-{}",
                std::process::id(),
                name
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create metadata test directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for MetadataTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn assert_same_fs_path(left: &Path, right: &Path) {
        let left = std::fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
        let right = std::fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
        assert_eq!(left, right);
    }

    fn write_antigravity_product_json(root: &Path) {
        let product_dir = root.join("resources").join("app");
        std::fs::create_dir_all(&product_dir).expect("create product metadata directory");
        std::fs::write(
            product_dir.join("product.json"),
            r#"{"nameShort":"Antigravity IDE","ideVersion":"1.2.3"}"#,
        )
        .expect("write product metadata");
    }

    #[test]
    fn antigravity_metadata_uses_install_root_for_root_executable() {
        let install = MetadataTestDir::new("root-executable");
        write_antigravity_product_json(install.path());
        let executable = install.path().join("antigravity-ide");
        std::fs::write(&executable, b"launcher").expect("write root executable");

        let root = normalize_antigravity_metadata_root(&executable)
            .expect("resolve metadata root from executable");
        let metadata = read_antigravity_product_json_metadata(&root)
            .expect("read product.json from install root");

        assert_same_fs_path(&root, install.path());
        assert_eq!(metadata.version, "1.2.3");
    }

    #[test]
    fn antigravity_metadata_uses_install_root_for_bin_launcher() {
        let install = MetadataTestDir::new("bin-launcher");
        write_antigravity_product_json(install.path());
        let executable = install.path().join("bin").join("antigravity-ide");
        std::fs::create_dir_all(executable.parent().expect("launcher parent"))
            .expect("create launcher directory");
        std::fs::write(&executable, b"launcher").expect("write bin launcher");

        let root = normalize_antigravity_metadata_root(&executable)
            .expect("resolve metadata root from bin launcher");
        let metadata = read_antigravity_product_json_metadata(&root)
            .expect("read product.json from install root");

        assert_same_fs_path(&root, install.path());
        assert_eq!(metadata.version, "1.2.3");
    }

    #[test]
    fn antigravity_metadata_skips_invalid_primary_product_json() {
        let install = MetadataTestDir::new("invalid-primary-product-json");
        let primary = install.path().join("resources").join("app");
        let fallback = install.path().join("app");
        std::fs::create_dir_all(&primary).expect("create primary metadata directory");
        std::fs::create_dir_all(&fallback).expect("create fallback metadata directory");
        std::fs::write(primary.join("product.json"), b"not-json")
            .expect("write invalid primary product metadata");
        std::fs::write(
            fallback.join("product.json"),
            r#"{"nameShort":"Antigravity IDE","ideVersion":"9.8.7"}"#,
        )
        .expect("write fallback product metadata");

        let metadata = read_antigravity_product_json_metadata(install.path())
            .expect("read fallback product metadata");

        assert_eq!(metadata.version, "9.8.7");
    }

    #[test]
    fn metadata_target_skips_unrelated_primary_product_json() {
        let install = MetadataTestDir::new("unrelated-primary-product-json");
        let primary = install.path().join("resources").join("app");
        let fallback = install.path().join("app");
        std::fs::create_dir_all(&primary).expect("create primary metadata directory");
        std::fs::create_dir_all(&fallback).expect("create fallback metadata directory");
        std::fs::write(
            primary.join("product.json"),
            r#"{"nameShort":"Other IDE","version":"1.0.0"}"#,
        )
        .expect("write unrelated primary product metadata");
        std::fs::write(
            fallback.join("product.json"),
            r#"{"nameShort":"Antigravity IDE","ideVersion":"9.8.7"}"#,
        )
        .expect("write fallback product metadata");

        assert_eq!(
            antigravity_product_json_target(install.path()),
            Some("antigravity_ide")
        );
        let metadata = read_antigravity_product_json_metadata(install.path())
            .expect("read fallback Antigravity metadata");
        assert_eq!(metadata.product_name, "Antigravity IDE");
        assert_eq!(metadata.version, "9.8.7");
    }

    #[cfg(unix)]
    #[test]
    fn antigravity_metadata_follows_bin_launcher_symlink_to_install_root() {
        let install = MetadataTestDir::new("symlink-space-含");
        write_antigravity_product_json(install.path());
        let launcher = install.path().join("bin").join("antigravity-ide");
        let link = install.path().join("launcher-link");
        std::fs::create_dir_all(launcher.parent().expect("launcher parent"))
            .expect("create launcher directory");
        std::fs::write(&launcher, b"launcher").expect("write bin launcher");
        std::os::unix::fs::symlink("bin/antigravity-ide", &link).expect("create launcher symlink");

        let root = normalize_antigravity_metadata_root(&link)
            .expect("resolve metadata root from symlink launcher");
        let metadata = read_antigravity_product_json_metadata(&root)
            .expect("read product metadata through symlink root");

        assert_same_fs_path(&root, install.path());
        assert_eq!(metadata.version, "1.2.3");
    }

    #[test]
    fn configured_neutral_executable_uses_product_metadata_for_ide_target() {
        let install = MetadataTestDir::new("neutral-configured-executable");
        write_antigravity_product_json(install.path());
        let executable = install.path().join("MyIDE.AppImage");
        std::fs::write(&executable, b"launcher").expect("write neutral executable");

        let root = normalize_antigravity_metadata_root(&executable)
            .expect("resolve metadata root from neutral executable");
        assert!(
            antigravity_metadata_root_matches_target_with_product_metadata(
                &root,
                Some("antigravity_ide"),
                true,
            )
        );
        assert_eq!(
            read_antigravity_product_json_metadata(&root)
                .expect("read configured product metadata")
                .version,
            "1.2.3"
        );
    }

    #[test]
    fn ide_version_field_classifies_metadata_without_a_product_name() {
        let install = MetadataTestDir::new("unnamed-product");
        let product_dir = install.path().join("resources").join("app");
        std::fs::create_dir_all(&product_dir).expect("create unnamed product metadata directory");
        std::fs::write(
            product_dir.join("product.json"),
            r#"{"ideVersion":"2.4.6"}"#,
        )
        .expect("write unnamed product metadata");

        assert!(
            antigravity_metadata_root_matches_target_with_product_metadata(
                install.path(),
                Some("antigravity_ide"),
                true,
            )
        );
        assert!(
            !antigravity_metadata_root_matches_target_with_product_metadata(
                install.path(),
                Some("antigravity"),
                true,
            )
        );
    }

    #[test]
    fn product_metadata_takes_precedence_over_install_directory_spelling() {
        let parent = MetadataTestDir::new("metadata-target-precedence");
        let install = parent.path().join("antigravity-ide");
        let product_dir = install.join("resources").join("app");
        std::fs::create_dir_all(&product_dir).expect("create legacy product metadata directory");
        std::fs::write(
            product_dir.join("product.json"),
            r#"{"nameShort":"Antigravity","version":"3.2.1"}"#,
        )
        .expect("write legacy product metadata");

        assert!(
            antigravity_metadata_root_matches_target_with_product_metadata(
                &install,
                Some("antigravity"),
                true,
            )
        );
        assert!(
            !antigravity_metadata_root_matches_target_with_product_metadata(
                &install,
                Some("antigravity_ide"),
                true,
            )
        );
    }

    #[test]
    fn general_config_transaction_lock_serializes_side_effecting_writes() {
        let first_guard = lock_general_config_transaction().expect("acquire first transaction");
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();

        let worker = thread::spawn(move || {
            attempt_tx.send(()).expect("signal lock attempt");
            let _guard = lock_general_config_transaction().expect("acquire second transaction");
            acquired_tx.send(()).expect("signal lock acquisition");
        });

        attempt_rx.recv().expect("wait for lock attempt");
        assert!(acquired_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(first_guard);
        acquired_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("second transaction should continue after unlock");
        worker.join().expect("join transaction worker");
    }

    #[test]
    fn tray_visibility_defaults_on_and_round_trips_without_changing_preferences() {
        let mut legacy = serde_json::to_value(UserConfig::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("show_tray_icon");
        let mut config: UserConfig = serde_json::from_value(legacy).unwrap();
        assert!(config.show_tray_icon);

        config.hide_dock_icon = true;
        config.menu_bar_quota_enabled = true;
        config.startup_minimized = true;
        for visible in [false, true] {
            let patch = serde_json::json!({ "show_tray_icon": visible });
            apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            let restored: UserConfig = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.show_tray_icon, visible);
            assert!(restored.hide_dock_icon);
            assert!(restored.menu_bar_quota_enabled);
            assert!(crate::should_hide_startup_minimized_window(
                &restored, true
            ));
        }
    }

    #[test]
    fn menu_bar_left_click_defaults_to_quota_and_preserves_the_saved_choice() {
        let mut legacy = serde_json::to_value(UserConfig::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("menu_bar_left_click_opens_main_window");
        let mut config: UserConfig = serde_json::from_value(legacy).unwrap();
        assert!(!config.menu_bar_left_click_opens_main_window);

        for opens_main_window in [true, false] {
            let patch = serde_json::json!({
                "menu_bar_left_click_opens_main_window": opens_main_window
            });
            apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
            let other_patch = serde_json::json!({ "show_tray_icon": false });
            apply_general_config_updates(&mut config, other_patch.as_object().unwrap()).unwrap();
            let reloaded: UserConfig =
                serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
            assert_eq!(reloaded.menu_bar_left_click_opens_main_window, opens_main_window);
        }
    }

    #[test]
    fn menu_bar_quota_layout_defaults_and_survives_unrelated_updates() {
        let mut legacy = serde_json::to_value(UserConfig::default()).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("menu_bar_quota_layout");
        let mut config: UserConfig = serde_json::from_value(legacy).unwrap();
        assert_eq!(config.menu_bar_quota_layout, "horizontal");
        for (input, expected) in [
            (" stacked ", "stacked"),
            ("horizontal", "horizontal"),
            ("invalid", "horizontal"),
        ] {
            let patch = serde_json::json!({ "menu_bar_quota_layout": input });
            apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
            let unrelated = serde_json::json!({ "show_tray_icon": false });
            apply_general_config_updates(&mut config, unrelated.as_object().unwrap()).unwrap();
            let restored: UserConfig =
                serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
            assert_eq!(restored.menu_bar_quota_layout, expected);
        }
    }

    #[test]
    fn menu_bar_quota_keeps_claude_cli_separate_from_desktop() {
        let mut config = UserConfig::default();
        for platform in ["claude_cli", "claude_manager", "t3code"] {
            let patch = serde_json::json!({ "menu_bar_quota_platform": platform });
            apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            let reloaded: UserConfig = serde_json::from_value(saved).unwrap();
            assert_eq!(reloaded.menu_bar_quota_platform, platform);
        }
    }

    #[test]
    fn antigravity_menu_quota_metric_defaults_and_survives_unrelated_settings() {
        let mut old = serde_json::to_value(UserConfig::default()).unwrap();
        old.as_object_mut().unwrap().remove("menu_bar_antigravity_metric");
        let mut config: UserConfig = serde_json::from_value(old).unwrap();
        assert!(config.menu_bar_antigravity_metric.is_empty());
        let patch = serde_json::json!({ "menu_bar_antigravity_metric": " gemini:weekly " });
        apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
        let patch = serde_json::json!({ "menu_bar_quota_platform": "codex" });
        apply_general_config_updates(&mut config, patch.as_object().unwrap()).unwrap();
        let reloaded: UserConfig = serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert_eq!(reloaded.menu_bar_antigravity_metric, "gemini:weekly");
    }

    #[test]
    fn general_config_patch_validates_codex_app_enhancements_atomically() {
        let mut config = UserConfig::default();
        config.language = "ja".to_string();
        let updates = serde_json::json!({
            "codex_app_api_quota_compat_enabled": true
        });
        apply_general_config_updates(&mut config, updates.as_object().unwrap()).unwrap();
        assert!(config.codex_app_api_quota_compat_enabled);
        assert_eq!(config.language, "ja");
        let invalid = serde_json::json!({
            "codex_app_api_quota_compat_enabled": "invalid boolean"
        });
        assert!(apply_general_config_updates(&mut config, invalid.as_object().unwrap()).is_err());
        assert!(config.codex_app_api_quota_compat_enabled);
    }

    #[test]
    fn general_config_patch_native_predictions_preserves_other_preferences() {
        let mut config = UserConfig::default();
        config.language = "ja".to_string();

        let before = serde_json::to_value(&config).unwrap();
        let updates = serde_json::json!({"codex_app_native_predictions_enabled": true});
        apply_general_config_updates(&mut config, updates.as_object().unwrap())
            .expect("enable predictions independently");
        let mut expected = before;
        expected["codex_app_native_predictions_enabled"] = serde_json::json!(true);
        assert_eq!(serde_json::to_value(&config).unwrap(), expected);

        let invalid = serde_json::json!({
            "codex_app_native_fast_enabled": true,
            "codex_app_native_predictions_enabled": "true"
        });
        assert!(apply_general_config_updates(&mut config, invalid.as_object().unwrap()).is_err());
        assert_eq!(serde_json::to_value(&config).unwrap(), expected);

        let disabled = serde_json::json!({"codex_app_native_predictions_enabled": false});
        apply_general_config_updates(&mut config, disabled.as_object().unwrap())
            .expect("disable predictions independently");
        assert!(!config.codex_app_native_predictions_enabled);

        assert!(config.codex_app_api_quota_compat_enabled);
        assert_eq!(config.language, "ja");
    }

    #[test]
    fn general_config_patch_rejects_retired_codex_api_dictation_fields_atomically() {
        for (field, value) in [
            ("codex_app_native_fast_enabled", serde_json::json!(false)),
            ("codex_app_api_dictation_enabled", serde_json::json!(true)),
            (
                "codex_app_api_dictation_model",
                serde_json::json!("legacy-model"),
            ),
        ] {
            let mut config = UserConfig::default();
            let before = serde_json::to_value(&config).expect("serialize current configuration");
            let mut updates = serde_json::json!({"codex_app_api_quota_compat_enabled": false});
            updates.as_object_mut().unwrap().insert(field.into(), value);
            let error = apply_general_config_updates(&mut config, updates.as_object().unwrap())
                .expect_err("retired dictation fields must not be writable");
            assert!(error.contains(field));
            assert_eq!(serde_json::to_value(&config).unwrap(), before);
        }
    }

    #[test]
    fn general_config_patch_only_changes_submitted_fields() {
        let mut config = UserConfig {
            theme: "dark".to_string(),
            auto_refresh_minutes: 10,
            ..UserConfig::default()
        };
        let updates = serde_json::json!({ "theme": "light" })
            .as_object()
            .expect("patch should be an object")
            .clone();

        apply_general_config_updates(&mut config, &updates).expect("patch should succeed");

        assert_eq!(config.theme, "light");
        assert_eq!(config.auto_refresh_minutes, 10);
    }

    #[test]
    fn general_config_patch_persists_session_sharing_switches() {
        let mut config = UserConfig::default();
        assert!(!config.claude_share_code_sessions_on_switch);
        assert!(config.workbuddy_ai_share_sessions_on_switch);
        let mut old_config = serde_json::to_value(&config).unwrap();
        old_config
            .as_object_mut()
            .unwrap()
            .remove("workbuddy_ai_share_sessions_on_switch");
        old_config["workbuddy_share_sessions_on_switch"] = serde_json::json!(false);
        config = serde_json::from_value(old_config).unwrap();
        assert!(!config.workbuddy_share_sessions_on_switch);
        assert!(config.workbuddy_ai_share_sessions_on_switch);
        let updates = serde_json::json!({
            "claude_share_code_sessions_on_switch": true,
            "codebuddy_share_sessions_on_switch": true,
            "codebuddy_cn_share_sessions_on_switch": true,
            "trae_share_sessions_on_switch": true,
            "trae_solo_share_sessions_on_switch": true,
            "trae_cn_share_sessions_on_switch": true,
            "trae_solo_cn_share_sessions_on_switch": true,
            "workbuddy_share_sessions_on_switch": true,
            "workbuddy_ai_share_sessions_on_switch": false,
        })
        .as_object()
        .expect("patch should be an object")
        .clone();

        apply_general_config_updates(&mut config, &updates)
            .expect("session sharing patch should succeed");

        assert!(config.claude_share_code_sessions_on_switch);
        assert!(config.codebuddy_share_sessions_on_switch);
        assert!(config.codebuddy_cn_share_sessions_on_switch);
        assert!(config.trae_share_sessions_on_switch);
        assert!(config.trae_solo_share_sessions_on_switch);
        assert!(config.trae_cn_share_sessions_on_switch);
        assert!(config.trae_solo_cn_share_sessions_on_switch);
        assert!(config.workbuddy_share_sessions_on_switch);
        assert!(!config.workbuddy_ai_share_sessions_on_switch);
    }

    #[test]
    fn general_config_patch_rejects_non_general_fields() {
        let mut config = UserConfig::default();
        let updates = serde_json::json!({ "webdav_sync_password": "secret" })
            .as_object()
            .expect("patch should be an object")
            .clone();

        let error = apply_general_config_updates(&mut config, &updates)
            .expect_err("unsupported field should fail");

        assert!(error.contains("webdav_sync_password"));
    }

    #[test]
    fn general_config_patch_rejects_retired_codex_client_policy() {
        let mut config = UserConfig::default();
        let before = serde_json::to_value(&config).expect("serialize config");
        let updates = serde_json::json!({
            "codex_cli_only_allow_app_server_clients": true,
        })
        .as_object()
        .expect("patch object")
        .clone();
        let error = apply_general_config_updates(&mut config, &updates)
            .expect_err("retired setting must not be writable");
        assert!(error.contains("codex_cli_only_allow_app_server_clients"));
        assert_eq!(serde_json::to_value(&config).expect("serialize unchanged config"), before);
    }

    #[test]
    fn automatic_session_repair_preference_roundtrips_through_general_settings() {
        use crate::modules::config::CodexAutomaticSessionRepair::{IndexOnly, Off, Quick};

        let mut config: UserConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.codex_automatic_session_repair, Quick);
        for (value, mode) in [("off", Off), ("index_only", IndexOnly), ("quick", Quick)] {
            let updates = serde_json::json!({"codex_automatic_session_repair": value});
            apply_general_config_updates(&mut config, updates.as_object().unwrap()).unwrap();
            let restored: UserConfig = serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
            assert_eq!(restored.codex_automatic_session_repair, mode);
        }
    }

    #[test]
    fn cli_auto_refresh_setting_is_opt_in_and_roundtrips() {
        let mut config: UserConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!config.codex_cli_auto_refresh_on_switch);
        for enabled in [true, false] {
            let updates = serde_json::json!({ "codex_cli_auto_refresh_on_switch": enabled });
            apply_general_config_updates(&mut config, updates.as_object().unwrap()).unwrap();
            let restored: UserConfig =
                serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
            assert_eq!(restored.codex_cli_auto_refresh_on_switch, enabled);
        }
    }

    #[test]
    fn unrelated_general_save_preserves_distinct_codex_quota_thresholds() {
        let mut config = UserConfig {
            codex_quota_alert_threshold: 20,
            codex_quota_alert_primary_threshold: 10,
            codex_quota_alert_secondary_threshold: 30,
            ..UserConfig::default()
        };

        apply_codex_quota_alert_thresholds(&mut config, Some(20), None, None);

        assert_eq!(config.codex_quota_alert_primary_threshold, 10);
        assert_eq!(config.codex_quota_alert_secondary_threshold, 30);
    }

    #[test]
    fn changed_legacy_codex_quota_threshold_updates_both_windows() {
        let mut config = UserConfig {
            codex_quota_alert_threshold: 20,
            codex_quota_alert_primary_threshold: 10,
            codex_quota_alert_secondary_threshold: 30,
            ..UserConfig::default()
        };

        apply_codex_quota_alert_thresholds(&mut config, Some(40), None, None);

        assert_eq!(config.codex_quota_alert_threshold, 40);
        assert_eq!(config.codex_quota_alert_primary_threshold, 40);
        assert_eq!(config.codex_quota_alert_secondary_threshold, 40);
    }

    #[test]
    fn explicit_codex_quota_window_thresholds_take_precedence() {
        let mut config = UserConfig::default();

        apply_codex_quota_alert_thresholds(&mut config, Some(40), Some(15), Some(25));

        assert_eq!(config.codex_quota_alert_threshold, 40);
        assert_eq!(config.codex_quota_alert_primary_threshold, 15);
        assert_eq!(config.codex_quota_alert_secondary_threshold, 25);
    }

    #[test]
    fn automatic_settings_ignore_legacy_opt_out_without_changing_other_preferences() {
        let mut config: UserConfig = serde_json::from_value(serde_json::json!({
            "codex_quota_sync_enabled": false,
            "codex_preserve_verified_external_bridge": false
        })).unwrap();
        let updates = serde_json::json!({"codex_auto_restore_takeover_on_launch": false})
            .as_object().unwrap().clone();
        apply_general_config_updates(&mut config, &updates).unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("codex_quota_sync_enabled").is_none());
        assert!(saved.get("codex_preserve_verified_external_bridge").is_none());
        let loaded: UserConfig = serde_json::from_value(saved).unwrap();
        assert!(!loaded.codex_auto_restore_takeover_on_launch);
        assert!(loaded.codex_launch_on_switch);
        for field in ["codex_quota_sync_enabled", "codex_preserve_verified_external_bridge"] {
            let updates = serde_json::json!({(field): false}).as_object().unwrap().clone();
            assert!(apply_general_config_updates(&mut config, &updates).is_err());
        }
    }


#[test]
fn antigravity_shared_login_requires_ide_2_6_or_newer() {
    for (version, expected) in [
        ("2.5.9", Some(false)),
        ("2.6.0", Some(true)),
        ("2.10.1", Some(true)),
        ("3.0.0", Some(true)),
        ("1.107.0", Some(false)),
        ("unknown", None),
    ] {
        assert_eq!(super::antigravity_ide_version_uses_shared_credentials(version), expected);
    }
}
    #[test]
    fn minimax_code_general_config_patch_round_trips_fields() {
        let mut config = UserConfig::default();
        let updates = serde_json::json!({
            "minimax_code_auto_refresh_minutes": 7,
            "minimax_code_app_path": r"\\?\C:\Program Files\MiniMax Code\MiniMax Code.exe",
            "minimax_code_region": "EN",
            "minimax_code_quota_alert_enabled": true,
            "minimax_code_quota_alert_threshold": 55,
        })
        .as_object()
        .expect("patch should be an object")
        .clone();

        apply_general_config_updates(&mut config, &updates)
            .expect("minimax code patch should succeed");

        assert_eq!(config.minimax_code_auto_refresh_minutes, 7);
        assert_eq!(
            config.minimax_code_app_path,
            r"C:\Program Files\MiniMax Code\MiniMax Code.exe"
        );
        assert_eq!(config.minimax_code_region, "en");
        assert!(config.minimax_code_quota_alert_enabled);
        assert_eq!(config.minimax_code_quota_alert_threshold, 55);
    }

    #[test]
    fn load_user_config_backfills_minimax_code_fields() {
        let _lock = crate::modules::test_support::env_lock()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        let data_dir = std::env::temp_dir().join(format!(
            "cockpit-tools-minimaxcode-config-{}-{}",
            std::process::id(),
            unique
        ));
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).expect("create config test directory");
        std::env::set_var("COCKPIT_TOOLS_TEST_DATA_DIR", &data_dir);

        let config_path = data_dir.join("config.json");
        std::fs::write(
            &config_path,
            r#"{
  "workbuddy_auto_refresh_minutes": 12,
  "quota_alert_enabled": true,
  "quota_alert_threshold": 42
}
"#,
        )
        .expect("write legacy config");

        let loaded = crate::modules::config::load_user_config().expect("load legacy config");
        assert_eq!(loaded.minimax_code_auto_refresh_minutes, 12);
        assert!(loaded.minimax_code_quota_alert_enabled);
        assert_eq!(loaded.minimax_code_quota_alert_threshold, 42);

        std::env::remove_var("COCKPIT_TOOLS_TEST_DATA_DIR");
        std::fs::remove_dir_all(&data_dir).expect("remove temp dir");
    }
