//! CodeBuddy 本地会话跨账号迁移。
//!
//! 官方客户端将正文按 UID 存在 CodeBuddyExtension 下，同时在每个实例自己的
//! codebuddy-sessions.vscdb 中按 userId 过滤会话。5.0 起客户端又把会话目录
//! （conversations/空间）放进 `~/.codebuddy/codebuddy.db` 的 Catalog，按
//! conversations.user_id 过滤。切号时三处都必须处理，否则新账号看不到会话。

use rusqlite::Connection;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::modules::{atomic_write, logger};

static TRANSFER_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// 仅在有数据需要备份时解析目录；同一次切号的文件和数据库共用一个备份。
pub(super) type PrepareBackup<'a> = dyn Fn() -> Result<PathBuf, String> + 'a;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodebuddySessionTransferReport {
    pub added_conversations: usize,
    pub replaced_conversations: usize,
    pub updated_session_rows: usize,
    pub updated_catalog_rows: usize,
    pub scanned_workspaces: usize,
    skipped_empty_index_workspaces: usize,
}

pub fn extract_codebuddy_uid(session_json: &str) -> Option<String> {
    let value: Value = serde_json::from_str(session_json).ok()?;
    let account_uid = value
        .pointer("/account/uid")
        .or_else(|| value.pointer("/account/id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(uid) = account_uid {
        return Some(uid.to_string());
    }

    value
        .get("accessToken")
        .and_then(Value::as_str)
        .and_then(|value| value.split_once('+').map(|(uid, _)| uid.trim()))
        .filter(|uid| !uid.is_empty())
        .map(ToOwned::to_owned)
}

pub fn transfer_local_sessions(
    user_data_dir: &Path,
    source_uid: &str,
    target_uid: &str,
) -> Result<CodebuddySessionTransferReport, String> {
    validate_uid(source_uid)?;
    validate_uid(target_uid)?;
    if source_uid == target_uid {
        return Ok(CodebuddySessionTransferReport::default());
    }

    let transfer_lock = TRANSFER_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = transfer_lock
        .try_lock()
        .map_err(|_| "CodeBuddy 本地会话合并正在进行，请稍后重试".to_string())?;

    let extension_data_dir = codebuddy_extension_data_dir()?;
    let scope = crate::modules::backup_storage::scope_for_path(user_data_dir);
    let backup = std::cell::OnceCell::new();
    let prepare_backup = || {
        backup.get_or_init(|| {
            crate::modules::backup_storage::behavior_backup_dir("codebuddy", &scope, &operation_id())
        }).clone()
    };

    let report = transfer_codebuddy_history(
        &extension_data_dir,
        user_data_dir,
        codebuddy_catalog_db_path().as_deref(),
        source_uid,
        target_uid,
        &prepare_backup,
    )?;

    if backup.get().is_some() {
        let _ = crate::modules::backup_storage::prune_behavior_backups("codebuddy", &scope);
    }

    logger::log_info(&format!(
        "[CodeBuddy Session Transfer] 合并完成: source_uid={}, target_uid={}, workspaces={}, skipped_empty_index={}, added={}, replaced={}, db_rows={}, catalog_rows={}",
        source_uid,
        target_uid,
        report.scanned_workspaces,
        report.skipped_empty_index_workspaces,
        report.added_conversations,
        report.replaced_conversations,
        report.updated_session_rows,
        report.updated_catalog_rows
    ));
    Ok(report)
}

fn transfer_codebuddy_history(
    extension_data_dir: &Path,
    user_data_dir: &Path,
    catalog_db_path: Option<&Path>,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
) -> Result<CodebuddySessionTransferReport, String> {
    let mut available = HashSet::new();
    let mut report = sync_history(
        None,
        extension_data_dir,
        source_uid,
        target_uid,
        prepare_backup,
        Some(&mut available),
        false,
    )?;
    // A skipped workspace still belongs to its original account. Move only
    // rows whose source conversation is confirmed available in the target.
    let selected = (report.skipped_empty_index_workspaces > 0).then_some(&available);
    report.updated_session_rows = remap_session_database_rows(
        &user_data_dir.join("codebuddy-sessions.vscdb"),
        source_uid,
        target_uid,
        prepare_backup,
        selected,
    )?;
    if let Some(db_path) = catalog_db_path {
        match fs::symlink_metadata(db_path) {
            Ok(_) => {
                report.updated_catalog_rows = remap_catalog_database_user_id(
                    db_path, source_uid, target_uid, prepare_backup, selected,
                )?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("读取 CodeBuddy Catalog 文件失败: {error}")),
        }
    }
    Ok(report)
}

fn validate_uid(uid: &str) -> Result<(), String> {
    let trimmed = uid.trim();
    if trimmed.is_empty() || trimmed != uid {
        return Err("CodeBuddy UID 为空或包含首尾空白".to_string());
    }
    if uid.contains('/') || uid.contains('\\') || uid.contains("..") || uid.contains('\0') {
        return Err("CodeBuddy UID 包含不安全的路径字符".to_string());
    }
    let mut components = Path::new(uid).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err("CodeBuddy UID 不是安全的单级路径".to_string()),
    }
}

fn codebuddy_extension_data_dir() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or("无法获取用户主目录")?;
    #[cfg(target_os = "macos")]
    let root = home
        .join("Library")
        .join("Application Support")
        .join("CodeBuddyExtension");
    #[cfg(target_os = "windows")]
    let root = home
        .join("AppData")
        .join("Local")
        .join("CodeBuddyExtension");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = home.join(".local").join("share").join("CodeBuddyExtension");
    Ok(root.join("Data"))
}

fn operation_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{}", timestamp, std::process::id())
}

type HistoryLog<'a> = Option<&'a crate::modules::workbuddy_session_transfer::journal::Journal>;

fn write_history_index(journal: HistoryLog<'_>, path: &Path, value: &str) -> Result<(), String> {
    match journal {
        Some(journal) => journal.write_text(path, value),
        None => atomic_write::write_string_atomic(path, value),
    }
}

pub(crate) fn sync_history_between_accounts(
    journal: HistoryLog<'_>,
    extension_data_dir: &Path,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
) -> Result<CodebuddySessionTransferReport, String> {
    sync_history(
        journal,
        extension_data_dir,
        source_uid,
        target_uid,
        prepare_backup,
        None,
        true,
    )
}

