use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn enabled_settings() -> Settings {
    Settings {
        enabled: true,
        ..Settings::default()
    }
}

fn signal() -> (watch::Sender<bool>, StopSignal) {
    let (tx, rx) = watch::channel(false);
    (tx, StopSignal(rx))
}

#[tokio::test]
async fn boundary_disable_and_update_are_independent_from_admitted_requests() {
    let q = Queue::new(Settings::default());
    let (_tx, stop) = signal();
    assert!(q.admit(125 * MIB, stop.clone()).await.unwrap().is_none());
    assert_eq!(q.status().admitted, 0);
    q.enable_for_test();
    assert!(q.admit(20 * MIB - 1, stop.clone()).await.unwrap().is_none());
    let lease = q.admit(20 * MIB, stop.clone()).await.unwrap().unwrap();
    assert_eq!(q.status().settings.unwrap().recovery_seconds, 60);
    q.configure(Settings::default());
    assert!(q.admit(125 * MIB, stop.clone()).await.unwrap().is_none());
    assert_eq!(q.status().preparing, 1);
    q.configure(Settings {
        threshold_mib: 64,
        max_parallel: 1,
        ..enabled_settings()
    });
    assert!(q.admit(63 * MIB, stop.clone()).await.unwrap().is_none());
    drop(lease);
    let next = q.admit(64 * MIB, stop).await.unwrap().unwrap();
    assert_eq!((q.status().limit, q.status().admitted), (1, 2));
    drop(next);
    assert_eq!(q.status().preparing, 0);
}

#[tokio::test(start_paused = true)]
async fn ready_queue_is_fifo_and_failed_readmission_never_claims_unsent() {
    let settings = Settings {
        max_parallel: 1,
        ..enabled_settings()
    };
    let q = Queue::new(settings);
    let (_tx, stop) = signal();
    let send = |stage| q.reserve(50 * MIB, stop.clone(), stage, settings.wait());
    let first = send(Stage::FirstSend).await.unwrap();
    let mut second = Box::pin(send(Stage::FirstSend));
    let mut retry = Box::pin(send(Stage::Retry));
    assert!(futures_util::poll!(&mut second).is_pending());
    assert!(futures_util::poll!(&mut retry).is_pending());
    first.finish(false, false);
    assert!(futures_util::poll!(&mut retry).is_pending());
    let active = second.await.unwrap();
    assert_eq!(q.status().waiting, 1);
    let full = q
        .reserve(
            MAX_PENDING_BYTES,
            stop.clone(),
            Stage::Retry,
            settings.wait(),
        )
        .await
        .err()
        .unwrap();
    assert_eq!(full.code, "large_upload_retry_busy");
    assert!(!full.upstream_not_sent);
    drop(active);
    retry.await.unwrap().finish(true, false);
    assert_eq!((q.status().waiting, q.status().active), (0, 0));
}

#[tokio::test(start_paused = true)]
async fn retry_with_only_account_permit_can_send_while_next_request_prepares() {
    let settings = Settings {
        max_parallel: 1,
        ..enabled_settings()
    };
    let q = Queue::new(settings);
    let (_tx, stop) = signal();
    let mut first = Upload {
        bytes: 50 * MIB,
        retained_by: None,
        remaining_wait: settings.wait(),
        policy: None,
        preparation: q.admit(50 * MIB, stop.clone()).await.unwrap(),
    };
    let (wire, _) = first
        .reserve_send(&q, stop.clone(), Deadline::NONE)
        .await
        .unwrap();
    first.start_send();
    let mut second = Box::pin(q.admit(50 * MIB, stop.clone()));
    assert!(futures_util::poll!(&mut second).is_pending());
    wire.finish(false, false);
    // B now needs the account still owned by A. A must not need B's permit.
    let preparing = second.await.unwrap().unwrap();
    let before = Instant::now();
    let (wire, _) = first
        .reserve_send(&q, stop.clone(), Deadline::NONE)
        .await
        .unwrap();
    first.start_send();
    assert_eq!(Instant::now(), before);
    assert_eq!((q.status().preparing, q.status().active), (1, 1));
    let mut b = Upload {
        bytes: 50 * MIB,
        retained_by: None,
        remaining_wait: settings.wait(),
        policy: None,
        preparation: Some(preparing),
    };
    let mut ready = Box::pin(b.reserve_send(&q, stop.clone(), Deadline::NONE));
    assert!(futures_util::poll!(&mut ready).is_pending());
    wire.finish(true, false);
    let (wire, _) = ready.await.unwrap();
    b.start_send();
    wire.finish(true, false);
    assert_eq!(q.counters(), (0, 0, 3));
    assert_eq!(q.status().preparing, 0);
}

