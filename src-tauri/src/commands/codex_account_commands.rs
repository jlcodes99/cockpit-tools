// Codex 账号命令实现。
//
// 本片段由 `commands/codex.rs` 通过 `include!` 纳入 `commands::codex` 模块，负责账号读取、
// 切换、OAuth、导入导出、配额和唤醒命令。对外调用仍使用 `commands::codex::<command>`，
// 不会因为物理拆分改变 Tauri command 名称或 Rust 调用路径。

const POST_REFRESH_RUNNING: u8 = 1;
const POST_REFRESH_PENDING: u8 = 2;
static CODEX_POST_REFRESH_STATE: AtomicU8 = AtomicU8::new(0);
static CODEX_AUTO_SWITCH_RECHECK_SCHEDULED: AtomicBool = AtomicBool::new(false);
const CODEX_AUTO_SWITCH_RECHECK_INTERVAL: Duration = Duration::from_secs(10);
const CODEX_AUTO_SWITCH_WAITING_FOR_IDLE: &str = "CODEX_AUTO_SWITCH_WAITING_FOR_IDLE";
const CODEX_AUTO_SWITCH_PROFILE_BUSY: &str = "CODEX_AUTO_SWITCH_PROFILE_BUSY";
const CODEX_AUTO_SWITCH_SELECTION_CHANGED: &str = "CODEX_AUTO_SWITCH_SELECTION_CHANGED";

struct CodexPostRefreshRun<'a> {
    state: &'a AtomicU8,
    owns_worker: bool,
}

impl<'a> CodexPostRefreshRun<'a> {
    fn request(state: &'a AtomicU8) -> Option<Self> {
        let previous = state.fetch_or(
            POST_REFRESH_RUNNING | POST_REFRESH_PENDING,
            Ordering::AcqRel,
        );
        (previous & POST_REFRESH_RUNNING == 0).then(|| Self {
            state,
            owns_worker: true,
        })
    }

    async fn drain<F, Fut>(mut self, mut check: F)
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        loop {
            // Requests before this point are covered by the snapshot about to be read.
            self.state.fetch_and(!POST_REFRESH_PENDING, Ordering::AcqRel);
            check().await;
            // Release ownership only if no refresh completed during the check.
            if self.state.compare_exchange(
                POST_REFRESH_RUNNING,
                0,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
                .is_ok()
            {
                self.owns_worker = false;
                return;
            }
        }
    }
}

impl Drop for CodexPostRefreshRun<'_> {
    fn drop(&mut self) {
        if self.owns_worker {
            self.state.store(0, Ordering::Release);
        }
    }
}

const CODEX_BATCH_DELETE_JOBS_DIR: &str = "codex_batch_delete_jobs";
const ANTIGRAVITY_BATCH_DELETE_JOBS_DIR: &str = "antigravity_batch_delete_jobs";
const ANTIGRAVITY_BATCH_DELETE_PREFIX: &str = "antigravity-delete-";
const CODEX_MAIL_PREVIEW_MAX_BYTES: usize = 512 * 1024;
static CODEX_BATCH_DELETE_JOBS: LazyLock<Mutex<HashMap<String, CodexBatchDeleteJob>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static BATCH_DELETE_SNAPSHOT_LOCK: Mutex<()> = Mutex::new(());
static CODEX_SWITCH_CANCEL_REQUESTS: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static CODEX_AUTO_SWITCH_LAST_DEFER_KEY: LazyLock<Mutex<Option<String>>> =
    LazyLock::new(|| Mutex::new(None));

fn mark_codex_auto_switch_defer_key(target_id: &str, reason: &str) -> bool {
    let key = format!("{target_id}:{reason}");
    let mut last = CODEX_AUTO_SWITCH_LAST_DEFER_KEY
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if last.as_deref() == Some(key.as_str()) {
        return false;
    }
    *last = Some(key);
    true
}

fn log_codex_auto_switch_deferred(target_id: &str, reason: &str) {
    if !mark_codex_auto_switch_defer_key(target_id, reason) {
        return;
    }
    logger::log_info(&format!(
        "[AutoSwitch][Codex] 自动切号暂缓: target_id={}, reason={}，{}秒后复检",
        target_id,
        reason,
        CODEX_AUTO_SWITCH_RECHECK_INTERVAL.as_secs()
    ));
}

fn clear_codex_auto_switch_defer_log() {
    let mut last = CODEX_AUTO_SWITCH_LAST_DEFER_KEY
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    *last = None;
}

fn request_codex_switch_cancel(account_id: &str) {
    CODEX_SWITCH_CANCEL_REQUESTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(account_id.to_string());
}

fn clear_codex_switch_cancel(account_id: &str) {
    CODEX_SWITCH_CANCEL_REQUESTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(account_id);
}

fn ensure_codex_switch_not_cancelled(account_id: &str) -> Result<(), String> {
    if CODEX_SWITCH_CANCEL_REQUESTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .contains(account_id)
    {
        Err("CODEX_START_CANCELLED".to_string())
    } else {
        Ok(())
    }
}

struct CodexSwitchProgressGuard {
    app: AppHandle,
    account_id: String,
    retry_launch_after_switch: Option<bool>,
    completed: bool,
}

impl Drop for CodexSwitchProgressGuard {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let mut payload = serde_json::json!({
            "accountId": self.account_id,
            "type": "error",
        });
        if let Some(retry_launch) = self.retry_launch_after_switch {
            payload["retryLaunchAfterSwitch"] = serde_json::Value::Bool(retry_launch);
        }
        let _ = self.app.emit("codex:switch-progress", payload);
    }
}

fn emit_codex_switch_step(
    app: &AppHandle,
    account_id: &str,
    step: &str,
    status: &str,
    progress: u8,
    details: serde_json::Value,
) {
    let _ = app.emit(
        "codex:switch-progress",
        serde_json::json!({
            "accountId": account_id,
            "step": step,
            "stepStatus": status,
            "progress": progress,
            "details": details,
        }),
    );
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexBatchDeleteJobStatus {
    job_id: String,
    status: String,
    total: usize,
    completed: usize,
    failed: usize,
    errors: Vec<CodexBatchDeleteError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexBatchDeleteError {
    account_id: String,
    error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexBatchDeleteJob {
    status: String,
    total: usize,
    completed: usize,
    failed: usize,
    errors: Vec<CodexBatchDeleteError>,
    account_ids: Vec<String>,
    next_index: usize,
    #[serde(default)]
    api_service_cleaned: bool,
    created_at: i64,
    updated_at: i64,
    #[serde(skip)]
    worker_running: bool,
}

fn now_unix_seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

fn get_batch_delete_jobs_dir(job_id: &str) -> PathBuf {
    let data_dir = account::get_data_dir()
        .or_else(|_| account::resolve_data_dir())
        .unwrap_or_else(|_| crate::modules::data_paths::fallback_data_dir());
    data_dir.join(if job_id.starts_with(ANTIGRAVITY_BATCH_DELETE_PREFIX) {
        ANTIGRAVITY_BATCH_DELETE_JOBS_DIR
    } else {
        CODEX_BATCH_DELETE_JOBS_DIR
    })
}

fn sanitize_codex_batch_delete_job_id(job_id: &str) -> Result<String, String> {
    let trimmed = job_id.trim();
    if trimmed.is_empty() {
        return Err("批量删除任务 ID 为空".to_string());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("批量删除任务 ID 不合法".to_string());
    }
    Ok(trimmed.to_string())
}

fn codex_batch_delete_job_snapshot_path(job_id: &str) -> Result<PathBuf, String> {
    let safe_id = sanitize_codex_batch_delete_job_id(job_id)?;
    Ok(get_batch_delete_jobs_dir(&safe_id).join(format!("{}.json", safe_id)))
}

fn ensure_codex_batch_delete_jobs_dir(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        return Ok(());
    }
    if path.exists() {
        return Err(format!(
            "创建 Codex 批量删除任务目录失败: path={} 不是目录",
            path.display()
        ));
    }
    fs::create_dir(path).map_err(|error| {
        format!(
            "创建 Codex 批量删除任务目录失败: path={}, error={}",
            path.display(),
            error
        )
    })
}

fn save_codex_batch_delete_job_snapshot(
    job_id: &str,
    job: &CodexBatchDeleteJob,
) -> Result<(), String> {
    let path = codex_batch_delete_job_snapshot_path(job_id)?;
    if let Some(parent) = path.parent() {
        ensure_codex_batch_delete_jobs_dir(parent)?;
    }
    let content = serde_json::to_string_pretty(job)
        .map_err(|error| format!("序列化 Codex 批量删除任务失败: {}", error))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, content).map_err(|error| {
        format!(
            "写入 Codex 批量删除任务快照失败: path={}, error={}",
            tmp_path.display(),
            error
        )
    })?;
    fs::rename(&tmp_path, &path).map_err(|error| {
        let _ = fs::remove_file(&tmp_path);
        format!(
            "更新 Codex 批量删除任务快照失败: path={}, error={}",
            path.display(),
            error
        )
    })
}

fn save_codex_batch_delete_job_snapshot_best_effort(job_id: &str, job: &CodexBatchDeleteJob) {
    if let Err(error) = save_codex_batch_delete_job_snapshot(job_id, job) {
        logger::log_warn(&format!(
            "[Codex Batch Delete] 保存任务快照失败: job_id={}, error={}",
            job_id, error
        ));
    }
}

fn load_codex_batch_delete_job_snapshot(
    job_id: &str,
) -> Result<Option<CodexBatchDeleteJob>, String> {
    let path = codex_batch_delete_job_snapshot_path(job_id)?;
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(&path).map_err(|error| {
        format!(
            "读取 Codex 批量删除任务快照失败: path={}, error={}",
            path.display(),
            error
        )
    })?;
    let mut job: CodexBatchDeleteJob = serde_json::from_str(&content).map_err(|error| {
        format!(
            "解析 Codex 批量删除任务快照失败: path={}, error={}",
            path.display(),
            error
        )
    })?;
    if job.status == "running" {
        job.status = "paused".to_string();
    }
    Ok(Some(job))
}

fn remove_codex_batch_delete_job_snapshot(job_id: &str) {
    if let Ok(path) = codex_batch_delete_job_snapshot_path(job_id) {
        let _ = fs::remove_file(path);
    }
}

fn ensure_codex_batch_delete_job_loaded(job_id: &str) -> Result<(), String> {
    {
        let jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.contains_key(job_id) {
            return Ok(());
        }
    }
    let _snapshot_lock = BATCH_DELETE_SNAPSHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner()).contains_key(job_id) {
        return Ok(());
    }
    let Some(job) = load_codex_batch_delete_job_snapshot(job_id)? else {
        return Err("批量删除任务不存在".to_string());
    };
    let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
    jobs.entry(job_id.to_string()).or_insert(job);
    Ok(())
}

fn codex_batch_delete_status(job_id: &str, job: &CodexBatchDeleteJob) -> CodexBatchDeleteJobStatus {
    CodexBatchDeleteJobStatus {
        job_id: job_id.to_string(),
        status: job.status.clone(),
        total: job.total,
        completed: job.completed,
        failed: job.failed,
        errors: job.errors.clone(),
    }
}

fn get_codex_batch_delete_job_status(job_id: &str) -> Result<CodexBatchDeleteJobStatus, String> {
    ensure_codex_batch_delete_job_loaded(job_id)?;
    let jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let job = jobs
        .get(job_id)
        .ok_or_else(|| "批量删除任务不存在".to_string())?;
    Ok(codex_batch_delete_status(job_id, job))
}

async fn run_account_pool_cleanup_best_effort<F>(
    scope: &str,
    account_count: usize,
    timeout: Duration,
    cleanup: F,
) where
    F: std::future::Future<Output = Result<(), String>>,
{
    if account_count == 0 {
        return;
    }
    match tokio::time::timeout(timeout, cleanup).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            logger::log_warn(&format!(
                "[Codex Delete] 删除前移除 API 服务账号池引用失败，继续删除本地账号: scope={}, account_count={}, error={}",
                scope,
                account_count,
                error
            ));
        }
        Err(_) => {
            logger::log_warn(&format!(
                "[Codex Delete] 删除前移除 API 服务账号池引用超时，继续删除本地账号: scope={}, account_count={}",
                scope,
                account_count
            ));
        }
    }
}

async fn cleanup_accounts_from_api_service_best_effort(scope: &str, account_ids: &[String]) {
    run_account_pool_cleanup_best_effort(
        scope,
        account_ids.len(),
        Duration::from_secs(5),
        codex_local_access::remove_deleted_accounts_from_local_access_pool(account_ids),
    )
    .await;
}

fn spawn_accounts_cleanup_from_api_service(scope: String, account_ids: Vec<String>) {
    if account_ids.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        cleanup_accounts_from_api_service_best_effort(&scope, &account_ids).await;
    });
}

async fn run_codex_batch_delete_job(job_id: String) {
    let antigravity = job_id.starts_with(ANTIGRAVITY_BATCH_DELETE_PREFIX);
    loop {
        let (next_account_id, cleanup_ids, notify) = {
            let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = jobs.get_mut(&job_id) else {
                return;
            };
            let notify = antigravity && job.completed > job.failed;
            if job.status == "paused" {
                job.updated_at = now_unix_seconds();
                job.worker_running = false;
                (None, None, notify)
            } else if job.next_index >= job.account_ids.len() {
                job.status = if job.failed > 0 {
                    "failed".to_string()
                } else {
                    "completed".to_string()
                };
                job.updated_at = now_unix_seconds();
                job.worker_running = false;
                let cleanup_ids = if antigravity || job.api_service_cleaned {
                    None
                } else {
                    job.api_service_cleaned = true;
                    let failed_ids = job
                        .errors
                        .iter()
                        .map(|error| error.account_id.as_str())
                        .collect::<HashSet<_>>();
                    Some(
                        job.account_ids
                            .iter()
                            .filter(|account_id| !failed_ids.contains(account_id.as_str()))
                            .cloned()
                            .collect(),
                    )
                };
                (None, cleanup_ids, notify)
            } else {
                (Some(job.account_ids[job.next_index].clone()), None, false)
            }
        };

        let Some(next_account_id) = next_account_id else {
            persist_batch_delete_progress(&job_id).await;
            if notify {
                crate::modules::websocket::broadcast_data_changed("accounts_deleted");
            }
            if let Some(account_ids) = cleanup_ids {
                spawn_accounts_cleanup_from_api_service(format!("batch_job:{job_id}"), account_ids);
            }
            return;
        };
        let remove_account_id = next_account_id.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            if antigravity {
                account::delete_accounts(&[remove_account_id])
            } else {
                codex_account::remove_account(&remove_account_id)
            }
        })
        .await
        .map_err(|error| format!("批量删除后台任务失败: {}", error))
        .and_then(|result| result);

        if result.is_ok() && !antigravity {
            let account_id = next_account_id.clone();
            if let Err(error) =
                codex_wakeup::remove_deleted_accounts_from_tasks(std::slice::from_ref(&account_id))
                    .await
            {
                logger::log_warn(&format!(
                    "[Codex Batch Delete] 清理唤醒任务账号引用失败: job_id={}, account_id={}, error={}",
                    job_id, account_id, error
                ));
            }
        }

        {
            let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = jobs.get_mut(&job_id) else {
                return;
            };
            job.completed += 1;
            job.next_index += 1;
            if let Err(error) = result {
                job.failed += 1;
                job.errors.push(CodexBatchDeleteError {
                    account_id: next_account_id,
                    error,
                });
            }
            job.updated_at = now_unix_seconds();
        }
        persist_batch_delete_progress(&job_id).await;
        tokio::task::yield_now().await;
    }
}

fn persist_current_batch_delete_job(job_id: &str) {
    // Serialize snapshot writes with removal and read the latest state after
    // acquiring the disk lock, so a queued writer cannot undo pause or clear.
    let _snapshot_lock = BATCH_DELETE_SNAPSHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let snapshot = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner()).get(job_id).cloned();
    if let Some(snapshot) = snapshot {
        save_codex_batch_delete_job_snapshot_best_effort(job_id, &snapshot);
    }
}

async fn persist_batch_delete_progress(job_id: &str) {
    let job_id = job_id.to_owned();
    let _ = tauri::async_runtime::spawn_blocking(move || persist_current_batch_delete_job(&job_id)).await;
}

pub(super) fn start_account_batch_delete_job(
    account_ids: Vec<String>,
    antigravity: bool,
) -> Result<CodexBatchDeleteJobStatus, String> {
    let mut seen = HashSet::new();
    let normalized_ids: Vec<String> = account_ids
        .into_iter()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty() && (!antigravity || seen.insert(id.clone())))
        .collect();
    if normalized_ids.is_empty() {
        return Ok(CodexBatchDeleteJobStatus {
            job_id: String::new(),
            status: "completed".to_string(),
            total: 0,
            completed: 0,
            failed: 0,
            errors: Vec::new(),
        });
    }

    let platform = if antigravity { "antigravity" } else { "codex" };
    let job_id = format!("{platform}-delete-{}", uuid::Uuid::new_v4());
    let now = now_unix_seconds();
    let job = CodexBatchDeleteJob {
        status: "running".to_string(),
        total: normalized_ids.len(),
        completed: 0,
        failed: 0,
        errors: Vec::new(),
        account_ids: normalized_ids,
        next_index: 0,
        api_service_cleaned: false,
        created_at: now,
        updated_at: now,
        worker_running: true,
    };
    // 任务快照用于崩溃恢复，但不能阻断实际删除。某些 Windows 数据目录位于
    // junction/reparse point 下时，创建新目录可能返回 ERROR_UNTRUSTED_MOUNT_POINT。
    {
        let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        jobs.insert(job_id.clone(), job);
    }
    persist_current_batch_delete_job(&job_id);
    let task_job_id = job_id.clone();
    tauri::async_runtime::spawn(async move {
        run_codex_batch_delete_job(task_job_id).await;
    });

    get_codex_batch_delete_job_status(&job_id)
}

