// API 服务注入的手动额度刷新：跨平台目标、有限并发与单飞。

// A refresh may finish while an older snapshot request is still in flight.
// `fetch_due` marks that result as obsolete until the post-refresh fetch starts.
fn finish_quota_snapshot(
    value: Option<QuotaResponse>,
    fetch_due: bool,
    quota: &mut QuotaResponse,
    snapshot_pending: &mut bool,
    refresh_error: &mut Option<&'static str>,
) -> bool {
    if fetch_due {
        return false;
    }
    let was_manual = *snapshot_pending;
    *snapshot_pending = false;
    match value {
        Some(value) => *quota = value,
        None if was_manual && refresh_error.is_none() => *refresh_error = Some("refreshFailed"),
        None => {}
    }
    true
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct InjectionQuotaSource(&'static str, String);

#[derive(Default, Debug, PartialEq, Eq)]
struct ApiServiceQuotaRefreshTargets {
    existing_account_count: usize,
    codex_ids: Vec<String>,
    sources: Vec<InjectionQuotaSource>,
}

fn collect_api_service_quota_targets(
    ids: &[String],
    load_codex: impl Fn(&str) -> Option<CodexAccount>,
) -> ApiServiceQuotaRefreshTargets {
    let mut targets = ApiServiceQuotaRefreshTargets::default();
    let mut seen = HashSet::new();
    let mut grok_seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        if let Some((platform, source)) = codex_local_access::injection_acp_member(id) {
            // The source loader runs in the actual refresh. A missing ACP source
            // must report a failure, not disappear from the refresh denominator.
            targets
                .sources
                .push(InjectionQuotaSource(platform.slug(), source.to_owned()));
            targets.existing_account_count += 1;
            continue;
        }
        if id.contains([':', '/', '\\']) {
            continue;
        }
        let Some(account) = load_codex(id) else {
            continue;
        };
        targets.existing_account_count += 1;
        if codex_account::is_grok_upstream_provider(&account) {
            if let Some(id) = account
                .upstream_grok_account_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                if grok_seen.insert(id.to_owned()) {
                    targets
                        .sources
                        .push(InjectionQuotaSource("grok", id.to_owned()));
                }
            }
        } else if codex_quota::supports_quota_refresh(&account) {
            targets.codex_ids.push(account.id);
        }
    }
    targets
}

async fn refresh_profile_quota(
    app: &AppHandle,
    profile: PathBuf,
) -> Result<Option<(i32, usize)>, String> {
    let gateway = tokio::task::spawn_blocking(move || read_profile_gateway_config(&profile))
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "读取当前实例的 API 服务配置失败".to_owned())?;
    refresh_api_service_quota_pool(app, &gateway.api_key).await
}

async fn api_service_quota_refresh_targets(
    bearer: &str,
) -> Result<Option<ApiServiceQuotaRefreshTargets>, String> {
    let Some(collection) = codex_local_access::get_local_access_state()
        .await?
        .collection
    else {
        return Ok(None);
    };
    let ids = codex_local_access::injection_account_ids_for_bearer(&collection, bearer)
        .ok_or_else(|| "当前实例未匹配有效的 API 服务密钥".to_owned())?;
    if ids.is_empty() {
        return Ok(Some(ApiServiceQuotaRefreshTargets::default()));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let targets = collect_api_service_quota_targets(&ids, codex_account::load_account);
        // 原子替换时的暂时读取失败不能被当成真正的空池。
        (targets.existing_account_count > 0).then_some(targets)
    })
    .await
    .map_err(|error| format!("读取 API 服务额度刷新目标失败: {}", error))
}

async fn api_service_account_pool_is_empty(
    gateway: Option<&ProfileGatewayConfig>,
) -> Result<Option<bool>, String> {
    let Some(gateway) = gateway else {
        return Ok(None);
    };
    let state = codex_local_access::get_local_access_state().await?;
    Ok(state.collection.as_ref().and_then(|collection| {
        codex_local_access::injection_account_ids_for_bearer(collection, &gateway.api_key)
            .map(|ids| ids.is_empty())
    }))
}

// Codex already schedules refreshes per account. For the other platforms,
// overlapping pools and direct windows must share only the same source's work.
// Weak handles let a cancelled last waiter drop the request immediately.
fn shared_source_refresh(
    source: InjectionQuotaSource,
    request: impl std::future::Future<Output = Result<(), String>> + Send + 'static,
) -> impl std::future::Future<Output = Result<(), String>> {
    use futures_util::future::{BoxFuture, FutureExt, WeakShared};
    type Flight = WeakShared<BoxFuture<'static, Result<(), String>>>;
    static ACTIVE: OnceLock<Mutex<HashMap<InjectionQuotaSource, Flight>>> = OnceLock::new();
    let mut active = ACTIVE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(pending) = active.get(&source).and_then(WeakShared::upgrade) {
        return pending;
    }
    active.retain(|_, flight| flight.upgrade().is_some());
    let pending = request.boxed().shared();
    if let Some(weak) = pending.downgrade() {
        active.insert(source, weak);
    }
    pending
}

async fn refresh_injected_source_quota(platform: &'static str, id: String) -> Result<(), String> {
    shared_source_refresh(InjectionQuotaSource(platform, id.clone()), async move {
        let error = match platform {
            "grok" => {
                let result = crate::modules::grok_account::refresh_account(&id).await;
                // A quota error may still have rotated the upstream credentials.
                codex_local_access::sync_grok_upstream_auth_files_in_background(id);
                result?.quota_query_last_error
            }
            "workbuddy" => {
                crate::modules::workbuddy_account::refresh_account_token(&id)
                    .await?
                    .quota_query_last_error
            }
            _ => {
                return crate::modules::t3code_provider_bindings::refresh_bound_account_quota(
                    platform, &id,
                )
                .await
            }
        };
        match error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    })
    .await
}

