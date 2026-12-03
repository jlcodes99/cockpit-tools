use std::time::Instant;

use tauri::{AppHandle, Emitter};

use crate::models::codebuddy::{
    CodebuddyAccount, CodebuddyOAuthCompletePayload, CodebuddyOAuthStartResponse,
};
use crate::models::wxide::{WxideOAuthCompletePayload, WxideOAuthStartResponse};
use crate::modules::codebuddy_cn_oauth;
use crate::modules::{codebuddy_cn_account, logger, wxide_oauth};

/// 把 WXIDE（微信开发者工具 CodeBuddy 匿名号）登录结果映射为 CodeBuddy CN 账号 payload。
///
/// 两个账号体系共用 copilot.tencent.com 下的同一 Keycloak realm，字段一一对应；
/// 唯一差异是 CodeBuddy CN 账号多出签到字段，匿名号没有签到概念，按默认值补齐。
pub fn codebuddy_payload_from_wxide(
    payload: WxideOAuthCompletePayload,
) -> CodebuddyOAuthCompletePayload {
    CodebuddyOAuthCompletePayload {
        email: payload.email,
        uid: payload.uid,
        nickname: payload.nickname,
        enterprise_id: payload.enterprise_id,
        enterprise_name: payload.enterprise_name,
        access_token: payload.access_token,
        refresh_token: payload.refresh_token,
        token_type: payload.token_type,
        expires_at: payload.expires_at,
        domain: payload.domain,
        plan_type: payload.plan_type,
        dosage_notify_code: payload.dosage_notify_code,
        dosage_notify_zh: payload.dosage_notify_zh,
        dosage_notify_en: payload.dosage_notify_en,
        payment_type: payload.payment_type,
        quota_raw: payload.quota_raw,
        auth_raw: payload.auth_raw,
        profile_raw: payload.profile_raw,
        usage_raw: payload.usage_raw,
        status: Some(payload.status.unwrap_or_else(|| "normal".to_string())),
        status_reason: payload.status_reason,
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
    }
}

fn codebuddy_start_response_from_wxide(
    start: WxideOAuthStartResponse,
) -> CodebuddyOAuthStartResponse {
    CodebuddyOAuthStartResponse {
        login_id: start.login_id,
        verification_uri: start.verification_uri,
        verification_uri_complete: start.verification_uri_complete,
        expires_in: start.expires_in,
        interval_seconds: start.interval_seconds,
    }
}

async fn refresh_codebuddy_cn_account_after_login(account: CodebuddyAccount) -> CodebuddyAccount {
    let account_id = account.id.clone();
    match codebuddy_cn_account::refresh_account_token(&account_id).await {
        Ok(refreshed) => refreshed,
        Err(e) => {
            logger::log_warn(&format!(
                "[CodeBuddy CN OAuth] 登录后刷新失败，保留原账号信息: account_id={}, error={}",
                account_id, e
            ));
            account
        }
    }
}

#[tauri::command]
pub fn list_codebuddy_cn_accounts() -> Result<Vec<CodebuddyAccount>, String> {
    codebuddy_cn_account::list_accounts_checked()
}

#[tauri::command]
pub fn delete_codebuddy_cn_account(account_id: String) -> Result<(), String> {
    codebuddy_cn_account::remove_account(&account_id)
}

#[tauri::command]
pub fn delete_codebuddy_cn_accounts(account_ids: Vec<String>) -> Result<(), String> {
    codebuddy_cn_account::remove_accounts(&account_ids)
}

#[tauri::command]
pub fn import_codebuddy_cn_from_json(
    json_content: String,
) -> Result<Vec<CodebuddyAccount>, String> {
    codebuddy_cn_account::import_from_json(&json_content)
}

