//! Quota-floor routing without upstream requests or real user profiles.
use super::*;

fn pool(
    now: i64,
) -> (
    tempfile::TempDir,
    NativeHostBridge,
    native_contract::RouteRequest,
) {
    let (root, mut host, mut request) = fixture(Some(now + 7200));
    request.preferred_account_id = None;
    let config = host.collection_override.as_mut().unwrap();
    let mut first = host.account_overrides["pool-a"].clone();
    first.quota.as_mut().unwrap().hourly_percentage = 8;
    let mut second = first.clone();
    second.id = "pool-b".into();
    second.quota.as_mut().unwrap().hourly_reset_time = Some(now + 900);
    for member in [first, second] {
        config.account_quota_floors.insert(
            member.id.clone(),
            CodexLocalAccessQuotaFloors {
                hourly_percent: Some(10),
                weekly_percent: Some(3),
            },
        );
        host.account_overrides.insert(member.id.clone(), member);
    }
    (root, host, request)
}

#[tokio::test]
async fn floor_pool_uses_earliest_recovery_and_never_fabricates_a_reset() {
    for known in [true, false] {
        let now = chrono::Utc::now().timestamp();
        let (_root, mut host, request) = pool(now);
        if !known {
            for member in host.account_overrides.values_mut() {
                member.quota.as_mut().unwrap().hourly_reset_time = None;
            }
        }
        let error = native_contract::Host::route(&host, &caller(), request)
            .await
            .err()
            .unwrap();
        assert_eq!((error.status, error.code), (429, "quota_reserved"));
        let details = error.response_error.as_ref().unwrap();
        assert_eq!(details["type"], "usage_limit_reached");
        assert_eq!(details["code"], "quota_reserved");
        assert_eq!(details["hourlyMinimumRemainingPercent"], 10);
        assert_eq!(details["resets_at"].as_i64(), known.then_some(now + 900));
        assert_eq!(error.retry_after.is_some(), known);
        assert!(host.gates.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn floor_keeps_preferred_rejection_local_and_allows_an_eligible_peer() {
    let (_root, mut host, mut request) = pool(chrono::Utc::now().timestamp());
    host.account_overrides
        .get_mut("pool-b")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .hourly_percentage = 50;
    request.preferred_account_id = Some("pool-a".into());
    let error = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .err()
        .unwrap();
    assert_eq!(error.code, "quota_reserved");
    assert_ne!(error.response_error.unwrap()["type"], "usage_limit_reached");
    request.preferred_account_id = None;
    let peer = native_contract::Host::route(&host, &caller(), request)
        .await
        .unwrap();
    assert_eq!(peer.account_id, "pool-b");
}

#[test]
fn floor_observations_use_http_and_stream_windows_without_reviving_old_snapshots() {
    let now = chrono::Utc::now().timestamp();
    let (_root, host, _) = pool(now);
    let mut config = host.collection_override.unwrap();
    let mut account = host.account_overrides["pool-a"].clone();
    account.id = "floor-evidence-fixture".into();
    let id = account.id.clone();
    account.quota.as_mut().unwrap().hourly_percentage = 90;
    config.account_ids = vec![id.clone()];
    let floor = config.account_quota_floors["pool-a"];
    config.account_quota_floors = HashMap::from([(id.clone(), floor)]);
    sync_quota_reserve_policy(&config);
    let started = Instant::now();
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-codex-primary-used-percent", "90".parse().unwrap());
    headers.insert(
        "x-codex-primary-reset-at",
        (now + 7200).to_string().parse().unwrap(),
    );
    let shared = NativeHostBridge::default();
    let fence = |caller: &native_contract::Caller, model: &str| {
        native_contract::Host::check_quota_before_send(&shared, &id, caller, model)
    };
    let snapshot = QuotaSnapshot::from_headers(&headers).unwrap();
    native_contract::Host::observe_rate_limits(
        &shared,
        &id,
        snapshot.clone(),
        "gpt-reserve",
        started,
    );
    assert!(fence(&caller(), "gpt").is_ok());
    native_contract::Host::observe_rate_limits(&shared, &id, snapshot, "gpt", started);
    assert_eq!(fence(&caller(), "gpt").unwrap_err().code, "quota_reserved");
    assert!(fence(&caller(), "gpt-reserve").is_ok());
    let internal = native_contract::Caller {
        id: NATIVE_INTERNAL_CALLER.into(),
        label: "test".into(),
    };
    assert!(fence(&internal, "gpt").is_ok());
    let check = |config: &CodexLocalAccessCollection| {
        native_pool_quota_floor_error(config, &account, "gpt")
    };
    assert_eq!(check(&config).unwrap().code, "quota_reserved");
    assert!(native_pool_quota_floor_error(&config, &account, "gpt-reserve").is_none());
    let event = |used: f64, reset: i64| {
        QuotaSnapshot::from_event(&json!({
            "type": "codex.rate_limits", "rate_limits": {"secondary": {
                "used_percent": used, "reset_at": reset, "window_minutes": 10080
            }}
        }))
        .unwrap()
    };
    observe_gateway_quota(&id, event(98.0, now + 14400), Instant::now(), true);
    observe_gateway_quota(&id, event(20.0, now + 14400), started, true);
    assert!(check(&config).unwrap().retry_after.unwrap().as_secs() > 14390);
    assert_eq!(account.quota.as_ref().unwrap().hourly_percentage, 90);
    confirm_gateway_quota_refresh(&id, account.quota.as_ref().unwrap(), Instant::now());
    assert!(check(&config).is_none());
    assert!(fence(&caller(), "gpt").is_ok());
    observe_gateway_quota(&id, event(98.0, now + 14400), started, true);
    assert!(
        fence(&caller(), "gpt").is_ok(),
        "a late pre-refresh response cannot reinstate a floor"
    );
    observe_gateway_quota(&id, event(98.0, now + 14400), Instant::now(), true);
    assert!(check(&config).is_some());
    config.account_quota_floors.clear();
    sync_quota_reserve_policy(&config);
    assert!(check(&config).is_none());
    config.account_quota_floors.insert(id, floor);
    sync_quota_reserve_policy(&config);
    assert!(check(&config).is_none());
    config.account_quota_floors.clear();
    sync_quota_reserve_policy(&config);
}

#[test]
fn floor_windows_expire_without_turning_missing_limits_into_zero() {
    let now = now_ms();
    let floor = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(10),
        weekly_percent: None,
    };
    let mut pool = PoolQuotaObservation::default();
    let started = Instant::now();
    for (value, blocked) in [(10.01, false), (10.0, true)] {
        pool.observe(
            QuotaSnapshot {
                primary: Some(QuotaWindow {
                    remaining_percent: value,
                    resets_at: Some(now / 1000 + 30),
                    window_minutes: Some(300),
                }),
                secondary: None,
            },
            started,
        );
        assert_eq!(pool.blocked(floor, now).is_some(), blocked);
    }
    assert!(pool.blocked(floor, now + 31_000).is_none());
    let mut unknown = PoolQuotaObservation::default();
    unknown.observe(
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 1.0,
                resets_at: None,
                window_minutes: None,
            }),
            secondary: None,
        },
        started,
    );
    assert!(unknown.blocked(floor, now).unwrap().reset_at_ms.is_none());
    unknown.primary.as_mut().unwrap().observed_at = started - Duration::from_secs(300);
    assert!(unknown.blocked(floor, now).is_none());
}