async fn refresh_pool_sources<F, Fut>(sources: Vec<InjectionQuotaSource>, refresh: F) -> i32
where
    F: Fn(&'static str, String) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let refresh = &refresh;
    let mut results = futures_util::stream::iter(sources.into_iter().map(
        |InjectionQuotaSource(platform, id)| async move {
            let limit = if platform == "grok" { 120 } else { 25 };
            let result = timeout(Duration::from_secs(limit), refresh(platform, id.clone())).await;
            match result {
                Ok(Ok(())) => 1,
                failure => {
                    logger::log_warn(&format!(
                        "[Codex App Injection] {} 额度刷新失败（保留缓存）: account_id={}, timeout={}",
                        platform, id, failure.is_err()
                    ));
                    0
                }
            }
        },
    ))
    .buffer_unordered(4);
    let mut success_count = 0;
    while let Some(success) = results.next().await {
        success_count += success;
    }
    success_count
}

async fn refresh_api_service_quota_pool(
    app: &AppHandle,
    bearer: &str,
) -> Result<Option<(i32, usize)>, String> {
    let Some(targets) = api_service_quota_refresh_targets(bearer).await? else {
        return Ok(None);
    };
    if targets.existing_account_count == 0 {
        return Ok(Some((0, 0)));
    }
    let total = targets.codex_ids.len() + targets.sources.len();
    if total == 0 {
        return Err("API 服务账号池暂无可刷新的额度".to_string());
    }
    let codex_refresh = async {
        if targets.codex_ids.is_empty() {
            return 0;
        }
        match crate::commands::codex::refresh_codex_quotas_batch(
            app.clone(),
            targets.codex_ids,
            Some(true),
            Some(false),
        )
        .await
        {
            Ok(count) => count,
            Err(error) => {
                logger::log_warn(&format!(
                    "[Codex App Injection] Codex 额度刷新失败: {}",
                    error
                ));
                0
            }
        }
    };
    let (codex_count, source_count) = tokio::join!(
        codex_refresh,
        refresh_pool_sources(targets.sources, refresh_injected_source_quota)
    );
    let success_count = codex_count + source_count;
    if success_count == 0 {
        return Err("API 服务账号池额度刷新失败".to_string());
    }
    Ok(Some((success_count, total)))
}

#[cfg(test)]
mod injection_refresh_tests {
    use super::*;

    #[test]
    fn pure_and_mixed_pools_resolve_each_platform_source_only_once() {
        let mut ids: Vec<String> = [
            "workbuddy-oauth:abc",
            "antigravity-oauth:abc",
            "workbuddy-oauth:abc",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let pure = collect_api_service_quota_targets(&ids, |_| panic!("not a Codex account"));
        assert_eq!(pure.existing_account_count, 2);
        assert_eq!(
            pure.sources,
            [
                InjectionQuotaSource("workbuddy", "abc".into()),
                InjectionQuotaSource("antigravity", "abc".into())
            ]
        );
        assert!(pure.codex_ids.is_empty());
        ids.extend([
            "team".to_owned(),
            "team".to_owned(),
            "antigravity-oauth:../bad".to_owned(),
        ]);
        let mixed = collect_api_service_quota_targets(&ids, |id| {
            assert_eq!(id, "team");
            Some(CodexAccount::new(
                id.into(),
                "test@example.invalid".into(),
                crate::models::codex::CodexTokens {
                    access_token: String::new(),
                    id_token: String::new(),
                    refresh_token: None,
                },
            ))
        });
        assert_eq!(mixed.existing_account_count, 3);
        assert_eq!(mixed.sources, pure.sources);
        assert_eq!(mixed.codex_ids, ["team"]);
    }

    #[tokio::test]
    async fn concurrent_refreshes_share_failures_only_for_the_same_source_and_can_retry() {
        let source = InjectionQuotaSource("workbuddy", "fixture".to_owned());
        let first = shared_source_refresh(source.clone(), async { Err("upstream".into()) });
        let concurrent = shared_source_refresh(source.clone(), async { Ok(()) });
        let other = shared_source_refresh(
            InjectionQuotaSource("antigravity", "fixture".to_owned()),
            async { Ok(()) },
        );
        let (first, concurrent, other) = tokio::join!(first, concurrent, other);
        assert_eq!(first.as_ref().unwrap_err(), "upstream");
        assert_eq!(concurrent, first);
        assert!(other.is_ok());
        let cancelled = shared_source_refresh(source.clone(), std::future::pending());
        drop(cancelled);
        assert!(shared_source_refresh(source, async { Ok(()) })
            .await
            .is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_and_a_failed_account_keep_other_platform_results() {
        let count = refresh_pool_sources(
            vec![
                InjectionQuotaSource("workbuddy", "slow".into()),
                InjectionQuotaSource("workbuddy", "failed".into()),
                InjectionQuotaSource("antigravity", "good".into()),
            ],
            |_, id| async move {
                match id.as_str() {
                    "slow" => std::future::pending().await,
                    "failed" => Err("unavailable".into()),
                    _ => Ok(()),
                }
            },
        )
        .await;
        assert_eq!(count, 1);
    }
}
