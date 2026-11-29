// One bounded queue and one thread. No per-request tasks wait on the SQLite
// mutex. Persistent storage failures retain the current batch, stop admission,
// and back off visibly; producers have a bounded async wait and explicit error.
const USAGE_WRITER_CAPACITY: usize = 256;
const USAGE_WRITER_ROW_BYTES: usize = 128 * 1024;
const USAGE_WRITER_BATCH_ROWS: usize = 8;
const USAGE_WRITER_BATCH_BYTES: usize = 512 * 1024;
const USAGE_WRITER_BATCH_TIME: Duration = Duration::from_millis(25);
static USAGE_WRITER_FAILED: AtomicBool = AtomicBool::new(false);
static USAGE_IN_FLIGHT: std::sync::LazyLock<Arc<Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(Semaphore::new(USAGE_WRITER_CAPACITY)));

fn notify_account_window_usage_committed() {
    static PENDING: AtomicBool = AtomicBool::new(false);
    let Some(app) = crate::get_app_handle().cloned() else {
        return;
    };
    if PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        // Allow a newer commit to schedule its own notification before emitting.
        PENDING.store(false, Ordering::Release);
        let _ = app.emit("codex-local-access-usage-committed", ());
        schedule_monthly_token_alert_check();
    });
}

struct UsageCallerPermit {
    _storage: OwnedSemaphorePermit,
    _key: Option<Arc<dyn Send + Sync>>,
}
fn usage_caller_permit(
    key: Option<Arc<dyn Send + Sync>>,
) -> Result<Arc<dyn Send + Sync>, native_contract::ServiceError> {
    let storage = USAGE_IN_FLIGHT.clone().try_acquire_owned().map_err(|_| {
        native_error(
            503,
            "usage_storage_busy",
            "Too many in-flight requests; retry later",
        )
    })?;
    Ok(Arc::new(UsageCallerPermit {
        _storage: storage,
        _key: key,
    }))
}

#[derive(Debug)]
struct UsageLogWrite {
    event: CodexLocalAccessUsageEvent,
    epoch: u64,
    bytes: usize,
    official: Option<String>,
}

// Count encoded bytes without allocating another copy of the event. Stop at
// 128 KiB even for one pathological string; never parse request payload JSON.
fn usage_log_encoded_bytes(event: &CodexLocalAccessUsageEvent) -> Result<usize, String> {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > USAGE_WRITER_ROW_BYTES.saturating_sub(self.0) {
                return Err(std::io::Error::other(
                    "usage event exceeds 128 KiB writer limit",
                ));
            }
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Counter(0);
    serde_json::to_writer(&mut counter, event).map_err(|e| e.to_string())?;
    if let Some(detail) = &event.rejection_diagnostics {
        serde_json::to_writer(&mut counter, detail).map_err(|e| e.to_string())?;
    }
    Ok(counter.0)
}

fn usage_log_sender() -> Option<&'static tokio::sync::mpsc::Sender<UsageLogWrite>> {
    static SENDER: OnceLock<Option<tokio::sync::mpsc::Sender<UsageLogWrite>>> = OnceLock::new();
    SENDER
        .get_or_init(|| {
            let (sender, receiver) = tokio::sync::mpsc::channel(USAGE_WRITER_CAPACITY);
            match std::thread::Builder::new()
                .name("codex-usage-writer".into())
                .spawn(move || run_usage_log_writer(receiver))
            {
                Ok(_) => Some(sender),
                Err(error) => {
                    USAGE_WRITER_FAILED.store(true, Ordering::Release);
                    logger::log_codex_api_warn(&format!("Usage writer unavailable: {error}"));
                    None
                }
            }
        })
        .as_ref()
}

fn usage_log_admission() -> Result<(), native_contract::ServiceError> {
    if USAGE_WRITER_FAILED.load(Ordering::Acquire)
        || usage_log_sender().is_none_or(|sender| sender.capacity() == 0)
    {
        return Err(native_error(
            503,
            "usage_storage_busy",
            "Usage storage is busy; retry later",
        ));
    }
    Ok(())
}

async fn queue_local_access_usage_event(event: CodexLocalAccessUsageEvent) -> Result<(), String> {
    let result = async {
        let epoch = REQUEST_LOG_WRITE_EPOCH.load(Ordering::Acquire);
        if event.local_rejection
            && event.timestamp <= REQUEST_LOG_RECORDS_CLEARED_BEFORE.load(Ordering::Acquire)
        {
            return Ok(());
        }
        if event.rejection_diagnostics.is_some() {
            // Reuse the existing periodic retention worker. Pruning is optional
            // maintenance, never part of a usage batch's 25 ms SQL budget.
            let _ = request_diagnostics_writer();
        }
        let bytes = usage_log_encoded_bytes(&event)?;
        let sender = usage_log_sender().ok_or("usage writer unavailable")?;
        let write = UsageLogWrite {
            event,
            bytes,
            epoch,
            official: None,
        };
        tokio::time::timeout(Duration::from_secs(2), sender.send(write))
            .await
            .map_err(|_| "usage writer queue timed out")?
            .map_err(|_| "usage writer closed")?;
        Ok(())
    }
    .await;
    if let Err(error) = &result {
        logger::log_codex_api_warn(&format!("请求日志未入队: {error}"));
    }
    result
}

