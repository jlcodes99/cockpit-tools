use super::*;

const GRAMMAR: &str = r#"start: pragma_source | plain_source
pragma_source: PRAGMA_LINE NEWLINE SOURCE
plain_source: SOURCE

PRAGMA_LINE: /[ \t]*\/\/ @exec:[^\r\n]*/
NEWLINE: /\r?\n/
SOURCE: /[\s\S]+/"#;

fn message() -> Value {
    json!({"type":"function","name":"send_message","parameters":{"type":"object",
        "properties":{"message":{"type":"string","encrypted":true,"minLength":2}}}})
}

fn exec() -> Value {
    json!({"type":"namespace","name":"functions","tools":[{"type":"custom","name":"exec",
        "format":{"type":"grammar","syntax":"lark","definition":GRAMMAR}}]})
}

fn parse(mut body: Value) -> Result<ToolCatalog, ServiceError> {
    super::super::client_tool_discovery::promote(&mut body)?;
    ToolCatalog::from_request(&body)
}

#[test]
fn acp_description_limit_counts_utf8_bytes_before_appending_grammar() {
    for model in ["antigravity/gemini-4-neon", "workbuddy/example"] {
        let mut group = exec();
        let text = "界".repeat(349_525) + "a";
        group["tools"][0]["description"] = json!(text);
        let catalog = parse(json!({"model":model,"tools":[group]})).unwrap();
        let tool = catalog.tools.values().find(|t| t.name == "exec").unwrap();
        assert!(tool.description.starts_with(&text));
        assert!(tool.description.ends_with(GRAMMAR));

        group["tools"][0]["description"] = json!(text + "b");
        let err = parse(json!({"model":model,"tools":[group]})).unwrap_err();
        assert_eq!((err.status, err.code), (400, "workbuddy_delegate_invalid"));
        assert_eq!(
            err.message,
            "functions.exec.description: expected at most 1048576 UTF-8 bytes, got 1048577 bytes"
        );
    }
}

#[test]
fn acp_namespace_description_preserves_text_up_to_the_utf8_limit() {
    let mut group = exec();
    let text = "界".repeat(5461) + "a";
    group["description"] = json!(text);
    let catalog = parse(json!({"tools":[group]})).unwrap();
    let tool = catalog.tools.values().find(|t| t.name == "exec").unwrap();
    assert_eq!(tool.namespace_description.as_deref(), Some(text.as_str()));

    group["description"] = json!(text + "b");
    let err = parse(json!({"tools":[group]})).unwrap_err();
    assert_eq!((err.status, err.code), (400, "workbuddy_delegate_invalid"));
    assert_eq!(
        err.message,
        "functions.description: expected at most 16384 UTF-8 bytes, got 16385 bytes"
    );
}

#[test]
fn acp_description_errors_report_types_without_echoing_values() {
    for (value, kind) in [
        (Value::Null, "null"),
        (json!(true), "boolean"),
        (json!(42), "number"),
        (json!(["sensitive"]), "array"),
        (json!({"sensitive":"value"}), "object"),
    ] {
        let mut tool = message();
        tool["description"] = value;
        let err = parse(json!({"tools":[tool]})).unwrap_err();
        assert_eq!(
            err.message,
            format!("send_message.description: expected a string, got {kind}")
        );
    }
    let mut group = exec();
    group["description"] = json!(false);
    let err = parse(json!({"tools":[group]})).unwrap_err();
    assert_eq!(
        err.message,
        "functions.description: expected a string, got boolean"
    );
}

#[test]
fn acp_description_checks_only_apply_to_effective_declarations() {
    let mut historical = exec();
    historical["tools"][0]["description"] = json!("x".repeat(MAX_BYTES + 1));
    let input = json!([{"type":"additional_tools","tools":[historical]}]);
    // A current declaration without a description supersedes the historical one.
    parse(json!({"tools":[exec()],"input":input})).unwrap();
    // Without a current declaration the historical tool is promoted and validated.
    let err = parse(json!({"input":input})).unwrap_err();
    assert_eq!(
        err.message,
        "functions.exec.description: expected at most 1048576 UTF-8 bytes, got 1048577 bytes"
    );
}