fn resume_codex_batch_delete_job(job_id: &str) -> Result<CodexBatchDeleteJobStatus, String> {
    ensure_codex_batch_delete_job_loaded(job_id)?;
    let should_spawn = {
        let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs
            .get_mut(job_id)
            .ok_or_else(|| "批量删除任务不存在".to_string())?;
        if matches!(job.status.as_str(), "completed" | "failed" | "running") {
            return Ok(codex_batch_delete_status(job_id, job));
        }
        job.status = "running".to_string();
        job.updated_at = now_unix_seconds();
        let should_spawn = !job.worker_running;
        job.worker_running = true;
        should_spawn
    };
    persist_current_batch_delete_job(job_id);
    if should_spawn {
        let task_job_id = job_id.to_string();
        tauri::async_runtime::spawn(async move {
            run_codex_batch_delete_job(task_job_id).await;
        });
    }
    get_codex_batch_delete_job_status(job_id)
}

fn pause_codex_batch_delete_job(job_id: &str) -> Result<CodexBatchDeleteJobStatus, String> {
    ensure_codex_batch_delete_job_loaded(job_id)?;
    let snapshot = {
        let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs
            .get_mut(job_id)
            .ok_or_else(|| "批量删除任务不存在".to_string())?;
        if job.status == "running" {
            job.status = "paused".to_string();
            job.updated_at = now_unix_seconds();
        }
        job.clone()
    };
    persist_current_batch_delete_job(job_id);
    Ok(codex_batch_delete_status(job_id, &snapshot))
}

fn retry_failed_codex_batch_delete_job(job_id: &str) -> Result<CodexBatchDeleteJobStatus, String> {
    ensure_codex_batch_delete_job_loaded(job_id)?;
    let should_spawn = {
        let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs
            .get_mut(job_id)
            .ok_or_else(|| "批量删除任务不存在".to_string())?;
        if job.worker_running || job.status == "running" || job.errors.is_empty() {
            return Ok(codex_batch_delete_status(job_id, job));
        }
        let mut retry_ids = Vec::new();
        for error in &job.errors {
            if !retry_ids.contains(&error.account_id) {
                retry_ids.push(error.account_id.clone());
            }
        }
        job.account_ids = retry_ids;
        job.total = job.account_ids.len();
        job.completed = 0;
        job.failed = 0;
        job.errors = Vec::new();
        job.next_index = 0;
        job.api_service_cleaned = false;
        job.status = "running".to_string();
        job.worker_running = true;
        job.updated_at = now_unix_seconds();
        !job.account_ids.is_empty()
    };
    persist_current_batch_delete_job(job_id);
    if should_spawn {
        let task_job_id = job_id.to_string();
        tauri::async_runtime::spawn(async move {
            run_codex_batch_delete_job(task_job_id).await;
        });
    }
    get_codex_batch_delete_job_status(job_id)
}

fn clear_codex_batch_delete_job(job_id: &str) {
    let _snapshot_lock = BATCH_DELETE_SNAPSHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut jobs = CODEX_BATCH_DELETE_JOBS.lock().unwrap_or_else(|e| e.into_inner());
        jobs.remove(job_id);
    }
    remove_codex_batch_delete_job_snapshot(job_id);
}

#[derive(Clone)]
struct CodexLaunchCredentialSnapshot {
    kind: String,
    source: String,
}

fn codex_launch_credential_kind_for_account(account: &CodexAccount) -> &'static str {
    if account.is_api_key_auth() {
        "api"
    } else {
        "account"
    }
}

fn codex_launch_credential_snapshot_for_account(
    account: &CodexAccount,
    source_prefix: &str,
) -> CodexLaunchCredentialSnapshot {
    CodexLaunchCredentialSnapshot {
        kind: codex_launch_credential_kind_for_account(account).to_string(),
        source: format!("{}{}", source_prefix, account.id),
    }
}

fn codex_launch_credential_snapshot_for_account_id(
    account_id: &str,
    source_prefix: &str,
) -> Option<CodexLaunchCredentialSnapshot> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return None;
    }

    if crate::modules::codex_instance::is_api_service_bind_account_id(account_id)
        || crate::modules::codex_instance::parse_provider_gateway_bind_account_id(account_id)
            .is_some()
        || codex_local_access::is_local_access_runtime_account_id(account_id)
    {
        return Some(CodexLaunchCredentialSnapshot {
            kind: "api".to_string(),
            source: format!("{}{}", source_prefix, account_id),
        });
    }

    codex_account::load_account(account_id)
        .map(|account| codex_launch_credential_snapshot_for_account(&account, source_prefix))
}

fn read_codex_launch_credential_snapshot_for_dir(
    base_dir: &Path,
    bind_account_id: Option<&str>,
    include_current_index: bool,
) -> Option<CodexLaunchCredentialSnapshot> {
    if let Some(account_id) = codex_account::read_managed_projection_account_id_from_dir(base_dir) {
        if let Some(snapshot) =
            codex_launch_credential_snapshot_for_account_id(&account_id, "profile:")
        {
            return Some(snapshot);
        }
    }

    // The official client may keep the current OAuth snapshot in Keychain or its
    // profile auth store even when the managed projection marker is missing.
    // Prefer that runtime evidence before falling back to the instance binding.
    if let Some(account_id) = codex_account::oauth_account_id_for_runtime_dir(base_dir) {
        if let Some(snapshot) =
            codex_launch_credential_snapshot_for_account_id(&account_id, "runtime-oauth:")
        {
            return Some(snapshot);
        }
    }

    if let Some(bind_account_id) = bind_account_id {
        if let Some(snapshot) =
            codex_launch_credential_snapshot_for_account_id(bind_account_id, "bind:")
        {
            return Some(snapshot);
        }
    }

    include_current_index
        .then(codex_account::get_current_account)
        .flatten()
        .map(|account| codex_launch_credential_snapshot_for_account(&account, "current-index:"))
}

fn read_current_codex_launch_credential_snapshot() -> Option<CodexLaunchCredentialSnapshot> {
    let codex_home = codex_account::get_codex_home();
    let bind_account_id = crate::modules::codex_instance::load_default_settings()
        .ok()
        .and_then(|settings| settings.bind_account_id);
    read_codex_launch_credential_snapshot_for_dir(&codex_home, bind_account_id.as_deref(), true)
}

fn repair_codex_session_visibility_after_credential_kind_change(
    context: &str,
    before: Option<CodexLaunchCredentialSnapshot>,
    after: Option<CodexLaunchCredentialSnapshot>,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
) {
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    if before.kind == after.kind {
        return;
    }

    let auto_repair_mode = auto_repair_mode.unwrap_or_default();
    logger::log_info(&format!(
        "[Codex Session Visibility] {}: credential kind changed, defer quick repair to frontend notice, mode={}, from_kind={}, to_kind={}, from_source={}, to_source={}",
        context,
        auto_repair_mode.label(),
        before.kind,
        after.kind,
        before.source,
        after.source
    ));
}

fn restart_codex_specified_app_if_enabled(user_config: &config::UserConfig) {
    if !user_config.codex_restart_specified_app_on_switch {
        logger::log_info("已关闭切换 Codex 时自动重启指定应用");
        return;
    }

    let path = user_config.codex_specified_app_path.trim();
    if path.is_empty() {
        logger::log_warn("已开启切换 Codex 时自动重启指定应用，但未配置应用路径，已跳过");
        return;
    }

    match process::restart_specified_app_by_path(path, 20) {
        Ok(()) => {
            logger::log_info(&format!("已重启指定应用: {}", path));
        }
        Err(error) => {
            logger::log_warn(&format!("重启指定应用失败（path={}）：{}", path, error));
        }
    }
}

fn default_switch_uses_desktop(
    requested: Option<&crate::models::InstanceLaunchMode>,
    saved: &crate::models::InstanceLaunchMode,
) -> bool {
    *requested.unwrap_or(saved) == crate::models::InstanceLaunchMode::App
}

#[test]
fn default_switch_uses_requested_mode_before_saving_credentials() {
    use crate::models::InstanceLaunchMode::{App, Cli};
    assert!(!default_switch_uses_desktop(Some(&Cli), &App));
    assert!(default_switch_uses_desktop(Some(&App), &Cli));
    assert!(default_switch_uses_desktop(None, &App));
    assert!(!default_switch_uses_desktop(None, &Cli));
}

async fn stop_default_codex_runtime_before_auth_commit(
    selected: Option<crate::modules::codex_app_injection::DesktopStop>,
    desktop: bool,
    expected_desktop_pids: Option<Vec<u32>>,
) -> Result<(), String> {
    let codex_home = codex_account::get_codex_home();
    let instance = crate::commands::codex_instance::DEFAULT_INSTANCE_ID;
    if desktop {
        crate::modules::codex_app_injection::stop_for_profile(&codex_home);
        if expected_desktop_pids.as_deref() != Some(&[][..]) {
            tauri::async_runtime::spawn_blocking(move || {
                process::close_codex_default_matching(expected_desktop_pids.as_deref(), 20)
            })
            .await
            .map_err(|error| format!("停止 Codex 旧授权运行态后台任务失败: {}", error))??;
        }
        crate::modules::codex_app_injection::record_after_desktop_stop(instance, selected).await;
        if let Err(error) = crate::modules::codex_instance::update_default_pid(None) {
            logger::log_warn(&format!(
                "[Codex Switch][Backend] 清理默认实例 PID 失败，继续提交新授权: {}",
                error
            ));
        }
    }
    codex_local_access::stop_provider_gateways_for_profile(&codex_home).await;
    Ok(())
}

/// 列出所有 Codex 账号
#[tauri::command]
pub async fn list_codex_accounts() -> Result<Vec<CodexAccount>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut accounts = codex_account::list_accounts_checked()?;
        accounts.retain(|account| !codex_account::is_chatgpt_plan_account(account));
        Ok(accounts)
    })
    .await
    .map_err(|error| format!("读取 Codex 账号后台任务失败: {}", error))?
}

// 启动缓存只有展示字段。补读目标详情时沿用总览的可见范围和删除状态。
#[tauri::command]
pub async fn get_codex_account(account_id: String) -> Result<Option<CodexAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let filename = format!("{account_id}.json");
        if std::path::Path::new(&filename).file_name() != Some(std::ffi::OsStr::new(&filename)) {
            return Ok(None);
        }
        Ok(codex_account::load_account_checked(&account_id)?.filter(|account| {
            account.id == account_id && !codex_account::is_chatgpt_plan_account(account)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// 获取当前激活的 Codex 账号
fn unique_local_codex_account_id<'a>(
    email: &str,
    accounts: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    let mut matches = accounts
        .into_iter()
        .filter(|(_, address)| address.eq_ignore_ascii_case(email));
    let (id, _) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(id.to_owned())
}

// Display-only lookup. The UI receives an already managed account ID, never credentials.
#[tauri::command]
pub fn get_local_codex_display_account_id() -> Option<String> {
    let home = codex_account::get_codex_home();
    let auth = codex_account::read_configured_codex_auth_value(&home).ok()??;
    let tokens = auth.get("tokens")?;
    let id_token = tokens.get("id_token")?.as_str()?;
    let claims = codex_account::decode_jwt_payload(id_token).ok()?;
    let email = claims
        .email
        .or_else(|| claims.profile_data.and_then(|profile| profile.email))?;
    if email.trim().is_empty() {
        return None;
    }
    let accounts = codex_account::list_accounts();
    unique_local_codex_account_id(
        email.trim(),
        accounts
            .iter()
            .filter(|account| {
                !account.is_api_key_auth() && !codex_account::is_chatgpt_plan_account(account)
            })
            .map(|account| (account.id.as_str(), account.email.as_str())),
    )
}

#[cfg(test)]
#[test]
fn local_display_account_requires_exact_unique_identity() {
    let a = ("one", "test1@example.com");
    let b = ("two", "test2@example.com");
    assert_eq!(
        unique_local_codex_account_id("TEST2@example.com", [a, b]).as_deref(),
        Some("two")
    );
    assert_eq!(
        unique_local_codex_account_id("test@example.com", [a, b]),
        None
    );
    assert_eq!(
        unique_local_codex_account_id("test1@example.com", [a, ("alt", a.1)]),
        None
    );
}

#[tauri::command]
pub fn get_current_codex_account() -> Result<Option<CodexAccount>, String> {
    Ok(codex_account::get_current_account())
}

#[tauri::command]
pub async fn get_codex_profile_lifetime_tokens(account_id: String) -> Result<Option<u64>, String> {
    let account = tauri::async_runtime::spawn_blocking(move || {
        if codex_account::account_storage_status(&account_id)?
            != codex_account::CodexAccountStorageStatus::Present
        {
            return Ok(None);
        }
        codex_account::load_account_checked(&account_id)
    })
    .await
    .map_err(|_| "CODEX_PROFILE_USAGE_ACCOUNT_READ_FAILED".to_string())??
    .ok_or_else(|| "CODEX_PROFILE_USAGE_ACCOUNT_NOT_FOUND".to_string())?;
    codex_quota::fetch_profile_lifetime_tokens(&account).await
}

#[tauri::command]
pub fn get_codex_config_toml_path() -> Result<String, String> {
    let path = codex_account::get_codex_home().join("config.toml");
    Ok(path.to_string_lossy().to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexStoragePaths {
    provider_store_path: String,
    config_path: String,
    auth_path: String,
}

#[tauri::command]
pub async fn get_codex_storage_paths() -> Result<CodexStoragePaths, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let data_dir = account::get_data_dir()?;
        let codex_home = codex_account::get_codex_home();
        Ok(CodexStoragePaths {
            provider_store_path: data_dir
                .join("codex_model_providers.json")
                .to_string_lossy()
                .to_string(),
            config_path: codex_home.join("config.toml").to_string_lossy().to_string(),
            auth_path: codex_home.join("auth.json").to_string_lossy().to_string(),
        })
    })
    .await
    .map_err(|error| format!("读取 Codex 存储路径后台任务失败: {}", error))?
}

#[tauri::command]
pub fn open_codex_config_toml(app: AppHandle) -> Result<(), String> {
    let path = codex_account::get_codex_home().join("config.toml");
    if !path.exists() {
        return Err(format!("未找到 Codex config.toml 文件: {}", path.display()));
    }

    app.opener()
        .open_path(path.to_string_lossy().to_string(), None::<String>)
        .map_err(|e| format!("打开 Codex config.toml 失败: {}", e))
}

#[tauri::command]
pub async fn get_codex_quick_config() -> Result<CodexQuickConfig, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let profile = codex_account::get_codex_home();
        super::codex_instance_model_catalog::quick_config_with_pending(
            &profile, codex_account::read_quick_config_from_config_toml(&profile)?,
        )
    })
        .await
        .map_err(|error| format!("读取 Codex 快捷配置后台任务失败: {}", error))?
}

#[tauri::command]
pub async fn get_codex_model_instructions() -> Result<codex_account::CodexModelInstructionsSetting, String> {
    tauri::async_runtime::spawn_blocking(|| {
        codex_account::read_model_instructions_setting(&codex_account::get_codex_home())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn set_codex_model_instructions(
    path: Option<String>,
) -> Result<codex_account::CodexModelInstructionsSetting, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::save_model_instructions_setting(&codex_account::get_codex_home(), path)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_codex_subagent_defaults() -> Result<codex_account::CodexSubagentDefaults, String> {
    tauri::async_runtime::spawn_blocking(|| {
        codex_account::read_subagent_defaults(&codex_account::get_codex_home())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn set_codex_subagent_defaults(
    defaults: codex_account::CodexSubagentDefaults,
) -> Result<codex_account::CodexSubagentDefaults, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::save_subagent_defaults(&codex_account::get_codex_home(), defaults)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_codex_context_management(
    experimental_mode: bool,
) -> Result<CodexQuickConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::save_context_management_for_base_dir(
            &codex_account::get_codex_home(),
            experimental_mode,
        )
    })
    .await
    .map_err(|error| format!("保存 Codex 上下文管理开关后台任务失败: {}", error))?
}

#[tauri::command]
pub async fn save_codex_quick_config(
    model_context_window: Option<i64>,
    auto_compact_token_limit: Option<i64>,
    experimental_model_catalog_enabled: Option<bool>,
    experimental_model_catalog_models: Option<
        Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    >,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<CodexQuickConfig, String> {
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let profile = codex_account::get_codex_home();
        let saved = super::codex_instance_model_catalog::save_live_quick_config(
            &profile,
            experimental_model_catalog_enabled.is_some() || experimental_model_catalog_models.is_some(),
            || codex_account::save_quick_config_for_base_dir_with_default(
                &profile,
                model_context_window,
                auto_compact_token_limit,
                experimental_model_catalog_enabled,
                experimental_model_catalog_models,
                experimental_model_catalog_default_model_id,
            ),
        )?;
        crate::modules::codex_local_access::refresh_api_service_experimental_model_ids();
        Ok::<CodexQuickConfig, String>(saved)
    })
    .await
    .map_err(|error| format!("保存 Codex 快捷配置后台任务失败: {}", error))??;
    crate::modules::codex_local_access::trigger_gateway_reload_in_background("实验模型目录已更新");
    Ok(saved)
}

#[tauri::command]
pub async fn save_codex_model_catalog(
    experimental_model_catalog_enabled: bool,
    experimental_model_catalog_models: Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    experimental_model_catalog_default_model_id: Option<String>,
) -> Result<CodexQuickConfig, String> {
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let profile = codex_account::get_codex_home();
        let saved = super::codex_instance_model_catalog::save_live_quick_config(
            &profile,
            true,
            || codex_account::save_model_catalog_for_base_dir_preserving_context(
                &profile,
                experimental_model_catalog_enabled,
                experimental_model_catalog_models,
                experimental_model_catalog_default_model_id,
            ),
        )?;
        crate::modules::codex_local_access::refresh_api_service_experimental_model_ids();
        Ok::<CodexQuickConfig, String>(saved)
    })
    .await
    .map_err(|error| format!("保存 Codex 可见模型后台任务失败: {}", error))??;
    crate::modules::codex_local_access::trigger_gateway_reload_in_background("实验模型目录已更新");
    Ok(saved)
}

