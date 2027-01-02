// Codex Local Access：Gateway process lifecycle, runtime snapshots and usage accounting。
// 通过 include! 保持原 modules::codex_local_access 作用域和私有调用关系。
async fn ensure_gateway_matches_runtime_once_locked() -> Result<(), String> {
    let collection = {
        let mut runtime = gateway_runtime().lock().await;
        let _ = refresh_gateway_process_status(&mut runtime);
        runtime.collection.clone()
    };
    let Some(collection) = collection else {
        stop_gateway_locked_for_reason("collection_removed").await;
        return Ok(());
    };
    if !local_access_gateway_should_run(&collection) {
        stop_gateway_locked_for_reason("service_disabled_or_empty_pool").await;
        return Ok(());
    }
    ensure_native_gateway_locked(&collection).await
}

async fn cleanup_managed_sidecar_port_processes(
    port: u16,
    config_path: PathBuf,
) -> Result<Result<usize, String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        process::kill_managed_sidecar_port_processes(
            port,
            CODEX_LOCAL_ACCESS_SIDECAR_BIN_NAME,
            &config_path,
            std::process::id(),
        )
    })
    .await
    .map_err(|error| {
        format!(
            "listen tcp 127.0.0.1:{}: bind: 检查旧 API 服务 sidecar 任务失败: {}",
            port, error
        )
    })
}

fn gateway_sidecar_monitor_matches(
    running: bool,
    active_pid: Option<u32>,
    active_generation: Option<u64>,
    expected_pid: u32,
    expected_generation: u64,
    current_generation: u64,
    stop_requests: usize,
) -> bool {
    running
        && stop_requests == 0
        && current_generation == expected_generation
        && active_generation == Some(expected_generation)
        && active_pid == Some(expected_pid)
}

async fn monitor_gateway_sidecar_process(expected_pid: u32, expected_generation: u64) {
    loop {
        let process_exit = {
            let mut runtime = gateway_runtime().lock().await;
            let active_pid = runtime.sidecar_child.as_ref().and_then(Child::id);
            if !gateway_sidecar_monitor_matches(
                runtime.running,
                active_pid,
                runtime.sidecar_generation,
                expected_pid,
                expected_generation,
                current_gateway_lifecycle_generation(),
                GATEWAY_STOP_REQUESTS.load(Ordering::SeqCst),
            ) {
                return;
            }
            let process_exit = refresh_gateway_process_status(&mut runtime);
            if process_exit.is_some() {
                // The output-drain task may already be complete. Dropping its
                // handle is non-blocking and lets the recovery path start now.
                runtime.task.take();
                runtime.sidecar_monitor_task.take();
            }
            process_exit
        };

        if let Some(process_exit) = process_exit {
            emit_local_access_state_updated();
            schedule_sidecar_crash_recovery(process_exit);
            return;
        }
        tokio::time::sleep(SIDECAR_PROCESS_MONITOR_INTERVAL).await;
    }
}

async fn stop_gateway_sidecar_child(child: &mut Child) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(pid) = child.id() {
        // The Go sidecar handles SIGTERM and closes listeners before exiting.
        let signal_result = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if signal_result == 0 {
            match timeout(GATEWAY_SHUTDOWN_TIMEOUT, child.wait()).await {
                Ok(Ok(_)) => return Ok(()),
                Ok(Err(error)) => {
                    logger::log_codex_api_warn(&format!(
                        "[CodexLocalAccess] 等待 API 服务 sidecar 优雅退出失败，将强制停止: {}",
                        error
                    ));
                }
                Err(_) => logger::log_codex_api_warn(
                    "[CodexLocalAccess] API 服务 sidecar 优雅退出超时，将强制停止",
                ),
            }
        } else {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ESRCH) {
                let _ = child.wait().await;
                return Ok(());
            }
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess] 发送 SIGTERM 失败，将强制停止 API 服务 sidecar: {}",
                error
            ));
        }
    }

    match timeout(GATEWAY_SHUTDOWN_TIMEOUT, child.kill()).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => {
            let _ = child.start_kill();
            Err("强制停止超时".to_string())
        }
    }
}

async fn stop_gateway() -> Option<GatewayBindEndpoint> {
    let _stop_request_guard = GatewayStopRequestGuard::begin();
    advance_gateway_lifecycle_generation();
    let _lifecycle_guard = gateway_lifecycle_lock().lock().await;
    stop_gateway_locked().await
}

