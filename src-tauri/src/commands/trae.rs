use crate::modules::login_quota_refresh::{schedule, Login};
use std::collections::BTreeMap;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

use crate::models::trae::{TraeAccount, TraeOAuthStartResponse};
use crate::modules::{logger, trae_account, trae_auto_checkin, trae_oauth};

fn resolve_trae_refresh_protection_map(
    accounts: &[TraeAccount],
) -> BTreeMap<String, Option<std::path::PathBuf>> {
    trae_account::resolve_running_account_refresh_protection_map(accounts)
}

#[tauri::command]
pub async fn list_trae_accounts() -> Result<Vec<TraeAccount>, String> {
    tauri::async_runtime::spawn_blocking(trae_account::list_accounts_checked)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_trae_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || trae_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_trae_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || trae_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn import_trae_from_json(json_content: String) -> Result<Vec<TraeAccount>, String> {
    trae_account::import_from_json(&json_content)
}

#[tauri::command]
pub async fn import_trae_from_local(
    app: AppHandle,
    platform_id: Option<String>,
) -> Result<Vec<TraeAccount>, String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    match trae_account::import_from_local_for_platform(platform)? {
        Some(account) => {
            schedule(Login::Trae(platform.provider_key()), &account.id, false);
            let _ = crate::modules::tray::update_tray_menu(&app);
            Ok(vec![account])
        }
        None => Err(format!("未找到本地 {} 登录信息", platform.display_name())),
    }
}

#[tauri::command]
pub async fn trae_oauth_login_start(
    platform_id: Option<String>,
) -> Result<TraeOAuthStartResponse, String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    logger::log_info(&format!(
        "[Trae OAuth] start 命令触发: platform={}",
        platform.provider_key()
    ));
    trae_oauth::start_login(platform).await
}

#[tauri::command]
pub async fn trae_oauth_login_complete(
    app: AppHandle,
    login_id: String,
    platform_id: Option<String>,
) -> Result<TraeAccount, String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    logger::log_info(&format!(
        "[Trae OAuth] complete 命令触发: platform={}, login_id={}",
        platform.provider_key(),
        login_id
    ));

    let payload = trae_oauth::complete_login(login_id.as_str(), platform).await?;
    let account = trae_account::upsert_account(payload)?;
    schedule(Login::Trae(platform.provider_key()), &account.id, false);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub fn trae_oauth_login_cancel(
    login_id: Option<String>,
    platform_id: Option<String>,
) -> Result<(), String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    logger::log_info(&format!(
        "[Trae OAuth] cancel 命令触发: platform={}, login_id={}",
        platform.provider_key(),
        login_id.as_deref().unwrap_or("<none>")
    ));
    trae_oauth::cancel_login(login_id.as_deref(), platform)
}

#[tauri::command]
pub fn trae_oauth_submit_callback_url(
    login_id: String,
    callback_url: String,
    platform_id: Option<String>,
) -> Result<(), String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    trae_oauth::submit_callback_url(login_id.as_str(), callback_url.as_str(), platform)
}

