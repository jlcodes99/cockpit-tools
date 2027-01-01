use super::*;

#[path = "workbuddy_catalog_retry_tests.rs"]
mod catalog_retry;
#[path = "acp_tool_recovery_tests.rs"]
mod tool_recovery;
#[path = "acp_thread_history_tests.rs"]
mod thread_history;
#[path = "acp_admission_tests.rs"]
mod admission_tests;
#[path = "acp_protocol_tests.rs"]
mod protocol_tests;
#[path = "acp_pool_recovery_tests.rs"]
mod pool_recovery;
#[path = "acp_live_tests.rs"]
mod live_tests;

fn config() -> LaunchConfig {
    let source = crate::models::Account::new(
        "fixture-account".into(),
        "fixture@example.invalid".into(),
        crate::models::TokenData::new(
            "fixture-access".into(),
            "fixture-refresh".into(),
            3600,
            None,
            None,
            None,
        ),
    );
    LaunchConfig {
        standalone_cli: None,
        turn_idle_timeout: std::time::Duration::from_secs(300),
        inline_summary: false,
        local: None,
        shared_pool: false,
        image_context: None,
        account_id: "antigravity-oauth:fixture-account".into(),
        source_generation: "fixture-generation".into(),
        model: "fixture-model".into(),
        effort: String::new(),
        access_token: String::new(),
        domestic: false,
        antigravity_source: Some(source),
        turn_id: None,
    }
}

fn platform_config(platform: &str) -> LaunchConfig {
    let mut config = config();
    if platform == "workbuddy" {
        config.account_id = "workbuddy-oauth:fixture-account".into();
        config.access_token = "fixture-token".into();
        config.antigravity_source = None;
    }
    config
}

fn registry(path: &Path) -> Arc<Registry> {
    let mut registry = Registry::new(path.to_path_buf(), path.join("workbuddy"));
    registry.antigravity_fixture = true;
    Arc::new(registry)
}

