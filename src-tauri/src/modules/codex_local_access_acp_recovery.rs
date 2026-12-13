// One-time import of the former dedicated CLI homes. Never move or erase
// Codex's sessions, workspace history, auth files or user preferences.
const ACP_IMPORT_DONE: &str = ".codex-instances-v1";

fn legacy_acp_source(backup: &WorkbuddyDelegateProfileBackup) -> Option<AcpLaunchPlatform> {
    let source = &backup.profile.workbuddy_account_id;
    let owner = &backup.configuration.provider_account_id;
    [AcpLaunchPlatform::Workbuddy, AcpLaunchPlatform::Antigravity]
        .into_iter()
        .find(|platform| {
            backup
                .profile
                .public_model
                .starts_with(platform.model_prefix())
                && (*owner == format!("{}{source}", platform.source_prefix())
                    || (*platform == AcpLaunchPlatform::Workbuddy
                        && *owner == platform.account_id(source)))
        })
}

fn legacy_acp_models(
    backup: &WorkbuddyDelegateProfileBackup,
    grant: &CodexLocalAccessApiKey,
) -> Vec<AcpPoolModel> {
    if let Some(catalog) = grant
        .acp_desktop_catalog
        .as_ref()
        .filter(|c| !c.models.is_empty())
    {
        return catalog.models.clone();
    }
    let profile = &backup.profile;
    let effort = (!profile.reasoning_effort.is_empty()).then(|| profile.reasoning_effort.clone());
    vec![AcpPoolModel {
        context_window: None,
        id: profile.model_id.clone(),
        name: profile.model_id.clone(),
        reasoning_efforts: effort.clone().into_iter().collect(),
        default_reasoning_effort: effort,
        supports_images: false,
        supports_embedded_context: false,
        tool_capabilities: Default::default(),
    }]
}

fn import_acp_home(
    dir: &Path,
    platform: AcpLaunchPlatform,
    backup: &WorkbuddyDelegateProfileBackup,
    models: &[AcpPoolModel],
    desktop: bool,
) -> Result<(), String> {
    use crate::modules::codex_instance as instances;
    let source = &backup.profile.workbuddy_account_id;
    let binding = instances::provider_gateway_bind_account_id(&platform.account_id(source));
    let previous = instances::load_instance_store()?
        .instances
        .into_iter()
        .find(|item| {
            normalize_profile_dir_key(Path::new(&item.user_data_dir))
                == normalize_profile_dir_key(dir)
        });
    if previous
        .as_ref()
        .is_some_and(|i| i.bind_account_id.is_some() && i.bind_account_id != binding)
    {
        return Ok(());
    }
    let stored =
        crate::modules::codex_config_format::load_codex_config_doc(&dir.join("config.toml"))?;
    let slug = stored
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or(&backup.profile.public_model);
    let model_id = slug
        .strip_prefix(platform.model_prefix())
        .unwrap_or(&backup.profile.model_id);
    let catalog: Option<Value> = fs::read_to_string(dir.join(ACP_DESKTOP_CATALOG))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let selected = catalog
        .as_ref()
        .and_then(|v| v["models"].as_array()?.iter().find(|m| m["slug"] == slug));
    let mut effort = stored
        .get("model_reasoning_effort")
        .and_then(|v| v.as_str())
        .or_else(|| selected.and_then(|m| m["default_reasoning_level"].as_str()))
        .unwrap_or(&backup.profile.reasoning_effort);
    if slug == WORKBUDDY_FLASH_MODEL
        && !catalog
            .as_ref()
            .is_some_and(|v| v[ACP_DESKTOP_EFFORT_FORMAT] == 1)
    {
        effort = workbuddy_flash_display_effort(effort).unwrap_or(effort);
    }
    let settings = AcpLaunchSettings {
        model_id: Some(model_id.into()),
        reasoning_effort: (!effort.is_empty()).then(|| effort.into()),
        ..Default::default()
    };
    let profile_key = acp_profile_key(dir);
    let existing = codex_account::load_account(&platform.account_id(source));
    if !existing
        .as_ref()
        .is_some_and(|a| a.acp_launch_settings.contains_key(&profile_key))
    {
        let mut combined = existing.map(|a| a.acp_models).unwrap_or_default();
        for model in models {
            if let Some(old) = combined.iter_mut().find(|m| m.id == model.id) {
                for effort in &model.reasoning_efforts {
                    if !old.reasoning_efforts.contains(effort) {
                        old.reasoning_efforts.push(effort.clone());
                    }
                }
            } else {
                combined.push(model.clone());
            }
        }
        codex_account::upsert_acp_account(
            platform,
            source,
            combined,
            Some((profile_key, settings)),
        )?;
    }
    if let Some(instance) = previous {
        if instance.bind_account_id.is_none() {
            instances::update_instance(instances::UpdateInstanceParams {
                instance_id: instance.id,
                bind_account_id: Some(binding),
                name: None,
                working_dir: None,
                extra_args: None,
                model_routing: None,
                launch_mode: None,
                app_speed: None,
            })?;
        }
    } else {
        let id = &backup.profile.id;
        let mode = if desktop {
            crate::models::InstanceLaunchMode::App
        } else {
            crate::models::InstanceLaunchMode::Cli
        };
        let suffix = if desktop {
            dir.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("desktop")
        } else {
            "CLI"
        };
        instances::create_instance(instances::CreateInstanceParams {
            name: format!("{} {suffix} · {}", platform.name(), &id[id.len() - 8..]),
            user_data_dir: dir.to_string_lossy().into_owned(),
            working_dir: None,
            extra_args: String::new(),
            bind_account_id: binding,
            model_routing: None,
            copy_source_instance_id: None,
            init_mode: Some("existingDir".into()),
            launch_mode: Some(mode),
            app_speed: None,
        })?;
    }
    Ok(())
}

