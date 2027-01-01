// Soft scheduling state is independent of durable upstream ownership.
type NativeAccountRank = (std::cmp::Reverse<AccountUsagePriority>, usize, (i64, i64, i64));

fn native_account_routing_rule<'a>(
    account: &CodexAccount,
    collection: &'a CodexLocalAccessCollection,
) -> Option<&'a CodexLocalAccessCustomRoutingRule> {
    collection
        .custom_routing_rules
        .iter()
        .find(|rule| rule.account_id == account.id)
}

fn native_account_rank_with_quota(
    account: &CodexAccount,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    now: i64,
    quota: Option<i32>,
) -> NativeAccountRank {
    native_member_rank(&account.id, collection, key, NativeMemberMetrics {
        plan: resolve_plan_rank(account),
        quota,
        expiry: resolve_subscription_expiry_ms(account),
        reset: resolve_five_hour_reset_at(account, now),
        weekly_reset: resolve_weekly_reset_at(account, now),
    })
}

#[derive(Default, Clone, Copy)]
struct NativeMemberMetrics {
    plan: Option<i32>,
    quota: Option<i32>,
    expiry: Option<i64>,
    reset: Option<i64>,
    weekly_reset: Option<i64>,
}

fn native_member_rank(
    id: &str,
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    metrics: NativeMemberMetrics,
) -> NativeAccountRank {
    use CodexLocalAccessRoutingStrategy as Strategy;
    let NativeMemberMetrics { plan, quota, expiry, reset, weekly_reset } = metrics;
    let pinned = key.and_then(|k| k.priority_account_ids.iter().position(|v| v == id))
        .unwrap_or(usize::MAX);
    let rule = collection.custom_routing_rules.iter().find(|rule| rule.account_id == id);
    let high_plan = -i64::from(plan.unwrap_or(-1));
    let high_quota = -i64::from(quota.unwrap_or(-1));
    let order = match collection.routing_strategy {
        Strategy::QuotaHighFirst => (high_quota, high_plan, 0),
        Strategy::QuotaLowFirst => (i64::from(quota.unwrap_or(i32::MAX)), high_plan, 0),
        Strategy::PlanLowFirst => (i64::from(plan.unwrap_or(i32::MAX)), high_quota, 0),
        Strategy::ExpirySoonFirst => (
            expiry.unwrap_or(i64::MAX),
            high_plan,
            high_quota,
        ),
        Strategy::WeeklyResetSoonFirst => (weekly_reset.unwrap_or(i64::MAX), high_plan, high_quota),
        Strategy::FiveHourResetSoonFirst => (
            reset.unwrap_or(i64::MAX),
            high_plan,
            high_quota,
        ),
        Strategy::Custom => (
            -(rule.map(|rule| i64::from(rule.priority)).unwrap_or(0)),
            0,
            0,
        ),
        Strategy::Random => (0, 0, 0),
        _ => (high_plan, high_quota, 0),
    };
    (std::cmp::Reverse(account_usage_priority(rule)), pinned, order)
}

fn native_routing_namespace(
    caller: &native_contract::Caller,
    model: &str,
    scope: &[String],
    target: Option<&str>,
) -> String {
    let mut scope = scope.to_vec();
    scope.sort();
    scope.dedup();
    // JSON keeps user-controlled separators unambiguous. Requested model
    // namespaces remain distinct even when they resolve to the same upstream.
    serde_json::to_string(&(caller.id.as_str(), model, scope, target)).unwrap_or_default()
}

fn native_sort_accounts_scoped(
    host: &NativeHostBridge,
    accounts: &mut [CodexAccount],
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    namespace: &str,
) {
    let instant = chrono::Utc::now();
    let now = instant.timestamp();
    let now_ms = instant.timestamp_millis();
    let effective_quotas = snapshot_effective_account_quotas(accounts, now, now_ms);
    native_sort_accounts_scoped_with_quotas(
        host,
        accounts,
        collection,
        key,
        namespace,
        &effective_quotas,
        now,
        now_ms,
    );
}

