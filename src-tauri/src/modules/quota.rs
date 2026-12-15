use crate::models::{CreditInfo, QuotaData, TokenData};
use crate::modules;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[path = "antigravity_legacy_quota.rs"]
pub(super) mod legacy;

const CLOUD_CODE_DAILY_BASE_URL: &str = "https://daily-cloudcode-pa.googleapis.com";
const CLOUD_CODE_PROD_BASE_URL: &str = "https://cloudcode-pa.googleapis.com";
const CLOUD_CODE_AUTOPUSH_SANDBOX_BASE_URL: &str =
    "https://autopush-cloudcode-pa.sandbox.googleapis.com";
const LOAD_CODE_ASSIST_PATH: &str = "v1internal:loadCodeAssist";
const ONBOARD_USER_PATH: &str = "v1internal:onboardUser";
const DEFAULT_ATTEMPTS: usize = 1;
const BACKOFF_BASE_MS: u64 = 500;
const BACKOFF_MAX_MS: u64 = 4000;
const ONBOARD_POLL_DELAY_MS: u64 = 500;
const DEFAULT_CLOUD_CODE_IDE_VERSION: &str = "2.25.0";
const DEFAULT_CLOUD_CODE_CL: &str = "1003475615";
const DEFAULT_LOAD_CODE_ASSIST_UA_OS: &str = "windows";
const DEFAULT_LOAD_CODE_ASSIST_UA_ARCH: &str = "amd64";
const DEFAULT_GOOGLE_API_NODEJS_CLIENT_VERSION: &str = "10.3.0";
const DEFAULT_CLOUD_CODE_USER_AGENT: &str =
    "antigravity/2.25.0 (aidev_client; os_type=windows; arch=amd64; cl=1003475615)";
const DEFAULT_LOAD_CODE_ASSIST_USER_AGENT: &str =
    "antigravity/2.25.0 windows/amd64 google-api-nodejs-client/10.3.0";
const DEFAULT_X_GOOG_API_CLIENT_NODE_VERSION: &str = "22.21.1";

#[derive(Debug, Clone, Default)]
pub struct QuotaCloudCodeContext {
    pub preferred_project_id: Option<String>,
    pub is_gcp_tos: bool,
}

impl QuotaCloudCodeContext {
    pub fn from_token(token: &TokenData) -> Self {
        Self {
            preferred_project_id: valid_cloud_code_project_id(token.project_id.as_deref())
                .map(str::to_string),
            is_gcp_tos: token.is_gcp_tos.unwrap_or(false),
        }
    }
}

fn valid_cloud_code_project_id(project_id: Option<&str>) -> Option<&str> {
    project_id
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "aicode-consumers")
}

fn env_var_trimmed(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn env_bool(name: &str) -> bool {
    match env_var_trimmed(name)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "1" | "true" | "yes" | "on" => true,
        _ => false,
    }
}

fn env_quality_is_insider_or_dev() -> bool {
    matches!(
        env_var_trimmed("ANTIGRAVITY_APP_QUALITY")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "insider" | "dev"
    )
}

fn parse_semver_tuple(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version
        .trim()
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn resolve_cloud_code_version(
    official_version: &str,
    cached_installed_version: impl FnOnce() -> Option<String>,
) -> String {
    let installed;
    let version = if official_version.trim().is_empty() {
        installed = cached_installed_version().unwrap_or_default();
        installed.trim()
    } else {
        official_version.trim()
    };
    match (
        parse_semver_tuple(version),
        parse_semver_tuple(DEFAULT_CLOUD_CODE_IDE_VERSION),
    ) {
        (Some(detected), Some(minimum)) if detected >= minimum => version.to_string(),
        _ => DEFAULT_CLOUD_CODE_IDE_VERSION.to_string(),
    }
}

// Quota reads use cached metadata immediately; native process/file probes run off-thread.
static VERSION_PROBE: std::sync::Mutex<(bool, Option<std::time::Instant>)> =
    std::sync::Mutex::new((false, None));

fn schedule_installed_version_probe() {
    let Ok(mut state) = VERSION_PROBE.try_lock() else {
        return;
    };
    if state.0
        || state
            .1
            .is_some_and(|started| started.elapsed() < std::time::Duration::from_secs(60))
    {
        return;
    }
    *state = (true, Some(std::time::Instant::now()));
    drop(state);
    tauri::async_runtime::spawn(async {
        let result = tauri::async_runtime::spawn_blocking(|| {
            crate::commands::system::resolve_antigravity_installed_version_info_for_target(None)
        })
        .await;
        if let Err(error) = result {
            modules::logger::log_warn(&format!("[Quota] Installed version probe failed: {error}"));
        }
        if let Ok(mut state) = VERSION_PROBE.lock() {
            state.0 = false;
        }
    });
}

fn official_antigravity_version_for_cloud_code() -> String {
    resolve_cloud_code_version(
        &crate::modules::wakeup_gateway::official_antigravity_app_version(),
        || {
            let cached =
                crate::commands::system::get_cached_antigravity_installed_version_info_for_target(
                    None,
                );
            if cached.is_none() {
                schedule_installed_version_probe();
            }
            cached.map(|info| info.version)
        },
    )
}

fn load_code_assist_user_agent_os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "windows",
        "linux" => "linux",
        _ => DEFAULT_LOAD_CODE_ASSIST_UA_OS,
    }
}

fn load_code_assist_user_agent_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => DEFAULT_LOAD_CODE_ASSIST_UA_ARCH,
    }
}

fn read_json_version_field(path: &std::path::Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&content).ok()?;
    value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn google_api_nodejs_client_version_for_load_code_assist() -> String {
    if let Some(root) = crate::modules::wakeup_gateway::official_antigravity_root_for_version() {
        let candidates = [
            root.join("Contents")
                .join("Resources")
                .join("app")
                .join("node_modules")
                .join("google-auth-library")
                .join("package.json"),
            root.join("resources")
                .join("app")
                .join("node_modules")
                .join("google-auth-library")
                .join("package.json"),
            root.join("node_modules")
                .join("google-auth-library")
                .join("package.json"),
        ];

        for candidate in candidates {
            if let Some(version) = read_json_version_field(&candidate) {
                return version;
            }
        }
    }

    DEFAULT_GOOGLE_API_NODEJS_CLIENT_VERSION.to_string()
}

