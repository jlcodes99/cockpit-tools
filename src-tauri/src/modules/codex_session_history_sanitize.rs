//! 会话历史清洗：把第三方（DeepSeek 等）产生的 reasoning 项清成官方可接受的形状。
//!
//! 背景：官方 Codex 后端要求 reasoning 项的 `content` 必须是空数组。第三方提供商在历史里
//! 留下带可见思考文本的 reasoning 项（`content` 非空），同一会话切到官方账号后整段请求会被拒：
//! `[ArrayParam] [input[i].content] [array_above_max_length]`，普通回合与自动压缩都无法继续。
//!
//! 新的脏数据已由网关响应出口统一改写（见 sidecar `responses_reasoning_sanitize.go`），
//! 所以这里只在应用启动后做一次性后台迁移：把客户端历史库 `thread_history_*.sqlite` 里
//! `thread_items` 的这类项清空 `content`，使旧会话在官方账号下也能继续使用。
//!
//! 成本控制：查询先按官方客户端写入的 `item_type` 过滤，避免对历史库里的大字段（文件改动、
//! 长回复）做全表 `LIKE`；命中行按 rowid 分批扫描、逐批提交，备份也是边扫描边落盘，内存占用
//! 不随命中行数增长；备份只记录被改动行的原始内容，不做整库快照——客户端历史库可能有数 GB，
//! 整库备份会占用同量级磁盘与 IO。操作幂等、可重复执行。

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::modules;

const HISTORY_DB_STEM: &str = "thread_history";
const HISTORY_DB_EXTENSION: &str = "sqlite";
const SQLITE_DIR_NAME: &str = "sqlite";
const BACKUP_DIR_NAME: &str = "cockpit-history-sanitize-backup";
const BUSY_TIMEOUT_SECONDS: u64 = 5;
/// 单批写库的行数与字节上限：命中行按批扫描与提交，避免整库 reasoning 行同时驻留内存。
const HISTORY_SANITIZE_BATCH_ROWS: usize = 200;
const HISTORY_SANITIZE_BATCH_BYTES: usize = 4 * 1024 * 1024;
/// 一次性迁移标识：标识变化时会对所有 profile 目录重新执行一次。
const ONE_TIME_MIGRATION_ID: &str = "third_party_reasoning_content_v2";
const ONE_TIME_MIGRATION_STATE_FILE: &str = "codex_history_reasoning_sanitize.json";

static HISTORY_SANITIZE_LOCK: Mutex<()> = Mutex::new(());

/// 会话历史清洗结果，用于日志与上层判断是否需要提示。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodexSessionHistorySanitizeSummary {
    pub database_count: usize,
    pub updated_item_count: usize,
    pub changed_thread_count: usize,
}

