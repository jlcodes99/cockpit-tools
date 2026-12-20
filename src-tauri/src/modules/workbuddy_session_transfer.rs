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

static WORKBUDDY_TRANSFER_LOCK: Mutex<()> = Mutex::new(());
static WORKBUDDY_AI_TRANSFER_LOCK: Mutex<()> = Mutex::new(());

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const SQLITE_SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(30);

/// 用户显式指定的额外迁移来源清单，位于 WorkBuddy config root（`~/.workbuddy`）。
/// 被踢号身份可能已从主认证、`.bak`、登出标记中全部消失，此时只有显式 uid 能
/// 作为迁移来源。文件内容为 JSON 字符串数组或 `{ "source_uids": [...] }`。
const EXTRA_SESSION_SOURCES_FILE: &str = "cockpit-session-merge-sources.json";

/// 读取显式迁移来源 uid 清单。文件不存在或格式错误时返回空列表，不影响常规切号。
fn read_extra_session_sources(config_dir: &Path) -> Vec<String> {
    let path = config_dir.join(EXTRA_SESSION_SOURCES_FILE);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let value: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 解析显式迁移来源清单失败: {}",
                error
            ));
            return Vec::new();
        }
    };
    let ids = value
        .get("source_uids")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(ids) = ids else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|uid| !uid.is_empty())
        .filter(|uid| match validate_uid(uid) {
            Ok(()) => true,
            Err(error) => {
                logger::log_warn(&format!(
                    "[WorkBuddy Session Transfer] 跳过非法显式迁移来源 uid({}): {}",
                    uid, error
                ));
                false
            }
        })
        .map(str::to_owned)
        .collect()
}

/// 从 WorkBuddy 会话数据库自动发现"持有活跃本地数据"的账号 uid。
///
/// 被踢号或其他数据账号的身份可能已从认证链（主文件 / 登出标记 / `.bak`）中
/// 全部消失，仅靠认证链推断 source 会漏掉它们，导致切号合并 added=0。这里
/// 直接以 DB 中真实持有活跃 `local` 会话或工作空间的 `user_id` 作为迁移来源，
/// 不依赖任何手工维护的清单文件，做到"切到哪个号，就把其它号的数据都带过去"。
/// 只读打开；任何错误都降级为空列表，不影响常规切号。
fn discover_active_source_uids(config_dir: &Path) -> Vec<String> {
    let db_path = config_dir.join("workbuddy.db");
    if !db_path.is_file() {
        return Vec::new();
    }
    let discovered = (|| -> Result<Vec<String>, String> {
        // 只读打开，避免与运行中的 WorkBuddy 争夺写锁。
        let connection = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|error| format!("打开会话数据库失败: {error}"))?;
        connection
            .busy_timeout(SQLITE_BUSY_TIMEOUT)
            .map_err(|error| format!("设置数据库超时失败: {error}"))?;

        let columns = session_index_columns(&connection)
            .map_err(|error| format!("检查会话表结构失败: {error}"))?;
        let mut uids: Vec<String> = Vec::new();

        if !columns.is_empty() {
            let local_transport = if columns.contains("transport") {
                " AND transport = 'local'"
            } else {
                ""
            };
            let mut query = format!(
                "SELECT DISTINCT user_id FROM sessions \
                 WHERE (deleted_at IS NULL OR deleted_at = -1){local_transport} \
                   AND user_id IS NOT NULL AND user_id != ''"
            );
            let mut stmt = connection
                .prepare(&query)
                .map_err(|error| format!("查询活跃会话来源失败: {error}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|error| format!("读取活跃会话来源失败: {error}"))?;
            for row in rows.flatten() {
                uids.push(row);
            }

            let has_spaces: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'spaces')",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            if has_spaces {
                query = "SELECT DISTINCT user_id FROM spaces \
                         WHERE (deleted_at IS NULL OR deleted_at = -1) \
                           AND user_id IS NOT NULL AND user_id != ''"
                    .to_string();
                let mut stmt = connection
                    .prepare(&query)
                    .map_err(|error| format!("查询活跃空间来源失败: {error}"))?;
                let rows = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(|error| format!("读取活跃空间来源失败: {error}"))?;
                for row in rows.flatten() {
                    uids.push(row);
                }
            }
        }

        // 过滤非法 uid；非法值只跳过并记日志，不影响其他合法来源。
        let mut result: Vec<String> = Vec::new();
        for uid in uids {
            let uid = uid.trim();
            if uid.is_empty() {
                continue;
            }
            match validate_uid(uid) {
                Ok(()) => {
                    if !result.iter().any(|existing| existing == uid) {
                        result.push(uid.to_string());
                    }
                }
                Err(error) => logger::log_warn(&format!(
                    "[WorkBuddy Session Transfer] 跳过数据库中非法的数据来源 uid({}): {}",
                    uid, error
                )),
            }
        }
        Ok(result)
    })();

    match discovered {
        Ok(uids) => uids,
        Err(error) => {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 自动发现数据来源失败，继续按其他候选迁移: {}",
                error
            ));
            Vec::new()
        }
    }
}