fn write_usage_log_batch(
    conn: &Connection,
    batch: &[UsageLogWrite],
    epoch: u64,
) -> Result<usize, String> {
    write_usage_log_batch_limited(
        conn, batch, epoch, USAGE_WRITER_BATCH_ROWS, &AtomicBool::new(false),
    )
}

fn write_usage_log_batch_limited(
    conn: &Connection,
    batch: &[UsageLogWrite],
    epoch: u64,
    limit: usize,
    budget_expired: &AtomicBool,
) -> Result<usize, String> {
    ensure_remote_analytics_schema(conn).map_err(|e| e.to_string())?;
    with_request_log_sql_budget_status(conn, USAGE_WRITER_BATCH_TIME, budget_expired, || {
        let start = Instant::now();
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut count = 0;
        for write in batch.iter().take(limit) {
            if count > 0 && start.elapsed() >= USAGE_WRITER_BATCH_TIME {
                break;
            }
            if write.epoch == epoch {
                insert_live_usage_event_in_transaction(
                    &tx,
                    &write.event,
                    write.official.as_deref(),
                )?;
                // SQLite can roll back the transaction on interruption even
                // when an optional summary refresh reports only a warning.
                // Stop before another row could be written in autocommit mode.
                if conn.is_autocommit() {
                    return Err("Usage transaction interrupted; retry batch".into());
                }
            }
            count += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        REMOTE_ANALYTICS_REVISION.fetch_add(1, Ordering::AcqRel);
        Ok(count)
    })
}

fn run_usage_log_writer(mut receiver: tokio::sync::mpsc::Receiver<UsageLogWrite>) {
    let mut batch = Vec::with_capacity(USAGE_WRITER_BATCH_ROWS);
    let mut pending = None;
    let mut conn = None;
    let mut failures = 0_u32;
    let mut row_limit = USAGE_WRITER_BATCH_ROWS;
    loop {
        if batch.is_empty() {
            let first = pending.take().or_else(|| receiver.blocking_recv());
            let Some(first) = first else {
                return;
            };
            let mut bytes = first.bytes;
            batch.push(first);
            while batch.len() < USAGE_WRITER_BATCH_ROWS {
                let Ok(next) = receiver.try_recv() else {
                    break;
                };
                if bytes + next.bytes > USAGE_WRITER_BATCH_BYTES {
                    pending = Some(next);
                    break;
                }
                bytes += next.bytes;
                batch.push(next);
            }
            // Optional account snapshots are resolved once, outside every DB
            // transaction and lock. Retries reuse the captured value.
            for write in &mut batch {
                write.official = official_stats_account_id(&write.event.account_id);
            }
        }
        let budget_expired = AtomicBool::new(false);
        let result = (|| -> Result<Option<(usize, bool)>, String> {
            let Ok(_guard) = local_access_logs_db_write_lock().try_lock() else {
                return Ok(None);
            };
            if conn.is_none() {
                let opened = open_local_access_logs_db_with_schema_unlocked(true)?;
                opened
                    .busy_timeout(Duration::from_millis(10))
                    .map_err(|e| e.to_string())?;
                conn = Some(opened);
            }
            let epoch = REQUEST_LOG_WRITE_EPOCH.load(Ordering::Acquire);
            let count = write_usage_log_batch_limited(
                conn.as_ref().unwrap(),
                &batch,
                epoch,
                row_limit,
                &budget_expired,
            )?;
            let has_account_usage = batch[..count].iter().any(|write| {
                write.epoch == epoch
                    && !write.event.local_rejection
                    && !write.event.account_id.is_empty()
            });
            Ok(Some((count, has_account_usage)))
        })();
        match result {
            Ok(Some((count, has_account_usage))) => {
                if has_account_usage {
                    notify_account_window_usage_committed();
                }
                if USAGE_WRITER_FAILED.swap(false, Ordering::AcqRel) {
                    logger::log_codex_api_info("请求日志写入已恢复");
                }
                failures = 0;
                row_limit = USAGE_WRITER_BATCH_ROWS;
                batch.drain(..count);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                failures = failures.saturating_add(1);
                row_limit = (row_limit / 2).max(1);
                let budget_expired = budget_expired.load(Ordering::Relaxed);
                if !budget_expired {
                    USAGE_WRITER_FAILED.store(true, Ordering::Release);
                }
                let admission_paused = USAGE_WRITER_FAILED.load(Ordering::Acquire);
                logger::log_codex_api_warn(&format!(
                    "请求日志批次保留待重试: attempt={failures}, budget_expired={budget_expired}, admission_paused={admission_paused}, error={error}"
                ));
                // An interrupted budget retains the batch. Queue capacity
                // provides backpressure while short, smaller writes retry.
                std::thread::sleep(if admission_paused && failures >= 3 {
                    Duration::from_secs(30)
                } else {
                    Duration::from_millis(100 * u64::from(failures.min(3)))
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "codex_local_access_usage_writer_tests.rs"]
mod usage_writer_tests;
