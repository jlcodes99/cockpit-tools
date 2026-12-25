use std::time::Instant;

use tauri::{AppHandle, Emitter};

use crate::models::codebuddy::{CodebuddyAccount, CodebuddyOAuthStartResponse};
use crate::modules::{codebuddy_account, codebuddy_oauth, logger};

use crate::modules::login_quota_refresh::{schedule, Login};

#[tauri::command]
pub async fn list_codebuddy_accounts() -> Result<Vec<CodebuddyAccount>, String> {
    tokio::task::spawn_blocking(codebuddy_account::list_accounts_checked)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_codebuddy_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || codebuddy_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_codebuddy_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || codebuddy_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_codebuddy_from_json(
    json_content: String,
    webview: tauri::Webview,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<Vec<CodebuddyAccount>, String> {
    codebuddy_account::import_from_json(json_content, progress.map(|id| id.channel_on(webview)))
        .await
}

#[tauri::command]
pub async fn import_codebuddy_from_local(app: AppHandle) -> Result<Vec<CodebuddyAccount>, String> {
    let payload =
        tauri::async_runtime::spawn_blocking(codebuddy_account::import_payload_from_local)
            .await
            .map_err(|error| error.to_string())??;
    let mut local_payload = match payload {
        Some(payload) => payload,
        None => return Err("未在本机 CodeBuddy 客户端中找到登录信息".to_string()),
    };

    match codebuddy_oauth::build_payload_from_token(&local_payload.access_token).await {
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
                "[CodeBuddy Import Local] 拉取账号资料失败，将保留本地导入结果: {}",
                err
            ));
        }
    }

    // A shared token is not proof of identity. Only the binding-aware
    // maintenance task may retire a duplicate after importing the account.
    let account = tauri::async_runtime::spawn_blocking(move || {
        codebuddy_account::upsert_account(local_payload)
    })
    .await
    .map_err(|error| error.to_string())??;

    schedule(Login::Codebuddy, &account.id, false);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(vec![account])
}

