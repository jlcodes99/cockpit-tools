// Passive reconciliation must never reacquire a profile the user has edited away.
const TAKEOVER_OWNERSHIP_FILE: &str = ".cockpit_api_takeover.json";

// Only called by the explicit OAuth binding command. Background maintenance
// must never use a full account projection or refresh user credentials.
async fn refresh_owned_takeovers_after_explicit_oauth_binding(
    profiles: Vec<PathBuf>,
    previous: &CodexLocalAccessCollection,
    next: &CodexLocalAccessCollection,
) -> Result<(), String> {
    if !next.enabled {
        return Ok(());
    }
    for profile in profiles {
        let check_profile = profile.clone();
        let previous = previous.clone();
        let owned = tokio::task::spawn_blocking(move || {
            profile_still_owned_for_collection(&check_profile, &previous)
        })
        .await
        .map_err(|error| error.to_string())??;
        if owned {
            write_local_access_profile_takeover(&profile, next, None, true).await?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct TakeoverOwnership {
    connection_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    managed_realtime_ws_base_url: Option<String>,
}

fn recorded_takeover_realtime_base(profile_dir: &Path) -> Option<String> {
    let path = profile_dir.join(TAKEOVER_OWNERSHIP_FILE);
    let content = read_optional_profile_file(&path).ok()??;
    let record: TakeoverOwnership = serde_json::from_str(&content).ok()?;
    record.managed_realtime_ws_base_url
}

// A different loopback address may be a user's own voice server. Only a value
// recorded while it was managed may follow a provider that has already moved.
fn profile_has_managed_realtime_sideband(
    profile_dir: &Path,
    doc: &Document,
) -> Result<bool, String> {
    if doc.get("model_provider").and_then(|item| item.as_str())
        != Some(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)
        || doc
            .get("experimental_realtime_webrtc_call_base_url")
            .is_some()
    {
        return Ok(false);
    }
    if has_managed_realtime_sideband_override(doc) {
        return Ok(true);
    }
    let Some(content) = read_optional_profile_file(&profile_dir.join(TAKEOVER_OWNERSHIP_FILE))?
    else {
        return Ok(false);
    };
    let Some(record) = serde_json::from_str::<TakeoverOwnership>(&content).ok() else {
        return Ok(false);
    };
    if takeover_connection_hash(doc).as_deref() != Some(record.connection_hash.as_str()) {
        return Ok(false);
    }
    Ok(record
        .managed_realtime_ws_base_url
        .as_deref()
        .is_some_and(|managed| {
            is_loopback_realtime_sideband_url(managed)
                && doc
                    .get("experimental_realtime_ws_base_url")
                    .and_then(|item| item.as_str())
                    .is_some_and(|current| {
                        current.trim_end_matches('/') == managed.trim_end_matches('/')
                    })
        }))
}

fn takeover_connection_hash(doc: &Document) -> Option<String> {
    use sha2::Digest;
    if doc.get("model_provider")?.as_str()? != CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID {
        return None;
    }
    let provider = doc
        .get("model_providers")?
        .as_table()?
        .get(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID)?
        .as_table()?;
    let fields = [
        "base_url",
        "experimental_bearer_token",
        "wire_api",
        "requires_openai_auth",
    ]
    .map(|key| {
        provider.get(key).map(|item| {
            item.as_str()
                .map(|text| json!(text))
                .or_else(|| item.as_bool().map(|flag| json!(flag)))
                .unwrap_or(Value::Null)
        })
    });
    let catalog = doc.get("model_catalog_json").and_then(|item| item.as_str());
    let encoded = serde_json::to_vec(&(fields, catalog)).ok()?;
    Some(format!("{:x}", Sha256::digest(encoded)))
}

fn remember_takeover_ownership(profile_dir: &Path) -> Result<(), String> {
    let doc = crate::modules::codex_config_format::load_codex_config_doc(&profile_config_path(
        profile_dir,
    ))?;
    let connection_hash = takeover_connection_hash(&doc)
        .ok_or_else(|| "Cannot record API service profile ownership".to_string())?;
    let managed_realtime_ws_base_url = profile_has_managed_realtime_sideband(profile_dir, &doc)?
        .then(|| {
            doc.get("experimental_realtime_ws_base_url")
                .and_then(|item| item.as_str())
                .map(str::to_owned)
        })
        .flatten();
    let content = serde_json::to_string(&TakeoverOwnership {
        connection_hash,
        managed_realtime_ws_base_url,
    })
    .map_err(|error| error.to_string())?;
    write_string_atomic_if_changed(&profile_dir.join(TAKEOVER_OWNERSHIP_FILE), &content)?;
    Ok(())
}

/// None means a legacy profile, false means a user edit or invalid marker.
fn recorded_takeover_ownership_matches(
    profile_dir: &Path,
    doc: &Document,
) -> Result<Option<bool>, String> {
    let Some(content) = read_optional_profile_file(&profile_dir.join(TAKEOVER_OWNERSHIP_FILE))?
    else {
        return Ok(None);
    };
    Ok(Some(
        serde_json::from_str::<TakeoverOwnership>(&content)
            .ok()
            .is_some_and(|record| {
                takeover_connection_hash(doc).as_deref() == Some(record.connection_hash.as_str())
            }),
    ))
}

fn profile_still_owned_for_collection(
    profile_dir: &Path,
    collection: &CodexLocalAccessCollection,
) -> Result<bool, String> {
    let doc = crate::modules::codex_config_format::load_codex_config_doc(&profile_config_path(
        profile_dir,
    ))?;
    Ok(
        match recorded_takeover_ownership_matches(profile_dir, &doc)? {
            Some(owned) => owned,
            None => inspect_local_access_profile_attachment(profile_dir, Some(collection)).attached,
        },
    )
}

fn sync_owned_oauth_profile_websockets(
    profile_dir: &Path,
    collection: &CodexLocalAccessCollection,
) -> Result<(), String> {
    if !collection.enabled {
        return Ok(());
    }
    let config_path = profile_config_path(profile_dir);
    if read_optional_profile_file(&profile_dir.join(TAKEOVER_OWNERSHIP_FILE))?.is_none() {
        return Ok(());
    }
    let _lease = codex_account::try_acquire_profile_mutation_lease(
        profile_dir,
        "api-profile-websocket-sync",
    )?;
    let Some(config) = read_optional_profile_file(&config_path)? else {
        return Ok(());
    };
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&config)?;
    if recorded_takeover_ownership_matches(profile_dir, &doc)? != Some(true) {
        return Ok(());
    }
    let provider = &doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
    if !profile_base_url_matches(
        provider.get("base_url").and_then(|item| item.as_str()),
        &build_collection_base_url(collection),
    ) || provider
        .get("experimental_bearer_token")
        .and_then(|item| item.as_str())
        .map(str::trim)
        != Some(collection.api_key.trim())
        || !read_optional_profile_file(&profile_auth_path(profile_dir))?
            .as_deref()
            .is_some_and(is_codex_oauth_auth_text)
    {
        return Ok(());
    }

    let supports_websockets = profile_api_key_supports_websockets(collection, &collection.api_key);
    let catalog_path = doc
        .get("model_catalog_json")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|name| is_cockpit_managed_model_catalog_name(name))
        .map(|name| profile_dir.join(name));
    let catalog_update = if let Some(path) = catalog_path {
        updated_profile_websocket_catalog(&path, supports_websockets)?
            .map(|content| (path, content))
    } else {
        None
    };
    let provider = doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID]
        .as_table_mut()
        .ok_or("Invalid API service provider table")?;
    let ws_changed = provider
        .get("supports_websockets")
        .and_then(|item| item.as_bool())
        != Some(supports_websockets);
    let retry_changed = reconcile_local_access_client_retry_policy(provider, supports_websockets);
    let config_changed = ws_changed || retry_changed;
    if !config_changed && catalog_update.is_none() {
        return Ok(());
    }

    invalidate_codex_model_cache(profile_dir)?;
    if config_changed {
        if ws_changed {
            provider["supports_websockets"] = value(supports_websockets);
        }
        let updated = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
        crate::modules::codex_config_format::write_codex_config_toml_atomic(
            &config_path,
            &updated,
        )?;
    }
    if let Some((path, content)) = catalog_update {
        let refresh_meta =
            !crate::modules::codex_managed_model_catalog_version::managed_catalog_needs_rebuild(
                &path,
            );
        if let Err(error) = write_string_atomic(&path, &content) {
            if config_changed {
                crate::modules::codex_config_format::write_codex_config_toml_atomic(
                    &config_path,
                    &config,
                )
                .map_err(|rollback| {
                    format!("更新 Codex 模型目录失败: {error}；恢复配置失败: {rollback}")
                })?;
            }
            return Err(error);
        }
        if refresh_meta {
            if let Err(error) =
                crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(
                    &path,
                )
            {
                logger::log_codex_api_warn(&format!("更新 Codex 模型目录版本戳失败: {error}"));
            }
        }
    }
    Ok(())
}

