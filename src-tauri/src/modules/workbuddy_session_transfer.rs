//! WorkBuddy 本地会话跨账号合并。
//!
//! WorkBuddy 5.x 将会话正文按 UID 存在 `WorkBuddyExtension/Data`，并在每个
//! 实例的 `workbuddy.db` 中按 `user_id` 过滤会话。旧版使用
//! `CodeBuddyExtension/Data` 与 `codebuddy-sessions.vscdb`，因此切号时需要按
//! 当前真实落盘结构同步正文并重映射索引。

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::models::workbuddy::WorkbuddyAccount;
use crate::modules::codebuddy_session_transfer::PrepareBackup;
use crate::modules::{codebuddy_session_transfer, logger, workbuddy_account, workbuddy_instance};

#[path = "workbuddy_switch_journal.rs"]
pub(super) mod journal;
#[path = "workbuddy_session_rollback.rs"]
mod rollback;

static WORKBUDDY_TRANSFER_LOCK: Mutex<()> = Mutex::new(());
static WORKBUDDY_AI_TRANSFER_LOCK: Mutex<()> = Mutex::new(());

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const SQLITE_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkbuddySessionTransferReport {
    pub added_conversations: usize,
    pub replaced_conversations: usize,
    pub updated_session_rows: usize,
    pub scanned_workspaces: usize,
    pub added_pins: usize,
    pub backup_dir: Option<PathBuf>,
}

#[derive(Clone, Copy)]
struct WorkbuddyAccountScope<'a> {
    uid: &'a str,
    enterprise_id: Option<&'a str>,
}

pub(crate) fn schedule_recovery() -> Result<(), String> {
    journal::schedule_recovery()
}

/// Official WorkBuddy AI (international) config root (`~/.workbuddy-ai`).
pub fn get_default_workbuddy_ai_config_dir() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
    Ok(home.join(".workbuddy-ai"))
}

/// 在写入目标账号认证前合并来源账号的本地会话。
///
/// `runtime_dir` 可以是 WorkBuddy config root，也可以是其 Electron `app` 目录。
pub fn prepare_account_switch(
    runtime_dir: &Path,
    target: &WorkbuddyAccount,
) -> Result<WorkbuddySessionTransferReport, String> {
    let (config_dir, _) =
        workbuddy_instance::resolve_workbuddy_runtime_dirs(&runtime_dir.to_string_lossy())?;
    let auth_file = workbuddy_account::workbuddy_auth_file(Some(&config_dir))?;
    journal::Journal::recover_login(&auth_file)?;
    let share = crate::modules::config::get_user_config().workbuddy_share_sessions_on_switch;
    let live = match workbuddy_account::import_payload_from_auth_file(&auth_file, true) {
        Ok(session) => session,
        Err(error) if share => return Err(error),
        Err(error) => {
            logger::log_warn(&format!("[WorkBuddy] Cannot read pre-switch session: {error}"));
            None
        }
    };
    if let Some(session) = live.as_ref() {
        workbuddy_account::renewal::preserve_before_switch(session)?;
    }
    if share {
        let target_uid = target
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or("目标 WorkBuddy 账号缺少 UID，无法共享本地会话")?;

        let current = match live {
            Some(payload) => Some(workbuddy_account::SwitchIdentity::from(payload)),
            None => {
                // 客户端因 401 掉线后会留下 .logged-out 标记，常规读取入口因此
                // 返回 None。此时旧认证文件里仍有上一账号的 uid，必须取出来做
                // 迁移源，否则掉线后第一次切号会整段跳过合并。
                match workbuddy_account::import_switch_source_from_auth_file(&auth_file) {
                    Ok(payload) => {
                        if payload.is_some() {
                            logger::log_info(
                                "[WorkBuddy Session Transfer] 检测到登出标记，使用登出前身份作为迁移源",
                            );
                        }
                        payload
                    }
                    Err(error) => {
                        logger::log_warn(&format!(
                            "[WorkBuddy Session Transfer] 读取登出前身份失败，跳过迁移: {}",
                            error
                        ));
                        None
                    }
                }
            }
        };

        if let Some(current) = current {
            let source_uid = current
                .uid
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or("当前 WorkBuddy 账号缺少 UID，无法共享本地会话")?;
            if source_uid != target_uid {
                let _guard = WORKBUDDY_TRANSFER_LOCK
                    .try_lock()
                    .map_err(|_| "WorkBuddy 本地会话合并正在进行，请稍后重试".to_string())?;
                let prepared = workbuddy_account::prepare_switch_login(target, &auth_file)?;
                let journal = journal::Journal::start(&auth_file, source_uid, target_uid)?;
                let result = transfer_local_sessions_with_namespace(
                    runtime_dir,
                    WorkbuddyAccountScope { uid: source_uid, enterprise_id: current.enterprise_id.as_deref() },
                    WorkbuddyAccountScope { uid: target_uid, enterprise_id: target.enterprise_id.as_deref() },
                    "workbuddy",
                    Some(&journal),
                ).and_then(|report| {
                    workbuddy_account::commit_switch_login(target, &auth_file, prepared, &journal)
                        .map_err(|e| with_backup_dir(e, report.backup_dir.as_deref()))?;
                    Ok(report)
                });
                return finish_transfer(journal, result);
            }
        }
    }
    let latest = workbuddy_account::switch_target(target)?;
    workbuddy_account::write_account_to_auth_file(&latest, &auth_file)?;
    Ok(WorkbuddySessionTransferReport::default())
}

