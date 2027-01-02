// Codex 账号模块：Token refresh classification, runtime freshness and account identity extraction。
// 通过 include! 保持原 modules::codex_account 作用域，完整保留私有调用关系。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodexRefreshErrorKind {
    RefreshTokenReused,
    RefreshTokenExpired,
    RefreshTokenInvalidated,
    InvalidGrant,
    UnsupportedCountryRegion,
    Other,
}

fn classify_refresh_error(message: &str) -> CodexRefreshErrorKind {
    let code = message
        .split_once("error_code=")
        .map(|(_, code)| code.split([',', ' ']).next().unwrap_or_default())
        .unwrap_or(message.trim());
    match code {
        "unsupported_country_region_territory" => CodexRefreshErrorKind::UnsupportedCountryRegion,
        "refresh_token_reused" => CodexRefreshErrorKind::RefreshTokenReused,
        "refresh_token_expired" => CodexRefreshErrorKind::RefreshTokenExpired,
        "refresh_token_invalidated"
        | "token_invalidated"
        | "token_revoked"
        | "account_deactivated"
        | "deactivated_workspace" => {
            CodexRefreshErrorKind::RefreshTokenInvalidated
        }
        "invalid_grant" | "invalid_refresh_token" | "invalid_client" => {
            CodexRefreshErrorKind::InvalidGrant
        }
        _ => CodexRefreshErrorKind::Other,
    }
}

fn is_reauth_required_refresh_error(message: &str) -> bool {
    matches!(
        classify_refresh_error(message),
        CodexRefreshErrorKind::RefreshTokenExpired
            | CodexRefreshErrorKind::RefreshTokenInvalidated
            | CodexRefreshErrorKind::InvalidGrant
    )
}

pub(crate) fn is_refresh_token_reused_error(message: &str) -> bool {
    matches!(
        classify_refresh_error(message),
        CodexRefreshErrorKind::RefreshTokenReused
    ) || message.contains("refresh_token 已被其它客户端或实例使用过")
}

fn can_reuse_codex_access_token(access_token: &str, error: &str, now: i64) -> bool {
    classify_refresh_error(error) == CodexRefreshErrorKind::Other
        && (super::oauth::is_transient_refresh_transport_error(error)
            || super::oauth::is_transient_http_error(error))
        && codex_oauth::has_access_token_validity_margin(access_token, now)
}

/// 清理旧版本留下的 refresh_token_reused 状态。
///
/// 该错误不再作为账号健康状态或切号条件；仅保留手动强制刷新时的即时错误结果。
fn clear_refresh_token_reused_state(account: &mut CodexAccount) -> Result<(), String> {
    let reauth_reused = account
        .reauth_reason
        .as_deref()
        .is_some_and(is_refresh_token_reused_error);
    let quota_reused = account.quota_error.as_ref().is_some_and(|error| {
        error
            .code
            .as_deref()
            .is_some_and(is_refresh_token_reused_error)
            || is_refresh_token_reused_error(&error.message)
    });
    if !reauth_reused && !quota_reused {
        return Ok(());
    }
    if reauth_reused {
        account.requires_reauth = false;
        account.reauth_reason = None;
    }
    if quota_reused {
        account.quota_error = None;
    }
    *account = save_account_preserving_egress_proxy(account)?;
    Ok(())
}

/// 服务端明确撤销授权是账号级终止状态，不能再降级为 API 暂时可用。
fn is_server_revoked_refresh_error(message: &str) -> bool {
    matches!(
        classify_refresh_error(message),
        CodexRefreshErrorKind::RefreshTokenInvalidated
    ) || message.contains("服务端撤销")
        || extract_terminal_auth_error_code(message).is_some()
}

fn is_refresh_grant_only_failure(reason: &str) -> bool {
    let reason = reason.to_ascii_lowercase();
    !is_server_revoked_refresh_error(&reason)
        && [
            "invalid_grant",
            "invalid_refresh_token",
            "invalid refresh token",
            "refresh_token is invalid",
            "refresh_token_expired",
        ]
        .iter()
        .any(|code| reason.contains(code))
}

/// Refresh transport and local storage errors do not prove a lost authorization.
pub(crate) fn api_refresh_requires_reauth(error: &str) -> bool {
    is_reauth_required_refresh_error(error)
        || is_server_revoked_refresh_error(error)
        || error == CODEX_MISSING_REFRESH_TOKEN_REAUTH_REASON
}

/// Keep the refresh failure recorded. Only the current access token can still
/// serve requests, and only until it expires or the API rejects it.
pub(crate) fn api_account_auth_allows_routing(account: &CodexAccount) -> bool {
    if account_has_remote_api_auth_rejection(account) {
        return false;
    }
    if !account.requires_reauth {
        return true;
    }
    let reason = account.reauth_reason.as_deref().unwrap_or_default();
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
        || is_pending_oauth_account(account)
        || !is_refresh_grant_only_failure(reason)
        || codex_oauth::is_token_expired(&account.tokens.access_token)
    {
        return false;
    }
    // A refresh error may also contain a recorded API denial. Match the
    // account UI's explicit API statuses, never a 401 from the refresh itself.
    static REJECTION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)api 返回错误\s+(?:401|403)\b|",
            r"(?:api|quota|usage)[^\n]{0,80}\b(?:401|403)\s+(?:unauthorized|forbidden)\b|",
            r"\b(?:refresh_token_invalidated|token_invalidated|token_revoked|invalid_token|account_deactivated|deactivated_workspace)\b"
        ))
        .expect("valid API rejection pattern")
    });
    !REJECTION.is_match(reason)
        && !account.quota_error.as_ref().is_some_and(|error| {
            !is_non_auth_http_error_message(&error.message.to_ascii_lowercase())
                && (REJECTION.is_match(&error.message)
                    || error
                        .code
                        .as_deref()
                        .is_some_and(|code| REJECTION.is_match(code)))
        })
}

/// 后台定时任务统一阻断判定：仅阻断已确认需要重新授权或明确终态撤销/封禁的账号，
/// 不将可重试的普通 401/403 或 API Key 账号永久踢出后台保活与定时任务。
pub(crate) fn is_account_background_auth_blocked(account: &CodexAccount) -> bool {
    !account.is_api_key_auth()
        && (account.requires_reauth || account_has_known_access_token_revocation(account))
}