async fn stop_gateway_and_wait_for_release(bind_host: &str, port: u16) -> Result<(), String> {
    let _stop_request_guard = GatewayStopRequestGuard::begin();
    advance_gateway_lifecycle_generation();
    let _lifecycle_guard = timeout(GATEWAY_SHUTDOWN_TIMEOUT, gateway_lifecycle_lock().lock())
        .await
        .map_err(|_| "停止 API 服务超时，请重试".to_string())?;
    let (stopped_endpoint, stop_result) = stop_gateway_locked_checked("service_disable").await;
    let (bind_host, port) = stopped_endpoint
        .map(|endpoint| (endpoint.bind_host, endpoint.port))
        .unwrap_or_else(|| (bind_host.to_string(), port));
    let release_result = wait_for_gateway_port_release(&bind_host, port).await;
    match (stop_result, release_result) {
        (Err(stop_error), Err(release_error)) => Err(format!("{stop_error}；{release_error}")),
        (Err(error), _) | (_, Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

async fn stop_gateway_locked() -> Option<GatewayBindEndpoint> {
    stop_gateway_locked_for_reason("explicit_stop_or_app_shutdown").await
}

async fn stop_gateway_locked_for_reason(reason: &str) -> Option<GatewayBindEndpoint> {
    stop_gateway_locked_checked(reason).await.0
}

async fn stop_gateway_locked_checked(
    reason: &str,
) -> (Option<GatewayBindEndpoint>, Result<(), String>) {
    if reason != "configuration_rebuild" {
        stop_retired_sidecars().await;
    }
    let (shutdown_sender, task, monitor_task, child, native_handle, endpoint) = {
        let mut runtime = gateway_runtime().lock().await;
        let endpoint = runtime
            .actual_port
            .zip(runtime.actual_bind_host.clone())
            .map(|(port, bind_host)| GatewayBindEndpoint { bind_host, port });
        runtime.running = false;
        runtime.actual_port = None;
        runtime.actual_bind_host = None;
        runtime.sidecar_config_fingerprint = None;
        runtime.applied_collection = None;
        runtime.applied_account_signatures.clear();
        runtime.sidecar_generation = None;
        (
            runtime.shutdown_sender.take(),
            runtime.task.take(),
            runtime.sidecar_monitor_task.take(),
            runtime.sidecar_child.take(),
            runtime.native_handle.take(),
            endpoint,
        )
    };
    crate::modules::ssh_server::close_api_service_tunnels();

    if endpoint.is_some() || child.is_some() || task.is_some() {
        logger::log_codex_api_info(&format!(
            "[CodexLocalAccess] 停止 API 服务网关: reason={} pid={:?} port={:?}",
            reason,
            child.as_ref().and_then(Child::id),
            endpoint.as_ref().map(|endpoint| endpoint.port)
        ));
    }
    if let Some(sender) = shutdown_sender {
        let _ = sender.send(true);
    }
    if let Some(monitor_task) = monitor_task {
        monitor_task.abort();
        let _ = monitor_task.await;
    }
    let mut stop_result = Ok(());
    if let Some(mut handle) = native_handle {
        NATIVE_API_RUNNING.store(false, Ordering::Release);
        if let Err(error) = handle.shutdown(Duration::from_secs(10)).await {
            stop_result = Err(error);
            let mut runtime = gateway_runtime().lock().await;
            runtime.native_handle = Some(handle);
            runtime.running = true;
            runtime.actual_port = endpoint.as_ref().map(|value| value.port);
            runtime.actual_bind_host = endpoint.as_ref().map(|value| value.bind_host.clone());
            NATIVE_API_RUNNING.store(true, Ordering::Release);
        }
    }
    if let Some(mut child) = child {
        if let Err(error) = stop_gateway_sidecar_child(&mut child).await {
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess] 停止 API 服务 sidecar 失败: {}",
                error
            ));
            stop_result = Err(format!("停止 API 服务 sidecar 失败: {error}"));
            let mut runtime = gateway_runtime().lock().await;
            runtime.sidecar_child = Some(child);
            runtime.running = true;
            runtime.actual_port = endpoint.as_ref().map(|value| value.port);
            runtime.actual_bind_host = endpoint.as_ref().map(|value| value.bind_host.clone());
        }
    }
    if stop_result.is_err() {
        gateway_runtime().lock().await.task = task;
        return (endpoint, stop_result);
    }
    if let Some(mut task) = task {
        tokio::select! {
            result = &mut task => {
                let _ = result;
            }
            _ = tokio::time::sleep(GATEWAY_SHUTDOWN_TIMEOUT) => {
                logger::log_codex_api_warn("[CodexLocalAccess] 停止本地接入服务超时，已强制中止监听任务");
                task.abort();
                let _ = task.await;
            }
        }
    }

    (endpoint, stop_result)
}

fn apply_usage_stats(
    target: &mut CodexLocalAccessUsageStats,
    request_kind: CodexLocalAccessRequestKind,
    success: bool,
    error_category: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    estimated_cost_usd: f64,
) {
    target.request_count = target.request_count.saturating_add(1);
    if success {
        target.success_count = target.success_count.saturating_add(1);
    } else {
        target.failure_count = target.failure_count.saturating_add(1);
    }
    let normalized_error_category = error_category
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if matches!(normalized_error_category, Some(category) if is_client_canceled_error_category(category))
    {
        target.client_canceled_count = target.client_canceled_count.saturating_add(1);
    }
    if matches!(normalized_error_category, Some(category) if is_upstream_response_failed_error_category(category))
    {
        target.upstream_response_failed_count =
            target.upstream_response_failed_count.saturating_add(1);
    }
    if matches!(normalized_error_category, Some(category) if is_stream_incomplete_error_category(category))
    {
        target.stream_incomplete_count = target.stream_incomplete_count.saturating_add(1);
    }
    // Average latency should only reflect successful requests. Including
    // transport/auth failures (often 0ms) pulls the average down misleadingly.
    if success {
        target.total_latency_ms = target.total_latency_ms.saturating_add(latency_ms);
    }
    match request_kind {
        CodexLocalAccessRequestKind::Text => {
            target.text_request_count = target.text_request_count.saturating_add(1);
        }
        CodexLocalAccessRequestKind::ImageGeneration => {
            target.image_request_count = target.image_request_count.saturating_add(1);
            target.image_generation_request_count =
                target.image_generation_request_count.saturating_add(1);
        }
        CodexLocalAccessRequestKind::ImageEdit => {
            target.image_request_count = target.image_request_count.saturating_add(1);
            target.image_edit_request_count = target.image_edit_request_count.saturating_add(1);
        }
        CodexLocalAccessRequestKind::Other => {}
    }
    if matches!(
        normalized_error_category,
        Some("image_generation_not_enabled" | "image_generation_disabled")
    ) {
        target.image_generation_capability_failure_count = target
            .image_generation_capability_failure_count
            .saturating_add(1);
    }

    if let Some(usage) = usage {
        target.input_tokens = target.input_tokens.saturating_add(usage.input_tokens);
        target.output_tokens = target.output_tokens.saturating_add(usage.output_tokens);
        target.total_tokens = target.total_tokens.saturating_add(usage.total_tokens);
        target.cached_tokens = target.cached_tokens.saturating_add(usage.cached_tokens);
        target.reasoning_tokens = target
            .reasoning_tokens
            .saturating_add(usage.reasoning_tokens);
    }
    if estimated_cost_usd.is_finite() && estimated_cost_usd > 0.0 {
        target.estimated_cost_usd += estimated_cost_usd;
    }
}

fn upsert_account_usage_stats(
    accounts: &mut Vec<CodexLocalAccessAccountStats>,
    account_id: Option<&str>,
    account_email: Option<&str>,
    request_kind: CodexLocalAccessRequestKind,
    success: bool,
    error_category: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    estimated_cost_usd: f64,
    updated_at: i64,
) {
    let Some(account_id) = account_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    let normalized_email = account_email
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string();

    if let Some(account_stats) = accounts
        .iter_mut()
        .find(|item| item.account_id == account_id)
    {
        if !normalized_email.is_empty() {
            account_stats.email = normalized_email;
        }
        account_stats.updated_at = updated_at;
        apply_usage_stats(
            &mut account_stats.usage,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage,
            estimated_cost_usd,
        );
        return;
    }

    let mut account_stats = CodexLocalAccessAccountStats {
        account_id: account_id.to_string(),
        email: normalized_email,
        usage: CodexLocalAccessUsageStats::default(),
        updated_at,
    };
    apply_usage_stats(
        &mut account_stats.usage,
        request_kind,
        success,
        error_category,
        latency_ms,
        usage,
        estimated_cost_usd,
    );
    accounts.push(account_stats);
}