#[tokio::test]
async fn acp_codex_continues_both_platforms_after_restart_and_cancel() {
    for platform in ["workbuddy", "antigravity"] {
        let workspace = tempfile::tempdir().unwrap();
        let (_stop, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let owner = Owner { caller_id: "codex-key".into(), thread_id: "codex-thread".into() };
        let config = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let tools = json!([{"type":"function","name":"exec_command","description":"Run a fixture command",
            "parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"],"additionalProperties":false}}]);
        let first = registry(workspace.path());
        let user = json!({"role":"user","content":"use a tool"});
        let started = first.respond(owner.clone(), config.clone(), &json!({
            "model":model, "input":[user], "tools":tools,
        }), stop.clone(), false, None).await.unwrap();
        first.delivery_guard(&owner.caller_id, started["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let call = started["output"].as_array().unwrap().iter()
            .find(|item| item["type"] == "function_call").unwrap();
        let result = json!({"type":"function_call_output","call_id":call["call_id"],
            "output":"fixture command exited with exit code 1"});
        let completed = first.respond(owner.clone(), config.clone(), &json!({
            "model":model, "previous_response_id":started["id"], "input":[result],
        }), stop.clone(), false, None).await.unwrap();
        first.delivery_guard(&owner.caller_id, completed["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        first.shutdown().await;

        let reloaded = registry(workspace.path());
        let followup = json!({"role":"user","content":"follow up after restart"});
        let followed = reloaded.respond(owner.clone(), config.clone(), &json!({
            "model":model, "previous_response_id":completed["id"], "input":[followup], "tools":tools,
        }), stop.clone(), false, None).await.unwrap();
        assert_eq!(followed["output"][0]["content"][0]["text"], "early turn 2 after 0 compactions");
        reloaded.delivery_guard(&owner.caller_id, followed["id"].as_str().unwrap()).unwrap().commit().await.unwrap();

        let cancelled_user = json!({"role":"user","content":"wait for cancellation"});
        let cancelled = json!({
            "model":model, "previous_response_id":followed["id"], "input":[cancelled_user], "tools":tools,
        });
        let task = tokio::spawn({
            let registry = reloaded.clone();
            let owner = owner.clone();
            let config = config.clone();
            let stop = stop.clone();
            let request = cancelled.clone();
            async move { registry.respond(owner, config, &request, stop, false, None).await }
        });
        let files = reloaded.session_files(&owner, platform == "antigravity");
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if files.read().await.unwrap().is_some_and(|state| state.incomplete) { break; }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        let repeated = reloaded.respond(owner.clone(), config.clone(), &cancelled, stop.clone(), false, None)
            .await.unwrap_err();
        assert_eq!(repeated.code, format!("{platform}_acp_turn_interrupted"));
        let tool_only = json!({"model":model,"input":[result]});
        let error = reloaded.respond(owner.clone(), config.clone(), &tool_only, stop.clone(), false, None)
            .await.unwrap_err();
        assert_eq!(error.code, format!("{platform}_acp_turn_interrupted"));
        let mut history = vec![user];
        history.extend(started["output"].as_array().unwrap().clone());
        history.push(result);
        history.extend(completed["output"].as_array().unwrap().clone());
        history.push(followup);
        history.extend(followed["output"].as_array().unwrap().clone());
        history.push(cancelled_user);
        history.push(json!({"role":"user","content":"continue after cancellation"}));
        let recovered = reloaded.respond(owner.clone(), config.clone(), &json!({
            "model":model,"input":history,"tools":tools,
        }), stop.clone(), false, None).await.unwrap();
        assert_eq!(recovered["output"].as_array().unwrap().len(), 1);
        assert_eq!(recovered["output"][0]["content"][0]["text"],
            "early recovered tool context turn 1 after 0 compactions");
        reloaded.delivery_guard(&owner.caller_id, recovered["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        history.extend(recovered["output"].as_array().unwrap().clone());
        history.push(json!({"role":"user","content":"another message in the recovered thread"}));
        let continued = reloaded.respond(owner.clone(), config.clone(), &json!({
            "model":model,"input":history,"tools":tools,
        }), stop.clone(), false, None).await.unwrap();
        assert_eq!(continued["output"][0]["content"][0]["text"], "early turn 2 after 0 compactions");
        reloaded.shutdown().await;
    }
}

#[tokio::test]
async fn antigravity_acp_restarts_an_existing_thread_and_compacts_without_replaying_its_tool() {
    let workspace = tempfile::tempdir().unwrap();
    let (_stop, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let owner = Owner {
        caller_id: "codex-key".into(),
        thread_id: "codex-thread".into(),
    };
    let tools = json!([{"type":"function","name":"exec_command","description":"Run a fixture command",
        "parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"],"additionalProperties":false}}]);
    let body = json!({"model":"antigravity/fixture-model","input":"use a tool", "tools":tools});
    let first = registry(workspace.path());
    let tool = first
        .respond(owner.clone(), config(), &body, stop.clone(), false, None)
        .await
        .unwrap();
    let id = tool["id"].as_str().unwrap();
    first.delivery_guard(&owner.caller_id, id).unwrap().commit().await.unwrap();
    let call = tool["output"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "function_call")
        .unwrap();
    assert_eq!(call["name"], "exec_command");
    let submitted = json!({"model":body["model"], "previous_response_id":id, "input":[
        {"type":"function_call_output","call_id":call["call_id"],"output":"fixture command exited with exit code 1"}
    ]});
    let finished = first
        .respond(
            owner.clone(),
            config(),
            &submitted,
            stop.clone(),
            false,
            None,
        )
        .await
        .unwrap();
    first
        .delivery_guard(&owner.caller_id, finished["id"].as_str().unwrap())
        .unwrap()
        .commit().await.unwrap();
    assert_eq!(
        finished["output"][0]["content"][0]["text"],
        "turn 1 after 0 compactions"
    );
    first.shutdown().await;

    let after_restart = registry(workspace.path());
    let compact_request =
        json!({"model":body["model"], "input":[], "previous_response_id":finished["id"]});
    let restored = after_restart
        .antigravity_continuation(&owner, &compact_request)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored.account_id, config().account_id);
    let compacted = after_restart
        .respond(
            owner.clone(),
            config(),
            &compact_request,
            stop.clone(),
            true,
            None,
        )
        .await
        .unwrap();
    assert_eq!(compacted["object"], "response.compaction");
    after_restart.shutdown().await;

    let after_compaction = registry(workspace.path());
    let follow_up = json!({"model":body["model"],"tools":tools,"input":[
        {"role":"user","content":"earlier user text preserved by Codex"},
        compacted["output"][0],
        {"role":"user","content":"continue after restart"}
    ]});
    let completed = after_compaction
        .respond(owner.clone(), config(), &follow_up, stop, false, None)
        .await
        .unwrap();
    assert_eq!(
        completed["output"][0]["content"][0]["text"],
        "early turn 2 after 1 compactions"
    );
    let files = SessionFiles::new(workspace.path(), &owner.caller_id, &owner.thread_id);
    let count: Value = serde_json::from_slice(
        &std::fs::read(
            files
                .profile_root("fixture-account")
                .join("profile/fixture-session.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(count["toolCalls"], 1);
    after_compaction.shutdown().await;
}

#[tokio::test]
async fn antigravity_acp_only_clears_a_confirmed_rate_limit_before_output() {
    let workspace = tempfile::tempdir().unwrap();
    let (_stop, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let service = registry(workspace.path());
    for (stage, expected) in [
        ("before", "antigravity_acp_initial_rate_limit"),
        ("after", "antigravity_resource_exhausted"),
    ] {
        let owner = Owner {
            caller_id: "codex-key".into(),
            thread_id: stage.into(),
        };
        let request =
            json!({"model":"antigravity/fixture-model","input":format!("fail {stage} output")});
        let error = service
            .respond(owner.clone(), config(), &request, stop.clone(), false, None)
            .await
            .unwrap_err();
        assert_eq!(error.code, expected);
        let files = SessionFiles::new(workspace.path(), &owner.caller_id, &owner.thread_id);
        let checkpoint = files.read().await.unwrap();
        if stage == "before" {
            assert!(checkpoint.is_none());
        } else {
            assert!(checkpoint.unwrap().incomplete);
        }
    }
    service.shutdown().await;
}

struct TransportHost(Option<String>);

impl super::super::contract::Host for TransportHost {
    fn permits_acp_profile(&self, home: &Path) -> bool {
        std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR")
            .is_some_and(|root| home.starts_with(PathBuf::from(root)))
    }

    fn antigravity_fixture(&self) -> bool {
        true
    }

    fn authorize<'a>(
        &'a self,
        bearer: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Result<super::super::contract::Caller, ServiceError>>
    {
        Box::pin(async move {
            if bearer != "fixture-key" {
                return Err(error(401, "invalid_key", "Invalid fixture key"));
            }
            Ok(super::super::contract::Caller {
                id: "fixture-key".into(),
                label: "Fixture".into(),
            })
        })
    }

    fn route<'a>(
        &'a self,
        caller: &'a super::super::contract::Caller,
        request: super::super::contract::RouteRequest,
    ) -> futures_util::future::BoxFuture<'a, Result<super::super::contract::Route, ServiceError>>
    {
        Box::pin(async move {
            if let Some(base) = self.0.as_ref().filter(|_| request.model == "gpt-6.3-astra") {
                let mut route = self.workbuddy_delegate_route(caller, "workbuddy/fixture-model", None, false, None, &[])
                    .await?.unwrap().route;
                route.account_id = "gpt-fixture".into();
                route.owner_id = "gpt-owner".into();
                route.model = request.model;
                route.base_url = base.clone();
                route.client = reqwest::Client::builder().no_proxy().build().unwrap();
                return Ok(route);
            }
            Err(error(
                400,
                "unexpected_route",
                "Fixture request escaped the ACP delegate",
            ))
        })
    }

    fn models<'a>(
        &'a self,
        _: &'a super::super::contract::Caller,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async { Ok(json!({"data":[{"id":"antigravity/fixture-model"},{"id":"workbuddy/fixture-model"}]})) })
    }

    fn image_route<'a>(
        &'a self, caller: &'a super::super::contract::Caller,
        _: super::super::contract::ImageRouteRequest,
    ) -> futures_util::future::BoxFuture<'a,Result<super::super::contract::ImageRoute,ServiceError>> {
        Box::pin(async move {
            let base = self.0.as_ref().ok_or_else(||error(503,"no_images","No image source"))?;
            let mut route = self.workbuddy_delegate_route(caller,"workbuddy/fixture-model",None,false,None,&[]).await?.unwrap().route;
            route.base_url = base.clone();
            route.account_id = "image-account".into();
            route.model = "gpt-image-2".into();
            Ok(super::super::contract::ImageRoute{route,image_model:"gpt-image-2".into(),main_model:None})
        })
    }

    fn record(
        &self,
        _: super::super::contract::RequestReport,
    ) -> futures_util::future::BoxFuture<'_, ()> {
        Box::pin(async {})
    }

    fn workbuddy_delegate_route<'a>(
        &'a self,
        _: &'a super::super::contract::Caller,
        model: &'a str,
        pinned: Option<&'a str>,
        _member_required: bool,
        _: Option<&'a str>,
        excluded: &'a [String],
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<Option<super::super::contract::WorkbuddyDelegateSelection>, ServiceError>,
    > {
        use super::super::contract::{Route, WireApi, WorkbuddyDelegateSelection};
        Box::pin(async move {
            let (platform, base_url) = match model {
                "antigravity/fixture-model" => ("antigravity", "antigravity-acp://native"),
                "workbuddy/fixture-model" => ("workbuddy", super::super::workbuddy_delegate::BASE_URL),
                _ => return Ok(None),
            };
            let mut config = platform_config(platform);
            let second = format!("{platform}-oauth:secondary");
            if excluded.contains(&config.account_id) || pinned == Some(second.as_str()) {
                config.account_id = second;
                if let Some(source) = config.antigravity_source.as_mut() { source.id = "secondary".into(); }
            }
            if excluded.contains(&config.account_id) {
                return Ok(None);
            }
            Ok(Some(WorkbuddyDelegateSelection {
                standalone_cli: config.standalone_cli.clone(),
                image_generation: self.0.is_some(),
                acp_tools: Default::default(),
                route: Route {
                    account_id: config.account_id.clone(),
                    session_affinity: None,
                    continuity_account_id: None,
                    owner_id: config.account_id,
                    installation_profile: None,
                    transport_identity: None,
                    official_authorization_revision: None,
                    official_registration_id: None,
                    client_tool_search: None,
                    official_fallback_registration_id: None,
                    official_fallback_authorization_revision: None,
                    authorization_scope_fingerprint: None,
                    official_fallback_failure: None,
                    base_url: base_url.into(),
                    model: config.model,
                    headers: Default::default(),
                    client: reqwest::Client::new(),
                    proxy_url: None,
                    proxy_route: None,
                    chatgpt: false,
                    chatgpt_plan: false,
                    wire_api: WireApi::Responses,
                    compact_endpoint: None,
                    websocket_endpoint: None,
                    default_service_tier: None,
                    permit: None,
                },
                source_generation: config.source_generation,
                access_token: config.access_token,
                domestic: false,
                effort: String::new(),
                shared_model_catalog: true,
                antigravity_source: config.antigravity_source,
            }))
        })
    }
}

fn inject_rpc_error(files: &SessionFiles, source: &LaunchConfig, method: &str, status: u16) {
    let profile = files.profile_root(pool::profile_id(source)).join("profile");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(
        profile.join("fixture-rpc-error.json"),
        json!({"method":method,"error":{"code":-32002,"data":{"status":status},
            "message":"Operation rejected"}}).to_string(),
    ).unwrap();
}

#[tokio::test]
async fn acp_startup_rpc_429_reselects_a_shared_member_after_restart() {
    use super::super::server;
    let client = reqwest::Client::builder().no_proxy()
        .timeout(Duration::from_secs(12)).build().unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("identity.sqlite");
        let model = format!("{platform}/fixture-model");
        let mut gateway = server::start(
            "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
            path.clone(), server::Options::default(),
        ).await.unwrap();
        let first = client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key").header("thread-id", "resume-after-limit")
            .json(&json!({"model":model,"input":"alpha-token probe handoff"}))
            .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
        gateway.shutdown(Duration::from_secs(3)).await.unwrap();

        let files = SessionFiles::new(
            &path.with_extension(format!("{platform}-sessions")), "fixture-key", "resume-after-limit",
        );
        let source = platform_config(platform);
        assert_eq!(files.read().await.unwrap().unwrap().account_id, source.account_id);
        let method = if platform == "workbuddy" { "session/load" } else { "session/resume" };
        inject_rpc_error(&files, &source, method, 429);
        let mut gateway = server::start(
            "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
            path, server::Options::default(),
        ).await.unwrap();
        let reply = client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key")
            .json(&json!({"model":model,"previous_response_id":first["id"],"input":"beta-token probe handoff"}))
            .send().await.unwrap().json::<Value>().await.unwrap();
        assert_eq!(reply["output"][0]["content"][0]["text"],
            "loaded=1 history=beta-token", "{platform}: {reply}");
        assert!(reply["metadata"]["cockpit_switch"].as_str().is_some_and(|v|
            v.contains(if platform == "workbuddy" { "WorkBuddy" } else { "Antigravity" })));
        let saved = files.read().await.unwrap().unwrap();
        assert_eq!(saved.account_id, format!("{platform}-oauth:secondary"));
        assert_eq!(saved.latest_response.as_deref(), reply["id"].as_str());
        gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    }
}

#[tokio::test]
async fn acp_startup_rpc_dedicated_account_keeps_the_actual_rejection() {
    for platform in ["workbuddy", "antigravity"] {
        for (method, status) in [("session/new", 429), ("session/set_config_option", 429),
            ("session/new", 401), ("session/new", 500)] {
            let temp = tempfile::tempdir().unwrap();
            let reg = registry(temp.path());
            let (_keep, stop) = watch::channel(false);
            let owner = Owner { caller_id: "dedicated".into(), thread_id: "startup".into() };
            let mut source = platform_config(platform);
            source.model = "fixture-second".into();
            let files = reg.session_files(&owner, platform == "antigravity");
            inject_rpc_error(&files, &source, method, status);
            let body = json!({"model":format!("{platform}/fixture-second"),"input":"hello"});
            let err = reg.respond(owner, source, &body, StopSignal(stop), false, None)
                .await.unwrap_err();
            let expected = match status {
                429 if platform == "workbuddy" => (429, "acp_member_rate_limited"),
                429 => (429, "antigravity_resource_exhausted"),
                401 => (401, "acp_authentication_failed"),
                _ => (502, "workbuddy_cli_rpc_failed"),
            };
            assert_eq!((err.status, err.code), expected, "{platform} {method} {status}");
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn antigravity_acp_keeps_the_process_across_codex_tool_deltas() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{client::IntoClientRequest, Message},
    };

    let root = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"),
        super::super::server::Options::default(),
    )
    .await
    .unwrap();
    let mut request = format!("ws://{}/v1/responses", gateway.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("authorization", "Bearer fixture-key".parse().unwrap());
    request
        .headers_mut()
        .insert("thread-id", "tool-deltas".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let tools = json!([{"type":"function","name":"exec_command"}]);
    let extra = json!({"type":"additional_tools","role":"developer","tools":[
        {"type":"namespace","name":"clock","tools":[{"type":"function","name":"sleep"}]}
    ]});
    let mut previous = Value::Null;
    let mut pids = Vec::new();
    for turn in 0..5 {
        let mut input = vec![];
        if turn == 0 {
            input.extend([
                extra.clone(),
                json!({"role":"user","content":"earlier model"}),
                json!({"role":"assistant","content":"previous answer"}),
            ]);
        } else if turn == 3 {
            input.push(json!({"type":"additional_tools","tools":[]}));
        }
        input.push(json!({"role":"user","content":format!("check permission mode {turn}")}));
        let declared = if turn == 4 { json!([]) } else { tools.clone() };
        let body = json!({"type":"response.create","model":"antigravity/fixture-model",
            "input":input,"previous_response_id":previous,"tools":declared});
        socket
            .send(Message::Text(body.to_string().into()))
            .await
            .unwrap();
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(10), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let Message::Text(raw) = frame else { continue };
            let event: Value = serde_json::from_str(&raw).unwrap();
            assert!(
                !matches!(event["type"].as_str(), Some("error" | "response.failed")),
                "{event}"
            );
            if event["type"] == "response.completed" {
                previous = event["response"]["id"].clone();
                let result: Value = serde_json::from_str(
                    event["response"]["output"][0]["content"][0]["text"]
                        .as_str()
                        .unwrap(),
                )
                .unwrap();
                pids.push(result["pid"].as_u64().unwrap());
                break;
            }
        }
    }
    socket.close(None).await.unwrap();
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    assert_eq!(
        pids[0], pids[1],
        "Codex sent only the new input after switching models"
    );
    assert_eq!(pids[1], pids[2]);
    assert_ne!(
        pids[2], pids[3],
        "explicitly dropping the extra tools must take effect"
    );
    assert_ne!(
        pids[3], pids[4],
        "an empty tool list must disable the remaining tools"
    );
}

#[tokio::test]
async fn antigravity_acp_native_gateway_streams_http_and_websocket_and_pins_fallback() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{client::IntoClientRequest, Message},
    };
    let workspace = tempfile::tempdir().unwrap();
    let host = Arc::new(TransportHost(None));
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(),
        host,
        workspace.path().join("identity.sqlite"),
        super::super::server::Options::default(),
    )
    .await
    .unwrap();
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
        .post(format!("http://{}/v1/responses", gateway.addr))
        .bearer_auth("fixture-key")
        .header("thread-id", "http-thread")
        .json(
            &json!({"model":"antigravity/fixture-model","stream":true,"input":"fallback fixture"}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let payload = response.text().await.unwrap();
    assert!(payload.contains("response.output_text.delta"));
    assert!(payload.contains("response.completed"));
    let checkpoint = SessionFiles::new(
        &workspace.path().join("identity.antigravity-sessions"),
        "fixture-key",
        "http-thread",
    )
    .read()
    .await
    .unwrap()
    .unwrap();
    assert_eq!(checkpoint.account_id, "antigravity-oauth:secondary");

    let compacted = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap()
        .post(format!("http://{}/v1/responses/compact", gateway.addr))
        .bearer_auth("fixture-key").header("thread-id", "http-thread")
        .json(&json!({"model":"antigravity/fixture-model","input":[],"previous_response_id":checkpoint.latest_response}))
        .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
    assert_eq!(compacted["object"], "response.compaction");
    assert_eq!(compacted["output"][0]["type"], "compaction");

    let mut request = format!("ws://{}/v1/responses", gateway.addr)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("authorization", "Bearer fixture-key".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    // Reconnect from HTTP without carrying transport-specific thread headers.
    let mut previous = Some(compacted["id"].clone());
    for (platform, input) in [
        ("antigravity", "first WebSocket turn"),
        ("antigravity", "continue after idle"),
        ("workbuddy", "switch in the same socket"),
        ("antigravity", "return in the same socket"),
    ] {
        let mut body =
            json!({"type":"response.create","model":format!("{platform}/fixture-model"),"input":input});
        // Codex can retain the previous model's effort when resuming a thread
        // on a model whose route offers no reasoning selector.
        body["reasoning"] = json!({"effort":"xhigh"});
        if let Some(id) = previous.take() {
            body["previous_response_id"] = id;
        }
        socket
            .send(Message::Text(body.to_string().into()))
            .await
            .unwrap();
        let mut delta = false;
        loop {
            let message = tokio::time::timeout(Duration::from_secs(10), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let Message::Text(message) = message else {
                continue;
            };
            let event: Value = serde_json::from_str(&message).unwrap();
            assert_ne!(event["type"], "error", "{event}");
            delta |= event["type"] == "response.output_text.delta";
            if event["type"] == "response.completed" {
                previous = Some(event["response"]["id"].clone());
                break;
            }
        }
        assert!(delta);
    }
    socket.close(None).await.unwrap();
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
#[ignore = "requires a local Codex CLI; set COCKPIT_FIXTURE_CODEX to its executable"]
async fn antigravity_acp_local_codex_executes_the_forwarded_command() {
    local_codex_continues_acp_model("antigravity/fixture-model").await;
}

#[tokio::test]
#[ignore = "requires a local Codex CLI; set COCKPIT_FIXTURE_CODEX to its executable"]
async fn workbuddy_acp_local_codex_executes_the_forwarded_command() {
    local_codex_continues_acp_model("workbuddy/fixture-model").await;
}

async fn local_codex_continues_acp_model(model: &str) {
    let codex =
        std::env::var_os("COCKPIT_FIXTURE_CODEX").expect("Set the path to the local Codex CLI");
    let workspace = tempfile::tempdir().unwrap();
    let client_dir = workspace.path().join("codex");
    std::fs::create_dir(&client_dir).unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"),
        super::super::server::Options::default(),
    )
    .await
    .unwrap();
    std::fs::write(
        client_dir.join("config.toml"),
        format!(
            r#"
model = "previous"
model_provider = "cockpit-fixture"
check_for_update_on_startup = false
tools.update_plan.enabled = true
web_search = "live"

[analytics]
enabled = false

[model_providers.cockpit-fixture]
name = "Cockpit local fixture"
base_url = "http://{}/v1"
env_key = "COCKPIT_FIXTURE_KEY"
wire_api = "responses"
supports_websockets = false
"#,
            gateway.addr
        ),
    )
    .unwrap();
    crate::modules::codex_local_access::configure_fixture_acp_profile(&client_dir,model).unwrap();
    let run_codex = |turn: &[&str]| {
        let mut child = Command::new(&codex);
        child
            .current_dir(workspace.path())
            .env_clear()
            .env("CODEX_HOME", &client_dir)
            .env("COCKPIT_FIXTURE_KEY", "fixture-key")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .args([
                "-a",
                "never",
                "exec",
                "--skip-git-repo-check",
                "--sandbox",
                if turn == ["native edit probe"] { "workspace-write" } else { "read-only" },
                "--json",
            ])
            .args(turn)
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.as_std_mut().creation_flags(0x08000000);
        }
        child
    };
    let result = tokio::time::timeout(
        Duration::from_secs(35),
        run_codex(&["live Codex fixture: use a tool and interrupt after tool"]).output(),
    )
    .await
    .unwrap()
    .unwrap();
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("resumed from tool output"), "{stdout}");
    assert!(
        result.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let events: Vec<Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    for marker in ["DelegateTool", "codex_fixture", "fixture-tool-output"] {
        assert!(!stdout.contains(marker), "ACP tool payload reached the Codex transcript: {marker}");
    }
    assert_eq!(events.iter().filter(|event| event["type"] == "item.completed"
        && event["item"]["type"] == "command_execution").count(), 1, "{stdout}");
    assert!(
        events.iter().any(|event| event["type"] == "item.completed"
            && event["item"]["type"] == "command_execution"
            && event["item"]["exit_code"] == 1
            && event["item"]["aggregated_output"]
                .as_str()
                .is_some_and(|text| text.contains("cockpit fixture proof"))),
        "{stdout}"
    );
    assert!(
        events.iter().any(|event| event["type"] == "turn.completed"),
        "{stdout}"
    );
    let thread = events
        .iter()
        .find(|event| event["type"] == "thread.started")
        .unwrap()["thread_id"]
        .as_str()
        .unwrap();
    // Inspect only this isolated fixture's Codex transcript. The desktop
    // recognizes the completion directive exclusively on a commentary item.
    let mut messages = vec![];
    let mut plan_count = 0;
    let mut paths=vec![client_dir.join("sessions")];
    while let Some(dir)=paths.pop() {
      for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {paths.push(entry.path());continue;}
        if !entry.file_name().to_string_lossy().ends_with(&format!("{thread}.jsonl")) { continue; }
        for line in std::fs::read_to_string(entry.path()).unwrap().lines() {
            let event:Value=serde_json::from_str(line).unwrap();
            if event["type"]!="response_item" { continue; }
            let item=&event["payload"];
            if item["name"]=="update_plan" {plan_count+=1;}
            if item["role"]=="assistant" {
                messages.push((item["phase"].clone(),item["content"][0]["text"].clone()));
            }
        }
      }
    }
    assert!(messages.contains(&(json!("commentary"),json!("::browser-complete{title=\"Checked command result\"}"))),"{messages:?}");
    assert!(messages.contains(&(json!("final_answer"),json!("resumed from tool output"))),"{messages:?}");
    assert_eq!(plan_count,1,"{stdout}");
    if model.starts_with("antigravity/") {
        // Standalone exec defaults to multi_agent_v1. Exercise the desktop
        // collaboration protocol on this test invocation only.
        let result = tokio::time::timeout(
            Duration::from_secs(35),
            run_codex(&["-c", "features.multi_agent_v2=true", "collaboration loopback fixture"]).output(),
        ).await.unwrap().unwrap();
        let events = String::from_utf8_lossy(&result.stdout);
        assert!(result.status.success() && events.contains("received task once"), "{events}");
    }
    let address = gateway.addr;
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    let mut restored = super::super::server::start(
        address,
        Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"),
        super::super::server::Options::default(),
    )
    .await
    .unwrap();
    let output = tokio::time::timeout(
        Duration::from_secs(35),
        run_codex(&[
            "resume",
            thread,
            "continue the fixture after the gateway restarts",
        ])
        .output(),
    )
    .await
    .unwrap()
    .unwrap();
    let resumed = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{resumed}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(resumed.contains("turn 2 after 0 compactions"), "{resumed}");
    assert!(!resumed.contains("command_execution"), "{resumed}");
    // Custom providers also receive inline compactions on /responses. Exercise
    // the real CLI's rewritten history, including a second summary and reload.
    for prompt in ["continue after first summary", "continue after second summary"] {
        let output = tokio::time::timeout(
            Duration::from_secs(35),
            run_codex(&[
                "-c", "model_auto_compact_token_limit=64",
                "-c", "model_providers.cockpit-fixture.stream_max_retries=0",
                "resume", thread, prompt,
            ]).output(),
        ).await.unwrap().unwrap();
        let events = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{events}\n{}", String::from_utf8_lossy(&output.stderr));
        assert!(events.contains("verified compacted history"), "{events}");
        assert!(!events.contains("command_execution"), "{events}");
    }
    // The client auto-compacts immediately after a real local tool returns.
    // The old actor must not process that request as a tool continuation.
    let midturn = tokio::time::timeout(Duration::from_secs(35), run_codex(&[
        "-c", "model_auto_compact_token_limit=64",
        "-c", "model_providers.cockpit-fixture.stream_max_retries=0",
        "midturn-cli-test",
    ]).output()).await.unwrap().unwrap();
    let events = String::from_utf8_lossy(&midturn.stdout);
    assert!(midturn.status.success() && events.contains("finished after midturn summary"),
        "{events}\n{}", String::from_utf8_lossy(&midturn.stderr));
    let calls = events.lines().filter_map(|s|serde_json::from_str::<Value>(s).ok())
        .filter(|v| v["type"]=="item.completed" && v["item"]["type"]=="command_execution").count();
    assert_eq!(calls,1,"{events}");
    // Native file tools must read the temporary Codex project, never the
    // isolated gateway workspace. Exercise the actual exec_command envelope.
    std::fs::write(workspace.path().join("sample.txt"), "ignore\nfile-marker\n").unwrap();
    let read = tokio::time::timeout(Duration::from_secs(35), run_codex(&["native file probe"]).output())
        .await.unwrap().unwrap();
    let events = String::from_utf8_lossy(&read.stdout);
    assert!(read.status.success() && events.lines().filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .any(|v| v["type"]=="item.completed" && v["item"]["type"]=="agent_message"
            && v["item"]["text"]=="file-marker"), "{events}\n{}", String::from_utf8_lossy(&read.stderr));
    let edit = tokio::time::timeout(Duration::from_secs(35),run_codex(&["native edit probe"]).output())
        .await.unwrap().unwrap();
    let events = String::from_utf8_lossy(&edit.stdout);
    assert!(edit.status.success() && events.contains("edited via client"),
        "{events}\n{}", String::from_utf8_lossy(&edit.stderr));
    assert_eq!(std::fs::read_to_string(workspace.path().join("sample.txt")).unwrap(),"updated-marker\n");
    // A real Codex client must see a separate switch message and still
    // continue the same native session when it sends back its own history.
    let switched = tokio::time::timeout(Duration::from_secs(35),
        run_codex(&["fallback fixture"]).output()).await.unwrap().unwrap();
    let stdout = String::from_utf8_lossy(&switched.stdout);
    assert!(switched.status.success(), "{stdout}");
    let updates: Vec<Value> = stdout.lines().filter_map(|s| serde_json::from_str(s).ok()).collect();
    let target = if model.starts_with("workbuddy/") { "WorkBuddy" } else { "Antigravity" };
    let notice = crate::modules::i18n::translate(&crate::modules::config::get_user_config().language,
        "acpSwitch.quota", &[("to", target)]);
    assert_eq!(updates.iter().filter(|e| e["type"] == "item.completed" && e["item"]["text"] == notice).count(), 1, "{stdout}");
    let next_thread = updates.iter().find(|e| e["type"] == "thread.started").unwrap()["thread_id"].as_str().unwrap();
    let next = tokio::time::timeout(Duration::from_secs(35),
        run_codex(&["resume", next_thread, "beta-token probe handoff"]).output()).await.unwrap().unwrap();
    let result = String::from_utf8_lossy(&next.stdout);
    assert!(next.status.success() && result.contains("loaded=1 history=beta-token"), "{result}");
    assert!(!result.contains(&notice));
    restored.shutdown(Duration::from_secs(3)).await.unwrap();
}

fn rotate_credentials(config: &mut LaunchConfig) {
    if let Some(account) = config.antigravity_source.as_mut() {
        account.token.access_token = "rotated-fixture-access".into();
    } else {
        config.access_token = "rotated-fixture-access".into();
    }
}

#[tokio::test]
async fn acp_refresh_finishes_pending_rpc_then_reloads_only_the_bound_session() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let service = registry(temp.path());
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner { caller_id: "key".into(), thread_id: "thread".into() };
        let mut source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let tools = json!([{"type":"function","name":"exec_command","description":"Run",
            "parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}}]);
        let request = json!({"model":model,"input":"use a tool","tools":tools});
        let call = service.respond(owner.clone(), source.clone(), &request, stop.clone(), false, None)
            .await.unwrap();
        let current = || owner_entry(&service.index.lock().unwrap(), &owner).unwrap();
        let original = current();
        service.delivery_guard("key", call["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        rotate_credentials(&mut source);
        let mut result = json!({"model":model,"tools":tools,"input":[
            {"type":"function_call_output","call_id":call["output"][1]["call_id"],
                "output":"fixture command exited with exit code 1"},
            {"role":"developer","content":[{"type":"input_text","text":"<command_sessions>\n123: exited; poll to collect\n</command_sessions>"}]}
        ]});
        if platform == "workbuddy" {
            result["previous_response_id"] = call["id"].clone();
        }
        let reply = service.respond(owner.clone(), source.clone(), &result, stop.clone(), false, None)
            .await.unwrap();
        let repeated = service.respond(owner.clone(), source.clone(), &result, stop.clone(), false, None)
            .await.unwrap();
        assert_eq!(reply, repeated);
        assert_eq!(original.id, current().id);
        assert_eq!(reply["output"][0]["content"][0]["text"], "turn 1 after 0 compactions");
        service.delivery_guard("key", reply["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let next = json!({"model":model,"previous_response_id":reply["id"],"input":"next turn","tools":tools});
        let second = service.respond(owner.clone(), source.clone(), &next, stop.clone(), false, None)
            .await.unwrap();
        assert_ne!(original.id, current().id);
        assert_eq!(current().credential_revision, source.credential_revision());
        assert_eq!(second["output"][0]["content"][0]["text"], "early turn 2 after 0 compactions");
        service.delivery_guard("key", second["id"].as_str().unwrap()).unwrap().commit().await.unwrap();

        let reloaded = current();
        let changed = json!({"model":format!("{platform}/fixture-second"),"input":"verify selected settings",
            "previous_response_id":second["id"],"reasoning":{"effort":"high"},"tools":tools});
        let mut different = source.clone();
        different.source_generation = "different-tenant".into();
        assert!(service.respond(owner.clone(), different, &changed, stop.clone(), false, None).await.is_err());
        source.model = "fixture-second".into();
        source.effort = "high".into();
        let third = service.respond(owner.clone(), source, &changed, stop.clone(), false, None).await.unwrap();
        assert_eq!(third["output"][0]["content"][0]["text"], "fixture-second/high");
        assert_eq!(current().id, reloaded.id);
        service.shutdown().await;
    }
}

fn assert_stream(events: &[Value]) {
    assert_eq!(events.first().unwrap()["type"], "response.created");
    let mut text = String::new();
    let mut summary = String::new();
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event["sequence_number"], index);
        match event["type"].as_str() {
            Some("response.reasoning_summary_text.delta") => summary.push_str(event["delta"].as_str().unwrap()),
            Some("response.output_text.delta") => text.push_str(event["delta"].as_str().unwrap()),
            _ => {}
        }
    }
    assert_eq!(summary, "fixture summary");
    assert_eq!(text, "first second final");
    let payload = serde_json::to_string(events).unwrap();
    for internal in ["DelegateTool", "codex_fixture", "fixture-args", "fixture-chunk", "fixture-result"] {
        assert!(!payload.contains(internal), "Tool update leaked into an event: {internal}");
    }
    let terminal = events.last().unwrap();
    assert_eq!(terminal["type"], "response.completed");
    assert_eq!(terminal["response"]["id"], events[0]["response"]["id"]);
    assert_eq!(terminal["response"]["output"][0]["type"], "reasoning");
    assert_eq!(terminal["response"]["output"][1]["content"][0]["text"], "first second final");
    let done: Vec<_> = events.iter().filter(|e| e["type"] == "response.output_item.done").collect();
    assert_eq!(done.len(), 2);
    for (index, event) in done.iter().enumerate() {
        assert_eq!(event["item"], terminal["response"]["output"][index]);
    }
}

use super::super::contract::{Caller, Host, RequestReport, Route, RouteRequest, WorkbuddyDelegateSelection};
use futures_util::future::BoxFuture;
struct TimedHost(TransportHost, Mutex<Vec<(String, u64)>>, Duration);
impl Host for TimedHost {
    fn execution_policy(&self) -> BoxFuture<'_, Result<super::super::contract::ExecutionPolicy, ServiceError>> {
        Box::pin(async { Ok(super::super::contract::ExecutionPolicy {
            idle_timeout: self.2,
            websocket_idle_timeout: Duration::from_secs(300),
            ..Default::default()
        }) })
    }
    fn antigravity_fixture(&self) -> bool { true }
    fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        self.0.authorize(key)
    }
    fn route<'a>(&'a self, caller: &'a Caller, request: RouteRequest)
        -> BoxFuture<'a, Result<Route, ServiceError>> {
        self.0.route(caller, request)
    }
    fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        self.0.models(caller)
    }
    fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
        if let Some(ms) = report.diagnostics.and_then(|d| d.output_generation_ms) {
            self.1.lock().unwrap().push((report.requested_model, ms));
        }
        Box::pin(async {})
    }
    fn workbuddy_delegate_route<'a>(
        &'a self, caller: &'a Caller, model: &'a str, pinned: Option<&'a str>,
        required: bool, effort: Option<&'a str>, excluded: &'a [String],
    ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
        self.0.workbuddy_delegate_route(caller, model, pinned, required, effort, excluded)
    }
}

