use super::*;
use crate::models::codex::CodexApiProviderMode;
use crate::modules::{codex_account, codex_instance, instance_store};
use serde_json::json;
use std::fs;

// Run the real profile writer and registry in a child so parallel tests cannot
// change the profile paths and this test never touches a user's Codex home.
fn isolated_profile(test_name: &str) -> Option<PathBuf> {
    const CHILD: &str = "COCKPIT_LAUNCH_SWITCH_TEST_DIR";
    let Some(path) = std::env::var_os(CHILD) else {
        let root = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let result = child
            .arg(test_name)
            .env(CHILD, root.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.path())
            .env("COCKPIT_TOOLS_DATA_DIR", root.path())
            .env("CODEX_HOME", root.path().join("default"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return None;
    };
    let root = PathBuf::from(path);
    assert_eq!(modules::account::get_data_dir().unwrap(), root);
    assert_eq!(codex_account::get_codex_home(), root.join("default"));
    Some(root)
}

#[tokio::test]
async fn launch_warns_without_overwriting_pending_project_recovery() {
    use modules::config::CodexAutomaticSessionRepair::{IndexOnly, Off, Quick};
    use InstanceLaunchMode::{App, Cli};

    let Some(root) = isolated_profile("launch_warns_without_overwriting_pending_project_recovery") else {
        return;
    };
    let backup = root.join("backup");
    fs::create_dir(&backup).unwrap();
    let plan = backup.join("project-recovery-plan.json");
    fs::write(&plan, b"unfinished plan").unwrap();
    let marker = serde_json::to_vec(&backup).unwrap();
    for (id, name, mode, repair) in [
        (DEFAULT_INSTANCE_ID, "default", App, Quick),
        ("managed", "managed", App, Off),
        ("cli", "cli", Cli, IndexOnly),
    ] {
        modules::config::patch_user_config(|config| {
            config.codex_automatic_session_repair = repair;
            Ok(())
        })
        .unwrap();
        let home = root.join(name);
        fs::create_dir_all(&home).unwrap();
        let journal = home.join(".cockpit-local-project-recovery.json");
        fs::write(&journal, &marker).unwrap();
        let warning = repair_session_visibility_for_selected_instance(id, name, &home, &mode, false).await;
        let expected = modules::i18n::translate(
            &modules::config::get_user_config().language,
            "codex.sessionManager.repairModal.projectsPending",
            &[],
        );
        assert_eq!(warning, Some(expected), "{name}");
        assert_eq!(fs::read(&journal).unwrap(), marker);
        assert_eq!(fs::read(&plan).unwrap(), b"unfinished plan");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
    }
}

#[tokio::test]
async fn launch_preparation_failure_warns_only_on_the_affected_attempt() {
    let Some(root) = isolated_profile("launch_preparation_failure_warns_only_on_the_affected_attempt") else {
        return;
    };
    modules::config::patch_user_config(|config| {
        config.codex_automatic_session_repair = modules::config::CodexAutomaticSessionRepair::Off;
        Ok(())
    })
    .unwrap();
    let home = root.join("default");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("config.toml"), "cli_auth_credentials_store = 'file'").unwrap();
    let auth = home.join("auth.json");
    fs::write(&auth, b"{").unwrap();
    let prepare = || {
        repair_session_visibility_for_selected_instance(
            DEFAULT_INSTANCE_ID, "default", &home, &InstanceLaunchMode::App, false,
        )
    };
    // Switching must check the committed profile before either return or launch.
    // With session repair off, the launch handoff must not read those files twice.
    for launch in [false, true] {
        for desktop in [false, true] {
            let deferred = profile_switch::prepare_project_state_after_switch(
                DEFAULT_INSTANCE_ID.to_owned(), home.clone(), None, desktop, launch,
            ).await;
            assert_eq!(deferred, desktop, "launch={launch}, desktop={desktop}");
        }
    }
    assert!(repair_session_visibility_for_selected_instance(
        DEFAULT_INSTANCE_ID, "default", &home, &InstanceLaunchMode::App, true,
    ).await.is_none());
    assert!(prepare().await.is_some());
    assert_eq!(fs::read(&auth).unwrap(), b"{");
    fs::write(auth, b"{}").unwrap();
    assert!(prepare().await.is_none());
}

#[tokio::test]
async fn stopped_api_service_cannot_launch_with_restored_login() {
    let Some(root) = isolated_profile("stopped_api_service_cannot_launch_with_restored_login") else {
        return;
    };
    let profile = root.join("default");
    fs::create_dir_all(&profile).unwrap();
    let original = br#"{"OPENAI_API_KEY":"restored-previous-key"}"#;
    fs::write(profile.join("auth.json"), original).unwrap();
    fs::write(root.join("codex_local_access.json"), json!({
        "enabled": false, "apiKey":"disabled-local-key", "port":1455,
        "accountIds":[], "createdAt":1, "updatedAt":1
    }).to_string()).unwrap();
    let service = codex_instance::bind_default_api_service_for_launch().unwrap();
    let target = resolve_codex_instance_start_target(DEFAULT_INSTANCE_ID).unwrap();
    assert_eq!(target.bind_account_id.as_deref(), Some(service));
    assert!(!target.may_skip_credentials(Some("prepareCredentials")));
    assert_eq!(
        modules::codex_local_access::prepare_bound_service_launch(false).await.unwrap_err(),
        modules::codex_local_access::SERVICE_ENABLE_REQUIRED,
    );
    let result = target.write_launch_credentials(service).await;
    assert_eq!(fs::read(profile.join("auth.json")).unwrap(), original);
    assert!(result.is_err(), "disabled API Service reported credentials ready with an unrelated login");
}

#[tokio::test]
async fn switch_binding_tracks_profile_before_process_confirmation() {
    let Some(root) = isolated_profile("switch_binding_tracks_profile_before_process_confirmation") else {
        return;
    };
    let store = serde_json::from_value(json!({
        "defaultSettings": {"bindAccountId":"first", "followLocalAccount":false,
            "modelRouting":{"enabled":true,"version":2}},
        "instances": [{"id":"managed", "name":"managed","userDataDir":root.join("managed"),
            "bindAccountId":"first","extraArgs":"","createdAt":1,
            "modelRouting":{"enabled":true,"version":2}}]
    }))
    .unwrap();
    instance_store::save_instance_store(
        &root.join("codex_instances.json"),
        "codex_instances.json",
        &store,
    )
    .unwrap();
    let account = CodexAccount::new_api_key(
        "second".into(),
        "fixture@example.invalid".into(),
        "fixture-test-key".into(),
        CodexApiProviderMode::OpenaiBuiltin,
        None,
        None,
        None,
        vec![],
    );
    codex_account::save_account(&account).unwrap();

    for id in ["managed", DEFAULT_INSTANCE_ID] {
        let mut target = resolve_codex_instance_start_target(id).unwrap();
        assert!(target.may_skip_credentials(Some("prepareCredentials")));
        let mode = if id == "managed" { "app" } else { "cli" };
        let mut pending: CodexLaunchSwitch = serde_json::from_value(json!({
            "bindAccountId":account.id,"launchMode":mode,"appSpeed":"fast"
        }))
        .unwrap();
        pending.previous = target.bind_account_id.clone();
        pending.disable_routing = true;
        target.bind_account_id = Some(account.id.clone());
        target.pending_switch = Some(pending);
        assert!(!target.may_skip_credentials(Some("prepareCredentials")));
        assert!(!target.may_skip_credentials(Some("all")));
        let dir = &target.user_data_dir;
        fs::create_dir_all(dir).unwrap();
        let _lease = codex_account::try_acquire_profile_mutation_lease(dir, "fixture").unwrap();
        let file = dir.join("auth.json");
        let original = br#"{"OPENAI_API_KEY":"fixture-old-key"}"#;
        fs::write(&file, original).unwrap();
        request_codex_instance_start_cancel(id);
        assert_eq!(
            target
                .write_launch_credentials(&account.id)
                .await
                .unwrap_err(),
            "CODEX_START_CANCELLED"
        );
        clear_codex_instance_start_cancel(id);
        assert_eq!(fs::read(&file).unwrap(), original);
        assert_eq!(
            resolve_codex_instance_start_target(id)
                .unwrap()
                .bind_account_id
                .as_deref(),
            Some("first")
        );
        assert!(target.write_launch_credentials("missing").await.is_err());
        assert!(
            resolve_codex_instance_start_target(id)
                .unwrap()
                .model_routing
                .unwrap()
                .enabled
        );

        if id == DEFAULT_INSTANCE_ID {
            // The auth file succeeds but the separate projection metadata cannot be replaced.
            let metadata = dir.join(".cockpit_codex_auth.json");
            fs::create_dir(&metadata).unwrap();
            let error = target.write_launch_credentials(&account.id).await.unwrap_err();
            assert!(error.contains("写入受管投影失败"), "{error}");
        } else {
            target.write_launch_credentials(&account.id).await.unwrap();
        }
        // Stop here as on late cancellation, unavailable CLI or a Windows PID
        // that has not yet been confirmed. No launch finalizer has run.
        request_codex_instance_start_cancel(id);
        assert!(ensure_codex_instance_start_not_cancelled(id).is_err());
        clear_codex_instance_start_cancel(id);
        let saved = resolve_codex_instance_start_target(id).unwrap();
        assert_eq!(saved.bind_account_id.as_deref(), Some("second"));
        assert!(!saved.model_routing.unwrap().enabled);
        assert_eq!(
            saved.launch_mode == InstanceLaunchMode::Cli,
            id == DEFAULT_INSTANCE_ID
        );
        let auth: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(auth["OPENAI_API_KEY"], "fixture-test-key");
    }
    // A worker writing another instance must never mark this operation as committed.
    let home = root.join("managed");
    let writer = home.clone();
    let (result, changed) = codex_account::observe_switch_auth_write(&root.join("default"), async move {
        codex_account::spawn_profile_write(move || {
            codex_account::write_prepared_account_bundle_to_dir(&writer, &account)
        }).await.unwrap()
    }).await;
    result.unwrap();
    assert!(!changed);
    let stored = codex_instance::load_instance_store().unwrap();
    assert_eq!(stored.instances[0].app_speed, CodexAppSpeed::Fast);
    assert_eq!(stored.default_settings.app_speed, CodexAppSpeed::Fast);
    let mut enabled = stored.default_settings.model_routing.unwrap();
    enabled.enabled = true;
    codex_instance::update_default_settings(None, Some(Some(enabled)), None, None, None, None).unwrap();
    codex_instance::bind_default_api_service_for_launch().unwrap();
    assert!(
        !codex_instance::load_default_settings()
            .unwrap()
            .model_routing
            .unwrap()
            .enabled
    );
}

#[test]
fn first_quick_cli_start_needs_no_existing_default_profile() {
    let Some(root) = isolated_profile("first_quick_cli_start_needs_no_existing_default_profile") else {
        return;
    };
    let create = |name: &str, mode: &str| codex_instance::create_instance(codex_instance::CreateInstanceParams {
        name: name.into(),
        user_data_dir: root.join(name).to_string_lossy().into_owned(),
        working_dir: Some(root.to_string_lossy().into_owned()),
        extra_args: String::new(),
        bind_account_id: None,
        model_routing: None,
        copy_source_instance_id: Some(DEFAULT_INSTANCE_ID.into()),
        init_mode: Some(mode.into()),
        launch_mode: Some(InstanceLaunchMode::Cli),
        app_speed: None,
    });
    assert!(!root.join("default").exists());
    assert!(create("full-copy", "copy").is_err());
    let first = create("first-cli", "cliConfig").unwrap();
    assert_eq!(first.launch_mode, InstanceLaunchMode::Cli);
    assert!(!root.join("first-cli/config.toml").exists());
    let content = "model = \"fixture\"";
    fs::write(root.join("default/config.toml"), content).unwrap();
    create("second-cli", "cliConfig").unwrap();
    assert_eq!(fs::read_to_string(root.join("second-cli/config.toml")).unwrap(), content);
}

#[tokio::test]
async fn reimport_does_not_replace_a_rebound_default_profile() {
    let Some(root) = isolated_profile("reimport_does_not_replace_a_rebound_default_profile") else {
        return;
    };
    let home = root.join("default");
    fs::create_dir_all(&home).unwrap();
    let make_account = |id: &str| CodexAccount::new_api_key(
        id.to_owned(), format!("{id}@example.invalid"), format!("fixture-key-{id}"),
        CodexApiProviderMode::OpenaiBuiltin, None, None, None, vec![],
    );
    let previous = make_account("previous");
    let selected = make_account("selected");
    for account in [&previous, &selected] {
        codex_account::save_account(account).unwrap();
    }
    let mut index = codex_account::load_account_index();
    index.current_account_id = Some(previous.id.clone());
    codex_account::save_account_index(&index).unwrap();
    let bind = |id: &str| {
        codex_instance::update_default_settings(
            Some(Some(id.to_owned())), None, None, None, None, None,
        ).unwrap();
    };
    let batch = std::slice::from_ref(&previous);
    bind(&selected.id);
    codex_account::write_prepared_account_bundle_to_dir(&home, &selected).unwrap();
    let auth = home.join("auth.json");
    let original = fs::read(&auth).unwrap();
    assert!(codex_account::reactivate_if_imported_matches_current(batch).await.is_none());
    assert_eq!(fs::read(&auth).unwrap(), original);
    // Updating just the desired binding does not displace the active profile.
    bind(&previous.id);
    assert!(codex_account::reactivate_if_imported_matches_current(batch).await.is_none());
    assert_eq!(fs::read(&auth).unwrap(), original);
    codex_account::write_prepared_account_bundle_to_dir(&home, &previous).unwrap();
    bind(codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID);
    assert!(codex_account::reactivate_if_imported_matches_current(batch).await.is_none());
    bind(&previous.id);
    {
        let _lease = codex_account::try_acquire_profile_mutation_lease(&home, "other-switch").unwrap();
        assert!(codex_account::reactivate_if_imported_matches_current(batch).await.is_none());
    }
    let refreshed = codex_account::reactivate_if_imported_matches_current(batch).await.unwrap();
    assert_eq!(refreshed.id, previous.id);
}