fn format_refresh_error_for_user(raw: &str) -> String {
    match classify_refresh_error(raw) {
        CodexRefreshErrorKind::RefreshTokenReused => format!(
            "Codex 授权已失效：refresh_token 已被其它客户端或实例使用过。Codex 的 refresh_token 是轮换凭据，旧凭据再次刷新会被服务端拒绝。请重新登录，并避免官方 Codex、其它实例或外部工具同时刷新同一账号。原始错误: {}",
            raw
        ),
        CodexRefreshErrorKind::RefreshTokenExpired => format!(
            "Codex 登录授权已过期，无法自动刷新。请重新登录 Codex 账号。原始错误: {}",
            raw
        ),
        CodexRefreshErrorKind::RefreshTokenInvalidated => format!(
            "Codex 登录授权已被服务端撤销，无法自动刷新。请重新登录 Codex 账号。原始错误: {}",
            raw
        ),
        CodexRefreshErrorKind::InvalidGrant => format!(
            "Codex 登录授权无效，无法自动刷新。请重新登录 Codex 账号。原始错误: {}",
            raw
        ),
        CodexRefreshErrorKind::UnsupportedCountryRegion => format!(
            "当前网络地区不支持刷新 Codex 授权。OpenAI 授权服务拒绝了当前网络出口的刷新请求，请切换到支持的网络地区后重试。原始错误: {}",
            raw
        ),
        CodexRefreshErrorKind::Other => {
            // Force refresh is also allowed while the current access token is
            // valid. Transport/storage/proxy failures do not prove expiration.
            // Preserve local proxy codes for their existing UI classification.
            if crate::modules::codex_quota::is_local_proxy_error(raw) {
                return raw.to_string();
            }
            crate::modules::i18n::translate(
                &crate::modules::config::get_user_config().language,
                "codex.authError.refreshFailed",
                &[("error", raw)],
            )
        }
    }
}

const CODEX_SWITCH_AUTH_REQUIRED_PREFIX: &str = "CODEX_SWITCH_AUTH_REQUIRED:";

fn switch_auth_reason_code(reason: &str) -> &'static str {
    match classify_refresh_error(reason) {
        CodexRefreshErrorKind::RefreshTokenReused => "refresh_token_reused",
        CodexRefreshErrorKind::RefreshTokenExpired => "refresh_token_expired",
        CodexRefreshErrorKind::RefreshTokenInvalidated => "refresh_token_invalidated",
        CodexRefreshErrorKind::InvalidGrant => "invalid_grant",
        CodexRefreshErrorKind::UnsupportedCountryRegion => "unsupported_country_region",
        CodexRefreshErrorKind::Other if is_server_revoked_refresh_error(reason) => {
            "refresh_token_invalidated"
        }
        CodexRefreshErrorKind::Other if reason.contains("id_token") => "id_token_unavailable",
        CodexRefreshErrorKind::Other if is_missing_refresh_token_reason(reason) => {
            "missing_refresh_token"
        }
        CodexRefreshErrorKind::Other => "authorization_required",
    }
}

/// 为前端切号弹框补充可机器识别的授权状态。
///
/// 只有账号已经被 Token Authority 明确标记为需要重新授权时才包装错误；
/// 其它启动、落盘或网络地区错误仍保持原错误，避免误导用户重新登录。
pub(crate) fn format_account_switch_error(account_id: &str, error: String) -> String {
    // An engine prerequisite is independent of a previously recorded reauth state.
    if super::codex_proxy_engine_preflight::is_prerequisite_error(&error)
        || error.starts_with("PROXY_COUNTRY_")
        || error.starts_with("PROXY_ENV_")
        || error.starts_with("CLIENT_PROXY_")
        || error == "APP_PATH_NOT_FOUND:codex"
        || error.starts_with("CODEX_START_CONFIRMATION_UNCERTAIN:")
        || matches!(error.as_str(), "CODEX_SWITCH_BINDING_FAILED" | "CODEX_PROCESS_SCAN_FAILED"
            | "PROXY_ENTRY_PORT_UNAVAILABLE" | "PROXY_RUNTIME_NOT_READY" | "PROXY_LAUNCH_STOP_FAILED"
            | "PROXY_RESOURCE_INVALID" | "PROXY_RESOURCE_SELECTION_REQUIRED" | "PROXY_INVALID_URL")
    {
        return error;
    }
    // 统一错误可能经过账号切换、默认实例和 API 服务多层转发；已经带有结构化
    // 授权标记时直接透传，避免重复嵌套并破坏前端解析。
    if error
        .trim_start()
        .starts_with(CODEX_SWITCH_AUTH_REQUIRED_PREFIX)
    {
        return error;
    }
    let Some(account) = load_account(account_id) else {
        return error;
    };
    if account
        .reauth_reason
        .as_deref()
        .is_some_and(is_refresh_token_reused_error)
    {
        return error;
    }
    // CDP 客户端登录页观测只用于账号卡片展示，不把任何普通切号/启动错误包装成
    // 授权失败弹框。只有 Token Authority 明确写入 requires_reauth 时才进入此状态。
    if !account.requires_reauth {
        return error;
    }

    let reason = account
        .reauth_reason
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(error);
    let payload = serde_json::json!({
        "accountId": account.id,
        "reasonCode": switch_auth_reason_code(&reason),
        // 本地 JWT 尚未到 exp 不能覆盖已确认的远端 API 401/403；否则切号弹框
        // 会把实际不可用的账号误报成“API 服务可用”。
        "apiOnlyAvailable": !is_server_revoked_refresh_error(&reason)
            && !codex_oauth::is_token_expired(&account.tokens.access_token)
            && !account_has_remote_api_auth_rejection(&account),
        "accessTokenExpiresAt": codex_oauth::jwt_token_expiration_timestamp(
            &account.tokens.access_token,
        ),
        "message": reason,
    });
    format!("{}{}", CODEX_SWITCH_AUTH_REQUIRED_PREFIX, payload)
}