fn upsert_model_usage_stats(
    models: &mut Vec<CodexLocalAccessModelStats>,
    model_id: Option<&str>,
    request_kind: CodexLocalAccessRequestKind,
    success: bool,
    error_category: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    estimated_cost_usd: f64,
    updated_at: i64,
) {
    let Some(model_id) = model_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };

    if let Some(model_stats) = models.iter_mut().find(|item| item.model_id == model_id) {
        model_stats.updated_at = updated_at;
        apply_usage_stats(
            &mut model_stats.usage,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage,
            estimated_cost_usd,
        );
        return;
    }

    let mut model_stats = CodexLocalAccessModelStats {
        model_id: model_id.to_string(),
        usage: CodexLocalAccessUsageStats::default(),
        updated_at,
    };
    apply_usage_stats(
        &mut model_stats.usage,
        request_kind,
        success,
        error_category,
        latency_ms,
        usage,
        estimated_cost_usd,
    );
    models.push(model_stats);
}

fn upsert_api_key_usage_stats(
    api_keys: &mut Vec<CodexLocalAccessApiKeyStats>,
    api_key_id: Option<&str>,
    api_key_label: Option<&str>,
    request_kind: CodexLocalAccessRequestKind,
    success: bool,
    error_category: Option<&str>,
    latency_ms: u64,
    usage: Option<&UsageCapture>,
    estimated_cost_usd: f64,
    updated_at: i64,
) {
    let Some(api_key_id) = api_key_id.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    let normalized_label = api_key_label
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string();

    if let Some(api_key_stats) = api_keys
        .iter_mut()
        .find(|item| item.api_key_id == api_key_id)
    {
        if !normalized_label.is_empty() {
            api_key_stats.label = normalized_label;
        }
        api_key_stats.updated_at = updated_at;
        apply_usage_stats(
            &mut api_key_stats.usage,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage,
            estimated_cost_usd,
        );
        return;
    }

    let mut api_key_stats = CodexLocalAccessApiKeyStats {
        api_key_id: api_key_id.to_string(),
        label: normalized_label,
        usage: CodexLocalAccessUsageStats::default(),
        updated_at,
    };
    apply_usage_stats(
        &mut api_key_stats.usage,
        request_kind,
        success,
        error_category,
        latency_ms,
        usage,
        estimated_cost_usd,
    );
    api_keys.push(api_key_stats);
}

fn build_account_health_snapshot(runtime: &GatewayRuntime) -> Vec<CodexLocalAccessAccountHealth> {
    let now = now_ms();
    let Some(collection) = runtime.collection.as_ref() else {
        return Vec::new();
    };
    let stats_emails: HashMap<&str, &str> = runtime
        .stats
        .accounts
        .iter()
        .map(|item| (item.account_id.as_str(), item.email.as_str()))
        .collect();

    let mut by_account: HashMap<&str, Vec<CodexLocalAccessAccountCooldown>> = HashMap::new();
    for (key, cooldown) in &runtime.model_cooldowns {
        if cooldown.next_retry_at_ms <= now {
            continue;
        }
        if let Some((id, _)) = key.split_once(COOLDOWN_KEY_SEPARATOR) {
            by_account.entry(id).or_default().push(CodexLocalAccessAccountCooldown {
                model_id: cooldown.model_key.clone(),
                next_retry_at: cooldown.next_retry_at_ms,
                remaining_ms: cooldown.next_retry_at_ms.saturating_sub(now),
                reason: cooldown.reason.clone(),
            });
        }
    }
    let mut snapshot: Vec<_> = service_health_account_ids(collection)
        .into_iter()
        .map(|account_id| {
            let health = runtime.account_health.get(account_id);
            let mut cooldowns = by_account.remove(account_id.as_str()).unwrap_or_default();
            let quota_cooldown = runtime
                .account_quota_cooldowns
                .get(account_id)
                .filter(|quota| quota.active(now));
            if let Some(quota) = quota_cooldown {
                let next_retry_at = quota.reset_at_ms.unwrap_or_default();
                cooldowns.push(CodexLocalAccessAccountCooldown {
                    model_id: "*".to_string(),
                    next_retry_at,
                    remaining_ms: next_retry_at.saturating_sub(now).max(0),
                    reason: "quota_exhausted".to_string(),
                });
            }
            let image_generation_status = if collection.image_generation_mode
                == CodexLocalAccessImageGenerationMode::Disabled
                || account_id.starts_with(codex_account::CHATGPT_PLAN_ACCOUNT_PREFIX)
                || collection.image_generation_account_policies.get(account_id)
                    == Some(&CodexLocalAccessImageGenerationPolicy::Disabled)
            {
                CodexLocalAccessImageGenerationStatus::Disabled
            } else {
                health
                    .map(|item| item.image_generation_status)
                    .unwrap_or_default()
            };
            CodexLocalAccessAccountHealth {
                account_id: account_id.clone(),
                email: health
                    .and_then(|item| {
                        Some(item.email.as_str()).filter(|value| !value.trim().is_empty())
                    })
                    .or_else(|| stats_emails.get(account_id.as_str()).copied())
                    .unwrap_or_default()
                    .to_string(),
                available: cooldowns.is_empty()
                    && quota_cooldown.is_none()
                    && !account_health_blocks_routing(health)
                    && !sidecar_scheduler_blocks_account(health, now),
                consecutive_failures: health
                    .map(|item| item.consecutive_failures)
                    .unwrap_or_default(),
                last_success_at: health.and_then(|item| item.last_success_at),
                last_failure_at: health.and_then(|item| item.last_failure_at),
                last_failure_status: health.and_then(|item| item.last_failure_status),
                last_failure_category: health.and_then(|item| item.last_failure_category.clone()),
                last_failure_message: health.and_then(|item| item.last_failure_message.clone()),
                image_generation_status,
                image_generation_checked_at: health
                    .and_then(|item| item.image_generation_checked_at),
                scheduler_available: health.and_then(|item| {
                    item.sidecar_scheduler_available.map(|available| {
                        available || !sidecar_scheduler_blocks_account(Some(item), now)
                    })
                }),
                scheduler_reason: health.and_then(|item| item.sidecar_scheduler_reason.clone()),
                scheduler_next_retry_at: health
                    .and_then(|item| item.sidecar_scheduler_next_retry_at)
                    .filter(|value| *value > now),
                cooldowns,
                last_observed_top_p: health.and_then(|item| item.last_observed_top_p),
                last_observed_top_p_at: health.and_then(|item| item.last_observed_top_p_at),
                top_p_drift_warning: health.map_or(false, |item| item.top_p_drift_warning),
            }
        })
        .collect();
    apply_native_health_snapshot(runtime, &mut snapshot, now);
    snapshot
}

