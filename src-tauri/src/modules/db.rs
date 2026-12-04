use super::{antigravity_paths, vscode_inject};
use crate::{models::Account, utils::protobuf};
use base64::{engine::general_purpose, Engine as _};
use rusqlite::{
    Connection, Error as SqliteError, ErrorCode, OptionalExtension, TransactionBehavior,
};
use std::path::{Path, PathBuf};

const AUTH_SYNC_KEY: &str =
    r#"secret://{"extensionId":"google.google-antigravity","key":"antigravity.authSync"}"#;

/// 获取 Antigravity IDE 数据库路径
pub fn get_db_path() -> Result<PathBuf, String> {
    let path = antigravity_paths::state_db_path()?;
    if path.exists() {
        Ok(path)
    } else {
        Err(format!("数据库文件不存在: {:?}", path))
    }
}

pub fn is_unusable_sqlite_database_error(error: &SqliteError) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    ) || is_unusable_sqlite_database_message(&error.to_string())
}

pub fn is_unusable_sqlite_database_message(message: &str) -> bool {
    let lowered = message.to_ascii_lowercase();
    lowered.contains("file is not a database")
        || lowered.contains("not a database")
        || lowered.contains("database disk image is malformed")
}

/// 注入 Token 到指定数据库路径
pub fn inject_token_to_path(
    db_path: &Path,
    access_token: &str,
    refresh_token: &str,
    expiry: i64,
) -> Result<String, String> {
    write_auth_transaction(db_path, |conn| {
        inject_unified_oauth_token(conn, access_token, refresh_token, expiry, None, None, None)?;
        write_enterprise_and_onboarding(conn, None)
    })
}

/// 推导账号的 is_gcp_tos 属性（优先使用 token 中的显式字段，若缺失则通过配额层级返回的 is_gcp_tos 判定）
pub fn resolve_account_is_gcp_tos(account: &Account) -> Option<bool> {
    if let Some(is_gcp_tos) = account.token.is_gcp_tos {
        return Some(is_gcp_tos);
    }
    if let Some(ref quota) = account.quota {
        if let Some(is_gcp_tos) = quota.is_gcp_tos {
            return Some(is_gcp_tos);
        }
    }
    None
}

/// 推导账号的 project_id 属性（优先 token，其次 quota；无合法项目则返回 None，严格过滤无效的 aicode-consumers）
pub fn resolve_account_project_id(account: &Account) -> Option<String> {
    if let Some(ref project_id) = account.token.project_id {
        let trimmed = project_id.trim();
        if !trimmed.is_empty() && trimmed != "aicode-consumers" {
            return Some(trimmed.to_string());
        }
    }
    if let Some(ref quota) = account.quota {
        if let Some(ref project_id) = quota.project_id {
            let trimmed = project_id.trim();
            if !trimmed.is_empty() && trimmed != "aicode-consumers" {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 按账号数据注入 Token 到指定数据库路径。
pub fn inject_account_token_to_path(db_path: &Path, account: &Account) -> Result<String, String> {
    write_auth_transaction(db_path, |conn| write_account_auth(conn, account, true))
}

/// Shared auth can start with an empty profile. Use the IDE's ItemTable schema
/// and stage the whole SQLite update before writing the system credential.
pub(super) fn inject_ide_account_to_profile(
    profile_dir: &Path,
    account: &Account,
    sync_credentials: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let db_path = antigravity_paths::profile_state_db(profile_dir);
    std::fs::create_dir_all(db_path.parent().expect("state.vscdb has a parent"))
        .map_err(|error| format!("创建 IDE 数据库目录失败: {error}"))?;
    let mut conn = Connection::open(&db_path).map_err(|e| format!("打开数据库失败: {e}"))?;
    let has_item_table = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'ItemTable')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| format!("读取 IDE 数据库结构失败: {error}"))?;
    let auth_sync = if has_item_table {
        read_ide_auth_sync(&conn)?
    } else {
        None
    };
    // Keychain access can block on authorization. Check the snapshot again
    // under the write lock before using the result.
    let keep_auth_sync = auth_sync
        .as_deref()
        .is_some_and(|value| ide_auth_sync_matches(value, profile_dir, account));
    commit_auth_transaction(&mut conn, |conn| {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)",
            [],
        )
        .map_err(|error| format!("初始化 IDE 数据库失败: {error}"))?;
        if read_ide_auth_sync(conn)? != auth_sync {
            return Err("IDE authSync 已变更，请重试切号".to_string());
        }
        if auth_sync.is_some() && !keep_auth_sync {
            // The extension publishes this notification from live auth status.
            conn.execute("DELETE FROM ItemTable WHERE key = ?", [AUTH_SYNC_KEY])
                .map_err(|error| format!("清理 IDE authSync 失败: {error}"))?;
        }
        write_account_auth(conn, account, false)?;
        sync_credentials()
    })
}