fn updated_profile_websocket_catalog(
    path: &Path,
    supports_websockets: bool,
) -> Result<Option<String>, String> {
    let Some(content) = read_optional_profile_file(path)? else {
        return Ok(None);
    };
    let mut catalog: Value = serde_json::from_str(&content)
        .map_err(|error| format!("解析 Codex 模型目录失败: {error}"))?;
    let models = catalog
        .get_mut("models")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "Codex 模型目录缺少 models 列表".to_string())?;
    let mut changed = false;
    for model in models {
        let supports_websockets = catalog_model_websockets(model, supports_websockets);
        let model = model
            .as_object_mut()
            .ok_or_else(|| "Codex 模型目录包含无效模型".to_string())?;
        if model.get("prefer_websockets").and_then(Value::as_bool) != Some(supports_websockets) {
            model.insert("prefer_websockets".to_owned(), json!(supports_websockets));
            changed = true;
        }
    }
    changed
        .then(|| serde_json::to_string_pretty(&catalog).map_err(|error| error.to_string()))
        .transpose()
}

fn maintain_local_access_profile(
    profile_dir: &Path,
    collection: &CodexLocalAccessCollection,
) -> Result<(), String> {
    if !collection.enabled || !profile_config_path(profile_dir).exists() {
        return Ok(());
    }
    let _lease = match codex_account::try_acquire_profile_mutation_lease(
        profile_dir,
        "api-profile-maintenance",
    ) {
        Ok(lease) => lease,
        Err(error) => {
            logger::log_codex_api_warn(&format!("Skipping busy API profile maintenance: {error}"));
            return Ok(());
        }
    };
    let config_path = profile_config_path(profile_dir);
    let mut doc = crate::modules::codex_config_format::load_codex_config_doc(&config_path)?;
    let owned = match recorded_takeover_ownership_matches(profile_dir, &doc)? {
        Some(owned) => owned,
        None => {
            inspect_local_access_profile_attachment(profile_dir, Some(collection)).attached
                && doc
                    .get("model_catalog_json")
                    .and_then(|item| item.as_str())
                    .is_some_and(|reference| {
                        codex_account::catalog_ref_targets_cockpit_managed_file(reference, profile_dir)
                    })
        }
    };
    if !owned {
        return Ok(());
    }
    let managed_realtime_sideband = profile_has_managed_realtime_sideband(profile_dir, &doc)?;
    let provider = doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID]
        .as_table_mut()
        .ok_or("Invalid API service provider table")?;
    let old_key = provider
        .get("experimental_bearer_token")
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .to_string();
    let old_base = provider
        .get("base_url")
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .to_string();
    let next_base = build_collection_base_url(collection);
    let supports_websockets = profile_api_key_supports_websockets(collection, &collection.api_key);
    reconcile_local_access_client_retry_policy(provider, supports_websockets);
    let accounts = profile_model_accounts(collection);
    reconcile_profile_remote_compaction(
        provider,
        profile_supports_remote_compaction(collection, &collection.api_key, Some(&accounts)),
    );
    // Preserve the existing migration for the historically mislabelled provider.
    if provider.get("name").and_then(|item| item.as_str()) == Some("OpenAI") {
        provider["name"] = value(CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_NAME);
    }
    if old_base != next_base {
        provider["base_url"] = value(next_base.clone());
    }
    if old_key != collection.api_key {
        provider["experimental_bearer_token"] = value(collection.api_key.clone());
    }
    if provider
        .get("supports_websockets")
        .and_then(|item| item.as_bool())
        != Some(supports_websockets)
    {
        provider["supports_websockets"] = value(supports_websockets);
    }
    if doc
        .get("experimental_realtime_webrtc_call_base_url")
        .is_none()
        && ((managed_realtime_sideband
            && doc
                .get("experimental_realtime_ws_base_url")
                .and_then(|item| item.as_str())
                .is_some_and(|current| {
                    current.trim_end_matches('/') != next_base.trim_end_matches('/')
                }))
            || (doc.get("experimental_realtime_ws_base_url").is_none()
                && profile_api_key_uses_oauth_realtime(collection, &collection.api_key)))
    {
        doc["experimental_realtime_ws_base_url"] = value(next_base);
    }
    let config = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    let original_config =
        std::fs::read_to_string(&config_path).map_err(|error| error.to_string())?;
    let auth_path = profile_auth_path(profile_dir);
    let original_auth = read_optional_profile_file(&auth_path)?;
    let updated_auth = original_auth
        .as_deref()
        .filter(|text| is_exact_codex_local_access_auth_text(text, &old_key))
        .filter(|_| old_key != collection.api_key)
        .map(|text| {
            let mut auth: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
            auth["OPENAI_API_KEY"] = json!(collection.api_key);
            serde_json::to_string_pretty(&auth).map_err(|error| error.to_string())
        })
        .transpose()?;
    persist_takeover_connection(
        profile_dir,
        &original_config,
        original_auth.as_deref(),
        &config,
        updated_auth.as_deref(),
        || remember_takeover_ownership(profile_dir),
    )?;
    write_maintained_profile_catalog(profile_dir, collection, supports_websockets, &accounts)?;
    remember_takeover_ownership(profile_dir)
}

