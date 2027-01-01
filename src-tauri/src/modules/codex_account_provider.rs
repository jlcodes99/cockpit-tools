// Codex 账号模块：Provider identity, API key normalization and DeepSeek provider helpers。
// 通过 include! 保持原 modules::codex_account 作用域，完整保留私有调用关系。
use crate::models::codex::{
    CodexAccount, CodexAccountIndex, CodexAccountSummary, CodexAgentIdentity, CodexApiModelMapping,
    CodexApiProviderMode, CodexAppSpeed, CodexAuthFile, CodexAuthMode, CodexAuthTokens,
    CodexExperimentalModelDefinition, CodexJwtPayload, CodexQuickConfig, CodexTokens,
};
use crate::modules::apikey_fun_links::normalize_legacy_apikey_fun_url;
use crate::modules::{account, codex_oauth, logger};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::pkcs8::DecodePrivateKey;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use toml_edit::{value, Document};

static CODEX_QUOTA_ALERT_LAST_SENT: std::sync::LazyLock<Mutex<HashMap<String, i64>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static CODEX_TOKEN_REFRESH_LOCKS: std::sync::LazyLock<
    Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static CODEX_ACCOUNT_SWITCH_LOCK: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));
static CODEX_ACCOUNT_MUTATION_LOCK: std::sync::LazyLock<Mutex<()>> =
    std::sync::LazyLock::new(|| Mutex::new(()));
static CODEX_AUTO_SWITCH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static CODEX_BATCH_IMPORT_COUNTER: AtomicU64 = AtomicU64::new(1);
static CODEX_BATCH_IMPORT_SESSIONS: std::sync::LazyLock<
    Mutex<HashMap<String, CodexBatchImportSession>>,
> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
const CODEX_QUOTA_ALERT_COOLDOWN_SECONDS: i64 = 300;
const ACCOUNT_CHECK_URL: &str = "https://chatgpt.com/backend-api/accounts/check/v4-2023-04-27";
const API_KEY_LOGIN_PLAN_TYPE: &str = "API_KEY";
const COCKPIT_API_LOGIN_PLAN_TYPE: &str = "Cockpit Api";
const COCKPIT_API_DEFAULT_ACCOUNT_NAME: &str = "Codex API";
const API_KEY_EMAIL_PREFIX: &str = "api-key";
const API_KEY_AUTH_MODE: &str = "apikey";
const CODEX_ACCOUNT_TOMBSTONES_DIR: &str = "codex_account_tombstones";
const CODEX_CONFIG_FILE_NAME: &str = "config.toml";
const CODEX_CONFIG_CLI_AUTH_CREDENTIALS_STORE_KEY: &str = "cli_auth_credentials_store";
const CODEX_CONFIG_OPENAI_BASE_URL_KEY: &str = "openai_base_url";
const CODEX_CONFIG_MODEL_KEY: &str = "model";
const CODEX_CONFIG_MODEL_PROVIDER_KEY: &str = "model_provider";
const CODEX_CONFIG_MODEL_PROVIDERS_KEY: &str = "model_providers";
const CODEX_CONFIG_MODEL_CATALOG_JSON_KEY: &str = "model_catalog_json";
const CODEX_CONFIG_FORCED_LOGIN_METHOD_KEY: &str = "forced_login_method";
const CODEX_FORCED_LOGIN_METHOD_CHATGPT: &str = "chatgpt";
const CODEX_FORCED_LOGIN_METHOD_API: &str = "api";
const CODEX_CONFIG_EXPERIMENTAL_BEARER_TOKEN_KEY: &str = "experimental_bearer_token";
const CODEX_CONFIG_HTTP_HEADERS_KEY: &str = "http_headers";
const CODEX_CONFIG_MODEL_CONTEXT_WINDOW_KEY: &str = "model_context_window";
const CODEX_CONFIG_MODEL_AUTO_COMPACT_TOKEN_LIMIT_KEY: &str = "model_auto_compact_token_limit";
const CODEX_MANAGED_MODEL_CATALOG_FILE: &str = "cockpit-model-catalog.json";
const CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE: &str = "cockpit-provider-model-catalog.json";
const CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE: &str =
    "cockpit-local-access-model-catalog.json";
const CODEX_EXPERIMENTAL_MODEL_POLICY_FILE: &str = ".cockpit-experimental-model-catalog-enabled";
const CODEX_EXPERIMENTAL_MODEL_CONFIG_FILE: &str =
    ".cockpit-experimental-model-catalog-config.json";
/// 用户主动接管模型清单的标记：只有 UI 保存清单时写入，
/// 系统自动生成的清单（默认、迁移、重置）不带该标记，因此仍会跟随账号池。
const CODEX_EXPERIMENTAL_MODEL_USER_CUSTOMIZED_FILE: &str =
    ".cockpit-experimental-model-catalog-user-customized";
const CODEX_EXPERIMENTAL_MODEL_PREVIOUS_CATALOG_FILE: &str =
    ".cockpit-experimental-model-catalog-previous.json";
pub(crate) const GPT_6_1_SOL_MODEL_ID: &str = "gpt-6.1-sol";
const GPT_6_1_SOL_MODEL_CATALOG_MIGRATION_ID: &str = "add-gpt-6-1-sol-model";
pub(crate) const GPT_6_1_TERRA_MODEL_ID: &str = "gpt-6.1-terra";
const GPT_6_1_TERRA_MODEL_CATALOG_MIGRATION_ID: &str = "add-gpt-6-1-terra-model";
pub(crate) const GPT_6_ASTRA_MODEL_ID: &str = "gpt-6-astra";
pub(crate) const GPT_6_SOL_MODEL_ID: &str = "gpt-6-sol";
pub(crate) const GPT_6_LUNA_MODEL_ID: &str = "gpt-6-luna";
const DEFAULT_CODEX_MODEL_ID: &str = "gpt-5.6-sol";
const GPT_6_ASTRA_MODEL_CATALOG_MIGRATION_ID: &str = "add-gpt-6-astra-model";
const GPT_6_SOL_LUNA_MODEL_CATALOG_MIGRATION_ID: &str = "add-gpt-6-sol-luna-models";
const PRE_ASTRA_SHIPPED_VISIBLE_CODEX_MODEL_IDS: &[&str] = &[
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-5.3-codex",
    "gpt-5.5",
    "gpt-5.4",
    "gpt-5.4-mini",
    "gpt-5.3-codex-spark",
];
/// 加入 `gpt-6-sol` / `gpt-6-luna` 之前一次发布的自动清单快照（只含 astra）。
const PRE_GPT_6_SOL_LUNA_SHIPPED_VISIBLE_CODEX_MODEL_IDS: &[&str] = &[
    GPT_6_ASTRA_MODEL_ID,
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-5.3-codex",
    "gpt-5.5",
    "gpt-5.4",
    "gpt-5.4-mini",
    "gpt-5.3-codex-spark",
];
const EXPERIMENTAL_MODEL_CATALOG_CONFIG_VERSION: u32 = 4;
const CODEX_REASONING_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max", "ultra"];
const SHIPPED_VISIBLE_CODEX_MODEL_IDS: &[&str] = &[
    GPT_6_1_SOL_MODEL_ID,
    GPT_6_ASTRA_MODEL_ID,
    GPT_6_1_TERRA_MODEL_ID,
    GPT_6_SOL_MODEL_ID,
    GPT_6_LUNA_MODEL_ID,
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-reserve",
];
/// Official DeepSeek Codex setup writes `models.json` and points `model_catalog_json` at it.
/// Extra instances must use their own CODEX_HOME copy, not the default `~/.codex/models.json`.
const DEEPSEEK_OFFICIAL_MODEL_CATALOG_FILE: &str = "models.json";
const CODEX_IMAGE_MODEL_ID: &str = "gpt-image-2";
const CODEX_IMAGEGEN_ACTOR_HEADER: &str = "x-openai-actor-authorization";
const CODEX_IMAGEGEN_ACTOR_HEADER_VALUE: &str = "cockpit-tools";
const CODEX_DISABLE_HOSTED_IMAGE_GENERATION_HEADER: &str = "x-agtools-disable-image-generation";
const CODEX_DISABLE_HOSTED_IMAGE_GENERATION_HEADER_VALUE: &str = "chat";
/// 本地 API 服务多开实例标识：Codex 请求会带上此 header，便于请求日志区分来源实例。
pub(crate) const CODEX_CLIENT_INSTANCE_ID_HEADER: &str = "x-cockpit-instance-id";
const CODEX_DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
const CODEX_COCKPIT_API_BASE_URL: &str = "https://chongcodex.cn/v1";
const CODEX_COCKPIT_API_PROVIDER_ID: &str = "cockpit_api";
const CODEX_OPENAI_PROVIDER_ID: &str = "openai";
const CODEX_RUNTIME_MODEL_PROVIDER_ID: &str = "codex_local_access";
const CODEX_LEGACY_API_KEY_OPENAI_PROVIDER_ID: &str = "openai_api_key";
const CODEX_DEFAULT_RUNTIME_PROVIDER_NAME: &str = "OpenAI";
const CODEX_PROVIDER_WIRE_API: &str = "responses";
const DEEPSEEK_API_BASE_URL: &str = "https://api.deepseek.com";
const DEEPSEEK_PROVIDER_ID: &str = "deepseek";
const DEEPSEEK_CODEX_MODELS: &[&str] = &["deepseek-flash", "deepseek-v4-pro"];
/// 官方模型新名到元数据模板的映射：请求仍按用户填写的模型名发送，元数据随模板。
const DEEPSEEK_CODEX_MODEL_ALIASES: &[(&str, &str)] = &[("deepseek-flash", "deepseek-v4-flash")];
const DEEPSEEK_DEFAULT_MODEL: &str = "deepseek-flash";
const DEEPSEEK_ACCESS_MODE_GATEWAY: &str = "gateway";
const DEEPSEEK_ACCESS_MODE_DIRECT: &str = "direct";
const DEEPSEEK_ACCESS_MODE_CDP: &str = "cdp";
const DEEPSEEK_CODEX_MODELS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/deepseek_codex_models.json"
));
const CODEX_CONTEXT_WINDOW_1M_VALUE: i64 = 1_000_000;
const CODEX_AUTO_COMPACT_DEFAULT_LIMIT: i64 = 900_000;
#[cfg(target_os = "macos")]
#[cfg(target_os = "macos")]
const CODEX_KEYCHAIN_SERVICE: &str = "Codex Auth";
const CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_ALL: &str = "all_accounts";
const CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED: &str = "selected_accounts";
const DISK_FULL_ERROR_CODE: &str = "DISK_FULL";
const CODEX_TOKEN_SOURCE_MANAGED: &str = "managed";
/// ChatGPT Web Session 导入：仅查额，禁止启动/切号/加入 API。
const CODEX_TOKEN_SOURCE_WEB_SESSION: &str = "chatgpt_web_session";
const CODEX_AUTHORIZATION_STATUS_PENDING: &str = "pending";
const CODEX_MISSING_REFRESH_TOKEN_REAUTH_REASON: &str =
    "Codex 登录授权缺少 refresh_token，无法自动续期；当前 access_token 已不可用，请重新登录。";
const CODEX_RETIRED_APP_SERVER_PREFLIGHT_REAUTH_REASON: &str =
    "官方 app-server 返回 invalid_refresh_token，账号无法切换，请重新授权";
const CODEX_PROACTIVE_REFRESH_INTERVAL_SECONDS: i64 = 8 * 24 * 60 * 60;
const CODEX_AUTH_PROJECTION_FILE_NAME: &str = ".cockpit_codex_auth.json";
const CODEX_AUTH_PROJECTION_WRITER: &str = "cockpit";
const CODEX_AUTH_PROJECTION_VERSION: u32 = 2;
const CODEX_BATCH_IMPORT_SESSIONS_DIR: &str = "codex_batch_import_sessions";
const CODEX_TOKEN_REFRESH_FILE_LOCK_TIMEOUT_SECONDS: u64 = 120;
const CODEX_TOKEN_REFRESH_FILE_LOCK_FAST_TIMEOUT_SECONDS: u64 = 3;
const CODEX_TOKEN_REFRESH_FILE_LOCK_STALE_SECONDS: u64 = 10 * 60;
const CODEX_TOKEN_REFRESH_FILE_LOCK_POLL_MS: u64 = 100;
const CODEX_PROFILE_MUTATION_LOCK_DIR: &str = ".cockpit-profile-mutation-locks";
const CODEX_ACCOUNT_DETAIL_SCHEMA_VERSION: u32 = 2;

