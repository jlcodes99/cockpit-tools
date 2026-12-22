//! Real HTTP admission/retry and final reporting, with payload logging disabled.
use super::*;

struct FaultHost {
    inner: CooldownHost,
    chat: bool,
    reports: Mutex<Vec<RequestReport>>,
}
impl Host for FaultHost {
    fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.inner.authorize(key)
    }
    fn route<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            let mut route = self.inner.route(caller, request).await?;
            if self.chat {
                route.chatgpt = false;
                route.wire_api = WireApi::Chat;
            }
            Ok(route)
        })
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.inner.models(caller)
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async {
            Ok(ExecutionPolicy {
                credential_retries: 2,
                status_retries: 2,
                status_retry_base_delay: Duration::from_millis(1),
                total_timeout: Duration::from_secs(3),
                ..Default::default()
            })
        })
    }
    fn route_failed<'a>(
        &'a self,
        account: &'a str,
        status: u16,
        wait: Option<Duration>,
    ) -> BoxFuture<'a, ()> {
        self.inner.route_failed(account, status, wait)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.reports.lock().unwrap().push(report);
        })
    }
    fn retry_cooldown_wait<'a>(
        &'a self,
        caller: &'a Caller,
        request: RouteRequest,
        maximum: Duration,
    ) -> BoxFuture<'a, Result<Option<Duration>, ServiceError>> {
        self.inner.retry_cooldown_wait(caller, request, maximum)
    }
}