#[tauri::command]
pub async fn import_codebuddy_cn_from_local(
    app: AppHandle,
) -> Result<Vec<CodebuddyAccount>, String> {
    let mut local_payload = match codebuddy_cn_account::import_payload_from_local()? {
        Some(payload) => payload,
        None => return Err("未在本机 CodeBuddy 客户端中找到登录信息".to_string()),
    };

    match codebuddy_cn_oauth::build_payload_from_token(&local_payload.access_token).await {
        Ok(mut payload) => {
            if payload.uid.is_none() {
                payload.uid = local_payload.uid.clone();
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
                "[CodeBuddy CN Import Local] 拉取账号资料失败，将保留本地导入结果: {}",
                err
            ));
        }
    }

    let mut account = codebuddy_cn_account::upsert_account(local_payload.clone())?;

    // 历史版本本地导入会先写入 unknown 占位账号；这里按同 token 清理旧占位记录。
    for existing in codebuddy_cn_account::list_accounts() {
        if existing.id == account.id {
            continue;
        }
        if existing.access_token != account.access_token {
            continue;
        }
        let is_placeholder = existing.email.trim().eq_ignore_ascii_case("unknown")
            || existing.email.trim().is_empty()
            || existing
                .uid
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true);
        if is_placeholder {
            if let Err(err) = codebuddy_cn_account::remove_account(&existing.id) {
                logger::log_warn(&format!(
                    "[CodeBuddy CN Import Local] 清理占位账号失败: id={}, error={}",
                    existing.id, err
                ));
            }
        }
    }

    account = refresh_codebuddy_cn_account_after_login(account).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(vec![account])
}

#[tauri::command]
pub fn export_codebuddy_cn_accounts(account_ids: Vec<String>) -> Result<String, String> {
    codebuddy_cn_account::export_accounts(&account_ids)
}