fn native_sort_accounts_scoped_with_quotas(
    host: &NativeHostBridge,
    accounts: &mut [CodexAccount],
    collection: &CodexLocalAccessCollection,
    key: Option<&CodexLocalAccessApiKey>,
    namespace: &str,
    effective_quotas: &HashMap<String, EffectiveAccountQuota>,
    now: i64,
    now_ms: i64,
) -> HashMap<String, NativeAccountRank> {
    // Capture every account's rank once from the immutable quota snapshot so
    // concurrent header observations cannot mutate sort keys mid-comparison.
    let ranks: HashMap<String, NativeAccountRank> = accounts
        .iter()
        .map(|account| {
            let quota = effective_quotas
                .get(&account.id)
                .and_then(EffectiveAccountQuota::remaining_percent_i32);
            (
                account.id.clone(),
                native_account_rank_with_quota(account, collection, key, now, quota),
            )
        })
        .collect();
    let rank = |account: &CodexAccount| ranks[&account.id];
    native_sort_ranked_with_ties(
        host,
        accounts,
        collection,
        namespace,
        |account| &account.id,
        rank,
        |sorted, head, turns| {
            native_auto_expiry_ties(sorted, head, turns, |account| {
                let plan = normalize_plan_key(account.plan_type.as_deref());
                let rank = rank(account);
                // Missing quota/plan is not evidence of a tie. Expired paid
                // plans already have the free-tier rank in resolve_plan_rank.
                let (plan_score, quota_score, _) = rank.2;
                if plan_score >= -100 || quota_score > 0 || plan.is_empty() {
                    return None;
                }
                let expiry = resolve_subscription_expiry_ms(account)
                    .filter(|&ms| ms > now_ms)
                    .unwrap_or(i64::MAX);
                Some((rank, plan, expiry))
            })
        },
    );
    ranks
}

// Only permute the slots of an exact (automatic rank, normalized plan) tie.
// Return true if we already rotated the leading rank. Its committed turn
// counter keeps other plans in rotation even if one winner is chosen repeatedly.
fn native_auto_expiry_ties<T>(
    accounts: &mut [T],
    head: usize,
    turns: u64,
    info: impl Fn(&T) -> Option<(NativeAccountRank, String, i64)>,
) -> bool {
    if head == 0 || head > accounts.len() {
        return false;
    }
    let mut groups = std::collections::BTreeMap::new();
    for (pos, account) in accounts.iter().enumerate() {
        if let Some((rank, plan, expiry)) = info(account) {
            groups
                .entry((rank, plan))
                .or_insert_with(Vec::new)
                .push((pos, expiry));
        }
    }
    let mut dest: Vec<usize> = (0..accounts.len()).collect();
    let mut rotate_head = false;
    let offset = (turns % head as u64) as usize;
    for mut slots in groups.into_values() {
        if slots.iter().all(|s| s.1 == slots[0].1) {
            continue;
        }
        let mut targets: Vec<_> = slots.iter().map(|s| s.0).collect();
        slots.sort_by_key(|s| s.1);
        if targets[0] < head {
            // A rank may have changed at a subscription boundary while sorting.
            // Fall back before moving any account if a group straddles the head.
            if targets[targets.len() - 1] >= head {
                return false;
            }
            rotate_head = true;
            let passed = targets.partition_point(|&pos| pos < offset);
            let used = (turns / head as u64) * targets.len() as u64 + passed as u64;
            targets.rotate_left(passed);
            let best = slots.iter().take_while(|s| s.1 == slots[0].1).count();
            slots[..best].rotate_left((used % best as u64) as usize);
        }
        for ((src, _), target) in slots.into_iter().zip(targets) {
            dest[src] = target;
        }
    }
    // Move by permutation, without cloning accounts or their credentials.
    for i in 0..dest.len() {
        while dest[i] != i {
            let j = dest[i];
            accounts.swap(i, j);
            dest.swap(i, j);
        }
    }
    if rotate_head {
        accounts[..head].rotate_left(offset);
    }
    rotate_head
}

