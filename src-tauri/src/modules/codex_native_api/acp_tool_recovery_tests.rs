use super::*;

fn exec_tools() -> Value {
    let tools: Value = serde_json::from_str(include_str!(
        "workbuddy_delegate_codex_0172_tools.fixture.json"
    ))
    .unwrap();
    json!([tools[0]])
}

#[test]
fn acp_accepts_one_json_object_string_for_permission_and_execution() {
    let catalog = ToolCatalog::from_tools(Some(&exec_tools())).unwrap();
    let alias = catalog.delegate_definitions()[0]["id"].clone();
    let input = json!({"cmd":"fixture only","timeout_ms":5000});
    let mut params = json!({"toolId":alias,"input":input.to_string()});
    assert!(catalog.validate_permission(&ToolCatalog::default(), &mut Default::default(), &json!({"toolCall":{
        "_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":params
    }})));
    let discovered = ToolCatalog::default();
    let mcp = catalog.route_call(&params, "call_1", &discovered, true).unwrap();
    assert!(catalog.valid_mcp_permission(alias.as_str().unwrap(), &params["input"]));
    params["sessionId"] = json!("fixture-session");
    params["toolCallId"] = json!("fixture-step");
    let item = catalog.route_call(&params, "call_1", &discovered, false).unwrap();
    assert_eq!(item, mcp);
    assert_eq!(item["name"], "exec_command");
    assert_eq!(
        serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(),
        json!({"cmd":"fixture only","yield_time_ms":5000})
    );
}

#[test]
fn acp_only_strips_undeclared_tool_summary_on_mcp() {
    let mut tools = exec_tools();
    let catalog = ToolCatalog::from_tools(Some(&tools)).unwrap();
    let alias = catalog.mcp_definitions()[0]["name"].as_str().unwrap().to_owned();
    let input = json!({"cmd":"fixture only","toolSummary":"fixture summary"});
    let params = json!({"toolId":alias,"input":input.to_string()});
    let discovered = ToolCatalog::default();
    assert!(antigravity_acp::valid_permission(&catalog, &ToolCatalog::default(), &json!({"toolCall":{
        "kind":"other","title":format!("Run mcp_cockpit_{alias}"),"rawInput":params["input"]
    }})));
    let item = catalog.route_call(&params, "call_1", &discovered, true).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(),
        json!({"cmd":"fixture only"})
    );
    assert!(!catalog.validate_permission(&ToolCatalog::default(), &mut Default::default(), &json!({"toolCall":{
        "_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":params
    }})));
    assert!(catalog.route_call(&params, "call_1", &discovered, false).is_err());

    tools[0]["parameters"]["properties"]["toolSummary"] = json!({"type":"string"});
    let declared = ToolCatalog::from_tools(Some(&tools)).unwrap();
    for mcp in [true, false] {
        let item = declared.route_call(&params, "call_1", &discovered, mcp).unwrap();
        assert_eq!(serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(), input);
    }
}

#[test]
fn acp_rejects_invalid_encoded_inputs_before_execution() {
    let catalog = ToolCatalog::from_tools(Some(&exec_tools())).unwrap();
    let alias = catalog.delegate_definitions()[0]["id"].clone();
    let valid = json!({"cmd":"fixture only"}).to_string();
    for params in [
        json!({"toolId":alias,"input":"{"}),
        json!({"toolId":alias,"input":"[]"}),
        json!({"toolId":alias,"input":"null"}),
        json!({"toolId":alias,"input":json!(valid).to_string()}),
        json!({"toolId":alias,"input":json!({"cmd":"fixture","sandbox_permissions":"bad"}).to_string()}),
        json!({"toolId":"undeclared","input":valid}),
    ] {
        assert!(!catalog.validate_permission(&ToolCatalog::default(), &mut Default::default(), &json!({"toolCall":{
            "_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":params
        }})));
        assert!(!catalog.valid_mcp_permission(params["toolId"].as_str().unwrap(), &params["input"]));
        for mcp in [true, false] {
            assert!(catalog.route_call(&params, "call_1", &ToolCatalog::default(), mcp).is_err());
        }
    }
}