fn sync_history(
    journal: HistoryLog<'_>,
    extension_data_dir: &Path,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
    mut available: Option<&mut HashSet<String>>,
    allow_shared_workbuddy_junctions: bool,
) -> Result<CodebuddySessionTransferReport, String> {
    let mut report = CodebuddySessionTransferReport::default();
    let source_outer = extension_data_dir.join(source_uid);
    if !source_outer.is_dir() {
        return Ok(report);
    }
    reject_symlink_if_exists(&source_outer)?;
    let target_outer = extension_data_dir.join(target_uid);
    reject_symlink_if_exists(&target_outer)?;

    let ide_entries = fs::read_dir(&source_outer).map_err(|error| {
        format!(
            "读取 CodeBuddy 会话根目录失败: path={}, error={}",
            source_outer.display(),
            error
        )
    })?;

    for ide_entry in ide_entries {
        let ide_entry =
            ide_entry.map_err(|error| format!("读取 CodeBuddy IDE 目录失败: {}", error))?;
        let metadata = fs::symlink_metadata(ide_entry.path())
            .map_err(|error| format!("读取 CodeBuddy IDE 目录属性失败: {}", error))?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            continue;
        }
        let ide_name = ide_entry.file_name();
        let source_account_root = ide_entry.path().join(source_uid);
        let source_history_root = source_account_root.join("history");
        if !source_history_root.is_dir() {
            continue;
        }
        let target_account_root = extension_data_dir
            .join(target_uid)
            .join(&ide_name)
            .join(target_uid);
        reject_symlink_if_exists(&extension_data_dir.join(target_uid).join(&ide_name))?;
        if allow_shared_workbuddy_junctions
            && workbuddy_junctions_share_directory(&source_account_root, &target_account_root)?
        {
            continue;
        }
        reject_symlink_if_exists(&target_account_root)?;
        let target_history_root = target_account_root.join("history");

        let workspaces = fs::read_dir(&source_history_root).map_err(|error| {
            format!(
                "读取 CodeBuddy 工作区会话目录失败: path={}, error={}",
                source_history_root.display(),
                error
            )
        })?;
        for workspace_entry in workspaces {
            let workspace_entry = workspace_entry
                .map_err(|error| format!("读取 CodeBuddy 工作区目录失败: {}", error))?;
            let metadata = fs::symlink_metadata(workspace_entry.path())
                .map_err(|error| format!("读取 CodeBuddy 工作区目录属性失败: {}", error))?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                continue;
            }
            let workspace_name = workspace_entry.file_name();
            let source_workspace = workspace_entry.path();
            let target_workspace = target_history_root.join(&workspace_name);
            reject_symlink_if_exists(&target_workspace)?;
            let delta = merge_workspace_history(
                journal,
                &source_workspace,
                &target_workspace,
                &source_account_root,
                &target_account_root,
                &workspace_name,
                &|| Ok(prepare_backup()?.join("history").join(&ide_name).join(&workspace_name)),
                available.as_deref_mut(),
            )?;
            report.scanned_workspaces += 1;
            report.added_conversations += delta.added_conversations;
            report.replaced_conversations += delta.replaced_conversations;
            report.skipped_empty_index_workspaces += delta.skipped_empty_index_workspaces;
        }
    }
    Ok(report)
}

fn merge_workspace_history(
    journal: HistoryLog<'_>,
    source_workspace: &Path,
    target_workspace: &Path,
    source_account_root: &Path,
    target_account_root: &Path,
    workspace_name: &std::ffi::OsStr,
    prepare_backup: &PrepareBackup<'_>,
    mut available: Option<&mut HashSet<String>>,
) -> Result<CodebuddySessionTransferReport, String> {
    let source_index_path = source_workspace.join("index.json");
    if !source_index_path.is_file() {
        return Ok(CodebuddySessionTransferReport::default());
    }
    let allow_empty = available.is_some();
    let Some(source_index) = read_workspace_index(&source_index_path, allow_empty)? else {
        return Ok(skip_empty_workspace(&source_index_path));
    };

    if !target_workspace.exists() {
        copy_dir_atomic(journal, source_workspace, target_workspace)?;
        copy_auxiliary_workspace_roots(
            journal,
            source_account_root,
            target_account_root,
            workspace_name,
        )?;
        let entries = conversations(&source_index);
        if let Some(available) = available {
            for id in entries.iter().filter_map(conversation_id) {
                if validate_conversation_id(id).is_ok() && target_workspace.join(id).is_dir() {
                    available.insert(id.to_owned());
                }
            }
        }
        return Ok(CodebuddySessionTransferReport {
            added_conversations: entries.len(),
            ..CodebuddySessionTransferReport::default()
        });
    }

    let target_index_path = target_workspace.join("index.json");
    let mut index_backup_created = false;
    let mut backup_index = || {
        let root = prepare_backup()?;
        ensure_workspace_index_backup(&target_index_path, &root, &mut index_backup_created)?;
        Ok::<_, String>(root)
    };
    let mut target_index = match read_workspace_index(&target_index_path, allow_empty)? {
        Some(index) => index,
        None => {
            // An index can be initialized only when the workspace has no
            // existing history whose metadata we cannot reconstruct.
            for entry in fs::read_dir(target_workspace).map_err(|error| {
                format!("读取 CodeBuddy 目标工作区失败: path={}, error={error}", target_workspace.display())
            })? {
                if entry.map_err(|error| format!("读取 CodeBuddy 工作区条目失败: {error}"))?
                    .file_name() != "index.json"
                {
                    return Ok(skip_empty_workspace(&target_index_path));
                }
            }
            if let Some(index) = read_workspace_index(&target_index_path, true)? {
                index
            } else {
                let mut index = source_index.as_object().cloned().unwrap_or_default();
                index.remove("current");
                index.insert("conversations".to_string(), Value::Array(Vec::new()));
                let index = Value::Object(index);
                backup_index()?;
                // Initialize first so an interrupted merge can use the normal
                // indexed path and retry without losing existing directories.
                let serialized = serde_json::to_string_pretty(&index)
                    .map_err(|error| format!("序列化 CodeBuddy 工作区索引失败: {error}"))?;
                write_history_index(journal, &target_index_path, &serialized)?;
                index
            }
        }
    };
    let source_recent = read_workspace_recent(&source_workspace.join("recent.json"))?;
    let target_recent_path = target_workspace.join("recent.json");
    let mut target_recent = read_workspace_recent(&target_recent_path)?;
    let target_had_recent = target_recent_path.is_file();
    let mut source_conversations = conversations(&source_index);
    let mut target_conversations = conversations(&target_index);
    apply_workspace_recent(&mut source_conversations, source_recent.as_ref());
    apply_workspace_recent(&mut target_conversations, target_recent.as_ref());
    if source_recent.is_some() && target_recent.is_none() {
        target_recent = Some(Map::new());
    }
    let mut recent_changed = false;
    let mut target_positions = HashMap::new();
    let mut merged = Vec::with_capacity(target_conversations.len());
    let mut index_changed = false;
    for conversation in target_conversations {
        if let Some(id) = conversation_id(&conversation) {
            if let Some(existing_index) = target_positions.get(id).copied() {
                if conversation_is_newer(&conversation, &merged[existing_index]) {
                    merged[existing_index] = conversation;
                }
                index_changed = true;
                continue;
            }
            target_positions.insert(id.to_string(), merged.len());
        }
        merged.push(conversation);
    }

    let mut report = CodebuddySessionTransferReport::default();
    for source_conversation in source_conversations {
        let Some(id) = conversation_id(&source_conversation) else {
            continue;
        };
        validate_conversation_id(id)?;
        let source_conversation_dir = source_workspace.join(id);
        if !source_conversation_dir.is_dir() {
            logger::log_warn(&format!(
                "[CodeBuddy Session Transfer] 来源会话目录不存在，已跳过: {}",
                source_conversation_dir.display()
            ));
            continue;
        }
        if let Some(available) = available.as_deref_mut() {
            available.insert(id.to_owned());
        }

        match target_positions.get(id).copied() {
            None => {
                let backup_root = &backup_index()?;
                let target_conversation_dir = target_workspace.join(id);
                reject_symlink_if_exists(&target_conversation_dir)?;
                if target_conversation_dir.exists() && !target_conversation_dir.is_dir() {
                    return Err(format!(
                        "CodeBuddy 目标会话路径不是目录: {}",
                        target_conversation_dir.display()
                    ));
                }
                let replace_orphaned = target_conversation_dir.exists();
                if target_conversation_dir.exists() {
                    let backup = backup_root.join("orphaned-conversations").join(id);
                    if !backup.exists() {
                        copy_dir_recursive(&target_conversation_dir, &backup)?;
                    }
                    replace_dir_atomic(
                        journal,
                        &source_conversation_dir,
                        &target_conversation_dir,
                    )?;
                } else {
                    copy_dir_atomic(journal, &source_conversation_dir, &target_conversation_dir)?;
                }
                copy_auxiliary_conversation(
                    journal,
                    source_account_root,
                    target_account_root,
                    workspace_name,
                    id,
                    replace_orphaned,
                    backup_root,
                )?;
                target_positions.insert(id.to_string(), merged.len());
                if let Some(recent) = &mut target_recent {
                    recent_changed |= update_workspace_recent(recent, id, &source_conversation);
                }
                merged.push(source_conversation);
                report.added_conversations += 1;
                index_changed = true;
            }
            Some(target_index) => {
                let target_conversation_dir = target_workspace.join(id);
                reject_symlink_if_exists(&target_conversation_dir)?;
                if target_conversation_dir.exists() && !target_conversation_dir.is_dir() {
                    return Err(format!(
                        "CodeBuddy 目标会话路径不是目录: {}",
                        target_conversation_dir.display()
                    ));
                }
                if !target_conversation_dir.is_dir()
                    || conversation_is_newer(&source_conversation, &merged[target_index])
                {
                    let backup_root = &backup_index()?;
                    if target_conversation_dir.exists() {
                        let backup = backup_root.join("conversations").join(id);
                        if !backup.exists() {
                            copy_dir_recursive(&target_conversation_dir, &backup)?;
                        }
                    }
                    replace_dir_atomic(
                        journal,
                        &source_conversation_dir,
                        &target_conversation_dir,
                    )?;
                    copy_auxiliary_conversation(
                        journal,
                        source_account_root,
                        target_account_root,
                        workspace_name,
                        id,
                        true,
                        backup_root,
                    )?;
                    if let Some(recent) = &mut target_recent {
                        recent_changed |= update_workspace_recent(recent, id, &source_conversation);
                    }
                    merged[target_index] = source_conversation;
                    report.replaced_conversations += 1;
                    index_changed = true;
                }
            }
        }
    }

    merged.sort_by(|left, right| compare_conversation_recency(right, left));
    if let Some(object) = target_index.as_object_mut() {
        object.insert("conversations".to_string(), Value::Array(merged.clone()));
    }

    let source_current = source_index
        .get("current")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    if let Some(source_current) = source_current {
        let current_exists = merged
            .iter()
            .any(|conversation| conversation_id(conversation) == Some(source_current));
        if current_exists
            && target_index.get("current").and_then(Value::as_str) != Some(source_current)
        {
            if let Some(object) = target_index.as_object_mut() {
                object.insert(
                    "current".to_string(),
                    Value::String(source_current.to_string()),
                );
            }
            index_changed = true;
        }
    }

    if index_changed {
        backup_index()?;
        let serialized = serde_json::to_string_pretty(&target_index)
            .map_err(|error| format!("序列化 CodeBuddy 工作区索引失败: {}", error))?;
        write_history_index(journal, &target_index_path, &serialized)?;
    }
    if let Some(recent) = target_recent.filter(|_| recent_changed) {
        if target_had_recent {
            fs::copy(&target_recent_path, prepare_backup()?.join("recent.json"))
                .map_err(|error| format!("备份 CodeBuddy 最近会话索引失败: {error}"))?;
        }
        let serialized = serde_json::to_string_pretty(&recent)
            .map_err(|error| format!("序列化 CodeBuddy 最近会话索引失败: {error}"))?;
        write_history_index(journal, &target_recent_path, &serialized)?;
    }

    Ok(report)
}