fn mark_account_requires_reauth(account: &mut CodexAccount, reason: &str) -> Result<(), String> {
    account.requires_reauth = true;
    account.reauth_reason = Some(reason.to_string());
    *account = save_account_preserving_egress_proxy(account)?;
    crate::modules::codex_local_access::schedule_auto_remove_reauth_account_if_needed(
        account,
        "reauth_marked",
    );
    Ok(())
}

fn is_missing_refresh_token_reason(reason: &str) -> bool {
    reason.contains("缺少 refresh_token")
}

pub(crate) fn account_has_refresh_token(account: &CodexAccount) -> bool {
    account
        .tokens
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .is_some()
}

pub(crate) fn managed_account_tokens_need_refresh(account: &CodexAccount) -> bool {
    // Codex app-server authenticates requests with access_token. An OAuth
    // refresh response may omit id_token, so treating an expired id_token as
    // a mandatory refresh condition would repeatedly rotate refresh_token and
    // eventually invalidate the account even while access_token is healthy.
    codex_oauth::is_token_expired(&account.tokens.access_token)
}

/// 判断额度/API 请求是否已经得到远端鉴权拒绝。
///
/// refresh_token 自身失效并不代表尚未过期的 access_token 立即失效；这里只匹配
/// 已明确标记为 API 请求 401/403 或 access-token 被撤销的错误，供 API 服务路由
/// 清理缓存并跳过该账号。
pub(crate) fn account_has_remote_api_auth_rejection(account: &CodexAccount) -> bool {
    let Some(error) = account.quota_error.as_ref() else {
        return false;
    };
    let message = error.message.trim();
    let lower = message.to_ascii_lowercase();
    let code = error
        .code
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let refresh_failure = is_refresh_failure_message(&lower);
    let non_auth_http = is_non_auth_http_error_message(&lower);
    if lower.contains("api 返回错误 401")
        || lower.contains("api 返回错误 403")
        || lower.contains("your authentication token has been invalidated")
        || (!non_auth_http
            && (lower.contains("token_invalidated")
                || lower.contains("token_revoked")
                || lower.contains("invalid_token")
                || extract_terminal_auth_error_code(&lower).is_some()))
    {
        return !refresh_failure
            && !matches!(
                code.as_str(),
                "refresh_token_reused" | "refresh_token_expired"
            );
    }
    !refresh_failure
        && !non_auth_http
        && (code == "invalid_token" || is_terminal_auth_error_code(&code))
}

/// 额度查询只依赖 access_token。官方客户端占用 refresh_token 时，属于内部协调状态，
/// 不应被持久化为配额错误或覆盖已有额度。
pub(crate) fn is_refresh_ownership_deferred_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("官方 chatgpt/codex 客户端正在使用此账号")
        || lower.contains("无法确认官方 chatgpt/codex 客户端是否正在使用此账号")
        || lower.contains("实例启动或受控转移")
        || lower.contains("为避免重复轮换 refresh_token")
}

/// 一轮额度刷新共享的 Codex 运行态快照。
///
/// 系统进程探测在 Windows 上会启动 PowerShell，因此批量刷新必须先采集一次，
/// 再由所有账号复用。只有真正进入 refresh_token 临界区时才重新采集。
#[derive(Clone)]
pub(crate) struct CodexQuotaRuntimeSnapshot {
    process_entries: Arc<Vec<(u32, Option<String>)>>,
    running_oauth_account_ids: Result<Arc<HashSet<String>>, Arc<String>>,
}

impl CodexQuotaRuntimeSnapshot {
    pub(crate) fn empty() -> Self {
        Self {
            process_entries: Arc::new(Vec::new()),
            running_oauth_account_ids: Ok(Arc::new(HashSet::new())),
        }
    }

    pub(crate) async fn capture() -> Result<Self, String> {
        tokio::task::spawn_blocking(Self::capture_blocking)
            .await
            .map_err(|error| format!("采集 Codex 额度运行态失败: {}", error))
    }

    pub(crate) fn capture_blocking() -> Self {
        let process_entries = crate::modules::process::collect_codex_process_entries();
        let running_oauth_account_ids =
            running_codex_oauth_account_ids_from_entries(&process_entries)
                .map(Arc::new)
                .map_err(Arc::new);
        Self {
            process_entries: Arc::new(process_entries),
            running_oauth_account_ids,
        }
    }

    pub(crate) fn process_entries(&self) -> &[(u32, Option<String>)] {
        self.process_entries.as_slice()
    }

    fn has_running_oauth_account(&self, account_id: &str) -> bool {
        self.running_oauth_account_ids
            .as_ref()
            .map(|account_ids| account_ids.contains(account_id))
            .unwrap_or(false)
    }

    pub(crate) fn running_oauth_account_ids(&self) -> Result<&HashSet<String>, &str> {
        self.running_oauth_account_ids
            .as_ref()
            .map(|account_ids| account_ids.as_ref())
            .map_err(|error| error.as_str())
    }
}

/// 额度查询专用凭据准备：只在 access_token 过期时尝试 Token Authority 刷新。
/// id_token 临期、8 天保活周期和历史 requires_reauth 标记都不应阻断额度请求。
pub async fn prepare_account_for_quota_query(account_id: &str) -> Result<CodexAccount, String> {
    let account = load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return Ok(account);
    }
    let runtime_snapshot = CodexQuotaRuntimeSnapshot::capture().await?;
    prepare_account_for_quota_query_with_runtime_snapshot(account_id, &runtime_snapshot).await
}

pub(crate) const PENDING_OAUTH_QUOTA_ERROR: &str = "CODEX_OAUTH_PENDING";