fn build_account_pool_health_snapshot(
    runtime: &GatewayRuntime,
) -> Vec<CodexLocalAccessAccountPoolHealth> {
    let mut pool_health = runtime
        .account_pool_health
        .values()
        .map(|health| CodexLocalAccessAccountPoolHealth {
            request_id: health.request_id.clone(),
            api_key_id: health.api_key_id.clone(),
            api_key_label: health.api_key_label.clone(),
            provider: health.provider.clone(),
            model: health.model.clone(),
            request_kind: health.request_kind.clone(),
            error_code: health.error_code.clone(),
            error_message: health.error_message.clone(),
            diagnostic_available: health.diagnostic_available,
            candidate_auths: health.candidate_auths,
            scoped_auths: health.scoped_auths,
            available_auths: health.available_auths,
            unavailable_auths: health.unavailable_auths,
            model_excluded_auths: health.model_excluded_auths,
            quota_reserved_auths: health.quota_reserved_auths,
            image_policy_blocked_auths: health.image_policy_blocked_auths,
            scope_diagnostics: health.scope_diagnostics.clone(),
            account_statuses: health
                .account_statuses
                .iter()
                .map(|item| CodexLocalAccessAccountPoolMemberHealth {
                    account_id: item.account_id.clone(),
                    account_email: item.account_email.clone(),
                    available: item.available,
                    reason_code: item.reason_code.clone(),
                    reason_message: item.reason_message.clone(),
                })
                .collect(),
            last_failure_at: health.last_failure_at,
        })
        .collect::<Vec<_>>();
    pool_health.sort_by(|left, right| right.last_failure_at.cmp(&left.last_failure_at));
    pool_health
}

#[derive(Debug, Clone, Copy, Default)]
struct RequestStatsMeta<'a> {
    connection_source: Option<CodexLocalAccessConnectionSource>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    proxy_route: Option<&'a CodexLocalAccessProxyRoute>,
    request_id: Option<&'a str>,
    client_instance_id: Option<&'a str>,
    http_status: Option<u16>,
    error_message: Option<&'a str>,
    service_tier: Option<&'a str>,
    requested_service_tier: Option<&'a str>,
    authorization_route: Option<&'a str>,
    response_service_tier: Option<&'a str>,
    reasoning_effort: Option<&'a str>,
    /// 客户端请求模型（含路由命名空间）；未提供时按上游模型展示。
    requested_model: Option<&'a str>,
    /// 实际发送给上游的模型。
    upstream_model: Option<&'a str>,
    first_response_ms: Option<u64>,
    output_generation_ms: Option<u64>,
    input_text_characters: Option<u64>,
}

async fn record_request_stats_with_meta(
    account_id: Option<&str>,
    account_email: Option<&str>,
    api_key_id: Option<&str>,
    api_key_label: Option<&str>,
    model_id: Option<&str>,
    request_kind: CodexLocalAccessRequestKind,
    success: bool,
    error_category: Option<&str>,
    latency_ms: u64,
    usage: Option<UsageCapture>,
    meta: RequestStatsMeta<'_>,
) -> Result<(), String> {
    // The runtime counters, recent event and persisted row use one bounded
    // classification before any aggregation takes place.
    let normalized_category = normalized_request_log_error_category(
        success,
        error_category.unwrap_or_default().trim(),
        meta.error_message.unwrap_or_default().trim(),
    );
    let error_category = (!normalized_category.is_empty()).then_some(normalized_category.as_ref());
    let mut budget_snapshot = None;
    let mut budget_settlement = None;
    let mut persisted_event = {
        let mut runtime = gateway_runtime().lock().await;
        let now = now_ms();
        let usage_ref = usage.as_ref();
        let pricing = resolve_effective_model_pricing_at(
            runtime.collection.as_ref(),
            model_id,
            usage_ref,
            meta.service_tier,
            now,
        );
        let model_pricing_version = runtime
            .collection
            .as_ref()
            .map(|collection| collection.model_pricing_version)
            .unwrap_or(DEFAULT_MODEL_PRICING_VERSION)
            .max(DEFAULT_MODEL_PRICING_VERSION);
        let estimated_cost_usd = calculate_usage_cost_usd(usage_ref, pricing.as_ref());
        let gateway_mode = meta
            .gateway_mode
            .or_else(|| runtime.collection.as_ref().map(collection_gateway_mode));
        if runtime.stats.since <= 0 {
            runtime.stats.since = now;
        }
        runtime.stats.updated_at = now;
        apply_usage_stats(
            &mut runtime.stats.totals,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage_ref,
            estimated_cost_usd,
        );
        upsert_account_usage_stats(
            &mut runtime.stats.accounts,
            account_id,
            account_email,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage_ref,
            estimated_cost_usd,
            now,
        );
        upsert_model_usage_stats(
            &mut runtime.stats.models,
            model_id,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage_ref,
            estimated_cost_usd,
            now,
        );
        upsert_api_key_usage_stats(
            &mut runtime.stats.api_keys,
            api_key_id,
            api_key_label,
            request_kind,
            success,
            error_category,
            latency_ms,
            usage_ref,
            estimated_cost_usd,
            now,
        );
        let token_usage_changed = api_key_id
            .zip(usage_ref)
            .is_some_and(|(api_key_id, usage)| {
                runtime.collection.as_mut().is_some_and(|collection| {
                    add_api_key_token_usage(
                        collection,
                        api_key_id,
                        effective_usage_total_tokens(usage),
                    )
                })
            });
        runtime.collection_dirty |= token_usage_changed;
        if let Some(key) = runtime.collection.as_mut().and_then(|collection| {
            collection.api_keys.iter_mut().find(|key| Some(key.id.as_str()) == api_key_id)
        }) {
            if account_id.is_some() {
                let before = key.budget_usage.lifetime_microusd;
                // A tool handoff or context gauge without counters is not a
                // zero-cost measurement.
                let metered = pricing.is_some() && usage_ref.is_some_and(|usage| {
                    usage.token_breakdown.as_ref().is_none_or(|details|
                        details.acp.is_none() || details.quality != "unknown")
                });
                record_key_budget_usage(key, now, estimated_cost_usd,
                    metered,
                    success && matches!(request_kind, CodexLocalAccessRequestKind::ImageGeneration | CodexLocalAccessRequestKind::ImageEdit));
                budget_snapshot = Some((key.id.clone(), key.budget_usage.clone()));
                budget_settlement = Some(crate::models::codex_local_access::CodexRequestBudgetSettlement {
                    amount_microusd: key.budget_usage.lifetime_microusd.saturating_sub(before),
                    metered,
                    settled_at: now,
                });
                runtime.collection_dirty = true;
            }
        }
        let mut event = append_usage_event_with_meta(
            &mut runtime.stats.events,
            now,
            meta.request_id,
            account_id,
            account_email,
            api_key_id,
            api_key_label,
            meta.client_instance_id,
            model_id,
            gateway_mode,
            request_kind,
            meta.service_tier,
            meta.reasoning_effort,
            meta.requested_model,
            meta.upstream_model,
            success,
            meta.http_status,
            error_category,
            meta.error_message,
            latency_ms,
            usage_ref,
            pricing.as_ref(),
            model_pricing_version,
            estimated_cost_usd,
            meta.proxy_route,
        );
        event.authorization_route = meta.authorization_route.map(str::to_owned);
        event.connection_source = meta.connection_source;
        event.budget_settlement = budget_settlement;
        event.requested_service_tier = recorded_service_tier_value(meta.requested_service_tier);
        event.response_service_tier = recorded_service_tier_value(meta.response_service_tier);
        event.output_generation_ms = meta.output_generation_ms;
        event.input_text_characters = meta.input_text_characters;
        event.first_response_ms = meta.first_response_ms.or(event.first_response_ms);
        if let Some(recent) = runtime.stats.events.last_mut() {
            recent.connection_source = event.connection_source;
            recent.first_response_ms = event.first_response_ms;
            recent.output_generation_ms = event.output_generation_ms;
            recent.input_text_characters = event.input_text_characters;
            recent.authorization_route = event.authorization_route.clone();
            recent.requested_service_tier = event.requested_service_tier.clone();
            recent.response_service_tier = event.response_service_tier.clone();
        }

        apply_usage_event_to_current_windows(&mut runtime.stats, &event, now);
        sort_stats_rows(&mut runtime.stats);
        runtime.stats_dirty = true;
        runtime.stats_revision = runtime.stats_revision.wrapping_add(1);
        event
    };

    let budget_result = if let Some((id, usage)) = budget_snapshot { persist_key_budget(id, usage).await } else { Ok(()) };
    if budget_result.is_err() { persisted_event.budget_settlement=None; }
    let log_result=queue_local_access_usage_event(persisted_event).await;

    schedule_stats_flush_if_needed().await;
    budget_result?;
    log_result?;
    if success {
        if let Some(account_id) = account_id {
            if bound_oauth_quota_refresh_target().await.as_deref() == Some(account_id) {
                trigger_bound_oauth_quota_refresh_in_background(
                    "绑定账号请求完成",
                    BOUND_OAUTH_QUOTA_RESERVE_REQUEST_REFRESH_MIN_INTERVAL,
                );
            }
        }
    }
    Ok(())
}