#[tauri::command]
pub async fn export_trae_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        trae_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_trae_token(app: AppHandle, account_id: String) -> Result<TraeAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Trae Command] 手动刷新账号开始: account_id={}",
        account_id
    ));

    if let Ok(accounts) = trae_account::list_accounts_checked() {
        let protection_map = resolve_trae_refresh_protection_map(&accounts);
        if let Some(storage_path) = protection_map.get(account_id.as_str()) {
            logger::log_info(&format!(
                "[Trae Command] 命中运行中实例账号，改为仅额度刷新: account_id={}, storage_path={}",
                account_id,
                storage_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "-".to_string())
            ));
            let result = trae_account::refresh_account_usage_only_async(
                &account_id,
                storage_path.as_deref(),
            )
            .await;
            match &result {
                Ok(account) => {
                    let _ = crate::modules::tray::update_tray_menu(&app);
                    logger::log_info(&format!(
                        "[Trae Command] 仅额度刷新完成: account_id={}, email={}, elapsed={}ms",
                        account.id,
                        account.email,
                        started_at.elapsed().as_millis()
                    ));
                }
                Err(err) => {
                    logger::log_warn(&format!(
                        "[Trae Command] 仅额度刷新失败: account_id={}, elapsed={}ms, error={}",
                        account_id,
                        started_at.elapsed().as_millis(),
                        err
                    ));
                }
            }
            return result;
        }
    }

    match trae_account::refresh_account_async(&account_id).await {
        Ok(account) => {
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[Trae Command] 刷新完成: account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[Trae Command] 刷新失败: account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_trae_tokens(app: AppHandle) -> Result<i32, String> {
    let started_at = Instant::now();
    logger::log_info("[Trae Command] 批量刷新开始");

    let accounts = trae_account::list_accounts_checked()?;
    let protection_map = resolve_trae_refresh_protection_map(&accounts);
    let mut success_count = 0;

    for account in accounts {
        if let Some(storage_path) = protection_map.get(account.id.as_str()) {
            logger::log_info(&format!(
                "[Trae Command] 批量刷新命中运行中实例账号，改为仅额度刷新: account_id={}, storage_path={}",
                account.id,
                storage_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "-".to_string())
            ));
            match trae_account::refresh_account_usage_only_async(
                account.id.as_str(),
                storage_path.as_deref(),
            )
            .await
            {
                Ok(_) => {
                    success_count += 1;
                }
                Err(err) => {
                    logger::log_warn(&format!(
                        "[Trae Command] 批量仅额度刷新失败: account_id={}, error={}",
                        account.id, err
                    ));
                }
            }
            continue;
        }

        match trae_account::refresh_account_async(account.id.as_str()).await {
            Ok(_) => {
                success_count += 1;
            }
            Err(err) => {
                logger::log_warn(&format!(
                    "[Trae Command] 批量刷新失败: account_id={}, error={}",
                    account.id, err
                ));
            }
        }
    }

    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "[Trae Command] 批量刷新完成: success={}, elapsed={}ms",
        success_count,
        started_at.elapsed().as_millis()
    ));
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn refresh_trae_tokens_for_platform(
    app: AppHandle,
    platform_id: Option<String>,
) -> Result<i32, String> {
    let started_at = Instant::now();
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    logger::log_info(&format!(
        "[Trae Command] platform batch refresh start: platform={}",
        platform.provider_key()
    ));

    let results = trae_account::refresh_tokens_for_platform(platform).await?;
    let success_count = results.iter().filter(|(_, result)| result.is_ok()).count();
    for (account_id, result) in results {
        if let Err(err) = result {
            logger::log_warn(&format!(
                "[Trae Command] platform batch refresh failed: platform={}, account_id={}, error={}",
                platform.provider_key(),
                account_id,
                err
            ));
        }
    }

    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "[Trae Command] platform batch refresh done: platform={}, success={}, elapsed={}ms",
        platform.provider_key(),
        success_count,
        started_at.elapsed().as_millis()
    ));
    Ok(success_count as i32)
}

#[tauri::command]
pub fn add_trae_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<TraeAccount, String> {
    let payload = crate::models::trae::TraeImportPayload {
        email: "unknown".to_string(),
        user_id: None,
        nickname: None,
        access_token,
        refresh_token: None,
        token_type: None,
        expires_at: None,
        plan_type: None,
        plan_reset_at: None,
        trae_auth_raw: None,
        trae_profile_raw: None,
        trae_entitlement_raw: None,
        trae_usage_raw: None,
        trae_server_raw: None,
        trae_usertag_raw: None,
        status: None,
        status_reason: None,
    };
    let account = trae_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_trae_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<TraeAccount, String> {
    trae_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_trae_accounts_index_path() -> Result<String, String> {
    trae_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn inject_trae_account(
    app: AppHandle,
    account_id: String,
    platform_id: Option<String>,
) -> Result<String, String> {
    switch_trae(app, account_id, platform_id, false).await
}

pub(crate) async fn switch_trae(
    app: AppHandle,
    account_id: String,
    platform_id: Option<String>,
    require_binding: bool,
) -> Result<String, String> {
    let platform = trae_account::TraePlatformKind::parse(platform_id.as_deref())?;
    let platform_key = platform.provider_key();
    let platform_label = platform.display_name();
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Trae Switch] 开始切换账号: platform={}, account_id={}",
        platform_key, account_id
    ));

    let target_id = account_id.clone();
    let account = tauri::async_runtime::spawn_blocking(move || trae_account::load_account(&target_id))
        .await.map_err(|error| error.to_string())?
        .ok_or_else(|| format!("Trae account not found: {}", account_id))?;
    // 官方客户端仍在运行时先确认是否可轮换，失败保留原有的本地凭据切号行为。
    let launch = crate::modules::platform_account_proxy::PreparedLaunch::prepare(
        platform_key, Some(&account_id),
    ).await?;
    let refresh_warning = trae_account::launch::prepare_for_launch(&account_id).await.err();
    if let Some(error) = &refresh_warning {
        logger::log_warn(&format!(
            "[Trae Switch] 切号前续期失败，继续用本地缓存注入: account_id={account_id}, error={error}"
        ));
    }

    let stopped = tokio::task::spawn_blocking(move || {
        crate::modules::process::close_trae_platform_default(platform_key, 20)
    }).await.map_err(|error| error.to_string())?;
    if let Err(err) = stopped {
        logger::log_warn(&format!(
            "[Trae Switch] 关闭 {} 旧进程失败，切号中止: {}",
            platform_label, err
        ));
        return Err(format!(
            "{} 正在运行且未能正常关闭（{}）。请先关闭 {} 后重试切号。",
            platform_label, err, platform_label
        ));
    }

    crate::modules::provider_current_state::set_current_account_id(
        platform_key,
        Some(account_id.as_str()),
    )?;

    let launch_warning = {
        let settings = match crate::modules::trae_instance::update_default_settings_for_platform(
            platform,
            Some(Some(account_id.clone())),
            None,
            Some(false),
        ) {
            Ok(settings) => settings,
            Err(error) if require_binding => return Err(error),
            Err(error) => {
                logger::log_warn(&format!("更新 {platform_label} 默认实例绑定账号失败: {error}"));
                let mut settings = crate::modules::trae_instance::load_default_settings_for_platform(platform)?;
                settings.bind_account_id = Some(account_id.clone());
                settings
            }
        };

        match super::trae_instance::start_prepared_default(platform, settings, launch).await {
            Ok(_) => None,
            Err(err) => {
                if err.starts_with("APP_PATH_MISSING_AFTER_SWITCH:")
                    || err.contains("启动 Trae 失败")
                    || (err.contains("启动 ") && err.contains("失败"))
                {
                    logger::log_warn(&format!("{} 默认实例启动失败: {}", platform_label, err));
                    if err.starts_with("APP_PATH_MISSING_AFTER_SWITCH:") {
                        let _ = app.emit(
                            "app:path_missing",
                            serde_json::json!({ "app": platform_key, "retry": { "kind": "launchOnly" } }),
                        );
                    }
                    Some(err)
                } else {
                    return Err(err);
                }
            }
        }
    };

    let _ = crate::modules::tray::update_tray_menu(&app);
    let refresh_note = refresh_warning
        .as_ref()
        .map(|err| {
            if err.contains("会话已过期") || err.contains("未认证") || err.contains("ExchangeToken")
            {
                "Token 已过期，已用本地缓存切号；若 Trae 仍未登录请在客户端重新登录".to_string()
            } else {
                format!("切号前刷新失败：{}", err)
            }
        })
        .unwrap_or_default();

    if let Some(err) = launch_warning {
        logger::log_warn(&format!(
            "[Trae Switch] 切号完成但启动失败: platform={}, account_id={}, email={}, elapsed={}ms, error={}, refresh={:?}",
            platform_key,
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err,
            refresh_warning
        ));
        let mut msg = format!("切换完成，但 {} 启动失败: {}", platform_label, err);
        if !refresh_note.is_empty() {
            msg.push_str("；");
            msg.push_str(&refresh_note);
        }
        Ok(msg)
    } else {
        logger::log_info(&format!(
            "[Trae Switch] 切号成功: platform={}, account_id={}, email={}, elapsed={}ms, refresh={:?}",
            platform_key,
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            refresh_warning
        ));
        let mut msg = format!("切换完成: {}", account.email);
        if !refresh_note.is_empty() {
            msg.push_str("；");
            msg.push_str(&refresh_note);
        }
        Ok(msg)
    }
}