fn ensure_workspace_index_backup(
    target_index_path: &Path,
    backup_root: &Path,
    backup_created: &mut bool,
) -> Result<(), String> {
    if *backup_created {
        return Ok(());
    }
    fs::create_dir_all(backup_root).map_err(|error| {
        format!(
            "创建 CodeBuddy 会话备份目录失败: path={}, error={}",
            backup_root.display(),
            error
        )
    })?;
    fs::copy(target_index_path, backup_root.join("index.json")).map_err(|error| {
        format!(
            "备份 CodeBuddy 工作区索引失败: path={}, error={}",
            target_index_path.display(),
            error
        )
    })?;
    *backup_created = true;
    Ok(())
}

fn skip_empty_workspace(path: &Path) -> CodebuddySessionTransferReport {
    logger::log_warn(&format!(
        "[CodeBuddy Session Transfer] 工作区索引为零字节，保留原会话及账号归属: {}",
        path.display()
    ));
    CodebuddySessionTransferReport {
        skipped_empty_index_workspaces: 1,
        ..CodebuddySessionTransferReport::default()
    }
}

fn read_workspace_index(path: &Path, allow_empty: bool) -> Result<Option<Value>, String> {
    reject_symlink_if_exists(path)?;
    let content = fs::read_to_string(path).map_err(|error| {
        format!(
            "读取 CodeBuddy 工作区索引失败: path={}, error={}",
            path.display(),
            error
        )
    })?;
    if allow_empty && content.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(&content).map_err(|error| {
        format!(
            "解析 CodeBuddy 工作区索引失败: path={}, error={}",
            path.display(),
            error
        )
    })?;
    if !value.is_object()
        || value
            .get("conversations")
            .map(|value| !value.is_array())
            .unwrap_or(false)
    {
        return Err(format!("CodeBuddy 工作区索引结构无效: {}", path.display()));
    }
    Ok(Some(value))
}

fn conversations(index: &Value) -> Vec<Value> {
    index
        .get("conversations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn read_workspace_recent(path: &Path) -> Result<Option<Map<String, Value>>, String> {
    reject_symlink_if_exists(path)?;
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("读取 CodeBuddy 最近会话索引失败: {error}")),
    };
    match serde_json::from_str(&content) {
        Ok(recent) => Ok(Some(recent)),
        Err(error) => {
            // CodeBuddy rebuilds this cache from index.json if it cannot decode it.
            logger::log_warn(&format!(
                "CodeBuddy 最近会话索引损坏，按工作区索引合并: path={}, error={error}",
                path.display()
            ));
            Ok(None)
        }
    }
}

// Newer clients persist message times separately and overlay them on index.json.
fn apply_workspace_recent(items: &mut [Value], recent: Option<&Map<String, Value>>) {
    let Some(recent) = recent else { return };
    for item in items {
        if let Some(timestamp) = conversation_id(item)
            .and_then(|id| recent.get(id))
            .and_then(Value::as_str)
            .filter(|value| chrono::DateTime::parse_from_rfc3339(value).is_ok())
        {
            item["lastMessageAt"] = Value::String(timestamp.to_owned());
        }
    }
}

fn update_workspace_recent(recent: &mut Map<String, Value>, id: &str, conversation: &Value) -> bool {
    let time = &conversation["lastMessageAt"];
    let timestamp = time
        .as_str()
        .filter(|value| chrono::DateTime::parse_from_rfc3339(value).is_ok())
        .map(str::to_owned)
        .or_else(|| {
            chrono::DateTime::from_timestamp_millis(time.as_i64()?)
                .map(|time| time.to_rfc3339())
        });
    if let Some(timestamp) = timestamp {
        let value = Value::String(timestamp);
        if recent.get(id) == Some(&value) {
            return false;
        }
        recent.insert(id.to_owned(), value);
        true
    } else {
        recent.remove(id).is_some()
    }
}

fn conversation_id(conversation: &Value) -> Option<&str> {
    conversation.get("id").and_then(Value::as_str)
}

fn validate_conversation_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("CodeBuddy conversationId 包含不安全的路径字符".to_string());
    }
    Ok(())
}

fn reject_symlink_if_exists(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(format!(
            "拒绝通过符号链接读写 CodeBuddy 会话: {}",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "读取 CodeBuddy 会话路径属性失败: path={}, error={}",
            path.display(),
            error
        )),
    }
}