fn stats_model_id_from_response_capture(
    requested_model: &str,
    response_capture: &ResponseCapture,
) -> String {
    response_capture
        .response_model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(requested_model)
        .to_string()
}

// 只在网关锁内截取同一时刻的内存状态。目录、配置和局域网地址在释放锁后读取。
fn prepare_state_snapshot(
    runtime: &GatewayRuntime,
) -> impl FnOnce(&Path) -> CodexLocalAccessState + Send + 'static {
    let collection = runtime.collection.clone();
    let health = runtime.account_health.clone();
    let running = runtime.running;
    let stats_snapshot_pending = runtime.stats_snapshot_pending;
    let last_error = runtime.last_error.clone();
    let mut stats = stats_snapshot_without_events(&runtime.stats);
    stats.events = runtime
        .stats
        .events
        .iter()
        .rev()
        .take(STATE_RECENT_USAGE_EVENT_LIMIT)
        .cloned()
        .collect();
    let account_health = build_account_health_snapshot(runtime);
    let account_pool_health = build_account_pool_health_snapshot(runtime);
    let recovery_suppressed_account_ids = {
        let now = now_ms();
        runtime
            .recovery_suppressed_accounts
            .iter()
            .filter(|(_, suppressed_until_ms)| **suppressed_until_ms > now)
            .map(|(account_id, _)| account_id.clone())
            .collect::<Vec<_>>()
    };
    let quota_reserve_status = collection.as_ref().and_then(build_quota_reserve_status);
    let service_enabled = collection
        .as_ref()
        .is_some_and(|collection| collection.enabled);

    let (recovering, recovery_attempt) = gateway_key_recovery_snapshot();
    let preparing = service_enabled && GATEWAY_PREPARING.load(Ordering::SeqCst);
    let preparation_total = GATEWAY_PREPARATION_TOTAL.load(Ordering::SeqCst);
    let preparation_completed = GATEWAY_PREPARATION_COMPLETED.load(Ordering::SeqCst);
    let refreshing_accounts = service_enabled && GATEWAY_ACCOUNT_REFRESH_RUNNING.load(Ordering::SeqCst);
    let account_refresh_total = GATEWAY_ACCOUNT_REFRESH_TOTAL.load(Ordering::SeqCst);
    let account_refresh_completed = GATEWAY_ACCOUNT_REFRESH_COMPLETED.load(Ordering::SeqCst);
    move |profile_dir| {
        let member_count = collection
            .as_ref()
            .map(|item| item.account_ids.len())
            .unwrap_or(0);
        let api_port_url = collection
            .as_ref()
            .map(|item| build_api_port_url(item.port));
        let base_url = collection.as_ref().map(build_collection_base_url);
        let default_profile = collection.as_ref().map(|collection| {
            inspect_local_access_profile_attachment(profile_dir, Some(collection))
        });
        let lan_base_url = collection.as_ref().and_then(|item| {
            if item.access_scope == CodexLocalAccessScope::Lan {
                build_lan_base_url(item.port)
            } else {
                None
            }
        });
        let model_ids = collection
            .as_ref()
            .map(|collection| {
                let mut models = visible_codex_model_ids_for_collection(collection, Some(&health));
                models.extend(acp_pool_display_models(collection, None).into_iter().map(|(id, _, _)| id));
                let mut seen = HashSet::new();
                models.retain(|model| seen.insert(model.clone()));
                models
            })
            .unwrap_or_else(supported_codex_model_ids);
        CodexLocalAccessState {
            workbuddy_cli: crate::modules::codex_native_api::workbuddy_cli::status(collection.as_ref()),
            project_state_deferred: false,
            terminal_launch_error: None,
            service_members: collection.as_ref().map(service_member_snapshot).unwrap_or_default(),
            collection,
            recovering: service_enabled && recovering,
            recovery_attempt,
            recovery_total: KEY_RECOVERY_DELAYS.len(),
            running,
            preparing,
            preparation_total,
            preparation_completed,
            refreshing_accounts,
            account_refresh_total,
            account_refresh_completed,
            default_profile,
            api_port_url,
            base_url,
            lan_base_url,
            model_ids,
            model_pricing_presets: default_model_pricing_presets(),
            last_error: if recovering { None } else { last_error },
            member_count,
            stats_snapshot_pending,
            stats,
            account_health,
            account_pool_health,
            recovery_suppressed_account_ids,
            quota_reserve_status,
        }
    }
}