#[tokio::test]
async fn acp_idle_policy_distinguishes_progress_silence_and_process_exit() {
    let temp = tempfile::tempdir().unwrap();
    let host = Arc::new(TimedHost(TransportHost(None), Mutex::default(), Duration::from_secs(1)));
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), host, temp.path().join("identity.sqlite"),
        super::super::server::Options::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    let url = format!("http://{}/v1/responses", gateway.addr);
    for platform in ["antigravity", "workbuddy"] {
        let run = |mode: &'static str| {
            let request = client.post(&url).bearer_auth("fixture-key")
                .header("thread-id",format!("{platform}-{mode}"))
                .json(&json!({"model":format!("{platform}/fixture-model"),"stream":true,
                    "input":format!("acp idle probe {mode}")}));
            async move {
                let response = request.send().await.unwrap();
                let status = response.status().as_u16();
                let text = response.text().await.unwrap();
                (status,text)
            }
        };
        let (silent, same, plan, args, exit, streamed) = tokio::join!(
            run("silent"), run("repeat-plan"), run("plan"), run("arguments"), run("exit"), run("streamed"));
        for (status, text) in [silent, same] {
            assert_eq!(status, 504, "{platform}: {text}");
            assert!(text.contains(&format!("{platform}_acp_turn_timeout")), "{text}");
        }
        for (status, text) in [plan, args] {
            assert_eq!(status, 200, "{platform}: {text}");
            assert!(text.contains("response.completed"), "{text}");
        }
        assert_eq!(streamed.0, 200);
        assert!(streamed.1.contains("response.failed") && streamed.1.contains("_acp_turn_timeout"));
        assert!(!streamed.1.contains("response.completed"));
        // The client may submit the same request after 504. Do not re-dispatch it,
        // but a fresh question on the same thread must remain usable.
        let duplicate = run("silent").await;
        assert!(duplicate.1.contains("_acp_turn_interrupted"), "{duplicate:?}");
        let next = client.post(&url).bearer_auth("fixture-key")
            .header("thread-id", format!("{platform}-silent"))
            .json(&json!({"model":format!("{platform}/fixture-model"), "input":"new question"}))
            .send().await.unwrap();
        assert_eq!(next.status().as_u16(), 200);
        assert_eq!(exit.0, 502, "{platform}: {}",exit.1);
        assert!(exit.1.contains(&format!("{platform}_acp_process_exited")), "{}",exit.1);
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn acp_streams_text_without_tool_payloads_on_both_transports() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message}};
    let host = Arc::new(TimedHost(TransportHost(None), Mutex::default(), Duration::from_secs(300)));
    let temp = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), host.clone(),
        temp.path().join("identity.sqlite"), super::super::server::Options::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let model = format!("{platform}/fixture-model");
        let url = format!("http://{}/v1/responses", gateway.addr);
        let mut reply = client.post(&url).bearer_auth("fixture-key")
            .header("thread-id", "copied-thread").header("x-cockpit-acp-instance", format!("{platform}-one"))
            .json(&json!({"model":model,"input":"stream fixture","stream":true}))
            .send().await.unwrap().error_for_status().unwrap();
        let first = reply.chunk().await.unwrap().unwrap();
        let opening = String::from_utf8(first.to_vec()).unwrap();
        assert!(opening.contains("response.reasoning_summary_text.delta"), "{opening}");
        assert!(!opening.contains("response.completed"));
        let stream = opening + &reply.text().await.unwrap();
        let events = stream.lines().filter_map(|line| line.strip_prefix("data: "))
            .map(|line| serde_json::from_str::<Value>(line).unwrap()).collect::<Vec<_>>();
        assert_stream(&events);

        let mut request = format!("ws://{}/v1/responses", gateway.addr).into_client_request().unwrap();
        request.headers_mut().insert("authorization", "Bearer fixture-key".parse().unwrap());
        request.headers_mut().insert("thread-id", "copied-thread".parse().unwrap());
        request.headers_mut().insert("x-cockpit-acp-instance", format!("{platform}-two").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({
            "type":"response.create","model":model,"input":"stream fixture",
        }).to_string().into())).await.unwrap();
        let mut events = Vec::new();
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(10), socket.next()).await.unwrap().unwrap().unwrap();
            let Message::Text(text) = frame else { continue };
            let event: Value = serde_json::from_str(&text).unwrap();
            assert_ne!(event["type"], "error", "{event}");
            let done = event["type"] == "response.completed";
            events.push(event);
            if done { break; }
        }
        assert_stream(&events);
        socket.close(None).await.unwrap();

        let structured = client.post(&url).bearer_auth("fixture-key")
            .header("thread-id", format!("title-{platform}"))
            .json(&json!({"model":model,"input":"verify JSON format","tool_choice":"none",
                "text":{"format":{"type":"json_schema","name":"title","schema":{
                    "type":"object","properties":{"title":{"type":"string"}},"required":["title"],
                    "additionalProperties":false
                }}}}))
            .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
        assert_eq!(structured["output"][0]["content"][0]["text"], r#"{"title":"fixture title"}"#);
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    // Both streaming requests include >200 ms between the first and last
    // chunks. The non-streamed title must not be counted as a third sample.
    let times = host.1.lock().unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let model = format!("{platform}/fixture-model");
        assert_eq!(times.iter().filter(|(m, ms)| m == &model && *ms >= 100).count(), 2, "{times:?}");
    }
}

