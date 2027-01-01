// Workload fixtures adapted from #4218, limited to recovery of admission slots.
use super::*;
use tokio::time::advance;

fn options(cap: usize) -> Settings {
    Settings {
        enabled: true,
        max_parallel: cap,
        ..Settings::default()
    }
}

async fn wave(q: &Arc<Queue>, stop: StopSignal, header: u64, waiting: bool, good: bool) {
    let slot = q
        .reserve(
            32 * MIB,
            stop.clone(),
            Stage::FirstSend,
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    let mut next = Box::pin(q.admit(20 * MIB, stop));
    if waiting {
        assert!(futures_util::poll!(&mut next).is_pending());
    }
    advance(Duration::from_secs(header)).await;
    slot.finish(good, false);
    drop(next);
    assert_eq!(q.counters().0, 0);
    assert_eq!(q.status().waiting, 0);
    assert_eq!(q.waiting_bytes(), 0);
}

#[tokio::test(start_paused = true)]
async fn steady_recovery_requires_demand_headroom_and_an_enabled_second_lane() {
    let (_tx, rx) = watch::channel(false);
    for cap in [1, 2, 3, 6] {
        let q = Queue::new(options(cap));
        let stop = StopSignal(rx.clone());
        wave(&q, stop.clone(), 91, false, true).await;
        for _ in 0..5 {
            wave(&q, stop.clone(), 45, false, true).await;
        }
        assert_eq!(q.status().limit, 1);
        q.lock().pre_output = PRE_OUTPUT_WATERMARK / 2;
        for _ in 0..5 {
            wave(&q, stop.clone(), 45, true, true).await;
        }
        assert_eq!(q.status().limit, 1);
        q.lock().pre_output = 0;
        for _ in 0..2 {
            wave(&q, stop.clone(), 45, true, true).await;
        }
        wave(&q, stop.clone(), 49, true, false).await;
        for _ in 0..2 {
            wave(&q, stop.clone(), 45, true, true).await;
        }
        assert_eq!(q.status().limit, 1);
        wave(&q, stop.clone(), 45, true, true).await;
        assert_eq!(q.status().limit, cap.min(2));
        if cap < 2 {
            continue;
        }
        wave(&q, stop.clone(), 91, false, true).await;
        assert_eq!(q.status().limit, 1);
        for _ in 0..6 {
            wave(&q, stop.clone(), 45, true, true).await;
        }
        assert_eq!(q.status().limit, 1);
        advance(PROBE_COOLDOWN).await;
        for _ in 0..3 {
            wave(&q, stop.clone(), 45, true, true).await;
        }
        assert_eq!(q.status().limit, 2);
        wave(&q, stop.clone(), 1, false, false).await;
        assert_eq!(q.status().limit, 1);
    }
}

#[tokio::test(start_paused = true)]
async fn steady_never_escalates_to_three_or_revives_a_disabled_queue() {
    let q = Queue::new(options(6));
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    for _ in 0..12 {
        wave(&q, stop.clone(), 75, false, true).await;
    }
    assert_eq!(q.status().limit, 2);
    let slow = q
        .reserve(
            32 * MIB,
            stop.clone(),
            Stage::FirstSend,
            Duration::from_secs(10),
        )
        .await
        .unwrap();
    q.configure(Settings::default());
    advance(Duration::from_secs(100)).await;
    slow.finish(true, false);
    assert!(q.admit(96 * MIB, stop).await.unwrap().is_none());
    assert_eq!(q.status().limit, 2);
}

#[tokio::test(start_paused = true)]
async fn cancelled_or_fast_completion_interrupts_the_steady_run() {
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(options(3));
    wave(&q, stop.clone(), 90, false, true).await;
    for _ in 0..2 { wave(&q, stop.clone(), 31, true, true).await; }
    let interrupted = q.reserve(20 * MIB, stop.clone(), Stage::FirstSend, Duration::from_secs(2)).await.unwrap();
    drop(interrupted);
    wave(&q, stop.clone(), 89, true, true).await;
    assert_eq!(q.status().limit, 1);
    wave(&q, stop.clone(), 30, true, true).await;
    for _ in 0..2 { wave(&q, stop.clone(), 89, true, true).await; }
    assert_eq!(q.status().limit, 1);
    wave(&q, stop, 31, true, true).await;
    assert_eq!(q.status().limit, 2);
}