fn finish_transfer(
    journal: journal::Journal,
    result: Result<WorkbuddySessionTransferReport, String>,
) -> Result<WorkbuddySessionTransferReport, String> {
    match (journal.finish(result.is_ok()), result) {
        (Ok(()), result) => result,
        (Err(recovery), Err(error)) => Err(format!("{error} · {recovery}")),
        (Err(cleanup), Ok(report)) => {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 登录成功，暂存记录待清理: {cleanup}"
            ));
            Ok(report)
        }
    }
}

/// 在写入目标 WorkBuddy AI（国际版）账号认证前合并来源账号的本地会话。
///
/// `runtime_dir` 可以是 `~/.workbuddy-ai`，也可以是其 Electron `app` 目录。
pub fn prepare_ai_account_switch_with_enabled(
    runtime_dir: &Path,
    source_uid: Option<&str>,
    source_enterprise_id: Option<&str>,
    target: &WorkbuddyAccount,
    share_sessions: bool,
) -> Result<WorkbuddySessionTransferReport, String> {
    if !share_sessions {
        return Ok(WorkbuddySessionTransferReport::default());
    }
    let target_uid = target
        .uid
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("目标 WorkBuddy AI 账号缺少 UID，无法共享本地会话")?;
    let Some(source_uid) = source_uid.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(WorkbuddySessionTransferReport::default());
    };
    if source_uid == target_uid {
        return Ok(WorkbuddySessionTransferReport::default());
    }
    transfer_local_sessions_with_namespace(
        runtime_dir,
        WorkbuddyAccountScope {
            uid: source_uid,
            enterprise_id: source_enterprise_id,
        },
        WorkbuddyAccountScope {
            uid: target_uid,
            enterprise_id: target.enterprise_id.as_deref(),
        },
        "workbuddy_ai",
        None,
    )
}

fn transfer_local_sessions_with_namespace(
    runtime_dir: &Path,
    source: WorkbuddyAccountScope<'_>,
    target: WorkbuddyAccountScope<'_>,
    backup_namespace: &str,
    journal: Option<&journal::Journal>,
) -> Result<WorkbuddySessionTransferReport, String> {
    let (source_uid, target_uid) = (source.uid, target.uid);
    validate_uid(source_uid)?;
    validate_uid(target_uid)?;
    if source_uid == target_uid {
        return Ok(WorkbuddySessionTransferReport::default());
    }

    let international = backup_namespace == "workbuddy_ai";
    let _guard = if international {
        Some(
            WORKBUDDY_AI_TRANSFER_LOCK
                .try_lock()
                .map_err(|_| "WorkBuddy 本地会话合并正在进行，请稍后重试".to_string())?,
        )
    } else {
        None
    };

    let runtime_dir_string = runtime_dir.to_string_lossy().to_string();
    let (config_dir, electron_data_dir) =
        workbuddy_instance::resolve_workbuddy_runtime_dirs(&runtime_dir_string)?;
    if international {
        reject_symlink_if_exists(&config_dir)?;
        reject_symlink_if_exists(&electron_data_dir)?;
    }
    let scope = crate::modules::backup_storage::scope_for_path(runtime_dir);
    let backup = std::cell::OnceCell::new();
    let prepare_backup = || {
        backup.get_or_init(|| {
            crate::modules::backup_storage::behavior_backup_dir(backup_namespace, &scope, &operation_id())
        }).clone()
    };

    let transfer = || {
        let mut report = WorkbuddySessionTransferReport::default();
        if !international {
            for (label, extension_data_dir) in select_extension_data_roots(source_uid)? {
                let file_report = codebuddy_session_transfer::sync_history_between_accounts(
                    journal,
                    &extension_data_dir,
                    source_uid,
                    target_uid,
                    &|| Ok(prepare_backup()?.join(label)),
                )
                .map_err(workbuddy_error)?;
                report.added_conversations += file_report.added_conversations;
                report.replaced_conversations += file_report.replaced_conversations;
                report.scanned_workspaces += file_report.scanned_workspaces;
            }
        }

        report.updated_session_rows += remap_workbuddy_database_user_id(
            &config_dir.join("workbuddy.db"),
            source_uid,
            target_uid,
            DatabaseWrite::Live(&|| Ok(prepare_backup()?.join("database")), journal),
        )?;
        for legacy_db in [
            electron_data_dir.join("codebuddy-sessions.vscdb"),
            config_dir.join("codebuddy-sessions.vscdb"),
        ] {
            if !legacy_db.is_file() {
                continue;
            }
            report.updated_session_rows += remap_legacy_database_user_id(
                &legacy_db,
                source_uid,
                target_uid,
                DatabaseWrite::Live(&|| Ok(prepare_backup()?.join("legacy-database")), journal),
            )?;
            break;
        }

        match transfer_local_pins(journal, &config_dir, source, target, &|| {
            Ok(prepare_backup()?.join("pins"))
        }) {
            Ok(added) => report.added_pins = added,
            Err(error) => logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 置顶任务同步失败: {error}"
            )),
        }
        Ok::<_, String>(report)
    };

    let transfer_result = transfer();
    // Remove empty operations without touching snapshots from successful writes.
    let backup_dir = backup.into_inner().and_then(Result::ok).and_then(|backup_root| match fs::remove_dir(&backup_root) {
        Ok(()) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => Some(backup_root),
        Err(error) => {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 清理空备份目录失败({}): {error}",
                backup_root.display()
            ));
            Some(backup_root)
        }
    });
    let mut report =
        transfer_result.map_err(|error| with_backup_dir(error, backup_dir.as_deref()))?;
    report.backup_dir = backup_dir;

    logger::log_info(&format!(
        "[WorkBuddy Session Transfer] 合并完成: namespace={}, source_uid={}, target_uid={}, workspaces={}, added={}, replaced={}, db_rows={}, pins={}",
        backup_namespace,
        source_uid,
        target_uid,
        report.scanned_workspaces,
        report.added_conversations,
        report.replaced_conversations,
        report.updated_session_rows,
        report.added_pins
    ));
    if report.backup_dir.is_some() {
        let _ = crate::modules::backup_storage::prune_behavior_backups(backup_namespace, &scope);
    }
    Ok(report)
}