fn build_load_code_assist_user_agent() -> String {
    let ide_version = official_antigravity_version_for_cloud_code();
    let os = load_code_assist_user_agent_os();
    let arch = load_code_assist_user_agent_arch();
    let google_client_version = google_api_nodejs_client_version_for_load_code_assist();
    if ide_version.trim().is_empty()
        || os.trim().is_empty()
        || arch.trim().is_empty()
        || google_client_version.trim().is_empty()
    {
        return DEFAULT_LOAD_CODE_ASSIST_USER_AGENT.to_string();
    }

    format!(
        "antigravity/{} {}/{} google-api-nodejs-client/{}",
        ide_version, os, arch, google_client_version
    )
}

pub(crate) fn build_cloud_code_user_agent() -> String {
    let ide_version = official_antigravity_version_for_cloud_code();
    let os = load_code_assist_user_agent_os();
    let arch = load_code_assist_user_agent_arch();
    if ide_version.trim().is_empty() || os.trim().is_empty() || arch.trim().is_empty() {
        return DEFAULT_CLOUD_CODE_USER_AGENT.to_string();
    }
    format!(
        "antigravity/{} (aidev_client; os_type={}; arch={}; cl={})",
        ide_version, os, arch, DEFAULT_CLOUD_CODE_CL
    )
}

fn load_code_assist_user_agent() -> String {
    let ua = build_load_code_assist_user_agent();
    if ua.trim().is_empty() {
        return DEFAULT_LOAD_CODE_ASSIST_USER_AGENT.to_string();
    }
    ua
}

fn load_code_assist_x_goog_api_client() -> String {
    if let Ok(raw) = std::env::var("AG_LOAD_CODE_ASSIST_NODE_VERSION") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return format!("gl-node/{}", trimmed);
        }
    }
    format!("gl-node/{}", DEFAULT_X_GOOG_API_CLIENT_NODE_VERSION)
}

fn cloud_code_platform_name() -> &'static str {
    match (
        load_code_assist_user_agent_os(),
        load_code_assist_user_agent_arch(),
    ) {
        ("darwin", "amd64") => "DARWIN_AMD64",
        ("darwin", "arm64") => "DARWIN_ARM64",
        ("linux", "amd64") => "LINUX_AMD64",
        ("linux", "arm64") => "LINUX_ARM64",
        ("windows", "amd64") => "WINDOWS_AMD64",
        _ => "PLATFORM_UNSPECIFIED",
    }
}

fn cloud_code_plugin_version() -> String {
    let version = env!("CARGO_PKG_VERSION").trim();
    if version.is_empty() {
        return "unknown".to_string();
    }
    version.to_string()
}

fn build_cloud_code_metadata(duet_project: Option<&str>) -> Value {
    let mut metadata = serde_json::Map::new();
    metadata.insert(
        "ideName".to_string(),
        Value::String("antigravity".to_string()),
    );
    metadata.insert(
        "ideType".to_string(),
        Value::String("ANTIGRAVITY".to_string()),
    );
    metadata.insert(
        "ideVersion".to_string(),
        Value::String(official_antigravity_version_for_cloud_code()),
    );
    metadata.insert(
        "pluginVersion".to_string(),
        Value::String(cloud_code_plugin_version()),
    );
    metadata.insert(
        "platform".to_string(),
        Value::String(cloud_code_platform_name().to_string()),
    );
    metadata.insert(
        "updateChannel".to_string(),
        Value::String("stable".to_string()),
    );
    metadata.insert(
        "pluginType".to_string(),
        Value::String("GEMINI".to_string()),
    );
    if let Some(project) = duet_project
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        metadata.insert(
            "duetProject".to_string(),
            Value::String(project.to_string()),
        );
    }
    Value::Object(metadata)
}

pub(crate) fn resolve_cloud_code_base_url(ctx: &QuotaCloudCodeContext) -> String {
    select_cloud_code_base_url(
        ctx,
        env_var_trimmed("ANTIGRAVITY_CLOUD_CODE_URL_OVERRIDE").as_deref(),
        env_bool("ANTIGRAVITY_IS_GOOGLE_INTERNAL"),
        env_quality_is_insider_or_dev(),
    )
}

fn select_cloud_code_base_url(
    ctx: &QuotaCloudCodeContext,
    override_url: Option<&str>,
    is_google_internal: bool,
    is_insider_or_dev: bool,
) -> String {
    // Preserve the host routing order: override > GCP ToS with project > internal > daily.
    if let Some(override_url) = override_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return override_url.to_string();
    }

    if ctx.is_gcp_tos && valid_cloud_code_project_id(ctx.preferred_project_id.as_deref()).is_some()
    {
        return CLOUD_CODE_PROD_BASE_URL.to_string();
    }

    if is_google_internal && is_insider_or_dev {
        return CLOUD_CODE_AUTOPUSH_SANDBOX_BASE_URL.to_string();
    }

    CLOUD_CODE_DAILY_BASE_URL.to_string()
}

fn header_value(headers: &reqwest::header::HeaderMap, name: reqwest::header::HeaderName) -> String {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("-")
        .to_string()
}

