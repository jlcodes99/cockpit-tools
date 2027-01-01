//! 从 Codex 会话 JSONL（rollout）汇总真实 Token 用量。
//!
//! 算法对齐 cc-switch：优先 `last_token_usage`，按完整快照签名去重，
//! 缺 last 时回退 `total_token_usage` 高水位差；分叉会话跳过父 rollout
//! 在 fork 时刻之前的重放前缀。
//!
//! 数据与官方配额、API 服务 `request_logs` 完全隔离，打开用量面板时才扫描。

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::modules::codex_local_access::SessionPricing;
use crate::modules::{account, codex_instance, codex_session_rollout_reader as rollout_reader};

const DEFAULT_INSTANCE_ID: &str = "__default__";
const DEFAULT_INSTANCE_NAME: &str = "默认实例";
const DB_FILE_NAME: &str = "codex_session_usage.sqlite";
const REQUEST_ID_PREFIX: &str = "codex_session:thread-v1";
const FOREGROUND_INSERT_BATCH_SIZE: usize = 2048;
const FOREGROUND_BATCH_BYTES: u64 = 32 * 1024 * 1024;
const FOREGROUND_BATCH_TIME: Duration = Duration::from_millis(500);
const FOREGROUND_REWRITE_BATCH_ROWS: usize = 2048;
const PARALLEL_PARSE_MIN_FILES: usize = 2;
const PARALLEL_PARSE_MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const PARALLEL_PARSE_MAX_BYTES: u64 = 256 * 1024 * 1024;
const PARALLEL_PARSE_MAX_EVENTS: usize = 50_000;
const PARALLEL_PARSE_MAX_TIME: Duration = Duration::from_secs(30);
const PARALLEL_COMMIT_BATCH_FILES: usize = 16;
const PARALLEL_COMMIT_BATCH_ROWS: usize = 2048;
const RECENT_SCAN_REUSE_WINDOW: Duration = Duration::from_millis(2500);

static SYNC_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static REPLAY_CACHE: OnceLock<Mutex<ReplayCaches>> = OnceLock::new();
static LAST_CLEAN_SYNC_AT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static USAGE_SNAPSHOT_REVISION: AtomicU64 = AtomicU64::new(1);
static USAGE_REPORT_CACHE: OnceLock<RwLock<Option<Arc<UsageReportSnapshot>>>> = OnceLock::new();
static INITIALIZED_DB_PATHS: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

fn sync_lock() -> &'static Mutex<()> {
    SYNC_LOCK.get_or_init(|| Mutex::new(()))
}

fn replay_caches() -> &'static Mutex<ReplayCaches> {
    REPLAY_CACHE.get_or_init(|| Mutex::new(ReplayCaches::default()))
}

fn last_clean_sync_at() -> &'static Mutex<Option<Instant>> {
    LAST_CLEAN_SYNC_AT.get_or_init(|| Mutex::new(None))
}

fn is_recent_clean_sync(since: Option<Instant>) -> bool {
    let Ok(guard) = last_clean_sync_at().lock() else {
        return false;
    };
    let Some(completed_at) = *guard else {
        return false;
    };
    if let Some(wait_started) = since {
        if completed_at >= wait_started {
            return true;
        }
    }
    completed_at.elapsed() <= RECENT_SCAN_REUSE_WINDOW
}

fn record_clean_sync(clean: bool) {
    if let Ok(mut guard) = last_clean_sync_at().lock() {
        *guard = clean.then(Instant::now);
    }
}

fn usage_report_cache() -> &'static RwLock<Option<Arc<UsageReportSnapshot>>> {
    USAGE_REPORT_CACHE.get_or_init(|| RwLock::new(None))
}

fn invalidate_usage_report() {
    USAGE_SNAPSHOT_REVISION.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut guard) = usage_report_cache().write() {
        *guard = None;
    }
}

fn initialized_db_paths() -> &'static Mutex<HashSet<PathBuf>> {
    INITIALIZED_DB_PATHS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Debug, Clone, Copy)]
struct ParseBatchBudget {
    max_bytes: u64,
    max_events: usize,
    max_time: Duration,
}

impl ParseBatchBudget {
    fn background() -> Self {
        Self {
            max_bytes: crate::modules::background_maintenance::BATCH_BYTES,
            max_events: crate::modules::background_maintenance::BATCH_ROWS,
            max_time: crate::modules::background_maintenance::BATCH_TIME,
        }
    }

    fn foreground() -> Self {
        Self {
            max_bytes: FOREGROUND_BATCH_BYTES,
            max_events: FOREGROUND_INSERT_BATCH_SIZE,
            max_time: FOREGROUND_BATCH_TIME,
        }
    }

