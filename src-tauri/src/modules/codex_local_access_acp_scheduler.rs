// Only explicit plan/quota policies need the platform's local billing snapshot.
// Keep derived numbers, never account objects, tokens or prompts, in this cache.
type AcpCandidate<'a> = (String, &'a str, &'a AcpPoolModel);

fn acp_plan_rank(plan: Option<&str>) -> Option<i32> {
    let plan = plan?.trim().to_ascii_lowercase();
    if plan.contains("ultra") || matches!(plan.as_str(), "ultimate" | "flagship" | "buddy one vip")
    {
        Some(4)
    } else if plan.contains("advanced") {
        Some(3)
    } else if plan.contains("pro") {
        Some(2)
    } else if plan.contains("youth") {
        Some(1)
    } else if plan.contains("free") {
        Some(0)
    } else {
        None
    }
}

fn acp_notice_windows(model: &str) -> &'static [&'static str] {
    if model.starts_with("claude") {
        &["3p-5h", "3p-weekly", "claude:5h", "claude:weekly"]
    } else if model.contains("carbon") {
        &["gemini-carbon-wtu-weekly", "carbon:weekly"]
    } else if model.starts_with("gemini") && !model.contains("argon") {
        &["gemini-5h", "gemini-weekly", "gemini:5h", "gemini:weekly"]
    } else {
        &[]
    }
}

fn read_acp_metrics(member: &str, model: &str) -> Option<NativeMemberMetrics> {
    let (platform, id) = member.split_once(':')?;
    if !antigravity_acp_model_id(id) || id.contains(['/', ':']) {
        return None;
    }
    let wb = platform == "workbuddy-oauth";
    let now = now_ms();
    let desktop = desktop_acp_metrics(member, model, id, wb, now);
    // The independent login can refresh, expire or fail without changing
    // the desktop account file. Overlay that observation after the cache.
    if wb {
        if let Some(cli) = native_api::workbuddy_cli::credit_status(member, now) {
            return Some(apply_cli_metrics(desktop.unwrap_or_default(), &cli, now));
        }
    }
    desktop
}

fn apply_cli_metrics(
    mut metrics: NativeMemberMetrics,
    cli: &crate::models::codex_local_access::WorkbuddyCliCredits,
    now: i64,
) -> NativeMemberMetrics {
    if cli.updated_at.is_none() && !cli.login_unavailable {
        return metrics;
    }
    let balance = acp_pool_quota::current_cli_balance(cli);
    metrics.quota = balance.map(|n| (n * 100.0).round() as i32);
    metrics.expiry = cli
        .next_expiry_at
        .filter(|end| *end > now && balance.is_some_and(|amount| amount > 0.0));
    metrics
}

fn workbuddy_desktop_metrics(
    source: &crate::models::workbuddy::WorkbuddyAccount,
    now: i64,
) -> NativeMemberMetrics {
    use crate::modules::{automation::workbuddy_credits, t3code_provider_bindings as bindings};
    let mut metrics = NativeMemberMetrics {
        plan: acp_plan_rank(bindings::extensions::workbuddy_plan(source, false)),
        ..Default::default()
    };
    if source.quota_query_last_error.is_some() || acp_pool_quota::desktop_unavailable(source, now) {
        return metrics;
    }
    let balance = workbuddy_credits::read(source, now);
    metrics.quota = balance
        .remaining_credits
        .map(|n| (n * 100.0).round() as i32);
    metrics.expiry = balance.expirations.first().map(|lot| lot.0);
    metrics.reset = balance
        .packages
        .iter()
        .find(|p| p.group == Some("planBase"))
        .and_then(|p| p.reset_at_ms)
        .map(|ms| ms / 1000);
    metrics
}