#[tauri::command]
pub(crate) async fn get_codex_base_catalog_source() -> crate::modules::codex_model_catalog::CatalogSource {
    crate::modules::codex_model_catalog::initialize().await;
    crate::modules::codex_model_catalog::source()
}

#[tauri::command]
pub async fn get_codex_model_reasoning_efforts(
    models: Vec<crate::models::codex::CodexExperimentalModelDefinition>,
    instance_id: Option<String>,
) -> Result<HashMap<String, Vec<String>>, String> {
    if models.len() > 1000 { return Err("MODEL_CONFIG_TOO_MANY_ITEMS".to_string()); }
    crate::modules::codex_model_catalog::initialize().await;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = codex_account::model_config_profile_dir(instance_id.as_deref().unwrap_or("__default__"))?;
        Ok(codex_account::model_reasoning_efforts_for_profile(&dir, &models))
    }).await.map_err(|_| "MODEL_CONFIG_READ_FAILED".to_string())?
}

#[tauri::command]
pub async fn preview_codex_model_config_import(instance_id: String, json_content: String,
    conflict_strategy: Option<String>) -> Result<crate::models::codex::CodexModelConfigImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = codex_account::model_config_profile_dir(&instance_id)?;
        codex_account::preview_model_config_import(&dir, &json_content,
            conflict_strategy.as_deref().unwrap_or("keep_existing"))
    }).await.map_err(|_| "MODEL_CONFIG_READ_FAILED".to_string())?
}

#[tauri::command]
pub async fn import_codex_model_config(app: AppHandle, instance_id: String, json_content: String,
    conflict_strategy: Option<String>, expected_revision: String)
    -> Result<crate::models::codex::CodexModelConfigImportPreview, String> {
    let event_instance_id = instance_id.clone();
    let event_revision = expected_revision.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let dir = codex_account::model_config_profile_dir(&instance_id)?;
        let result = codex_account::import_model_config(&dir, &json_content,
            conflict_strategy.as_deref().unwrap_or("keep_existing"), &expected_revision)?;
        crate::modules::codex_local_access::refresh_api_service_experimental_model_ids();
        Ok::<_, String>(result)
    }).await.map_err(|_| "MODEL_CONFIG_WRITE_FAILED".to_string())?;
    let (preview, before, after) = match result {
        Ok(value) => value,
        Err(error) => {
            let _ = app.emit("codex:model-config-imported", serde_json::json!({
                "instanceId": event_instance_id, "status": "error", "errorCode": "MODEL_CONFIG_WRITE_FAILED"
            }));
            return Err(error);
        }
    };
    crate::modules::codex_local_access::publish_model_config_service_import(&app, before, after).await;
    if preview.committed > 0 {
        crate::modules::codex_local_access::reload_active_gateway_after_model_config_import(event_instance_id.clone(), event_revision);
        let _ = app.emit("codex:model-config-imported", serde_json::json!({
            "instanceId": event_instance_id, "status": "saved", "committed": preview.committed,
            "models": preview.models, "defaultModelId": preview.default_model_id,
        }));
    }
    Ok(preview)
}

#[tauri::command]
pub async fn export_codex_model_config(instance_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = codex_account::model_config_profile_dir(&instance_id)?;
        codex_account::export_model_config(&dir)
    }).await.map_err(|_| "MODEL_CONFIG_READ_FAILED".to_string())?
}

#[tauri::command]
pub async fn get_codex_app_speed_config() -> Result<CodexAppSpeedConfig, String> {
    tauri::async_runtime::spawn_blocking(codex_speed::get_app_speed_config)
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_codex_app_speed(speed: CodexAppSpeed) -> Result<CodexAppSpeedConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let saved = codex_speed::write_official_app_speed(speed.clone())?;
        crate::modules::codex_instance::update_default_app_speed(speed)?;
        Ok(saved)
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_codex_api_service_app_speed_config() -> Result<CodexAppSpeedConfig, String> {
    tauri::async_runtime::spawn_blocking(codex_speed::get_api_service_app_speed_config)
        .await.map_err(|error| error.to_string())?
}

fn should_sync_default_profile_speed_for_api_service(
    bind_account_id: Option<&str>,
    default_codex_dir: &std::path::Path,
) -> bool {
    if bind_account_id == Some(crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID) {
        return true;
    }
    std::fs::read_to_string(default_codex_dir.join("config.toml"))
        .ok()
        .is_some_and(|text| codex_local_access::is_cockpit_managed_local_access_config(&text))
}

#[tauri::command]
pub async fn save_codex_api_service_app_speed(
    speed: CodexAppSpeed,
) -> Result<CodexAppSpeedConfig, String> {
    // Serialize preference writes and runtime acknowledgements so an older save
    // cannot overwrite a newer choice in the running API service.
    let _speed_guard = codex_local_access::api_service_speed_save_lock().lock().await;
    let runtime_speed = speed.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let saved = codex_speed::save_api_service_app_speed(speed.clone())?;
        let bind_id = crate::modules::codex_instance::CODEX_API_SERVICE_BIND_ACCOUNT_ID;
        let settings = crate::modules::codex_instance::load_default_settings()?;
        let default_codex_dir = codex_account::get_codex_home();
        if should_sync_default_profile_speed_for_api_service(
            settings.bind_account_id.as_deref(),
            &default_codex_dir,
        ) {
            codex_speed::write_official_app_speed(speed.clone())?;
            crate::modules::codex_instance::update_default_app_speed(speed.clone())?;
        }
        for instance in crate::modules::codex_instance::update_bound_instances_app_speed(bind_id, speed.clone())? {
            codex_speed::write_app_speed_for_dir(std::path::Path::new(&instance.user_data_dir), speed.clone())?;
        }
        Ok::<_, String>(saved)
    }).await.map_err(|error| error.to_string())??;
    codex_local_access::sync_running_api_service_speed(runtime_speed).await?;
    Ok(saved)
}

#[tauri::command]
pub async fn update_codex_account_app_speed(
    account_id: String,
    speed: CodexAppSpeed,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || update_codex_account_app_speed_blocking(account_id, speed))
        .await.map_err(|error| error.to_string())?
}

fn update_codex_account_app_speed_blocking(account_id: String, speed: CodexAppSpeed) -> Result<CodexAccount, String> {
    let account = codex_account::update_account_app_speed(&account_id, speed)?;
    let account_speed = account.app_speed.clone();
    let current_account_id = codex_account::load_account_index().current_account_id;
    let provider_gateway_bind_account_id =
        crate::modules::codex_instance::provider_gateway_bind_account_id(&account_id);
    let default_bind_account_id = crate::modules::codex_instance::load_default_settings()
        .ok()
        .and_then(|settings| settings.bind_account_id);
    let default_bind_matches_provider_gateway = provider_gateway_bind_account_id
        .as_deref()
        .map(|bind_account_id| default_bind_account_id.as_deref() == Some(bind_account_id))
        .unwrap_or(false);
    if current_account_id.as_deref() == Some(account_id.as_str())
        || default_bind_account_id.as_deref() == Some(account_id.as_str())
        || default_bind_matches_provider_gateway
    {
        if !crate::modules::codex_config_format::client_initializes_config(&codex_account::get_codex_home()) {
        codex_speed::write_official_app_speed(account_speed.clone())?;
    }
        let _ = crate::modules::codex_instance::update_default_app_speed(account_speed.clone());
        if default_bind_matches_provider_gateway {
            if let Ok(default_dir) = crate::modules::codex_instance::get_default_codex_home() {
                codex_local_access::reload_provider_gateway_for_profile_in_background(
                    default_dir,
                    account_id.clone(),
                    "更新默认 provider gateway 账号速度配置",
                );
            }
        }
    }

    let bound_instances = crate::modules::codex_instance::update_bound_instances_app_speed(
        &account_id,
        account_speed.clone(),
    )?;
    for instance in bound_instances {
        codex_speed::write_app_speed_for_dir(
            std::path::Path::new(&instance.user_data_dir),
            account_speed.clone(),
        )?;
    }

    if let Some(provider_gateway_bind_account_id) = provider_gateway_bind_account_id.as_deref() {
        let provider_gateway_bound_instances =
            crate::modules::codex_instance::update_bound_instances_app_speed(
                provider_gateway_bind_account_id,
                account_speed.clone(),
            )?;
        for instance in provider_gateway_bound_instances {
            codex_speed::write_app_speed_for_dir(
                std::path::Path::new(&instance.user_data_dir),
                account_speed.clone(),
            )?;
            codex_local_access::reload_provider_gateway_for_profile_in_background(
                std::path::PathBuf::from(instance.user_data_dir),
                account_id.clone(),
                "更新 provider gateway 账号速度配置",
            );
        }
    }
    Ok(account)
}

/// 刷新账号资料（团队名/结构）
#[tauri::command]
pub async fn refresh_codex_account_profile(account_id: String) -> Result<CodexAccount, String> {
    codex_account::refresh_account_profile(&account_id).await
}

