use tauri::Emitter;

use crate::models::minimax_code::{MinimaxCodeAccount, MinimaxCodeOAuthStartResponse};
use crate::modules::{
    logger, minimax_code_account, minimax_code_api, minimax_code_auto_checkin, minimax_code_oauth,
};

#[tauri::command]
pub async fn list_minimax_code_accounts() -> Result<Vec<MinimaxCodeAccount>, String> {
    tokio::task::spawn_blocking(minimax_code_account::list_accounts_checked)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_minimax_code_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || minimax_code_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_minimax_code_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || minimax_code_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_minimax_code_from_json(
    json_content: String,
    webview: tauri::Webview,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<Vec<MinimaxCodeAccount>, String> {
    minimax_code_account::import_from_json(json_content, progress.map(|id| id.channel_on(webview)))
        .await
}

#[tauri::command]
pub async fn export_minimax_code_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        minimax_code_account::export_accounts(&account_ids)?
            .response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_minimax_code_token(
    app: tauri::AppHandle,
    account_id: String,
) -> Result<MinimaxCodeAccount, String> {
    let account = minimax_code_account::refresh_account_token(&account_id).await?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn refresh_all_minimax_code_tokens(app: tauri::AppHandle) -> Result<i32, String> {
    let results = minimax_code_account::refresh_all_tokens().await?;
    let success_count = results.iter().filter(|(_, item)| item.is_ok()).count();
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn add_minimax_code_account_with_token(
    app: tauri::AppHandle,
    access_token: String,
    region: Option<String>,
) -> Result<MinimaxCodeAccount, String> {
    let payload = minimax_code_oauth::build_payload_from_token(&access_token, region.as_deref()).await?;
    let account = minimax_code_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_minimax_code_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<MinimaxCodeAccount, String> {
    minimax_code_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_minimax_code_accounts_index_path() -> Result<String, String> {
    minimax_code_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn import_minimax_code_from_local(app: tauri::AppHandle) -> Result<Vec<MinimaxCodeAccount>, String> {
    let payloads = tauri::async_runtime::spawn_blocking(minimax_code_account::import_payload_from_local)
        .await
        .map_err(|e| format!("MiniMax Code 本机导入后台任务失败: {e}"))??;

    // The client's auth.json carries credentials but no identity, so the payload
    // used to be named after the record-key digest ("MiniMax Code 本机账号
    // (grC2d5…)"). Probe user/info for the real name, and take the quota while we
    // are online so the card is populated on the first render.
    let client = minimax_code_oauth::build_client()?;
    let mut enriched = Vec::with_capacity(payloads.len());
    for mut payload in payloads {
        let region = payload.region.clone().unwrap_or_else(|| "cn".to_string());
        match minimax_code_oauth::fetch_user_info(&client, &payload.access_token, &region).await {
            Ok((uid, nickname, email)) => {
                if uid.is_some() {
                    payload.uid = uid;
                }
                payload.nickname = nickname;
                if !email.trim().is_empty() {
                    payload.email = email;
                }
                // No email on this endpoint: fall back to the username.
                if let Some(nickname) = payload
                    .nickname
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    payload.email = nickname.to_string();
                }
            }
            Err(err) => {
                logger::log_warn(&format!(
                    "[MiniMax Code Import] 本机导入时探测账号身份失败，沿用本地记录:{}",
                    err
                ));
            }
        }
        payload.quota_raw =
            minimax_code_oauth::fetch_credit_details(&client, &payload.access_token, &region)
                .await
                .ok();
        enriched.push(payload);
    }

    let mut accounts = Vec::new();
    for payload in enriched {
        accounts.push(minimax_code_account::upsert_account(payload)?);
    }
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(accounts)
}

#[tauri::command]
pub async fn inject_minimax_code_to_client(
    app: tauri::AppHandle,
    account_id: String,
) -> Result<String, String> {
    logger::log_info(&format!(
        "[MiniMax Code Switch] 开始切换账号: account_id={}",
        account_id
    ));
    let account = minimax_code_account::load_account(&account_id)
        .ok_or_else(|| format!("账号不存在: {account_id}"))?;
    let email = account.email.clone();

    if let Err(error) = super::minimax_code_instance::switch_default_account_and_start(account_id.clone()).await {
        if error == "APP_PATH_NOT_FOUND:minimaxcode" {
            let _ = app.emit("app:path_missing", serde_json::json!({
                "app": "minimaxcode", "retry": { "kind": "switchAccount", "accountId": account_id }
            }));
        }
        return Err(error);
    }
    let _ = crate::modules::tray::update_tray_menu(&app);
    logger::log_info(&format!(
        "[MiniMax Code Switch] 切换完成: account_id={}, email={}", account_id, email
    ));
    Ok(format!("切换完成: {}", email))
}

#[tauri::command]
pub async fn minimax_code_oauth_login_start(
    region: Option<String>,
) -> Result<MinimaxCodeOAuthStartResponse, String> {
    let region = region.unwrap_or_else(|| crate::modules::config::get_user_config().minimax_code_region);
    logger::log_info("MiniMax Code OAuth start 命令触发");
    minimax_code_oauth::start_login(&region).await
}

#[tauri::command]
pub fn minimax_code_oauth_login_peek() -> Option<MinimaxCodeOAuthStartResponse> {
    minimax_code_oauth::peek_pending_login()
}

#[tauri::command]
pub async fn minimax_code_oauth_login_complete(
    app: tauri::AppHandle,
    login_id: String,
) -> Result<MinimaxCodeAccount, String> {
    logger::log_info(&format!("MiniMax Code OAuth complete 命令触发：login_id={login_id}"));
    let payload = minimax_code_oauth::complete_login(&login_id).await?;
    let mut account = minimax_code_account::upsert_account(payload)?;
    if let Ok(refreshed) = minimax_code_account::refresh_account_token(&account.id).await {
        account = refreshed;
    }
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub fn minimax_code_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    minimax_code_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub async fn get_checkin_status_minimax_code(
    account_id: String,
) -> Result<minimax_code_api::MinimaxCodeCheckinStatus, String> {
    minimax_code_api::get_account_checkin_status(&account_id).await
}

#[tauri::command]
pub async fn checkin_minimax_code(
    app: tauri::AppHandle,
    account_id: String,
) -> Result<minimax_code_api::MinimaxCodeCheckinResult, String> {
    let started = std::time::Instant::now();
    let result = minimax_code_api::checkin_account(&account_id).await;
    let log_account = account_id.clone();
    let log_result = result.clone();
    let duration_ms = started.elapsed().as_millis() as u64;
    tauri::async_runtime::spawn_blocking(move || {
        minimax_code_auto_checkin::record_manual_result(&log_account, &log_result, duration_ms)
    })
    .await
    .map_err(|error| format!("签到请求已结束，但记录保存任务失败: {error}"))?
    .map_err(|error| format!("签到请求已结束，但记录保存失败: {error}"))?;
    let _ = app.emit("minimax-code-auto-checkin-logs-changed", ());
    let response = result?;
    if response.success {
        let _ = crate::modules::tray::update_tray_menu(&app);
        let _ = app.emit("minimaxcode:checkin_completed", serde_json::json!({
            "accountId": account_id, "success": true, "credit": response.credit, "streakDays": response.streak_days,
        }));
    }
    Ok(response)
}

#[tauri::command]
pub async fn get_minimax_code_auto_checkin_config(
) -> Result<minimax_code_auto_checkin::MinimaxCodeAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(minimax_code_auto_checkin::get_config_checked)
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}
#[tauri::command]
pub async fn migrate_minimax_code_auto_checkin_config(
    legacy_config: minimax_code_auto_checkin::MinimaxCodeAutoCheckinConfig,
) -> Result<minimax_code_auto_checkin::MinimaxCodeAutoCheckinConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        minimax_code_auto_checkin::migrate_config_if_missing(&legacy_config)
    })
    .await
    .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}

#[tauri::command]
pub async fn save_minimax_code_auto_checkin_config(
    config: minimax_code_auto_checkin::MinimaxCodeAutoCheckinConfig,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || minimax_code_auto_checkin::save_config(&config))
        .await
        .map_err(|error| format!("自动签到配置任务失败: {error}"))?
}
#[tauri::command]
pub async fn get_minimax_code_auto_checkin_logs(
    retry: Option<bool>,
) -> Result<
    crate::modules::wakeup_history_store::HistoryRead<
        crate::modules::minimax_code_auto_checkin::MinimaxCodeAutoCheckinLogRecord,
    >,
    String,
> {
    tauri::async_runtime::spawn_blocking(move || {
        minimax_code_auto_checkin::get_logs_checked(retry.unwrap_or(false))
    })
    .await
    .map_err(|error| format!("签到历史任务失败: {error}"))?
}
#[tauri::command]
pub async fn clear_minimax_code_auto_checkin_logs() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(minimax_code_auto_checkin::clear_logs)
        .await
        .map_err(|error| format!("签到历史任务失败: {error}"))?
}
#[tauri::command]
pub async fn run_minimax_code_auto_checkin_now(
    app: tauri::AppHandle,
    force: Option<bool>,
) -> Result<String, String> {
    minimax_code_auto_checkin::run_minimax_code_auto_checkin_cycle_if_needed(&app, force.unwrap_or(false)).await
}
