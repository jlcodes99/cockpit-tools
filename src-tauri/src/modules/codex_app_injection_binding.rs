//! Resolve service identity and selected model off the injection/render loop.
use super::*;

const READ_TIMEOUT: Duration = Duration::from_secs(2);
const RETAIN_VERIFIED_FOR: Duration = Duration::from_secs(15);
type BindingResult = Result<(Option<String>, output_speed::OutputSpeedSelection), String>;
type BindingReader = std::sync::Arc<dyn Fn(&Path) -> BindingResult + Send + Sync>;

pub(super) struct BindingPoller {
    profile: PathBuf,
    task: JoinSet<(Instant, BindingResult)>,
    task_started: Option<Instant>,
    task_expired: bool,
    reader: BindingReader,
    binding: Option<String>,
    selection: output_speed::OutputSpeedSelection,
    initialized: bool,
    verified: bool,
    verified_at: Instant,
    warned_at: Instant,
}

impl BindingPoller {
    pub(super) fn new(profile: &Path) -> Self {
        Self::with_reader(profile, std::sync::Arc::new(read_binding))
    }

    fn with_reader(profile: &Path, reader: BindingReader) -> Self {
        Self {
            profile: profile.into(),
            task: JoinSet::new(),
            task_started: None,
            task_expired: false,
            reader,
            binding: None,
            selection: output_speed::OutputSpeedSelection::default(),
            initialized: false,
            verified: false,
            verified_at: Instant::now() - Duration::from_secs(30),
            warned_at: Instant::now() - Duration::from_secs(30),
        }
    }

    pub(super) fn collect(&mut self) -> Value {
        if let Some(result) = self.task.try_join_next() {
            self.initialized = true;
            if let Ok((finished, _)) = &result {
                self.task_expired |= self.task_started.is_some_and(|started| {
                    finished.saturating_duration_since(started) >= READ_TIMEOUT
                });
            }
            self.task_started = None;
            match result {
                // A late successful read must not overwrite the already-settled
                // error. Its physical slot is released only on real completion.
                _ if self.task_expired => self.read_failed("timeout"),
                Ok((_, Ok((binding, selection)))) => {
                    self.binding = binding;
                    self.selection = selection;
                    self.verified = self.binding.is_some();
                    self.verified_at = Instant::now();
                }
                Ok((_, Err(_))) => self.read_failed("config_read"),
                Err(_) => self.read_failed("worker_join"),
            }
        }
        if !self.task_expired
            && self
                .task_started
                .is_some_and(|started| started.elapsed() >= READ_TIMEOUT)
        {
            self.task_expired = true;
            self.initialized = true;
            self.read_failed("timeout");
        }
        // Expire even while a physical read remains blocked; no further error
        // completion is needed to settle loading or invalidate old identity.
        if !self.verified && self.verified_at.elapsed() >= RETAIN_VERIFIED_FOR {
            self.binding = None;
            self.selection = output_speed::OutputSpeedSelection::default();
        }
        if self.task.is_empty() {
            let profile = self.profile.clone();
            let reader = self.reader.clone();
            self.task_started = Some(Instant::now());
            self.task_expired = false;
            self.task.spawn_blocking(move || {
                let result = reader(&profile);
                (Instant::now(), result)
            });
        }
        json!({"binding":self.binding,"model":self.selection.model,
            "serviceTier":self.selection.service_tier,"available":self.verified,
            "error":self.initialized && !self.verified,
            "pending":!self.initialized})
    }

    pub(super) fn selection(&self) -> output_speed::OutputSpeedSelection {
        self.selection.clone()
    }

    fn read_failed(&mut self, error: &str) {
        self.verified = false;
        if self.warned_at.elapsed() >= Duration::from_secs(30) {
            logger::log_warn(&format!("[Codex Usage] 服务绑定读取失败: {error}"));
            self.warned_at = Instant::now();
        }
    }
}