fn migrate_acp_connections(collection: &CodexLocalAccessCollection) -> Result<bool, String> {
    let root = workbuddy_delegate_profile_root()?;
    if !root.is_dir() || root.join(ACP_IMPORT_DONE).exists() {
        return Ok(false);
    }
    let keys: HashMap<_, _> = collection
        .api_keys
        .iter()
        .map(|k| (k.id.as_str(), k))
        .collect();
    let mut changed = false;
    let mut pending = false;
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if !workbuddy_delegate_profile_id_valid(&id) || entry.path().join(ACP_IMPORT_DONE).exists()
        {
            continue;
        }
        let (dir, backup) = match workbuddy_delegate_read_backup(&root, &id) {
            Ok(data) => data,
            Err(e) => {
                if entry
                    .path()
                    .join(WORKBUDDY_DELEGATE_PROFILE_MARKER)
                    .exists()
                {
                    pending = true;
                    logger::log_warn(&e);
                }
                continue;
            }
        };
        let Some(platform) = legacy_acp_source(&backup) else {
            continue;
        };
        let Some(key) = keys.get(backup.profile.api_key_id.as_str()) else {
            continue;
        };
        if !key.enabled
            || collection
                .workbuddy_delegate_revoked_key_ids
                .contains(&key.id)
            || key.workbuddy_delegate.as_ref() != Some(&backup.configuration)
            || workbuddy_delegate_hash(&key.key) != backup.local_key_sha256
        {
            continue;
        }
        let models = legacy_acp_models(&backup, key);
        let migrate = || -> Result<(), String> {
            for child in fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let child = child.map_err(|e| e.to_string())?;
                let name = child.file_name().to_string_lossy().into_owned();
                if child.file_type().is_ok_and(|t| t.is_dir())
                    && (name == "desktop"
                        || name.strip_prefix("desktop-").is_some_and(|v| {
                            v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())
                        }))
                {
                    import_acp_home(&child.path(), platform, &backup, &models, true)?;
                }
            }
            import_acp_home(&dir, platform, &backup, &models, false)?;
            write_string_atomic(&dir.join(ACP_IMPORT_DONE), "1")
        };
        match migrate() {
            Ok(()) => changed = true,
            Err(e) => {
                pending = true;
                logger::log_warn(&format!("ACP instance import {id}: {e}"));
            }
        }
        std::thread::yield_now();
    }
    if !pending {
        write_string_atomic(&root.join(ACP_IMPORT_DONE), "1")?;
    }
    Ok(changed)
}

