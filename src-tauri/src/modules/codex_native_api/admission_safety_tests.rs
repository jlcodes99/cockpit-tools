use super::*;
use tokio::time::advance;

#[tokio::test(start_paused = true)]
async fn authorized_retry_uses_only_the_unspent_admission_budget() {
    let (_signal, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(Settings { enabled: true, max_parallel: 1, ..Settings::default() });
    let gate = q
        .reserve(
            32 * MIB,
            stop.clone(),
            Stage::FirstSend,
            Duration::from_secs(1),
        )
        .await
        .unwrap();
    let mut w = Box::pin(q.admit(32 * MIB, stop.clone()));
    assert!(futures_util::poll!(&mut w).is_pending());
    advance(Duration::from_secs(290)).await;
    drop(gate);
    let lease = w.await.unwrap().unwrap();
    let mut u = Upload {
        bytes: 32 * MIB,
        retained_by: None,
        remaining_wait: lease.remaining,
        policy: None,
        preparation: Some(lease),
    };
    let (wire, _) = u
        .reserve_send(&q, stop.clone(), Deadline::NONE)
        .await
        .unwrap();
    u.start_send();
    wire.finish(false, false);
    let hold = q
        .reserve(
            32 * MIB,
            stop.clone(),
            Stage::FirstSend,
            Duration::from_secs(1),
        )
        .await
        .unwrap();
    let before = Instant::now();
    let e = u
        .reserve_send(&q, stop, Deadline::NONE)
        .await
        .err()
        .unwrap();
    assert_eq!(e.code, "large_upload_retry_busy");
    assert!(!e.upstream_not_sent);
    assert_eq!(before.elapsed(), Duration::from_secs(10));
    drop(hold);
    drop(u);
    let s = q.status();
    assert_eq!(
        (
            s.preparing,
            s.active,
            s.waiting,
            s.waiting_bytes,
            s.pre_output_bytes
        ),
        (0, 0, 0, 0, 0)
    );
}
