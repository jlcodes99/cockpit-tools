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

struct RoutingObservationCleanup(Vec<String>);

impl Drop for RoutingObservationCleanup {
    fn drop(&mut self) {
        if let Ok(mut runtime) = quota_reserve_coordinator().lock() {
            for id in &self.0 {
                runtime.routing_observations.remove(id);
            }
        }
    }
}

#[test]
fn routing_remaining_quota_treats_expired_reset_windows_as_full_without_mutating_snapshot() {
    let now = chrono::Utc::now().timestamp();
    let (_root, host, _) = pool(now);
    let mut expired_hourly = host.account_overrides["pool-a"].clone();
    expired_hourly.id = "fresh-quota-expired-hourly".into();
    {
        let quota = expired_hourly.quota.as_mut().unwrap();
        quota.hourly_percentage = 12;
        quota.hourly_reset_time = Some(now - 60);
        quota.weekly_percentage = 80;
        quota.weekly_reset_time = Some(now + 86_400);
    }
    assert_eq!(resolve_remaining_quota(&expired_hourly, now), Some(80));
    assert_eq!(expired_hourly.quota.as_ref().unwrap().hourly_percentage, 12);

    expired_hourly.quota.as_mut().unwrap().weekly_reset_time = Some(now - 1);
    assert_eq!(resolve_remaining_quota(&expired_hourly, now), Some(100));

    // Missing or zero reset timestamps must never fabricate a full reset.
    let mut unknown_reset = expired_hourly.clone();
    unknown_reset.id = "fresh-quota-unknown-reset".into();
    {
        let quota = unknown_reset.quota.as_mut().unwrap();
        quota.hourly_percentage = 15;
        quota.hourly_reset_time = None;
        quota.weekly_percentage = 80;
        quota.weekly_reset_time = Some(now + 86_400);
    }
    assert_eq!(resolve_remaining_quota(&unknown_reset, now), Some(15));
    unknown_reset.quota.as_mut().unwrap().hourly_reset_time = Some(0);
    assert_eq!(resolve_remaining_quota(&unknown_reset, now), Some(15));

    // QuotaHighFirst prefers the recovered expired account over a mid-quota peer.
    let mut mid_peer = host.account_overrides["pool-b"].clone();
    mid_peer.id = "fresh-quota-mid-peer".into();
    {
        let quota = mid_peer.quota.as_mut().unwrap();
        quota.hourly_percentage = 50;
        quota.hourly_reset_time = Some(now + 7200);
        quota.weekly_percentage = 70;
        quota.weekly_reset_time = Some(now + 86_400);
    }
    let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 0, "apiKey": "fixture",
        "routingStrategy": "quota_high_first",
        "accountIds": [mid_peer.id, expired_hourly.id],
        "createdAt": 1, "updatedAt": 1,
    }))
    .unwrap();
    let mut candidates = vec![mid_peer, expired_hourly];
    native_sort_accounts_scoped(&host, &mut candidates, &collection, None, "fresh-quota-ns");
    assert_eq!(candidates[0].id, "fresh-quota-expired-hourly");
}