#[cfg(target_os = "windows")]
fn workbuddy_junctions_share_directory(source: &Path, target: &Path) -> Result<bool, String> {
    let is_junction = |path: &Path| -> std::io::Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => junction::exists(path),
            Ok(_) => Ok(false),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    };
    let already_shared = || -> std::io::Result<bool> {
        if !is_junction(target)? || !is_junction(source)? {
            return Ok(false);
        }
        // Aliases of the same history need no file writes. WorkBuddy still remaps its database.
        Ok(source.canonicalize()? == target.canonicalize()?)
    };
    already_shared().map_err(|error| format!("读取 WorkBuddy 会话目录联接失败: {}", error))
}

#[cfg(not(target_os = "windows"))]
fn workbuddy_junctions_share_directory(_source: &Path, _target: &Path) -> Result<bool, String> {
    Ok(false)
}

fn conversation_is_newer(source: &Value, target: &Value) -> bool {
    compare_conversation_recency(source, target) == Ordering::Greater
}

fn compare_conversation_recency(left: &Value, right: &Value) -> Ordering {
    conversation_timestamp(left).cmp(&conversation_timestamp(right))
}

fn conversation_timestamp(conversation: &Value) -> i64 {
    let value = conversation.get("lastMessageAt");
    if let Some(timestamp) = value.and_then(Value::as_i64) {
        return timestamp;
    }
    value
        .and_then(Value::as_str)
        .and_then(|timestamp| chrono::DateTime::parse_from_rfc3339(timestamp).ok())
        .map(|timestamp| timestamp.timestamp_millis())
        .unwrap_or_default()
}

fn copy_auxiliary_workspace_roots(
    journal: HistoryLog<'_>,
    source_account_root: &Path,
    target_account_root: &Path,
    workspace_name: &std::ffi::OsStr,
) -> Result<(), String> {
    for kind in [
        "check-point",
        "file-tree",
        "plan-task",
        "genie-cache",
        "connectors",
    ] {
        let source = source_account_root.join(kind).join(workspace_name);
        if source.is_dir() {
            copy_dir_atomic(
                journal,
                &source,
                &target_account_root.join(kind).join(workspace_name),
            )?;
        }
    }
    Ok(())
}

fn copy_auxiliary_conversation(
    journal: HistoryLog<'_>,
    source_account_root: &Path,
    target_account_root: &Path,
    workspace_name: &std::ffi::OsStr,
    conversation_id: &str,
    replace: bool,
    backup_root: &Path,
) -> Result<(), String> {
    for kind in [
        "check-point",
        "file-tree",
        "plan-task",
        "genie-cache",
        "connectors",
    ] {
        let source = source_account_root
            .join(kind)
            .join(workspace_name)
            .join(conversation_id);
        if !source.is_dir() {
            continue;
        }
        let target = target_account_root
            .join(kind)
            .join(workspace_name)
            .join(conversation_id);
        if replace && target.exists() {
            let backup = backup_root
                .join("auxiliary")
                .join(kind)
                .join(conversation_id);
            if !backup.exists() {
                copy_dir_recursive(&target, &backup)?;
            }
            replace_dir_atomic(journal, &source, &target)?;
        } else if !target.exists() {
            copy_dir_atomic(journal, &source, &target)?;
        }
    }
    Ok(())
}

fn copy_dir_atomic(journal: HistoryLog<'_>, source: &Path, target: &Path) -> Result<(), String> {
    if target.exists() {
        return Ok(());
    }
    let parent = target
        .parent()
        .ok_or_else(|| format!("无法定位目标目录: {}", target.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "创建 CodeBuddy 会话目标目录失败: path={}, error={}",
            parent.display(),
            error
        )
    })?;
    let temp = parent.join(format!(
        ".cockpit-session-tmp-{}-{}",
        std::process::id(),
        operation_id()
    ));
    let result = copy_dir_recursive(source, &temp).and_then(|_| {
        if let Some(journal) = journal {
            journal.tree(target, &temp, None)?;
        }
        fs::rename(&temp, target).map_err(|error| {
            format!(
                "提交 CodeBuddy 会话目录失败: from={}, to={}, error={}",
                temp.display(),
                target.display(),
                error
            )
        })
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result
}

fn replace_dir_atomic(journal: HistoryLog<'_>, source: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("无法定位目标目录: {}", target.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("创建目标目录失败: {}", error))?;
    let temp = parent.join(format!(
        ".cockpit-session-replace-{}-{}",
        std::process::id(),
        operation_id()
    ));
    copy_dir_recursive(source, &temp)?;
    let old = parent.join(format!(
        ".cockpit-session-old-{}-{}",
        std::process::id(),
        operation_id()
    ));
    if let Some(journal) = journal {
        if let Err(error) = journal.tree(target, &temp, target.exists().then_some(old.as_path())) {
            let _ = fs::remove_dir_all(&temp);
            return Err(error);
        }
    }
    if target.exists() {
        fs::rename(target, &old).map_err(|error| {
            format!(
                "暂存旧 CodeBuddy 会话目录失败: from={}, to={}, error={}",
                target.display(),
                old.display(),
                error
            )
        })?;
    }
    if let Err(error) = fs::rename(&temp, target) {
        let _ = fs::remove_dir_all(&temp);
        if old.exists() {
            let _ = fs::rename(&old, target);
        }
        return Err(format!(
            "替换 CodeBuddy 会话目录失败: path={}, error={}",
            target.display(),
            error
        ));
    }
    if journal.is_none() && old.exists() {
        if let Err(error) = fs::remove_dir_all(&old) {
            logger::log_warn(&format!(
                "[CodeBuddy Session Transfer] 清理旧会话临时目录失败: path={}, error={}",
                old.display(),
                error
            ));
        }
    }
    Ok(())
}

fn copy_dir_recursive(source: &Path, target: &Path) -> Result<(), String> {
    let source_metadata = fs::symlink_metadata(source).map_err(|error| {
        format!(
            "读取 CodeBuddy 会话文件属性失败: path={}, error={}",
            source.display(),
            error
        )
    })?;
    if source_metadata.file_type().is_symlink() {
        return Err(format!("拒绝复制符号链接: {}", source.display()));
    }
    if source_metadata.is_file() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建会话文件目录失败: {}", error))?;
        }
        fs::copy(source, target).map_err(|error| {
            format!(
                "复制 CodeBuddy 会话文件失败: from={}, to={}, error={}",
                source.display(),
                target.display(),
                error
            )
        })?;
        return Ok(());
    }
    if !source_metadata.is_dir() {
        return Err(format!(
            "不支持的 CodeBuddy 会话文件类型: {}",
            source.display()
        ));
    }
    fs::create_dir_all(target)
        .map_err(|error| format!("创建 CodeBuddy 会话目录失败: {}", error))?;
    for entry in
        fs::read_dir(source).map_err(|error| format!("读取 CodeBuddy 会话目录失败: {}", error))?
    {
        let entry = entry.map_err(|error| format!("读取 CodeBuddy 会话条目失败: {}", error))?;
        copy_dir_recursive(&entry.path(), &target.join(entry.file_name()))?;
    }
    Ok(())
}

/// Locate the CodeBuddy 5.0+ conversation Catalog.
///
/// The official main process uses `CODEBUDDY_CONFIG_DIR/codebuddy.db` when the
/// environment variable is set and `~/.codebuddy/codebuddy.db` otherwise.
fn codebuddy_catalog_db_path() -> Option<PathBuf> {
    if let Some(config_dir) = std::env::var_os("CODEBUDDY_CONFIG_DIR") {
        let config_dir = PathBuf::from(config_dir);
        if !config_dir.as_os_str().is_empty() {
            return Some(config_dir.join("codebuddy.db"));
        }
    }
    dirs::home_dir().map(|home| home.join(".codebuddy").join("codebuddy.db"))
}

