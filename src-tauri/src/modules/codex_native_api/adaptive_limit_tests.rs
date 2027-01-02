//! No production listener, user settings, accounts or external network.
use super::*;
use std::path::Path;
use tokio::time::advance;

fn cfg(max_parallel: usize) -> Settings {
    Settings {
        enabled: true,
        max_parallel,
        ..Settings::default()
    }
}

fn save(q: &Queue, path: &Path, before: Settings, settings: Settings) -> Result<Status, String> {
    apply_settings(
        q,
        path,
        Some(Update {
            settings,
            expected: Some(before),
            repair_invalid: false,
        }),
    )
}

fn wire(
    q: &Arc<Queue>,
    stop: StopSignal,
) -> impl std::future::Future<Output = Result<Lease, ServiceError>> + '_ {
    q.reserve(23 * MIB, stop, Stage::FirstSend, Duration::from_secs(300))
}

#[test]
fn all_caps_restart_and_old_settings_roundtrip_without_mutating_other_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(NAME);
    let q = Queue::new(None);
    let initial = apply_settings(&q, &path, None).unwrap();
    assert_eq!(initial.settings, Some(Settings::default()));
    assert!(!path.exists());
    let mut old = Settings::default();
    for cap in (1..=MAX_PARALLEL).chain([10, 6, 1, 15]) {
        let new = Settings {
            threshold_mib: 27,
            wait_seconds: 285,
            recovery_seconds: 47,
            ..cfg(cap)
        };
        let status = save(&q, &path, old, new).unwrap();
        assert_eq!(status.settings, Some(new));
        assert!((1..=cap).contains(&status.limit));
        let next = Queue::new(None);
        let loaded = apply_settings(&next, &path, None).unwrap();
        assert_eq!(loaded.settings, Some(new));
        assert_eq!(loaded.limit, cap.min(2));
        assert_eq!(loaded.waiting_limit, 48);
        assert_eq!(loaded.waiting_limit_bytes, 4096 * MIB);
        let contract = serde_json::to_value(loaded).unwrap();
        assert_eq!(contract["settings"]["maxParallel"], cap);
        assert_eq!(contract["settings"]["thresholdMib"], 27);
        assert_eq!(contract["settings"]["waitSeconds"], 285);
        assert_eq!(contract["settings"]["recoverySeconds"], 47);
        assert_eq!(contract["settings"].as_object().unwrap().len(), 5);
        old = new;
    }
    let before = std::fs::read(&path).unwrap();
    for n in [0, 16, usize::MAX] {
        assert_eq!(save(&q, &path, old, cfg(n)).unwrap_err(), INVALID);
        assert_eq!(q.status().settings, Some(old));
        assert_eq!(before, std::fs::read(&path).unwrap());
    }
    for val in [
        serde_json::json!(-1),
        serde_json::json!(2.5),
        serde_json::json!("10"),
        serde_json::json!(null),
    ] {
        let mut body = serde_json::to_value(old).unwrap();
        body["maxParallel"] = val;
        assert!(serde_json::from_value::<Settings>(body).is_err());
    }
}