/// 显式把指定来源账号的本地会话合并进目标账号（不写认证、不改登录态）。
/// 供主动合并入口调用；`source_uids` 中与 `target_uid` 相同者会被跳过。
pub fn merge_sessions_into_target(
    runtime_dir: &Path,
    source_uids: &[&str],
    target_uid: &str,
) -> Result<WorkbuddySessionTransferReport, String> {
    let mut report = WorkbuddySessionTransferReport::default();
    let target_uid = target_uid.trim();
    validate_uid(target_uid)?;
    let mut seen: Vec<String> = Vec::new();
    for source_uid in source_uids {
        let source_uid = source_uid.trim();
        if source_uid.is_empty() || source_uid == target_uid {
            continue;
        }
        if let Err(error) = validate_uid(source_uid) {
            logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 跳过非法显式合并来源 uid({}): {}",
                source_uid, error
            ));
            continue;
        }
        if seen.iter().any(|uid| uid == source_uid) {
            continue;
        }
        seen.push(source_uid.to_string());
        logger::log_info(&format!(
            "[WorkBuddy Session Transfer] 显式合并来源: source_uid={}, target_uid={}",
            source_uid, target_uid
        ));
        let transfer_report = transfer_local_sessions_with_namespace(
            runtime_dir,
            WorkbuddyAccountScope { uid: source_uid, enterprise_id: None },
            WorkbuddyAccountScope { uid: target_uid, enterprise_id: None },
            "workbuddy",
        )?;
        report.added_conversations += transfer_report.added_conversations;
        report.replaced_conversations += transfer_report.replaced_conversations;
        report.scanned_workspaces += transfer_report.scanned_workspaces;
        report.updated_session_rows += transfer_report.updated_session_rows;
        report.added_pins += transfer_report.added_pins;
        if transfer_report.backup_dir.is_some() {
            report.backup_dir = transfer_report.backup_dir;
        }
    }
    Ok(report)
}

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
    prepare_account_switch_with_explicit_sources(runtime_dir, target, &[])
}