fn write_account_auth(
    conn: &Connection,
    account: &Account,
    preserve_unknown_user_status: bool,
) -> Result<(), String> {
    inject_unified_oauth_token(
        conn,
        &account.token.access_token,
        &account.token.refresh_token,
        account.token.expiry_timestamp,
        resolve_account_is_gcp_tos(account),
        account.token.id_token.as_deref(),
        Some(&account.email),
    )?;
    let email = account.email.trim();
    if !email.is_empty() {
        inject_user_status(conn, email, preserve_unknown_user_status)?;
    }
    write_enterprise_and_onboarding(conn, resolve_account_project_id(account).as_deref())
}

/// 注入 Token 到 antigravityUnifiedStateSync.oauthToken
pub fn inject_unified_oauth_token_to_path(
    db_path: &Path,
    access_token: &str,
    refresh_token: &str,
    expiry: i64,
) -> Result<(), String> {
    let conn = Connection::open(db_path).map_err(|e| format!("打开数据库失败: {}", e))?;
    inject_unified_oauth_token(&conn, access_token, refresh_token, expiry, None, None, None)
}

fn write_auth_transaction(
    db_path: &Path,
    write: impl FnOnce(&Connection) -> Result<(), String>,
) -> Result<String, String> {
    crate::modules::logger::log_info(&format!("注入 Token 到数据库: {:?}", db_path));
    let mut conn = Connection::open(db_path).map_err(|e| format!("打开数据库失败: {}", e))?;
    commit_auth_transaction(&mut conn, write)?;
    crate::modules::logger::log_info("Token 注入成功");
    Ok(format!("Token 注入成功！\n数据库: {:?}", db_path))
}

fn commit_auth_transaction(
    conn: &mut Connection,
    write: impl FnOnce(&Connection) -> Result<(), String>,
) -> Result<(), String> {
    let transaction = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| format!("启动认证写入事务失败: {error}"))?;
    write(&transaction)?;
    transaction
        .commit()
        .map_err(|error| format!("提交认证写入事务失败: {error}"))
}

fn write_enterprise_and_onboarding(
    conn: &Connection,
    project_id: Option<&str>,
) -> Result<(), String> {
    if let Some(project_id) = project_id {
        inject_enterprise_project_preference(conn, project_id)?;
    } else {
        clear_enterprise_project_preference(conn)?;
    }

    // 注入 Onboarding 标记
    let onboarding_key = "antigravityOnboarding";
    conn.execute(
        "INSERT OR REPLACE INTO ItemTable (key, value) VALUES (?, ?)",
        [onboarding_key, "true"],
    )
    .map_err(|e| format!("写入 Onboarding 标记失败: {}", e))?;

    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdeAuthSync {
    signed_in: bool,
    email: String,
    is_gcp_tos: Option<bool>,
}

fn read_ide_auth_sync(conn: &Connection) -> Result<Option<Vec<u8>>, String> {
    conn.query_row(
        "SELECT COALESCE(CAST(value AS BLOB), X'') FROM ItemTable WHERE key = ?",
        [AUTH_SYNC_KEY],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| format!("读取 IDE authSync 失败: {error}"))
}

fn ide_auth_sync_matches(value: &[u8], profile_dir: &Path, account: &Account) -> bool {
    std::str::from_utf8(value)
        .ok()
        .and_then(|value| vscode_inject::decode_antigravity_ide_secret(value, profile_dir).ok())
        .and_then(|value| serde_json::from_str::<IdeAuthSync>(&value).ok())
        .is_some_and(|status| {
            status.signed_in
                && !status.email.is_empty()
                && status.email.eq_ignore_ascii_case(account.email.trim())
                && resolve_account_is_gcp_tos(account)
                    .is_none_or(|is_gcp_tos| status.is_gcp_tos == Some(is_gcp_tos))
        })
}

fn inject_unified_oauth_token(
    conn: &Connection,
    access_token: &str,
    refresh_token: &str,
    expiry: i64,
    is_gcp_tos: Option<bool>,
    id_token: Option<&str>,
    email: Option<&str>,
) -> Result<(), String> {
    let current_topic = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = ?",
            ["antigravityUnifiedStateSync.oauthToken"],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| format!("读取 Unified OAuth 数据失败: {}", e))?
        .map(|value| {
            general_purpose::STANDARD
                .decode(value)
                .map_err(|e| format!("Unified OAuth Base64 解码失败: {}", e))
        })
        .transpose()?
        .unwrap_or_default();
    let mut topic =
        protobuf::remove_unified_topic_entry(&current_topic, "oauthTokenInfoSentinelKey")?;
    topic = protobuf::remove_unified_topic_entry(&topic, "authStateWithContextSentinelKey")?;

    // 创建 OAuthTokenInfo（二进制）
    let oauth_info = protobuf::create_oauth_info_with_metadata(
        access_token,
        refresh_token,
        expiry,
        is_gcp_tos,
        id_token,
        email,
    );

    // Topic.data: repeated map entry, field 1 = entry
    topic.extend(protobuf::create_unified_topic_entry(
        "oauthTokenInfoSentinelKey",
        &oauth_info,
    ));
    let topic_b64 = general_purpose::STANDARD.encode(&topic);

    conn.execute(
        "INSERT OR REPLACE INTO ItemTable (key, value) VALUES (?, ?)",
        ["antigravityUnifiedStateSync.oauthToken", &topic_b64],
    )
    .map_err(|e| format!("写入新格式失败: {}", e))?;

    Ok(())
}