#[tokio::test]
async fn acp_websocket_interrupt_stops_only_the_active_response_and_continues() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message}};

    async fn next_event(socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >) -> Value {
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(10), socket.next())
                .await.expect("the interrupted turn must release the socket").unwrap().unwrap();
            if let Message::Text(text) = frame {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
        temp.path().join("identity.sqlite"), super::super::server::Options::default(),
    ).await.unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let mut request = format!("ws://{}/v1/responses", gateway.addr).into_client_request().unwrap();
        request.headers_mut().insert("authorization", "Bearer fixture-key".parse().unwrap());
        request.headers_mut().insert("thread-id", format!("interrupt-{platform}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let create = |input: &str| Message::Text(json!({
            "type":"response.create","model":format!("{platform}/fixture-model"),"input":input,
        }).to_string().into());
        socket.send(create("wait for cancellation")).await.unwrap();
        let created = next_event(&mut socket).await;
        assert_eq!(created["type"], "response.created", "{created}");
        let active_id = created["response"]["id"].as_str().unwrap();
        loop {
            let event = next_event(&mut socket).await;
            assert_ne!(event["type"], "error", "{event}");
            if event["type"] == "response.output_text.delta" { break; }
        }
        let interrupt = |id: &str| Message::Text(json!({
            "type":"response.interrupt","response_id":id,
        }).to_string().into());
        socket.send(interrupt("resp_wb_unrelated")).await.unwrap();
        assert_eq!(next_event(&mut socket).await["error"]["code"], "unknown_interrupt_response");
        socket.send(interrupt(active_id)).await.unwrap();
        let stopped = next_event(&mut socket).await;
        assert_eq!(stopped["type"], "response.incomplete", "{platform}: {stopped}");
        assert_eq!(stopped["response"]["id"], active_id);
        assert_eq!(stopped["response"]["status"], "incomplete");
        assert_eq!(stopped["response"]["incomplete_details"]["reason"], "interrupted");

        socket.send(create("continue after cancellation")).await.unwrap();
        let next = next_event(&mut socket).await;
        assert_eq!(next["type"], "response.created", "{next}");
        assert_ne!(next["response"]["id"], active_id);
        loop {
            let event = next_event(&mut socket).await;
            assert_ne!(event["type"], "error", "{event}");
            if event["type"] == "response.completed" {
                assert_eq!(event["response"]["id"], next["response"]["id"]);
                break;
            }
        }
        socket.close(None).await.unwrap();
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn acp_old_workbuddy_checkpoint_uses_the_same_account_after_refresh_and_compacts() {
    let workspace = tempfile::tempdir().unwrap();
    let owner = Owner { caller_id: "key".into(), thread_id: "old-thread".into() };
    let mut source = platform_config("workbuddy");
    source.source_generation = "a".repeat(64);
    let first = registry(workspace.path());
    let (_running, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let user = json!({"role":"user","content":[
        {"type":"input_text","text":"verify attachments"},
        {"type":"input_image","image_url":"data:image/png;base64,YQ=="},
        {"type":"input_file","filename":"notes.txt","file_data":"data:text/plain;base64,Yg=="}
    ]});
    let model = "workbuddy/fixture-model";
    let response = first.respond(owner.clone(), source.clone(), &json!({"model":model,"input":[user]}),
        stop.clone(), false, None).await.unwrap();
    first.delivery_guard("key", response["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
    assert_eq!(response["output"][0]["content"][0]["text"], "text,image,resource");
    first.shutdown().await;

    let next = registry(workspace.path());
    rotate_credentials(&mut source);
    source.source_generation = "wb2:current-account".into();
    let previous = json!({"model":model,"input":[],"previous_response_id":response["id"]});
    let mut different_account = source.clone();
    different_account.account_id = "workbuddy-oauth:another-account".into();
    assert!(next.respond(owner.clone(), different_account, &previous, stop.clone(), true, None).await.is_err());
    let compacted = next.respond(owner.clone(), source.clone(), &previous, stop.clone(), true, None).await.unwrap();
    assert_eq!(compacted["object"], "response.compaction");
    let saved = next.session_files(&owner, false).read().await.unwrap().unwrap();
    assert_eq!(saved.source_generation, source.source_generation);
    let followup = json!({"model":model, "input":[user,compacted["output"][0],{"role":"user","content":"after compact"}]});
    let reply = next.respond(owner, source, &followup, stop, false, None).await.unwrap();
    assert_eq!(reply["output"][0]["content"][0]["text"], "early turn 2 after 1 compactions");
    next.shutdown().await;
}

#[tokio::test]
async fn acp_missing_native_session_recovers_codex_history_without_reissuing_old_calls() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let owner = Owner { caller_id: "key".into(), thread_id: "thread".into() };
        let source = platform_config(platform);
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let service = registry(temp.path());
        let model = format!("{platform}/fixture-model");
        let input = json!([
            {"role":"user","content":"use a tool"},
            {"role":"assistant","phase":"commentary","content":"legacy-tool-sentinel"},
            {"type":"function_call","name":"exec_command","arguments":"{}","call_id":"call_wb_old"},
            {"type":"function_call_output","call_id":"call_wb_old","output":"fixture command exited with exit code 1"},
            {"role":"developer","content":"<command_sessions>\n123: exited; poll to collect\n</command_sessions>"},
            {"role":"assistant","content":"command finished"},
            {"role":"user","content":"follow up"}
        ]);
        let request = json!({"input":input,"model":model});
        let response = service.respond(owner.clone(), source.clone(), &request, stop.clone(), false, None).await.unwrap();
        service.delivery_guard("key", response["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let session = service.session_files(&owner, platform == "antigravity");
        let profile_id = source.antigravity_source.as_ref().map(|account| &account.id).unwrap_or(&source.account_id);
        service.shutdown().await;
        std::fs::remove_file(session.profile_root(profile_id).join("profile/fixture-session.json")).unwrap();
        let reloaded = registry(temp.path());
        let mut history = input.as_array().unwrap().clone();
        history.extend(response["output"].as_array().unwrap().clone());
        history.push(json!({"role":"user","content":"continue with history"}));
        let next = reloaded.respond(owner, source, &json!({"input":history,"model":model}),
            stop, false, None).await.unwrap();
        assert_eq!(next["output"].as_array().unwrap().len(), 1);
        assert_eq!(next["output"][0]["content"][0]["text"], "early recovered tool context turn 1 after 0 compactions");
        reloaded.shutdown().await;
    }
}

#[test]
fn acp_only_runtime_notes_can_accompany_tool_results_without_a_new_turn() {
    let note = json!({"type":"message","role":"system","content":"context"});
    let user = json!({"type":"message","role":"user","content":"continue"});
    let result = json!({"type":"custom_tool_call_output","call_id":"call_1","output":"done"});
    assert!(tool_result_batch(&[note.clone(), result.clone()]));
    assert!(!tool_result_batch(&[note]));
    assert!(!tool_result_batch(&[result, user]));
}

#[tokio::test]
async fn acp_continues_from_a_compacted_branch_after_rollback_and_cache_removal() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let service = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let owner = Owner { caller_id:"key".into(),thread_id:"branch".into() };
        let model = format!("{platform}/fixture-model");
        let send = |input: Value| {
            let body = json!({"model":model,"input":input});
            let (reg, owner, config, stop) = (service.clone(), owner.clone(), source.clone(), stop.clone());
            async move {
                let doc = reg.respond(owner, config, &body, stop, false, None).await.unwrap();
                reg.delivery_guard("key", doc["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
                doc
            }
        };
        send(json!("alpha-token probe handoff")).await;
        let compressed = service.respond(owner.clone(), source.clone(), &json!({"model":model,"input":[]}),
            stop.clone(), true, None).await.unwrap();
        let anchor = &compressed["output"][0];
        send(json!([anchor, {"role":"user","content":"beta-token probe handoff"}])).await;
        let new_branch = json!([anchor, {"role":"user","content":"gamma-token probe handoff"}]);
        let answer = send(new_branch.clone()).await;
        assert_eq!(answer["output"][0]["content"][0]["text"], "loaded=0 history=alpha-token,gamma-token");
        service.shutdown().await;

        // Clearing recovery data removes the decryption key, while the Codex
        // transcript still contains the opaque item and newer plain messages.
        let cold = registry(&temp.path().join("empty"));
        let owner = Owner { caller_id:"key".into(),thread_id:"branch".into() };
        let request = json!({"model":model,"input":[anchor,new_branch[1],answer["output"][0],
            {"role":"user","content":"beta-token probe handoff"}]});
        let answer = cold.respond(owner, source, &request, stop, false, None).await.unwrap();
        assert_eq!(answer["output"][0]["content"][0]["text"], "loaded=0 history=beta-token,gamma-token");
        cold.shutdown().await;
    }
}

#[test]
fn acp_structured_output_preserves_json_and_rejects_missing_required_fields() {
    let request = json!({"text":{"format":{"type":"json_schema","schema":{
        "type":"object","properties":{"title":{"type":"string"}},"required":["title"]
    }}}});
    protocol::validate_output_format(&request).unwrap();
    let mut output = vec![json!({"type":"message","content":[{"text":"{}"}]})];
    assert_eq!(protocol::check_structured_response(&request, &mut output).unwrap_err().code, "acp_output_format_mismatch");
    output[0]["content"][0]["text"] = json!(r#"{"title":"ready"}"#);
    protocol::check_structured_response(&request, &mut output).unwrap();
    assert_eq!(output[0]["content"][0]["text"], r#"{"title":"ready"}"#);
}

#[tokio::test]
async fn acp_codex_grouped_encrypted_and_exec_tools_accept_a_plain_turn_over_http() {
    use crate::modules::codex_native_api::{server, workbuddy_delegate_protocol::EXEC_GRAMMAR};
    let workspace = tempfile::tempdir().unwrap();
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"),
        server::Options::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let body = json!({"model":format!("{platform}/fixture-model"),"stream":true,"store":false,
            "input":[
                {"type":"additional_tools","role":"developer","id":"first","tools":[
                    {"type":"namespace","name":"collaboration","tools":[
                        {"type":"function","name":"send_message","parameters":{"type":"object",
                            "properties":{"message":{"type":"string","encrypted":true}}}}
                    ]}
                ]},
                {"type":"additional_tools","role":"developer","id":"second","tools":[
                    {"type":"namespace","name":"functions","tools":[
                        {"type":"custom","name":"exec","format":{"type":"grammar","syntax":"lark","definition":EXEC_GRAMMAR}}
                    ]}
                ]},
                {"role":"user","content":"OK"}
            ]});
        let response = client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key").header("thread-id",format!("grouped-{platform}"))
            .json(&body).send().await.unwrap();
        let status = response.status();
        let payload = response.text().await.unwrap();
        assert_eq!(status, 200, "{platform}: {payload}");
        assert!(payload.contains("response.completed") && payload.contains("response.output_text.delta"), "{platform}: {payload}");
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn antigravity_automation_runs_and_retry_history_reach_the_right_turn() {
    let workspace = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"), super::super::server::Options::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    let event = json!({"type":"function_call_output","id":"fco_1","namespace":"agent","name":"automation_run",
        "output":"<heartbeat>\n<automation_id>fixture</automation_id>\n<instructions>scheduled probe</instructions>\n</heartbeat>"});
    let rules = json!({"type":"message","role":"developer","content":[{"type":"input_text",
        "text":"<heartbeat_instructions>schedule fixture rules</heartbeat_instructions>"}]});
    let manual = json!({"type":"message","role":"user","content":"ordinary question fixture"});
    let extra = json!({"type":"additional_tools","role":"developer","tools":[
        {"type":"function","name":"lookup","parameters":{"type":"object"}}]});
    for (thread, input, expected) in [
        ("schedule", json!([event, rules]), "received scheduled instruction"),
        ("declarations", json!([extra,event,extra,rules,{"role":"developer","content":"time fixture"},
            extra,manual,extra]), "received current question"),
        ("retry", json!([{"role":"user","content":"earlier"},{"role":"assistant","content":"done"},
            event,rules,{"role":"developer","content":"time fixture"},manual]), "received current question"),
    ] {
        let response = client.post(format!("http://{}/v1/responses",gateway.addr))
            .bearer_auth("fixture-key").header("thread-id",thread)
            .json(&json!({"model":"antigravity/fixture-model","input":input,"stream":true,"store":false}))
            .send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        assert_eq!(status,200,"{text}");
        assert!(text.contains(expected) && text.contains("response.completed"),"{text}");
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[test]
fn antigravity_edge_tool_declarations_do_not_reactivate_a_failed_automation() {
    let extra = json!({"type":"additional_tools","role":"developer","tools":[{"type":"function","name":"client_check"}]});
    let mut body = json!({"model":"antigravity/fixture-model","input":[
        {"type":"function_call_output","namespace":"agent","name":"automation_run",
         "output":"<heartbeat><instructions>retired-task</instructions></heartbeat>"},
        {"role":"developer","content":"<heartbeat_instructions>retired-rules</heartbeat_instructions>"},
        extra,{"role":"user","content":"latest"},extra
    ]});
    super::super::client_tool_discovery::promote(&mut body).unwrap();
    let items = protocol::input_items(&body).unwrap();
    assert_eq!(protocol::user_prompt(&items).unwrap(), "latest");
    assert!(protocol::fresh_user_turn(&items));
    assert!(continuation::independent_message(&items));
    assert!(!acp_prompt::turn(&items).unwrap().contains("retired-rules"));
    assert!(ToolCatalog::from_request(&body).unwrap().supports("client_check"));
}

#[test]
fn antigravity_edge_stale_response_only_allows_a_standalone_question_with_declarations() {
    let extra = json!({"type":"additional_tools","role":"developer","tools":[]});
    let user = json!({"type":"message","role":"user","content":"continue"});
    let mut body = json!({"model":"antigravity/fixture-model","previous_response_id":"resp_wb_retired",
        "input":[extra,user,extra]});
    assert!(protocol::standalone_question(&body));
    for boundary in [
        json!({"type":"function_call_output","call_id":"pending","output":"result"}),
        json!({"type":"function_call","call_id":"pending","name":"read","arguments":"{}"}),
        json!({"type":"additional_tools","tools":[],"call_id":"pending"}),
        json!({"type":"message","role":"assistant","content":"prior reply"}),
        user.clone(),
    ] {
        body["input"] = json!([extra,boundary,user,extra]);
        assert!(!protocol::standalone_question(&body));
    }
}

#[tokio::test]
async fn completed_gpt_socket_can_continue_on_the_native_antigravity_bridge() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{accept_async, connect_async, tungstenite::{client::IntoClientRequest, Message}};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let upstream = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        let frame = ws.next().await.unwrap().unwrap();
        let body: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        assert_eq!(body["model"], "gpt-6.3-astra");
        let response = json!({"type":"response.completed","response":{
            "id":"resp_gpt_fixture","status":"completed","output":[
                {"type":"message","role":"assistant","content":[{"type":"output_text","text":"previous answer"}]}
            ]}});
        ws.send(Message::Text(response.to_string().into())).await.unwrap();
        while let Some(Ok(frame)) = ws.next().await {
            assert!(!frame.is_text(), "the ACP request must not reach GPT");
        }
    });
    let workspace = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(Some(base))),
        workspace.path().join("identity.sqlite"), super::super::server::Options::default(),
    ).await.unwrap();
    let mut request = format!("ws://{}/v1/responses", gateway.addr).into_client_request().unwrap();
    request.headers_mut().insert("authorization", "Bearer fixture-key".parse().unwrap());
    request.headers_mut().insert("thread-id", "gpt-to-acp".parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let tool = json!({"type":"function","name":"exec_command","description":"文".repeat(7286),
        "parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}});
    let call = json!({"type":"function_call","call_id":"call_old","name":"exec_command","arguments":"{}"});
    let receipt = json!({"type":"function_call_output","call_id":"call_old","output":"completed output"});
    let turns = [
        json!({"type":"response.create","model":"gpt-6.3-astra","tools":[tool],"input":[
            {"type":"message","role":"user","content":"before switch"},call,receipt]}),
        json!({"type":"response.create","model":"antigravity/fixture-model","input":"wrong anchor",
            "previous_response_id":"resp_unknown"}),
        json!({"type":"response.create","model":"antigravity/fixture-model","input":"after switch",
            "reasoning":{"effort":"xhigh"},"previous_response_id":"resp_gpt_fixture","tools":[tool]}),
        json!({"type":"response.create","model":"antigravity/fixture-model","input":"queued after switch"}),
    ];
    for turn in turns {
        socket.send(Message::Text(turn.to_string().into())).await.unwrap();
    }
    let mut completed = 0;
    let mut rejected = 0;
    while completed < 3 {
        let frame = tokio::time::timeout(Duration::from_secs(10), socket.next()).await.unwrap().unwrap().unwrap();
        let Message::Text(raw) = frame else { continue };
        let event: Value = serde_json::from_str(&raw).unwrap();
        if event["type"] == "error" && event["error"]["code"] == "previous_response_not_found" {
            assert_eq!(completed, 1);
            rejected += 1;
            continue;
        }
        assert!(!matches!(event["type"].as_str(), Some("error" | "response.failed")), "{event}");
        if event["type"] == "response.completed" {
            if completed == 0 {
                assert_eq!(event["response"]["id"], "resp_gpt_fixture");
            } else {
                assert_eq!(event["response"]["model"], "antigravity/fixture-model");
            }
            completed += 1;
        }
    }
    let checkpoint = SessionFiles::new(
        &workspace.path().join("identity.antigravity-sessions"), "fixture-key", "gpt-to-acp",
    ).read().await.unwrap().unwrap();
    assert_eq!(rejected, 1);
    for item in [call, receipt] {
        let expected = history_item(&semantic(&item));
        assert_eq!(checkpoint.history.iter().filter(|item| **item == expected).count(), 1, "{item}");
    }
    // Checkpoint histories store canonical item fingerprints, not plaintext.
    for (role, text) in [("user", "before switch"), ("assistant", "previous answer"),
                         ("user", "after switch"), ("user", "queued after switch")] {
        let expected = history_item(&semantic(&json!({"type":"message","role":role,"content":text})));
        assert_eq!(checkpoint.history.iter().filter(|item| **item == expected).count(), 1, "{text}");
    }
    socket.close(None).await.unwrap();
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), upstream).await.unwrap().unwrap();
}

#[tokio::test]
async fn native_delegate_compatibility_protocols_accept_output_budgets_and_full_history() {
    let workspace = tempfile::tempdir().unwrap();
    let mut gateway = super::super::server::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"), super::super::server::Options::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    let post = |path: &str, body: Value| {
        client.post(format!("http://{}/{path}", gateway.addr))
            .bearer_auth("fixture-key").json(&body).send()
    };
    let history = json!([
        {"role":"user","content":"alpha-token probe handoff"},
        {"role":"assistant","content":"prior answer"},
        {"role":"user","content":"beta-token probe handoff"},
    ]);
    let single = json!([{"role":"user","content":"hello"}]);
    for platform in ["workbuddy", "antigravity"] {
        let model = format!("{platform}/fixture-model");
        let gemini = format!("v1beta/models/{model}:generateContent");
        for (path, body, pointer, expected) in [
            ("v1/responses", json!({"model":model,"input":"hello","max_output_tokens":256}),
             "/output/0/content/0/text", "early turn 1 after 0 compactions"),
            ("v1/chat/completions", json!({"model":model,"messages":history,"max_tokens":256}),
             "/choices/0/message/content", "loaded=0 history=alpha-token,beta-token"),
            ("v1/completions", json!({"model":model,"prompt":"hello","max_tokens":128}),
             "/choices/0/text", "early turn 1 after 0 compactions"),
            ("v1/messages", json!({"model":model,"messages":history,"max_tokens":256}),
             "/content/0/text", "loaded=0 history=alpha-token,beta-token"),
            (&gemini, json!({"contents":[{"role":"user","parts":[{"text":"hello"}]}],
                "generationConfig":{"maxOutputTokens":256}}),
             "/candidates/0/content/parts/0/text", "early turn 1 after 0 compactions"),
            ("api/chat", json!({"model":model,"messages":single,"stream":false,"options":{"num_predict":256}}),
             "/message/content", "early turn 1 after 0 compactions"),
        ] {
            let response = post(path, body).await.unwrap();
            let status = response.status();
            let reply: Value = response.json().await.unwrap();
            assert_eq!(status, 200, "{model} {path}: {reply}");
            assert_eq!(reply.pointer(pointer).and_then(Value::as_str), Some(expected), "{model} {path}: {reply}");
        }
        for (path, body, terminal) in [
            ("v1/responses", json!({"model":model,"input":"hello","max_output_tokens":256,"stream":true}), "response.completed"),
            ("v1/chat/completions", json!({"model":model,"messages":single,"max_completion_tokens":256,"stream":true}), "[DONE]"),
            ("v1/messages", json!({"model":model,"messages":single,"max_tokens":256,"stream":true}), "message_stop"),
        ] {
            let response = post(path, body).await.unwrap();
            assert_eq!(response.status(), 200, "{model} {path}");
            let text = response.text().await.unwrap();
            // Text can span multiple SSE deltas.
            assert!(text.contains(terminal) && text.contains("early ") && text.contains("turn 1 after 0 compactions"), "{model} {path}: {text}");
        }
        let invalid = post("v1/chat/completions", json!({"model":model,"messages":single,
            "response_format":{"type":"unsupported_kind"}})).await.unwrap();
        assert_eq!(invalid.status(), 400);
        for (body, code) in [
            (json!({"model":model,"previous_response_id":"resp_wb_missing",
                "input":[{"type":"function_call_output","call_id":"call_wb_missing","output":"lost"}]}),
                "workbuddy_conversation_expired"),
            (json!({"model":model,"input":[history[0],history[1]]}), "workbuddy_delegate_session_lost"),
        ] {
            let response = post("v1/responses", body).await.unwrap();
            assert_eq!(response.status(), 409, "{model} {code}");
            let error: Value = response.json().await.unwrap();
            assert_eq!(error["error"]["code"], code);
        }
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}
