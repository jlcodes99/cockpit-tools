//! Read only the source referenced by this Codex instance. Multiple windows using
//! one account share a quota refresh, while model selection stays per composer.
use super::*;
use crate::models::codex_local_access::AcpPoolModel;
use crate::models::t3code::normalize_quota_timestamp;
use crate::modules::codex_local_access::AcpLaunchPlatform;
use crate::modules::t3code_provider_bindings::{self as bindings, extensions};
use std::sync::{Arc, Weak};
use tokio::sync::{watch, Notify};

const AUTO_REFRESH: Duration = Duration::from_secs(45);

/// T3's binding cards consume the same scoped snapshot as the composer, but
/// need a flat list. Keep platform windows distinct from the ChatGPT pair.
pub(super) fn append_pool_windows(
    output: &mut Vec<T3CodeQuotaWindowView>,
    pools: &[Value],
    locale: &str,
) {
    for pool in pools {
        let (Some(name), Some(driver)) = (pool["name"].as_str(), pool["driver"].as_str()) else {
            continue;
        };
        let coverage = |count: &Value| match (count.as_u64(), pool["count"].as_u64()) {
            (Some(n), Some(total)) if n < total => format!(" ({n}/{total})"),
            _ => String::new(),
        };
        if let Some(amount) = pool["credits"].as_f64() {
            let credits = i18n::translate(locale, "accounts.credits.label", &[]);
            output.push(T3CodeQuotaWindowView {
                id: format!("acp:{driver}:credits"),
                label: format!("{name} · {credits}{}", coverage(&pool["reported"])),
                remaining: T3CodeQuotaRemaining::Amount { remaining_amount: amount },
                reset_time: None,
            });
        }
        for window in pool["windows"].as_array().into_iter().flatten() {
            let Some(id) = window["id"].as_str() else { continue };
            let Some(percent) = window["remainingPercent"].as_i64().and_then(|v| i32::try_from(v).ok()) else { continue };
            let period = window["group"]["period"].as_str()
                .or_else(|| id.rsplit_once(['-', ':']).map(|(_, suffix)| suffix));
            let period_key = match period {
                Some("weekly") => Some("codex.localAccess.quotaPool.weeklyShort"),
                Some("5h") => Some("codex.localAccess.quotaPool.hourlyShort"),
                _ => None,
            };
            let label = match period_key {
                Some(key) => {
                    let group = window["group"]["name"].as_str()
                        .or_else(|| id.rsplit_once(['-', ':']).map(|(group, _)| group)).unwrap_or(id);
                    format!("{group} · {}", i18n::translate(locale, key, &[]))
                }
                None => window["label"].as_str().unwrap_or(id).to_string(),
            };
            output.push(T3CodeQuotaWindowView {
                id: format!("acp:{driver}:window:{id}"),
                label: format!("{name} · {label}{}", coverage(&window["count"])),
                remaining: T3CodeQuotaRemaining::Percent { remaining_percent: percent },
                reset_time: window["resetTime"].as_str().map(str::to_owned),
            });
        }
    }
}

pub(super) fn workbuddy_snapshot(account: &crate::models::workbuddy::WorkbuddyAccount) -> Value {
    let windows = extensions::extract_codebuddy_suite_windows(
        account.quota_raw.as_ref(),
        account.usage_raw.as_ref(),
    );
    json!({
        "name": account.nickname.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&account.email),
        "plan": extensions::workbuddy_display_plan(account),
        "windows": windows,
        "updatedAt": normalize_quota_timestamp(account.usage_updated_at),
        "stale": account.quota_query_last_error.is_some(),
    })
}

pub(super) fn antigravity_snapshot(account: &crate::models::Account) -> Value {
    let quota = account.quota.as_ref();
    let credits = quota
        .into_iter()
        .flat_map(|q| &q.credits)
        .filter_map(|item| {
            item.credit_amount
                .as_ref()?
                .replace(',', "")
                .trim()
                .parse::<f64>()
                .ok()
        })
        .filter(|v| v.is_finite())
        .reduce(|a, b| a + b);
    json!({
        "name": account.email,
        "plan": bindings::antigravity_plan(quota),
        "windows": bindings::antigravity_quota_windows(quota),
        "groups": quota.filter(|q| !q.quota_summary_stale).and_then(|q| q.quota_summary_groups.as_ref()),
        "credits": credits,
        "updatedAt": normalize_quota_timestamp(quota.map(|q|q.last_updated).or(account.usage_updated_at)),
        "stale": quota.is_some_and(|q| q.quota_data_stale) || account.quota_error.is_some(),
    })
}

async fn read_snapshot(platform: AcpLaunchPlatform, id: &str) -> Option<Value> {
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || match platform {
        AcpLaunchPlatform::Workbuddy => crate::modules::workbuddy_account::load_account(&id)
            .filter(|account| account.id == id)
            .as_ref()
            .map(workbuddy_snapshot),
        AcpLaunchPlatform::Antigravity => crate::modules::account::load_account(&id)
            .ok()
            .filter(|account| account.id == id)
            .as_ref()
            .map(antigravity_snapshot),
    })
    .await
    .ok()
    .flatten()
}