fn pinned_conversation_paths(
    config_dir: &Path,
    scope: WorkbuddyAccountScope<'_>,
) -> Result<[PathBuf; 3], String> {
    let enterprise_id = scope
        .enterprise_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or("personal");
    validate_uid(scope.uid)?;
    validate_uid(enterprise_id)?;
    let storage = config_dir.join("storage");
    let account = storage.join(format!("user-{}-{enterprise_id}", scope.uid));
    let legacy_account = storage.join(format!("user-{}", scope.uid));
    let global = account.join("global");
    for directory in [&storage, &account, &global, &legacy_account] {
        reject_symlink_if_exists(directory)?;
    }
    Ok([
        global.join("conversations.json"),
        account.join("conversations.json"),
        legacy_account.join("conversations.json"),
    ])
}

fn read_conversation_namespace(path: &Path) -> Result<Map<String, Value>, String> {
    reject_symlink_if_exists(path)?;
    match fs::read_to_string(path) {
        Ok(raw) => {
            let namespace: Map<String, Value> = serde_json::from_str(&raw)
                .map_err(|error| format!("解析 WorkBuddy 置顶任务失败: {error}"))?;
            if namespace.get("pinned").is_some_and(|items| !items.is_array()) {
                return Err(format!("WorkBuddy 置顶任务字段不是列表: {}", path.display()));
            }
            Ok(namespace)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(error) => Err(format!("读取 WorkBuddy 置顶任务失败: {error}")),
    }
}

fn pinned_items(namespace: &Map<String, Value>) -> impl Iterator<Item = &Value> {
    namespace
        .get("pinned")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn pinned_id(item: &Value) -> Option<&str> {
    item.get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
}

fn transfer_local_pins(
    journal: Option<&journal::Journal>,
    config_dir: &Path,
    source: WorkbuddyAccountScope<'_>,
    target: WorkbuddyAccountScope<'_>,
    prepare_backup: &PrepareBackup<'_>,
) -> Result<usize, String> {
    let db_path = config_dir.join("workbuddy.db");
    let [source_path, source_legacy, source_uid_legacy] =
        pinned_conversation_paths(config_dir, source)?;
    let mut source_pins = Vec::new();
    for path in [&source_path, &source_legacy, &source_uid_legacy] {
        source_pins.extend(pinned_items(&read_conversation_namespace(path)?).cloned());
    }
    if source_pins.is_empty() || !db_path.is_file() {
        return Ok(0);
    }

    // The session transfer has already assigned the local index to the target.
    // Cloud conversations may also have cached rows, with a different transport.
    reject_sqlite_symlinks(&db_path)?;
    let connection =
        Connection::open_with_flags(&db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| format!("打开 WorkBuddy 置顶任务索引失败: {error}"))?;
    let columns = session_index_columns(&connection)
        .map_err(|error| format!("读取 WorkBuddy 置顶任务索引结构失败: {error}"))?;
    if columns.is_empty() {
        return Ok(0);
    }
    // 官方 5.12+ 用 deleted_at = -1 表示未删除（旧版为 NULL），两者都要识别
    let sql = if columns.contains("transport") {
        "SELECT id FROM sessions WHERE user_id = ?1 AND (deleted_at IS NULL OR deleted_at = -1) AND transport = 'local'"
    } else {
        "SELECT id FROM sessions WHERE user_id = ?1 AND (deleted_at IS NULL OR deleted_at = -1)"
    };
    let local_ids = connection
        .prepare(sql)
        .and_then(|mut query| {
            query
                .query_map([target.uid], |row| row.get::<_, String>(0))?
                .collect::<Result<HashSet<_>, _>>()
        })
        .map_err(|error| format!("读取 WorkBuddy 本地任务失败: {error}"))?;
    source_pins.retain(|item| pinned_id(item).is_some_and(|id| local_ids.contains(id)));
    if source_pins.is_empty() {
        return Ok(0);
    }

    let [target_path, target_legacy, target_uid_legacy] =
        pinned_conversation_paths(config_dir, target)?;
    let mut namespace = read_conversation_namespace(&target_path)?;
    let mut pins: Vec<Value> = pinned_items(&namespace).cloned().collect();
    let mut seen: HashSet<String> = pins
        .iter()
        .filter_map(pinned_id)
        .map(str::to_owned)
        .collect();
    for path in [&target_legacy, &target_uid_legacy] {
        pins.extend(
            pinned_items(&read_conversation_namespace(path)?)
                .filter(|item| pinned_id(item).is_some_and(|id| seen.insert(id.to_owned())))
                .cloned(),
        );
    }
    let target_count = pins.len();
    pins.extend(
        source_pins
            .into_iter()
            .filter(|item| pinned_id(item).is_some_and(|id| seen.insert(id.to_owned()))),
    );
    let added = pins.len() - target_count;
    if added == 0 {
        return Ok(0);
    }

    namespace.insert("pinned".into(), Value::Array(pins));
    if target_path.is_file() {
        let backup_dir = prepare_backup()?;
        fs::create_dir(&backup_dir)
            .map_err(|error| format!("创建 WorkBuddy 置顶任务备份目录失败: {error}"))?;
        if let Err(error) = fs::copy(&target_path, backup_dir.join("conversations.json")) {
            let _ = fs::remove_dir_all(backup_dir);
            return Err(format!("备份 WorkBuddy 置顶任务失败: {error}"));
        }
    }
    let content = serde_json::to_string_pretty(&namespace).map_err(|error| error.to_string())?;
    if let Some(journal) = journal {
        journal.write_text(&target_path, &content)?;
    } else {
        crate::modules::atomic_write::write_secret_string_atomic(&target_path, &content)?;
    }
    Ok(added)
}

pub(super) fn validate_uid(uid: &str) -> Result<(), String> {
    let trimmed = uid.trim();
    if trimmed.is_empty() || trimmed != uid {
        return Err("WorkBuddy UID 为空或包含首尾空白".to_string());
    }
    if uid.contains('/') || uid.contains('\\') || uid.contains("..") || uid.contains('\0') {
        return Err("WorkBuddy UID 包含不安全的路径字符".to_string());
    }
    let mut components = Path::new(uid).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err("WorkBuddy UID 不是安全的单级路径".to_string()),
    }
}

fn select_extension_data_roots(source_uid: &str) -> Result<Vec<(&'static str, PathBuf)>, String> {
    let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
    #[cfg(target_os = "macos")]
    let base = home.join("Library").join("Application Support");
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Local"));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = home.join(".local").join("share");

    let current = base.join("WorkBuddyExtension").join("Data");
    if account_has_history(&current, source_uid)? {
        return Ok(vec![("workbuddy-extension", current)]);
    }

    let legacy = base.join("CodeBuddyExtension").join("Data");
    if account_has_history(&legacy, source_uid)? {
        return Ok(vec![("legacy-codebuddy-extension", legacy)]);
    }
    Ok(Vec::new())
}

fn account_has_history(extension_data_dir: &Path, uid: &str) -> Result<bool, String> {
    let account_root = extension_data_dir.join(uid);
    if !account_root.is_dir() {
        return Ok(false);
    }
    reject_symlink_if_exists(&account_root)?;
    for entry in fs::read_dir(&account_root).map_err(|error| {
        format!(
            "读取 WorkBuddy 会话根目录失败: path={}, error={}",
            account_root.display(),
            error
        )
    })? {
        let entry = entry.map_err(|error| format!("读取 WorkBuddy 会话目录失败: {}", error))?;
        let metadata = fs::symlink_metadata(entry.path())
            .map_err(|error| format!("读取 WorkBuddy 会话目录属性失败: {}", error))?;
        if metadata.is_dir()
            && !metadata.file_type().is_symlink()
            && entry.path().join(uid).join("history").is_dir()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn session_index_columns(connection: &Connection) -> rusqlite::Result<HashSet<String>> {
    connection.prepare("SELECT name FROM pragma_table_info('sessions')")?
        .query_map([], |row| row.get(0))?
        .collect()
}

// 5.12+ resolves a local project by its primary/create folder. Reuse a
// matching active space only when its identity AND full set of bound folders
// agree. Keep the source space (and its own settings) for the return switch.
// This map lives only on the transfer connection, never in the official DB.
fn matching_local_spaces(
    conn: &Connection,
    columns: &HashSet<String>,
    source_uid: &str,
    target_uid: &str,
) -> rusqlite::Result<bool> {
    if !["transport", "device_id", "name", "primary_folder_path", "create_folder_path",
        "source_kind", "status", "created_at"].iter().all(|name| columns.contains(*name))
        || !conn.query_row(
            "SELECT count(*)=2 FROM pragma_table_info('space_folders') WHERE name IN ('space_id','path')",
            [], |row| row.get::<_,bool>(0),
        )?
    {
        return Ok(false);
    }
    conn.execute_batch("CREATE TEMP TABLE matching_spaces(source TEXT PRIMARY KEY, destination TEXT NOT NULL)")?;
    conn.execute(
        "WITH local AS MATERIALIZED (
             SELECT id, user_id, device_id, name, source_kind, created_at,
                    COALESCE(primary_folder_path,create_folder_path) AS folder
             FROM spaces
             WHERE user_id IN (?1,?2) AND transport='local' AND status='active'
               AND (deleted_at IS NULL OR deleted_at=-1)
               AND COALESCE(primary_folder_path,create_folder_path,'') != ''
         ), folders AS (
             SELECT space_id, json_group_array(path) AS paths FROM (
                 SELECT space_id,path FROM space_folders JOIN local ON local.id=space_id
                 ORDER BY space_id,path
             ) GROUP BY space_id
         ), ranked AS (
             SELECT id,user_id,first_value(id) OVER (
                 PARTITION BY device_id,name,source_kind,folder,paths
                 ORDER BY (user_id=?2) DESC,created_at,id
             ) AS destination
             FROM local LEFT JOIN folders ON space_id=id
         )
         INSERT INTO temp.matching_spaces SELECT id,destination FROM ranked
         WHERE user_id=?1 AND id!=destination",
        [source_uid, target_uid],
    )?;
    Ok(true)
}

enum DatabaseWrite<'a> {
    Live(&'a PrepareBackup<'a>, Option<&'a journal::Journal>),
    RecoveryCopy,
}

fn remap_workbuddy_database_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    write: DatabaseWrite<'_>,
) -> Result<usize, String> {
    if !db_path.is_file() {
        return Ok(0);
    }
    let mut connection = open_session_database(db_path)?;
    let data_version = sqlite_data_version(&connection)?;

    let columns = session_index_columns(&connection)
        .map_err(|error| format!("检查 WorkBuddy 会话数据库结构失败: {error}"))?;
    if columns.is_empty() {
        return Ok(0);
    }
    // A cached cloud row remains owned by its original account.
    let local_transport = if columns.contains("transport") {
        " AND transport = 'local'"
    } else {
        ""
    };
    let space_columns = connection.prepare("SELECT name FROM pragma_table_info('spaces')")
        .and_then(|mut stmt| stmt.query_map([], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<HashSet<_>>>())
        .map_err(|error| format!("检查 WorkBuddy 工作空间数据库结构失败: {error}"))?;
    let has_spaces = !space_columns.is_empty();
    let has_space_id = has_spaces && columns.contains("space_id");
    let reuse = has_space_id && matching_local_spaces(&connection, &space_columns, source_uid, target_uid)
        .map_err(|error| format!("读取 WorkBuddy 工作空间索引失败: {error}"))?;
    let mut space_filter = "user_id = ?1 AND user_id != ?2 AND (deleted_at IS NULL OR deleted_at = -1)".to_owned();
    if space_columns.contains("transport") {
        space_filter.push_str(" AND transport = 'local'");
    }
    if reuse {
        space_filter.push_str(" AND id NOT IN (SELECT source FROM temp.matching_spaces)");
    }

    let session_updates: bool = connection
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM sessions WHERE user_id = ?1 AND user_id != ?2 AND (deleted_at IS NULL OR deleted_at = -1){local_transport})"),
            [source_uid, target_uid],
            |row| row.get(0),
        )
        .map_err(|error| format!("读取 WorkBuddy 会话索引失败: {error}"))?;
    let space_updates: bool = if has_spaces {
        connection
            .query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM spaces WHERE {space_filter})"),
                [source_uid, target_uid],
                |row| row.get(0),
            )
            .map_err(|error| format!("读取 WorkBuddy 工作空间索引失败: {}", error))?
    } else {
        false
    };
    if !session_updates && !space_updates {
        return Ok(0);
    }

    let (changed, space_changed) = remap_with_sqlite_snapshot(
        &mut connection,
        db_path,
        write,
        data_version,
        |transaction| {
            let space_changed = if has_spaces {
                transaction.execute(
                    &format!("UPDATE spaces SET user_id = ?2 WHERE {space_filter}"),
                    [source_uid, target_uid],
                )?
            } else {
                0
            };
            // Only adjust references on the local sessions moving in this
            // transaction. Existing target sessions and cloud caches stay put.
            let mut assignment = String::from("user_id = ?2");
            if has_space_id {
                assignment.push_str(", space_id = CASE WHEN space_id IS NULL OR space_id='-1' THEN space_id ");
                if reuse {
                    assignment.push_str(
                        "WHEN space_id IN (SELECT source FROM temp.matching_spaces)
                         THEN (SELECT destination FROM temp.matching_spaces WHERE source=sessions.space_id) ",
                    );
                }
                assignment.push_str(
                    "WHEN space_id IN (SELECT id FROM spaces WHERE user_id=?2 AND (deleted_at IS NULL OR deleted_at=-1))
                     THEN space_id ELSE NULL END",
                );
            }
            let changed = transaction.execute(
                &format!("UPDATE sessions SET {assignment} WHERE user_id = ?1 AND user_id != ?2 AND (deleted_at IS NULL OR deleted_at = -1){local_transport}"),
                [source_uid, target_uid],
            )?;
            Ok((changed, space_changed))
        },
    )?;
    logger::log_info(&format!(
        "[WorkBuddy Session Transfer] 数据库 user_id 重映射: sessions={}, spaces={}",
        changed, space_changed
    ));
    Ok(changed)
}