fn inject_user_status(
    conn: &Connection,
    email: &str,
    preserve_unknown_user_status: bool,
) -> Result<(), String> {
    const USER_STATUS_KEY: &str = "antigravityUnifiedStateSync.userStatus";

    // 检查是否已存在 userStatus；如果已存在且属于同一个账号，绝不覆盖，避免抹掉已缓存的模型与特性
    let existing: Option<Vec<u8>> = conn
        .query_row(
            "SELECT CAST(value AS BLOB) FROM ItemTable WHERE key = ?",
            [USER_STATUS_KEY],
            |row| row.get::<_, Option<Vec<u8>>>(0),
        )
        .optional()
        .map_err(|error| format!("读取 UserStatus 失败: {error}"))?
        .flatten();

    if let Some(existing) = existing {
        let existing_email = general_purpose::STANDARD
            .decode(existing.as_slice())
            .ok()
            .and_then(|topic| protobuf::extract_email_from_unified_user_status(&topic));

        if existing_email
            .as_deref()
            .map_or(preserve_unknown_user_status, |previous| {
                previous.eq_ignore_ascii_case(email)
            })
        {
            crate::modules::logger::log_info(
                "antigravityUnifiedStateSync.userStatus 保留现有缓存，由 Language Server 动态同步",
            );
            return Ok(());
        }
        crate::modules::logger::log_info(
            "antigravityUnifiedStateSync.userStatus 属于上一个账号，按新账号重建",
        );
    }

    let payload = protobuf::create_minimal_user_status_payload(email);
    let topic = protobuf::create_unified_topic_entry("userStatusSentinelKey", &payload);
    let topic_b64 = general_purpose::STANDARD.encode(topic);
    conn.execute(
        "INSERT OR REPLACE INTO ItemTable (key, value) VALUES (?, ?)",
        [USER_STATUS_KEY, &topic_b64],
    )
    .map_err(|e| format!("写入 UserStatus 失败: {}", e))?;
    Ok(())
}

fn inject_enterprise_project_preference(conn: &Connection, project_id: &str) -> Result<(), String> {
    let payload = protobuf::create_string_value_payload(project_id);
    let topic = protobuf::create_unified_topic_entry("enterpriseGcpProjectId", &payload);
    let topic_b64 = general_purpose::STANDARD.encode(topic);
    conn.execute(
        "INSERT OR REPLACE INTO ItemTable (key, value) VALUES (?, ?)",
        [
            "antigravityUnifiedStateSync.enterprisePreferences",
            &topic_b64,
        ],
    )
    .map_err(|e| format!("写入 Enterprise Preference 失败: {}", e))?;
    Ok(())
}

fn clear_enterprise_project_preference(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "DELETE FROM ItemTable WHERE key = ?",
        ["antigravityUnifiedStateSync.enterprisePreferences"],
    )
    .map_err(|e| format!("清理 Enterprise Preference 失败: {}", e))?;
    Ok(())
}

/// 写入 serviceMachineId 到数据库
pub fn write_service_machine_id(service_machine_id: &str) -> Result<(), String> {
    let db_path = get_db_path()?;
    let conn = Connection::open(&db_path).map_err(|e| format!("打开数据库失败: {}", e))?;

    conn.execute(
        "INSERT OR REPLACE INTO ItemTable (key, value) VALUES (?, ?)",
        ["storage.serviceMachineId", service_machine_id],
    )
    .map_err(|e| format!("写入 serviceMachineId 失败: {}", e))?;

    crate::modules::logger::log_info(&format!("serviceMachineId 已写入: {}", service_machine_id));
    Ok(())
}

#[cfg(test)]
#[path = "db_tests.rs"]
mod tests;