// ACP uses HTTP even on an API service that also offers WebSockets.
fn catalog_model_websockets(model: &Value, enabled: bool) -> bool {
    enabled && !(model["tool_mode"] == "direct" && model["base_instructions"] == ACP_CODEX_INSTRUCTIONS)
}

fn write_maintained_profile_catalog(
    profile_dir: &Path,
    collection: &CodexLocalAccessCollection,
    supports_websockets: bool,
    accounts: &[CodexAccount],
) -> Result<(), String> {
    let definitions = local_access_profile_model_definitions_with_accounts(
        profile_dir, collection, &collection.api_key, true, accounts, false,
    )?;
    let mut catalog = build_local_access_profile_catalog(&definitions);
    // The generic model template advertises medium even for ACP models which
    // only accept low/high/max. Use the same scoped models as the live gateway.
    if collection.gateway_mode == CodexLocalAccessGatewayMode::Native {
        let key = collection.api_keys.iter().find(|key| key.enabled && key.key == collection.api_key);
        for account in accounts {
            crate::modules::codex_provider_tool_search::warm(account);
        }
        native_apply_profile_catalog_capabilities(&mut catalog, collection, key, accounts);
        if codex_account::has_saved_experimental_model_definitions(profile_dir) {
            let selected = codex_account::read_enabled_profile_model_definitions(profile_dir)?;
            if !selected.is_empty() {
                retain_custom_profile_acp_models(&mut catalog, key, &selected);
                codex_account::apply_saved_model_order_to_catalog(&mut catalog, &selected);
            }
        }
    }
    write_local_access_profile_client_models(profile_dir, supports_websockets, catalog)
}