#[test]
fn acp_preserves_custom_tool_text_and_bounds_decoded_objects() {
    let catalog = ToolCatalog::from_tools(Some(&json!([
        {"type":"custom","name":"fixture_text"}
    ]))).unwrap();
    let alias = catalog.delegate_definitions()[0]["id"].clone();
    let text = r#"{"keep":"as text"}"#;
    let params = json!({"toolId":alias,"input":json!({"input":text}).to_string()});
    let discovered = ToolCatalog::default();
    let deep = (0..50).fold(Value::Null, |value, _| json!({"nested":value}));
    let too_deep = json!({"toolId":alias,"input":deep.to_string()});
    for mcp in [true, false] {
        let item = catalog.route_call(&params, "call_1", &discovered, mcp).unwrap();
        assert_eq!(item["type"], "custom_tool_call");
        assert_eq!(item["input"], text);
        let error = catalog.route_call(&too_deep, "call_1", &discovered, mcp).unwrap_err();
        assert_eq!(error.code, "acp_delegate_limit");
        assert!(error.message.contains("depth=49 (maximum 48)"));
    }
}

#[test]
fn acp_both_permission_paths_use_the_arguments_codex_will_receive() {
    let catalog = ToolCatalog::from_tools(Some(&exec_tools())).unwrap();
    let alias = catalog.delegate_definitions()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let input =
        json!({"cmd":"fixture only","yield_time_ms":60000,"timeout_ms":120000,"workdir":"/tmp"});
    let params = json!({"toolId":alias,"input":input});
    assert!(catalog.validate_permission(&ToolCatalog::default(), &mut Default::default(), &json!({"toolCall":{
        "_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":params
    }})));
    assert!(antigravity_acp::valid_permission(
        &catalog,
        &ToolCatalog::default(),
        &json!({"toolCall":{
            "kind":"other","title":format!("Run mcp_cockpit_{alias}"),"rawInput":input
        }})
    ));
    let item = catalog.call_item(&params, "call_1").unwrap();
    let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(
        args,
        json!({"cmd":"fixture only","yield_time_ms":60000,"workdir":"/tmp"})
    );
    let only_timeout = json!({"toolId":alias,"input":{"cmd":"fixture only","timeout_ms":5000}});
    let item = catalog.call_item(&only_timeout, "call_2").unwrap();
    let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(args, json!({"cmd":"fixture only","yield_time_ms":5000}));
    let mut declared = exec_tools();
    declared[0]["parameters"]["properties"]["timeout_ms"] = json!({"type":"integer"});
    let native = ToolCatalog::from_tools(Some(&declared)).unwrap();
    let item = native.call_item(&params, "call_3").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(),
        input
    );
    let bad =
        json!({"toolId":alias,"input":{"cmd":"fixture only","sandbox_permissions":"invalid"}});
    assert!(catalog.call_item(&bad, "call_4").is_err());
}