#[test]
fn routing_remaining_quota_tracks_live_headers_for_unconfigured_pools_and_refresh_overrides() {
    let now = chrono::Utc::now().timestamp();
    let (_root, mut host, _) = pool(now);
    let mut acct_a = host.account_overrides["pool-a"].clone();
    acct_a.id = "fresh-quota-unconfigured-a".into();
    acct_a.usage_updated_at = Some(now);
    {
        let quota = acct_a.quota.as_mut().unwrap();
        quota.hourly_percentage = 95;
        quota.hourly_reset_time = Some(now + 7200);
        quota.weekly_percentage = 90;
        quota.weekly_reset_time = Some(now + 86_400);
    }
    let mut acct_b = acct_a.clone();
    acct_b.id = "fresh-quota-unconfigured-b".into();
    acct_b.quota.as_mut().unwrap().hourly_percentage = 80;
    host.account_overrides.insert(acct_a.id.clone(), acct_a.clone());
    host.account_overrides.insert(acct_b.id.clone(), acct_b.clone());
    let _cleanup = RoutingObservationCleanup(vec![acct_a.id.clone(), acct_b.id.clone()]);

    // Unconfigured pool: NO account_quota_floors and NO bound_oauth_quota_reserve.
    let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 0, "apiKey": "fixture",
        "routingStrategy": "quota_high_first",
        "accountIds": [acct_a.id, acct_b.id],
        "createdAt": 1, "updatedAt": 1,
    }))
    .unwrap();

    let mut order = vec![acct_b.clone(), acct_a.clone()];
    native_sort_accounts_scoped(&host, &mut order, &collection, None, "live-quota-ns-1");
    assert_eq!(order[0].id, acct_a.id);

    // Real Host::observe_rate_limits entry: reserve & spark models must NOT pollute ordinary routing.
    for special_model in ["gpt-reserve", "gpt-5.3-codex-spark"] {
        native_contract::Host::observe_rate_limits(
            &host,
            &acct_a.id,
            QuotaSnapshot {
                primary: Some(QuotaWindow {
                    remaining_percent: 5.0,
                    resets_at: Some(now + 7200),
                    window_minutes: Some(300),
                }),
                secondary: None,
            },
            special_model,
            Instant::now(),
        );
    }
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(90));

    // Real Host::observe_rate_limits entry: ordinary model header drops A to 30% -> B (80%) leads.
    let q_older_started = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    let req_started = Instant::now();
    native_contract::Host::observe_rate_limits(
        &host,
        &acct_a.id,
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 30.0,
                resets_at: Some(now + 7200),
                window_minutes: Some(300),
            }),
            secondary: Some(QuotaWindow {
                remaining_percent: 85.0,
                resets_at: Some(now + 86_400),
                window_minutes: Some(10_080),
            }),
        },
        "gpt-6.3-astra",
        req_started,
    );
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(30));
    let mut order = vec![acct_a.clone(), acct_b.clone()];
    native_sort_accounts_scoped(&host, &mut order, &collection, None, "live-quota-ns-2");
    assert_eq!(order[0].id, acct_b.id);

    // Reserve/spark read path must NOT consume ordinary live observations.
    let reserve_snapshot = snapshot_effective_account_quotas_with_filter(
        &[acct_a.clone()],
        |_| native_is_ordinary_quota_model("gpt-5.3-codex-spark"),
        now,
        now * 1000,
    );
    assert_eq!(reserve_snapshot[&acct_a.id].remaining_percent_i32(), Some(90));

    // An older query started BEFORE the live header finishing later (even writing a later disk
    // usage_updated_at) must NOT overwrite the fresher 30% live header.
    let mut older_query_quota = acct_a.quota.clone().unwrap();
    older_query_quota.hourly_percentage = 90;
    confirm_routing_quota_refresh(&acct_a.id, &older_query_quota, q_older_started);
    let mut later_disk_ts = acct_a.clone();
    later_disk_ts.usage_updated_at = Some(now + 5);
    assert_eq!(resolve_remaining_quota(&later_disk_ts, now), Some(30));

    // Partial refresh omitting primary_window (missing key, NOT explicit null) preserves live 30%
    // while updating secondary_window to 82%.
    let mut partial_quota = acct_a.quota.clone().unwrap();
    partial_quota.hourly_window_present = Some(false);
    partial_quota.hourly_percentage = 0;
    partial_quota.weekly_percentage = 82;
    partial_quota.raw_data = Some(json!({
        "rate_limit": {
            "secondary_window": { "used_percent": 18.0 }
        }
    }));
    confirm_routing_quota_refresh(&acct_a.id, &partial_quota, Instant::now());
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(30));

    // Overlapping refreshes: Q1 starts before Q2, commits 15% AFTER Q2 started;
    // Q2 then commits 78% with earlier reset (-300s) and explicit null primary -> Q2 MUST win!
    std::thread::sleep(Duration::from_millis(2));
    let q1_started = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    let q2_started = Instant::now();
    let mut q1_quota = acct_a.quota.clone().unwrap();
    q1_quota.hourly_percentage = 15;
    q1_quota.weekly_percentage = 15;
    q1_quota.raw_data = Some(json!({
        "rate_limit": {
            "primary_window": { "used_percent": 85.0 },
            "secondary_window": { "used_percent": 85.0 }
        }
    }));
    confirm_routing_quota_refresh(&acct_a.id, &q1_quota, q1_started);
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(15));

    let mut q2_quota = acct_a.quota.clone().unwrap();
    q2_quota.hourly_window_present = Some(false);
    q2_quota.hourly_percentage = 0;
    q2_quota.hourly_reset_time = None;
    q2_quota.weekly_percentage = 78;
    q2_quota.weekly_reset_time = Some(now + 86_100);
    q2_quota.raw_data = Some(json!({
        "rate_limit": {
            "primary_window": null,
            "secondary_window": { "used_percent": 22.0 }
        }
    }));
    confirm_routing_quota_refresh(&acct_a.id, &q2_quota, q2_started);
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(78));

    // Confirming routing refresh must NEVER flip bound_oauth_quota_reserve `verified` state!
    let reserve_id = "fresh-quota-reserve-untouched".to_string();
    let _cleanup2 = RoutingObservationCleanup(vec![reserve_id.clone()]);
    {
        let mut rt = quota_reserve_coordinator().lock().unwrap();
        rt.accounts.insert(reserve_id.clone(), QuotaAccountRuntime::default());
    }
    confirm_routing_quota_refresh(&reserve_id, &q2_quota, Instant::now());
    let still_unverified = {
        let mut rt = quota_reserve_coordinator().lock().unwrap();
        let v = !rt.accounts.get(&reserve_id).unwrap().verified;
        rt.accounts.remove(&reserve_id);
        v
    };
    assert!(still_unverified, "confirm_routing_quota_refresh must not mutate bound reserve admission");

    // Invalidation (re-import / workspace switch): clears 10% baseline, rejects pre-invalidation
    // late header, and accepts post-invalidation 60% header in the same reset window!
    let pre_inval_started = Instant::now();
    observe_routing_quota(
        &acct_a.id,
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 10.0,
                resets_at: Some(now + 7200),
                window_minutes: Some(300),
            }),
            secondary: None,
        },
        Instant::now(),
    );
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(10));
    std::thread::sleep(Duration::from_millis(2));
    invalidate_routing_quota_observation(&acct_a.id);
    // Pre-invalidation late header is rejected; disk snapshot (90%) is active.
    observe_routing_quota(
        &acct_a.id,
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 8.0,
                resets_at: Some(now + 7200),
                window_minutes: Some(300),
            }),
            secondary: None,
        },
        pre_inval_started,
    );
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(90));
    // Post-invalidation 60% header in the same window is NOT blocked by discarded 10%!
    std::thread::sleep(Duration::from_millis(2));
    observe_routing_quota(
        &acct_a.id,
        QuotaSnapshot {
            primary: Some(QuotaWindow {
                remaining_percent: 60.0,
                resets_at: Some(now + 7200),
                window_minutes: Some(300),
            }),
            secondary: None,
        },
        Instant::now(),
    );
    assert_eq!(resolve_remaining_quota(&acct_a, now), Some(60));
    assert_eq!(resolve_remaining_quota(&acct_a, now + 7201), Some(90));

    // API-key accounts ignore OAuth routing observations.
    let mut api_acct = acct_a.clone();
    api_acct.auth_mode = CodexAuthMode::Apikey;
    api_acct.quota.as_mut().unwrap().hourly_percentage = 75;
    api_acct.quota.as_mut().unwrap().weekly_percentage = 75;
    assert_eq!(resolve_remaining_quota(&api_acct, now), Some(75));
}

