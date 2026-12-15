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