pub(crate) async fn prepare_account_for_quota_query_with_runtime_snapshot(
    account_id: &str,
    runtime_snapshot: &CodexQuotaRuntimeSnapshot,
) -> Result<CodexAccount, String> {
    let lock = codex_token_lock_for(account_id);
    let _guard = lock.lock().await;
    let mut account =
        load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;

    if is_pending_oauth_account(&account) {
        return Err(PENDING_OAUTH_QUOTA_ERROR.into());
    }
    if account.is_api_key_auth()
        || account.is_agent_identity_auth()
        || account.is_web_session_auth()
    {
        return Ok(account);
    }

    let official_runtime_has_account = runtime_snapshot.has_running_oauth_account(&account.id);
    let sync_result = if official_runtime_has_account {
        sync_account_from_live_authority_sources_with_entries(
            &mut account,
            runtime_snapshot.process_entries(),
        )
    } else {
        sync_account_from_authority_sources_with_entries(
            &mut account,
            runtime_snapshot.process_entries(),
        )
    };
    if let Err(error) = sync_result {
        logger::log_warn(&format!(
            "Codex 额度查询前同步官方凭据失败，继续使用当前 access_token: account_id={}, error={}",
            account.id, error
        ));
    }

    clear_refresh_token_reused_state(&mut account)?;

    reject_known_access_token_revocation(&account)?;
    if account.requires_reauth
        && account
            .reauth_reason
            .as_deref()
            .is_some_and(is_server_revoked_refresh_error)
    {
        return Err(account
            .reauth_reason
            .clone()
            .unwrap_or_else(|| "账号授权已被服务端撤销，请重新授权".to_string()));
    }
    if account
        .quota_error
        .as_ref()
        .is_some_and(|error| is_refresh_ownership_deferred_error(&error.message))
    {
        account.quota_error = None;
        save_account(&account)?;
    }

    let access_token_expired = codex_oauth::is_token_expired(&account.tokens.access_token);
    crate::modules::codex_auth_diagnostic::log_event(
        "quota_prepare_token_decision",
        serde_json::json!({
            "account_id": account.id,
            "token_generation": account.token_generation,
            "access_token_expired": access_token_expired,
            "id_token_expired": codex_oauth::is_id_token_expired(&account.tokens.id_token),
            "requires_reauth": account.requires_reauth,
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&account.tokens),
        }),
    );
    if !access_token_expired {
        return Ok(account);
    }

    // 只有 AT 确认过期后才进入跨进程 RT 临界区。等待期间若其它 Cockpit 或
    // 官方客户端已经写回新 AT，重新加载后直接复用，不再次轮换 RT。
    let _file_guard = acquire_codex_token_refresh_file_lock(account_id, "quota-query").await?;
    account = load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if !codex_oauth::is_token_expired(&account.tokens.access_token) {
        return Ok(account);
    }
    let fresh_runtime_snapshot = CodexQuotaRuntimeSnapshot::capture().await?;
    let official_runtime_has_account =
        fresh_runtime_snapshot.has_running_oauth_account(&account.id);
    let sync_result = if official_runtime_has_account {
        sync_account_from_live_authority_sources_with_entries(
            &mut account,
            fresh_runtime_snapshot.process_entries(),
        )
    } else {
        sync_account_from_authority_sources_with_entries(
            &mut account,
            fresh_runtime_snapshot.process_entries(),
        )
    };
    if let Err(error) = sync_result {
        logger::log_warn(&format!(
            "Codex 额度查询进入 RT 临界区后同步官方凭据失败: account_id={}, error={}",
            account.id, error
        ));
    }
    if !codex_oauth::is_token_expired(&account.tokens.access_token) {
        return Ok(account);
    }

    if account.requires_reauth {
        return Err(account
            .reauth_reason
            .clone()
            .unwrap_or_else(|| "账号需要重新授权".to_string()));
    }

    perform_managed_token_refresh(account, "额度查询前 access_token 已过期", false, false).await
}

/// 客户端和后台请求均以 `access_token` 作为刷新依据；`id_token` 仅作为
/// 身份展示信息保存，不因本地 exp 过期而额外轮换 refresh_token。
pub(crate) fn managed_account_runtime_tokens_need_refresh(account: &CodexAccount) -> bool {
    codex_oauth::is_token_expired(&account.tokens.access_token)
}

fn managed_account_refresh_needed_for_request(
    account: &CodexAccount,
    refresh_id_token_for_client: bool,
    revalidate_known_reauth: bool,
) -> bool {
    let token_refresh_due = if refresh_id_token_for_client {
        managed_account_runtime_tokens_need_refresh(account)
    } else {
        managed_account_tokens_need_refresh(account)
    };
    token_refresh_due && (!account.requires_reauth || revalidate_known_reauth)
}

fn finish_managed_runtime_account_refresh(
    account: CodexAccount,
    validate_for_client: bool,
) -> Result<CodexAccount, String> {
    let _ = validate_for_client;
    Ok(account)
}

pub(crate) fn oauth_account_id_for_runtime_binding(binding_id: Option<&str>) -> Option<String> {
    let binding_id = binding_id
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    if crate::modules::codex_instance::is_api_service_bind_account_id(binding_id) {
        return None;
    }
    if let Some(account_id) =
        crate::modules::codex_instance::parse_provider_gateway_bind_account_id(binding_id)
    {
        let account = load_account(&account_id)?;
        return if account.is_api_key_auth() {
            account.bound_oauth_account_id.clone()
        } else if account.is_agent_identity_auth() || account.is_web_session_auth() {
            None
        } else {
            Some(account.id)
        };
    }

    let account = load_account(binding_id)?;
    if account.is_api_key_auth() {
        return account.bound_oauth_account_id.clone();
    }
    if account.is_agent_identity_auth() || account.is_web_session_auth() {
        return None;
    }
    Some(account.id)
}

fn oauth_account_id_for_runtime_snapshot(
    base_dir: &Path,
    accounts: &[CodexAccount],
) -> Option<String> {
    let snapshot = load_local_oauth_snapshot_from_official_store(base_dir)?;
    accounts
        .iter()
        .find(|account| {
            !account.is_api_key_auth()
                && !account.is_agent_identity_auth()
                && !account.is_web_session_auth()
                && local_oauth_snapshot_matches_account(&snapshot, account)
        })
        .map(|account| account.id.clone())
}

pub(crate) fn oauth_account_id_for_runtime_dir(base_dir: &Path) -> Option<String> {
    oauth_account_id_for_runtime_snapshot(base_dir, &list_accounts())
}