async fn snapshot_state() -> Result<CodexLocalAccessState, String> {
    read_gateway_state(true).await
}

async fn snapshot_state_without_gateway_reload() -> Result<CodexLocalAccessState, String> {
    read_gateway_state(false).await
}

async fn read_gateway_state(check_process: bool) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    snapshot_loaded_gateway(gateway_runtime(), check_process, codex_account::get_codex_home).await
}

async fn snapshot_loaded_gateway(
    gateway: &TokioMutex<GatewayRuntime>,
    check_process: bool,
    profile_dir: impl FnOnce() -> PathBuf + Send + 'static,
) -> Result<CodexLocalAccessState, String> {
    let mut runtime = gateway.lock().await;
    let process_exit = if check_process {
        refresh_gateway_process_status(&mut runtime)
    } else {
        None
    };
    if check_process && runtime
        .last_error
        .as_deref()
        .map(|message| {
            message.starts_with("默认 Codex 配置接管失败:")
                || message.starts_with("Codex 配置接管失败:")
        })
        .unwrap_or(false)
    {
        runtime.last_error = None;
    }
    ensure_stats_windows_current(&mut runtime.stats, now_ms());
    let build = prepare_state_snapshot(&runtime);
    drop(runtime);
    if let Some(process_exit) = process_exit {
        schedule_sidecar_crash_recovery(process_exit);
    }
    tokio::task::spawn_blocking(move || build(&profile_dir()))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[tokio::test]
async fn gateway_snapshot_slow_profile_does_not_block_requests_or_mix_newer_settings() {
    let root = tempfile::tempdir().unwrap();
    let profile = root.path().to_owned();
    let mut runtime = GatewayRuntime::default();
    runtime.collection = Some(serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": [],
        "createdAt": 1, "updatedAt": 1,
    })).unwrap());
    let gateway = Arc::new(TokioMutex::new(runtime));
    let reader = gateway.clone();
    let (started, waiting) = tokio::sync::oneshot::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let task = tokio::spawn(async move {
        snapshot_loaded_gateway(&reader, true, move || {
            started.send(()).unwrap();
            paused.recv_timeout(Duration::from_secs(5)).unwrap();
            profile
        }).await
    });
    waiting.await.unwrap();
    {
        let mut live = gateway.try_lock().expect("authentication can still read the pool");
        live.collection.as_mut().unwrap().port = 2000;
    }
    resume.send(()).unwrap();
    let snapshot = task.await.unwrap().unwrap();
    assert_eq!(snapshot.collection.unwrap().port, 1455);
    assert_eq!(gateway.lock().await.collection.as_ref().unwrap().port, 2000);
}

#[cfg(test)]
#[test]
fn gateway_snapshot_separates_platform_catalogs_and_member_cooldowns() {
    let ids = vec![
        "a".to_string(), format!("{WORKBUDDY_ACP_SOURCE_PREFIX}one"),
        "ab".to_string(), format!("{ANTIGRAVITY_ACP_SOURCE_PREFIX}two"), "a".to_string(),
    ];
    assert_eq!(local_model_account_ids(&ids), ["a", "ab"]);
    let mut runtime = GatewayRuntime::default();
    runtime.collection = Some(serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["a", "ab"],
        "createdAt": 1, "updatedAt": 1,
    })).unwrap());
    for (id, model, ttl) in [("a", "expired", -1), ("ab", "live", 60_000), ("other", "hidden", 60_000)] {
        runtime.model_cooldowns.insert(build_cooldown_key(id, model).unwrap(), AccountModelCooldown {
            model_key: model.into(), next_retry_at_ms: now_ms() + ttl, reason: "rate_limit".into(),
        });
    }
    let health = build_account_health_snapshot(&runtime);
    assert_eq!(health.len(), 2);
    assert!(health[0].cooldowns.is_empty());
    assert_eq!(health[1].cooldowns.len(), 1);
    assert_eq!(health[1].cooldowns[0].model_id, "live");
}

pub async fn get_local_access_state() -> Result<CodexLocalAccessState, String> {
    snapshot_state().await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexServiceOverview {
    access_scope: CodexLocalAccessScope,
    configured: bool,
    enabled: bool,
    running: bool,
    member_count: usize,
}

// The dashboard reads the same configured members as the service page, including
// paused accounts. No profile inspection, model discovery or usage snapshot.
fn service_overview(runtime: &GatewayRuntime) -> CodexServiceOverview {
    let collection = runtime.collection.as_ref();
    CodexServiceOverview {
        access_scope: collection.map_or(CodexLocalAccessScope::Localhost, |item| item.access_scope),
        configured: collection.is_some(),
        enabled: collection.is_some_and(|item| item.enabled),
        running: runtime.running && !runtime.native_handle.as_ref().is_some_and(|handle| handle.is_finished()),
        member_count: collection.map_or(0, |item| item.account_ids.len()),
    }
}

pub async fn get_service_overview() -> Result<CodexServiceOverview, String> {
    tokio::time::timeout(Duration::from_secs(5), async {
        ensure_runtime_loaded_without_start().await?;
        let runtime = gateway_runtime().lock().await;
        Ok(service_overview(&runtime))
    })
    .await
    .map_err(|_| "CODEX_SERVICE_OVERVIEW_TIMEOUT".to_owned())?
}

#[cfg(test)]
#[test]
fn dashboard_service_overview_counts_mixed_and_paused_members_without_exposing_accounts() {
    let mut runtime = GatewayRuntime::default();
    assert!(!service_overview(&runtime).configured);
    assert_eq!(service_overview(&runtime).member_count, 0);
    runtime.collection = Some(serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["codex-a", "acp:antigravity:b"],
        "pausedAccountIds": ["codex-a"], "createdAt": 1, "updatedAt": 1,
    })).unwrap());
    runtime.running = true;
    // Legacy settings without accessScope retain the original LAN mode.
    assert_eq!(serde_json::to_value(service_overview(&runtime)).unwrap(),
        json!({"configured": true, "enabled": true, "running": true, "memberCount": 2, "accessScope":"lan"}));
    runtime.collection.as_mut().unwrap().access_scope = CodexLocalAccessScope::Localhost;
    assert_eq!(service_overview(&runtime).access_scope, CodexLocalAccessScope::Localhost);
    runtime.running = false;
    runtime.collection.as_mut().unwrap().enabled = false;
    assert_eq!(serde_json::to_value(service_overview(&runtime)).unwrap(),
        json!({"configured": true, "enabled": false, "running": false, "memberCount": 2, "accessScope":"localhost"}));
}

