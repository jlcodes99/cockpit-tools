use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

use crate::models::cursor::CursorAccount;
use crate::modules::{cursor_account, cursor_oauth, logger};

#[tauri::command]
pub async fn list_cursor_accounts() -> Result<Vec<CursorAccount>, String> {
    tauri::async_runtime::spawn_blocking(cursor_account::list_accounts_checked)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_cursor_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || cursor_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_cursor_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || cursor_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn import_cursor_from_json(json_content: String) -> Result<Vec<CursorAccount>, String> {
    cursor_account::import_from_json(&json_content)
}

#[tauri::command]
pub fn import_cursor_from_local(app: AppHandle) -> Result<Vec<CursorAccount>, String> {
    match cursor_account::import_from_local()? {
        Some(account) => {
            let _ = crate::modules::tray::update_tray_menu(&app);
            Ok(vec![account])
        }
        None => Err("未找到本地 Cursor 登录信息".to_string()),
    }
}

#[tauri::command]
pub async fn export_cursor_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        cursor_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn refresh_cursor_token(
    app: AppHandle,
    account_id: String,
) -> Result<CursorAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Cursor Command] 手动刷新账号开始: account_id={}",
        account_id
    ));

    match cursor_account::refresh_account_async(&account_id).await {
        Ok(account) => {
            if let Err(e) = cursor_account::run_quota_alert_if_needed() {
                logger::log_warn(&format!("[QuotaAlert][Cursor] 预警检查失败: {}", e));
            }
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[Cursor Command] 刷新完成: account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[Cursor Command] 刷新失败: account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_cursor_tokens(
    app: AppHandle,
    automatic: Option<bool>,
    account_id: Option<String>,
) -> Result<i32, String> {
    let automatic = automatic.unwrap_or(false);
    let current_only = account_id.is_some();
    let started_at = Instant::now();
    logger::log_info(&format!("[Cursor Command] refresh automatic={automatic} current_only={current_only}"));

    let results = cursor_account::refresh_tokens(automatic, account_id).await?;
    let success_count = results.len() - failed_cursor_quota_refresh_ids(results).len();
    finish_cursor_batch_refresh(&app, success_count, started_at);
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn retry_cursor_failed_quotas(app: AppHandle, account_ids: Vec<String>) -> Vec<String> {
    let started_at = Instant::now();
    let mut seen = HashSet::new();
    let ids = account_ids
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect();
    let results = cursor_account::refresh_tokens_for_ids(ids).await;
    let total = results.len();
    let failed_ids = failed_cursor_quota_refresh_ids(results);
    finish_cursor_batch_refresh(&app, total - failed_ids.len(), started_at);
    failed_ids
}

fn failed_cursor_quota_refresh_ids(
    results: Vec<(String, Result<CursorAccount, String>)>,
) -> Vec<String> {
    results
        .into_iter()
        .filter_map(|(id, result)| match result {
            Ok(account) if account.quota_query_last_error.is_none() => None,
            _ => Some(id),
        })
        .collect()
}

fn finish_cursor_batch_refresh(app: &AppHandle, success_count: usize, started_at: Instant) {
    if success_count > 0 {
        if let Err(e) = cursor_account::run_quota_alert_if_needed() {
            logger::log_warn(&format!(
                "[QuotaAlert][Cursor] 全量刷新后预警检查失败: {}",
                e
            ));
        }
    }

    let _ = crate::modules::tray::update_tray_menu(app);
    logger::log_info(&format!(
        "[Cursor Command] 批量刷新完成: success={}, elapsed={}ms",
        success_count,
        started_at.elapsed().as_millis()
    ));
}

#[tauri::command]
pub fn add_cursor_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<CursorAccount, String> {
    let access_token = cursor_account::normalize_pasted_access_token(&access_token)?;
    let email = "unknown".to_string();
    let payload = crate::models::cursor::CursorImportPayload {
        email,
        auth_id: None,
        name: None,
        access_token,
        refresh_token: None,
        membership_type: None,
        subscription_status: None,
        sign_up_type: None,
        cursor_auth_raw: None,
        cursor_usage_raw: None,
        status: None,
        status_reason: None,
    };
    let account = cursor_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_cursor_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<CursorAccount, String> {
    cursor_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_cursor_accounts_index_path() -> Result<String, String> {
    cursor_account::accounts_index_path_string()
}

#[tauri::command]
pub fn cursor_oauth_login_start() -> Result<cursor_oauth::CursorOAuthStartResponse, String> {
    logger::log_info("[Cursor Command] OAuth 登录开始");
    cursor_oauth::start_login()
}

#[tauri::command]
pub async fn cursor_oauth_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<CursorAccount, String> {
    logger::log_info(&format!(
        "[Cursor Command] OAuth 等待完成: login_id={}",
        login_id
    ));
    let payload = cursor_oauth::complete_login(&login_id).await?;
    let account = cursor_account::upsert_account(payload)?;

    let _ = crate::modules::tray::update_tray_menu(&app);
    schedule_cursor_oauth_refresh(app, account.id.clone());
    logger::log_info(&format!(
        "[Cursor Command] OAuth 登录完成: account_id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

fn schedule_cursor_oauth_refresh(app: AppHandle, account_id: String) {
    static ACTIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    let started = ACTIVE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(account_id.clone());
    if !started {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Err(error) = cursor_account::refresh_account_async(&account_id).await {
            logger::log_warn(&format!("[Cursor OAuth] 登录后自动刷新配额失败: {error}"));
        }
        ACTIVE
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&account_id);
        let _ = crate::modules::tray::update_tray_menu(&app);
        let _ = app.emit(
            "accounts:changed",
            serde_json::json!({"platformId":"cursor", "accountId":account_id, "reason":"oauth-refresh"}),
        );
    });
}

#[tauri::command]
pub fn cursor_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "[Cursor Command] OAuth 取消: login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    cursor_oauth::cancel_login(login_id.as_deref())
}

fn inject_cursor_if_ready(
    root: &std::path::Path,
    inject: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    // 首次启动可能只创建了 SQLite 文件，缺少 ItemTable 时交给实例初始化流程。
    if !crate::modules::client_initialization::state_db_ready(root)? {
        return Ok(false);
    }
    inject()?;
    Ok(true)
}

fn prepare_cursor_switch(account_id: &str) -> Result<(CursorAccount, bool), String> {
    let account = cursor_account::load_account(account_id)
        .ok_or_else(|| format!("Cursor account not found: {}", account_id))?;

    let root = cursor_account::get_default_cursor_data_dir()?;
    let written_before_start = inject_cursor_if_ready(&root, || {
        cursor_account::inject_to_cursor(account_id)?;
        crate::modules::provider_current_state::set_current_account_id("cursor", Some(account_id))
    })?;

    if let Err(err) = crate::modules::cursor_instance::update_default_settings(
        Some(Some(account_id.to_owned())),
        None,
        Some(false),
    ) {
        if !written_before_start {
            return Err(err);
        }
        logger::log_warn(&format!("更新 Cursor 默认实例绑定账号失败: {}", err));
    }
    Ok((account, written_before_start))
}

#[tauri::command]
pub async fn inject_cursor_account(app: AppHandle, account_id: String) -> Result<String, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[Cursor Switch] 开始切换账号: account_id={}",
        account_id
    ));
    // 代理准备失败时，保留原客户端、登录态和默认绑定。
    let launch = super::cursor_instance::CursorLaunch::prepare(Some(account_id.clone())).await?;
    let target_id = account_id.clone();
    let (account, written_before_start) = tauri::async_runtime::spawn_blocking(move || {
        prepare_cursor_switch(&target_id)
    })
    .await
    .map_err(|error| error.to_string())??;

    let launch_warning =
        match super::cursor_instance::start_cursor_with_proxy("__default__".to_string(), launch)
            .await
        {
            Ok(_) => {
                if !written_before_start {
                    crate::modules::provider_current_state::set_current_account_id("cursor", Some(&account_id))?;
                }
                None
            },
            Err(err) => {
                if written_before_start && (err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("启动 Cursor 失败")) {
                    logger::log_warn(&format!("Cursor 默认实例启动失败: {}", err));
                    if err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("APP_PATH_NOT_FOUND:")
                    {
                        let _ = app.emit(
                            "app:path_missing",
                            serde_json::json!({ "app": "cursor", "retry": { "kind": "launchOnly" } }),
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
            "[Cursor Switch] 切号完成但启动失败: account_id={}, email={}, elapsed={}ms, error={}",
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err
        ));
        Ok(format!("切换完成，但 Cursor 启动失败: {}", err))
    } else {
        logger::log_info(&format!(
            "[Cursor Switch] 切号成功: account_id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(format!("切换完成: {}", account.email))
    }
}

#[cfg(test)]
mod tests {
    use super::inject_cursor_if_ready;
    use crate::modules::client_initialization;

    #[test]
    fn cursor_missing_table_waits_for_initialization_before_injection() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = root.join("User/globalStorage/state.vscdb");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        std::fs::write(&db, []).unwrap();
        assert!(!inject_cursor_if_ready(root, || panic!("未初始化时不写凭据")).unwrap());

        let progress = client_initialization::prepare(
            "cursor",
            "empty-state-test",
            || client_initialization::state_db_ready(root),
            || {
                rusqlite::Connection::open(&db)
                    .unwrap()
                    .execute_batch("CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value BLOB)")
                    .unwrap();
                Ok(())
            },
        )
        .unwrap();
        assert!(progress.is_some());
        assert!(inject_cursor_if_ready(root, || Ok(())).unwrap());
        assert_eq!(
            inject_cursor_if_ready(root, || Err("write failed".into())).unwrap_err(),
            "write failed"
        );
    }

    #[test]
    fn cursor_corrupt_database_is_not_treated_as_uninitialized() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("User/globalStorage/state.vscdb");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        std::fs::write(&db, b"not a sqlite database").unwrap();
        assert!(inject_cursor_if_ready(temp.path(), || panic!("数据库损坏时不覆盖")).is_err());
    }
}
