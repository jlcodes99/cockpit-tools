// Real native route selection with synthetic accounts only. All installation
// identities and profile reads are confined to each fixture's temporary root.
use super::*;
use base64::Engine;

fn fixture(
    reset: Option<i64>,
) -> (
    tempfile::TempDir,
    NativeHostBridge,
    native_contract::RouteRequest,
) {
    let root = tempfile::tempdir().unwrap();
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture-primary-key",
        "accountIds": ["pool-a", "pool-b"], "createdAt": 1, "updatedAt": 2
    }))
    .unwrap();
    collection.max_account_concurrency = 1;
    collection.account_concurrency_wait_ms = 0;
    collection.max_retry_interval_ms = 0;
    collection.session_affinity = false;
    collection.bound_oauth_quota_reserve = None;
    let mut host = NativeHostBridge::for_collection(collection);
    host.profile_dir = Some(root.path().to_path_buf());
    let model = api_service_routable_codex_model_ids()
        .into_iter()
        .find(|model| !native_is_reserve_model(model))
        .unwrap();
    let mut owner = CodexAccount::new(
        "pool-a".into(),
        "fixture@example.invalid".into(),
        crate::models::codex::CodexTokens {
            access_token: format!(
                "e30.{}.fixture",
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(json!({"exp": chrono::Utc::now().timestamp() + 86400}).to_string())
            ),
            refresh_token: None,
            id_token: "fixture-id".into(),
        },
    );
    owner.plan_type = Some("plus".into());
    owner.egress_proxy_disabled = true;
    owner.usage_updated_at = Some(chrono::Utc::now().timestamp());
    owner.quota = Some(
        serde_json::from_value(json!({
            "hourly_percentage": 0, "weekly_percentage": 70,
            "hourly_window_present": true, "weekly_window_present": true,
            "hourly_reset_time": reset
        }))
        .unwrap(),
    );
    let mut backup = owner.clone();
    backup.id = "pool-b".into();
    backup.auth_mode = CodexAuthMode::Apikey;
    backup.openai_api_key = Some("fixture-unused-api-key".into());
    backup.api_base_url = Some("http://127.0.0.1:1/v1".into());
    backup.api_wire_api = Some("responses".into());
    backup.api_model_catalog = vec![model.clone()];
    host.account_overrides.insert(owner.id.clone(), owner);
    host.account_overrides.insert(backup.id.clone(), backup);
    let request = native_contract::RouteRequest {
        model,
        session_id: Some("owner-quota-fixture".into()),
        thread_id: Some("owner-quota-fixture".into()),
        parent_thread_id: None,
        preferred_account_id: Some("pool-a".into()),
        soft_preferred_account_id: None,
        target_account_id: None,
        force_refresh: false,
        image_generation_requested: false,
        image_input: false,
        excluded_account_ids: vec![],
        requires_permit: true,
        auxiliary: None,
        required_capabilities: vec![],
        capability_fallback_from: None,
    };
    (root, host, request)
}

fn caller() -> native_contract::Caller {
    native_contract::Caller {
        id: NATIVE_PRIMARY_CALLER.into(),
        label: "Fixture caller".into(),
    }
}

fn set_owner_usable(host: &mut NativeHostBridge) {
    host.account_overrides
        .get_mut("pool-a")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .hourly_percentage = 60;
}

fn assert_terminal_owner(error: &native_contract::ServiceError, known_reset: Option<i64>) {
    assert_eq!((error.status, error.code), (429, "usage_limit_reached"));
    let details = error
        .response_error
        .as_ref()
        .expect("terminal quota details");
    assert_eq!(details["type"], "usage_limit_reached");
    assert_eq!(details["code"], "usage_limit_reached");
    assert!(error.owner_quota.is_some());
    assert_eq!(details["message"], error.message);
    if let Some(reset) = known_reset {
        assert!(error.retry_after.is_some());
        let actual = details["resets_at"].as_i64().expect("known absolute reset");
        assert!(
            (reset - 1..=reset + 1).contains(&actual),
            "expected {reset}, got {actual}"
        );
    } else {
        assert!(error.retry_after.is_none());
        assert!(details.get("resets_at").is_none());
    }
}