#[tokio::test(start_paused = true)]
async fn shorter_total_deadline_interrupts_each_wait_and_removes_its_ticket() {
    let settings = Settings {
        max_parallel: 1,
        ..enabled_settings()
    };
    let q = Queue::new(settings);
    let (_tx, stop) = signal();
    let _guard = q
        .reserve(50 * MIB, stop.clone(), Stage::FirstSend, settings.wait())
        .await
        .unwrap();
    let before = Instant::now();
    let total = Deadline::after(Duration::from_secs(2));
    let error = Upload::prepare(&q, 50 * MIB, settings, stop.clone(), total)
        .await
        .err()
        .unwrap();
    assert_eq!(error.code, "large_upload_queue_timeout");
    assert_eq!(error.status, 504);
    assert!(super::super::delivery::no_automatic_retry(error.code));
    assert!(error.upstream_not_sent);
    assert_eq!(before.elapsed(), Duration::from_secs(2));
    assert_eq!(q.lock().bytes, 0);
    let mut retry = Upload {
        bytes: 50 * MIB,
        retained_by: None,
        remaining_wait: settings.wait(),
        policy: None,
        preparation: None,
    };
    let total = Deadline::after(Duration::from_secs(1));
    let error = retry.reserve_send(&q, stop, total).await.err().unwrap();
    assert_eq!(error.code, "upstream_total_timeout");
    assert!(!error.upstream_not_sent);
    assert_eq!(before.elapsed(), Duration::from_secs(3));
    assert_eq!(q.status().waiting, 0);
    assert_eq!(q.lock().bytes, 0);
}

#[tokio::test(start_paused = true)]
async fn fifo_cancel_head_and_middle_stop_timeout_and_release() {
    let q = Queue::new(Settings {
        max_parallel: 1,
        wait_seconds: 30,
        ..enabled_settings()
    });
    let (tx, stop) = signal();
    let first = q.admit(21 * MIB, stop.clone()).await.unwrap().unwrap();
    let mut tasks = VecDeque::new();
    for i in 0..5 {
        let q = q.clone();
        let signal = stop.clone();
        tasks.push_back(tokio::spawn(async move {
            let permit = q.admit((40 + i) * MIB, signal).await;
            (i, permit)
        }));
        tokio::task::yield_now().await;
    }
    assert_eq!(q.status().waiting, 5);
    for idx in [2usize, 0] {
        let t = tasks.remove(idx).unwrap();
        t.abort();
        assert!(t.await.is_err());
    }
    assert_eq!(q.status().waiting, 3);
    assert!(q.admit(10 * MIB, stop.clone()).await.unwrap().is_none());
    drop(first);
    let (n, g) = tasks.pop_front().unwrap().await.unwrap();
    assert_eq!(n, 1);
    drop(g.unwrap().unwrap());
    let (n, g) = tasks.pop_front().unwrap().await.unwrap();
    assert_eq!(n, 3);
    let guard = g.unwrap().unwrap();
    tokio::time::advance(Duration::from_secs(31)).await;
    let err = tasks.pop_front().unwrap().await.unwrap().1.err().unwrap();
    assert_eq!(err.code, "large_upload_queue_timeout");
    assert!(err.upstream_not_sent);
    assert_eq!(
        (q.status().timed_out, q.status().waiting, q.lock().bytes),
        (1, 0, 0)
    );
    let pending = q.admit(50 * MIB, stop.clone());
    tokio::pin!(pending);
    assert!(futures_util::poll!(&mut pending).is_pending());
    tx.send(true).unwrap();
    assert_eq!(pending.await.err().unwrap().code, "service_stopping");
    drop(guard);
    assert_eq!(q.status().preparing, 0);
    assert_eq!(q.status().waiting, 0);
}

#[tokio::test(start_paused = true)]
async fn feedback_reacts_once_per_wave_and_never_exceeds_user_limit() {
    let q = Queue::new(enabled_settings());
    let (_tx, stop) = signal();
    let grant = || q.admit(40 * MIB, stop.clone());
    for _ in 0..8 {
        grant().await.unwrap().unwrap().finish(true, false);
    }
    assert_eq!(q.status().limit, 3);
    let a = grant().await.unwrap().unwrap();
    let b = grant().await.unwrap().unwrap();
    a.finish(false, true);
    b.finish(true, false);
    assert_eq!(q.status().limit, 1);
    for _ in 0..3 {
        grant().await.unwrap().unwrap().finish(true, false);
    }
    assert_eq!(q.status().limit, 1);
    grant().await.unwrap().unwrap().finish(true, false);
    assert_eq!(q.status().limit, 2);
    let a = grant().await.unwrap().unwrap();
    tokio::time::advance(Duration::from_secs(91)).await;
    a.finish(true, false);
    assert_eq!(q.status().limit, 1);
}