impl CodexSessionHistorySanitizeSummary {
    pub fn changed_anything(&self) -> bool {
        self.updated_item_count > 0
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct OneTimeSanitizeState {
    #[serde(default)]
    migration: String,
    #[serde(default)]
    sanitized_dirs: std::collections::BTreeMap<String, CodexSessionHistorySanitizeSummary>,
}

/// 应用启动后在后台执行的一次性迁移：为每个 Codex profile 目录各清理一次 SQLite 历史库。
///
/// 迁移进度按目录保存在应用数据目录中。后来新增或导入的实例会在下次启动时补做迁移。
pub fn run_one_time_reasoning_history_sanitize(
) -> Result<CodexSessionHistorySanitizeSummary, String> {
    run_one_time_sanitize_with(&one_time_sanitize_state_path(), codex_profile_dirs())
}

fn run_one_time_sanitize_with(
    state_path: &Path,
    profile_dirs: Vec<PathBuf>,
) -> Result<CodexSessionHistorySanitizeSummary, String> {
    let mut state = load_one_time_sanitize_state(state_path);
    if state.migration != ONE_TIME_MIGRATION_ID {
        state.migration = ONE_TIME_MIGRATION_ID.to_string();
        state.sanitized_dirs.clear();
    }

    let mut summary = CodexSessionHistorySanitizeSummary::default();
    let mut state_changed = false;
    for dir in profile_dirs {
        let key = dir.to_string_lossy().to_string();
        if !dir.is_dir() || state.sanitized_dirs.contains_key(&key) {
            continue;
        }

        match sanitize_official_incompatible_reasoning_history(&dir) {
            Ok(result) => {
                summary.database_count += result.database_count;
                summary.updated_item_count += result.updated_item_count;
                summary.changed_thread_count += result.changed_thread_count;
                state.sanitized_dirs.insert(key, result);
                state_changed = true;
            }
            // 失败目录保留为未完成，下次启动再试。
            Err(error) => modules::logger::log_warn(&format!(
                "[Codex History Sanitize] 一次性清理第三方推理历史失败: data_dir={}, error={}",
                dir.display(),
                error
            )),
        }
    }

    if state_changed {
        save_one_time_sanitize_state(state_path, &state)?;
    }
    Ok(summary)
}

/// 需要迁移的 Codex profile 目录：默认实例 CODEX_HOME 与所有多开实例目录。
fn codex_profile_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![modules::codex_account::get_codex_home()];
    if let Ok(store) = modules::codex_instance::load_instance_store() {
        for instance in store.instances {
            let path = PathBuf::from(instance.user_data_dir.trim());
            if path.as_os_str().is_empty() {
                continue;
            }
            dirs.push(path);
        }
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

fn one_time_sanitize_state_path() -> PathBuf {
    modules::account::get_data_dir()
        .unwrap_or_else(|_| {
            crate::modules::data_paths::fallback_data_dir()
        })
        .join(ONE_TIME_MIGRATION_STATE_FILE)
}

fn load_one_time_sanitize_state(path: &Path) -> OneTimeSanitizeState {
    let Ok(content) = fs::read_to_string(path) else {
        return OneTimeSanitizeState::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

fn save_one_time_sanitize_state(path: &Path, state: &OneTimeSanitizeState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "创建会话历史迁移状态目录失败 ({}): {}",
                parent.display(),
                error
            )
        })?;
    }
    let serialized = serde_json::to_vec_pretty(state)
        .map_err(|error| format!("序列化会话历史迁移状态失败: {}", error))?;
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, serialized).map_err(|error| {
        format!(
            "写入会话历史迁移状态失败 ({}): {}",
            temp_path.display(),
            error
        )
    })?;
    fs::rename(&temp_path, path)
        .map_err(|error| format!("更新会话历史迁移状态失败 ({}): {}", path.display(), error))
}

/// 清理指定实例目录下所有历史库里的第三方 reasoning 项（幂等）。
pub fn sanitize_official_incompatible_reasoning_history(
    data_dir: &Path,
) -> Result<CodexSessionHistorySanitizeSummary, String> {
    let _guard = HISTORY_SANITIZE_LOCK
        .lock()
        .map_err(|_| "会话历史清洗锁已中毒".to_string())?;

    let databases = history_database_paths(data_dir);
    let mut summary = CodexSessionHistorySanitizeSummary {
        database_count: databases.len(),
        ..Default::default()
    };
    if databases.is_empty() {
        return Ok(summary);
    }

    // 备份边扫描边落盘：任何时刻内存里只保留当前批次，不再随命中行数增长。
    let mut backup = HistoryBackupWriter::create(data_dir);
    for database in databases {
        let (updated_items, changed_threads) = sanitize_history_database(&database, &mut backup)?;
        summary.updated_item_count += updated_items;
        summary.changed_thread_count += changed_threads;
    }
    if let Some((backup_file, rows, bytes)) = backup.finish()? {
        modules::logger::log_info(&format!(
            "[Codex History Sanitize] 已记录可回滚备份: file={}, rows={}, bytes={}",
            backup_file.display(),
            rows,
            bytes
        ));
    }
    Ok(summary)
}

/// 历史库候选：实例根目录与 `sqlite/` 子目录下的 `thread_history_*.sqlite`。
fn history_database_paths(data_dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    collect_history_databases(data_dir, &mut paths);
    collect_history_databases(&data_dir.join(SQLITE_DIR_NAME), &mut paths);
    paths.sort();
    paths.dedup();
    paths
}

fn collect_history_databases(dir: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let matches_stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| stem.starts_with(HISTORY_DB_STEM));
        let matches_extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            == Some(HISTORY_DB_EXTENSION);
        if matches_stem && matches_extension {
            paths.push(path);
        }
    }
}