fn remap_legacy_database_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    write: DatabaseWrite<'_>,
) -> Result<usize, String> {
    let mut connection = open_session_database(db_path)?;
    let data_version = sqlite_data_version(&connection)?;
    // Ignore malformed or non-session records and only replace the matching account ID.
    let filter = "key LIKE 'session:%' AND CASE WHEN typeof(value) = 'text' AND json_valid(value)
                  THEN json_extract(value, '$.userId') = ?1 ELSE 0 END";
    let has_updates: bool = connection
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM ItemTable WHERE {filter})"),
            [source_uid],
            |row| row.get(0),
        )
        .map_err(|error| format!("检查 WorkBuddy 旧版会话数据库失败: {error}"))?;
    if !has_updates {
        return Ok(0);
    }
    remap_with_sqlite_snapshot(
        &mut connection,
        db_path,
        write,
        data_version,
        |transaction| {
            transaction.execute(
                &format!(
                    "UPDATE ItemTable SET value = json_set(value, '$.userId', ?2) WHERE {filter}"
                ),
                [source_uid, target_uid],
            )
        },
    )
}

fn open_session_database(path: &Path) -> Result<Connection, String> {
    reject_sqlite_symlinks(path)?;
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|error| format!("打开 WorkBuddy 会话数据库失败({}): {error}", path.display()))?;
    connection
        .busy_timeout(SQLITE_BUSY_TIMEOUT)
        .map_err(|error| format!("设置 WorkBuddy 会话数据库超时失败: {error}"))?;
    Ok(connection)
}

