//! Identical comparison harness for the release and the candidate. Paused Tokio
//! clock, real queue / ticket / upload / wire lease. No server, model or accounts.
use super::*;
use serde_json::json;
use tokio::{
    task::JoinSet,
    time::{advance, sleep},
};

fn options(max_parallel: usize) -> Settings {
    Settings {
        enabled: true,
        max_parallel,
        ..Settings::default()
    }
}
fn assert_empty(q: &Queue) {
    let s = q.status();
    assert_eq!(
        (
            s.waiting,
            s.preparing,
            s.active,
            s.waiting_bytes,
            s.pre_output_bytes
        ),
        (0, 0, 0, 0, 0)
    );
}
#[tokio::test(start_paused = true)]
async fn reproduce_three_independent_waits_and_exact_local_error() {
    use axum::response::IntoResponse;
    let q = Queue::new(options(1));
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let hold = q
        .reserve(
            20 * MIB,
            stop.clone(),
            Stage::FirstSend,
            Duration::from_secs(1),
        )
        .await
        .unwrap();
    let t0 = Instant::now();
    for round in 0..3 {
        if round > 0 {
            sleep(Duration::from_secs(10)).await;
        }
        let t = Instant::now();
        let err = q.admit(20 * MIB, stop.clone()).await.err().unwrap();
        assert_eq!(t.elapsed().as_secs(), 300);
        assert_eq!(err.code, "large_upload_queue_timeout");
        assert!(err.upstream_not_sent);
        let response = err.into_response();
        assert_eq!(response.status(), 429);
        assert_eq!(response.headers()["retry-after"], "10");
        let body = axum::body::to_bytes(response.into_body(), 2048)
            .await
            .unwrap();
        assert_eq!(body.len(), 167);
        assert_eq!(q.status().waiting, 0);
    }
    assert_eq!(t0.elapsed().as_secs(), 920);
    assert_eq!(q.status().timed_out, 3);
    drop(hold);
    assert_empty(&q);
}