fn native_sort_ranked<T>(
    host: &NativeHostBridge,
    accounts: &mut [T],
    collection: &CodexLocalAccessCollection,
    namespace: &str,
    id: impl Fn(&T) -> &str,
    rank: impl Fn(&T) -> NativeAccountRank,
) {
    // ACP and other generic callers retain their original scheduler.
    native_sort_ranked_with_ties(
        host,
        accounts,
        collection,
        namespace,
        id,
        rank,
        |_, _, _| false,
    );
}

fn native_sort_ranked_with_ties<T>(
    host: &NativeHostBridge,
    accounts: &mut [T],
    collection: &CodexLocalAccessCollection,
    namespace: &str,
    id: impl Fn(&T) -> &str,
    rank: impl Fn(&T) -> NativeAccountRank,
    auto_ties: impl FnOnce(&mut [T], usize, u64) -> bool,
) {
    use CodexLocalAccessRoutingStrategy as Strategy;
    if accounts.len() < 2 {
        return;
    }
    if collection.routing_strategy == Strategy::Random {
        accounts.shuffle(&mut rand::thread_rng());
    }
    accounts.sort_by_key(&rank);
    if collection.routing_strategy == Strategy::Random {
        return;
    }
    let cursor = host
        .routing_cursors
        .lock()
        .ok()
        .and_then(|cursors| cursors.get(namespace).cloned());
    let first_rank = rank(&accounts[0]);
    let end = accounts
        .iter()
        .take_while(|account| rank(account) == first_rank)
        .count();
    if collection.routing_strategy == Strategy::Auto
        && auto_ties(accounts, end, cursor.as_ref().map_or(0, |c| c.1))
    {
        return;
    }
    if end < 2 {
        return;
    }
    if collection.routing_strategy == Strategy::Custom {
        let mut rng = rand::thread_rng();
        let ranks: HashMap<String, f64> = accounts[..end]
            .iter()
            .map(|account| {
                let weight = collection
                    .custom_routing_rules
                    .iter()
                    .find(|rule| rule.account_id == id(account))
                    .map_or(1, |rule| rule.weight.max(1));
                (
                    id(account).to_owned(),
                    -rng.gen_range(f64::MIN_POSITIVE..1.0f64).ln() / f64::from(weight),
                )
            })
            .collect();
        accounts[..end].sort_by(|left, right| ranks[id(left)].total_cmp(&ranks[id(right)]));
        return;
    }
    let start = if let Some((last, _)) = cursor {
        if let Some(index) = accounts[..end]
            .iter()
            .position(|account| id(account) == last)
        {
            (index + 1) % end
        } else {
            // Cooling down a previous member must not reset this caller's turn.
            let previous = collection.account_ids.iter().position(|id| id == &last);
            accounts[..end]
                .iter()
                .position(|account| {
                    previous.is_some_and(|previous| {
                        collection
                            .account_ids
                            .iter()
                            .position(|item| item == id(account))
                            .is_some_and(|index| index > previous)
                    })
                })
                .unwrap_or(0)
        }
    } else {
        0
    };
    accounts[..end].rotate_left(start);
}

enum RoutingCursorWrite {
    Advance,
    SeedIfEmpty,
}

fn native_commit_routing_cursor(host: &NativeHostBridge, namespace: &str, account: &str) {
    native_write_routing_cursor(host, namespace, account, RoutingCursorWrite::Advance);
}

fn native_write_routing_cursor(
    host: &NativeHostBridge,
    namespace: &str,
    account: &str,
    policy: RoutingCursorWrite,
) {
    if let Ok(mut cursors) = host.routing_cursors.lock() {
        let exists = cursors.contains_key(namespace);
        if exists && matches!(policy, RoutingCursorWrite::SeedIfEmpty) {
            return;
        }
        if !exists && cursors.len() >= NATIVE_ROUTING_CURSOR_LIMIT {
            // This is disposable rotation state, not durable continuity history.
            if let Some(key) = cursors.keys().next().cloned() {
                cursors.remove(&key);
            }
        }
        let cursor = cursors.entry(namespace.to_owned()).or_default();
        cursor.0 = account.to_owned();
        cursor.1 = cursor.1.wrapping_add(1);
    }
}