fn desktop_acp_metrics(
    member: &str,
    model: &str,
    id: &str,
    wb: bool,
    now: i64,
) -> Option<NativeMemberMetrics> {
    use crate::modules::{account, t3code_provider_bindings as bindings, workbuddy_account};
    let path = if wb {
        workbuddy_account::resolve_account_file_path(id).ok()?
    } else {
        account::get_accounts_dir().ok()?.join(format!("{id}.json"))
    };
    let metadata = std::fs::metadata(path).ok()?;
    let stamp = (metadata.modified().ok()?, metadata.len());
    struct CachedMetrics {
        stamp: (std::time::SystemTime, u64),
        valid_until_ms: Option<i64>,
        metrics: NativeMemberMetrics,
    }
    type MetricsCache = HashMap<(String, String), CachedMetrics>;
    static CACHE: std::sync::LazyLock<Mutex<MetricsCache>> =
        std::sync::LazyLock::new(Default::default);
    let key = (
        member.to_owned(),
        if wb { String::new() } else { model.to_owned() },
    );
    if let Some(cached) = CACHE.lock().ok()?.get(&key) {
        if cached.stamp == stamp && cached.valid_until_ms.is_none_or(|end| end > now) {
            return Some(cached.metrics);
        }
    }
    let mut valid_until_ms = None;
    let metrics = if wb {
        let source = workbuddy_account::load_account(id)?;
        if source.id != id {
            return None;
        }
        let metrics = workbuddy_desktop_metrics(&source, now);
        valid_until_ms = metrics
            .expiry
            .into_iter()
            .chain(acp_pool_quota::desktop_deadline(&source).filter(|at| *at > now))
            .min();
        metrics
    } else {
        let source = account::load_account(id).ok()?;
        let data = source.quota.as_ref()?;
        let windows = acp_notice_windows(model);
        let mut values = NativeMemberMetrics {
            plan: acp_plan_rank(bindings::antigravity_plan(Some(data))),
            ..Default::default()
        };
        if !data.quota_data_stale && !data.quota_summary_stale {
            let mut observe = |name: &str, percentage: i32, reset: &str| {
                if name != model && !windows.contains(&name) {
                    return;
                }
                values.quota = Some(values.quota.map_or(percentage, |old| old.min(percentage)));
                if name.ends_with("weekly") {
                    values.weekly_reset = chrono::DateTime::parse_from_rfc3339(reset)
                        .ok()
                        .map(|time| time.timestamp());
                }
                if name.ends_with("5h") {
                    values.reset = chrono::DateTime::parse_from_rfc3339(reset)
                        .ok()
                        .map(|t| t.timestamp());
                }
            };
            for item in &data.models {
                observe(&item.name, item.percentage, &item.reset_time);
            }
            for group in data.quota_summary_groups.iter().flatten() {
                for item in &group.windows {
                    observe(&item.id, item.percentage, &item.reset_time);
                }
            }
        }
        values
    };
    let mut cache = CACHE.lock().ok()?;
    if cache.len() >= NATIVE_ROUTING_CURSOR_LIMIT {
        cache.clear();
    }
    cache.insert(
        key,
        CachedMetrics {
            stamp,
            valid_until_ms,
            metrics,
        },
    );
    Some(metrics)
}