fn sanitize_history_database(
    database: &Path,
    backup: &mut HistoryBackupWriter,
) -> Result<(usize, usize), String> {
    let connection = Connection::open(database)
        .map_err(|error| format!("打开会话历史库失败 ({}): {}", database.display(), error))?;
    connection
        .busy_timeout(Duration::from_secs(BUSY_TIMEOUT_SECONDS))
        .map_err(|error| {
            format!(
                "设置会话历史库 busy_timeout 失败 ({}): {}",
                database.display(),
                error
            )
        })?;
    if !table_exists(&connection, "thread_items")? {
        // 其它表结构与 thread_items 不同（无 thread_id 语义），当前只处理主历史表。
        return Ok((0, 0));
    }

    // 官方客户端把条目类型写在 item_type 列；先按它过滤可以跳过文件改动、长回复等大字段，
    // 避免对整张表做 LIKE。列缺失或为空时仍回退到原来的全文匹配，保证不漏项。
    let filter = if table_has_column(&connection, "thread_items", "item_type")? {
        "item_type = 'reasoning' OR (item_type = '' AND item_json LIKE '%\"reasoning\"%')"
    } else {
        "item_json LIKE '%\"reasoning\"%'"
    };
    // 按 rowid 分页：每页只驻留有限行，命中行数不再决定内存占用。
    let select_sql = format!(
        "SELECT rowid, thread_id, turn_id, item_id, item_json FROM thread_items \
         WHERE rowid > ?1 AND ({filter}) ORDER BY rowid LIMIT ?2"
    );

    let mut updated_items = 0usize;
    let mut changed_threads = std::collections::HashSet::new();
    let mut last_rowid = i64::MIN;

    loop {
        // 读满一批后立即释放 statement，避免与随后的 UPDATE 争用同一连接。
        let batch = {
            let mut statement = connection.prepare(&select_sql).map_err(|error| {
                format!("查询会话历史项失败 ({}): {}", database.display(), error)
            })?;
            let rows = statement
                .query_map(
                    rusqlite::params![last_rowid, HISTORY_SANITIZE_BATCH_ROWS as i64],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                        ))
                    },
                )
                .map_err(|error| {
                    format!("读取会话历史项失败 ({}): {}", database.display(), error)
                })?;
            let mut batch = Vec::new();
            let mut batch_bytes = 0usize;
            for row in rows {
                let row = row.map_err(|error| {
                    format!("解析会话历史项失败 ({}): {}", database.display(), error)
                })?;
                batch_bytes += row.4.len();
                batch.push(row);
                // 行数与字节数谁先到上限就换批；单行很大时也不会撑大一批。
                if batch.len() >= HISTORY_SANITIZE_BATCH_ROWS
                    || batch_bytes >= HISTORY_SANITIZE_BATCH_BYTES
                {
                    break;
                }
            }
            batch
        };
        let Some((batch_last_rowid, _, _, _, _)) = batch.last() else {
            break;
        };
        last_rowid = *batch_last_rowid;

        // 备份逐行落盘，内存里只保留这一批的改写结果。
        let mut updates = Vec::new();
        for (rowid, thread_id, turn_id, item_id, original_item_json) in batch {
            let Some(sanitized) = sanitize_history_item_json(&original_item_json) else {
                continue;
            };
            backup.write_row(
                database,
                rowid,
                &thread_id,
                &turn_id,
                &item_id,
                &original_item_json,
            )?;
            updates.push((rowid, thread_id, turn_id, item_id, original_item_json, sanitized));
        }
        if updates.is_empty() {
            continue;
        }

        let transaction = connection.unchecked_transaction().map_err(|error| {
            format!("开启会话历史库事务失败 ({}): {}", database.display(), error)
        })?;
        let mut applied = 0usize;
        for (rowid, thread_id, turn_id, item_id, original, sanitized) in &updates {
            if update_history_item_if_unchanged(&transaction, *rowid, thread_id, turn_id, item_id, original, sanitized)
                .map_err(|error| format!("写入会话历史项失败 ({} rowid={}): {}", database.display(), rowid, error))?
            {
                applied += 1;
                changed_threads.insert(thread_id.clone());
            }
        }
        transaction.commit().map_err(|error| {
            format!("提交会话历史库事务失败 ({}): {}", database.display(), error)
        })?;
        updated_items += applied;
    }

    // 收尾：关闭当前库在备份文件里的 rows 数组，下一个库会另起一项。
    backup.close_database()?;

    if updated_items > 0 {
        modules::logger::log_info(&format!(
            "[Codex History Sanitize] 已清理第三方推理历史: database={}, updated_items={}, changed_threads={}",
            database.display(),
            updated_items,
            changed_threads.len()
        ));
    }
    Ok((updated_items, changed_threads.len()))
}

