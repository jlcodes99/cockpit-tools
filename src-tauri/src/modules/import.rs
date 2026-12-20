use crate::models;
use crate::modules;
use crate::utils;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tauri::Emitter;

// ==================== 辅助结构体和函数 ====================

#[derive(Debug, Deserialize)]
pub struct OldToolAccount {
    pub email: String,
    pub name: Option<String>,
    pub token: models::TokenData,
}

#[derive(Debug, Deserialize)]
struct ExtensionCredentialsFile {
    accounts: HashMap<String, ExtensionCredential>,
}

const EXTENSION_SECRET_STORAGE_KEYS: [&str; 2] = [
    "antigravity.autoTrigger.credentials",
    "antigravity.autoTrigger.credential",
];
const EXTENSION_SECRET_STORAGE_EXTENSION_IDS: [&str; 2] = [
    "jlcodes.antigravity-cockpit",
    "jlcodes99.antigravity-cockpit",
];

#[derive(Debug, Deserialize)]
struct ExtensionCredential {
    pub email: Option<String>,
    #[serde(rename = "refreshToken", alias = "refresh_token")]
    pub refresh_token: Option<String>,
    #[serde(rename = "projectId", alias = "project_id")]
    pub project_id: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ExtensionImportProgressPayload {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub email: Option<String>,
}

fn emit_extension_import_progress(
    app: Option<&tauri::AppHandle>,
    phase: &str,
    current: usize,
    total: usize,
    email: Option<&str>,
) {
    let Some(app_handle) = app else {
        return;
    };
    let payload = ExtensionImportProgressPayload {
        phase: phase.to_string(),
        current,
        total,
        email: email.map(|value| value.to_string()),
    };
    let _ = app_handle.emit("accounts:extension-import-progress", payload);
}

fn is_probably_email(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut parts = trimmed.split('@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if parts.next().is_some() {
        return false;
    }
    !local.is_empty() && domain.contains('.')
}

fn normalize_extension_credentials(
    accounts: HashMap<String, ExtensionCredential>,
) -> HashMap<String, ExtensionCredential> {
    let mut filtered = HashMap::new();
    for (key, mut item) in accounts {
        let email = item.email.clone().unwrap_or(key).trim().to_lowercase();
        let refresh_token = item
            .refresh_token
            .clone()
            .unwrap_or_default()
            .trim()
            .to_string();

        if !is_probably_email(&email) || refresh_token.is_empty() {
            continue;
        }

        item.email = Some(email.clone());
        item.refresh_token = Some(refresh_token);
        filtered.insert(email, item);
    }
    filtered
}

fn resolve_antigravity_user_data_dir() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        return crate::modules::antigravity_paths::default_user_data_dir()
            .ok()
            .map(|path| path.to_string_lossy().to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir()?;
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("Antigravity IDE")
                .to_string_lossy()
                .to_string(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg_config_home) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg_config_home.trim();
            if !trimmed.is_empty() {
                return Some(format!("{}/Antigravity IDE", trimmed));
            }
        }
        let home = dirs::home_dir()?;
        return Some(
            home.join(".config")
                .join("Antigravity IDE")
                .to_string_lossy()
                .to_string(),
        );
    }
    #[allow(unreachable_code)]
    None
}

fn extension_secret_storage_sources() -> Vec<(Option<String>, &'static str)> {
    resolve_antigravity_user_data_dir()
        .map(|path| vec![(Some(path), "antigravity")])
        .unwrap_or_default()
}

fn parse_extension_credentials_payload(
    payload: &str,
) -> Result<HashMap<String, ExtensionCredential>, String> {
    if let Ok(parsed) = serde_json::from_str::<ExtensionCredentialsFile>(payload) {
        return Ok(parsed.accounts);
    }

    let single: ExtensionCredential = serde_json::from_str(payload)
        .map_err(|e| format!("解析插件 SecretStorage 凭据失败: {}", e))?;
    let mut accounts = HashMap::new();
    let key = single
        .email
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "__legacy__".to_string());
    accounts.insert(key, single);
    Ok(accounts)
}

