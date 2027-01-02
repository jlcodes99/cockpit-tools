// One-off provider connectivity tests. These do not start or stop profile gateways.
fn push_unique_model_id(values: &mut Vec<String>, seen: &mut HashSet<String>, model: &str) {
    let model = model.trim();
    if model.is_empty() {
        return;
    }
    if seen.insert(model.to_ascii_lowercase()) {
        values.push(model.to_string());
    }
}

fn model_provider_gateway_test_models(model_id: &str, model_catalog: &[String]) -> Vec<String> {
    let mut values = Vec::new();
    let mut seen = HashSet::new();
    push_unique_model_id(&mut values, &mut seen, model_id);
    for model in model_catalog {
        push_unique_model_id(&mut values, &mut seen, model);
    }
    values
}

fn model_provider_gateway_test_account_id(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> String {
    format!(
        "model_provider_test_{}",
        stable_uuid_from_text(&format!(
            "{}\n{}\n{}",
            request.run_id.trim(),
            request.provider_id.trim(),
            request.api_key_id.as_deref().unwrap_or_default().trim()
        ))
    )
}

fn build_model_provider_gateway_test_account(
    request: &CodexModelProviderGatewayChatTestRequest,
    account_id: String,
    models: Vec<String>,
) -> CodexAccount {
    let provider_name = request.provider_name.trim();
    let mut account = CodexAccount::new_api_key(
        account_id,
        format!("{}@model-provider-test.local", request.provider_id.trim()),
        request.api_key.trim().to_string(),
        CodexApiProviderMode::Custom,
        Some(request.base_url.trim().to_string()),
        Some(request.provider_id.trim().to_string()),
        Some(provider_name.to_string()),
        models,
    );
    account.api_wire_api = Some(request.wire_api.trim().to_string());
    account.api_auth_scheme = request.auth_scheme.clone();
    account.account_name = Some(format!(
        "Model Provider Test: {}",
        if provider_name.is_empty() {
            request.provider_id.trim()
        } else {
            provider_name
        }
    ));
    account
}

fn provider_gateway_test_api_key_id(request: &CodexModelProviderGatewayChatTestRequest) -> String {
    let source = format!(
        "{}\n{}\n{}",
        request.run_id.trim(),
        request.provider_id.trim(),
        request.model_id.trim()
    );
    format!("model_provider_test_{}", stable_uuid_from_text(&source))
}

fn provider_gateway_test_api_key_label(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> String {
    let provider = request.provider_name.trim();
    let key_label = request
        .api_key_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| request.api_key_id.as_deref().map(str::trim))
        .filter(|value| !value.is_empty());
    match (provider.is_empty(), key_label) {
        (false, Some(key_label)) => format!("Model Provider Test: {} / {}", provider, key_label),
        (false, None) => format!("Model Provider Test: {}", provider),
        (true, Some(key_label)) => format!("Model Provider Test: {}", key_label),
        (true, None) => "Model Provider Test".to_string(),
    }
}

fn model_provider_test_uses_provider_gateway(
    request: &CodexModelProviderGatewayChatTestRequest,
) -> bool {
    matches!(request.wire_api.trim(), "chat_completions" | "anthropic")
}

fn model_provider_direct_test_client_model() -> String {
    crate::modules::codex_wakeup::DEFAULT_WAKEUP_MODEL.to_string()
}

fn build_model_provider_gateway_test_collection(
    request: &CodexModelProviderGatewayChatTestRequest,
    account: &CodexAccount,
    provider_gateway: Option<CodexLocalAccessProviderGateway>,
    client_model_id: &str,
) -> Result<CodexLocalAccessCollection, String> {
    let mut collection = new_empty_local_access_collection()?;
    if let Some(template) = load_collection_from_disk()? {
        apply_provider_gateway_template_settings(&mut collection, &template);
    }

    let now = now_ms();
    collection.enabled = true;
    collection.port = allocate_random_local_port(CODEX_LOCAL_ACCESS_LOCALHOST_BIND_HOST)?;
    collection.access_scope = CodexLocalAccessScope::Localhost;
    collection.client_base_url_host = CodexLocalAccessClientBaseUrlHost::default();
    collection.gateway_mode = CodexLocalAccessGatewayMode::Native;
    collection.image_generation_mode = CodexLocalAccessImageGenerationMode::Enabled;
    collection.account_ids.clear();
    collection.custom_routing_rules.clear();
    collection.account_model_rules.clear();
    collection.api_keys.clear();
    collection.model_aliases.clear();
    collection.excluded_models.clear();
    collection.bound_oauth_account_id = None;
    collection.api_key = generate_local_api_key();
    if provider_gateway.is_none() && !client_model_id.eq_ignore_ascii_case(request.model_id.trim()) {
        collection.model_aliases.push(CodexLocalAccessModelAlias {
            source_model: request.model_id.trim().to_string(),
            alias: client_model_id.trim().to_string(),
            fork: false,
        });
    }
    collection.api_keys.push(CodexLocalAccessApiKey {
        workbuddy_delegate: None,
        acp_desktop_catalog: None,
        switch_notice_mode: Default::default(),
        max_reasoning_effort: None,
        id: provider_gateway_test_api_key_id(request),
        label: provider_gateway_test_api_key_label(request),
        key: collection.api_key.clone(),
        provider_gateway,
        model_routing: None,
        inherit_account_pool: Some(false),
        account_pool_id: None,
        account_ids: vec![account.id.clone()],
        priority_account_ids: Vec::new(),
        preferred_account_id: None,
        model_prefix: None,
        allowed_models: vec![client_model_id.trim().to_string()],
        excluded_models: Vec::new(),
        token_limit: None,
        token_used: 0,
        budget: Default::default(),
        budget_usage: Default::default(),
        enabled: true,
        created_at: now,
        updated_at: now,
        last_used_at: None,
    });
    collection.updated_at = now;
    Ok(collection)
}

fn extract_provider_gateway_test_output_text(body: &Value) -> Option<String> {
    if let Some(text) = body
        .get("output_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(text.to_string());
    }
    let mut parts = Vec::new();
    if let Some(items) = body.get("output").and_then(Value::as_array) {
        for item in items {
            if let Some(content) = item.get("content").and_then(Value::as_array) {
                for part in content {
                    if let Some(text) = part
                        .get("text")
                        .or_else(|| part.get("content"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                    {
                        parts.push(text.to_string());
                    }
                }
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(""))
    }
}

fn extract_provider_gateway_test_error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| {
                    error
                        .get("message")
                        .or_else(|| error.get("detail"))
                        .or_else(|| error.get("code"))
                })
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(1000).collect::<String>())
}

fn add_model_provider_test_header(
    builder: reqwest::RequestBuilder,
    name: &'static str,
    value: &str,
) -> reqwest::RequestBuilder {
    let value = value.trim();
    if value.is_empty() {
        return builder;
    }
    match HeaderValue::from_str(value) {
        Ok(value) => builder.header(HeaderName::from_static(name), value),
        Err(_) => builder,
    }
}

pub async fn run_model_provider_gateway_chat_test(
    request: CodexModelProviderGatewayChatTestRequest,
) -> Result<CodexModelProviderGatewayChatTestResult, String> {
    let run_id = request.run_id.trim().to_string();
    if is_model_provider_chat_test_cancelled(&run_id) {
        return Err(MODEL_PROVIDER_CHAT_TEST_CANCELLED_ERROR.to_string());
    }
    let model_id = request.model_id.trim();
    if model_id.is_empty() {
        return Err("测试模型不能为空".to_string());
    }
    if request.api_key.trim().is_empty() {
        return Err("供应商缺少 API Key".to_string());
    }

    let models = model_provider_gateway_test_models(model_id, &request.model_catalog);
    let account_id = model_provider_gateway_test_account_id(&request);
    let account = build_model_provider_gateway_test_account(&request, account_id, models);
    let uses_provider_gateway = model_provider_test_uses_provider_gateway(&request);
    let client_model_id = if uses_provider_gateway
        || is_official_deepseek_account(&account)
        || codex_protocol::is_deepseek_model(model_id)
    {
        model_id.to_string()
    } else {
        model_provider_direct_test_client_model()
    };
    let provider_gateway = if uses_provider_gateway {
        Some(provider_gateway_for_account(&account)?)
    } else {
        None
    };
    let collection = build_model_provider_gateway_test_collection(
        &request,
        &account,
        provider_gateway,
        &client_model_id,
    )?;
    native_run_model_provider_chat_test(request, collection, account, client_model_id).await
}

#[tokio::test]
async fn provider_probe_accepts_responses_upstream_without_metadata_support() {
    use axum::{routing::post, Json, Router};
    let Some(_root) = crate::modules::account_storage_tests::isolated_data(concat!(
        module_path!(), "::provider_probe_accepts_responses_upstream_without_metadata_support"
    )) else { return };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (send, mut received) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route("/v1/responses", post(move |Json(body): Json<Value>| {
        let send = send.clone();
        async move {
            let has_metadata = body.get("metadata").is_some();
            send.send(body).unwrap();
            if has_metadata {
                return (axum::http::StatusCode::BAD_REQUEST, [("content-type", "text/plain")], "Unsupported parameter: metadata");
            }
            (axum::http::StatusCode::OK, [("content-type", "text/event-stream")], concat!(
                "data: {\"type\":\"response.created\",\"response\":{\"id\":\"probe\",\"status\":\"in_progress\"}}\n\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"OK\"}\n\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"probe\",\"status\":\"completed\",\"output\":[{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"OK\"}]}]}}\n\n",
                "data: [DONE]\n\n"
            ))
        }
    }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let request = CodexModelProviderGatewayChatTestRequest {
        run_id: "fixture-run".into(), provider_id: "fixture".into(),
        provider_name: "local-only".into(), base_url, api_key_id: Some("key-id".into()),
        api_key_name: Some("local-key-name".into()), api_key: "fixture-secret".into(),
        wire_api: "responses".into(), auth_scheme: None, model_catalog: vec![],
        model_id: "gpt-6.3-astra".into(), prompt: "Reply only OK".into(),
    };
    let result = tokio::time::timeout(Duration::from_secs(12), run_model_provider_gateway_chat_test(request)).await;
    server.abort();
    assert_eq!(result.unwrap().unwrap().reply, "OK");
    let body = received.try_recv().unwrap();
    assert_eq!(body["model"], "gpt-6.3-astra");
    assert_eq!(body["input"][0]["content"][0]["text"], "Reply only OK");
    assert_eq!(body["stream"], true);
    assert_eq!(body["store"], false);
    assert!(body.get("metadata").is_none());
    assert!(received.try_recv().is_err(), "the probe must not replay the request");
}