async fn acp_member_metrics(
    collection: &CodexLocalAccessCollection,
    candidates: &[AcpCandidate<'_>],
    pinned: Option<&str>,
) -> Result<HashMap<String, NativeMemberMetrics>, native_contract::ServiceError> {
    use CodexLocalAccessRoutingStrategy as Strategy;
    let mut metrics = HashMap::new();
    if candidates.len() < 2
        || pinned.is_some_and(|id| candidates.iter().any(|c| c.1 == id))
        || matches!(
            collection.routing_strategy,
            Strategy::Auto | Strategy::Random | Strategy::SingleAccount | Strategy::Custom
        )
    {
        return Ok(metrics);
    }
    static READ: TokioMutex<()> = TokioMutex::const_new(());
    for batch in candidates.chunks(8) {
        let members: Vec<_> = batch
            .iter()
            .map(|(_, member, model)| (member.to_string(), model.id.clone()))
            .collect();
        let _guard = READ.lock().await;
        let rows = tokio::task::spawn_blocking(move || {
            members
                .into_iter()
                .filter_map(|(id, model)| Some((id.clone(), read_acp_metrics(&id, &model)?)))
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|_| {
            native_error(
                503,
                "acp_metrics_unavailable",
                "Unable to read platform usage",
            )
        })?;
        metrics.extend(rows);
        drop(_guard);
        tokio::task::yield_now().await;
    }
    Ok(metrics)
}

fn order_acp_members(
    host: &NativeHostBridge,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    namespace: &str,
    candidates: &mut [AcpCandidate<'_>],
    pinned: Option<&str>,
    metrics: &HashMap<String, NativeMemberMetrics>,
) {
    use CodexLocalAccessRoutingStrategy as Strategy;
    if candidates.is_empty() {
        return;
    }
    // Reserve the next turn under a short lock. Do not hold this across credential I/O.
    let _selection = host.acp_selection.lock().unwrap_or_else(|e| e.into_inner());
    let now = chrono::Utc::now().timestamp();
    // Snapshot once: concurrent arrivals must not change the comparator
    // during sorting. Respect explicit priorities, key scope and other policies.
    let loads: HashMap<_, _> = if collection.routing_strategy == Strategy::Auto && pinned.is_none()
    {
        candidates
            .iter()
            .filter_map(|(_, id, _)| {
                native_api::workbuddy_cli::load(id).map(|n| (id.to_string(), n))
            })
            .collect()
    } else {
        HashMap::new()
    };
    let rank = |c: &AcpCandidate<'_>| {
        let mut data = metrics.get(c.1).copied().unwrap_or_default();
        data.reset = data.reset.filter(|at| *at > now);
        data.weekly_reset = data.weekly_reset.filter(|at| *at > now);
        let mut rank = native_member_rank(c.1, collection, key, data);
        if let Some(&running) = loads.get(c.1) {
            // Auto leaves the last tie-breaker free. Equally busy members
            // still go through the existing round-robin cursor.
            rank.2 .2 = running as i64;
        }
        rank
    };
    if collection.routing_strategy == Strategy::SingleAccount {
        candidates.sort_by_key(rank);
    } else {
        native_sort_ranked(host, candidates, collection, namespace, |c| c.1, rank);
    }
    if let Some(i) = candidates.iter().position(|item| Some(item.1) == pinned) {
        candidates[..=i].rotate_right(1);
    }
    // Prefer a healthy peer. Keep the last remaining source reachable.
    if let Ok(cooldowns) = host.cooldowns.lock() {
        let at = Instant::now();
        let disabled = host.cooling_disabled.load(Ordering::Acquire);
        candidates.sort_by_key(|(model, member, _)| {
            native_cooldown_wait(&cooldowns, member, model, disabled, at).is_some()
        });
    }
    if pinned != Some(candidates[0].1)
        && !matches!(
            collection.routing_strategy,
            Strategy::SingleAccount | Strategy::Random | Strategy::Custom
        )
    {
        native_commit_routing_cursor(host, namespace, candidates[0].1);
    }
}

#[cfg(test)]
mod acp_scheduler_tests {
    use super::*;

    #[test]
    fn workbuddy_expiry_prefers_the_nearest_usable_lot_and_respects_owner_and_key() {
        use crate::models::codex_local_access::WorkbuddyCliCredits;
        use crate::modules::automation::workbuddy_credits;
        let now = now_ms();
        let host = NativeHostBridge::default();
        let a = "workbuddy-oauth:large";
        let b = "workbuddy-oauth:soon";
        let mut collection = new_empty_local_access_collection().unwrap();
        collection.routing_strategy = CodexLocalAccessRoutingStrategy::ExpirySoonFirst;
        collection.account_ids = vec![a.into(), b.into()];
        let model = AcpPoolModel {
            id: "shared".into(),
            name: "shared".into(),
            reasoning_efforts: vec![],
            default_reasoning_effort: None,
            context_window: None,
            supports_images: false,
            supports_embedded_context: false,
            tool_capabilities: Default::default(),
        };
        let pick = |metrics: &HashMap<String, NativeMemberMetrics>,
                    pin,
                    key: Option<&CodexLocalAccessApiKey>| {
            let mut candidates = vec![("shared".into(), a, &model), ("shared".into(), b, &model)];
            order_acp_members(
                &host,
                &collection,
                key,
                "expiry",
                &mut candidates,
                pin,
                metrics,
            );
            candidates[0].1
        };
        let account = |id: &str, resources: Value| {
            serde_json::from_value::<crate::models::workbuddy::WorkbuddyAccount>(json!({
                "id":id, "email":"fixture@example.invalid", "access_token":"fixture",
                "created_at":1, "last_used":1, "quota_raw":{"userResource":{"data":{"resources":resources}}}
            })).unwrap()
        };
        let gift = "TCACA_code_029_6wCGEWquYy";
        let large = account(
            "large",
            json!([
                {"PackageCode":"TCACA_code_008_cfWoLwvjU4","CycleResetTime":now+1,"CycleCapacityRemainPrecise":500},
                {"PackageCode":gift,"CycleCapacityRemainPrecise":0,"DeductionEndTime":now+2},
                {"PackageCode":gift,"CycleCapacityRemainPrecise":6000,"DeductionEndTime":now+172_800_000}
            ]),
        );
        let soon = json!([{"PackageCode":gift,"CycleCapacityRemainPrecise":"19.95","DeductionEndTime":now+42_000}]);
        let mut small = account("soon", soon.clone());
        let mut metrics = HashMap::from([
            (a.to_owned(), workbuddy_desktop_metrics(&large, now)),
            (b.to_owned(), workbuddy_desktop_metrics(&small, now)),
        ]);
        assert_eq!(metrics[a].expiry, Some(now + 172_800_000));
        assert_eq!(metrics[a].quota, Some(650000));
        assert_eq!(pick(&metrics, None, None), b);
        assert_eq!(pick(&metrics, Some(a), None), a);
        let mut key = build_local_access_api_key(None);
        key.priority_account_ids.push(a.into());
        assert_eq!(pick(&metrics, None, Some(&key)), a);

        // The desktop status can be stale while a separately verified
        // profile holds a current summary for the exact same member.
        small.status = Some("reauth_required".into());
        let expired = workbuddy_desktop_metrics(&small, now);
        metrics.insert(b.into(), expired);
        assert_eq!(pick(&metrics, None, None), a);
        let resource = json!({"code":0,"data":{"resources":soon}});
        let snapshot = workbuddy_credits::from_cli_resource(&resource, now).unwrap();
        let mut cli = WorkbuddyCliCredits {
            remaining: Some(snapshot.remaining),
            next_expiry_at: Some(snapshot.expirations[0].0),
            updated_at: Some(now),
            stale: false,
            ..Default::default()
        };
        let fresh = apply_cli_metrics(expired, &cli, now);
        assert_eq!(fresh.quota, Some(1995));
        metrics.insert(b.into(), fresh);
        assert_eq!(pick(&metrics, None, None), b);
        assert_eq!(apply_cli_metrics(fresh, &cli, now + 42_000).expiry, None);
        cli.stale = true;
        let stale = apply_cli_metrics(fresh, &cli, now);
        assert!(stale.expiry.is_none() && stale.quota.is_none());
        metrics.insert(b.into(), stale);
        assert_eq!(pick(&metrics, None, None), a);
        cli.stale = false;
        cli.error = Some("timeout");
        assert_eq!(apply_cli_metrics(fresh, &cli, now).expiry, None);
    }

    #[test]
    fn acp_same_model_rotates_per_scope_and_stays_with_original_member() {
        use CodexLocalAccessRoutingStrategy as Strategy;
        let host = NativeHostBridge::default();
        let mut collection = new_empty_local_access_collection().unwrap();
        let a = "workbuddy-oauth:a";
        let b = "workbuddy-oauth:b";
        collection.account_ids = vec![a.into(), b.into()];
        let model = AcpPoolModel {
            context_window: None,
            tool_capabilities: Default::default(),
            id: "shared".into(),
            name: "shared".into(),
            reasoning_efforts: vec![],
            default_reasoning_effort: None,
            supports_images: false,
            supports_embedded_context: false,
        };
        let mut metrics = HashMap::new();
        let pick = |scope: &str,
                    owner,
                    collection: &CodexLocalAccessCollection,
                    metrics: &HashMap<String, NativeMemberMetrics>| {
            let mut candidates = vec![("shared".into(), a, &model), ("shared".into(), b, &model)];
            order_acp_members(
                &host,
                collection,
                None,
                scope,
                &mut candidates,
                owner,
                metrics,
            );
            candidates[0].1
        };
        collection.routing_strategy = Strategy::Auto;
        assert_eq!(pick("one", None, &collection, &metrics), a);
        assert_eq!(pick("one", Some(a), &collection, &metrics), a);
        assert_eq!(pick("one", None, &collection, &metrics), b);
        assert_eq!(pick("two", None, &collection, &metrics), a);
        assert_eq!(pick("one", None, &collection, &metrics), a);
        collection.routing_strategy = Strategy::SingleAccount;
        for _ in 0..3 {
            assert_eq!(pick("one", None, &collection, &metrics), a);
        }
        metrics.insert(
            a.into(),
            NativeMemberMetrics {
                quota: Some(12),
                ..Default::default()
            },
        );
        metrics.insert(
            b.into(),
            NativeMemberMetrics {
                quota: Some(95),
                ..Default::default()
            },
        );
        collection.routing_strategy = Strategy::WeeklyResetSoonFirst;
        metrics.get_mut(a).unwrap().weekly_reset = Some(chrono::Utc::now().timestamp() + 600);
        assert_eq!(pick("one", None, &collection, &metrics), a);
        collection.routing_strategy = Strategy::QuotaHighFirst;
        assert_eq!(pick("one", None, &collection, &metrics), b);
        collection.routing_strategy = Strategy::QuotaLowFirst;
        assert_eq!(pick("one", None, &collection, &metrics), a);
    }
}

#[cfg(test)]
pub(crate) async fn live_acp_pool_test_route(
    model: &str,
    pinned: Option<&str>,
    effort: Option<&str>,
    excluded: &[String],
) -> Result<native_contract::WorkbuddyDelegateSelection, String> {
    let mut collection = load_collection_from_disk()
        .map_err(|_| "pool read failed")?
        .ok_or("no pool")?;
    collection.routing_strategy = CodexLocalAccessRoutingStrategy::Auto;
    let host = NativeHostBridge::default();
    let caller = native_contract::Caller {
        id: "local-probe".into(),
        label: "local-probe".into(),
    };
    native_acp_pool_selection(
        &host,
        &caller,
        &collection,
        None,
        model,
        pinned,
        false,
        effort,
        excluded,
    )
    .await
    .ok_or("not an ACP model")?
    .map_err(|e| e.code.to_string())
}