#[allow(dead_code)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CodexManagedAuthProjection {
    version: u32,
    writer: String,
    /// 提供 config.toml / Provider 配置的账号。组合实例中通常是 API Key 账号。
    account_id: String,
    email: String,
    token_generation: u64,
    /// 实际写入 auth.json/keychain、拥有 refresh_token 轮换链的 OAuth 账号。
    /// 历史投影缺少该字段时，普通账号回退到 `account_id`；组合投影可根据
    /// auth.json/keychain 身份在首次同步时自动补齐。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential_token_generation: Option<u64>,
    // Runtime owner, including API keys that borrow another account's OAuth credentials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owns_model_catalog: Option<bool>,
    written_at: i64,
}

fn is_auth_mode_apikey(value: Option<&str>) -> bool {
    matches!(
        value.map(|item| item.trim().to_ascii_lowercase()),
        Some(mode) if mode == API_KEY_AUTH_MODE
    )
}

fn normalize_api_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn normalize_api_base_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.trim_end_matches('/').to_string())
}

fn normalize_api_base_url_for_match(raw: Option<&str>) -> Option<String> {
    let parsed = reqwest::Url::parse(raw?.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    let port = parsed
        .port()
        .map(|value| format!(":{}", value))
        .unwrap_or_default();
    let path = parsed.path().trim_end_matches('/');
    Some(format!("{}://{}{}{}", parsed.scheme(), host, port, path).to_ascii_lowercase())
}

pub(super) fn is_cockpit_api_base_url(raw: Option<&str>) -> bool {
    let Some(actual) = normalize_api_base_url_for_match(raw) else {
        return false;
    };
    let Some(expected) = normalize_api_base_url_for_match(Some(CODEX_COCKPIT_API_BASE_URL)) else {
        return false;
    };
    actual == expected
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ApiProviderConfig {
    mode: CodexApiProviderMode,
    base_url: Option<String>,
    provider_id: Option<String>,
    provider_name: Option<String>,
}

fn is_default_openai_base_url(raw: &str) -> bool {
    raw.trim()
        .eq_ignore_ascii_case(CODEX_DEFAULT_OPENAI_BASE_URL)
}

fn normalize_api_provider_name(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn sanitize_api_provider_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut normalized = String::new();
    let mut prev_separator = false;
    for ch in trimmed.chars() {
        let mapped = if ch.is_ascii_alphanumeric() {
            prev_separator = false;
            ch.to_ascii_lowercase()
        } else if ch == '-' || ch == '_' {
            if prev_separator {
                continue;
            }
            prev_separator = true;
            ch
        } else {
            if prev_separator {
                continue;
            }
            prev_separator = true;
            '_'
        };
        normalized.push(mapped);
    }

    let mut normalized = normalized
        .trim_matches(|ch| ch == '_' || ch == '-')
        .to_string();
    if normalized.is_empty() {
        return None;
    }
    let starts_with_alpha = normalized
        .chars()
        .next()
        .map(|ch| ch.is_ascii_alphabetic())
        .unwrap_or(false);
    if !starts_with_alpha || normalized == CODEX_OPENAI_PROVIDER_ID {
        normalized = format!("provider_{}", normalized);
    }
    Some(normalized)
}

fn derive_provider_name_from_base_url(base_url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(base_url).ok()?;
    let host = parsed.host_str()?.trim().trim_start_matches("www.");
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn derive_api_provider_id(
    base_url: &str,
    api_provider_id: Option<&str>,
    api_provider_name: Option<&str>,
) -> Option<String> {
    sanitize_api_provider_id(api_provider_id.unwrap_or_default())
        .or_else(|| sanitize_api_provider_id(api_provider_name.unwrap_or_default()))
        .or_else(|| {
            derive_provider_name_from_base_url(base_url)
                .and_then(|name| sanitize_api_provider_id(name.as_str()))
        })
}

pub(crate) fn is_saved_codex_model_provider_id(id: &str) -> bool {
    id.starts_with("cmp_") || id.starts_with("preset_")
}

fn resolve_api_provider_config(
    api_base_url: Option<&str>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<&str>,
    api_provider_name: Option<&str>,
) -> Result<ApiProviderConfig, String> {
    let normalized_base_url = normalize_api_base_url(api_base_url);
    let mode = api_provider_mode.unwrap_or_else(|| match normalized_base_url.as_deref() {
        None => CodexApiProviderMode::OpenaiBuiltin,
        Some(base_url) if is_default_openai_base_url(base_url) => {
            CodexApiProviderMode::OpenaiBuiltin
        }
        Some(_) => CodexApiProviderMode::Custom,
    });

    match mode {
        CodexApiProviderMode::OpenaiBuiltin => {
            let provider_id = api_provider_id
                .and_then(sanitize_api_provider_id)
                .filter(|id| is_saved_codex_model_provider_id(id));
            let provider_name = provider_id.as_ref().and_then(|_| normalize_api_provider_name(api_provider_name));
            Ok(ApiProviderConfig {
                mode,
                base_url: normalized_base_url.filter(|base_url| !is_default_openai_base_url(base_url)),
                provider_id,
                provider_name,
            })
        }
        CodexApiProviderMode::Custom => {
            let base_url = normalized_base_url.ok_or("自定义供应商缺少 Base URL")?;
            let provider_name = normalize_api_provider_name(api_provider_name)
                .or_else(|| derive_provider_name_from_base_url(&base_url));
            let provider_id =
                derive_api_provider_id(&base_url, api_provider_id, provider_name.as_deref());
            Ok(ApiProviderConfig {
                mode,
                base_url: Some(base_url),
                provider_id,
                provider_name,
            })
        }
    }
}

fn infer_api_provider_config(
    api_base_url: Option<&str>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<&str>,
    api_provider_name: Option<&str>,
) -> ApiProviderConfig {
    resolve_api_provider_config(
        api_base_url,
        api_provider_mode,
        api_provider_id,
        api_provider_name,
    )
    .unwrap_or(ApiProviderConfig {
        mode: CodexApiProviderMode::OpenaiBuiltin,
        base_url: None,
        provider_id: None,
        provider_name: None,
    })
}

fn canonical_openai_base_url_for_match(raw: Option<&str>) -> Option<String> {
    normalize_api_base_url(raw)
        .filter(|base_url| !is_default_openai_base_url(base_url))
        .and_then(|base_url| normalize_api_base_url_for_match(Some(&base_url)))
}

fn should_preserve_account_provider_identity(
    account_provider: &ApiProviderConfig,
    config_provider: &ApiProviderConfig,
    local_base_url: Option<&str>,
) -> bool {
    if config_provider.provider_id.as_deref() == Some(CODEX_RUNTIME_MODEL_PROVIDER_ID) {
        return true;
    }
    if account_provider.mode == CodexApiProviderMode::OpenaiBuiltin
        && config_provider.mode == CodexApiProviderMode::OpenaiBuiltin
        && account_provider.provider_id.as_deref().is_some_and(is_saved_codex_model_provider_id)
        && canonical_openai_base_url_for_match(local_base_url)
            == canonical_openai_base_url_for_match(account_provider.base_url.as_deref())
    {
        return true;
    }
    if config_provider.provider_id.is_some()
        && config_provider.provider_id.as_deref() != Some(CODEX_OPENAI_PROVIDER_ID)
    {
        return false;
    }

    matches!(
        (
            canonical_openai_base_url_for_match(local_base_url),
            canonical_openai_base_url_for_match(account_provider.base_url.as_deref()),
        ),
        (Some(local), Some(account)) if local == account
    )
}

fn is_http_like_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        return matches!(parsed.scheme(), "http" | "https");
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[cfg(test)]
mod managed_model_provider_tests {
    use super::*;

    #[test]
    fn openai_managed_model_provider_binding_survives_builtin_profile_sync() {
        let provider = resolve_api_provider_config(
            Some("https://api.openai.com/v1"),
            Some(CodexApiProviderMode::OpenaiBuiltin),
            Some("cmp_1_2"),
            Some("Selected OpenAI Key"),
        ).unwrap();
        let official = resolve_api_provider_config(None, Some(CodexApiProviderMode::OpenaiBuiltin), None, None).unwrap();
        assert_eq!(provider.provider_id.as_deref(), Some("cmp_1_2"));
        assert_eq!(provider.provider_name.as_deref(), Some("Selected OpenAI Key"));
        assert!(should_preserve_account_provider_identity(&provider, &official, None));
        assert!(!should_preserve_account_provider_identity(&provider, &official, Some("https://relay.example.test/v1")));
    }

    #[test]
    fn deepseek_normalization_keeps_the_selected_managed_model_provider() {
        let mut account = CodexAccount::new_api_key(
            "account".into(), "fixture@example.test".into(), "fixture-key".into(),
            CodexApiProviderMode::Custom, Some(DEEPSEEK_API_BASE_URL.into()),
            Some("cmp_1_3".into()), Some("Selected DeepSeek Key".into()), vec![],
        );
        normalize_deepseek_account(&mut account);
        assert_eq!(account.api_provider_id.as_deref(), Some("cmp_1_3"));
        assert_eq!(account.api_provider_name.as_deref(), Some("Selected DeepSeek Key"));
    }
}

fn validate_api_key_credentials(
    api_key: &str,
    api_base_url: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let normalized_key = normalize_api_key(api_key).ok_or("API Key 不能为空")?;
    if is_http_like_url(&normalized_key) {
        return Err("API Key 不能是 URL，请检查是否填反".to_string());
    }

    let normalized_base_url = normalize_api_base_url(api_base_url);
    if let Some(base_url) = normalized_base_url.as_ref() {
        let parsed = reqwest::Url::parse(base_url)
            .map_err(|_| "Base URL 格式无效，请输入完整的 http:// 或 https:// 地址".to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Base URL 仅支持 http 或 https 协议".to_string());
        }
        if base_url == &normalized_key {
            return Err("API Key 不能与 Base URL 相同".to_string());
        }
    }

    Ok((normalized_key, normalized_base_url))
}

fn build_api_key_email(api_key: &str) -> String {
    let hash = format!("{:x}", md5::compute(api_key.as_bytes()));
    format!("{}-{}", API_KEY_EMAIL_PREFIX, &hash[..8])
}

fn build_api_key_account_id(api_key: &str) -> String {
    format!("codex_apikey_{:x}", md5::compute(api_key.as_bytes()))
}

fn build_legacy_agent_identity_account_id(account_id: &str) -> String {
    format!(
        "codex_agent_identity_{:x}",
        md5::compute(account_id.trim().as_bytes())
    )
}

fn build_agent_identity_account_id(account_id: &str, chatgpt_user_id: &str) -> String {
    let identity_key = format!("{}\0{}", account_id.trim(), chatgpt_user_id.trim());
    format!(
        "codex_agent_identity_{:x}",
        md5::compute(identity_key.as_bytes())
    )
}

fn is_auth_mode_agent_identity(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case("agentIdentity"))
}

fn normalize_agent_identity(
    mut identity: CodexAgentIdentity,
) -> Result<CodexAgentIdentity, String> {
    identity.agent_runtime_id = identity.agent_runtime_id.trim().to_string();
    identity.agent_private_key = identity.agent_private_key.trim().to_string();
    identity.account_id = identity.account_id.trim().to_string();
    identity.chatgpt_user_id = identity.chatgpt_user_id.trim().to_string();
    identity.task_id = normalize_optional_value(identity.task_id);
    identity.email = normalize_optional_value(identity.email);
    identity.plan_type = normalize_optional_value(identity.plan_type);
    if identity.agent_runtime_id.is_empty()
        || identity.agent_private_key.is_empty()
        || identity.account_id.is_empty()
        || identity.chatgpt_user_id.is_empty()
    {
        return Err(
            "Agent Identity 缺少 agent_runtime_id、agent_private_key、account_id 或 chatgpt_user_id"
                .to_string(),
        );
    }
    let private_key = base64::engine::general_purpose::STANDARD
        .decode(identity.agent_private_key.as_bytes())
        .map_err(|_| "Agent Identity agent_private_key 不是有效 Base64".to_string())?;
    ed25519_dalek::SigningKey::from_pkcs8_der(&private_key).map_err(|_| {
        "Agent Identity agent_private_key 不是有效的 PKCS#8 Ed25519 私钥".to_string()
    })?;
    Ok(identity)
}

fn parse_agent_identity_from_value(
    value: &serde_json::Value,
) -> Result<Option<CodexAgentIdentity>, String> {
    let root_auth_mode = value
        .get("auth_mode")
        .or_else(|| value.get("authMode"))
        .and_then(serde_json::Value::as_str);
    let credentials = value.get("credentials");
    let credentials_auth_mode = credentials.and_then(|item| {
        item.get("auth_mode")
            .or_else(|| item.get("authMode"))
            .and_then(serde_json::Value::as_str)
    });
    let nested = value
        .get("agent_identity")
        .or_else(|| value.get("agentIdentity"))
        .or_else(|| credentials.and_then(|item| item.get("agent_identity")))
        .or_else(|| credentials.and_then(|item| item.get("agentIdentity")));
    let credentials_look_like_identity = credentials.is_some_and(|item| {
        item.get("agent_runtime_id")
            .or_else(|| item.get("agentRuntimeId"))
            .is_some()
            && item
                .get("agent_private_key")
                .or_else(|| item.get("agentPrivateKey"))
                .is_some()
    });
    if !is_auth_mode_agent_identity(root_auth_mode)
        && !is_auth_mode_agent_identity(credentials_auth_mode)
        && nested.is_none()
        && !credentials_look_like_identity
    {
        return Ok(None);
    }
    let source = nested
        .or_else(|| {
            credentials.filter(|_| {
                is_auth_mode_agent_identity(root_auth_mode)
                    || is_auth_mode_agent_identity(credentials_auth_mode)
                    || credentials_look_like_identity
            })
        })
        .unwrap_or(value);
    // Match Sub2API's import behavior: extract each credential explicitly instead of
    // deserializing aliases into one field. Real exports can contain both account_id
    // and chatgpt_account_id, which Serde otherwise rejects as a duplicate field.
    let identity = CodexAgentIdentity {
        agent_runtime_id: read_json_string(source, &["agent_runtime_id", "agentRuntimeId"])
            .unwrap_or_default(),
        agent_private_key: read_json_string(source, &["agent_private_key", "agentPrivateKey"])
            .unwrap_or_default(),
        task_id: read_json_string(source, &["task_id", "taskId"]),
        account_id: read_json_string(
            source,
            &[
                "account_id",
                "accountId",
                "chatgpt_account_id",
                "chatgptAccountId",
            ],
        )
        .unwrap_or_default(),
        chatgpt_user_id: read_json_string(source, &["chatgpt_user_id", "chatgptUserId"])
            .unwrap_or_default(),
        email: read_json_string(source, &["email"]),
        plan_type: read_json_string(source, &["plan_type", "planType"]),
        chatgpt_account_is_fedramp: read_json_bool(
            source,
            &["chatgpt_account_is_fedramp", "chatgptAccountIsFedramp"],
        )
        .unwrap_or(false),
    };
    normalize_agent_identity(identity).map(Some)
}

fn normalize_api_model_catalog(models: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    for model in models {
        let model = model.trim();
        if model.is_empty() || !seen.insert(model.to_ascii_lowercase()) {
            continue;
        }
        values.push(model.to_string());
    }
    values
}

fn normalize_api_wire_api(value: Option<String>) -> Option<String> {
    value
        .map(|item| item.trim().to_ascii_lowercase())
        .filter(|item| item == "responses" || item == "chat_completions" || item == "anthropic")
}

fn migrate_apikey_fun_account(account: &mut CodexAccount) -> bool {
    if !account.is_api_key_auth() {
        return false;
    }
    let Some(current) = account.api_base_url.as_deref() else {
        return false;
    };
    let Some(next) = normalize_legacy_apikey_fun_url(current) else {
        return false;
    };
    if next == current {
        return false;
    }
    account.api_base_url = Some(next);
    true
}

pub(crate) fn sync_sponsor_base_urls(
    rules: &[crate::modules::sponsor_route_sync::SponsorRouteRule],
) -> Result<usize, String> {
    let accounts = list_accounts_checked()?;
    let mut changed_accounts = Vec::new();
    for mut account in accounts {
        if !account.is_api_key_auth() {
            continue;
        }
        let Some(next) = crate::modules::sponsor_route_sync::resolve_sponsor_base_url(
            account.api_base_url.as_deref(),
            rules,
        ) else {
            continue;
        };
        account.api_base_url = Some(next);
        changed_accounts.push(account);
    }
    let changed = changed_accounts.len();
    for account in changed_accounts {
        save_account(&account)?;
    }
    Ok(changed)
}

/// 是否官方 DeepSeek 端点：官方链路（官方模型目录、地址兜底、网关/直连、余额注入）
/// 只认这个域名，第三方中转地址一律按普通供应商处理。
pub(crate) fn is_official_deepseek_base_url(raw: &str) -> bool {
    reqwest::Url::parse(raw.trim())
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .is_some_and(|host| host.eq_ignore_ascii_case("api.deepseek.com"))
}

/// 是否官方 DeepSeek 账号。
///
/// 以 Base URL 为准：供应商可以显式选择 DeepSeek 预设（`presetId`）却把地址指向第三方
/// 中转，此时账号身份落在供应商自己的 id 上，不能被当成官方账号改写地址。
/// 仅当历史账号缺失地址时才回退按 provider id 识别（后续会被补回官方地址）。
pub(crate) fn is_deepseek_account(account: &CodexAccount) -> bool {
    let base_url = account.api_base_url.as_deref().map(str::trim).unwrap_or("");
    if !base_url.is_empty() {
        return is_official_deepseek_base_url(base_url);
    }
    account
        .api_provider_id
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case(DEEPSEEK_PROVIDER_ID))
}

fn deepseek_official_model_catalog() -> Vec<String> {
    DEEPSEEK_CODEX_MODELS
        .iter()
        .map(|model| model.to_string())
        .collect()
}

fn is_deepseek_responses_account(account: &CodexAccount) -> bool {
    is_deepseek_account(account)
        && account
            .api_wire_api
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(CODEX_PROVIDER_WIRE_API)
            .eq_ignore_ascii_case(CODEX_PROVIDER_WIRE_API)
}

/// Normalize DeepSeek API-key accounts without locking users out of Chat Completions.
/// - Missing wire_api defaults to Responses (official Codex path).
/// - Explicit `chat_completions` is preserved.
/// - Responses mode writes official catalog slugs and talks to api.deepseek.com directly.
/// - 只有官方端点（或历史缺失地址）才会进入本函数；供应商选了 DeepSeek 预设但地址是
///   第三方中转时，`is_deepseek_account` 为 false，地址保持原样。
fn normalize_deepseek_account(account: &mut CodexAccount) -> bool {
    if !account.is_api_key_auth() || !is_deepseek_account(account) {
        return false;
    }

    let mut changed = false;
    if account.api_base_url.as_deref() != Some(DEEPSEEK_API_BASE_URL) {
        account.api_base_url = Some(DEEPSEEK_API_BASE_URL.to_string());
        changed = true;
    }
    if account.api_provider_mode != CodexApiProviderMode::Custom {
        account.api_provider_mode = CodexApiProviderMode::Custom;
        changed = true;
    }
    if !account.api_provider_id.as_deref().is_some_and(is_saved_codex_model_provider_id) {
        if account.api_provider_id.as_deref() != Some(DEEPSEEK_PROVIDER_ID) {
            account.api_provider_id = Some(DEEPSEEK_PROVIDER_ID.to_string());
            changed = true;
        }
        if account.api_provider_name.as_deref() != Some("DeepSeek") {
            account.api_provider_name = Some("DeepSeek".to_string());
            changed = true;
        }
    }

    if account.api_wire_api.as_deref() != Some(CODEX_PROVIDER_WIRE_API) {
        account.api_wire_api = Some(CODEX_PROVIDER_WIRE_API.to_string());
        changed = true;
    }

    if is_deepseek_responses_account(account) {
        // 模型列表以账号数据为准：规范化顺序与大小写，列表为空才回落到官方默认。
        let model_catalog = selected_deepseek_models(&account.api_model_catalog);
        if account.api_model_catalog != model_catalog {
            account.api_model_catalog = model_catalog;
            changed = true;
        }
        for (legacy, upstream) in
            crate::modules::codex_local_access::legacy_deepseek_model_aliases(&account.api_model_catalog)
        {
            if let Some(window) = account.api_model_context_windows.remove(legacy) {
                account.api_model_context_windows.entry(upstream.to_owned()).or_insert(window);
                changed = true;
            }
        }
        if !account.api_sync_model_catalog_to_codex {
            account.api_sync_model_catalog_to_codex = true;
            changed = true;
        }
        if account.api_supports_websockets {
            account.api_supports_websockets = false;
            changed = true;
        }
        if account.api_supports_vision {
            account.api_supports_vision = false;
            changed = true;
        }
        // 逐模型识图：只补官方默认值，用户显式开关（含关闭）保持不动。
        for model in account.api_model_catalog.clone() {
            if account.api_model_vision_support.contains_key(&model) {
                continue;
            }
            if official_deepseek_model_default_vision(&model) {
                account.api_model_vision_support.insert(model, true);
                changed = true;
            }
        }
        if account.api_vision_routing_model.is_some() {
            account.api_vision_routing_model = None;
            changed = true;
        }
        // 旧 GPT 兼容 ID 由绑定 DeepSeek 的实例网关处理，账号映射不再向 API 服务发布它们。
        let mappings_before = account.api_model_mappings.len();
        account.api_model_mappings.retain(|mapping| {
            let client = mapping.client_model.trim();
            let generated = crate::modules::codex_local_access::legacy_deepseek_model_id(
                client,
                std::iter::once(mapping.upstream_model.trim()),
            ).is_some();
            !is_retired_builtin_codex_model(client)
                && (!crate::modules::codex_local_access::is_codex_provider_shell_model_id(client)
                    || (crate::modules::codex_local_access::is_legacy_deepseek_model_id(client)
                        && !generated))
        });
        if account.api_model_mappings.len() != mappings_before {
            changed = true;
        }
        for default_mapping in default_deepseek_api_model_mappings() {
            let has_client_mapping = account.api_model_mappings.iter().any(|mapping| {
                mapping
                    .client_model
                    .trim()
                    .eq_ignore_ascii_case(&default_mapping.client_model)
            });
            if !has_client_mapping {
                account.api_model_mappings.push(default_mapping);
                changed = true;
            }
        }
    }

    let access_mode = if is_deepseek_responses_account(account) {
        normalize_deepseek_instance_access_mode(account.api_instance_access_mode.as_deref())
    } else {
        DEEPSEEK_ACCESS_MODE_GATEWAY
    };
    if account.api_instance_access_mode.as_deref() != Some(access_mode) {
        account.api_instance_access_mode = Some(access_mode.to_string());
        changed = true;
    }
    let startup_model = resolve_deepseek_startup_model(account);
    if account.api_startup_model.as_deref() != Some(startup_model.as_str()) {
        account.api_startup_model = Some(startup_model);
        changed = true;
    }

    changed
}

fn normalize_deepseek_instance_access_mode(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) if value.eq_ignore_ascii_case(DEEPSEEK_ACCESS_MODE_DIRECT) => {
            DEEPSEEK_ACCESS_MODE_DIRECT
        }
        Some(value) if value.eq_ignore_ascii_case(DEEPSEEK_ACCESS_MODE_CDP) => {
            DEEPSEEK_ACCESS_MODE_CDP
        }
        _ => DEEPSEEK_ACCESS_MODE_GATEWAY,
    }
}