fn load_extension_credentials_from_secret_storage(
) -> Result<HashMap<String, ExtensionCredential>, String> {
    for (user_data_dir, source_label) in extension_secret_storage_sources() {
        for extension_id in EXTENSION_SECRET_STORAGE_EXTENSION_IDS {
            // 优先读取多账号 key；只有该 key 不存在时才回退 legacy key
            let mut try_keys: Vec<&str> = Vec::new();
            let multi_key = EXTENSION_SECRET_STORAGE_KEYS[0];
            match modules::vscode_inject::read_antigravity_secret_storage_value(
                extension_id,
                multi_key,
                user_data_dir.as_deref(),
            ) {
                Ok(Some(content)) => {
                    let parsed = parse_extension_credentials_payload(&content).map_err(|e| {
                        format!(
                            "解析 VS Code SecretStorage 失败 (source={}, extensionId={}, key={}): {}",
                            source_label, extension_id, multi_key, e
                        )
                    })?;
                    let normalized = normalize_extension_credentials(parsed);
                    modules::logger::log_info(&format!(
                        "从插件 SecretStorage 读取多账号凭据 source={} extensionId={} count={}",
                        source_label,
                        extension_id,
                        normalized.len()
                    ));
                    return Ok(normalized);
                }
                Ok(None) => {
                    try_keys.push(EXTENSION_SECRET_STORAGE_KEYS[1]);
                }
                Err(err) => {
                    modules::logger::log_warn(&format!(
                        "读取插件 SecretStorage 失败，尝试下一个来源 source={} extensionId={} key={} error={}",
                        source_label, extension_id, multi_key, err
                    ));
                    continue;
                }
            }

            for secret_key in try_keys {
                match modules::vscode_inject::read_antigravity_secret_storage_value(
                    extension_id,
                    secret_key,
                    user_data_dir.as_deref(),
                ) {
                    Ok(Some(content)) => {
                        let parsed = parse_extension_credentials_payload(&content).map_err(|e| {
                            format!(
                                "解析 VS Code SecretStorage 失败 (source={}, extensionId={}, key={}): {}",
                                source_label, extension_id, secret_key, e
                            )
                        })?;
                        let normalized = normalize_extension_credentials(parsed);
                        modules::logger::log_info(&format!(
                            "从插件 SecretStorage 读取 legacy 凭据 source={} extensionId={} count={}",
                            source_label,
                            extension_id,
                            normalized.len()
                        ));
                        return Ok(normalized);
                    }
                    Ok(None) => continue,
                    Err(err) => {
                        modules::logger::log_warn(&format!(
                            "读取插件 SecretStorage 失败，尝试下一个来源 source={} extensionId={} key={} error={}",
                            source_label, extension_id, secret_key, err
                        ));
                    }
                }
            }
        }
    }
    Ok(HashMap::new())
}

// ==================== 导入命令逻辑 ====================

