use super::*;

#[test]
fn acp_same_turn_agent_steering_requires_a_verified_append() {
    let mut source = config();
    source.turn_id = Some("same-turn".into());
    let agent = |text: &str| {
        json!({"type":"agent_message","author":"root","recipient":"worker",
        "content":[{"type":"input_text","text":text}]})
    };
    let mut body = json!({"model":"antigravity/fixture-model","input":[
        {"role":"user","content":"prior task"},
        {"type":"function_call","call_id":"a","name":"exec_command","arguments":"{}"},
        {"type":"function_call_output","call_id":"a","output":"complete"},
        {"role":"assistant","content":"done"},
        agent("start")
    ]});
    let items = protocol::input_items(&body).unwrap();
    let mut saved = Checkpoint {
        workspace_owner: None,
        cursors: vec![],
        capsule_owner: None,
        pool_history: None,
        context: Default::default(),
        account_id: source.account_id.clone(),
        model: source.model.clone(),
        source_generation: source.source_generation.clone(),
        session_id: "fixture".into(),
        latest_response: None,
        incomplete: true,
        active_turn: Some(ActiveTurn {
            id: source.turn_id.clone(),
            user_digest: digest(&semantic(&items[4])),
            occurrences: 1,
        }),
        history: items.iter().map(|v| history_item(&semantic(v))).collect(),
        tool_step: None,
    };
    let accepts = |saved: &Checkpoint, body: &Value| {
        let items = protocol::input_items(body).unwrap();
        continuation::appended_agent_message(saved, &items, body, &source)
    };
    assert!(!accepts(&saved, &body));

    // A restored tool result can already be part of the interrupted history.
    let mut after_tool = body.clone();
    after_tool["input"].as_array_mut().unwrap().extend([
        json!({"type":"function_call","call_id":"b","name":"view_image","arguments":"{}"}),
        json!({"type":"function_call_output","call_id":"b","output":"image result"}),
        json!({"type":"reasoning","summary":[]}),
        agent("steer"),
    ]);
    let receipt_items = protocol::input_items(&after_tool).unwrap();
    let mut restored = saved.clone();
    assert!(!accepts(&restored, &after_tool));
    restored
        .history
        .extend(receipt_items[5..7].iter().map(|v| history_item(&semantic(v))));
    assert!(!continuation::independent_message(&receipt_items));
    assert!(accepts(&restored, &after_tool));
    let (_, prompt) = protocol::recovery_turn(&receipt_items).unwrap();
    assert_eq!(protocol::user_prompt(prompt).unwrap(), "steer");
    assert!(protocol::tool_results(prompt).unwrap().is_empty());
    let mut changed = after_tool.clone();
    changed["input"][6]["output"] = json!("different");
    assert!(!accepts(&restored, &changed));
    after_tool["input"].as_array_mut().unwrap().remove(6);
    assert!(!accepts(&restored, &after_tool));

    body["input"].as_array_mut().unwrap().extend([
        agent("steer"),
        json!({"role":"developer","content":"runtime update"}),
    ]);
    assert!(accepts(&saved, &body));
    let items = protocol::input_items(&body).unwrap();
    let (_, active) = protocol::recovery_turn(&items).unwrap();
    assert_eq!(protocol::user_prompt(active).unwrap(), "steer");
    for replacement in [
        agent("start"),
        agent("prior task"),
        agent("  "),
        json!({"role":"user","content":"steer"}),
        json!({"type":"function_call_output","call_id":"a","output":"complete"}),
    ] {
        let mut retry = body.clone();
        retry["input"][5] = replacement;
        assert!(!accepts(&saved, &retry));
    }
    let mut changed = body.clone();
    changed["input"][2]["output"] = json!("different");
    assert!(!accepts(&saved, &changed));
    let mut extra = body.clone();
    extra["input"]
        .as_array_mut()
        .unwrap()
        .insert(5, agent("extra"));
    assert!(!accepts(&saved, &extra));
    assert!(!accepts(&saved, &json!({"input":[agent("steer")]})));
    let mut referenced = body.clone();
    referenced["previous_response_id"] = json!("resp_wb_old");
    assert!(!accepts(&saved, &referenced));
    saved.source_generation.push('x');
    assert!(!accepts(&saved, &body));
    saved.source_generation.pop();
    saved.tool_step = Some(ToolStep {
        history_len: 5,
        calls: vec!["pending".into()],
    });
    assert!(!accepts(&saved, &body));
    saved.tool_step = None;
    saved.history.push(history_item(&semantic(&items[5])));
    assert!(!accepts(&saved, &body));
}