/// 与 [`prepare_account_switch`] 相同，但额外合并显式指定的来源 uid。
/// 显式来源来自用户维护的清单文件；调用方也可通过 `extra_source_uids` 注入。
pub fn prepare_account_switch_with_explicit_sources(
    runtime_dir: &Path,
    target: &WorkbuddyAccount,
    extra_source_uids: &[&str],
) -> Result<WorkbuddySessionTransferReport, String> {
    let mut report = WorkbuddySessionTransferReport::default();
    let (config_dir, _) =
        workbuddy_instance::resolve_workbuddy_runtime_dirs(&runtime_dir.to_string_lossy())?;
    let auth_file = workbuddy_account::workbuddy_auth_file(Some(&config_dir))?;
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

        // 迁移源候选，按优先级排列：
        //   1. 主认证文件里的当前身份（正常切号）；
        //   2. 官方客户端切号前留存的 `workbuddy-desktop.info.bak`（被踢号/登出号的
        //      身份，主文件已被新账号覆盖时的唯一来源）。
        // 逐个尝试，跳过与 target 相同的候选，保证"被踢出的号"也能随切号转移数据。
        let mut candidates: Vec<(String, Option<String>, &'static str)> = Vec::new();

        // 客户端因 401 掉线会留下 .logged-out 标记，常规读取入口因此返回 None；
        // 忽略标记直接读主文件，仍可拿到登出前的上一账号身份。
        let logged_out = if live.is_none() {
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
                        "[WorkBuddy Session Transfer] 读取登出前身份失败: {}",
                        error
                    ));
                    None
                }
            }
        } else {
            None
        };

        for (label, payload) in [
            ("当前认证", live),
            ("登出前认证", logged_out),
        ] {
            if let Some(payload) = payload {
                if let Some(uid) = payload
                    .uid
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    candidates.push((uid.to_string(), payload.enterprise_id.clone(), label));
                }
            }
        }

        // 被踢号场景：主文件已被目标账号覆盖，上一账号 uid 只在官方 .bak 备份里。
        match workbuddy_account::import_switch_source_from_backup_auth_file(&auth_file) {
            Ok(payload) => {
                if let Some(payload) = payload {
                    if let Some(uid) = payload
                        .uid
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        candidates.push((uid.to_string(), payload.enterprise_id.clone(), "切号前备份"));
                    }
                }
            }
            Err(error) => logger::log_warn(&format!(
                "[WorkBuddy Session Transfer] 读取切号前备份身份失败: {}",
                error
            )),
        }

        // 显式来源：被踢号身份可能已从认证链（主文件/.bak/登出标记）中全部消失，
        // 此时只有用户显式维护的 uid 能让其数据随切号迁移。清单文件与调用方注入
        // 的 uid 都加入候选，优先级置于认证链候选之后。
        for uid in read_extra_session_sources(&config_dir) {
            candidates.push((uid, None, "显式来源清单"));
        }
        // 自动发现：以 DB 中真实持有活跃本地数据的账号为来源，不依赖认证链或清单。
        // 这是"切到哪个号就把其它号数据都带过去"的关键——即使被踢号身份已从
        // 认证链彻底消失，只要它的会话/空间还在 DB 里，就会被作为来源合并。
        for uid in discover_active_source_uids(&config_dir) {
            candidates.push((uid, None, "数据库自动发现"));
        }
        for uid in extra_source_uids {
            let uid = uid.trim();
            if uid.is_empty() {
                continue;
            }
            match validate_uid(uid) {
                Ok(()) => candidates.push((uid.to_string(), None, "显式注入")),
                Err(error) => logger::log_warn(&format!(
                    "[WorkBuddy Session Transfer] 跳过非法注入迁移来源 uid({}): {}",
                    uid, error
                )),
            }
        }

        // 去重：同一 uid 可能被多个来源命中（例如备份与当前身份相同），只迁移一次。
        let mut seen: Vec<String> = Vec::new();
        for (source_uid, source_enterprise_id, label) in &candidates {
            if source_uid == &target_uid || seen.iter().any(|uid| uid == source_uid) {
                continue;
            }
            seen.push(source_uid.clone());
            logger::log_info(&format!(
                "[WorkBuddy Session Transfer] 尝试迁移来源({}): source_uid={}, target_uid={}",
                label, source_uid, target_uid
            ));
            let transfer_report = transfer_local_sessions_with_namespace(
                runtime_dir,
                WorkbuddyAccountScope { uid: source_uid, enterprise_id: source_enterprise_id.as_deref() },
                WorkbuddyAccountScope { uid: &target_uid, enterprise_id: target.enterprise_id.as_deref() },
                "workbuddy",
            )?;
            // 合并各来源的报告计数，保持对外报告语义不变。
            report.added_conversations += transfer_report.added_conversations;
            report.replaced_conversations += transfer_report.replaced_conversations;
            report.scanned_workspaces += transfer_report.scanned_workspaces;
            report.updated_session_rows += transfer_report.updated_session_rows;
            report.added_pins += transfer_report.added_pins;
            if transfer_report.backup_dir.is_some() {
                report.backup_dir = transfer_report.backup_dir;
            }
        }
    }

    // Session migration may overlap a credential refresh. Re-read only the
    // bound account, and never substitute another user or enterprise.
    let latest = workbuddy_account::load_account(&target.id).ok_or("账号不存在")?;
    if latest.uid != target.uid || latest.enterprise_id != target.enterprise_id {
        return Err("WORKBUDDY_REAUTH_ACCOUNT_MISMATCH".into());
    }
    workbuddy_account::write_account_to_auth_file(&latest, &auth_file)?;
    Ok(report)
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
    )
}