// Projection rebuilds may reuse rowids between the scan and write transaction.
// Match both logical identity and the original bytes, never just the physical row.
fn update_history_item_if_unchanged(
    connection: &Connection, rowid: i64, thread_id: &str, turn_id: &str,
    item_id: &str, original: &str, sanitized: &str,
) -> rusqlite::Result<bool> {
    connection.execute(
        "UPDATE thread_items SET item_json = ?1 WHERE rowid = ?2 AND thread_id = ?3 AND turn_id = ?4 AND item_id = ?5 AND item_json = ?6",
        rusqlite::params![sanitized, rowid, thread_id, turn_id, item_id, original],
    ).map(|count| count == 1)
}

/// 被改动行的原始内容备份（用于手动回滚）。只记录被改动的 reasoning 行，
/// 避免对可能数 GB 的历史库做整库快照。
///
/// 备份文件边扫描边追加写入，任何时刻内存里只保留当前一行；文件结构仍与旧实现一致：
/// `{ "migration": ..., "created_at_ms": ..., "databases": [ { "path": ..., "rows": [ ... ] } ] }`。
struct HistoryBackupWriter {
    backup_root: PathBuf,
    backup_file: PathBuf,
    temp_path: PathBuf,
    timestamp_ms: u128,
    writer: Option<BufWriter<fs::File>>,
    database_open: bool,
    databases_written: usize,
    rows_written: usize,
    bytes_written: u64,
    finished: bool,
}

#[derive(Debug, Serialize)]
struct HistoryBackupRow<'a> {
    rowid: i64,
    thread_id: &'a str,
    turn_id: &'a str,
    item_id: &'a str,
    item_json: &'a str,
}

impl HistoryBackupWriter {
    fn create(data_dir: &Path) -> Self {
        let backup_root = data_dir.join(BACKUP_DIR_NAME);
        let timestamp_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();
        let backup_file = backup_root.join(format!("sanitize-{timestamp_ms}-{}.json", uuid::Uuid::new_v4()));
        let temp_path = backup_file.with_extension("json.tmp");
        Self {
            backup_root,
            backup_file,
            temp_path,
            timestamp_ms,
            writer: None,
            database_open: false,
            databases_written: 0,
            rows_written: 0,
            bytes_written: 0,
            finished: false,
        }
    }

    /// 首次真正写入时才创建文件：没有命中行时不会留下空备份。
    fn writer(&mut self) -> Result<&mut BufWriter<fs::File>, String> {
        if self.writer.is_none() {
            fs::create_dir_all(&self.backup_root).map_err(|error| {
                format!(
                    "创建会话历史备份目录失败 ({}): {}",
                    self.backup_root.display(),
                    error
                )
            })?;
            let file = fs::File::create(&self.temp_path).map_err(|error| {
                format!(
                    "创建会话历史备份文件失败 ({}): {}",
                    self.temp_path.display(),
                    error
                )
            })?;
            let mut writer = BufWriter::new(file);
            let header = format!(
                "{{\"migration\":{},\"created_at_ms\":{},\"databases\":[",
                serde_json::to_string(ONE_TIME_MIGRATION_ID)
                    .map_err(|error| format!("序列化会话历史备份标识失败: {}", error))?,
                self.timestamp_ms
            );
            writer
                .write_all(header.as_bytes())
                .map_err(|error| format!("写入会话历史备份失败: {}", error))?;
            self.writer = Some(writer);
        }
        self.writer
            .as_mut()
            .ok_or_else(|| "会话历史备份写入器未就绪".to_string())
    }

