// Exercise real HTTP dispatch with isolated grants and an explicitly occupied
// execution slot. No client, real account, upstream or sleep-based race.
use super::*;
use crate::modules::codex_native_api::{
    contract::{Caller, Host, RequestReport, Route, RouteRequest, WorkbuddyDelegateSelection},
    server,
};
use futures_util::future::BoxFuture;
use std::sync::atomic::{AtomicBool, Ordering};

const FIRST: &str = "workbuddy-oauth:fixture-account";
const OTHER: &str = "workbuddy-oauth:secondary";

struct Grants {
    fixture: TransportHost,
    revoked: AtomicBool,
    selecting: tokio::sync::Notify,
}

impl Host for Grants {
    fn antigravity_fixture(&self) -> bool {
        true
    }
    fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async move {
            if self.revoked.load(Ordering::SeqCst) {
                return Err(error(401, "invalid_api_key", "Fixture key rotated"));
            }
            Ok(Caller {
                id: key.into(),
                label: "Fixture".into(),
            })
        })
    }
    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        self.fixture.route(caller, request)
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.fixture.models(caller)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.fixture.record(report)
    }
    fn workbuddy_delegate_route<'a>(
        &'a self,
        caller: &'a Caller,
        model: &'a str,
        pinned: Option<&'a str>,
        required: bool,
        effort: Option<&'a str>,
        excluded: &'a [String],
    ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
        Box::pin(async move {
            if caller.id == "catalog-loss" && required {
                return Err(error(401, "workbuddy_delegate_source_unavailable", "Fixture login expired"));
            }
            if caller.id == "slow-peer" && !excluded.is_empty() {
                self.selecting.notify_one();
                return std::future::pending().await;
            }
            let (model, pinned) = if model == "workbuddy/secondary-only" {
                if required && pinned != Some(OTHER) {
                    return Err(error(
                        403,
                        "workbuddy_acp_model_unavailable",
                        "Unsupported model",
                    ));
                }
                ("workbuddy/fixture-model", Some(OTHER))
            } else {
                (model, pinned)
            };
            let mut selected = self
                .fixture
                .workbuddy_delegate_route(caller, model, pinned, required, effort, excluded)
                .await?
                .unwrap();
            match caller.id.as_str() {
                "legacy" => {
                    selected.route.account_id = "pre-upgrade-id".into();
                    selected.shared_model_catalog = false;
                }
                "rotate" => selected.shared_model_catalog = false,
                "catalog-ok" if required => selected.access_token = "fixture-rotated-on-recheck".into(),
                "catalog-other" if required => selected.source_generation = "different-tenant".into(),
                "level" if selected.route.owner_id == FIRST => selected.effort = "high".into(),
                _ => {}
            }
            Ok(Some(selected))
        })
    }
}

struct Harness {
    _root: tempfile::TempDir,
    grants: Arc<Grants>,
    server: server::Handle,
    held: Option<Admission>,
}

impl Harness {
    async fn new(wait: u64) -> Self {
        let root = tempfile::tempdir().unwrap();
        let grants = Arc::new(Grants {
            fixture: TransportHost(None),
            revoked: AtomicBool::new(false),
            selecting: tokio::sync::Notify::new(),
        });
        let mut config = settings();
        config.account_concurrency_wait_ms = wait;
        config.account_ids = vec![FIRST.to_owned(), OTHER.to_owned()];
        config.max_account_concurrency = 3;
        config.account_concurrency_limits.insert(FIRST.into(), 1);
        let server = server::start_with_acp(
            "127.0.0.1:0".parse().unwrap(),
            grants.clone(),
            root.path().join("identity.sqlite"),
            Default::default(),
            Some(&config),
        )
        .await
        .unwrap();
        let mut held = ticket(&server.acp_registry(), "running", false);
        let (_keep, stop) = watch::channel(false);
        assert!(held.acquire(FIRST, false, StopSignal(stop)).await.unwrap());
        Self {
            _root: root,
            grants,
            server,
            held: Some(held),
        }
    }

    fn send(&self, key: &str) -> tokio::task::JoinHandle<reqwest::Response> {
        self.send_model(key, "workbuddy/fixture-model", "hello")
    }

    fn send_model(
        &self,
        key: &str,
        model: &str,
        text: &str,
    ) -> tokio::task::JoinHandle<reqwest::Response> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap();
        let mut body = json!({"model":model, "input":text});
        if key == "level" {
            body["reasoning"] = json!({"effort":"high"});
        }
        let request = client
            .post(format!("http://{}/v1/responses", self.server.addr))
            .bearer_auth(key)
            .header("thread-id", "waiting")
            .json(&body);
        tokio::spawn(async move { request.send().await.unwrap() })
    }
}