/// 返回当前仍由 Codex 运行态使用的 OAuth 账号。
///
/// 官方 app-server 启动后会把认证信息保存在进程内。后台刷新虽然会更新
/// auth.json/keychain，但不会把新 Token 注入已经运行的官方进程；对这些账号
/// 轮换 refresh_token 会让官方进程稍后在 cloud requirements/config 请求中
/// 收到 Auth/relogin。这里只采用运行 profile 中实际可读的 OAuth 快照，不再按
/// Cockpit 的绑定配置推断占用，避免旧绑定误拦截多开启动或 OAuth 绑定。
fn running_codex_oauth_account_ids_from_entries(
    process_entries: &[(u32, Option<String>)],
) -> Result<HashSet<String>, String> {
    let store = crate::modules::codex_instance::load_instance_store()?;
    let accounts = list_accounts();
    let default_home = get_codex_home();
    Ok(running_codex_oauth_profile_dirs(&store, process_entries, &default_home)
        .iter()
        .filter_map(|dir| oauth_account_id_for_runtime_snapshot(dir, &accounts))
        .collect())
}

fn running_codex_oauth_profile_dirs(
    store: &crate::models::instance::InstanceStore,
    process_entries: &[(u32, Option<String>)],
    default_home: &Path,
) -> HashSet<PathBuf> {
    // 正式版、dev 与其它 Cockpit 数据目录可能维护各自的实例列表，但系统进程
    // 是共享的。直接检查所有可识别 Codex 进程的 CODEX_HOME/auth 快照，避免
    // 另一个安装启动的实例漏出 TokenKeeper 保护范围。
    let mut dirs = process_entries
        .iter()
        .filter_map(|(_, home)| home.as_deref().map(PathBuf::from))
        .collect::<HashSet<_>>();

    if crate::modules::process::resolve_codex_pid_from_entries(
        store.default_settings.last_pid,
        None,
        process_entries,
    )
    .is_some()
    {
        dirs.insert(default_home.to_path_buf());
    }

    for instance in &store.instances {
        let running = crate::modules::process::resolve_codex_pid_from_entries(
            instance.last_pid,
            Some(&instance.user_data_dir),
            process_entries,
        )
        .is_some();
        if !running {
            continue;
        }
        dirs.insert(PathBuf::from(&instance.user_data_dir));
    }

    dirs
}

pub(crate) fn running_codex_oauth_account_ids() -> Result<HashSet<String>, String> {
    let process_entries = crate::modules::process::collect_codex_process_entries();
    running_codex_oauth_account_ids_from_entries(&process_entries)
}

#[cfg(test)]
mod running_oauth_profile_tests {
    use super::*;

    #[test]
    fn codex_oauth_profile_requires_a_matching_default_process() {
        use crate::models::instance::InstanceStore;
        let fixture = tempfile::tempdir().unwrap();
        let default = fixture.path().join("default");
        let managed = fixture.path().join("managed");
        let mut store = InstanceStore::new();
        store.default_settings.last_pid = Some(u32::MAX);
        let managed_entries = [(std::process::id(), Some(managed.to_string_lossy().into_owned()))];
        assert_eq!(
            running_codex_oauth_profile_dirs(&store, &managed_entries, &default),
            HashSet::from([managed]),
        );
        let default_entries = [(std::process::id(), None)];
        assert_eq!(
            running_codex_oauth_profile_dirs(&store, &default_entries, &default),
            HashSet::from([default]),
        );
    }
}

pub fn is_pending_oauth_account(account: &CodexAccount) -> bool {
    !account.is_api_key_auth()
        && account
            .authorization_status
            .as_deref()
            .map(str::trim)
            .map(|value| value.eq_ignore_ascii_case(CODEX_AUTHORIZATION_STATUS_PENDING))
            .unwrap_or(false)
}

fn is_standard_oauth_account(account: &CodexAccount) -> bool {
    !account.is_api_key_auth()
        && account.agent_identity.is_none()
        && !is_pending_oauth_account(account)
        && account.token_source_mode.trim() != CODEX_TOKEN_SOURCE_WEB_SESSION
        && !account.tokens.access_token.trim().is_empty()
        && !account.tokens.access_token.trim().starts_with("at-")
        && (!account.tokens.id_token.trim().is_empty() || account_has_refresh_token(account))
}

fn clear_stale_missing_refresh_token_reauth(account: &mut CodexAccount) -> Result<(), String> {
    let is_missing_refresh_token_reauth = account
        .reauth_reason
        .as_deref()
        .map(is_missing_refresh_token_reason)
        .unwrap_or(false);

    if !account.requires_reauth || !is_missing_refresh_token_reauth {
        return Ok(());
    }
    if codex_oauth::is_token_expired(&account.tokens.access_token) {
        return Ok(());
    }

    account.requires_reauth = false;
    account.reauth_reason = None;
    *account = save_account_preserving_egress_proxy(account)?;
    Ok(())
}

fn clear_stale_id_token_reauth(account: &mut CodexAccount) -> Result<(), String> {
    let is_legacy_id_token_reauth = account
        .reauth_reason
        .as_deref()
        .map(|reason| reason.contains("id_token"))
        .unwrap_or(false);
    if !account.requires_reauth
        || !is_legacy_id_token_reauth
        || codex_oauth::is_token_expired(&account.tokens.access_token)
    {
        return Ok(());
    }

    account.requires_reauth = false;
    account.reauth_reason = None;
    *account = save_account_preserving_egress_proxy(account)?;
    Ok(())
}

/// 清理已撤回的 app-server 主动预检写入的误判状态。
///
/// 这里只匹配该版本写入的固定原因，不清理真实刷新链路产生的重新授权状态。
fn clear_retired_app_server_preflight_reauth(account: &mut CodexAccount) -> bool {
    if !account.requires_reauth
        || !account.reauth_reason.as_deref().is_some_and(|reason| {
            reason
                .trim()
                .starts_with(CODEX_RETIRED_APP_SERVER_PREFLIGHT_REAUTH_REASON)
        })
    {
        return false;
    }

    account.requires_reauth = false;
    account.reauth_reason = None;
    true
}

pub fn mark_access_token_only_account_requires_reauth(account_id: &str) -> Result<(), String> {
    let mut account =
        load_account(account_id).ok_or_else(|| format!("账号不存在: {}", account_id))?;
    if account.is_api_key_auth() || account_has_refresh_token(&account) {
        return Ok(());
    }
    mark_account_requires_reauth(&mut account, CODEX_MISSING_REFRESH_TOKEN_REAUTH_REASON)
}