fn log_subscription_tier_result(email: &str, subscription_tier: Option<&String>, reason: &str) {
    if let Some(tier) = subscription_tier {
        crate::modules::logger::log_info(&format!("📊 [{}] 订阅识别成功: {}", email, tier));
    } else {
        crate::modules::logger::log_warn(&format!(
            "⚠️ [{}] 订阅识别失败: UNKNOWN ({})",
            email, reason
        ));
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct QuotaResponse {
    models: std::collections::HashMap<String, ModelInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ModelInfo {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "quotaInfo")]
    quota_info: Option<QuotaInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct QuotaInfo {
    #[serde(rename = "remainingFraction")]
    remaining_fraction: Option<f64>,
    #[serde(rename = "resetTime")]
    reset_time: Option<String>,
}

pub(crate) fn is_tos_denial(message: &str) -> bool {
    message.to_ascii_lowercase().contains("this service has been disabled in this account for violation of terms of service")
}

pub(crate) fn is_explicit_quota_denial(reason: Option<&str>, validation_url: Option<&str>) -> bool {
    matches!(reason, Some("VALIDATION_REQUIRED" | "SUBSCRIPTION_REQUIRED" | "TOS_VIOLATION"))
        || validation_url.is_some_and(|url| !url.trim().is_empty())
}

pub fn format_google_validation_url(raw_url: &str, email: &str) -> String {
    let email = email.trim();
    if raw_url.trim().is_empty() || email.is_empty() {
        return raw_url.to_string();
    }

    match url::Url::parse(raw_url) {
        Ok(mut parsed) => {
            let host = match parsed.host_str() {
                Some(h) => h.to_ascii_lowercase(),
                None => return raw_url.to_string(),
            };
            let is_google_host = host == "accounts.google.com"
                || host == "google.com"
                || host.ends_with(".google.com");
            if !is_google_host {
                return raw_url.to_string();
            }

            let mut pairs: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();
            let has_valid_authuser = pairs.iter().any(|(k, v)| {
                k == "authuser"
                    && !v.trim().is_empty()
                    && !v.trim().chars().all(|c| c.is_ascii_digit())
            });
            let has_login_hint = pairs
                .iter()
                .any(|(k, v)| k == "login_hint" && !v.trim().is_empty());
            let has_email = pairs
                .iter()
                .any(|(k, v)| k == "Email" && !v.trim().is_empty());

            if !has_valid_authuser {
                pairs.retain(|(k, _)| k != "authuser");
                pairs.push(("authuser".to_string(), email.to_string()));
            }
            if !has_login_hint {
                pairs.retain(|(k, _)| k != "login_hint");
                pairs.push(("login_hint".to_string(), email.to_string()));
            }
            if !has_email {
                pairs.retain(|(k, _)| k != "Email");
                pairs.push(("Email".to_string(), email.to_string()));
            }

            parsed.query_pairs_mut().clear().extend_pairs(pairs);
            parsed.to_string()
        }
        Err(_) => raw_url.to_string(),
    }
}

#[derive(Debug, Deserialize)]
struct LoadProjectResponse {
    #[serde(rename = "cloudaicompanionProject")]
    project: Option<serde_json::Value>,
    #[serde(rename = "currentTier")]
    current_tier: Option<Tier>,
    #[serde(rename = "paidTier")]
    paid_tier: Option<Tier>,
    #[serde(rename = "allowedTiers")]
    allowed_tiers: Option<Vec<AllowedTier>>,
}

impl LoadProjectResponse {
    fn subscription_tier(&self) -> Option<String> {
        self.paid_tier.as_ref().and_then(Tier::resolved_identifier)
            .or_else(|| self.current_tier.as_ref().and_then(Tier::resolved_identifier))
    }

    fn current_gcp_tos(&self) -> Option<bool> {
        let current = self.current_tier.as_ref()?;
        current.uses_gcp_tos.or_else(|| {
            let id = current.id.as_deref()?;
            self.allowed_tiers.as_ref()?.iter().find_map(|tier| {
                (tier.id.as_deref() == Some(id)).then_some(tier.uses_gcp_tos).flatten()
            })
        })
    }
}

#[derive(Debug, Deserialize)]
struct AllowedTier {
    id: Option<String>,
    #[serde(rename = "isDefault")]
    is_default: Option<bool>,
    #[serde(rename = "usesGcpTos")]
    uses_gcp_tos: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct Tier {
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(rename = "clientExperienceTag", default)]
    client_experience_tag: Option<String>,
    #[serde(rename = "usesGcpTos")]
    uses_gcp_tos: Option<bool>,
    #[serde(rename = "availableCredits", default)]
    available_credits: Option<Vec<AvailableCreditRaw>>,
}

impl Tier {
    fn resolved_identifier(&self) -> Option<String> {
        [
            self.id.as_deref(),
            self.client_experience_tag.as_deref(),
            self.name.as_deref(),
            self.description.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|value| !value.is_empty() && !value.eq_ignore_ascii_case("unknown"))
        .map(str::to_string)
    }
}

#[derive(Debug, Deserialize)]
struct AvailableCreditRaw {
    #[serde(rename = "creditType")]
    credit_type: Option<String>,
    #[serde(rename = "creditAmount")]
    credit_amount: Option<String>,
    #[serde(rename = "minimumCreditAmountForUsage")]
    minimum_credit_amount_for_usage: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OnboardUserResponse {
    name: Option<String>,
    done: Option<bool>,
    response: Option<OnboardResponse>,
}

#[derive(Debug, Deserialize)]
struct OnboardResponse {
    #[serde(rename = "cloudaicompanionProject")]
    project: Option<serde_json::Value>,
}


fn build_load_code_assist_payload(project_id: Option<&str>) -> serde_json::Value {
    let mut payload = json!({
        "metadata": build_cloud_code_metadata(project_id),
        "mode": "FULL_ELIGIBILITY_CHECK"
    });
    if let Some(project_id) = project_id.filter(|id| !id.trim().is_empty()) {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "cloudaicompanionProject".to_string(),
                serde_json::Value::String(project_id.to_string()),
            );
        }
    }
    payload
}

fn extract_project_id(value: &serde_json::Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(obj) = value.as_object() {
        if let Some(id_value) = obj.get("id") {
            if let Some(id) = id_value.as_str() {
                if !id.is_empty() {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

fn pick_onboard_tier(allowed: &[AllowedTier]) -> Option<String> {
    if let Some(default) = allowed.iter().find(|tier| tier.is_default.unwrap_or(false)) {
        if let Some(id) = default.id.clone() {
            return Some(id);
        }
    }
    if let Some(first) = allowed.iter().find(|tier| tier.id.is_some()) {
        return first.id.clone();
    }
    if !allowed.is_empty() {
        return Some("LEGACY".to_string());
    }
    None
}

fn get_backoff_delay_ms(attempt: usize) -> u64 {
    if attempt < 2 {
        return 0;
    }
    let raw = BACKOFF_BASE_MS.saturating_mul(2u64.saturating_pow((attempt - 2) as u32));
    let jitter = rand::random::<u64>() % 100;
    std::cmp::min(raw + jitter, BACKOFF_MAX_MS)
}

async fn try_onboard_user(
    client: &reqwest::Client,
    base_url: &str,
    access_token: &str,
    tier_id: &str,
    project_id: Option<&str>,
) -> Result<Option<String>, String> {
    let mut payload = json!({
        "tierId": tier_id,
        "metadata": build_cloud_code_metadata(project_id)
    });
    let ua = load_code_assist_user_agent();
    if let Some(project_id) = project_id.filter(|id| !id.trim().is_empty()) {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "cloudaicompanionProject".to_string(),
                serde_json::Value::String(project_id.to_string()),
            );
        }
    }

    let response = client
        .post(format!("{}/{}", base_url, ONBOARD_USER_PATH))
        .bearer_auth(access_token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::USER_AGENT, &ua)
        .header(reqwest::header::ACCEPT_ENCODING, "gzip")
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("onboardUser 网络错误: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        return Err(format!("onboardUser 失败: {} - {}", status, text));
    }

    let mut data = response
        .json::<OnboardUserResponse>()
        .await
        .map_err(|e| format!("onboardUser 解析失败: {}", e))?;

    loop {
        if data.done.unwrap_or(false) {
            if let Some(project) = data.response.and_then(|resp| resp.project) {
                return Ok(extract_project_id(&project));
            }
            return Ok(None);
        }

        let op_name = data
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "onboardUser 未完成但缺少 operation name".to_string())?;

        let poll_response = client
            .get(format!("{}/v1internal/{}", base_url, op_name))
            .bearer_auth(access_token)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::USER_AGENT, &ua)
            .header(reqwest::header::ACCEPT_ENCODING, "gzip")
            .send()
            .await
            .map_err(|e| format!("onboardUser 轮询网络错误: {}", e))?;

        if !poll_response.status().is_success() {
            let status = poll_response.status();
            let text = poll_response.text().await.unwrap_or_default();
            return Err(format!("onboardUser 轮询失败: {} - {}", status, text));
        }

        data = poll_response
            .json::<OnboardUserResponse>()
            .await
            .map_err(|e| format!("onboardUser 轮询解析失败: {}", e))?;

        tokio::time::sleep(std::time::Duration::from_millis(ONBOARD_POLL_DELAY_MS)).await;
    }
}

/// 从 paidTier.availableCredits 提取有效积分信息
fn extract_credits_from_tier(tier: &Tier) -> Vec<CreditInfo> {
    tier.available_credits
        .as_ref()
        .map(|credits| {
            credits
                .iter()
                .filter_map(|raw| {
                    let credit_type = raw.credit_type.as_ref()?.clone();
                    // 仅保留有 creditAmount 的条目
                    if raw.credit_amount.is_none() {
                        return None;
                    }
                    Some(CreditInfo {
                        credit_type,
                        credit_amount: raw.credit_amount.clone(),
                        minimum_credit_amount_for_usage: raw
                            .minimum_credit_amount_for_usage
                            .clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct ProjectMetadataResult {
    pub project_id: Option<String>,
    pub subscription_tier: Option<String>,
    pub credits: Vec<CreditInfo>,
    pub is_gcp_tos: Option<bool>,
}

fn load_code_assist_request(
    client: &reqwest::Client,
    base_url: &str,
    access_token: &str,
    project_id: Option<&str>,
    user_agent: &str,
    api_client: &str,
) -> reqwest::RequestBuilder {
    client
        .post(format!("{base_url}/{LOAD_CODE_ASSIST_PATH}"))
        .bearer_auth(access_token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::USER_AGENT, user_agent)
        .header("x-goog-api-client", api_client)
        .header(reqwest::header::ACCEPT, "*/*")
        .header(reqwest::header::ACCEPT_ENCODING, "gzip, deflate, br")
        .json(&build_load_code_assist_payload(project_id))
}

/// Read the active paid/current tier without onboarding the account or querying legacy quota.
pub(super) async fn read_subscription_tier(
    client: &reqwest::Client,
    token: &TokenData,
) -> Result<Option<String>, String> {
    let ctx = QuotaCloudCodeContext::from_token(token);
    let response = load_code_assist_request(
        client,
        &resolve_cloud_code_base_url(&ctx),
        &token.access_token,
        ctx.preferred_project_id.as_deref(),
        &load_code_assist_user_agent(),
        &load_code_assist_x_goog_api_client(),
    )
    .send()
    .await
    .map_err(|error| error.without_url().to_string())?
    .error_for_status()
    .map_err(|error| error.without_url().to_string())?;
    let data: LoadProjectResponse = response
        .json()
        .await
        .map_err(|error| error.without_url().to_string())?;
    Ok(data.subscription_tier())
}

/// 获取项目 ID、订阅类型和积分信息（优先使用 token 中的 project_id / is_gcp_tos 上下文）
pub async fn fetch_project_id_for_token(
    token: &TokenData,
    email: &str,
) -> (Option<String>, Option<String>, Vec<CreditInfo>) {
    let meta = fetch_project_metadata_for_token(token, email).await;
    (meta.project_id, meta.subscription_tier, meta.credits)
}

/// 获取项目 ID、订阅类型和积分信息，并在配置账号独立代理时通过该代理请求。
pub async fn fetch_project_id_for_token_with_proxy(
    token: &TokenData,
    email: &str,
    egress_proxy_url: Option<&str>,
) -> Result<(Option<String>, Option<String>, Vec<CreditInfo>), String> {
    let client = crate::utils::http::create_platform_client_with_proxy("antigravity", 15, egress_proxy_url)?;
    let ctx = QuotaCloudCodeContext::from_token(token);
    let meta =
        fetch_project_metadata_with_context_and_client(&client, &token.access_token, email, &ctx)
            .await;
    Ok((meta.project_id, meta.subscription_tier, meta.credits))
}

pub async fn fetch_project_metadata_for_token(
    token: &TokenData,
    email: &str,
) -> ProjectMetadataResult {
    let ctx = QuotaCloudCodeContext::from_token(token);
    fetch_project_metadata_with_context(&token.access_token, email, &ctx).await
}

/// Same as [`fetch_project_metadata_for_token`], routed through an account-level client.
pub async fn fetch_project_metadata_for_token_with_client(
    token: &TokenData,
    email: &str,
    client: &reqwest::Client,
) -> ProjectMetadataResult {
    let ctx = QuotaCloudCodeContext::from_token(token);
    fetch_project_metadata_with_context_and_client(client, &token.access_token, email, &ctx).await
}

pub async fn fetch_project_id_with_context(
    access_token: &str,
    email: &str,
    ctx: &QuotaCloudCodeContext,
) -> (Option<String>, Option<String>, Vec<CreditInfo>) {
    let meta = fetch_project_metadata_with_context(access_token, email, ctx).await;
    (meta.project_id, meta.subscription_tier, meta.credits)
}

pub async fn fetch_project_metadata_with_context(
    access_token: &str,
    email: &str,
    ctx: &QuotaCloudCodeContext,
) -> ProjectMetadataResult {
    let client = match crate::utils::http::create_platform_client_with_proxy("antigravity", 15, None) {
        Ok(client) => client,
        Err(error) => {
            crate::modules::logger::log_warn(&format!("Antigravity project lookup could not prepare a client: {error}"));
            return ProjectMetadataResult {
                project_id: None,
                subscription_tier: None,
                credits: Vec::new(),
                is_gcp_tos: None,
            };
        }
    };
    fetch_project_metadata_with_context_and_client(&client, access_token, email, ctx).await
}

async fn fetch_project_metadata_with_context_and_client(
    client: &reqwest::Client,
    access_token: &str,
    email: &str,
    ctx: &QuotaCloudCodeContext,
) -> ProjectMetadataResult {
    let mut subscription_tier: Option<String> = None;
    let mut allowed_tiers: Vec<AllowedTier> = Vec::new();
    let mut last_error: Option<String> = None;
    let mut credits: Vec<CreditInfo> = Vec::new();
    let mut resolved_is_gcp_tos: Option<bool> = None;
    let base_url = resolve_cloud_code_base_url(ctx);
    let ua = load_code_assist_user_agent();
    let x_goog_api_client = load_code_assist_x_goog_api_client();
    let preferred_project_id = ctx
        .preferred_project_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    for attempt in 1..=DEFAULT_ATTEMPTS {
        crate::modules::logger::log_info(&format!(
            "[Quota][loadCodeAssist] account={} attempt={}/{} url={}/{} user-agent=\"{}\" x-goog-api-client=\"{}\"",
            email,
            attempt,
            DEFAULT_ATTEMPTS,
            base_url,
            LOAD_CODE_ASSIST_PATH,
            ua,
            x_goog_api_client
        ));

        let response = load_code_assist_request(
            client, &base_url, access_token, preferred_project_id.as_deref(), &ua, &x_goog_api_client,
        ).send().await;

        match response {
            Ok(res) => {
                let status = res.status();
                let headers = res.headers().clone();
                if status.is_success() {
                    let text_result = res.text().await;
                    match text_result {
                        Ok(text) => {
                            match serde_json::from_str::<LoadProjectResponse>(&text) {
                                Ok(data) => {
                                    let paid_tier_id =
                                        data.paid_tier.as_ref().and_then(Tier::resolved_identifier);
                                    let current_tier_id =
                                        data.current_tier.as_ref().and_then(Tier::resolved_identifier);
                                    subscription_tier =
                                        paid_tier_id.clone().or(current_tier_id.clone());

                                    // The default allowed tier is an onboarding option, not the active tier.
                                    let detected_gcp_tos = data.current_gcp_tos();
                                    if detected_gcp_tos.is_some() {
                                        resolved_is_gcp_tos = detected_gcp_tos;
                                    }

                                    // 提取积分数据
                                    if let Some(ref paid_tier) = data.paid_tier {
                                        credits = extract_credits_from_tier(paid_tier);
                                        if !credits.is_empty() {
                                            crate::modules::logger::log_info(&format!(
                                                "💰 [{}] 积分数据: {} 条 ({})",
                                                email,
                                                credits.len(),
                                                credits
                                                    .iter()
                                                    .map(|c| format!(
                                                        "{}={}",
                                                        c.credit_type,
                                                        c.credit_amount.as_deref().unwrap_or("-")
                                                    ))
                                                    .collect::<Vec<_>>()
                                                    .join(", ")
                                            ));
                                        }
                                    }
                                    if subscription_tier.is_some() {
                                        log_subscription_tier_result(
                                            email,
                                            subscription_tier.as_ref(),
                                            "loadCodeAssist 正常返回",
                                        );
                                    } else {
                                        let allowed_tier_preview = data
                                            .allowed_tiers
                                            .as_ref()
                                            .map(|tiers| {
                                                tiers
                                                    .iter()
                                                    .filter_map(|tier| tier.id.as_deref())
                                                    .collect::<Vec<_>>()
                                                    .join(",")
                                            })
                                            .unwrap_or_else(|| "-".to_string());
                                        let reason = format!(
                                            "loadCodeAssist 成功但无 tier: paidTier={:?}, currentTier={:?}, allowedTiers=[{}], hasProject={}",
                                            paid_tier_id,
                                            current_tier_id,
                                            allowed_tier_preview,
                                            data.project.is_some()
                                        );
                                        log_subscription_tier_result(
                                            email,
                                            subscription_tier.as_ref(),
                                            &reason,
                                        );
                                    }

                                    let response_project_id = data
                                        .project
                                        .as_ref()
                                        .and_then(extract_project_id)
                                        .filter(|id| {
                                            !id.trim().is_empty() && id.trim() != "aicode-consumers"
                                        });
                                    if let Some(project_id) = response_project_id.clone() {
                                        return ProjectMetadataResult {
                                            project_id: Some(project_id),
                                            subscription_tier,
                                            credits,
                                            is_gcp_tos: resolved_is_gcp_tos,
                                        };
                                    }

                                    if let Some(tiers) = data.allowed_tiers {
                                        allowed_tiers = tiers;
                                    }

                                    let onboard_tier = pick_onboard_tier(&allowed_tiers)
                                        .or_else(|| subscription_tier.clone());
                                    if let Some(tier_id) = onboard_tier {
                                        let onboard_project_hint = preferred_project_id
                                            .as_deref()
                                            .or(response_project_id.as_deref());
                                        match try_onboard_user(
                                            &client,
                                            &base_url,
                                            access_token,
                                            &tier_id,
                                            onboard_project_hint,
                                        )
                                        .await
                                        {
                                            Ok(project_id) => {
                                                let clean_project_id = project_id.filter(|id| {
                                                    !id.trim().is_empty()
                                                        && id.trim() != "aicode-consumers"
                                                });
                                                if let Some(project_id) = clean_project_id {
                                                    return ProjectMetadataResult {
                                                        project_id: Some(project_id),
                                                        subscription_tier,
                                                        credits,
                                                        is_gcp_tos: resolved_is_gcp_tos,
                                                    };
                                                }
                                            }
                                            Err(err) => {
                                                crate::modules::logger::log_warn(&format!(
                                                    "⚠️ [{}] onboardUser 失败: {}",
                                                    email, err
                                                ));
                                            }
                                        }
                                    }

                                    return ProjectMetadataResult {
                                        project_id: None,
                                        subscription_tier,
                                        credits,
                                        is_gcp_tos: resolved_is_gcp_tos,
                                    };
                                }
                                Err(err) => {
                                    last_error = Some(format!("loadCodeAssist 解析失败: {}", err));
                                    let header_info = format!(
                                    "status={}, content-type={}, content-encoding={}, content-length={}",
                                    status,
                                    header_value(&headers, reqwest::header::CONTENT_TYPE),
                                    header_value(&headers, reqwest::header::CONTENT_ENCODING),
                                    header_value(&headers, reqwest::header::CONTENT_LENGTH)
                                );
                                    crate::modules::logger::log_error(&format!(
                                        "❌ [{}] loadCodeAssist 解析失败: {}, {}",
                                        email, err, header_info
                                    ));
                                    crate::modules::logger::log_error(&format!(
                                        "❌ [{}] loadCodeAssist 原始响应长度: {}",
                                        email,
                                        text.len()
                                    ));
                                }
                            }
                        }
                        Err(err) => {
                            last_error = Some(format!("loadCodeAssist 读取失败: {}", err));
                            let header_info = format!(
                                "status={}, content-type={}, content-encoding={}, content-length={}",
                                status,
                                header_value(&headers, reqwest::header::CONTENT_TYPE),
                                header_value(&headers, reqwest::header::CONTENT_ENCODING),
                                header_value(&headers, reqwest::header::CONTENT_LENGTH)
                            );
                            crate::modules::logger::log_error(&format!(
                                "❌ [{}] loadCodeAssist 请求失败: {}, {}",
                                email, err, header_info
                            ));
                        }
                    }
                } else if status == reqwest::StatusCode::UNAUTHORIZED {
                    let text = res.text().await.unwrap_or_default();
                    let reason = format!(
                        "loadCodeAssist 返回 401 Unauthorized, base={}, attempt={}/{}, body_len={}",
                        base_url,
                        attempt,
                        DEFAULT_ATTEMPTS,
                        text.len()
                    );
                    log_subscription_tier_result(email, subscription_tier.as_ref(), &reason);
                    return ProjectMetadataResult {
                        project_id: None,
                        subscription_tier,
                        credits,
                        is_gcp_tos: resolved_is_gcp_tos,
                    };
                } else if status == reqwest::StatusCode::FORBIDDEN {
                    let text = res.text().await.unwrap_or_default();
                    let reason = format!(
                        "loadCodeAssist 返回 403 Forbidden, base={}, attempt={}/{}, body_len={}",
                        base_url,
                        attempt,
                        DEFAULT_ATTEMPTS,
                        text.len()
                    );
                    log_subscription_tier_result(email, subscription_tier.as_ref(), &reason);
                    return ProjectMetadataResult {
                        project_id: None,
                        subscription_tier,
                        credits,
                        is_gcp_tos: resolved_is_gcp_tos,
                    };
                } else {
                    let text = res.text().await.unwrap_or_default();
                    let retryable =
                        status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.as_u16() >= 500;
                    last_error = Some(format!(
                        "loadCodeAssist 失败: status={}, base={}, attempt={}/{}, body_len={}",
                        status,
                        base_url,
                        attempt,
                        DEFAULT_ATTEMPTS,
                        text.len()
                    ));
                    if retryable && attempt < DEFAULT_ATTEMPTS {
                        let delay = get_backoff_delay_ms(attempt + 1);
                        if delay > 0 {
                            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                        }
                        continue;
                    }
                }
            }
            Err(e) => {
                last_error = Some(format!(
                    "loadCodeAssist 网络错误: base={}, attempt={}/{}, error={}",
                    base_url, attempt, DEFAULT_ATTEMPTS, e
                ));
                if attempt < DEFAULT_ATTEMPTS {
                    let delay = get_backoff_delay_ms(attempt + 1);
                    if delay > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                    }
                    continue;
                }
            }
        }
    }

    if let Some(err) = last_error {
        crate::modules::logger::log_error(&format!("❌ [{}] loadCodeAssist 失败: {}", email, err));
        log_subscription_tier_result(email, subscription_tier.as_ref(), &err);
    } else {
        log_subscription_tier_result(email, subscription_tier.as_ref(), "未知错误");
    }

    ProjectMetadataResult {
        project_id: None,
        subscription_tier,
        credits,
        is_gcp_tos: resolved_is_gcp_tos,
    }
}

fn build_quota_data_from_response(
    quota_response: QuotaResponse,
    subscription_tier: Option<String>,
    credits: Vec<CreditInfo>,
    quota_summary: Option<serde_json::Value>,
    is_gcp_tos: Option<bool>,
    project_id: Option<String>,
) -> QuotaData {
    let mut quota_data = QuotaData::new();
    quota_data.quota_summary_groups = quota_summary
        .as_ref()
        .and_then(crate::models::quota::QuotaSummaryGroup::parse);
    quota_data.quota_summary_stale = quota_data.quota_summary_groups.is_none();
    if !quota_data.quota_summary_stale {
        quota_data.quota_summary_updated_at = Some(quota_data.last_updated);
    }

    for (name, info) in quota_response.models {
        let display_name = info
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if let Some(quota_info) = info.quota_info {
            let percentage = quota_info
                .remaining_fraction
                .map(|f| (f * 100.0) as i32)
                .unwrap_or(0);
            let reset_time = quota_info.reset_time.unwrap_or_default();
            if name.contains("gemini") || name.contains("claude") {
                quota_data.add_model(name, display_name, percentage, reset_time);
            }
        }
    }

    if let Some(summary) = quota_summary {
        if let Some(groups) = summary.get("groups").and_then(|v| v.as_array()) {
            for group in groups {
                if let Some(buckets) = group.get("buckets").and_then(|v| v.as_array()) {
                    for bucket in buckets {
                        let bucket_id = bucket
                            .get("bucketId")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let display_name = bucket
                            .get("displayName")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        let remaining_fraction =
                            bucket.get("remainingFraction").and_then(|v| v.as_f64());
                        let reset_time = bucket
                            .get("resetTime")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());

                        if let (Some(id), Some(fraction)) = (bucket_id, remaining_fraction) {
                            quota_data.models.push(crate::models::quota::ModelQuota {
                                name: id,
                                display_name,
                                percentage: (fraction * 100.0) as i32,
                                reset_time: reset_time.unwrap_or_default(),
                                summary_exhausted: Some(fraction == 0.0),
                            });
                        }
                    }
                }
            }
        }
    }

    quota_data.subscription_tier = subscription_tier;
    quota_data.credits = credits;
    quota_data.is_gcp_tos = is_gcp_tos;
    quota_data.project_id = project_id;
    quota_data
}

pub(crate) struct ComposerQuotaSnapshot {
    pub complete: bool,
    pub email: Option<String>,
    pub quota: QuotaData,
}

pub(crate) fn quota_data_from_composer_snapshot(
    summary: Option<&serde_json::Value>,
    status: Option<&serde_json::Value>,
) -> Option<ComposerQuotaSnapshot> {
    let summary_body = summary
        .and_then(|value| value.get("response").or(Some(value)))
        .filter(|value| !value.is_null())
        .cloned();
    let status_root = status
        .and_then(|value| value.get("userStatus").or(Some(value)))
        .filter(|value| !value.is_null());

    let email = status_root
        .and_then(|root| {
            root.get("email").and_then(Value::as_str).or_else(|| {
                root.get("userInfo")
                    .and_then(|info| info.get("email"))
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let subscription_tier = status_root
        .and_then(|root| {
            root.get("userTier")
                .and_then(|tier| tier.get("id").or_else(|| tier.get("name")))
                .or_else(|| {
                    root.get("planStatus")
                        .and_then(|plan| plan.get("planInfo"))
                        .and_then(|info| info.get("planName"))
                })
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("unknown"))
        .map(str::to_string);

    let mut models = std::collections::HashMap::new();
    let mut model_quotas_valid = true;
    if let Some(configs) = status_root
        .and_then(|root| root.get("cascadeModelConfigData"))
        .and_then(|data| data.get("clientModelConfigs"))
        .and_then(Value::as_array)
    {
        for config in configs {
            let Some(quota_info) = config.get("quotaInfo") else {
                continue;
            };
            let reset_time = quota_info
                .get("resetTime")
                .and_then(Value::as_str)
                .map(str::to_string);
            let display_name = config
                .get("label")
                .or_else(|| config.get("modelDisplayName"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            let Some(raw_id) = config
                .get("modelOrAlias")
                .and_then(|model| model.get("model").or_else(|| model.get("alias")))
                .or_else(|| config.get("modelId"))
                .or_else(|| config.get("model"))
                .or_else(|| config.get("label"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let lower_id = raw_id.to_ascii_lowercase();
            let lower_label = display_name.as_deref().unwrap_or("").to_ascii_lowercase();
            let is_relevant = lower_id.contains("gemini")
                || lower_id.contains("claude")
                || lower_label.contains("gemini")
                || lower_label.contains("claude")
                || lower_label.contains("gpt");
            if !is_relevant {
                continue;
            }
            let Some(remaining_fraction) =
                quota_info.get("remainingFraction").and_then(Value::as_f64)
            else {
                model_quotas_valid = false;
                continue;
            };
            model_quotas_valid &= (0.0..=1.0).contains(&remaining_fraction);
            let key = if lower_id.contains("gemini") || lower_id.contains("claude") {
                lower_id
            } else if let Some(label) = display_name.as_deref() {
                label.to_ascii_lowercase().replace(' ', "-")
            } else {
                lower_id
            };
            models.insert(
                key,
                ModelInfo {
                    display_name,
                    quota_info: Some(QuotaInfo {
                        remaining_fraction: Some(remaining_fraction),
                        reset_time,
                    }),
                },
            );
        }
    }

    let model_quotas_complete = model_quotas_valid && !models.is_empty();
    let summary_buckets_valid = summary_body
        .as_ref()
        .and_then(|summary| summary.get("groups"))
        .and_then(Value::as_array)
        .is_some_and(|groups| {
            groups.iter().all(|group| {
                group
                    .get("buckets")
                    .and_then(Value::as_array)
                    .is_some_and(|buckets| {
                        !buckets.is_empty()
                            && buckets.iter().all(|bucket| {
                                bucket
                                    .get("remainingFraction")
                                    .and_then(Value::as_f64)
                                    .is_some_and(|fraction| (0.0..=1.0).contains(&fraction))
                            })
                    })
            })
        });
    let quota = build_quota_data_from_response(
        QuotaResponse { models },
        subscription_tier,
        Vec::new(),
        summary_body,
        None,
        None,
    );
    if quota.models.is_empty() && quota.quota_summary_groups.is_none() {
        return None;
    }
    let complete = model_quotas_complete
        && summary_buckets_valid
        && quota
            .quota_summary_groups
            .as_ref()
            .is_some_and(|groups| !groups.is_empty());
    Some(ComposerQuotaSnapshot {
        complete,
        email,
        quota,
    })
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct AntigravityQuotaWindowSpec {
    pub id: String,
    pub model: String,
    pub weekly: bool,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedAntigravityWindow {
    pub canonical_id: String,
    pub raw_id: String,
    pub label: String,
    pub percentage: i32,
    pub reset_time: String,
    pub sort_rank: usize,
    pub aliases: Vec<String>,
}

pub(crate) fn antigravity_quota_windows() -> &'static [AntigravityQuotaWindowSpec] {
    static WINDOWS: std::sync::OnceLock<Vec<AntigravityQuotaWindowSpec>> =
        std::sync::OnceLock::new();
    WINDOWS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../src/utils/antigravityQuotaWindows.json"))
            .expect("valid Antigravity quota windows")
    })
}

pub(crate) fn translate_quota_label_or(lang: &str, key: &str, fallback: &str) -> String {
    let translated = crate::modules::i18n::translate(lang, key, &[]);
    if translated != key {
        translated
    } else {
        fallback.to_string()
    }
}

pub(crate) fn format_antigravity_window_label(lang: &str, title: &str, period: &str) -> String {
    let period = period.trim();
    if period.is_empty() {
        return title.to_string();
    }
    let localized = if period.eq_ignore_ascii_case("weekly") {
        translate_quota_label_or(lang, "common.quota.weeklyWindow", "Weekly")
    } else {
        period.to_string()
    };
    format!("{title} ({localized})")
}

impl AntigravityQuotaWindowSpec {
    pub(crate) fn find<'a>(&self, quota: &'a QuotaData) -> Option<&'a crate::models::quota::ModelQuota> {
        self.aliases.iter().find_map(|alias| {
            quota
                .models
                .iter()
                .find(|model| model.name.eq_ignore_ascii_case(alias))
        })
    }

    pub(crate) fn matches_metric(&self, metric: &str) -> bool {
        self.id.eq_ignore_ascii_case(metric)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(metric))
    }

    pub(crate) fn label(&self, lang: &str) -> String {
        format_antigravity_window_label(lang, &self.model, if self.weekly { "weekly" } else { "5h" })
    }
}

fn find_known_antigravity_window(
    canonical_id: &str,
    raw_id: &str,
) -> Option<(usize, &'static AntigravityQuotaWindowSpec)> {
    antigravity_quota_windows()
        .iter()
        .enumerate()
        .find(|(_, window)| {
            window.id.eq_ignore_ascii_case(canonical_id)
                || window
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(raw_id))
        })
}

pub(crate) fn resolve_antigravity_summary_windows(
    lang: &str,
    quota: &QuotaData,
) -> Vec<ResolvedAntigravityWindow> {
    let effective = quota.effective_now();
    let windows = antigravity_quota_windows();
    if let Some(groups) = effective.quota_summary_groups.as_ref() {
        let mut resolved = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        for group in crate::models::quota::QuotaSummaryGroup::without_retired_argon(groups.clone())
        {
            for window in group.windows {
                let canonical = window.canonical_id();
                let known = find_known_antigravity_window(&canonical, &window.id);
                let dedup_id = known
                    .map(|(_, entry)| entry.id.clone())
                    .unwrap_or_else(|| canonical.clone());
                if !seen_ids.insert(dedup_id.to_ascii_lowercase()) {
                    continue;
                }
                let (label, sort_rank, aliases) = if let Some((rank, entry)) = known {
                    (entry.label(lang), rank, entry.aliases.clone())
                } else {
                    (
                        format_antigravity_window_label(lang, &group.name, &window.period),
                        usize::MAX,
                        vec![window.id.clone()],
                    )
                };
                let reset_time = if !window.reset_time.is_empty() {
                    window.reset_time
                } else {
                    effective
                        .models
                        .iter()
                        .find(|model| model.name.eq_ignore_ascii_case(&window.id))
                        .map(|model| model.reset_time.clone())
                        .unwrap_or_default()
                };
                resolved.push(ResolvedAntigravityWindow {
                    canonical_id: dedup_id,
                    raw_id: window.id,
                    label,
                    percentage: window.percentage.clamp(0, 100),
                    reset_time,
                    sort_rank,
                    aliases,
                });
            }
        }
        resolved.sort_by_key(|item| item.sort_rank);
        return resolved;
    }

    windows
        .iter()
        .enumerate()
        .filter_map(|(rank, window)| {
            let model = window.find(&effective)?;
            Some(ResolvedAntigravityWindow {
                canonical_id: window.id.clone(),
                raw_id: model.name.clone(),
                label: window.label(lang),
                percentage: model.percentage.clamp(0, 100),
                reset_time: model.reset_time.clone(),
                sort_rank: rank,
                aliases: window.aliases.clone(),
            })
        })
        .collect()
}

impl ResolvedAntigravityWindow {
    pub(crate) fn matches_metric(&self, metric: &str) -> bool {
        self.canonical_id.eq_ignore_ascii_case(metric)
            || self.raw_id.eq_ignore_ascii_case(metric)
            || self
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(metric))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SummaryBucketFamily {
    Claude,
    Gemini,
    Carbon,
}

pub(super) fn summary_bucket_family(name: &str) -> Option<SummaryBucketFamily> {
    use SummaryBucketFamily::*;
    match name {
        "3p-5h" | "claude:5h" | "3p-weekly" | "claude:weekly" => Some(Claude),
        "gemini-5h" | "gemini:5h" | "gemini-weekly" | "gemini:weekly" => Some(Gemini),
        "carbon:weekly" | "gemini-carbon-wtu-weekly" => Some(Carbon),
        _ => None,
    }
}

/// Retain unconfirmed metadata and stale summary windows from the last compatible quota.
/// Fresh model-level data remains fresh.
pub(crate) fn preserve_failed_quota_summary(quota: &mut QuotaData, previous: Option<&QuotaData>) {
    if quota.is_forbidden {
        return;
    }
    let Some(previous) = previous else {
        return;
    };
    if previous.is_forbidden
        || (quota.project_id.is_some() && previous.project_id != quota.project_id)
        || (quota.subscription_tier.is_some()
            && previous.subscription_tier != quota.subscription_tier)
        || (quota.is_gcp_tos.is_some()
            && previous.is_gcp_tos.is_some()
            && previous.is_gcp_tos != quota.is_gcp_tos)
    {
        return;
    }
    if quota.project_id.is_none() {
        quota.project_id.clone_from(&previous.project_id);
    }
    if quota.subscription_tier.is_none() {
        quota
            .subscription_tier
            .clone_from(&previous.subscription_tier);
    }
    if quota.is_gcp_tos.is_none() {
        quota.is_gcp_tos = previous.is_gcp_tos;
    }
    if !quota.quota_summary_stale {
        return;
    }
    let previous_groups = previous
        .quota_summary_groups
        .clone()
        .map(crate::models::quota::QuotaSummaryGroup::without_retired_argon)
        .filter(|groups| !groups.is_empty());
    let summary_window_ids: std::collections::HashSet<String> = previous_groups
        .iter()
        .flatten()
        .flat_map(|group| group.windows.iter().map(|window| window.id.clone()))
        .collect();
    let is_summary_window = |name: &str| {
        !crate::models::quota::QuotaSummaryWindow::is_retired_argon(name)
            && (summary_bucket_family(name).is_some() || summary_window_ids.contains(name))
    };

    for model in previous
        .models
        .iter()
        .filter(|model| is_summary_window(&model.name))
    {
        if !quota
            .models
            .iter()
            .any(|current| current.name == model.name)
        {
            quota.models.push(model.clone());
        }
    }
    if quota.quota_summary_groups.is_none() {
        quota.quota_summary_groups = previous_groups;
    }
    if quota
        .quota_summary_groups
        .as_ref()
        .is_some_and(|groups| !groups.is_empty())
        || quota
            .models
            .iter()
            .any(|model| is_summary_window(&model.name))
    {
        quota.quota_summary_updated_at = previous
            .quota_summary_updated_at
            .or_else(|| (!previous.quota_summary_stale).then_some(previous.last_updated));
    }
}