#[tokio::test]
async fn legacy_key_and_shared_member_reserve_the_same_source() {
    let mut h = Harness::new(0).await;
    let response = h.send("legacy").await.unwrap();
    assert_eq!(response.status(), 429);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "account_busy"
    );
    drop(h.held.take());
    assert_eq!(h.server.acp_status(false).executing, 0);
    h.server.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn revalidate_bearer_after_wait_even_when_key_id_still_exists() {
    let mut h = Harness::new(4000).await;
    let send = h.send("rotate");
    tokio::time::timeout(Duration::from_secs(3), async {
        while h.server.acp_status(false).waiting == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    h.grants.revoked.store(true, Ordering::SeqCst);
    drop(h.held.take());
    assert_eq!(send.await.unwrap().status(), 401);
    assert_eq!(h.server.acp_status(false).executing, 0);
    assert_eq!(h.server.acp_status(false).resident, 0);

    h.server.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn admission_never_drops_explicit_effort_to_route_around_a_busy_member() {
    let mut h = Harness::new(0).await;
    let response = h.send("level").await.unwrap();
    assert_eq!(response.status(), 429);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "account_busy"
    );
    assert_eq!(h.server.acp_status(false).resident, 0);
    h.server.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn a_slow_peer_lookup_occupies_a_queue_slot_until_local_timeout() {
    let mut h = Harness::new(600).await;
    let send = h.send("slow-peer");
    tokio::time::timeout(Duration::from_secs(3), h.grants.selecting.notified())
        .await
        .unwrap();
    let waiting = h.server.acp_status(false).waiting;
    let response = send.await.unwrap();
    assert_eq!((waiting, response.status().as_u16()), (1, 429));
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "account_busy"
    );
    assert_eq!(h.server.acp_status(false).waiting, 0);
    h.server.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn a_completed_turn_is_only_a_preference_when_the_next_model_requires_another_member() {
    let mut h = Harness::new(2500).await;
    let registry = h.server.acp_registry();
    drop(h.held.take());
    assert_eq!(h.send("follow").await.unwrap().status(), 200);
    let (_keep, stop) = watch::channel(false);
    let owner = Owner {
        caller_id: "follow".into(),
        thread_id: "waiting".into(),
    };
    let key = (owner.caller_id.clone(), owner.thread_id.clone());
    let turn = registry
        .start_pool_turn(&owner, false, StopSignal(stop))
        .await
        .unwrap();
    let next = h.send_model("follow", "workbuddy/secondary-only", "a different model");
    tokio::time::timeout(Duration::from_secs(3), async {
        while registry.index.lock().unwrap().pool_turns[&key].strong_count() < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    drop(turn);
    let next = next.await.unwrap();
    let status = next.status();
    let body: Value = next.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(h.server.acp_status(false).executing, 0);
    h.server.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn six_independent_requests_share_three_slots_per_acp_member() {
    let root = tempfile::tempdir().unwrap();
    let mut config = settings();
    config.account_ids = vec![FIRST.into(), "antigravity-oauth:fixture-account".into()];
    config.account_concurrency_limits.clear();
    config.max_account_concurrency = 3;
    config.account_concurrency_wait_ms = 15000;
    // Keep each request on its only source, without consuming free slots
    // from a different member to hide a broken per-account limit.
    config.routing_strategy =
        crate::models::codex_local_access::CodexLocalAccessRoutingStrategy::SingleAccount;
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
        .timeout(Duration::from_secs(25))
        .build()
        .unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let mut requests = Vec::new();
        for n in 0..6 {
            let request = client
                .post(format!("http://{}/v1/responses", gateway.addr))
                .bearer_auth("fixture-key")
                .header("thread-id", format!("{platform}-{n}"))
                .json(&json!({
                    "model": format!("{platform}/fixture-model"),
                    "input": "acp idle probe quiet",
                }));
            requests.push(tokio::spawn(request.send()));
        }
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let status = gateway.acp_status(false);
                assert!(status.executing <= 3, "{platform}: {status:?}");
                if status.executing + status.waiting == 6 {
                    assert_eq!((status.executing, status.waiting), (3, 3));
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let mut ids = std::collections::HashSet::new();
        for request in requests {
            let response = request.await.unwrap().unwrap();
            let status = response.status();
            let body: Value = response.json().await.unwrap();
            assert_eq!(status, 200, "{platform}: {body}");
            assert!(ids.insert(body["id"].as_str().unwrap().to_owned()));
        }
        let after = gateway.acp_status(false);
        assert_eq!((after.executing, after.waiting), (0, 0));
    }
    gateway.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn catalog_cooldown_rechecks_both_caller_and_source_before_another_launch() {
    for (key, expected) in [
        ("catalog-loss", "workbuddy_delegate_source_unavailable"),
        ("catalog-rotate", "invalid_api_key"),
        ("catalog-other", "workbuddy_delegate_source_changed"),
        ("catalog-ok", ""),
    ] {
        let mut h = Harness::new(3000).await;
        drop(h.held.take());
        let reg = h.server.acp_registry();
        let profile = SessionFiles::new(&reg.workbuddy_sessions, key, "waiting")
            .profile_root(FIRST)
            .join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("fixture-catalog.json"),
            json!({"failures":1,"ageMs":13000}).to_string(),
        ).unwrap();
        let calls = profile.join("fixture-catalog-events");
        let pending = h.send(key);
        tokio::time::timeout(Duration::from_secs(3), async {
            while !calls.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        if key == "catalog-rotate" {
            h.grants.revoked.store(true, Ordering::SeqCst);
        }
        let response = pending.await.unwrap();
        let events = std::fs::read_to_string(calls).unwrap();
        if expected.is_empty() {
            assert_eq!(response.status(), 200);
            assert_eq!(events, "session/new\nupdated-credential\nsession/new\nsession/prompt\n");
        } else {
            let status = if key == "catalog-other" { 409 } else { 401 };
            assert_eq!(response.status(), status, "{key}: {events}");
            assert_eq!(response.json::<Value>().await.unwrap()["error"]["code"], expected);
            assert_eq!(events, "session/new\n");
        }
        assert_eq!(h.server.acp_status(false).executing, 0);
        h.server.shutdown(Duration::from_secs(2)).await.unwrap();
    }
}