fn native_soft_binding_key(caller: &str, model: &str, identity: &str) -> String {
    serde_json::to_string(&(caller, model, identity)).unwrap_or_default()
}

// A child may inherit its parent's preference, but owns only its local keys.
// Distinct session/thread aliases without an explicit parent retain their
// ordinary alias behavior; the parent relationship is authoritative here.
fn native_soft_binding_ids<'a>(
    session: Option<&'a str>,
    thread: Option<&'a str>,
    parent: Option<&'a str>,
) -> (Vec<&'a str>, Option<&'a str>) {
    let parent = parent.filter(|parent| {
        thread.is_some_and(|thread| thread != *parent)
            || session.is_some_and(|session| session != *parent)
    });
    // Codex children may retain the root session while naming an immediate
    // parent from another level. An independent child thread is its sole local
    // routing identity; never publish the shared root session as a child alias.
    if let Some(parent) = parent {
        let local = thread
            .filter(|thread| *thread != parent)
            .or_else(|| session.filter(|session| *session != parent));
        return (local.into_iter().collect(), Some(parent));
    }
    let order = [session, thread];
    let mut local = Vec::new();
    for id in order.into_iter().flatten() {
        if Some(id) != parent && !local.contains(&id) {
            local.push(id);
        }
    }
    (local, parent)
}

fn native_soft_failure_unbinds(report: &native_contract::RequestReport) -> bool {
    if report.success || report.account_id.is_empty()
        || report.error.as_deref() == Some("network_recovery_exhausted") {
        return false;
    }
    // The full upstream body decides request scope. A generic credential-scope
    // hint must not override Go's 400/invalid-request classification.
    if report
        .diagnostics
        .as_ref()
        .is_some_and(|context| context.upstream_request_scoped)
    {
        return false;
    }
    let message = report.error_message.as_deref().unwrap_or_default();
    let code = report.error.as_deref().unwrap_or_default();
    // Actual credential scope (including HTTP 401 authentication_error),
    // invalid_grant, Cloudflare, and model failures win over request faults.
    if native_report_model_unavailable(report)
        || report.error_message.as_deref().is_some_and(|message| {
            native_api::upstream_errors::model_unavailable_message(
                report.status,
                message,
                &report.upstream_model,
            )
        })
        || report.credential_scope
        || matches!(report.status, 400 | 401)
            && (code.to_ascii_lowercase().contains("invalid_grant")
                || message.to_ascii_lowercase().contains("invalid_grant"))
        || native_api::diagnostics::is_cloudflare_challenge(message)
        || matches!(report.status, 402 | 429)
    {
        return true;
    }
    fn request_code(code: &str) -> bool {
        matches!(
            code.trim().to_ascii_lowercase().as_str(),
            "cyber_policy"
                | "context_length_exceeded"
                | "message_too_big"
                | "string_above_max_length"
                | "invalid_prompt"
                | "invalid_value"
                | "unsupported_value"
                | "invalid_request"
                | "invalid_request_error"
                | "bad_request_error"
                | "previous_response_not_found"
                | "request_scoped"
                | "connection_lifecycle"
                | "client_cancelled"
                | "client_disconnected"
                | "client_interrupted"
        )
    }
    if report.error.as_deref().is_some_and(request_code) {
        return false;
    }
    if let Some(message) = &report.error_message {
        if let Ok(value) = serde_json::from_str::<Value>(message) {
            if [
                "/error/code",
                "/error/type",
                "/code",
                "/type",
                "/response/error/code",
                "/response/error/type",
                "/body/error/code",
                "/body/error/type",
            ]
            .iter()
            .any(|path| {
                value
                    .pointer(path)
                    .and_then(Value::as_str)
                    .is_some_and(request_code)
            }) {
                return false;
            }
        }
        let message = message.to_ascii_lowercase();
        if message.contains("item with id")
            && message.contains("not found")
            && message.contains("items are not persisted when `store` is set to false")
        {
            return false;
        }
    }
    // HTTP completion retains its numbered status wrapper, not the upstream
    // error code. After the actual body has been classified above, these
    // normally request-scoped statuses may only reach here for Go's model,
    // grant, or challenge exceptions. Local errors never use this wrapper.
    if matches!(report.status, 400 | 409 | 413 | 422)
        && report.error.as_deref() == Some(format!("upstream_http_{}", report.status).as_str())
    {
        return true;
    }
    // Local cancellation, transport/preparation failures, and caller parameter
    // errors do not establish an unhealthy credential. Keep the same boundary
    // used by the host's real upstream cooldown recording.
    native_recorded_failure_cools_account(report)
}