#[test]
fn expired_absence_observation_cannot_hide_a_newly_available_quota_window() {
    let now = chrono::Utc::now().timestamp();
    let past = Instant::now() - Duration::from_secs(
        BOUND_OAUTH_QUOTA_RESERVE_MAX_SNAPSHOT_AGE_SECONDS as u64 + 1,
    );
    let slot = RoutingObservedWindow {
        from_refresh: true,
        window: ObservedQuotaWindow {
            absent: true,
            value: None,
            observed_at: past,
            request_started: past,
        },
    };
    let persisted = resolve_effective_window_quota(
        true, Some(&slot), Some(true), None, Some(40), Some(now + 3600), now, now * 1000,
    );
    assert_eq!(persisted, Some(40.0));
    let old = RoutingQuotaObservation { primary: Some(slot), ..Default::default() };
    assert!(!old.has_live_state(now * 1000));
}

#[tokio::test]
async fn account_quota_floors_survive_pool_removal_rejoin_and_clear_on_explicit_or_permanent_delete() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("collection.json");
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 1455, "apiKey": "fixture", "accountIds": ["qf-a", "qf-b"],
        "createdAt": 1, "updatedAt": 2
    }))
    .unwrap();
    save_collection_to_path(&path, &collection).unwrap();

    let floor_a = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(15),
        weekly_percent: Some(5),
    };
    let floor_b = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(25),
        weekly_percent: None,
    };
    persist_account_quota_floor(&path, "qf-a", floor_a).unwrap();
    let current = persist_account_quota_floor(&path, "qf-b", floor_b).unwrap();

    // Remove qf-a from API pool (accountIds): floor must survive on disk and in runtime snapshots,
    // while routing_collection drops dormant non-member preferences until rejoin.
    remove_account_refs_from_collection(&mut collection, &HashSet::from(["qf-a".into()]));
    save_collection_to_path(&path, &collection).unwrap();
    preserve_runtime_collection_fields(&mut collection, &current);
    let disk = load_collection_from_path(&path).unwrap().unwrap();
    assert_eq!(disk.account_quota_floors.get("qf-a"), Some(&floor_a));
    assert_eq!(disk.account_quota_floors.get("qf-b"), Some(&floor_b));
    assert_eq!(collection.account_quota_floors.get("qf-a"), Some(&floor_a));

    let host = NativeHostBridge::for_collection(disk.clone());
    assert_eq!(host.collection().await.unwrap().account_quota_floors.get("qf-a"), Some(&floor_a));
    let route = host.routing_collection().await.unwrap();
    assert!(!route.account_quota_floors.contains_key("qf-a"));
    assert_eq!(route.account_quota_floors.get("qf-b"), Some(&floor_b));
    assert_eq!(resolve_account_quota_floors(&disk, "qf-a"), None);
    assert_eq!(resolve_account_quota_floors(&disk, "qf-b"), Some(floor_b));

    let mut coordinator = QuotaReserveCoordinator::default();
    coordinator.sync_pool_floors(&disk);
    assert!(!coordinator.pool_floors.contains_key("qf-a"));
    assert_eq!(coordinator.pool_floors["qf-b"].floors, floor_b);

    // Rejoining the API pool immediately restores qf-a's saved quota floor.
    collection.account_ids.push("qf-a".into());
    save_collection_to_path(&path, &collection).unwrap();
    let rejoined_disk = load_collection_from_path(&path).unwrap().unwrap();
    assert_eq!(rejoined_disk.account_quota_floors.get("qf-a"), Some(&floor_a));
    assert_eq!(resolve_account_quota_floors(&rejoined_disk, "qf-a"), Some(floor_a));
    let rejoined_route = NativeHostBridge::for_collection(rejoined_disk.clone())
        .routing_collection()
        .await
        .unwrap();
    assert_eq!(rejoined_route.account_quota_floors.get("qf-a"), Some(&floor_a));
    coordinator.sync_pool_floors(&rejoined_disk);
    assert_eq!(coordinator.pool_floors["qf-a"].floors, floor_a);

    // Explicit UI clear deletes only that account's floor.
    let cleared = persist_account_quota_floor(
        &path,
        "qf-b",
        CodexLocalAccessQuotaFloors {
            hourly_percent: None,
            weekly_percent: None,
        },
    )
    .unwrap();
    assert!(!cleared.account_quota_floors.contains_key("qf-b"));
    assert_eq!(cleared.account_quota_floors.get("qf-a"), Some(&floor_a));

    // Permanent deletion from recycle bin removes accountQuotaFloors for that account.
    forget_member_preferences_at(&path, "qf-a").unwrap();
    let after_delete = load_collection_from_path(&path).unwrap().unwrap();
    assert!(!after_delete.account_quota_floors.contains_key("qf-a"));
}