#[tokio::test(start_paused = true)]
async fn hard_count_cancel_stop_and_retry_cap() {
    let q = Queue::new(options(1));
    let (tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let first = q.admit(20 * MIB, stop.clone()).await.unwrap().unwrap();
    let mut tasks = Vec::new();
    for _ in 0..MAX_WAITERS {
        let mut w = Box::pin(q.admit(20 * MIB, stop.clone()));
        assert!(futures_util::poll!(&mut w).is_pending());
        tasks.push(w);
    }
    let full = q.admit(20 * MIB, stop.clone()).await.err().unwrap();
    assert!(full.upstream_not_sent);
    assert_eq!(full.code, "large_upload_queue_full");
    assert_eq!(q.status().waiting, 48);
    drop(tasks.remove(0));
    drop(tasks.remove(20));
    assert_eq!(q.status().waiting, 46);
    assert_eq!(q.waiting_bytes(), 46 * 20 * MIB);
    tx.send_replace(true);
    for w in tasks {
        assert_eq!(w.await.err().unwrap().code, "service_stopping");
    }
    drop(first);
    assert_empty(&q);
}

#[derive(Clone, Copy)]
struct Work {
    profile: &'static str,
    cap: usize,
    header_ms: u64,
    cold: bool,
    rounds: usize,
}
// Synthetic service cost is fixed unless the explicit contention profile is selected.
// Closed-loop clients start the next request only after completion or an actual error.
// Include unsuccessful attempts in elapsed wall time and in the waiting distribution.
async fn measure(w: Work, clients: usize, seed: usize) {
    let cfg = options(w.cap);
    let q = Queue::new(cfg);
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    if w.cold {
        let seed_lease = q
            .reserve(20 * MIB, stop.clone(), Stage::FirstSend, cfg.wait())
            .await
            .unwrap();
        advance(Duration::from_secs(91)).await;
        seed_lease.finish(true, false);
        assert_eq!(q.status().limit, 1);
    }
    let t0 = Instant::now();
    let mut workers = JoinSet::new();
    for c in 0..clients {
        let q = q.clone();
        let stop = stop.clone();
        workers.spawn(async move {
            let mut measures = Vec::new();
            sleep(Duration::from_millis((c * 17 + seed * 3) as u64)).await;
            for i in 0..w.rounds {
                let index = (i + c + seed) % 4;
                let bytes = [20 * MIB, 20 * MIB + 1, 64 * MIB, 128 * MIB][index];
                let tag = c * w.rounds + i;
                let t = Instant::now();
                let lease = match q.admit(bytes, stop.clone()).await {
                    Ok(Some(l)) => l,
                    Err(err) => {
                        assert_eq!(err.code, "large_upload_queue_timeout");
                        assert!(err.upstream_not_sent);
                        measures.push(json!([
                            tag,
                            t.elapsed().as_millis(),
                            null,
                            null,
                            0,
                            "timeout"
                        ]));
                        continue;
                    }
                    _ => panic!("threshold mismatch"),
                };
                let t1 = t.elapsed();
                let mut upload = Upload {
                    bytes,
                    retained_by: None,
                    remaining_wait: lease.remaining,
                    policy: None,
                    preparation: Some(lease),
                };
                upload.received(&q, bytes);
                sleep(Duration::from_millis([32, 41, 73, 105][index])).await;
                let (wire, wait) = upload
                    .reserve_send(&q, stop.clone(), Deadline::NONE)
                    .await
                    .unwrap();
                upload.start_send();
                let active = q.status().active;
                assert!(active <= w.cap);
                let service = match w.profile {
                    "contention" if active > 1 => 105000,
                    // Mixed queue service and occasional slow responses. Fresh
                    // synthetic durations only, no production traces or bodies.
                    "varied" => [
                        16000, 42000, 66000, 71000, 57000, 84000, 68000, 26000, 102000, 73000,
                        54000, 61000, 78000, 47000, 148000, 63000,
                    ][(i * 7 + c * 3 + seed * 5) % 16],
                    _ => w.header_ms,
                };
                sleep(Duration::from_millis(service + (tag % 5) as u64 * 11)).await;
                wire.finish(true, false);
                let first = t.elapsed().as_millis();
                upload.release_input();
                sleep(Duration::from_millis(750)).await;
                measures.push(json!([
                    tag,
                    (t1 + wait).as_millis(),
                    first,
                    t.elapsed().as_millis(),
                    active,
                    "ok"
                ]));
            }
            measures
        });
    }
    let control = q.clone();
    let signal = stop.clone();
    let light = tokio::spawn(async move {
        for i in 0..32 {
            let t = Instant::now();
            assert!(control
                .admit(
                    if i % 2 == 0 { 8 * 1024 } else { 20 * MIB - 1 },
                    signal.clone()
                )
                .await
                .unwrap()
                .is_none());
            assert_eq!(t.elapsed(), Duration::ZERO);
            sleep(Duration::from_millis(125)).await;
        }
    });
    let mut rows = Vec::new();
    while let Some(join) = workers.join_next().await {
        rows.extend(join.unwrap());
    }
    light.await.unwrap();
    assert_empty(&q);
    rows.sort_by_key(|r| r[0].as_u64().unwrap());
    assert_eq!(rows.len(), clients * w.rounds);
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(row[0], k);
    }
    let done = rows.iter().filter(|r| r[5] == "ok").count();
    // The artificial cold start reserves a wire slot only. FirstSend is the
    // second half of a single admission, not an additional admitted request.
    assert_eq!(q.status().admitted as usize, done);
    assert_eq!(q.status().timed_out as usize, rows.len() - done);
    println!(
        "AB_CLOCK {}",
        json!({"profile":w.profile,"clients":clients,"round":seed,"cap":w.cap,
        "elapsed_ms":t0.elapsed().as_millis(),"end_limit":q.status().limit,"light_bypass":32,"rows":rows})
    );
}

#[tokio::test(start_paused = true)]
async fn compare_same_clock_and_mixed_load() {
    for (profile, cap, header_ms, cold) in [
        ("moderate", 3, 64000, true),
        ("uncongested", 3, 9000, false),
        ("slow", 3, 100000, true),
        ("cap1", 1, 64000, true),
        ("contention", 3, 64000, true),
        ("varied", 3, 0, true),
        ("cap2", 2, 44000, true),
    ] {
        for clients in [1, 2, 4, 8, 10, 16] {
            for seed in 0..3 {
                measure(
                    Work {
                        profile,
                        cap,
                        header_ms,
                        cold,
                        rounds: 6,
                    },
                    clients,
                    seed,
                )
                .await;
            }
        }
    }
}