fn catalog_table_exists(connection: &Connection, name: &str) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [name],
            |row| row.get(0),
        )
        .map_err(|error| format!("读取 CodeBuddy Catalog 表失败: {error}"))
}

/// Remap active Catalog rows so the target account can actually see the
/// migrated sessions/spaces. Deleted rows keep their original owner.
fn remap_catalog_database_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
    selected: Option<&HashSet<String>>,
) -> Result<usize, String> {
    if selected.is_some_and(HashSet::is_empty) {
        return Ok(0);
    }
    reject_symlink_if_exists(db_path)?;
    let mut connection = Connection::open(db_path).map_err(|error| {
        format!(
            "打开 CodeBuddy Catalog 数据库失败: path={}, error={}",
            db_path.display(),
            error
        )
    })?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|error| format!("设置 CodeBuddy Catalog 数据库超时失败: {}", error))?;

    if !catalog_table_exists(&connection, "conversations")? {
        // Older clients do not have a Catalog yet; the legacy merge is enough.
        return Ok(0);
    }
    // 仅用与 UPDATE 相同的范围判断是否需备份。VACUUM INTO 不能在事务内运行。
    let scope = if let Some(ids) = selected {
        let transaction = connection
            .transaction()
            .map_err(|error| format!("开启 CodeBuddy Catalog 事务失败: {error}"))?;
        transaction
            .execute_batch("CREATE TEMP TABLE selected_conversations (id TEXT PRIMARY KEY)")
            .map_err(|error| format!("准备 CodeBuddy Catalog 会话范围失败: {error}"))?;
        let mut insert = transaction
            .prepare("INSERT INTO selected_conversations (id) VALUES (?1)")
            .map_err(|error| format!("准备 CodeBuddy Catalog 会话范围失败: {error}"))?;
        for id in ids {
            insert
                .execute([id])
                .map_err(|error| format!("写入 CodeBuddy Catalog 会话范围失败: {error}"))?;
        }
        drop(insert);
        transaction.commit().map_err(|error| format!("提交 CodeBuddy Catalog 会话范围失败: {error}"))?;
        "AND id IN (SELECT id FROM selected_conversations)"
    } else {
        ""
    };
    let filter = format!("user_id = ?1 AND (deleted_at IS NULL OR deleted_at < 0) {scope}");
    let has_updates: bool = connection
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM conversations WHERE {filter})"),
            [source_uid],
            |row| row.get(0),
        )
        .map_err(|error| format!("检查 CodeBuddy Catalog 会话归属失败: {error}"))?;
    if !has_updates {
        return Ok(0);
    }

    let has_runtime_sources = catalog_table_exists(&connection, "conversation_runtime_sources")?;
    let has_applied_events = catalog_table_exists(&connection, "catalog_applied_events")?;
    let has_metadata = catalog_table_exists(&connection, "catalog_metadata")?;

    let backup_root = prepare_backup()?;
    fs::create_dir_all(&backup_root).map_err(|error| {
        format!(
            "创建 CodeBuddy Catalog 备份目录失败: path={}, error={error}",
            backup_root.display()
        )
    })?;
    let backup_path = backup_root.join("codebuddy-catalog.db");
    if !backup_path.exists() {
        // VACUUM INTO writes a consistent snapshot even when a WAL is present.
        connection
            .execute(
                "VACUUM INTO ?1",
                rusqlite::params![backup_path.to_string_lossy().as_ref()],
            )
            .map_err(|error| format!("备份 CodeBuddy Catalog 数据库失败: {}", error))?;
    }

    let transaction = connection
        .transaction()
        .map_err(|error| format!("开启 CodeBuddy Catalog 事务失败: {}", error))?;
    let updated = transaction
        .execute(
            &format!(
                "UPDATE conversations SET user_id = ?2, revision = revision + 1 WHERE {filter}"
            ),
            rusqlite::params![source_uid, target_uid],
        )
        .map_err(|error| format!("更新 CodeBuddy Catalog 会话归属失败: {error}"))?;
    if updated == 0 {
        return Ok(0);
    }

    // These tables are keyed by the same user id. Leaving them on the source
    // account would make runtime/discovery events resolve against the wrong
    // principal after a full switch. These tables do not provide a verified
    // mapping to every selected Catalog id during a partial transfer.
    for (table, present) in [
        ("conversation_runtime_sources", has_runtime_sources),
        ("catalog_applied_events", has_applied_events),
    ] {
        if present && selected.is_none() {
            transaction
                .execute(
                    &format!("UPDATE {table} SET user_id = ?1 WHERE user_id = ?2"),
                    rusqlite::params![target_uid, source_uid],
                )
                .map_err(|error| format!("更新 CodeBuddy Catalog 附属表失败: {}", error))?;
        }
    }

    if has_metadata {
        // A jump of more than one revision forces open clients to reload the
        // whole catalog instead of treating the change as a single event.
        transaction
            .execute(
                "UPDATE catalog_metadata SET head_revision = \
                 MAX(head_revision + 2, COALESCE((SELECT MAX(revision) FROM conversations), 0) + 1) \
                 WHERE singleton = 1",
                [],
            )
            .map_err(|error| format!("更新 CodeBuddy Catalog 版本失败: {}", error))?;
    }

    transaction
        .commit()
        .map_err(|error| format!("提交 CodeBuddy Catalog 事务失败: {}", error))?;

    if updated > 0 {
        logger::log_info(&format!(
            "[CodeBuddy Session Transfer] Catalog 会话已归属目标账号: source_uid={}, target_uid={}, rows={}",
            source_uid, target_uid, updated
        ));
    }
    Ok(updated)
}

pub(crate) fn remap_session_database_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    backup_root: &Path,
) -> Result<usize, String> {
    remap_session_database_rows(db_path, source_uid, target_uid, &|| Ok(backup_root.to_owned()), None)
}

