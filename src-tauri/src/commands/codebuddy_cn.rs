use std::time::Instant;

use tauri::{AppHandle, Emitter};

use crate::models::codebuddy::{CodebuddyAccount, CodebuddyOAuthStartResponse};
use crate::modules::codebuddy_cn_oauth;
use crate::modules::{codebuddy_cn_account, logger};

use crate::modules::login_quota_refresh::{schedule, Login};

#[tauri::command]
pub async fn list_codebuddy_cn_accounts() -> Result<Vec<CodebuddyAccount>, String> {
    tokio::task::spawn_blocking(codebuddy_cn_account::list_accounts_checked)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_codebuddy_cn_account(account_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || codebuddy_cn_account::remove_account(&account_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn delete_codebuddy_cn_accounts(account_ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || codebuddy_cn_account::remove_accounts(&account_ids))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn import_codebuddy_cn_from_json(
    json_content: String,
    webview: tauri::Webview,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Result<Vec<CodebuddyAccount>, String> {
    codebuddy_cn_account::import_from_json(json_content, progress.map(|id| id.channel_on(webview)))
        .await
}

#[tauri::command]
pub async fn import_codebuddy_cn_from_local(
    app: AppHandle,
) -> Result<Vec<CodebuddyAccount>, String> {
    let payload =
        tauri::async_runtime::spawn_blocking(codebuddy_cn_account::import_payload_from_local)
            .await
            .map_err(|error| error.to_string())??;
    let mut local_payload = match payload {
        Some(payload) => payload,
        None => return Err("未在本机 CodeBuddy 客户端中找到登录信息".to_string()),
    };

    match codebuddy_cn_oauth::build_login_from_token(&local_payload.access_token).await {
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
                "[CodeBuddy CN Import Local] 拉取账号资料失败，将保留本地导入结果: {}",
                err
            ));
        }
    }

    // A shared token is not proof of identity. Only the binding-aware
    // maintenance task may retire a duplicate after importing the account.
    let account = tauri::async_runtime::spawn_blocking(move || {
        codebuddy_cn_account::upsert_account(local_payload)
    })
    .await
    .map_err(|error| error.to_string())??;

    schedule(Login::CodebuddyCn, &account.id, false);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(vec![account])
}

#[tauri::command]
pub async fn export_codebuddy_cn_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        codebuddy_cn_account::export_accounts(&account_ids)?
            .response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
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
pub async fn refresh_all_codebuddy_cn_tokens(
    app: AppHandle,
    automatic: Option<bool>,
    account_id: Option<String>,
) -> Result<i32, String> {
    let started_at = Instant::now();
    let automatic = automatic.unwrap_or(false);
    logger::log_info(&format!("[CodeBuddy CN Command] 刷新开始: automatic={automatic}"));

    let results = codebuddy_cn_account::refresh_all_tokens(automatic, account_id.as_deref()).await?;
    if let (Some(_), Some((_, Err(error)))) = (account_id, results.first()) {
        return Err(error.clone());
    }
    let success_count = results.iter().filter(|(_, item)| item.is_ok()).count();
    let failed_count = results.len().saturating_sub(success_count);

    logger::log_info(&format!(
        "[CodeBuddy CN Command] 刷新完成: success={}, failed={}, elapsed={}ms",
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
    reauth_account_id: Option<String>,
) -> Result<CodebuddyAccount, String> {
    logger::log_info(&format!(
        "CodeBuddy CN OAuth complete 命令触发: login_id={}",
        login_id
    ));

    let result: Result<CodebuddyAccount, String> = async {
        let payload = codebuddy_cn_oauth::complete_login(&login_id).await?;
        tokio::task::spawn_blocking(move || {
            codebuddy_cn_account::upsert_account_with_target(payload, reauth_account_id.as_deref())
        })
        .await
        .map_err(|error| error.to_string())?
    }
    .await;

    if let Err(err) = codebuddy_cn_oauth::clear_pending_oauth_login(&login_id) {
        logger::log_warn(&format!(
            "[CodeBuddy CN OAuth] 清理待处理登录状态失败: login_id={}, error={}",
            login_id, err
        ));
    }

    let account = result?;
    schedule(Login::CodebuddyCn, &account.id, true);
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
    crate::modules::wxide_oauth::start_login().await
}

#[tauri::command]
pub async fn codebuddy_cn_wxide_login_complete(
    app: AppHandle,
    login_id: String,
) -> Result<CodebuddyAccount, String> {
    let payload = crate::modules::wxide_oauth::complete_login(&login_id).await?;
    let account = codebuddy_cn_account::upsert_account(payload)?;
    schedule(Login::CodebuddyCn, &account.id, true);
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(account)
}

#[tauri::command]
pub fn codebuddy_cn_wxide_login_cancel(login_id: String) -> Result<(), String> {
    crate::modules::wxide_oauth::cancel_login(&login_id).map(|_| ())
}

#[tauri::command]
pub async fn add_codebuddy_cn_account_with_token(
    app: AppHandle,
    access_token: String,
) -> Result<CodebuddyAccount, String> {
    let payload = codebuddy_cn_oauth::build_login_from_token(&access_token).await?;
    let account = codebuddy_cn_account::upsert_account(payload)?;
    schedule(Login::CodebuddyCn, &account.id, false);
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
    switch_codebuddy_cn_desktop(
        app,
        account_id,
        DesktopSwitchSource::Ui {
            require_launch: require_launch.unwrap_or(false),
            inline_path_recovery: inline_path_recovery.unwrap_or(false),
        },
    )
    .await
}

pub(crate) enum DesktopSwitchSource {
    Ui {
        require_launch: bool,
        inline_path_recovery: bool,
    },
    CockpitCli,
}

pub(crate) async fn switch_codebuddy_cn_desktop(
    app: AppHandle,
    account_id: String,
    source: DesktopSwitchSource,
) -> Result<String, String> {
    let (require_launch, inline_path_recovery) = match source {
        DesktopSwitchSource::Ui {
            require_launch,
            inline_path_recovery,
        } => (require_launch, inline_path_recovery),
        DesktopSwitchSource::CockpitCli => (true, false),
    };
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

    // The account is committed even when the client subsequently reports a launch warning.
    // UI callers already publish their own switch event.
    if matches!(source, DesktopSwitchSource::CockpitCli) {
        if let Err(err) = app.emit(
            "accounts:current-changed",
            serde_json::json!({
                "platformId": "codebuddy_cn",
                "accountId": account_id,
                "reason": "automation-switch",
            }),
        ) {
            logger::log_warn(&format!("[CodeBuddy CN Switch] 通知界面更新当前账号失败: {err}"));
        }
    }

    // Commit CLI pointer & default login state only AFTER Cockpit's authoritative switch succeeds,
    // and execute file I/O off the async runtime thread.
    let cli_account = account.clone();
    if let Ok(Err(error)) = tauri::async_runtime::spawn_blocking(move || {
        crate::modules::codebuddy_cli::select_default_cli_account(
            &cli_account,
            crate::modules::codebuddy_cli::Region::China,
        )
    })
    .await
    {
        logger::log_warn(&format!(
            "[CodeBuddy CN Switch] 同步 CLI 默认登录态失败: {}",
            error
        ));
    }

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
/// 令牌绑定目标（vscode_ext / jetbrains / cli），单次消费，120s 过期。
#[tauri::command]
pub fn issue_inject_confirm_token(target: String) -> Result<String, String> {
    let target = target.trim();
    if target != "vscode_ext" && target != "jetbrains" && target != "cli" {
        return Err(format!("未知注入目标: {target}"));
    }
    let token = crate::modules::inject_confirm_token::issue(target);
    Ok(token)
}

/// 明确确认的本地注入完成后，后台记录服务端诊断。
pub(super) fn schedule_editor_injection_probe(account_id: String) {
    tauri::async_runtime::spawn(async move {
        let result = crate::modules::platform_account_proxy::with_route(
            "codebuddy_cn",
            &account_id,
            async {
                crate::modules::codebuddy_inject::probe_account_liveness(
                    &account_id,
                    crate::utils::http::account_proxy_builder(),
                )
                .await;
                Ok::<(), String>(())
            },
        )
        .await;
        if let Err(error) = result {
            logger::log_warn(&format!("[CodeBuddy CN] 跳过注入后的账号探测: {error}"));
        }
    });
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
    let id = account_id.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        crate::modules::codebuddy_inject::inject_vscode_ext(&id, user_data_dir.as_deref())
    })
    .await
    .map_err(|error| error.to_string())??;
    logger::log_info(&format!(
        "[CodeBuddy CN VSCode Ext] 注入完成: account_id={}, db={}",
        account_id,
        outcome.written.join(", ")
    ));
    schedule_editor_injection_probe(account_id);
    serde_json::to_value(&outcome).map_err(|error| format!("序列化注入结果失败: {error}"))
}

/// 向 CodeBuddy CLI（cbc）注入账号登录态。
///
/// 写的是全局登录态文件（`<CodeBuddyExtension>/Data/Public/auth/*.info`），本机所有
/// cbc 进程都会用到它——与「以指定账号启动 CLI」的环境变量隔离方案不同。
/// 编排（构造载荷 → 写盘 → 校验）在 core 的 `codebuddy_inject::inject_cli`，
/// 本命令只做确认校验与日志。
///
/// 与编辑器注入不同，这里**不做服务端探活**：注入的职责只是把登录态写进目标，
/// 账号在服务端是否还有权限由用户自己判断，工具不该替用户拦。
#[tauri::command]
pub async fn inject_codebuddy_cn_to_cli(
    account_id: String,
    confirm_token: Option<String>,
) -> Result<serde_json::Value, String> {
    crate::modules::inject_confirm_token::consume(
        confirm_token.as_deref().unwrap_or_default(),
        "cli",
    )?;
    let id = account_id.clone();
    let outcome =
        tauri::async_runtime::spawn_blocking(move || crate::modules::codebuddy_inject::inject_cli(&id))
            .await
            .map_err(|error| error.to_string())??;
    logger::log_info(&format!(
        "[CodeBuddy CN CLI] 注入完成: account_id={}, auth_file={}",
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

use crate::modules::codex_native_api::workbuddy_cli::accounts as personal_cli;

#[tauri::command]
pub async fn list_codebuddy_cli_logins() -> Result<Vec<personal_cli::Account>, String> {
    tokio::task::spawn_blocking(personal_cli::list)
        .await.map_err(|_| "CODEBUDDY_CLI_STORAGE".to_owned())?
}

#[tauri::command]
pub async fn schedule_codebuddy_cli_refresh() {
    crate::modules::codex_native_api::workbuddy_cli::credits::schedule();
}

#[tauri::command]
pub async fn codebuddy_cli_recent_usage(account_id: String) -> Result<Vec<serde_json::Value>, String> {
    crate::modules::codex_native_api::workbuddy_cli::credits::recent_usage(account_id)
        .await.map_err(str::to_string)
}

#[tauri::command]
pub async fn update_codebuddy_cli_labels(account_id: String, tags: Vec<String>, notes: String) -> Result<(), String> {
    personal_cli::change(personal_cli::Change::Label { id: account_id, tags, notes }).await
}

#[tauri::command]
pub async fn recycle_codebuddy_cli_accounts(account_ids: Vec<String>) -> Result<(), String> {
    personal_cli::change(personal_cli::Change::Recycle(account_ids)).await
}

#[tauri::command]
pub async fn list_codebuddy_cli_recycled_accounts() -> Result<Vec<personal_cli::RecycledAccount>, String> {
    tokio::task::spawn_blocking(personal_cli::recycled)
        .await.map_err(|_| "CODEBUDDY_CLI_STORAGE".to_owned())?
}

#[tauri::command]
pub async fn restore_codebuddy_cli_recycled_account(recycle_id: uuid::Uuid) -> Result<(), String> {
    personal_cli::change(personal_cli::Change::Restore(recycle_id)).await
}

#[tauri::command]
pub async fn start_codebuddy_cli_login(request_id: String, account_id: Option<String>) -> Result<String,String> {
    personal_cli::sign_in(request_id, account_id).await
}

#[tauri::command]
pub fn cancel_codebuddy_cli_login(request_id: String) {
    personal_cli::cancel(&request_id);
}