fn is_deepseek_official_runtime_access(account: &CodexAccount) -> bool {
    is_deepseek_responses_account(account)
        && normalize_deepseek_instance_access_mode(account.api_instance_access_mode.as_deref())
            == DEEPSEEK_ACCESS_MODE_DIRECT
}

pub fn account_uses_deepseek_cdp_injection(account: &CodexAccount) -> bool {
    is_deepseek_responses_account(account) && account_uses_cdp_model_injection(account)
}

/// 任何 API Key 供应商账号选择「CDP 注入」时都启用注入：模型清单由宿主写入官方客户端，
/// 请求仍按账号自己的 wire_api（网关或直连上游）发出。
pub(crate) fn account_uses_cdp_model_injection(account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && normalize_deepseek_instance_access_mode(account.api_instance_access_mode.as_deref())
            == DEEPSEEK_ACCESS_MODE_CDP
}

/// 账号是否要求「直连上游，不经实例网关」。
pub(crate) fn account_uses_provider_direct_access(account: &CodexAccount) -> bool {
    account_supports_provider_direct_access(account)
        && normalize_deepseek_instance_access_mode(account.api_instance_access_mode.as_deref())
            == DEEPSEEK_ACCESS_MODE_DIRECT
}

/// 直连上游或 CDP 注入：模型清单按上游真实 ID 呈现，不做客户端壳位改写。
pub(crate) fn account_uses_raw_provider_model_ids(account: &CodexAccount) -> bool {
    if crate::modules::codex_remote_service::for_routing_account(account).is_some() {return true;}
    account_uses_provider_direct_access(account) || account_uses_cdp_model_injection(account)
}

