//! Run the normal registry, process monitor and ACP handshake with a local
//! Node fixture. No network, real credentials or model calls.
use super::*;

fn setup(root: &Path, failures: u8, age_ms: u64) -> (Arc<Registry>, Owner, LaunchConfig, PathBuf) {
    let reg = registry(root);
    let owner = Owner {
        caller_id: "test-key".into(),
        thread_id: "catalog-retry".into(),
    };
    let mut config = platform_config("workbuddy");
    config.effort = "high".into();
    let profile = SessionFiles::new(&reg.workbuddy_sessions, &owner.caller_id, &owner.thread_id)
        .profile_root(&config.account_id)
        .join("profile");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(
        profile.join("fixture-catalog.json"),
        json!({"failures": failures, "ageMs": age_ms}).to_string(),
    )
    .unwrap();
    (reg, owner, config, profile.join("fixture-catalog-events"))
}

fn request() -> Value {
    json!({"model":"workbuddy/fixture-model","input":[
        {"role":"user","content":"first instruction"},
        {"role":"user","content":"verify selected settings"}
    ]})
}

#[tokio::test]
async fn workbuddy_catalog_retry_waits_then_sends_one_prompt_or_returns_the_second_error() {
    for failures in [1, 2] {
        let temp = tempfile::tempdir().unwrap();
        // The fixture writes a marker with about two seconds remaining.
        let (reg, owner, config, events) = setup(temp.path(), failures, 13_000);
        let (_running, signal) = watch::channel(false);
        let start = Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(25),
            reg.respond(owner, config, &request(), StopSignal(signal), false, None),
        )
        .await
        .unwrap();
        reg.shutdown().await;
        assert!(start.elapsed() >= Duration::from_secs(2));
        let calls = std::fs::read_to_string(events).unwrap();
        if failures == 1 {
            let document = result.unwrap();
            assert_eq!(
                document["output"][0]["content"][0]["text"],
                "fixture-model/high"
            );
            assert_eq!(calls, "session/new\nsession/new\nsession/prompt\n");
        } else {
            let error = result.unwrap_err();
            assert_eq!(
                (error.status, error.code),
                (503, "workbuddy_catalog_fetch_failed")
            );
            assert!(error.retry_after.is_some());
            assert_eq!(calls, "session/new\nsession/new\n");
        }
    }
}

#[tokio::test]
async fn workbuddy_catalog_retry_shutdown_interrupts_cooldown_without_relaunching() {
    let temp = tempfile::tempdir().unwrap();
    let (reg, owner, config, events) = setup(temp.path(), 1, 0);
    let (stop, signal) = watch::channel(false);
    let body = request();
    let response = reg.respond(
        owner.clone(),
        config,
        &body,
        StopSignal(signal),
        false,
        None,
    );
    tokio::pin!(response);
    let waiting = async {
        loop {
            if events.exists() && owner_entry(&reg.index.lock().unwrap(), &owner).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        result = &mut response => panic!("unexpected completion before shutdown: {result:?}"),
        ready = tokio::time::timeout(Duration::from_secs(10), waiting) => ready.unwrap(),
    }
    stop.send_replace(true);
    let failure = tokio::time::timeout(Duration::from_secs(2), response)
        .await
        .unwrap()
        .unwrap_err();
    reg.shutdown().await;
    assert_eq!(failure.code, "service_stopping");
    assert_eq!(std::fs::read_to_string(events).unwrap(), "session/new\n");
}

#[tokio::test]
async fn workbuddy_catalog_retry_never_replays_a_prompt_or_retries_a_stale_marker() {
    for stale in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let (reg, owner, config, events) = setup(temp.path(), u8::from(stale), 30_000);
        let (_running, signal) = watch::channel(false);
        let body = json!({"model":"workbuddy/fixture-model","input":"fail after output"});
        let error = tokio::time::timeout(
            Duration::from_secs(10),
            reg.respond(owner, config, &body, StopSignal(signal), false, None),
        )
        .await
        .unwrap()
        .unwrap_err();
        reg.shutdown().await;
        let calls = std::fs::read_to_string(events).unwrap();
        if stale {
            assert_eq!(error.code, "workbuddy_model_unavailable");
            assert_eq!(calls, "session/new\n");
        } else {
            assert_ne!(error.code, "workbuddy_catalog_fetch_failed");
            assert_eq!(calls, "session/new\nsession/prompt\n");
        }
    }
}

#[tokio::test]
async fn workbuddy_catalog_retry_keeps_a_restored_session_on_its_checkpoint() {
    let temp = tempfile::tempdir().unwrap();
    let (reg, owner, config, events) = setup(temp.path(), 0, 0);
    let (_running, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let first = tokio::time::timeout(
        Duration::from_secs(10),
        reg.respond(
            owner.clone(),
            config.clone(),
            &request(),
            stop.clone(),
            false,
            None,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    reg.delivery_guard(&owner.caller_id, first["id"].as_str().unwrap())
        .unwrap()
        .commit()
        .await
        .unwrap();
    reg.shutdown().await;

    let (reg, owner, config, _) = setup(temp.path(), 1, 13_000);
    let next = json!({"model":"workbuddy/fixture-model","input":"continue"});
    let error = tokio::time::timeout(
        Duration::from_secs(10),
        reg.respond(owner.clone(), config, &next, stop, false, None),
    )
    .await
    .unwrap()
    .unwrap_err();
    reg.shutdown().await;
    assert_eq!(error.code, "workbuddy_catalog_fetch_failed");
    assert_eq!(
        std::fs::read_to_string(events).unwrap(),
        "session/new\nsession/prompt\nsession/load\n"
    );
    let checkpoint = SessionFiles::new(&reg.workbuddy_sessions, &owner.caller_id, &owner.thread_id)
        .read()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(checkpoint.latest_response.as_deref(), first["id"].as_str());
}