include!("codex_local_access_session_affinity.rs");

impl NativeHostBridge {
    async fn record_soft_binding_result(&self, report: &native_contract::RequestReport) {
        if !self.session_affinity_enabled.load(Ordering::Acquire) {
            return;
        }
        let Some(context) = &report.diagnostics else {
            return;
        };
        if !report.success && !native_soft_failure_unbinds(report) {
            return;
        }
        let mut bindings = self.bindings.lock().await;
        if !self.session_affinity_enabled.load(Ordering::Acquire) {
            return;
        }
        // A late completion for a manually released binding must not touch
        // a later binding of the same session, even back to the same account.
        let trace = context.attempts.iter().rev()
            .find(|attempt| attempt.transport != "preflight")
            .and_then(|attempt| attempt.session_affinity);
        let (session, thread, parent) = if let Some(identity) = &context.routing_identity {
            (
                identity.session_id.as_deref(),
                identity.thread_id.as_deref(),
                identity.parent_thread_id.as_deref(),
            )
        } else {
            (
                context.client_session_id.as_deref(),
                context.client_thread_id.as_deref(),
                None,
            )
        };
        let (local, _) = native_soft_binding_ids(session, thread, parent);
        for id in local {
            let key = native_soft_binding_key(&report.caller.id, &report.requested_model, id);
            if let Some(entry) = bindings.entries.get(key.as_str()) {
                if entry.account != report.account_id || trace.is_some_and(|t| {
                    t.binding != entry.id && t.alias != Some(entry.id)
                }) {
                    continue;
                }
                if report.success {
                    bindings.touch(&key, now_ms());
                } else {
                    bindings.remove(&key);
                }
            }
        }
    }
}

#[cfg(test)]
mod auto_expiry_tests {
    use super::*;