/// 账号是否按 Responses 协议与上游对话（未设置时按 Codex 默认 Responses 处理）。
pub(crate) fn account_wire_api_is_responses(account: &CodexAccount) -> bool {
    crate::modules::codex_local_access::provider_gateway_wire_api_for_account(account)
        == CODEX_PROVIDER_WIRE_API
}

fn account_supports_provider_direct_access(account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && !is_grok_upstream_provider(account)
        && !is_chatgpt_plan_account(account)
        && account_wire_api_is_responses(account)
}

fn resolve_deepseek_startup_model(account: &CodexAccount) -> String {
    let catalog = selected_deepseek_models(&account.api_model_catalog);
    if let Some(startup) = account
        .api_startup_model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
    {
        let startup = crate::modules::codex_local_access::legacy_deepseek_model_id(
            startup,
            catalog.iter().map(String::as_str),
        ).unwrap_or(startup);
        if catalog
            .iter()
            .any(|model| model.eq_ignore_ascii_case(startup))
            || is_official_deepseek_model_slug(startup)
        {
            return startup.to_ascii_lowercase();
        }
    }
    catalog
        .into_iter()
        .next()
        .unwrap_or_else(|| DEEPSEEK_DEFAULT_MODEL.to_string())
}

pub fn update_account_instance_access(
    account_id: &str,
    access_mode: Option<String>,
    startup_model: Option<String>,
    image_generation_account_ids: Option<Vec<String>>,
) -> Result<CodexAccount, String> {
    update_account_instance_access_with_image_models(
        account_id,
        access_mode,
        startup_model,
        image_generation_account_ids,
        None,
    )
}

pub fn update_account_instance_access_with_image_models(
    account_id: &str,
    access_mode: Option<String>,
    startup_model: Option<String>,
    image_generation_account_ids: Option<Vec<String>>,
    image_generation_account_models: Option<HashMap<String, String>>,
) -> Result<CodexAccount, String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err("账号 ID 不能为空".to_string());
    }
    let mut account =
        load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if !account.is_api_key_auth() {
        return Err("只有 API Key 账号支持接入方式".to_string());
    }
    // 所有 API Key 供应商账号都支持实例接入方式：
    // - gateway：走本地供应商网关（默认，行为不变）
    // - direct：直连上游（要求上游说 Responses，Codex 端才能直连）
    // - cdp：把模型清单注入官方客户端（传输仍按 wire_api 决定）
    // 官方 DeepSeek 的直连/CDP 语义保持不变。
    let requested_mode = access_mode
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase());
    if let Some(mode) = requested_mode.as_deref() {
        if mode != DEEPSEEK_ACCESS_MODE_GATEWAY
            && mode != DEEPSEEK_ACCESS_MODE_DIRECT
            && mode != DEEPSEEK_ACCESS_MODE_CDP
        {
            return Err(format!("不支持的接入方式: {}", mode));
        }
        if mode == DEEPSEEK_ACCESS_MODE_DIRECT && !account_supports_provider_direct_access(&account) {
            return Err(
                "直连上游需要支持 Responses 协议且可直接鉴权的供应商账号"
                    .to_string(),
            );
        }
    }
    if access_mode.is_some() {
        account.api_instance_access_mode = requested_mode;
    }
    if startup_model.is_some() {
        account.api_startup_model = startup_model
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase());
    }
    if image_generation_account_ids.is_some() || image_generation_account_models.is_some() {
        let image_account_ids = image_generation_account_ids
            .unwrap_or_else(|| account.api_image_generation_account_ids.clone());
        let mut image_models = image_generation_account_models
            .unwrap_or_else(|| account.api_image_generation_account_models.clone());
        image_models = image_models
            .into_iter()
            .map(|(id, model)| (id.trim().to_string(), model.trim().to_string()))
            .filter(|(id, _)| !id.is_empty())
            .collect();
        let ids =
            normalize_image_generation_account_ids(&account, image_account_ids, &image_models)?;
        image_models.retain(|id, _| ids.contains(id));
        account.api_image_generation_account_ids = ids;
        account.api_image_generation_account_models = image_models;
    }
    let _ = normalize_deepseek_account(&mut account);
    save_account(&account)?;
    Ok(account)
}

/// 生图转发账号池：OAuth 保留 refresh_token 资格，API Key 必须匹配当前图片模型。
fn normalize_image_generation_account_ids(
    account: &CodexAccount,
    raw_ids: Vec<String>,
    image_models: &HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let settings = crate::modules::codex_local_access::configured_image_generation_settings()?;
    let image_model = &settings.image_generation_model;
    let mut source_models = Vec::new();
    let mut normalized = Vec::new();
    for raw in raw_ids {
        let id = raw.trim();
        if id.is_empty() {
            continue;
        }
        if normalized.iter().any(|value: &String| value == id) {
            continue;
        }
        let target = if id == account.id {
            account.clone()
        } else {
            load_account(id).ok_or_else(|| format!("生图账号不存在: {}", id))?
        };
        if !crate::modules::codex_local_access::is_image_generation_source_for_model(
            &target,
            image_model,
        ) {
            return Err("codex.localAccess.imageAccounts.sourceUnavailable".to_string());
        }
        let actual = crate::modules::codex_local_access::resolve_image_generation_source_model(
            &target,
            &settings,
            image_models.get(id).map(String::as_str),
        )
        .ok_or_else(|| "codex.localAccess.imageAccounts.modelRequired".to_string())?;
        source_models.push(actual);
        normalized.push(id.to_string());
    }
    crate::modules::codex_local_access::register_image_generation_source_models(
        &settings,
        source_models,
    )?;
    Ok(normalized)
}

fn replace_api_image_source_reference(
    account: &mut CodexAccount,
    old_id: &str,
    new_id: &str,
) -> bool {
    let mut changed = false;
    for id in &mut account.api_image_generation_account_ids {
        if id == old_id {
            *id = new_id.to_string();
            changed = true;
        }
    }
    if let Some(model) = account.api_image_generation_account_models.remove(old_id) {
        account
            .api_image_generation_account_models
            .entry(new_id.to_string())
            .or_insert(model);
        changed = true;
    }
    changed
}

pub fn apply_deepseek_cdp_startup_model(
    account_id: &str,
    model: &str,
    base_dir: &Path,
) -> Result<CodexAccount, String> {
    let account = update_account_instance_access(
        account_id,
        Some(DEEPSEEK_ACCESS_MODE_CDP.to_string()),
        Some(model.to_string()),
        None,
    )?;
    if !account_uses_deepseek_cdp_injection(&account) {
        return Err("当前账号未启用 DeepSeek CDP 注入".to_string());
    }
    write_deepseek_cdp_responses_runtime_to_dir(base_dir, &account)?;
    Ok(account)
}

pub(crate) fn default_deepseek_api_model_mappings() -> Vec<CodexApiModelMapping> {
    DEEPSEEK_OFFICIAL_CLIENT_MODELS
        .iter()
        .map(|model| CodexApiModelMapping {
            client_model: (*model).to_string(),
            upstream_model: (*model).to_string(),
        })
        .collect()
}

/// DeepSeek 官方 slug：客户端可见名与上游模型名一致。
const DEEPSEEK_OFFICIAL_CLIENT_MODELS: &[&str] = &[
    "deepseek-flash",
    "deepseek-v4-flash",
    "deepseek-v4-pro",
    "deepseek-v4-flash-vision-exp",
];

pub(crate) fn normalize_api_model_mappings(
    mappings: Vec<CodexApiModelMapping>,
) -> Result<Vec<CodexApiModelMapping>, String> {
    let mut seen = HashSet::new();
    let mut normalized = Vec::new();
    for mapping in mappings {
        let client_model = mapping.client_model.trim().to_string();
        let upstream_model = mapping.upstream_model.trim().to_string();
        if client_model.is_empty() && upstream_model.is_empty() {
            continue;
        }
        if client_model.is_empty() || upstream_model.is_empty() {
            return Err("模型映射需要同时填写请求模型和发送模型".to_string());
        }
        let key = client_model.to_ascii_lowercase();
        if !seen.insert(key) {
            return Err(format!("请求模型 {} 重复", client_model));
        }
        normalized.push(CodexApiModelMapping {
            client_model,
            upstream_model,
        });
    }
    Ok(normalized)
}

pub(crate) fn resolve_account_upstream_model(
    account: &CodexAccount,
    requested_model: &str,
) -> String {
    let requested = requested_model.trim();
    if requested.is_empty() {
        return String::new();
    }
    for mapping in &account.api_model_mappings {
        if mapping.client_model.eq_ignore_ascii_case(requested)
            || mapping.upstream_model.eq_ignore_ascii_case(requested)
        {
            return mapping.upstream_model.clone();
        }
    }
    requested.to_string()
}

pub fn update_account_api_model_mappings(
    account_id: &str,
    mappings: Vec<CodexApiModelMapping>,
    api_model_context_windows: Option<HashMap<String, i64>>,
) -> Result<CodexAccount, String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err("账号 ID 不能为空".to_string());
    }
    let mappings = normalize_api_model_mappings(mappings)?;
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "Codex 账号写入锁已损坏".to_string())?;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if !account.is_api_key_auth()
        && (account.is_web_session_auth()
            || account.is_agent_identity_auth()
            || is_pending_oauth_account(&account))
    {
        return Err(crate::modules::i18n::translate(
            &crate::modules::config::get_user_config().language,
            "codex.apiService.accountModelMappings.empty",
            &[],
        ));
    }
    account.api_model_mappings = mappings;
    account.api_model_context_windows = normalize_api_model_context_windows(
        api_model_context_windows.unwrap_or_else(|| account.api_model_context_windows.clone()),
        &account.api_model_catalog,
        &account.api_model_mappings,
    );
    save_account_with_tombstone_guard(&account)?;
    Ok(account)
}

/// Backward-compatible name used by older call sites / tests.
fn enforce_deepseek_responses_account(account: &mut CodexAccount) -> bool {
    normalize_deepseek_account(account)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenCodeGoCatalog {
    version: u32,
    base_urls: Vec<String>,
    legacy_models: Vec<String>,
    image_model: String,
}

static OPENCODE_GO_CATALOG: std::sync::LazyLock<OpenCodeGoCatalog> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/utils/opencodeGoCatalog.json"))
        .expect("valid bundled OpenCode Go model catalog")
});

pub(crate) fn is_opencode_go_base_url(base_url: &str) -> bool {
    let base_url = base_url.trim().trim_end_matches('/');
    OPENCODE_GO_CATALOG.base_urls.iter().any(|url| url.eq_ignore_ascii_case(base_url))
}

fn upgrade_opencode_go_model_catalog(account: &mut CodexAccount) -> bool {
    if !account.is_api_key_auth() {
        return false;
    }
    if !account.api_base_url.as_deref().is_some_and(is_opencode_go_base_url) {
        return false;
    }
    let catalog = &*OPENCODE_GO_CATALOG;
    let mut changed = false;
    if account.opencode_go_model_catalog_version.unwrap_or_default() < catalog.version {
        account.opencode_go_model_catalog_version = Some(catalog.version);
        if account.api_model_catalog == catalog.legacy_models {
            account.api_model_catalog.push(catalog.image_model.clone());
        }
        changed = true;
    }
    if account.api_wire_api.is_none() {
        account.api_wire_api = Some("chat_completions".into());
        changed = true;
    }
    if account.api_model_catalog.iter().any(|id| id.eq_ignore_ascii_case(&catalog.image_model))
        && !account.api_model_vision_support.keys().any(|id| id.eq_ignore_ascii_case(&catalog.image_model))
    {
        account.api_model_vision_support.insert(catalog.image_model.clone(), true);
        changed = true;
    }
    changed
}