fn sqlite_data_version(connection: &Connection) -> Result<i64, String> {
    connection
        .pragma_query_value(None, "data_version", |row| row.get(0))
        .map_err(|error| format!("读取 WorkBuddy 会话数据库版本失败: {error}"))
}

fn remap_with_sqlite_snapshot<T>(
    connection: &mut Connection,
    db_path: &Path,
    write: DatabaseWrite<'_>,
    data_version: i64,
    update: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let file_name = db_path
        .file_name()
        .ok_or("无法解析 WorkBuddy 数据库文件名")?;
    let DatabaseWrite::Live(prepare_backup, journal) = write else {
        // Recovery computes the exact projected rows on a disposable copy.
        let transaction = connection.transaction().map_err(|e| e.to_string())?;
        let result = update(&transaction).map_err(|e| e.to_string())?;
        transaction.commit().map_err(|e| e.to_string())?;
        return Ok(result);
    };
    let backup_dir = prepare_backup()?;
    if let Some(parent) = backup_dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建 WorkBuddy 会话备份目录失败: {error}"))?;
    }
    fs::create_dir(&backup_dir).map_err(|error| {
        format!(
            "创建 WorkBuddy 会话数据库备份目录失败({}): {error}",
            backup_dir.display()
        )
    })?;
    let snapshot = backup_dir.join(file_name);
    let result = (|| {
        backup_sqlite_database(connection, &snapshot).map_err(|error| {
            format!(
                "备份或校验 WorkBuddy 会话数据库失败({}): {error}",
                db_path.display()
            )
        })?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| format!("开启 WorkBuddy 会话数据库事务失败: {error}"))?;
        // SQLite data_version values are comparable only on the same connection.
        if sqlite_data_version(&transaction)? != data_version {
            return Err("WorkBuddy 会话数据库已被其他进程修改，请重试切号".to_string());
        }
        let changed = update(&transaction)
            .map_err(|error| format!("更新 WorkBuddy 会话数据库失败: {error}"))?;
        // Do not undo someone else's change if the version check or update
        // failed. Persist the small intent after updating but before commit.
        if let Some(journal) = journal {
            journal.database(db_path, &snapshot)?;
        }
        transaction
            .commit()
            .map_err(|error| format!("提交 WorkBuddy 会话数据库事务失败: {error}"))?;
        Ok(changed)
    })();
    if result.is_err() && journal.is_none() {
        if let Err(error) = fs::remove_dir_all(&backup_dir) {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 清理未使用的会话快照失败({}): {error}",
                backup_dir.display()
            ));
        }
    }
    result
}

