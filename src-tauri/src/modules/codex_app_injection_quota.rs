// API 服务注入的手动额度刷新：跨平台目标、有限并发与单飞。

#[derive(Default)]
struct QuotaReadState {
    pending: bool,
    accounts_refreshed: bool,
    error: Option<&'static str>,
}

impl QuotaReadState {
    fn begin(&mut self, accounts_refreshed: bool) {
        self.pending = true;
        self.accounts_refreshed = accounts_refreshed;
        self.error = None;
    }

    fn finish(&mut self, result: Result<QuotaResponse, String>, quota: &mut QuotaResponse) {
        self.pending = false;
        let refreshed = std::mem::take(&mut self.accounts_refreshed);
        match result {
            Ok(value) => {
                *quota = value;
                self.error = None;
            }
            Err(reason) => {
                logger::log_warn(&format!("[Codex App Injection] 额度快照更新失败: {reason}"));
                self.error = Some(if refreshed {
                    "quotaReadAfterRefreshFailed"
                } else {
                    "quotaReadFailed"
                });
            }
        }
    }
}

// Never log the URL, authorization header, response body or raw reqwest error.
fn local_request_error(error: reqwest::Error, port: u16) -> String {
    use std::error::Error;
    let reason = if error.is_timeout() {
        format!("请求超时（{} 秒）", CDP_CONNECT_TIMEOUT.as_secs())
    } else if error.is_connect() {
        let mut source = error.source();
        while let Some(cause) = source {
            if let Some(io) = cause.downcast_ref::<std::io::Error>() {
                return format!("端口 {port} 连接失败: {:?}", io.kind());
            }
            source = cause.source();
        }
        "连接失败".to_owned()
    } else if error.is_decode() {
        "响应解析失败".to_owned()
    } else if error.is_body() {
        "响应读取失败".to_owned()
    } else if error.is_builder() {
        "请求构建失败".to_owned()
    } else {
        "请求发送失败".to_owned()
    };
    format!("端口 {port} {reason}")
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
    gateway: &ProfileGatewayConfig,
) -> Result<Option<bool>, String> {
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
    fn snapshot_failure_preserves_cache_and_only_reports_confirmed_refreshes() {
        let mut state = QuotaReadState::default();
        let mut quota = QuotaResponse::default();
        state.finish(Err("自动读取失败".into()), &mut quota);
        assert_eq!(state.error, Some("quotaReadFailed"));
        assert_eq!(quota.account_count, None);

        quota.weekly_remaining_percent = Some(73);
        state.begin(true);
        assert!(state.error.is_none());
        state.finish(Err("读取失败".into()), &mut quota);
        assert!(!state.pending);
        assert_eq!(state.error, Some("quotaReadAfterRefreshFailed"));
        assert_eq!(quota.weekly_remaining_percent, Some(73));

        state.begin(false);
        state.finish(Err("读取失败".into()), &mut quota);
        assert_eq!(state.error, Some("quotaReadFailed"));
        state.finish(Ok(QuotaResponse::empty_pool()), &mut quota);
        assert!(state.error.is_none());
        assert_eq!(quota.account_count, Some(0));
        assert_eq!(quota.weekly_remaining_percent, None);
    }

    #[test]
    fn quota_endpoint_accepts_only_supported_loopback_hosts_and_drops_query() {
        for host in ["localhost", "127.0.0.1", "[::1]"] {
            let base = format!("http://{host}:3210/v1/?secret=private#fragment");
            assert_eq!(
                local_quota_url(&base).unwrap().as_str(),
                format!("http://{host}:3210/v1/cockpit/quota")
            );
        }
        for base in ["invalid private", "https://example.org/private"] {
            assert!(!local_quota_url(base).unwrap_err().contains("private"));
        }
    }

    async fn serve_once(path: &'static str, status: u16, body: &'static str) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut socket, _) = server.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            assert!(request.starts_with(format!("GET {path} ").as_bytes()));
            let reply = format!(
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        });
        port
    }

    #[tokio::test]
    async fn quota_timeout_is_distinct_from_connection_refused() {
        let client = activity::local_desktop_client().unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", server.local_addr().unwrap());
        let error = fetch_local_quota(&client, &url, "private-key")
            .await
            .unwrap_err();
        assert!(error.contains("超时"), "{error}");
        drop(server);
        let error = fetch_local_quota(&client, &url, "private-key")
            .await
            .unwrap_err();
        assert!(error.contains("ConnectionRefused"), "{error}");
    }

    #[tokio::test]
    async fn desktop_client_reads_cdp_and_quota_and_redacts_http_failures() {
        let client = activity::local_desktop_client().unwrap();
        let port = serve_once("/json/list", 200, r#"[{"type":"page","id":"test"}]"#).await;
        assert_eq!(query_targets(&client, port).await[0].target_id, "test");

        let path = "/v1/cockpit/quota";
        let port = serve_once(path, 200, r#"{"accountCount":3}"#).await;
        let result = fetch_local_quota(&client, &format!("http://localhost:{port}"), "test").await;
        assert_eq!(result.unwrap().account_count, Some(3));
        for (status, expected) in [(401, "HTTP 401"), (502, "HTTP 502"), (200, "解析失败")] {
            let port = serve_once(path, status, "private-body").await;
            let url = format!("http://127.0.0.1:{port}/v1?private-query");
            let error = fetch_local_quota(&client, &url, "private-key")
                .await
                .unwrap_err();
            assert!(
                error.contains(expected) && error.contains(&port.to_string()),
                "{error}"
            );
            assert!(!error.contains("private"));
        }
    }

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