/// 账号的模型列表即最终列表：保留用户顺序、去重、小写化；为空时回落到官方默认三条。
fn selected_deepseek_models(selected_models: &[String]) -> Vec<String> {
    let mut selected: Vec<String> = Vec::new();
    for model in selected_models {
        let model = model.trim().to_ascii_lowercase();
        if model.is_empty() || selected.iter().any(|item| item == &model) {
            continue;
        }
        selected.push(model);
    }
    if selected.is_empty() {
        return deepseek_official_model_catalog();
    }
    selected
}

fn deepseek_model_alias_template(model: &str) -> Option<&'static str> {
    let model = model.trim();
    DEEPSEEK_CODEX_MODEL_ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(model))
        .map(|(_, template)| *template)
}

fn is_official_deepseek_model_slug(model: &str) -> bool {
    DEEPSEEK_CODEX_MODELS
        .iter()
        .any(|item| item.eq_ignore_ascii_case(model.trim()))
        || deepseek_model_alias_template(model).is_some()
}

fn deepseek_official_model_catalog_path(base_dir: &Path) -> PathBuf {
    base_dir.join(CODEX_MANAGED_MODEL_CATALOG_FILE)
}

fn leftover_deepseek_models_json_path(base_dir: &Path) -> PathBuf {
    base_dir.join(DEEPSEEK_OFFICIAL_MODEL_CATALOG_FILE)
}

fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn absolute_path_for_config(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let simplified = absolute.canonicalize().unwrap_or(absolute);
    simplified.to_string_lossy().replace('\\', "/")
}

fn catalog_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string()
}

fn is_deepseek_official_catalog_ref(value: &str, base_dir: &Path) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if matches!(
        trimmed,
        CODEX_MANAGED_MODEL_CATALOG_FILE
            | CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE
            | CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE
    ) || trimmed == DEEPSEEK_OFFICIAL_MODEL_CATALOG_FILE
    {
        return true;
    }
    let configured = expand_user_path(trimmed);
    let name = catalog_file_name(&configured);
    if !name.eq_ignore_ascii_case(CODEX_MANAGED_MODEL_CATALOG_FILE)
        && !name.eq_ignore_ascii_case(CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE)
        && !name.eq_ignore_ascii_case(CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE)
        && !name.eq_ignore_ascii_case(DEEPSEEK_OFFICIAL_MODEL_CATALOG_FILE)
    {
        return false;
    }
    let configured_abs = if configured.is_absolute() {
        configured
    } else {
        base_dir.join(configured)
    };
    let managed = absolute_path_for_config(&deepseek_official_model_catalog_path(base_dir));
    let legacy_provider =
        absolute_path_for_config(&base_dir.join(CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE));
    let legacy_local =
        absolute_path_for_config(&base_dir.join(CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE));
    let leftover = absolute_path_for_config(&leftover_deepseek_models_json_path(base_dir));
    let configured_abs = absolute_path_for_config(&configured_abs);
    configured_abs.eq_ignore_ascii_case(&managed)
        || configured_abs.eq_ignore_ascii_case(&legacy_provider)
        || configured_abs.eq_ignore_ascii_case(&legacy_local)
        || configured_abs.eq_ignore_ascii_case(&leftover)
}

fn official_catalog_file_looks_like_deepseek(path: &Path) -> bool {
    fs::read_to_string(path).ok().is_some_and(|content| {
        (content.contains("deepseek-flash") || content.contains("deepseek-v4-flash"))
            && content.contains("apply_patch_tool_type")
    })
}

fn remove_leftover_deepseek_models_json(base_dir: &Path) {
    for file_name in [
        DEEPSEEK_OFFICIAL_MODEL_CATALOG_FILE,
        CODEX_LEGACY_PROVIDER_MODEL_CATALOG_FILE,
        CODEX_LEGACY_LOCAL_ACCESS_MODEL_CATALOG_FILE,
    ] {
        let stale = base_dir.join(file_name);
        if stale.exists() {
            if let Err(error) = fs::remove_file(&stale) {
                logger::log_warn(&format!(
                    "[Codex切号] 清理旧 DeepSeek 模型目录失败: path={}, error={}",
                    stale.display(),
                    error
                ));
            }
        }
    }
}

fn write_deepseek_official_model_catalog_file(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<PathBuf, String> {
    let content = crate::modules::codex_local_access::decorate_account_catalog_context_windows(
        &build_deepseek_official_model_catalog_json(account)?,
        &[],
        account,
        crate::modules::codex_local_access::read_file_model_context_window(&get_config_toml_path(
            base_dir,
        )),
    )?;
    let catalog_path = deepseek_official_model_catalog_path(base_dir);
    let content = crate::modules::codex_model_catalog_capabilities::decorate(&content)?;
    if let Some(parent) = catalog_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建 DeepSeek 官方模型目录失败: path={}, error={}",
                parent.display(),
                e
            )
        })?;
    }
    write_string_atomic(&catalog_path, &content).map_err(|e| {
        format!(
            "写入 DeepSeek 官方模型目录失败: path={}, error={}",
            catalog_path.display(),
            e
        )
    })?;
    if let Err(err) =
        crate::modules::codex_managed_model_catalog_version::write_managed_catalog_meta(
            &catalog_path,
        )
    {
        logger::log_warn(&format!(
            "[Codex模型目录] 写入版本戳失败: path={}, error={}",
            catalog_path.display(),
            err
        ));
    }
    remove_leftover_deepseek_models_json(base_dir);
    if let Err(error) = crate::modules::codex_local_access::invalidate_codex_model_cache(base_dir) {
        logger::log_warn(&format!(
            "[Codex切号] 清理 Codex 模型缓存失败: path={}, error={}",
            base_dir.display(),
            error
        ));
    }
    Ok(catalog_path)
}

fn apply_deepseek_official_catalog_to_doc(
    doc: &mut Document,
    account: &CodexAccount,
    base_dir: &Path,
) {
    let preferred = resolve_deepseek_default_model(account);
    let current_model = doc
        .get("model")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .unwrap_or_default()
        .to_string();
    if !is_official_deepseek_model_slug(&current_model) {
        doc["model"] = value(preferred.as_str());
    }
    doc[CODEX_CONFIG_MODEL_CATALOG_JSON_KEY] = value(CODEX_MANAGED_MODEL_CATALOG_FILE);
    apply_deepseek_reasoning_effort(doc);
    apply_deepseek_config_overrides(doc, base_dir);
}

/// 保留用户选择，缺失或未知值使用与 API 服务模型目录一致的默认档位。
pub(crate) fn apply_deepseek_reasoning_effort(doc: &mut Document) {
    use crate::modules::codex_protocol::{
        normalize_deepseek_reasoning_effort, DEEPSEEK_DEFAULT_REASONING_EFFORT,
    };
    let current = doc
        .get("model_reasoning_effort")
        .and_then(|item| item.as_str());
    let effort = current
        .and_then(normalize_deepseek_reasoning_effort)
        .unwrap_or(DEEPSEEK_DEFAULT_REASONING_EFFORT);
    if current != Some(effort) {
        doc["model_reasoning_effort"] = value(effort);
    }
}

/// DeepSeek 切换期临时改动的备份文件名。沿用旧文件名，避免升级后丢失既有备份记录；
/// 旧记录包含压缩键，新记录只保存仍有效的顶层配置原值。
const DEEPSEEK_COMPACTION_BACKUP_FILE: &str = "cockpit-deepseek-compaction.json";
/// 备份记录里存放顶层配置键原值的分区名。
const DEEPSEEK_TOP_LEVEL_BACKUP_SECTION: &str = "top_level_keys";
/// 官方在 DeepSeek 下禁用 Codex 内置联网搜索（官方脚本写 `web_search = "disabled"`）。
const DEEPSEEK_WEB_SEARCH_KEY: &str = "web_search";
const DEEPSEEK_WEB_SEARCH_DISABLED: &str = "disabled";
/// 切到 DeepSeek 时由 DeepSeek 运行态改写（不删除）的 config.toml 顶层键。
///
/// 这些键不属于官方 DEL_B 清单，禁止在切换期移除；但必须记录原值，保证切走时
/// 还原用户设置，避免「切到 DeepSeek 后回不到官方账号」的残留（#1961）。
const DEEPSEEK_OWNED_TOP_LEVEL_KEYS: &[&str] = &["preferred_auth_method"];
/// 切到 DeepSeek 时必须临时移除的 config.toml 顶层键。
///
/// 来源：DeepSeek 官方 codex-deepseek-setup.sh 的 DEL_B 清单——这些键会覆盖或污染
/// models.json 的声明，残留会把上游不支持的参数发出去（静默错误或 400）。
/// 说明：`model_context_window`、`model_auto_compact_token_limit`(_scope) 不在列内，
/// 它们由本应用的「上下文管理」按账号写入，属于用户显式设置，切号不覆盖。
const DEEPSEEK_CONFLICT_TOP_LEVEL_KEYS: &[&str] = &[
    "base_instructions",
    CODEX_MODEL_INSTRUCTIONS_FILE_KEY,
    "compact_prompt",
    "experimental_compact_prompt_file",
    "model_verbosity",
    "model_reasoning_summary",
    "plan_mode_reasoning_effort",
    "experimental_use_unified_exec_tool",
    "model_auto_compact_token_limit_scope",
    "service_tier",
];

/// 备份文件与受管模型目录放在同一个实例目录里，天然按实例隔离。
fn deepseek_compaction_backup_path(base_dir: &Path) -> PathBuf {
    base_dir.join(DEEPSEEK_COMPACTION_BACKUP_FILE)
}