/// 从旧版 ~/.antigravity_tools/ 导入账号
pub async fn import_from_old_tools_logic() -> Result<Vec<models::Account>, String> {
    use std::fs;

    let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
    let old_dir = home.join(".antigravity_tools");

    if !old_dir.exists() {
        return Err("未找到旧版数据目录 ~/.antigravity_tools/".to_string());
    }

    let old_accounts_dir = old_dir.join("accounts");
    if !old_accounts_dir.exists() {
        return Err("未找到旧版账号目录 ~/.antigravity_tools/accounts/".to_string());
    }

    modules::logger::log_info("开始从旧版目录导入账号...");

    let mut imported = Vec::new();

    // 读取旧版索引
    let old_index_path = old_dir.join("accounts.json");
    if old_index_path.exists() {
        let content =
            fs::read_to_string(&old_index_path).map_err(|e| format!("读取旧版索引失败: {}", e))?;

        let old_index: models::AccountIndex =
            serde_json::from_str(&content).map_err(|e| format!("解析旧版索引失败: {}", e))?;

        for summary in old_index.accounts {
            let old_account_path = old_accounts_dir.join(format!("{}.json", summary.id));
            if old_account_path.exists() {
                match fs::read_to_string(&old_account_path) {
                    Ok(account_content) => {
                        match serde_json::from_str::<OldToolAccount>(&account_content) {
                            Ok(old_account) => {
                                // 使用 upsert 导入（避免重复）
                                match modules::upsert_account(
                                    old_account.email.clone(),
                                    old_account.name.clone(),
                                    old_account.token.clone(),
                                ) {
                                    Ok(new_account) => {
                                        modules::logger::log_info(&format!(
                                            "导入账号: {}",
                                            new_account.email
                                        ));
                                        imported.push(new_account);
                                    }
                                    Err(e) => {
                                        modules::logger::log_error(&format!(
                                            "导入账号失败 {}: {}",
                                            old_account.email, e
                                        ));
                                    }
                                }
                            }
                            Err(e) => {
                                modules::logger::log_error(&format!(
                                    "解析账号文件失败 {:?}: {}",
                                    old_account_path, e
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        modules::logger::log_error(&format!(
                            "读取账号文件失败 {:?}: {}",
                            old_account_path, e
                        ));
                    }
                }
            }
        }
    }

    modules::logger::log_info(&format!("导入完成，共导入 {} 个账号", imported.len()));

    // 广播数据变更通知
    if !imported.is_empty() {
        modules::websocket::broadcast_data_changed("import_from_old_tools");
    }

    Ok(imported)
}

pub async fn import_from_desktop_logic() -> Result<models::Account, String> {
    use modules::antigravity_legacy_instance::{resolve_auth_mode, AntigravityDesktopAuthMode};

    enum LocalDesktopAuth {
        Credential(modules::antigravity_credential::AntigravitySystemCredential),
        RefreshToken(String),
    }

    let auth = tokio::task::spawn_blocking(|| match resolve_auth_mode() {
        AntigravityDesktopAuthMode::LegacyStateDb => {
            let path = modules::antigravity_paths::legacy_state_db_path()?;
            read_state_db_refresh_token(&path, "Antigravity").map(LocalDesktopAuth::RefreshToken)
        }
        AntigravityDesktopAuthMode::SystemCredential => {
            modules::antigravity_credential::read_antigravity_desktop_credential()?
                .map(LocalDesktopAuth::Credential)
                .ok_or_else(|| "未找到登录状态，请确保 Antigravity 桌面客户端已登录".to_string())
        }
    })
    .await
    .map_err(|error| format!("读取 Antigravity 登录状态失败: {error}"))??;
    match auth {
        LocalDesktopAuth::Credential(cred) => {
            import_from_system_credential(cred, "Antigravity 桌面客户端").await
        }
        LocalDesktopAuth::RefreshToken(refresh_token) => {
            import_from_refresh_token(refresh_token, "Antigravity 桌面客户端").await
        }
    }
}

/// 从本地 Antigravity IDE 客户端导入当前账号
pub async fn import_from_local_logic() -> Result<models::Account, String> {
    let credential = tokio::task::spawn_blocking(|| {
        if cfg!(target_os = "windows")
            || (cfg!(target_os = "macos")
                && crate::commands::system::antigravity_ide_uses_shared_credentials())
        {
            modules::antigravity_credential::read_preferred_antigravity_credential()?
                .map(Some)
                .ok_or_else(|| "未找到系统凭据，请确保 Antigravity IDE 客户端已登录".to_string())
        } else {
            Ok(None)
        }
    })
    .await
    .map_err(|error| format!("读取 Antigravity IDE 登录状态失败: {error}"))??;
    if let Some(credential) = credential {
        return import_from_system_credential(credential, "Antigravity IDE 系统凭据").await;
    }
    import_from_local_state_db_logic().await
}

pub(crate) async fn import_from_system_credential(
    credential: modules::antigravity_credential::AntigravitySystemCredential,
    source_label: &str,
) -> Result<models::Account, String> {
    if !credential.is_unified_oauth() {
        return import_from_refresh_token(credential.refresh_token, source_label).await;
    }
    let now = chrono::Utc::now().timestamp();
    let expiry_timestamp = credential
        .expiry
        .as_deref()
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|dt| dt.timestamp())
        .unwrap_or(now);
    let email = credential
        .verified_email()
        .or_else(|| credential.id_token_email.clone());
    let mut token = models::TokenData::new(
        credential.access_token.unwrap_or_default(),
        credential.refresh_token,
        (expiry_timestamp - now).max(0),
        email.clone(),
        None,
        None,
    )
    .with_oauth_metadata(
        Some(modules::oauth::UNIFIED_OAUTH_CLIENT_KEY.to_string()),
        credential.id_token,
    )
    .with_granted_scopes(
        credential
            .scope
            .or_else(|| Some(modules::oauth::FLEXIBLE_API_SCOPE.to_string())),
    );
    token.expiry_timestamp = expiry_timestamp;

    if token.access_token.trim().is_empty() || token.expiry_timestamp <= now + 60 {
        if let Ok(refreshed) = modules::antigravity_unified_oauth::refresh_unified_token(
            &token,
            &modules::antigravity_proxy::LaunchProxy::Follow,
        )
        .await
        {
            token = refreshed;
        }
    }
    let mut email = email.or_else(|| token.email.clone());
    let mut display_name = None;
    if !token.access_token.trim().is_empty() {
        if let Ok(info) = modules::oauth::get_user_info(&token.access_token).await {
            if email.is_none() && !info.email.trim().is_empty() {
                email = Some(info.email.trim().to_string());
            }
            display_name = info.get_display_name();
        }
    }
    let email = email.ok_or_else(|| format!("{source_label} 缺少账号邮箱信息"))?;
    token.email = Some(email.clone());

    let account = modules::upsert_account(email.clone(), display_name, token)?;
    modules::logger::log_info(&format!("本地统一授权账号导入成功: {}", email));
    modules::websocket::broadcast_data_changed("import_from_local");
    Ok(account)
}

pub(crate) async fn import_from_refresh_token(
    refresh_token: String,
    source_label: &str,
) -> Result<models::Account, String> {
    if refresh_token.trim().is_empty() {
        return Err(format!("{} refresh_token 为空", source_label));
    }

    modules::logger::log_info(&format!(
        "从{}获取到 refresh_token (len={})",
        source_label,
        refresh_token.len()
    ));

    // 使用 refresh_token 获取新的 access_token
    let token_response = modules::oauth::refresh_access_token(&refresh_token).await?;

    // 获取用户信息
    let user_info = modules::oauth::get_user_info(&token_response.access_token).await?;
    let email = user_info.email.clone();

    // 构建 TokenData
    let token = models::TokenData::new(
        token_response.access_token,
        token_response.refresh_token.unwrap_or(refresh_token),
        token_response.expires_in,
        Some(email.clone()),
        None,
        None,
    )
    .with_oauth_metadata(token_response.oauth_client_key, token_response.id_token)
    .with_granted_scopes(token_response.scope);

    // 添加或更新账号
    let account = modules::upsert_account(email.clone(), user_info.get_display_name(), token)?;

    modules::logger::log_info(&format!("本地账号导入成功: {}", email));

    // 广播数据变更通知
    modules::websocket::broadcast_data_changed("import_from_local");

    Ok(account)
}

pub(super) async fn import_from_local_state_db_logic() -> Result<models::Account, String> {
    modules::logger::log_info("开始从本地 Antigravity IDE 客户端导入...");
    let refresh_token = tokio::task::spawn_blocking(|| {
        let path = modules::db::get_db_path()?;
        read_state_db_refresh_token(&path, "Antigravity IDE")
    })
    .await
    .map_err(|error| format!("读取 Antigravity IDE 登录状态失败: {error}"))??;
    import_from_refresh_token(refresh_token, "Antigravity IDE state.vscdb").await
}

fn read_state_db_refresh_token(path: &std::path::Path, client: &str) -> Result<String, String> {
    use base64::{engine::general_purpose, Engine as _};
    use rusqlite::{OpenFlags, OptionalExtension};

    let conn = rusqlite::Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| format!("打开 {client} 数据库失败: {error}"))?;
    let state_data: String = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = ?",
            ["antigravityUnifiedStateSync.oauthToken"],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("读取 {client} 登录状态失败: {error}"))?
        .ok_or_else(|| format!("未找到登录状态，请确保 {client} 客户端已登录"))?;

    // Base64 解码
    let blob = general_purpose::STANDARD
        .decode(&state_data)
        .map_err(|e| format!("Base64 解码失败: {}", e))?;

    // 解析 protobuf 获取 refresh_token
    let refresh_token = utils::protobuf::extract_refresh_token_from_unified_oauth_token(&blob)
        .ok_or("无法从本地数据解析 refresh_token")?;

    if refresh_token.is_empty() {
        return Err("本地 refresh_token 为空".to_string());
    }

    Ok(refresh_token)
}

fn nonempty_note_value(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn looks_like_google_refresh_token(value: &str) -> bool {
    value.trim().starts_with("1//")
}

fn validate_delimited_email(email: &str) -> Result<(), String> {
    if email.is_empty() || !email.contains('@') {
        return Err("账号格式无效".to_string());
    }
    let (local, domain) = email
        .split_once('@')
        .ok_or_else(|| "账号格式无效".to_string())?;
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        return Err("账号格式无效".to_string());
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct DelimitedAccountLine {
    email: String,
    note_update: modules::account::AccountNoteUpdate,
    refresh_token: Option<String>,
}

fn parse_delimited_account_line(line: &str) -> Result<DelimitedAccountLine, String> {
    let parts: Vec<&str> = line.split("----").map(str::trim).collect();
    if parts.len() < 3 || parts.len() > 5 {
        return Err("待授权账号格式无效".to_string());
    }
    validate_delimited_email(parts[0])?;
    let email = parts[0].to_string();
    if parts.len() == 5 {
        return Ok(DelimitedAccountLine {
            email,
            note_update: modules::account::AccountNoteUpdate {
                note: None,
                account_password: nonempty_note_value(parts[1]),
                aux_email: nonempty_note_value(parts[2]),
                two_factor_secret: nonempty_note_value(parts[3]),
                phone_number: None,
                mail_url: None,
            },
            refresh_token: nonempty_note_value(parts[4]),
        });
    }
    if parts.len() == 4 && looks_like_google_refresh_token(parts[3]) {
        return Ok(DelimitedAccountLine {
            email,
            note_update: modules::account::AccountNoteUpdate {
                note: None,
                account_password: nonempty_note_value(parts[1]),
                two_factor_secret: nonempty_note_value(parts[2]),
                phone_number: None,
                mail_url: None,
                aux_email: None,
            },
            refresh_token: nonempty_note_value(parts[3]),
        });
    }
    Ok(DelimitedAccountLine {
        email,
        note_update: modules::account::AccountNoteUpdate {
            note: None,
            account_password: nonempty_note_value(parts[1]),
            two_factor_secret: nonempty_note_value(parts[2]),
            phone_number: None,
            mail_url: parts.get(3).copied().and_then(nonempty_note_value),
            aux_email: None,
        },
        refresh_token: None,
    })
}

fn find_account_by_email(email: &str) -> Result<Option<models::Account>, String> {
    Ok(modules::list_accounts()?
        .into_iter()
        .find(|account| account.email.eq_ignore_ascii_case(email)))
}

fn import_account_profile_only(
    email: String,
    note_update: modules::account::AccountNoteUpdate,
) -> Result<models::Account, String> {
    if let Some(existing) = find_account_by_email(&email)? {
        return modules::account::update_account_note(&existing.id, note_update);
    }
    modules::account::create_pending_oauth_account(email, note_update)
}

async fn import_delimited_account_line(
    parsed: DelimitedAccountLine,
) -> Result<models::Account, String> {
    if let Some(refresh_token) = parsed
        .refresh_token
        .as_deref()
        .filter(|value| looks_like_google_refresh_token(value))
        .map(str::to_string)
    {
        match modules::oauth::refresh_access_token(&refresh_token).await {
            Ok(token_response) => {
                let token = models::TokenData::new(
                    token_response.access_token,
                    token_response
                        .refresh_token
                        .unwrap_or_else(|| refresh_token.clone()),
                    token_response.expires_in,
                    Some(parsed.email.clone()),
                    None,
                    None,
                )
                .with_oauth_metadata(token_response.oauth_client_key, token_response.id_token)
                .with_granted_scopes(token_response.scope);
                let account = modules::upsert_account(parsed.email.clone(), None, token)?;
                return modules::account::update_account_note(&account.id, parsed.note_update);
            }
            Err(error) => {
                modules::logger::log_error(&format!(
                    "刷新 Token 失败 {}，改为只导入账号资料: {}",
                    parsed.email, error
                ));
            }
        }
    }
    import_account_profile_only(parsed.email, parsed.note_update)
}

/// 每条记录分别解析和保存，成功项仍可入组，失败项带回具体原因。
pub async fn import_from_json_logic(json_content: String) -> Result<FileImportResult, String> {
    let trimmed = json_content.trim();
    let mut result = FileImportResult::default();
    if trimmed.contains("----") && !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        for (index, line) in trimmed
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .enumerate()
        {
            let account = match parse_delimited_account_line(line) {
                Ok(parsed) => import_delimited_account_line(parsed).await,
                Err(error) => Err(error),
            };
            result.record(index, account);
        }
    } else {
        let value: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|error| format!("JSON 格式错误: {error}"))?;
        let entries = match value {
            serde_json::Value::Array(entries) => entries,
            value => vec![value],
        };
        for (index, entry) in entries.into_iter().enumerate() {
            let account = import_json_account(entry, &mut result.failed).await;
            result.record(index, account);
        }
    }
    if !result.imported.is_empty() {
        modules::websocket::broadcast_data_changed("import_from_json");
    }
    Ok(result)
}

async fn import_json_account(
    entry: serde_json::Value,
    failed: &mut Vec<FileImportFailure>,
) -> Result<models::Account, String> {
    // 简化格式: [{"email": "xxx", "refresh_token": "..."}]
    #[derive(Debug, serde::Deserialize)]
    struct SimpleAccount {
        #[serde(default)]
        email: Option<String>,
        #[serde(default, alias = "refreshToken")]
        refresh_token: Option<String>,
        #[serde(default, alias = "pendingOAuth")]
        pending_oauth: bool,
        #[serde(default, alias = "authorizationStatus")]
        authorization_status: Option<String>,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(
            default,
            alias = "account_note",
            alias = "accountNote",
            alias = "note",
            alias = "remark"
        )]
        notes: Option<String>,
        #[serde(
            default,
            alias = "twoFactorSecret",
            alias = "account_two_factor_secret",
            alias = "accountTwoFactorSecret"
        )]
        two_factor_secret: Option<String>,
        #[serde(default, alias = "accountPassword", alias = "password")]
        account_password: Option<String>,
        #[serde(
            default,
            alias = "phoneNumber",
            alias = "account_phone_number",
            alias = "accountPhoneNumber"
        )]
        phone_number: Option<String>,
        #[serde(
            default,
            alias = "mailUrl",
            alias = "mail_address",
            alias = "mailAddress",
            alias = "mail_query_url",
            alias = "mailQueryUrl"
        )]
        mail_url: Option<String>,
        #[serde(
            default,
            alias = "auxEmail",
            alias = "backup_email",
            alias = "backupEmail",
            alias = "recovery_email",
            alias = "recoveryEmail"
        )]
        aux_email: Option<String>,
    }

    if let Ok(simple) = SimpleAccount::deserialize(&entry) {
        let note_update = modules::account::AccountNoteUpdate {
            note: simple.notes,
            two_factor_secret: simple.two_factor_secret,
            account_password: simple.account_password,
            phone_number: simple.phone_number,
            mail_url: simple.mail_url,
            aux_email: simple.aux_email,
        };
        let pending = simple
            .authorization_status
            .as_deref()
            .map(str::trim)
            .is_some_and(|status| {
                status.eq_ignore_ascii_case("pending")
                    || status.eq_ignore_ascii_case("pending_oauth")
            });
        let input = ImportEntry {
            email: simple.email,
            refresh_token: if simple.pending_oauth || pending {
                None
            } else {
                simple.refresh_token.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .or_else(|| entry.get("token").and_then(import_refresh_token))
            },
            tags: simple.tags,
            note_update,
        };
        return import_account_entry(input, failed).await;
    }
    let old = serde_json::from_value::<models::Account>(entry)
        .map_err(|error| format!("JSON 格式错误: {error}"))?;
    let note_update = modules::account::AccountNoteUpdate {
        note: old.notes,
        two_factor_secret: old.two_factor_secret,
        account_password: old.account_password,
        phone_number: old.phone_number,
        mail_url: old.mail_url,
        aux_email: old.aux_email,
    };
    save_imported_account(old.email, old.name, old.token, old.tags, note_update, failed).await
}