fn migrate_acp_pool_references(
    collection: &mut CodexLocalAccessCollection,
    accounts: &[CodexAccount],
) -> bool {
    let old_ids: HashSet<_> = collection.account_ids.iter().cloned().collect();
    let mut changed = false;
    for account in accounts.iter().filter(|a| old_ids.contains(&a.id)) {
        let Some((platform, source)) = codex_account::acp_source(account) else {
            continue;
        };
        let member = format!("{}{source}", platform.source_prefix());
        let mut models = account.acp_models.clone();
        if models.is_empty() {
            models = account
                .api_model_catalog
                .iter()
                .filter_map(|id| {
                    let id = id.strip_prefix(platform.model_prefix()).unwrap_or(id);
                    (id != "workbuddy-default" && antigravity_acp_model_id(id)).then(|| {
                        AcpPoolModel {
                            context_window: None,
                            id: id.into(),
                            name: id.into(),
                            reasoning_efforts: vec![],
                            default_reasoning_effort: None,
                            supports_images: false,
                            supports_embedded_context: false,
                            tool_capabilities: Default::default(),
                        }
                    })
                })
                .collect();
        }
        if models.is_empty() {
            continue;
        }
        let catalog = match platform {
            AcpLaunchPlatform::Workbuddy => &mut collection.workbuddy_account_models,
            AcpLaunchPlatform::Antigravity => &mut collection.antigravity_account_models,
        };
        catalog.entry(member.clone()).or_insert(models);
        let grants: Vec<_> = collection
            .api_keys
            .iter()
            .enumerate()
            .filter(|(_, k)| k.workbuddy_delegate.is_some())
            .map(|(i, k)| (i, k.account_ids.clone()))
            .collect();
        changed |= replace_collection_account_references(collection, &account.id, &member);
        for (i, ids) in grants {
            collection.api_keys[i].account_ids = ids;
        }
    }
    if changed {
        collection.account_pool_revision = collection.account_pool_revision.saturating_add(1);
    }
    changed
}

#[cfg(test)]
mod acp_migration_tests {
    use super::*;
    use crate::modules::codex_instance as instances;

