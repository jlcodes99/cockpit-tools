//! Isolated admission tests: no provider, credentials, or real client profile.
use super::*;

#[path = "acp_admission_route_tests.rs"]
mod routes;
use crate::models::codex_local_access::CodexLocalAccessCollection;

fn settings() -> CodexLocalAccessCollection {
    serde_json::from_value(json!({
        "enabled": true, "port": 1401, "apiKey": "fixture-key",
        "accountIds": ["a","b","c"], "maxAccountConcurrency": 1,
        "accountConcurrencyLimits": {"b": 2, "c": 0, "removed": 0},
        "accountConcurrencyWaitMs": 1000, "createdAt": 1, "updatedAt": 2
    }))
    .unwrap()
}

fn ticket(reg: &Arc<Registry>, thread: &str, ag: bool) -> Admission {
    Admission::new(
        reg.clone(),
        Owner {
            caller_id: "key".into(),
            thread_id: thread.into(),
        },
        ag,
    )
}

#[tokio::test(start_paused = true)]
async fn acp_admission_inheritance_override_unlimited_and_hot_changes() {
    let reg = Arc::new(Registry::default());
    let (_sender, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let mut config = settings();
    reg.configure_capacity(&config);
    let mut held = Vec::new();
    for (i, account) in ["a", "b", "b", "c", "c", "c", "removed"].iter().enumerate() {
        let mut lease = ticket(&reg, &i.to_string(), false);
        assert!(lease.acquire(account, false, stop.clone()).await.unwrap());
        held.push(lease);
    }
    for account in ["a", "b", "removed"] {
        let mut waiting = ticket(&reg, "wait", false);
        let err = waiting
            .acquire(account, false, stop.clone())
            .await
            .unwrap_err();
        assert_eq!(
            (err.status, err.code, err.upstream_not_sent),
            (429, "account_busy", true)
        );
    }
    assert_eq!(reg.capacity_status(false).waiting, 0);
    assert_eq!(reg.capacity_status(false).executing, 7);
    config.max_account_concurrency = 2;
    reg.configure_capacity(&config);
    let mut next = ticket(&reg, "next", false);
    assert!(next.acquire("a", false, stop.clone()).await.unwrap());
    config.acp_limits.max_concurrent = 1;
    reg.configure_capacity(&config);
    assert_eq!(reg.capacity_status(false).executing, 8);
    drop(held);
    let mut other = ticket(&reg, "other", true);
    assert_eq!(
        other
            .acquire("ag", false, stop.clone())
            .await
            .unwrap_err()
            .code,
        "acp_concurrency_limit"
    );
    drop(other);
    drop(next);
    assert_eq!(reg.capacity_status(false).executing, 0);
}

#[tokio::test(start_paused = true)]
async fn acp_admission_platform_headroom_cancel_timeout_and_shutdown() {
    let reg = Arc::new(Registry::default());
    let (sender, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let mut config = settings();
    config.acp_limits.max_concurrent = 2;
    config.acp_limits.workbuddy_max_concurrent = 1;
    reg.configure_capacity(&config);
    let mut running = ticket(&reg, "one", false);
    running.acquire("a", false, stop.clone()).await.unwrap();
    let mut second = ticket(&reg, "two", false);
    let mut wait = Box::pin(second.acquire("b", false, stop.clone()));
    assert!(futures_util::poll!(wait.as_mut()).is_pending());
    let mut gemini = ticket(&reg, "ag", true);
    gemini.acquire("ag", false, stop.clone()).await.unwrap();
    assert_eq!(reg.capacity_status(false).executing, 2);
    assert_eq!(reg.capacity_status(false).waiting, 1);
    drop(running);
    assert!(wait.await.unwrap());
    assert_eq!(reg.capacity_status(false).waiting, 0);
    let task = |key: &'static str| {
        let mut lease = ticket(&reg, key, false);
        let stop = stop.clone();
        async move { lease.acquire("a", false, stop).await }
    };
    let mut cancelled = Box::pin(task("cancelled"));
    assert!(futures_util::poll!(cancelled.as_mut()).is_pending());
    drop(cancelled);
    assert_eq!(reg.capacity_status(false).waiting, 0);
    let mut queued = Box::pin(task("shutdown"));
    assert!(futures_util::poll!(queued.as_mut()).is_pending());
    sender.send_replace(true);
    assert!(queued.await.is_err());
    assert_eq!(reg.capacity_status(false).waiting, 0);
    drop((second, gemini));
    assert_eq!(reg.capacity_status(false).executing, 0);
}

#[tokio::test(start_paused = true)]
async fn acp_admission_queue_bound_and_zero_wait() {
    let reg = Arc::new(Registry::default());
    let (_sender, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let mut config = settings();
    config.account_concurrency_wait_ms = 0;
    reg.configure_capacity(&config);
    let mut held = ticket(&reg, "one", false);
    held.acquire("a", false, stop.clone()).await.unwrap();
    let mut peer = ticket(&reg, "new", false);
    assert!(!peer.acquire("a", true, stop.clone()).await.unwrap());
    assert_eq!(peer.busy_members(), ["a"]);
    assert!(peer.acquire("b", true, stop.clone()).await.unwrap());
    let mut pinned = ticket(&reg, "pinned", false);
    assert_eq!(
        pinned
            .acquire("a", false, stop.clone())
            .await
            .unwrap_err()
            .code,
        "account_busy"
    );
    drop(pinned);
    config.routing_strategy =
        crate::models::codex_local_access::CodexLocalAccessRoutingStrategy::SingleAccount;
    reg.configure_capacity(&config);
    let mut fixed = ticket(&reg, "fixed", false);
    assert_eq!(
        fixed
            .acquire("a", true, stop.clone())
            .await
            .unwrap_err()
            .code,
        "account_busy"
    );
    drop(fixed);
    config.account_concurrency_wait_ms = 5000;
    reg.configure_capacity(&config);
    let mut queue = vec![];
    for n in 0..100 {
        let mut lease = ticket(&reg, &format!("q{n}"), false);
        let signal = stop.clone();
        let mut fut = Box::pin(async move { lease.acquire("a", false, signal).await });
        assert!(futures_util::poll!(fut.as_mut()).is_pending());
        queue.push(fut);
    }
    assert_eq!(reg.capacity_status(false).waiting, 100);
    let mut extra = ticket(&reg, "extra", false);
    assert_eq!(
        extra.acquire("a", false, stop).await.unwrap_err().code,
        "acp_queue_full"
    );
    drop(queue);
    assert_eq!(reg.capacity_status(false).waiting, 0);
}

#[tokio::test]
async fn acp_admission_idle_release_preserves_pending_tools_and_recovers_history() {
    let root = tempfile::tempdir().unwrap();
    let reg = registry(root.path());
    let mut config = settings();
    config.max_account_concurrency = 0;
    config.acp_limits.max_concurrent = 1;
    config.acp_limits.max_resident = 1;
    config.account_concurrency_wait_ms = 0;
    reg.configure_capacity(&config);
    let (_tx, rx) = watch::channel(false);
    let stop = StopSignal(rx);
    let owner = Owner {
        caller_id: "key".into(),
        thread_id: "tool".into(),
    };
    let source = platform_config("workbuddy");
    let send = |input: Value| {
        let owner = owner.clone();
        let reg = reg.clone();
        let source = source.clone();
        let stop = stop.clone();
        async move {
            reg.respond(owner, source, &input, stop, false, None)
                .await
                .unwrap()
        }
    };
    let request = json!({"model":"workbuddy/fixture-model","input":"use a tool","tools":protocol_tests::tools()});
    let first = send(request).await;
    let commit = |doc: &Value| {
        reg.delivery_guard("key", doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
    };
    commit(&first).await.unwrap();
    assert_eq!(reg.capacity_status(true).released, 0);
    assert_eq!(reg.capacity_status(false).executing, 0);
    let mut cold = ticket(&reg, "cold", false);
    assert_eq!(
        cold.acquire("a", false, stop.clone())
            .await
            .unwrap_err()
            .code,
        "workbuddy_actor_limit"
    );
    drop(cold);
    let call = first["output"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["type"] == "function_call")
        .unwrap();
    let reply = send(json!({"model":"workbuddy/fixture-model","previous_response_id":first["id"],
        "input":[{"type":"function_call_output","call_id":call["call_id"],"output":"fixture command exited with exit code 1"}]})).await;
    assert_eq!(reg.capacity_status(true).released, 0);
    commit(&reply).await.unwrap();
    assert_eq!(reg.capacity_status(false).releasable, 1);
    assert_eq!(reg.capacity_status(true).released, 1);
    assert_eq!(reg.capacity_status(true).released, 0);
    let next = send(json!({"model":"workbuddy/fixture-model","previous_response_id":reply["id"],"input":"continue"})).await;
    commit(&next).await.unwrap();
    assert!(next["output"][0]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("turn 2"));
    let compact =
        json!({"model":"workbuddy/fixture-model","input":[],"previous_response_id":next["id"]});
    let compacted = reg
        .respond(
            owner.clone(),
            source.clone(),
            &compact,
            stop.clone(),
            true,
            None,
        )
        .await
        .unwrap();
    assert_eq!(compacted["object"], "response.compaction");
    assert_eq!(reg.capacity_status(false).releasable, 1);
    config.acp_limits.workbuddy_idle_minutes = 0;
    reg.configure_capacity(&config);
    tokio::time::timeout(Duration::from_secs(4), async {
        while reg.capacity_status(false).resident != 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_admission_http_routes_around_saturation_then_reuses_the_member() {
    use super::super::super::server;
    let root = tempfile::tempdir().unwrap();
    let mut config = settings();
    config.account_concurrency_wait_ms = 6000;
    let mut gateway = server::start_with_acp(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"),
        Default::default(),
        Some(&config),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let send = |thread: &str, text: &str| {
        client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key")
            .header("thread-id", thread)
            .json(&json!({"model":"workbuddy/fixture-model","input":text}))
            .send()
    };
    let slow = tokio::spawn(send("first", "acp idle probe quiet"));
    tokio::time::timeout(Duration::from_secs(3), async {
        while gateway.acp_status(false).executing == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(gateway.acp_status(true).released, 0);
    // Both arrive before the first peer publishes its reply. The second
    // must join the same turn on B rather than dispatching again on A.
    let (one, two) = tokio::join!(
        send("independent", "acp idle probe quiet"),
        send("independent", "acp idle probe quiet"),
    );
    let one: Value = one
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let two: Value = two
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(one["id"].is_string());
    assert_eq!(one["id"], two["id"]);
    assert!(slow.await.unwrap().unwrap().status().is_success());
    assert!(send("after", "work").await.unwrap().status().is_success());
    for (thread, member) in [
        ("first", "fixture-account"),
        ("independent", "secondary"),
        ("after", "fixture-account"),
    ] {
        let files = SessionFiles::new(
            &root.path().join("identity.workbuddy-sessions"),
            "fixture-key",
            thread,
        );
        let saved = files.read().await.unwrap().unwrap();
        assert_eq!(saved.account_id, format!("workbuddy-oauth:{member}"));
    }
    assert_eq!(gateway.acp_status(false).executing, 0);
    gateway.shutdown(Duration::from_secs(5)).await.unwrap();
}