fn transfer_local_sessions_with_namespace(
    runtime_dir: &Path,
    source: WorkbuddyAccountScope<'_>,
    target: WorkbuddyAccountScope<'_>,
    backup_namespace: &str,
) -> Result<WorkbuddySessionTransferReport, String> {
    let (source_uid, target_uid) = (source.uid, target.uid);
    validate_uid(source_uid)?;
    validate_uid(target_uid)?;
    if source_uid == target_uid {
        return Ok(WorkbuddySessionTransferReport::default());
    }

    let international = backup_namespace == "workbuddy_ai";
    let transfer_lock = if international {
        &WORKBUDDY_AI_TRANSFER_LOCK
    } else {
        &WORKBUDDY_TRANSFER_LOCK
    };
    let _guard = transfer_lock
        .try_lock()
        .map_err(|_| "WorkBuddy 本地会话合并正在进行，请稍后重试".to_string())?;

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
            &|| Ok(prepare_backup()?.join("database")),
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
                &|| Ok(prepare_backup()?.join("legacy-database")),
            )?;
            break;
        }

        match transfer_local_pins(&config_dir, source, target, &|| Ok(prepare_backup()?.join("pins"))) {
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
    crate::modules::atomic_write::write_secret_string_atomic(&target_path, &content)?;
    Ok(added)
}