/// 用户手动强制轮换 OAuth Token。
///
/// 即使当前 access_token 仍有效，也会使用 refresh_token 获取新的 token 链；
/// 失败时保留账号与当前弹框状态，由前端提示用户重新授权或重试。
#[tauri::command]
pub async fn force_refresh_codex_tokens(account_id: String) -> Result<CodexAccount, String> {
    let account = codex_account::load_account(&account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if account.is_api_key_auth() {
        return Err("API Key 账号没有可刷新的 OAuth Token".to_string());
    }
    if account.is_agent_identity_auth() {
        return Err("Agent Identity 账号没有可刷新的 OAuth Token".to_string());
    }
    if account.is_web_session_auth() {
        return Err("Web Session 账号没有可刷新的 OAuth Token".to_string());
    }
    if !codex_account::account_has_refresh_token(&account) {
        return Err("当前 OAuth 账号缺少 refresh_token，请重新授权".to_string());
    }

    codex_account::force_refresh_managed_account(&account_id, "用户手动强制刷新 Token").await
}

fn acquire_codex_switch_lease(
    home: &Path,
    automatic: bool,
) -> Result<codex_account::CodexProfileMutationLease, String> {
    const REASON: &str = "oauth-account-switch";
    if !automatic {
        return codex_account::try_acquire_profile_mutation_lease(home, REASON);
    }
    // Re-evaluate quota and the current account after contention. Never queue a stale target.
    match codex_account::try_profile_lease(home, REASON)? {
        codex_account::ProfileLeaseAttempt::Acquired(lease) => Ok(lease),
        codex_account::ProfileLeaseAttempt::Busy(_) => Err(CODEX_AUTO_SWITCH_PROFILE_BUSY.into()),
    }
}

#[test]
fn auto_switch_profile_contention_defers_only_automatic_switches() {
    let home = tempfile::tempdir().unwrap();
    let owner = acquire_codex_switch_lease(home.path(), false).unwrap();
    let busy = acquire_codex_switch_lease(home.path(), true).err().unwrap();
    assert_eq!(busy, CODEX_AUTO_SWITCH_PROFILE_BUSY);
    assert!(is_deferred_auto_switch(&busy));
    let manual = acquire_codex_switch_lease(home.path(), false).err().unwrap();
    assert!(!is_deferred_auto_switch(&manual));
    drop(owner);
    let _retry = acquire_codex_switch_lease(home.path(), true).unwrap();
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum SwitchRuntimePlan {
    Manual { launch: bool },
    AutoDesktopClosed,
    AutoDesktopRunning { pids: Vec<u32> },
    AutoCli { launch: bool },
}

impl SwitchRuntimePlan {
    fn launch_after_switch(&self) -> bool {
        match self {
            Self::Manual { launch } | Self::AutoCli { launch } => *launch,
            Self::AutoDesktopClosed => false,
            Self::AutoDesktopRunning { .. } => true,
        }
    }

    fn is_auto_desktop_closed(&self) -> bool {
        matches!(self, Self::AutoDesktopClosed)
    }

    fn expected_auto_desktop_pids(&self) -> Option<&[u32]> {
        match self {
            Self::AutoDesktopClosed => Some(&[]),
            Self::AutoDesktopRunning { pids } => Some(pids.as_slice()),
            Self::Manual { .. } | Self::AutoCli { .. } => None,
        }
    }

    fn retry_launch_after_switch(&self) -> Option<bool> {
        match self {
            Self::AutoDesktopClosed => Some(false),
            Self::AutoDesktopRunning { .. } => Some(true),
            Self::Manual { .. } | Self::AutoCli { .. } => None,
        }
    }
}

fn resolve_switch_runtime_plan<F>(
    automatic: bool,
    desktop: bool,
    launch_override: Option<bool>,
    configured_launch_on_switch: bool,
    probe_default_desktop_pids: F,
) -> Result<SwitchRuntimePlan, String>
where
    F: FnOnce() -> Result<Vec<u32>, String>,
{
    if !automatic {
        return Ok(SwitchRuntimePlan::Manual {
            launch: launch_override.unwrap_or(configured_launch_on_switch),
        });
    }
    if !desktop {
        return Ok(SwitchRuntimePlan::AutoCli {
            launch: launch_override.unwrap_or(configured_launch_on_switch),
        });
    }
    if let Some(launch) = launch_override {
        return Ok(SwitchRuntimePlan::Manual { launch });
    }
    let mut pids = match probe_default_desktop_pids() {
        Ok(pids) => pids,
        Err(error) if error == "APP_PATH_NOT_FOUND:codex" => return Err(error),
        Err(error) => {
            logger::log_warn(&format!(
                "[AutoSwitch][Codex] 探测默认桌面运行状态失败，暂缓自动切号: {error}"
            ));
            return Err(CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string());
        }
    };
    pids.sort_unstable();
    pids.dedup();
    if pids.is_empty() {
        Ok(SwitchRuntimePlan::AutoDesktopClosed)
    } else {
        Ok(SwitchRuntimePlan::AutoDesktopRunning { pids })
    }
}

async fn resolve_switch_runtime_plan_async(
    automatic: bool,
    desktop: bool,
    launch_override: Option<bool>,
    configured_launch_on_switch: bool,
) -> Result<SwitchRuntimePlan, String> {
    let probed_pids = if automatic && desktop && launch_override.is_none() {
        Some(
            tauri::async_runtime::spawn_blocking(process::default_codex_desktop_pids)
                .await
                .map_err(|error| format!("探测 Codex 桌面运行状态后台任务失败: {error}"))
                .and_then(|result| result),
        )
    } else {
        None
    };
    resolve_switch_runtime_plan(
        automatic,
        desktop,
        launch_override,
        configured_launch_on_switch,
        || probed_pids.unwrap_or_else(|| Ok(Vec::new())),
    )
}

fn validate_auto_desktop_runtime_unchanged(
    expected_pids: &[u32],
    probed_pids: Result<Vec<u32>, String>,
) -> Result<(), String> {
    let mut current = match probed_pids {
        Ok(pids) => pids,
        Err(error) if error == "APP_PATH_NOT_FOUND:codex" => return Err(error),
        Err(error) => {
            logger::log_warn(&format!(
                "[AutoSwitch][Codex] 切号前复核默认桌面运行状态失败，暂缓自动切号: {error}"
            ));
            return Err(CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string());
        }
    };
    current.sort_unstable();
    current.dedup();
    if current.as_slice() != expected_pids {
        logger::log_info(&format!(
            "[AutoSwitch][Codex] 默认桌面运行状态发生变化 (expected={:?}, current={:?})，暂缓自动切号",
            expected_pids, current
        ));
        return Err(CODEX_AUTO_SWITCH_SELECTION_CHANGED.to_string());
    }
    Ok(())
}

fn resolve_stopped_desktop_selection(
    resume_selection: Option<crate::modules::codex_app_injection::DesktopStop>,
    automatic: bool,
    auto_desktop_closed: bool,
) -> Option<crate::modules::codex_app_injection::DesktopStop> {
    use crate::modules::codex_app_injection::DesktopStop;
    match resume_selection {
        Some(batch @ DesktopStop::AllRunning(_)) => Some(batch),
        _ if auto_desktop_closed => None,
        _ if automatic => Some(DesktopStop::Previous(None)),
        other => other,
    }
}

fn emit_codex_switch_error(
    app: &AppHandle,
    account_id: &str,
    error: &str,
    can_retry: bool,
    retry_launch_after_switch: Option<bool>,
) {
    let mut payload = serde_json::json!({
        "accountId": account_id,
        "type": "error",
        "error": error,
        "canRetry": can_retry,
    });
    if let Some(retry_launch) = retry_launch_after_switch {
        payload["retryLaunchAfterSwitch"] = serde_json::Value::Bool(retry_launch);
    }
    let _ = app.emit("codex:switch-progress", payload);
}

#[test]
fn manual_launch_override_precedes_saved_preference() {
    let cases = [
        (false, None, false),
        (true, None, true),
        (false, Some(true), true),
        (true, Some(true), true),
        (false, Some(false), false),
        (true, Some(false), false),
    ];
    for (configured, override_launch, expected) in cases {
        let mut probed = false;
        let plan = resolve_switch_runtime_plan(false, true, override_launch, configured, || {
            probed = true;
            Ok(vec![123])
        })
        .unwrap();
        assert!(!probed);
        assert_eq!(plan, SwitchRuntimePlan::Manual { launch: expected });
        assert_eq!(plan.launch_after_switch(), expected);
        assert!(!plan.is_auto_desktop_closed());
        assert_eq!(plan.expected_auto_desktop_pids(), None);
        assert_eq!(plan.retry_launch_after_switch(), None);
    }
}

#[test]
fn automatic_desktop_launch_follows_running_state() {
    for configured in [false, true] {
        let closed = resolve_switch_runtime_plan(true, true, None, configured, || Ok(vec![]))
            .unwrap();
        assert_eq!(closed, SwitchRuntimePlan::AutoDesktopClosed);
        assert!(!closed.launch_after_switch());
        assert!(closed.is_auto_desktop_closed());
        assert_eq!(closed.expected_auto_desktop_pids(), Some(&[][..]));
        assert_eq!(closed.retry_launch_after_switch(), Some(false));

        let running =
            resolve_switch_runtime_plan(true, true, None, configured, || Ok(vec![42, 10, 42]))
                .unwrap();
        assert_eq!(
            running,
            SwitchRuntimePlan::AutoDesktopRunning { pids: vec![10, 42] }
        );
        assert!(running.launch_after_switch());
        assert!(!running.is_auto_desktop_closed());
        assert_eq!(running.expected_auto_desktop_pids(), Some(&[10, 42][..]));
        assert_eq!(running.retry_launch_after_switch(), Some(true));
    }
}

#[test]
fn automatic_cli_preserves_existing_launch_policy() {
    for configured in [false, true] {
        let mut probed = false;
        let plan = resolve_switch_runtime_plan(true, false, None, configured, || {
            probed = true;
            Ok(vec![])
        })
        .unwrap();
        assert!(!probed);
        assert_eq!(plan, SwitchRuntimePlan::AutoCli { launch: configured });
        assert_eq!(plan.launch_after_switch(), configured);
        assert!(!plan.is_auto_desktop_closed());
        assert_eq!(plan.retry_launch_after_switch(), None);
    }
}

#[test]
fn automatic_runtime_plan_defers_on_probe_failure_and_propagates_missing_path() {
    let deferred = resolve_switch_runtime_plan(true, true, None, false, || {
        Err("probe timeout".to_string())
    })
    .unwrap_err();
    assert_eq!(deferred, CODEX_AUTO_SWITCH_WAITING_FOR_IDLE);
    assert!(is_deferred_auto_switch(&deferred));

    let missing = resolve_switch_runtime_plan(true, true, None, false, || {
        Err("APP_PATH_NOT_FOUND:codex".to_string())
    })
    .unwrap_err();
    assert_eq!(missing, "APP_PATH_NOT_FOUND:codex");
    assert!(!is_deferred_auto_switch(&missing));
}

#[test]
fn automatic_desktop_recheck_defers_on_state_or_pid_change() {
    assert!(validate_auto_desktop_runtime_unchanged(&[], Ok(vec![])).is_ok());
    assert!(validate_auto_desktop_runtime_unchanged(&[10, 42], Ok(vec![42, 10, 42])).is_ok());

    for (expected, current) in [
        (&[][..], vec![100]),
        (&[100][..], vec![]),
        (&[100][..], vec![200]),
    ] {
        let err = validate_auto_desktop_runtime_unchanged(expected, Ok(current)).unwrap_err();
        assert_eq!(err, CODEX_AUTO_SWITCH_SELECTION_CHANGED);
        assert!(is_deferred_auto_switch(&err));
    }

    let probe_err =
        validate_auto_desktop_runtime_unchanged(&[100], Err("transient error".into())).unwrap_err();
    assert_eq!(probe_err, CODEX_AUTO_SWITCH_WAITING_FOR_IDLE);
    assert!(is_deferred_auto_switch(&probe_err));

    let path_err = validate_auto_desktop_runtime_unchanged(
        &[100],
        Err("APP_PATH_NOT_FOUND:codex".into()),
    )
    .unwrap_err();
    assert_eq!(path_err, "APP_PATH_NOT_FOUND:codex");
}

#[test]
fn automatic_closed_stopped_selection_preserves_saved_session() {
    use crate::modules::codex_app_injection::DesktopStop;
    assert!(resolve_stopped_desktop_selection(None, true, true).is_none());
    assert!(matches!(
        resolve_stopped_desktop_selection(None, true, false),
        Some(DesktopStop::Previous(None))
    ));
    let thread = uuid::Uuid::new_v4();
    assert!(matches!(
        resolve_stopped_desktop_selection(Some(DesktopStop::Previous(Some(thread))), false, false),
        Some(DesktopStop::Previous(Some(saved))) if saved == thread
    ));
}

/// Credential preparation must finish before the current runtime or routing is changed.
async fn switch_codex_account_internal(
    app: AppHandle,
    account_id: String,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
    reauth_token_generation: Option<u64>,
    launch_after_switch: Option<bool>,
    launch_mode: Option<crate::models::InstanceLaunchMode>,
    model_routing: Option<crate::models::CodexInstanceModelRouting>,
    automatic: Option<active_switch::Plan>,
) -> Result<CodexAccount, String> {
    let codex_home = codex_account::get_codex_home();
    let _profile_lease = acquire_codex_switch_lease(&codex_home, automatic.is_some())?;
    #[cfg(target_os = "macos")]
    let cli_refresh = crate::modules::codex_cli_daemon::SwitchRefresh::begin(&codex_home);
    if let Some(plan) = automatic.as_ref() {
        require_current_auto_switch_selection(&plan.selection)?;
    }
    let user_config = config::get_user_config();
    let default_settings = crate::modules::codex_instance::load_default_settings()?;
    let desktop = default_switch_uses_desktop(launch_mode.as_ref(), &default_settings.launch_mode);
    let is_automatic = automatic.is_some();
    let runtime_plan = resolve_switch_runtime_plan_async(
        is_automatic,
        desktop,
        launch_after_switch,
        user_config.codex_launch_on_switch,
    )
    .await?;
    let launch_after_switch = runtime_plan.launch_after_switch();
    let retry_launch_after_switch = runtime_plan.retry_launch_after_switch();
    clear_codex_switch_cancel(&account_id);
    let previous_provider = codex_session_visibility::read_target_provider(&codex_home).ok();
    let mut progress_guard = CodexSwitchProgressGuard {
        app: app.clone(),
        account_id: account_id.clone(),
        retry_launch_after_switch,
        completed: false,
    };
    emit_codex_switch_step(
        &app,
        &account_id,
        "credentials",
        "running",
        4,
        serde_json::json!({}),
    );
    let flow_started = Instant::now();
    logger::log_info(&format!(
        "[Codex Switch][Backend] switch_codex_account started: account_id={}",
        account_id
    ));
    let initial_account = get_codex_account(account_id.clone()).await?.ok_or_else(|| {
        crate::modules::i18n::translate(
            &config::get_user_config().language,
            "codex.authError.staleAccount",
            &[],
        )
    })?;
    ensure_codex_switch_not_cancelled(&account_id)?;
    let is_oauth_account = !initial_account.is_api_key_auth()
        && !initial_account.is_agent_identity_auth()
        && !initial_account.is_web_session_auth();
    let access_token_present = !initial_account.tokens.access_token.trim().is_empty();
    let refresh_token_present = codex_account::account_has_refresh_token(&initial_account);
    let access_token_expires_at =
        codex_oauth::jwt_token_expiration_timestamp(&initial_account.tokens.access_token);
    let access_token_refresh_due =
        is_oauth_account && codex_oauth::is_token_expired(&initial_account.tokens.access_token);
    let is_reauth_handoff = reauth_token_generation.is_some();
    let credentials_need_refresh =
        !is_reauth_handoff && is_oauth_account && access_token_refresh_due;
    let initial_token_generation = initial_account.token_generation;
    // Country policy gates the desktop switch itself, including switches that
    // do not auto-launch. Do not mutate routing or refresh credentials first.
    let disable_routing = !is_oauth_account || !desktop;
    let routing_update = model_routing.filter(|_| !disable_routing)
        .map(|routing| codex_local_access::validate_mixed_model_routing_config(Some(&account_id), &routing))
        .transpose()?;
    let release_mixed = disable_routing && default_settings.model_routing.as_ref().is_some_and(|r| r.enabled);
    let mut country_check = None;
    if desktop {
        if let Err(error) = async {
            let target = crate::commands::codex_instance::resolve_codex_instance_start_target(
                crate::commands::codex_instance::DEFAULT_INSTANCE_ID,
            )?;
            country_check = crate::modules::codex_proxy_launch_guard::preflight_launch(
                Some(&app), Some(&account_id), &target.user_data_dir, None,
            ).await?;
            ensure_codex_switch_not_cancelled(&account_id)?;
            if launch_after_switch {
                crate::modules::codex_instance::preflight_egress_proxy_for_bind_account(
                    Some(&account_id),
                ).await?;
                process::ensure_codex_launch_path_configured()?;
            }
            Ok::<(), String>(())
        }.await {
            emit_codex_switch_error(&app, &account_id, &error, true, retry_launch_after_switch);
            progress_guard.completed = true;
            return Err(error);
        }
        ensure_codex_switch_not_cancelled(&account_id)?;
    }

    emit_codex_switch_step(
        &app,
        &account_id,
        "credentials",
        "completed",
        10,
        serde_json::json!({
            "accountKind": if is_oauth_account { "oauth" } else { "other" },
            "hasAccessToken": access_token_present,
            "hasRefreshToken": refresh_token_present,
        }),
    );
    emit_codex_switch_step(
        &app,
        &account_id,
        "accessToken",
        if !is_oauth_account {
            "skipped"
        } else if access_token_refresh_due {
            "warning"
        } else {
            "running"
        },
        16,
        serde_json::json!({
            "present": access_token_present,
            "expiresAt": access_token_expires_at,
            "refreshDue": access_token_refresh_due,
            "opaque": access_token_present && access_token_expires_at.is_none(),
        }),
    );

    let previous_credential = read_current_codex_launch_credential_snapshot();
    logger::log_info(&format!(
        "[Codex Switch][Backend] previous credential resolved: account_id={}, elapsed_ms={}",
        account_id,
        flow_started.elapsed().as_millis()
    ));
    // 切换账号事务：先准备并验证目标凭据，通过后再按启动模式停止旧运行态并提交。
    // 桌面模式关闭官方客户端；CLI 模式保留终端进程，仅停止受管 profile 服务。
    let switch_started = Instant::now();
    let step_app = app.clone();
    let step_account_id = account_id.clone();
    if credentials_need_refresh {
        emit_codex_switch_step(
            &app,
            &account_id,
            "refreshTokens",
            "running",
            26,
            serde_json::json!({
                "required": true,
                "hasRefreshToken": refresh_token_present,
            }),
        );
    } else {
        emit_codex_switch_step(
            &app,
            &account_id,
            "refreshTokens",
            "skipped",
            30,
            serde_json::json!({ "required": false }),
        );
    }
    let mut selected_desktop_thread = None;
    let selected_desktop_thread_out = &mut selected_desktop_thread;
    let mut commit_started = false;
    let committing = &mut commit_started;
    let repair_capture_profile = (launch_after_switch && desktop).then(|| codex_home.clone());
    let before_commit_plan = runtime_plan.clone();
    let before_commit_launch_mode = launch_mode.clone();
    let before_commit = move || {
        let step_app = step_app.clone();
        let step_account_id = step_account_id.clone();
        async move {
            use crate::modules::codex_app_injection::DesktopStop;
            let recovery_since = automatic.as_ref().and_then(|plan| plan.recovery_since);
            let recover_active = recovery_since.is_some();
            let retry_can_launch =
                automatic.is_none() && desktop && launch_after_switch && active_switch::enabled();
            let retry = active_switch::take_retry_for_switch(&step_account_id, retry_can_launch);
            let mut resume_selection =
                if desktop && !recover_active && !before_commit_plan.is_auto_desktop_closed() {
                    crate::modules::codex_app_injection::capture_before_desktop_stop(
                        crate::commands::codex_instance::DEFAULT_INSTANCE_ID,
                    )
                    .await
                } else {
                    None
                };
            if automatic.is_none() || recover_active {
                if let Some(profile) = repair_capture_profile {
                    let thread = match resume_selection.as_ref().and_then(DesktopStop::selected) {
                        Some(thread) => Some(thread),
                        None => crate::modules::codex_app_injection::capture_desktop_thread_for_guardian_repair(
                            crate::commands::codex_instance::DEFAULT_INSTANCE_ID, profile,
                        ).await,
                    };
                    *selected_desktop_thread_out = thread.map(|thread| {
                        crate::commands::codex_instance::SwitchDesktopSelection {
                            thread: Some(thread),
                            automatic_anchor: None,
                            active_recovery: None,
                        }
                    });
                }
            }
            if let Some(batch) = retry {
                // Never apply a failed switch snapshot to a newly running desktop.
                if tauri::async_runtime::spawn_blocking(|| process::resolve_codex_pid(None, None))
                    .await.map_err(|e| e.to_string())?.is_none() {
                    selected_desktop_thread_out.get_or_insert_with(Default::default)
                        .active_recovery = Some(batch);
                }
            }
            if let Some(plan) = automatic.as_ref() {
                if let Some(since) = recovery_since {
                    if !desktop || !launch_after_switch || !active_switch::enabled() {
                        return Err(CODEX_AUTO_SWITCH_SELECTION_CHANGED.to_string());
                    }
                    let recovery = active_switch::snapshot(since)
                        .await
                        .ok_or_else(|| CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string())?;
                    if recovery.settings.uses_all_running() {
                        resume_selection = Some(DesktopStop::AllRunning(Some(recovery)));
                    } else {
                        selected_desktop_thread_out
                            .get_or_insert_with(Default::default)
                            .active_recovery = Some(recovery);
                    }
                } else if desktop && launch_after_switch {
                    let thread = match resume_selection.as_ref() {
                        Some(selection) => selection.selected(),
                        None => crate::modules::codex_app_injection::capture_default_desktop_thread().await,
                    };
                    let resume_enabled = tauri::async_runtime::spawn_blocking(|| {
                        crate::modules::codex_session_resume::get(crate::commands::codex_instance::DEFAULT_INSTANCE_ID)
                            .is_ok_and(|settings| settings.enabled)
                    }).await.unwrap_or(false);
                    let anchor = if let Some(thread) = thread.filter(|_| resume_enabled) {
                        crate::modules::codex_app_injection::capture_desktop_resume_anchor(thread).await
                    } else {
                        None
                    };
                    *selected_desktop_thread_out = Some(crate::commands::codex_instance::SwitchDesktopSelection {
                        thread,
                        automatic_anchor: Some(anchor),
                        active_recovery: None,
                    });
                }
                if !recover_active && !default_runtime_allows_auto_switch().await {
                    return Err(CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string());
                }
                require_current_auto_switch_selection(&plan.selection)?;
            }
            if credentials_need_refresh {
                let prepared_account = codex_account::load_account(&step_account_id);
                emit_codex_switch_step(
                    &step_app,
                    &step_account_id,
                    "refreshTokens",
                    "completed",
                    40,
                    serde_json::json!({
                        "required": true,
                        "tokenGenerationChanged": prepared_account.as_ref().is_some_and(|account| {
                            account.token_generation > initial_token_generation
                        }),
                    }),
                );
            }
            emit_codex_switch_step(
                &step_app,
                &step_account_id,
                "accessToken",
                if is_oauth_account {
                    "completed"
                } else {
                    "skipped"
                },
                42,
                serde_json::json!({
                    "present": access_token_present,
                    "expiresAt": codex_account::load_account(&step_account_id).as_ref().and_then(|account| {
                        codex_oauth::jwt_token_expiration_timestamp(&account.tokens.access_token)
                    }),
                    "refreshDue": false,
                    "opaque": access_token_present && access_token_expires_at.is_none(),
                }),
            );
            emit_codex_switch_step(
                &step_app,
                &step_account_id,
                "stopRuntime",
                "running",
                44,
                serde_json::json!({}),
            );
            let mut stopped_selection = resolve_stopped_desktop_selection(
                resume_selection,
                automatic.is_some(),
                before_commit_plan.is_auto_desktop_closed(),
            );
            ensure_codex_switch_not_cancelled(&step_account_id)?;
            if desktop && automatic.is_some()
                && !crate::modules::codex_app_injection::desktop_composers_clear().await
            {
                return Err(CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string());
            }
            if automatic.is_some() {
                let current_mode = tauri::async_runtime::spawn_blocking(|| {
                    crate::modules::codex_instance::load_default_settings().map(|s| s.launch_mode)
                })
                .await
                .map_err(|error| format!("读取 Codex 默认启动模式失败: {error}"))
                .and_then(|result| result);
                match current_mode {
                    Ok(mode)
                        if default_switch_uses_desktop(before_commit_launch_mode.as_ref(), &mode)
                            == desktop => {}
                    Ok(_) => return Err(CODEX_AUTO_SWITCH_SELECTION_CHANGED.to_string()),
                    Err(error) => {
                        logger::log_warn(&format!(
                            "[AutoSwitch][Codex] 切号前复核默认启动模式失败，暂缓自动切号: {error}"
                        ));
                        return Err(CODEX_AUTO_SWITCH_WAITING_FOR_IDLE.to_string());
                    }
                }
                if let Some(expected_pids) = before_commit_plan.expected_auto_desktop_pids() {
                    let current_pids =
                        tauri::async_runtime::spawn_blocking(process::default_codex_desktop_pids)
                            .await
                            .map_err(|error| format!("复核 Codex 桌面运行状态失败: {error}"))
                            .and_then(|result| result);
                    validate_auto_desktop_runtime_unchanged(expected_pids, current_pids)?;
                }
            }
            let recovery = selected_desktop_thread_out
                .as_mut()
                .and_then(|s| s.active_recovery.as_mut());
            let stop_started = now_unix_seconds();
            if let Some(DesktopStop::AllRunning(Some(batch))) = stopped_selection.as_mut() {
                batch.stop.start = stop_started;
            }
            stop_default_codex_runtime_before_auth_commit(
                stopped_selection,
                desktop,
                before_commit_plan
                    .expected_auto_desktop_pids()
                    .map(|pids| pids.to_vec()),
            )
            .await?;
            if let Some(recovery) = recovery.filter(|_| recover_active) {
                recovery.stop.start = stop_started;
                recovery.stop.end = now_unix_seconds();
            }
            if release_mixed {
                if let Err(error) = codex_local_access::release_instance_gateway_for_profile(
                    &codex_account::get_codex_home(),
                ).await {
                    logger::log_warn(&format!("[Codex切号] 停止默认实例混合模型路由网关失败: {error}"));
                }
            }
            emit_codex_switch_step(
                &step_app,
                &step_account_id,
                "stopRuntime",
                "completed",
                54,
                serde_json::json!({}),
            );
            emit_codex_switch_step(
                &step_app,
                &step_account_id,
                "writeCredentials",
                "running",
                58,
                serde_json::json!({}),
            );
            *committing = true;
            Ok(())
        }
    };
    let switch_write = async {
        if let Some(expected_generation) = reauth_token_generation {
            codex_account::switch_account_managed_after_reauth_with_before_commit(
                &account_id,
                expected_generation,
                before_commit,
            )
            .await
        } else {
            codex_account::switch_account_managed_with_before_commit_and_revalidation_options(
                &account_id,
                before_commit,
            )
            .await
        }
    };
    let (switch_result, credentials_changed) =
        codex_account::observe_switch_auth_write(&codex_home, switch_write).await;
    // An error writing projection metadata can occur after the official credentials
    // changed. Finish the binding in that case and still report the original error.
    let written = switch_result.as_ref().unwrap_or(&initial_account);
    let default_bind_account_id =
        if crate::modules::codex_local_access::account_requires_provider_gateway(written) {
            crate::modules::codex_instance::provider_gateway_bind_account_id(&written.id)
                .unwrap_or_else(|| written.id.clone())
        } else {
            written.id.clone()
        };
    if switch_result.is_ok() || (commit_started && credentials_changed) {
        if let Err(error) = crate::modules::codex_instance::bind_default_account_for_switch(
            &default_bind_account_id, launch_mode, disable_routing,
            routing_update.map(|routing| (&default_settings.model_routing, routing)),
        ) {
            emit_codex_switch_error(&app, &account_id, &error, true, retry_launch_after_switch);
            progress_guard.completed = true;
            return Err(error);
        }
    } else {
        ensure_codex_switch_not_cancelled(&account_id)?;
    }
    let account = match switch_result {
        Ok(account) => account,
        Err(error) if is_deferred_auto_switch(&error) => {
            let _ = app.emit(
                "codex:switch-progress",
                serde_json::json!({ "accountId": account_id, "type": "cancelled", "cancelled": true }),
            );
            progress_guard.completed = true;
            return Err(error);
        }
        Err(error) => {
            // Retry the provider switch, but renew the OAuth credential it actually used.
            let oauth_id = codex_local_access::profile_binding_oauth(Some(&account_id), &codex_home);
            let formatted_error = codex_account::format_account_switch_error(
                oauth_id.as_deref().unwrap_or(&account_id), error,
            );
            let auth_failure = formatted_error.starts_with("CODEX_SWITCH_AUTH_REQUIRED:");
            emit_codex_switch_error(
                &app,
                &account_id,
                &formatted_error,
                !auth_failure,
                retry_launch_after_switch,
            );
            progress_guard.completed = true;
            return Err(formatted_error);
        }
    };
    logger::log_info(&format!(
        "[Codex Switch][Backend] switch_account_managed finished: account_id={}, elapsed_ms={}, total_ms={}",
        account_id,
        switch_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    emit_codex_switch_step(
        &app,
        &account_id,
        "writeCredentials",
        "completed",
        68,
        serde_json::json!({}),
    );
    emit_codex_switch_step(
        &app,
        &account_id,
        "syncSettings",
        "running",
        72,
        serde_json::json!({}),
    );
    let default_settings_started = Instant::now();
    logger::log_info(&format!(
        "已同步更新 Codex 默认实例绑定账号: {}", default_bind_account_id
    ));
    let project_state_deferred = crate::commands::codex_instance::profile_switch::prepare_project_state_after_switch(
        crate::commands::codex_instance::DEFAULT_INSTANCE_ID.to_string(),
        codex_home, previous_provider, desktop, launch_after_switch,
    ).await;
    if is_reauth_handoff {
        let quota_account_id = account.id.clone();
        tokio::spawn(async move {
            if let Err(error) = Box::pin(codex_quota::refresh_account_quota_background(
                &quota_account_id,
            ))
            .await
            {
                logger::log_warn(&format!(
                    "重新授权切号完成后刷新配额失败: account_id={}, error={}",
                    quota_account_id, error
                ));
            }
        });
    }
    let account_speed = account.app_speed.clone();
    let speed_started = Instant::now();
    if !crate::modules::codex_config_format::client_initializes_config(&codex_account::get_codex_home()) {
        codex_speed::write_official_app_speed(account_speed.clone())?;
    }
    logger::log_info(&format!(
        "[Codex Switch][Backend] write official app speed finished: account_id={}, elapsed_ms={}, total_ms={}",
        account_id,
        speed_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    let repair_started = Instant::now();
    repair_codex_session_visibility_after_credential_kind_change(
        "after-account-switch",
        previous_credential,
        Some(codex_launch_credential_snapshot_for_account(
            &account,
            "target-account:",
        )),
        auto_repair_mode,
    );
    logger::log_info(&format!(
        "[Codex Switch][Backend] session visibility repair stage finished: account_id={}, elapsed_ms={}, total_ms={}",
        account_id,
        repair_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    if let Err(e) = crate::modules::codex_instance::update_default_app_speed(account_speed) {
        logger::log_warn(&format!("更新 Codex 默认实例速度失败: {}", e));
    }
    logger::log_info(&format!(
        "[Codex Switch][Backend] default settings update finished: account_id={}, elapsed_ms={}, total_ms={}",
        account_id,
        default_settings_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    apply_codex_switch_auth_projections(&account, &user_config);

    // SSH projection is a follow-up. Do not delay local launch by several SSH
    // round trips or by an offline server's timeout. The worker serializes
    // remote writes and drops queued accounts superseded by a newer switch.
    let ssh_sync_app = app.clone();
    let ssh_sync_account = account.clone();
    tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        crate::modules::ssh_server::sync_selected_servers_after_codex_switch(&ssh_sync_account, |ssh_sync| {
            if ssh_sync.succeeded() {
                logger::log_info(&format!(
                    "[Codex SSH] 切号后同步成功: server_id={}, verified={}, elapsed_ms={}",
                    ssh_sync.server_id, ssh_sync.verified, started.elapsed().as_millis()
                ));
            } else {
                logger::log_warn(&format!(
                    "[Codex SSH] 切号后同步失败: server_id={}, error={}",
                    ssh_sync.server_id,
                    ssh_sync.error.clone().unwrap_or_default()
                ));
            }
            let _ = ssh_sync_app.emit("codex:ssh-sync-result", &ssh_sync);
        }).await;
    });

    emit_codex_switch_step(
        &app,
        &account_id,
        "syncSettings",
        "completed",
        82,
        serde_json::json!({}),
    );

    #[cfg(target_os = "macos")]
    if let Some(refresh) = cli_refresh {
        ensure_codex_switch_not_cancelled(&account_id)?;
        refresh.finish().await;
    }
    if launch_after_switch {
        ensure_codex_switch_not_cancelled(&account_id)?;
        emit_codex_switch_step(
            &app,
            &account_id,
            "startClient",
            "running",
            86,
            serde_json::json!({ "handoffToInstanceLaunch": true }),
        );
        let launch_started = Instant::now();
        #[cfg(target_os = "macos")]
        if process::is_codex_running() {
            logger::log_info("检测到 Codex 正在运行，将按默认实例 PID 逻辑重启");
        }
        // 调用统一默认实例启动方法：`codex_start_default_with_prepared_profile` 会继续进入
        // `codex_start_instance_internal`，复用多开实例的 Token 预检、profile 准备和启动流程。
        let recovery = selected_desktop_thread.as_ref().and_then(|s| s.active_recovery.clone());
        let launch_error =
            match crate::commands::codex_instance::codex_start_default_with_prepared_profile(
                app.clone(),
                true,
                Some("switch-and-start"),
                None,
                Some(&default_bind_account_id),
                Some(crate::commands::codex_instance::PreparedDesktopSwitch {
                    selection: selected_desktop_thread,
                    project_state_prepared: desktop && !project_state_deferred,
                    country_check,
                }),
            )
            .await
            {
                Ok(_) => None,
                Err(e) => {
                    if ensure_codex_switch_not_cancelled(&account_id).is_ok() {
                        if let Some(batch) = recovery {
                            active_switch::remember_failure(account_id.clone(), batch);
                        }
                    }
                    let formatted_error =
                        codex_account::format_account_switch_error(&account_id, e);
                    logger::log_warn(&format!("Codex 启动失败: {}", formatted_error));
                    Some(formatted_error)
                }
            };
        emit_codex_switch_step(
            &app,
            &account_id,
            "startClient",
            if launch_error.is_some() {
                "error"
            } else {
                "completed"
            },
            96,
            serde_json::json!({
                "error": launch_error.as_deref(),
                "canRetry": launch_error.is_some(),
            }),
        );
        logger::log_info(&format!(
            "[Codex Switch][Backend] codex_start_default_with_prepared_profile finished: account_id={}, elapsed_ms={}, total_ms={}",
            account_id,
            launch_started.elapsed().as_millis(),
            flow_started.elapsed().as_millis()
        ));
        if let Some(error) = launch_error {
            let auth_failure = error.starts_with("CODEX_SWITCH_AUTH_REQUIRED:");
            emit_codex_switch_error(
                &app,
                &account_id,
                &error,
                !auth_failure,
                retry_launch_after_switch,
            );
            progress_guard.completed = true;
            return Err(error);
        }
    } else if runtime_plan.is_auto_desktop_closed() {
        logger::log_info("自动切号前 Codex 桌面端未运行，仅更新凭证并保持关闭");
        emit_codex_switch_step(
            &app,
            &account_id,
            "startClient",
            "skipped",
            96,
            serde_json::json!({ "desktopWasClosed": true }),
        );
    } else {
        logger::log_info("已关闭切换 Codex 时自动启动 Codex App");
        emit_codex_switch_step(
            &app,
            &account_id,
            "startClient",
            "skipped",
            96,
            serde_json::json!({ "launchDisabled": true }),
        );
    }

    let restart_specified_started = Instant::now();
    restart_codex_specified_app_if_enabled(&user_config);
    logger::log_info(&format!(
        "[Codex Switch][Backend] restart specified app stage finished: account_id={}, elapsed_ms={}, total_ms={}",
        account_id,
        restart_specified_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));

    let tray_started = Instant::now();
    let _ = crate::modules::tray::update_tray_menu(&app);
    logger::log_info(&format!(
        "[Codex Switch][Backend] switch_codex_account finished: account_id={}, tray_elapsed_ms={}, total_ms={}",
        account_id,
        tray_started.elapsed().as_millis(),
        flow_started.elapsed().as_millis()
    ));
    let _ = app.emit(
        "codex:switch-progress",
        serde_json::json!({
            "accountId": account_id,
            "type": "complete",
            "stage": "completed",
            "progress": 100,
            "details": { "projectStateDeferred": project_state_deferred },
        }),
    );
    progress_guard.completed = true;
    clear_codex_switch_cancel(&account_id);
    Ok(account)
}

/// 请求停止账号切换及其后续启动事务；不会修改账号凭据或授权状态。
#[tauri::command]
pub async fn codex_cancel_account_switch(app: AppHandle, account_id: String) -> Result<(), String> {
    request_codex_switch_cancel(&account_id);
    let _ = app.emit(
        "codex:switch-progress",
        serde_json::json!({
            "accountId": account_id,
            "type": "cancelled",
            "error": "CODEX_START_CANCELLED",
            "cancelled": true,
        }),
    );
    Ok(())
}

fn require_current_auto_switch_selection(
    expected: &codex_account::CodexAutoSwitchSelection,
) -> Result<(), String> {
    if codex_account::pick_auto_switch_target_if_needed()?.as_ref() == Some(expected) {
        Ok(())
    } else {
        Err(CODEX_AUTO_SWITCH_SELECTION_CHANGED.to_string())
    }
}

fn is_deferred_auto_switch(error: &str) -> bool {
    matches!(
        error,
        CODEX_AUTO_SWITCH_WAITING_FOR_IDLE
            | CODEX_AUTO_SWITCH_SELECTION_CHANGED
            | CODEX_AUTO_SWITCH_PROFILE_BUSY
    )
}

async fn default_runtime_auto_switch_block_reason() -> Option<&'static str> {
    use crate::modules::codex_app_injection::{default_desktop_activity, DesktopActivity};

    let launch_mode = tauri::async_runtime::spawn_blocking(|| {
        crate::modules::codex_instance::load_default_settings().map(|settings| settings.launch_mode)
    }).await;
    match launch_mode {
        Ok(Ok(crate::models::InstanceLaunchMode::App)) => match default_desktop_activity().await {
            DesktopActivity::Idle => None,
            DesktopActivity::Busy => Some("desktop_busy"),
            DesktopActivity::Draft => Some("desktop_draft"),
            DesktopActivity::Unknown(reason) => Some(reason),
        },
        Ok(Ok(crate::models::InstanceLaunchMode::Cli)) => {
            if crate::commands::codex_instance::cli_resume::cli_allows_auto_switch(
                codex_account::get_codex_home(),
            ).await {
                None
            } else {
                Some("cli_busy")
            }
        }
        _ => Some("launch_mode_unavailable"),
    }
}

async fn default_runtime_allows_auto_switch() -> bool {
    default_runtime_auto_switch_block_reason().await.is_none()
}

fn schedule_codex_auto_switch_recheck(app: &AppHandle) {
    if CODEX_AUTO_SWITCH_RECHECK_SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CODEX_AUTO_SWITCH_RECHECK_INTERVAL).await;
        CODEX_AUTO_SWITCH_RECHECK_SCHEDULED.store(false, Ordering::Release);
        run_codex_post_refresh_checks(&app).await;
    });
}

pub(crate) fn run_codex_post_refresh_checks(
    app: &AppHandle,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
    Box::pin(async move {
        let Some(run) = CodexPostRefreshRun::request(&CODEX_POST_REFRESH_STATE) else {
            return;
        };
        let app = app.clone();
        // The refresh caller may stop waiting. The worker can still drain its queue.
        let worker = tauri::async_runtime::spawn(async move {
            run.drain(|| run_codex_post_refresh_check_once(&app)).await;
        });
        if let Err(error) = worker.await {
            logger::log_warn(&format!("[AutoSwitch][Codex] 后置检查任务失败: {error}"));
        }
    })
}

async fn run_codex_post_refresh_check_once(app: &AppHandle) {
    // A timer or a refresh returning cached quota cannot authorize a probe.
    // Consume only commits known before this switch decision.
    let refreshed = crate::modules::codex_quota_sync::take_committed_accounts();
    let mut switched = false;
    let selection = codex_account::pick_auto_switch_target_if_needed();
    let can_recover = matches!(&selection, Ok(None));
    match selection {
        Ok(Some(selection)) => match active_switch::check(app, &selection).await {
            Err("switch_cancelled") => {}
            Err("APP_PATH_NOT_FOUND:codex") => {
                if mark_codex_auto_switch_defer_key(
                    &selection.target_id,
                    "APP_PATH_NOT_FOUND:codex",
                ) {
                    logger::log_warn(&format!(
                        "[AutoSwitch][Codex] 自动切号缺少 Codex 应用路径，已触发路径恢复: target_id={}",
                        selection.target_id
                    ));
                    let args = serde_json::json!({
                        "accountId": selection.target_id,
                        "automaticRetry": CodexAutomaticRetry::new(&selection),
                        "launchAfterSwitch": true,
                    });
                    if let Some(payload) = codex_path_recovery_payload(
                        "switch_codex_account",
                        args,
                        None,
                        "APP_PATH_NOT_FOUND:codex",
                    ) {
                        let _ = app.emit("app:path_missing", payload);
                    }
                }
            }
            Err(reason) => {
                log_codex_auto_switch_deferred(&selection.target_id, reason);
                schedule_codex_auto_switch_recheck(app);
            }
            Ok(recovery_since) => {
                let target_id = selection.target_id.clone();
                let source = selection.current_id.clone();
                let target = target_id.clone();
                let observation = tauri::async_runtime::spawn_blocking(move || {
                    crate::modules::codex_app_injection::capture_quota_switch(&source, &target)
                }).await.ok().flatten();
                // Keep the large switch state machine out of the post-refresh Future.
                match Box::pin(switch_codex_account_with_path_recovery(
                    app.clone(),
                    target_id.clone(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some(active_switch::Plan {
                        selection,
                        recovery_since,
                    }),
                ))
                .await
                {
                    Ok(switched_account) => {
                        if let Some(observation) = observation {
                            crate::modules::codex_app_injection::finish_quota_switch(observation, &switched_account.id);
                        }
                        active_switch::clear();
                        clear_codex_auto_switch_defer_log();
                        logger::log_info(&format!(
                            "[AutoSwitch][Codex] 自动切号完成: target_id={}, email={}",
                            switched_account.id, switched_account.email
                        ));
                        switched = true;
                    }
                    Err(error) if is_deferred_auto_switch(&error) => {
                        log_codex_auto_switch_deferred(&target_id, &error);
                        schedule_codex_auto_switch_recheck(app);
                    }
                    Err(error) => {
                        clear_codex_auto_switch_defer_log();
                        logger::log_warn(&format!(
                            "[AutoSwitch][Codex] 自动切号失败: target_id={}, error={}",
                            target_id, error
                        ));
                    }
                }
            }
        },
        Ok(None) => {
            active_switch::clear();
            clear_codex_auto_switch_defer_log();
        }
        Err(error) => {
            clear_codex_auto_switch_defer_log();
            logger::log_warn(&format!("[AutoSwitch][Codex] 自动切号检查失败: {error}"));
        }
    }

    if !switched {
        if let Err(error) = codex_account::run_quota_alert_if_needed() {
            logger::log_warn(&format!("[QuotaAlert][Codex] 预警检查失败: {error}"));
        }
    }
    // An attempted or deferred switch takes precedence. Never block the next
    // switch check, tray update or alert on desktop RPC.
    if can_recover && !refreshed.is_empty() {
        crate::modules::codex_app_injection::schedule_desktop_quota_recovery(refreshed);
    }
}

/// 删除 Codex 账号
#[tauri::command]
pub async fn delete_codex_account(account_id: String) -> Result<(), String> {
    let delete_id = account_id.clone();
    tauri::async_runtime::spawn_blocking(move || codex_account::remove_account(&delete_id))
        .await.map_err(|error| error.to_string())??;
    if let Err(error) =
        codex_wakeup::remove_deleted_accounts_from_tasks(std::slice::from_ref(&account_id)).await
    {
        logger::log_warn(&format!(
            "[Codex] 清理唤醒任务账号引用失败: account_id={}, error={}",
            account_id, error
        ));
    }
    // 本地删除成功后立即返回；API 服务账号池持久化与网关重载在后台完成，
    // 避免外部进程延迟让用户误以为账号没有删除。
    spawn_accounts_cleanup_from_api_service("single_delete".to_string(), vec![account_id]);
    Ok(())
}

/// 批量删除 Codex 账号
#[tauri::command]
pub async fn delete_codex_accounts(account_ids: Vec<String>) -> Result<(), String> {
    let mut deleted_ids = Vec::new();
    let mut result = Ok(());
    // Keep encryption and disk I/O off the runtime, releasing the account
    // mutation lock between records so large batches cannot monopolize it.
    for account_id in account_ids {
        let delete_id = account_id.clone();
        let deleted = tauri::async_runtime::spawn_blocking(move || {
            codex_account::remove_account(&delete_id)
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);
        if let Err(error) = deleted {
            result = Err(error);
            break;
        }
        deleted_ids.push(account_id);
        tokio::task::yield_now().await;
    }
    if !deleted_ids.is_empty() {
        if let Err(error) = codex_wakeup::remove_deleted_accounts_from_tasks(&deleted_ids).await {
            logger::log_warn(&format!(
                "[Codex] 批量清理唤醒任务账号引用失败: count={}, error={}",
                deleted_ids.len(),
                error
            ));
        }
        // Also clean up successful records when a later record failed.
        spawn_accounts_cleanup_from_api_service("multi_delete".to_string(), deleted_ids);
    }
    result
}

#[tauri::command]
pub async fn start_codex_batch_delete(
    account_ids: Vec<String>,
) -> Result<CodexBatchDeleteJobStatus, String> {
    tauri::async_runtime::spawn_blocking(move || start_account_batch_delete_job(account_ids, false))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_codex_batch_delete(job_id: String) -> Result<CodexBatchDeleteJobStatus, String> {
    tauri::async_runtime::spawn_blocking(move || get_codex_batch_delete_job_status(&job_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn resume_codex_batch_delete(
    job_id: String,
) -> Result<CodexBatchDeleteJobStatus, String> {
    tauri::async_runtime::spawn_blocking(move || resume_codex_batch_delete_job(&job_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn pause_codex_batch_delete(job_id: String) -> Result<CodexBatchDeleteJobStatus, String> {
    tauri::async_runtime::spawn_blocking(move || pause_codex_batch_delete_job(&job_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn retry_failed_codex_batch_delete(
    job_id: String,
) -> Result<CodexBatchDeleteJobStatus, String> {
    tauri::async_runtime::spawn_blocking(move || retry_failed_codex_batch_delete_job(&job_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn clear_codex_batch_delete(job_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || clear_codex_batch_delete_job(&job_id))
        .await
        .map_err(|error| error.to_string())
}

/// Shared OpenCode / OpenClaw / Hermes projections after a successful Codex switch.
/// Failures are best-effort (warn only), matching the interactive switch path.
fn apply_codex_switch_auth_projections(account: &CodexAccount, user_config: &config::UserConfig) {
    if user_config.opencode_auth_overwrite_on_switch {
        opencode_auth::schedule_codex_account_sync();
    }

    if user_config.openclaw_auth_overwrite_on_switch {
        match openclaw_auth::replace_openai_codex_entry_from_codex(account) {
            Ok(()) => {}
            Err(e) => {
                logger::log_warn(&format!("OpenClaw auth 同步失败: {}", e));
            }
        }
    } else {
        logger::log_info("已关闭切换 Codex 时覆盖 OpenClaw 登录信息");
    }

    if user_config.hermes_auth_overwrite_on_switch {
        match hermes_auth::replace_openai_codex_entry_from_codex(account) {
            Ok(()) => {}
            Err(e) => {
                logger::log_warn(&format!("Hermes auth 同步失败: {}", e));
            }
        }
    } else {
        logger::log_info("已关闭切换 Codex 时覆盖 Hermes 登录信息");
    }

    // Full #1404: after switch, sync selected SSH host with verified remote projection.
    // Note: apply_codex_switch_auth_projections is sync; spawn is handled by callers that
    // are already async. Here we only log intent — actual auto-sync is triggered from
    // switch_codex_account after this returns.
}

/// Re-activate current account after import when needed, then project auth side effects.
pub(crate) async fn reactivate_imported_current_if_needed(imported: &[CodexAccount]) {
    if let Some(account) = codex_account::reactivate_if_imported_matches_current(imported).await {
        let user_config = config::get_user_config();
        apply_codex_switch_auth_projections(&account, &user_config);
        if let Err(e) = codex_speed::write_official_app_speed(account.app_speed.clone()) {
            logger::log_warn(&format!("[Codex导入] 重新激活后写入 app speed 失败: {}", e));
        }
    }
}

pub(crate) fn schedule_imported_codex_quota_refresh(app: &AppHandle, accounts: &[CodexAccount]) {
    let mut seen = std::collections::HashSet::new();
    let account_ids: Vec<_> = accounts
        .iter()
        .filter(|account| {
            !account.is_api_key_auth()
                && !codex_account::is_pending_oauth_account(account)
                && seen.insert(&account.id)
        })
        .map(|account| account.id.clone())
        .collect();
    if account_ids.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_imported_codex_accounts(&app, account_ids).await;
    });
}

async fn refresh_imported_codex_accounts(app: &AppHandle, account_ids: Vec<String>) {
    let attempted = !account_ids.is_empty();
    let mut refreshed = false;
    for account_id in account_ids {
        match Box::pin(codex_quota::refresh_account_quota_background(&account_id)).await {
            Ok(_) => refreshed = true,
            Err(error) => {
                logger::log_warn(&format!(
                    "Codex 导入后刷新配额失败: account_id={account_id}, error={error}"
                ));
            }
        }
    }

    if refreshed {
        Box::pin(run_codex_post_refresh_checks(app)).await;
    }
    if attempted {
        let _ = app.emit("accounts:changed", serde_json::json!({
            "platformId": "codex",
            "reason": "import-quota-refresh",
        }));
    }
    let _ = crate::modules::tray::update_tray_menu(app);
}

/// 导入 named Codex access token 账号（`at-*` / personal access token）。
#[tauri::command]
pub async fn import_codex_access_token_account(
    app: AppHandle,
    name: String,
    access_token: String,
    proxy_url: Option<import_proxy::ImportProxy>,
) -> Result<CodexAccount, String> {
    let route = import_proxy::SelectedProxy::resolve(proxy_url).await?;
    let account = tokio::task::spawn_blocking(move || {
        codex_account::import_access_token_account(name, access_token, route.binding())
    }).await.map_err(|error| error.to_string())??;
    let account_id = account.id.clone();
    if let Err(error) = codex_account::refresh_account_profile(&account_id).await {
        logger::log_warn(&format!(
            "Codex access token account profile refresh failed after import: account_id={}, error={}",
            account_id, error
        ));
    }
    let refreshed = codex_account::load_account(&account_id).unwrap_or(account);
    reactivate_imported_current_if_needed(std::slice::from_ref(&refreshed)).await;
    schedule_imported_codex_quota_refresh(&app, std::slice::from_ref(&refreshed));
    Ok(refreshed)
}

/// 解析「获取本地账号」要读取的 profile 目录。
///
/// 未指定实例（默认实例）时读取默认 `CODEX_HOME`；指定多开实例时读取该实例自己的
/// profile 目录，避免多开场景下只能拿到默认实例的本地账号。
fn resolve_codex_local_import_dir(instance_id: Option<&str>) -> Result<PathBuf, String> {
    match instance_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(instance_id) => {
            crate::modules::codex_instance::profile_dir_for_instance(instance_id)
        }
        None => Ok(crate::modules::codex_account::get_codex_home()),
    }
}

/// 从官方 Codex 本机凭据存储导入账号（auth.json / macOS Keychain）
///
/// `instance_id` 为空表示默认实例；传入多开实例 ID 时读取该实例 profile 目录下的凭据。
#[tauri::command]
pub async fn import_codex_from_local(
    app: AppHandle,
    instance_id: Option<String>,
    proxy_url: Option<import_proxy::ImportProxy>,
) -> Result<CodexAccount, String> {
    let base_dir = resolve_codex_local_import_dir(instance_id.as_deref())?;
    logger::log_info(&format!(
        "Codex 获取本地账号: instance_id={}, profile_dir={}",
        instance_id.as_deref().unwrap_or("<default>"),
        base_dir.display()
    ));
    let route = import_proxy::SelectedProxy::resolve(proxy_url).await?;
    let account = tokio::task::spawn_blocking(move || {
        codex_account::import_from_local_with_proxy(&base_dir, route.binding())
    }).await.map_err(|error| error.to_string())??;
    reactivate_imported_current_if_needed(std::slice::from_ref(&account)).await;
    schedule_imported_codex_quota_refresh(&app, std::slice::from_ref(&account));
    Ok(account)
}

/// 从 JSON 字符串导入账号
#[tauri::command]
pub async fn import_codex_from_json(
    app: AppHandle,
    json_content: String,
    proxy_url: Option<import_proxy::ImportProxy>,
) -> Result<Vec<CodexAccount>, String> {
    let selected = proxy_url.is_some();
    let route = import_proxy::SelectedProxy::resolve(proxy_url).await?;
    let accounts = tokio::task::spawn_blocking(move || {
        tokio::runtime::Handle::current().block_on(
            codex_account::import_from_json_with_proxy(&json_content, route.binding())
        )
    }).await.map_err(|error| error.to_string())??;
    reactivate_imported_current_if_needed(&accounts).await;
    if selected {
        // A pasted web session cannot use an OAuth proxy. Do not probe it on the default route.
        let bound: Vec<_> = accounts.iter().filter(|account| {
            crate::modules::codex_account_proxy::eligible(account) && account.egress_proxy_url.is_some()
        }).cloned().collect();
        schedule_imported_codex_quota_refresh(&app, &bound);
    } else {
        schedule_imported_codex_quota_refresh(&app, &accounts);
    }
    Ok(accounts)
}

/// 导出 Codex 账号
#[tauri::command]
pub async fn export_codex_accounts(
    account_ids: Vec<String>,
    include_report: Option<bool>,
) -> Result<crate::modules::account_export::Response, String> {
    tokio::task::spawn_blocking(move || {
        codex_account::export_accounts(&account_ids)?.response(include_report.unwrap_or(false))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// 从本地文件导入 Codex 账号。
///
/// 直导路径：只落盘账号，不做导入前/导入后额度检测，避免单账号也因网络刷新变慢。
#[tauri::command]
pub async fn import_codex_from_files(
    app: AppHandle,
    file_paths: Vec<String>,
) -> Result<codex_account::CodexFileImportResult, String> {
    let result = codex_account::import_from_files(file_paths).await?;
    reactivate_imported_current_if_needed(&result.imported).await;
    if !result.imported.is_empty() {
        let _ = crate::modules::tray::update_tray_menu(&app);
    }
    Ok(result)
}

#[tauri::command]
pub fn start_codex_batch_import_from_files(
    app: AppHandle,
    file_paths: Vec<String>,
    check_quota: bool,
) -> Result<codex_account::CodexBatchImportStartResult, String> {
    codex_account::start_codex_batch_import_from_files(app, file_paths, check_quota)
}

#[tauri::command]
pub fn cancel_codex_batch_import(session_id: String) -> Result<(), String> {
    codex_account::cancel_codex_batch_import(&session_id)
}

#[tauri::command]
pub fn resume_codex_batch_import(app: AppHandle, session_id: String) -> Result<(), String> {
    codex_account::resume_codex_batch_import(app, &session_id)
}

#[tauri::command]
pub fn get_codex_batch_import_preview(
    session_id: String,
) -> Result<codex_account::CodexBatchImportPreview, String> {
    codex_account::get_codex_batch_import_preview(&session_id)
}

#[tauri::command]
pub async fn confirm_codex_batch_import(
    app: AppHandle,
    session_id: String,
    item_ids: Vec<String>,
    tags: Option<Vec<String>>,
) -> Result<codex_account::CodexBatchImportConfirmResult, String> {
    let progress_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        codex_account::confirm_codex_batch_import(
            &progress_app, &session_id, &item_ids, tags.as_deref().unwrap_or_default(),
        )
    })
    .await
    .map_err(|error| error.to_string())??;
    reactivate_imported_current_if_needed(&result.imported).await;
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(result)
}

/// 刷新单个账号配额
#[tauri::command]
pub async fn refresh_codex_quota(app: AppHandle, account_id: String) -> Result<CodexQuota, String> {
    // Box child Futures before awaiting them: boxing only the outer spawned IPC
    // task still constructs/moves its large inline state machine on the stack.
    // Keep the async command signature so Tauri uses its existing async wrapper.
    let result = Box::pin(codex_quota::refresh_account_quota(&account_id)).await;
    if result.is_ok() {
        Box::pin(run_codex_post_refresh_checks(&app)).await;
        let _ = crate::modules::tray::update_tray_menu(&app);
    }
    result
}

#[tauri::command]
pub async fn get_codex_reset_credits(
    account_id: String,
) -> Result<codex_quota::CodexResetCreditsSnapshot, String> {
    codex_quota::fetch_account_reset_credits(&account_id).await
}

#[tauri::command]
pub async fn refresh_codex_subscription_info(
    app: AppHandle,
    account_id: String,
) -> Result<CodexAccount, String> {
    let result = Box::pin(codex_quota::refresh_account_subscription_info(&account_id)).await;
    if result.is_ok() {
        let _ = crate::modules::tray::update_tray_menu(&app);
    }
    result
}

#[tauri::command]
pub async fn refresh_current_codex_quota(
    app: AppHandle,
    background: Option<bool>,
) -> Result<(), String> {
    let Some(account) = codex_account::get_current_account() else {
        return Err("未找到当前 Codex 账号".to_string());
    };
    if account.is_api_key_auth() {
        return Ok(());
    }
    if background.unwrap_or(false) && account.frozen {
        logger::log_info(&format!(
            "[Codex Freeze] 当前账号已静置，跳过自动额度刷新: account_id={}",
            account.id
        ));
        return Ok(());
    }
    // 分组策略「不刷新」：自动当前号刷新静默跳过
    let account_id = account.id.clone();
    let allowed = tauri::async_runtime::spawn_blocking(move || {
        codex_account::is_quota_refresh_enabled_for_account(&account_id)
    })
    .await
    .map_err(|error| error.to_string())?;
    if !allowed {
        logger::log_info(&format!(
            "[Codex Quota] 当前账号所属分组已关闭额度刷新，跳过: account_id={}",
            account.id
        ));
        return Ok(());
    }

    let result = if background.unwrap_or(false) {
        Box::pin(codex_quota::refresh_account_quota_background(&account.id)).await
    } else {
        Box::pin(codex_quota::refresh_account_quota(&account.id)).await
    };
    if result.is_ok() {
        Box::pin(run_codex_post_refresh_checks(&app)).await;
        let _ = crate::modules::tray::update_tray_menu(&app);
        Ok(())
    } else {
        Err(result
            .err()
            .unwrap_or_else(|| "刷新 Codex 配额失败".to_string()))
    }
}

/// 刷新所有账号配额
#[tauri::command]
pub async fn refresh_all_codex_quotas(app: AppHandle) -> Result<i32, String> {
    let results = Box::pin(codex_quota::refresh_all_quotas()).await?;
    let success_count = results.iter().filter(|(_, r)| r.is_ok()).count();
    if success_count > 0 {
        Box::pin(run_codex_post_refresh_checks(&app)).await;
    }
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

/// 按账号 ID 列表限流并发刷新配额（分组刷新 / 本地访问批量等）
/// 只在全部任务结束后做一次 tray / post-check，避免 N 次并发互踩。
///
/// `respect_group_quota_refresh` 缺省 true：跳过分组「不刷新」账号。
/// 显式「刷新分组」应传 false。
#[tauri::command]
pub async fn refresh_codex_quotas_batch(
    app: AppHandle,
    account_ids: Vec<String>,
    respect_group_quota_refresh: Option<bool>,
    background: Option<bool>,
) -> Result<i32, String> {
    let respect = respect_group_quota_refresh.unwrap_or(true);
    let results = if background.unwrap_or(false) {
        Box::pin(codex_quota::refresh_quotas_for_account_ids_in_background(
            &account_ids,
            respect,
        ))
        .await?
    } else {
        Box::pin(codex_quota::refresh_quotas_for_account_ids_with_options(
            &account_ids,
            respect,
        ))
        .await?
    };
    let success_count = results.iter().filter(|(_, r)| r.is_ok()).count();
    if success_count > 0 {
        Box::pin(run_codex_post_refresh_checks(&app)).await;
    }
    let _ = crate::modules::tray::update_tray_menu(&app);
    Ok(success_count as i32)
}

async fn save_codex_oauth_tokens(
    tokens: CodexTokens,
    reauth_account_id: Option<&str>,
    proxy_url: Option<String>,
) -> Result<CodexAccount, String> {
    let reauth_target = reauth_account_id.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    // 重新授权时账号已经存在：本次登录的出口可能是账号自身绑定或统一代理，
    // 两种都按原配置继续生效，授权流程不会借一次登录改写账号已有的代理绑定。
    let persisted_proxy = if reauth_target.is_some() {
        None
    } else {
        proxy_url
    };
    let selected_proxy = persisted_proxy.is_some();
    let account = if let Some(account_id) = reauth_target {
        codex_account::upsert_account_for_reauth(tokens, account_id)?
    } else if let Some(proxy_url) = persisted_proxy {
        codex_account::upsert_account_with_proxy(tokens, proxy_url)?
    } else {
        codex_account::upsert_account(tokens)?
    };

    // Only a newly authorized credential generation may receive its quota result.
    crate::modules::login_quota_refresh::schedule(
        crate::modules::login_quota_refresh::Login::Codex(account.token_generation),
        &account.id,
        false,
    );

    let loaded =
        codex_account::load_account(&account.id).ok_or_else(|| "账号保存后无法读取".to_string())?;
    if selected_proxy {
        let for_sidecar = loaded.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if codex_local_access::sync_sidecar_auth_file_for_account(&for_sidecar).is_err() {
                logger::log_warn(&format!(
                    "OAuth 账号代理同步到 API Service sidecar 失败: account_id={}",
                    for_sidecar.id
                ));
            }
            if codex_local_access::collection_contains_account(&for_sidecar.id) {
                codex_local_access::trigger_gateway_reload_in_background("OAuth 账号代理已更新");
            }
        });
    }
    if reauth_target.is_some() {
        if let Err(error) = codex_account::sync_bound_oauth_consumers_after_reauth(&loaded.id).await
        {
            logger::log_warn(&format!(
                "OAuth 重新授权后同步绑定消费者失败，保留已保存授权: account_id={}, error={}",
                loaded.id, error
            ));
        }
    }
    logger::log_info(&format!(
        "Codex OAuth 账号已保存: account_id={}, email={}",
        loaded.id, loaded.email
    ));
    Ok(loaded)
}

/// OAuth：开始登录（返回 loginId + authUrl）
///
/// `reauth_account_id` 只在未显式提供 `proxy_url` 时用于解析该账号的生效出口
/// （账号独立绑定 > 统一代理）；首次添加账号不传该参数。
#[tauri::command]
pub async fn codex_oauth_login_start(
    app_handle: AppHandle,
    proxy_url: Option<String>,
    reauth_account_id: Option<String>,
    queued: Option<bool>,
) -> Result<codex_oauth::CodexOAuthLoginStartResponse, String> {
    logger::log_info("Codex OAuth start 命令触发");
    let response =
        codex_oauth::start_oauth_login(app_handle, proxy_url, reauth_account_id, queued.unwrap_or(false)).await?;
    logger::log_info(&format!(
        "Codex OAuth start 命令成功: login_id={}",
        response.login_id
    ));
    Ok(response)
}

/// OAuth：使用官方设备授权流程（无本地回调端口）
#[tauri::command]
pub async fn codex_oauth_device_auth_start(
    app_handle: AppHandle,
    proxy_url: Option<String>,
    reauth_account_id: Option<String>,
) -> Result<codex_oauth::CodexDeviceAuthStartResponse, String> {
    logger::log_info("Codex OAuth device-auth 命令触发");
    codex_oauth::start_device_auth(app_handle, proxy_url, reauth_account_id).await
}

#[tauri::command]
pub fn codex_oauth_browser_proxy_supported() -> bool {
    codex_oauth::browser_proxy_supported()
}

#[test]
fn codex_webview_open_is_an_async_tauri_command() {
    // On Windows creating WebView2 in a synchronous Tauri command deadlocks the UI.
    fn check<F: std::future::Future<Output = Result<(), String>> + Send>(
        _: fn(AppHandle, String) -> F,
    ) {
    }
    check(codex_oauth_open_incognito_window);
}

/// OAuth：在内置无痕 WebView 中打开当前授权地址
#[tauri::command]
pub async fn codex_oauth_open_incognito_window(
    app_handle: AppHandle,
    auth_url: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_oauth::open_incognito_oauth_window(&app_handle, &auth_url)
    })
    .await
    .map_err(|_| {
        logger::log_warn("Codex OAuth WebView worker stopped before completing window creation");
        "CODEX_OAUTH_WINDOW_OPEN_FAILED".to_owned()
    })?
}

/// OAuth：使用系统浏览器无痕模式打开当前授权地址
#[tauri::command]
pub async fn codex_oauth_open_incognito_browser(auth_url: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || codex_oauth::open_incognito_oauth_browser(&auth_url))
        .await
        .map_err(|error| {
            logger::log_warn(&format!("Codex private browser worker failed: {error}"));
            "CODEX_PRIVATE_BROWSER_LAUNCH_FAILED".to_string()
        })?
}

#[tauri::command]
pub(crate) async fn codex_oauth_open_browser(login_id: String, browser_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || codex_oauth::open_oauth_browser(&login_id, &browser_id))
        .await
        .map_err(|_| "AUTHORIZATION_BROWSER_OPEN_FAILED")?
}

/// OAuth：浏览器授权完成后按 loginId 完成登录
#[tauri::command]
pub async fn codex_oauth_login_completed(
    login_id: String,
    reauth_account_id: Option<String>,
) -> Result<CodexAccount, String> {
    let started_at_ms = chrono::Utc::now().timestamp_millis();
    logger::log_info(&format!(
        "Codex OAuth completed 命令开始: login_id={}, started_at_ms={}",
        login_id, started_at_ms
    ));
    let completion = match codex_oauth::complete_oauth_login(&login_id, reauth_account_id.as_deref()).await {
        Ok(completion) => completion,
        Err(e) => {
            logger::log_error(&format!(
                "Codex OAuth completed 命令失败: login_id={}, duration_ms={}, error={}",
                login_id,
                chrono::Utc::now().timestamp_millis() - started_at_ms,
                e
            ));
            return Err(e);
        }
    };
    let account = save_codex_oauth_tokens(completion.tokens, reauth_account_id.as_deref(), completion.proxy_url).await?;
    logger::log_info(&format!(
        "Codex OAuth completed 命令成功: login_id={}, duration_ms={}, account_id={}, account_email={}",
        login_id,
        chrono::Utc::now().timestamp_millis() - started_at_ms,
        account.id,
        account.email
    ));
    Ok(account)
}

/// OAuth：按 loginId 取消登录（login_id 为空时取消当前流程）
#[tauri::command]
pub fn codex_oauth_login_cancel(
    app_handle: AppHandle,
    login_id: Option<String>,
    source: Option<String>,
) -> Result<(), String> {
    let source = match source.as_deref() {
        Some(value @ ("modal_closed" | "tab_changed" | "proxy_changed" | "stale_start"
            | "unmount" | "device_start" | "stale_device" | "device_cancel" | "queue")) => value,
        _ => "unknown",
    };
    let result = codex_oauth::cancel_oauth_flow_for(login_id.as_deref());
    let outcome = match &result {
        Ok(Some(_)) => "cancelled",
        Ok(None) => "absent",
        Err(_) => "failed",
    };
    logger::log_info(&format!("Codex OAuth cancel source={source} outcome={outcome}"));
    if let Some(cancelled_id) = result? {
        codex_oauth::close_oauth_window(&app_handle, &cancelled_id)?;
    }
    Ok(())
}

/// OAuth：手动提交回调链接（用于本地端口不可达时）
#[tauri::command]
pub fn codex_oauth_submit_callback_url(
    app_handle: AppHandle,
    login_id: String,
    callback_url: String,
) -> Result<(), String> {
    codex_oauth::submit_callback_url(login_id.as_str(), callback_url.as_str())?;
    let payload = serde_json::json!({ "loginId": login_id });
    let _ = app_handle.emit("codex-oauth-login-completed", payload.clone());
    let _ = app_handle.emit("ghcp-oauth-login-completed", payload);
    codex_oauth::close_oauth_window(&app_handle, &login_id)?;
    Ok(())
}

/// 通过 Token 添加账号
#[tauri::command]
pub async fn add_codex_account_with_token(
    id_token: String,
    access_token: String,
    refresh_token: Option<String>,
) -> Result<CodexAccount, String> {
    let tokens = CodexTokens {
        id_token,
        access_token,
        refresh_token,
    };

    let account = codex_account::upsert_account(tokens)?;

    // 刷新配额
    if let Err(e) = codex_quota::refresh_account_quota(&account.id).await {
        logger::log_error(&format!("刷新配额失败: {}", e));
    }

    codex_account::load_account(&account.id).ok_or_else(|| "账号保存后无法读取".to_string())
}

/// 通过 API Key 添加账号
#[tauri::command]
pub fn add_codex_account_with_api_key(
    api_key: String,
    api_base_url: Option<String>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<String>,
    api_provider_name: Option<String>,
    api_model_catalog: Option<Vec<String>>,
    api_sync_model_catalog_to_codex: Option<bool>,
    api_wire_api: Option<String>,
    api_supports_websockets: Option<bool>,
    api_supports_vision: Option<bool>,
    api_model_vision_support: Option<std::collections::HashMap<String, bool>>,
    api_vision_routing_model: Option<String>,
    account_name: Option<String>,
    api_model_context_windows: Option<std::collections::HashMap<String, i64>>,
    api_auth_scheme: Option<String>,
    api_responses_tools: Option<String>,
    api_model_audio_support: Option<std::collections::HashMap<String, bool>>,
) -> Result<CodexAccount, String> {
    let account = codex_account::upsert_api_key_account(
        api_key,
        api_base_url,
        api_provider_mode,
        api_provider_id,
        api_provider_name,
        api_model_catalog.unwrap_or_default(),
        api_sync_model_catalog_to_codex,
        api_wire_api,
        api_supports_websockets.unwrap_or(false),
        api_supports_vision.unwrap_or(false),
        api_model_vision_support.unwrap_or_default(),
        api_vision_routing_model,
        account_name,
        api_model_context_windows,
        api_auth_scheme.clone(),
        api_responses_tools.clone(),
        api_model_audio_support,
    )?;
    codex_account::load_account(&account.id).ok_or_else(|| "账号保存后无法读取".to_string())
}

#[tauri::command]
pub fn update_codex_account_name(account_id: String, name: String) -> Result<CodexAccount, String> {
    codex_account::update_account_name(&account_id, name)
}

#[tauri::command]
pub async fn use_codex_client_proxy_defaults(account_id: String) -> Result<CodexAccount, String> {
    if let Some(target) = crate::modules::codex_proxy_targets::desktop_target(&account_id).await? {
        crate::modules::codex_client_proxy::save(target.clone(), crate::modules::codex_client_proxy::Mode::ClientDefaults, None, None, None, std::collections::BTreeMap::new(), None).await?;
        return Ok(crate::modules::codex_client_proxy::target_view(&target).await?.account);
    }
    let account = crate::modules::codex_proxy_runtime::save_client_defaults(account_id).await?;
    let result = account.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if crate::modules::codex_local_access::sync_sidecar_auth_file_for_account(&account).is_err() {
            logger::log_warn("[CodexProxy] client-default setting saved; sidecar synchronization deferred");
        }
        if crate::modules::codex_local_access::collection_contains_account(&account.id) {
            crate::modules::codex_local_access::trigger_gateway_reload_in_background("更新账号出口代理");
        }
    }).await.map_err(|_| "PROXY_SAVE_FAILED")?;
    Ok(result)
}

#[tauri::command]
pub async fn update_codex_account_egress_proxy(
    account_id: String,
    egress_proxy_url: Option<String>,
    disabled: Option<bool>,
) -> Result<CodexAccount, String> {
    if let Some(target) = crate::modules::codex_proxy_targets::desktop_target(&account_id).await? {
        // Desktop settings are never synchronized into provider sidecar auth files.
        return crate::modules::codex_client_proxy::save_account_binding(target, egress_proxy_url, disabled.unwrap_or(false)).await;
    }
    let saved = crate::modules::codex_proxy_targets::save(account_id, egress_proxy_url, disabled.unwrap_or(false)).await?;
    tauri::async_runtime::spawn_blocking(move || {
    let account = saved;
    if codex_local_access::sync_sidecar_auth_file_for_account(&account).is_err() {
        logger::log_warn(&format!(
            "同步账号出口代理到 API Service sidecar 失败: account_id={}",
            account.id
        ));
    }
    if codex_local_access::collection_contains_account(&account.id) {
        codex_local_access::trigger_gateway_reload_in_background("更新账号出口代理");
    }
    Ok(account)
    }).await.map_err(|_| "PROXY_SAVE_FAILED".to_string())?
}

#[tauri::command]
pub async fn test_codex_account_egress_proxy(
    account_id: String,
    request_id: String,
    proxy_url: Option<String>,
) -> Result<crate::modules::codex_proxy_probe::ProxyProbeResult, String> {
    let id = crate::modules::codex_proxy_targets::runtime_id(&account_id).await?;
    crate::modules::codex_proxy_probe::probe(id, request_id, proxy_url).await
}

#[tauri::command]
pub async fn cancel_codex_account_egress_proxy(account_id: String, request_id: String) -> Result<(), String> {
    let id = crate::modules::codex_proxy_targets::runtime_id(&account_id).await?;
    crate::modules::codex_proxy_probe::cancel(&id, &request_id)
}

#[tauri::command]
pub async fn measure_codex_account_proxy_latency(account_id: String) -> Result<crate::modules::codex_proxy_runtime::RuntimeStatus, String> {
    crate::modules::codex_proxy_targets::status(&account_id, true).await
}

#[tauri::command]
pub async fn get_codex_account_proxy_status(account_id: String) -> Result<crate::modules::codex_proxy_runtime::RuntimeStatus, String> {
    crate::modules::codex_proxy_targets::status(&account_id, false).await
}

#[tauri::command]
pub async fn restore_codex_account_proxy_entry(account_id: String) -> Result<(), String> {
    let id = crate::modules::codex_proxy_targets::runtime_id(&account_id).await?;
    crate::modules::codex_proxy_desktop_router::restore_account_entry(&id).await
}

/// 通过 Grok 平台账号添加 Codex 供应商账号。
///
/// 账号自身不保存上游 API Key：运行态使用绑定的 Grok 平台账号 OAuth 令牌。
#[tauri::command]
pub fn add_codex_account_from_grok(
    grok_account_id: String,
    api_model_catalog: Option<Vec<String>>,
    account_name: Option<String>,
) -> Result<CodexAccount, String> {
    let grok_id = grok_account_id.trim();
    if grok_id.is_empty() {
        return Err("请选择要绑定的 Grok 账号".to_string());
    }
    let grok_account = grok_account::load_account(grok_id)
        .ok_or_else(|| "Grok 账号不存在，请先在 Grok 页面登录".to_string())?;
    let account = codex_account::upsert_grok_provider_account(
        &grok_account.id,
        &grok_account.email,
        api_model_catalog,
        account_name,
    )?;
    codex_account::load_account(&account.id).ok_or_else(|| "账号保存后无法读取".to_string())
}

#[tauri::command]
pub fn add_codex_account_from_zcode(
    zcode_account_id: String,
    account_name: Option<String>,
) -> Result<CodexAccount, String> {
    let account = codex_account::upsert_zcode_provider_account(
        &zcode_account_id,
        account_name,
    )?;
    codex_account::load_account(&account.id)
        .ok_or_else(|| "账号保存后无法读取".to_string())
}

#[tauri::command]
pub async fn update_codex_api_key_credentials(
    account_id: String,
    api_key: String,
    api_base_url: Option<String>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<String>,
    api_provider_name: Option<String>,
    api_model_catalog: Option<Vec<String>>,
    api_sync_model_catalog_to_codex: Option<bool>,
    api_wire_api: Option<String>,
    api_supports_websockets: Option<bool>,
    api_supports_vision: Option<bool>,
    api_model_vision_support: Option<std::collections::HashMap<String, bool>>,
    api_vision_routing_model: Option<String>,
    account_name: Option<String>,
    api_model_context_windows: Option<std::collections::HashMap<String, i64>>,
    api_auth_scheme: Option<String>,
    api_responses_tools: Option<String>,
    api_model_audio_support: Option<std::collections::HashMap<String, bool>>,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || codex_account::update_api_key_credentials(
        &account_id,
        api_key,
        api_base_url,
        api_provider_mode,
        api_provider_id,
        api_provider_name,
        api_model_catalog.unwrap_or_default(),
        api_sync_model_catalog_to_codex,
        api_wire_api,
        api_supports_websockets.unwrap_or(false),
        api_supports_vision.unwrap_or(false),
        api_model_vision_support.unwrap_or_default(),
        api_vision_routing_model,
        account_name,
        api_model_context_windows,
        api_auth_scheme.clone(),
        api_responses_tools.clone(),
        api_model_audio_support,
    ))
    .await.map_err(|error| format!("更新 API Key 任务失败: {}", error))?
}

#[tauri::command]
pub async fn sync_codex_api_key_provider_accounts(
    account_ids: Vec<String>,
    api_base_url: Option<String>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<String>,
    api_provider_name: Option<String>,
    api_model_catalog: Option<Vec<String>>,
    api_wire_api: Option<String>,
    api_supports_websockets: Option<bool>,
    api_supports_vision: Option<bool>,
    api_model_vision_support: Option<std::collections::HashMap<String, bool>>,
    api_vision_routing_model: Option<String>,
    api_model_context_windows: Option<std::collections::HashMap<String, i64>>,
    api_auth_scheme: Option<String>,
    api_responses_tools: Option<String>,
    api_model_audio_support: Option<std::collections::HashMap<String, bool>>,
) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::sync_api_key_provider_accounts(
            account_ids,
            api_base_url,
            api_provider_mode,
            api_provider_id,
            api_provider_name,
            api_model_catalog.unwrap_or_default(),
            api_wire_api,
            api_supports_websockets.unwrap_or(false),
            api_supports_vision.unwrap_or(false),
            api_model_vision_support.unwrap_or_default(),
            api_vision_routing_model,
            api_model_context_windows,
            api_auth_scheme.clone(),
            api_responses_tools.clone(),
            api_model_audio_support,
        )
    })
    .await
    .map_err(|error| format!("同步 Codex 供应商账号快照任务失败: {}", error))?
}

#[tauri::command]
pub async fn update_codex_api_key_bound_oauth_account(
    account_id: String,
    bound_oauth_account_id: Option<String>,
) -> Result<CodexAccount, String> {
    codex_account::update_api_key_bound_oauth_account(&account_id, bound_oauth_account_id).await
}

#[tauri::command]
pub async fn update_codex_account_tags(
    account_id: String,
    tags: Vec<String>,
) -> Result<CodexAccount, String> {
    codex_account::update_account_tags(&account_id, tags)
}

#[tauri::command]
pub async fn update_codex_account_alias(
    account_id: String,
    alias: String,
    only_if_missing: Option<bool>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::update_account_alias(&account_id, &alias, only_if_missing == Some(true))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn update_codex_account_pinned(
    account_id: String,
    pinned: bool,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::update_account_pinned(&account_id, pinned)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn update_codex_account_frozen(
    account_id: String,
    frozen: bool,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::update_account_frozen(&account_id, frozen)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn update_codex_account_instance_access(
    account_id: String,
    access_mode: Option<String>,
    startup_model: Option<String>,
    image_generation_account_ids: Option<Vec<String>>,
    image_generation_account_models: Option<std::collections::HashMap<String, String>>,
) -> Result<CodexAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codex_account::update_account_instance_access_with_image_models(
            &account_id,
            access_mode,
            startup_model,
            image_generation_account_ids,
            image_generation_account_models,
        )
    })
    .await
    .map_err(|error| format!("保存 DeepSeek 接入方式失败: {}", error))?
}

#[tauri::command]
pub async fn update_codex_account_api_model_mappings(
    account_id: String,
    mappings: Vec<CodexApiModelMapping>,
    api_model_context_windows: Option<std::collections::HashMap<String, i64>>,
) -> Result<CodexAccount, String> {
    let account = tauri::async_runtime::spawn_blocking(move || {
        codex_account::update_account_api_model_mappings(
            &account_id,
            mappings,
            api_model_context_windows,
        )
    })
    .await
    .map_err(|error| format!("保存模型映射失败: {}", error))??;
    if codex_local_access::collection_contains_account(&account.id) {
        codex_local_access::trigger_gateway_reload_in_background("保存账号模型映射");
    }
    Ok(account)
}

#[tauri::command]
pub async fn update_codex_account_note(
    account_id: String,
    switch_thresholds: Option<codex_account::SwitchThresholdUpdate>,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
    chatgpt_account_id: Option<String>,
) -> Result<CodexAccount, String> {
    codex_account::update_account_note(
        &account_id,
        codex_account::CodexAccountNoteUpdate {
            note,
            two_factor_secret,
            account_password,
            phone_number,
            mail_url,
        },
        chatgpt_account_id,
        switch_thresholds,
    )
}

#[tauri::command]
pub async fn create_pending_codex_oauth_account(
    email: String,
    note: Option<String>,
    two_factor_secret: Option<String>,
    account_password: Option<String>,
    phone_number: Option<String>,
    mail_url: Option<String>,
) -> Result<CodexAccount, String> {
    codex_account::create_pending_oauth_account(
        email,
        codex_account::CodexAccountNoteUpdate {
            note,
            two_factor_secret,
            account_password,
            phone_number,
            mail_url,
        },
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexMailPreviewFetchResult {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: String,
    pub truncated: bool,
}

#[tauri::command]
pub async fn fetch_codex_account_note_mail_url(
    mail_url: String,
) -> Result<CodexMailPreviewFetchResult, String> {
    let mail_url = mail_url.trim();
    if mail_url.is_empty() {
        return Err("MAIL_URL_EMPTY".to_string());
    }
    let parsed = reqwest::Url::parse(mail_url).map_err(|_| "MAIL_URL_INVALID".to_string())?;
    super::account::validate_mail_preview_url(&parsed)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("CockpitTools-MailPreview/1.0")
        .build()
        .map_err(|e| format!("MAIL_PREVIEW_CLIENT_FAILED: {}", e.without_url()))?;
    let response = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| format!("MAIL_PREVIEW_REQUEST_FAILED: {}", e.without_url()))?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string());
    if !status.is_success() {
        return Err(format!("MAIL_PREVIEW_HTTP_FAILED:{}", status.as_u16()));
    }
    let (body, truncated) =
        super::account::read_mail_preview_body_bounded(response, CODEX_MAIL_PREVIEW_MAX_BYTES)
            .await?;

    Ok(CodexMailPreviewFetchResult {
        status: status.as_u16(),
        content_type,
        body,
        truncated,
    })
}

/// 检查 Codex OAuth 端口是否被占用
#[tauri::command]
pub fn is_codex_oauth_port_in_use() -> Result<bool, String> {
    let port = codex_oauth::get_callback_port();
    process::is_port_in_use(port)
}

/// 关闭占用 Codex OAuth 端口的进程
#[tauri::command]
pub fn close_codex_oauth_port() -> Result<u32, String> {
    let port = codex_oauth::get_callback_port();
    let killed = process::kill_port_processes(port)?;
    Ok(killed as u32)
}

#[tauri::command]
pub fn codex_wakeup_get_cli_status() -> Result<codex_wakeup::CodexCliStatus, String> {
    Ok(codex_wakeup::wakeup_runtime_status())
}

#[tauri::command]
pub fn codex_wakeup_update_runtime_config(
    codex_cli_path: Option<String>,
    node_path: Option<String>,
) -> Result<codex_wakeup::CodexCliStatus, String> {
    codex_wakeup::save_runtime_config(&codex_wakeup::CodexWakeupRuntimeConfig {
        codex_cli_path,
        node_path,
    })?;
    Ok(codex_wakeup::wakeup_runtime_status())
}

#[tauri::command]
pub async fn codex_wakeup_get_overview() -> Result<codex_wakeup::CodexWakeupOverview, String> {
    codex_wakeup::run_state_task(codex_wakeup::load_overview).await
}

#[tauri::command]
pub async fn codex_wakeup_get_state() -> Result<codex_wakeup::CodexWakeupState, String> {
    codex_wakeup::run_state_task(codex_wakeup::load_state).await
}

#[tauri::command]
pub async fn codex_wakeup_get_pool_accounts() -> Result<Vec<String>, String> {
    codex_wakeup::run_state_task(codex_wakeup::resolve_pool_wakeup_account_ids).await
}

#[tauri::command]
pub async fn codex_wakeup_save_state(
    enabled: bool,
    tasks: Vec<codex_wakeup::CodexWakeupTask>,
    model_presets: Vec<codex_wakeup::CodexWakeupModelPreset>,
    model_preset_migrations: Vec<String>,
) -> Result<codex_wakeup::CodexWakeupState, String> {
    codex_wakeup::run_state_task(move || {
        codex_wakeup::save_state(&codex_wakeup::CodexWakeupState {
            enabled,
            tasks,
            model_presets,
            model_preset_migrations,
        })
    }).await
}

#[tauri::command]
pub async fn codex_wakeup_load_history(
    retry: Option<bool>,
) -> Result<
    crate::modules::wakeup_history_store::HistoryRead<codex_wakeup::CodexWakeupHistoryItem>,
    String,
> {
    tauri::async_runtime::spawn_blocking(move || codex_wakeup::load_history(retry.unwrap_or(false)))
        .await
        .map_err(|error| format!("Codex 唤醒历史任务失败: {error}"))?
}

#[tauri::command]
pub async fn codex_wakeup_clear_history() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(codex_wakeup::clear_history)
        .await
        .map_err(|error| format!("Codex 唤醒历史任务失败: {error}"))?
}

#[tauri::command]
pub fn codex_wakeup_cancel_scope(cancel_scope_id: String) -> Result<(), String> {
    codex_wakeup::cancel_wakeup_scope(&cancel_scope_id)
}

#[tauri::command]
pub fn codex_wakeup_release_scope(cancel_scope_id: String) -> Result<(), String> {
    codex_wakeup::release_wakeup_scope(&cancel_scope_id)
}

#[tauri::command]
pub async fn codex_wakeup_test(
    app: AppHandle,
    account_ids: Vec<String>,
    prompt: Option<String>,
    model: Option<String>,
    model_display_name: Option<String>,
    model_reasoning_effort: Option<String>,
    run_id: Option<String>,
    cancel_scope_id: Option<String>,
) -> Result<codex_wakeup::CodexWakeupBatchResult, String> {
    Box::pin(codex_wakeup::run_batch(
        Some(&app),
        account_ids,
        prompt,
        codex_wakeup::CodexWakeupExecutionConfig {
            model,
            model_display_name,
            model_reasoning_effort,
        },
        codex_wakeup::TaskRunContext {
            session_task: None,
            stagger_claim_id: None,
            trigger_type: "test".to_string(),
            task_id: None,
            task_name: None,
        },
        run_id,
        cancel_scope_id.as_deref(),
    ))
    .await
}

#[tauri::command]
pub fn codex_wakeup_pending_confirmations() -> Result<Vec<crate::modules::codex_wakeup_confirmation::ConfirmationRequest>, String> {
    crate::modules::codex_wakeup_confirmation::list_pending()
}

#[tauri::command]
pub fn codex_wakeup_respond_confirmation(request_id: String, approved: bool) -> Result<(), String> {
    crate::modules::codex_wakeup_confirmation::respond(&request_id, approved)
}

#[tauri::command]
pub async fn codex_wakeup_cancel_stagger_round(
    task_id: String,
) -> Result<codex_wakeup::CodexWakeupState, String> {
    codex_wakeup::run_state_task(move || codex_wakeup::cancel_stagger_round(&task_id)).await
}

#[tauri::command]
pub async fn codex_wakeup_run_task(
    app: AppHandle,
    task_id: String,
    run_id: Option<String>,
) -> Result<codex_wakeup::CodexWakeupBatchResult, String> {
    Box::pin(codex_wakeup_scheduler::run_task_now(
        Some(&app),
        &task_id,
        "manual_task",
        run_id,
    ))
    .await
}

#[tauri::command]
pub async fn codex_wakeup_run_enabled_tasks(
    app: AppHandle,
    trigger_type: Option<String>,
) -> Result<u32, String> {
    let trigger = trigger_type.unwrap_or_else(|| "startup".to_string());
    Box::pin(codex_wakeup_scheduler::run_enabled_tasks_now(
        Some(&app),
        &trigger,
    ))
    .await
}

/// 启动时根据配置自动恢复可见模型目录与代理接管状态
#[tauri::command]
pub async fn restore_codex_active_takeover_if_enabled() -> Result<bool, String> {
    let cfg = config::get_user_config();
    if !cfg.codex_auto_restore_takeover_on_launch {
        return Ok(false);
    }
    crate::modules::codex_model_catalog::initialize().await;
    let base_dir = codex_account::get_codex_home();
    let reapply_catalog_result =
        codex_account::reapply_experimental_model_policy_if_enabled(&base_dir)?;
    logger::log_info(&format!(
        "[Codex Auto-Restore] restore_codex_active_takeover_if_enabled executed: reapply_catalog={}",
        reapply_catalog_result
    ));
    Ok(reapply_catalog_result)
}

/// Read live CLI model/effort metadata only; never starts a model prompt.
#[tauri::command]
pub async fn codex_acp_preview(platform: codex_local_access::AcpLaunchPlatform, source_id: String, instance_id: String) -> Result<codex_local_access::AcpLaunchPreview, String> {
    codex_local_access::acp_preview(platform, source_id, instance_id).await
}

#[tauri::command]
pub async fn codex_refresh_acp_models(platform: codex_local_access::AcpLaunchPlatform, source_id: String) -> Result<Vec<crate::models::codex_local_access::AcpPoolModel>, String> {
    codex_local_access::refresh_acp_models(platform, source_id).await
}

#[tauri::command]
pub async fn codex_save_acp_launch(platform: codex_local_access::AcpLaunchPlatform, source_id: String, instance_id: String, settings: codex_local_access::AcpLaunchSettings, launch_cli: bool) -> Result<CodexAccount, String> {
    codex_local_access::save_acp_launch(platform, source_id, instance_id, settings, launch_cli).await
}

// ─── Codex 账号分组持久化 ────────────────────────────────────────────
