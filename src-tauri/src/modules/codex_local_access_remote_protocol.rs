// Public self-service endpoints return only the authenticated key's view.
async fn forward_remote_key_view(
    bridge: &NativeHostBridge,
    caller: &native_contract::Caller,
    request: &NativeManagementRequest,
) -> Option<Result<Value, native_contract::ServiceError>> {
    if bridge.profile_dir.is_none() {
        return None;
    }
    if !matches!(
        request,
        NativeManagementRequest::Connection
            | NativeManagementRequest::Usage { .. }
            | NativeManagementRequest::KeyStats { .. }
            | NativeManagementRequest::KeyRequests { .. }
            | NativeManagementRequest::KeySession { .. }
    ) {
        return None;
    }
    let collection = match bridge.collection().await {
        Ok(c) => c,
        Err(e) => return Some(Err(e)),
    };
    let gateway = collection
        .api_keys
        .iter()
        .find(|k| k.id == caller.id)?
        .provider_gateway
        .as_ref()?;
    let display = crate::modules::codex_remote_service::statusline(&gateway.base_url, &gateway.api_key);
    if let Some(view) = &display {
        // Leave unadvertised APIs on their existing local path.
        if matches!(request, NativeManagementRequest::Usage { .. })
            || (view.key_views_version < 1 && !matches!(request, NativeManagementRequest::Connection))
        {
            return None;
        }
    } else if !crate::modules::codex_remote_service::is_known(&gateway.base_url, &gateway.api_key) {
        return None;
    }
    let result = match request {
        NativeManagementRequest::Connection => crate::modules::codex_remote_service::display_snapshot(
            &gateway.base_url,
            &gateway.api_key,
            display.is_some(),
        )
        .await,
        NativeManagementRequest::Usage { range } => {
            crate::modules::codex_remote_service::usage(&gateway.base_url, &gateway.api_key, range)
                .await
        }
        NativeManagementRequest::KeyStats { query } => {
            crate::modules::codex_remote_service::key_data(
                &gateway.base_url,
                &gateway.api_key,
                "stats",
                query,
            )
            .await
        }
        NativeManagementRequest::KeyRequests { query } => {
            crate::modules::codex_remote_service::key_data(
                &gateway.base_url,
                &gateway.api_key,
                "requests",
                query,
            )
            .await
        }
        NativeManagementRequest::KeySession { query } => {
            crate::modules::codex_remote_service::key_data(
                &gateway.base_url,
                &gateway.api_key,
                "session",
                query,
            )
            .await
        }
        _ => return None,
    };
    Some(result.map_err(|error| {
        logger::log_codex_api_warn(&format!("Remote Key view: {error}"));
        if error.contains("UNAVAILABLE") || error.contains("HTTP_501") {
            native_error(
                501,
                "key_view_unsupported",
                "Remote service does not support this Key view",
            )
        } else {
            native_error(
                503,
                "remote_query_failed",
                "Remote Key query failed; retry later",
            )
        }
    }))
}

async fn native_remote_connection(
    bridge: &NativeHostBridge,
    caller: &native_contract::Caller,
) -> Result<Value, native_contract::ServiceError> {
    let collection = bridge.collection().await?;
    let key = collection
        .api_keys
        .iter()
        .find(|key| key.id == caller.id)
        .ok_or_else(|| native_error(401, "invalid_api_key", "Invalid API key"))?;
    let (catalog,accounts)=native_model_catalog_snapshot(bridge,caller,&collection,Some(key)).await?;
    let mut models: Vec<String> = catalog["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    let image_models: Vec<String> = catalog["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["cockpit_image"] == true)
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    let now = now_ms();
    let catalog_collection = collection.clone();
    let catalog_key = key.key.clone();
    let allowed = models.clone();
    let catalog_accounts = accounts.clone();
    let model_catalog = tokio::task::spawn_blocking(move || {
        remote_client_model_catalog(
            &catalog_collection,
            &catalog_key,
            &allowed,
            &catalog_accounts,
        )
    })
    .await
    .map_err(|_| native_error(503, "catalog_unavailable", "Model catalog unavailable"))?
    .map_err(|error| {
        logger::log_codex_api_warn(&format!("Remote catalog: {error}"));
        native_error(503, "catalog_unavailable", "Model catalog unavailable")
    })?;
    let catalog_revision = {
        use sha2::Digest;
        format!(
            "{:x}",
            sha2::Sha256::digest(model_catalog.to_string().as_bytes())
        )
    };
    let priorities: HashMap<&str, i64> = model_catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some((
                entry["slug"].as_str()?,
                entry["priority"].as_i64().unwrap_or(i64::MAX),
            ))
        })
        .collect();
    models.sort_by_key(|id| priorities.get(id.as_str()).copied().unwrap_or(i64::MAX));
    let state = if !collection.enabled {
        "service_disabled"
    } else if !key.enabled {
        "disabled"
    } else if key.token_limit.is_some_and(|limit| key.token_used >= limit) {
        "token_limit_reached"
    } else if check_key_budget(key, now, false).is_err() {
        "budget_limit_reached"
    } else {
        "active"
    };
    // Creation time is stable across key rotation and reveals no credentials.
    Ok(json!({
        "product":"cockpit-tools","protocolVersion":1,
        "serviceId":crate::modules::codex_remote_service::local_service_id(collection.created_at),"serviceName":"Cockpit Tools",
        "keyLabel":key.label,"status":state,"models":models,
        "modelCatalog":model_catalog,"catalogRevision":catalog_revision,"keyViewsVersion":1,
        "capabilities":{"responses":true,"images":!image_models.is_empty(),"imageEdits":!image_models.is_empty(),
            "hostedImages":collection.image_generation_mode == CodexLocalAccessImageGenerationMode::Enabled && !image_models.is_empty(),
            "usage":true,"websockets":collection.responses_websockets_enabled},
        "imageModels":image_models,
        "tokenLimit":key.token_limit,"tokenUsed":key.token_used,
        "budget":key_budget_snapshot(key, now),"updatedAt":now,
    }))
}

async fn native_remote_usage(
    caller: &native_contract::Caller,
    range: &str,
) -> Result<Value, native_contract::ServiceError> {
    let mut runtime = gateway_runtime().lock().await;
    ensure_stats_windows_current(&mut runtime.stats, now_ms());
    Ok(remote_usage_from_stats(&runtime.stats, &caller.id, range))
}

fn remote_usage_from_stats(stats: &CodexLocalAccessStats, key_id: &str, range: &str) -> Value {
    let rows = match range {
        "day" => &stats.daily.api_keys,
        "month" => &stats.monthly.api_keys,
        "all" => &stats.api_keys,
        _ => &stats.weekly.api_keys,
    };
    let usage = rows
        .iter()
        .find(|row| row.api_key_id == key_id)
        .map(|row| row.usage.clone())
        .unwrap_or_default();
    json!({"product":"cockpit-tools","protocolVersion":1,"range":range,"usage":usage,"updatedAt":stats.updated_at})
}
