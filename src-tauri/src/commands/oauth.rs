use crate::models;
use crate::modules;
use crate::modules::antigravity_background_quota_refresh::{self, Trigger};
use tauri::AppHandle;

fn oauth_account_token(
    token_res: modules::oauth::TokenResponse,
    refresh_token: String,
    user_info: &modules::oauth::UserInfo,
) -> models::TokenData {
    models::TokenData::new(
        token_res.access_token,
        refresh_token,
        token_res.expires_in,
        Some(user_info.email.clone()),
        None,
        user_info.id.clone(),
    )
    .with_oauth_metadata(token_res.oauth_client_key, token_res.id_token)
    .with_granted_scopes(token_res.scope)
}

async fn save_oauth_account(
    app: &AppHandle,
    mut token_res: modules::oauth::TokenResponse,
    note_update: modules::account::AccountNoteUpdate,
) -> Result<models::Account, String> {
    modules::logger::log_info("已收到令牌响应，检查 refresh_token...");

    let refresh_token = token_res.refresh_token.take().ok_or_else(|| {
        let msg = "未获取到 Refresh Token。\n\n\
         可能原因：您之前已授权过此应用\n\n\
         解决方案：\n\
         1. 访问 https://myaccount.google.com/permissions\n\
         2. 撤销 'Antigravity Tools' 的访问权限\n\
         3. 重新进行 OAuth 授权"
            .to_string();
        modules::logger::log_error(&msg);
        msg
    })?;

    modules::logger::log_info("获取用户信息...");
    let user_info = modules::oauth::get_user_info(&token_res.access_token)
        .await
        .map_err(|e| {
            modules::logger::log_error(&format!("获取用户信息失败: {}", e));
            e
        })?;

    modules::logger::log_info(&format!(
        "用户: {} ({})",
        user_info.email,
        user_info.name.as_deref().unwrap_or("无名称")
    ));

    let token_data = oauth_account_token(token_res, refresh_token, &user_info);

    let account = tauri::async_runtime::spawn_blocking(move || {
        let mut account = modules::upsert_account(
            user_info.email.clone(),
            user_info.get_display_name(),
            token_data,
        )?;
        modules::account::apply_account_note_after_oauth(&mut account, note_update)?;
        Ok::<_, String>(account)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| {
        modules::logger::log_error(&format!("保存账号失败: {}", e));
        e
    })?;

    modules::logger::log_info(&format!("账号添加成功: {}", account.email));
    modules::websocket::broadcast_data_changed("oauth_login");
    antigravity_background_quota_refresh::schedule(app, [account.id.clone()], Trigger::OAuth);
    Ok(account)
}

async fn save_unified_oauth_account(
    app: &AppHandle,
    result: modules::antigravity_unified_oauth::UnifiedOAuthResult,
    note_update: modules::account::AccountNoteUpdate,
) -> Result<models::Account, String> {
    let email = result.email;
    let display_name = result.display_name;
    let token_data = result.token;

    let account = tauri::async_runtime::spawn_blocking(move || {
        let mut account = modules::upsert_account(email, display_name, token_data)?;
        modules::account::apply_account_note_after_oauth(&mut account, note_update)?;
        Ok::<_, String>(account)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| {
        modules::logger::log_error(&format!("保存统一授权账号失败: {}", e));
        e
    })?;

    modules::logger::log_info(&format!("统一授权账号添加成功: {}", account.email));
    modules::websocket::broadcast_data_changed("oauth_login");
    antigravity_background_quota_refresh::schedule(app, [account.id.clone()], Trigger::OAuth);
    Ok(account)
}

async fn save_oauth_callback_data(
    app: &AppHandle,
    data: modules::oauth_server::OAuthCallbackData,
    note_update: modules::account::AccountNoteUpdate,
) -> Result<models::Account, String> {
    match data {
        modules::oauth_server::OAuthCallbackData::Standard(token_res) => {
            save_oauth_account(app, token_res, note_update).await
        }
        modules::oauth_server::OAuthCallbackData::Unified(result) => {
            save_unified_oauth_account(app, result, note_update).await
        }
    }
}

#[tauri::command]
pub async fn start_oauth_login(
    app_handle: AppHandle,
    browser_id: Option<String>,
    mode: Option<String>,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
    aux_email: Option<String>,
) -> Result<models::Account, String> {
    modules::logger::log_info("开始 OAuth 授权流程...");
    let flow_mode = modules::oauth_server::normalize_oauth_mode(mode.as_deref());

    let (callback, redirect_uri) =
        modules::oauth_server::start_oauth_flow(app_handle.clone(), browser_id, flow_mode)
            .await
            .map_err(|e| {
                modules::logger::log_error(&format!("OAuth 流程失败: {}", e));
                e
            })?;

    callback
        .exchange_and_save(&redirect_uri, |data| {
            save_oauth_callback_data(
                &app_handle,
                data,
                modules::account::AccountNoteUpdate {
                    note,
                    two_factor_secret,
                    account_password,
                    phone_number,
                    mail_url,
                    aux_email,
                },
            )
        })
        .await
}

#[tauri::command]
pub async fn complete_oauth_login(
    app_handle: AppHandle,
    mode: Option<String>,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
    aux_email: Option<String>,
) -> Result<models::Account, String> {
    modules::logger::log_info("完成 OAuth 授权流程...");
    let flow_mode = modules::oauth_server::normalize_oauth_mode(mode.as_deref());

    let (callback, redirect_uri) =
        modules::oauth_server::complete_oauth_flow(app_handle.clone(), flow_mode)
            .await
            .map_err(|e| {
                modules::logger::log_error(&format!("OAuth 流程失败: {}", e));
                e
            })?;

    callback
        .exchange_and_save(&redirect_uri, |data| {
            save_oauth_callback_data(
                &app_handle,
                data,
                modules::account::AccountNoteUpdate {
                    note,
                    two_factor_secret,
                    account_password,
                    phone_number,
                    mail_url,
                    aux_email,
                },
            )
        })
        .await
}

#[tauri::command]
pub async fn prepare_oauth_url(
    app_handle: AppHandle,
    mode: Option<String>,
) -> Result<String, String> {
    let flow_mode = modules::oauth_server::normalize_oauth_mode(mode.as_deref());
    modules::oauth_server::prepare_oauth_url(app_handle, flow_mode).await
}

#[tauri::command]
pub async fn submit_oauth_callback_url(
    app_handle: AppHandle,
    callback_url: String,
) -> Result<(), String> {
    modules::oauth_server::submit_oauth_callback_url(app_handle, callback_url.as_str()).await
}

#[tauri::command]
pub async fn cancel_oauth_login() -> Result<(), String> {
    modules::oauth_server::cancel_oauth_flow();
    Ok(())
}

#[cfg(test)]
mod antigravity_oauth_tests {
    use super::*;

    #[test]
    fn authorization_keeps_actual_scopes_and_unknown_is_not_denied() {
        let user = serde_json::from_value(serde_json::json!({
            "id": "test-id", "email": "fixture@example.test"
        }))
        .unwrap();
        for (scope, missing) in [
            (None, false),
            (Some("openid"), true),
            (Some("openid https://www.googleapis.com/auth/aicode"), false),
            (Some("https://www.googleapis.com/auth/aicode.extra"), true),
        ] {
            let response = serde_json::from_value(serde_json::json!({
                "access_token": "fixture", "expires_in": 3600,
                "scope": scope, "id_token": "test-token"
            }))
            .unwrap();
            let token = oauth_account_token(response, "refresh".into(), &user);
            assert_eq!(token.granted_scopes.as_deref(), scope);
            assert_eq!(token.lacks_aicode_scope(), missing);
            assert_eq!(token.id_token.as_deref(), Some("test-token"));
            assert_eq!(token.session_id.as_deref(), Some("test-id"));
        }
    }
}