fn read_deepseek_compaction_backup(base_dir: &Path) -> serde_json::Map<String, serde_json::Value> {
    let Ok(content) = fs::read_to_string(deepseek_compaction_backup_path(base_dir)) else {
        return serde_json::Map::new();
    };
    serde_json::from_str::<serde_json::Value>(&content)
        .ok()
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn write_deepseek_compaction_backup(
    base_dir: &Path,
    backup: &serde_json::Map<String, serde_json::Value>,
) {
    let path = deepseek_compaction_backup_path(base_dir);
    if backup.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    if let Ok(content) = serde_json::to_string_pretty(&serde_json::Value::Object(backup.clone())) {
        let _ = write_string_atomic(&path, &content);
    }
}

/// 记录将被覆盖的顶层键原值：`{"present": bool, "raw": "<toml 值片段>"}`。
/// 只记录标量值，表结构不参与覆盖也不备份。
fn record_deepseek_top_level_backup(doc: &Document) -> serde_json::Value {
    let mut recorded = serde_json::Map::new();
    for key in DEEPSEEK_CONFLICT_TOP_LEVEL_KEYS
        .iter()
        .copied()
        .chain(std::iter::once(DEEPSEEK_WEB_SEARCH_KEY))
        .chain(DEEPSEEK_OWNED_TOP_LEVEL_KEYS.iter().copied())
    {
        let Some(item) = doc.get(key) else {
            recorded.insert(key.to_string(), serde_json::json!({ "present": false }));
            continue;
        };
        // 只接管标量值：表结构（例如用户自定义的 `[xxx]` 段）既不覆盖也不备份，
        // 直接删除会造成无法还原的数据丢失，因此整条跳过。
        let Some(existing) = item.as_value() else {
            continue;
        };
        let entry =
            // `Value` 的 Display 会带上值前后的装饰空白，这里裁掉，保证能原样解析回去。
            serde_json::json!({ "present": true, "raw": existing.to_string().trim() });
        recorded.insert(key.to_string(), entry);
    }
    serde_json::Value::Object(recorded)
}

/// 按记录还原顶层键：记录里没有的键不碰，记录为不存在则删除（可能是本次切换新加的）。
fn restore_deepseek_top_level_backup(
    doc: &mut Document,
    record: &serde_json::Map<String, serde_json::Value>,
) {
    let Some(recorded) = record
        .get(DEEPSEEK_TOP_LEVEL_BACKUP_SECTION)
        .and_then(serde_json::Value::as_object)
    else {
        return;
    };
    for (key, entry) in recorded {
        let present = entry
            .get("present")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if !present {
            let _ = doc.remove(key.as_str());
            continue;
        }
        let Some(raw) = entry
            .get("raw")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
        else {
            continue;
        };
        // 用 `key = <原值>` 重新解析，保证字符串/整数/布尔类型与原样一致。
        let Ok(parsed) = crate::modules::codex_config_format::read_codex_config_doc_from_str(
            &format!("{key} = {raw}"),
        ) else {
            continue;
        };
        if let Some(item) = parsed.get(key.as_str()) {
            doc[key.as_str()] = item.clone();
        }
    }
}

/// 切到 DeepSeek 时写入官方要求的配置，并先记录原值以便切走时精确还原：
/// - 禁用内置联网搜索。
/// - 移除与官方 models.json 声明冲突的顶层键。
pub(crate) fn apply_deepseek_config_overrides(doc: &mut Document, base_dir: &Path) {
    if doc.get("desktop").is_none() { doc["desktop"] = toml_edit::table(); }
    if let Some(desktop) = doc["desktop"].as_table_mut() {
        if !desktop.contains_key("enabled-reasoning-efforts") {
            desktop["enabled-reasoning-efforts"] = toml_edit::value(toml_edit::Array::from_iter(["low", "medium", "high", "xhigh", "ultra", "persistent", "max"]));
        } else if let Some(efforts) = desktop["enabled-reasoning-efforts"].as_array_mut() {
            if !efforts.iter().any(|value| value.as_str().is_some_and(|s| s.eq_ignore_ascii_case("max"))) { efforts.push("max"); }
        }
    }
    let backup_path = deepseek_compaction_backup_path(base_dir);
    if !backup_path.exists() {
        let mut original = serde_json::Map::new();
        original.insert(
            DEEPSEEK_TOP_LEVEL_BACKUP_SECTION.to_string(),
            record_deepseek_top_level_backup(doc),
        );
        write_deepseek_compaction_backup(base_dir, &original);
    }
    // 同样只接管标量：Codex 的 `web_search` 是字符串开关，用户若写成表结构就不动它。
    let web_search_is_scalar = match doc.get(DEEPSEEK_WEB_SEARCH_KEY) {
        Some(item) => item.as_value().is_some(),
        None => true,
    };
    if web_search_is_scalar {
        doc[DEEPSEEK_WEB_SEARCH_KEY] = value(DEEPSEEK_WEB_SEARCH_DISABLED);
    }
    for key in DEEPSEEK_CONFLICT_TOP_LEVEL_KEYS {
        // 与备份保持一致：只移除标量项，表结构不动。
        if doc.get(*key).is_some_and(|item| item.as_value().is_some()) {
            let _ = doc.remove(*key);
        }
    }
}

/// 切走 DeepSeek 时还原本次切换改动的配置：按记录恢复原值，没有记录就完全不碰。
pub(crate) fn restore_deepseek_config_overrides(doc: &mut Document, base_dir: &Path) -> bool {
    let backup_path = deepseek_compaction_backup_path(base_dir);
    if !backup_path.exists() {
        return false;
    }
    let record = read_deepseek_compaction_backup(base_dir);
    let _ = fs::remove_file(&backup_path);
    if record.is_empty() {
        return true;
    }
    restore_legacy_deepseek_compaction_override(doc, &record);
    restore_deepseek_top_level_backup(doc, &record);
    true
}

/// 仅备份与当前值能证实旧覆盖时清理，保留用户后来显式修改或删除的配置。
fn restore_legacy_deepseek_compaction_override(
    doc: &mut Document,
    record: &serde_json::Map<String, serde_json::Value>,
) {
    let Some(original) = record.get("remote_compaction_v2") else {
        return;
    };
    let originally_not_false = match original.get("present").and_then(serde_json::Value::as_bool) {
        Some(false) => true,
        Some(true) => original.get("value").and_then(serde_json::Value::as_bool) == Some(true),
        None => false,
    };
    if !originally_not_false || !remove_legacy_remote_compaction_override(doc) {
        return;
    }
    let Some(features) = doc.get_mut("features").and_then(|item| item.as_table_mut()) else {
        return;
    };
    // 旧流程会移除 token_budget。当前显式值可能是用户后来设置的，不能覆盖或删除。
    if features.contains_key("token_budget") {
        return;
    }
    let Some(original) = record.get("token_budget") else {
        return;
    };
    if original.get("present").and_then(serde_json::Value::as_bool) == Some(true) {
        if let Some(value) = original.get("value").and_then(serde_json::Value::as_bool) {
            features["token_budget"] = toml_edit::value(value);
        }
    }
}

/// 实例网关接管 profile 后补回 DeepSeek 的联网搜索与顶层参数兼容配置。
/// 不再写入已移除的压缩开关，也不保证改变客户端的压缩路径。
pub(crate) fn reapply_deepseek_config_overrides_for_dir(base_dir: &Path) -> Result<bool, String> {
    let config_path = get_config_toml_path(base_dir);
    // 没有 config.toml 说明接管流程还没写入 profile 配置，此时单独写参数会生成
    // 缺少 provider 的残缺配置，因此直接跳过。
    if !config_path.exists() {
        return Ok(false);
    }
    let existing = fs::read_to_string(&config_path).unwrap_or_default();
    let mut doc = if existing.trim().is_empty() {
        Document::new()
    } else {
        crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing)
            .map_err(|e| format!("解析 config.toml 失败: {}", e))?
    };
    let mut before_doc = doc.clone();
    let before = crate::modules::codex_config_format::codex_config_doc_to_string(&mut before_doc);
    apply_deepseek_reasoning_effort(&mut doc);
    apply_deepseek_config_overrides(&mut doc, base_dir);
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    if content == before {
        return Ok(false);
    }
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
        .map_err(|e| format!("写入 config.toml 失败: {}", e))?;
    Ok(true)
}

/// 清除旧版本在受管 profile 写入的失效值；保留用户其它 features。
pub(crate) fn remove_legacy_remote_compaction_override(doc: &mut Document) -> bool {
    let Some(features) = doc.get_mut("features").and_then(|item| item.as_table_mut()) else {
        return false;
    };
    if features
        .get("remote_compaction_v2")
        .and_then(|item| item.as_bool())
        != Some(false)
    {
        return false;
    }
    features.remove("remote_compaction_v2");
    true
}

fn cleanup_deepseek_official_model_catalog_for_dir(base_dir: &Path) -> Result<bool, String> {
    let mut changed = false;
    let catalog_path = deepseek_official_model_catalog_path(base_dir);
    if catalog_path.exists() && official_catalog_file_looks_like_deepseek(&catalog_path) {
        fs::remove_file(&catalog_path).map_err(|e| {
            format!(
                "删除 DeepSeek 官方模型目录失败: path={}, error={}",
                catalog_path.display(),
                e
            )
        })?;
        changed = true;
    }

    let config_path = get_config_toml_path(base_dir);
    if !config_path.exists() {
        return Ok(changed);
    }
    let existing = fs::read_to_string(&config_path).unwrap_or_default();
    if existing.trim().is_empty() {
        return Ok(changed);
    }
    let mut doc = crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing)
        .map_err(|e| format!("解析 config.toml 失败: {}", e))?;
    let points_at_official = doc
        .get(CODEX_CONFIG_MODEL_CATALOG_JSON_KEY)
        .and_then(|item| item.as_str())
        .is_some_and(|value| is_deepseek_official_catalog_ref(value, base_dir));
    // 切走 DeepSeek 时还原有效配置原值，并清理旧受管压缩开关。
    let restored_overrides = restore_deepseek_config_overrides(&mut doc, base_dir);
    if points_at_official || restored_overrides {
        if points_at_official {
            let _ = doc.remove(CODEX_CONFIG_MODEL_CATALOG_JSON_KEY);
        }
        let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
        crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
            .map_err(|e| format!("写入 config.toml 失败: {}", e))?;
        changed = true;
    }
    Ok(changed)
}

fn resolve_deepseek_default_model(account: &CodexAccount) -> String {
    resolve_deepseek_startup_model(account)
}

fn official_deepseek_catalog_models() -> Result<Vec<serde_json::Value>, String> {
    let catalog: serde_json::Value = serde_json::from_str(DEEPSEEK_CODEX_MODELS_JSON)
        .map_err(|error| format!("解析官方 DeepSeek models.json 失败: {}", error))?;
    catalog
        .get("models")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .ok_or_else(|| "官方 DeepSeek models.json 缺少 models 数组".to_string())
}

fn official_deepseek_display_name(upstream_model: &str) -> String {
    let upstream_model = upstream_model.trim();
    if upstream_model.eq_ignore_ascii_case("deepseek-v4-flash-vision-exp") {
        "DeepSeek-V4-Flash-Vision-Exp".to_string()
    } else if upstream_model.eq_ignore_ascii_case("deepseek-v4-pro") {
        "DeepSeek-V4-Pro".to_string()
    } else if upstream_model.eq_ignore_ascii_case("deepseek-flash") {
        "DeepSeek-V4.1-Flash".to_string()
    } else if upstream_model.eq_ignore_ascii_case("deepseek-v4-flash") {
        "DeepSeek-V4-Flash".to_string()
    } else {
        // 用户自定义模型：显示名保持模型 ID，便于对照上游。
        upstream_model.to_string()
    }
}

/// 账号模型写入客户端模型目录时使用的显示名：已知供应商模型用官方显示名，
/// 其余（用户自定义模型）保持模型 ID，便于对照上游。
pub(crate) fn provider_model_display_name(model_id: &str) -> String {
    official_deepseek_display_name(model_id)
}

fn deepseek_model_default_vision(value: &serde_json::Value) -> bool {
    value
        .get("input_modalities")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                item.as_str()
                    .is_some_and(|modality| modality.eq_ignore_ascii_case("image"))
            })
        })
}

fn apply_deepseek_model_vision(entry: &mut serde_json::Value, supports_vision: bool) {
    let Some(object) = entry.as_object_mut() else {
        return;
    };
    let modalities = if supports_vision {
        vec![
            serde_json::Value::String("text".to_string()),
            serde_json::Value::String("image".to_string()),
        ]
    } else {
        vec![serde_json::Value::String("text".to_string())]
    };
    object.insert(
        "input_modalities".to_string(),
        serde_json::Value::Array(modalities),
    );
    object.insert(
        "supports_image_detail_original".to_string(),
        serde_json::Value::Bool(false),
    );
}

/// 逐模型识图能力：用户显式开关优先，其次取官方模板声明，未知模型默认不支持。
fn deepseek_model_supports_vision(
    account: &CodexAccount,
    model: &str,
    official_models: &[serde_json::Value],
) -> bool {
    let key = model.trim().to_ascii_lowercase();
    if let Some(explicit) = account.api_model_vision_support.get(&key) {
        return *explicit;
    }
    let template_slug = deepseek_model_alias_template(&key).unwrap_or(key.as_str());
    official_models
        .iter()
        .find(|item| {
            item.get("slug")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|slug| slug.eq_ignore_ascii_case(template_slug))
        })
        .is_some_and(deepseek_model_default_vision)
}

/// 官方默认识图能力（不含用户开关），用于账号规范化时补齐默认值。
fn official_deepseek_model_default_vision(model: &str) -> bool {
    let Ok(official_models) = official_deepseek_catalog_models() else {
        return false;
    };
    let model = model.trim();
    let template_slug = deepseek_model_alias_template(model).unwrap_or(model);
    official_models
        .iter()
        .find(|item| {
            item.get("slug")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|slug| slug.eq_ignore_ascii_case(template_slug))
        })
        .is_some_and(deepseek_model_default_vision)
}

/// 生效的识图能力（用户开关优先，其次官方默认）；供网关能力表使用。
pub(crate) fn deepseek_model_effective_vision(account: &CodexAccount, model: &str) -> bool {
    let key = model.trim().to_ascii_lowercase();
    if let Some(explicit) = account.api_model_vision_support.get(&key) {
        return *explicit;
    }
    official_deepseek_model_default_vision(&key)
}

