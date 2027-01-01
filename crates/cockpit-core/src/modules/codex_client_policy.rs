//! Client projection rules shared by the desktop and standalone CLI.
use crate::models::codex::CodexAccount;

pub const CHATGPT_PLAN_PROVIDER_ID: &str = "cockpit_chatgpt_plan";

pub fn is_chatgpt_plan_account(account: &CodexAccount) -> bool {
    account.api_provider_id.as_deref() == Some(CHATGPT_PLAN_PROVIDER_ID)
}

/// Identifies the profile without exposing a local path in an automation reply.
pub(crate) fn profile_key(dir: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let path = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()))
}

pub(crate) fn validate_switch(account: &CodexAccount) -> Result<(), String> {
    let key = if is_chatgpt_plan_account(account) {
        return Err("CHATGPT_PLAN_API_SERVICE_ONLY".into());
    } else if account.is_agent_identity_auth() {
        "codex.agentIdentityRegistration.apiOnlyActionError"
    } else if account.token_source_mode.trim() == "chatgpt_web_session" {
        "codex.webSessionImport.actionBlocked"
    } else {
        return Ok(());
    };
    Err(super::i18n::translate(
        &super::config::get_user_config().language,
        key,
        &[],
    ))
}

pub(crate) fn is_ark_agent_plan(base_url: &str) -> bool {
    base_url.trim().trim_end_matches('/').eq_ignore_ascii_case(
        "https://ark.cn-beijing.volces.com/api/plan/v3",
    )
}

pub(crate) fn provider_gateway_wire_api_for_account(account: &CodexAccount) -> String {
    if account.auth_mode != crate::models::codex::CodexAuthMode::Apikey {
        return "responses".to_string();
    }
    if let Some(wire_api) = account
        .api_wire_api
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| {
            matches!(
                value.as_str(),
                "responses" | "chat_completions" | "anthropic"
            )
        })
    {
        return wire_api;
    }
    let base_url = account
        .api_base_url
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if is_ark_agent_plan(&base_url) {
        return "responses".to_string();
    }
    if base_url.contains("/chat/completions") {
        return "chat_completions".to_string();
    }
    let host = url::Url::parse(&base_url)
        .ok()
        .and_then(|url| url.host_str().map(|host| host.to_ascii_lowercase()))
        .unwrap_or_default();
    let chat_hosts = [
        "api.deepseek.com",
        "api.moonshot.cn",
        "api.siliconflow.cn",
        "api.siliconflow.com",
        "open.bigmodel.cn",
        "api.z.ai",
        "volces.com",
        "bytepluses.com",
        "qianfan.baidubce.com",
        "dashscope.aliyuncs.com",
        "api.stepfun.com",
        "api.stepfun.ai",
        "modelscope.cn",
        "api.longcat.chat",
        "api.mini-max.chat",
        "api.tbox.cn",
        "api.mimo.dev",
        "api.xiaomimimo.com",
        "token-plan-cn.xiaomimimo.com",
        "api.novita.ai",
        "integrate.api.nvidia.com",
        "runapi.co",
        "www.relaxycode.com",
        "cp.compshare.cn",
        "api.lemondata.cc",
        "e-flowcode.cc",
        "cc-api.pipellm.ai",
        "openrouter.ai",
        "api.therouter.ai",
        "api.sidehop.com",
    ];
    if chat_hosts.iter().any(|pattern| host.contains(pattern)) {
        "chat_completions".to_string()
    } else {
        "responses".to_string()
    }
}
/// Only align an existing constraint. Absence means the client chooses by login.
pub(crate) fn align_login_method(doc: &mut toml_edit::Document, target: &str) -> bool {
    let Some(current) = doc.get("forced_login_method").and_then(|v| v.as_str()) else {
        return false;
    };
    if current.trim().eq_ignore_ascii_case(target) {
        return false;
    }
    doc["forced_login_method"] = toml_edit::value(target);
    true
}

/// Native login representation shared by the desktop and standalone CLI.
pub(crate) fn oauth_auth_value(account: &CodexAccount) -> Result<serde_json::Value, String> {
    use crate::models::codex::{CodexAuthFile, CodexAuthTokens};
    use crate::modules::codex_account::extract_chatgpt_account_id_from_access_token;
    let normalize_optional_ref = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    if account.tokens.access_token.trim().is_empty() {
        return Err("OAuth 账号缺少 access_token，无法写入 auth.json".to_string());
    }

    // Access-token-only accounts: prefer official personal_access_token shape
    // (no empty id_token / fabricated refresh) when neither id nor refresh exist.
    if account.tokens.id_token.trim().is_empty()
        && normalize_optional_ref(account.tokens.refresh_token.as_deref()).is_none()
    {
        // 官方 personal access token 形态：只写凭据字段，不写 auth_mode（兼容旧版 Codex 反序列化）。
        return Ok(serde_json::json!({
            "OPENAI_API_KEY": null,
            "personal_access_token": account.tokens.access_token,
        }));
    }

    // Both targets store whole seconds in UTC. Match the desktop JSON shape without a fractional suffix.
    let last_refresh = account
        .token_updated_at
        .and_then(|timestamp| chrono::DateTime::<chrono::Utc>::from_timestamp(timestamp, 0))
        .map(|value| {
            serde_json::Value::String(value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        });
    let value = serde_json::to_value(CodexAuthFile {
        auth_mode: Some("chatgpt".to_string()),
        openai_api_key: Some(serde_json::Value::Null),
        base_url: None,
        tokens: Some(CodexAuthTokens {
            oauth_provenance: None,
            login_owner_id: None,
            id_token: account.tokens.id_token.clone(),
            access_token: account.tokens.access_token.clone(),
            // Codex CLI's auth.json parser requires the refresh_token key to
            // exist even for access-token-only accounts. Use an empty string so
            // Cockpit can switch short-lived opaque `at-...` credentials without
            // inventing a refresh token that would be sent to OAuth refresh.
            refresh_token: Some(
                normalize_optional_ref(account.tokens.refresh_token.as_deref()).unwrap_or_default(),
            ),
            // Missing id_token metadata must not discard an available workspace identity.
            // Preserve an explicit stored identity; otherwise use the access-token claim.
            account_id: normalize_optional_ref(account.account_id.as_deref()).or_else(|| {
                extract_chatgpt_account_id_from_access_token(&account.tokens.access_token)
            }),
        }),
        agent_identity: None,
        personal_access_token: None,
        last_refresh,
    })
    .map_err(|e| format!("auth.json 序列化失败: {}", e))?;
    Ok(value)
}