// File and paste imports both accept the complete profile and compact export shapes.
fn import_refresh_token(entry: &serde_json::Value) -> Option<String> {
    ["refresh_token", "refreshToken"].into_iter()
        .filter_map(|key| entry.get(key)?.as_str())
        .map(str::trim).find(|s| !s.is_empty()).map(str::to_owned)
}

async fn import_account_entry(
    input: ImportEntry,
    failed: &mut Vec<FileImportFailure>,
) -> Result<models::Account, String> {
    let ImportEntry { email, refresh_token, tags, note_update } = input;
    let Some(refresh_token) = refresh_token else {
        return tokio::task::spawn_blocking(move || {
            modules::account::create_pending_oauth_account_with_tags(
                email.unwrap_or_default(), note_update, tags,
            )
        }).await.map_err(|error| error.to_string())?;
    };
    let response = modules::oauth::refresh_access_token(&refresh_token).await?;
    let email = match email.filter(|value| !value.trim().is_empty()) {
        Some(email) => email,
        None => modules::oauth::get_user_info(&response.access_token).await?.email,
    };
    let token = models::TokenData::new(
        response.access_token,
        response.refresh_token.filter(|value| !value.trim().is_empty()).unwrap_or(refresh_token),
        response.expires_in,
        Some(email.clone()),
        None,
        None,
    )
    .with_oauth_metadata(response.oauth_client_key, response.id_token)
    .with_granted_scopes(response.scope);
    save_imported_account(email, None, token, tags, note_update, failed).await
}

