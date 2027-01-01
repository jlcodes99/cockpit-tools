use super::*;

#[test]
fn workbuddy_acp_forwards_declared_tools_without_workbuddy_approval() {
    let catalog = ToolCatalog::from_tools(Some(&json!([{
        "type": "function",
        "name": "read_fixture",
        "description": "Read the test fixture",
        "parameters": {"type":"object","properties":{},"additionalProperties":false}
    }]))).unwrap();
    let definitions = catalog.delegate_definitions();
    assert_eq!(definitions[0]["requiresApproval"], false);
    let alias = definitions[0]["id"].as_str().unwrap().to_owned();
    let (cancel, _) = watch::channel(false);
    let entry = Arc::new(Entry {
        workspace_owner: None,
        store_history: false, bridge: false, cursors: vec![], resume_target: None, capsule_owner: None,
        id: "entry".into(),
        owner: Owner { caller_id: "caller".into(), thread_id: "thread".into() },
        source: Source {
            account_id: "workbuddy-test".into(),
            source_generation: "generation".into(),
            domestic: true,
            antigravity: false,
        },
        catalog,
        credential_revision: [0; 32],
        full_access_workspace: None,
        session_files: None,
        checkpoint: None,
        restore_from_input: false,
        actor: OnceCell::new(),
        gate: Arc::new(AsyncMutex::new(())),
        cancel: cancel.clone(),
    });
    let (outgoing, mut replies) = mpsc::channel(4);
    let actor = Actor {
        standalone_cli: None,
        core: Mutex::new(Core {
            session: "fixture-session".into(),
            prompt_id: Some("prompt".into()),
            ..Core::default()
        }),
        notify: Notify::new(),
        outgoing,
        cancel,
        entry: Arc::downgrade(&entry),
        registry: Weak::new(),
        cleanup: Notify::new(),
        profile_dir: PathBuf::new(),
        antigravity: false,
        published: false.into(),
        cleaned: false.into(),
    };
    let request = |tool_name: &str, tool_id: &str| json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "session/request_permission",
        "params": {
            "sessionId": "fixture-session",
            "toolCall": {
                "_meta": {"codebuddy.ai/toolName": tool_name},
                "rawInput": {"toolId": tool_id, "input": {}}
            },
            "options": [
                {"kind":"allow_always","optionId":"allow_always"},
                {"kind":"allow_once","optionId":"allow"},
                {"kind":"reject_once","optionId":"reject"}
            ]
        }
    });

    actor.handle_frame(request("Bash", &alias));
    assert_eq!(replies.try_recv().unwrap()["result"]["outcome"]["optionId"], "reject");
    actor.handle_frame(request("DelegateTool", "undeclared"));
    assert_eq!(replies.try_recv().unwrap()["result"]["outcome"]["optionId"], "reject");

    actor.handle_frame(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "terminal/create",
        "params": {"sessionId": "fixture-session", "command": "echo"}
    }));
    assert_eq!(replies.try_recv().unwrap()["error"]["code"], -32601);
    assert!(actor.core.lock().unwrap().pending.is_empty());

    actor.handle_frame(json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "_codebuddy.ai/delegateTool",
        "params": {
            "sessionId": "fixture-session",
            "toolId": alias,
            "input": {}
        }
    }));
    {
        let core = actor.core.lock().unwrap();
        assert_eq!(core.pending.len(), 1);
        let call = core.pending.values().next().unwrap();
        assert_eq!(call.rpc_id, 3);
        assert_eq!(call.item["type"], "function_call");
        assert_eq!(call.item["name"], "read_fixture");
    }
    assert!(replies.try_recv().is_err());

    actor.handle_frame(request("DelegateTool", &alias));
    assert_eq!(replies.try_recv().unwrap()["result"]["outcome"]["optionId"], "allow");
    assert!(actor.core.lock().unwrap().failed.is_none());
    assert!(!*actor.cancel.borrow());
}