#[tauri::command]
pub async fn refresh_codebuddy_cn_token(
    app: AppHandle,
    account_id: String,
) -> Result<CodebuddyAccount, String> {
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[CodeBuddy CN Command] 手动刷新账号开始: account_id={}",
        account_id
    ));

    match codebuddy_cn_account::refresh_account_token(&account_id).await {
        Ok(account) => {
            if let Err(e) = codebuddy_cn_account::run_quota_alert_if_needed() {
                logger::log_warn(&format!("[QuotaAlert][CodeBuddy CN] 预警检查失败: {}", e));
            }
            let _ = crate::modules::tray::update_tray_menu(&app);
            logger::log_info(&format!(
                "[CodeBuddy CN Command] 手动刷新账号完成: account_id={}, email={}, elapsed={}ms",
                account.id,
                account.email,
                started_at.elapsed().as_millis()
            ));
            Ok(account)
        }
        Err(err) => {
            logger::log_warn(&format!(
                "[CodeBuddy CN Command] 手动刷新账号失败: account_id={}, elapsed={}ms, error={}",
                account_id,
                started_at.elapsed().as_millis(),
                err
            ));
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn refresh_all_codebuddy_cn_tokens(app: AppHandle) -> Result<i32, String> {
    let started_at = Instant::now();
    logger::log_info("[CodeBuddy CN Command] 手动批量刷新开始");

    let results = codebuddy_cn_account::refresh_all_tokens().await?;
    let success_count = results.iter().filter(|(_, item)| item.is_ok()).count();
    let failed_count = results.len().saturating_sub(success_count);

    logger::log_info(&format!(
        "[CodeBuddy CN Command] 手动批量刷新完成: success={}, failed={}, elapsed={}ms",
        success_count,
        failed_count,
        started_at.elapsed().as_millis()
    ));

    if success_count > 0 {
        if let Err(e) = codebuddy_cn_account::run_quota_alert_if_needed() {
            logger::log_warn(&format!(
                "[QuotaAlert][CodeBuddy CN] 全量刷新后预警检查失败: {}",
                e
            ));
        }
    }

    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

#[tauri::command]
pub async fn codebuddy_cn_oauth_login_start() -> Result<CodebuddyOAuthStartResponse, String> {
    logger::log_info("CodeBuddy CN OAuth start 命令触发");
    codebuddy_cn_oauth::start_login().await
}

#[tauri::command]
pub async fn codebuddy_cn_oauth_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<CodebuddyAccount, String> {
    logger::log_info(&format!(
        "CodeBuddy CN OAuth complete 命令触发: login_id={}",
        login_id
    ));

    let result: Result<CodebuddyAccount, String> = async {
        let payload = codebuddy_cn_oauth::complete_login(&login_id).await?;
        let mut account = codebuddy_cn_account::upsert_account(payload)?;
        account = refresh_codebuddy_cn_account_after_login(account).await;
        Ok(account)
    }
    .await;

    if let Err(err) = codebuddy_cn_oauth::clear_pending_oauth_login(&login_id) {
        logger::log_warn(&format!(
            "[CodeBuddy CN OAuth] 清理待处理登录状态失败: login_id={}, error={}",
            login_id, err
        ));
    }

    let account = result?;
    if let Err(err) = codebuddy_cn_account::run_quota_alert_if_needed() {
        logger::log_warn(&format!(
            "[QuotaAlert][CodeBuddy CN] 登录后预警检查失败: {}",
            err
        ));
    }
    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "CodeBuddy CN OAuth complete 成功: account_id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

#[tauri::command]
pub fn codebuddy_cn_oauth_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "CodeBuddy CN OAuth cancel 命令触发: login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    codebuddy_cn_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub async fn codebuddy_cn_wxide_login_start() -> Result<CodebuddyOAuthStartResponse, String> {
    logger::log_info("CodeBuddy CN WXIDE OAuth start 命令触发");
    let start = codebuddy_start_response_from_wxide(wxide_oauth::start_login().await?);
    // 二维码 URL 内含 uuid，日志只记录 login_id。
    logger::log_info(&format!(
        "CodeBuddy CN WXIDE OAuth start 成功: login_id={}",
        start.login_id
    ));
    Ok(start)
}

#[tauri::command]
pub async fn codebuddy_cn_wxide_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<CodebuddyAccount, String> {
    logger::log_info(&format!(
        "CodeBuddy CN WXIDE OAuth complete 命令触发: login_id={}",
        login_id
    ));

    let result: Result<CodebuddyAccount, String> = async {
        let wxide_payload = wxide_oauth::complete_login(&login_id).await?;
        let payload = codebuddy_payload_from_wxide(wxide_payload);
        let mut account = codebuddy_cn_account::upsert_account(payload)?;
        account = refresh_codebuddy_cn_account_after_login(account).await;
        Ok(account)
    }
    .await;

    // 无论换取成功与否都清理 WXIDE pending 登录态，避免残留二维码状态。
    if let Err(err) = wxide_oauth::cancel_login(Some(&login_id)) {
        logger::log_warn(&format!(
            "[CodeBuddy CN WXIDE OAuth] 清理待处理登录状态失败: login_id={}, error={}",
            login_id, err
        ));
    }

    let account = result?;
    if let Err(err) = codebuddy_cn_account::run_quota_alert_if_needed() {
        logger::log_warn(&format!(
            "[QuotaAlert][CodeBuddy CN] WXIDE 登录后预警检查失败: {}",
            err
        ));
    }
    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "CodeBuddy CN WXIDE OAuth complete 成功: account_id={}, email={}",
        account.id, account.email
    ));
    Ok(account)
}

#[tauri::command]
pub fn codebuddy_cn_wxide_login_cancel(login_id: Option<String>) -> Result<(), String> {
    logger::log_info(&format!(
        "CodeBuddy CN WXIDE OAuth cancel 命令触发: login_id={}",
        login_id.as_deref().unwrap_or("<none>")
    ));
    wxide_oauth::cancel_login(login_id.as_deref())
}

#[tauri::command]
pub async fn add_codebuddy_cn_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<CodebuddyAccount, String> {
    let payload = codebuddy_cn_oauth::build_payload_from_token(&access_token).await?;
    let account = codebuddy_cn_account::upsert_account(payload)?;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub async fn update_codebuddy_cn_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<CodebuddyAccount, String> {
    codebuddy_cn_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub fn get_codebuddy_cn_accounts_index_path() -> Result<String, String> {
    codebuddy_cn_account::accounts_index_path_string()
}

#[tauri::command]
pub async fn inject_codebuddy_cn_to_vscode(
    app: AppHandle,
    account_id: String,
    require_launch: Option<bool>,
    inline_path_recovery: Option<bool>,
) -> Result<String, String> {
    let require_launch = require_launch.unwrap_or(false);
    let inline_path_recovery = inline_path_recovery.unwrap_or(false);
    if inline_path_recovery && require_launch {
        tokio::task::spawn_blocking(crate::modules::process::ensure_codebuddy_cn_launch_path_configured)
            .await
            .map_err(|error| error.to_string())??;
    }
    let started_at = Instant::now();
    logger::log_info(&format!(
        "[CodeBuddy CN Switch] 开始切换账号: account_id={}",
        account_id
    ));

    let account = codebuddy_cn_account::load_account(&account_id)
        .ok_or_else(|| format!("CodeBuddy CN account not found: {}", account_id))?;
    logger::log_info(&format!(
        "[CN DIAG] inject_codebuddy_cn_to_vscode: loaded account_id={}",
        account_id
    ));

    if let Err(err) = crate::modules::codebuddy_cn_instance::update_default_settings(
        Some(Some(account_id.clone())),
        None,
        Some(false),
    ) {
        if require_launch {
            return Err(err);
        }
        logger::log_warn(&format!("更新 CodeBuddy CN 默认实例绑定账号失败: {}", err));
    }

    let launch_warning =
        match crate::commands::codebuddy_cn_instance::codebuddy_cn_switch_default_account_and_start(
        )
        .await
        {
            Ok(_) => None,
            Err(err) => {
                if err.starts_with("APP_PATH_NOT_FOUND:") || err.contains("启动 CodeBuddy CN 失败")
                {
                    logger::log_warn(&format!("CodeBuddy CN 默认实例启动失败: {}", err));
                    if !inline_path_recovery && err.contains("APP_PATH_NOT_FOUND:") {
                        let _ = app.emit(
                        "app:path_missing",
                        serde_json::json!({ "app": "codebuddy_cn", "retry": { "kind": "launchOnly" } }),
                    );
                    }
                    Some(err)
                } else {
                    return Err(err);
                }
            }
        };

    crate::modules::provider_current_state::set_current_account_id(
        "codebuddy_cn",
        Some(account_id.as_str()),
    )?;

    let _ = crate::modules::tray::update_tray_menu(&app);

    if let Some(err) = launch_warning {
        logger::log_warn(&format!(
            "[CodeBuddy CN Switch] 切号完成但启动失败: account_id={}, email={}, elapsed={}ms, error={}",
            account.id,
            account.email,
            started_at.elapsed().as_millis(),
            err
        ));
        if require_launch {
            Err(err)
        } else {
            Ok(format!("切换完成，但 CodeBuddy CN 启动失败: {}", err))
        }
    } else {
        logger::log_info(&format!(
            "[CodeBuddy CN Switch] 切号成功: account_id={}, email={}, elapsed={}ms",
            account.id,
            account.email,
            started_at.elapsed().as_millis()
        ));
        Ok(format!("切换完成: {}", account.email))
    }
}

/// 申请一次性注入确认令牌（UI 点击注入按钮时调用，随后传给注入命令）。
///
/// 令牌绑定目标（vscode_ext / jetbrains），单次消费，120s 过期。
#[tauri::command]
pub fn issue_inject_confirm_token(target: String) -> Result<String, String> {
    let target = target.trim();
    if target != "vscode_ext" && target != "jetbrains" {
        return Err(format!("未知注入目标: {target}"));
    }
    let token = crate::modules::inject_confirm_token::issue(target);
    Ok(token)
}

/// 向 VS Code 内 CodeBuddy 扩展（tencent-cloud.coding-copilot）注入账号登录态。
///
/// 编排（路径校验 → 载荷 merge → 写 state.vscdb）在 core 的
/// `codebuddy_inject::inject_vscode_ext`，本命令只做确认校验与日志。
/// 不关闭 VS Code：返回结构化字段（target / reloadHintCode），文案由前端 i18n 渲染。
#[tauri::command]
pub async fn inject_codebuddy_cn_to_vscode_ext(
    account_id: String,
    user_data_dir: Option<String>,
    confirm_token: Option<String>,
) -> Result<serde_json::Value, String> {
    // 纵深防御：一次性令牌（主进程生成、单次消费、带 TTL），不再依赖调用方自报的布尔值。
    crate::modules::inject_confirm_token::consume(
        confirm_token.as_deref().unwrap_or_default(),
        "vscode_ext",
    )?;
    // 写盘前先确认登录态在服务端仍然有效，避免「注入成功但插件一调 API 就登出」。
    crate::modules::codebuddy_inject::ensure_account_live(&account_id).await?;
    let outcome =
        crate::modules::codebuddy_inject::inject_vscode_ext(&account_id, user_data_dir.as_deref())?;
    logger::log_info(&format!(
        "[CodeBuddy CN VSCode Ext] 注入完成: account_id={}, db={}",
        account_id,
        outcome.written.join(", ")
    ));
    serde_json::to_value(&outcome).map_err(|error| format!("序列化注入结果失败: {error}"))
}

#[tauri::command]
pub async fn sync_codebuddy_cn_to_workbuddy(app: AppHandle) -> Result<i32, String> {
    let started_at = Instant::now();
    logger::log_info("[CodeBuddy CN -> WorkBuddy] 开始同步账号");

    let synced_count = codebuddy_cn_account::sync_accounts_to_workbuddy()?;

    let _ = crate::modules::tray::update_tray_menu(&app);

    logger::log_info(&format!(
        "[CodeBuddy CN -> WorkBuddy] 同步完成: count={}, elapsed={}ms",
        synced_count,
        started_at.elapsed().as_millis()
    ));

    Ok(synced_count as i32)
}

#[cfg(test)]
mod wxide_mapping_tests {
    use super::codebuddy_payload_from_wxide;
    use crate::models::wxide::WxideOAuthCompletePayload;
    use serde_json::json;

    // 全部使用占位值，不引入真实账号数据。
    fn sample_payload(status: Option<String>) -> WxideOAuthCompletePayload {
        WxideOAuthCompletePayload {
            email: "wxide-mapping-test@example.invalid".to_string(),
            uid: Some("test-uid".to_string()),
            nickname: Some("test-nickname".to_string()),
            enterprise_id: Some("test-enterprise-id".to_string()),
            enterprise_name: Some("test-enterprise-name".to_string()),
            access_token: "test-access-token".to_string(),
            refresh_token: Some("test-refresh-token".to_string()),
            token_type: Some("Bearer".to_string()),
            expires_at: Some(1_700_000_000_000),
            domain: Some("copilot.tencent.com".to_string()),
            plan_type: Some("enterprise".to_string()),
            dosage_notify_code: Some("test-dosage-code".to_string()),
            dosage_notify_zh: Some("test-dosage-zh".to_string()),
            dosage_notify_en: Some("test-dosage-en".to_string()),
            payment_type: Some("prepaid".to_string()),
            quota_raw: Some(json!({ "quota": 1 })),
            auth_raw: Some(json!({ "auth": 2 })),
            profile_raw: Some(json!({ "profile": 3 })),
            usage_raw: Some(json!({ "usage": 4 })),
            status,
            status_reason: Some("test-status-reason".to_string()),
        }
    }

    #[test]
    fn maps_every_wxide_field_to_codebuddy_payload() {
        let payload = codebuddy_payload_from_wxide(sample_payload(Some("normal".to_string())));

        assert_eq!(payload.email, "wxide-mapping-test@example.invalid");
        assert_eq!(payload.uid.as_deref(), Some("test-uid"));
        assert_eq!(payload.nickname.as_deref(), Some("test-nickname"));
        assert_eq!(payload.enterprise_id.as_deref(), Some("test-enterprise-id"));
        assert_eq!(
            payload.enterprise_name.as_deref(),
            Some("test-enterprise-name")
        );
        assert_eq!(payload.access_token, "test-access-token");
        assert_eq!(payload.refresh_token.as_deref(), Some("test-refresh-token"));
        assert_eq!(payload.token_type.as_deref(), Some("Bearer"));
        assert_eq!(payload.expires_at, Some(1_700_000_000_000));
        assert_eq!(payload.domain.as_deref(), Some("copilot.tencent.com"));
        assert_eq!(payload.plan_type.as_deref(), Some("enterprise"));
        assert_eq!(
            payload.dosage_notify_code.as_deref(),
            Some("test-dosage-code")
        );
        assert_eq!(payload.dosage_notify_zh.as_deref(), Some("test-dosage-zh"));
        assert_eq!(payload.dosage_notify_en.as_deref(), Some("test-dosage-en"));
        assert_eq!(payload.payment_type.as_deref(), Some("prepaid"));
        assert_eq!(payload.quota_raw, Some(json!({ "quota": 1 })));
        assert_eq!(payload.auth_raw, Some(json!({ "auth": 2 })));
        assert_eq!(payload.profile_raw, Some(json!({ "profile": 3 })));
        assert_eq!(payload.usage_raw, Some(json!({ "usage": 4 })));
        assert_eq!(payload.status.as_deref(), Some("normal"));
        assert_eq!(payload.status_reason.as_deref(), Some("test-status-reason"));

        // 匿名号没有签到概念，映射时按默认值补齐。
        assert!(payload.last_checkin_time.is_none());
        assert_eq!(payload.checkin_streak, 0);
        assert!(payload.checkin_rewards.is_none());
    }

    #[test]
    fn status_none_falls_back_to_normal() {
        let payload = codebuddy_payload_from_wxide(sample_payload(None));
        assert_eq!(payload.status.as_deref(), Some("normal"));
        assert_eq!(payload.status_reason.as_deref(), Some("test-status-reason"));
    }
}