#[derive(Default, Clone)]
struct Snapshot {
    data: Value,
    refreshing: bool,
    failed: bool,
}

struct Feed {
    snapshot: watch::Receiver<Snapshot>,
    refresh: Arc<Notify>,
}

fn subscribe(platform: AcpLaunchPlatform, source: &str) -> Arc<Feed> {
    static FEEDS: OnceLock<Mutex<HashMap<String, Weak<Feed>>>> = OnceLock::new();
    let mut feeds = FEEDS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let key = platform.account_id(source);
    if let Some(feed) = feeds.get(&key).and_then(Weak::upgrade) {
        return feed;
    }
    feeds.retain(|_, feed| feed.strong_count() > 0);
    let (sender, snapshot) = watch::channel(Snapshot::default());
    let feed = Arc::new(Feed {
        snapshot,
        refresh: Arc::new(Notify::new()),
    });
    feeds.insert(key, Arc::downgrade(&feed));
    tokio::spawn(poll(
        platform,
        source.to_owned(),
        sender,
        feed.refresh.clone(),
    ));
    feed
}

async fn poll(
    platform: AcpLaunchPlatform,
    id: String,
    sender: watch::Sender<Snapshot>,
    refresh: Arc<Notify>,
) {
    let mut state = Snapshot::default();
    let mut last_refresh = Instant::now() - AUTO_REFRESH;
    let mut manual = false;
    let mut refresh_failed = false;
    loop {
        if sender.is_closed() {
            return;
        }
        if let Ok(Some(data)) = timeout(Duration::from_secs(5), read_snapshot(platform, &id)).await
        {
            state.failed = refresh_failed || data["stale"] == true;
            state.data = data;
        } else {
            state.failed = true;
        }
        state.refreshing = false;
        if sender.send(state.clone()).is_err() {
            return;
        }
        // Reconnecting windows can immediately reuse a recently refreshed account.
        let recent = state.data["updatedAt"].as_i64().is_some_and(|updated| {
            (0..AUTO_REFRESH.as_secs() as i64).contains(&(chrono::Utc::now().timestamp() - updated))
        });
        let due = !recent && last_refresh.elapsed() >= AUTO_REFRESH;
        if manual || due {
            last_refresh = Instant::now();
            if manual {
                state.refreshing = true;
                state.failed = false;
                sender.send_replace(state.clone());
            }
            let result = timeout(
                Duration::from_secs(25),
                refresh_injected_source_quota(platform.slug(), id.clone()),
            )
            .await;
            refresh_failed = !matches!(result, Ok(Ok(())));
            if refresh_failed {
                logger::log_warn(&format!(
                    "[Codex App Injection] {} quota refresh failed",
                    platform.name()
                ));
            }
            manual = false;
            continue;
        }
        tokio::select! {
            _ = sender.closed() => return,
            _ = refresh.notified() => manual = true,
            _ = tokio::time::sleep(QUOTA_REFRESH_INTERVAL) => {}
        }
    }
}