#[test]
fn stale_window_and_repair_cannot_overwrite_valid_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(NAME);
    let q = Queue::new(None);
    let original = cfg(6);
    std::fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
    apply_settings(&q, &path, None).unwrap();
    save(&q, &path, original, cfg(10)).unwrap();
    assert_eq!(save(&q, &path, original, cfg(15)).unwrap_err(), CHANGED);
    let repair = Update {
        settings: Settings::default(),
        expected: None,
        repair_invalid: true,
    };
    assert_eq!(
        apply_settings(&q, &path, Some(repair)).unwrap_err(),
        CHANGED
    );
    assert_eq!(Settings::load(&path).unwrap(), cfg(10));
    let changed = Settings {
        wait_seconds: 81,
        ..cfg(10)
    };
    std::fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
    assert_eq!(save(&q, &path, cfg(10), cfg(15)).unwrap_err(), CHANGED);
    assert_eq!(q.status().settings, Some(changed));
    assert_eq!(Settings::load(&path).unwrap(), changed);
    for bad in [
        b"{".to_vec(),
        serde_json::to_vec(&cfg(16)).unwrap(),
        vec![0xff],
    ] {
        std::fs::write(&path, &bad).unwrap();
        let cold = Queue::new(None);
        assert_eq!(apply_settings(&cold, &path, None).unwrap_err(), INVALID);
        assert!(cold.status().settings.is_none());
        assert_eq!(cold.status().limit, 1);
        assert_eq!(cold.enabled_settings().unwrap(), cfg(1));
        assert_eq!(save(&cold, &path, original, cfg(15)).unwrap_err(), INVALID);
        assert_eq!(std::fs::read(&path).unwrap(), bad);
        apply_settings(&cold, &path, Some(repair)).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn simultaneous_windows_only_commit_one_edit_from_same_snapshot() {
    static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(NAME);
    std::fs::write(&file, serde_json::to_vec(&cfg(6)).unwrap()).unwrap();
    let q = Queue::new(Some(cfg(6)));
    let mut tasks = tokio::task::JoinSet::new();
    for n in [10, 15] {
        let q = q.clone();
        let path = file.clone();
        tasks.spawn(async move {
            let update = Update {
                settings: cfg(n),
                expected: Some(cfg(6)),
                repair_invalid: false,
            };
            settings_io_at(&q, &GATE, Some(update), move || Ok(path)).await
        });
    }
    let mut wins = vec![];
    let mut conflicts = 0;
    while let Some(result) = tasks.join_next().await {
        match result.unwrap() {
            Ok(status) => wins.push(status.settings.unwrap()),
            Err(err) => {
                assert_eq!(err, CHANGED);
                conflicts += 1;
            }
        }
    }
    assert_eq!((wins.len(), conflicts), (1, 1));
    assert_eq!(Settings::load(&file).unwrap(), wins[0]);
    let status = settings_io_at(&q, &GATE, None, || panic!("cache hit"))
        .await
        .unwrap();
    assert_eq!(status.settings, Some(wins[0]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn late_disk_commit_retains_gate_and_status_cannot_overtake_it() {
    static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(NAME);
    let disk = path.clone();
    std::fs::write(&path, serde_json::to_vec(&cfg(6)).unwrap()).unwrap();
    let q = Queue::new(cfg(6));
    let writer = q.clone();
    let (entered, ready) = tokio::sync::oneshot::channel();
    let (done, release) = std::sync::mpsc::channel();
    let update = Update {
        settings: cfg(10),
        expected: Some(cfg(6)),
        repair_invalid: false,
    };
    let task = tokio::spawn(async move {
        settings_io_at(&writer, &GATE, Some(update), move || {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
            Ok(path)
        })
        .await
    });
    ready.await.unwrap();
    assert_eq!(
        task.await.unwrap().unwrap_err(),
        "large_upload_settings_timeout"
    );
    let mut read = Box::pin(settings_io_at(&q, &GATE, None, || panic!("cache hit")));
    assert!(futures_util::poll!(&mut read).is_pending());
    done.send(()).unwrap();
    assert_eq!(read.await.unwrap().settings, Some(cfg(10)));
    assert_eq!(Settings::load(&disk).unwrap(), cfg(10));
}

pub(super) async fn warm(q: &Arc<Queue>, stop: StopSignal, max: usize) -> Vec<Lease> {
    let mut held = Vec::new();
    for _ in 0..180 {
        while held.len() < q.status().limit {
            held.push(wire(q, stop.clone()).await.unwrap());
        }
        if q.status().limit == max && !q.lock().test_next_width {
            return held;
        }
        let mut backlog = Box::pin(q.admit(23 * MIB, stop.clone()));
        assert!(futures_util::poll!(&mut backlog).is_pending());
        tokio::time::sleep(Duration::from_millis(1)).await;
        held.pop().unwrap().finish_http(200);
        drop(backlog);
    }
    panic!("failed to reach live width {max}");
}

#[tokio::test(start_paused = true)]
async fn all_15_real_slots_then_10_6_1_drain_and_retire_old_feedback() {
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(cfg(15));
    let mut held = warm(&q, stop.clone(), 15).await;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(NAME);
    std::fs::write(&path, serde_json::to_vec(&cfg(15)).unwrap()).unwrap();
    let mut prev = 15;
    for n in [10, 6, 1] {
        let state = save(&q, &path, cfg(prev), cfg(n)).unwrap();
        assert_eq!((state.active, state.limit), (prev, n));
        let mut ticket = Box::pin(wire(&q, stop.clone()));
        let mut reader = Box::pin(q.admit(23 * MIB, stop.clone()));
        while held.len() >= n {
            assert!(futures_util::poll!(&mut ticket).is_pending());
            assert!(futures_util::poll!(&mut reader).is_pending());
            held.pop().unwrap().finish(false, true);
            assert_eq!(q.status().limit, n);
        }
        held.push(ticket.await.unwrap());
        assert!(futures_util::poll!(&mut reader).is_pending());
        drop(reader);
        assert_eq!(
            (
                q.status().active,
                q.status().waiting,
                q.status().waiting_bytes
            ),
            (n, 0, 0)
        );
        prev = n;
    }
    drop(held);
    assert_eq!(
        (q.status().active, q.status().preparing, q.status().waiting),
        (0, 0, 0)
    );
    assert_eq!(Settings::load(&path).unwrap(), cfg(1));
}

#[tokio::test(start_paused = true)]
async fn cancellation_releases_pending_reader_charges_and_cold_body_projections() {
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(cfg(15));
    drop(warm(&q, stop.clone(), 15).await);
    let mut readers = vec![];
    for _ in 0..8 {
        readers.push(q.admit(20 * MIB, stop.clone()).await.unwrap().unwrap());
    }
    let mut ninth = Box::pin(q.admit(20 * MIB, stop.clone()));
    assert!(futures_util::poll!(&mut ninth).is_pending());
    assert_eq!(q.lock().reading, 8);
    drop(readers.pop());
    drop(ninth.await.unwrap());
    drop(readers);
    assert_eq!(q.lock().reading, 0);
    assert_eq!(
        (q.status().waiting_bytes, q.status().pre_output_bytes),
        (0, 0)
    );
}

#[tokio::test(start_paused = true)]
async fn single_rate_limit_does_not_trigger_replay_or_permanent_downshift() {
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(cfg(10));
    let mut held = warm(&q, stop.clone(), 10).await;
    let start = q.status().admitted;
    held.pop().unwrap().finish_http(429);
    assert_eq!(q.status().limit, 10);
    assert_eq!(q.status().admitted, start);
    for _ in 0..2 {
        held.pop().unwrap().finish_http(429);
    }
    assert_eq!(q.status().limit, 9);
    for s in held {
        s.finish_http(429);
    }
    assert_eq!((q.status().limit, q.status().active), (9, 0));
    advance(Duration::from_secs(3700)).await;
    drop(warm(&q, stop, 10).await);
    assert_eq!(q.status().active, 0);
}

#[tokio::test(start_paused = true)]
async fn changing_wait_during_trial_preserves_its_feedback_and_avoids_over_admission() {
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let q = Queue::new(cfg(6));
    let mut held = warm(&q, stop.clone(), 6).await;
    q.configure(cfg(15));
    for _ in 0..4 {
        held.pop().unwrap().finish_http(200);
        held.push(wire(&q, stop.clone()).await.unwrap());
    }
    assert_eq!(q.status().limit, 7);
    let trial = wire(&q, stop.clone()).await.unwrap();
    assert!(trial.trial);
    q.configure(Settings {
        wait_seconds: 120,
        recovery_seconds: 45,
        ..cfg(10)
    });
    assert!(q.lock().testing_width);
    held.pop().unwrap().finish_http(200);
    let mut next = Box::pin(wire(&q, stop.clone()));
    assert!(futures_util::poll!(&mut next).is_pending());
    trial.finish_http(429);
    assert_eq!(q.status().limit, 6);
    held.push(next.await.unwrap());
    let started = q.status().admitted;
    for _ in 0..20 {
        held.pop().unwrap().finish_http(200);
        held.push(wire(&q, stop.clone()).await.unwrap());
    }
    assert_eq!(q.status().limit, 6);
    assert_eq!(q.status().admitted, started);
    advance(PRESSURE_HOLD).await;
    // The outstanding lease lived through the entire 60 s hold. Its header
    // is steady, not a sub-30 s success. Require four NEW fast completions.
    let crossing = held.pop().unwrap();
    assert_eq!(crossing.started.elapsed(), PRESSURE_HOLD);
    crossing.finish_http(200);
    assert_eq!(q.lock().good, 0);
    held.push(wire(&q, stop.clone()).await.unwrap());
    for i in 0..4 {
        assert_eq!(q.status().limit, 6);
        assert_eq!(q.lock().good, i);
        held.pop().unwrap().finish_http(200);
        held.push(wire(&q, stop.clone()).await.unwrap());
    }
    assert_eq!(q.status().limit, 7);
    let trial = wire(&q, stop.clone()).await.unwrap();
    assert!(trial.trial);
    drop(trial);
    assert!(!q.lock().testing_width);
    let retry = wire(&q, stop).await.unwrap();
    assert!(retry.trial);
    retry.finish_http(200);
    drop(held);
    assert!(!q.lock().test_next_width);
    assert_eq!(q.status().active, 0);
}

#[tokio::test(start_paused = true)]
async fn a_preparation_cooldown_expires_without_an_external_wakeup() {
    let (_tx, rx) = watch::channel(false);
    let q = Queue::new(cfg(10));
    let stop = StopSignal(rx);
    for _ in 0..2 {
        let mut p = q.admit(20 * MIB, stop.clone()).await.unwrap().unwrap();
        advance(SLOW_PREPARATION).await;
        p.prepared_for_wire = true;
        drop(p);
    }
    let first = q.admit(20 * MIB, stop.clone()).await.unwrap().unwrap();
    let now = Instant::now();
    let next = q.admit(20 * MIB, stop).await.unwrap().unwrap();
    assert!(
        now.elapsed() >= PRESSURE_HOLD && now.elapsed() < PRESSURE_HOLD + Duration::from_millis(3)
    );
    drop((first, next));
    assert_eq!(q.lock().reading, 0);
    assert_eq!(q.status().waiting, 0);
}

#[test]
#[ignore = "only run using the isolated test home and an empty queue file"]
fn tauri_ipc_mock_save_read_and_conflict_without_webview_or_account() {
    use serde_json::{json, Value};
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
    let root = std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap();
    let dir = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(
        root.canonicalize().unwrap(),
        dir.join("COCKPIT_TOOLS_TEST_DATA_DIR")
    );
    assert!(!root.join(NAME).exists());
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![
            super::codex_large_upload_status,
            super::codex_large_upload_update
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let w = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let call = |cmd: &str, body: Value| {
        get_ipc_response(
            &w,
            tauri::webview::InvokeRequest {
                cmd: cmd.to_owned(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|body| body.deserialize::<Value>().unwrap())
    };
    let get = "codex_large_upload_status";
    let set = "codex_large_upload_update";
    let mut older = call(get, json!({})).unwrap()["settings"].clone();
    assert_eq!(older["maxParallel"], 3);
    for n in [6, 15, 10, 6, 1, 15] {
        let body = json!({"settings":cfg(n),"expectedSettings":older});
        assert_eq!(call(set, body).unwrap()["settings"]["maxParallel"], n);
        let status = call(get, json!({})).unwrap();
        assert_eq!(status["settings"], json!(cfg(n)));
        assert_eq!(Settings::load(&root.join(NAME)).unwrap(), cfg(n));
        assert_eq!(
            call(set, json!({"settings":cfg(8),"expectedSettings":older})).unwrap_err(),
            json!(CHANGED)
        );
        older = status["settings"].clone();
    }
    for bad in [json!(0), json!(16), json!(-1), json!(1.25), json!("10")] {
        let mut settings = older.clone();
        settings["maxParallel"] = bad;
        assert!(call(set, json!({"settings":settings,"expectedSettings":older})).is_err());
        assert_eq!(call(get, json!({})).unwrap()["settings"], older);
    }
    assert_eq!(
        call(
            set,
            json!({"settings":cfg(6),"expectedSettings":null,"repairInvalid":true})
        )
        .unwrap_err(),
        json!(CHANGED)
    );
    // The original one-argument IPC remains compatible with a valid old file.
    assert_eq!(
        call(set, json!({"settings":cfg(6)})).unwrap()["settings"],
        json!(cfg(6))
    );
    assert_eq!(Settings::load(&root.join(NAME)).unwrap(), cfg(6));
}