#[tokio::test]
async fn antigravity_accepts_one_appended_agent_message_after_cancellation() {
    let workspace = tempfile::tempdir().unwrap();
    let service = registry(workspace.path());
    let (_stop, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let owner = Owner {
        caller_id: "key".into(),
        thread_id: "steering".into(),
    };
    let mut source = config();
    source.turn_id = Some("same-turn".into());
    let agent = |text: &str| {
        json!({"type":"agent_message","author":"root","recipient":"worker",
        "content":[{"type":"input_text","text":text}]})
    };
    let mut request =
        json!({"model":"antigravity/fixture-model","input":[agent("wait for cancellation")]});
    let task = tokio::spawn({
        let (service, owner, source, request, stop) = (
            service.clone(),
            owner.clone(),
            source.clone(),
            request.clone(),
            stop.clone(),
        );
        async move {
            service
                .respond(owner, source, &request, stop, false, None)
                .await
        }
    });
    let files = service.session_files(&owner, true);
    tokio::time::timeout(Duration::from_secs(10), async {
        while !files.read().await.unwrap().is_some_and(|s| s.incomplete) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let send = |body: Value| {
        let (service, owner, source, stop) =
            (service.clone(), owner.clone(), source.clone(), stop.clone());
        async move {
            tokio::time::timeout(
                Duration::from_secs(10),
                service.respond(owner, source, &body, stop, false, None),
            )
            .await
            .unwrap()
        }
    };
    assert_eq!(
        send(request.clone()).await.unwrap_err().code,
        "antigravity_acp_turn_interrupted"
    );
    request["input"]
        .as_array_mut()
        .unwrap()
        .push(agent("continue here"));
    let reply = send(request.clone()).await.unwrap();
    assert_eq!(
        reply["output"][0]["content"][0]["text"],
        "early turn 1 after 0 compactions"
    );
    service
        .delivery_guard(&owner.caller_id, reply["id"].as_str().unwrap())
        .unwrap()
        .commit()
        .await
        .unwrap();
    assert_eq!(send(request).await.unwrap()["id"], reply["id"]);
    service.shutdown().await;
}

pub(super) fn tools() -> Value {
    json!([
        {"type":"function","name":"update_plan","parameters":{"type":"object","properties":{"plan":{"type":"array"}},"required":["plan"]}},
        {"type":"function","name":"exec_command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}},
        {"type":"tool_search","execution":"client","parameters":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}},
        {"type":"web_search","external_web_access":true}
    ])
}

async fn exchange(
    reg: &Arc<Registry>,
    source: &LaunchConfig,
    body: &Value,
    stop: &StopSignal,
) -> Value {
    let owner = Owner {
        caller_id: "key".into(),
        thread_id: "protocol".into(),
    };
    let doc = tokio::time::timeout(
        Duration::from_secs(10),
        reg.respond(owner, source.clone(), body, stop.clone(), false, None),
    )
    .await
    .unwrap()
    .unwrap();
    reg.delivery_guard("key", doc["id"].as_str().unwrap())
        .unwrap()
        .commit()
        .await
        .unwrap();
    doc
}

#[tokio::test]
async fn acp_accounting_books_each_tool_once_and_preserves_public_inference() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        source.turn_id = Some("accounting-turn".into());
        let model = format!("{platform}/fixture-model");
        let mut body = json!({"model":model,"input":"accounting handoff fixture","tools":tools()});
        let mut total = 0;
        for expected in [12, 17, 21] {
            let mut doc = exchange(&reg, &source, &body, &stop).await;
            let id = doc["id"].as_str().unwrap().to_owned();
            assert_eq!(exchange(&reg, &source, &body, &stop).await, doc);
            let usage = crate::modules::codex_native_api::acp_usage::split_response_usage(&mut doc);
            assert!(reg.claim_accounting("another-key", &id, usage.clone()).is_err());
            let charge = reg.claim_accounting("key", &id, usage.clone()).unwrap().unwrap();
            assert_eq!(charge["total_tokens"], expected);
            assert!(reg.claim_accounting("key", &id, usage).unwrap().is_none());
            total += charge["total_tokens"].as_u64().unwrap();
            if expected == 21 {
                assert_eq!(doc["usage"]["input_tokens"], 18);
                assert_eq!(doc["usage"]["total_tokens"], 21);
            } else {
                assert!(doc.get("usage").is_none());
                body = json!({"model":model,"previous_response_id":id,"tools":tools(),"input":[
                    {"type":"function_call_output","call_id":doc["output"][0]["call_id"],"output":"ok"}
                ]});
            }
        }
        assert_eq!(total, 50);
        reg.shutdown().await;
    }
}

#[test]
fn acp_interrupted_usage_is_captured_when_the_pending_request_is_dropped() {
    use std::future::Future;
    use std::task::{Context, Waker};

    let (cancel, _) = watch::channel(false);
    let (outgoing, _) = mpsc::channel(1);
    let actor = Arc::new(Actor {
        standalone_cli: None,
        core: Mutex::new(Core::default()),
        notify: Notify::new(),
        outgoing,
        cancel,
        entry: Weak::new(),
        registry: Weak::new(),
        cleanup: Notify::new(),
        profile_dir: PathBuf::new(),
        antigravity: true,
        published: false.into(),
        cleaned: false.into(),
    });
    let mut ledger = Vec::new();
    let mut capture = |usage| ledger.push(usage);
    let update = json!({"messageId":"step","used":5000,"usage":{"inputTokens":13,"outputTokens":2}});
    actor.core.lock().unwrap().usage_updates.observe(&update);
    // next_document has already moved the terminal usage into its lease while
    // continue_turn is still doing post-document work. Keep a distinct older
    // value in the legacy slot so this proves the lease is preferred.
    {
        let mut core = actor.core.lock().unwrap();
        core.usage = Some(json!({"input_tokens":13,"output_tokens":2,"total_tokens":15}));
        core.pending_usage =
            Some(json!({"input_tokens":99,"output_tokens":1,"total_tokens":100}));
    }

    // A successful tool handoff leaves the prompt open. A rejected receipt
    // or a duplicate must also leave the measurements with the live actor.
    drop(InterruptedUsage { actor: Some(actor.clone()), capture: &mut capture });
    drop(InterruptedUsage { actor: None, capture: &mut capture });

    // Mirror the nested delivery and request futures. No code after the
    // pending await can run when a streaming client disconnects.
    let mut request = Box::pin(async {
        let mut guard = InterruptedUsage { actor: None, capture: &mut capture };
        async {
            let _cancel = RequestCancellation { cancel: actor.cancel.clone(), armed: true };
            guard.actor = Some(actor.clone());
            actor.core.lock().unwrap().usage_updates.observe(&update);
            std::future::pending::<()>().await;
        }.await;
        guard.actor = None;
    });
    assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    drop(request);
    assert!(*actor.cancel.borrow());
    // A second cleanup cannot book the same counters again.
    drop(InterruptedUsage { actor: Some(actor), capture: &mut capture });
    assert_eq!(ledger, vec![json!({"input_tokens":112,"output_tokens":3,"total_tokens":115})]);
}

#[tokio::test]
async fn acp_runtime_identity_follows_selected_model_and_compaction() {
    for (platform, label) in [("workbuddy", "WorkBuddy"), ("antigravity", "Antigravity")] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        let mut body = json!({"model":format!("{platform}/fixture-model"),"input":"inspect runtime identity"});
        let first = exchange(&reg, &source, &body, &stop).await;
        let note = first["output"][0]["content"][0]["text"].as_str().unwrap();
        assert!(note.contains(&format!("{label} ACP")));
        assert_eq!(note.matches("\"fixture-model\"").count(), 1);
        assert!(!note.contains("fixture-account"));

        body["previous_response_id"] = first["id"].clone();
        let next = exchange(&reg, &source, &body, &stop).await;
        assert_eq!(next["output"][0]["content"][0]["text"], "no runtime info");

        source.model = "fixture-second".into();
        body["model"] = json!(format!("{platform}/fixture-second"));
        body["previous_response_id"] = next["id"].clone();
        let changed = exchange(&reg, &source, &body, &stop).await;
        let updated = &changed["output"][0]["content"][0]["text"];
        assert_eq!(*updated, note.replace("fixture-model", "fixture-second"));

        let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
        let compact = reg.respond(owner, source.clone(), &json!({"model":body["model"],"input":[]}),
            stop.clone(), true, None).await.unwrap();
        let resumed = exchange(&reg, &source, &json!({"model":body["model"],"input":[
            compact["output"][0], {"role":"user","content":"inspect runtime identity"}
        ]}), &stop).await;
        assert_eq!(resumed["output"][0]["content"][0]["text"], *updated);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_context_is_thread_scoped_and_native_compaction_keeps_client_history() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let reg = registry(temp.path());
        let first = json!({"role":"user","content":"report filling window"});
        let doc = exchange(&reg, &source, &json!({"model":model,"input":[first]}), &stop).await;
        let gauge = reg.context("key", "protocol").unwrap();
        assert_eq!(gauge["context"]["usedTokens"], 9200);
        assert_eq!(gauge["context"]["maxTokens"], 10000);
        assert_eq!(gauge["context"]["estimated"], false);
        assert!(reg.context("other", "protocol").is_none());
        assert!(reg.context("key", "other").is_none());
        assert!(doc["usage"]["total_tokens"].is_null());
        reg.shutdown().await;

        let reg = registry(temp.path());
        let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
        assert_eq!(reg.saved_context(owner, platform == "antigravity", None).await, Some(gauge));
        let next = json!({"model":model,"input":[first, doc["output"][0], {"role":"user","content":"continue"}]});
        let doc = exchange(&reg, &source, &next, &stop).await;
        assert_eq!(doc["output"][0]["content"][0]["text"], "early turn 1 after 1 compactions");
        assert_eq!(reg.context("key","protocol").unwrap()["context"]["estimated"], true);
        let last = json!({"model":model,"previous_response_id":doc["id"],"input":"next"});
        let doc = exchange(&reg, &source, &last, &stop).await;
        assert_eq!(doc["output"][0]["content"][0]["text"], "early turn 2 after 1 compactions");
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_inline_compaction_continues_without_compacting_a_full_upstream_session() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let reg = registry(temp.path());
        let first = json!({"role":"user","content":"report filling window"});
        exchange(&reg, &source, &json!({"model":model,"input":[first]}), &stop).await;
        assert_eq!(reg.context("key", "protocol").unwrap()["context"]["usedTokens"], 9200);

        // Codex preserves the user message and replaces the old assistant
        // history with its inline summary before sending the next user turn.
        let answer = exchange(&reg, &source, &json!({"model":model,"input":[
            first,
            {"role":"user","content":"Fixture goal remembered. The command already completed."},
            {"role":"user","content":"continue after first summary"}
        ]}), &stop).await;
        assert_eq!(answer["output"][0]["content"][0]["text"], "verified compacted history");
        let doc = exchange(&reg, &source, &json!({"model":model,
            "previous_response_id":answer["id"], "input":"continue again"
        }), &stop).await;
        assert_eq!(doc["output"][0]["content"][0]["text"], "early turn 1 after 0 compactions");
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_profile_pressure_evicts_only_a_committed_idle_thread() {
    let temp = tempfile::tempdir().unwrap();
    let reg = registry(temp.path());
    let (_running, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let source = platform_config("workbuddy");
    let pending = json!({"model":"workbuddy/fixture-model","input":"use a tool","tools":tools()});
    let call = exchange(&reg, &source, &pending, &stop).await;
    let mut first = None;
    for i in 0..reg.capacity_status(false).limits.max_resident {
        let owner = Owner { caller_id:"key".into(), thread_id:format!("thread-{i}") };
        let doc = reg.respond(owner.clone(), source.clone(), &json!({
            "input":"work", "model":"workbuddy/fixture-model",
        }), stop.clone(), false, None).await.unwrap();
        reg.delivery_guard("key", doc["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        if i == 0 {
            first = Some((owner, doc["id"].clone()));
        }
    }
    let receipt = json!({"model":pending["model"],"previous_response_id":call["id"],"input":[
        {"type":"function_call_output","call_id":call["output"][1]["call_id"],"output":"fixture command exited with exit code 1"}
    ]});
    let completed = exchange(&reg, &source, &receipt, &stop).await;
    assert_eq!(completed["output"][0]["content"][0]["text"], "turn 1 after 0 compactions");
    let (owner, previous) = first.unwrap();
    let resumed = reg.respond(owner, source, &json!({
        "input":"continue", "model":pending["model"], "previous_response_id":previous,
    }), stop, false, None).await.unwrap();
    assert_eq!(resumed["output"][0]["content"][0]["text"], "early turn 2 after 0 compactions");
    reg.shutdown().await;
}

#[tokio::test]
async fn acp_long_session_survives_300_turns_and_300_tools_per_platform() {
    let (workbuddy, antigravity) = tokio::join!(long_session("workbuddy"), long_session("antigravity"));
    assert_ne!(workbuddy, antigravity);
}

async fn long_session(platform: &str) -> String {
    let temp = tempfile::tempdir().unwrap();
    let (_running, signal) = watch::channel(false);
    let stop = StopSignal(signal);
    let source = platform_config(platform);
    let model = format!("{platform}/fixture-model");
    let mut reg = registry(temp.path());
    let mut req = json!({"model":model,"tools":tools()});
    for turn in 1..=300 {
        req["input"] = json!(format!("user turn {turn}"));
        let result = exchange(&reg, &source, &req, &stop).await;
        assert_eq!(result["output"][0]["content"][0]["text"], format!("early turn {turn} after 0 compactions"));
        req["previous_response_id"] = result["id"].clone();
        if turn == 150 {
            reg.shutdown().await;
            reg = registry(temp.path());
        }
    }
    req["input"] = json!("many delegated calls");
    let mut ids = HashSet::new();
    for index in 0..300 {
        let result = exchange(&reg, &source, &req, &stop).await;
        let call = &result["output"][0];
        assert_eq!(call["name"], "exec_command");
        assert!(ids.insert(call["call_id"].as_str().unwrap().to_owned()));
        req["previous_response_id"] = result["id"].clone();
        req["input"] = json!([{"type":"function_call_output","call_id":call["call_id"],
            "output":format!("receipt {index}")}]);
    }
    let result = exchange(&reg, &source, &req, &stop).await;
    assert_eq!(result["output"][0]["content"][0]["text"], "300 receipts");
    reg.shutdown().await;
    result["id"].as_str().unwrap().to_owned()
}

#[test]
fn acp_idle_limits_distinguish_tool_wait_from_generation() {
    let mut core = Core::default();
    let start = core.last_activity;
    assert!(!core.expired_at(start + Duration::from_secs(3599), true));
    assert!(core.expired_at(start + Duration::from_secs(3600), true));
    assert!(!core.expired_at(start + Duration::from_secs(899), false));
    assert!(core.expired_at(start + Duration::from_secs(900), false));
    core.ready = false;
    core.turn_idle_timeout = Duration::from_secs(300);
    assert!(!core.expired_at(start + Duration::from_secs(299), true));
    assert!(core.expired_at(start + Duration::from_secs(300), true));
    core.compacting = true;
    assert!(!core.expired_at(start + Duration::from_secs(599), true));
    assert!(core.expired_at(start + COMPACT_TIMEOUT, true));
    core.compacting = false;
    core.pending.insert("call".into(), Pending {
        rpc_id: json!("rpc"), item: Value::Null, announced: true, delivered: None, sequence: 0,
    });
    assert!(!core.expired_at(start + Duration::from_secs(1799), true));
    assert!(core.expired_at(start + TOOL_IDLE, true));
}

#[test]
fn acp_large_history_fits_the_responses_transport_budget() {
    let body = json!({"input":[{"type":"function_call_output","call_id":"c","output":"x".repeat(9*1024*1024)}]});
    assert!(protocol::input_items(&body).is_ok());
}

#[tokio::test]
async fn acp_protocol_search_media_plan_usage_and_completion_reach_codex() {
    for platform in ["workbuddy", "antigravity"] {
        let workspace = tempfile::tempdir().unwrap();
        let reg = registry(workspace.path());
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let source = platform_config(platform);
        let mut body = json!({"model":format!("{platform}/fixture-model"),"input":"protocol roundtrip fixture","tools":tools()});
        let search = exchange(&reg, &source, &body, &stop).await;
        let item = &search["output"][0];
        assert_eq!(item["type"], "tool_search_call");
        assert_eq!(item["execution"], "client");
        assert_eq!(item["arguments"]["query"], "inspect");
        assert!(protocol::response_events(&search)
            .unwrap()
            .contains("tool_search_call"));
        body["previous_response_id"] = search["id"].clone();
        body["input"] = json!([{"type":"tool_search_output","execution":"client","status":"completed","call_id":item["call_id"],
            "tools":[{"type":"namespace","name":"fixture","tools":[{"type":"function","name":"inspect",
            "parameters":{"type":"object","properties":{"scene":{"type":"string"}},"required":["scene"]}}]}]}]);
        let inspect = exchange(&reg, &source, &body, &stop).await;
        let item = &inspect["output"][0];
        assert_eq!(item["name"], "inspect");
        assert_eq!(item["namespace"], "fixture");
        body["previous_response_id"] = inspect["id"].clone();
        body["input"] = json!([{"type":"function_call_output","call_id":item["call_id"],"output":[
            {"type":"input_text","text":"screen"},{"type":"input_image","image_url":"data:image/png;base64,YQ=="}]}]);
        let plan = exchange(&reg, &source, &body, &stop).await;
        let item = plan["output"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "update_plan")
            .unwrap();
        let args: Value = serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(
            args["plan"][0],
            json!({"step":"Check screen","status":"completed"})
        );
        body["previous_response_id"] = plan["id"].clone();
        body["input"] = json!([{"type":"function_call_output","call_id":item["call_id"],"output":"Plan updated"}]);
        let end = exchange(&reg, &source, &body, &stop).await;
        let messages: Vec<_> = end["output"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["type"] == "message")
            .collect();
        assert_eq!(messages[0]["phase"], "commentary");
        assert_eq!(messages[1]["phase"], "final_answer");
        assert_eq!(messages[1]["content"][0]["text"], "screen checked");
        let events =
            protocol::response_events(&plan).unwrap() + &protocol::response_events(&end).unwrap();
        assert_eq!(
            events.matches("response.web_search_call.completed").count(),
            1
        );
        assert_eq!(end["usage"]["total_tokens"], 35);
        assert_eq!(end["usage"]["acp"]["context_used"], 875);
        assert_eq!(end["usage"]["acp"]["credits"], 1.25);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_protocol_parallel_results_are_correlated_and_serial_mode_is_respected() {
    for platform in ["workbuddy", "antigravity"] {
        for parallel in [true, false] {
            let temp = tempfile::tempdir().unwrap();
            let reg = registry(temp.path());
            let (_running, stop) = watch::channel(false);
            let stop = StopSignal(stop);
            let source = platform_config(platform);
            let mut body = json!({"model":format!("{platform}/fixture-model"),"input":"parallel fixture",
                "tools":tools(),"parallel_tool_calls":parallel});
            let mut seen = Vec::new();
            for _ in 0..3 {
                let doc = exchange(&reg, &source, &body, &stop).await;
                let output = doc["output"].as_array().unwrap();
                if output[0]["type"] == "message" {
                    assert_eq!(output[0]["content"][0]["text"], "part 1,part 2");
                    break;
                }
                if !parallel {
                    assert_eq!(output.len(), 1);
                } else if platform == "workbuddy" {
                    assert_eq!(
                        output.len(),
                        2,
                        "both simultaneous RPCs should reach Codex in one response"
                    );
                }
                let mut results = vec![];
                for item in output.iter().rev() {
                    let args: Value =
                        serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
                    seen.push(args["cmd"].as_str().unwrap().to_owned());
                    results.push(json!({"type":"function_call_output","call_id":item["call_id"],"output":args["cmd"]}));
                }
                body["input"] = json!(results);
                body["previous_response_id"] = doc["id"].clone();
            }
            seen.sort();
            assert_eq!(seen, ["part 1", "part 2"]);
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn acp_tool_follow_up_keeps_the_live_prompt_and_delivers_the_user_note_once() {
    for (platform, turn_id) in [("workbuddy", Some("same-turn")), ("workbuddy", None), ("antigravity", None)] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        source.turn_id = turn_id.map(str::to_owned);
        let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
        let model = format!("{platform}/fixture-model");
        let start = json!({"role":"user","content":"parallel fixture"});
        let request = json!({"model":model,"tools":tools(),"parallel_tool_calls":true,"input":[start]});
        let doc = exchange(&reg, &source, &request, &stop).await;
        let entry = || owner_entry(&reg.index.lock().unwrap(), &owner).unwrap();
        let original = entry();
        let calls = doc["output"].as_array().unwrap();
        let mut items = vec![start];
        items.extend_from_slice(calls);
        for call in calls.iter().rev() {
            let args: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
            items.push(json!({"type":"function_call_output","call_id":call["call_id"],"output":args["cmd"]}));
        }
        items.push(json!({"role":"developer","content":"session ended"}));
        items.push(json!({"role":"user","content":[{"type":"input_text","text":"stop after this check"}]}));
        let result = json!({"model":model,"tools":tools(),"input":items,"parallel_tool_calls":true});
        if calls.len() == 2 {
            let mut partial = result.clone();
            partial["input"].as_array_mut().unwrap().truncate(4);
            let err = reg.respond(owner.clone(), source.clone(), &partial, stop.clone(), false, None)
                .await.unwrap_err();
            assert_eq!(err.code, "workbuddy_tools_pending");
        }
        let mut reply = exchange(&reg, &source, &result, &stop).await;
        assert_eq!(entry().id, original.id);
        assert_eq!(exchange(&reg, &source, &result, &stop).await, reply);
        // The two MCP calls can arrive in separate responses.
        if reply["output"][0]["type"] == "function_call" {
            let call = &reply["output"][0];
            let args: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
            reply = exchange(&reg, &source, &json!({"model":model,"previous_response_id":reply["id"],
                "input":[{"type":"function_call_output","call_id":call["call_id"],"output":args["cmd"]}]
            }), &stop).await;
        }
        let text = reply["output"][0]["content"][0]["text"].as_str().unwrap();
        for part in ["part 1", "part 2", "role user", "session ended", "stop after this check"] {
            assert_eq!(text.matches(part).count(), 1, "{text}");
        }
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_rollback_to_a_prior_tool_result_can_start_a_new_turn() {
    for platform in ["workbuddy", "antigravity"] {
        for cold in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut reg = registry(root.path());
            let (_running, signal) = watch::channel(false);
            let stop = StopSignal(signal);
            let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
            let model = format!("{platform}/fixture-model");
            let mut source = platform_config(platform);
            source.turn_id = Some("discarded-turn".into());
            // A previous result and a queued user note survive Codex undo.
            // The later tool and its result only exist on the abandoned branch.
            let kept = vec![
                json!({"role":"user","content":"pool secret"}),
                json!({"type":"function_call","name":"exec_command","arguments":"{}","call_id":"call_wb_prior"}),
                json!({"type":"function_call_output","call_id":"call_wb_prior","output":"fixture command exited with exit code 1"}),
                json!({"role":"user","content":"keep this note"}),
            ];
            let mut old = kept.clone();
            old.push(json!({"role":"developer","content":"old environment"}));
            old.push(json!({"role":"user","content":"use a tool then interrupt after tool"}));
            let call = exchange(&reg, &source, &json!({"model":model,"tools":tools(),"input":old}), &stop).await;
            if cold {
                old.extend_from_slice(call["output"].as_array().unwrap());
                old.push(json!({"type":"function_call_output","call_id":call["output"][1]["call_id"],
                    "output":"fixture command exited with exit code 1"}));
                let err = reg.respond_once(owner.clone(), &source,
                    &json!({"model":model,"input":old,"tools":tools()}),stop.clone(),false,None,false,&mut None)
                    .await.unwrap_err();
                assert!(matches!(err.code, "workbuddy_prompt_failed" | "antigravity_acp_prompt_failed"));
                reg.shutdown().await;
                reg = registry(root.path());
            }
            source.turn_id = Some("new-turn".into());
            let mut input = kept;
            if cold {
                input.insert(0, json!({"role":"developer","content":"regenerated preamble"}));
            }
            input.push(json!({"role":"developer","content":"updated environment"}));
            input.push(json!({"role":"user","content":"inspect pool replay"}));
            let request = json!({"model":model,"input":input,"tools":tools()});
            for (index, field) in [(1, "arguments"), (2, "output")] {
                let mut changed = request.clone();
                changed["input"][index + usize::from(cold)][field] = json!("changed");
                assert!(reg.respond(owner.clone(), source.clone(), &changed, stop.clone(), false, None).await.is_err());
            }
            assert!(reg.continuation_for_owner(&owner, &request, platform == "antigravity", None)
                .await.unwrap().is_some());
            let reply = exchange(&reg, &source, &request, &stop).await;
            assert_eq!(reply["output"].as_array().unwrap().len(), 1);
            assert_eq!(reply["output"][0]["content"][0]["text"], "prior context and one tool result");
            assert_eq!(exchange(&reg, &source, &request, &stop).await, reply);
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn acp_confirmed_tools_do_not_reappear_on_late_retries() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        source.turn_id = Some("tool-turn".into());
        let model = format!("{platform}/fixture-model");
        let start = json!({"model":model,"input":"parallel fixture","tools":tools(),"parallel_tool_calls":false});
        let first = exchange(&reg, &source, &start, &stop).await;
        let receipt = |doc: &Value| {
            let call = &doc["output"][0];
            let args: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
            json!({"model":model,"previous_response_id":doc["id"],"parallel_tool_calls":false,
                "tools":tools(),"input":[{"type":"function_call_output","call_id":call["call_id"],"output":args["cmd"]}]})
        };
        let one = receipt(&first);
        let second = exchange(&reg, &source, &one, &stop).await;
        assert_eq!(exchange(&reg, &source, &one, &stop).await, second);
        let done = exchange(&reg, &source, &receipt(&second), &stop).await;
        assert_eq!(done["output"][0]["content"][0]["text"], "part 1,part 2");
        for request in [&one, &start] {
            let retry = exchange(&reg, &source, request, &stop).await;
            assert_eq!(retry["output"][0]["type"], "message");
            assert_eq!(retry["id"], done["id"]);
        }
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_continues_thread_only_input_without_replaying_an_old_tool_id() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let start = json!({"model":model,"input":"use a tool","tools":tools()});
        let first = exchange(&reg, &source, &start, &stop).await;
        let result = json!({"model":model,"previous_response_id":first["id"],"tools":tools(),
            "input":[{"type":"function_call_output","call_id":first["output"][1]["call_id"],
            "output":"fixture command exited with exit code 1"}]});
        let done = exchange(&reg, &source, &result, &stop).await;
        assert_eq!(exchange(&reg, &source, &result, &stop).await, done);
        let next = exchange(&reg, &source, &start, &stop).await;
        assert_eq!(next["output"][1]["type"], "function_call");
        assert_ne!(next["output"][1]["call_id"], first["output"][1]["call_id"]);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_continues_new_turn_with_one_result_from_an_interrupted_parallel_batch() {
    for platform in ["workbuddy", "antigravity"] {
        for (restart, delta_only) in [(false, false), (true, false), (true, true)] {
            let temp = tempfile::tempdir().unwrap();
            let mut reg = registry(temp.path());
            let (_running, signal) = watch::channel(false);
            let stop = StopSignal(signal);
            let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
            let mut source = platform_config(platform);
            source.turn_id = Some("original".into());
            source.shared_pool = delta_only;
            let model = format!("{platform}/fixture-model");
            let start = json!({"role":"user","content":"pool secret parallel fixture"});
            let mut request = json!({"model":model,"tools":tools(),"parallel_tool_calls":true,"input":[start]});
            let first = exchange(&reg, &source, &request, &stop).await;
            let mut previous = first["id"].clone();
            let mut calls = first["output"].as_array().unwrap().clone();
            if calls.len() == 1 {
                // MCP may deliver the second RPC after the response batching window.
                let next = exchange(&reg, &source, &json!({
                    "model":model,"previous_response_id":first["id"],"input":[],"parallel_tool_calls":true
                }), &stop).await;
                previous = next["id"].clone();
                calls.extend_from_slice(next["output"].as_array().unwrap());
            }
            assert_eq!(calls.len(), 2);
            assert!(calls.iter().all(|call| call["type"] == "function_call"));
            let result = json!({"type":"function_call_output","call_id":calls[0]["call_id"],
                "output":"fixture command exited with exit code 1"});
            let items = request["input"].as_array_mut().unwrap();
            items.extend(calls);
            items.push(result);
            let initial = owner_entry(&reg.index.lock().unwrap(), &owner).unwrap();

            if restart {
                reg.shutdown().await;
                reg = registry(temp.path());
            } else {
                let error = tokio::time::timeout(Duration::from_secs(3),
                    reg.respond(owner.clone(), source.clone(), &request, stop.clone(), false, None))
                    .await.expect("a partial batch cannot wait for another request on the same thread")
                    .unwrap_err();
                assert_eq!(error.status, 409);
            }

            source.turn_id = Some("new".into());
            request["input"].as_array_mut().unwrap().push(json!({"role":"user","content":"inspect pool replay"}));
            let full_input = request["input"].clone();
            if delta_only {
                // A caller with the current response ID need not send the
                // full transcript, even when continuing on a new pool member.
                source.account_id = format!("{platform}-oauth:secondary");
                if let Some(account) = &mut source.antigravity_source {
                    account.id = "secondary".into();
                }
                request["input"] = json!([full_input[3], full_input[4]]);
                request["previous_response_id"] = previous;
                let mut stale = request.clone();
                stale["previous_response_id"] = json!("resp_wb_stale");
                assert!(reg.respond(owner.clone(), source.clone(), &stale, stop.clone(), false, None).await.is_err());
            }
            let mut invalid = request.clone();
            invalid["input"][if delta_only { 0 } else { 3 }]["call_id"] = json!("call_wb_unrelated");
            let error = tokio::time::timeout(Duration::from_secs(3),
                reg.respond(owner.clone(), source.clone(), &invalid, stop.clone(), false, None))
                .await.unwrap().unwrap_err();
            assert_eq!(error.status, 409);
            if !restart {
                assert!(!*initial.cancel.borrow(), "a rejected receipt must leave the live batch intact");
            }

            let reply = exchange(&reg, &source, &request, &stop).await;
            let output = reply["output"].as_array().unwrap();
            assert_eq!(output.len(), 1);
            assert_eq!(output[0]["content"][0]["text"], "prior context and one tool result");
            let state = reg.session_files(&owner, platform == "antigravity").read().await.unwrap().unwrap();
            assert!(!state.incomplete && state.tool_step.is_none());
            // The missing second result must not become a synthetic success in the transcript.
            let expected: Vec<_> = full_input.as_array().unwrap().iter().chain(output)
                .map(|item| history_item(&semantic(item))).collect();
            assert_eq!(state.history, expected);
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
async fn acp_continues_new_turn_only_with_the_original_recorded_tool_output() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let owner = Owner { caller_id: "key".into(), thread_id: "protocol".into() };
        let mut source = platform_config(platform);
        source.turn_id = Some("original".into());
        let mut request = json!({"model":format!("{platform}/fixture-model"),"tools":tools(),
            "input":[{"role":"user","content":"pool secret use a tool then interrupt after tool"}]});
        let first = exchange(&reg, &source, &request, &stop).await;
        let items = request["input"].as_array_mut().unwrap();
        items.extend_from_slice(first["output"].as_array().unwrap());
        let pos = items.len();
        items.push(json!({"type":"function_call_output","call_id":first["output"][1]["call_id"],
            "output":"fixture command exited with exit code 1"}));
        // Stop before automatic retry to preserve the receipt written just before disconnection.
        tokio::time::timeout(Duration::from_secs(10),
            reg.respond_once(owner.clone(), &source, &request, stop.clone(), false, None, false, &mut None))
            .await.unwrap().unwrap_err();
        reg.shutdown().await;
        let reg = registry(temp.path());
        source.turn_id = Some("new".into());
        request["input"].as_array_mut().unwrap().push(json!({"role":"user","content":"inspect pool replay"}));
        let mut changed = request.clone();
        changed["input"][pos]["output"] = json!("different result");
        let error = reg.respond(owner, source.clone(), &changed, stop.clone(), false, None).await.unwrap_err();
        assert_eq!(error.status, 409);
        let reply = exchange(&reg, &source, &request, &stop).await;
        assert_eq!(reply["output"][0]["content"][0]["text"], "prior context and one tool result");
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_tool_follow_up_forwards_new_attachments_in_the_prompt() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        source.turn_id = Some("same-turn".into());
        let model = format!("{platform}/fixture-model");
        let start = json!({"role":"user","content":"use a tool"});
        let doc = exchange(&reg, &source, &json!({"model":model,"input":[start],"tools":tools()}), &stop).await;
        let mut items = vec![start];
        items.extend_from_slice(doc["output"].as_array().unwrap());
        items.push(json!({"type":"function_call_output","call_id":doc["output"][1]["call_id"],"output":"done"}));
        items.push(json!({"role":"user","content":[{"type":"input_text","text":"verify attachments"},
            {"type":"input_image","image_url":"data:image/png;base64,YQ=="},
            {"type":"input_file","filename":"sample.txt","file_data":"data:text/plain;base64,Yg=="}]}));
        let request = json!({"model":model,"tools":tools(),"input":items});
        let reply = exchange(&reg, &source, &request, &stop).await;
        assert_eq!(reply["output"][0]["content"][0]["text"], "text,image,resource");
        assert_eq!(exchange(&reg, &source, &request, &stop).await, reply);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_tool_follow_up_resumes_after_restart_with_validated_results() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let mut source = platform_config(platform);
        source.turn_id = Some("same-turn".into());
        let model = format!("{platform}/fixture-model");
        let start = json!({"role":"user","content":"pool secret use a tool"});
        let reg = registry(temp.path());
        let doc = exchange(&reg, &source, &json!({"model":model,"input":[start],"tools":tools()}), &stop).await;
        reg.shutdown().await;
        let reg = registry(temp.path());
        let mut items = vec![start];
        items.extend_from_slice(doc["output"].as_array().unwrap());
        let pos = items.len();
        items.push(json!({"type":"function_call_output","call_id":doc["output"][1]["call_id"],
            "output":"fixture command exited with exit code 1"}));
        items.push(json!({"role":"user","content":"first queued note"}));
        items.push(json!({"role":"user","content":"inspect pool replay"}));
        let request = json!({"model":model,"tools":tools(),"input":items});
        let owner = Owner { caller_id:"key".into(),thread_id:"protocol".into() };
        let mut unrelated = request.clone();
        unrelated["input"][pos]["call_id"] = json!("call_wb_unrelated");
        assert!(reg.respond(owner, source.clone(), &unrelated, stop.clone(), false, None).await.is_err());
        let reply = exchange(&reg, &source, &request, &stop).await;
        assert_eq!(reply["output"][0]["content"][0]["text"], "prior context and one tool result");
        assert_eq!(exchange(&reg, &source, &request, &stop).await, reply);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_protocol_recovers_compacted_attachments_and_instructions_after_native_loss() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, stop) = watch::channel(false);
        let stop = StopSignal(stop);
        let owner = Owner {
            caller_id: "key".into(),
            thread_id: "protocol".into(),
        };
        let source = platform_config(platform);
        let model = format!("{platform}/fixture-model");
        let body = json!({"model":model,"input":[
            {"role":"system","content":"system rule"},{"role":"developer","content":"developer rule"},
            {"role":"user","content":[{"type":"input_text","text":"previous user goal"},
              {"type":"input_image","image_url":"data:image/png;base64,YQ=="},
              {"type":"input_file","filename":"sample.txt","file_data":"data:text/plain;base64,Yg=="}]}]});
        let _ = exchange(&reg, &source, &body, &stop).await;
        let compact = reg
            .respond(
                owner.clone(),
                source.clone(),
                &json!({"model":model,"input":[]}),
                stop.clone(),
                true,
                None,
            )
            .await
            .unwrap();
        assert!(!compact.to_string().contains("previous user goal"));
        let files = reg.session_files(&owner, platform == "antigravity");
        let id = source
            .antigravity_source
            .as_ref()
            .map(|a| &a.id)
            .unwrap_or(&source.account_id);
        reg.shutdown().await;
        std::fs::remove_file(files.profile_root(id).join("profile/fixture-session.json")).unwrap();
        let reg = registry(temp.path());
        let request = json!({"model":model,"input":[compact["output"][0],{"role":"user","content":"check recovered media"}]});
        let answer = exchange(&reg, &source, &request, &stop).await;
        assert_eq!(answer["output"][0]["content"][0]["text"], "recovered media");
        reg.shutdown().await;
    }
}

#[test]
fn acp_protocol_web_search_is_opt_in_and_never_reports_failed_searches() {
    let empty = ToolCatalog::from_tools(None).unwrap();
    assert!(!empty.web);
    assert!(
        !ToolCatalog::from_request(&json!({"tools":tools(),"tool_choice":"none"}))
            .unwrap()
            .web
    );
    assert!(ToolCatalog::from_tools(Some(&tools())).unwrap().web);
    let cached = json!([{"type":"web_search","external_web_access":false}]);
    assert!(!ToolCatalog::from_tools(Some(&cached)).unwrap().web);
    let mut updates = acp_updates::Updates::default();
    updates.search(&json!({"sessionUpdate":"tool_call","title":"WebSearch","toolCallId":"a","rawInput":{"query":"query"}}));
    updates.search(&json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"failed"}));
    assert!(updates.take_searches().is_empty());
}

#[tokio::test]
async fn acp_chat_and_forced_images_use_the_selected_source_and_return_native_items() {
    use axum::{routing::post, Json, Router};
    let workspace = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    // A single 840 KiB image exceeds the text-only 1 MiB budget once encoded.
    let expected = "YWJj".repeat(280 * 1024);
    let image = expected.clone();
    let source = tokio::spawn(async move {
        let service = Router::new().route(
            "/v1/images/generations",
            post(move |Json(body): Json<Value>| {
                let count = count.clone();
                let image = image.clone();
                async move {
                    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    assert_eq!(body["model"], "gpt-image-2");
                    assert_eq!(body["prompt"], "fixture image only");
                    Json(json!({"created":100,"data":[{"b64_json":image}]}))
                }
            }),
        );
        axum::serve(listener, service).await.unwrap();
    });
    let mut gateway = super::super::super::server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(Some(base))),
        workspace.path().join("identity.sqlite"),
        Default::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap();
    for platform in ["workbuddy", "antigravity"] {
        for (forced, stream) in [(true, false), (false, false), (false, true)] {
            let mut body = json!({"model":format!("{platform}/fixture-model"),"tools":[{"type":"image_generation"}],
                "input":if forced {"fixture image only"}else{"hosted image fixture"},"stream":stream});
            if forced {
                body["tool_choice"] = json!({"type":"image_generation"});
            }
            let response = client
                .post(format!("http://{}/v1/responses", gateway.addr))
                .header("thread-id", format!("img-{platform}-{forced}-{stream}"))
                .bearer_auth("fixture-key")
                .json(&body)
                .send()
                .await
                .unwrap();
            let text = response.text().await.unwrap();
            let doc: Value = if stream {
                let mut events: Vec<Value> = text
                    .lines()
                    .filter_map(|line| line.strip_prefix("data: "))
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect();
                let mut last = events.pop().unwrap_or_else(|| panic!("Missing ACP stream: {text}"));
                assert_eq!(
                    last["type"], "response.completed",
                    "{platform}: {}", last["response"]["error"]
                );
                let done: Vec<_> = events.iter().filter(|event| {
                    event["type"] == "response.output_item.done"
                        && event["item"]["type"] == "image_generation_call"
                }).collect();
                assert_eq!(done.len(), 1);
                assert!(done[0]["item"]["result"] == expected);
                assert_eq!(text.matches(expected.as_str()).count(), 2);
                last["response"].take()
            } else {
                serde_json::from_str(&text).unwrap()
            };
            let output = doc["output"].as_array().unwrap();
            assert_eq!(
                output
                    .iter()
                    .filter(|i| i["type"] == "image_generation_call" && i["result"] == expected)
                    .count(),
                1,
                "{platform} forced={forced} stream={stream}"
            );
            assert!(!text.contains("codex_generate_image"));
            if !forced {
                assert!(text.contains("image delivered"));
            }
        }
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 6);
    gateway.shutdown(Duration::from_secs(2)).await.unwrap();
    source.abort();
}

#[test]
fn acp_image_stream_keeps_the_text_budget_for_other_fields() {
    let message = json!({"type":"message","role":"assistant",
        "content":[{"type":"output_text","text":"x".repeat(1024 * 1024)}]});
    let image = json!({"type":"image_generation_call","result":"YWJj".repeat(1024)});
    for items in [vec![message.clone()], vec![image, message]] {
        let document = protocol::response_document("resp_image", "fixture", items);
        let err = protocol::response_events(&document).unwrap_err();
        assert_eq!(err.code, protocol::LIMIT_CODE);
    }
}

#[tokio::test]
async fn acp_native_operations_round_trip_via_the_client_and_do_not_replay() {
    for (platform, prompt, result, expected) in [
        ("antigravity", "native file probe", "file-marker", "file-marker"),
        ("antigravity", "native shell probe", "hello", "3 hello"),
        ("workbuddy", "native file probe", "file-marker", "file-marker"),
        ("workbuddy", "native shell probe", "hello", "3 hello"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let mut body = json!({"model":format!("{platform}/fixture-model"),"input":prompt, "tools":tools()});
        let first = exchange(&reg,&source,&body,&stop).await;
        let call = &first["output"][0];
        assert_eq!(call["name"], "exec_command", "{first}");
        let args: Value = serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
        let command = args["cmd"].as_str().unwrap();
        assert!(command.contains(if result=="hello" {"printf hello"} else {"sample.txt"}));
        let code = if result=="hello" {3} else {0};
        body["previous_response_id"]=first["id"].clone();
        body["input"]=json!([{"type":"function_call_output","call_id":call["call_id"],
            "output":format!("Chunk ID: test\nWall time: 0.02 seconds\nProcess exited with code {code}\nOutput:\n{result}\n")}]);
        let answer=exchange(&reg,&source,&body,&stop).await;
        assert_eq!(answer["output"][0]["content"][0]["text"],expected,"{answer}");
        let retry=exchange(&reg,&source,&body,&stop).await;
        assert_eq!(answer["id"],retry["id"]);
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_empty_end_turn_gets_one_continuation_then_a_visible_error() {
    for platform in ["workbuddy","antigravity"] {
        let temp=tempfile::tempdir().unwrap();
        let reg=registry(temp.path());
        let (_running,signal)=watch::channel(false);
        let stop=StopSignal(signal);
        let source=platform_config(platform);
        let mut body=json!({"model":format!("{platform}/fixture-model"),"input":"empty end fixture"});
        let doc=exchange(&reg,&source,&body,&stop).await;
        assert!(doc["output"].as_array().unwrap().iter().any(|item|
            item["content"][0]["text"]=="continued from earlier results"));
        body["input"]=json!("empty end fixture twice");
        let owner=Owner{caller_id:"key".into(),thread_id:"protocol".into()};
        let err=tokio::time::timeout(Duration::from_secs(8),reg.respond(owner,source,&body,stop,false,None))
            .await.unwrap().unwrap_err();
        assert_eq!(err.code,"acp_no_final_answer");
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_discovered_agents_pass_permission_and_receive_their_own_results() {
    for platform in ["workbuddy", "antigravity"] {
        let temp = tempfile::tempdir().unwrap();
        let reg = registry(temp.path());
        let (_running, signal) = watch::channel(false);
        let stop = StopSignal(signal);
        let source = platform_config(platform);
        let mut body = json!({"model":format!("{platform}/fixture-model"),
            "input":"discovered agents fixture","tools":tools(),"parallel_tool_calls":true});
        let search = exchange(&reg, &source, &body, &stop).await;
        let item = &search["output"][0];
        assert_eq!(item["type"], "tool_search_call");
        body["previous_response_id"] = search["id"].clone();
        body["input"] = json!([{"type":"tool_search_output","execution":"client","status":"completed",
        "call_id":item["call_id"],"tools":[{"type":"namespace","name":"multi_agent_v1","tools":[
            {"type":"function","name":"spawn_agent","parameters":{"type":"object",
            "properties":{"message":{"type":"string"},"model":{"type":"string"}},"required":["message"],"additionalProperties":false}}
        ]}]}]);
        let mut ids = std::collections::HashSet::new();
        while ids.len() < 4 {
            let doc = exchange(&reg, &source, &body, &stop).await;
            let output = doc["output"].as_array().unwrap();
            assert!(!output.is_empty());
            let mut results = vec![];
            for call in output.iter().rev() {
                assert_eq!(call["namespace"], "multi_agent_v1");
                assert_eq!(call["name"], "spawn_agent");
                assert!(ids.insert(call["call_id"].as_str().unwrap().to_owned()));
                let args: Value =
                    serde_json::from_str(call["arguments"].as_str().unwrap()).unwrap();
                if args["message"] == "task 4" {
                    assert_eq!(args, json!({"message":"task 4","model":"alternate"}));
                } else {
                    assert_eq!(args.as_object().unwrap().len(), 1);
                }
                results.push(
                    json!({"type":"function_call_output","call_id":call["call_id"],
                    "output":format!("done {}",args["message"].as_str().unwrap())}),
                );
            }
            body["input"] = json!(results);
            body["previous_response_id"] = doc["id"].clone();
        }
        assert_eq!(ids.len(), 4);
        let end = exchange(&reg, &source, &body, &stop).await;
        assert_eq!(
            end["output"][0]["content"][0]["text"],
            "done task 1,done task 2,done task 3,done task 4"
        );
        reg.shutdown().await;
    }
}

async fn antigravity_queued_attachment(probe: &str, restart: bool) {
    let temp = tempfile::tempdir().unwrap();
    let mut reg = registry(temp.path());
    let (_running, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let source = platform_config("antigravity");
    let mut body = json!({"model":"antigravity/fixture-model","input":probe,"tools":tools()});
    let first = exchange(&reg, &source, &body, &stop).await;
    let call = first["output"].as_array().unwrap().iter().find(|c| c["name"]=="exec_command").unwrap();
    if restart {
        reg.shutdown().await;
        reg = registry(temp.path());
    }
    body["previous_response_id"] = first["id"].clone();
    body["input"] = json!([
        {"type":"function_call_output","call_id":call["call_id"],"output":"checked-once"},
        {"role":"user","content":[{"type":"input_text","text":"queued-attachment-note"},
            {"type":"input_image","image_url":"data:image/png;base64,Yg=="}]}
    ]);
    let answer = exchange(&reg, &source, &body, &stop).await;
    let retry = exchange(&reg, &source, &body, &stop).await;
    assert_eq!(answer["id"], retry["id"]);
    assert!(answer["output"].as_array().unwrap().iter().any(|v| v["content"][0]["text"]=="attachment received once"),"{answer}");
    reg.shutdown().await;
}

#[tokio::test]
async fn antigravity_edge_native_receipt_with_queued_attachment() {
    antigravity_queued_attachment("native shell probe", false).await;
}

#[tokio::test]
async fn antigravity_edge_mcp_receipt_with_queued_attachment() {
    antigravity_queued_attachment("pending command with later input", false).await;
}

#[tokio::test]
async fn antigravity_edge_restart_before_queued_attachment() {
    antigravity_queued_attachment("pending command with later input", true).await;
}
