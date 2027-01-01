use std::time::Instant;
use tauri::{AppHandle, Emitter};

use crate::models::kiro::{KiroAccount, KiroOAuthLoginStartOptions, KiroOAuthStartResponse};
use crate::modules::{kiro_account, kiro_oauth, logger};

#[path = "kiro_import_refresh.rs"]
mod import_refresh;

async fn refresh_kiro_account_after_login(account: KiroAccount) -> KiroAccount {
    let account_id = account.id.clone();
    match kiro_account::refresh_account_token(&account_id).await {
        Ok(refreshed) => refreshed,
        Err(e) => {
            logger::log_warn(&format!(
                "[Kiro OAuth] 登录后自动刷新失败: account_id={}, error={}",
                account_id, e
            ));
            account
        }
    }
}

#[tauri::command]
pub async fn list_kiro_accounts() -> Result<Vec<KiroAccount>, String> {
    tauri::async_runtime::spawn_blocking(kiro_account::list_accounts_checked)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_kiro_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || kiro_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_kiro_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || kiro_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_kiro_from_json(
    app: AppHandle,
    json_content: String,
) -> Result<Vec<KiroAccount>, String> {
    let accounts =
        tauri::async_runtime::spawn_blocking(move || kiro_account::import_from_json(&json_content))
            .await
            .map_err(|error| error.to_string())??;
    import_refresh::schedule(
        app,
        accounts.iter().map(|account| account.id.clone()).collect(),
    );
    Ok(accounts)
}

#[tauri::command]
pub async fn import_kiro_from_local(
    app: AppHandle,
    external_idp_only: Option<bool>,
) -> Result<Vec<KiroAccount>, String> {
    let payload = tauri::async_runtime::spawn_blocking(kiro_oauth::build_payload_from_local_files)
        .await
        .map_err(|error| error.to_string())??;
    if external_idp_only == Some(true) && !is_external_idp_login(
        payload.login_provider.as_deref(),
        payload.kiro_auth_token_raw.as_ref(),
    ) {
        return Err("KIRO_EXTERNAL_IDP_LOGIN_NOT_FOUND".into());
    }
    let payload = kiro_oauth::enrich_payload_with_runtime_usage(payload).await;
    let account = kiro_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(vec![account])
}

fn is_external_idp_login(provider: Option<&str>, auth: Option<&serde_json::Value>) -> bool {
    let fields = [
        provider,
        auth.and_then(|value| value.get("authMethod")).and_then(serde_json::Value::as_str),
        auth.and_then(|value| value.get("auth_method")).and_then(serde_json::Value::as_str),
    ];
    fields.into_iter().flatten().any(|method| {
        method.eq_ignore_ascii_case("external_idp") || method.eq_ignore_ascii_case("externalidp")
    })
}

#[cfg(test)]
#[test]
fn platform_authorization_tests_kiro_distinguishes_external_identity() {
    assert!(is_external_idp_login(Some("EXTERNAL_IDP"), None));
    assert!(is_external_idp_login(
        None, Some(&serde_json::json!({"authMethod": "external_idp"})),
    ));
    assert!(!is_external_idp_login(
        Some("Enterprise"), Some(&serde_json::json!({"authMethod": "IdC"})),
    ));
}

#[tauri::command]
pub async fn kiro_open_official_login() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        crate::modules::kiro_instance::start_kiro_default_with_args_with_new_window(&[], false)
            .map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn export_kiro_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        kiro_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

// Alert recommendations read all local accounts. A refresh can return as
// soon as its own account is saved. While one scan is active, one pending
// check is enough to observe all subsequent writes.
fn schedule_quota_alert() {
    use tokio::sync::mpsc;

    if !crate::modules::config::get_user_config().kiro_quota_alert_enabled {
        return;
    }
    static CHECKS: std::sync::OnceLock<mpsc::Sender<()>> = std::sync::OnceLock::new();
    let checks = CHECKS.get_or_init(|| {
        let (tx, mut rx) = mpsc::channel(1);
        tauri::async_runtime::spawn(async move {
            while rx.recv().await.is_some() {
                match tauri::async_runtime::spawn_blocking(kiro_account::run_quota_alert_if_needed)
                    .await
                {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => {
                        logger::log_warn(&format!("[QuotaAlert][Kiro] 预警检查失败: {e}"))
                    }
                    Err(e) => logger::log_warn(&format!("[QuotaAlert][Kiro] 预警任务失败: {e}")),
                }
            }
        });
        tx
    });
    if let Err(mpsc::error::TrySendError::Closed(())) = checks.try_send(()) {
        logger::log_warn("[QuotaAlert][Kiro] 预警任务已停止");
    }
}

#[tauri::command]
pub async fn refresh_kiro_token(app: AppHandle, account_id: String) -> Result<KiroAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Kiro Command] 手动刷新账号开始: account_id={}",
        account_id
    ));

    match kiro_account::refresh_account_token(&account_id).await {
        Ok(account) => {
            schedule_quota_alert();
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[Kiro Command] 手动刷新账号完成: account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[Kiro Command] 手动刷新账号失败: account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_kiro_tokens(app: AppHandle) -> Result<i32, String> {
    Ok(refresh_all_kiro_quotas(app).await?.succeeded)
}

// The menu and startup refresh consume a number. The account page also needs
// to distinguish partial failure from skipped accounts.
#[tauri::command]
pub async fn refresh_all_kiro_quotas(
    app: AppHandle,
) -> Result<kiro_account::KiroRefreshSummary, String> {
    let started_at = Instant::now();
    logger::log_info("[Kiro Command] 手动批量刷新开始");
    let summary = kiro_account::refresh_all_tokens().await?;
    logger::log_info(&format!(
        "[Kiro Command] 手动批量刷新完成: success={}, failed={}, elapsed={}ms",
        summary.succeeded,
        summary.failed,
        started_at.elapsed().as_millis()
    ));

    if summary.succeeded > 0 {
        schedule_quota_alert();
    }

    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(summary)
}

#[tauri::command]
pub async fn kiro_oauth_login_start(
    options: Option<KiroOAuthLoginStartOptions>,
) -> Result<KiroOAuthStartResponse, String> {
    logger::log_info("Kiro OAuth start 命令触发");
    kiro_oauth::start_login(options).await
}

#[tauri::command]
pub async fn kiro_oauth_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<KiroAccount, String> {
    logger::log_info(&format!(
        "Kiro OAuth complete 命令触发: login_id={}",
        login_id
    ));
    let payload = kiro_oauth::complete_login(&login_id).await?;
    let account = kiro_account::upsert_account(payload)?;
    let account = refresh_kiro_account_after_login(account).await;
    logger::log_info(&format!(
        "Kiro OAuth complete 成功: account_id={}, email={}",
        account.id, account.email
    ));
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub fn kiro_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "Kiro OAuth cancel 命令触发: login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    kiro_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub fn kiro_oauth_submit_callback_url(
    login_id: String,
    callback_url: String,
) -> Result<(), String> {
    kiro_oauth::submit_callback_url(login_id.as_str(), callback_url.as_str())
}

#[tauri::command]
pub async fn add_kiro_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<KiroAccount, String> {
    let payload = kiro_oauth::build_payload_from_token(&access_token).await?;
    let account = kiro_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_kiro_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<KiroAccount, String> {
    kiro_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_kiro_accounts_index_path() -> Result<String, String> {
    kiro_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn inject_kiro_to_vscode(app: AppHandle, account_id: String) -> Result<String, String> {
    switch_kiro(app, account_id, false).await
}

pub(crate) async fn switch_kiro(app: AppHandle, account_id: String, require_binding: bool) -> Result<String, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Kiro Switch] 开始切换账号: account_id={}",
        account_id
    ));

    let account = kiro_account::load_account(&account_id)
        .ok_or_else(|| format!("Kiro account not found: {}", account_id))?;


    let launch = crate::modules::platform_account_proxy::PreparedLaunch::prepare("kiro", Some(&account_id)).await?;
    if let Err(err) = crate::modules::kiro_instance::update_default_settings(
        Some(Some(account_id.clone())),
        None,
        Some(false),
    ) {
        if require_binding {
            return Err(err);
        }
        logger::log_warn(&format!("更新 Kiro 默认实例绑定账号失败: {}", err));
    }
    crate::modules::provider_current_state::set_current_account_id(
        "kiro",
        Some(account_id.as_str()),
    )?;

    let launch_warning = match crate::commands::kiro_instance::start_prepared_instance("__default__".to_string(), Some(launch))
    .await
    {
        Ok(_) => None,
        Err(err) => {
            if err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("启动 Kiro 失败") {
                logger::log_warn(&format!("Kiro 默认实例启动失败: {}", err));
                if err.starts_with("APP_PATH_NOT_FOUND:") {
                    let _ = app.emit(
                        "app:path_missing",
                        serde_json::json!({ "app": "kiro", "retry": { "kind": "default" } }),
                    );
                }
                Some(err)
            } else {
                return Err(err);
            }
        }
    };

    let _ = crate::modules::tray::update_tray_menu(&app);

    if let Some(err) = launch_warning {
        logger::log_warn(&format!(
            "[Kiro Switch] 切号完成但启动失败: account_id={}, email={}, elapsed={}ms, error={}",
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err
        ));
        Ok(format!("切换完成，但 Kiro 启动失败: {}", err))
    } else {
        logger::log_info(&format!(
            "[Kiro Switch] 切号成功: account_id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(format!("切换完成: {}", account.email))
    }
}