fn backup_sqlite_database(source: &Connection, snapshot: &Path) -> Result<(), String> {
    let deadline = Instant::now() + SQLITE_SNAPSHOT_TIMEOUT;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(snapshot).map_err(|error| error.to_string())?;
    let mut destination = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|error| error.to_string())?;
    destination
        .busy_timeout(SQLITE_BUSY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    {
        let backup = Backup::new(source, &mut destination).map_err(|error| error.to_string())?;
        loop {
            if Instant::now() >= deadline {
                return Err("WorkBuddy 会话数据库在线备份超时".into());
            }
            if matches!(
                backup.step(128).map_err(|error| error.to_string())?,
                StepResult::Done
            ) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    destination.progress_handler(10_000, Some(move || Instant::now() >= deadline));
    let journal_mode: String = destination
        .query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if journal_mode != "delete" {
        return Err(format!("无法生成单文件 WorkBuddy 会话快照: {journal_mode}"));
    }
    let status: String = destination
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if status != "ok" {
        return Err(format!("WorkBuddy 会话快照完整性校验失败: {status}"));
    }
    destination.close().map_err(|(_, error)| error.to_string())
}

fn reject_sqlite_symlinks(path: &Path) -> Result<(), String> {
    reject_symlink_if_exists(path)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        reject_symlink_if_exists(Path::new(&sidecar))?;
    }
    Ok(())
}

pub(super) fn with_backup_dir(error: String, backup_dir: Option<&Path>) -> String {
    match backup_dir {
        Some(dir) => format!("{error} · {}", dir.display()),
        None => error,
    }
}

fn reject_symlink_if_exists(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(format!(
            "拒绝通过符号链接读写 WorkBuddy 会话: {}",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "读取 WorkBuddy 会话路径属性失败: path={}, error={}",
            path.display(),
            error
        )),
    }
}