    fn parallel() -> Self {
        Self {
            max_bytes: PARALLEL_PARSE_MAX_BYTES,
            max_events: PARALLEL_PARSE_MAX_EVENTS,
            max_time: PARALLEL_PARSE_MAX_TIME,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SyncCursorState {
    last_modified: i64,
    last_size: i64,
    last_offset: i64,
    checkpoint_exists: bool,
    checkpoint_complete: bool,
    checkpoint_compressed: bool,
    checkpoint_version_valid: bool,
    checkpoint_byte_offset: u64,
}

impl SyncCursorState {
    fn from_checkpoint(
        last_modified: i64,
        last_size: i64,
        last_offset: i64,
        checkpoint: &ParserCheckpoint,
    ) -> Self {
        let checkpoint_version_valid = checkpoint.version == PARSER_VERSION
            || (checkpoint.version == 1 && checkpoint.parent != ParentResolution::Parent);
        Self {
            last_modified,
            last_size,
            last_offset,
            checkpoint_exists: true,
            checkpoint_complete: checkpoint.complete,
            checkpoint_compressed: checkpoint.compressed,
            checkpoint_version_valid,
            checkpoint_byte_offset: checkpoint.byte_offset,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UsageInstance {
    pub id: String,
    pub name: String,
    pub data_dir: PathBuf,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageTotals {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub request_count: u64,
    pub estimated_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageBreakdownRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
    pub key: String,
    pub label: String,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub request_count: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageInstanceOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageReport {
    pub totals: CodexSessionUsageTotals,
    pub by_model: Vec<CodexSessionUsageBreakdownRow>,
    pub by_instance: Vec<CodexSessionUsageBreakdownRow>,
    pub by_project: Vec<CodexSessionUsageBreakdownRow>,
    pub projects_pending: bool,
    pub model_options: Vec<CodexSessionUsageInstanceOption>,
    pub project_options: Vec<CodexSessionUsageInstanceOption>,
    pub by_day: Vec<CodexSessionUsageBreakdownRow>,
    #[serde(default)]
    pub by_hour: Vec<CodexSessionUsageBreakdownRow>,
    pub instances: Vec<CodexSessionUsageInstanceOption>,
    pub from_timestamp: Option<i64>,
    pub to_timestamp: Option<i64>,
    pub last_synced_at: Option<i64>,
    pub files_tracked: u64,
    pub event_count: u64,
    pub deferred_files: u32,
    pub last_error_count: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageSyncResult {
    pub imported: u32,
    pub skipped: u32,
    pub files_scanned: u32,
    pub files_changed: u32,
    pub deferred_files: u32,
    pub errors: Vec<String>,
    pub rebuilt: bool,
    pub report: Option<CodexSessionUsageReport>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodexSessionUsageQuery {
    pub from_timestamp: Option<i64>,
    pub to_timestamp: Option<i64>,
    pub instance_id: Option<String>,
    pub model: Option<String>,
    pub project_key: Option<String>,
    pub session_id: Option<String>,
    #[serde(default)]
    pub include_projects: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CumulativeTokens {
    input: u64,
    cached_input: u64,
    output: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct DeltaTokens {
    input: u64,
    cached_input: u64,
    output: u64,
}

impl DeltaTokens {
    fn is_zero(self) -> bool {
        self.input == 0 && self.cached_input == 0 && self.output == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct TokenCountersSignature {
    input: Option<u64>,
    cached_input: Option<u64>,
    output: Option<u64>,
    reasoning_output: Option<u64>,
    total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct TokenUsageSignature {
    total: Option<TokenCountersSignature>,
    last: Option<TokenCountersSignature>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PendingReason {
    MissingParent(String),
    Stable(String),
    Retryable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingEntry {
    modified: i64,
    size: u64,
    reason: PendingReason,
}

#[derive(Debug, Default)]
struct ReplayCaches {
    pending: HashMap<PathBuf, PendingEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum ParentResolution {
    None,
    Parent,
    Paginated,
    LocalContinuation,
    Continuation,
    Deferred,
}

#[derive(Debug)]
struct ParsedTokenEvent {
    line_offset: i64,
    signature: TokenUsageSignature,
    delta: DeltaTokens,
    event_index: Option<u32>,
    model: String,
    timestamp: Option<i64>,
}

#[derive(Debug)]
struct ParsedCodexFile {
    checkpoint: ParserCheckpoint,
    root_thread_id: Option<String>,
    root_meta_seen: bool,
    root_timestamp: Option<DateTime<Utc>>,
    parent_id: Option<String>,
    parent: ParentResolution,
    deferred_reason: Option<String>,
    token_events: Vec<ParsedTokenEvent>,
    line_offset: i64,
    has_billable_tokens: bool,
}

#[derive(Debug, Default)]
struct FileSyncResult {
    more: bool,
    imported: u32,
    skipped: u32,
    deferred: bool,
}

include!("codex_session_usage_checkpoint.rs");
include!("codex_session_usage_cursor_index.rs");
include!("codex_session_usage_rollup.rs");
include!("codex_session_usage_parent.rs");
include!("codex_session_usage_rewrite.rs");
include!("codex_session_usage_projects.rs");
include!("codex_session_usage_details.rs");

pub fn query_session_usage(
    query: CodexSessionUsageQuery,
) -> Result<CodexSessionUsageReport, String> {
    let store = SessionUsageStore::open_default()?;
    store.query(&query)
}

pub fn sync_session_usage(
    rebuild: bool,
    query: CodexSessionUsageQuery,
) -> Result<CodexSessionUsageSyncResult, String> {
    let store = SessionUsageStore::open_default()?;
    if !rebuild {
        if is_recent_clean_sync(None) {
            return Ok(CodexSessionUsageSyncResult {
                report: Some(store.query(&query)?),
                ..CodexSessionUsageSyncResult::default()
            });
        }
        let wait_started = Instant::now();
        let guard = sync_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if is_recent_clean_sync(Some(wait_started)) {
            drop(guard);
            return Ok(CodexSessionUsageSyncResult {
                report: Some(store.query(&query)?),
                ..CodexSessionUsageSyncResult::default()
            });
        }
        let instances = collect_usage_instances()?;
        let mut result = store.sync(false, &instances)?;
        record_clean_sync(result.errors.is_empty() && result.deferred_files == 0);
        drop(guard);
        result.report = Some(store.query(&query)?);
        return Ok(result);
    }

    let _guard = sync_lock()
        .try_lock()
        .map_err(|_| crate::modules::background_maintenance::busy_message())?;
    record_clean_sync(false);
    let instances = collect_usage_instances()?;
    let mut result = store.sync(true, &instances)?;
    record_clean_sync(result.errors.is_empty() && result.deferred_files == 0);
    result.report = Some(store.query(&query)?);
    Ok(result)
}

/// Fast read-only lookup of per-rollout cumulative token totals from persisted parser checkpoints.
/// Only returns entries whose `(modified_nanos, size, compressed, complete)` match disk metadata.
pub fn lookup_cached_rollout_token_stats(
    rollout_paths: &[PathBuf],
) -> HashMap<PathBuf, (u64, u64, u64)> {
    let mut stats = HashMap::new();
    if rollout_paths.is_empty() {
        return stats;
    }
    let Ok(db_path) = usage_db_path() else {
        return stats;
    };
    if !db_path.is_file() {
        return stats;
    }
    let Ok(conn) = Connection::open_with_flags(
        &db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return stats;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(50));
    lookup_cached_rollout_token_stats_from_conn(&conn, rollout_paths, &mut stats);
    stats
}

fn lookup_cached_rollout_token_stats_from_conn(
    conn: &Connection,
    rollout_paths: &[PathBuf],
    stats: &mut HashMap<PathBuf, (u64, u64, u64)>,
) {
    let Ok(mut stmt) = conn.prepare_cached(
        "SELECT
            s.last_modified,
            s.last_size,
            CASE WHEN json_valid(c.state) THEN COALESCE(CAST(json_extract(c.state, '$.complete') AS INTEGER), 0) ELSE 0 END,
            CASE WHEN json_valid(c.state) THEN COALESCE(CAST(json_extract(c.state, '$.compressed') AS INTEGER), 0) ELSE 0 END,
            CASE WHEN json_valid(c.state) THEN json_extract(c.state, '$.latest_token_totals') ELSE NULL END
         FROM session_log_sync s
         JOIN session_parser_checkpoints c USING (file_path)
         WHERE s.file_path = ?1",
    ) else {
        return;
    };

    for path in rollout_paths {
        let Ok(metadata) = fs::metadata(path) else {
            continue;
        };
        let file_modified = metadata_modified_nanos(&metadata);
        let file_size = metadata.len();
        let compressed = is_compressed_rollout(path);
        let logical_path = logical_rollout_path(path);
        let logical_key = logical_path.to_string_lossy();
        let row = stmt
            .query_row([logical_key.as_ref()], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)? != 0,
                    row.get::<_, i64>(3)? != 0,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .optional();
        let Ok(Some((last_modified, last_size, complete, ckpt_compressed, Some(totals)))) = row
        else {
            continue;
        };
        if last_modified > 0
            && file_modified == last_modified
            && file_size == last_size.max(0) as u64
            && complete
            && ckpt_compressed == compressed
        {
            if let Ok(totals) = serde_json::from_str(&totals) {
                stats.insert(path.clone(), totals);
            }
        }
    }
}

struct SessionUsageStore {
    db_path: PathBuf,
}

impl SessionUsageStore {
    fn open_default() -> Result<Self, String> {
        Ok(Self {
            db_path: usage_db_path()?,
        })
    }

    fn open_conn(&self) -> Result<Connection, String> {
        if let Some(parent) = self.db_path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("创建会话用量目录失败: {error}"))?;
        }
        let already_initialized = self.db_path.is_file()
            && initialized_db_paths()
                .lock()
                .is_ok_and(|paths| paths.contains(&self.db_path));

        let conn = Connection::open(&self.db_path)
            .map_err(|error| format!("打开会话用量库失败: {error}"))?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))
            .map_err(|error| format!("设置会话用量库超时失败: {error}"))?;
        if already_initialized {
            conn.execute_batch(
                "PRAGMA synchronous = NORMAL;
                 PRAGMA foreign_keys = ON;",
            )
            .map_err(|error| format!("配置会话用量库连接失败: {error}"))?;
            return Ok(conn);
        }
        Self::initialize_schema(&conn)?;
        if get_meta_i64(&conn, CURSOR_INDEX_DONE) != Some(1) {
            schedule_checkpoint_index(self.db_path.clone());
        }
        if !usage_projects_complete(&conn) {
            schedule_usage_projects(self.db_path.clone());
        }
        schedule_session_rollup_backfill(self.db_path.clone());
        if let Ok(mut paths) = initialized_db_paths().lock() {
            paths.insert(self.db_path.clone());
        }
        Ok(conn)
    }

    fn initialize_schema(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS session_log_sync (
                file_path TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                last_modified INTEGER NOT NULL,
                last_size INTEGER NOT NULL,
                last_line_offset INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_parser_checkpoints (
                file_path TEXT PRIMARY KEY, state TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_parent_sync (file_path TEXT PRIMARY KEY,state TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS session_parent_signatures (
                file_path TEXT NOT NULL,generation INTEGER NOT NULL,line INTEGER NOT NULL,timestamp INTEGER NOT NULL,signature TEXT NOT NULL,
                UNIQUE(file_path,generation,line));
            CREATE INDEX IF NOT EXISTS idx_parent_signature ON session_parent_signatures(file_path,generation,signature,line);
            CREATE TABLE IF NOT EXISTS session_usage_events (
                request_id TEXT PRIMARY KEY,
                instance_id TEXT NOT NULL,
                instance_name TEXT NOT NULL,
                session_id TEXT NOT NULL,
                model TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                input_tokens INTEGER NOT NULL,
                cached_input_tokens INTEGER NOT NULL,
                output_tokens INTEGER NOT NULL,
                file_path TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_usage_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_session_usage_timestamp
                ON session_usage_events(timestamp);
            CREATE INDEX IF NOT EXISTS idx_session_usage_model
                ON session_usage_events(model, timestamp);
            CREATE INDEX IF NOT EXISTS idx_session_usage_instance
                ON session_usage_events(instance_id, timestamp);
            CREATE INDEX IF NOT EXISTS idx_session_usage_file
                ON session_usage_events(file_path);
            ",
        )
        .map_err(|error| format!("初始化会话用量库失败: {error}"))?;
        SESSION_USAGE_ROLLUP
            .ensure(conn)
            .map_err(|e| e.to_string())?;
        ensure_rewrite_schema(conn)?;
        ensure_checkpoint_index(conn)?;
        ensure_usage_projects(conn)?;
        Ok(())
    }

    fn rebuild(
        &self,
        active: &mut Connection,
        instances: &[UsageInstance],
    ) -> Result<CodexSessionUsageSyncResult, String> {
        // An unmounted profile must not look like a newly empty instance.
        for instance in instances {
            if !instance
                .data_dir
                .try_exists()
                .map_err(|error| error.to_string())?
                && active
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM session_log_sync WHERE instance_id=?1)",
                        [&instance.id],
                        |row| row.get::<_, bool>(0),
                    )
                    .map_err(|error| error.to_string())?
            {
                return Err(format!(
                    "SESSION_USAGE_REBUILD_INCOMPLETE {}",
                    instance.data_dir.display()
                ));
            }
        }
        // An empty SQLite filename creates a private temporary database.
        // SQLite owns its disk spill and removes it when the connection closes.
        let mut staged = Connection::open("").map_err(|error| error.to_string())?;
        Self::initialize_schema(&staged)?;
        // The new DB starts empty. Every insertion populates the same rollup,
        // project and checkpoint tables as a normal incremental sync.
        staged
            .execute(
                "UPDATE session_usage_v1_state SET complete=1 WHERE id=1",
                [],
            )
            .map_err(|error| error.to_string())?;
        set_meta(&staged, CURSOR_INDEX_DONE, "1")?;
        set_meta(&staged, PROJECT_BACKFILL_COMPLETE, "1")?;

        let mut previous = std::mem::take(
            &mut *replay_caches()
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        );
        let result = (|| {
            let result = self.sync_files(&mut staged, true, instances)?;
            if let Some(error) = result.errors.first() {
                return Err(error.clone());
            }
            if crate::modules::app_lifecycle::is_shutdown_started()
                || incomplete_usage_would_be_lost(active, &staged)?
            {
                return Err("SESSION_USAGE_REBUILD_INCOMPLETE".into());
            }
            Self::write_sync_metadata(&staged, &result)?;
            publish_usage_rebuild(&staged, active)?;
            invalidate_usage_report();
            Ok(result)
        })();
        if result.is_err() {
            std::mem::swap(
                &mut previous,
                &mut *replay_caches()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()),
            );
        }
        result
    }

    fn sync(
        &self,
        rebuild: bool,
        instances: &[UsageInstance],
    ) -> Result<CodexSessionUsageSyncResult, String> {
        let mut conn = self.open_conn()?;
        if rebuild {
            return self.rebuild(&mut conn, instances);
        }
        let before = conn.total_changes();
        let result = self.sync_files(&mut conn, rebuild, instances);
        // A partial commit followed by an error must also invalidate a report.
        if conn.total_changes() != before {
            invalidate_usage_report();
        }
        let result = result?;
        Self::write_sync_metadata(&conn, &result)?;
        Ok(result)
    }

    fn write_sync_metadata(
        conn: &Connection,
        result: &CodexSessionUsageSyncResult,
    ) -> Result<(), String> {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        set_meta(&tx, "last_synced_at", &now_unix_seconds().to_string())?;
        set_meta(&tx, "last_error_count", &result.errors.len().to_string())?;
        set_meta(
            &tx,
            "last_deferred_files",
            &result.deferred_files.to_string(),
        )?;
        tx.commit().map_err(|e| e.to_string())
    }

    fn sync_files(
        &self,
        conn: &mut Connection,
        rebuild: bool,
        instances: &[UsageInstance],
    ) -> Result<CodexSessionUsageSyncResult, String> {
        let mut cursors = load_cursors(conn)?;
        let mut result = CodexSessionUsageSyncResult {
            rebuilt: rebuild,
            ..CodexSessionUsageSyncResult::default()
        };

        for instance in instances {
            if crate::modules::app_lifecycle::is_shutdown_started() {
                return Ok(result);
            }
            let no_existing_checkpoints = !conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM session_parser_checkpoints)",
                    [],
                    |row| row.get::<_, bool>(0),
                )
                .unwrap_or(true);
            let files =
                collect_codex_session_files_with_meta(&instance.data_dir, &mut result.errors);
            if rebuild {
                if let Some(error) = result.errors.first() {
                    return Err(error.clone());
                }
            }
            let rollout_index = build_rollout_index(&files);
            result.files_scanned = result.files_scanned.saturating_add(files.len() as u32);
            sync_instance_files(
                conn,
                instance,
                &files,
                &rollout_index,
                &mut cursors,
                no_existing_checkpoints,
                &mut result,
            )?;
        }

        Ok(result)
    }

    fn cached_usage(
        &self,
        query: &CodexSessionUsageQuery,
        projects_complete: bool,
    ) -> Option<Arc<UsageReportSnapshot>> {
        let revision = USAGE_SNAPSHOT_REVISION.load(Ordering::Acquire);
        let timezone = report_timezone();
        usage_report_cache()
            .read()
            .ok()?
            .as_ref()
            .filter(|snapshot| {
                snapshot.db_path == self.db_path
                    && snapshot.revision == revision
                    && snapshot.timezone == timezone
                    && snapshot.projects_complete == projects_complete
                    && snapshot.query == *query
            })
            .cloned()
    }

    fn query(&self, query: &CodexSessionUsageQuery) -> Result<CodexSessionUsageReport, String> {
        self.query_for_instances(query, collect_usage_instances().unwrap_or_default())
    }

    fn query_for_instances(
        &self,
        query: &CodexSessionUsageQuery,
        usage_instances: Vec<UsageInstance>,
    ) -> Result<CodexSessionUsageReport, String> {
        let pricing = SessionPricing::load();
        let conn = self.open_conn()?;
        let revision = USAGE_SNAPSHOT_REVISION.load(Ordering::Acquire);
        conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        let projects_complete = usage_projects_complete(&conn);
        let snapshot = if let Some(snapshot) = self
            .cached_usage(query, projects_complete)
            .filter(|s| s.revision == revision)
        {
            snapshot
        } else {
            let snapshot =
                Arc::new(self.read_usage_groups(&conn, query, projects_complete, revision)?);
            if snapshot.cacheable() {
                if let Ok(mut cache) = usage_report_cache().write() {
                    if USAGE_SNAPSHOT_REVISION.load(Ordering::Acquire) == revision {
                        *cache = Some(Arc::clone(&snapshot));
                    }
                }
            }
            snapshot
        };
        let instance_names = usage_instances
            .iter()
            .map(|instance| (instance.id.clone(), instance.name.clone()))
            .collect();
        let aggregates = snapshot
            .data
            .summarize(query.include_projects, &instance_names, &pricing);
        let (model_options, project_options) = snapshot.choices.clone().unwrap_or_else(|| {
            (
                usage_options(&aggregates.by_model),
                usage_options(&aggregates.by_project),
            )
        });
        let files_tracked = snapshot.files_tracked;
        let event_count = snapshot.event_count;
        let ReportAggregates {
            totals,
            by_model,
            by_instance,
            by_project,
            by_day,
            by_hour,
        } = aggregates;
        Ok(CodexSessionUsageReport {
            totals,
            by_model,
            by_instance,
            by_project,
            projects_pending: query.include_projects && !projects_complete,
            model_options,
            project_options,
            by_day,
            by_hour,
            instances: usage_instances
                .into_iter()
                .map(|instance| CodexSessionUsageInstanceOption {
                    id: instance.id,
                    name: instance.name,
                })
                .collect(),
            from_timestamp: query.from_timestamp,
            to_timestamp: query.to_timestamp,
            last_synced_at: get_meta_i64(&conn, "last_synced_at"),
            files_tracked,
            event_count,
            deferred_files: get_meta_i64(&conn, "last_deferred_files")
                .unwrap_or(0)
                .max(0) as u32,
            last_error_count: get_meta_i64(&conn, "last_error_count").unwrap_or(0).max(0) as u32,
        })
    }

    fn read_usage_groups(
        &self,
        conn: &Connection,
        query: &CodexSessionUsageQuery,
        projects_complete: bool,
        revision: u64,
    ) -> Result<UsageReportSnapshot, String> {
        let (from, to) = (
            query.from_timestamp.unwrap_or(0),
            query.to_timestamp.unwrap_or(i64::MAX / 2),
        );
        let rollup_source = session_report_source(&conn, from, to);
        let source = if query.session_id.is_some() {
            format!(
                "SELECT *, 1 AS request_count FROM ({})",
                usage_detail_source()
            )
        } else {
            rollup_source.clone()
        };
        let source = if query.include_projects || query.project_key.is_some() {
            format!(
                "SELECT u.*, p.project_key, COALESCE(p.project_path,'') AS project_path
                 FROM ({source}) u LEFT JOIN session_usage_projects p USING(file_path)"
            )
        } else {
            source
        };
        conn.execute_batch(&format!(
            "CREATE TEMP VIEW session_usage_report AS {source}"
        ))
        .map_err(|e| e.to_string())?;

        let (where_sql, params) = usage_filters(query, projects_complete);
        let include_hour = query
            .from_timestamp
            .is_some_and(|from_ts| to.saturating_sub(from_ts) <= 48 * 3600);
        let data = query_report_aggregates(
            &conn,
            &where_sql,
            &params,
            query.include_projects,
            include_hour,
        )?;
        // Keep every model/project choice available within the selected time and instance.
        let has_dimension_filter =
            query.model.is_some() || query.project_key.is_some() || query.session_id.is_some();
        let choices = if query.include_projects && has_dimension_filter {
            let scope = CodexSessionUsageQuery {
                model: None,
                project_key: None,
                session_id: None,
                ..query.clone()
            };
            Some(usage_filter_options(conn, &scope, &rollup_source)?)
        } else {
            None
        };
        let files_tracked = conn
            .query_row("SELECT COUNT(*) FROM session_log_sync", [], |row| {
                row.get(0)
            })
            .map_err(|e| e.to_string())?;
        Ok(UsageReportSnapshot {
            revision,
            db_path: self.db_path.clone(),
            query: query.clone(),
            timezone: report_timezone(),
            projects_complete,
            data,
            choices,
            files_tracked,
            event_count: usage_event_count(conn)?,
        })
    }
}

fn usage_db_path() -> Result<PathBuf, String> {
    Ok(account::get_data_dir()?.join(DB_FILE_NAME))
}

fn collect_usage_instances() -> Result<Vec<UsageInstance>, String> {
    let mut instances = Vec::new();
    let default_dir = codex_instance::get_default_codex_home()?;
    let store = codex_instance::load_instance_store()?;
    instances.push(UsageInstance {
        id: DEFAULT_INSTANCE_ID.to_string(),
        name: DEFAULT_INSTANCE_NAME.to_string(),
        data_dir: default_dir,
    });
    for instance in store.instances {
        let user_data_dir = instance.user_data_dir.trim();
        if user_data_dir.is_empty() {
            continue;
        }
        instances.push(UsageInstance {
            id: instance.id,
            name: instance.name,
            data_dir: PathBuf::from(user_data_dir),
        });
    }
    Ok(instances)
}

fn current_instance_names() -> HashMap<String, String> {
    collect_usage_instances()
        .unwrap_or_default()
        .into_iter()
        .map(|instance| (instance.id, instance.name))
        .collect()
}

#[derive(Debug, Clone)]
struct DiscoveredRolloutFile {
    path: PathBuf,
    modified: i64,
    size: u64,
}

impl AsRef<Path> for DiscoveredRolloutFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

// A new orphan or incomplete rollout is normally deferred. It must not
// prevent other sessions from being rebuilt. An existing session can move
// between sessions/ and archived_sessions/ or change compression.
fn incomplete_usage_would_be_lost(
    active: &Connection,
    staged: &Connection,
) -> Result<bool, String> {
    let mut names = HashSet::new();
    {
        let caches = replay_caches()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for (path, entry) in &caches.pending {
            if matches!(entry.reason, PendingReason::Retryable(_)) {
                return Ok(true);
            }
            if let Some(name) = logical_rollout_path(path).file_name() {
                names.insert(name.to_string_lossy().into_owned());
            }
        }
    }
    // An unterminated last line is normal on a live rollout. Publish the
    // complete prefix only if it still covers the previously counted events.
    let mut partial = HashMap::new();
    let mut checkpoints = staged
        .prepare("SELECT file_path FROM session_checkpoint_index_v1 WHERE complete=0")
        .map_err(|error| error.to_string())?;
    let paths = checkpoints
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    fn file_name(path: &str) -> &str {
        path.rsplit(['/', '\\']).next().unwrap_or(path)
    }
    for path in paths {
        let path = path.map_err(|error| error.to_string())?;
        partial.insert(file_name(&path).to_owned(), path);
    }
    if names.is_empty() && partial.is_empty() {
        return Ok(false);
    }
    let mut stmt = active
        .prepare("SELECT file_path FROM session_log_sync")
        .map_err(|error| error.to_string())?;
    let mut rows = stmt.query([]).map_err(|error| error.to_string())?;
    while let Some(row) = rows.next().map_err(|error| error.to_string())? {
        let path = row
            .get_ref(0)
            .map_err(|error| error.to_string())?
            .as_str()
            .map_err(|error| error.to_string())?;
        let name = file_name(path);
        if names.contains(name) {
            return Ok(true);
        }
        if let Some(next) = partial.get(name) {
            let previous: i64 = active.query_row(
                "SELECT CASE WHEN EXISTS(SELECT 1 FROM session_rewrite_state WHERE file_path=?1 AND phase>0)
                 THEN (SELECT COUNT(*) FROM session_rewrite_events WHERE file_path=?1)
                 ELSE (SELECT COUNT(*) FROM session_usage_events WHERE file_path=?1) END",
                 [path], |row| row.get(0),
            ).map_err(|error| error.to_string())?;
            let rebuilt: i64 = staged
                .query_row(
                    "SELECT COUNT(*) FROM session_usage_events WHERE file_path=?1",
                    [next],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if rebuilt < previous {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// The destination remains readable in WAL mode. SQLite rolls back a backup
// dropped before Done, including cancellation and disk-write failures.
fn publish_usage_rebuild(staged: &Connection, active: &mut Connection) -> Result<(), String> {
    use rusqlite::backup::{Backup, StepResult};
    active
        .busy_timeout(Duration::from_millis(50))
        .map_err(|error| error.to_string())?;
    let copy = Backup::new(staged, active).map_err(|error| error.to_string())?;
    loop {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return Err("SESSION_USAGE_REBUILD_INCOMPLETE".into());
        }
        match copy.step(256).map_err(|error| error.to_string())? {
            StepResult::Done => return Ok(()),
            StepResult::More => std::thread::yield_now(),
            StepResult::Busy | StepResult::Locked => {
                return Err(crate::modules::background_maintenance::busy_message())
            }
            _ => return Err("SESSION_USAGE_REBUILD_INCOMPLETE".into()),
        }
    }
}

const SESSION_DIRECTORY_DEPTH: u32 = 3;

fn collect_codex_session_files_with_meta(
    codex_dir: &Path,
    errors: &mut Vec<String>,
) -> Vec<DiscoveredRolloutFile> {
    let mut files = Vec::new();
    let mut report = |path: &Path, error: std::io::Error| {
        if errors.len() < 20 {
            errors.push(format!("{}: {error}", path.display()));
        }
    };
    collect_rollout_directory(
        &codex_dir.join("sessions"),
        SESSION_DIRECTORY_DEPTH,
        None,
        &mut files,
        &mut report,
    );
    let active_names: HashSet<_> = files
        .iter()
        .filter_map(|file| {
            logical_rollout_path(&file.path)
                .file_name()
                .map(ToOwned::to_owned)
        })
        .collect();
    collect_rollout_directory(
        &codex_dir.join("archived_sessions"),
        0,
        Some(&active_names),
        &mut files,
        &mut report,
    );
    let plain_paths: HashSet<PathBuf> = files
        .iter()
        .filter(|file| !is_compressed_rollout(&file.path))
        .map(|file| file.path.clone())
        .collect();
    files.retain(|file| {
        if !is_compressed_rollout(&file.path) {
            return true;
        }
        let logical = logical_rollout_path(&file.path);
        !plain_paths.contains::<Path>(&logical)
    });
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

// A missing optional root is normal. Other I/O failures make a rebuild
// incomplete, but incremental sync can still process readable siblings.
fn collect_rollout_directory(
    dir: &Path,
    remaining: u32,
    active_names: Option<&HashSet<std::ffi::OsString>>,
    files: &mut Vec<DiscoveredRolloutFile>,
    report: &mut dyn FnMut(&Path, std::io::Error),
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && (remaining == SESSION_DIRECTORY_DEPTH || active_names.is_some()) =>
        {
            return
        }
        Err(error) => return report(dir, error),
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                report(dir, error);
                continue;
            }
        };
        let path = entry.path();
        let is_rollout = is_rollout_path(&path);
        if remaining == 0 && !is_rollout {
            continue;
        }
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => {
                report(&path, error);
                continue;
            }
        };
        if remaining > 0 && kind.is_dir() {
            collect_rollout_directory(&path, remaining - 1, None, files, report);
            continue;
        }
        if !is_rollout && !kind.is_symlink() {
            continue;
        }
        if active_names.is_some_and(|names| {
            logical_rollout_path(&path)
                .file_name()
                .is_some_and(|name| names.contains(name))
        }) {
            continue;
        }
        // On Windows, directory entries can still report the old length while
        // a writer holds a rollout open. Check the file before trusting the cursor.
        let metadata = if kind.is_symlink()
            || (cfg!(windows) && is_rollout && !is_compressed_rollout(&path))
        {
            fs::metadata(&path)
        } else {
            entry.metadata()
        };
        match metadata {
            Ok(meta) if meta.is_dir() && remaining > 0 => {
                collect_rollout_directory(&path, remaining - 1, None, files, report);
            }
            Ok(meta) if is_rollout && meta.is_file() => files.push(DiscoveredRolloutFile {
                path,
                modified: metadata_modified_nanos(&meta),
                size: meta.len(),
            }),
            Ok(_) => (),
            Err(error) => report(&path, error),
        }
    }
}

fn is_rollout_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_rollout_filename)
}

fn is_rollout_filename(file_name: &str) -> bool {
    let Some(stem) = rollout_filename_stem(file_name) else {
        return false;
    };
    stem.get(stem.len().saturating_sub(36)..)
        .is_some_and(|candidate| uuid::Uuid::parse_str(candidate).is_ok())
}

fn is_compressed_rollout(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "zst")
}

fn logical_rollout_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    if is_compressed_rollout(path) {
        std::borrow::Cow::Owned(path.with_extension(""))
    } else {
        std::borrow::Cow::Borrowed(path)
    }
}

fn rollout_filename_stem(file_name: &str) -> Option<&str> {
    file_name.strip_prefix("rollout-")?;
    file_name
        .strip_suffix(".jsonl")
        .or_else(|| file_name.strip_suffix(".jsonl.zst"))
}

fn thread_id_from_filename(path: &Path) -> Option<String> {
    let stem = rollout_filename_stem(path.file_name()?.to_str()?)?;
    let candidate = stem.get(stem.len().checked_sub(36)?..)?;
    uuid::Uuid::parse_str(candidate)
        .ok()
        .map(|value| value.hyphenated().to_string())
}

// Continuation/branch rollouts are named `...-<root-uuid>_<leaf-uuid>.jsonl`, so the stem
// carries two UUIDs joined by `_`. `thread_id_from_filename` returns the trailing leaf,
// while `session_meta.id` is the root before `_`. Returns that root id so such files can be
// treated as forks of the root (issue #2897), or None for a plain single-uuid rollout.
fn continuation_root_thread_id(file_path: &Path) -> Option<String> {
    const UUID_LEN: usize = 36;
    let stem = rollout_filename_stem(file_path.file_name()?.to_str()?)?;
    let leaf_start = stem.len().checked_sub(UUID_LEN)?;
    uuid::Uuid::parse_str(stem.get(leaf_start..)?).ok()?;
    let sep = leaf_start.checked_sub(1)?;
    if stem.get(sep..leaf_start)? != "_" {
        return None;
    }
    let root_start = sep.checked_sub(UUID_LEN)?;
    uuid::Uuid::parse_str(stem.get(root_start..sep)?)
        .ok()
        .map(|value| value.hyphenated().to_string())
}

type RolloutIndex = HashMap<String, Vec<PathBuf>>;

fn build_rollout_index<P: AsRef<Path>>(files: &[P]) -> RolloutIndex {
    let mut index = RolloutIndex::new();
    for entry in files {
        let path = entry.as_ref();
        if let Some(thread_id) = thread_id_from_filename(path) {
            index.entry(thread_id).or_default().push(path.to_path_buf());
        }
    }
    for paths in index.values_mut() {
        paths.sort();
    }
    index
}

fn load_cursors(conn: &Connection) -> Result<HashMap<String, SyncCursorState>, String> {
    let mut statement = conn
        .prepare(if get_meta_i64(conn, CURSOR_INDEX_DONE) == Some(1) {
            INDEXED_CURSORS
        } else {
            LEGACY_CURSORS
        })
        .map_err(|error| format!("读取会话用量游标失败: {error}"))?;
    let rows = statement
        .query_map([], |row| {
            let version = row.get::<_, i64>(7)?;
            let parent = row.get::<_, bool>(8)?;
            let checkpoint_version_valid =
                version == i64::from(PARSER_VERSION) || (version == 1 && !parent);
            Ok((
                row.get::<_, String>(0)?,
                SyncCursorState {
                    last_modified: row.get::<_, i64>(1)?,
                    last_size: row.get::<_, i64>(2)?,
                    last_offset: row.get::<_, i64>(3)?,
                    checkpoint_exists: row.get::<_, i64>(4)? != 0,
                    checkpoint_complete: row.get::<_, i64>(5)? != 0,
                    checkpoint_compressed: row.get::<_, i64>(6)? != 0,
                    checkpoint_version_valid,
                    checkpoint_byte_offset: row.get::<_, i64>(9)?.max(0) as u64,
                },
            ))
        })
        .map_err(|error| format!("查询会话用量游标失败: {error}"))?;
    let mut cursors = HashMap::new();
    for row in rows {
        let (path, state) = row.map_err(|error| format!("解析会话用量游标失败: {error}"))?;
        cursors.insert(path, state);
    }
    Ok(cursors)
}

fn inherit_archived_cursor(
    conn: &Connection,
    file_path: &Path,
    cursors: &HashMap<String, SyncCursorState>,
) -> Result<Option<(i64, i64, i64)>, String> {
    if file_path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        != Some("archived_sessions")
    {
        return Ok(None);
    }
    let Some(file_name) = file_path.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    let slash_suffix = format!("/{file_name}");
    let backslash_suffix = format!("\\{file_name}");
    let Some((prior_path, &prior_cursor)) = cursors
        .iter()
        .filter(|(path, _)| {
            path.as_str() != file_path.to_string_lossy().as_ref()
                && (path.ends_with(&slash_suffix) || path.ends_with(&backslash_suffix))
        })
        .max_by_key(|(_, state)| (state.last_offset, state.last_modified, state.last_size))
    else {
        return Ok(None);
    };
    let prior_checkpoint: Option<String> = conn
        .query_row(
            "SELECT state FROM session_parser_checkpoints WHERE file_path=?1",
            [prior_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let compressed = prior_checkpoint
        .and_then(|state| serde_json::from_str::<ParserCheckpoint>(&state).ok())
        .is_some_and(|checkpoint| checkpoint.compressed);
    Ok((!compressed).then_some((
        prior_cursor.last_modified,
        prior_cursor.last_size,
        prior_cursor.last_offset,
    )))
}

fn is_cursor_unchanged_completed(
    cursor: &SyncCursorState,
    file_modified: i64,
    file_size: u64,
    compressed: bool,
) -> bool {
    cursor.last_modified > 0
        && file_modified == cursor.last_modified
        && file_size == cursor.last_size.max(0) as u64
        && cursor.last_offset > 0
        && if cursor.checkpoint_exists {
            cursor.checkpoint_complete
                && cursor.checkpoint_compressed == compressed
                && cursor.checkpoint_version_valid
                && (compressed || cursor.checkpoint_byte_offset <= file_size)
        } else {
            !compressed
        }
}

struct ParallelParseJob {
    file: DiscoveredRolloutFile,
    logical_path: PathBuf,
    file_path_str: String,
    last_size: i64,
    last_offset: i64,
    prior_offset: u64,
    checkpoint: Option<ParserCheckpoint>,
}

struct ParallelParseOutcome {
    job: ParallelParseJob,
    parsed: Result<ParsedCodexFile, String>,
    project: Option<RolloutUsageProject>,
}

struct ReadyFileCommit {
    file_path_str: String,
    logical_path: PathBuf,
    file_size: u64,
    cursor_modified: i64,
    line_offset: i64,
    checkpoint: ParserCheckpoint,
    project: Option<RolloutUsageProject>,
    has_billable_tokens: bool,
    root_thread_id: String,
    to_insert: Vec<(ParsedTokenEvent, u32)>,
    pre_skipped: u32,
}

fn sync_instance_files(
    conn: &mut Connection,
    instance: &UsageInstance,
    files: &[DiscoveredRolloutFile],
    rollout_index: &RolloutIndex,
    cursors: &mut HashMap<String, SyncCursorState>,
    no_existing_checkpoints: bool,
    result: &mut CodexSessionUsageSyncResult,
) -> Result<(), String> {
    let mut parallel_jobs = Vec::new();
    let mut serial_files = Vec::new();

    for file in files {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return Ok(());
        }
        let logical_path = logical_rollout_path(&file.path).into_owned();
        let file_path_str = logical_path.to_string_lossy().into_owned();
        let compressed = is_compressed_rollout(&file.path);

        if cursors.get(&file_path_str).is_some_and(|cursor| {
            is_cursor_unchanged_completed(cursor, file.modified, file.size, compressed)
        }) {
            continue;
        }

        let (last_modified, last_size, last_offset) = match cursors.get(&file_path_str) {
            Some(cursor) => (cursor.last_modified, cursor.last_size, cursor.last_offset),
            None if compressed || cursors.is_empty() => (0, 0, 0),
            None => inherit_archived_cursor(conn, &file.path, cursors)?.unwrap_or((0, 0, 0)),
        };

        let (checkpoint, checkpoint_exists) = if no_existing_checkpoints {
            (None, false)
        } else {
            let checkpoint = if last_modified > 0
                && file.modified != last_modified
                && file.size == last_size.max(0) as u64
            {
                None
            } else {
                load_parser_checkpoint(conn, &file.path, file.size, last_size)?
            };
            let checkpoint_exists = checkpoint.is_some()
                || conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM session_parser_checkpoints WHERE file_path=?1)",
                        [&file_path_str],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(|e| e.to_string())?;
            (checkpoint, checkpoint_exists)
        };

        // A writer can append while the filesystem still reports the previous mtime.
        if file.size == last_size.max(0) as u64
            && file.modified <= last_modified
            && last_offset > 0
            && (checkpoint.as_ref().is_some_and(|c| c.complete)
                || (!compressed && !checkpoint_exists))
        {
            continue;
        }

        if let Ok(mut caches) = replay_caches().lock() {
            if let Some(pending) = caches.pending.get(&file.path).cloned() {
                if pending.modified == file.modified && pending.size == file.size {
                    match &pending.reason {
                        PendingReason::MissingParent(parent)
                            if !rollout_index.contains_key(parent) =>
                        {
                            result.deferred_files = result.deferred_files.saturating_add(1);
                            continue;
                        }
                        PendingReason::Stable(_) => {
                            result.deferred_files = result.deferred_files.saturating_add(1);
                            continue;
                        }
                        _ => {
                            caches.pending.remove(&file.path);
                        }
                    }
                }
            }
        }

        let rewrite =
            file.size < last_size.max(0) as u64 || (checkpoint.is_none() && checkpoint_exists);
        if rewrite || file.size > PARALLEL_PARSE_MAX_FILE_BYTES {
            serial_files.push(file.clone());
            continue;
        }

        let prior_offset = checkpoint.as_ref().map(|c| c.byte_offset).unwrap_or(0);
        let effective_last_offset = if compressed && checkpoint.is_none() {
            0
        } else {
            last_offset
        };
        parallel_jobs.push(ParallelParseJob {
            file: file.clone(),
            logical_path,
            file_path_str,
            last_size,
            last_offset: effective_last_offset,
            prior_offset,
            checkpoint,
        });
    }

    if parallel_jobs.len() < PARALLEL_PARSE_MIN_FILES {
        serial_files.extend(parallel_jobs.into_iter().map(|job| job.file));
    } else {
        // LPT scheduling: start largest rollout files first to minimize tail latency.
        parallel_jobs.sort_by(|left, right| right.file.size.cmp(&left.file.size));
        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 8)
            .min(parallel_jobs.len());
        let job_queue = Mutex::new(parallel_jobs.into_iter());
        let (tx, rx) = std::sync::mpsc::sync_channel::<ParallelParseOutcome>(worker_count * 2);

        let scope_result: Result<(), String> = std::thread::scope(|scope| {
            for _ in 0..worker_count {
                let worker_tx = tx.clone();
                let queue_ref = &job_queue;
                scope.spawn(move || loop {
                    if crate::modules::app_lifecycle::is_shutdown_started() {
                        break;
                    }
                    let Some(mut job) = queue_ref.lock().ok().and_then(|mut q| q.next()) else {
                        break;
                    };
                    let mut reader = UsageReaderCache::default();
                    let checkpoint = job.checkpoint.take();
                    let parsed = parse_codex_file_with_budget(
                        &job.file.path,
                        thread_id_from_filename(&job.file.path),
                        rollout_index,
                        checkpoint,
                        &mut reader,
                        ParseBatchBudget::parallel(),
                    );
                    let project = match &parsed {
                        Ok(parsed_file)
                            if parsed_file.checkpoint.complete || job.prior_offset == 0 =>
                        {
                            rollout_usage_project(&job.file.path)
                                .map_err(|error| {
                                    tracing::warn!(
                                        "[CODEX-SESSION-USAGE] 项目元数据读取失败 {}: {error}",
                                        job.file.path.display()
                                    );
                                })
                                .ok()
                        }
                        _ => None,
                    };
                    if worker_tx
                        .send(ParallelParseOutcome {
                            job,
                            parsed,
                            project,
                        })
                        .is_err()
                    {
                        break;
                    }
                });
            }
            drop(tx);

            let mut parent_reader = UsageReaderCache::default();
            let mut ready_commits: Vec<ReadyFileCommit> = Vec::new();
            let mut pending_rows: usize = 0;
            let mut loop_result: Result<(), String> = Ok(());

            for outcome in rx.iter() {
                if crate::modules::app_lifecycle::is_shutdown_started() {
                    break;
                }
                if let Err(error) = handle_parallel_outcome(
                    conn,
                    instance,
                    outcome,
                    rollout_index,
                    cursors,
                    &mut parent_reader,
                    &mut ready_commits,
                    &mut pending_rows,
                    &mut serial_files,
                    result,
                ) {
                    loop_result = Err(error);
                    break;
                }
            }

            // Drop receiver before thread scope joins so any blocked worker unblocks immediately.
            drop(rx);

            if !ready_commits.is_empty() {
                if let Err(error) = flush_ready_commits_with_resource(
                    conn,
                    instance,
                    &mut ready_commits,
                    cursors,
                    result,
                ) {
                    if loop_result.is_ok() {
                        loop_result = Err(error);
                    }
                }
            }
            loop_result
        });
        scope_result?;
    }

    for file in &serial_files {
        sync_serial_file_loop(conn, instance, file, rollout_index, cursors, result)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_parallel_outcome(
    conn: &mut Connection,
    instance: &UsageInstance,
    outcome: ParallelParseOutcome,
    rollout_index: &RolloutIndex,
    cursors: &mut HashMap<String, SyncCursorState>,
    parent_reader: &mut UsageReaderCache,
    ready_commits: &mut Vec<ReadyFileCommit>,
    pending_rows: &mut usize,
    followup_serial_files: &mut Vec<DiscoveredRolloutFile>,
    result: &mut CodexSessionUsageSyncResult,
) -> Result<(), String> {
    let ParallelParseOutcome {
        job,
        parsed,
        project,
    } = outcome;
    let mut parsed = match parsed {
        Ok(parsed) => parsed,
        Err(error) => {
            tracing::warn!(
                "[CODEX-SESSION-USAGE] 解析失败 {}: {error}",
                job.file.path.display()
            );
            if result.errors.len() < 20 {
                result
                    .errors
                    .push(format!("{}: {error}", job.file.path.display()));
            }
            return Ok(());
        }
    };

    let more = !parsed.checkpoint.complete && parsed.checkpoint.byte_offset > job.prior_offset;
    let cursor_modified = if parsed.checkpoint.complete {
        job.file.modified
    } else {
        0
    };

    if !parsed.has_billable_tokens {
        ready_commits.push(ReadyFileCommit {
            file_path_str: job.file_path_str,
            logical_path: job.logical_path,
            file_size: job.file.size,
            cursor_modified,
            line_offset: parsed.line_offset,
            checkpoint: parsed.checkpoint,
            project,
            has_billable_tokens: false,
            root_thread_id: parsed.root_thread_id.unwrap_or_default(),
            to_insert: Vec::new(),
            pre_skipped: 0,
        });
        if more {
            followup_serial_files.push(job.file);
        }
        if ready_commits.len() >= PARALLEL_COMMIT_BATCH_FILES {
            flush_ready_commits_with_resource(conn, instance, ready_commits, cursors, result)?;
            *pending_rows = 0;
        }
        return Ok(());
    }

    let Some(root_thread_id) = parsed.root_thread_id.clone() else {
        let _ = mark_deferred(
            &job.file.path,
            job.file.modified,
            job.file.size,
            PendingReason::Stable("文件名缺少有效的尾部 UUID".to_string()),
        );
        result.deferred_files = result.deferred_files.saturating_add(1);
        return Ok(());
    };
    if !parsed.root_meta_seen {
        let _ = mark_deferred(
            &job.file.path,
            job.file.modified,
            job.file.size,
            PendingReason::Stable("含计费 token 但尚无 session_meta".to_string()),
        );
        result.deferred_files = result.deferred_files.saturating_add(1);
        return Ok(());
    }

    let replay_prefix = if parsed.checkpoint.replay_closed {
        0
    } else {
        match parsed.parent {
            ParentResolution::None | ParentResolution::Paginated | ParentResolution::LocalContinuation => 0,
            ParentResolution::Deferred => {
                let _ = mark_deferred(
                    &job.file.path,
                    job.file.modified,
                    job.file.size,
                    PendingReason::Stable(
                        parsed
                            .deferred_reason
                            .unwrap_or_else(|| "分叉会话元数据不完整".to_string()),
                    ),
                );
                result.deferred_files = result.deferred_files.saturating_add(1);
                return Ok(());
            }
            ParentResolution::Parent => {
                let Some(parent_id) = parsed.parent_id.as_deref() else {
                    let _ = mark_deferred(
                        &job.file.path,
                        job.file.modified,
                        job.file.size,
                        PendingReason::Stable("分叉会话缺少父会话 ID".to_string()),
                    );
                    result.deferred_files = result.deferred_files.saturating_add(1);
                    return Ok(());
                };
                let Some(cutoff) = parsed.root_timestamp else {
                    let _ = mark_deferred(
                        &job.file.path,
                        job.file.modified,
                        job.file.size,
                        PendingReason::Stable(
                            "parented rollout 的 root meta 缺少有效 timestamp".to_string(),
                        ),
                    );
                    result.deferred_files = result.deferred_files.saturating_add(1);
                    return Ok(());
                };
                if !ready_commits.is_empty() {
                    flush_ready_commits_with_resource(
                        conn,
                        instance,
                        ready_commits,
                        cursors,
                        result,
                    )?;
                    *pending_rows = 0;
                }
                let replay = loop {
                    if crate::modules::app_lifecycle::is_shutdown_started() {
                        return Ok(());
                    }
                    let Some(resource) = crate::modules::background_maintenance::try_resource()
                    else {
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    };
                    let outcome = resolve_parent_replay_complete(
                        conn,
                        parent_id,
                        cutoff,
                        rollout_index,
                        &parsed.token_events,
                        &mut parsed.checkpoint,
                        parent_reader,
                    );
                    drop(resource);
                    break outcome;
                };
                match replay {
                    Ok(ParentReplay::Pending) => {
                        followup_serial_files.push(job.file);
                        return Ok(());
                    }
                    Ok(ParentReplay::Matched(count)) => count,
                    Err(reason) => {
                        let pending_reason = if rollout_index.contains_key(parent_id) {
                            PendingReason::Retryable(reason)
                        } else {
                            PendingReason::MissingParent(parent_id.to_string())
                        };
                        let _ = mark_deferred(
                            &job.file.path,
                            job.file.modified,
                            job.file.size,
                            pending_reason,
                        );
                        result.deferred_files = result.deferred_files.saturating_add(1);
                        return Ok(());
                    }
                }
            }
            ParentResolution::Continuation => {
                match (parsed.parent_id.as_deref(), parsed.root_timestamp) {
                    (Some(parent_id), Some(cutoff)) => {
                        if !ready_commits.is_empty() {
                            flush_ready_commits_with_resource(
                                conn,
                                instance,
                                ready_commits,
                                cursors,
                                result,
                            )?;
                            *pending_rows = 0;
                        }
                        let replay = loop {
                            if crate::modules::app_lifecycle::is_shutdown_started() {
                                return Ok(());
                            }
                            let Some(resource) =
                                crate::modules::background_maintenance::try_resource()
                            else {
                                std::thread::sleep(Duration::from_millis(10));
                                continue;
                            };
                            let outcome = resolve_parent_replay_complete(
                                conn,
                                parent_id,
                                cutoff,
                                rollout_index,
                                &parsed.token_events,
                                &mut parsed.checkpoint,
                                parent_reader,
                            );
                            drop(resource);
                            break outcome;
                        };
                        match replay {
                            Ok(ParentReplay::Pending) => {
                                followup_serial_files.push(job.file);
                                return Ok(());
                            }
                            Ok(ParentReplay::Matched(count)) => count,
                            Err(_) => 0,
                        }
                    }
                    _ => 0,
                }
            }
        }
    };
    parsed.checkpoint.replay_closed |=
        matches!(parsed.parent, ParentResolution::None | ParentResolution::Paginated | ParentResolution::LocalContinuation)
            || replay_prefix < parsed.token_events.len();

    if let Ok(mut caches) = replay_caches().lock() {
        caches.pending.remove(&job.file.path);
    }

    let mut to_insert = Vec::new();
    let mut pre_skipped = 0u32;
    for (token_offset, event) in parsed.token_events.into_iter().enumerate() {
        let Some(event_index) = event.event_index else {
            continue;
        };
        if token_offset < replay_prefix {
            if event.line_offset > job.last_offset {
                pre_skipped = pre_skipped.saturating_add(1);
            }
            continue;
        }
        if event.line_offset <= job.last_offset && job.file.size >= job.last_size.max(0) as u64 {
            continue;
        }
        to_insert.push((event, event_index));
    }

    *pending_rows = pending_rows.saturating_add(to_insert.len());
    ready_commits.push(ReadyFileCommit {
        file_path_str: job.file_path_str,
        logical_path: job.logical_path,
        file_size: job.file.size,
        cursor_modified,
        line_offset: parsed.line_offset,
        checkpoint: parsed.checkpoint,
        project,
        has_billable_tokens: true,
        root_thread_id,
        to_insert,
        pre_skipped,
    });
    if more {
        followup_serial_files.push(job.file);
    }

    if ready_commits.len() >= PARALLEL_COMMIT_BATCH_FILES
        || *pending_rows >= PARALLEL_COMMIT_BATCH_ROWS
    {
        flush_ready_commits_with_resource(conn, instance, ready_commits, cursors, result)?;
        *pending_rows = 0;
    }
    Ok(())
}

fn flush_ready_commits_with_resource(
    conn: &mut Connection,
    instance: &UsageInstance,
    ready_commits: &mut Vec<ReadyFileCommit>,
    cursors: &mut HashMap<String, SyncCursorState>,
    result: &mut CodexSessionUsageSyncResult,
) -> Result<(), String> {
    if ready_commits.is_empty() {
        return Ok(());
    }
    let resource = loop {
        if let Some(resource) = crate::modules::background_maintenance::try_resource() {
            break resource;
        }
        if crate::modules::app_lifecycle::is_shutdown_started() {
            ready_commits.clear();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    let mut per_file_counts: Vec<(u32, u32)> = Vec::with_capacity(ready_commits.len());
    {
        let tx = conn
            .unchecked_transaction()
            .map_err(|error| format!("开启会话用量批量写入事务失败: {error}"))?;
        {
            let mut statement = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO session_usage_events (
                        request_id, instance_id, instance_name, session_id, model,
                        timestamp, input_tokens, cached_input_tokens, output_tokens, file_path
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )
                .map_err(|error| format!("准备会话用量写入失败: {error}"))?;
            for commit in ready_commits.iter() {
                let mut imported = 0u32;
                let mut skipped = commit.pre_skipped;
                for (event, event_index) in &commit.to_insert {
                    let request_id =
                        format!("{REQUEST_ID_PREFIX}:{}:{event_index}", commit.root_thread_id);
                    let changed = statement
                        .execute(params![
                            request_id,
                            instance.id,
                            instance.name,
                            commit.root_thread_id,
                            event.model,
                            event.timestamp.unwrap_or(0),
                            event.delta.input as i64,
                            event.delta.cached_input as i64,
                            event.delta.output as i64,
                            commit.file_path_str,
                        ])
                        .map_err(|error| format!("写入会话用量失败: {error}"))?;
                    if changed > 0 {
                        imported = imported.saturating_add(1);
                    } else {
                        skipped = skipped.saturating_add(1);
                    }
                }
                per_file_counts.push((imported, skipped));
            }
        }
        for commit in ready_commits.iter() {
            upsert_cursor_on_conn(
                &tx,
                &commit.file_path_str,
                &instance.id,
                commit.cursor_modified,
                commit.file_size,
                commit.line_offset,
            )?;
            save_parser_checkpoint(&tx, &commit.logical_path, &commit.checkpoint)?;
            if commit.has_billable_tokens || commit.project.is_some() {
                save_usage_project(
                    &tx,
                    &commit.file_path_str,
                    &commit.root_thread_id,
                    commit.project.as_ref(),
                )?;
            }
            publish_rewrite(&tx, &commit.file_path_str, commit.checkpoint.complete)?;
        }
        tx.commit()
            .map_err(|error| format!("提交会话用量批量写入失败: {error}"))?;
    }
    drop(resource);

    for (commit, (imported, skipped)) in ready_commits.drain(..).zip(per_file_counts) {
        result.imported = result.imported.saturating_add(imported);
        result.skipped = result.skipped.saturating_add(skipped);
        if imported > 0 || skipped > 0 {
            result.files_changed = result.files_changed.saturating_add(1);
        }
        cursors.insert(
            commit.file_path_str,
            SyncCursorState::from_checkpoint(
                commit.cursor_modified,
                commit.file_size as i64,
                commit.line_offset,
                &commit.checkpoint,
            ),
        );
    }
    Ok(())
}

fn sync_serial_file_loop(
    conn: &mut Connection,
    instance: &UsageInstance,
    file: &DiscoveredRolloutFile,
    rollout_index: &RolloutIndex,
    cursors: &mut HashMap<String, SyncCursorState>,
    result: &mut CodexSessionUsageSyncResult,
) -> Result<(), String> {
    let mut file_changed = false;
    let mut first_attempt = true;
    let mut reader = UsageReaderCache::default();
    let mut parent_reader = UsageReaderCache::default();
    loop {
        if crate::modules::app_lifecycle::is_shutdown_started() {
            return Ok(());
        }
        let Some(resource) = crate::modules::background_maintenance::try_resource() else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        let known_meta = first_attempt.then_some((file.modified, file.size));
        first_attempt = false;
        let file_result = sync_single_file(
            conn,
            instance,
            &file.path,
            known_meta,
            rollout_index,
            cursors,
            &mut reader,
            &mut parent_reader,
        );
        drop(resource);
        match file_result {
            Ok(file_result) => {
                result.imported = result.imported.saturating_add(file_result.imported);
                result.skipped = result.skipped.saturating_add(file_result.skipped);
                if !file_changed && (file_result.imported > 0 || file_result.skipped > 0) {
                    result.files_changed = result.files_changed.saturating_add(1);
                    file_changed = true;
                }
                if file_result.deferred {
                    result.deferred_files = result.deferred_files.saturating_add(1);
                }
                if file_result.more {
                    std::thread::yield_now();
                    continue;
                }
            }
            Err(error) => {
                tracing::warn!(
                    "[CODEX-SESSION-USAGE] 解析失败 {}: {error}",
                    file.path.display()
                );
                if result.errors.len() < 20 {
                    result
                        .errors
                        .push(format!("{}: {error}", file.path.display()));
                }
            }
        }
        break;
    }
    Ok(())
}

fn sync_single_file(
    conn: &mut Connection,
    instance: &UsageInstance,
    file_path: &Path,
    known_meta: Option<(i64, u64)>,
    rollout_index: &RolloutIndex,
    cursors: &mut HashMap<String, SyncCursorState>,
    reader: &mut UsageReaderCache,
    parent_reader: &mut UsageReaderCache,
) -> Result<FileSyncResult, String> {
    let logical_path = logical_rollout_path(file_path);
    let file_path_str = logical_path.to_string_lossy().into_owned();
    let compressed = is_compressed_rollout(file_path);
    let (file_modified, file_size) = match known_meta {
        Some(meta) => meta,
        None => {
            let metadata =
                fs::metadata(file_path).map_err(|error| format!("无法读取文件元数据: {error}"))?;
            (metadata_modified_nanos(&metadata), metadata.len())
        }
    };

    // Fast path: skip unchanged completed files without per-file SQLite queries or SHA-256 disk reads.
    if cursors.get(&file_path_str).is_some_and(|cursor| {
        is_cursor_unchanged_completed(cursor, file_modified, file_size, compressed)
    }) {
        return Ok(FileSyncResult::default());
    }

    let (last_modified, last_size, last_offset) = match cursors.get(&file_path_str) {
        Some(cursor) => (cursor.last_modified, cursor.last_size, cursor.last_offset),
        // A compressed rollout moved to the archive must replay from zero
        // and deduplicate by ID because the cursor uses different offsets.
        None if compressed => (0, 0, 0),
        None => inherit_archived_cursor(conn, file_path, cursors)?.unwrap_or((0, 0, 0)),
    };

    let checkpoint = if last_modified > 0
        && file_modified != last_modified
        && file_size == last_size.max(0) as u64
    {
        None
    } else {
        load_parser_checkpoint(conn, file_path, file_size, last_size)?
    };
    let checkpoint_exists = checkpoint.is_some()
        || conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM session_parser_checkpoints WHERE file_path=?1)",
                [&file_path_str],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?;
    if file_size == last_size.max(0) as u64
        && file_modified <= last_modified
        && last_offset > 0
        && (checkpoint.as_ref().is_some_and(|c| c.complete) || (!compressed && !checkpoint_exists))
    {
        return Ok(FileSyncResult::default());
    }

    if let Ok(mut caches) = replay_caches().lock() {
        if let Some(pending) = caches.pending.get(file_path).cloned() {
            if pending.modified == file_modified && pending.size == file_size {
                match &pending.reason {
                    PendingReason::MissingParent(parent) if !rollout_index.contains_key(parent) => {
                        return Ok(FileSyncResult {
                            deferred: true,
                            ..FileSyncResult::default()
                        });
                    }
                    PendingReason::Stable(_) => {
                        return Ok(FileSyncResult {
                            deferred: true,
                            ..FileSyncResult::default()
                        });
                    }
                    _ => {
                        caches.pending.remove(file_path);
                    }
                }
            }
        }
    }

    let prior_offset = checkpoint.as_ref().map(|c| c.byte_offset).unwrap_or(0);
    let rewrite =
        file_size < last_size.max(0) as u64 || (checkpoint.is_none() && checkpoint_exists);
    let last_offset = if rewrite || (compressed && checkpoint.is_none()) {
        0
    } else {
        last_offset
    };
    if rewrite && !prepare_rewrite_batch_limit(conn, &file_path_str, FOREGROUND_REWRITE_BATCH_ROWS)? {
        return Ok(FileSyncResult {
            more: true,
            ..Default::default()
        });
    }
    let mut parsed = parse_codex_file_with_budget(
        file_path,
        thread_id_from_filename(file_path),
        rollout_index,
        checkpoint,
        reader,
        ParseBatchBudget::foreground(),
    )?;
    let more = !parsed.checkpoint.complete && parsed.checkpoint.byte_offset > prior_offset;
    let cursor_modified = if parsed.checkpoint.complete {
        file_modified
    } else {
        0
    };
    let project = if parsed.checkpoint.complete || (!rewrite && prior_offset == 0) {
        rollout_usage_project(file_path)
            .map_err(|error| {
                tracing::warn!("[CODEX-SESSION-USAGE] 项目元数据读取失败 {}: {error}", file_path.display());
            })
            .ok()
    } else {
        None
    };
    if !parsed.has_billable_tokens {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        upsert_cursor_on_conn(
            &tx,
            &file_path_str,
            &instance.id,
            cursor_modified,
            file_size,
            parsed.line_offset,
        )?;
        save_parser_checkpoint(&tx, &logical_path, &parsed.checkpoint)?;
        if let Some(project) = &project {
            save_usage_project(
                &tx,
                &file_path_str,
                parsed.root_thread_id.as_deref().unwrap_or(""),
                Some(project),
            )?;
        }
        publish_rewrite(&tx, &file_path_str, parsed.checkpoint.complete)?;
        tx.commit().map_err(|e| e.to_string())?;
        cursors.insert(
            file_path_str,
            SyncCursorState::from_checkpoint(
                cursor_modified,
                file_size as i64,
                parsed.line_offset,
                &parsed.checkpoint,
            ),
        );
        return Ok(FileSyncResult {
            more,
            ..FileSyncResult::default()
        });
    }

    let Some(root_thread_id) = parsed.root_thread_id.as_deref() else {
        return Ok(mark_deferred(
            file_path,
            file_modified,
            file_size,
            PendingReason::Stable("文件名缺少有效的尾部 UUID".to_string()),
        ));
    };
    if !parsed.root_meta_seen {
        return Ok(mark_deferred(
            file_path,
            file_modified,
            file_size,
            PendingReason::Stable("含计费 token 但尚无 session_meta".to_string()),
        ));
    }

    let replay_prefix = if parsed.checkpoint.replay_closed {
        0
    } else {
        match parsed.parent {
            ParentResolution::None | ParentResolution::Paginated | ParentResolution::LocalContinuation => 0,
            ParentResolution::Deferred => {
                return Ok(mark_deferred(
                    file_path,
                    file_modified,
                    file_size,
                    PendingReason::Stable(
                        parsed
                            .deferred_reason
                            .unwrap_or_else(|| "分叉会话元数据不完整".to_string()),
                    ),
                ));
            }
            ParentResolution::Parent => {
                let Some(parent_id) = parsed.parent_id.as_deref() else {
                    return Ok(mark_deferred(
                        file_path,
                        file_modified,
                        file_size,
                        PendingReason::Stable("分叉会话缺少父会话 ID".to_string()),
                    ));
                };
                let Some(cutoff) = parsed.root_timestamp else {
                    return Ok(mark_deferred(
                        file_path,
                        file_modified,
                        file_size,
                        PendingReason::Stable(
                            "parented rollout 的 root meta 缺少有效 timestamp".to_string(),
                        ),
                    ));
                };
                match resolve_parent_replay_complete(
                    conn,
                    parent_id,
                    cutoff,
                    rollout_index,
                    &parsed.token_events,
                    &mut parsed.checkpoint,
                    parent_reader,
                ) {
                    Ok(ParentReplay::Pending) => {
                        return Ok(FileSyncResult {
                            more: true,
                            ..Default::default()
                        })
                    }
                    Ok(ParentReplay::Matched(count)) => count,
                    Err(reason) => {
                        let pending_reason = if rollout_index.contains_key(parent_id) {
                            PendingReason::Retryable(reason)
                        } else {
                            PendingReason::MissingParent(parent_id.to_string())
                        };
                        return Ok(mark_deferred(
                            file_path,
                            file_modified,
                            file_size,
                            pending_reason,
                        ));
                    }
                }
            }
            ParentResolution::Continuation => {
                // Continuation/branch rollout `...-<root-uuid>_<leaf-uuid>.jsonl`: the parent is
                // only used to skip replayed context. If the root rollout is unavailable, count
                // every event rather than dropping the file.
                match (parsed.parent_id.as_deref(), parsed.root_timestamp) {
                    (Some(parent_id), Some(cutoff)) => {
                        match resolve_parent_replay_complete(
                            conn,
                            parent_id,
                            cutoff,
                            rollout_index,
                            &parsed.token_events,
                            &mut parsed.checkpoint,
                            parent_reader,
                        ) {
                            Ok(ParentReplay::Pending) => {
                                return Ok(FileSyncResult {
                                    more: true,
                                    ..Default::default()
                                })
                            }
                            Ok(ParentReplay::Matched(count)) => count,
                            Err(_) => 0,
                        }
                    }
                    _ => 0,
                }
            }
        }
    };
    parsed.checkpoint.replay_closed |= matches!(parsed.parent, ParentResolution::None | ParentResolution::Paginated | ParentResolution::LocalContinuation)
        || replay_prefix < parsed.token_events.len();

    if let Ok(mut caches) = replay_caches().lock() {
        caches.pending.remove(file_path);
    }

    let mut to_insert = Vec::new();
    let mut result = FileSyncResult {
        more,
        ..FileSyncResult::default()
    };
    for (token_offset, event) in parsed.token_events.iter().enumerate() {
        let Some(event_index) = event.event_index else {
            continue;
        };
        if token_offset < replay_prefix {
            if event.line_offset > last_offset {
                result.skipped = result.skipped.saturating_add(1);
            }
            continue;
        }
        if event.line_offset <= last_offset && file_size >= last_size.max(0) as u64 {
            continue;
        }
        to_insert.push((event, event_index));
    }

    {
        let tx = conn
            .unchecked_transaction()
            .map_err(|error| format!("开启会话用量写入事务失败: {error}"))?;
        {
            let mut statement = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO session_usage_events (
                        request_id, instance_id, instance_name, session_id, model,
                        timestamp, input_tokens, cached_input_tokens, output_tokens, file_path
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )
                .map_err(|error| format!("准备会话用量写入失败: {error}"))?;
            for (event, event_index) in &to_insert {
                let request_id = format!("{REQUEST_ID_PREFIX}:{root_thread_id}:{event_index}");
                let changed = statement
                    .execute(params![
                        request_id,
                        instance.id,
                        instance.name,
                        root_thread_id,
                        event.model,
                        event.timestamp.unwrap_or(0),
                        event.delta.input as i64,
                        event.delta.cached_input as i64,
                        event.delta.output as i64,
                        file_path_str,
                    ])
                    .map_err(|error| format!("写入会话用量失败: {error}"))?;
                if changed > 0 {
                    result.imported = result.imported.saturating_add(1);
                } else {
                    result.skipped = result.skipped.saturating_add(1);
                }
            }
        }
        upsert_cursor_on_conn(
            &tx,
            &file_path_str,
            &instance.id,
            cursor_modified,
            file_size,
            parsed.line_offset,
        )?;
        save_parser_checkpoint(&tx, &logical_path, &parsed.checkpoint)?;
        save_usage_project(&tx, &file_path_str, &root_thread_id, project.as_ref())?;
        publish_rewrite(&tx, &file_path_str, parsed.checkpoint.complete)?;
        tx.commit()
            .map_err(|error| format!("提交会话用量写入失败: {error}"))?;
        cursors.insert(
            file_path_str,
            SyncCursorState::from_checkpoint(
                cursor_modified,
                file_size as i64,
                parsed.line_offset,
                &parsed.checkpoint,
            ),
        );
    }

    Ok(result)
}

fn mark_deferred(
    file_path: &Path,
    modified: i64,
    size: u64,
    reason: PendingReason,
) -> FileSyncResult {
    let entry = PendingEntry {
        modified,
        size,
        reason,
    };
    if let Ok(mut caches) = replay_caches().lock() {
        caches.pending.insert(file_path.to_path_buf(), entry);
    }
    FileSyncResult {
        deferred: true,
        ..FileSyncResult::default()
    }
}

fn upsert_cursor_on_conn(
    conn: &Connection,
    file_path: &str,
    instance_id: &str,
    modified: i64,
    size: u64,
    line_offset: i64,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO session_log_sync (
            file_path, instance_id, last_modified, last_size, last_line_offset
        ) VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT(file_path) DO UPDATE SET
            instance_id = excluded.instance_id,
            last_modified = excluded.last_modified,
            last_size = excluded.last_size,
            last_line_offset = excluded.last_line_offset",
        params![file_path, instance_id, modified, size as i64, line_offset],
    )
    .map_err(|error| format!("更新会话用量游标失败: {error}"))?;
    Ok(())
}

// A continuation carries its ancestor's session_meta timestamp. Only the
// trailing UUIDv7 dates the creation of this local branch (in UTC milliseconds).
fn continuation_start(id: &str) -> Option<DateTime<Utc>> {
    let uuid = uuid::Uuid::parse_str(id).ok()?;
    if uuid.get_version_num() != 7 {
        return None;
    }
    DateTime::from_timestamp_millis((uuid.as_u128() >> 80) as i64)
}

fn parse_codex_file_with_budget(
    file_path: &Path,
    root_thread_id: Option<String>,
    rollout_index: &RolloutIndex,
    checkpoint: Option<ParserCheckpoint>,
    cache: &mut UsageReaderCache,
    budget: ParseBatchBudget,
) -> Result<ParsedCodexFile, String> {
    let previous = checkpoint.unwrap_or_default();
    let compressed = is_compressed_rollout(file_path);
    let reader = cache.at(file_path, previous.byte_offset)?;
    let mut root_meta_seen = previous.root_meta_seen;
    let mut root_timestamp = previous.root_timestamp;
    let mut parent = previous.parent;
    let mut local_start = if parent == ParentResolution::LocalContinuation {
        root_thread_id.as_deref().and_then(continuation_start)
    } else {
        None
    };
    let mut parent_id = previous.parent_id.clone();
    let mut deferred_reason = previous.deferred_reason.clone();
    let mut current_model = previous.current_model.clone();
    let mut total_high_water = previous.total_high_water.clone();
    let mut latest_token_totals = previous.latest_token_totals;
    let mut last_signature_by_source: HashMap<Option<String>, TokenUsageSignature> =
        previous.signatures.iter().cloned().collect();
    let mut previous_token_signature = previous.previous_token_signature.clone();
    let mut event_index = previous.event_index;
    let mut token_events = Vec::new();
    let mut line_offset = previous.line_offset;
    let mut has_billable_tokens = previous.has_billable_tokens;
    let mut discard_line = previous.discard_line;
    let started = std::time::Instant::now();
    let (byte_offset, complete) = loop {
        let position = reader.offset;
        if line_offset > previous.line_offset
            && (position.saturating_sub(previous.byte_offset) >= budget.max_bytes
                || token_events.len() >= budget.max_events
                || started.elapsed() >= budget.max_time)
        {
            break (position, reader.at_eof()?);
        }
        let Some(line) = read_usage_line(reader, &mut discard_line)? else {
            break (position, true);
        };
        // A plain rollout can grow, so retry its unterminated line later.
        if !compressed && !line.ends_with('\n') && !line.is_empty() {
            break (position, false);
        }
        line_offset += 1;
        if line.trim().is_empty() {
            continue;
        }

        let is_event_msg = line.contains("\"event_msg\"");
        let is_turn_context = line.contains("\"turn_context\"");
        let is_session_meta = line.contains("\"session_meta\"");
        if !is_event_msg && !is_turn_context && !is_session_meta {
            continue;
        }
        if is_event_msg && !line.contains("\"token_count\"") {
            continue;
        }

        let Ok(value) = serde_json::from_str::<JsonValue>(&line) else {
            continue;
        };
        let Some(event_type) = value.get("type").and_then(JsonValue::as_str) else {
            continue;
        };

        match event_type {
            "session_meta" if !root_meta_seen => {
                root_meta_seen = true;
                root_timestamp = parse_timestamp(value.get("timestamp"));
                let payload = value.get("payload").unwrap_or(&JsonValue::Null);
                match explicit_parent_from_meta(payload) {
                    Ok(None) => {}
                    Ok(Some(parent_thread_id)) => {
                        if root_thread_id.as_deref() == Some(parent_thread_id.as_str()) {
                            parent = ParentResolution::Deferred;
                            deferred_reason =
                                Some("parent_thread_id 与 root_thread_id 相同".to_string());
                        } else {
                            let base = &payload["history_base"];
                            let first_ordinal = value["ordinal"].as_u64();
                            parent = if payload["history_mode"] == "paginated"
                                && base["thread_id"] == parent_thread_id
                                && base["end_byte_offset"].as_u64().is_some()
                                && first_ordinal.is_some_and(|start| base["end_ordinal_exclusive"].as_u64() == Some(start))
                            {
                                // Parent history is referenced by byte/ordinal, not copied into this file.
                                ParentResolution::Paginated
                            } else {
                                ParentResolution::Parent
                            };
                            parent_id = Some(parent_thread_id);
                        }
                    }
                    Err(reason) => {
                        parent = ParentResolution::Deferred;
                        deferred_reason = Some(reason);
                    }
                }

                let meta_thread_id = non_empty_string(
                    payload
                        .get("id")
                        .or_else(|| payload.get("thread_id"))
                        .or_else(|| payload.get("threadId")),
                );
                if let (Some(filename_id), Some(meta_id)) = (&root_thread_id, meta_thread_id) {
                    if filename_id != &meta_id {
                        // The trailing leaf UUID (root_thread_id) differs from the meta id. For
                        // the continuation/branch form `...-<root-uuid>_<leaf-uuid>.jsonl` the meta
                        // id is the root before `_`; treat it as a fork of the root so replayed
                        // parent context is skipped and only new turns are counted, instead of
                        // dropping the whole rollout (issue #2897).
                        let continuation_root = continuation_root_thread_id(file_path)
                            .filter(|root_uuid| *root_uuid == meta_id);
                        if let Some(root_uuid) = continuation_root {
                            if parent == ParentResolution::None {
                                parent = ParentResolution::Continuation;
                                parent_id = Some(root_uuid);
                            } else if parent == ParentResolution::Parent
                                && parent_id.as_ref().is_some_and(|id| !rollout_index.contains_key(id))
                            {
                                // forked_from_id here belongs to the copied root. Prefer a
                                // locally available original, otherwise use the new leaf's
                                // creation time. Never relax an inconsistent meta identity.
                                if let Some(start) = continuation_start(filename_id) {
                                    if rollout_index.contains_key(&root_uuid) {
                                        parent_id = Some(root_uuid);
                                        root_timestamp = Some(start);
                                    } else {
                                        parent = ParentResolution::LocalContinuation;
                                        local_start = Some(start);
                                    }
                                }
                            }
                        } else {
                            parent = ParentResolution::Deferred;
                            deferred_reason = Some(format!(
                                "文件名线程 ID ({filename_id}) 与 root meta ID ({meta_id}) 不一致"
                            ));
                        }
                    }
                }
            }
            "turn_context" => {
                if let Some(payload) = value.get("payload") {
                    if let Some(model) = payload
                        .get("model")
                        .or_else(|| payload.get("info").and_then(|info| info.get("model")))
                        .and_then(JsonValue::as_str)
                    {
                        current_model = normalize_codex_model(model);
                    }
                }
            }
            "event_msg" => {
                let Some(payload) = value.get("payload") else {
                    continue;
                };
                if payload.get("type").and_then(JsonValue::as_str) != Some("token_count") {
                    continue;
                }
                let Some(info) = payload.get("info").filter(|info| !info.is_null()) else {
                    continue;
                };
                if !compressed || line.len() <= rollout_reader::COMPRESSED_TOKEN_RECORD_LIMIT {
                    latest_token_totals = rollout_reader::token_totals(info).or(latest_token_totals);
                }
                let Some(signature) = parse_token_signature(info) else {
                    continue;
                };
                if let Some(model) = info
                    .get("model")
                    .or_else(|| info.get("model_name"))
                    .or_else(|| payload.get("model"))
                    .and_then(JsonValue::as_str)
                {
                    current_model = normalize_codex_model(model);
                }

                let snapshot_source = token_snapshot_source(payload);
                let total = info
                    .get("total_token_usage")
                    .and_then(parse_cumulative_tokens);
                let last = info
                    .get("last_token_usage")
                    .and_then(parse_cumulative_tokens);
                if total.is_none() && last.is_none() {
                    continue;
                }
                let has_total_snapshot = total.is_some();
                let duplicate_snapshot = has_total_snapshot
                    && (last_signature_by_source.get(&snapshot_source) == Some(&signature)
                        || previous_token_signature.as_ref() == Some(&signature));
                if has_total_snapshot {
                    if !last_signature_by_source.contains_key(&snapshot_source)
                        && last_signature_by_source.len() >= 1024
                    {
                        return Err("usage snapshot source count exceeds checkpoint budget".into());
                    }
                    last_signature_by_source.insert(snapshot_source, signature.clone());
                }
                previous_token_signature = Some(signature.clone());

                let timestamp = parse_timestamp(value.get("timestamp"));
                // Keep copied counters as a baseline even when their events are excluded.
                let copied = local_start.is_some_and(|start| timestamp.is_none_or(|at| at < start));
                let delta = if duplicate_snapshot || copied {
                    DeltaTokens::default()
                } else if let Some(last) = last {
                    DeltaTokens {
                        input: last.input,
                        cached_input: last.cached_input,
                        output: last.output,
                    }
                } else if let Some(total) = total.as_ref() {
                    if matches!(parent, ParentResolution::Paginated | ParentResolution::LocalContinuation)
                        && total_high_water.is_none()
                    {
                        // The first cumulative snapshot also includes the ancestor's usage.
                        // Without a per-turn counter it can only establish a baseline.
                        DeltaTokens::default()
                    } else {
                        compute_delta(&total_high_water, total)
                    }
                } else {
                    continue;
                };
                if let Some(total) = total {
                    if let Some(high_water) = total_high_water.as_mut() {
                        update_high_water(high_water, &total);
                    } else {
                        total_high_water = Some(total);
                    }
                }
                let delta = DeltaTokens {
                    cached_input: delta.cached_input.min(delta.input),
                    ..delta
                };
                let nonzero_index = if delta.is_zero() {
                    None
                } else {
                    has_billable_tokens = true;
                    event_index = event_index.saturating_add(1);
                    Some(event_index)
                };
                token_events.push(ParsedTokenEvent {
                    line_offset,
                    signature,
                    delta,
                    event_index: nonzero_index,
                    model: current_model.clone(),
                    timestamp: timestamp.map(|value| value.timestamp()),
                });
            }
            _ => {}
        }
    };
    let checkpoint = ParserCheckpoint {
        version: PARSER_VERSION,
        byte_offset,
        line_offset,
        root_meta_seen,
        root_timestamp,
        parent,
        parent_id: parent_id.clone(),
        deferred_reason: deferred_reason.clone(),
        current_model,
        total_high_water,
        latest_token_totals,
        signatures: last_signature_by_source.into_iter().collect(),
        previous_token_signature,
        event_index,
        has_billable_tokens,
        replay_matched: previous.replay_matched,
        replay_closed: previous.replay_closed,
        anchor: checkpoint_anchor(file_path, byte_offset)?,
        complete,
        discard_line,
        compressed,
    };
    Ok(ParsedCodexFile {
        checkpoint,
        root_thread_id,
        root_meta_seen,
        root_timestamp,
        parent_id,
        parent,
        deferred_reason,
        token_events,
        line_offset,
        has_billable_tokens,
    })
}

fn explicit_parent_from_meta(payload: &JsonValue) -> Result<Option<String>, String> {
    let forked_from = non_empty_string(payload.get("forked_from_id"));
    let spawned_from = payload
        .get("source")
        .and_then(|source| source.get("subagent"))
        .and_then(|subagent| subagent.get("thread_spawn"))
        .and_then(|spawn| non_empty_string(spawn.get("parent_thread_id")));

    let parent = match (forked_from, spawned_from) {
        (None, None) => return Ok(None),
        (Some(parent), None) | (None, Some(parent)) => parent,
        (Some(forked), Some(spawned)) if forked == spawned => forked,
        (Some(forked), Some(spawned)) => {
            return Err(format!(
                "forked_from_id ({forked}) 与 thread_spawn.parent_thread_id ({spawned}) 不一致"
            ));
        }
    };

    uuid::Uuid::parse_str(&parent)
        .map(|value| Some(value.hyphenated().to_string()))
        .map_err(|_| format!("显式 parent_thread_id 不是有效 UUID: {parent}"))
}

fn normalize_codex_model(raw: &str) -> String {
    let mut name = raw.to_lowercase();
    if let Some(pos) = name.rfind('/') {
        name = name[pos + 1..].to_string();
    }
    if name.len() > 11 && name.is_char_boundary(name.len() - 11) {
        let suffix = &name[name.len() - 11..];
        if suffix.is_ascii()
            && suffix.as_bytes()[0] == b'-'
            && suffix[1..5].chars().all(|c| c.is_ascii_digit())
            && suffix.as_bytes()[5] == b'-'
            && suffix[6..8].chars().all(|c| c.is_ascii_digit())
            && suffix.as_bytes()[8] == b'-'
            && suffix[9..11].chars().all(|c| c.is_ascii_digit())
        {
            name.truncate(name.len() - 11);
        }
    }
    if name.len() > 9 {
        let parts: Vec<&str> = name.rsplitn(2, '-').collect();
        if parts.len() == 2 {
            if let Some(suffix) = parts.first() {
                if suffix.len() == 8 && suffix.chars().all(|c| c.is_ascii_digit()) {
                    name = parts[1].to_string();
                }
            }
        }
    }
    name
}

fn compute_delta(prev: &Option<CumulativeTokens>, current: &CumulativeTokens) -> DeltaTokens {
    match prev {
        None => DeltaTokens {
            input: current.input,
            cached_input: current.cached_input,
            output: current.output,
        },
        Some(previous) => DeltaTokens {
            input: current.input.saturating_sub(previous.input),
            cached_input: current.cached_input.saturating_sub(previous.cached_input),
            output: current.output.saturating_sub(previous.output),
        },
    }
}

fn update_high_water(high_water: &mut CumulativeTokens, current: &CumulativeTokens) {
    high_water.input = high_water.input.max(current.input);
    high_water.cached_input = high_water.cached_input.max(current.cached_input);
    high_water.output = high_water.output.max(current.output);
}

fn parse_cumulative_tokens(total_usage: &JsonValue) -> Option<CumulativeTokens> {
    let fields = total_usage.as_object()?;
    if ![
        "input_tokens",
        "cached_input_tokens",
        "cache_read_input_tokens",
        "output_tokens",
        "reasoning_output_tokens",
        "total_tokens",
    ]
    .iter()
    .any(|field| fields.contains_key(*field))
    {
        return None;
    }
    Some(CumulativeTokens {
        input: total_usage
            .get("input_tokens")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0),
        cached_input: total_usage
            .get("cached_input_tokens")
            .or_else(|| total_usage.get("cache_read_input_tokens"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0),
        output: total_usage
            .get("output_tokens")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0),
    })
}

fn parse_signature_counters(value: Option<&JsonValue>) -> Option<TokenCountersSignature> {
    let value = value?.as_object()?;
    Some(TokenCountersSignature {
        input: value.get("input_tokens").and_then(JsonValue::as_u64),
        cached_input: value
            .get("cached_input_tokens")
            .or_else(|| value.get("cache_read_input_tokens"))
            .and_then(JsonValue::as_u64),
        output: value.get("output_tokens").and_then(JsonValue::as_u64),
        reasoning_output: value
            .get("reasoning_output_tokens")
            .and_then(JsonValue::as_u64),
        total: value.get("total_tokens").and_then(JsonValue::as_u64),
    })
}

fn parse_token_signature(info: &JsonValue) -> Option<TokenUsageSignature> {
    let total = parse_signature_counters(info.get("total_token_usage"));
    let last = parse_signature_counters(info.get("last_token_usage"));
    (total.is_some() || last.is_some()).then_some(TokenUsageSignature { total, last })
}

fn token_snapshot_source(payload: &JsonValue) -> Option<String> {
    payload
        .get("rate_limits")
        .and_then(|rate_limits| rate_limits.get("limit_id"))
        .and_then(JsonValue::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn parse_timestamp(value: Option<&JsonValue>) -> Option<DateTime<Utc>> {
    value
        .and_then(JsonValue::as_str)
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
}

fn non_empty_string(value: Option<&JsonValue>) -> Option<String> {
    value
        .and_then(JsonValue::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn metadata_modified_nanos(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos() as i64)
        .unwrap_or(0)
}

fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO session_usage_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value WHERE value IS NOT excluded.value",
        params![key, value],
    )
    .map_err(|error| format!("写入会话用量元数据失败: {error}"))?;
    Ok(())
}

fn get_meta_i64(conn: &Connection, key: &str) -> Option<i64> {
    conn.query_row(
        "SELECT value FROM session_usage_meta WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|value| value.parse().ok())
}

struct ReportAggregates {
    totals: CodexSessionUsageTotals,
    by_model: Vec<CodexSessionUsageBreakdownRow>,
    by_instance: Vec<CodexSessionUsageBreakdownRow>,
    by_project: Vec<CodexSessionUsageBreakdownRow>,
    by_day: Vec<CodexSessionUsageBreakdownRow>,
    by_hour: Vec<CodexSessionUsageBreakdownRow>,
}

#[derive(Clone, Default)]
struct BreakdownAccumulator {
    label: String,
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
    request_count: u64,
    by_model: HashMap<String, (u64, u64, u64)>,
}

impl BreakdownAccumulator {
    fn add(
        &mut self,
        label: &str,
        model: Option<&str>,
        input: u64,
        cached: u64,
        output: u64,
        requests: u64,
    ) {
        if label > self.label.as_str() {
            self.label.clear();
            self.label.push_str(label);
        }
        self.input_tokens = self.input_tokens.saturating_add(input);
        self.cached_input_tokens = self.cached_input_tokens.saturating_add(cached);
        self.output_tokens = self.output_tokens.saturating_add(output);
        self.request_count = self.request_count.saturating_add(requests);
        if let Some(model) = model {
            let entry = self.by_model.entry(model.to_owned()).or_default();
            entry.0 = entry.0.saturating_add(input);
            entry.1 = entry.1.saturating_add(cached);
            entry.2 = entry.2.saturating_add(output);
        }
    }

    fn into_row(
        self,
        key: String,
        label: String,
        pricing: Option<&SessionPricing>,
    ) -> CodexSessionUsageBreakdownRow {
        let estimated_cost_usd = if let Some(pricing) = pricing {
            self.by_model.into_iter().try_fold(0.0_f64, |cost, (model, (input, cached, output))| {
                pricing.estimate(
                    &model, input, cached, output,
                )
                .map(|model_cost| cost + model_cost)
            })
        } else {
            None
        };
        CodexSessionUsageBreakdownRow {
            estimated_cost_usd,
            key,
            label,
            input_tokens: self.input_tokens,
            cached_input_tokens: self.cached_input_tokens,
            output_tokens: self.output_tokens,
            total_tokens: self.input_tokens.saturating_add(self.output_tokens),
            request_count: self.request_count,
        }
    }
}

// Only retain the most recent grouped result, never a copy of historical
// minute buckets. Pricing, instance names and sync status are read on demand.
struct UsageReportSnapshot {
    db_path: PathBuf,
    revision: u64,
    timezone: ReportTimezone,
    query: CodexSessionUsageQuery,
    projects_complete: bool,
    data: UsageGroups,
    files_tracked: u64,
    event_count: u64,
    choices: Option<(
        Vec<CodexSessionUsageInstanceOption>,
        Vec<CodexSessionUsageInstanceOption>,
    )>,
}

struct UsageGroups {
    totals: CodexSessionUsageTotals,
    models: HashMap<String, BreakdownAccumulator>,
    instances: HashMap<String, BreakdownAccumulator>,
    projects: HashMap<String, BreakdownAccumulator>,
    days: HashMap<String, BreakdownAccumulator>,
    hours: HashMap<i64, BreakdownAccumulator>,
}

impl UsageGroups {
    fn summarize(&self, projects: bool, names: &HashMap<String, String>, pricing: &SessionPricing) -> ReportAggregates {
        finalize_report_aggregates(
            self.totals.clone(),
            self.models.clone(),
            self.instances.clone(),
            self.projects.clone(),
            self.days.clone(),
            self.hours.clone(),
            projects,
            names,
            pricing,
        )
    }
}

impl UsageReportSnapshot {
    fn cacheable(&self) -> bool {
        // Bound retained memory by dimensions as well as their text sizes.
        const MAX_GROUPS: usize = 8192;
        const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
        let mut count = 0;
        let mut bytes = 0;
        for (key, group) in self
            .data
            .models
            .iter()
            .chain(&self.data.instances)
            .chain(&self.data.projects)
            .chain(&self.data.days)
            .map(|(key, group)| (key.len(), group))
            .chain(self.data.hours.values().map(|group| (0, group)))
        {
            count += 1 + group.by_model.len();
            bytes += key + group.label.len();
            bytes += group.by_model.keys().map(String::len).sum::<usize>();
            if count > MAX_GROUPS || bytes > MAX_TEXT_BYTES {
                return false;
            }
        }
        if let Some((models, projects)) = &self.choices {
            count += models.len() + projects.len();
            bytes += models
                .iter()
                .chain(projects)
                .map(|option| option.id.len() + option.name.len())
                .sum::<usize>();
        }
        count <= MAX_GROUPS && bytes <= MAX_TEXT_BYTES
    }
}

type ReportTimezone = (Option<String>, i32, Option<std::ffi::OsString>);

fn report_timezone() -> ReportTimezone {
    (
        iana_time_zone::get_timezone().ok(),
        Local::now().offset().local_minus_utc(),
        std::env::var_os("TZ"),
    )
}

fn usage_event_count(conn: &Connection) -> Result<u64, String> {
    // COUNT(*) is SQLite's fast B-tree count. Only files currently being
    // rewritten need a correction, using their file_path indexes.
    let count=conn.query_row(
        "SELECT (SELECT COUNT(*) FROM session_usage_events)
            +COALESCE(SUM((SELECT COUNT(*) FROM session_rewrite_events b WHERE b.file_path=r.file_path)
                         -(SELECT COUNT(*) FROM session_usage_events e WHERE e.file_path=r.file_path)),0)
         FROM session_rewrite_state r WHERE r.phase>=1",[],|row|row.get::<_,u64>(0)
    ).map_err(|error|error.to_string())?;
    Ok(count)
}

fn finalize_report_aggregates(
    mut totals: CodexSessionUsageTotals,
    models: HashMap<String, BreakdownAccumulator>,
    instances: HashMap<String, BreakdownAccumulator>,
    projects: HashMap<String, BreakdownAccumulator>,
    days: HashMap<String, BreakdownAccumulator>,
    hours: HashMap<i64, BreakdownAccumulator>,
    include_projects: bool,
    instance_names: &HashMap<String, String>,
    pricing: &SessionPricing,
) -> ReportAggregates {
    let mut by_model: Vec<CodexSessionUsageBreakdownRow> = models
        .into_iter()
        .map(|(key, acc)| {
            let label = key.clone();
            let mut row = acc.into_row(key, label, None);
            row.estimated_cost_usd = pricing.estimate(&row.key, row.input_tokens, row.cached_input_tokens, row.output_tokens);
            row
        })
        .collect();
    by_model.sort_by(|left, right| {
        right
            .total_tokens
            .cmp(&left.total_tokens)
            .then_with(|| left.key.cmp(&right.key))
    });

    let mut by_instance: Vec<CodexSessionUsageBreakdownRow> = instances
        .into_iter()
        .map(|(key, acc)| {
            let label = instance_names
                .get(&key)
                .cloned()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| acc.label.clone());
            acc.into_row(key, label, include_projects.then_some(pricing))
        })
        .collect();
    by_instance.sort_by(|left, right| {
        right
            .total_tokens
            .cmp(&left.total_tokens)
            .then_with(|| left.key.cmp(&right.key))
    });

    let by_project: Vec<CodexSessionUsageBreakdownRow> = if include_projects {
        let mut rows: Vec<_> = projects
            .into_iter()
            .map(|(key, acc)| {
                let label = acc.label.clone();
                acc.into_row(key, label, Some(pricing))
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .total_tokens
                .cmp(&left.total_tokens)
                .then_with(|| left.key.cmp(&right.key))
        });
        rows
    } else {
        Vec::new()
    };

    let mut by_day: Vec<CodexSessionUsageBreakdownRow> = days
        .into_iter()
        .map(|(key, acc)| {
            let label = key.clone();
            acc.into_row(key, label, Some(pricing))
        })
        .collect();
    by_day.sort_by(|left, right| right.key.cmp(&left.key));

    let mut by_hour: Vec<CodexSessionUsageBreakdownRow> = hours
        .into_iter()
        .map(|(bucket, acc)| {
            let key = bucket.to_string();
            let label = key.clone();
            acc.into_row(key, label, Some(pricing))
        })
        .collect();
    by_hour.sort_by(|left, right| {
        left.key
            .parse::<i64>()
            .unwrap_or(0)
            .cmp(&right.key.parse::<i64>().unwrap_or(0))
    });

    totals.estimated_cost_usd = by_model.iter().filter_map(|row| row.estimated_cost_usd).sum();

    ReportAggregates {
        totals,
        by_model,
        by_instance,
        by_project,
        by_day,
        by_hour,
    }
}

fn query_report_aggregates(
    conn: &Connection,
    where_sql: &str,
    params: &[rusqlite::types::Value],
    include_projects: bool,
    include_hour: bool,
) -> Result<UsageGroups, String> {
    let (project_select, project_group) = if include_projects {
        (
            "COALESCE(project_key,''), COALESCE(MAX(project_path),'')",
            ", COALESCE(project_key,'')",
        )
    } else {
        ("'', ''", "")
    };
    let (hour_select, hour_group) = if include_hour {
        (
            "CASE WHEN timestamp<=0 THEN 0 ELSE (timestamp / 3600) * 3600 END",
            ", hour_bucket",
        )
    } else {
        ("0", "")
    };
    let sql = format!(
        "SELECT
            CASE WHEN timestamp<=0 THEN '' ELSE COALESCE(date(timestamp,'unixepoch','localtime'),'') END AS day,
            {hour_select} AS hour_bucket,
            instance_id,
            COALESCE(MAX(instance_name), ''),
            model,
            {project_select},
            COALESCE(SUM(input_tokens), 0),
            COALESCE(SUM(cached_input_tokens), 0),
            COALESCE(SUM(output_tokens), 0),
            COALESCE(SUM(request_count), 0)
         FROM session_usage_report {where_sql}
         GROUP BY day{hour_group}, instance_id, model{project_group}"
    );
    let mut statement = conn
        .prepare(&sql)
        .map_err(|error| format!("汇总会话用量失败: {error}"))?;
    let mut rows = statement
        .query(rusqlite::params_from_iter(params.iter()))
        .map_err(|error| format!("查询会话用量分组失败: {error}"))?;

    let mut totals = CodexSessionUsageTotals::default();
    let mut models: HashMap<String, BreakdownAccumulator> = HashMap::new();
    let mut instances: HashMap<String, BreakdownAccumulator> = HashMap::new();
    let mut projects: HashMap<String, BreakdownAccumulator> = HashMap::new();
    let mut days: HashMap<String, BreakdownAccumulator> = HashMap::new();
    let mut hours: HashMap<i64, BreakdownAccumulator> = HashMap::new();

    while let Some(row) = rows
        .next()
        .map_err(|error| format!("遍历会话用量分组失败: {error}"))?
    {
        let (day, hour_bucket, instance_id, instance_name, model, project_key, project_path, input, cached, output, requests) =
            (|| -> rusqlite::Result<_> {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?.max(0) as u64,
                    row.get::<_, i64>(8)?.max(0) as u64,
                    row.get::<_, i64>(9)?.max(0) as u64,
                    row.get::<_, i64>(10)?.max(0) as u64,
                ))
            })()
            .map_err(|error| format!("解析会话用量分组失败: {error}"))?;

        totals.input_tokens = totals.input_tokens.saturating_add(input);
        totals.cached_input_tokens = totals.cached_input_tokens.saturating_add(cached);
        totals.output_tokens = totals.output_tokens.saturating_add(output);
        totals.total_tokens = totals
            .total_tokens
            .saturating_add(input.saturating_add(output));
        totals.request_count = totals.request_count.saturating_add(requests);

        models
            .entry(model.clone())
            .or_default()
            .add(&model, None, input, cached, output, requests);
        instances.entry(instance_id).or_default().add(
            &instance_name,
            include_projects.then_some(model.as_str()),
            input,
            cached,
            output,
            requests,
        );
        if include_projects {
            projects.entry(project_key).or_default().add(
                &project_path,
                Some(model.as_str()),
                input,
                cached,
                output,
                requests,
            );
        }
        days.entry(day)
            .or_default()
            .add("", Some(model.as_str()), input, cached, output, requests);
        if include_hour && hour_bucket > 0 {
            hours
                .entry(hour_bucket)
                .or_default()
                .add("", Some(model.as_str()), input, cached, output, requests);
        }
    }

    Ok(UsageGroups {
        totals,
        models,
        instances,
        projects,
        days,
        hours,
    })
}

#[cfg(test)]
#[path = "codex_session_usage_report_tests.rs"]
mod session_report_tests;

#[cfg(test)]
#[test]
fn session_custom_pricing_reprices_cached_tokens_and_preserves_unknown_costs() {
    let mut group = BreakdownAccumulator::default();
    group.add("day", Some("test-provider-model"), 1_000_000, 500_000, 250_000, 1);
    let price = |rate: f64| {
        let pricing: SessionPricing = serde_json::from_value(serde_json::json!({
            "modelPricings": [{"modelId":"TEST-provider-model", "inputUsdPerMillion":rate,
                "cachedInputUsdPerMillion":1.0, "outputUsdPerMillion":4.0}]
        })).unwrap();
        group.clone().into_row("day".into(), "day".into(), Some(&pricing)).estimated_cost_usd
    };
    assert_eq!(price(2.0), Some(2.5));
    assert_eq!(price(4.0), Some(3.5));
    assert_eq!(SessionPricing::default().estimate("test-provider-model", 1, 0, 0), None);
}