/// 账号模型列表对应的官方元数据：官方模型用官方条目，其余按模型 ID 派生。
fn deepseek_official_catalog_models_for_account(
    account: &CodexAccount,
) -> Result<Vec<serde_json::Value>, String> {
    let official_models = official_deepseek_catalog_models()?;
    // 默认模型可能是官方别名（如 deepseek-flash），模板要按别名解析后再找。
    let flash_template_slug =
        deepseek_model_alias_template(DEEPSEEK_DEFAULT_MODEL).unwrap_or(DEEPSEEK_DEFAULT_MODEL);
    let flash_template = official_models
        .iter()
        .find(|item| {
            item.get("slug")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|slug| slug.eq_ignore_ascii_case(flash_template_slug))
        })
        .cloned();
    let selected = selected_deepseek_models(&account.api_model_catalog);
    let mut models = Vec::with_capacity(selected.len());
    for model in selected {
        let template_slug = deepseek_model_alias_template(&model).unwrap_or(model.as_str());
        let mut entry = official_models
            .iter()
            .find(|item| {
                item.get("slug")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|slug| slug.eq_ignore_ascii_case(template_slug))
            })
            .cloned()
            .or_else(|| crate::modules::codex_protocol::deepseek_model_template(&model))
            .or_else(|| flash_template.clone())
            .ok_or_else(|| "官方 DeepSeek 模型目录缺少 Flash 模板".to_string())?;
        // 自定义模型从 Flash 模板派生：能力格式保留，但默认不开启识图。
        if !is_official_deepseek_model_slug(&model) {
            apply_deepseek_model_vision(&mut entry, false);
        }
        if let Some(object) = entry.as_object_mut() {
            object.insert("slug".to_string(), serde_json::Value::String(model.clone()));
            object.insert(
                "display_name".to_string(),
                serde_json::Value::String(official_deepseek_display_name(&model)),
            );
            object.insert(
                "description".to_string(),
                serde_json::Value::String(model.clone()),
            );
            object.insert(
                "visibility".to_string(),
                serde_json::Value::String("list".to_string()),
            );
        }
        let supports_vision = deepseek_model_supports_vision(account, &model, &official_models);
        apply_deepseek_model_vision(&mut entry, supports_vision);
        entry["default_reasoning_level"] =
            serde_json::json!(crate::modules::codex_protocol::DEEPSEEK_DEFAULT_REASONING_EFFORT);
        crate::modules::codex_protocol::apply_deepseek_multi_agent_capability(&mut entry);
        models.push(entry);
    }
    Ok(models)
}

pub(crate) fn deepseek_official_catalog_json_for_account(
    account: &CodexAccount,
) -> Result<String, String> {
    let models = deepseek_official_catalog_models_for_account(account)?;
    serde_json::to_string_pretty(&serde_json::json!({ "models": models }))
        .map_err(|error| format!("序列化 DeepSeek 模型目录失败: {}", error))
}

/// CDP 模型列表使用原始 ID，旧 ID 仅用于识别已保存的会话模型。
pub(crate) fn deepseek_injection_model_payload(account: &CodexAccount) -> serde_json::Value {
    let selected = selected_deepseek_models(&account.api_model_catalog);
    let official_models = official_deepseek_catalog_models().unwrap_or_default();
    let payload_models = selected
        .iter()
        .map(|model| {
            serde_json::json!({
                "id": model,
                "name": official_deepseek_display_name(model),
                "vision": deepseek_model_supports_vision(account, model, &official_models),
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "selectedModel": resolve_deepseek_startup_model(account),
        "models": payload_models,
        "reasoningLevels": crate::modules::codex_protocol::DEEPSEEK_REASONING_EFFORTS,
        "defaultReasoningEffort": crate::modules::codex_protocol::DEEPSEEK_DEFAULT_REASONING_EFFORT,
        "shells": crate::modules::codex_local_access::legacy_deepseek_model_aliases(&selected),
    })
}

pub(crate) fn provider_audio_input(account: &CodexAccount, upstream: &str) -> Option<bool> {
    if !account.is_api_key_auth() || !account_wire_api_is_responses(account)
        || is_grok_upstream_provider(account) || is_chatgpt_plan_account(account)
        || is_deepseek_account(account) || crate::modules::codex_remote_service::is_known_account(account)
    {
        return None;
    }
    account.api_model_audio_support.get(&upstream.trim().to_lowercase()).copied()
}

/// CDP 注入用的模型清单（通用版）。
///
/// 官方 DeepSeek 沿用官方模板；其它供应商按上游真实模型 ID 注入，逐模型识图取
/// 「用户显式配置 → 供应商默认」，不做壳位改名。
pub(crate) fn provider_injection_model_payload(account: &CodexAccount) -> serde_json::Value {
    if is_deepseek_account(account) {
        return deepseek_injection_model_payload(account);
    }
    let selected = normalize_api_model_catalog(account.api_model_catalog.clone());
    let payload_models = selected
        .iter()
        .map(|model| {
            let key = model.trim().to_lowercase();
            let vision = account
                .api_model_vision_support
                .get(&key)
                .copied()
                .unwrap_or_else(|| {
                    // 未设置逐模型值时，采用账号级开关或 models.json 声明的图片输入能力。
                    account.api_supports_vision || model_defaults_to_vision_input(model)
                });
            serde_json::json!({
                "id": model,
                "name": model,
                "vision": vision,
                "audio": provider_audio_input(account, model),
            })
        })
        .collect::<Vec<_>>();
    let startup_model = account
        .api_startup_model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| selected.first().cloned())
        .unwrap_or_default();
    serde_json::json!({
        "selectedModel": startup_model,
        "models": payload_models,
        "shells": serde_json::Map::<String, serde_json::Value>::new(),
    })
}

/// 目录排序：默认模型在前，其次 Pro、视觉模型，其余按名称升序。
fn sort_deepseek_catalog_models(models: &mut [serde_json::Value]) {
    models.sort_by(|left, right| {
        let left_slug = left
            .get("slug")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let right_slug = right
            .get("slug")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let rank = |slug: &str| -> u8 {
            if slug.eq_ignore_ascii_case(DEEPSEEK_DEFAULT_MODEL) {
                0
            } else if slug.eq_ignore_ascii_case("deepseek-v4-pro") {
                1
            } else if slug.eq_ignore_ascii_case("deepseek-v4-flash-vision-exp") {
                2
            } else {
                3
            }
        };
        rank(left_slug)
            .cmp(&rank(right_slug))
            .then_with(|| left_slug.cmp(right_slug))
    });
}

/// DeepSeek 单实例模型目录（direct / cdp 模式写进实例 CODEX_HOME 的那份）。
///
/// 直接输出官方 models.json 的完整条目：官方已经声明了 Codex 需要的全部元数据
/// （工具形态、多 agent 版本、客户端最低版本、上下文比例等）。此前用 Codex 内置
/// 模型壳做底再局部覆盖字段，会残留壳模型的计费档位（`service_tiers` /
/// `additional_speed_tiers`）、套餐门控（`available_in_plans`）与技能说明注入开关，
/// 与官方声明不一致。
fn build_deepseek_official_model_catalog_json(account: &CodexAccount) -> Result<String, String> {
    let mut models = deepseek_official_catalog_models_for_account(account)?;
    for model in models.iter_mut() {
        let Some(object) = model.as_object_mut() else {
            continue;
        };
        object.insert(
            "visibility".to_string(),
            serde_json::Value::String("list".to_string()),
        );
        object.insert(
            "supported_in_api".to_string(),
            serde_json::Value::Bool(true),
        );
    }
    sort_deepseek_catalog_models(&mut models);
    if models.is_empty() {
        return Err("DeepSeek 模型目录为空，请至少保留 deepseek-v4-flash".to_string());
    }

    serde_json::to_string_pretty(&serde_json::json!({ "models": models }))
        .map_err(|error| format!("序列化官方 DeepSeek models.json 失败: {}", error))
}

fn sync_deepseek_gateway_catalog_to_dir(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<bool, String> {
    let selected = selected_deepseek_models(&account.api_model_catalog);
    let slots = crate::modules::codex_local_access::raw_provider_model_slots(&selected);
    let content = crate::modules::codex_local_access::decorate_account_catalog_context_windows(
        &crate::modules::codex_local_access::build_official_template_mapped_catalog_json(
            &slots,
            &deepseek_official_catalog_json_for_account(account)?,
        )?,
        &slots,
        account,
        crate::modules::codex_local_access::read_file_model_context_window(&get_config_toml_path(
            base_dir,
        )),
    )?;
    let catalog_path = deepseek_official_model_catalog_path(base_dir);
    let content = crate::modules::codex_model_catalog_capabilities::decorate(&content)?;
    if let Some(parent) = catalog_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "创建 DeepSeek 模型目录失败: path={}, error={}",
                parent.display(),
                e
            )
        })?;
    }
    write_string_atomic(&catalog_path, &content).map_err(|e| {
        format!(
            "写入 DeepSeek 模型目录失败: path={}, error={}",
            catalog_path.display(),
            e
        )
    })?;
    remove_leftover_deepseek_models_json(base_dir);
    if let Err(error) = crate::modules::codex_local_access::invalidate_codex_model_cache(base_dir) {
        logger::log_warn(&format!(
            "[Codex切号] 清理 Codex 模型缓存失败: path={}, error={}",
            base_dir.display(),
            error
        ));
    }

    let config_path = get_config_toml_path(base_dir);
    let existing = fs::read_to_string(&config_path).unwrap_or_default();
    let mut doc = if existing.trim().is_empty() {
        Document::new()
    } else {
        crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing)
            .map_err(|e| format!("解析 config.toml 失败: {}", e))?
    };
    let startup = resolve_deepseek_startup_model(account);
    doc["model"] = value(startup.as_str());
    doc[CODEX_CONFIG_MODEL_CATALOG_JSON_KEY] = value(CODEX_MANAGED_MODEL_CATALOG_FILE);
    apply_deepseek_reasoning_effort(&mut doc);
    apply_deepseek_config_overrides(&mut doc, base_dir);
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
        .map_err(|e| format!("写入 config.toml 失败: {}", e))?;
    cleanup_legacy_managed_model_catalogs(base_dir);
    if let Err(err) = refresh_api_key_provider_projection_in_dir(base_dir, account) {
        logger::log_warn(&format!(
            "[Codex切号] 同步 DeepSeek 网关模型目录后刷新 provider 失败: path={}, error={}",
            base_dir.display(),
            err
        ));
    }
    Ok(true)
}

fn sync_deepseek_official_model_catalog_to_dir(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<bool, String> {
    write_deepseek_official_model_catalog_file(base_dir, account)?;
    let config_path = get_config_toml_path(base_dir);
    let existing = fs::read_to_string(&config_path).unwrap_or_default();
    let mut doc = if existing.trim().is_empty() {
        Document::new()
    } else {
        crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing)
            .map_err(|e| format!("解析 config.toml 失败: {}", e))?
    };
    apply_deepseek_official_catalog_to_doc(&mut doc, account, base_dir);

    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(&config_path, &content)
        .map_err(|e| format!("写入 config.toml 失败: {}", e))?;
    if let Err(err) = refresh_api_key_provider_projection_in_dir(base_dir, account) {
        logger::log_warn(&format!(
            "[Codex切号] 同步 DeepSeek 官方模型目录后刷新 provider 失败: path={}, error={}",
            base_dir.display(),
            err
        ));
    }
    Ok(true)
}

fn normalize_api_key_websocket_capability(account: &mut CodexAccount) -> bool {
    let normalized = account.is_api_key_auth()
        && account.api_provider_mode == CodexApiProviderMode::Custom
        && account.api_wire_api.as_deref() == Some("responses")
        && account.api_supports_websockets;
    if account.api_supports_websockets == normalized {
        return false;
    }
    account.api_supports_websockets = normalized;
    true
}

fn lookup_api_model_context_window(windows: &HashMap<String, i64>, model: &str) -> Option<i64> {
    let key = model.trim();
    if key.is_empty() {
        return None;
    }
    windows
        .get(key)
        .copied()
        .or_else(|| {
            windows
                .iter()
                .find_map(|(name, window)| name.trim().eq_ignore_ascii_case(key).then_some(*window))
        })
        .filter(|value| *value > 0)
}

pub(crate) fn normalize_api_model_context_windows(
    windows: HashMap<String, i64>,
    catalog: &[String],
    mappings: &[CodexApiModelMapping],
) -> HashMap<String, i64> {
    let mut allowed = Vec::new();
    let mut seen = HashSet::new();
    for model in catalog
        .iter()
        .map(|item| item.as_str())
        .chain(mappings.iter().flat_map(|mapping| {
            [
                mapping.client_model.as_str(),
                mapping.upstream_model.as_str(),
            ]
        }))
    {
        let key = model.trim();
        if key.is_empty() {
            continue;
        }
        let fingerprint = key.to_ascii_lowercase();
        if !seen.insert(fingerprint) {
            continue;
        }
        allowed.push(key.to_string());
    }

    let mut next = HashMap::new();
    if allowed.is_empty() {
        for (name, window) in windows {
            let key = name.trim();
            if !key.is_empty() && window > 0 {
                next.insert(key.to_string(), window);
            }
        }
        return next;
    }

    for model in allowed {
        if let Some(window) = lookup_api_model_context_window(&windows, &model) {
            next.insert(model, window);
        }
    }
    next
}

