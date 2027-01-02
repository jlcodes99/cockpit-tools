use std::time::Instant;

use crate::modules::codebuddy_cn_oauth;
use tauri::{AppHandle, Emitter};

use crate::models::workbuddy::{WorkbuddyAccount, WorkbuddyOAuthStartResponse};
use crate::modules::{config, logger, process, workbuddy_account, workbuddy_oauth};

use crate::modules::login_quota_refresh::{schedule, Login};

#[tauri::command]
pub async fn list_workbuddy_accounts() -> Result<Vec<WorkbuddyAccount>, String> {
    tokio::task::spawn_blocking(workbuddy_account::list_accounts_checked)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_workbuddy_cli_credit_status(
) -> Result<Vec<crate::models::codex_local_access::WorkbuddyCliCreditRow>, String> {
    tokio::task::spawn_blocking(crate::modules::codex_native_api::workbuddy_cli::credits::rows)
        .await.map_err(|_| "WORKBUDDY_CLI_STATUS_UNAVAILABLE".to_string())
}

#[tauri::command]
pub async fn refresh_workbuddy_cli_credits(
    member_id: String,
) -> Result<crate::models::codex_local_access::WorkbuddyCliCreditRow, String> {
    crate::modules::codex_native_api::workbuddy_cli::credits::manual(member_id).await
}

#[tauri::command]
pub async fn get_workbuddy_credit_packages(
    account_id: String,
    package_codes: Vec<String>,
    expired: bool,
    page: u32,
    locale: String,
) -> Result<serde_json::Value, String> {
    let account = load_billing_account(account_id).await?;
    workbuddy_oauth::fetch_credit_packages(&account, &package_codes, expired, page, &locale).await
}

#[tauri::command]
pub async fn get_workbuddy_recent_credit_usage(
    account_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let account = load_billing_account(account_id).await?;
    workbuddy_oauth::fetch_recent_credit_usage(&account).await
}

async fn load_billing_account(account_id: String) -> Result<WorkbuddyAccount, String> {
    tauri::async_runtime::spawn_blocking(move || workbuddy_account::load_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "WORKBUDDY_ACCOUNT_NOT_FOUND".to_string())
}

#[tauri::command]
pub async fn delete_workbuddy_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || workbuddy_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_workbuddy_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || workbuddy_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_workbuddy_from_json(
    json_content: String,
    webview: tauri::Webview,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<Vec<WorkbuddyAccount>, String> {
    workbuddy_account::import_from_json(json_content, progress.map(|id| id.channel_on(webview)))
        .await
}

#[tauri::command]
pub async fn import_workbuddy_from_local(app: AppHandle) -> Result<Vec<WorkbuddyAccount>, String> {
    let local_payload =
        tauri::async_runtime::spawn_blocking(workbuddy_account::import_payload_from_local_prepared)
            .await
            .map_err(|error| format!("WorkBuddy 本机导入后台任务失败: {}", error))??;
    let mut local_payload = match local_payload {
        Some(payload) => payload,
        None => return Err("未在本机 WorkBuddy 客户端中找到登录信息".to_string()),
    };

    match workbuddy_oauth::build_login_from_token(&local_payload.access_token).await {
        Ok(mut payload) => {
            if payload.uid.is_none() {
                payload.uid = local_payload.uid.clone();
            }
            if payload
                .enterprise_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
            {
                payload.enterprise_id = local_payload.enterprise_id.clone();
                payload.enterprise_name = local_payload.enterprise_name.clone();
            }
            if payload.nickname.is_none() {
                payload.nickname = local_payload.nickname.clone();
            }
            if payload.refresh_token.is_none() {
                payload.refresh_token = local_payload.refresh_token.clone();
            }
            if payload.domain.is_none() {
                payload.domain = local_payload.domain.clone();
            }
            if payload.token_type.is_none() {
                payload.token_type = local_payload.token_type.clone();
            }
            if payload.expires_at.is_none() {
                payload.expires_at = local_payload.expires_at;
            }
            if payload.auth_raw.is_none() {
                payload.auth_raw = local_payload.auth_raw.clone();
            }
            if payload.profile_raw.is_none() {
                payload.profile_raw = local_payload.profile_raw.clone();
            }
            if payload.email.trim().is_empty() || payload.email == "unknown" {
                payload.email = local_payload.email.clone();
            }
            local_payload = payload;
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[WorkBuddy Import Local] 拉取账号资料失败，将保留本地导入结果：{}",
                err
            ));
        }
    }

    // A shared token is not proof of identity. Only the binding-aware
    // maintenance task may retire a duplicate after importing the account.
    let account = tauri::async_runtime::spawn_blocking(move || {
        workbuddy_account::upsert_account(local_payload)
    })
    .await
    .map_err(|error| error.to_string())??;

    schedule(Login::Workbuddy, &account.id, false);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(vec![account])
}