#[test]
fn bound_floor_recovery_uses_last_blocking_window_not_transient_confirmation() {
    let now = chrono::Utc::now().timestamp();
    let observed = |seconds| ObservedQuotaWindow {
        value: Some(QuotaWindow {
            remaining_percent: 1.0,
            window_minutes: None,
            resets_at: Some(now + seconds),
        }),
        absent: false,
        observed_at: Instant::now(),
        request_started: Instant::now(),
    };
    let hourly = observed(60);
    let weekly = observed(3600);
    let reserve = CodexLocalAccessQuotaReserve {
        hourly_percent: 10,
        weekly_percent: 3,
        strict: false,
        safety_margin_percent: 1,
    };
    for reason in [
        "awaiting_confirmation",
        "concurrent_near_reserve",
        "unverified",
        "snapshot_expired",
        "refresh_failed",
        "reserve_threshold",
    ] {
        let error = quota_reserved_error(reason, &reserve, Some(&hourly), Some(&weekly), 1);
        let response = terminal_pool_floor(error, None);
        let details = response.response_error.unwrap();
        if reason == "reserve_threshold" {
            assert_eq!(details["resets_at"], now + 3600);
            assert_eq!(details["type"], "usage_limit_reached");
        } else {
            assert_eq!(response.retry_after, Some(Duration::from_secs(5)));
            assert!(details.get("resets_at").is_none());
            assert!(details.get("type").is_none());
        }
    }
}

#[tokio::test]
async fn pool_floor_returns_a_terminal_http_error_without_contacting_upstream() {
    for known in [true, false] {
        let now = chrono::Utc::now().timestamp();
        let (root, mut host, request) = pool(now);
        if !known {
            for member in host.account_overrides.values_mut() {
                member.quota.as_mut().unwrap().hourly_reset_time = None;
            }
        }
        let mut gateway = start_owner_quota_http(root.path(), host).await;
        let response = owner_quota_http_request(&gateway.client, &gateway.service, "")
            .json(&json!({"model":request.model,"input":"fixture","stream":false}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 429);
        let body: Value = response.json().await.unwrap();
        let error = &body["error"];
        assert_eq!(error["type"], "usage_limit_reached", "{body}");
        assert_eq!(error["code"], "quota_reserved");
        assert_eq!(error["resets_at"].as_i64(), known.then_some(now + 900));
        assert!(gateway.calls.lock().unwrap().is_empty());
        gateway
            .service
            .shutdown(Duration::from_secs(3))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn synthetic_backoff_is_not_reported_as_a_pool_floor_reset() {
    let (_root, host, request) = pool(chrono::Utc::now().timestamp());
    for id in ["pool-a", "pool-b"] {
        native_mark_quota_exhausted_at_key(
            &mut host.cooldowns.lock().unwrap(),
            native_oauth_quota_key(id, &request.model),
            Some(Duration::from_secs(14400)),
            Instant::now(),
        );
    }
    let error = native_contract::Host::route(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    let details = error.response_error.unwrap();
    assert_eq!(details["type"], "usage_limit_reached");
    assert!(details.get("resets_at").is_none(), "{details}");
}