    fn write_row(
        &mut self,
        database: &Path,
        rowid: i64,
        thread_id: &str,
        turn_id: &str,
        item_id: &str,
        original_item_json: &str,
    ) -> Result<(), String> {
        // 只序列化当前这一行，不 clone 原始内容。
        let row_json = serde_json::to_string(&HistoryBackupRow {
            rowid,
            thread_id,
            turn_id,
            item_id,
            item_json: original_item_json,
        })
        .map_err(|error| format!("序列化会话历史备份失败: {}", error))?;
        let payload = if self.database_open {
            format!(",{}", row_json)
        } else {
            let separator = if self.databases_written > 0 { "," } else { "" };
            let path_json = serde_json::to_string(&database.to_string_lossy().to_string())
                .map_err(|error| format!("序列化会话历史备份路径失败: {}", error))?;
            format!(
                "{}{{\"path\":{},\"rows\":[{}",
                separator, path_json, row_json
            )
        };
        let payload_bytes = payload.len() as u64;
        {
            let writer = self.writer()?;
            writer
                .write_all(payload.as_bytes())
                .map_err(|error| format!("写入会话历史备份失败: {}", error))?;
        }
        self.database_open = true;
        self.rows_written += 1;
        self.bytes_written += payload_bytes;
        Ok(())
    }

    fn close_database(&mut self) -> Result<(), String> {
        if !self.database_open {
            return Ok(());
        }
        {
            let writer = self.writer()?;
            writer
                .write_all(b"]}")
                .map_err(|error| format!("写入会话历史备份失败: {}", error))?;
        }
        self.database_open = false;
        self.databases_written += 1;
        Ok(())
    }

    /// 收尾并原子落盘；没有任何命中行时返回 `None`，不产生备份文件。
    fn finish(mut self) -> Result<Option<(PathBuf, usize, u64)>, String> {
        if self.writer.is_none() {
            self.finished = true;
            return Ok(None);
        }
        self.close_database()?;
        {
            let writer = self
                .writer
                .as_mut()
                .ok_or_else(|| "会话历史备份写入器未就绪".to_string())?;
            writer
                .write_all(b"]}\n")
                .map_err(|error| format!("写入会话历史备份失败: {}", error))?;
            writer
                .flush()
                .map_err(|error| format!("刷新会话历史备份失败: {}", error))?;
        }
        self.writer = None;
        fs::rename(&self.temp_path, &self.backup_file).map_err(|error| {
            format!(
                "更新会话历史备份失败 ({}): {}",
                self.backup_file.display(),
                error
            )
        })?;
        self.finished = true;
        Ok(Some((
            self.backup_file.clone(),
            self.rows_written,
            self.bytes_written,
        )))
    }
}

