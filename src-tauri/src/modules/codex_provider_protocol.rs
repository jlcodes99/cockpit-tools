// Shared protocol resolution for provider connectivity and Pelican tests.
pub(crate) fn normalize_model_provider_wire_api(value: Option<&str>, base_url: &str) -> String {
    if reqwest::Url::parse(base_url.trim()).ok().and_then(|url| url.host_str().map(str::to_string))
        .is_some_and(|host| host.eq_ignore_ascii_case("api.deepseek.com")) {
        return "responses".to_string();
    }
    match value.map(str::trim) {
        Some("chat_completions") | Some("chat") => return "chat_completions".to_string(),
        Some("anthropic") => return "anthropic".to_string(),
        Some("responses") => return "responses".to_string(),
        _ => {}
    }
    if crate::modules::codex_client_policy::is_ark_agent_plan(base_url) {
        return "responses".to_string();
    }
    let lower = base_url.trim().to_ascii_lowercase();
    if lower.contains("/chat/completions")
        || lower.contains("api.moonshot.cn")
        || lower.contains("api.siliconflow.cn")
        || lower.contains("api.siliconflow.com")
        || lower.contains("open.bigmodel.cn")
        || lower.contains("api.z.ai")
        || lower.contains("volces.com")
        || lower.contains("bytepluses.com")
        || lower.contains("qianfan.baidubce.com")
        || lower.contains("dashscope.aliyuncs.com")
        || lower.contains("api.stepfun.com")
        || lower.contains("api.stepfun.ai")
        || lower.contains("modelscope.cn")
        || lower.contains("api.longcat.chat")
        || lower.contains("api.mini-max.chat")
        || lower.contains("api.mimo.dev")
        || lower.contains("token-plan-cn.xiaomimimo.com")
        || lower.contains("api.novita.ai")
        || lower.contains("integrate.api.nvidia.com")
        || lower.contains("runapi.co")
        || lower.contains("relaxycode.com")
        || lower.contains("compshare.cn")
        || lower.contains("api.lemondata.cc")
        || lower.contains("e-flowcode.cc")
        || lower.contains("cc-api.pipellm.ai")
        || lower.contains("openrouter.ai")
        || lower.contains("api.therouter.ai")
        || lower.contains("api.sidehop.com")
    {
        "chat_completions".to_string()
    } else {
        "responses".to_string()
    }
}

/// Keep the same explicit authentication for discovery, probes and inference.
pub(crate) fn authenticate_provider_request(
    builder: reqwest::RequestBuilder,
    protocol: &str,
    scheme: Option<&str>,
    key: &str,
) -> reqwest::RequestBuilder {
    if protocol == "anthropic" {
        let builder = builder.header(
            "anthropic-version",
            crate::modules::codex_native_api::anthropic::VERSION,
        );
        if scheme == Some("bearer") {
            builder.bearer_auth(key.trim())
        } else {
            builder.header("x-api-key", key.trim())
        }
    } else {
        builder.bearer_auth(key.trim())
    }
}

#[test]
fn ark_agent_plan_uses_responses_without_changing_coding_plan_or_explicit_protocols() {
    let plan = "https://ark.cn-beijing.volces.com/api/plan/v3/";
    assert_eq!(normalize_model_provider_wire_api(None, plan), "responses");
    assert_eq!(normalize_model_provider_wire_api(Some("chat"), plan), "chat_completions");
    assert_eq!(
        normalize_model_provider_wire_api(None, "https://ark.cn-beijing.volces.com/api/coding/v3"),
        "chat_completions"
    );
}