/// Read plan activation without starting a listener or refreshing any account.
pub(crate) async fn chatgpt_plan_pool_snapshot() -> Result<(CodexLocalAccessGatewayMode, Vec<String>), String> {
    ensure_runtime_loaded_without_start().await?;
    let runtime = gateway_runtime().lock().await;
    Ok(runtime.collection.as_ref().map(|c| (c.gateway_mode, c.account_ids.clone()))
        .unwrap_or((CodexLocalAccessGatewayMode::Native, Vec::new())))
}

/// Read the saved owner without starting a gateway or classifying authentication state.
pub(crate) async fn client_proxy_bound_oauth_account_id() -> Result<Option<String>, String> {
    ensure_runtime_loaded_without_start().await?;
    let runtime = gateway_runtime().lock().await;
    Ok(runtime.collection.as_ref().and_then(|collection| {
        normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref())
    }))
}

/// Resolve the OAuth account used by an API Service-bound Codex profile.
///
/// API Service is represented in the instance store by a synthetic bind ID, so
/// the normal instance binding resolver cannot discover the actual OAuth owner.
pub(crate) async fn bound_oauth_account_id_for_instance_start() -> Result<Option<String>, String> {
    ensure_runtime_loaded_without_start().await?;
    let bound_id = {
        let runtime = gateway_runtime().lock().await;
        runtime.collection.as_ref().and_then(|collection| {
            normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref())
        })
    };
    let Some(bound_id) = bound_id else {
        return Ok(None);
    };
    let account = validate_local_access_bound_oauth_account(&bound_id)?;
    Ok(Some(account.id))
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SshApiService {
    pub(crate) port: u16,
    api_key: String,
    supports_websockets: bool,
    catalog_modified: Option<std::time::SystemTime>,
}

impl SshApiService {
    pub(crate) fn remote_account(&self, remote_port: u16) -> CodexAccount {
        let mut account = build_runtime_account(
            build_base_url_with_host(remote_port, CodexLocalAccessClientBaseUrlHost::Ipv4Loopback),
            self.api_key.clone(),
            None,
            self.supports_websockets,
        );
        account.email = CODEX_LOCAL_ACCESS_RUNTIME_PROVIDER_NAME.into();
        account
    }
}

pub(crate) async fn running_api_service_for_ssh() -> Option<SshApiService> {
    let runtime = gateway_runtime().lock().await;
    let collection = runtime.collection.as_ref()?;
    let handle = runtime.native_handle.as_ref()?;
    if !local_access_gateway_should_run(collection)
        || !runtime.running
        || handle.is_finished()
        || handle.addr.port() != collection.port
    {
        return None;
    }
    let mut service = SshApiService {
        port: collection.port,
        api_key: collection.api_key.clone(),
        supports_websockets: profile_api_key_supports_websockets(collection, &collection.api_key),
        catalog_modified: None,
    };
    drop(runtime);
    service.catalog_modified = std::fs::metadata(api_service_ssh_catalog_path())
        .and_then(|metadata| metadata.modified())
        .ok();
    Some(service)
}

fn api_service_ssh_catalog_path() -> PathBuf {
    codex_account::get_codex_home().join(CODEX_MANAGED_MODEL_CATALOG_FILE)
}

pub(crate) fn api_service_model_catalog_for_ssh() -> Result<Option<String>, String> {
    read_optional_profile_file(&api_service_ssh_catalog_path())
}

// Resolve the endpoint before stopping the selected client. An already enabled
// service needs no settings rewrite or maintenance of every other bound profile.
pub(crate) async fn prepare_local_access_activation(
    expected_oauth: Option<&str>,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start().await?;
    let enabled = {
        let runtime = gateway_runtime().lock().await;
        let collection = runtime.collection.as_ref().ok_or("API 服务集合尚未创建")?;
        verify_activation_oauth(collection, expected_oauth)?;
        collection.enabled
    };
    let state = if enabled {
        ensure_gateway_matches_runtime().await?;
        snapshot_state().await?
    } else {
        set_local_access_enabled(true).await?
    };
    verify_activation_oauth(state.collection.as_ref().ok_or("API 服务集合尚未创建")?, expected_oauth)?;
    Ok(state)
}

fn verify_activation_oauth(
    collection: &CodexLocalAccessCollection,
    expected: Option<&str>,
) -> Result<(), String> {
    if normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref()).as_deref() != expected {
        return Err("CODEX_SWITCH_BINDING_FAILED".into());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn api_activation_respects_the_preflighted_oauth_identity() {
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["pool-a"],
        "createdAt": 1, "updatedAt": 1,
    })).unwrap();
    assert!(verify_activation_oauth(&collection, None).is_ok());
    collection.bound_oauth_account_id = Some("login".into());
    assert!(verify_activation_oauth(&collection, None).is_err());
    assert!(verify_activation_oauth(&collection, Some("another")).is_err());
    assert!(verify_activation_oauth(&collection, Some("login")).is_ok());
    collection.bound_oauth_account_id = None;
    assert!(verify_activation_oauth(&collection, Some("login")).is_err());
}

pub(crate) async fn activate_local_access_for_dir(
    profile_dir: &Path,
    state: &CodexLocalAccessState,
) -> Result<(), String> {
    let collection = state.collection.as_ref().ok_or("API 服务集合尚未创建")?;
    {
        // Never write a disabled or rotated endpoint after a concurrent settings change.
        let runtime = gateway_runtime().lock().await;
        let current = runtime.collection.as_ref().ok_or("API 服务集合尚未创建")?;
        if !current.enabled || current.api_key != collection.api_key || current.port != collection.port {
            return Err("CODEX_SWITCH_BINDING_FAILED".into());
        }
        verify_activation_oauth(current, collection.bound_oauth_account_id.as_deref())?;
    }
    // A concurrent account refresh may have rotated credentials while the old
    // client exited. Project the newest durable generation without renewing twice.
    let oauth = normalize_optional_account_ref(collection.bound_oauth_account_id.as_deref())
        .as_deref().map(validate_local_access_bound_oauth_account).transpose()?;
    if crate::modules::codex_config_format::client_initializes_config(profile_dir) {
        return oauth.as_ref().map_or(Ok(()), |account| {
            codex_account::write_login_without_config(profile_dir, account)
        });
    }
    cleanup_provider_gateway_profile_model_overrides(profile_dir)?;
    save_profile_takeover_backup(profile_dir, &collection.api_key)?;
    write_local_access_profile_takeover_with_provider_name(
        profile_dir, collection, None, true, None, oauth.as_ref(),
    ).await?;
    crate::modules::t3code_provider_bindings::schedule_codex_proxy_sync();
    Ok(())
}

