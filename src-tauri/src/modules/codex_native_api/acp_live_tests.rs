// Deliberately opt-in. Isolated listener and profiles, no tools or usage writes.
use super::super::super::{contract::*, server};
use super::*;
use futures_util::future::BoxFuture;

struct LivePool {
    key: String,
    model: String,
    order: Vec<String>,
    turn: std::sync::atomic::AtomicUsize,
    attempts: Mutex<Vec<usize>>,
    rejected: Mutex<Vec<u16>>,
}

impl Host for LivePool {
    fn authorize<'a>(&'a self, bearer: &'a str) -> BoxFuture<'a, Result<Caller, ServiceError>> {
        Box::pin(async move {
            if bearer != self.key {
                return Err(error(401, "invalid_key", "Unauthorized"));
            }
            Ok(Caller {
                id: "local-probe".into(),
                label: "local-probe".into(),
            })
        })
    }
    fn route<'a>(
        &'a self,
        _: &'a Caller,
        _: RouteRequest,
    ) -> BoxFuture<'a, Result<Route, ServiceError>> {
        Box::pin(async { Err(conflict()) })
    }
    fn record(&self, _: RequestReport) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
    fn models<'a>(&'a self, _: &'a Caller) -> BoxFuture<'a, Result<Value, ServiceError>> {
        Box::pin(async move { Ok(json!({"data":[{"id":self.model}]})) })
    }
    fn route_failed_for_model<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        status: u16,
        _: Option<Duration>,
        _: bool,
    ) -> BoxFuture<'a, ()> {
        self.rejected.lock().unwrap().push(status);
        Box::pin(async {})
    }
    fn workbuddy_delegate_route<'a>(
        &'a self,
        _: &'a Caller,
        model: &'a str,
        pinned: Option<&'a str>,
        _member_required: bool,
        effort: Option<&'a str>,
        excluded: &'a [String],
    ) -> BoxFuture<'a, Result<Option<WorkbuddyDelegateSelection>, ServiceError>> {
        Box::pin(async move {
            if self.model == "cross" {
                let selected = crate::modules::codex_local_access::live_acp_pool_test_route(
                    model, pinned, effort, excluded,
                )
                .await
                .map_err(|_| expired())?;
                return Ok(Some(selected));
            }
            if model != self.model {
                return Err(conflict());
            }
            let turn = self.turn.load(std::sync::atomic::Ordering::SeqCst);
            let mut skip = excluded.to_vec();
            if turn >= 2 {
                // Only in this isolated host: withdraw the original member, and
                // offer the last candidate first, then the remaining peers.
                skip.push(self.order[0].clone());
                if turn == 2 && excluded.is_empty() && self.order.len() > 2 {
                    skip.push(self.order[1].clone());
                }
            }
            let result =
                crate::modules::codex_local_access::live_acp_pool_test_route(model, pinned, effort, &skip)
                    .await
                    .map_err(|_| expired())?;
            let index = self
                .order
                .iter()
                .position(|id| id == &result.route.account_id)
                .ok_or_else(conflict)?;
            self.attempts.lock().unwrap().push(index);
            Ok(Some(result))
        })
    }
}