#[tokio::test]
async fn memory_and_count_caps_only_reject_unsent_waiters() {
    let q = Queue::new(Settings {
        max_parallel: 1,
        ..enabled_settings()
    });
    let (_tx, stop) = signal();
    let _active = q.admit(21 * MIB, stop.clone()).await.unwrap().unwrap();
    let mut pending = Vec::new();
    for _ in 0..MAX_WAITERS {
        let mut waiting = Box::pin(q.admit(32 * MIB, stop.clone()));
        assert!(futures_util::poll!(&mut waiting).is_pending());
        pending.push(waiting);
    }
    let full = q.admit(23 * MIB, stop.clone()).await.err().unwrap();
    assert_eq!(full.code, "large_upload_queue_full");
    assert!(full.upstream_not_sent);
    let status = q.status();
    assert_eq!(status.waiting_bytes, MAX_WAITERS as u64 * 32 * MIB);
    assert_eq!(status.rejected, 1);
    drop(pending);
    assert_eq!(q.lock().bytes, 0);
    let too_big = q
        .admit(MAX_PENDING_BYTES + 1, stop.clone())
        .await
        .err()
        .unwrap();
    assert!(too_big.upstream_not_sent);
    assert_eq!(q.status().rejected, 2);
    assert_eq!(q.status().waiting_bytes, 0);
    assert!(q.admit(10 * MIB, stop).await.unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bursts_10_20_30_no_lost_wakes_or_duplicate_admission() {
    for n in [10usize, 20, 30] {
        let q = Queue::new(enabled_settings());
        let (_tx, stop) = signal();
        let peak = Arc::new(AtomicUsize::default());
        let mut joins = tokio::task::JoinSet::new();
        let start = Arc::new(tokio::sync::Barrier::new(n));
        for i in 0..n {
            let q = q.clone();
            let stop = stop.clone();
            let peak = peak.clone();
            let start = start.clone();
            joins.spawn(async move {
                start.wait().await;
                let g = q
                    .admit((24 + i as u64 * 3) * MIB, stop)
                    .await
                    .unwrap()
                    .unwrap();
                peak.fetch_max(q.status().preparing, Ordering::Relaxed);
                tokio::time::sleep(Duration::from_millis(8)).await;
                g.finish(true, false);
                i
            });
        }
        let mut ids = Vec::new();
        while let Some(r) = tokio::time::timeout(Duration::from_secs(5), joins.join_next())
            .await
            .unwrap()
        {
            ids.push(r.unwrap());
        }
        ids.sort_unstable();
        assert_eq!(ids, (0..n).collect::<Vec<_>>());
        let status = q.status();
        assert_eq!(
            (
                status.admitted,
                status.waiting,
                status.preparing,
                status.timed_out
            ),
            (n as u64, 0, 0, 0)
        );
        let peak = peak.load(Ordering::Relaxed);
        assert!((2..=3).contains(&peak));
        println!(
            "burst={n} peak={peak} admitted={} timeouts={}",
            status.admitted, status.timed_out
        );
    }
}

#[test]
fn settings_validation_and_camelcase_contract() {
    let raw = serde_json::json!({"enabled":false,"thresholdMib":20,"maxParallel":3,"waitSeconds":300,"recoverySeconds":60});
    assert_eq!(
        serde_json::from_value::<Settings>(raw.clone())
            .unwrap()
            .validate()
            .unwrap(),
        Settings::default()
    );
    for (field, invalid) in [
        ("maxParallel", 0),
        ("maxParallel", 16),
        ("thresholdMib", 7),
        ("thresholdMib", 129),
        ("waitSeconds", 29),
        ("waitSeconds", 901),
        ("recoverySeconds", 29),
        ("recoverySeconds", 121),
    ] {
        let mut value = raw.clone();
        value[field] = serde_json::json!(invalid);
        assert!(serde_json::from_value::<Settings>(value)
            .unwrap()
            .validate()
            .is_err());
    }
    let s = serde_json::to_value(Queue::new(Settings::default()).status()).unwrap();
    assert_eq!(s["settings"], raw);
    assert_eq!(s["timedOut"], 0);
    assert_eq!(s["waitingLimit"], MAX_WAITERS);
    assert_eq!(s["waitingLimitBytes"], MAX_PENDING_BYTES);
    assert_eq!(s["waitingBytes"], 0);
    assert_eq!(s["preOutputBytes"], 0);
    assert_eq!(s["preOutputWatermark"], PRE_OUTPUT_WATERMARK);
    assert_eq!(s["rejected"], 0);
}

#[tokio::test(start_paused = true)]
async fn delayed_output_pauses_only_new_preparation_and_releases_once() {
    let settings = enabled_settings();
    let q = Queue::new(settings);
    let (_tx, stop) = signal();
    let mut current = Upload {
        bytes: 20 * MIB,
        retained_by: None,
        remaining_wait: settings.wait(),
        policy: None,
        preparation: q.admit(20 * MIB, stop.clone()).await.unwrap(),
    };
    current.received(&q, PRE_OUTPUT_WATERMARK + MIB);
    let (wire, _) = current
        .reserve_send(&q, stop.clone(), Deadline::NONE)
        .await
        .unwrap();
    current.start_send();
    wire.finish(true, false);
    let mut queued = Box::pin(q.admit(20 * MIB, stop.clone()));
    assert!(futures_util::poll!(&mut queued).is_pending());
    assert!(q.admit(MIB, stop.clone()).await.unwrap().is_none());
    let (wire, _) = current
        .reserve_send(&q, stop.clone(), Deadline::NONE)
        .await
        .unwrap();
    current.start_send();
    wire.finish(true, false);
    assert_eq!(q.status().pre_output_bytes, PRE_OUTPUT_WATERMARK + MIB);
    assert!(futures_util::poll!(&mut queued).is_pending());
    current.release_input();
    current.release_input();
    drop(current);
    let next = queued.await.unwrap();
    assert_eq!(q.status().pre_output_bytes, 0);
    let mut cancelled = Upload {
        bytes: 20 * MIB,
        retained_by: None,
        remaining_wait: settings.wait(),
        policy: None,
        preparation: next,
    };
    cancelled.received(&q, PRE_OUTPUT_WATERMARK);
    let mut last = Box::pin(q.admit(20 * MIB, stop));
    assert!(futures_util::poll!(&mut last).is_pending());
    drop(cancelled);
    drop(last.await.unwrap());
    assert_eq!(q.status().pre_output_bytes, 0);
    assert_eq!(q.status().rejected, 0);
    assert_eq!(q.counters(), (0, 0, 4));
}

#[test]
fn settings_distinguish_first_use_failure_and_recovery() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(NAME);
    let queue = Queue::new(None);
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    assert!(!Settings::load(&path).unwrap().enabled);
    let enabled = enabled_settings();
    std::fs::write(&path, b"{").unwrap();
    assert!(apply_settings(&queue, &path, None).is_err());
    assert!(queue.status().settings.is_none());
    assert_eq!(queue.enabled_settings().unwrap().max_parallel, 1);
    let invalid = Settings {
        max_parallel: 0,
        ..enabled
    };
    std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert!(apply_settings(&queue, &path, None).is_err());
    std::fs::write(&path, serde_json::to_vec(&enabled).unwrap()).unwrap();
    assert_eq!(
        apply_settings(&queue, &path, None).unwrap().settings,
        Some(enabled)
    );
    assert_eq!(queue.enabled_settings(), Some(enabled));
    assert!(apply_settings(
        &queue,
        root.path(),
        Some(Update {
            settings: Settings::default(),
            expected: Some(enabled),
            repair_invalid: false
        })
    )
    .is_err());
    assert_eq!(queue.status().settings, Some(enabled));
    assert!(apply_settings(&queue, root.path(), None).is_err());
    apply_settings(
        &queue,
        &path,
        Some(Update {
            settings: Settings::default(),
            expected: Some(enabled),
            repair_invalid: false,
        }),
    )
    .unwrap();
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    assert!(queue.enabled_settings().is_none());
}

#[tokio::test(start_paused = true)]
async fn unsent_quota_skip_retains_first_send_budget_and_releases_wire_slot() {
    let settings = Settings {
        max_parallel: 1,
        ..enabled_settings()
    };
    let q = Queue::new(settings);
    let (_tx, stop) = signal();
    let mut upload = Upload {
        remaining_wait: settings.wait(),
        bytes: 22 * MIB,
        retained_by: None,
        policy: None,
        preparation: q.admit(22 * MIB, stop.clone()).await.unwrap(),
    };
    let active = q
        .reserve(22 * MIB, stop.clone(), Stage::Retry, settings.wait())
        .await
        .unwrap();
    let mut waiting = Box::pin(upload.reserve_send(&q, stop.clone(), Deadline::NONE));
    assert!(futures_util::poll!(&mut waiting).is_pending());
    tokio::time::advance(Duration::from_secs(10)).await;
    drop(active);
    let (slot, elapsed) = waiting.await.unwrap();
    assert_eq!(elapsed, Duration::from_secs(10));
    drop(slot);
    assert_eq!((q.status().preparing, q.status().active), (1, 0));
    let (replacement, _) = upload.reserve_send(&q, stop, Deadline::NONE).await.unwrap();
    assert!(replacement.stage == Stage::FirstSend);
    assert_eq!(replacement.remaining, settings.wait() - elapsed);
    upload.start_send();
    replacement.finish(true, false);
    assert_eq!(q.counters(), (0, 0, 2));
}