#[tokio::test]
async fn default_quota_floor_precedence_and_routing_enforcement() {
    let now = chrono::Utc::now().timestamp();
    let (_root, mut host, mut request) = pool(now);
    let config = host.collection_override.as_mut().unwrap();
    config.account_quota_floors.clear();
    config.account_ids = vec!["prio-explicit".into(), "prio-pool".into(), "prio-global".into()];

    let global_floor = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(10),
        weekly_percent: Some(3),
    };
    let named_pool_floor = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(20),
        weekly_percent: Some(6),
    };
    let explicit_floor = CodexLocalAccessQuotaFloors {
        hourly_percent: Some(35),
        weekly_percent: None,
    };

    config.default_account_quota_floor = Some(global_floor);
    upsert_named_account_pool_with_quota_floor(
        config,
        None,
        "vip-pool",
        vec!["prio-explicit".into(), "prio-pool".into()],
        Some(named_pool_floor),
    )
    .unwrap();
    config
        .account_quota_floors
        .insert("prio-explicit".into(), explicit_floor);

    // Strict precedence: explicit > named pool default > global default.
    assert_eq!(resolve_account_quota_floors(config, "prio-explicit"), Some(explicit_floor));
    assert_eq!(resolve_account_quota_floors(config, "prio-pool"), Some(named_pool_floor));
    assert_eq!(resolve_account_quota_floors(config, "prio-global"), Some(global_floor));
    assert_eq!(resolve_account_quota_floors(config, "prio-outside"), None);

    // QuotaReserveCoordinator tracks all effective floors (explicit, named pool, global).
    let mut coordinator = QuotaReserveCoordinator::default();
    coordinator.sync_pool_floors(config);
    assert_eq!(coordinator.pool_floors["prio-explicit"].floors, explicit_floor);
    assert_eq!(coordinator.pool_floors["prio-pool"].floors, named_pool_floor);
    assert_eq!(coordinator.pool_floors["prio-global"].floors, global_floor);

    // Verify native route enforcement honors global default floor for prio-global (hourly=9 <= 10)
    // while allowing prio-pool when hourly=25 (> 20) and blocking prio-explicit when hourly=30 (<= 35).
    let base = host.account_overrides["pool-a"].clone();
    for (id, hourly) in [("prio-explicit", 30), ("prio-pool", 25), ("prio-global", 9)] {
        let mut acct = base.clone();
        acct.id = id.into();
        acct.quota.as_mut().unwrap().hourly_percentage = hourly;
        acct.quota.as_mut().unwrap().weekly_percentage = 80;
        acct.quota.as_mut().unwrap().hourly_reset_time = Some(now + 1800);
        host.account_overrides.insert(id.into(), acct);
    }

    request.preferred_account_id = Some("prio-explicit".into());
    let err_explicit = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .err()
        .unwrap();
    assert_eq!(err_explicit.code, "quota_reserved");
    assert_eq!(
        err_explicit.response_error.unwrap()["hourlyMinimumRemainingPercent"],
        35
    );

    request.preferred_account_id = Some("prio-global".into());
    let err_global = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .err()
        .unwrap();
    assert_eq!(err_global.code, "quota_reserved");
    assert_eq!(
        err_global.response_error.unwrap()["hourlyMinimumRemainingPercent"],
        10
    );

    request.preferred_account_id = Some("prio-pool".into());
    let ok_pool = native_contract::Host::route(&host, &caller(), request.clone())
        .await
        .unwrap();
    assert_eq!(ok_pool.account_id, "prio-pool");

    // Dropping prio-pool to 20% hits the named-pool default floor (20%), even though it is above the global default (10%).
    host.account_overrides
        .get_mut("prio-pool")
        .unwrap()
        .quota
        .as_mut()
        .unwrap()
        .hourly_percentage = 20;
    request.preferred_account_id = Some("prio-pool".into());
    let err_pool = native_contract::Host::route(&host, &caller(), request)
        .await
        .err()
        .unwrap();
    assert_eq!(err_pool.code, "quota_reserved");
    assert_eq!(
        err_pool.response_error.unwrap()["hourlyMinimumRemainingPercent"],
        20
    );

    // Clearing prio-explicit's override falls back to named pool default, and deleting the named pool falls back to global default.
    let config = host.collection_override.as_mut().unwrap();
    config.account_quota_floors.remove("prio-explicit");
    assert_eq!(resolve_account_quota_floors(config, "prio-explicit"), Some(named_pool_floor));
    let pool_id = config.account_pools[0].id.clone();
    delete_named_account_pool(config, &pool_id).unwrap();
    assert_eq!(resolve_account_quota_floors(config, "prio-explicit"), Some(global_floor));
    assert_eq!(resolve_account_quota_floors(config, "prio-pool"), Some(global_floor));
}