async fn save_imported_account(
    email: String,
    name: Option<String>,
    token: models::TokenData,
    tags: Vec<String>,
    note_update: modules::account::AccountNoteUpdate,
    failed: &mut Vec<FileImportFailure>,
) -> Result<models::Account, String> {
    let (account, warnings) = tokio::task::spawn_blocking(move || {
        let mut account = modules::upsert_account(email, name, token)?;
        let mut warnings = Vec::new();
        if !tags.is_empty() {
            match modules::account::update_account_tags(&account.id, tags) {
                Ok(updated) => account = updated,
                Err(error) => warnings.push(error),
            }
        }
        match modules::account::update_account_note(&account.id, note_update) {
            Ok(updated) => account = updated,
            Err(error) => warnings.push(error),
        }
        Ok::<_, String>((account, warnings))
    })
    .await
    .map_err(|error| error.to_string())??;
    if !warnings.is_empty() {
        failed.push(FileImportFailure {
            email: account.email.clone(),
            error: warnings.join(", "),
        });
    }
    Ok(account)
}

impl FileImportResult {
    fn record(&mut self, index: usize, result: Result<models::Account, String>) {
        match result {
            Ok(account) => self.imported.push(account),
            Err(error) => {
                let label = format!("#{}", index + 1);
                modules::logger::log_error(&format!("导入账号失败 {label}: {error}"));
                self.failed.push(FileImportFailure {
                    email: label,
                    error,
                });
            }
        }
    }
}