#[tauri::command]
pub async fn export_codebuddy_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        codebuddy_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_codebuddy_token(
    app: AppHandle,
    account_id: String,
) -> Result<CodebuddyAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[CodeBuddy Command] 手动刷新账号开始: account_id={}",
        account_id
    ));

    match codebuddy_account::refresh_account_token(&account_id).await {
        Ok(account) => {
            if let Err(e) = codebuddy_account::run_quota_alert_if_needed() {
                logger::log_warn(&format!("[QuotaAlert][CodeBuddy] 预警检查失败: {}", e));
            }
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[CodeBuddy Command] 手动刷新账号完成: account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[CodeBuddy Command] 手动刷新账号失败: account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_codebuddy_tokens(
    app: AppHandle,
    automatic: Option<bool>,
    account_id: Option<String>,
) -> Result<i32, String> {
    let started_at = Instant::now();
    let automatic = automatic.unwrap_or(false);
    logger::log_info(&format!("[CodeBuddy Command] 刷新开始: automatic={automatic}"));

    let results = codebuddy_account::refresh_all_tokens(automatic, account_id.as_deref()).await?;
    if let (Some(_), Some((_, Err(error)))) = (account_id, results.first()) {
        return Err(error.clone());
    }
    let success_count = results.iter().filter(|(_, item)| item.is_ok()).count();
    let failed_count = results.len().saturating_sub(success_count);

    logger::log_info(&format!(
        "[CodeBuddy Command] 刷新完成: success={}, failed={}, elapsed={}ms",
        success_count,
        failed_count,
        started_at.elapsed().as_millis()
    ));

    if success_count > 0 {
        if let Err(e) = codebuddy_account::run_quota_alert_if_needed() {
            logger::log_warn(&format!(
                "[QuotaAlert][CodeBuddy] 全量刷新后预警检查失败: {}",
                e
            ));
        }
    }

    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn codebuddy_oauth_login_start() -> Result<CodebuddyOAuthStartResponse, String> {
    logger::log_info("CodeBuddy OAuth start 命令触发");
    codebuddy_oauth::start_login().await
}

#[tauri::command]
pub async fn codebuddy_oauth_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<CodebuddyAccount, String> {
    logger::log_info(&format!(
        "CodeBuddy OAuth complete 命令触发: login_id={}",
        login_id
    ));

    let result: Result<CodebuddyAccount, String> = async {
        let payload = codebuddy_oauth::complete_login(&login_id).await?;
        let account = codebuddy_account::upsert_account(payload)?;
        Ok(account)
    }
    .await;

    if let Err(err) = codebuddy_oauth::clear_pending_oauth_login(&login_id) {
        logger::log_warn(&format!(
            "[CodeBuddy OAuth] 清理待处理登录状态失败: login_id={}, error={}",
            login_id, err
        ));
    }

    let account = result?;
    schedule(Login::Codebuddy, &account.id, true);
    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "CodeBuddy OAuth complete 成功: account_id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

#[tauri::command]
pub fn codebuddy_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "CodeBuddy OAuth cancel 命令触发: login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    codebuddy_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub async fn add_codebuddy_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<CodebuddyAccount, String> {
    let payload = codebuddy_oauth::build_payload_from_token(&access_token).await?;
    let account = codebuddy_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_codebuddy_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<CodebuddyAccount, String> {
    codebuddy_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_codebuddy_accounts_index_path() -> Result<String, String> {
    codebuddy_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn inject_codebuddy_to_vscode(
    app: AppHandle,
    account_id: String,
    inline_path_recovery: Option<bool>,
) -> Result<String, String> {
    let inline_path_recovery = inline_path_recovery.unwrap_or(false);
    if inline_path_recovery {
        tokio::task::spawn_blocking(crate::modules::process::ensure_codebuddy_launch_path_configured)
            .await
            .map_err(|error| error.to_string())??;
    }
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[CodeBuddy Switch] 开始切换账号: account_id={}",
        account_id
    ));

    let account = codebuddy_account::load_account(&account_id)
        .ok_or_else(|| format!("CodeBuddy account not found: {}", account_id))?;

    let launch = crate::modules::platform_account_proxy::PreparedLaunch::prepare("codebuddy", Some(&account_id)).await?;
    crate::modules::codebuddy_instance::update_default_settings(
        Some(Some(account_id.clone())),
        None,
        Some(false),
    )?;

    let launch_warning =
        match crate::commands::codebuddy_instance::codebuddy_switch_default_account_and_start(launch)
            .await
        {
            Ok(_) => None,
            Err(err) => {
                if err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("启动 CodeBuddy 失败")
                {
                    logger::log_warn(&format!("CodeBuddy 默认实例启动失败: {}", err));
                    if !inline_path_recovery && err.contains("APP_PATH_NOT_FOUND:") {
                        let _ = app.emit(
                            "app:path_missing",
                            serde_json::json!({ "app": "codebuddy", "retry": { "kind": "launchOnly" } }),
                        );
                    }
                    Some(err)
                } else {
                    return Err(err);
                }
            }
        };

    crate::modules::provider_current_state::set_current_account_id(
        "codebuddy",
        Some(account_id.as_str()),
    )?;

    // Commit CLI pointer & default login state only AFTER Cockpit's authoritative switch succeeds,
    // and execute file I/O off the async runtime thread.
    let cli_account = account.clone();
    if let Ok(Err(error)) = tauri::async_runtime::spawn_blocking(move || {
        crate::modules::codebuddy_cli::select_default_cli_account(
            &cli_account,
            crate::modules::codebuddy_cli::Region::International,
        )
    })
    .await
    {
        logger::log_warn(&format!(
            "[CodeBuddy Switch] 同步 CLI 默认登录态失败: {}",
            error
        ));
    }

    let _ = crate::modules::tray::update_tray_menu(&app);

    if let Some(err) = launch_warning {
        logger::log_warn(&format!(
            "[CodeBuddy Switch] 切号完成但启动失败: account_id={}, email={}, elapsed={}ms, error={}",
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err
        ));
        if inline_path_recovery {
            Err(err)
        } else {
            Ok(format!("切换完成，但 CodeBuddy 启动失败: {}", err))
        }
    } else {
        logger::log_info(&format!(
            "[CodeBuddy Switch] 切号成功: account_id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(format!("切换完成: {}", account.email))
    }
}