#[tokio::test]
async fn request_fault_http_and_native_chat_keep_body_without_refresh_rotation_or_cooling() {
    for chat in [false, true] {
        for (status,raw) in [
            (403,r#"{"error":{"code":"cyber_policy","type":"invalid_request_error","message":"Rejected prompt"}}"#),
            (400,r#"{"error":{"code":"invalid_prompt","type":"invalid_request_error","message":"Invalid prompt: your prompt was flagged as potentially violating our usage policy."}}"#),
            (401,r#"{"error":{"code":"invalid_request_error","message":"Malformed request"}}"#),
            (503,r#"{"error":{"type":"invalid_request_error","message":"Cannot represent request"}}"#),
            (404,"Item with id fixture-item not found. Items are not persisted when `store` is set to false."),
        ] {
            let operation=if chat{"chat/completions"}else{"responses"};
            let app=Router::new().route(&format!("/a/{operation}"),post(move||async move{(StatusCode::from_u16(status).unwrap(),raw)}))
                .route(&format!("/b/{operation}"),post(||async{Json(json!({"id":"unexpected","status":"completed","output":[],"choices":[{"message":{"role":"assistant","content":"unexpected"}}]}))}));
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
            let upstream=tokio::spawn(async move{axum::serve(listener,app).await.unwrap();});
            let host=Arc::new(FaultHost{inner:CooldownHost{bases:[format!("http://{addr}/a"),format!("http://{addr}/b")],failures:Mutex::new(vec![]),selections:Mutex::new(vec![]),round_wait:Some(Duration::ZERO),credential_retries:2,oauth:true,fail_refresh:true},chat,reports:Mutex::new(vec![])});
            let root=tempfile::tempdir().unwrap();
            let mut service=start("127.0.0.1:0".parse().unwrap(),host.clone(),root.path().join("identity.sqlite"),Options::default()).await.unwrap();
            let request=if chat{json!({"model":"model","messages":[{"role":"user","content":"raw prompt"}]})}else{json!({"model":"model","input":[]})};
            let response=reqwest::Client::builder().no_proxy().build().unwrap().post(format!("http://{}/v1/{operation}",service.addr)).bearer_auth("fixture").json(&request).send().await.unwrap();
            assert_eq!(response.status().as_u16(),status,"chat={chat}");
            assert_eq!(response.text().await.unwrap(),raw);
            service.shutdown(Duration::from_secs(2)).await.unwrap();
            assert_eq!(host.inner.selections.lock().unwrap().len(),1,"request fault must not refresh or rotate");
            assert!(host.inner.failures.lock().unwrap().is_empty());
            let reports=host.reports.lock().unwrap();assert_eq!(reports.len(),1);
            assert_eq!(reports[0].status,status);
            assert!(reports[0].diagnostics.as_ref().unwrap().upstream_request_scoped);
            assert!(!reports[0].credential_scope);
            let serialized=serde_json::to_value(reports[0].diagnostics.as_ref().unwrap()).unwrap();
            assert!(serialized.get("upstreamRequestScoped").is_none());
            drop(reports);upstream.abort();
        }
    }
}

#[tokio::test]
async fn generic_responses_bad_request_records_only_history_shape_and_provider_trace() {
    let received = Arc::new(Mutex::new(None::<Value>));
    let observed = received.clone();
    let app = Router::new().route("/a/responses", post(move |Json(body): Json<Value>| {
        let observed = observed.clone();
        async move {
            *observed.lock().unwrap() = Some(body);
            (
                StatusCode::BAD_REQUEST,
                [("x-request-id", "req_history-fixture")],
                Json(json!({"detail":"Bad Request"})),
            )
        }
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let host = Arc::new(FaultHost {
        inner: CooldownHost {
            bases: [format!("http://{addr}/a"), format!("http://{addr}/b")],
            failures: Mutex::new(vec![]),
            selections: Mutex::new(vec![]),
            round_wait: Some(Duration::ZERO),
            credential_retries: 2,
            oauth: true,
            fail_refresh: true,
        },
        chat: false,
        reports: Mutex::new(vec![]),
    });
    let root = tempfile::tempdir().unwrap();
    let mut service = start(
        "127.0.0.1:0".parse().unwrap(), host.clone(), root.path().join("identity.sqlite"),
        Options::default(),
    ).await.unwrap();
    let mut history = vec![json!({"role":"user","content":"private-long-history".repeat(4000)})];
    history.extend([
        json!({"type":"function_call","name":"fixture","call_id":"private-call-id","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"private-call-id","output":"private-tool-output"}),
        json!({"role":"user","content":"continue"}),
    ]);
    let response = reqwest::Client::builder().no_proxy().build().unwrap()
        .post(format!("http://{}/v1/responses", service.addr))
        .bearer_auth("fixture").json(&json!({"model":"model","input":history}))
        .send().await.unwrap();
    assert_eq!(response.status(), 400);
    assert_eq!(response.json::<Value>().await.unwrap(), json!({"detail":"Bad Request"}));
    service.shutdown(Duration::from_secs(2)).await.unwrap();
    assert_eq!(host.inner.selections.lock().unwrap().len(), 1);
    let reports = host.reports.lock().unwrap();
    let diagnostic = reports[0].diagnostics.as_ref().unwrap();
    assert!(diagnostic.payloads.is_empty());
    assert_eq!(diagnostic.attempts.len(), 1);
    let attempt = &diagnostic.attempts[0];
    assert_eq!(attempt.upstream_request_id.as_deref(), Some("req_history-fixture"));
    let rejection = attempt.responses_history_rejection.as_ref().unwrap();
    assert_eq!(rejection.client.input_items, 4);
    assert_eq!(rejection.client.messages, 2);
    assert_eq!(rejection.client.tool_calls, 1);
    assert_eq!(rejection.client.tool_outputs, 1);
    assert_eq!(rejection.upstream.input_items, received.lock().unwrap().as_ref().unwrap()["input"].as_array().unwrap().len());
    assert!(!rejection.compaction_request);
    let json = serde_json::to_string(diagnostic).unwrap();
    assert!(!json.contains("private-"));
    upstream.abort();
}

#[tokio::test]
async fn persistent_effort_only_retries_an_explicit_astra_rejection_before_output() {
    let rejection = json!({"error":{
        "type":"invalid_request_error", "code":"unsupported_value", "param":"reasoning.effort",
        "message":"Unsupported value: 'disabled' is not supported with the 'gpt-6.3-astra' model. Supported values are: 'none', 'low', 'medium', 'high', 'xhigh', and 'max'."
    }});
    let mut unrelated = rejection.clone();
    unrelated["error"]["param"] = json!("text.verbosity");
    let mut started = rejection.clone();
    started["output"] = json!([{"type":"message","content":[]}]);
    let astra = "gpt-6.3-astra";
    for (model, effort, error, marker, retry, accept) in [
        (astra, "disabled", rejection.clone(), "developer", true, true),
        (astra, "disabled", rejection.clone(), "deadline", true, true),
        (astra, "disabled", rejection.clone(), "developer", true, false),
        (astra, "disabled", rejection.clone(), "absent", false, false),
        (astra, "disabled", rejection.clone(), "user", false, false),
        (astra, "max", rejection.clone(), "developer", false, false),
        ("other", "disabled", rejection, "developer", false, false),
        (astra, "disabled", unrelated, "developer", false, false),
        (astra, "disabled", started, "developer", false, false),
    ] {
        let received = Arc::new(Mutex::new(Vec::new()));
        let observed = received.clone();
        let app = Router::new().route(
            "/a/responses",
            post(move |Json(body): Json<Value>| {
                let observed = observed.clone();
                let error = error.clone();
                async move {
                    let mut requests = observed.lock().unwrap();
                    requests.push(body);
                    if accept && requests.len() == 2 {
                        (
                            StatusCode::OK,
                            Json(json!({"id":"resp_test","status":"completed","output":[]})),
                        )
                    } else {
                        (StatusCode::BAD_REQUEST, Json(error))
                    }
                }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let host = Arc::new(FaultHost {
            chat: false,
            reports: Mutex::new(vec![]),
            inner: CooldownHost {
                bases: [format!("http://{addr}/a"), format!("http://{addr}/b")],
                failures: Mutex::new(vec![]),
                selections: Mutex::new(vec![]),
                round_wait: None,
                credential_retries: 2,
                oauth: true,
                fail_refresh: true,
            },
        });
        let root = tempfile::tempdir().unwrap();
        let mut service = start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            root.path().join("identity.sqlite"),
            Options::default(),
        )
        .await
        .unwrap();
        let mut request = json!({
            "model":model, "reasoning":{"effort":effort,"context":"all_turns"},
            "input":[
                {"role":"developer","content":"<persistent_mode>deadline: fixture</persistent_mode>"},
                {"type":"additional_tools","role":"developer","tools":[{"type":"namespace","name":"clock","tools":[]}]},
                {"role":"user","content":"continue"}
            ]
        });
        match marker {
            "deadline" | "absent" => {
                request["input"].as_array_mut().unwrap().remove(0);
                if marker == "deadline" {
                    request["reasoning"]["experimental"] = json!({"persistent":{"deadline":"24h"}});
                }
            }
            "user" => request["input"][0]["role"] = json!("user"),
            _ => {}
        }
        let response = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .post(format!("http://{}/v1/responses", service.addr))
            .bearer_auth("fixture")
            .json(&request)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), if accept { 200 } else { 400 });
        response.bytes().await.unwrap();
        service.shutdown(Duration::from_secs(2)).await.unwrap();
        upstream.abort();
        assert_eq!(host.inner.selections.lock().unwrap().len(), 1);
        assert!(host.inner.failures.lock().unwrap().is_empty());
        let requests = received.lock().unwrap();
        assert_eq!(requests.len(), if retry { 2 } else { 1 });
        let reports = host.reports.lock().unwrap();
        let diagnostics = reports.last().unwrap().diagnostics.as_ref().unwrap();
        assert_eq!(
            diagnostics.attempts.iter().filter(|a| a.error_category.as_deref()
                == Some("persistent_effort_omitted_on_retry")).count(),
            usize::from(retry)
        );
        assert_eq!(requests[0]["reasoning"], request["reasoning"]);
        if retry {
            let mut expected = requests[0].clone();
            expected["reasoning"]
                .as_object_mut()
                .unwrap()
                .remove("effort");
            assert_eq!(requests[1], expected);
        }
    }
}

// A real local HTTP gateway, two isolated fixtures, no external credentials.
// Keep the rejection bytes identical to the provider's observed 400.
struct AudioHost {
    host: FaultHost,
    scenario: &'static str,
}
impl Host for AudioHost {
    fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.host.authorize(key)
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.host.models(caller)
    }
    fn execution_policy(&self) -> BoxFuture<'_, Result<ExecutionPolicy, ServiceError>> {
        Box::pin(async move {
            Ok(ExecutionPolicy {
                total_timeout: Duration::from_secs(if self.scenario == "large_tool_audio" { 60 } else { 8 }),
                credential_retries: if self.scenario == "limit_one" { 1 } else { 0 },
                ..Default::default()
            })
        })
    }
    fn route<'a>(&'a self, caller: &'a Caller, req: RouteRequest) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async move {
            let backup = req.capability_fallback_from.is_some();
            if backup {
                assert_eq!(req.capability_fallback_from.as_deref(), Some("a"));
                assert!(req.excluded_account_ids.iter().any(|id| id == "a"));
                assert!(req.required_capabilities.iter().any(|id| id == "audio_input"));
                assert!(req.preferred_account_id.is_none());
                assert!(!req.force_refresh);
                if self.scenario == "no_backup" || req.excluded_account_ids.iter().any(|id| id == "b") {
                    return Err(ServiceError::new(503, "capability_fallback_no_compatible_account", "No compatible account"));
                }
            }
            let mut route = self.host.route(caller, req).await?;
            if backup && self.scenario == "other_model" { route.model = "other".into(); }
            if backup && self.scenario == "other_provider" { route.chatgpt = false; }
            Ok(route)
        })
    }
    fn capability_fallback_decision<'a>(&'a self, _: &'a Caller, _: &'a Route, _: &'a RouteRequest)
        -> BoxFuture<'a, Result<CapabilityFallbackDecision, ServiceError>> {
        Box::pin(async move { Ok(CapabilityFallbackDecision {
            enabled: !matches!(self.scenario, "disabled" | "tool_audio_disabled"), unsupported: vec![],
        }) })
    }
    fn route_failed<'a>(&'a self, account: &'a str, status: u16, wait: Option<Duration>) -> BoxFuture<'a, ()> {
        self.host.route_failed(account, status, wait)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        self.host.record(report)
    }
}

async fn audio_case(scenario: &'static str, expected: &[(&str, &str)], expected_status: u16) {
    let received = Arc::new(Mutex::new(Vec::<(String,Value)>::new()));
    let observed = received.clone();
    let app = Router::new().route("/{account}/responses", post(move |axum::extract::Path(account): axum::extract::Path<String>, Json(body): Json<Value>| {
        let observed = observed.clone();
        async move {
            let effort = body["reasoning"]["effort"].clone();
            let has_probe = body["input"].as_array().is_some_and(|items| items.iter().any(|item|
                item["type"] == "additional_tools" && item["tools"][0]["name"] == "read_probe"
            ));
            let got_result = body["input"].as_array().is_some_and(|items| items.iter().any(|item|
                item["type"] == "function_call_output" && item["call_id"] == "call_probe"
                    && item["output"] == "probe_ok"
            ));
            observed.lock().unwrap().push((account.clone(), body));
            if scenario == "retained_tools" {
                let output = if !has_probe {
                    json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"no tools"}]}])
                } else if got_result {
                    json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"verified"}]}])
                } else {
                    json!([{"type":"function_call","call_id":"call_probe","name":"read_probe","arguments":"{}"}])
                };
                return (StatusCode::OK, Json(json!({"id":if got_result {"resp_done"} else {"resp_probe"},
                    "status":"completed","output":output})));
            }
            if effort == "ultra" && scenario != "ultra_supported" {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":{
                    "code":"invalid_value","type":"invalid_request_error","param":"reasoning.effort",
                    "message":"Invalid value: 'ultra'. Supported values are: 'none', 'minimal', 'low', 'medium', 'high', 'xhigh', and 'max'."
                }})));
            }
            if (account == "b" && scenario != "both_reject") || matches!(scenario, "ultra_supported" | "ultra_only") {
                return (StatusCode::OK, Json(json!({"id":"resp_ok","status":"completed","output":[]})));
            }
            let mut error = json!({"error":{
                "type":"invalid_request_error","code":"invalid_value","param":"input",
                "message":"Audio input is not supported by this model."
            }});
            match scenario {
                "execution" | "tool_output_rejected" => error["error"]["executed"] = json!(true),
                "output" => error["output"] = json!([{"type":"message","content":[]}]),
                "usage" => error["usage"] = json!({"output_tokens":1}),
                "wrong_param" => error["error"]["param"] = json!("input[0]"),
                "wrong_type" => error["error"]["type"] = json!("permission_error"),
                "wrong_code" => error["error"]["code"] = json!("invalid_audio"),
                "wrong_message" => error["error"]["message"] = json!("Malformed audio input."),
                _ => {}
            }
            (StatusCode::BAD_REQUEST, Json(error))
        }
    })).layer(axum::extract::DefaultBodyLimit::max(24 * 1024 * 1024));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let host = Arc::new(AudioHost {
        scenario,
        host: FaultHost {
            chat: false, reports: Mutex::new(vec![]),
            inner: CooldownHost {
                bases: [format!("http://{addr}/a"), format!("http://{addr}/b")],
                failures: Mutex::new(vec![]), selections: Mutex::new(vec![]),
                round_wait: None, credential_retries: 2, oauth: true, fail_refresh: true,
            },
        },
    });
    let root = tempfile::tempdir().unwrap();
    let mut service = start("127.0.0.1:0".parse().unwrap(), host.clone(), root.path().join("identity.sqlite"), Options::default()).await.unwrap();
    let mut req = json!({
        "model":"gpt-6.3-astra","stream":false,"store":false,
        "reasoning":{"effort":expected[0].1,"context":"all_turns"},
        "input":[{"role":"user","content":[
            {"type":"input_audio","audio_url":"data:audio/wav;base64,UklGRg=="},
            {"type":"input_image","image_url":"data:image/png;base64,aW1n"},
            {"type":"input_text","text":"check this"}
        ]}]
    });
    match scenario {
        "no_audio" => { req["input"][0]["content"].as_array_mut().unwrap().remove(0); }
        "retained_tools" => {
            req["input"] = json!([
                {"type":"message","role":"developer","content":"keep export constraints"},
                {"type":"additional_tools","role":"developer","tools":[
                    {"type":"function","name":"read_probe","parameters":{"type":"object","properties":{}}}
                ]},
                {"type":"message","role":"user","content":"check first ten seconds"},
                {"type":"compaction","encrypted_content":"opaque-history"},
                {"type":"message","role":"user","content":"continue"}
            ]);
        }
        "function_audio" | "custom_audio" | "orphan_audio" | "opaque_audio" | "large_tool_audio"
        | "tool_output_rejected" | "tool_audio_disabled" | "wrong_receipt" => {
            let media = req["input"][0]["content"].take();
            let custom = scenario == "custom_audio";
            let call = if custom {
                json!({"type":"custom_tool_call","name":"listen","input":"sample","call_id":"call_t"})
            } else {
                json!({"type":"function_call","name":"listen","arguments":"{}","call_id":"call_t"})
            };
            let output = if custom { "custom_tool_call_output" } else { "function_call_output" };
            req["input"] = json!([
                {"type":"message","role":"user","content":"listen to a sample"},
                call, {"type":output,"call_id":"call_t","output":media},
                {"type":"message","role":"user","content":"continue"}
            ]);
            match scenario {
                "large_tool_audio" => {
                    // Synthetic inline bytes at the observed payload scale. No real media or accounts.
                    req["input"][2]["output"][0]["audio_url"] =
                        json!(format!("data:audio/wav;base64,{}", "QUJD".repeat(4_584_000)));
                }
                "orphan_audio" => { req["input"].as_array_mut().unwrap().remove(1); }
                "wrong_receipt" => req["input"][2]["call_id"] = json!("different_id"),
                "opaque_audio" => req["input"].as_array_mut().unwrap().insert(0,
                    json!({"type":"compaction","encrypted_content":"opaque-state"})),
                _ => {}
            }
        }
        "other_source" => req["model"] = json!("another-model"),
        "not_inline" => req["input"][0]["content"][0]["audio_url"] = json!("file-opaque"),
        "conversation" => req["conversation"] = json!("conv_owner"),
        _ => {}
    }
    let response = reqwest::Client::builder().no_proxy().build().unwrap()
        .post(format!("http://{}/v1/responses", service.addr))
        .bearer_auth("fixture").header("Session-Id", "audio-case").header("Thread-Id", "audio-case")
        .json(&req).send().await.unwrap();
    let status = response.status().as_u16();
    let text = response.text().await.unwrap();
    let mut continuation = None;
    if scenario == "retained_tools" {
        let first: Value = serde_json::from_str(&text).unwrap();
        let call = &first["output"][0];
        assert_eq!(call["type"], "function_call");
        assert_eq!(call["name"], "read_probe");
        let mut next = req.clone();
        next["input"].as_array_mut().unwrap().extend([
            call.clone(),
            json!({"type":"function_call_output","call_id":call["call_id"],"output":"probe_ok"}),
        ]);
        let second = reqwest::Client::builder().no_proxy().build().unwrap()
            .post(format!("http://{}/v1/responses", service.addr))
            .bearer_auth("fixture").header("Session-Id", "audio-case").header("Thread-Id", "audio-case")
            .json(&next).send().await.unwrap();
        assert_eq!(second.status(), 200);
        let result: Value = second.json().await.unwrap();
        assert_eq!(result["output"][0]["content"][0]["text"], "verified");
        continuation = Some(next);
    }
    service.shutdown(Duration::from_secs(2)).await.unwrap();
    upstream.abort();
    let requests = received.lock().unwrap();
    if let Some(next) = continuation {
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].1["input"], req["input"]);
        assert_eq!(requests[1].1["input"], next["input"]);
        assert_eq!(host.host.reports.lock().unwrap().len(), 2);
        return;
    }
    let sent: Vec<_> = requests.iter().map(|(account, body)| (account.as_str(), body["reasoning"]["effort"].as_str().unwrap_or(""))).collect();
    assert_eq!(sent, expected, "{scenario} status={status} {text}");
    assert_eq!(status, expected_status, "{scenario} {text}");
    assert!(host.host.inner.failures.lock().unwrap().is_empty(), "{scenario} cooled an account");
    for (_, body) in requests.iter() {
        assert!(body["input"] == req["input"], "{scenario} changed media or tool history");
        assert_eq!(body["model"], req["model"]);
        assert_eq!(body["reasoning"]["context"], "all_turns");
    }
    let reports = host.host.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    let diag = reports[0].diagnostics.as_ref().unwrap();
    assert_eq!(diag.attempts.len(), expected.len(), "{scenario}");
    assert_eq!(diag.attempts.iter().filter(|a| a.error_category.as_deref() == Some("reasoning_effort_ultra_fallback_to_max")).count(),
        expected.windows(2).filter(|calls| calls[0].1 == "ultra" && calls[1].1 == "max").count());
    if expected.iter().any(|(account,_)| *account == "b") {
        assert!(diag.attempts.iter().any(|a| a.error_category.as_deref() == Some("upstream_audio_unsupported")), "{scenario}");
        let trace = diag.attempts.iter().find_map(|a| a.capability_fallback.as_ref()).unwrap();
        assert_eq!(trace.reason, "upstream_unsupported");
        assert!(trace.capabilities.iter().any(|id| id == "audio_input"));
        assert_eq!(trace.from_account_id, "a");
        assert_eq!(trace.to_account_id, "b");
    }
}