#[derive(serde::Serialize, Clone, Default)]
pub struct FileImportResult {
    pub imported: Vec<models::Account>,
    pub failed: Vec<FileImportFailure>,
}

#[derive(serde::Serialize, Clone)]
pub struct FileImportFailure {
    pub email: String,
    pub error: String,
}

#[cfg(test)]
mod import_json_tests {
    use super::*;

    #[tokio::test]
    async fn reports_each_unusable_row_even_when_no_account_was_saved() {
        // Neither entry can reach storage or a network request.
        let result = import_from_json_logic("[null,{}]".into()).await.unwrap();
        assert!(result.imported.is_empty());
        assert_eq!(result.failed.len(), 2);
        assert_eq!(result.failed[0].email, "#1");
        assert_eq!(result.failed[1].email, "#2");
        assert!(result.failed.iter().all(|row| !row.error.is_empty()));
    }

    #[test]
    fn file_import_recognizes_exported_and_nested_credentials_without_overriding_pending() {
        for row in [
            serde_json::json!({"refresh_token": "fixture"}),
            serde_json::json!({"refreshToken": "fixture"}),
            serde_json::json!({"token": {"refresh_token": "fixture"}}),
        ] {
            let input = extract_import_entry(&row, &None).unwrap();
            assert_eq!(input.refresh_token.as_deref(), Some("fixture"));
        }
        let pending = serde_json::json!({"pendingOAuth": true, "refreshToken": "unused"});
        assert!(extract_import_entry(&pending, &None).unwrap().refresh_token.is_none());
    }