fn read_binding(profile: &Path) -> BindingResult {
    // Display-only relays have no local service database. Verify the profile
    // again after reading the selection so a key change invalidates the sample.
    let endpoint = remote_view::endpoint(profile)?;
    if let Some(endpoint) = endpoint.as_ref().filter(|e| e.display_only) {
        let selection = output_speed::read_profile_selection(profile)?;
        let after = output_speed::binding_snapshot(profile)?;
        return Ok((after.filter(|value| value == &endpoint.binding), selection));
    }
    let before = match endpoint {
        Some(endpoint) => Some(endpoint.binding),
        None => output_speed::local_binding_snapshot(profile)?,
    };
    let selection = output_speed::read_profile_selection(profile)?;
    let valid = match recent_account::open_gateway_logs(profile)? {
        Some((conn, scope)) => dialog_data::matches_local_service(profile, &conn, &scope)?,
        None => false,
    };
    let binding = (valid && output_speed::binding_snapshot(profile)? == before)
        .then_some(before)
        .flatten();
    Ok((binding, selection))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relay_statusline_uses_profile_key_and_thread_without_local_logs() {
        use crate::modules::codex_remote_service::cache_test_statusline;
        use axum::{extract::Query, http::HeaderMap, routing::get, Json, Router};
        const THREAD: &str = "55555555-1111-4444-8888-222222222222";
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/pool/v1", listener.local_addr().unwrap());
        let app = Router::new().route(
            "/pool/v1/cockpit/session",
            get(
                |headers: HeaderMap,
                 Query(query): Query<std::collections::HashMap<String, String>>| async move {
                    assert_eq!(headers["authorization"], "Bearer display-a");
                    assert_eq!(query["threadId"], THREAD);
                    assert_eq!(query["instanceId"], "instance-a");
                    assert_eq!(query["installationId"], "device-a");
                    Json(
                        json!({"ready":true,"metrics":{"tokensPerSecond":142.9,"samples":2,
                    "observedAt":1700000000000i64,"totalInputTokens":100,"totalCachedTokens":93}}),
                    )
                },
            ),
        );
        type Filters = std::collections::HashMap<String, String>;
        let app = app
            .route("/pool/v1/cockpit/stats", get(|headers: HeaderMap, Query(q):Query<Filters>| async move {
                assert_eq!(headers["authorization"], "Bearer display-a");
                assert!(!q.contains_key("threadId") && !q.contains_key("instanceId"));
                Json(json!({"ready":true,"summary":{"requestCount":3,"totalTokens":900,"estimatedCostUsd":0.12}}))
            }))
            .route("/pool/v1/cockpit/requests", get(|headers: HeaderMap, Query(q):Query<Filters>| async move {
                assert_eq!(headers["authorization"], "Bearer display-a");
                assert_eq!(q["threadId"],THREAD);
                assert_eq!(q["instanceId"],"instance-a");
                assert_eq!(q["pageSize"],"10");
                Json(json!({"ready":true,"items":[{"requestId":"r1","outcome":"success","model":"gpt-test"}]}))
            }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        tokio::task::spawn_blocking(move || {
            let dir = tempfile::tempdir().unwrap();
            let profile = dir.path();
            let select = |key: &str, version: u32| {
                cache_test_statusline(
                    &base,
                    key,
                    json!({"product":"cockpit-statusline",
                    "serviceId":"pool","serviceName":"Pool","protocolVersion":1,
                    "keyViewsVersion":version,"quotaDisplay":{"weeklyRemainingPercent":0}}),
                );
                std::fs::write(
                    profile.join("config.toml"),
                    format!(
                        r#"
model_provider = "relay"
[model_providers.relay]
base_url = "{base}"
experimental_bearer_token = "{key}"
[model_providers.relay.http_headers]
x-cockpit-instance-id = "instance-a"
x-codex-installation-id = "device-a"
"#
                    ),
                )
                .unwrap();
                read_binding(profile).unwrap().0.unwrap()
            };
            let first = select("display-a", 1);
            let speed = output_speed::read_output_speed(profile, THREAD)
                .unwrap()
                .unwrap();
            assert_eq!(speed.binding.as_ref(), Some(&first));
            assert_eq!(speed.total_cached_tokens, Some(93));
            assert_eq!(speed.tokens_per_second, 142.9);
            let dialog = |view: &str| {
                dialog_data::fixture_dialog(
                    profile,
                    json!({
                        "view":view,"requestToken":"request","scope":"chat","threadId":THREAD,
                        "binding":first,"period":"today","cursor":null
                    }),
                )
            };
            let summary = dialog("overview");
            assert_eq!(summary["summary"]["requests"], 3);
            assert_eq!(summary["summary"]["estimatedCostUsd"], 0.12);
            assert_eq!(dialog("logs")["requests"]["rows"][0]["requestId"], "r1");
            assert_ne!(first, select("display-b", 0));
            assert_eq!(dialog("logs")["unavailableReason"], "binding_changed");
            assert!(output_speed::read_output_speed(profile, THREAD)
                .unwrap()
                .is_none());
        })
        .await
        .unwrap();
        server.abort();
    }
}