pub(super) async fn run(
    port: u16,
    profile: &Path,
    platform: AcpLaunchPlatform,
    source: &str,
    models: &[AcpPoolModel],
) {
    let Some(client) = activity::local_desktop_client() else {
        logger::log_warn("[Codex App Injection] 无法创建本机直连客户端");
        return;
    };
    let mut subscription = None;
    let config_path = profile.join("config.toml");
    let account_id = platform.account_id(source);
    let scope = Arc::new(output_speed::DedicatedMetrics::new(profile, &account_id));
    let mut metrics = InjectionUsagePoller::new(profile);
    metrics.dedicated = Some(scope.clone());
    let mut threads = HashSet::new();
    let mut contexts = json!({});
    let default_model = tokio::task::spawn_blocking(move || {
        let config = crate::modules::codex_config_format::load_codex_config_doc(
            &config_path,
        )
        .ok()?;
        config.get("model")?.as_str().map(str::to_owned)
    })
    .await
    .ok()
    .flatten();
    let models = models
        .iter()
        .map(|m| json!({"id":m.id,"name":m.name,"contextWindow":m.context_window}))
        .collect::<Vec<_>>();
    let mut handled = None;
    let mut transport = transport::Transport::default();
    let mut labels = StatuslineLocale::default();
    let mut activity = crate::modules::codex_native_api::acp_activity::Subscription::new(profile);
    while !app_lifecycle::is_shutdown_started() && enabled_for_app() {
        let targets: Vec<_> = query_targets(&client, port)
            .await
            .into_iter()
            .filter(is_codex_app_target)
            .collect();
        transport.reconcile(&targets);
        if targets.is_empty() {
            subscription = None;
            tokio::time::sleep(INJECTION_INTERVAL).await;
            continue;
        }
        let feed = subscription.get_or_insert_with(|| subscribe(platform, source));
        let locale = config::get_user_config().language;
        labels.update(&locale);
        let mut changes = feed.snapshot.clone();
        let snapshot = changes.borrow_and_update().clone();
        contexts = crate::modules::codex_local_access::acp_composer_contexts(
            profile, &account_id, platform, &threads, &contexts,
        ).await;
        let mut state = contexts.clone();
        let samples = metrics.collect();
        state["__binding"] = json!({"binding": scope.binding});
        for thread in &threads {
            if let Some(speed) = samples[thread].get("outputSpeed").filter(|v| v.is_object()) {
                state[thread]["threadId"] = json!(thread);
                state[thread]["outputSpeed"] = speed.clone();
            }
        }
        state["__acpProgress"] = activity.snapshot();
        state["__acp"] = json!({
            "driver": platform.slug(), "models": models, "source": snapshot.data, "locale":locale,
        });
        let script = injection_script(
            platform.name(),
            &QuotaResponse::default(),
            &labels,
            snapshot.refreshing,
            handled.as_deref(),
            &[],
            &[],
            InjectionBadgeKind::CodexQuota,
            default_model.as_deref(),
            &state,
            snapshot.failed.then_some("refreshFailed"),
        );
        threads.clear();
        for target in &targets {
            let Some(result) = transport.update(target, &script).await else {
                continue;
            };
            if let Some(thread) = result.thread_id {
                if result.runtime_help {
                    activity.open_help(&thread);
                }
                threads.insert(thread);
            }
            let Some(token) = result.refresh_request_token else {
                continue;
            };
            if handled.as_ref() != Some(&token) {
                handled = Some(token);
                feed.refresh.notify_one();
            }
        }
        metrics.request(threads.iter().cloned().collect());
        tokio::select! {
            _ = activity.changed() => {},
            _ = changes.changed() => {},
            _ = tokio::time::sleep(INJECTION_INTERVAL) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbuddy_uses_source_packages_without_copying_credentials() {
        let account: crate::models::workbuddy::WorkbuddyAccount=serde_json::from_value(json!({
            "id":"wb","email":"test@example.invalid","nickname":"Test","created_at":1,"last_used":1,
            "access_token":"private-auth","plan_type":"UNKNOWN","usage_updated_at":1_765_000_100_000_i64,
            "quota_raw":{"userResource":{"data":{"Response":{"Data":{"Accounts":[
                {"Status":0,"PackageCode":"TCACA_code_008_cfWoLwvjU4","CycleCapacityRemainPrecise":"7,500.42"},
                {"Status":0,"PackageCode":"TCACA_code_009_0XmEQc2xOf","CycleCapacityRemainPrecise":"2.5"},
                {"Status":1,"PackageCode":"TCACA_code_002_AkiJS3ZHF5","CycleCapacityRemainPrecise":"200"}
            ]}}}}}
        })).unwrap();
        let snapshot = workbuddy_snapshot(&account);
        assert_eq!(snapshot["plan"], "FREE");
        assert_eq!(snapshot["windows"][0]["remainingAmount"], 7502.92);
        assert_eq!(snapshot["updatedAt"], 1_765_000_100);
        assert!(!snapshot.to_string().contains("private-auth"));
    }

    #[test]
    fn antigravity_retains_zero_and_omits_missing_credits_and_stale_groups() {
        let mut account = crate::models::Account::new(
            "ag".into(),
            "ag@example.invalid".into(),
            crate::models::TokenData::new(
                "private-access".into(),
                "private-refresh".into(),
                3600,
                None,
                None,
                None,
            ),
        );
        assert!(antigravity_snapshot(&account)["credits"].is_null());
        account.quota = Some(
            serde_json::from_value(json!({
                "last_updated":1_765_000_100,"tier_id":"g1-pro-tier",
                "models":[{"name":"gemini:5h","percentage":0,"reset_time":"2026-12-12T00:00:00Z"}],
                "credits":[{"credit_type":"ai","credit_amount":"0"}],
                "quota_summary_stale":true, "quota_summary_groups":[]
            }))
            .unwrap(),
        );
        let snapshot = antigravity_snapshot(&account);
        assert_eq!(snapshot["plan"], "g1-pro-tier");
        assert_eq!(snapshot["credits"], 0.0);
        assert_eq!(snapshot["windows"][0]["remainingPercent"], 0);
        assert!(snapshot["groups"].is_null());
        assert!(!snapshot.to_string().contains("private-"));
    }

    #[tokio::test]
    async fn quota_polls_are_shared_only_for_the_same_platform_and_account() {
        // No await here: release every reader before the spawned polling tasks can start.
        let first = subscribe(AcpLaunchPlatform::Workbuddy, "account-a");
        let second = subscribe(AcpLaunchPlatform::Workbuddy, "account-a");
        let other = subscribe(AcpLaunchPlatform::Workbuddy, "account-b");
        let google = subscribe(AcpLaunchPlatform::Antigravity, "account-a");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &other));
        assert!(!Arc::ptr_eq(&first, &google));
    }
}