#[tokio::test]
async fn acp_bad_tool_arguments_are_correctable_then_interrupted_results_continue_once() {
    for platform in ["workbuddy", "antigravity"] {
        let workspace = tempfile::tempdir().unwrap();
        let service = registry(workspace.path());
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "key".into(),
            thread_id: "correct".into(),
        };
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let tools = exec_tools();
        let user = json!({"role":"user","content":"correct bad tools then use a tool and interrupt after tool"});
        let body = json!({"model":model,"input":[user],"tools":tools});
        let doc = service
            .respond(
                owner.clone(),
                source.clone(),
                &body,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap();
        service
            .delivery_guard("key", doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let call = doc["output"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["type"] == "function_call")
            .unwrap();
        let args: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args, json!({"cmd":"fixture only","yield_time_ms":60000}));
        let mut input = vec![user];
        input.extend(doc["output"].as_array().unwrap().clone());
        input.push(json!({"type":"function_call_output","call_id":call["call_id"],"output":"fixture command exited with exit code 1"}));
        input.push(json!({"role":"developer","content":"<command_sessions>123: exited</command_sessions>"}));
        let result = json!({"model":model,"input":input,"tools":tools});
        let answer = service
            .respond(
                owner.clone(),
                source.clone(),
                &result,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap();
        assert_eq!(answer["output"].as_array().unwrap().len(), 1);
        assert_eq!(
            answer["output"][0]["content"][0]["text"],
            "resumed from tool output"
        );
        service
            .delivery_guard("key", answer["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let retry = service
            .respond(
                owner.clone(),
                source.clone(),
                &result,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap();
        assert_eq!(retry, answer);
        input.extend(answer["output"].as_array().unwrap().clone());
        input.push(json!({"role":"user","content":"next question"}));
        let next = service
            .respond(
                owner,
                source,
                &json!({"model":model,"input":input,"tools":tools}),
                stop,
                false,
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            next["output"][0]["content"][0]["text"],
            "early turn 2 after 0 compactions"
        );
        service.shutdown().await;
    }
}

#[tokio::test]
async fn acp_restart_accepts_only_the_pending_tool_result_for_this_session() {
    for platform in ["workbuddy", "antigravity"] {
        let workspace = tempfile::tempdir().unwrap();
        let service = registry(workspace.path());
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "key".into(),
            thread_id: "pending".into(),
        };
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let tools = exec_tools();
        let body = json!({"model":model,"input":"use a tool","tools":tools});
        let doc = service
            .respond(
                owner.clone(),
                source.clone(),
                &body,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap();
        service
            .delivery_guard("key", doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        service.shutdown().await;
        let service = registry(workspace.path());
        let result = json!({"model":model,"previous_response_id":doc["id"],"tools":tools,"input":[
            {"type":"function_call_output","call_id":doc["output"][1]["call_id"],"output":"fixture command exited with exit code 1"}
        ]});
        let mut unrelated = result.clone();
        unrelated["input"][0]["call_id"] = json!("call_wb_different");
        assert!(service
            .respond(
                owner.clone(),
                source.clone(),
                &unrelated,
                stop.clone(),
                false,
                None
            )
            .await
            .is_err());
        let mut changed = source.clone();
        changed.account_id = "different".into();
        assert!(service
            .respond(owner.clone(), changed, &result, stop.clone(), false, None)
            .await
            .is_err());
        assert!(service
            .continuation_for_owner(&owner, &result, platform == "antigravity", None)
            .await
            .unwrap()
            .is_some());
        let answer = service
            .respond(
                owner.clone(),
                source.clone(),
                &result,
                stop.clone(),
                false,
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            answer["output"][0]["content"][0]["text"],
            "resumed from tool output"
        );
        service
            .delivery_guard("key", answer["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let retry = service
            .respond(owner, source, &result, stop, false, None)
            .await
            .unwrap();
        assert_eq!(retry, answer);
        service.shutdown().await;
    }
}

#[tokio::test]
async fn acp_reports_the_original_stop_reason_without_credentials() {
    for platform in ["workbuddy", "antigravity"] {
        let workspace = tempfile::tempdir().unwrap();
        let service = registry(workspace.path());
        let (_running, stop) = watch::channel(false);
        let owner = Owner {
            caller_id: "key".into(),
            thread_id: "refusal".into(),
        };
        let body = json!({"model":format!("{platform}/fixture-model"),"input":"fixture refusal"});
        let error = service
            .respond(
                owner,
                platform_config(platform),
                &body,
                StopSignal(stop),
                false,
                None,
            )
            .await
            .unwrap_err();
        assert!(
            error.message.contains("refusal") && error.message.contains("fixture denied"),
            "{error:?}"
        );
        assert!(!error.message.contains("fixture-private-value"));
        service.shutdown().await;
    }
}

#[tokio::test]
async fn acp_stream_reports_terminal_stops_without_triggering_another_turn() {
    let workspace = tempfile::tempdir().unwrap();
    let mut gateway = super::super::super::server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        workspace.path().join("identity.sqlite"),
        super::super::super::server::Options::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    for platform in ["workbuddy", "antigravity"] {
        for (reason, code) in [
            ("refusal", "acp_prompt_refused"),
            ("cancelled", "acp_prompt_cancelled"),
        ] {
            let stream = client.post(format!("http://{}/v1/responses",gateway.addr)).bearer_auth("fixture-key")
                .header("thread-id",format!("{platform}-{reason}"))
                .json(&json!({"model":format!("{platform}/fixture-model"),"input":format!("fixture {reason}"),"stream":true}))
                .send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
            assert!(!stream.contains("fixture-private-value"));
            let events: Vec<Value> = stream
                .lines()
                .filter_map(|line| line.strip_prefix("data: "))
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            let end = events.last().unwrap();
            assert_eq!(end["type"], "response.failed");
            assert_eq!(end["response"]["error"]["code"], code);
            assert_eq!(end["response"]["id"], events[0]["response"]["id"]);
        }
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[test]
fn acp_interrupted_receipt_requires_matching_results_even_with_runtime_notes() {
    let result = json!({"type":"function_call_output","call_id":"call_wb_1","output":"done"});
    let note =
        json!({"role":"developer","content":"<command_sessions>1: exited</command_sessions>"});
    let checkpoint = Checkpoint {
        workspace_owner: None,
        cursors: vec![], capsule_owner: None,
        pool_history: None,
        context: Default::default(),
        account_id: "fixture".into(),
        model: "fixture".into(),
        source_generation: "fixture".into(),
        session_id: "fixture".into(),
        latest_response: Some("resp_wb_1".into()),
        incomplete: true,
        active_turn: None,
        history: vec![
            json!("prefix"),
            history_item(&semantic(&result)),
            history_item(&semantic(&note)),
        ],
        tool_step: Some(ToolStep {
            history_len: 1,
            calls: vec!["call_wb_1".into()],
        }),
    };
    let mut request = json!({"previous_response_id":"resp_wb_1","input":[result,note]});
    assert!(validate_checkpoint(&checkpoint, &request, false)
        .unwrap()
        .is_some());
    request["input"].as_array_mut().unwrap().push(json!({"role":"user","content":"continue here"}));
    assert!(validate_checkpoint(&checkpoint, &request, false).unwrap().is_some());
    request["input"][1]["content"] = json!("changed runtime note");
    assert!(validate_checkpoint(&checkpoint, &request, false).is_err());
    request["input"][1] = note;
    request["input"][0]["output"] = json!("different");
    assert!(validate_checkpoint(&checkpoint, &request, false).is_err());
    request["input"].as_array_mut().unwrap().pop();
    assert!(validate_checkpoint(&checkpoint, &request, false).is_err());
    request["input"][0] = result;
    request["previous_response_id"] = json!("resp_wb_not_current");
    assert!(validate_checkpoint(&checkpoint, &request, false).is_err());
}

#[test]
fn acp_discovery_is_scoped_and_cannot_override_a_declared_schema() {
    let search = json!({"type":"tool_search","execution":"client"});
    let catalog = ToolCatalog::from_tools(Some(&json!([search]))).unwrap();
    let mut discovered = ToolCatalog::default();
    let mut declaration = json!({"type":"function","name":"spawn_agent","namespace":"multi_agent_v1",
        "parameters":{"type":"object","properties":{"message":{"type":"string"}},
        "required":["message"],"additionalProperties":false}});
    let mut changed = Default::default();
    let page = discovered
        .accept_discovery(&json!([declaration]), &mut changed)
        .unwrap();
    assert_eq!(
        catalog.delegate_updates(&discovered, changed),
        page["tools"].as_array().unwrap().clone()
    );
    let mut repeated = Default::default();
    discovered
        .accept_discovery(&json!([declaration]), &mut repeated)
        .unwrap();
    assert!(repeated.is_empty());
    let alias = page["tools"][0]["id"].as_str().unwrap();
    let check = |base: &ToolCatalog, session: &ToolCatalog, input: Value, allowed: bool| {
        let params = json!({"toolId":alias,"input":input});
        let wb = json!({"toolCall":{"_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":params}});
        let ag = json!({"toolCall":{"kind":"other","title":format!("Run mcp_cockpit_{alias}"),"rawInput":input}});
        assert_eq!(base.validate_permission(session, &mut Default::default(), &wb), allowed);
        assert_eq!(
            antigravity_acp::valid_permission(base, session, &ag),
            allowed
        );
        for mcp in [true, false] {
            assert_eq!(
                base.route_call(&params, "test", session, mcp).is_ok(),
                allowed
            );
        }
    };
    let input = json!({"message":"fixture"});
    check(&catalog, &discovered, json!(input.to_string()), true);
    check(&catalog, &discovered, json!({"message":7}), false);
    check(&catalog, &ToolCatalog::default(), input.clone(), false);
    check(&ToolCatalog::default(), &discovered, input.clone(), false);

    declaration["parameters"]["properties"]["message"]["type"] = json!("integer");
    let declared = ToolCatalog::from_tools(Some(&json!([search, declaration]))).unwrap();
    check(&declared, &discovered, input.clone(), false);
    check(&declared, &discovered, json!({"message":7}), true);
    let definitions = declared.session_mcp_definitions(&discovered);
    assert_eq!(definitions.iter().filter(|t| t["name"] == alias).count(), 1);
    let invoke = definitions
        .iter()
        .find(|t| t["title"] == "call_discovered_tool")
        .unwrap();
    let wrapped = json!({"toolId":invoke["name"],"input":{"toolId":alias,"input":input}});
    assert!(declared
        .route_call(&wrapped, "test", &discovered, true)
        .is_err());
    assert!(catalog
        .route_call(&wrapped, "test", &discovered, true)
        .is_ok());
    let mut matching = wrapped;
    matching["input"]["input"]["message"] = json!(7);
    assert!(declared
        .route_call(&matching, "test", &discovered, true)
        .is_ok());
}

#[test]
fn workbuddy_spawn_options_follow_the_matching_input_once() {
    let catalog = ToolCatalog::from_tools(Some(&json!([{
        "type":"function","namespace":"multi_agent_v1","name":"spawn_agent",
        "parameters":{"type":"object","properties":{"message":{"type":"string"},
            "model":{"type":"string"},"reasoning_effort":{"type":"string"}},
            "required":["message"],"additionalProperties":false}
    }])))
    .unwrap();
    let alias = catalog.delegate_definitions()[0]["id"].clone();
    let mut pending = protocol::SpawnOptions::default();
    let permit = |pending: &mut protocol::SpawnOptions, mut raw: Value| {
        raw["toolId"] = alias.clone();
        catalog.validate_permission(
            &ToolCatalog::default(),
            pending,
            &json!({
                "toolCall":{"_meta":{"codebuddy.ai/toolName":"DelegateTool"},"rawInput":raw}
            }),
        )
    };
    let callback =
        |message: &str| json!({"toolId":alias,"input":{"message":message},"timeout":30000});
    for bad in [
        json!({"input":{"message":"a","model":"one"},"model":"two"}),
        json!({"input":{"message":"a"},"model":7}),
        json!({"input":{"message":"a"},"extra":true}),
    ] {
        assert!(!permit(&mut pending, bad));
    }
    assert!(permit(
        &mut pending,
        json!({"input":{"message":"a"},"model":"first"})
    ));
    assert!(permit(
        &mut pending,
        json!({"input":json!({"message":"b"}).to_string(),
        "model":"second","reasoning_effort":"high"})
    ));
    assert_eq!(
        pending.restore(&callback("b")).unwrap()["input"],
        json!({"message":"b","model":"second","reasoning_effort":"high"})
    );
    assert_eq!(
        pending.restore(&callback("a")).unwrap()["input"]["model"],
        "first"
    );
    assert_eq!(
        pending.restore(&callback("a")).unwrap()["input"],
        json!({"message":"a"})
    );

    assert!(permit(
        &mut pending,
        json!({"input":{"message":"same"},"model":"one"})
    ));
    assert!(permit(
        &mut pending,
        json!({"input":{"message":"same"},"model":"two"})
    ));
    for _ in 0..2 {
        assert_eq!(
            pending.restore(&callback("same")).unwrap_err().code,
            "workbuddy_delegate_invalid"
        );
    }
    assert!(permit(
        &mut pending,
        json!({"input":{"message":"same","model":"explicit"}})
    ));
    let direct = json!({"toolId":alias,"input":{"message":"same","model":"explicit"}});
    assert_eq!(pending.restore(&direct).unwrap().as_ref(), &direct);
}