// ============ 签到功能命令 ============

/// 获取 Trae 账号的今日签到状态
#[tauri::command]
pub async fn get_trae_checkin_status(
    account_id: String,
) -> Result<trae_account::CheckinStatusResult, String> {
    let device_id = trae_auto_checkin::ensure_device_id_persisted(account_id.clone()).await?;
    trae_account::get_trae_checkin_status(&account_id, &device_id).await
}

/// 领取 Trae 账号的今日签到积分
#[tauri::command]
pub async fn claim_trae_checkin(
    account_id: String,
) -> Result<trae_account::CheckinStatusResult, String> {
    let device_id = trae_auto_checkin::ensure_device_id_persisted(account_id.clone()).await?;
    trae_account::claim_trae_checkin(&account_id, &device_id).await
}

// ============ 自动签到命令 ============

#[tauri::command]
pub async fn get_trae_auto_checkin_config() -> Result<trae_auto_checkin::TraeAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(trae_auto_checkin::get_config_checked)
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn migrate_trae_auto_checkin_config(
    legacy_config: trae_auto_checkin::TraeAutoCheckinConfig,
) -> Result<trae_auto_checkin::TraeAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        trae_auto_checkin::migrate_config_if_missing(&legacy_config)
    })
    .await
    .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn save_trae_auto_checkin_config(
    config: trae_auto_checkin::TraeAutoCheckinConfig,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || trae_auto_checkin::save_config(&config))
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn get_trae_auto_checkin_logs(
    retry: Option<bool>,
) -> Result<
    crate::modules::wakeup_history_store::HistoryRead<
        crate::modules::trae_auto_checkin::TraeAutoCheckinLogRecord,
    >,
    String,
> {
    tauri::async_runtime::spawn_blocking(move || {
        trae_auto_checkin::get_logs_checked(retry.unwrap_or(false))
    })
    .await
    .map_err(|error| format!("签到历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn clear_trae_auto_checkin_logs() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(trae_auto_checkin::clear_logs)
        .await
        .map_err(|error| format!("签到历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn run_trae_auto_checkin_now(app: AppHandle, force: bool) -> Result<String, String> {
    trae_auto_checkin::run_trae_auto_checkin_cycle_if_needed(&app, force).await
}
