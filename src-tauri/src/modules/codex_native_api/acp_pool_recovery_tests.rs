use super::*;

#[path = "workbuddy_login_source_tests.rs"]
mod login_source;

fn shared(platform: &str, member: &str) -> LaunchConfig {
    let mut config = platform_config(platform);
    config.shared_pool = true;
    config.account_id = format!("{platform}-oauth:{member}");
    if let Some(source) = config.antigravity_source.as_mut() {
        source.id = member.into();
    }
    config
}

#[tokio::test]
async fn acp_pool_restarts_and_switches_on_rejection_without_replaying_tools() {
    for platform in ["workbuddy", "antigravity"] {
        let root = tempfile::tempdir().unwrap();
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "client".into(),
            thread_id: "thread".into(),
        };
        let first = registry(root.path());
        let model = format!("{platform}/fixture-model");
        let body = json!({"model":model,"input":"pool secret: use a tool","tools":[
            {"type":"function","name":"exec_command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}}
        ]});
        let a = shared(platform, "fixture-account");
        let started = first
            .respond(owner.clone(), a.clone(), &body, stop.clone(), false, None)
            .await
            .unwrap();
        first
            .delivery_guard("client", started["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let call = started["output"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["type"] == "function_call")
            .unwrap();
        let result = json!({"model":model,"previous_response_id":started["id"],"tools":body["tools"],
            "input":[{"type":"function_call_output","call_id":call["call_id"],"output":"fixture command exited with exit code 1"}]});
        first.shutdown().await;
        let second = registry(root.path());
        let ag = platform == "antigravity";
        let files = second.session_files(&owner, ag);
        assert!(!std::fs::read_to_string(files.dir.join("checkpoint.json"))
            .unwrap()
            .contains("pool secret"));
        let resolved = second
            .pool_continuation("client", &result, None, ag, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved.thread_id, "thread");
        assert!(second
            .pool_continuation("other", &result, None, ag, None)
            .await
            .is_err());
        let b = shared(platform, "secondary");
        let mut bad = result.clone();
        bad["input"][0]["call_id"] = json!("call_wb_wrong");
        assert!(second
            .respond(owner.clone(), b.clone(), &bad, stop.clone(), false, None)
            .await
            .is_err());
        let completed = second
            .respond(owner.clone(), b.clone(), &result, stop.clone(), false, None)
            .await
            .unwrap();
        assert!(completed.to_string().contains("resumed from tool output"));
        assert!(!completed.to_string().contains("function_call"));
        second
            .delivery_guard("client", completed["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let fail = json!({"model":model,"previous_response_id":completed["id"],"input":"fail before output"});
        let failure = second
            .respond(owner.clone(), b.clone(), &fail, stop.clone(), false, None)
            .await
            .unwrap_err();
        assert_eq!(failure.code, "acp_pool_member_rejected");
        let saved = files.read().await.unwrap().unwrap();
        assert_eq!(saved.account_id, b.account_id);
        assert_eq!(saved.latest_response.as_deref(), completed["id"].as_str());
        second.shutdown().await;
        let third = registry(root.path());
        let follow = json!({"model":model,"previous_response_id":completed["id"],"input":"inspect pool replay"});
        let doc = third
            .respond(owner.clone(), a.clone(), &follow, stop.clone(), false, None)
            .await
            .unwrap();
        assert!(
            doc.to_string()
                .contains("prior context and one tool result"),
            "{doc}"
        );
        third
            .delivery_guard("client", doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let partial =
            json!({"model":model,"previous_response_id":doc["id"],"input":"fail after output"});
        let failure = third
            .respond(owner, a, &partial, stop.clone(), false, None)
            .await
            .unwrap_err();
        assert_ne!(failure.code, "acp_pool_member_rejected");
        third.shutdown().await;
    }
}

#[test]
fn acp_pool_never_retries_policy_denials_or_generation_limits() {
    for reason in ["refusal", "max_tokens", "max_turn_requests", "cancelled"] {
        let e = prompt_failure(&json!({"result":{"stopReason":reason}}), false);
        assert!(!pool::rejected(&e));
    }
    for status in [401, 429] {
        assert!(pool::rejected(&prompt_failure(
            &json!({"error":{"code":status}}),
            false
        )));
    }
}

#[tokio::test]
async fn acp_pool_http_retries_both_platforms_after_compaction_without_codex_id_mapping() {
    use super::super::super::server;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("identity.sqlite");
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        path.clone(),
        server::Options::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let model = format!("{platform}/fixture-model");
        let url = format!("http://{}/v1/responses", gateway.addr);
        let first = client
            .post(&url)
            .bearer_auth("fixture-key")
            .header("session-id", "shared-root")
            .header("thread-id", platform)
            .json(&json!({"model":model,"input":"first pool request"}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let compact = client
            .post(format!("{url}/compact"))
            .bearer_auth("fixture-key")
            .json(&json!({"model":model,"previous_response_id":first["id"],"input":[]}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let next = client.post(&url).bearer_auth("fixture-key")
            .json(&json!({"model":model,"previous_response_id":compact["id"],"input":"switch pool member"}))
            .send().await.unwrap().json::<Value>().await.unwrap();
        assert!(
            next.to_string().contains("continued on secondary"),
            "{next}"
        );
        let reply = client
            .post(&url)
            .bearer_auth("fixture-key")
            .json(&json!({"model":model,"previous_response_id":next["id"],"input":"next turn"}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert!(
            reply
                .to_string()
                .contains("early turn 2 after 1 compactions"),
            "{reply}"
        );
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM native_identity_v1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn acp_new_question_survives_a_retired_response_id_without_replaying_tools() {
    use super::super::super::server;
    let root = tempfile::tempdir().unwrap();
    let mut gateway = server::start("127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"), Default::default()).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let model = format!("{platform}/fixture-model");
        let send = |input: Value| client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key")
            .json(&json!({"model":model,"previous_response_id":"resp_wb_retired","input":input})).send();
        let doc = send(json!("beta-token probe handoff")).await.unwrap().error_for_status()
            .unwrap().json::<Value>().await.unwrap();
        assert_eq!(doc["output"][0]["content"][0]["text"], "loaded=0 history=beta-token");
        let receipt = json!([{"type":"function_call_output","call_id":"call_wb_retired","output":"done"}]);
        assert!(!send(receipt).await.unwrap().status().is_success());
    }
    gateway.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn acp_pool_reselection_has_its_own_timeout_and_preserves_lookup_errors() {
    use super::super::super::{
        contract::{Caller, Host, RequestReport, Route, RouteRequest, WorkbuddyDelegateSelection},
        server,
    };
    use futures_util::future::BoxFuture;

    struct RetryHost {
        fixture: TransportHost,
        lookups: Mutex<Vec<Vec<String>>>,
    }
    impl Host for RetryHost {
        fn antigravity_fixture(&self) -> bool { true }
        fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
            Box::pin(async move { Ok(Caller { id: key.into(), label: "Fixture".into() }) })
        }
        fn route<'a>(&'a self, caller: &'a Caller, request: RouteRequest)
            -> BoxFuture<'a, Result<Route, ServiceError>> {
            self.fixture.route(caller, request)
        }
        fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
            self.fixture.models(caller)
        }
        fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
            self.fixture.record(report)
        }
        fn workbuddy_delegate_route<'a>(
            &'a self, caller: &'a Caller, model: &'a str, pinned: Option<&'a str>,
            required: bool, effort: Option<&'a str>, excluded: &'a [String],
        ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
            Box::pin(async move {
                self.lookups.lock().unwrap().push(excluded.to_vec());
                if !excluded.is_empty() {
                    match caller.id.as_str() {
                        // The split quota notice takes 180 ms. The subsequent
                        // lookup fits in 300 ms even though their sum does not.
                        "slow" => tokio::time::sleep(Duration::from_millis(160)).await,
                        "timeout" => return std::future::pending().await,
                        "revoked" => return Err(error(401, "invalid_api_key", "Key disabled")),
                        "wrong-platform" => return self.fixture.workbuddy_delegate_route(
                            caller, "antigravity/fixture-model", None, false, effort, excluded,
                        ).await,
                        "exhausted" if excluded.len() == 2 => {
                            return Err(error(403, "workbuddy_acp_model_unavailable", "No members"));
                        }
                        _ => {}
                    }
                }
                self.fixture.workbuddy_delegate_route(caller, model, pinned, required, effort, excluded).await
            })
        }
    }

    let root = tempfile::tempdir().unwrap();
    let host = Arc::new(RetryHost { fixture: TransportHost(None), lookups: Mutex::default() });
    let mut gateway = server::start("127.0.0.1:0".parse().unwrap(), host.clone(),
        root.path().join("identity.sqlite"), Default::default()).await.unwrap();
    gateway.set_timeouts(Duration::from_secs(10), Duration::from_millis(300), Duration::from_secs(30));
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(12)).build().unwrap();
    for (case, platform, prompt, status, code) in [
        ("slow", "antigravity", "split notice", 200, ""),
        ("timeout", "workbuddy", "fallback fixture", 504, "workbuddy_grant_timeout"),
        ("revoked", "workbuddy", "fallback fixture", 401, "invalid_api_key"),
        ("wrong-platform", "workbuddy", "fallback fixture", 429, "acp_pool_member_rejected"),
        ("exhausted", "workbuddy", "fail before output", 429, "acp_pool_member_rejected"),
    ] {
        let response = client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth(case)
            .header("thread-id", case)
            .json(&json!({"model":format!("{platform}/fixture-model"),"input":prompt}))
            .send().await.unwrap();
        let actual = response.status().as_u16();
        let body: Value = response.json().await.unwrap();
        assert_eq!(actual, status, "{case}: {body}");
        if status == 200 {
            assert!(body.to_string().contains("early turn 1"), "{body}");
        } else {
            assert_eq!(body["error"]["code"], code, "{case}: {body}");
        }
        let first = format!("{platform}-oauth:fixture-account");
        let mut expected = vec![vec![], vec![first.clone()]];
        if case == "exhausted" {
            expected.push(vec![first, format!("{platform}-oauth:secondary")]);
        }
        assert_eq!(std::mem::take(&mut *host.lookups.lock().unwrap()), expected);
    }
    gateway.shutdown(Duration::from_secs(2)).await.unwrap();
}

#[tokio::test]
async fn acp_pool_holds_split_quota_notice_and_streams_only_the_replacement_reply() {
    use super::super::super::server;
    let warning = format!("{}22h23m5s.", antigravity_acp::INDIVIDUAL_QUOTA);
    assert_eq!(
        antigravity_acp::quota_notice(&warning)
            .unwrap()
            .retry_after
            .unwrap()
            .as_secs(),
        80585
    );
    assert!(antigravity_acp::quota_notice(&format!("Example: {warning}")).is_none());
    assert!(antigravity_acp::quota_notice(&format!("{warning} More text")).is_none());
    let root = tempfile::tempdir().unwrap();
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"),
        server::Options::default(),
    )
    .await
    .unwrap();
    let text = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap()
        .post(format!("http://{}/v1/responses", gateway.addr))
        .bearer_auth("fixture-key")
        .json(&json!({"model":"antigravity/fixture-model","input":"split notice","stream":true}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !text.contains("Individual quota") && !text.contains("upgrade your subscription"),
        "{text}"
    );
    assert!(
        text.contains("response.completed") && text.contains("early turn 1"),
        "{text}"
    );
    let events: Vec<Value> = text.lines().filter_map(|line| line.strip_prefix("data: "))
        .map(|line| serde_json::from_str(line).unwrap()).collect();
    let completed = &events.last().unwrap()["response"]["output"];
    let notice = &completed[0];
    assert!(protocol::switch_notice(notice), "{completed}");
    assert!(notice["content"][0]["text"].as_str().unwrap().contains("Antigravity"));
    assert_eq!(completed[1]["phase"], "final_answer");
    let closed: Vec<_> = events.iter().filter(|e| e["type"] == "response.output_item.done").collect();
    assert_eq!(closed.len(), 2);
    for (index,event) in closed.iter().enumerate() {
        assert_eq!(event["output_index"], index);
        assert_eq!(event["item"], completed[index]);
    }
    assert_eq!(protocol::input_items(&json!({"input":completed})).unwrap(), vec![completed[1].clone()]);
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

async fn committed(
    reg: &Arc<Registry>,
    owner: &Owner,
    config: LaunchConfig,
    body: Value,
    stop: &StopSignal,
) -> Value {
    let doc = reg
        .respond(owner.clone(), config, &body, stop.clone(), false, None)
        .await
        .unwrap();
    reg.delivery_guard(&owner.caller_id, doc["id"].as_str().unwrap())
        .unwrap()
        .commit()
        .await
        .unwrap();
    doc
}

fn text_turn(platform: &str, text: &str) -> Value {
    json!({"model":format!("{platform}/fixture-model"),"input":text})
}

#[tokio::test]
async fn acp_continues_by_thread_across_repeated_text_member_switch_and_restart() {
    for platform in ["workbuddy", "antigravity"] {
        let root = tempfile::tempdir().unwrap();
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "api".into(),
            thread_id: "text-only".into(),
        };
        let reg = registry(root.path());
        let mut a = shared(platform, "fixture-account");
        let body = text_turn(platform, "继续");
        a.turn_id = Some("first".into());
        let first = committed(&reg, &owner, a.clone(), body.clone(), &stop).await;
        a.turn_id = Some("second".into());
        let second = committed(&reg, &owner, a.clone(), body.clone(), &stop).await;
        assert_ne!(second["id"], first["id"]);
        assert_eq!(
            second["output"][0]["content"][0]["text"],
            "early turn 2 after 0 compactions"
        );
        assert_eq!(committed(&reg, &owner, a, body, &stop).await, second);

        let b = shared(platform, "secondary");
        let next = text_turn(platform, "alpha-token probe handoff");
        let switched = committed(&reg, &owner, b.clone(), next, &stop).await;
        assert_eq!(
            switched["output"][0]["content"][0]["text"],
            "loaded=2 history=alpha-token"
        );
        reg.shutdown().await;

        let reg = registry(root.path());
        let reply = committed(&reg, &owner, b, text_turn(platform, "next question"), &stop).await;
        assert_eq!(
            reply["output"][0]["content"][0]["text"],
            "early turn 4 after 0 compactions"
        );
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_continues_from_saved_history_if_the_native_session_is_unavailable() {
    for platform in ["workbuddy", "antigravity"] {
        for member in ["fixture-account", "no-resume"] {
            let root = tempfile::tempdir().unwrap();
            let (_keep, stop) = watch::channel(false);
            let stop = StopSignal(stop);
            let owner = Owner {
                caller_id: "api".into(),
                thread_id: "missing-session".into(),
            };
            let reg = registry(root.path());
            let source = shared(platform, member);
            let body = text_turn(platform, "alpha-token probe handoff");
            let first = committed(&reg, &owner, source.clone(), body, &stop).await;
            let files = reg.session_files(&owner, platform == "antigravity");
            reg.shutdown().await;
            let profile = files.profile_root(pool::profile_id(&source));
            if member == "fixture-account" {
                std::fs::remove_file(profile.join("profile/fixture-session.json")).unwrap();
            }

            let reg = registry(root.path());
            let mut next = text_turn(platform, "beta-token probe handoff");
            next["previous_response_id"] = first["id"].clone();
            let reply = committed(&reg, &owner, source, next, &stop).await;
            assert_eq!(
                reply["output"][0]["content"][0]["text"],
                "loaded=0 history=alpha-token,beta-token"
            );
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn acp_continues_local_thread_after_gateway_checkpoint_cleanup() {
    for platform in ["workbuddy", "antigravity"] {
        let root = tempfile::tempdir().unwrap();
        let thread = uuid::Uuid::new_v4().to_string();
        let profile =
            LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
        let owner = Owner {
            caller_id: profile.scope().to_owned(),
            thread_id: thread.clone(),
        };
        let mut source = shared(platform, "fixture-account");
        source.shared_pool = false;
        source.local = Some(profile.clone());
        let reg = registry(root.path());
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        profile.seed_rollout(
            &thread,
            &[
                json!({"type":"message","role":"user","content":"alpha-token probe handoff"}),
                json!({"type":"message","role":"assistant","content":"reply"}),
            ],
        );
        let mut body = text_turn(platform, "beta-token probe handoff");
        body["previous_response_id"] = json!("resp_wb_cleaned");
        let reply = committed(&reg, &owner, source.clone(), body.clone(), &stop).await;
        assert_eq!(
            reply["output"][0]["content"][0]["text"],
            "loaded=0 history=alpha-token,beta-token"
        );
        body["input"] = json!("another question");
        let next = committed(&reg, &owner, source.clone(), body.clone(), &stop).await;
        assert_eq!(next["output"][0]["content"][0]["text"], "early turn 2 after 0 compactions");
        body["input"] = json!([{"type":"function_call_output","call_id":"call_wb_stale","output":"done"}]);
        assert!(reg
            .respond(owner, source, &body, stop, false, None)
            .await
            .is_err());
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_confirmed_history_survives_interruption_before_a_pool_switch() {
    for (from, to) in [("workbuddy", "antigravity"), ("antigravity", "workbuddy")] {
        let root = tempfile::tempdir().unwrap();
        let (_keep, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let owner = Owner { caller_id: "api".into(), thread_id: "prior-chat".into() };
        let reg = registry(root.path());
        let mut source = shared(from, "fixture-account");
        source.turn_id = Some("first".into());
        let first = committed(&reg, &owner, source.clone(), text_turn(from, "alpha-token probe handoff"), &stop).await;
        source.turn_id = Some("cancelled".into());
        let mut cancelled = text_turn(from, "fixture cancelled");
        cancelled["previous_response_id"] = first["id"].clone();
        let failure = reg.respond(owner.clone(), source, &cancelled, stop.clone(), false, None).await.unwrap_err();
        assert_eq!(failure.code, "acp_prompt_cancelled");
        reg.shutdown().await;
        let reg = registry(root.path());
        let mut target = shared(to, "secondary");
        target.turn_id = Some("continue".into());
        let mut next = text_turn(to, "beta-token probe handoff");
        next["previous_response_id"] = first["id"].clone();
        let reply = committed(&reg, &owner, target, next, &stop).await;
        assert_eq!(reply["output"][0]["content"][0]["text"], "loaded=0 history=alpha-token,beta-token");
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_continues_on_another_platform_after_cancellation_only_for_a_new_turn() {
    for (from, to) in [("workbuddy", "antigravity"), ("antigravity", "workbuddy")] {
        let root = tempfile::tempdir().unwrap();
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "api".into(),
            thread_id: "cancelled".into(),
        };
        let reg = registry(root.path());
        let mut source = shared(from, "fixture-account");
        source.turn_id = Some("cancelled-turn".into());
        let mut target = shared(to, "secondary");
        target.turn_id = source.turn_id.clone();
        let cancelled = text_turn(from, "fixture cancelled");
        let err = reg
            .respond(owner.clone(), source, &cancelled, stop.clone(), false, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "acp_prompt_cancelled");
        let retry = text_turn(to, "fixture cancelled");
        let err = reg
            .respond(
                owner.clone(),
                target.clone(),
                &retry,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, format!("{to}_acp_turn_interrupted"));

        target.turn_id = Some("new-turn".into());
        let next = text_turn(to, "beta-token probe handoff");
        let reply = committed(&reg, &owner, target, next, &stop).await;
        assert_eq!(
            reply["output"][0]["content"][0]["text"],
            "loaded=0 history=beta-token"
        );
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_cross_platform_rehydrates_only_missing_turns_and_recovers_deleted_profiles() {
    let root = tempfile::tempdir().unwrap();
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let owner = Owner {
        caller_id: "api".into(),
        thread_id: "switch".into(),
    };
    let a = shared("workbuddy", "fixture-account");
    let b = shared("antigravity", "secondary");
    let reg = registry(root.path());
    let started = committed(
        &reg,
        &owner,
        a.clone(),
        json!({"model":"workbuddy/fixture-model","input":"alpha-token probe handoff"}),
        &stop,
    )
    .await;
    let next = committed(
        &reg,
        &owner,
        b.clone(),
        json!({
        "model":"antigravity/fixture-model", "previous_response_id":started["id"],
        "input":"beta-token probe handoff"}),
        &stop,
    )
    .await;
    assert_eq!(
        next["output"][0]["content"][0]["text"],
        "loaded=0 history=alpha-token,beta-token"
    );
    reg.shutdown().await;
    let reg = registry(root.path());
    let back = json!({"model":"workbuddy/fixture-model","previous_response_id":next["id"],"input":"gamma-token probe handoff"});
    let resume = reg
        .pool_continuation("api", &back, None, false, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resume.preferred.as_deref(), Some(a.account_id.as_str()));
    let doc = committed(&reg, &owner, a, back, &stop).await;
    // The reply to beta mentions alpha, but its original user turn is already loaded.
    assert_eq!(
        doc["output"][0]["content"][0]["text"],
        "loaded=1 history=beta-token,gamma-token"
    );
    let files = reg.session_files(&owner, false);
    reg.shutdown().await;
    std::fs::remove_dir_all(files.profile_root("secondary")).unwrap();
    let reg = registry(root.path());
    let result = committed(
        &reg,
        &owner,
        b,
        json!({"model":"antigravity/fixture-model","previous_response_id":doc["id"],
        "input":"probe handoff"}),
        &stop,
    )
    .await;
    assert_eq!(
        result["output"][0]["content"][0]["text"],
        "loaded=0 history=alpha-token,beta-token,gamma-token"
    );
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_local_manual_and_service_switch_share_verified_profile_without_transcript_copy() {
    let root = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    std::fs::create_dir(root.path().join("home")).unwrap();
    let profile = LocalProfile::fixture(
        root.path().join("home"),
        root.path().join("native"),
        &thread,
    );
    let owner = Owner {
        caller_id: profile.scope().to_owned(),
        thread_id: thread.clone(),
    };
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let mut a = shared("workbuddy", "fixture-account");
    a.local = Some(profile.clone());
    a.shared_pool = false;
    let mut b = shared("antigravity", "secondary");
    b.local = Some(profile.clone());
    let reg = registry(&root.path().join("dedicated"));
    let user = json!({"type":"message","role":"user","content":"alpha-token probe handoff"});
    let started = committed(
        &reg,
        &owner,
        a.clone(),
        json!({"model":"workbuddy/fixture-model","input":[user]}),
        &stop,
    )
    .await;
    let files = reg.files_for(&owner, false, Some(&profile)).await.unwrap();
    assert!(files.read().await.unwrap().unwrap().pool_history.is_none());
    assert!(!files.dir.join("compaction.key").exists());
    reg.shutdown().await;
    profile.seed_rollout(&thread, &[user.clone(), started["output"][0].clone()]);
    let reg = registry(&root.path().join("shared"));
    let tools = json!([{"type":"tool_search","execution":"client",
        "parameters":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}}]);
    let next = committed(
        &reg,
        &owner,
        b,
        json!({"model":"antigravity/fixture-model","previous_response_id":started["id"],
        "tools":tools,"input":"beta-token probe handoff"}),
        &stop,
    )
    .await;
    assert_eq!(
        next["output"][0]["content"][0]["text"],
        "loaded=0 history=alpha-token,beta-token"
    );
    assert!(files.read().await.unwrap().unwrap().pool_history.is_none());
    reg.shutdown().await;
    let reg = registry(&root.path().join("dedicated"));
    let doc = committed(&reg,&owner,a, json!({"model":"workbuddy/fixture-model","tools":tools,"input":[
        user,started["output"][0],{"role":"user","content":"beta-token probe handoff"},next["output"][0],
        {"role":"user","content":"gamma-token probe handoff"}]}),&stop).await;
    assert_eq!(doc["output"][0]["content"][0]["text"], "loaded=1 history=beta-token,gamma-token");
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_handoff_after_native_restart_uses_verified_history_before_the_in_memory_tail() {
    let root = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let profile = LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
    let owner = Owner { caller_id: profile.scope().to_owned(), thread_id: thread.clone() };
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let mut source = shared("workbuddy", "fixture-account");
    source.shared_pool = false;
    source.local = Some(profile.clone());
    let mut target = shared("antigravity", "secondary");
    target.local = Some(profile.clone());
    let reg = registry(root.path());
    let first = text_turn("workbuddy", "alpha-token probe handoff");
    let a = committed(&reg, &owner, source.clone(), first.clone(), &stop).await;
    reg.shutdown().await;

    let reg = registry(root.path());
    let second = text_turn("workbuddy", "beta-token probe handoff");
    let b = committed(&reg, &owner, source, second.clone(), &stop).await;
    assert_eq!(b["output"][0]["content"][0]["text"], "loaded=1 history=beta-token");
    profile.seed_rollout(&thread, &[
        json!({"type":"message","role":"user","content":first["input"]}), a["output"][0].clone(),
        json!({"type":"message","role":"user","content":second["input"]}), b["output"][0].clone(),
    ]);
    let third = text_turn("antigravity", "gamma-token probe handoff");
    let c = committed(&reg, &owner, target, third, &stop).await;
    assert_eq!(c["output"][0]["content"][0]["text"], "loaded=0 history=alpha-token,beta-token,gamma-token");
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_same_profile_switch_retires_the_other_listener_before_reusing_a_session() {
    let root = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let profile =
        LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
    let owner = Owner {
        caller_id: profile.scope().to_owned(),
        thread_id: thread.clone(),
    };
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let direct = registry(&root.path().join("direct"));
    let service = registry(&root.path().join("service"));
    let mut a = shared("workbuddy", "fixture-account");
    a.local = Some(profile.clone());
    a.shared_pool = false;
    let mut b = shared("antigravity", "secondary");
    b.local = Some(profile.clone());
    {
        let pending = direct.start_pool_turn(&owner, true, stop.clone()).await.unwrap();
        let waiting = service.start_pool_turn(&owner, true, stop.clone());
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(Duration::from_millis(20), &mut waiting).await.is_err());
        drop(pending);
        tokio::time::timeout(Duration::from_secs(1), waiting).await.unwrap().unwrap();
    }
    let first = committed(
        &direct,
        &owner,
        a.clone(),
        json!({"model":"workbuddy/fixture-model",
        "input":"alpha-token probe handoff"}),
        &stop,
    )
    .await;
    let old = pool::attached(&owner).unwrap();
    let next = committed(
        &service,
        &owner,
        b,
        json!({"model":"antigravity/fixture-model",
        "previous_response_id":first["id"],"input":"beta-token probe handoff"}),
        &stop,
    )
    .await;
    assert!(*old.cancel.borrow());
    let other = pool::attached(&owner).unwrap();
    assert_ne!(old.id, other.id);
    let back = committed(
        &direct,
        &owner,
        a,
        json!({"model":"workbuddy/fixture-model",
        "previous_response_id":next["id"],"input":"gamma-token probe handoff"}),
        &stop,
    )
    .await;
    assert!(*other.cancel.borrow());
    assert_eq!(
        back["output"][0]["content"][0]["text"],
        "loaded=1 history=beta-token,gamma-token"
    );
    direct.shutdown().await;
    service.shutdown().await;
    assert!(pool::attached(&owner).is_none());
}

#[tokio::test]
async fn acp_cross_platform_receipts_validate_before_retiring_the_working_actor() {
    let root = tempfile::tempdir().unwrap();
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let reg = registry(root.path());
    let owner = Owner {
        caller_id: "client".into(),
        thread_id: "receipt".into(),
    };
    let a = shared("workbuddy", "fixture-account");
    let b = shared("antigravity", "secondary");
    let tools = json!([{"type":"function","name":"exec_command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}}]);
    let start = committed(
        &reg,
        &owner,
        a,
        json!({"model":"workbuddy/fixture-model","tools":tools,
        "input":"use a tool"}),
        &stop,
    )
    .await;
    let call = start["output"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["type"] == "function_call")
        .unwrap();
    let mut receipt = json!({"model":"antigravity/fixture-model","tools":tools,"previous_response_id":start["id"],
        "input":[{"type":"function_call_output","call_id":"call_wb_stale","output":"done"}]});
    let original = owner_entry(&reg.index.lock().unwrap(), &owner).unwrap();
    assert!(reg
        .respond(
            owner.clone(),
            b.clone(),
            &receipt,
            stop.clone(),
            false,
            None
        )
        .await
        .is_err());
    assert!(!*original.cancel.borrow());
    receipt["input"][0]["call_id"] = call["call_id"].clone();
    receipt["input"][0]["output"] = json!("fixture command exited with exit code 1");
    let finished = committed(&reg, &owner, b, receipt, &stop).await;
    assert!(finished.to_string().contains("resumed from tool output"));
    assert!(!finished.to_string().contains("function_call"));
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_manual_rejection_preserves_the_previous_commit_without_selecting_a_peer() {
    let root = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let profile =
        LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
    let owner = Owner {
        caller_id: profile.scope().to_owned(),
        thread_id: thread.clone(),
    };
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let reg = registry(root.path());
    let mut direct = shared("workbuddy", "fixture-account");
    direct.local = Some(profile.clone());
    direct.shared_pool = false;
    let first = committed(
        &reg,
        &owner,
        direct.clone(),
        json!({"model":"workbuddy/fixture-model","input":"alpha-token probe handoff"}),
        &stop,
    )
    .await;
    let rejected = reg
        .respond(
            owner.clone(),
            direct,
            &json!({"model":"workbuddy/fixture-model",
        "input":"fail before output","previous_response_id":first["id"]}),
            stop.clone(),
            false,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(rejected.status, 429);
    assert_ne!(rejected.code, "acp_pool_member_rejected");
    let saved = reg
        .files_for(&owner, false, Some(&profile))
        .await
        .unwrap()
        .read()
        .await
        .unwrap()
        .unwrap();
    assert!(!saved.incomplete);
    assert_eq!(saved.account_id, "workbuddy-oauth:fixture-account");
    assert_eq!(saved.latest_response.as_deref(), first["id"].as_str());
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_switch_after_inline_compaction_uses_the_new_summary_and_drops_old_cursors() {
    let root = tempfile::tempdir().unwrap();
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let reg = registry(root.path());
    let owner = Owner {
        caller_id: "api".into(),
        thread_id: "rewritten".into(),
    };
    let a = shared("workbuddy", "fixture-account");
    let b = shared("antigravity", "secondary");
    let first = committed(
        &reg,
        &owner,
        a.clone(),
        json!({"model":"workbuddy/fixture-model",
        "input":"report filling window"}),
        &stop,
    )
    .await;
    committed(
        &reg,
        &owner,
        b,
        json!({"model":"antigravity/fixture-model","previous_response_id":first["id"],
        "input":"second request"}),
        &stop,
    )
    .await;
    let after = committed(
        &reg,
        &owner,
        a,
        json!({"model":"workbuddy/fixture-model","input":[
            {"role":"user","content":"report filling window"},
            {"role":"user","content":"Fixture goal remembered. The command already completed."},
            {"role":"user","content":"continue after first summary"}
        ]}),
        &stop,
    )
    .await;
    assert_eq!(
        after["output"][0]["content"][0]["text"],
        "verified compacted history"
    );
    let state = reg
        .session_files(&owner, false)
        .read()
        .await
        .unwrap()
        .unwrap();
    assert!(state.cursors.is_empty());
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_continues_when_local_history_is_missing_or_has_the_same_reply_on_another_branch() {
    for (from, to) in [("workbuddy", "antigravity"), ("antigravity", "workbuddy")] {
        for (restart, missing_file) in [(false, true), (true, true), (true, false)] {
            let root = tempfile::tempdir().unwrap();
            let thread = uuid::Uuid::new_v4().to_string();
            let profile =
                LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
            let owner = Owner {
                caller_id: profile.scope().to_owned(),
                thread_id: thread.clone(),
            };
            let (_keep, stop) = watch::channel(false);
            let stop = StopSignal(stop);
            let mut direct = shared(from, "fixture-account");
            direct.local = Some(profile.clone());
            direct.shared_pool = false;
            let mut other = shared(to, "secondary");
            other.local = Some(profile.clone());
            let mut reg = registry(root.path());
            let body = text_turn(from, "alpha-token probe handoff");
            let first = committed(&reg, &owner, direct, body, &stop).await;
            if restart {
                reg.shutdown().await;
                reg = registry(root.path());
            }
            // The reply alone cannot identify a branch. A different user
            // prompt followed by that exact reply must never be imported.
            let prompt = if missing_file {
                "alpha-token probe handoff"
            } else {
                "gamma-token probe handoff"
            };
            profile.seed_rollout(
                &thread,
                &[
                    json!({"type":"message","role":"user","content":prompt}),
                    first["output"][0].clone(),
                ],
            );
            if missing_file {
                // Keep the index pointing at a missing rollout.
                std::fs::remove_dir_all(root.path().join("sessions")).unwrap();
            }
            let mut next = text_turn(to, "beta-token probe handoff");
            next["previous_response_id"] = first["id"].clone();
            let reply = committed(&reg, &owner, other, next, &stop).await;
            let expected = if restart {
                "loaded=0 history=beta-token"
            } else {
                "loaded=0 history=alpha-token,beta-token"
            };
            assert_eq!(reply["output"][0]["content"][0]["text"], expected);
            reg.shutdown().await;
        }
    }
}

#[test]
fn acp_aborted_antigravity_launch_clears_only_ephemeral_credentials() {
    let root = tempfile::tempdir().unwrap();
    let files = SessionFiles::new(root.path(), "client", "thread");
    let account = config().antigravity_source.unwrap();
    let profile = files.profile_root(&account.id).join("profile");
    let token = profile.join("antigravity-acp/acp_token.json");
    let oauth = profile.join("antigravity-acp/antigravity-oauth-token");
    let mcp = profile.join("config/mcp_config.json");
    let prepare = || {
        prepare_antigravity_process(
            &account,
            vec![json!({"name":"lookup_probe"})],
            None,
            Some(files.clone()),
            root.path().join("nonexistent-fixture-cli"),
            true,
        )
    };
    // A configuration failure after the OAuth write must also clear the files.
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(profile.join("config"), "not a directory").unwrap();
    assert!(prepare().is_err());
    assert!(!token.exists() && !oauth.exists());
    std::fs::remove_file(profile.join("config")).unwrap();
    let mut launch = prepare().unwrap();
    assert!(token.is_file() && oauth.is_file() && mcp.is_file());
    let history = profile.join("antigravity-acp/saved-session");
    std::fs::write(&history, "history").unwrap();
    assert!(launch.command.spawn().is_err());
    drop(launch);
    assert!(!token.exists() && !oauth.exists() && !mcp.exists());
    assert!(history.exists());
}

#[tokio::test]
async fn conversation_choice_acp_selection_overrides_only_the_previous_member_and_never_rotates() {
    use super::super::super::{identity::thread_choice, server};
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("identity.sqlite");
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        path.clone(),
        server::Options::default(),
    )
    .await
    .unwrap();
    let mut db = rusqlite::Connection::open(path).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap();
    for platform in ["workbuddy", "antigravity"] {
        let thread = uuid::Uuid::new_v4().to_string();
        let model = format!("{platform}/fixture-model");
        let send = |body: Value| {
            client
                .post(format!("http://{}/v1/responses", gateway.addr))
                .bearer_auth("fixture-key")
                .header("thread-id", &thread)
                .header("session-id", &thread)
                .json(&body)
                .send()
        };
        let first: Value = send(json!({"model":model,"input":"first pool request"}))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let select = |conn: &mut rusqlite::Connection, revision, id| {
            thread_choice::set(
                conn,
                "fixture-key",
                &thread,
                revision,
                Some(&format!("{platform}-oauth:{id}")),
            )
            .unwrap()
            .unwrap()
        };
        select(&mut db, 0, "fixture-account");
        let next =
            json!({"model":model,"previous_response_id":first["id"],"input":"switch pool member"});
        let blocked = send(next.clone()).await.unwrap();
        assert_eq!(
            blocked.status(),
            429,
            "{platform} {}",
            blocked.text().await.unwrap()
        );
        select(&mut db, 1, "secondary");
        let reply: Value = send(next).await.unwrap().json().await.unwrap();
        assert!(
            reply.to_string().contains("continued on secondary"),
            "{platform} {reply}"
        );
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn switch_notice_verified_api_retry_uses_only_its_footer_until_first_output() {
    use super::super::super::{acp_activity, contract::Host, lifecycle};
    let temp = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let home = temp.path().join("desktop");
    let profile = LocalProfile::fixture(home.clone(), temp.path().join("native"), &thread);
    let mut ui = acp_activity::Subscription::new(&home);
    let host = Arc::new(TransportHost(None));
    let caller = host.authorize("fixture-key").await.unwrap();
    let model = "workbuddy/fixture-model";
    let mut route = host.workbuddy_delegate_route(&caller, model, None, false, None, &[])
        .await.unwrap().unwrap().route;
    let (_keep, stop) = watch::channel(false);
    let mut tracker = lifecycle::RequestTracker::new(
        Default::default(), host, StopSignal(stop), None,
    );
    tracker.context("POST", "/v1/responses", &Default::default(), false);
    tracker.desktop_switches(Some(&profile));
    tracker.authorized(&caller, model);
    tracker.routed(&caller, &route, model);
    tracker.begin_attempt("http");
    assert_eq!(ui.snapshot(), json!({}));
    tracker.attempt_error(&error(429, "usage_limit_reached", "quota"));
    route.account_id = "secondary".into();
    tracker.routed(&caller, &route, model);
    tracker.begin_attempt("http");
    assert_eq!(ui.snapshot()[&thread]["phase"], "quota");
    assert!(tracker.switch_notice().await.is_none());
    tracker.first_response();
    assert_eq!(ui.snapshot(), json!({}));
    assert!(tracker.switch_notice().await.is_none());
    tracker.complete_local().await;
}

#[tokio::test]
async fn acp_platform_switch_keeps_progress_out_of_transcript_and_accepts_follow_up() {
    use super::super::super::server;
    let temp = tempfile::tempdir().unwrap();
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        temp.path().join("identity.sqlite"),
        Default::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap();
    let send = |body: Value| {
        client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key")
            .header("thread-id", "platform-progress")
            .json(&body)
            .send()
    };
    let a = json!({"role":"user","content":"alpha-token probe handoff"});
    let first: Value = send(json!({"model":"workbuddy/fixture-model","input":[a]}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let b = json!({"role":"user","content":"beta-token probe handoff"});
    let mut input = vec![a, first["output"][0].clone(), b];
    let text = send(json!({"model":"antigravity/fixture-model","stream":true,"input":input}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!text.contains("msg_cockpit_switch_"));
    assert!(!text.contains("cockpit_switch"));
    let events: Vec<Value> = text
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let output = events.last().unwrap()["response"]["output"]
        .as_array()
        .unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(
        output[0]["content"][0]["text"],
        "loaded=0 history=alpha-token,beta-token"
    );
    input.extend_from_slice(output);
    input.push(json!({"role":"user","content":"gamma-token probe handoff"}));
    let reply: Value = send(json!({"model":"antigravity/fixture-model","input":input}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        reply["output"][0]["content"][0]["text"],
        "loaded=1 history=gamma-token"
    );
    assert!(reply["metadata"]["cockpit_switch"].is_null());
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

const SUMMARY_PREFIX: &str = "Another language model started to solve this problem and produced a summary of its thinking process. You also have access to the state of the tools that were used by that language model. Use this to build on the work that has already been done and avoid duplicating work. Here is the summary produced by the other language model, use the information in this summary to assist with your own analysis:\n";

fn pending_request(platform: &str) -> Value {
    json!({"model":format!("{platform}/fixture-model"),
        "input":[{"role":"user","content":"check the project and use a tool"}],
        "tools":[{"type":"function","name":"exec_command",
            "parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}}]})
}

#[test]
fn acp_turn_context_can_follow_the_user_but_never_hides_a_receipt_or_answer() {
    let user = json!({"role":"user","content":"continue"});
    let context = json!({"role":"developer","content":"command finished"});
    let system = json!({"type":"message","role":"system","content":"environment"});
    let delta = [system.clone(), user.clone(), context.clone(), system.clone()];
    assert!(protocol::user_delta(&delta));
    assert!(continuation::independent_message(&delta));
    assert!(protocol::recovery_turn(&delta).is_none());
    assert!(!protocol::fresh_user_turn(&[context.clone(), system.clone()]));
    for boundary in [
        json!({"role":"assistant","content":"complete"}),
        json!({"type":"function_call","name":"exec_command","call_id":"a","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"a","output":"done"}),
        json!({"type":"custom_tool_call_output","call_id":"a","output":"done"}),
        json!({"type":"tool_search_output","call_id":"a","tools":[]}),
        json!({"role":"developer","call_id":"a","content":"context"}),
    ] {
        let items = [user.clone(), boundary, context.clone()];
        assert!(!protocol::fresh_user_turn(&items));
        assert!(!continuation::independent_message(&items));
    }
    let receipt = json!({"type":"function_call_output","call_id":"a","output":"done"});
    let queued = [receipt, user.clone(), context.clone()];
    assert!(!continuation::independent_message(&queued));
    let full = [user, system, json!({"role":"user","content":SUMMARY_PREFIX}), context];
    let (prior, current) = protocol::recovery_turn(&full).unwrap();
    assert_eq!(prior, &full[..1]);
    assert_eq!(current, &full[1..]);
    assert!(acp_prompt::is_replacement(&full));
}

#[tokio::test]
async fn acp_inline_mid_turn_summary_is_text_only_and_can_continue_after_tool_results() {
    use super::super::super::server;
    let root = tempfile::tempdir().unwrap();
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(), Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"), Default::default(),
    ).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    for platform in ["workbuddy","antigravity"] {
        for empty in [false,true] {
            let thread = uuid::Uuid::new_v4().to_string();
            let turn = uuid::Uuid::new_v4().to_string();
            let send = |body: Value, kind: &str| client.post(format!("http://{}/v1/responses",gateway.addr))
                .bearer_auth("fixture-key")
                .header("thread-id",&thread)
                .header("x-codex-turn-metadata", json!({"request_kind":kind,"thread_id":thread,"turn_id":turn}).to_string())
                .json(&body).send();
            let body = pending_request(platform);
            let start: Value = send(body.clone(),"turn").await.unwrap().error_for_status().unwrap().json().await.unwrap();
            let mut history = body["input"].as_array().unwrap().clone();
            let output = start["output"].as_array().unwrap();
            history.extend_from_slice(output);
            let call = output.iter().find(|v|v["type"]=="function_call").unwrap();
            history.push(json!({"type":"function_call_output","call_id":call["call_id"],"output":"fixture command exited with exit code 1"}));
            history.push(json!({"role":"user","content":if empty {"compaction fixture return empty"} else {"compaction fixture summarize"}}));
            let text = send(json!({"model":body["model"],"stream":true,"tools":[],"input":history}),"compaction")
                .await.unwrap().text().await.unwrap();
            let events: Vec<Value> = text.lines().filter_map(|l|l.strip_prefix("data: "))
                .map(|l|serde_json::from_str(l).unwrap()).collect();
            assert!(!events.is_empty(), "{platform} {text}");
            let completed = &events.last().unwrap()["response"];
            let items = completed["output"].as_array().unwrap();
            assert_eq!(items.len(),1,"{text}");
            assert_eq!(items[0]["type"],"message","{text}");
            let summary = items[0]["content"][0]["text"].as_str().unwrap();
            assert!(summary.contains(if empty {"fixture command exited with exit code 1"} else {"preserved the receipt"}),"{platform} {summary}");
            assert!(!events.iter().any(|event|event["item"]["type"]=="function_call"));
            let mut next = body.clone();
            next["input"].as_array_mut().unwrap().push(json!({"role":"user","content":format!("{SUMMARY_PREFIX}{summary}")}));
            // Codex can report a completed command after inserting the summary.
            if !empty {
                next["input"].as_array_mut().unwrap().push(json!({"type":"message","role":"developer",
                    "content":[{"type":"input_text","text":"<command_sessions>exited; poll to collect 70375</command_sessions>"}]}));
            }
            let reply = send(next,"turn").await.unwrap().text().await.unwrap();
            let doc:Value=serde_json::from_str(&reply).unwrap();
            assert_eq!(doc["output"][0]["type"],"message","{reply}");
            if !empty {
                assert_eq!(doc["output"][0]["content"][0]["text"], "received summary and session update", "{reply}");
            }
            assert!(!reply.contains("\"type\":\"function_call\""),"{reply}");
        }
    }
    gateway.shutdown(Duration::from_secs(4)).await.unwrap();
}

#[tokio::test]
async fn acp_rebases_an_old_empty_summary_or_new_steering_without_replaying_pending_calls() {
    for platform in ["workbuddy","antigravity"] {
        for (shared_pool,restart,summary) in [(false,false,true),(true,true,true),(true,false,false),(false,true,false)] {
            let temp = tempfile::tempdir().unwrap();
            let mut reg = registry(temp.path());
            let (_keep,signal) = watch::channel(false);
            let stop = StopSignal(signal);
            let mut source = platform_config(platform);
            source.turn_id = Some("original-turn".into());
            source.shared_pool = shared_pool;
            let owner = Owner{caller_id:"client".into(),thread_id:"current".into()};
            let mut body = pending_request(platform);
            let first = committed(&reg,&owner,source.clone(),body.clone(),&stop).await;
            assert!(first["output"].as_array().unwrap().iter().any(|v|v["type"]=="function_call"));
            if restart {
                reg.shutdown().await;
                reg = registry(temp.path());
            }
            if summary {
                body["input"].as_array_mut().unwrap().push(json!({"role":"user","content":SUMMARY_PREFIX}));
                body["input"].as_array_mut().unwrap().push(json!({"role":"developer","content":"command ended"}));
            } else {
                body["input"] = json!("continue the review without running additional commands");
            }
            let reply = committed(&reg,&owner,source,body,&stop).await;
            assert_eq!(reply["output"].as_array().unwrap().len(),1);
            assert_eq!(reply["output"][0]["type"],"message");
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn acp_concurrent_identical_tool_prompts_share_one_response_until_delivery() {
    for platform in ["workbuddy","antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_keep,signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let owner = Owner{caller_id:"client".into(),thread_id:"current".into()};
        let body = pending_request(platform);
        let (one,two) = tokio::join!(
            reg.respond(owner.clone(),source.clone(),&body,stop.clone(),false,None),
            reg.respond(owner.clone(),source.clone(),&body,stop.clone(),false,None),
        );
        let one = one.unwrap();
        assert_eq!(one,two.unwrap());
        assert_eq!(one["output"].as_array().unwrap().iter().filter(|item|item["type"]=="function_call").count(),1);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_inline_compaction_recovers_trimmed_history_without_executing_old_tools() {
    for platform in ["workbuddy", "antigravity"] {
        let root = tempfile::tempdir().unwrap();
        let (_keep, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner { caller_id: "api".into(), thread_id: "trimmed-history".into() };
        let reg = registry(root.path());
        let mut config = shared(platform, "fixture-account");
        let first = committed(&reg, &owner, config.clone(), pending_request(platform), &stop).await;
        let call = first["output"].as_array().unwrap().iter().find(|v| v["type"] == "function_call").unwrap();
        config.inline_summary = true;
        let body = json!({"model":format!("{platform}/fixture-model"), "tools":[], "tool_choice":"none",
            "input":[{"role":"user","content":"shortened initial goal"}, call,
                {"type":"function_call_output","call_id":call["call_id"],"output":"PRIVATE".repeat(6000)},
                {"role":"user","content":"CONTEXT CHECKPOINT COMPACTION"}]});
        let summary = committed(&reg, &owner, config, body, &stop).await;
        let out = summary["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["type"], "message");
        assert!(!out[0].to_string().contains("PRIVATE"));
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_removed_member_releases_the_choice_and_transfers_the_same_thread() {
    use super::super::super::{
        contract::{Caller, Host, RequestReport, Route, RouteRequest, WorkbuddyDelegateSelection},
        identity::thread_choice, server,
    };
    use futures_util::future::BoxFuture;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Pool {
        fixture: TransportHost,
        removed: AtomicBool,
    }
    impl Host for Pool {
        fn antigravity_fixture(&self) -> bool { true }
        fn authorize<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
            self.fixture.authorize(key)
        }
        fn route<'a>(&'a self, caller: &'a Caller, request: RouteRequest) -> BoxFuture<'a, Result<Route, ServiceError>> {
            self.fixture.route(caller, request)
        }
        fn models<'a>(&'a self, caller: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
            self.fixture.models(caller)
        }
        fn record(&self, report: RequestReport) -> BoxFuture<'_, ()> {
            self.fixture.record(report)
        }
        fn thread_choice_removed<'a>(&'a self, _: &'a Caller, account: &'a str) -> BoxFuture<'a, Result<bool, ServiceError>> {
            Box::pin(async move { Ok(self.removed.load(Ordering::SeqCst) && account.ends_with(":fixture-account")) })
        }
        fn workbuddy_delegate_route<'a>(
            &'a self, caller: &'a Caller, model: &'a str, pinned: Option<&'a str>,
            required: bool, effort: Option<&'a str>, excluded: &'a [String],
        ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
            Box::pin(async move {
                assert!(excluded.is_empty(), "should select an eligible account on the first attempt");
                let removed = self.removed.load(Ordering::SeqCst);
                if removed && required {
                    return Err(error(403, "antigravity_acp_model_unavailable", "No active member"));
                }
                if !removed { assert!(required); }
                let first = format!("{}-oauth:fixture-account", model.split('/').next().unwrap());
                let retired = [first];
                self.fixture.workbuddy_delegate_route(caller, model, pinned, required, effort,
                    if removed { &retired } else { excluded }).await
            })
        }
    }
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("identity.sqlite");
    let pool = Arc::new(Pool { fixture: TransportHost(None), removed: AtomicBool::new(false) });
    let mut gateway = server::start("127.0.0.1:0".parse().unwrap(), pool.clone(), path.clone(), Default::default()).await.unwrap();
    let mut db = rusqlite::Connection::open(path).unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    for platform in ["antigravity", "workbuddy"] {
        let thread = uuid::Uuid::new_v4().to_string();
        let model = format!("{platform}/fixture-model");
        pool.removed.store(false, Ordering::SeqCst);
        thread_choice::set(&mut db, "fixture-key", &thread, 0, Some(&format!("{platform}-oauth:fixture-account"))).unwrap().unwrap();
        let send = |input: &str| client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key").header("thread-id", &thread).header("session-id", &thread)
            .json(&json!({"model":model, "input":input})).send();
        let first = send("first pool request").await.unwrap().error_for_status().unwrap();
        let _: Value = first.json().await.unwrap();
        pool.removed.store(true, Ordering::SeqCst);
        let reply = send("switch pool member").await.unwrap();
        let status = reply.status();
        let text = reply.text().await.unwrap();
        assert_eq!(status, 200, "{platform} {text}");
        assert!(text.contains("continued on secondary"), "{platform} {text}");
        let saved = thread_choice::read(&db, "fixture-key", &thread).unwrap();
        assert_eq!((saved.account, saved.revision), (None, 2));
    }
    // An explicit choice waiting for capacity must not use a stale grant.
    let settings = serde_json::from_value(json!({
        "enabled":true,"port":1401,"apiKey":"fixture-key","accountIds":[],
        "maxAccountConcurrency":1,"accountConcurrencyWaitMs":8000,"createdAt":1,"updatedAt":1
    })).unwrap();
    gateway.set_acp_limits(&settings);
    pool.removed.store(false, Ordering::SeqCst);
    let mut send = |thread:String| {
        thread_choice::set(&mut db, "fixture-key", &thread, 0, Some("workbuddy-oauth:fixture-account")).unwrap().unwrap();
        client.post(format!("http://{}/v1/responses", gateway.addr)).bearer_auth("fixture-key")
            .header("thread-id",thread).json(&json!({"model":"workbuddy/fixture-model","input":"acp idle probe quiet"})).send()
    };
    let first = tokio::spawn(send(uuid::Uuid::new_v4().to_string()));
    tokio::time::timeout(Duration::from_secs(4), async {
        while gateway.acp_status(false).executing == 0 { tokio::time::sleep(Duration::from_millis(10)).await; }
    }).await.unwrap();
    let queued = tokio::spawn(send(uuid::Uuid::new_v4().to_string()));
    tokio::time::timeout(Duration::from_secs(4), async {
        while gateway.acp_status(false).waiting == 0 { tokio::time::sleep(Duration::from_millis(10)).await; }
    }).await.unwrap();
    pool.removed.store(true, Ordering::SeqCst);
    assert!(first.await.unwrap().unwrap().status().is_success());
    assert_eq!(queued.await.unwrap().unwrap().status().as_u16(), 403);
    assert_eq!(gateway.acp_status(false).executing, 0);
    assert_eq!(gateway.acp_status(false).waiting, 0);
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn antigravity_executor_model_failure_is_not_published_as_an_answer() {
    use super::super::super::server;
    let root = tempfile::tempdir().unwrap();
    let mut gateway = server::start("127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)), root.path().join("identity.sqlite"), Default::default()).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(12)).build().unwrap();
    for (prompt, stream, success) in [
        ("executor fixture", false, false),
        ("executor fixture", true, false),
        ("executor fixture example", true, true),
    ] {
        let response = client.post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth("fixture-key")
            .header("thread-id", uuid::Uuid::new_v4().to_string())
            .json(&json!({"model":"antigravity/fixture-model","input":prompt,"stream":stream}))
            .send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        if success {
            assert!(status.is_success() && text.contains("response.completed") && text.contains("This is an example."), "{text}");
        } else {
            assert!(status.as_u16() == 502 || (stream && text.contains("response.failed")), "{status}: {text}");
            assert!(text.contains("antigravity_model_not_found"), "{text}");
            assert!(!text.contains("response.completed") && !text.contains("response.output_text.delta"), "{text}");
        }
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}