fn retain_existing_refresh_token_if_missing(
    mut tokens: CodexTokens,
    existing: Option<&CodexAccount>,
) -> CodexTokens {
    tokens.refresh_token = normalize_optional_value(tokens.refresh_token).or_else(|| {
        existing.and_then(|account| normalize_optional_ref(account.tokens.refresh_token.as_deref()))
    });
    tokens
}

pub fn extract_chatgpt_account_id_from_access_token(access_token: &str) -> Option<String> {
    let payload = decode_jwt_payload_value(access_token)?;
    let auth_data = payload.get("https://api.openai.com/auth")?;
    first_json_string(auth_data, &[&["chatgpt_account_id"], &["account_id"]])
}

pub fn extract_chatgpt_organization_id_from_access_token(access_token: &str) -> Option<String> {
    let payload = decode_jwt_payload_value(access_token)?;
    let auth_data = payload.get("https://api.openai.com/auth")?;
    const ORG_KEYS: [&str; 6] = [
        "organization_id",
        "chatgpt_organization_id",
        "chatgpt_org_id",
        "org_id",
        "poid",
        "POID",
    ];
    for key in ORG_KEYS {
        if let Some(value) = normalize_optional_ref(auth_data.get(key).and_then(|v| v.as_str())) {
            return Some(value);
        }
    }
    if let Some(orgs) = auth_data
        .get("organizations")
        .and_then(|value| value.as_array())
    {
        if let Some(default_org) = orgs.iter().find(|org| {
            org.get("is_default")
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
        }) {
            if let Some(value) = first_json_string(default_org, &[&["id"]]) {
                return Some(value);
            }
        }
        if let Some(first_org) = orgs.first() {
            if let Some(value) = first_json_string(first_org, &[&["id"]]) {
                return Some(value);
            }
        }
    }
    None
}

fn extract_access_token_identity(
    access_token: &str,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let Some(payload) = decode_jwt_payload_value(access_token) else {
        return (None, None, None, None, None, None);
    };

    let auth_data = payload.get("https://api.openai.com/auth");
    let email = first_json_string(&payload, &[&["email"]])
        .or_else(|| first_json_string(&payload, &[&["https://api.openai.com/profile", "email"]]));
    let user_id = auth_data
        .and_then(|value| first_json_string(value, &[&["chatgpt_user_id"], &["user_id"]]))
        .or_else(|| first_json_string(&payload, &[&["sub"]]));
    let plan_type = auth_data.and_then(|value| first_json_string(value, &[&["chatgpt_plan_type"]]));
    let subscription_active_until = auth_data.and_then(|value| {
        value
            .get("chatgpt_subscription_active_until")
            .and_then(|item| normalize_optional_json_scalar(Some(item)))
    });
    let account_id = extract_chatgpt_account_id_from_access_token(access_token);
    let organization_id = extract_chatgpt_organization_id_from_access_token(access_token);

    (
        email,
        user_id,
        plan_type,
        subscription_active_until,
        account_id,
        organization_id,
    )
}

fn access_token_fingerprint(access_token: &str) -> String {
    let digest = format!("{:x}", md5::compute(access_token.as_bytes()));
    digest.chars().take(12).collect()
}

fn build_account_storage_id(
    email: &str,
    account_id: Option<&str>,
    organization_id: Option<&str>,
) -> String {
    let mut seed = email.trim().to_string();
    if let Some(id) = normalize_optional_ref(account_id) {
        seed.push('|');
        seed.push_str(&id);
    }
    if let Some(org) = normalize_optional_ref(organization_id) {
        seed.push('|');
        seed.push_str(&org);
    }
    format!("codex_{:x}", md5::compute(seed.as_bytes()))
}

// OAuth 的邮箱兼容去重只能在自己的身份域内进行。Grok 的保留 ID
// 也要排除：历史版本可能已把其 auth_mode 错改成 OAuth。
fn is_oauth_identity_candidate(account: &CodexAccount) -> bool {
    !account.is_api_key_auth()
        && !account.is_agent_identity_auth()
        && !account.id.starts_with("codex_grok_")
        && normalize_optional_ref(account.upstream_grok_account_id.as_deref()).is_none()
}

fn find_existing_account_id(
    index: &CodexAccountIndex,
    email: &str,
    account_id: Option<&str>,
    organization_id: Option<&str>,
) -> Option<String> {
    let expected_account_id = normalize_optional_ref(account_id);
    let expected_org_id = normalize_optional_ref(organization_id);
    let mut first_email_match: Option<String> = None;
    let mut email_match_count = 0usize;
    let mut account_id_match_without_org: Option<String> = None;
    let mut legacy_email_only_candidate: Option<String> = None;
    let mut legacy_email_only_count = 0usize;

    for summary in &index.accounts {
        if !summary.email.eq_ignore_ascii_case(email) {
            continue;
        }
        let Some(account) = load_account(&summary.id) else {
            continue;
        };
        if !is_oauth_identity_candidate(&account) {
            continue;
        }
        email_match_count += 1;
        if first_email_match.is_none() {
            first_email_match = Some(summary.id.clone());
        }

        let current_account_id = normalize_optional_ref(account.account_id.as_deref());
        let current_org_id = normalize_optional_ref(account.organization_id.as_deref());

        let is_exact_match =
            current_account_id == expected_account_id && current_org_id == expected_org_id;
        if is_exact_match {
            return Some(summary.id.clone());
        }

        if expected_account_id.is_some()
            && current_account_id == expected_account_id
            && current_org_id.is_none()
            && account_id_match_without_org.is_none()
        {
            account_id_match_without_org = Some(summary.id.clone());
        }

        if (expected_account_id.is_some() || expected_org_id.is_some())
            && current_account_id.is_none()
            && current_org_id.is_none()
        {
            legacy_email_only_count += 1;
            if legacy_email_only_candidate.is_none() {
                legacy_email_only_candidate = Some(summary.id.clone());
            }
        }
    }

    if expected_account_id.is_some() || expected_org_id.is_some() {
        return account_id_match_without_org.or_else(|| {
            if legacy_email_only_count == 1 {
                legacy_email_only_candidate
            } else {
                None
            }
        });
    }

    if email_match_count == 1 {
        return first_email_match;
    }

    None
}