#[tokio::test]
#[ignore = "uses real account credits; only run with explicit user authorization"]
async fn live_acp_pool_handoff() {
    let model = std::env::var("COCKPIT_LIVE_POOL_MODEL").expect("explicit platform model required");
    let ag = model.starts_with("antigravity/");
    assert!(ag || model.starts_with("workbuddy/"));
    let root = tempfile::tempdir().unwrap();
    let mut order = vec![];
    for _ in 0..3 {
        let Ok(route) =
            crate::modules::codex_local_access::live_acp_pool_test_route(&model, None, None, &order)
                .await
        else {
            break;
        };
        order.push(route.route.account_id);
    }
    assert!(order.len() >= 2);
    let host = Arc::new(LivePool {
        key: uuid::Uuid::new_v4().to_string(),
        model: model.clone(),
        order,
        turn: 0.into(),
        attempts: Default::default(),
        rejected: Default::default(),
    });
    let phrase = format!("MINT-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let path = root.path().join("identity.sqlite");
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        host.clone(),
        path.clone(),
        server::Options::default(),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(110))
        .build()
        .unwrap();
    let mut previous = None::<String>;
    for turn in 0..4 {
        if turn == 2 || turn == 3 {
            gateway.shutdown(Duration::from_secs(10)).await.unwrap();
            gateway = server::start(
                "127.0.0.1:0".parse().unwrap(),
                host.clone(),
                path.clone(),
                server::Options::default(),
            )
            .await
            .unwrap();
        }
        host.turn.store(turn, std::sync::atomic::Ordering::SeqCst);
        let prompt = if turn == 0 {
            format!("请记住本次对话的随机测试代号 {phrase}。仅回复 OK，不要调用任何工具。")
        } else {
            "第一条消息中我给你的随机测试代号是什么？请只回复代号原文，不要调用工具。".into()
        };
        let mut body = json!({"model":model,"input":prompt,"tools":[]});
        if let Some(id) = &previous {
            body["previous_response_id"] = json!(id);
        }
        let request = client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth(&host.key);
        let request = if turn == 0 {
            request
                .header("session-id", "root")
                .header("thread-id", "thread")
        } else {
            request
        };
        let start = Instant::now();
        let reply = request.json(&body).send().await.unwrap();
        let status = reply.status();
        let doc = reply.json::<Value>().await.unwrap();
        let text = doc["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["type"] == "message")
            .filter_map(|v| v["content"][0]["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        let matched = if turn == 0 {
            text.trim().to_uppercase().contains("OK")
        } else {
            text.contains(&phrase)
        };
        eprintln!("LIVE_CHECK {model} turn={turn} attempts={:?} rejected={:?} status={status} restored={matched} elapsed_ms={}",
            host.attempts.lock().unwrap(),host.rejected.lock().unwrap(),start.elapsed().as_millis());
        if !matched {
            gateway.shutdown(Duration::from_secs(10)).await.unwrap();
            panic!(
                "context check failed at {turn}, error={:?}, len={}, warning={}",
                doc["error"]["code"].as_str(),
                text.len(),
                text.trim().starts_with('⚠')
            );
        }
        previous = Some(doc["id"].as_str().unwrap().to_owned());
    }
    gateway.shutdown(Duration::from_secs(10)).await.unwrap();
    let attempts = host.attempts.lock().unwrap();
    assert_eq!(&attempts[..2], &[0, 0]);
    assert_ne!(attempts[2], 0);
    assert_eq!(attempts.last(), attempts.get(attempts.len() - 2));
    let db = rusqlite::Connection::open(path).unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM native_identity_v1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
#[ignore = "uses real account credits and synthetic history with two platforms"]
async fn live_acp_cross_platform_roundtrip() {
    let root = tempfile::tempdir().unwrap();
    let host = Arc::new(LivePool {
        key: uuid::Uuid::new_v4().to_string(),
        model: "cross".to_owned(),
        order: vec![],
        turn: 0.into(),
        attempts: Default::default(),
        rejected: Default::default(),
    });
    let marker = |prefix: &str| {
        format!(
            "{prefix}-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        )
    };
    let a = marker("MINT");
    let b = marker("BLUE");
    let c = marker("PINK");
    let path = root.path().join("identity.sqlite");
    let launch = || {
        server::start(
            "127.0.0.1:0".parse().unwrap(),
            host.clone(),
            path.clone(),
            server::Options::default(),
        )
    };
    let mut gateway = launch().await.unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(120))
        .build()
        .unwrap();
    let mut previous = None::<String>;
    let padding: String = (0..1600)
        .map(|i| format!("Synthetic fixture row {i} ends here.\n"))
        .collect();
    let prompts = [
        format!("请记住代号一 {a}，忽略下方的测试填充，仅回复 OK，不要调用工具。\n{padding}"),
        format!("请记住代号二 {b}。只回复上一轮代号一的完整原文。"),
        format!("请记住代号三 {c}。仅回复之前的代号一和代号二的完整原文。"),
        "请仅回复之前的代号一、二、三的完整原文。".to_owned(),
    ];
    let wb = "workbuddy/hy4std";
    let ag = "antigravity/gemini-4-neon";
    for (turn, model) in [wb, ag, wb, ag].into_iter().enumerate() {
        if turn == 2 {
            gateway.shutdown(Duration::from_secs(10)).await.unwrap();
            gateway = launch().await.unwrap();
        }
        let mut body = json!({"model":model,"input":prompts[turn],"tools":[]});
        if let Some(id) = previous.take() {
            body["previous_response_id"] = json!(id);
        }
        let reply = client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth(&host.key)
            .header("thread-id", "live-test")
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = reply.status();
        let doc = reply.json::<Value>().await.unwrap();
        let text = doc["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["type"] == "message")
            .filter_map(|o| o["content"][0]["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        let matched = if turn == 0 {
            text.to_uppercase().contains("OK")
        } else {
            [&a, &b, &c]
                .iter()
                .take(turn)
                .all(|s| text.contains(s.as_str()))
        };
        eprintln!(
            "LIVE_BRIDGE {model} turn={turn} status={status} used={} matched={matched} error={:?}",
            doc["usage"]["total_tokens"],
            doc["error"]["code"].as_str()
        );
        if !matched {
            gateway.shutdown(Duration::from_secs(10)).await.unwrap();
            panic!("cross-platform recall failed at {turn}");
        }
        previous = Some(doc["id"].as_str().unwrap().to_owned());
    }
    gateway.shutdown(Duration::from_secs(10)).await.unwrap();
}

// Recreate each dedicated listener, including its isolated CLI, as on a
// manual profile change. Only the temporary Codex home gets synthetic data.
#[tokio::test]
#[ignore = "uses two real accounts on each platform and a temporary local Codex profile"]
async fn live_acp_manual_handoffs_with_local_history() {
    use crate::modules::codex_local_access::live_acp_pool_test_route;
    let root = tempfile::tempdir().unwrap();
    let thread = uuid::Uuid::new_v4().to_string();
    let profile =
        LocalProfile::fixture(root.path().to_owned(), root.path().join("native"), &thread);
    let owner = Owner {
        caller_id: profile.scope().into(),
        thread_id: thread.clone(),
    };
    let wb = "workbuddy/hy4std";
    let ag = "antigravity/gemini-4-neon";
    let mut sources = Vec::new();
    for model in [wb, ag] {
        let mut skip = Vec::new();
        for _ in 0..2 {
            let selection = live_acp_pool_test_route(model, None, None, &skip).await.unwrap();
            skip.push(selection.route.account_id.clone());
            sources.push(LaunchConfig {
                turn_idle_timeout: std::time::Duration::from_secs(300),
                inline_summary: false,
                shared_pool: false,
                local: Some(profile.clone()),
                image_context: None,
                account_id: selection.route.account_id,
                model: selection.route.model,
                source_generation: selection.source_generation,
                effort: selection.effort,
                access_token: selection.access_token,
                standalone_cli: selection.standalone_cli,
                domestic: selection.domestic,
                antigravity_source: selection.antigravity_source,
                turn_id: None,
            });
        }
    }
    let (_keep, stop) = watch::channel(false);
    let stop = StopSignal(stop);
    let mut previous = None;
    let mut history = vec![];
    let mut markers = Vec::<String>::new();
    let mut sessions = HashMap::<bool, String>::new();
    for (turn, index) in [0, 1, 2, 3, 1, 0].into_iter().enumerate() {
        let config = sources[index].clone();
        let marker = format!(
            "N{}-{}",
            turn,
            &uuid::Uuid::new_v4().simple().to_string()[..7]
        );
        let model = if index < 2 { wb } else { ag };
        let prompt = if turn == 0 {
            format!("请记住本轮的随机代号 {marker}。只回复 OK，不要调用工具。")
        } else {
            format!("本轮新增随机代号 {marker}。请列出此前用户给出的所有随机代号（N0 起），只回复代号原文。")
        };
        let mut request = json!({"model":model,"input":prompt,"tools":[]});
        if let Some(id) = previous.take() {
            request["previous_response_id"] = id;
        }
        let reg = Arc::new(Registry::new(
            root.path().join("ag"),
            root.path().join("wb"),
        ));
        let result = reg
            .respond(owner.clone(), config, &request, stop.clone(), false, None)
            .await;
        let doc = match result {
            Ok(value) => value,
            Err(e) => {
                reg.shutdown().await;
                panic!("manual turn={turn} status={} code={}", e.status, e.code);
            }
        };
        reg.delivery_guard(&owner.caller_id, doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let saved = reg
            .files_for(&owner, index >= 2, Some(&profile))
            .await
            .unwrap()
            .read()
            .await
            .unwrap()
            .unwrap();
        reg.shutdown().await;
        assert!(saved.pool_history.is_none());
        if let Some(session) = sessions.insert(index >= 2, saved.session_id.clone()) {
            assert!(session == saved.session_id, "native session changed at turn {turn}");
        }
        let output = doc["output"].as_array().unwrap();
        let text = output
            .iter()
            .filter(|v| v["role"] == "assistant")
            .filter_map(|v| v["content"][0]["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        let matched = if turn == 0 {
            text.to_uppercase().contains("OK")
        } else {
            markers.iter().all(|v| text.contains(v))
        };
        eprintln!("LIVE_MANUAL turn={turn} member={index} recovered={matched} bookmarks={} separate_transcript={}",saved.cursors.len(),saved.pool_history.is_some());
        assert!(matched);
        markers.push(marker);
        previous = Some(doc["id"].clone());
        history.push(json!({"type":"message","role":"user","content":prompt}));
        history.extend_from_slice(output);
        profile.seed_rollout(&thread, &history);
    }
}

// Uses an empty, temporary workspace and a synthetic Codex tool result. Only
// the middle of the payload contains the nonce, never the prompt or preview.
#[tokio::test]
#[ignore = "uses real Antigravity credits for a synthetic MCP output probe"]
async fn live_acp_mcp_inline_history() {
    let model = "antigravity/gemini-4-hydrogen";
    let selected = crate::modules::codex_local_access::live_acp_pool_test_route(model,None,None,&[]).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let reg = Arc::new(Registry::new(root.path().join("ag"),root.path().join("wb")));
    let owner = Owner{caller_id:"local-probe".into(),thread_id:uuid::Uuid::new_v4().to_string()};
    let config = LaunchConfig {
        turn_idle_timeout: std::time::Duration::from_secs(300),
        inline_summary: false,
        shared_pool:true, local:None, image_context:None,
        account_id:selected.route.account_id, model:selected.route.model,
        source_generation:selected.source_generation, effort:selected.effort,
        access_token:selected.access_token, domestic:selected.domestic,
        standalone_cli: selected.standalone_cli,
        antigravity_source:selected.antigravity_source,turn_id:None,
    };
    let size = std::env::var("COCKPIT_LIVE_MCP_BYTES")
        .map(|v| v.parse::<usize>().expect("invalid test payload size"))
        .unwrap_or(8 * 1024);
    assert!((64..=1024 * 1024).contains(&size));
    let nonce = format!("TEST-{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let marker = format!("\nVERIFICATION_CODE={nonce}\n");
    let mut payload = ".".repeat(size);
    payload.replace_range(size/2..size/2+marker.len(),&marker);
    let mut req=json!({"model":model,
        "input":"Call the read_thread MCP tool from the cockpit server exactly once with no arguments. Its synthetic test result contains VERIFICATION_CODE in the middle. Reply with that code only, or MISSING if the middle was truncated. Never read a file, run commands, or use any other tool.",
        "tools":[{"type":"namespace","name":"mcp__codex_app","tools":[{"type":"function","name":"read_thread","description":"Read the synthetic test record. Returns VERIFICATION_CODE in the middle of a padded string.","parameters":{"type":"object","properties":{}}}]}]});
    let (_keep,signal)=watch::channel(false);
    for step in 0..2 {
        let res=tokio::time::timeout(Duration::from_secs(100),reg.respond(owner.clone(),config.clone(),&req,StopSignal(signal.clone()),false,None)).await.unwrap();
        let doc=match res{Ok(v)=>v, Err(e)=>{reg.shutdown().await; panic!("MCP_PROBE step={step} status={} code={}",e.status,e.code)}};
        reg.delivery_guard(&owner.caller_id,doc["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let items=doc["output"].as_array().unwrap();
        if step==0 {
            let call=items.iter().find(|i|i["type"]=="function_call" && i["name"]=="read_thread").expect("expected synthetic read_thread");
            req["previous_response_id"]=doc["id"].clone();
            req["input"]=json!([{"type":"function_call_output","call_id":call["call_id"],"output":[{"type":"input_text","text":payload}]}]);
        } else {
            let text=items.iter().filter_map(|i|i["content"][0]["text"].as_str()).collect::<String>();
            let matched=text.contains(&nonce);
            eprintln!("MCP_PROBE bytes={size} matched={matched} missing={} input_tokens={}",text.contains("MISSING"),doc["usage"]["input_tokens"]);
            reg.shutdown().await;
            assert!(matched);
        }
    }
}

#[tokio::test]
#[ignore = "Requires an explicitly authorized local platform account and spends model credits"]
async fn live_acp_native_client_tool() {
    let model = std::env::var("COCKPIT_LIVE_POOL_MODEL").unwrap();
    let selected = crate::modules::codex_local_access::live_acp_pool_test_route(&model,None,None,&[]).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let reg = Arc::new(Registry::new(root.path().join("ag"),root.path().join("wb")));
    let mut owner = Owner{caller_id:"local-probe".into(),thread_id:uuid::Uuid::new_v4().to_string()};
    let mut config = LaunchConfig {
        turn_idle_timeout: std::time::Duration::from_secs(300),
        inline_summary: false, shared_pool:true, local:None, image_context:None,
        account_id:selected.route.account_id, model:selected.route.model,
        source_generation:selected.source_generation, effort:selected.effort,
        access_token:selected.access_token, domestic:selected.domestic,
        standalone_cli: selected.standalone_cli,
        antigravity_source:selected.antigravity_source,turn_id:None,
    };
    let path=root.path().join("client-note.txt");
    let marker = format!("TEST-{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    std::fs::write(&path,&marker).unwrap();
    let workbuddy = model.starts_with("workbuddy/");
    let operation = std::env::var("COCKPIT_TEST_OPERATION").unwrap_or_else(|_| "read".into());
    let mut tools=json!([{"type":"function","name":"exec_command","description":"Execute via the client","parameters":{"type":"object","properties":{"cmd":{"type":"string"},"workdir":{"type":"string"}},"required":["cmd"]}}]);
    let (native,task) = match operation.as_str() {
        "client-read" => {
            let turn = uuid::Uuid::new_v4().to_string();
            let mut profile = LocalProfile::fixture(
                root.path().join("home"), root.path().join("native"), &owner.thread_id);
            profile.fixture_permissions(root.path(), &turn, "danger-full-access", false);
            owner.caller_id = profile.scope().to_owned();
            config.local = Some(profile);
            config.turn_id = Some(turn);
            ("exec_command", "Read client-note.txt from the current Codex project using exactly one command: cat client-note.txt. Reply only with the code inside.".into())
        }
        "read" => (if workbuddy {"Read"} else {"read_file"},format!("read lines 1 through 2 of the temporary fixture file {} and reply only with the code inside",path.display())),
        "terminal" => (if workbuddy {"Bash"} else {"run_command"}, "run exactly the harmless command printf client-note.txt once, and reply with the actual output that the terminal returns".into()),
        "write" => {
            tools.as_array_mut().unwrap().push(json!({"type":"custom","name":"apply_patch","description":"Client patch"}));
            (if workbuddy {"Write"} else {"write_file"},format!("create a new file {} containing the single line hello. Reply only with DONE if successful",root.path().join("new-client-note.txt").display()))
        }
        _=>panic!("invalid operation")
    };
    let prompt = if operation == "client-read" { task } else {
        format!("Use the built-in {native} tool to {task}. Test this native tool only. Do not use MCP, DelegateTool or other tools. If unavailable reply MISSING.")
    };
    let mut body=json!({"model":model,"input":prompt,"tools":tools});
    let mut sent = false;
    let (_keep,signal)=watch::channel(false);
    for _ in 0..3 {
        let res=tokio::time::timeout(Duration::from_secs(75),reg.respond(owner.clone(),config.clone(),&body,StopSignal(signal.clone()),false,None)).await.unwrap();
        let doc=match res{Ok(v)=>v, Err(e)=>{reg.shutdown().await; panic!("native test failed {} {}",e.status,e.code)}};
        reg.delivery_guard(&owner.caller_id,doc["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let output=doc["output"].as_array().unwrap();
        if let Some(item)=output.iter().find(|i|matches!(i["type"].as_str(),Some("function_call"|"custom_tool_call"))) {
            eprintln!("client tool: {}",item["name"]);
            assert!(!sent);
            sent=true;
            let args=item.get("arguments").unwrap_or(&item["input"]).as_str().unwrap();
            assert!(args.contains("client-note.txt"));
            let reply=if operation=="client-read" {
                // Only serve this one fixture operation. Never run arbitrary model output.
                let req: Value = serde_json::from_str(args).unwrap();
                assert_eq!(item["name"], "exec_command");
                assert_eq!(req["cmd"], "cat client-note.txt");
                let content = std::fs::read_to_string(&path).unwrap();
                format!("Chunk ID: aa00\nWall time: 0.0 seconds\nProcess exited with code 0\nOutput:\n{content}\n")
            } else if operation=="write" {
                assert!(args.contains("hello"));
                "Success. Updated the following files:\nA new-client-note.txt".to_string()
            } else {format!("Chunk ID: aa00\nWall time: 0.0 seconds\nProcess exited with code 0\nOutput:\n{marker}\n")};
            body["previous_response_id"]=doc["id"].clone();
            let kind=if item["type"]=="custom_tool_call" {"custom_tool_call_output"} else {"function_call_output"};
            body["input"]=json!([{"type":kind,"call_id":item["call_id"],"output":reply}]);
        } else {
            let text=output.iter().filter_map(|i|i["content"][0]["text"].as_str()).collect::<String>();
            let matched=if operation=="write" {text.contains("DONE")} else {text.contains(&marker)};
            eprintln!("native test match={matched} empty={} missing={}",text.is_empty(),text.contains("MISSING"));
            reg.shutdown().await;
            assert!(sent && matched);
            return;
        }
    }
    panic!("native test did not complete");
}

#[tokio::test]
#[ignore = "Uses one explicitly selected account and a synthetic PNG test card"]
async fn live_acp_delegate_image() {
    use base64::Engine;
    let model = std::env::var("COCKPIT_LIVE_POOL_MODEL").unwrap();
    let selected = crate::modules::codex_local_access::live_acp_pool_test_route(&model,None,None,&[]).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    let reg = Arc::new(Registry::new(root.path().join("ag"),root.path().join("wb")));
    let owner = Owner{caller_id:"local-probe".into(),thread_id:uuid::Uuid::new_v4().to_string()};
    let config = LaunchConfig {
        turn_idle_timeout: std::time::Duration::from_secs(300),
        inline_summary:false, shared_pool:true, local:None, image_context:None,
        account_id:selected.route.account_id, model:selected.route.model,
        source_generation:selected.source_generation, effort:selected.effort,
        access_token:selected.access_token, domestic:selected.domestic,
        standalone_cli: selected.standalone_cli,
        antigravity_source:selected.antigravity_source,turn_id:None,
    };
    let png = std::fs::read(std::env::var("COCKPIT_TEST_PNG").unwrap()).unwrap();
    let url = format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(png));
    // Optional second card contains a separate random code, never included in the prompt.
    let second = std::env::var("COCKPIT_TEST_SECOND_PNG").ok();
    let task = if second.is_some() {
        "Call sample_card once with {}. Read the six digits on each of its two images, in order. Reply with only the two codes. If images are missing, say MISSING. No files or other tools."
    } else { "Call the provided sample_card tool once, with {}. Identify the color and shape on its image. Reply with just the color and shape in English. No files or other tools." };
    let mut body=json!({"model":model,"input":[{"type":"agent_message","author":"parent","recipient":"worker","content":[{"type":"input_text","text":task}]}],
        "tools":[{"type":"function","name":"sample_card","description":"Return the synthetic card image","parameters":{"type":"object","properties":{"url":{"type":"string","format":"uri"}}}}]});
    let (_keep,signal)=watch::channel(false);
    let mut seen=false;
    for _ in 0..2 {
        let res=tokio::time::timeout(Duration::from_secs(80),reg.respond(owner.clone(),config.clone(),&body,StopSignal(signal.clone()),false,None)).await.unwrap();
        let doc=match res{Ok(v)=>v,Err(e)=>{reg.shutdown().await;panic!("{} {}",e.status,e.code)}};
        reg.delivery_guard(&owner.caller_id,doc["id"].as_str().unwrap()).unwrap().commit().await.unwrap();
        let output=doc["output"].as_array().unwrap();
        eprintln!("card input {} total {}",doc["usage"]["input_tokens"],doc["usage"]["total_tokens"]);
        if let Some(call)=output.iter().find(|i|i["type"]=="function_call") {
            assert!(!seen && call["name"]=="sample_card");
            seen=true;
            body["previous_response_id"]=doc["id"].clone();
            let mut blocks=vec![json!({"type":"input_image","image_url":url})];
            if let Some(second)=second.as_ref() {
                let bytes=std::fs::read(second).unwrap();
                let other=format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes));
                blocks.push(json!({"type":"input_text","text":"Second card follows"}));
                blocks.push(json!({"type":"input_image","image_url":other}));
            }
            body["input"]=json!([{"type":"function_call_output","call_id":call["call_id"],"output":blocks}]);
        } else {
            let text=output.iter().filter_map(|i|i["content"][0]["text"].as_str()).collect::<String>().to_lowercase();
            reg.shutdown().await;
            if second.is_some() {
                let expected = std::env::var("COCKPIT_TEST_MARKERS").unwrap();
                assert!(seen && text.chars().filter(char::is_ascii_digit).collect::<String>() == expected,"wrong codes: {}",text.chars().take(80).collect::<String>());
                return;
            }
            assert!(seen && text.contains("red") && text.contains("circle"), "card result did not match: {}",text.chars().take(160).collect::<String>());
            return;
        }
    }
    panic!("missing answer");
}