impl Drop for HistoryBackupWriter {
    fn drop(&mut self) {
        if !self.finished {
            // 中途失败时不留半截备份文件。
            self.writer = None;
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

/// 把第三方 reasoning 项的 `content` 清空，并移除非 GPT Fernet 形状的第三方 `encrypted_content`；
/// 官方形状（空 `content` 且无非法密文）原样返回 `None`。
fn sanitize_history_item_json(item_json: &str) -> Option<String> {
    let mut value: Value = serde_json::from_str(item_json).ok()?;
    let object = value.as_object_mut()?;
    if object.get("type").and_then(Value::as_str) != Some("reasoning") {
        return None;
    }

    let mut changed = false;
    let has_visible_content = object
        .get("content")
        .and_then(Value::as_array)
        .is_some_and(|content| !content.is_empty());
    if has_visible_content {
        // When content holds typed reasoning_text parts and summary is empty,
        // preserve them as summary_text so both GPT and DeepSeek replay stay usable.
        let summary_empty = object.get("summary").is_none_or(|summary| {
            summary.is_null() || summary.as_array().is_some_and(Vec::is_empty)
        });
        if summary_empty {
            if let Some(parts) = object.get("content").and_then(Value::as_array) {
                if !parts.is_empty()
                    && parts
                        .iter()
                        .all(|part| part["type"] == "reasoning_text" && part["text"].is_string())
                {
                    let promoted: Vec<Value> = parts
                        .iter()
                        .map(|part| serde_json::json!({"type": "summary_text", "text": part["text"]}))
                        .collect();
                    object.insert("summary".to_string(), Value::Array(promoted));
                }
            }
        }
        object.insert("content".to_string(), Value::Array(Vec::new()));
        changed = true;
    }

    let invalid_encrypted_content = match object.get("encrypted_content") {
        Some(Value::String(raw)) => {
            !crate::modules::codex_local_access::is_valid_gpt_reasoning_signature(raw)
        }
        Some(_) => true,
        None => false,
    };
    if invalid_encrypted_content {
        object.remove("encrypted_content");
        changed = true;
    }

    if !changed {
        return None;
    }
    serde_json::to_string(&value).ok()
}

fn table_exists(connection: &Connection, table: &str) -> Result<bool, String> {
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )
        .map_err(|error| format!("读取 SQLite 表结构失败 (table={}): {}", table, error))?;
    Ok(count > 0)
}

fn table_has_column(connection: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut statement = connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|error| format!("读取 SQLite 表结构失败 (table={}): {}", table, error))?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| format!("读取 SQLite 表结构失败 (table={}): {}", table, error))?;
    for name in rows {
        let name =
            name.map_err(|error| format!("读取 SQLite 表结构失败 (table={}): {}", table, error))?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn history_fixture(profile: &Path) -> Connection {
        fs::create_dir_all(profile).unwrap();
        let connection = Connection::open(profile.join("thread_history.sqlite")).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE thread_items (
                    thread_id TEXT, turn_id TEXT, item_id TEXT, item_type TEXT, item_json TEXT
                );",
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO thread_items VALUES ('thread', 'turn', 'item', 'reasoning', ?1)",
                [json!({"type":"reasoning", "content":[{"type":"reasoning_text", "text":"fixture"}]}).to_string()],
            )
            .unwrap();
        connection
    }

    fn history_content(connection: &Connection) -> Value {
        let item: String = connection
            .query_row("SELECT item_json FROM thread_items", [], |row| row.get(0))
            .unwrap();
        serde_json::from_str::<Value>(&item).unwrap()["content"].clone()
    }

    #[test]
    fn legacy_rollout_state_does_not_repeat_or_delay_sqlite_migration() {
        let temp = tempfile::tempdir().unwrap();
        let completed = temp.path().join("completed");
        let upcoming = temp.path().join("upcoming");
        let completed_db = history_fixture(&completed);
        let upcoming_db = history_fixture(&upcoming);
        let initial_content = history_content(&completed_db);
        let sessions = completed.join("sessions");
        fs::create_dir(&sessions).unwrap();
        let rollout = sessions.join("rollout-fixture.jsonl");
        let rollout_bytes = b"{\"encrypted_content\":\"fixture\"}\n";
        fs::write(&rollout, rollout_bytes).unwrap();

        let key = completed.to_string_lossy().into_owned();
        let state_path = temp.path().join(ONE_TIME_MIGRATION_STATE_FILE);
        let legacy = json!({
            "migration": "third_party_reasoning_content_v2",
            "sanitized_dirs": {(key.clone()): {
                "database_count": 1, "updated_item_count": 7, "changed_thread_count": 2
            }},
            "rollout_dirs": {(key.clone()): {"pending_files": [rollout]}}
        })
        .to_string();
        fs::write(&state_path, &legacy).unwrap();

        let already_done =
            run_one_time_sanitize_with(&state_path, vec![completed.clone()]).unwrap();
        assert_eq!(already_done, CodexSessionHistorySanitizeSummary::default());
        assert_eq!(fs::read_to_string(&state_path).unwrap(), legacy);

        let summary =
            run_one_time_sanitize_with(&state_path, vec![completed, upcoming.clone()]).unwrap();
        assert_eq!(summary.updated_item_count, 1);
        assert_eq!(history_content(&completed_db), initial_content);
        assert_eq!(history_content(&upcoming_db), json!([]));
        assert_eq!(fs::read(&rollout).unwrap(), rollout_bytes);

        let saved = load_one_time_sanitize_state(&state_path);
        assert_eq!(saved.migration, "third_party_reasoning_content_v2");
        assert_eq!(saved.sanitized_dirs[&key].updated_item_count, 7);
        assert_eq!(
            saved.sanitized_dirs[upcoming.to_string_lossy().as_ref()],
            summary
        );
    }
}