/// 网络刷新结束后，重新读取账号并校验发起请求时的凭据链。
/// 只合并本次刷新负责的字段，保留请求期间更新的配额、备注和设置；
/// 重新授权或删除优先于已经在途的旧请求结果。
fn update_account_after_refresh_if_current<F>(
    expected: &CodexAccount,
    update: F,
) -> Result<(CodexAccount, bool), String>
where
    F: FnOnce(&mut CodexAccount),
{
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "Codex 账号写入锁已损坏".to_string())?;
    let mut current = load_account(&expected.id)
        .ok_or_else(|| format!("账号已删除或无法读取，拒绝刷新写回: account_id={}", expected.id))?;
    if !account_matches_refresh_snapshot(&current, expected) {
        logger::log_info(&format!(
            "Codex Token Authority 保留更新的凭据链，忽略旧刷新结果: account_id={}, expected_generation={}, current_generation={}",
            expected.id, expected.token_generation, current.token_generation
        ));
        return Ok((current, false));
    }
    let previous_expiry = current.subscription_active_until.clone();
    let previous_workspace = current.account_id.clone();
    update(&mut current);
    save_account_after_workspace_update(&mut current, previous_workspace.as_deref())?;
    sync_token_subscription_index(previous_expiry.as_deref(), &current);
    Ok((current, true))
}

fn account_matches_refresh_snapshot(current: &CodexAccount, expected: &CodexAccount) -> bool {
    current.token_generation == expected.token_generation
        && account_credential_hash(current) == account_credential_hash(expected)
}

fn subscription_workspace_unchanged(previous: &CodexAccount, next: &CodexAccount) -> bool {
    fn compatible(previous: Option<&str>, next: Option<&str>) -> bool {
        previous.zip(next).is_none_or(|(previous, next)| previous == next)
    }
    compatible(previous.account_id.as_deref(), next.account_id.as_deref())
        && compatible(previous.organization_id.as_deref(), next.organization_id.as_deref())
}

fn sync_token_subscription_index(previous_expiry: Option<&str>, next: &CodexAccount) {
    if previous_expiry != next.subscription_active_until.as_deref() {
        if let Err(error) = update_account_plan_type_in_index(
            &next.id, &next.plan_type, &next.subscription_active_until,
        ) {
            logger::log_warn(&format!("[Codex Subscription] Account index write: {error}"));
        }
    }
}

fn persist_refreshed_account(
    expected: &CodexAccount,
    tokens: CodexTokens,
) -> Result<(CodexAccount, bool), String> {
    update_account_after_refresh_if_current(expected, |current| {
        let previous = current.clone();
        current.tokens = tokens;
        sync_identity_from_tokens(current);
        if previous.user_id == current.user_id
            && subscription_workspace_unchanged(&previous, current)
            && crate::modules::codex_quota::keep_business_usage_plan(
                &previous,
                current.account_id.as_deref(),
                current.plan_type.as_deref(),
            )
        {
            current.plan_type = previous.plan_type.clone();
        }
        if previous.subscription_query_last_success_at.is_some() {
            if subscription_workspace_unchanged(&previous, current) {
                if crate::modules::codex_quota::has_confirmed_free_subscription(&previous) {
                    current.plan_type = previous.plan_type;
                }
                current.subscription_active_until = previous.subscription_active_until;
            } else {
                current.subscription_query_last_attempt_at = None;
                current.subscription_query_last_success_at = None;
                current.subscription_query_next_retry_at = None;
                current.subscription_query_last_error = None;
            }
        }
        mark_token_chain_updated(current);
    })
}

#[cfg(test)]
mod revoked_background_guard_tests {
    use super::*;
    use crate::models::codex::CodexQuotaErrorInfo;

    fn make_oauth_account(id: &str, exp: i64) -> CodexAccount {
        let payload = serde_json::json!({
            "email": format!("{id}@example.invalid"),
            "exp": exp,
            "https://api.openai.com/auth": {
                "chatgpt_user_id": "u",
                "account_id": "ws",
                "organization_id": "org",
                "chatgpt_plan_type": "plus"
            }
        });
        let token = format!(
            "header.{}.sig",
            URL_SAFE_NO_PAD.encode(payload.to_string())
        );
        let mut account = CodexAccount::new(
            id.into(),
            format!("{id}@example.invalid"),
            CodexTokens {
                id_token: token.clone(),
                access_token: token,
                refresh_token: Some("rt-fixture".into()),
            },
        );
        account.token_updated_at = Some(0);
        account
    }

    fn set_quota_error(account: &mut CodexAccount, code: Option<&str>, message: &str) {
        account.quota_error = Some(CodexQuotaErrorInfo {
            code: code.map(str::to_owned),
            message: message.into(),
            timestamp: 1,
        });
    }