// Save connection + marker together from the caller's perspective. On an I/O
// failure restore the exact previous credentials; never adopt a partial write.
fn persist_takeover_connection(
    profile_dir: &Path,
    original_config: &str,
    original_auth: Option<&str>,
    config: &str,
    updated_auth: Option<&str>,
    save_marker: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let config_path = profile_config_path(profile_dir);
    let auth_path = profile_auth_path(profile_dir);
    let ownership_path = profile_dir.join(TAKEOVER_OWNERSHIP_FILE);
    let original_ownership = read_optional_profile_file(&ownership_path)?;
    let result = (|| {
        if config != original_config {
            crate::modules::codex_config_format::write_codex_config_toml_atomic(
                &config_path,
                config,
            )?;
        }
        if let Some(auth) = updated_auth {
            write_string_atomic(&auth_path, auth)?;
        }
        save_marker()
    })();
    if let Err(error) = result {
        let config_rollback = write_optional_profile_file(&config_path, Some(original_config));
        let auth_rollback = write_optional_profile_file(&auth_path, original_auth);
        let ownership_rollback =
            write_optional_profile_file(&ownership_path, original_ownership.as_deref());
        return Err(format!("API profile maintenance failed: {error}; config rollback={config_rollback:?}; auth rollback={auth_rollback:?}; ownership rollback={ownership_rollback:?}"));
    }
    Ok(())
}