fn validate_uid(uid: &str) -> Result<(), String> {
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

fn remap_workbuddy_database_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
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
        &prepare_backup()?,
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
    prepare_backup: &PrepareBackup<'_>,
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
        &prepare_backup()?,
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
    backup_dir: &Path,
    data_version: i64,
    update: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let file_name = db_path
        .file_name()
        .ok_or("无法解析 WorkBuddy 数据库文件名")?;
    if let Some(parent) = backup_dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("创建 WorkBuddy 会话备份目录失败: {error}"))?;
    }
    fs::create_dir(backup_dir).map_err(|error| {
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
        transaction
            .commit()
            .map_err(|error| format!("提交 WorkBuddy 会话数据库事务失败: {error}"))?;
        Ok(changed)
    })();
    if result.is_err() {
        if let Err(error) = fs::remove_dir_all(backup_dir) {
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
            &db, from, to, &|| Ok(dir.path().join(backup)),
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
        let transfer = || remap_workbuddy_database_user_id(&db, "old", "new", &unavailable);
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
        let changed = remap_workbuddy_database_user_id(&db, "old", "new", &|| Ok(backup.clone())).unwrap();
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
        let transfer = || remap_legacy_database_user_id(&db, "old", "new", &unavailable);
        assert_eq!(transfer().unwrap(), 0);
        let source = WorkbuddyAccountScope { uid: "old", enterprise_id: None };
        let target = WorkbuddyAccountScope { uid: "new", enterprise_id: None };
        assert_eq!(transfer_local_pins(temp.path(), source, target, &unavailable).unwrap(), 0);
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

    #[test]
    fn reads_extra_session_sources_in_both_formats() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(EXTRA_SESSION_SOURCES_FILE);
        fs::write(&path, r#"["ab750075-uid", "  spaced-uid  ", ""]"#).unwrap();
        assert_eq!(
            read_extra_session_sources(temp.path()),
            vec!["ab750075-uid".to_string(), "spaced-uid".to_string()]
        );
        fs::write(&path, r#"{"source_uids":["obj-uid"]}"#).unwrap();
        assert_eq!(
            read_extra_session_sources(temp.path()),
            vec!["obj-uid".to_string()]
        );
        fs::write(&path, r#"["good-uid", "../evil", "bad\\uid", "good-uid"]"#).unwrap();
        assert_eq!(
            read_extra_session_sources(temp.path()),
            vec!["good-uid".to_string()]
        );
        fs::remove_file(&path).unwrap();
        assert!(read_extra_session_sources(temp.path()).is_empty());
    }

    #[test]
    fn discovers_active_source_uids_from_database() {
        let temp = tempfile::tempdir().unwrap();
        let conn = Connection::open(temp.path().join("workbuddy.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT, user_id TEXT, deleted_at INTEGER, transport TEXT);
             CREATE TABLE spaces (id TEXT, user_id TEXT, deleted_at INTEGER);
             INSERT INTO sessions VALUES
                ('local-a', 'uid-alpha', NULL, 'local'),
                ('local-b', 'uid-beta', -1, 'local'),
                ('cloud-a', 'uid-cloud', NULL, 'cloud'),
                ('deleted-a', 'uid-deleted', 5, 'local'),
                ('dup-a', 'uid-alpha', NULL, 'local');
             INSERT INTO spaces VALUES
                ('space-a', 'uid-space', NULL),
                ('space-del', 'uid-space-deleted', 3);",
        ).unwrap();
        let mut found = discover_active_source_uids(temp.path());
        found.sort();
        // 活跃 local session 的 uid + 活跃 space 的 uid，均去重；cloud/已删除被排除。
        assert_eq!(
            found,
            vec![
                "uid-alpha".to_string(),
                "uid-beta".to_string(),
                "uid-space".to_string(),
            ]
        );
    }

    #[test]
    fn discovers_no_sources_when_database_missing() {
        let temp = tempfile::tempdir().unwrap();
        assert!(discover_active_source_uids(temp.path()).is_empty());
    }

    #[test]
    fn explicit_source_migrates_local_sessions_and_spaces() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("workbuddy.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT, user_id TEXT, deleted_at INTEGER, transport TEXT);
             CREATE TABLE spaces (id TEXT, user_id TEXT, deleted_at INTEGER);
             INSERT INTO sessions VALUES
                ('local-active', 'ab750075', NULL, 'local'),
                ('cloud-keep', 'ab750075', NULL, 'cloud');
             INSERT INTO spaces VALUES ('space-active', 'ab750075', -1);",
        ).unwrap();
        let backup = temp.path().join("backup");
        let changed = remap_workbuddy_database_user_id(
            &db, "ab750075", "target", &|| Ok(backup.clone()),
        ).unwrap();
        assert_eq!(changed, 1);
        let local_owner: String = conn.query_row(
            "SELECT user_id FROM sessions WHERE id='local-active'", [], |r| r.get(0),
        ).unwrap();
        let cloud_owner: String = conn.query_row(
            "SELECT user_id FROM sessions WHERE id='cloud-keep'", [], |r| r.get(0),
        ).unwrap();
        let space_owner: String = conn.query_row(
            "SELECT user_id FROM spaces WHERE id='space-active'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(local_owner, "target");
        assert_eq!(cloud_owner, "ab750075");
        assert_eq!(space_owner, "target");
    }

    #[test]
    fn explicit_merge_skips_target_and_duplicates() {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("workbuddy.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT, user_id TEXT, deleted_at INTEGER, transport TEXT);
             INSERT INTO sessions VALUES ('local-active', 'kicked', NULL, 'local');",
        ).unwrap();
        let report = merge_sessions_into_target(
            temp.path(),
            &["target", "kicked", "kicked"],
            "target",
        ).unwrap();
        assert_eq!(report.updated_session_rows, 1);
        let owner: String = conn.query_row(
            "SELECT user_id FROM sessions WHERE id='local-active'", [], |r| r.get(0),
        ).unwrap();
        assert_eq!(owner, "target");
    }
}