    // (label, normalized plan, remaining quota, subscription expiry)
    type Entry = (char, &'static str, i64, i64);

    fn order(items: &mut [Entry], head: usize, turn: u64) -> bool {
        native_auto_expiry_ties(items, head, turn, |r| {
            let rank = (
                std::cmp::Reverse(AccountUsagePriority::Normal),
                usize::MAX,
                (-300, -r.2, 0),
            );
            Some((rank, r.1.to_string(), r.3))
        })
    }

    #[test]
    fn auto_expiry_prefers_earlier_known_date_within_the_same_plan_and_quota() {
        let mut items = [
            ('a', "plus", 75, i64::MAX),
            ('b', "plus", 75, 200),
            ('c', "plus", 75, 100),
            ('d', "plus", 50, 20),
        ];
        assert!(order(&mut items, 3, 0));
        assert_eq!(items.map(|r| r.0), ['c', 'b', 'a', 'd']);
    }

    #[test]
    fn auto_expiry_preserves_interleaved_plan_slots_and_round_robins_equal_winners() {
        let input = [
            ('a', "plus", 75, 60),
            ('b', "team", 75, 30),
            ('c', "plus", 75, 20),
            ('d', "team", 75, 10),
            ('e', "plus", 75, 20),
        ];
        let mut selected = String::new();
        for turn in 0..10 {
            let mut items = input;
            assert!(order(&mut items, 5, turn));
            for (i, row) in items.iter().enumerate() {
                assert_eq!(row.1, input[(i + turn as usize) % input.len()].1);
            }
            selected.push(items[0].0);
        }
        assert_eq!(selected, "cdedcedcde");
    }

    #[test]
    fn auto_expiry_defers_to_native_cursor_for_identical_or_missing_expiries() {
        let input = [
            ('a', "plus", 70, 100),
            ('b', "team", 70, i64::MAX),
            ('c', "plus", 70, 100),
            ('d', "team", 70, i64::MAX),
        ];
        let mut items = input;
        assert!(!order(&mut items, 4, 2));
        assert_eq!(items, input);
    }

    #[test]
    fn auto_expiry_orders_fallbacks_without_disturbing_a_unique_leader() {
        let mut items = [
            ('a', "plus", 90, 500),
            ('b', "plus", 70, 100),
            ('c', "plus", 70, 80),
        ];
        assert!(!order(&mut items, 1, 100));
        assert_eq!(items.map(|r| r.0), ['a', 'c', 'b']);
    }

    #[test]
    fn auto_expiry_aborts_a_changed_rank_without_partially_reordering_the_list() {
        let input = [('a', "plus", 75, 200), ('b', "plus", 75, 100)];
        let mut items = input;
        assert!(!order(&mut items, 1, 1));
        assert_eq!(items, input);
    }

    fn oauth_account(id: &str, plan: &str, days_left: i64, quota: Option<i32>) -> CodexAccount {
        let mut account = CodexAccount::new(
            id.into(),
            format!("{id}@example.invalid"),
            crate::models::codex::CodexTokens {
                id_token: "fixture-id".into(),
                access_token: "fixture-access".into(),
                refresh_token: None,
            },
        );
        account.plan_type = Some(plan.into());
        let expiry = chrono::Utc::now() + chrono::Duration::days(days_left);
        account.subscription_active_until = Some(expiry.to_rfc3339());
        account.quota = quota.map(|remaining| {
            serde_json::from_value(json!({
                "hourly_percentage": remaining,
                "weekly_percentage": remaining,
            }))
            .unwrap()
        });
        account
    }

    #[test]
    fn business_pro_lite_priority_follows_the_active_plan() {
        let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled": true, "port": 0, "apiKey": "fixture",
            "routingStrategy": "plan_high_first", "accountIds": ["a", "b", "c"],
            "createdAt": 1, "updatedAt": 1
        }))
        .unwrap();
        let host = NativeHostBridge::default();
        let first = |input: &[CodexAccount]| {
            let mut sorted = input.to_vec();
            native_sort_accounts_scoped(&host, &mut sorted, &collection, None, "plan-change");
            sorted[0].id.clone()
        };
        let mut accounts = [
            oauth_account("a", "self_serve_business_prolite", 7, Some(15)),
            oauth_account("b", "chatgptteamplan", 7, Some(90)),
            oauth_account("c", "team", 7, Some(80)),
        ];
        assert_eq!(first(&accounts), "a");

        // 只交换套餐，保持账号顺序和各自的剩余额度不变。
        accounts[0].plan_type = Some("team".into());
        accounts[2].plan_type = Some("self_serve_business_prolite".into());
        assert_eq!(first(&accounts), "c");
        accounts[2] = oauth_account("c", "self_serve_business_prolite", -1, Some(80));
        assert_eq!(first(&accounts), "b");
    }

    #[test]
    fn business_pro_lite_rank_does_not_promote_other_business_plans() {
        let rank = |plan| resolve_plan_rank(&oauth_account("test", plan, 7, None)).unwrap();
        let premium = rank("self_serve_business_prolite");
        assert!(premium > rank("team"));
        assert!(premium < rank("prolite"));
        assert_eq!(rank("business"), rank("team"));
        assert_eq!(rank("self_serve_business_usage_based"), rank("team"));
    }

    #[test]
    fn astra_audio_hints_expire_and_never_cross_caller_scope() {
        let mut hints = NativeAudioHints::default();
        let start = Instant::now();
        hints.note("first", "a", start);
        hints.note("second", "b", start + Duration::from_secs(1));
        assert_eq!(hints.for_caller("first", start), HashSet::from(["a".into()]));
        assert_eq!(hints.for_caller("second", start), HashSet::from(["b".into()]));
        assert!(hints.for_caller("first", start + NativeAudioHints::TTL).is_empty());
        assert!(hints.for_caller("second", start + NativeAudioHints::TTL).contains("b"));
        let end = start + NativeAudioHints::TTL + Duration::from_secs(1);
        for id in 0..=NativeAudioHints::LIMIT { hints.note("first", &id.to_string(), end); }
        assert_eq!(hints.rejected.len(), NativeAudioHints::LIMIT);
        assert!(hints.for_caller("first", end + NativeAudioHints::TTL).is_empty());
    }

    #[test]
    fn astra_audio_order_preserves_all_members_and_different_model_boundaries() {
        let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled":true, "port":0, "apiKey":"fixture", "routingStrategy":"auto",
            "accountIds":["a","b","c","d","e"], "createdAt":1, "updatedAt":1
        })).unwrap();
        let mut accounts: Vec<_> = ["a","b","c","d","e"].iter()
            .map(|id| oauth_account(id,"plus",7,Some(70))).collect();
        let deferred = HashSet::from(["a".into(), "c".into(), "d".into()]);
        native_order_astra_audio(&mut accounts, &collection, None, &deferred, |a| a.id != "c");
        assert_eq!(accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["b","a","c","e","d"]);
        let before = accounts.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        let all = before.iter().cloned().collect();
        native_order_astra_audio(&mut accounts, &collection, None, &all, |_| true);
        assert_eq!(accounts.iter().map(|a| a.id.clone()).collect::<Vec<_>>(), before);

        let mut mixed = ["a", "api", "b", "other", "c"].iter()
            .map(|id| oauth_account(id, "plus", 7, Some(70))).collect::<Vec<_>>();
        let deferred = HashSet::from(["a".into(), "b".into()]);
        native_order_astra_audio(&mut mixed, &collection, None, &deferred, |account| {
            !matches!(account.id.as_str(), "api" | "other")
        });
        assert_eq!(
            mixed.iter().map(|account| account.id.as_str()).collect::<Vec<_>>(),
            ["a", "api", "b", "other", "c"]
        );
    }

    fn auto_picks(input: &[CodexAccount]) -> [String; 3] {
        const SCOPE: &str = "auto-expiry";
        let host = NativeHostBridge::default();
        let collection: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled": true, "port": 0, "apiKey": "fixture",
            "routingStrategy": "auto",
            "accountIds": input.iter().map(|a| &a.id).collect::<Vec<_>>(),
            "createdAt": 1, "updatedAt": 1,
        }))
        .unwrap();

        std::array::from_fn(|_| {
            // Each request starts in pool order. Only the committed cursor carries over.
            let mut accounts = input.to_vec();
            native_sort_accounts_scoped(&host, &mut accounts, &collection, None, SCOPE);
            let picked = &accounts[0].id;
            native_commit_routing_cursor(&host, SCOPE, picked);
            picked.clone()
        })
    }

    #[test]
    fn auto_expiry_uses_committed_turns_for_interleaved_plans() {
        let input = [
            oauth_account("a", "plus", 7, Some(70)),
            oauth_account("b", "team", 3, Some(70)),
            oauth_account("c", "plus", 1, Some(70)),
        ];
        assert_eq!(auto_picks(&input), ["c", "b", "c"]);
    }

    #[test]
    fn auto_expiry_keeps_round_robin_when_quota_is_missing() {
        let input = [
            oauth_account("a", "plus", 7, None),
            oauth_account("b", "plus", 1, None),
        ];
        assert_eq!(auto_picks(&input), ["a", "b", "a"]);
    }

    #[test]
    fn auto_expiry_demotes_expired_subscriptions_even_with_more_quota() {
        let input = [
            oauth_account("a", "plus", -1, Some(90)),
            oauth_account("b", "plus", 1, Some(70)),
        ];
        assert_eq!(auto_picks(&input), ["b", "b", "b"]);
    }
}
