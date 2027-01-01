use crate::models;
use crate::modules;
use crate::modules::antigravity_background_quota_refresh::{self, Trigger};
use tauri::AppHandle;

fn verify_target(expected_email: Option<&str>, email: &str) -> Result<(), String> {
    if expected_email.is_some_and(|expected| !expected.trim().eq_ignore_ascii_case(email.trim())) {
        return Err("ANTIGRAVITY_OAUTH_ACCOUNT_MISMATCH".into());
    }
    Ok(())
}

async fn save_oauth_account(
    app: &AppHandle,
    result: modules::antigravity_unified_oauth::OAuthResult,
    expected_email: Option<String>,
    note_update: modules::account::AccountNoteUpdate,
) -> Result<models::Account, String> {
    verify_target(expected_email.as_deref(), &result.email)?;
    let email = result.email;
    let token_data = result.token;

    let account = tauri::async_runtime::spawn_blocking(move || {
        let mut account = modules::upsert_account(email, None, token_data)?;
        modules::account::apply_account_note_after_oauth(&mut account, note_update)?;
        Ok::<_, String>(account)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| {
        modules::logger::log_error(&format!("保存 Google 授权账号失败: {}", e));
        e
    })?;

    modules::logger::log_info(&format!("Google 授权账号添加成功: {}", account.email));
    modules::websocket::broadcast_data_changed("oauth_login");
    antigravity_background_quota_refresh::schedule(app, [account.id.clone()], Trigger::OAuth);
    Ok(account)
}

#[tauri::command]
pub async fn start_oauth_login(
    app_handle: AppHandle,
    flow_id: String,
    browser_id: Option<String>,
    expected_email: Option<String>,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
    aux_email: Option<String>,
) -> Result<models::Account, String> {
    let result = modules::oauth_server::authorize(&app_handle, &flow_id, Some(browser_id)).await?;
    save_oauth_account(
        &app_handle,
        result,
        expected_email,
        modules::account::AccountNoteUpdate {
            note,
            two_factor_secret,
            account_password,
            phone_number,
            mail_url,
            aux_email,
        },
    )
    .await
}

#[tauri::command]
pub async fn complete_oauth_login(
    app_handle: AppHandle,
    flow_id: String,
    expected_email: Option<String>,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
    aux_email: Option<String>,
) -> Result<models::Account, String> {
    let result = modules::oauth_server::authorize(&app_handle, &flow_id, None).await?;
    save_oauth_account(
        &app_handle,
        result,
        expected_email,
        modules::account::AccountNoteUpdate {
            note,
            two_factor_secret,
            account_password,
            phone_number,
            mail_url,
            aux_email,
        },
    )
    .await
}

#[tauri::command]
pub async fn prepare_oauth_url(
    flow_id: String,
    account_id: Option<String>,
    mode: modules::antigravity_unified_oauth::LoginMode,
) -> Result<String, String> {
    modules::oauth_server::prepare_oauth_url(flow_id, account_id, mode).await
}

#[tauri::command]
pub async fn submit_oauth_callback_url(
    app_handle: AppHandle,
    flow_id: String,
    callback_url: String,
) -> Result<(), String> {
    modules::oauth_server::submit_oauth_callback_url(app_handle, &flow_id, callback_url.as_str())
        .await
}

#[tauri::command]
pub async fn cancel_oauth_login(flow_id: String) -> Result<(), String> {
    modules::oauth_server::cancel_oauth_flow(&flow_id);
    Ok(())
}

#[cfg(test)]
mod antigravity_oauth_tests {
    use super::*;

    #[test]
    fn upgrading_an_existing_account_requires_the_same_google_identity() {
        assert!(verify_target(Some("a@example.org"), "A@example.org").is_ok());
        assert!(verify_target(None, "new@example.org").is_ok());
        assert!(verify_target(Some("a@example.org"), "b@example.org").is_err());
    }
}
