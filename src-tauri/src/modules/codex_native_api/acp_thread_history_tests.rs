use super::*;

async fn message(
    reg: &Arc<Registry>,
    owner: &Owner,
    config: &LaunchConfig,
    mut body: Value,
) -> Value {
    let platform = if config.antigravity_source.is_some() {
        "antigravity"
    } else {
        "workbuddy"
    };
    body["model"] = json!(format!("{platform}/fixture-model"));
    body["tools"] = json!([{"type":"function","name":"exec_command",
        "parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}}]);
    let (_keep, signal) = watch::channel(false);
    let doc = tokio::time::timeout(
        Duration::from_secs(15),
        reg.respond(
            owner.clone(),
            config.clone(),
            &body,
            StopSignal(signal),
            false,
            None,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    // A history read or an old command dispatched to Codex would appear here.
    assert_eq!(
        doc["output"].as_array().unwrap().len(),
        1,
        "{platform}: {doc}"
    );
    assert_eq!(doc["output"][0]["type"], "message", "{platform}: {doc}");
    reg.delivery_guard(&owner.caller_id, doc["id"].as_str().unwrap())
        .unwrap()
        .commit()
        .await
        .unwrap();
    doc
}

#[test]
fn acp_thread_history_only_registers_client_tools() {
    let empty = ToolCatalog::from_request(&json!({"tools":[]})).unwrap();
    assert!(empty.delegate_definitions().is_empty() && empty.mcp_definitions().is_empty());
    let tools = (0..128)
        .map(|i| json!({"type":"function","name":format!("tool_{i}")}))
        .collect::<Vec<_>>();
    let catalog = ToolCatalog::from_request(&json!({"tools":tools})).unwrap();
    assert_eq!(catalog.delegate_definitions().len(), 128);
    assert_eq!(catalog.mcp_definitions().len(), 128);
    assert!(!catalog.can_query_codex());
    let direct = ToolCatalog::from_request(
        &json!({"tools":[{"type":"function","name":"mcp__codex_app__read_thread"}]}),
    )
    .unwrap();
    assert!(direct.can_query_codex());
}

#[tokio::test]
async fn acp_thread_history_handoff_discovers_official_tool_in_client() {
    for (from, to) in [("workbuddy", "antigravity"), ("antigravity", "workbuddy")] {
        let root = tempfile::tempdir().unwrap();
        let thread = uuid::Uuid::new_v4().to_string();
        let profile = LocalProfile::fixture(
            root.path().join("home"),
            root.path().join("native"),
            &thread,
        );
        let owner = Owner {
            caller_id: profile.scope().into(),
            thread_id: thread.clone(),
        };
        let mut old = platform_config(from);
        old.local = Some(profile.clone());
        let mut target = platform_config(to);
        target.local = Some(profile);
        let reg = registry(root.path());
        let first = message(
            &reg,
            &owner,
            &old,
            json!({"input":"original client request"}),
        )
        .await;
        let mut body = json!({"input":"official handoff probe","model":format!("{to}/fixture-model"),
            "previous_response_id":first["id"],
            "tools":[{"type":"tool_search","execution":"client",
            "parameters":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}}]});
        let (_keep, signal) = watch::channel(false);
        for step in 0..3 {
            let reply = tokio::time::timeout(
                Duration::from_secs(10),
                reg.respond(
                    owner.clone(),
                    target.clone(),
                    &body,
                    StopSignal(signal.clone()),
                    false,
                    None,
                ),
            )
            .await
            .unwrap()
            .unwrap();
            reg.delivery_guard(&owner.caller_id, reply["id"].as_str().unwrap())
                .unwrap()
                .commit()
                .await
                .unwrap();
            let item = &reply["output"][0];
            body["previous_response_id"] = reply["id"].clone();
            match step {
                0 => {
                    assert_eq!(item["type"], "tool_search_call");
                    body["input"] = json!([{"type":"tool_search_output","execution":"client","status":"completed",
                        "call_id":item["call_id"],"tools":[{"type":"namespace","name":"mcp__codex_app","tools":[
                            {"type":"function","name":"read_thread","parameters":{"type":"object","properties":{
                            "threadId":{"type":"string"}},"required":["threadId"]}}]}]}]);
                }
                1 => {
                    assert_eq!(item["namespace"], "mcp__codex_app");
                    assert_eq!(item["name"], "read_thread");
                    let args: Value =
                        serde_json::from_str(item["arguments"].as_str().unwrap()).unwrap();
                    assert_eq!(args["threadId"], thread);
                    let page =
                        json!({"items":[{"text":"前".repeat(4800)},{"text":"verified answer"}],
                        "nextItemCursor":"next-page"})
                        .to_string();
                    body["input"] = json!([{"type":"function_call_output","call_id":item["call_id"],
                        "output":[{"type":"input_text","text":page}]}]);
                }
                _ => assert_eq!(item["content"][0]["text"], "verified answer"),
            }
        }
        reg.shutdown().await;
    }
}

#[tokio::test]
async fn acp_only_workbuddy_changes_cli_permissions_on_verified_full_access_transitions() {
    for platform in ["workbuddy", "antigravity"] {
        for shared in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let cwd = root.path().join("probe-project");
            std::fs::create_dir(&cwd).unwrap();
            let thread = uuid::Uuid::new_v4().to_string();
            let mut profile = LocalProfile::fixture(
                root.path().join("home"),
                root.path().join("native"),
                &thread,
            );
            let owner = Owner {
                caller_id: profile.scope().into(),
                thread_id: thread,
            };
            let mut config = platform_config(platform);
            config.shared_pool = shared;
            let reg = registry(root.path());
            let mut previous = Value::Null;
            let mut pid = Value::Null;
            let (_running, signal) = watch::channel(false);
            for (i, (mode, auto, full, changed)) in [
                ("workspace-write", false, false, false),
                ("workspace-write", true, false, false),
                ("danger-full-access", false, true, true),
                ("danger-full-access", false, true, false),
                ("read-only", false, false, true),
            ]
            .into_iter()
            .enumerate()
            {
                let turn = uuid::Uuid::new_v4().to_string();
                profile.fixture_permissions(&cwd, &turn, mode, auto);
                config.local = Some(profile.clone());
                config.turn_id = Some(turn);
                let mut body = json!({"input":format!("check permission mode {i}")});
                if i > 0 {
                    body["previous_response_id"] = previous;
                }
                body["model"] = json!(format!("{platform}/fixture-model"));
                body["tools"] = json!([{"type":"function","name":"exec_command",
                    "parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}}]);
                let doc = reg
                    .respond(
                        owner.clone(),
                        config.clone(),
                        &body,
                        StopSignal(signal.clone()),
                        false,
                        None,
                    )
                    .await
                    .unwrap();
                reg.delivery_guard(&owner.caller_id, doc["id"].as_str().unwrap())
                    .unwrap()
                    .commit()
                    .await
                    .unwrap();
                let result: Value =
                    serde_json::from_str(doc["output"][0]["content"][0]["text"].as_str().unwrap())
                        .unwrap();
                assert_eq!(
                    result["fullAccess"], full && platform == "workbuddy",
                    "{platform} shared={shared} turn={i}"
                );
                assert_eq!(result["project"], false);
                if i > 0 {
                    assert_eq!(
                        pid != result["pid"],
                        changed && platform == "workbuddy",
                        "{platform} shared={shared} turn={i}"
                    );
                }
                pid = result["pid"].clone();
                previous = doc["id"].clone();
            }
            reg.shutdown().await;
        }
    }
}

#[tokio::test]
#[ignore = "requires COCKPIT_FIXTURE_CODEX and an isolated COCKPIT_TOOLS_TEST_DATA_DIR"]
async fn acp_permissions_from_real_codex_request() {
    use super::super::super::{
        acp_local_history::{profile_grant, PROFILE_HEADER},
        server,
    };
    let codex = std::env::var_os("COCKPIT_FIXTURE_CODEX").unwrap();
    let root =
        tempfile::tempdir_in(std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR").unwrap()).unwrap();
    let project = root.path().join("probe-project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("client-visible.txt"), "client-file\n").unwrap();
    let mut gateway = server::start(
        "127.0.0.1:0".parse().unwrap(),
        Arc::new(TransportHost(None)),
        root.path().join("identity.sqlite"),
        server::Options::default(),
    )
    .await
    .unwrap();
    for platform in ["antigravity", "workbuddy"] {
        let home = root.path().join(platform);
        std::fs::create_dir(&home).unwrap();
        let model = format!("{platform}/fixture-model");
        let grant = profile_grant(&home, "fixture-key", None).unwrap();
        std::fs::write(
            home.join("config.toml"),
            format!(
                r#"
model = "{model}"
model_provider = "codex_local_access"
check_for_update_on_startup = false
approval_policy = "never"
[model_providers.codex_local_access]
name = "local test"
base_url = "http://{}/v1"
experimental_bearer_token = "fixture-key"
wire_api = "responses"
supports_websockets = false
http_headers = {{ "{PROFILE_HEADER}" = "{grant}" }}
"#,
                gateway.addr
            ),
        )
        .unwrap();
        crate::modules::codex_local_access::configure_fixture_acp_profile(&home, &model).unwrap();
        for mode in ["danger-full-access", "workspace-write"] {
            let mut cmd = Command::new(&codex);
            cmd.env_clear()
                .env("CODEX_HOME", &home)
                .env("HOME", &home)
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .current_dir(&project)
                .args([
                    "exec",
                    "--json",
                    "--skip-git-repo-check",
                    "--sandbox",
                    mode,
                    "check permission mode and check client records",
                ])
                .kill_on_drop(true);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.as_std_mut().creation_flags(0x08000000);
            }
            let output = tokio::time::timeout(Duration::from_secs(20), cmd.output())
                .await
                .unwrap()
                .unwrap();
            assert!(
                output.status.success(),
                "{platform} {mode}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let events: Vec<Value> = String::from_utf8_lossy(&output.stdout).lines()
                .map(|line| serde_json::from_str(line).unwrap()).collect();
            let completed: Vec<_> = events.iter().filter(|e| e["type"] == "item.completed")
                .map(|e| &e["item"]).collect();
            let commands: Vec<_> = completed.iter().filter(|item| item["type"] == "command_execution")
                .map(|item| item["command"].as_str().unwrap()).collect();
            if platform == "antigravity" {
                assert_eq!(commands.len(), 2, "{mode}: {events:?}");
                assert!(commands[0].contains("cat client-visible.txt"));
                assert!(commands[1].contains("printf"));
            } else {
                assert!(commands.is_empty());
            }
            let answer = completed.iter().find(|item| item["type"] == "agent_message").unwrap();
            let response: Value = serde_json::from_str(answer["text"].as_str().unwrap()).unwrap();
            assert_eq!(
                response["fullAccess"],
                mode == "danger-full-access" && platform == "workbuddy",
                "{platform} {mode}"
            );
        }
    }
    gateway.shutdown(Duration::from_secs(3)).await.unwrap();
}

#[tokio::test]
async fn acp_directory_returns_only_the_requested_namespaced_call_to_codex() {
    let tools = (0..309)
        .map(|i| {
            json!({"type":"function","name":format!("lookup_{i}"),
        "parameters":{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}})
        })
        .collect::<Vec<_>>();
    let tools = json!([{"type":"namespace","name":"inventory","tools":tools}]);
    for platform in ["antigravity", "workbuddy"] {
        let root = tempfile::tempdir().unwrap();
        let reg = registry(root.path());
        let owner = Owner {
            caller_id: "consumer".into(),
            thread_id: "query".into(),
        };
        let config = platform_config(platform);
        let (_running, rx) = watch::channel(false);
        let mut body = json!({"model":format!("{platform}/fixture-model"),"tools":tools,
            "input":"search oversized catalog"});
        let call = reg
            .respond(
                owner.clone(),
                config.clone(),
                &body,
                StopSignal(rx.clone()),
                false,
                None,
            )
            .await
            .unwrap();
        assert_eq!(call["output"].as_array().unwrap().len(), 1);
        let item = &call["output"][0];
        assert_eq!(item["type"], "function_call");
        assert_eq!(item["namespace"], "inventory");
        assert_eq!(item["name"], "lookup_308");
        assert_eq!(item["arguments"], r#"{"id":42}"#);
        reg.delivery_guard(&owner.caller_id, call["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        body["previous_response_id"] = call["id"].clone();
        body["input"] =
            json!([{"type":"function_call_output","call_id":item["call_id"],"output":"confirmed"}]);
        let answer = reg
            .respond(owner.clone(), config, &body, StopSignal(rx), false, None)
            .await
            .unwrap();
        assert_eq!(
            answer["output"][0]["content"][0]["text"],
            "inventory reply: confirmed"
        );
        reg.shutdown().await;
    }
}
