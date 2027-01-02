// Codex 本地 API 服务命令实现。
//
// 本片段由 `commands/codex.rs` 通过 `include!` 纳入 `commands::codex` 模块，负责本地网关、
// API Key、账号池、路由策略及服务启停命令。对外调用仍使用
// `commands::codex::<command>`，确保 Tauri command 和内部 Rust 调用路径保持兼容。

#[tauri::command]
pub async fn codex_local_access_get_overview() -> Result<codex_local_access::CodexServiceOverview, String> {
    codex_local_access::get_service_overview().await
}

#[tauri::command]
pub async fn codex_local_access_is_current() -> Result<bool, String> {
    // A slow registry read can outlive the UI deadline. Do not stack more
    // blocking workers behind it when another service notification arrives.
    static READER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    tokio::time::timeout(Duration::from_secs(5), async {
        let permit = READER.lock().await;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            crate::modules::codex_instance::default_uses_api_service()
        })
        .await
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|_| "CODEX_SERVICE_BINDING_TIMEOUT".to_owned())?
}

#[tauri::command]
pub async fn codex_local_access_get_state() -> Result<CodexLocalAccessState, String> {
    codex_local_access::get_local_access_state().await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexModelDataRefreshReport {
    #[serde(flatten)]
    catalog: crate::modules::codex_model_catalog::RefreshReport,
    workbuddy_error: Option<String>,
}

#[tauri::command]
pub async fn codex_local_access_refresh_model_data() -> CodexModelDataRefreshReport {
    let (catalog, workbuddy) = tokio::join!(
        crate::modules::codex_model_catalog::refresh(),
        crate::modules::codex_workbuddy_models::refresh_all(),
    );
    // Model reads reload provider accounts. Emit an invalidation, not a gateway
    // rebuild: refreshing the directory must not interrupt in-flight requests.
    codex_local_access::emit_local_access_state_updated();
    CodexModelDataRefreshReport {
        catalog,
        workbuddy_error: workbuddy.err(),
    }
}

#[tauri::command]
pub async fn codex_local_access_preview_claude_code_settings(
    key_id: String,
) -> Result<codex_local_access::ClaudeCodeSettingsPreview, String> {
    codex_local_access::preview_claude_code_settings(key_id).await
}

#[tauri::command]
pub async fn codex_local_access_apply_claude_code_settings(key_id: String, revision: String) -> Result<(), String> {
    codex_local_access::apply_claude_code_settings(key_id, revision).await
}

#[tauri::command]
pub async fn codex_local_access_restore_claude_code_settings() -> Result<(), String> {
    codex_local_access::restore_claude_code_settings().await
}

#[tauri::command]
pub async fn codex_local_access_query_overload_counts(start_at: i64, end_at: i64) -> Result<std::collections::HashMap<String, u64>, String> {
    codex_local_access::query_local_access_overload_counts(start_at, end_at).await
}

#[tauri::command]
pub async fn codex_local_access_query_overload_attempts(
    account_id: String, start_at: i64, end_at: i64, before_timestamp: Option<i64>, before_id: Option<i64>,
) -> Result<Vec<codex_local_access::LocalAccessOverloadAttempt>, String> {
    codex_local_access::query_local_access_overload_attempts(account_id, start_at, end_at, before_timestamp, before_id).await
}

#[tauri::command]
pub async fn codex_local_access_get_request_detail(
    request_id: String,
) -> Result<Option<crate::models::codex_local_access::CodexLocalAccessRequestDetail>, String> {
    codex_local_access::get_local_access_request_detail(request_id).await
}

#[tauri::command]
pub async fn codex_local_access_clear_request_affinity(
    request_id: String,
    sequence: u32,
) -> Result<(), String> {
    codex_local_access::clear_local_access_request_affinity(request_id, sequence).await
}

#[tauri::command]
pub async fn codex_local_access_get_request_payload_logging() -> Result<bool, String> {
    codex_local_access::get_local_access_request_payload_logging().await
}

#[tauri::command]
pub fn codex_local_access_get_request_payload_logging_status(
) -> codex_local_access::RequestPayloadLoggingStatus {
    codex_local_access::get_local_access_request_payload_logging_status()
}

#[tauri::command]
pub async fn codex_local_access_update_request_payload_logging(
    enabled: bool,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_request_payload_logging(enabled).await
}

#[tauri::command]
pub async fn codex_local_access_clear_request_payloads() -> Result<u64, String> {
    codex_local_access::clear_local_access_request_payloads().await
}

/// 列出实例级本地网关（provider gateway / 混合模型路由 / 绑定 OAuth 本地网关）的只读快照。
#[tauri::command]
pub async fn codex_list_instance_gateways() -> Result<Vec<CodexInstanceGatewayView>, String> {
    codex_local_access::snapshot_instance_gateways().await
}

/// 停止某个实例网关；混合模型路由网关会同时关闭该实例的路由（渠道配置保留）。
#[tauri::command]
pub async fn codex_stop_instance_gateway(instance_id: String, kind: String) -> Result<(), String> {
    codex_local_access::stop_instance_gateway_for(&instance_id, &kind).await
}

/// 重新启动某个实例网关。
#[tauri::command]
pub async fn codex_restart_instance_gateway(
    instance_id: String,
    kind: String,
) -> Result<(), String> {
    codex_local_access::restart_instance_gateway_for(&instance_id, &kind).await
}

#[tauri::command]
pub async fn codex_local_access_save_accounts(
    account_ids: Vec<String>,
    backup_account_ids: Option<Vec<String>>,
    preferred_account_ids: Option<Vec<String>>,
    session_affinity: Option<bool>,
    session_affinity_ttl_ms: Option<i64>,
    image_generation_account_policies: Option<
        HashMap<String, CodexLocalAccessImageGenerationPolicy>,
    >,
    chat_client_tool_search: Option<bool>,
    chat_skip_old_reasoning: Option<bool>,
    session_identity_mapping_enabled: Option<bool>,
    switch_notice_mode: Option<crate::models::codex_local_access::SwitchNoticeMode>,
) -> Result<codex_local_access::MemberSaveResult, String> {
    codex_local_access::save_local_access_accounts_with_official_bindings(
        account_ids,
        backup_account_ids,
        preferred_account_ids,
        session_affinity,
        session_affinity_ttl_ms,
        image_generation_account_policies,
        Some(HashMap::new()),
        chat_client_tool_search,
        chat_skip_old_reasoning,
        session_identity_mapping_enabled,
        switch_notice_mode,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_append_accounts(
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessAppendAccountsResult, String> {
    codex_local_access::append_local_access_accounts(account_ids).await
}

#[tauri::command]
pub async fn codex_local_access_remove_account(
    account_id: String,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::remove_local_access_account(&account_id).await
}

#[tauri::command]
pub async fn codex_local_access_remove_accounts(
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::remove_local_access_accounts(&account_ids).await
}

#[tauri::command]
pub async fn codex_local_access_update_auto_remove_reauth_accounts(
    enabled: bool,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_auto_remove_reauth_accounts(enabled).await
}

#[tauri::command]
pub async fn codex_local_access_recover_accounts(
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::recover_local_access_accounts(account_ids).await
}

#[tauri::command]
pub async fn codex_local_access_clear_pool_failure(
    api_key_id: String,
    last_failure_at: i64,
) -> Result<bool, String> {
    codex_local_access::clear_local_access_pool_failure(api_key_id, last_failure_at).await
}

#[tauri::command]
pub async fn codex_local_access_rotate_api_key() -> Result<CodexLocalAccessState, String> {
    codex_local_access::rotate_local_access_api_key().await
}

#[tauri::command]
pub async fn codex_local_access_update_bound_oauth_account(
    bound_oauth_account_id: Option<String>,
    bound_oauth_quota_reserve: Option<CodexLocalAccessQuotaReserve>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_bound_oauth_account(
        bound_oauth_account_id,
        bound_oauth_quota_reserve,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_clear_stats() -> Result<CodexLocalAccessState, String> {
    codex_local_access::clear_local_access_stats().await
}

#[tauri::command]
pub async fn codex_local_access_query_request_logs(
    page: u32,
    page_size: u32,
    stats_range: Option<String>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    model_query: Option<String>,
    account_query: Option<String>,
    account_name_matches: Option<Vec<String>>,
    account_id: Option<String>,
    api_key_id: Option<String>,
    api_key_query: Option<String>,
    instance_query: Option<String>,
    session_query: Option<String>,
    gateway_mode: Option<CodexLocalAccessGatewayMode>,
    request_kind: Option<CodexLocalAccessRequestKind>,
    success: Option<bool>,
    error_category: Option<String>,
    min_total_tokens: Option<i64>,
    account_ids: Option<Vec<String>>,
    source_kind: Option<String>,
    peer_ip: Option<String>,
) -> Result<CodexLocalAccessUsageEventPage, String> {
    codex_local_access::query_local_access_usage_events(
        page,
        page_size,
        stats_range,
        start_at,
        end_at,
        model_query,
        account_query,
        account_name_matches,
        account_id,
        api_key_id,
        api_key_query,
        instance_query,
        session_query,
        gateway_mode,
        request_kind,
        success,
        error_category,
        min_total_tokens,
        account_ids,
        source_kind,
        peer_ip,
    )
    .await
}

#[tauri::command]
pub async fn codex_account_proxy_recent_requests(
    account_id: String,
) -> Result<Vec<codex_local_access::CodexAccountProxyRecentRequest>, String> {
    codex_local_access::query_recent_account_proxy_requests(account_id).await
}

#[tauri::command]
pub async fn codex_local_access_query_stats(
    start_at: i64,
    end_at: i64,
) -> Result<crate::models::codex_local_access::CodexLocalAccessStatsWindow, String> {
    codex_local_access::query_local_access_stats_window(start_at, end_at).await
}

#[tauri::command]
pub async fn codex_local_access_monthly_token_alert(
    key_id: String,
    threshold: Option<u64>,
) -> Result<codex_local_access::CodexMonthlyTokenAlert, String> {
    codex_local_access::local_access_monthly_token_alert(key_id, threshold).await
}

#[tauri::command]
pub async fn codex_local_access_query_account_window_stats(
    queries: Vec<CodexLocalAccessAccountWindowQuery>,
) -> Result<Vec<CodexLocalAccessAccountWindowStats>, String> {
    codex_local_access::query_local_access_account_window_stats(queries).await
}

#[tauri::command]
pub async fn codex_local_access_prepare_restart() -> Result<CodexLocalAccessState, String> {
    Box::pin(codex_local_access::prepare_local_access_gateway_for_restart()).await
}

#[tauri::command]
pub async fn codex_local_access_resume_after_failed_update() -> Result<(), String> {
    Box::pin(codex_local_access::resume_local_access_after_failed_update()).await
}

#[tauri::command]
pub async fn codex_local_access_restart_sidecar() -> Result<CodexLocalAccessState, String> {
    codex_local_access::restart_local_access_sidecar().await
}

#[tauri::command]
pub async fn codex_local_access_kill_port() -> Result<CodexLocalAccessPortCleanupResult, String> {
    codex_local_access::kill_local_access_port_processes().await
}

#[tauri::command]
pub async fn codex_local_access_change_random_port() -> Result<CodexLocalAccessState, String> {
    codex_local_access::change_random_local_access_port().await
}

#[tauri::command]
pub async fn codex_local_access_update_port(port: u16) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_port(port).await
}

#[tauri::command]
pub async fn codex_local_access_update_routing_strategy(
    strategy: CodexLocalAccessRoutingStrategy,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_routing_strategy(strategy).await
}

#[tauri::command]
pub async fn codex_local_access_update_custom_routing(
    rules: Vec<CodexLocalAccessCustomRoutingRule>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_custom_routing(rules).await
}

#[tauri::command]
pub async fn codex_local_access_update_account_model_rules(
    rules: Vec<CodexLocalAccessAccountModelRule>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_account_model_rules(rules).await
}

#[tauri::command]
pub async fn codex_local_access_update_account_quota_floor(
    account_id: String,
    floors: crate::models::codex_local_access::CodexLocalAccessQuotaFloors,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_account_quota_floor(account_id, floors).await
}

#[tauri::command]
pub(crate) async fn get_codex_prediction_settings() -> Result<config::prediction::Settings, String> {
    tokio::task::spawn_blocking(config::prediction::current).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn set_codex_prediction_policy(
    target: config::prediction::Target, choice: config::prediction::Choice,
) -> Result<config::prediction::Settings, String> {
    tokio::task::spawn_blocking(move || {
        let config = config::patch_user_config(|config| config.codex_pool_predictions.set(target, choice))?;
        Ok(config::prediction::Settings::from(&config))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn codex_local_access_update_account_speed(
    account_id: String,
    speed: Option<CodexAppSpeed>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_account_speed(account_id, speed).await
}

#[tauri::command]
pub async fn codex_local_access_update_account_concurrency_limit(
    account_id: String,
    max_concurrency: Option<u16>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_account_concurrency_limit(account_id, max_concurrency).await
}

use crate::models::codex_local_access::{CodexAcpLimits, CodexAcpStatus};

#[tauri::command]
pub async fn get_codex_local_access_acp_status() -> Result<CodexAcpStatus, String> {
    codex_local_access::local_access_acp_status(false).await
}

#[tauri::command]
pub async fn update_codex_local_access_acp_limits(
    limits: CodexAcpLimits,
) -> Result<CodexAcpStatus, String> {
    codex_local_access::update_local_access_acp_limits(limits).await
}

#[tauri::command]
pub async fn release_codex_local_access_acp_idle() -> Result<CodexAcpStatus, String> {
    codex_local_access::local_access_acp_status(true).await
}

#[tauri::command]
pub async fn codex_local_access_update_model_rules(
    model_aliases: Option<Vec<CodexLocalAccessModelAlias>>,
    excluded_models: Option<Vec<String>>,
    compaction_model: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_model_rules(
        model_aliases, excluded_models, compaction_model,
    ).await
}

#[tauri::command]
pub async fn codex_local_access_update_model_pricings(
    app: AppHandle,
    model_pricings: Vec<CodexLocalAccessModelPricing>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_model_pricings(app, model_pricings).await
}

#[tauri::command]
pub async fn codex_local_access_reprice_request_logs() -> Result<CodexLocalAccessState, String> {
    codex_local_access::reprice_local_access_request_logs().await
}

#[tauri::command]
pub async fn codex_local_access_update_routing_options(
    session_affinity: bool,
    session_affinity_ttl_ms: i64,
    responses_websockets_enabled: bool,
    max_retry_credentials: u16,
    max_retry_interval_ms: u64,
    disable_cooling: bool,
    immediate_sse_response: bool,
    max_concurrent_image_requests: u16,
    max_account_concurrency: u16,
    account_concurrency_wait_ms: u64,
    chat_client_tool_search: Option<bool>,
    chat_skip_old_reasoning: Option<bool>,
    session_identity_mapping_enabled: Option<bool>,
    switch_notice_mode: Option<crate::models::codex_local_access::SwitchNoticeMode>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_routing_options(
        session_affinity,
        session_affinity_ttl_ms,
        responses_websockets_enabled,
        max_retry_credentials,
        max_retry_interval_ms,
        disable_cooling,
        immediate_sse_response,
        max_concurrent_image_requests,
        max_account_concurrency,
        account_concurrency_wait_ms,
        chat_client_tool_search,
        chat_skip_old_reasoning,
        session_identity_mapping_enabled,
        switch_notice_mode,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_update_timeouts(
    timeouts: CodexLocalAccessTimeouts,
    active_timeout_preset_id: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_timeouts(timeouts, active_timeout_preset_id).await
}

#[tauri::command]
pub async fn codex_local_access_update_timeout_presets(
    timeout_presets: Vec<CodexLocalAccessTimeoutPreset>,
    active_timeout_preset_id: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_timeout_presets(
        timeout_presets,
        active_timeout_preset_id,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_update_upstream_proxy_config(
    upstream_proxy_url: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_upstream_proxy_config(upstream_proxy_url).await
}


#[tauri::command]
pub async fn codex_local_access_update_debug_logs(
    debug_logs: bool,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_debug_logs(debug_logs).await
}

#[tauri::command]
pub async fn codex_local_access_update_image_generation_main_model(
    image_generation_main_model: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_image_generation_main_model(image_generation_main_model)
        .await
}

#[tauri::command]
pub async fn codex_local_access_update_image_generation_model(
    image_generation_model: String,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_image_generation_model(image_generation_model).await
}

#[tauri::command]
pub async fn codex_local_access_update_image_generation_model_catalog(
    discovered_models: Option<Vec<String>>,
    add_model: Option<String>,
    remove_model: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_image_generation_model_catalog(
        discovered_models,
        add_model,
        remove_model,
    )
    .await
}

/// 更新 API 服务的生图转发账号池（生图请求交给所选 OAuth 账号执行）。
#[tauri::command]
pub async fn codex_local_access_update_image_generation_accounts(
    account_ids: Vec<String>,
    image_generation_account_models: Option<std::collections::HashMap<String, String>>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_image_generation_accounts_with_models(
        account_ids,
        image_generation_account_models,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_update_access_scope(
    access_scope: CodexLocalAccessScope,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_scope(access_scope).await
}

#[tauri::command]
pub async fn codex_local_access_update_client_base_url_host(
    client_base_url_host: CodexLocalAccessClientBaseUrlHost,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_client_base_url_host(client_base_url_host).await
}

#[tauri::command]
pub(crate) async fn antigravity_api_service(
    action: codex_local_access::AntigravityApiKeyAction,
) -> Result<codex_local_access::AntigravityApiServiceState, String> {
    codex_local_access::antigravity_api_service(action).await
}

#[tauri::command]
pub async fn codex_local_access_create_api_key(
    label: Option<String>,
    account_pool_id: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    match account_pool_id {
        Some(id) => codex_local_access::create_local_access_api_key_in_pool(label, id).await,
        None => codex_local_access::create_local_access_api_key(label).await,
    }
}

#[tauri::command]
pub async fn codex_local_access_save_account_pool(
    pool_id: Option<String>,
    label: String,
    account_ids: Vec<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::save_local_access_account_pool(pool_id, label, account_ids).await
}

#[tauri::command]
pub async fn codex_local_access_delete_account_pool(pool_id: String) -> Result<CodexLocalAccessState, String> {
    codex_local_access::delete_local_access_account_pool(pool_id).await
}

#[tauri::command]
pub async fn codex_local_access_detach_api_key_from_pool(key_id: String) -> Result<CodexLocalAccessState, String> {
    codex_local_access::detach_local_access_api_key_from_pool(key_id).await
}

#[tauri::command]
pub async fn codex_local_access_update_api_key(
    api_key_id: String,
    label: Option<String>,
    enabled: Option<bool>,
    model_prefix: Option<String>,
    allowed_models: Option<Vec<String>>,
    excluded_models: Option<Vec<String>>,
    token_limit: Option<u64>,
    account_ids: Option<Vec<String>>,
    inherit_account_pool: Option<bool>,
    budget: Option<crate::models::codex_local_access::CodexApiKeyBudget>,
    max_reasoning_effort: Option<String>,
    switch_notice_mode: Option<String>,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::update_local_access_api_key_with_budget(
        api_key_id,
        label,
        enabled,
        model_prefix,
        allowed_models,
        excluded_models,
        token_limit,
        account_ids,
        inherit_account_pool,
        budget,
        max_reasoning_effort,
        switch_notice_mode,
    )
    .await
}

#[tauri::command]
pub async fn codex_local_access_set_api_key_account_priority(
    api_key_id: String,
    account_id: String,
    pinned: bool,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::set_local_access_api_key_account_priority(api_key_id, account_id, pinned)
        .await
}

#[tauri::command]
pub async fn codex_local_access_rotate_named_api_key(
    api_key_id: String,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::rotate_local_access_named_api_key(api_key_id).await
}

#[tauri::command]
pub async fn codex_local_access_delete_api_key(
    api_key_id: String,
) -> Result<CodexLocalAccessState, String> {
    codex_local_access::delete_local_access_api_key(api_key_id).await
}

#[tauri::command]
pub async fn codex_local_access_set_enabled(
    enabled: bool,
) -> Result<CodexLocalAccessState, String> {
    if enabled {
        return codex_local_access::set_local_access_enabled(true).await;
    }
    // Disabling can restore the default profile's pre-takeover configuration.
    let codex_home = codex_account::get_codex_home();
    let _profile_lease =
        codex_account::try_acquire_profile_mutation_lease(&codex_home, "api-service-disable")?;
    codex_local_access::set_local_access_enabled(false).await
}

// The App stop already shuts down the selected profile's provider gateways.
// CLI keeps that profile's desktop window and only retires its old gateway.
async fn stop_managed_runtime_for_api_switch<T>(
    desktop: bool,
    stop_instance: impl std::future::Future<Output = Result<T, String>>,
    stop_gateways: impl std::future::Future<Output = ()>,
) -> Result<(), String> {
    if desktop {
        stop_instance.await?;
    } else {
        stop_gateways.await;
    }
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn api_switch_keeps_managed_cli_window_and_never_bypasses_desktop_stop_failure() {
    for desktop in [false, true] {
        let mut window_stops = 0;
        let mut gateway_only_stops = 0;
        let result = stop_managed_runtime_for_api_switch(
            desktop,
            async {
                window_stops += 1;
                Err::<(), _>("window busy".to_owned())
            },
            async { gateway_only_stops += 1 },
        ).await;
        if desktop {
            assert_eq!(result.unwrap_err(), "window busy");
            assert_eq!((window_stops, gateway_only_stops), (1, 0));
        } else {
            result.unwrap();
            assert_eq!((window_stops, gateway_only_stops), (0, 1));
        }
    }
}

async fn codex_local_access_activate_internal(
    app: AppHandle,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
    instance_id: Option<String>,
    launch_after_switch: Option<bool>,
) -> Result<CodexLocalAccessState, String> {
    let flow_started = Instant::now();
    let target_instance_id = instance_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(crate::commands::codex_instance::DEFAULT_INSTANCE_ID)
        .to_string();
    let launch_target =
        crate::commands::codex_instance::resolve_codex_instance_start_target(&target_instance_id)?;
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] codex_local_access_activate started: instance_id={}, user_data_dir={}",
        target_instance_id,
        launch_target.user_data_dir.display()
    ));
    let codex_home = launch_target.user_data_dir.clone();
    let _profile_lease =
        codex_account::try_acquire_profile_mutation_lease(&codex_home, "api-service-activate")?;
    let launch_after_switch = launch_after_switch.unwrap_or_else(|| config::get_user_config().codex_launch_on_switch);
    let desktop = launch_target.launch_mode == crate::models::InstanceLaunchMode::App;
    let service = crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID;
    let api_service_speed = tauri::async_runtime::spawn_blocking(move || {
        if launch_after_switch {
            if desktop {
                process::ensure_codex_launch_path_configured()?;
            } else {
                codex_wakeup::resolve_cli_runtime()?;
            }
        }
        codex_speed::get_api_service_app_speed_config().map(|config| config.speed)
    }).await.map_err(|error| error.to_string())??;
    let country_check = if desktop && launch_after_switch {
        crate::modules::codex_instance::preflight_egress_proxy_for_bind_account(Some(service)).await?;
        crate::modules::codex_proxy_launch_guard::preflight_launch(
            Some(&app), Some(service), &codex_home, None,
        ).await?
    } else {
        None
    };
    let oauth_id = codex_local_access::bound_oauth_account_id_for_instance_start().await?;
    if let Some(id) = oauth_id.as_deref() {
        if desktop && launch_after_switch {
            crate::modules::codex_device_restrictions::ensure_allowed(
                id, crate::modules::codex_device_restrictions::DESKTOP,
            ).await?;
        }
        let prepared = if launch_after_switch {
            codex_account::prepare_account_for_instance_launch_preflight(id).await
        } else {
            codex_account::ensure_managed_account_fresh(id).await
        };
        prepared.map_err(|error| codex_account::format_account_switch_error(id, error))?;
    }
    let mut state = codex_local_access::prepare_local_access_activation(oauth_id.as_deref()).await?;
    let current = crate::commands::codex_instance::resolve_codex_instance_start_target(&target_instance_id)?;
    if current.user_data_dir != codex_home || current.bind_account_id != launch_target.bind_account_id
        || current.launch_mode != launch_target.launch_mode
    {
        return Err("CODEX_SWITCH_BINDING_FAILED".into());
    }
    let previous_provider = codex_session_visibility::read_target_provider(&codex_home).ok();
    // 切号只处理目标实例，CLI 保留已有的桌面窗口。
    if launch_target.is_default {
        let selected = if desktop {
            crate::modules::codex_app_injection::capture_before_desktop_stop(
                &target_instance_id,
            ).await
        } else {
            None
        };
        stop_default_codex_runtime_before_auth_commit(selected, desktop, None).await?;
    } else {
        stop_managed_runtime_for_api_switch(
            desktop,
            crate::commands::codex_instance::stop_managed_instance_runtime(target_instance_id.clone()),
            codex_local_access::stop_provider_gateways_for_profile(&codex_home),
        ).await?;
    }
    let previous_credential = read_codex_launch_credential_snapshot_for_dir(
        &codex_home,
        launch_target.bind_account_id.as_deref(),
        launch_target.is_default,
    );
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] previous credential resolved: elapsed_ms={}",
        flow_started.elapsed().as_millis()
    ));
    let activate_started = Instant::now();
    codex_account::preserve_profile_oauth_before_replacement(
        &codex_home, launch_target.bind_account_id.as_deref(),
    ).await?;
    let (write, credentials_changed) = codex_account::observe_switch_auth_write(
        &codex_home,
        codex_local_access::activate_local_access_for_dir(&codex_home, &state),
    ).await;
    if !credentials_changed {
        write.as_ref().map_err(Clone::clone)?;
    }
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] activate_local_access_for_dir finished: elapsed_ms={}, total_ms={}",
        activate_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    let default_settings_started = Instant::now();
    let expected_prepared_binding = if launch_target.is_default {
        let binding = crate::modules::codex_instance::bind_default_api_service_for_launch()?;
        logger::log_info("已同步更新 Codex 默认实例为 API 服务模式");
        if let Err(e) =
            crate::modules::codex_instance::update_default_app_speed(api_service_speed.clone())
        {
            logger::log_warn(&format!("更新 Codex 默认实例 API 服务速度失败: {}", e));
        }
        Some(binding)
    } else {
        crate::modules::codex_instance::bind_instance_api_service_for_launch(
            &target_instance_id, &codex_home, launch_target.bind_account_id.as_deref(),
        )?;
        Some(service)
    };
    write?;
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] default settings update finished: elapsed_ms={}, total_ms={}",
        default_settings_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    state.project_state_deferred = crate::commands::codex_instance::profile_switch::prepare_project_state_after_switch(
        target_instance_id.clone(), codex_home.clone(), previous_provider, desktop, launch_after_switch,
    ).await;
    let speed_started = Instant::now();
    if !launch_after_switch && !crate::modules::codex_config_format::client_initializes_config(&codex_home) {
        codex_speed::write_app_speed_for_launch(&codex_home, api_service_speed.clone(), desktop)?;
    }
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] write target profile app speed finished: elapsed_ms={}, total_ms={}",
        speed_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    let index_started = Instant::now();
    if launch_target.is_default {
        let mut index = codex_account::load_account_index();
        index.current_account_id = None;
        codex_account::save_account_index(&index)?;
    } else {
        logger::log_info(&format!(
            "已保留全局当前 Codex 账号索引，非默认实例激活不影响默认实例: instance_id={}",
            target_instance_id
        ));
    }
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] account index stage finished: cleared={}, elapsed_ms={}, total_ms={}",
        launch_target.is_default,
        index_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    let repair_started = Instant::now();
    repair_codex_session_visibility_after_credential_kind_change(
        "after-api-service-activate",
        previous_credential,
        Some(CodexLaunchCredentialSnapshot {
            kind: "api".to_string(),
            source: format!(
                "target-bind:{}",
                crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID
            ),
        }),
        auto_repair_mode,
    );
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] session visibility repair stage finished: elapsed_ms={}, total_ms={}",
        repair_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    logger::log_info("API 服务启动模式下跳过 OpenCode / OpenClaw OAuth 同步");

    if launch_target.is_default {
        crate::modules::ssh_server::api_service_activated();
    }

    if launch_after_switch {
        let launch_started = Instant::now();
        #[cfg(target_os = "macos")]
        if launch_target.is_default && process::is_codex_running() {
            logger::log_info("检测到 Codex 正在运行，将按默认实例 PID 逻辑重启");
        }
        // 默认与非默认目标均继续进入 `codex_start_instance_internal`，使用与账号总览、
        // 多开实例一致的 profile 准备和客户端启动事务。
        let prepared = Some(crate::commands::codex_instance::PreparedDesktopSwitch {
            country_check, selection: None, project_state_prepared: desktop && !state.project_state_deferred,
        });
        let launch_error = match if launch_target.is_default {
            crate::commands::codex_instance::codex_start_default_with_prepared_profile(
                app.clone(),
                true,
                Some("instance-launch"),
                None,
                expected_prepared_binding,
                prepared,
            )
            .await
        } else {
            crate::commands::codex_instance::codex_start_instance_with_prepared_profile(
                app.clone(),
                target_instance_id.clone(),
                true,
                Some("instance-launch"),
                None,
                prepared,
            )
            .await
        } {
            Ok(_) => None,
            Err(e) => {
                logger::log_warn(&format!("Codex 启动失败: {}", e));

                Some(e)
            }
        };
        logger::log_info(&format!(
            "[Codex API Service Switch][Backend] selected instance launch finished: instance_id={}, elapsed_ms={}, total_ms={}",
            target_instance_id,
            launch_started.elapsed().as_millis(),
            flow_started.elapsed().as_millis()
        ));
        if let Some(error) = launch_error {
            return Err(api_service_client_launch_error(error));
        }
    } else {
        logger::log_info("本次 API 服务切换不启动 Codex App");
    }

    // The prepared CLI path builds a command and may already start a continuation.
    // A terminal failure must not replay the committed service switch on retry.
    state.terminal_launch_error = open_api_service_cli_terminal(
        &target_instance_id,
        launch_after_switch,
        desktop,
        |id, after_switch| crate::commands::codex_instance::codex_execute_instance_launch_command(
            id, None, None, Some(after_switch),
        ),
    ).await;

    let tray_started = Instant::now();
    let _ = crate::modules::tray::update_tray_menu(&app);
    logger::log_info(&format!(
        "[Codex API Service Switch][Backend] codex_local_access_activate finished: tray_elapsed_ms={}, total_ms={}",
        tray_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    Ok(state)
}

async fn open_api_service_cli_terminal<Fut>(
    instance_id: &str,
    launch_after_switch: bool,
    desktop: bool,
    execute: impl FnOnce(String, bool) -> Fut,
) -> Option<String>
where
    Fut: std::future::Future<Output = Result<Option<String>, String>>,
{
    if !launch_after_switch || desktop {
        return None;
    }
    execute(instance_id.to_owned(), true).await.err()
}

#[cfg(test)]
#[tokio::test]
async fn api_service_cli_terminal_respects_switch_intent_and_keeps_activation() {
    for (launch, desktop) in [(false, false), (false, true), (true, true)] {
        let result = open_api_service_cli_terminal("second", launch, desktop, |_, _| async {
            panic!("switch-only and desktop launches must not open a terminal")
        }).await;
        assert_eq!(result, None);
    }
    for outcome in [Ok(Some("sent".to_string())), Ok(None), Err("terminal failed".to_string())] {
        let expected = outcome.clone().err();
        let mut dispatched = false;
        let result = open_api_service_cli_terminal("second", true, false, |id, after_switch| {
            assert_eq!(id, "second");
            assert!(after_switch, "the shared dispatcher owns continuation deduplication");
            dispatched = true;
            std::future::ready(outcome)
        }).await;
        assert!(dispatched);
        assert_eq!(result, expected);
    }
}

fn api_service_client_launch_error(error: String) -> String {
    if error.starts_with("CODEX_START_CONFIRMATION_UNCERTAIN:")
        || error.starts_with("CODEX_SWITCH_AUTH_REQUIRED:")
    {
        return error;
    }
    format!("Codex API Service 已激活，但客户端启动失败: {error}")
}

#[tauri::command]
pub async fn codex_local_access_test_models() -> Result<Vec<String>, String> {
    codex_local_access::local_access_test_model_ids().await
}

#[tauri::command]
pub async fn codex_local_access_test() -> Result<CodexLocalAccessTestResult, String> {
    codex_local_access::test_local_access_with_dialog().await
}

#[tauri::command]
pub async fn codex_local_access_chat_test(
    model_id: String,
    messages: Vec<CodexLocalAccessChatMessage>,
) -> Result<CodexLocalAccessChatResult, String> {
    codex_local_access::chat_local_access_with_dialog(model_id, messages).await
}

#[tauri::command]
pub async fn codex_local_access_chat_test_stream(
    app: AppHandle,
    session_id: String,
    model_id: String,
    messages: Vec<CodexLocalAccessChatMessage>,
) -> Result<(), String> {
    codex_local_access::stream_chat_local_access_with_dialog(app, session_id, model_id, messages)
        .await
}