#[test]
fn default_quota_floor_none_preserves_legacy_behavior_and_serde_compat() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.json");

    // Legacy JSON without defaultAccountQuotaFloor on collection or named pools.
    let legacy_json = json!({
        "enabled": true,
        "port": 1455,
        "apiKey": "fixture",
        "accountIds": ["legacy-a"],
        "accountPools": [{"id": "p1", "label": "Pool 1", "accountIds": ["legacy-a"]}],
        "createdAt": 1,
        "updatedAt": 2
    });
    let mut collection: CodexLocalAccessCollection = serde_json::from_value(legacy_json).unwrap();
    assert_eq!(collection.default_account_quota_floor, None);
    assert_eq!(collection.account_pools[0].default_account_quota_floor, None);
    assert_eq!(resolve_account_quota_floors(&collection, "legacy-a"), None);

    let mut coordinator = QuotaReserveCoordinator::default();
    coordinator.sync_pool_floors(&collection);
    assert!(coordinator.pool_floors.is_empty());

    // Serializing when None must not emit defaultAccountQuotaFloor anywhere.
    let serialized = serde_json::to_value(&collection).unwrap();
    assert!(serialized.get("defaultAccountQuotaFloor").is_none());
    assert!(serialized["accountPools"][0].get("defaultAccountQuotaFloor").is_none());

    // Out-of-range / empty floors normalize cleanly to None.
    collection.default_account_quota_floor = Some(CodexLocalAccessQuotaFloors {
        hourly_percent: Some(0),
        weekly_percent: Some(101),
    });
    collection.account_pools[0].default_account_quota_floor = Some(CodexLocalAccessQuotaFloors {
        hourly_percent: None,
        weekly_percent: Some(0),
    });
    assert!(normalize_account_quota_floors(&mut collection));
    assert_eq!(collection.default_account_quota_floor, None);
    assert_eq!(collection.account_pools[0].default_account_quota_floor, None);

    // Persisting default floor survives whole-collection saves and clears back to None cleanly.
    save_collection_to_path(&path, &collection).unwrap();
    let set = persist_default_account_quota_floor(
        &path,
        CodexLocalAccessQuotaFloors {
            hourly_percent: Some(12),
            weekly_percent: Some(4),
        },
    )
    .unwrap();
    assert_eq!(
        set.default_account_quota_floor,
        Some(CodexLocalAccessQuotaFloors {
            hourly_percent: Some(12),
            weekly_percent: Some(4),
        })
    );
    // Stale whole-collection save (with default_account_quota_floor = None) must preserve disk value.
    save_collection_to_path(&path, &collection).unwrap();
    let reloaded = load_collection_from_path(&path).unwrap().unwrap();
    assert_eq!(reloaded.default_account_quota_floor, set.default_account_quota_floor);

    let cleared = persist_default_account_quota_floor(
        &path,
        CodexLocalAccessQuotaFloors {
            hourly_percent: None,
            weekly_percent: None,
        },
    )
    .unwrap();
    assert_eq!(cleared.default_account_quota_floor, None);
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(raw.get("defaultAccountQuotaFloor").is_none());
}