#[tokio::test]
async fn astra_replay_preserves_inline_tools_after_compaction() {
    audio_case("retained_tools", &[("a","max")], 200).await;
}

#[tokio::test]
async fn astra_audio_from_paired_function_output_uses_compatible_account() {
    audio_case("function_audio", &[("a","max"),("b","max")], 200).await;
}

#[tokio::test]
async fn astra_audio_from_paired_custom_output_uses_compatible_account() {
    audio_case("custom_audio", &[("a","max"),("b","max")], 200).await;
}

#[tokio::test]
async fn astra_audio_large_paired_result_survives_compatible_replay() {
    audio_case("large_tool_audio", &[("a","max"),("b","max")], 200).await;
}

#[tokio::test]
async fn astra_audio_cannot_replay_incomplete_or_owner_bound_tool_history() {
    for scenario in ["opaque_audio", "wrong_receipt", "orphan_audio", "tool_output_rejected", "tool_audio_disabled"] {
        audio_case(scenario, &[("a","max")], 400).await;
    }
}

#[tokio::test]
async fn astra_audio_replaces_only_an_explicit_unsupported_account_and_preserves_media() {
    audio_case("audio", &[("a","max"),("b","max")], 200).await;
    audio_case("both_reject", &[("a","max"),("b","max")], 400).await;
}

#[tokio::test]
async fn astra_ultra_repair_is_local_to_the_exact_route_and_compose_with_audio() {
    audio_case("ultra_supported", &[("a","ultra")], 200).await;
    audio_case("ultra_only", &[("a","ultra"),("a","max")], 200).await;
    audio_case("ultra_audio", &[("a","ultra"),("a","max"),("b","ultra"),("b","max")], 200).await;
}

#[tokio::test]
async fn astra_audio_preserves_rejections_without_safe_alternatives() {
    for scenario in ["no_backup","other_provider","other_model","limit_one","disabled",
                     "no_audio","other_source","not_inline","conversation","execution",
                     "output","usage","wrong_param","wrong_type","wrong_code","wrong_message"] {
        audio_case(scenario, &[("a","max")], 400).await;
    }
}