#[tokio::test]
async fn owner_quota_known_and_unknown_reset_are_terminal_without_rebuild() {
    for (known, backup_ready) in [(true, true), (false, true), (true, false), (false, false)] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, request) = fixture(reset);
        if !backup_ready {
            let mut backup = host.account_overrides["pool-a"].clone();
            backup.id = "pool-b".into();
            host.account_overrides.insert(backup.id.clone(), backup);
        }
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_terminal_owner(&error, reset);
        assert_eq!(error.retry_after.is_some(), known);
        assert_eq!(
            error.owner_quota.as_ref().unwrap().backup_available,
            backup_ready
        );
        assert!(
            host.gates.lock().unwrap().is_empty(),
            "unavailable owner must not reach admission"
        );
    }
}

#[tokio::test]
async fn owner_quota_confirmed_exhaustion_overrides_stale_snapshot_and_disabled_cooling() {
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    host.collection_override.as_mut().unwrap().disable_cooling = true;
    native_mark_quota_exhausted_at_key(
        &mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("pool-a", &request.model),
        Some(Duration::from_secs(3600)),
        Instant::now(),
    );
    let error = native_contract::Host::route(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    assert_terminal_owner(&error, None);
    assert!(host.gates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn owner_quota_confirmed_backoff_never_invents_an_absolute_reset() {
    for (snapshot_known, hint) in [
        (false, None),
        (true, None),
        (true, Some(Duration::from_secs(3600))),
    ] {
        let reset = snapshot_known.then(|| chrono::Utc::now().timestamp() + 60);
        let (_root, mut host, request) = fixture(reset);
        if !snapshot_known {
            set_owner_usable(&mut host);
        }
        native_mark_quota_exhausted_at_key(
            &mut host.cooldowns.lock().unwrap(),
            native_oauth_quota_key("pool-a", &request.model),
            hint,
            Instant::now(),
        );
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_terminal_owner(&error, None);
        assert!(
            error.retry_after.is_none(),
            "scheduler backoff must not imply a proven reset"
        );
        assert!(host.gates.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn owner_quota_rebuildable_history_keeps_official_backup_route() {
    for known in [true, false] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, mut request) = fixture(reset);
        host.collection_override
            .as_mut()
            .unwrap()
            .max_retry_interval_ms = 120_000;
        let error = tokio::time::timeout(
            Duration::from_secs(2),
            native_contract::Host::route_for_rebuild(&host, &caller(), request.clone()),
        )
        .await
        .unwrap()
        .err()
        .unwrap();
        assert_eq!(
            (error.status, error.code),
            if known {
                (503, "account_cooling")
            } else {
                (409, "account_binding_unavailable")
            }
        );
        assert!(
            error.retry_after.is_none(),
            "a ready backup must not wait on the owner"
        );
        if known {
            assert!(
                error.response_error.as_ref().unwrap()["resets_in_seconds"]
                    .as_u64()
                    .unwrap()
                    >= 3590
            );
        }
        // The mapping layer performs this exact owner exclusion only after it
        // has verified a rebuild. This checks the real replacement selection.
        request
            .excluded_account_ids
            .push(request.preferred_account_id.take().unwrap());
        let replacement = native_contract::Host::route(&host, &caller(), request)
            .await
            .unwrap();
        assert_eq!(replacement.account_id, "pool-b");
    }
}

#[tokio::test]
async fn owner_quota_short_reset_naturally_recovers_within_wait_budget() {
    let reset = chrono::Utc::now().timestamp() + 2;
    let (_root, mut host, request) = fixture(Some(reset));
    host.collection_override
        .as_mut()
        .unwrap()
        .max_retry_interval_ms = 3000;
    assert!(now_ms() < reset * 1000);
    // The in-memory backoff overlaps the authoritative reset. It must not
    // prevent an internal retry or become a public hint.
    native_mark_quota_exhausted_at_key(
        &mut host.cooldowns.lock().unwrap(),
        native_oauth_quota_key("pool-a", &request.model),
        None,
        Instant::now(),
    );
    let route = tokio::time::timeout(
        Duration::from_secs(5),
        native_contract::Host::route(&host, &caller(), request),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(route.account_id, "pool-a");
    assert!(
        now_ms() >= reset * 1000,
        "must never send before quota reset"
    );
    assert_eq!(
        host.account_overrides["pool-a"]
            .quota
            .as_ref()
            .unwrap()
            .hourly_percentage,
        0,
        "recovery must be time-based, not an artificially refreshed snapshot"
    );
}

#[tokio::test]
async fn owner_quota_unconfirmed_rate_limit_keeps_official_cooling_semantics() {
    for rebuild in [false, true] {
        let (_root, mut host, request) = fixture(None);
        set_owner_usable(&mut host);
        native_upsert_cooldown(
            &mut host.cooldowns.lock().unwrap(),
            "pool-a",
            &request.model,
            429,
            Some(Duration::from_secs(3600)),
            false,
            Instant::now(),
        );
        let error = native_select_route_with_owner_wait(&host, &caller(), request, rebuild)
            .await
            .err()
            .unwrap();
        assert_eq!((error.status, error.code), (503, "account_cooling"));
        assert!(
            error.retry_after.is_none(),
            "official maxwait must suppress long Retry-After"
        );
        let details = error.response_error.as_ref().unwrap();
        assert!(details["resets_in_seconds"].as_u64().unwrap() >= 3590);
        assert!(details.get("type").is_none());
        assert!(details.get("resets_at").is_none());
    }
}

#[tokio::test]
async fn owner_quota_soft_cooling_does_not_become_usage_exhaustion() {
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    native_upsert_cooldown(
        &mut host.cooldowns.lock().unwrap(),
        "pool-a",
        &request.model,
        503,
        Some(Duration::from_secs(60)),
        false,
        Instant::now(),
    );
    let route = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(route.account_id, "pool-a");
}

#[tokio::test]
async fn owner_quota_reserved_allowance_and_static_denials_keep_their_own_errors() {
    for denial in [
        "pool-floor",
        "bound-reserve",
        "reauthorize",
        "removed",
        "model",
        "excluded",
        "paused",
    ] {
        let (_root, mut host, mut request) = fixture(Some(chrono::Utc::now().timestamp() + 3600));
        match denial {
            "pool-floor" => {
                set_owner_usable(&mut host);
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .account_quota_floors
                    .insert(
                        "pool-a".into(),
                        CodexLocalAccessQuotaFloors {
                            hourly_percent: Some(80),
                            weekly_percent: None,
                        },
                    );
            }
            "bound-reserve" => {
                set_owner_usable(&mut host);
                let collection = host.collection_override.as_mut().unwrap();
                collection.bound_oauth_account_id = Some("pool-a".into());
                collection.bound_oauth_quota_reserve = Some(CodexLocalAccessQuotaReserve {
                    hourly_percent: 80,
                    weekly_percent: 10,
                    strict: false,
                    safety_margin_percent: 0,
                });
            }
            "reauthorize" => {
                host.account_overrides
                    .get_mut("pool-a")
                    .unwrap()
                    .requires_reauth = true
            }
            "removed" => {
                host.collection_override.as_mut().unwrap().account_ids = vec!["pool-b".into()]
            }
            "model" => {
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .account_model_rules = serde_json::from_value(
                    json!([{"accountId":"pool-a", "excludedModels":[request.model.clone()]}]),
                )
                .unwrap()
            }
            "excluded" => request.excluded_account_ids.push("pool-a".into()),
            "paused" => {
                host.collection_override
                    .as_mut()
                    .unwrap()
                    .paused_account_ids = vec!["pool-a".into()]
            }
            _ => unreachable!(),
        }
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        let expected = match denial {
            "pool-floor" | "bound-reserve" => (429, "quota_reserved"),
            "paused" => (503, "service_member_paused"),
            _ => (409, "account_binding_unavailable"),
        };
        assert_eq!((error.status, error.code), expected, "{denial}");
        assert!(host.gates.lock().unwrap().is_empty(), "{denial}");
    }
}

#[tokio::test]
async fn owner_quota_queued_exhaustion_rechecks_evidence_and_releases_permits() {
    for (confirmed, rebuild) in [(true, false), (true, true), (false, false)] {
        let (_root, mut host, request) = fixture(None);
        set_owner_usable(&mut host);
        host.collection_override
            .as_mut()
            .unwrap()
            .account_concurrency_wait_ms = 1000;
        let caller = caller();
        let busy = native_contract::Host::route(&host, &caller, request.clone())
            .await
            .unwrap();
        let mut queued = Box::pin(native_select_route_with_owner_wait(
            &host,
            &caller,
            request.clone(),
            rebuild,
        ));
        tokio::select! {
            _ = &mut queued => panic!("route completed before entering concurrency queue"),
            result = tokio::time::timeout(Duration::from_secs(2), async {
                while host.account_waiters.load(Ordering::Acquire) == 0 { tokio::task::yield_now().await; }
            }) => result.expect("route did not enter concurrency queue"),
        }
        if confirmed {
            native_mark_quota_exhausted(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                Some(Duration::from_secs(3600)),
                Instant::now(),
            );
        } else {
            native_upsert_cooldown(
                &mut host.cooldowns.lock().unwrap(),
                "pool-a",
                &request.model,
                429,
                Some(Duration::from_secs(3600)),
                false,
                Instant::now(),
            );
        }
        drop(busy);
        let error = tokio::time::timeout(Duration::from_millis(500), queued)
            .await
            .unwrap()
            .err()
            .unwrap();
        if confirmed && !rebuild {
            assert_terminal_owner(&error, None);
        } else {
            assert_eq!((error.status, error.code), (503, "account_cooling"));
            assert!(error.retry_after.is_none());
            assert!(
                error.response_error.as_ref().unwrap()["resets_in_seconds"]
                    .as_u64()
                    .unwrap()
                    >= 3590
            );
        }
        assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
        assert!(host
            .gates
            .lock()
            .unwrap()
            .values()
            .all(|gate| gate.available_permits() == 1));
    }
}

#[tokio::test]
async fn owner_quota_queued_refresh_reloads_persisted_snapshot() {
    const CHILD_DATA_DIR: &str = "COCKPIT_OWNER_QUOTA_TEST_CHILD_DIR";
    let Some(data_dir) = std::env::var_os(CHILD_DATA_DIR) else {
        let data_dir = tempfile::tempdir().unwrap();
        let test = format!(
            "{}::owner_quota_queued_refresh_reloads_persisted_snapshot",
            module_path!().split_once("::").unwrap().1
        );
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test])
            .env(CHILD_DATA_DIR, data_dir.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", data_dir.path())
            .env("COCKPIT_TOOLS_DATA_DIR", data_dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    };
    let data_dir = PathBuf::from(data_dir);
    assert_eq!(crate::modules::account::get_data_dir().unwrap(), data_dir);
    let accounts_dir = data_dir.join("codex_accounts");
    fs::create_dir(&accounts_dir).unwrap();
    let account_path = accounts_dir.join("pool-a.json");
    let (_root, mut host, request) = fixture(None);
    set_owner_usable(&mut host);
    host.collection_override
        .as_mut()
        .unwrap()
        .account_concurrency_wait_ms = 5_000;
    let caller = caller();
    let busy = native_contract::Host::route(&host, &caller, request.clone())
        .await
        .unwrap();
    let mut account = host.account_overrides.remove("pool-a").unwrap();
    fs::write(&account_path, serde_json::to_vec(&account).unwrap()).unwrap();
    let mut queued = native_contract::Host::route(&host, &caller, request);
    tokio::select! {
        _ = &mut queued => panic!("route completed before entering concurrency queue"),
        result = tokio::time::timeout(Duration::from_secs(2), async {
            while host.account_waiters.load(Ordering::Acquire) == 0 { tokio::task::yield_now().await; }
        }) => result.expect("route did not enter concurrency queue"),
    }
    let reset = chrono::Utc::now().timestamp() + 60;
    let quota = account.quota.as_mut().unwrap();
    quota.hourly_percentage = 0;
    quota.hourly_reset_time = Some(reset);
    fs::write(&account_path, serde_json::to_vec(&account).unwrap()).unwrap();
    assert!(host.cooldowns.lock().unwrap().is_empty());
    drop(busy);
    let error = queued
        .await
        .err()
        .expect("refreshed quota must block dispatch");
    assert_terminal_owner(&error, Some(reset));
    assert_eq!(host.account_waiters.load(Ordering::Acquire), 0);
    assert!(host
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[tokio::test]
async fn owner_quota_all_pool_exhaustion_retains_official_terminal_format() {
    for known in [true, false] {
        let reset = known.then(|| chrono::Utc::now().timestamp() + 3600);
        let (_root, mut host, mut request) = fixture(reset);
        let mut backup = host.account_overrides["pool-a"].clone();
        backup.id = "pool-b".into();
        host.account_overrides.insert(backup.id.clone(), backup);
        request.preferred_account_id = None;
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_eq!((error.status, error.code), (429, "usage_limit_reached"));
        assert!(error.message.starts_with("All compatible accounts"));
        let details = error.response_error.as_ref().unwrap();
        assert_eq!(details["type"], "usage_limit_reached");
        assert_eq!(details["code"], "usage_limit_reached");
        assert_eq!(details.get("resets_at").is_some(), known);
        assert_eq!(error.retry_after.is_some(), known);
        assert!(host.gates.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn owner_quota_rebuildable_without_backup_keeps_bounded_cooling_information() {
    let (_root, mut host, request) = fixture(Some(chrono::Utc::now().timestamp() + 3600));
    host.collection_override.as_mut().unwrap().account_ids = vec!["pool-a".into()];
    let error = native_contract::Host::route_for_rebuild(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    assert_eq!((error.status, error.code), (503, "account_cooling"));
    assert!(error.retry_after.is_none());
    assert!(
        error.response_error.as_ref().unwrap()["resets_in_seconds"]
            .as_u64()
            .unwrap()
            >= 3590
    );
}

struct OwnerQuotaHttpHost {
    bridge: TokioMutex<NativeHostBridge>,
    upstream: String,
    rebuild_enabled: AtomicBool,
    selections: Mutex<Vec<(bool, native_contract::RouteRequest)>>,
    reports: Mutex<Vec<native_contract::RequestReport>>,
}

impl OwnerQuotaHttpHost {
    async fn select(
        &self,
        caller: &native_contract::Caller,
        request: native_contract::RouteRequest,
        rebuild: bool,
    ) -> Result<native_contract::Route, native_contract::ServiceError> {
        self.selections
            .lock()
            .unwrap()
            .push((rebuild, request.clone()));
        let bridge = self.bridge.lock().await;
        let mut route = if rebuild {
            native_contract::Host::route_for_rebuild(&*bridge, caller, request).await?
        } else {
            native_contract::Host::route(&*bridge, caller, request).await?
        };
        // Preserve account, credential namespace, quota decisions and permit.
        // Only the selected transport is redirected into this test's listener.
        route.base_url = format!("{}/{}", self.upstream, route.account_id);
        route.client = reqwest::Client::builder().no_proxy().build().unwrap();
        Ok(route)
    }
}

impl native_contract::Host for OwnerQuotaHttpHost {
    fn authorize<'a>(
        &'a self,
        bearer: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Caller, native_contract::ServiceError>,
    > {
        Box::pin(async move {
            native_contract::Host::authorize(&*self.bridge.lock().await, bearer).await
        })
    }

    fn route<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(self.select(caller, request, false))
    }

    fn route_for_rebuild<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
        request: native_contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<native_contract::Route, native_contract::ServiceError>,
    > {
        Box::pin(self.select(caller, request, true))
    }

    fn models<'a>(
        &'a self,
        caller: &'a native_contract::Caller,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, native_contract::ServiceError>> {
        Box::pin(
            async move { native_contract::Host::models(&*self.bridge.lock().await, caller).await },
        )
    }

    fn execution_policy(
        &self,
    ) -> futures_util::future::BoxFuture<
        '_,
        Result<native_contract::ExecutionPolicy, native_contract::ServiceError>,
    > {
        Box::pin(async move {
            Ok(native_contract::ExecutionPolicy {
                // Explicit capability injection supported by the production
                // contract. False models a host unable to safely rebuild; it
                // does not fake a selector error or alter the HTTP result.
                account_switch_rebuild: self.rebuild_enabled.load(Ordering::Acquire),
                total_timeout: Duration::from_secs(8),
                open_timeout: Duration::from_secs(3),
                idle_timeout: Duration::from_secs(3),
                retry_max_delay: Duration::ZERO,
                credential_retries: 2,
                send_retries: 0,
                status_retries: 0,
                bootstrap_retries: 0,
                ..Default::default()
            })
        })
    }

    fn record(
        &self,
        report: native_contract::RequestReport,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async move {
            self.reports.lock().unwrap().push(report);
        })
    }
}

struct OwnerQuotaHttpTask(tokio::task::JoinHandle<()>);

impl Drop for OwnerQuotaHttpTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn owner_quota_http_cipher() -> String {
    // A known Fernet transport shape, not valid encryption or a real credential.
    let mut bytes = vec![91; 73];
    bytes[0] = 0x80;
    bytes[1..9].fill(0);
    base64::engine::general_purpose::URL_SAFE.encode(bytes)
}

async fn owner_quota_http_roundtrip(known_reset: bool, rebuild_enabled: bool, compact: bool) {
    use axum::{body::Body, routing::post, Json, Router};

    // A past reset permits the initial response while the quota remains 0%.
    // Install the future/unknown window exactly once before the continuation.
    let (root, mut bridge, request) = fixture(Some(chrono::Utc::now().timestamp() - 1));
    let model = request.model.clone();
    bridge
        .collection_override
        .as_mut()
        .unwrap()
        .custom_routing_rules = serde_json::from_value(json!([{
        "accountId": "pool-a", "priority": 0, "weight": 1, "isPreferred": true
    }]))
    .unwrap();
    let first_output = json!([{
        "type": "reasoning", "id": "rs_owner_quota_fixture", "summary": [],
        "encrypted_content": owner_quota_http_cipher()
    }]);
    let calls = Arc::new(Mutex::new(Vec::<(String, Value, bool)>::new()));
    let upstream_response = post({
        let calls = calls.clone();
        let first_output = first_output.clone();
        move |axum::extract::Path(account): axum::extract::Path<String>,
              axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
              Json(body): Json<Value>| {
            let calls = calls.clone();
            let first_output = first_output.clone();
            async move {
                let compaction = uri.path().ends_with("/compact");
                let count = {
                    let mut calls = calls.lock().unwrap();
                    calls.push((account, body, compaction));
                    calls.len()
                };
                if compaction {
                    return axum::response::IntoResponse::into_response(Json(json!({
                        "id": "resp_owner_quota_compact", "object": "response.compaction",
                        "output": [{"type": "compaction", "encrypted_content": owner_quota_http_cipher()}]
                    })));
                }
                let output = if count == 1 {
                    first_output
                } else {
                    json!([{
                        "type": "message", "id": "msg_owner_quota_resumed", "role": "assistant",
                        "content": [{"type": "output_text", "text": "resumed on backup"}]
                    }])
                };
                let mut events = String::new();
                for (index, item) in output.as_array().unwrap().iter().enumerate() {
                    events.push_str(&format!(
                        "data: {}\n\n",
                        json!({
                            "type": "response.output_item.done", "output_index": index, "item": item
                        })
                    ));
                }
                events.push_str(&format!("data: {}\n\n", json!({
                    "type": "response.completed", "response": {
                        "id": format!("resp_owner_quota_{count}"), "status": "completed", "output": output
                    }
                })));
                axum::response::Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from(events))
                    .unwrap()
            }
        }
    });
    let app = Router::new()
        .route("/{account}/responses", upstream_response.clone())
        .route("/{account}/responses/compact", upstream_response);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    let mut upstream_task = OwnerQuotaHttpTask(tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    }));
    let host = Arc::new(OwnerQuotaHttpHost {
        bridge: TokioMutex::new(bridge),
        upstream,
        // Establish a real accepted generation before changing the capability.
        // No test code injects an owner into RouteRequest or the identity store.
        rebuild_enabled: AtomicBool::new(true),
        selections: Mutex::new(Vec::new()),
        reports: Mutex::new(Vec::new()),
    });
    let mut service = native_api::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        root.path().join("http-identity.sqlite"),
        native_api::Options::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let url = format!("http://{}/v1/responses", service.addr);
    let send = |endpoint: &str, body: Value| {
        client
            .post(format!("{url}{endpoint}"))
            .bearer_auth("fixture-primary-key")
            .header("session-id", "owner-quota-http-session")
            .header("thread-id", "owner-quota-http-thread")
            .json(&body)
            .send()
    };
    let user = json!({"type": "message", "role": "user", "content": [
        {"type": "input_text", "text": "synthetic first turn"}
    ]});
    let first = send(
        "",
        json!({"model": model, "stream": false, "input": [user.clone()]}),
    )
    .await
    .unwrap();
    let first_status = first.status();
    let first: Value = first.json().await.unwrap();
    assert_eq!(first_status, 200, "{first}");
    assert_eq!(first["output"], first_output);
    assert_eq!(calls.lock().unwrap()[0].0, "pool-a");
    // Existing accepted scope retains its owner when migrations are disabled.
    // This is a supported host capability transition, not a fabricated pin.
    host.rebuild_enabled
        .store(rebuild_enabled, Ordering::Release);
    let reset = known_reset.then(|| chrono::Utc::now().timestamp() + 3600);
    {
        let mut bridge = host.bridge.lock().await;
        let quota = bridge
            .account_overrides
            .get_mut("pool-a")
            .unwrap()
            .quota
            .as_mut()
            .unwrap();
        assert_eq!(quota.hourly_percentage, 0);
        quota.hourly_reset_time = reset;
    }
    let mut input = vec![user.clone()];
    input.extend(first["output"].as_array().unwrap().iter().cloned());
    input.push(json!({"type": "message", "role": "user", "content": [
        {"type": "input_text", "text": "synthetic continuation"}
    ]}));
    let original_input = Value::Array(input.clone());
    let continuation_body = if compact {
        json!({"model": model, "input": input})
    } else {
        json!({"model": model, "stream": false, "input": input})
    };
    let continuation = send(if compact { "/compact" } else { "" }, continuation_body)
        .await
        .unwrap();
    let status = continuation.status();
    let retry_after = continuation
        .headers()
        .get("retry-after")
        .map(|value| value.to_str().unwrap().to_owned());
    let body: Value = continuation.json().await.unwrap();

    // Close both listeners before outcome assertions, including baseline-red
    // runs. Drop guards also abort test-owned tasks if earlier setup panics.
    service.shutdown(Duration::from_secs(3)).await.unwrap();
    upstream_task.0.abort();
    let stopped = (&mut upstream_task.0).await.unwrap_err();
    assert!(stopped.is_cancelled());

    let calls = calls.lock().unwrap();
    let selections = host.selections.lock().unwrap();
    if rebuild_enabled {
        assert_eq!(status, 200, "{body}");
        if compact {
            assert_eq!(body["object"], "response.compaction");
            assert_eq!(body["output"][0]["type"], "compaction");
        } else {
            assert_eq!(body["output"][0]["content"][0]["text"], "resumed on backup");
        }
        assert_eq!(
            calls
                .iter()
                .map(|(account, _, _)| account.as_str())
                .collect::<Vec<_>>(),
            ["pool-a", "pool-b"]
        );
        assert!(
            selections
                .iter()
                .any(|(rebuild, request)| *rebuild == !compact
                    && request.preferred_account_id.as_deref() == Some("pool-a")),
            "mapping must check the owner through the route appropriate to the endpoint"
        );
        assert_eq!(calls[1].2, compact);
        assert!(
            selections
                .iter()
                .any(|(_, request)| request.preferred_account_id.is_none()
                    && request.excluded_account_ids.iter().any(|id| id == "pool-a")),
            "mapping must explicitly exclude the exhausted owner for the replacement"
        );
        assert!(calls[1].1.get("previous_response_id").is_none());
        assert_eq!(
            calls[1].1["input"], original_input,
            "the actual backup request must preserve every original input item in order"
        );
        assert_eq!(
            calls[1].1["input"][1]["encrypted_content"], first_output[0]["encrypted_content"],
            "the original encrypted payload must survive byte-for-byte"
        );
        assert!(
            calls[1].1["input"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item == &user),
            "the original user input must survive the actual rebuild"
        );
        assert!(calls[1].1["input"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["content"][0]["text"] == "synthetic continuation"));
    } else {
        assert_eq!(status, 429, "{body}");
        assert_eq!(body["error"]["code"], "usage_limit_reached");
        assert_eq!(body["error"]["type"], "usage_limit_reached");
        assert!(body["error"]["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()));
        assert_eq!(
            calls.len(),
            1,
            "the exhausted owner and ready backup must receive no continuation"
        );
        assert!(selections.iter().skip(1).any(|(rebuild, request)| !*rebuild
            && request.preferred_account_id.as_deref() == Some("pool-a")));
        assert!(!selections.iter().any(|(rebuild, _)| *rebuild));
        if let Some(reset) = reset {
            assert!(retry_after.as_deref().unwrap().parse::<u64>().unwrap() >= 3590);
            assert_eq!(body["error"]["resets_at"], reset);
        } else {
            assert!(retry_after.is_none());
            assert!(body["error"].get("resets_at").is_none());
        }
    }
    drop(selections);
    drop(calls);
    let bridge = host.bridge.lock().await;
    assert_eq!(bridge.account_waiters.load(Ordering::Acquire), 0);
    assert!(bridge
        .gates
        .lock()
        .unwrap()
        .values()
        .all(|gate| gate.available_permits() == 1));
}

#[tokio::test]
async fn owner_quota_http_terminal_response_preserves_known_and_unknown_reset() {
    for known in [true, false] {
        owner_quota_http_roundtrip(known, false, false).await;
    }
}

#[tokio::test]
async fn owner_quota_http_verified_mapping_rebuild_reaches_ready_backup() {
    for known in [true, false] {
        owner_quota_http_roundtrip(known, true, false).await;
    }
}

#[tokio::test]
async fn owner_quota_http_compact_retains_verified_binding_recovery() {
    owner_quota_http_roundtrip(false, true, true).await;
}