fn normalize_responses_tools(value: Option<String>) -> Option<String> {
    value.filter(|s| matches!(s.as_str(), "search" | "code_mode_only"))
}

fn apply_api_key_fields(
    account: &mut CodexAccount,
    api_key: &str,
    provider_config: ApiProviderConfig,
    api_model_catalog: Vec<String>,
    api_sync_model_catalog_to_codex: bool,
    api_wire_api: Option<String>,
    api_supports_websockets: bool,
    api_supports_vision: bool,
    api_model_vision_support: std::collections::HashMap<String, bool>,
    api_vision_routing_model: Option<String>,
    api_model_context_windows: Option<HashMap<String, i64>>,
    api_auth_scheme: Option<String>,
    api_responses_tools: Option<String>,
    api_model_audio_support: Option<std::collections::HashMap<String, bool>>,
) {
    let is_cockpit_api = provider_config
        .provider_id
        .as_deref()
        .map(|value| value.eq_ignore_ascii_case(CODEX_COCKPIT_API_PROVIDER_ID))
        .unwrap_or(false)
        || is_cockpit_api_base_url(provider_config.base_url.as_deref());
    let plan_type = if is_cockpit_api {
        COCKPIT_API_LOGIN_PLAN_TYPE
    } else {
        API_KEY_LOGIN_PLAN_TYPE
    };

    let credential_changed = account.openai_api_key.as_deref() != Some(api_key)
        || account.api_base_url != provider_config.base_url;
    if api_model_audio_support.is_some() || credential_changed {
        account.api_model_audio_support =
            normalize_api_model_input_support(api_model_audio_support.unwrap_or_default());
    }
    if api_responses_tools.is_some() || credential_changed {
        account.api_responses_tools = normalize_responses_tools(api_responses_tools);
    }
    account.auth_mode = CodexAuthMode::Apikey;
    account.agent_identity = None;
    account.openai_api_key = Some(api_key.to_string());
    account.api_base_url = provider_config.base_url;
    account.api_provider_mode = provider_config.mode;
    account.api_provider_id = provider_config.provider_id;
    account.api_provider_name = provider_config.provider_name;
    account.api_model_catalog = normalize_api_model_catalog(api_model_catalog);
    account.api_model_context_windows = normalize_api_model_context_windows(
        api_model_context_windows.unwrap_or_else(|| account.api_model_context_windows.clone()),
        &account.api_model_catalog,
        &account.api_model_mappings,
    );
    account.api_sync_model_catalog_to_codex = api_sync_model_catalog_to_codex;
    account.api_wire_api = normalize_api_wire_api(api_wire_api);
    if let Some(scheme) = api_auth_scheme { account.api_auth_scheme = Some(if scheme == "bearer" { "bearer" } else { "x-api-key" }.into()); }
    account.api_supports_websockets = api_supports_websockets;
    let _ = normalize_api_key_websocket_capability(account);
    account.api_supports_vision = api_supports_vision;
    account.api_model_vision_support = normalize_api_model_input_support(api_model_vision_support);
    account.api_vision_routing_model = normalize_optional_value(api_vision_routing_model);
    let _ = upgrade_opencode_go_model_catalog(account);
    account.email = build_api_key_email(api_key);
    if is_cockpit_api && normalize_optional_ref(account.account_name.as_deref()).is_none() {
        account.account_name = Some(COCKPIT_API_DEFAULT_ACCOUNT_NAME.to_string());
    }
    account.plan_type = Some(plan_type.to_string());
    account.tokens = CodexTokens {
        id_token: String::new(),
        access_token: String::new(),
        refresh_token: None,
    };
    account.user_id = None;
    account.subscription_active_until = None;
    account.account_id = None;
    account.organization_id = None;
    account.account_structure = None;
    account.quota = None;
    account.quota_error = None;
}

fn normalize_api_model_input_support(
    values: std::collections::HashMap<String, bool>,
) -> std::collections::HashMap<String, bool> {
    values
        .into_iter()
        .filter_map(|(model, supports)| {
            let model = model.trim().to_lowercase();
            if model.is_empty() {
                None
            } else {
                Some((model, supports))
            }
        })
        .collect()
}

fn extract_api_key_from_auth_file(auth_file: &CodexAuthFile) -> Option<String> {
    auth_file
        .openai_api_key
        .as_ref()
        .and_then(|value| value.as_str())
        .and_then(|value| normalize_api_key(value))
}

fn extract_api_base_url_from_auth_file(auth_file: &CodexAuthFile) -> Option<String> {
    normalize_api_base_url(auth_file.base_url.as_deref())
}

fn extract_api_base_url_from_json_value(value: &serde_json::Value) -> Option<String> {
    normalize_api_base_url(
        value
            .get("base_url")
            .and_then(|v| v.as_str())
            .or_else(|| value.get("api_base_url").and_then(|v| v.as_str()))
            .or_else(|| value.get("apiBaseUrl").and_then(|v| v.as_str())),
    )
}

fn normalize_optional_json_str(value: Option<&serde_json::Value>) -> Option<String> {
    normalize_optional_ref(value.and_then(|item| item.as_str()))
}

fn normalize_optional_json_scalar(value: Option<&serde_json::Value>) -> Option<String> {
    value.and_then(|item| {
        if let Some(raw) = item.as_str() {
            return normalize_optional_ref(Some(raw));
        }
        if let Some(raw) = item.as_i64() {
            return Some(raw.to_string());
        }
        if let Some(raw) = item.as_u64() {
            return Some(raw.to_string());
        }
        if let Some(raw) = item.as_f64() {
            if raw.is_finite() {
                return Some(raw.trunc().to_string());
            }
        }
        None
    })
}

const ACCOUNT_CHECK_ID_KEYS: &[&str] = &["account_id", "id", "chatgpt_account_id", "workspace_id"];
const ACCOUNT_CHECK_ORG_KEYS: &[&str] = &["organization_id", "org_id", "workspace_id"];

fn extract_account_record_field(
    record: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(value) = normalize_optional_json_str(record.get(*key)) {
            return Some(value);
        }
    }
    None
}

fn extract_account_check_record_field(
    item: &crate::modules::codex_quota::AccountCheckRecord,
    keys: &[&str],
) -> Option<String> {
    let outer = item.node.as_object()?;
    let inner = crate::modules::codex_quota::account_check_record_parts(item)
        .map(|(account_record, _)| account_record);
    inner
        .and_then(|record| extract_account_record_field(record, keys))
        .or_else(|| extract_account_record_field(outer, keys))
}

fn record_key_equals(item: &crate::modules::codex_quota::AccountCheckRecord, expected: &str) -> bool {
    normalize_optional_ref(item.key.as_deref()).as_deref() == Some(expected)
}

fn find_account_check_record_by_account_id<'a>(
    records: &'a [crate::modules::codex_quota::AccountCheckRecord],
    expected_id: &str,
) -> Option<&'a crate::modules::codex_quota::AccountCheckRecord> {
    records
        .iter()
        .find(|item| {
            record_key_equals(item, expected_id)
                && extract_account_check_record_field(item, ACCOUNT_CHECK_ID_KEYS)
                    .as_deref()
                    .is_none_or(|candidate| candidate == expected_id)
        })
        .or_else(|| {
            records.iter().find(|item| {
                extract_account_check_record_field(item, ACCOUNT_CHECK_ID_KEYS).as_deref()
                    == Some(expected_id)
            })
        })
}

fn key_looks_like_explicit_workspace_id(key: &str) -> bool {
    key.starts_with("account-")
        || key.starts_with("acct_")
        || uuid::Uuid::parse_str(key).is_ok()
}

fn find_account_check_record_by_org_id<'a>(
    records: &'a [crate::modules::codex_quota::AccountCheckRecord],
    expected_org_id: &str,
    expected_account_id: Option<&str>,
) -> Option<&'a crate::modules::codex_quota::AccountCheckRecord> {
    let compatible_with_expected_account = |item: &crate::modules::codex_quota::AccountCheckRecord| {
        let Some(expected_id) = expected_account_id else {
            return true;
        };
        let candidate_compatible = extract_account_check_record_field(item, ACCOUNT_CHECK_ID_KEYS)
            .as_deref()
            .is_none_or(|candidate| candidate == expected_id);
        let key_compatible = normalize_optional_ref(item.key.as_deref())
            .as_deref()
            .is_none_or(|key| {
                !key_looks_like_explicit_workspace_id(key)
                    || key == expected_id
                    || key == expected_org_id
            });
        candidate_compatible && key_compatible
    };

    records
        .iter()
        .find(|item| {
            record_key_equals(item, expected_org_id) && compatible_with_expected_account(item)
        })
        .or_else(|| {
            records.iter().find(|item| {
                compatible_with_expected_account(item)
                    && extract_account_check_record_field(item, ACCOUNT_CHECK_ORG_KEYS).as_deref()
                        == Some(expected_org_id)
            })
        })
}

fn collect_account_records(
    payload: &serde_json::Value,
) -> Vec<crate::modules::codex_quota::AccountCheckRecord> {
    crate::modules::codex_quota::collect_subscription_account_records(payload)
}

fn resolve_account_check_target_account_id(account: &CodexAccount) -> Option<String> {
    normalize_optional_ref(account.account_id.as_deref())
        .or_else(|| extract_chatgpt_account_id_from_access_token(account.tokens.access_token.trim()))
}

fn parse_account_profile_from_check_response(
    payload: &serde_json::Value,
    account: &CodexAccount,
) -> Result<(Option<String>, Option<String>, Option<String>), String> {
    let records = collect_account_records(payload);
    if records.is_empty() {
        return Err("官方账号检查响应中未包含可用工作区记录".to_string());
    }

    let ordering_first_id = payload
        .get("account_ordering")
        .and_then(|value| value.as_array())
        .and_then(|items| items.first())
        .and_then(|value| value.as_str())
        .and_then(|value| normalize_optional_ref(Some(value)));
    let expected_account_id = resolve_account_check_target_account_id(account);
    let expected_org_id = normalize_optional_ref(account.organization_id.as_deref());

    let selected = if expected_account_id.is_some() || expected_org_id.is_some() {
        let by_account = expected_account_id
            .as_deref()
            .and_then(|expected_id| find_account_check_record_by_account_id(&records, expected_id));
        let by_org = if by_account.is_none() {
            expected_org_id.as_deref().and_then(|org_id| {
                find_account_check_record_by_org_id(
                    &records,
                    org_id,
                    expected_account_id.as_deref(),
                )
            })
        } else {
            None
        };
        match by_account.or(by_org) {
            Some(record) => record,
            None => {
                return Err("官方账号检查响应中未找到目标工作区资料".to_string());
            }
        }
    } else {
        ordering_first_id
            .as_deref()
            .and_then(|ordering_id| find_account_check_record_by_account_id(&records, ordering_id))
            .or_else(|| {
                records
                    .iter()
                    .find(|item| crate::modules::codex_quota::account_check_record_is_default(item))
            })
            .unwrap_or(&records[0])
    };

    let account_name = extract_account_check_record_field(
        selected,
        &[
            "name",
            "display_name",
            "account_name",
            "organization_name",
            "workspace_name",
            "title",
        ],
    );
    let account_structure = extract_account_check_record_field(
        selected,
        &[
            "structure",
            "account_structure",
            "kind",
            "type",
            "account_type",
        ],
    );
    let account_id = extract_account_check_record_field(selected, ACCOUNT_CHECK_ID_KEYS);

    if account_name.is_none() && account_structure.is_none() && account_id.is_none() {
        return Err("官方账号检查响应缺少目标工作区资料".to_string());
    }

    if account_name.is_none() {
        let is_personal_structure = account_structure
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().contains("personal"));
        let remote_plan = crate::modules::codex_quota::account_check_record_plan_type(selected);
        let effective_plan = remote_plan.as_deref().or(account.plan_type.as_deref());
        let requires_workspace_name =
            !is_personal_structure && crate::modules::codex_wakeup::is_team_like_plan(effective_plan);
        if requires_workspace_name {
            return Err("官方账号检查响应缺少 Team/Business 工作区名称".to_string());
        }
    }

    Ok((account_name, account_structure, account_id))
}
