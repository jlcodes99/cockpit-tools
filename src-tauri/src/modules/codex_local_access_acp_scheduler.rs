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
    use crate::modules::{
        account, automation::workbuddy_credits, t3code_provider_bindings as bindings,
        workbuddy_account,
    };
    let (platform, id) = member.split_once(':')?;
    if !antigravity_acp_model_id(id) || id.contains(['/', ':']) {
        return None;
    }
    let wb = platform == "workbuddy-oauth";
    let path = if wb {
        workbuddy_account::resolve_account_file_path(id).ok()?
    } else {
        account::get_accounts_dir().ok()?.join(format!("{id}.json"))
    };
    let metadata = std::fs::metadata(path).ok()?;
    let stamp = (metadata.modified().ok()?, metadata.len());
    type MetricsCache =
        HashMap<(String, String), ((std::time::SystemTime, u64), NativeMemberMetrics)>;
    static CACHE: std::sync::LazyLock<Mutex<MetricsCache>> =
        std::sync::LazyLock::new(Default::default);
    let key = (
        member.to_owned(),
        if wb { String::new() } else { model.to_owned() },
    );
    if let Some((version, metrics)) = CACHE.lock().ok()?.get(&key) {
        if *version == stamp {
            return Some(*metrics);
        }
    }
    let metrics = if wb {
        let source = workbuddy_account::load_account(id)?;
        let balance = workbuddy_credits::read(&source, now_ms());
        let base = balance
            .packages
            .iter()
            .find(|p| p.group == Some("planBase"));
        NativeMemberMetrics {
            plan: acp_plan_rank(bindings::extensions::workbuddy_plan(&source, false)),
            quota: balance
                .remaining_credits
                .filter(|_| source.quota_query_last_error.is_none())
                .map(|n| (n * 100.0).round() as i32),
            expiry: base.and_then(|p| p.expires_at_ms),
            weekly_reset: None,
            reset: base.and_then(|p| p.reset_at_ms).map(|ms| ms / 1000),
        }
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
                        .ok().map(|time| time.timestamp());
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
    cache.insert(key, (stamp, metrics));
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
    let loads: HashMap<_, _> = if collection.routing_strategy == Strategy::Auto && pinned.is_none() {
        candidates.iter().filter_map(|(_, id, _)| {
            native_api::workbuddy_cli::load(id).map(|n| (id.to_string(), n))
        }).collect()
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
            rank.2.2 = running as i64;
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