// A port edit changes only the endpoint of managed profiles. Do not rebuild
// catalogs, refresh OAuth, rotate keys or adopt a user-edited connection.
fn sync_owned_profile_port(
    profile: &Path,
    previous_port: u16,
    current: &CodexLocalAccessCollection,
) -> Result<(), String> {
    let path = profile_config_path(profile);
    let _lease = codex_account::try_acquire_profile_mutation_lease(profile, "api-port-sync")?;
    let Some(original) = read_optional_profile_file(&path)? else { return Ok(()) };
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&original)?;
    let owned = match recorded_takeover_ownership_matches(profile, &doc)? {
        Some(owned) => owned,
        None => {
            let mut previous = current.clone();
            previous.port = previous_port;
            inspect_local_access_profile_attachment(profile, Some(&previous)).attached
                && doc.get("model_catalog_json").and_then(|item| item.as_str())
                    .is_some_and(|name| codex_account::catalog_ref_targets_cockpit_managed_file(name, profile))
        }
    };
    if !owned { return Ok(()) }
    let realtime = profile_has_managed_realtime_sideband(profile, &doc)?;
    let base = build_collection_base_url(current);
    let provider = &mut doc["model_providers"][CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID];
    if provider.get("experimental_bearer_token").and_then(|item| item.as_str())
        .map(str::trim) != Some(current.api_key.trim())
        || provider.get("base_url").and_then(|item| item.as_str()) == Some(base.as_str())
    {
        return Ok(());
    }
    provider["base_url"] = value(base.clone());
    if realtime { doc["experimental_realtime_ws_base_url"] = value(base); }
    let config = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    let auth = read_optional_profile_file(&profile_auth_path(profile))?;
    persist_takeover_connection(profile, &original, auth.as_deref(), &config, None, || {
        remember_takeover_ownership(profile)
    })
}

fn schedule_owned_port_sync(previous_port: u16) {
    static SYNC: TokioMutex<()> = TokioMutex::const_new(());
    tauri::async_runtime::spawn(async move {
        let _guard = SYNC.lock().await;
        let current = {
            let runtime = gateway_runtime().lock().await;
            runtime.collection.clone().filter(|c| c.enabled && runtime.actual_port == Some(c.port))
        };
        let Some(current) = current else { return };
        let result = tokio::task::spawn_blocking(move || {
            for profile in collect_local_access_profile_takeover_dirs() {
                if let Err(error) = sync_owned_profile_port(&profile, previous_port, &current) {
                    logger::log_codex_api_warn(&format!("[NativeAPI] Port changed; profile sync deferred: {error}"));
                }
            }
        }).await;
        if let Err(error) = result {
            logger::log_codex_api_warn(&format!("[NativeAPI] Port sync worker failed: {error}"));
        }
        emit_local_access_state_updated();
    });
}

#[cfg(test)]
#[test]
fn service_availability_sync_only_owned_port_without_replacing_user_edits() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path();
    let path = profile_config_path(profile);
    let current: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 2456, "apiKey": "fixture", "accountIds": [],
        "createdAt": 1, "updatedAt": 1,
    })).unwrap();
    let provider = CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_ID;
    let old = format!("model_provider = '{provider}'\n[model_providers.{provider}]\nbase_url = 'http://127.0.0.1:1455/v1'\nexperimental_bearer_token = 'fixture'\n");
    fs::write(&path, &old).unwrap();
    remember_takeover_ownership(profile).unwrap();
    sync_owned_profile_port(profile, 1455, &current).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains(&build_collection_base_url(&current)));
    let manual = old.replace("1455", "3555");
    fs::write(&path, &manual).unwrap();
    sync_owned_profile_port(profile, 2456, &current).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), manual);
}

#[cfg(test)]
#[test]
fn maintained_api_catalog_keeps_selected_acp_efforts_and_order_after_restart() {
    use crate::modules::codex_native_api::workbuddy_cli::{Binding, TEST_PROFILES};
    TEST_PROFILES.sync_scope(vec![Binding::fixture("workbuddy-oauth:wb")], check_maintained_cli_catalog);
}