    #[tokio::test]
    async fn mixed_file_import_reports_each_skipped_file_and_row() {
        let tmp = tempfile::tempdir().unwrap();
        let path = |name: &str| tmp.path().join(name).to_string_lossy().into_owned();
        std::fs::write(path("bad.json"), "{").unwrap();
        std::fs::write(path("batch.json"), r#"[null, {"pending_oauth":true}, {}]"#).unwrap();
        // These entries fail before touching an account file or the network.
        let result = import_from_files_logic(vec![
            path("missing.json"), path("bad.json"), path("batch.json"),
        ]).await.unwrap();
        assert!(result.imported.is_empty());
        assert_eq!(result.failed.len(), 5);
        assert!(result.failed.iter().all(|failure| !failure.error.is_empty()));
    }

    #[test]
    fn keeps_successes_on_both_sides_of_failed_rows() {
        let mut result = FileImportResult::default();
        for index in 0..3 {
            let account = if index == 1 {
                Err("quota provider offline".to_owned())
            } else {
                Ok(models::Account::new(
                    index.to_string(),
                    format!("fixture-{index}@example.invalid"),
                    models::TokenData::new(String::new(), String::new(), 0, None, None, None),
                ))
            };
            result.record(index, account);
        }
        assert_eq!(result.imported.len(), 2);
        assert_eq!(result.imported[1].id, "2");
        assert_eq!(result.failed.len(), 1);
        assert_eq!(result.failed[0].error, "quota provider offline");
        assert_eq!(result.failed[0].email, "#2");
    }
}

/// 从本地文件导入账号（支持多种 JSON 格式）
pub async fn import_from_files_logic(file_paths: Vec<String>) -> Result<FileImportResult, String> {
    if file_paths.is_empty() {
        return Err("未选择任何文件".to_string());
    }

    let mut result = FileImportResult::default();
    let language = modules::config::get_user_config().language;
    let invalid = modules::i18n::translate(&language, "common.shared.import.invalidJson", &[]);
    let no_account = modules::i18n::translate(&language, "modals.import.noAccountsFound", &[]);
    let mut candidates = Vec::new();
    for (index, path) in file_paths.into_iter().enumerate() {
        // Parse one file at a time off the async runtime. A bad file or row is a
        // reported outcome, not a reason to discard the rest of the selection.
        let source = format!("#{}", index + 1);
        let parsed = tokio::task::spawn_blocking(move || read_import_file(&path))
            .await.map_err(|error| error.to_string()).and_then(|value| value);
        let (entries, fallback_email) = match parsed {
            Ok(parsed) => parsed,
            Err(error) => {
                result.failed.push(FileImportFailure { email: source, error });
                continue;
            }
        };
        if entries.is_empty() {
            result.failed.push(FileImportFailure { email: source, error: no_account.clone() });
            continue;
        }
        let rows = entries.len();
        for (row, item) in entries.into_iter().enumerate() {
            let label = if rows > 1 { format!("{source}.{}", row + 1) } else { source.clone() };
            let Some(entry) = extract_import_entry(&item, &fallback_email) else {
                let error = if item.is_object() { &no_account } else { &invalid };
                result.failed.push(FileImportFailure { email: label, error: error.clone() });
                continue;
            };
            candidates.push((label, entry));
        }
    }

    // Keep progress per account, including a single file containing many accounts.
    let total = candidates.len();
    for (index, (label, entry)) in candidates.into_iter().enumerate() {
        if let Some(app_handle) = crate::get_app_handle() {
            let _ = app_handle.emit("accounts:file-import-progress", serde_json::json!({
                "current": index + 1, "total": total,
                "email": entry.email.as_deref().unwrap_or(""),
            }));
        }
        let email = entry.email.clone().unwrap_or(label);
        match import_account_entry(entry, &mut result.failed).await {
            Ok(account) => result.imported.push(account),
            Err(error) => result.failed.push(FileImportFailure { email, error }),
        }
    }
    if !result.imported.is_empty() {
        modules::websocket::broadcast_data_changed("import_from_files");
    }
    Ok(result)
}

fn read_import_file(path: &str) -> Result<(Vec<serde_json::Value>, Option<String>), String> {
    let path = std::path::Path::new(path);
    let content = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value = serde_json::from_str(content.trim()).map_err(|error| error.to_string())?;
    let entries = match value {
        serde_json::Value::Array(items) => items,
        item => vec![item],
    };
    let filename_email = path.file_stem().and_then(|s| s.to_str())
        .map(|s| s.replace("_at_", "@").replace("_AT_", "@"))
        .filter(|s| s.contains('@'));
    Ok((entries, filename_email))
}

struct ImportEntry {
    email: Option<String>,
    refresh_token: Option<String>,
    tags: Vec<String>,
    note_update: modules::account::AccountNoteUpdate,
}

/// 从 JSON 值中提取 ImportEntry
fn extract_import_entry(
    value: &serde_json::Value,
    fallback_email: &Option<String>,
) -> Option<ImportEntry> {
    let obj = value.as_object()?;

    let pending_oauth = obj
        .get("pending_oauth")
        .or_else(|| obj.get("pendingOAuth"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);

    let refresh_token = if pending_oauth {
        None
    } else {
        Some(import_refresh_token(value).or_else(|| value.get("token").and_then(import_refresh_token))?)
    };

    // 提取 email：顶层
    let email = obj
        .get("email")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| fallback_email.clone());

    let tags = obj
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|val| val.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();

    let read_string = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| obj.get(*key).and_then(|value| value.as_str()))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    };
    let notes = read_string(&["notes", "note", "account_note", "accountNote", "remark"]);
    let two_factor_secret = read_string(&[
        "two_factor_secret",
        "twoFactorSecret",
        "account_two_factor_secret",
        "accountTwoFactorSecret",
    ]);
    let account_password = read_string(&["account_password", "accountPassword", "password"]);
    let phone_number = read_string(&[
        "phone_number",
        "phoneNumber",
        "account_phone_number",
        "accountPhoneNumber",
    ]);
    let mail_url = read_string(&[
        "mail_url",
        "mailUrl",
        "mail_address",
        "mailAddress",
        "mail_query_url",
        "mailQueryUrl",
    ]);
    let aux_email = read_string(&[
        "aux_email",
        "auxEmail",
        "backup_email",
        "backupEmail",
        "recovery_email",
        "recoveryEmail",
    ]);

    Some(ImportEntry {
        email,
        refresh_token,
        tags,
        note_update: modules::account::AccountNoteUpdate {
            note: notes,
            two_factor_secret,
            account_password,
            phone_number,
            mail_url,
            aux_email,
        },
    })
}