    // Storage and gateway registries are process-global. Run the entire transaction
    // in a private home so parallel tests cannot read or overwrite the fixture.
    #[test]
    fn acp_import_preserves_sessions_and_isolates_profile_gateways() {
        const CHILD: &str = "COCKPIT_ACP_IMPORT_TEST_HOME";
        let Some(home) = std::env::var_os(CHILD) else {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().canonicalize().unwrap();
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let result = cmd
                .arg("--exact")
                .arg(std::thread::current().name().unwrap())
                .arg("--nocapture")
                .env(CHILD, &root)
                .env("HOME", &root)
                .env("USERPROFILE", &root)
                .env("CODEX_HOME", root.join(".codex"))
                .env("COCKPIT_TOOLS_TEST_DATA_DIR", root.join(".cockpit_tools"))
                .env("COCKPIT_TOOLS_DATA_DIR", root.join(".cockpit_tools"))
                .output()
                .unwrap();
            assert!(
                result.status.success()
                    && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            return;
        };
        let home = PathBuf::from(home);
        assert!(account::get_data_dir().unwrap().starts_with(&home));
        assert!(codex_account::get_codex_home().starts_with(&home));
        let root = workbuddy_delegate_profile_root().unwrap();
        assert!(root.starts_with(&home));
        let source = crate::models::Account::new(
            "fixture".into(),
            "test@example.invalid".into(),
            crate::models::TokenData::new(
                "fixture-access".into(),
                "fixture-refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        );
        crate::modules::secure_account_storage::write_account_preserving_switch_time(
            &account::get_accounts_dir().unwrap().join("fixture.json"),
            "antigravity",
            &account::storage_value(&source).unwrap(),
        )
        .unwrap();
        let mut pool = new_empty_local_access_collection().unwrap();
        let mut key = build_local_access_api_key(None);
        key.workbuddy_delegate = Some(CodexLocalAccessWorkbuddyDelegate {
            provider_account_id: "antigravity-oauth:fixture".into(),
            public_model: "antigravity/alpha".into(),
            model_id: "alpha".into(),
            reasoning_effort: "low".into(),
        });
        let id = "wb-native-0123456789abcdef0123456789abcdef";
        let cli = root.join(id);
        let desktop = cli.join("desktop");
        for dir in [&cli, &desktop] {
            fs::create_dir_all(dir.join("sessions")).unwrap();
            fs::write(dir.join("sessions/history"), "existing conversation").unwrap();
            fs::write(
                dir.join("config.toml"),
                "model = \"antigravity/alpha\"\ncli_auth_credentials_store = \"file\"\n",
            )
            .unwrap();
        }
        let marker = serde_json::json!({
            "owner":WORKBUDDY_DELEGATE_PROFILE_OWNER,
            "profile":{"id":id,"apiKeyId":key.id,"workbuddyAccountId":"fixture","profileDir":cli,
                "publicModel":"antigravity/alpha","modelId":"alpha","reasoningEffort":"low"},
            "configuration":key.workbuddy_delegate,"localKeySha256":workbuddy_delegate_hash(&key.key),
            "configSha256":"","authSha256":"","configWasAbsent":true,"authWasAbsent":true,
        });
        fs::write(
            cli.join(WORKBUDDY_DELEGATE_PROFILE_MARKER),
            marker.to_string(),
        )
        .unwrap();
        pool.api_keys.push(key);
        assert!(migrate_acp_connections(&pool).unwrap());
        assert!(!migrate_acp_connections(&pool).unwrap());
        let stored = instances::load_instance_store().unwrap();
        assert_eq!(stored.instances.len(), 2);
        let account_id = AcpLaunchPlatform::Antigravity.account_id("fixture");
        let binding = instances::provider_gateway_bind_account_id(&account_id);
        assert!(stored
            .instances
            .iter()
            .all(|i| i.bind_account_id == binding));
        let saved = codex_account::load_account(&account_id).unwrap();
        assert_eq!(saved.acp_launch_settings.len(), 2);
        assert!(saved.openai_api_key.is_none());

        // A separate, unreadable API Service configuration must not affect these profiles.
        let global = local_access_file_path().unwrap();
        fs::write(&global, b"{").unwrap();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let profile_grant = |dir: &Path, bearer: &str| {
                use native_api::acp_local_history::{profile_grant, PROFILE_HEADER};
                let raw = fs::read_to_string(dir.join("config.toml")).unwrap();
                let doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&raw).unwrap();
                let provider = &doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
                assert_eq!(provider["experimental_bearer_token"].as_str(), Some(bearer));
                let grant = provider["http_headers"][PROFILE_HEADER].as_str().unwrap();
                assert_eq!(profile_grant(dir, bearer, Some(grant)).unwrap(), grant);
                grant.to_string()
            };
            let mut endpoints = Vec::new();
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap();
            for dir in [&cli, &desktop] {
                activate_provider_gateway_for_dir(dir, &account_id)
                    .await
                    .unwrap();
                let state = load_provider_gateway_profile_state(dir, &account_id)
                    .unwrap()
                    .unwrap();
                let grant = profile_grant(dir, &state.api_key);
                let addr = (std::net::Ipv4Addr::LOCALHOST, state.port.unwrap());
                assert!(tokio::net::TcpStream::connect(addr).await.is_err());
                ensure_provider_gateway_for_dir(dir, &account_id)
                    .await
                    .unwrap();
                assert_eq!(profile_grant(dir, &state.api_key), grant);
                let response = client
                    .get(format!("http://127.0.0.1:{}/v1/models", addr.1))
                    .bearer_auth(state.api_key)
                    .send()
                    .await
                    .unwrap()
                    .error_for_status()
                    .unwrap();
                assert!(response.text().await.unwrap().contains("antigravity/alpha"));
                endpoints.push(addr);
            }
            assert_ne!(endpoints[0], endpoints[1]);
            stop_provider_gateways_for_profile(&cli).await;
            assert!(tokio::net::TcpStream::connect(endpoints[0]).await.is_err());
            assert!(tokio::net::TcpStream::connect(endpoints[1]).await.is_ok());
            stop_provider_gateways_for_profile(&desktop).await;
            // Verify isolation before exercising the API service itself. Its
            // own loader is expected to quarantine invalid service JSON.
            assert_eq!(fs::read(&global).unwrap(), b"{");
            fs::remove_file(&global).unwrap();

            // Switch the same home from a dedicated listener to the shared
            // API service, then rotate the key. The previous proof must expire.
            let mut service = new_empty_local_access_collection().unwrap();
            service.enabled = true;
            let mut previous = None;
            for _ in 0..2 {
                service.api_key = generate_local_api_key();
                write_local_access_profile_takeover(&desktop, &service, None, true).await.unwrap();
                let grant = profile_grant(&desktop, &service.api_key);
                assert_ne!(previous.as_ref(), Some(&grant));
                previous = Some(grant);
            }
            let raw = fs::read_to_string(desktop.join("config.toml")).unwrap();
            let restored = restore_config_toml_from_takeover_backup(Some(&raw), None).unwrap();
            assert!(!restored.unwrap_or_default().contains(native_api::acp_local_history::PROFILE_HEADER));
        });
        let detached =
            instances::detach_deleted_acp_accounts(&HashSet::from([account_id])).unwrap();
        assert_eq!(detached.len(), 2);
        assert!(instances::load_instance_store()
            .unwrap()
            .instances
            .iter()
            .all(|i| i.bind_account_id.is_none()));
        assert!(account::load_account("fixture").is_ok());
        let parent = stored
            .instances
            .iter()
            .find(|i| Path::new(&i.user_data_dir) == cli)
            .unwrap();
        instances::delete_instance(&parent.id).unwrap();
        assert_eq!(instances::load_instance_store().unwrap().instances.len(), 1);
        for dir in [&cli, &desktop] {
            assert_eq!(
                fs::read_to_string(dir.join("sessions/history")).unwrap(),
                "existing conversation"
            );
        }
    }
}