#[test]
fn acp_collaboration_messages_reach_codex_as_plaintext_on_every_response_event() {
    let task = "检查 main 相对 origin/main 的变更。\n保留未提交的文件。";
    for (namespace, name, plaintext) in [
        ("collaboration", "spawn_agent", true),
        ("collaboration", "send_message", true),
        ("collaboration", "followup_task", true),
        ("collaboration", "wait_agent", false),
        ("other", "send_message", false),
    ] {
        let mut tool = message();
        tool["name"] = json!(name);
        let catalog =
            parse(json!({"tools":[{"type":"namespace","name":namespace,"tools":[tool]}]})).unwrap();
        let alias = &catalog.mcp_definitions()[0]["name"];
        let args = json!({"message":task});
        let call = catalog
            .route_call(
                &json!({"toolId":alias,"input":args}),
                "call_review",
                &ToolCatalog::default(),
                true,
            )
            .unwrap();
        let doc = response_document("resp_wb_review", "antigravity/fixture-model", vec![call]);
        let stream = response_events(&doc).unwrap();
        let events: Vec<Value> = stream
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .map(|data| serde_json::from_str(data).unwrap())
            .collect();
        let items = events
            .iter()
            .filter_map(|event| match event["type"].as_str()? {
                "response.output_item.added" | "response.output_item.done" => Some(&event["item"]),
                "response.completed" => Some(&event["response"]["output"][0]),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(items.len(), 3);
        for item in items {
            assert_eq!(
                item.get("encrypted_function_args"),
                plaintext.then_some(&json!([])),
                "{namespace}.{name}"
            );
        }
        assert_eq!(
            serde_json::from_str::<Value>(doc["output"][0]["arguments"].as_str().unwrap()).unwrap(),
            args
        );
    }
}

#[test]
fn acp_codex_encrypted_annotation_keeps_validation() {
    let catalog = parse(json!({"tools":[message()]})).unwrap();
    assert_eq!(
        catalog.client_tool("send_message").unwrap().schema["properties"]["message"]["encrypted"],
        true
    );
    assert!(catalog
        .client_item("send_message", json!({"message":"ok"}), "call_ok")
        .is_some());
    assert!(catalog
        .client_item("send_message", json!({"message":"x"}), "call_bad")
        .is_none());
    let guard = json!({"type":"function","name":"guard","parameters":{"type":"object","required":"invalid"}});
    let err = parse(json!({"tools":[message(),guard]})).unwrap_err();
    assert!(
        err.message.contains("Schema required must be an array"),
        "{err:?}"
    );
    assert!(err.message.contains("guard.parameters.required"), "{err:?}");
    let mut bad = message();
    bad["parameters"]["properties"]["message"]["encrypted"] = json!("sensitive-value");
    let err = parse(json!({"tools":[bad]})).unwrap_err();
    assert!(
        err.message
            .contains("send_message.parameters.properties.message.encrypted"),
        "{err:?}"
    );
    assert!(!err.message.contains("sensitive-value"));
}

#[test]
fn acp_codex_exec_round_trips_top_level_and_multiple_groups() {
    for body in [
        json!({"tools":[message(),exec()],"input":"OK"}),
        json!({"input":[{"type":"additional_tools","role":"developer","id":"test1","tools":[message()]},
            {"type":"additional_tools","role":"developer","id":"test2","tools":[exec()]},
            {"role":"user","content":"OK"}]}),
    ] {
        let catalog = parse(body).unwrap();
        assert!(catalog.supports("send_message"));
        let tool = catalog.tools.values().find(|t| t.name == "exec").unwrap();
        assert!(tool.description.contains(GRAMMAR));
        let params = |s: &str| json!({"toolId":tool.alias,"input":{"input":s}});
        for source in ["text(1)", "// @exec: {}\r\ntext('你好')\n"] {
            let item = catalog.call_item(&params(source), "call_js").unwrap();
            assert_eq!(item["type"], "custom_tool_call");
            assert_eq!(item["namespace"], "functions");
            assert_eq!(item["name"], "exec");
            assert_eq!(item["input"], source);
        }
        for source in ["", "// @exec: {}", "  // @exec: {}\n"] {
            assert!(catalog.checked_call(&params(source), true).is_err());
            assert!(catalog.call_item(&params(source), "call_js").is_err());
        }
    }
}

#[test]
fn acp_codex_exec_does_not_accept_other_grammars_or_namespaces() {
    let mut other = exec();
    other["name"] = json!("other");
    assert!(parse(json!({"tools":[other]})).is_err());
    let mut bad = exec();
    bad["tools"][0]["format"]["definition"] = json!("start: SECRET");
    let err = parse(json!({"tools":[bad]})).unwrap_err();
    assert!(
        err.message.contains("functions.exec.format.definition"),
        "{err:?}"
    );
    assert!(!err.message.contains("SECRET"));
}