#[cfg(test)]
fn check_maintained_cli_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path();
    let mut pool = new_empty_local_access_collection().unwrap();
    pool.gateway_mode = CodexLocalAccessGatewayMode::Native;
    let wb = "workbuddy-oauth:wb".to_owned();
    let ag = "antigravity-oauth:ag".to_owned();
    pool.account_ids = vec![wb.clone(), ag.clone()];
    let mut models = acp_instance_tests::fixture(AcpLaunchPlatform::Workbuddy).acp_models;
    models[0].id = "glm-5.4".into();
    models[0].reasoning_efforts = vec!["low".into(), "high".into(), "max".into()];
    models[0].default_reasoning_effort = Some("max".into());
    pool.workbuddy_account_models.insert(wb, models);
    pool.antigravity_account_models.insert(
        ag,
        acp_instance_tests::fixture(AcpLaunchPlatform::Antigravity).acp_models,
    );
    let ids = ["workbuddy/glm-5.4", "antigravity/beta"];
    let selected = ids.iter().map(|id| crate::models::codex::CodexExperimentalModelDefinition {
        model_id: id.to_string(), display_name: id.to_string(),
        reasoning_efforts: None, default_reasoning_effort: None, ultra_reasoning_effort: None,
        context_window: None, auto_compact_token_limit: None,
    }).collect();
    codex_account::save_model_catalog_for_base_dir_preserving_context(profile, true, selected, None).unwrap();
    assert!(!profile_model_catalog_matches(profile, None, &pool, true));
    write_maintained_profile_catalog(profile, &pool, true, &profile_model_accounts(&pool)).unwrap();
    let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    let first = std::fs::read(&path).unwrap();
    let catalog: Value = serde_json::from_slice(&first).unwrap();
    let acp: Vec<_> = catalog["models"].as_array().unwrap().iter()
        .filter(|m| is_acp_pool_model(m["slug"].as_str().unwrap(), None)).collect();
    assert_eq!(acp.iter().map(|m| m["slug"].as_str().unwrap()).collect::<Vec<_>>(), ids);
    assert_eq!(acp[0]["default_reasoning_level"], "max");
    assert_eq!(acp[1]["default_reasoning_level"], "low");
    for model in acp {
        assert_eq!(model["base_instructions"], ACP_CODEX_INSTRUCTIONS);
        assert_eq!(model["prefer_websockets"], false);
        assert!(model["supported_reasoning_levels"].as_array().unwrap().iter()
            .all(|level| level["effort"] != "medium"));
    }
    assert!(profile_model_catalog_matches(profile, None, &pool, true));
    assert!(updated_profile_websocket_catalog(&path, true).unwrap().is_none());
    write_maintained_profile_catalog(profile, &pool, true, &profile_model_accounts(&pool)).unwrap();
    assert!(std::fs::read(&path).unwrap() == first);
}

#[test]
fn workbuddy_default_effort_round_trips_only_for_supported_profile_levels() {
    use crate::models::codex::CodexExperimentalModelDefinition;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path();
    let slug = "workbuddy/kimi-k3.2-flash";
    let mut model = CodexExperimentalModelDefinition {
        model_id: slug.into(),
        display_name: "Kimi K3.2 Flash".into(),
        reasoning_efforts: None,
        default_reasoning_effort: None,
        ultra_reasoning_effort: None,
        context_window: Some(1_000_000),
        auto_compact_token_limit: Some(900_000),
    };
    let save = |item| {
        codex_account::save_model_catalog_for_base_dir_preserving_context(
            profile, true, vec![item], Some(slug.into()),
        )
    };
    save(model.clone()).unwrap();
    let path = profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE);
    let read = || serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap();
    let mut catalog = read();
    let entry = catalog["models"].as_array_mut().unwrap().iter_mut()
        .find(|entry| entry["slug"] == slug).unwrap();
    entry["supported_reasoning_levels"] = json!([
        {"effort":"low"},{"effort":"medium"},{"effort":"high"},{"effort":"xhigh"},{"effort":"max"}
    ]);
    entry["default_reasoning_level"] = json!("max");
    std::fs::write(&path, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let supported = codex_account::model_reasoning_efforts_for_profile(profile, &[model.clone()]);
    assert!(supported[slug].iter().any(|v| v == "max"));
    model.default_reasoning_effort = Some("max".into());
    for _ in 0..2 {
        save(model.clone()).unwrap();
        let saved = codex_account::read_quick_config_from_config_toml(profile).unwrap();
        let reopened = saved.experimental_model_catalog_models.iter()
            .find(|m| m.model_id == slug).unwrap();
        assert_eq!(reopened.default_reasoning_effort.as_deref(), Some("max"));
        assert!(reopened.reasoning_efforts.is_none());
        let catalog = read();
        let entry = catalog["models"].as_array().unwrap().iter()
            .find(|m| m["slug"] == slug).unwrap();
        assert_eq!(entry["default_reasoning_level"], "max");
        assert_eq!(entry["supported_reasoning_levels"].as_array().unwrap().len(), 5);
    }
    let good = read();
    model.reasoning_efforts = Some(vec!["low".into(), "high".into()]);
    assert!(save(model.clone()).is_err());
    model.reasoning_efforts = None;
    model.model_id = "workbuddy/other".into();
    assert!(save(model).is_err());
    assert_eq!(read(), good);
}