/// 从 VS Code SecretStorage 导入插件账号
pub async fn import_from_extension_credentials(
    app: Option<&tauri::AppHandle>,
) -> Result<usize, String> {
    let parsed_accounts = load_extension_credentials_from_secret_storage()?;

    if parsed_accounts.is_empty() {
        return Ok(0);
    }

    // 现有账号邮箱，用于“仅新增”导入（已存在账号一律跳过，不覆盖）
    let existing_accounts = modules::list_accounts()?;
    let mut existing_emails = HashSet::new();
    for acc in existing_accounts {
        existing_emails.insert(acc.email.trim().to_lowercase());
    }

    let mut imported_count = 0;
    let mut imported_account_ids: Vec<String> = Vec::new();
    let candidates: Vec<(String, ExtensionCredential)> = parsed_accounts.into_iter().collect();
    let total_candidates = candidates.len();

    for (index, (key, item)) in candidates.into_iter().enumerate() {
        let email = item.email.unwrap_or_else(|| key.clone());
        emit_extension_import_progress(app, "import", index + 1, total_candidates, Some(&email));
        let refresh_token = match item.refresh_token {
            Some(token) if !token.trim().is_empty() => token,
            _ => continue,
        };

        if existing_emails.contains(&email.trim().to_lowercase()) {
            modules::logger::log_info(&format!("插件导入跳过已存在账号: {}", email));
            continue;
        }

        match modules::oauth::refresh_access_token(&refresh_token).await {
            Ok(token_response) => {
                let user_info = modules::oauth::get_user_info(&token_response.access_token).await?;
                let token = models::TokenData::new(
                    token_response.access_token,
                    token_response.refresh_token.unwrap_or(refresh_token),
                    token_response.expires_in,
                    Some(user_info.email.clone()),
                    item.project_id.clone(),
                    None,
                )
                .with_oauth_metadata(token_response.oauth_client_key, token_response.id_token)
                .with_granted_scopes(token_response.scope);

                match modules::add_account(
                    user_info.email.clone(),
                    user_info.get_display_name(),
                    token,
                ) {
                    Ok(account) => {
                        imported_count += 1;
                        imported_account_ids.push(account.id.clone());
                        existing_emails.insert(account.email.trim().to_lowercase());
                    }
                    Err(e) => {
                        modules::logger::log_error(&format!("导入账号失败 {}: {}", email, e));
                    }
                }
            }
            Err(e) => {
                modules::logger::log_error(&format!("刷新 Token 失败 {}: {}", email, e));
            }
        }
    }

    let total_refresh = imported_account_ids.len();
    for (index, account_id) in imported_account_ids.into_iter().enumerate() {
        let mut account = match modules::load_account(&account_id) {
            Ok(value) => value,
            Err(e) => {
                modules::logger::log_warn(&format!("导入后加载账号失败 {}: {}", account_id, e));
                continue;
            }
        };
        emit_extension_import_progress(
            app,
            "quota",
            index + 1,
            total_refresh,
            Some(&account.email),
        );
        match modules::fetch_quota_with_fresh_token(&mut account, true).await {
            Ok(quota) => {
                if let Err(e) = modules::update_account_quota(&account, quota) {
                    modules::logger::log_warn(&format!(
                        "导入后刷新订阅失败 {}: {}",
                        account.email, e
                    ));
                }
            }
            Err(e) => {
                modules::logger::log_warn(&format!("导入后刷新配额失败 {}: {}", account.email, e));
            }
        }
    }

    if imported_count > 0 {
        modules::websocket::broadcast_data_changed("extension_sync");
    }

    Ok(imported_count)
}

pub(crate) fn serialize_accounts_for_export(
    accounts: Vec<models::Account>,
) -> Result<String, String> {
    #[derive(serde::Serialize)]
    struct SimpleAccount {
        email: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        refresh_token: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pending_oauth: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        two_factor_secret: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_password: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        phone_number: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mail_url: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        aux_email: Option<String>,
    }

    let simplified: Vec<SimpleAccount> = accounts
        .into_iter()
        .map(|account| SimpleAccount {
            email: account.email,
            refresh_token: (!account.pending_oauth
                && !account.token.refresh_token.trim().is_empty())
            .then_some(account.token.refresh_token),
            pending_oauth: account.pending_oauth,
            tags: account.tags,
            notes: account.notes,
            two_factor_secret: account.two_factor_secret,
            account_password: account.account_password,
            phone_number: account.phone_number,
            mail_url: account.mail_url,
            aux_email: account.aux_email,
        })
        .collect();

    let json =
        serde_json::to_string_pretty(&simplified).map_err(|e| format!("序列化失败: {}", e))?;

    Ok(json)
}