#[tauri::command]
pub async fn export_workbuddy_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        workbuddy_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_workbuddy_token(
    app: AppHandle,
    account_id: String,
) -> Result<WorkbuddyAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[WorkBuddy Command] 手动刷新账号开始：account_id={}",
        account_id
    ));

    match workbuddy_account::refresh_account_token(&account_id).await {
        Ok(account) => {
            if let Err(e) = workbuddy_account::run_quota_alert_if_needed() {
                logger::log_warn(&format!("[QuotaAlert][WorkBuddy] 预警检查失败：{}", e));
            }
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[WorkBuddy Command] 手动刷新账号完成：account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[WorkBuddy Command] 手动刷新账号失败：account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_workbuddy_tokens(
    app: AppHandle,
    automatic: Option<bool>,
    account_id: Option<String>,
) -> Result<i32, String> {
    let automatic = automatic.unwrap_or(false);
    let current_only = account_id.is_some();
    let started_at = Instant::now();
    logger::log_info(&format!("[WorkBuddy Command] refresh automatic={automatic} current_only={current_only}"));

    let results = workbuddy_account::refresh_all_tokens(automatic, account_id).await?;
    let success_count = results.iter().filter(|(_, item)| item.is_ok()).count();
    let failed_count = results.len().saturating_sub(success_count);

    logger::log_info(&format!(
        "[WorkBuddy Command] refresh automatic={automatic} current_only={current_only} success={}, failed={}, elapsed={}ms",
        success_count,
        failed_count,
        started_at.elapsed().as_millis()
    ));

    if success_count > 0 {
        if let Err(e) = workbuddy_account::run_quota_alert_if_needed() {
            logger::log_warn(&format!(
                "[QuotaAlert][WorkBuddy] 全量刷新后预警检查失败：{}",
                e
            ));
        }
    }

    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn workbuddy_oauth_login_start() -> Result<WorkbuddyOAuthStartResponse, String> {
    logger::log_info("WorkBuddy OAuth start 命令触发");
    workbuddy_oauth::start_login().await
}

#[tauri::command]
pub async fn workbuddy_oauth_login_complete(
    app: AppHandle,
    login_id: String,
    reauth_account_id: Option<String>,
) -> Result<WorkbuddyAccount, String> {
    logger::log_info(&format!(
        "WorkBuddy OAuth complete 命令触发：login_id={}",
        login_id
    ));

    let result: Result<WorkbuddyAccount, String> = async {
        let payload = workbuddy_oauth::complete_login(&login_id).await?;
        let account =
            workbuddy_account::upsert_account_with_target(payload, reauth_account_id.as_deref())?;
        Ok(account)
    }
    .await;

    if let Err(err) = workbuddy_oauth::clear_pending_oauth_login(&login_id) {
        logger::log_warn(&format!(
            "[WorkBuddy OAuth] 清理待处理登录状态失败：login_id={}, error={}",
            login_id, err
        ));
    }

    let account = result?;
    schedule(Login::Workbuddy, &account.id, true);
    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "WorkBuddy OAuth complete 成功：account_id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

#[tauri::command]
pub fn workbuddy_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "WorkBuddy OAuth cancel 命令触发：login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    workbuddy_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub async fn add_workbuddy_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<WorkbuddyAccount, String> {
    let payload = workbuddy_oauth::build_login_from_token(&access_token).await?;
    let account = workbuddy_account::upsert_account(payload)?;
    schedule(Login::Workbuddy, &account.id, false);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_workbuddy_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<WorkbuddyAccount, String> {
    workbuddy_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_workbuddy_accounts_index_path() -> Result<String, String> {
    workbuddy_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn inject_workbuddy_to_vscode(
    app: AppHandle,
    account_id: String,
) -> Result<String, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[WorkBuddy Switch] 开始切换账号：account_id={}",
        account_id
    ));

    let account = workbuddy_account::load_account(&account_id)
        .ok_or_else(|| format!("WorkBuddy account not found: {}", account_id))?;

    let launch_warning = match super::workbuddy_instance::start_workbuddy_instance_with_account(
        "__default__",
        Some(&account_id),
    )
    .await
    {
        Ok(_) => None,
        Err(err) => {
            if let Some(path) = err.strip_prefix(process::WORKBUDDY_NODE_PATH_PREFIX) {
                let _ = app.emit(
                    "app:path_missing",
                    serde_json::json!({
                        "app": "workbuddy",
                        "invalidWorkbuddyPath": path,
                        "retry": { "kind": "switchAccount", "accountId": account_id }
                    }),
                );
                return Err(process::format_workbuddy_app_path_error(
                    err,
                    &config::get_user_config().language,
                ));
            }
            if err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("启动 WorkBuddy 失败") {
                logger::log_warn(&format!("WorkBuddy 默认实例启动失败：{}", err));
                // 保持既有行为：即使应用路径异常，认证切换仍然落盘。由于此时无法
                // 确认官方进程已退出，不在这里执行可能较慢的会话目录合并。
                let account_to_write = account.clone();
                let write_result = tauri::async_runtime::spawn_blocking(move || {
                    workbuddy_account::write_account_to_default_client(&account_to_write)?;
                    crate::modules::provider_current_state::record_switch_time(
                        "WorkBuddy", &account_to_write.id, workbuddy_account::touch_last_used,
                    );
                    Ok::<_, String>(())
                })
                .await
                .map_err(|error| format!("WorkBuddy 账号切换后台任务失败: {}", error));
                if err.starts_with("APP_PATH_NOT_FOUND:") {
                    let _ = app.emit(
                        "app:path_missing",
                        serde_json::json!({ "app": "workbuddy", "retry": { "kind": "default" } }),
                    );
                }
                write_result??;
                Some(err)
            } else {
                return Err(err);
            }
        }
    };

    if let Err(err) = crate::modules::workbuddy_instance::update_default_settings(
        Some(Some(account_id.clone())),
        None,
        Some(false),
    ) {
        logger::log_warn(&format!("更新 WorkBuddy 默认实例绑定账号失败：{}", err));
    }
    crate::modules::provider_current_state::set_current_account_id(
        "workbuddy",
        Some(account_id.as_str()),
    )?;
    let _ = crate::modules::tray::update_tray_menu(&app);

    if let Some(err) = launch_warning {
        logger::log_warn(&format!(
            "[WorkBuddy Switch] 切号完成但启动失败：account_id={}, email={}, elapsed={}ms, error={}",
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err
        ));
        Ok(format!("切换完成，但 WorkBuddy 启动失败：{}", err))
    } else {
        logger::log_info(&format!(
            "[WorkBuddy Switch] 切号成功：account_id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(format!("切换完成：{}", account.email))
    }
}

#[tauri::command]
pub async fn sync_workbuddy_to_codebuddy_cn(app: AppHandle) -> Result<i32, String> {
    let started_at = Instant::now();
    logger::log_info("[WorkBuddy -> CodeBuddy CN] 开始同步账号");

    let synced_count = workbuddy_account::sync_accounts_to_codebuddy_cn()?;

    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "[WorkBuddy -> CodeBuddy CN] 同步完成: count={}, elapsed={}ms",
        synced_count,
        started_at.elapsed().as_millis()
    ));

    Ok(synced_count as i32)
}

#[tauri::command]
pub async fn get_checkin_status_workbuddy(
    account_id: String,
) -> Result<crate::modules::codebuddy_cn_oauth::CheckinStatusResponse, String> {
    let account = workbuddy_account::load_account(&account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;

    codebuddy_cn_oauth::get_checkin_status(
        &account.access_token,
        account.uid.as_deref(),
        account.enterprise_id.as_deref(),
        account.domain.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn checkin_workbuddy(
    app: AppHandle,
    account_id: String,
) -> Result<crate::modules::codebuddy_cn_oauth::CheckinResponse, String> {
    use std::time::Instant;

    let started_at = Instant::now();
    logger::log_info(&format!(
        "[WorkBuddy Checkin] 执行签到开始: account_id={}",
        account_id
    ));

    let account = workbuddy_account::load_account(&account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;

    let response = codebuddy_cn_oauth::perform_checkin(
        &account.access_token,
        account.uid.as_deref(),
        account.enterprise_id.as_deref(),
        account.domain.as_deref(),
    )
    .await?;

    if response.success {
        let now = chrono::Utc::now().timestamp();
        let streak = response
            .streak_days
            .and_then(|value| i32::try_from(value).ok())
            .unwrap_or_else(|| account.checkin_streak.unwrap_or(0).saturating_add(1));
        let reward = response.reward.clone().or_else(|| {
            response
                .credit
                .map(|credit| serde_json::json!({ "credit": credit }))
        });
        workbuddy_account::update_checkin_info(&account_id, Some(now), streak, reward.clone())
            .map_err(|e| {
                logger::log_warn(&format!(
                    "[WorkBuddy Checkin] 更新签到信息失败: account_id={}, error={}",
                    account_id, e
                ));
                format!("签到成功但更新状态失败: {}", e)
            })?;

        let _ = crate::modules::tray::update_tray_menu(&app);
        let _ = app.emit(
            "workbuddy:checkin_completed",
            serde_json::json!({
                "accountId": account_id,
                "success": true,
                "reward": reward,
                "credit": response.credit,
                "streakDays": response.streak_days,
                "isStreakDay": response.is_streak_day,
                "streak": streak,
            }),
        );
    }

    logger::log_info(&format!(
        "[WorkBuddy Checkin] 执行签到完成: account_id={}, success={}, elapsed={}ms",
        account_id,
        response.success,
        started_at.elapsed().as_millis()
    ));

    Ok(response)
}

#[tauri::command]
pub async fn get_workbuddy_auto_checkin_config(
) -> Result<crate::modules::workbuddy_auto_checkin::WorkbuddyAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(crate::modules::workbuddy_auto_checkin::get_config_checked)
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn migrate_workbuddy_auto_checkin_config(
    legacy_config: crate::modules::workbuddy_auto_checkin::WorkbuddyAutoCheckinConfig,
) -> Result<crate::modules::workbuddy_auto_checkin::WorkbuddyAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::workbuddy_auto_checkin::migrate_config_if_missing(&legacy_config)
    })
    .await
    .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn save_workbuddy_auto_checkin_config(
    config: crate::modules::workbuddy_auto_checkin::WorkbuddyAutoCheckinConfig,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::modules::workbuddy_auto_checkin::save_config(&config))
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn stage_workbuddy_auto_checkin_legacy_logs(snapshot: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::workbuddy_auto_checkin::stage_legacy_webview_logs(&snapshot)
    })
    .await
    .map_err(|error| format!("签到历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn get_workbuddy_auto_checkin_logs(
    retry: Option<bool>,
) -> Result<
    crate::modules::wakeup_history_store::HistoryRead<
        crate::modules::workbuddy_auto_checkin::WorkbuddyAutoCheckinLogRecord,
    >,
    String,
> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::workbuddy_auto_checkin::get_logs_checked(retry.unwrap_or(false))
    })
    .await
    .map_err(|error| format!("签到历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn clear_workbuddy_auto_checkin_logs() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(crate::modules::workbuddy_auto_checkin::clear_logs)
        .await
        .map_err(|error| format!("签到历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn run_workbuddy_auto_checkin_now(
    app: AppHandle,
    force: Option<bool>,
) -> Result<String, String> {
    crate::modules::workbuddy_auto_checkin::run_workbuddy_auto_checkin_cycle_if_needed(
        &app,
        force.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub async fn probe_workbuddy_model(
    account_id: String,
    model: String,
    keep_conversation: Option<bool>,
) -> Result<crate::modules::workbuddy_model_probe::WorkbuddyModelProbeResult, String> {
    let account = load_billing_account(account_id).await?;
    crate::modules::workbuddy_model_probe::probe_model(&account, &model, keep_conversation.unwrap_or(false)).await
}

#[tauri::command]
pub async fn fetch_workbuddy_cloud_models(
    account_id: String,
) -> Result<Vec<crate::modules::workbuddy_model_probe::WorkbuddyCloudModel>, String> {
    let account = load_billing_account(account_id).await?;
    crate::modules::workbuddy_model_probe::fetch_cloud_models(&account).await
}

async fn load_codebuddy_cn_probe_account(
    account_id: String,
) -> Result<crate::models::codebuddy::CodebuddyAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::codebuddy_cn_account::load_account(&account_id)
    })
    .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "WORKBUDDY_ACCOUNT_NOT_FOUND".to_string())
}

#[tauri::command]
pub async fn fetch_buddy_model_free_quota(
    platform: String,
    account_id: String,
    model: String,
) -> Result<Option<crate::modules::workbuddy_model_probe::ModelFreeQuota>, String> {
    use crate::modules::workbuddy_model_probe::{fetch_model_free_quota, ProbeAccount};
    match platform.as_str() {
        "workbuddy" => {
            let account = load_billing_account(account_id).await?;
            fetch_model_free_quota(ProbeAccount::from_workbuddy(&account), &model).await
        }
        "codebuddy_cn" => {
            let account = load_codebuddy_cn_probe_account(account_id).await?;
            fetch_model_free_quota(ProbeAccount::from_codebuddy(&account), &model).await
        }
        _ => Err("WORKBUDDY_PROBE_INVALID_PLATFORM".into()),
    }
}

#[tauri::command]
pub async fn probe_codebuddy_cn_model(
    account_id: String,
    model: String,
    keep_conversation: Option<bool>,
) -> Result<crate::modules::workbuddy_model_probe::WorkbuddyModelProbeResult, String> {
    let account = load_codebuddy_cn_probe_account(account_id).await?;
    crate::modules::workbuddy_model_probe::probe_cn_model(
        &account,
        &model,
        keep_conversation.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub async fn fetch_codebuddy_cn_cloud_models(
    account_id: String,
) -> Result<Vec<crate::modules::workbuddy_model_probe::WorkbuddyCloudModel>, String> {
    let account = load_codebuddy_cn_probe_account(account_id).await?;
    crate::modules::workbuddy_model_probe::fetch_cn_cloud_models(&account).await
}