pub(crate) async fn running_api_service_connection() -> Option<(String, String)> {
    let runtime = gateway_runtime().lock().await;
    let collection = runtime.collection.as_ref()?;
    if !runtime.running || !collection.enabled || runtime.actual_port != Some(collection.port) {
        return None;
    }
    Some((build_collection_base_url(collection), collection.api_key.clone()))
}

pub(crate) const SERVICE_ENABLE_REQUIRED: &str = "CODEX_API_SERVICE_ENABLE_REQUIRED";

/// Disabling API Service restores the login that was in the profile before takeover.
/// Resolve service availability before closing that client or preparing a CLI command.
pub(crate) async fn prepare_bound_service_launch(enable: bool) -> Result<(), String> {
    ensure_runtime_loaded_without_start().await?;
    let (enabled, running) = {
        let runtime = gateway_runtime().lock().await;
        let collection = runtime.collection.as_ref().ok_or("API 服务集合尚未创建")?;
        (collection.enabled, runtime.running)
    };
    if !enabled {
        if !enable {
            return Err(SERVICE_ENABLE_REQUIRED.into());
        }
        set_local_access_enabled(true).await?;
    } else if !running {
        ensure_gateway_matches_runtime().await?;
    }
    Ok(())
}

pub async fn prepare_local_access_for_bound_profile_dir(
    profile_dir: &Path,
) -> Result<bool, String> {
    ensure_runtime_loaded_without_start().await?;
    let collection = {
        let runtime = gateway_runtime().lock().await;
        runtime
            .collection
            .clone()
            .ok_or_else(|| "API 服务集合尚未创建".to_string())?
    };

    if !collection.enabled {
        restore_takeover_profiles_after_disable(&collection)?;
        return Ok(false);
    }

    ensure_gateway_matches_runtime().await?;
    // This path is an explicit launch of an API Service-bound instance, not
    // background reconciliation. It may reacquire the selected profile.
    cleanup_provider_gateway_profile_model_overrides(profile_dir)?;
    save_profile_takeover_backup(profile_dir, &collection.api_key)?;
    write_local_access_profile_takeover(profile_dir, &collection, None, true).await?;
    Ok(true)
}

fn new_empty_local_access_collection() -> Result<CodexLocalAccessCollection, String> {
    Ok(CodexLocalAccessCollection {
        antigravity_account_models: HashMap::new(),
        workbuddy_account_models: HashMap::new(),


        enabled: false,
        port: allocate_initial_local_port(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)?,
        api_key: generate_local_api_key(),
        api_keys: Vec::new(),
        workbuddy_delegate_revoked_key_ids: Vec::new(),
        account_pools: Vec::new(),
        account_pool_revision: 0,
        access_scope: CodexLocalAccessScope::Localhost,
        client_base_url_host: CodexLocalAccessClientBaseUrlHost::default(),
        image_generation_mode: CodexLocalAccessImageGenerationMode::default(),
        image_generation_model: DEFAULT_CODEX_IMAGE_GENERATION_MODEL.to_string(),
        image_generation_models: crate::models::codex_local_access::default_image_generation_models(
        ),
        image_generation_deleted_models: Vec::new(),
        image_generation_model_catalog_revision: 0,
        image_generation_main_model: None,
        image_generation_account_policies: HashMap::new(),
        chatgpt_plan_codex_image_policies: HashMap::new(),
        chatgpt_plan_service_revision: 0,
        paused_account_ids: Vec::new(),
        official_account_source_ids: HashMap::new(),
            official_account_bindings: HashMap::new(),
        service_account_identity_fingerprints: HashMap::new(),
        image_generation_account_ids: Vec::new(),
        image_generation_account_models: HashMap::new(),
        gateway_mode: CodexLocalAccessGatewayMode::default(),
        capability_fallback: Default::default(),
        multi_agent: Default::default(),
        acp_limits: Default::default(),
        native_gateway_default_migrated: true,
        upstream_proxy_url: None,
        routing_strategy: CodexLocalAccessRoutingStrategy::default(),
        custom_routing_rules: Vec::new(),
        account_model_rules: Vec::new(),
        account_quota_floors: HashMap::new(),
        account_speeds: HashMap::new(),
        account_concurrency_limits: HashMap::new(),
        model_aliases: Vec::new(),
        compaction_model: None,
        suppress_oauth_model_alias: false,
        model_pricing_version: DEFAULT_MODEL_PRICING_VERSION,
        model_pricings: Vec::new(),
        excluded_models: Vec::new(),
        session_affinity: true,
        session_identity_mapping_enabled: true,
        session_affinity_ttl_ms: DEFAULT_SESSION_AFFINITY_TTL_MS,
        session_affinity_default_enabled_migrated: true,
        responses_websockets_enabled: false,
        chat_client_tool_search: false,
        chat_skip_old_reasoning: false,
        switch_notice_mode: Default::default(),
        max_retry_credentials: 0,
        max_retry_interval_ms: DEFAULT_MAX_RETRY_INTERVAL_MS,
        availability_defaults_v1_migrated: true,
        timeouts: CodexLocalAccessTimeouts::default(),
        active_timeout_preset_id: BUILTIN_TIMEOUT_PRESET_LONG_WAIT_ID.to_string(),
        timeout_presets: Vec::new(),
        disable_cooling: false,
        debug_logs: true,
        request_payload_logging: false,
        immediate_sse_response: false,
        max_concurrent_image_requests: 1,
        max_account_concurrency: DEFAULT_MAX_ACCOUNT_CONCURRENCY,
        account_concurrency_default_migrated: true,
        account_concurrency_wait_ms: DEFAULT_ACCOUNT_CONCURRENCY_WAIT_MS,
        bound_oauth_account_id: None,
        bound_oauth_quota_reserve: None,
        account_ids: Vec::new(),
        created_at: now_ms(),
        updated_at: now_ms(),
    })
}