fn operation_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{}", timestamp, std::process::id())
}

fn workbuddy_error(error: String) -> String {
    error
        .replace("CodeBuddy 本地会话", "WorkBuddy 本地会话")
        .replace("CodeBuddy 会话", "WorkBuddy 会话")
        .replace("CodeBuddy IDE", "WorkBuddy IDE")
        .replace("CodeBuddy 工作区", "WorkBuddy 工作区")
        .replace("CodeBuddy 目标", "WorkBuddy 目标")
        .replace("CodeBuddy conversationId", "WorkBuddy conversationId")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_local_space_is_reused_on_round_trip_and_cloud_data_stays_put() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("workbuddy.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions(id TEXT PRIMARY KEY, user_id TEXT, space_id TEXT, transport TEXT, deleted_at INTEGER);
             CREATE TABLE spaces(id TEXT PRIMARY KEY, user_id TEXT, name TEXT, device_id TEXT,
                 primary_folder_path TEXT, create_folder_path TEXT, source_kind TEXT, created_at INTEGER,
                 status TEXT, transport TEXT, deleted_at INTEGER);
             CREATE TABLE space_folders(space_id TEXT, path TEXT, PRIMARY KEY(space_id,path));
             INSERT INTO spaces VALUES
                 ('s1','a','repo','mac','/repo',NULL,'user',1,'active','local',-1),
                 ('s2','b','repo','mac','/repo',NULL,'user',2,'active','local',-1),
                 ('diff','a','repo','mac','/else',NULL,'user',3,'active','local',-1),
                 ('more','a','repo','mac','/repo',NULL,'user',4,'active','local',-1),
                 ('cloud','a','repo','mac','/repo',NULL,'user',5,'active','cloud',-1),
                 ('gone','a','repo','mac','/repo',NULL,'user',6,'active','local',203);
             INSERT INTO space_folders VALUES ('s1','/repo'),('s2','/repo'),('more','/repo'),('more','/docs');
             INSERT INTO sessions VALUES
                 ('one','a','s1','local',-1),('two','b','s2','local',NULL),
                 ('other','a','diff','local',-1),('more','a','more','local',-1),
                 ('remote','a','cloud','cloud',-1),('missing','a','gone','local',-1),
                 ('old','b','untouched','local',-1),('foreign','c','s2','local',-1);",
        ).unwrap();
        let transfer = |from, to, backup: &str| remap_workbuddy_database_user_id(
            &db, from, to, DatabaseWrite::Live(&|| Ok(dir.path().join(backup)), None),
        ).unwrap();
        let owner = |id: &str| conn.query_row(
            "SELECT user_id || ':' || COALESCE(space_id,'-') FROM sessions WHERE id=?1",
            [id], |r| r.get::<_,String>(0),
        ).unwrap();
        let space_owner = |id: &str| conn.query_row(
            "SELECT user_id FROM spaces WHERE id=?1", [id], |r| r.get::<_,String>(0),
        ).unwrap();

        assert_eq!(transfer("a","b","initial"),4);
        assert_eq!(owner("one"), "b:s2");
        assert_eq!(owner("two"), "b:s2");
        assert_eq!(owner("other"), "b:diff");
        assert_eq!(owner("more"), "b:more");
        assert_eq!(owner("missing"), "b:-");
        assert_eq!(owner("old"), "b:untouched");
        assert_eq!(owner("remote"), "a:cloud");
        assert_eq!(space_owner("cloud"), "a");
        assert_eq!(space_owner("s1"), "a");
        assert_eq!(space_owner("gone"), "a");
        assert_eq!(transfer("a","b","noop"),0);
        assert!(!dir.path().join("noop").exists());
        transfer("b","a","return");
        assert_eq!(owner("one"), "a:s1");
        assert_eq!(owner("two"), "a:s1");
        assert_eq!(owner("foreign"), "c:s2");
        assert_eq!(space_owner("s2"), "b");
        assert_eq!(space_owner("more"), "a");
        assert_eq!(conn.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_,i64>(0)).unwrap(),8);
    }

    #[test]
    fn session_backup_is_only_required_for_matching_local_data() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("workbuddy.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT, user_id TEXT, deleted_at INTEGER, transport TEXT);
             INSERT INTO sessions VALUES ('cloud', 'old', -1, 'cloud'), ('deleted', 'old', 2, 'local'),
                ('other', 'someone', NULL, 'local');",
        ).unwrap();
        let unavailable = || Err("backup unavailable".to_string());
        let transfer = || remap_workbuddy_database_user_id(&db, "old", "new", DatabaseWrite::Live(&unavailable, None));
        assert_eq!(transfer().unwrap(), 0);
        conn.execute("INSERT INTO sessions VALUES ('active', 'old', -1, 'local')", []).unwrap();
        assert_eq!(transfer().unwrap_err(), "backup unavailable");

        let owner = |connection: &Connection| {
            connection.query_row("SELECT user_id FROM sessions WHERE id = 'active'", [], |row| {
                row.get::<_, String>(0)
            }).unwrap()
        };
        assert_eq!(owner(&conn), "old");
        let backup = temp.path().join("backup");
        let changed = remap_workbuddy_database_user_id(&db, "old", "new", DatabaseWrite::Live(&|| Ok(backup.clone()), None)).unwrap();
        assert_eq!(changed, 1);
        assert_eq!(owner(&conn), "new");
        assert_eq!(owner(&Connection::open(backup.join("workbuddy.db")).unwrap()), "old");
        assert_eq!(transfer().unwrap(), 0);
    }

    #[test]
    fn legacy_sessions_and_pins_skip_backup_when_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("codebuddy-sessions.vscdb");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            r#"CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT);
               INSERT INTO ItemTable VALUES ('session:other', '{"userId":"other"}');"#,
        ).unwrap();
        let unavailable = || Err("backup unavailable".to_string());
        let transfer = || remap_legacy_database_user_id(&db, "old", "new", DatabaseWrite::Live(&unavailable, None));
        assert_eq!(transfer().unwrap(), 0);
        let source = WorkbuddyAccountScope { uid: "old", enterprise_id: None };
        let target = WorkbuddyAccountScope { uid: "new", enterprise_id: None };
        assert_eq!(transfer_local_pins(None, temp.path(), source, target, &unavailable).unwrap(), 0);
        conn.execute(
            r#"INSERT INTO ItemTable VALUES ('session:active', '{"userId":"old"}')"#,
            [],
        ).unwrap();
        assert_eq!(transfer().unwrap_err(), "backup unavailable");
        let owner: String = conn.query_row(
            "SELECT json_extract(value, '$.userId') FROM ItemTable WHERE key='session:active'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(owner, "old");
    }
}