fn remap_session_database_rows(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    prepare_backup: &PrepareBackup<'_>,
    selected: Option<&HashSet<String>>,
) -> Result<usize, String> {
    if selected.is_some_and(HashSet::is_empty) || !db_path.is_file() {
        return Ok(0);
    }
    reject_symlink_if_exists(db_path)?;
    let mut connection = Connection::open(db_path).map_err(|error| {
        format!(
            "打开 CodeBuddy 会话数据库失败: path={}, error={}",
            db_path.display(),
            error
        )
    })?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|error| format!("设置 CodeBuddy 会话数据库超时失败: {}", error))?;

    let mut updates = Vec::new();
    {
        let mut statement = connection
            .prepare("SELECT key, value FROM ItemTable WHERE key LIKE 'session:%'")
            .map_err(|error| format!("读取 CodeBuddy 会话数据库失败: {}", error))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| format!("查询 CodeBuddy 会话数据库失败: {}", error))?;
        for row in rows {
            let (key, raw_value) =
                row.map_err(|error| format!("读取 CodeBuddy 会话记录失败: {}", error))?;
            let Ok(mut value) = serde_json::from_str::<Value>(&raw_value) else {
                continue;
            };
            let Some(object) = value.as_object_mut() else {
                continue;
            };
            if object.get("userId").and_then(Value::as_str) != Some(source_uid) {
                continue;
            }
            if selected.is_some_and(|ids| {
                !object
                    .get("conversationId")
                    .and_then(Value::as_str)
                    .is_some_and(|id| ids.contains(id))
            }) {
                continue;
            }
            object.insert("userId".to_string(), Value::String(target_uid.to_string()));
            let serialized = serde_json::to_string(&value)
                .map_err(|error| format!("序列化 CodeBuddy 会话记录失败: {}", error))?;
            updates.push((key, serialized));
        }
    }
    if updates.is_empty() {
        return Ok(0);
    }

    let backup_root = prepare_backup()?;
    fs::create_dir_all(&backup_root).map_err(|error| {
        format!(
            "创建 CodeBuddy 会话数据库备份目录失败: path={}, error={}",
            backup_root.display(),
            error
        )
    })?;
    fs::copy(db_path, backup_root.join("codebuddy-sessions.vscdb")).map_err(|error| {
        format!(
            "备份 CodeBuddy 会话数据库失败: path={}, error={}",
            db_path.display(),
            error
        )
    })?;

    let transaction = connection
        .transaction()
        .map_err(|error| format!("开启 CodeBuddy 会话数据库事务失败: {}", error))?;
    for (key, value) in &updates {
        transaction
            .execute(
                "UPDATE ItemTable SET value = ?1 WHERE key = ?2",
                rusqlite::params![value, key],
            )
            .map_err(|error| format!("更新 CodeBuddy 会话 userId 失败: {}", error))?;
    }
    transaction
        .commit()
        .map_err(|error| format!("提交 CodeBuddy 会话数据库事务失败: {}", error))?;
    Ok(updates.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let id = TEST_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "cockpit-codebuddy-session-transfer-{}-{}-{}",
                std::process::id(),
                operation_id(),
                id
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn conversation(id: &str, timestamp: &str) -> Value {
        serde_json::json!({
            "id": id,
            "type": "chat",
            "name": id,
            "createdAt": timestamp,
            "lastMessageAt": timestamp,
            "unknownField": "preserved"
        })
    }

    fn write_workspace(root: &Path, items: Vec<Value>, current: &str) {
        fs::create_dir_all(root).unwrap();
        fs::write(
            root.join("index.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "conversations": items,
                "current": current,
                "futureField": true
            }))
            .unwrap(),
        )
        .unwrap();
    }

    fn write_conversation(root: &Path, id: &str, marker: &str) {
        let directory = root.join(id).join("messages");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("message.json"), marker).unwrap();
        fs::write(
            root.join(id).join("index.json"),
            br#"{"messages":[],"requests":[]}"#,
        )
        .unwrap();
    }

    #[test]
    fn extracts_uid_from_account_or_legacy_access_token() {
        assert_eq!(
            extract_codebuddy_uid(r#"{"account":{"uid":"uid-a"}}"#).as_deref(),
            Some("uid-a")
        );
        assert_eq!(
            extract_codebuddy_uid(r#"{"accessToken":"uid-b+token"}"#).as_deref(),
            Some("uid-b")
        );
    }

    #[test]
    fn rejects_unsafe_uids() {
        for uid in ["", "../a", "a/b", "a\\b", "a..b", " a"] {
            assert!(validate_uid(uid).is_err(), "uid should be rejected: {uid}");
        }
        assert!(validate_uid("384c6dd0-c1bc-4ae2-a0d0-f70350c62f7b").is_ok());
    }

    #[test]
    fn merges_unique_conversations_and_uses_source_current_idempotently() {
        let temp = TestDir::new();
        let source = temp.0.join("source");
        let target = temp.0.join("target");
        let backup = temp.0.join("backup");
        write_workspace(
            &source,
            vec![conversation("source-only", "2026-01-02T00:00:00Z")],
            "source-only",
        );
        write_conversation(&source, "source-only", "source");
        write_workspace(
            &target,
            vec![conversation("target-only", "2026-01-01T00:00:00Z")],
            "target-only",
        );
        write_conversation(&target, "target-only", "target");

        let first = merge_workspace_history(
            None,
            &source,
            &target,
            &temp.0.join("source-account"),
            &temp.0.join("target-account"),
            std::ffi::OsStr::new("workspace"),
            &|| Ok(backup.clone()),
            None,
        )
        .unwrap();
        assert_eq!(first.added_conversations, 1);
        let merged = read_workspace_index(&target.join("index.json"), false).unwrap().unwrap();
        assert_eq!(conversations(&merged).len(), 2);
        assert_eq!(
            merged.get("current").and_then(Value::as_str),
            Some("source-only")
        );
        assert_eq!(merged.get("futureField"), Some(&Value::Bool(true)));

        let second = merge_workspace_history(
            None,
            &source,
            &target,
            &temp.0.join("source-account"),
            &temp.0.join("target-account"),
            std::ffi::OsStr::new("workspace"),
            &|| Ok(backup.clone()),
            None,
        )
        .unwrap();
        assert_eq!(second, CodebuddySessionTransferReport::default());
        assert_eq!(
            conversations(&read_workspace_index(&target.join("index.json"), false).unwrap().unwrap()).len(),
            2
        );
    }

    #[test]
    fn newer_conversation_replaces_older_and_older_source_does_not_replace() {
        let temp = TestDir::new();
        let source = temp.0.join("source");
        let target = temp.0.join("target");
        let backup = temp.0.join("backup");
        write_workspace(
            &source,
            vec![conversation("same", "2026-01-03T00:00:00Z")],
            "same",
        );
        write_conversation(&source, "same", "newer");
        write_workspace(
            &target,
            vec![conversation("same", "2026-01-01T00:00:00Z")],
            "same",
        );
        write_conversation(&target, "same", "older");

        let replaced = merge_workspace_history(
            None,
            &source,
            &target,
            &temp.0.join("source-account"),
            &temp.0.join("target-account"),
            std::ffi::OsStr::new("workspace"),
            &|| Ok(backup.clone()),
            None,
        )
        .unwrap();
        assert_eq!(replaced.replaced_conversations, 1);
        assert_eq!(
            fs::read_to_string(target.join("same/messages/message.json")).unwrap(),
            "newer"
        );
        assert_eq!(
            fs::read_to_string(backup.join("conversations/same/messages/message.json")).unwrap(),
            "older"
        );

        let older_source = temp.0.join("older-source");
        write_workspace(
            &older_source,
            vec![conversation("same", "2025-12-31T00:00:00Z")],
            "same",
        );
        write_conversation(&older_source, "same", "oldest");
        let unchanged = merge_workspace_history(
            None,
            &older_source,
            &target,
            &temp.0.join("source-account"),
            &temp.0.join("target-account"),
            std::ffi::OsStr::new("workspace"),
            &|| panic!("保留较新的目标会话时不能要求备份"),
            None,
        )
        .unwrap();
        assert_eq!(unchanged.replaced_conversations, 0);
        assert_eq!(
            fs::read_to_string(target.join("same/messages/message.json")).unwrap(),
            "newer"
        );
    }

    #[test]
    fn recent_index_drives_codebuddy_session_progress_and_preserves_newer_target() {
        let temp = TestDir::new();
        let source = temp.0.join("source");
        let target = temp.0.join("target");
        let backup = temp.0.join("backup");
        let before = "2026-01-01T00:00:00Z";
        let old = "2026-01-02T00:00:00Z";
        let new = "2026-01-03T00:00:00Z";
        let latest = "2026-01-04T00:00:00Z";
        write_workspace(
            &source,
            vec![conversation("source-newer", before), conversation("target-newer", before)],
            "source-newer",
        );
        write_workspace(
            &target,
            vec![conversation("source-newer", old), conversation("target-newer", before)],
            "source-newer",
        );
        write_conversation(&source, "source-newer", "progress-40");
        write_conversation(&target, "source-newer", "progress-30");
        write_conversation(&source, "target-newer", "older-source");
        write_conversation(&target, "target-newer", "newer-target");
        let source_recent = serde_json::json!({"source-newer":new, "target-newer":new});
        let target_recent = serde_json::json!({"source-newer":old, "target-newer":latest});
        fs::write(source.join("recent.json"), source_recent.to_string()).unwrap();
        fs::write(target.join("recent.json"), target_recent.to_string()).unwrap();

        let merge = || merge_workspace_history(
            None,
            &source,
            &target,
            &temp.0.join("source-account"),
            &temp.0.join("target-account"),
            std::ffi::OsStr::new("workspace"),
            &|| Ok(backup.clone()),
            None,
        ).unwrap();
        assert_eq!(merge().replaced_conversations, 1);
        assert_eq!(fs::read_to_string(target.join("source-newer/messages/message.json")).unwrap(), "progress-40");
        assert_eq!(fs::read_to_string(target.join("target-newer/messages/message.json")).unwrap(), "newer-target");
        let saved = read_workspace_recent(&target.join("recent.json")).unwrap().unwrap();
        assert_eq!(saved["source-newer"], new);
        assert_eq!(saved["target-newer"], latest);
        assert_eq!(
            Value::Object(read_workspace_recent(&backup.join("recent.json")).unwrap().unwrap()),
            target_recent
        );
        assert_eq!(merge(), CodebuddySessionTransferReport::default());
        assert_eq!(fs::read_to_string(source.join("recent.json")).unwrap(), source_recent.to_string());
    }

    #[test]
    fn malformed_recent_cache_can_be_rebuilt_with_original_bytes_preserved() {
        let temp = TestDir::new();
        let source = temp.0.join("source");
        let target = temp.0.join("target");
        let backup = temp.0.join("backup");
        let old = "2026-01-01T00:00:00Z";
        let new = "2026-01-02T00:00:00Z";
        write_workspace(&source, vec![conversation("same", old)], "same");
        write_workspace(&target, vec![conversation("same", old)], "same");
        write_conversation(&source, "same", "newer");
        write_conversation(&target, "same", "older");
        fs::write(source.join("recent.json"), serde_json::json!({"same":new}).to_string()).unwrap();
        let truncated = br#"{"same":"unfinished"#;
        fs::write(target.join("recent.json"), truncated).unwrap();

        let report = merge_workspace_history(
            None,
            &source, &target, &temp.0, &temp.0, std::ffi::OsStr::new("workspace"), &|| Ok(backup.clone()), None,
        ).unwrap();
        assert_eq!(report.replaced_conversations, 1);
        assert_eq!(fs::read(backup.join("recent.json")).unwrap(), truncated);
        assert_eq!(read_workspace_recent(&target.join("recent.json")).unwrap().unwrap()["same"], new);
        assert_eq!(fs::read_to_string(target.join("same/messages/message.json")).unwrap(), "newer");
    }

    #[test]
    fn zero_byte_workspace_indexes_preserve_unshared_sessions_and_transfer_healthy_ones() {
        let temp = TestDir::new();
        let extension = temp.0.join("CodeBuddyExtension/Data");
        let source = extension.join("source/CodeBuddyIDE/source/history");
        let target = extension.join("target/CodeBuddyIDE/target/history");
        let backup = temp.0.join("backup");
        let stamp = "2026-09-28T00:00:00Z";
        write_conversation(&source.join("source-blank"), "original", "original-body");
        fs::write(source.join("source-blank/index.json"), []).unwrap();
        for (workspace, id) in [
            ("target-with-history", "blocked"),
            ("target-empty", "recovered"),
            ("healthy", "healthy"),
        ] {
            let workspace = source.join(workspace);
            write_workspace(&workspace, vec![conversation(id, stamp)], id);
            write_conversation(&workspace, id, id);
        }
        write_conversation(&target.join("target-with-history"), "existing", "target-body");
        fs::write(target.join("target-with-history/index.json"), []).unwrap();
        fs::create_dir_all(target.join("target-empty")).unwrap();
        fs::write(target.join("target-empty/index.json"), []).unwrap();

        let db = temp.0.join("codebuddy-sessions.vscdb");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value BLOB);").unwrap();
        for id in ["original", "blocked", "recovered", "healthy", "existing"] {
            let uid = if id == "existing" { "target" } else { "source" };
            let value = serde_json::json!({"conversationId": id, "userId": uid});
            conn.execute(
                "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
                rusqlite::params![format!("session:{id}"), value.to_string()],
            ).unwrap();
        }
        drop(conn);

        let catalog = temp.0.join("codebuddy.db");
        let conn = Connection::open(&catalog).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversations (id TEXT PRIMARY KEY, user_id TEXT NOT NULL,
             deleted_at INTEGER, revision INTEGER NOT NULL);
             CREATE TABLE catalog_metadata (singleton INTEGER PRIMARY KEY, head_revision INTEGER);
             INSERT INTO catalog_metadata VALUES (1, 15);
             INSERT INTO conversations VALUES
                ('original', 'source', NULL, 2), ('blocked', 'source', NULL, 3),
                ('recovered', 'source', NULL, 4), ('healthy', 'source', NULL, 5),
                ('existing', 'target', NULL, 15);",
        ).unwrap();
        drop(conn);

        let report = transfer_codebuddy_history(&extension, &temp.0, Some(&catalog), "source", "target", &|| Ok(backup.clone())).unwrap();
        assert_eq!(report.scanned_workspaces, 4);
        assert_eq!(report.skipped_empty_index_workspaces, 2);
        assert_eq!(report.added_conversations, 2);
        assert_eq!(report.updated_session_rows, 2);
        assert_eq!(report.updated_catalog_rows, 2);
        assert_eq!(fs::read(source.join("source-blank/index.json")).unwrap(), b"");
        assert_eq!(fs::read(target.join("target-with-history/index.json")).unwrap(), b"");
        assert_eq!(fs::read(source.join("source-blank/original/messages/message.json")).unwrap(), b"original-body");
        assert_eq!(fs::read(target.join("target-with-history/existing/messages/message.json")).unwrap(), b"target-body");
        assert!(!target.join("target-with-history/blocked").exists());
        assert_eq!(fs::read(backup.join("history/CodeBuddyIDE/target-empty/index.json")).unwrap(), b"");
        let repaired = read_workspace_index(&target.join("target-empty/index.json"), false).unwrap().unwrap();
        assert_eq!(repaired["current"], "recovered");
        assert_eq!(fs::read(target.join("target-empty/recovered/messages/message.json")).unwrap(), b"recovered");
        assert_eq!(fs::read(target.join("healthy/healthy/messages/message.json")).unwrap(), b"healthy");
        let conn = Connection::open(&db).unwrap();
        for (id, owner) in [
            ("original", "source"), ("blocked", "source"), ("recovered", "target"),
            ("healthy", "target"), ("existing", "target"),
        ] {
            let value: String = conn.query_row("SELECT value FROM ItemTable WHERE key=?1", [format!("session:{id}")], |row| row.get(0)).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&value).unwrap()["userId"], owner);
        }
        drop(conn);
        let conn = Connection::open(&catalog).unwrap();
        for (id, owner) in [
            ("original", "source"), ("blocked", "source"), ("recovered", "target"),
            ("healthy", "target"), ("existing", "target"),
        ] {
            let actual: String = conn.query_row(
                "SELECT user_id FROM conversations WHERE id = ?1", [id], |row| row.get(0),
            ).unwrap();
            assert_eq!(actual, owner);
        }
        let revision: i64 = conn.query_row(
            "SELECT head_revision FROM catalog_metadata", [], |row| row.get(0),
        ).unwrap();
        assert_eq!(revision, 17);
        drop(conn);
        let retry = transfer_codebuddy_history(&extension, &temp.0, Some(&catalog), "source", "target", &|| panic!("重复迁移无改动时不能要求备份")).unwrap();
        assert_eq!(retry.skipped_empty_index_workspaces, 2);
        assert_eq!(retry.added_conversations, 0);
        assert_eq!(retry.updated_session_rows, 0);
        assert_eq!(retry.updated_catalog_rows, 0);
    }

    #[test]
    fn nonempty_invalid_workspace_index_still_returns_the_parse_error() {
        let temp = TestDir::new();
        let extension = temp.0.join("CodeBuddyExtension/Data");
        let workspace = extension.join("source/CodeBuddyIDE/source/history/workspace");
        fs::create_dir_all(&workspace).unwrap();
        fs::write(workspace.join("index.json"), b"{").unwrap();
        let error = transfer_codebuddy_history(
            &extension, &temp.0, None, "source", "target", &|| Ok(temp.0.join("backup")),
        ).unwrap_err();
        assert!(error.contains("解析 CodeBuddy 工作区索引失败"));
        assert!(!extension.join("target").exists());
    }

    #[test]
    fn empty_transfer_skips_backup_and_catalog_changes_require_a_snapshot() {
        let temp = TestDir::new();
        let extension = temp.0.join("Data");
        let catalog = temp.0.join("codebuddy.db");
        let conn = Connection::open(&catalog).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversations (id TEXT PRIMARY KEY, user_id TEXT, deleted_at INTEGER, revision INTEGER);
             INSERT INTO conversations VALUES ('gone', 'source', 1, 5), ('other', 'other', NULL, 6);",
        ).unwrap();
        let db = temp.0.join("codebuddy-sessions.vscdb");
        Connection::open(&db).unwrap().execute_batch(
            "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value BLOB);",
        ).unwrap();
        let transfer = || {
            transfer_codebuddy_history(&extension, &temp.0, Some(&catalog), "source", "target", &|| {
                Err("backup unavailable".into())
            })
        };
        assert_eq!(transfer().unwrap(), CodebuddySessionTransferReport::default());
        conn.execute("INSERT INTO conversations VALUES ('active', 'source', -1, 7)", []).unwrap();
        assert_eq!(transfer().unwrap_err(), "backup unavailable");
        let owner: String = conn.query_row(
            "SELECT user_id FROM conversations WHERE id = 'active'", [], |row| row.get(0),
        ).unwrap();
        assert_eq!(owner, "source");
    }

    #[test]
    fn remaps_only_matching_session_user_ids() {
        let temp = TestDir::new();
        let db_path = temp.0.join("codebuddy-sessions.vscdb");
        let connection = Connection::open(&db_path).unwrap();
        connection
            .execute(
                "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)",
                [],
            )
            .unwrap();
        for (key, value) in [
            (
                "session:a",
                r#"{"conversationId":"a","userId":"source","revision":7}"#,
            ),
            ("session:b", r#"{"conversationId":"b","userId":"target"}"#),
            ("session:c", r#"{"conversationId":"c","userId":""}"#),
            ("session:bad", "not-json"),
        ] {
            connection
                .execute(
                    "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
                    rusqlite::params![key, value],
                )
                .unwrap();
        }
        drop(connection);

        let updated =
            remap_session_database_user_id(&db_path, "source", "target", &temp.0.join("backup"))
                .unwrap();
        assert_eq!(updated, 1);
        let connection = Connection::open(&db_path).unwrap();
        let value: String = connection
            .query_row(
                "SELECT value FROM ItemTable WHERE key = 'session:a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let parsed: Value = serde_json::from_str(&value).unwrap();
        assert_eq!(parsed.get("userId").and_then(Value::as_str), Some("target"));
        assert_eq!(parsed.get("revision").and_then(Value::as_i64), Some(7));
        let empty_user_id: String = connection
            .query_row(
                "SELECT value FROM ItemTable WHERE key = 'session:c'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&empty_user_id)
                .unwrap()
                .get("userId")
                .and_then(Value::as_str),
            Some("")
        );
        assert!(temp.0.join("backup/codebuddy-sessions.vscdb").is_file());
    }

    #[test]
    fn remaps_catalog_rows_for_codebuddy_5() {
        let temp = TestDir::new();
        let db_path = temp.0.join("codebuddy.db");
        let connection = Connection::open(&db_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE conversations (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, \
                 workspace TEXT, title TEXT, created_at INTEGER, last_message_at INTEGER, \
                 deleted_at INTEGER, revision INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE conversation_runtime_sources (user_id TEXT NOT NULL, runtime_session_id TEXT NOT NULL);
                 CREATE TABLE catalog_applied_events (user_id TEXT NOT NULL, event_id TEXT NOT NULL);
                 CREATE TABLE catalog_metadata (singleton INTEGER PRIMARY KEY CHECK (singleton = 1), \
                 epoch TEXT NOT NULL, head_revision INTEGER NOT NULL, schema_version INTEGER NOT NULL);
                 INSERT INTO conversations VALUES ('a', 'source', '/w', 'A', 1, 2, NULL, 5);
                 INSERT INTO conversations VALUES ('b', 'source', '/w', 'B', 1, 2, 1796040420577, 3);
                 INSERT INTO conversations VALUES ('c', 'third', '/w', 'C', 1, 2, NULL, 1);
                 INSERT INTO conversation_runtime_sources VALUES ('source', 'a');
                 INSERT INTO catalog_applied_events VALUES ('source', 'e1');
                 INSERT INTO catalog_metadata VALUES (1, 'epoch', 5, 1);",
            )
            .unwrap();
        drop(connection);

        let updated =
            remap_catalog_database_user_id(&db_path, "source", "target", &|| Ok(temp.0.join("backup")), None)
                .unwrap();
        assert_eq!(updated, 1);

        let connection = Connection::open(&db_path).unwrap();
        let owner: String = connection
            .query_row(
                "SELECT user_id FROM conversations WHERE id = 'a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(owner, "target");
        let revision: i64 = connection
            .query_row(
                "SELECT revision FROM conversations WHERE id = 'a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(revision, 6);
        let deleted_owner: String = connection
            .query_row(
                "SELECT user_id FROM conversations WHERE id = 'b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(deleted_owner, "source");
        let third_owner: String = connection
            .query_row(
                "SELECT user_id FROM conversations WHERE id = 'c'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(third_owner, "third");
        let head: i64 = connection
            .query_row("SELECT head_revision FROM catalog_metadata", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(head, 7);
        let runtime: String = connection
            .query_row(
                "SELECT user_id FROM conversation_runtime_sources WHERE runtime_session_id = 'a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(runtime, "target");
        let applied: String = connection
            .query_row(
                "SELECT user_id FROM catalog_applied_events WHERE event_id = 'e1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, "target");
        assert!(temp.0.join("backup/codebuddy-catalog.db").is_file());
    }

    #[test]
    fn catalog_remap_is_noop_without_catalog_table() {
        let temp = TestDir::new();
        let db_path = temp.0.join("codebuddy.db");
        let connection = Connection::open(&db_path).unwrap();
        connection
            .execute("CREATE TABLE unrelated (id TEXT)", [])
            .unwrap();
        drop(connection);

        let updated =
            remap_catalog_database_user_id(&db_path, "source", "target", &|| Ok(temp.0.join("backup")), None)
                .unwrap();
        assert_eq!(updated, 0);
        assert!(!temp.0.join("backup/codebuddy-catalog.db").exists());
    }
}