    #[test]
    fn account_deactivated_and_workspace_deactivated_block_routing_and_background_without_false_positives() {
        let future_exp = chrono::Utc::now().timestamp() + 3600;

        for (code, message) in [
            (
                Some("account_deactivated"),
                "API 返回错误 403 Forbidden [error_code:account_deactivated]",
            ),
            (
                None,
                "API 返回错误 403 Forbidden [body:{\"error\":{\"code\":\"account_deactivated\"}}]",
            ),
            (
                Some("deactivated_workspace"),
                "API 返回错误 401 Unauthorized [error_code:deactivated_workspace]",
            ),
            (
                None,
                "Usage request rejected: deactivated_workspace",
            ),
            (
                Some("token_revoked"),
                "API 返回错误 401 Unauthorized [error_code:token_revoked]",
            ),
        ] {
            let mut account = make_oauth_account("revoked", future_exp);
            set_quota_error(&mut account, code, message);
            assert!(account_has_remote_api_auth_rejection(&account), "{message}");
            assert!(account_has_known_access_token_revocation(&account), "{message}");
            assert!(!api_account_auth_allows_routing(&account), "{message}");
            assert!(is_account_background_auth_blocked(&account), "{message}");
        }

        // Refresh-only account_deactivated/deactivated_workspace reauth_reason must also block routing.
        for reason in [
            "Token 刷新失败: error_code=account_deactivated",
            "Token 刷新失败: error_code=deactivated_workspace",
            "invalid_grant: account_deactivated",
        ] {
            let mut account = make_oauth_account("reauth-revoked", future_exp);
            account.requires_reauth = true;
            account.reauth_reason = Some(reason.into());
            assert!(is_server_revoked_refresh_error(reason), "{reason}");
            assert!(!api_account_auth_allows_routing(&account), "{reason}");
            assert!(is_account_background_auth_blocked(&account), "{reason}");
        }

        // Ordinary 400 / 429 / 500 errors must never trigger terminal auth rejection.
        for (code, message) in [
            (Some("invalid_request_error"), "API 返回错误 400 Bad Request"),
            (
                Some("invalid_request_error"),
                "API 返回错误 400 Bad Request [body:account_deactivated]",
            ),
            (
                Some("rate_limit_exceeded"),
                "API 返回错误 429 Too Many Requests [body:deactivated_workspace]",
            ),
            (
                Some("server_error"),
                "API 返回错误 500 Internal Server Error",
            ),
        ] {
            let mut account = make_oauth_account("transient", future_exp);
            set_quota_error(&mut account, code, message);
            assert!(!account_has_remote_api_auth_rejection(&account), "{message}");
            assert!(!account_has_known_access_token_revocation(&account), "{message}");
            assert!(api_account_auth_allows_routing(&account), "{message}");
            assert!(!is_account_background_auth_blocked(&account), "{message}");
        }

        // Preserve existing grayscale behavior: RT expired with valid AT and no remote rejection
        // keeps routing allowed, while background tasks skip it.
        let mut grant_only = make_oauth_account("grant-only", future_exp);
        grant_only.requires_reauth = true;
        grant_only.reauth_reason = Some("Token 刷新失败: error_code=refresh_token_expired".into());
        assert!(api_account_auth_allows_routing(&grant_only));
        assert!(is_account_background_auth_blocked(&grant_only));

        // Non-auth HTTP 400/429/500 bodies mentioning account_deactivated or token_revoked must not
        // close grant-only routing or trigger remote API auth rejection.
        for (code, message) in [
            (
                Some("invalid_request_error"),
                "API 返回错误 400 Bad Request [body:account_deactivated]",
            ),
            (
                Some("rate_limit_exceeded"),
                "API 返回错误 429 Too Many Requests [body:token_revoked]",
            ),
            (
                Some("server_error"),
                "API 返回错误 500 Internal Server Error [body:account_deactivated]",
            ),
        ] {
            set_quota_error(&mut grant_only, code, message);
            assert!(
                !account_has_remote_api_auth_rejection(&grant_only),
                "{message}"
            );
            assert!(api_account_auth_allows_routing(&grant_only), "{message}");
        }

        // If a grant-only account also gets a recorded account_deactivated error, routing closes.
        set_quota_error(
            &mut grant_only,
            Some("account_deactivated"),
            "account_deactivated",
        );
        assert!(!api_account_auth_allows_routing(&grant_only));
        assert!(is_account_background_auth_blocked(&grant_only));

        // Retryable 401/403 errors and API Key accounts must NOT be permanently blocked from background tasks.
        for (code, message) in [
            (
                Some("token_expired"),
                "API 返回错误 401 Unauthorized [error_code:token_expired]",
            ),
            (
                Some("invalid_token"),
                "API 返回错误 401 Unauthorized [error_code:invalid_token]",
            ),
            (None, "API 返回错误 401 Unauthorized"),
            (None, "API 返回错误 403 Forbidden [cf-ray:abc123]"),
        ] {
            let mut retryable = make_oauth_account("retryable", future_exp);
            set_quota_error(&mut retryable, code, message);
            assert!(
                !is_account_background_auth_blocked(&retryable),
                "retryable error must not block background tasks: {message}"
            );
            // Renewing the token chain must clear stale non-terminal 401/403 quota errors too.
            mark_token_chain_updated(&mut retryable);
            assert!(
                retryable.quota_error.is_none(),
                "mark_token_chain_updated must clear stale auth quota_error: {message}"
            );
        }

        let mut api_key = make_oauth_account("api-key", future_exp);
        api_key.auth_mode = CodexAuthMode::Apikey;
        set_quota_error(&mut api_key, None, "API 返回错误 401 Unauthorized");
        assert!(!is_account_background_auth_blocked(&api_key));
    }

    #[tokio::test]
    async fn prepare_quota_query_blocks_terminal_auth_even_before_exp() {
        let Some(_) = crate::modules::account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::prepare_quota_query_blocks_terminal_auth_even_before_exp"
        )) else {
            return;
        };
        let future_exp = chrono::Utc::now().timestamp() + 3600;
        let runtime = CodexQuotaRuntimeSnapshot::empty();

        let mut deactivated = make_oauth_account("deactivated", future_exp);
        set_quota_error(
            &mut deactivated,
            Some("account_deactivated"),
            "API 返回错误 403 Forbidden [error_code:account_deactivated]",
        );
        save_account(&deactivated).unwrap();
        let err = prepare_account_for_quota_query_with_runtime_snapshot(&deactivated.id, &runtime)
            .await
            .expect_err("account_deactivated must be intercepted locally before exp");
        assert!(err.contains("account_deactivated"), "{err}");

        let mut reauth_revoked = make_oauth_account("reauth-revoked", future_exp);
        reauth_revoked.requires_reauth = true;
        reauth_revoked.reauth_reason = Some("Token 刷新失败: error_code=deactivated_workspace".into());
        save_account(&reauth_revoked).unwrap();
        let err =
            prepare_account_for_quota_query_with_runtime_snapshot(&reauth_revoked.id, &runtime)
                .await
                .expect_err("server-revoked reauth_reason must be intercepted locally before exp");
        assert!(err.contains("deactivated_workspace"), "{err}");

        // Grant-only reauth with unexpired AT remains usable for manual quota checks.
        let mut grant_only = make_oauth_account("grant-only", future_exp);
        grant_only.requires_reauth = true;
        grant_only.reauth_reason = Some("Token 刷新失败: error_code=invalid_grant".into());
        save_account(&grant_only).unwrap();
        let prepared =
            prepare_account_for_quota_query_with_runtime_snapshot(&grant_only.id, &runtime)
                .await
                .expect("grant-only unexpired AT should stay usable for manual check");
        assert_eq!(prepared.id, grant_only.id);
    }
}
