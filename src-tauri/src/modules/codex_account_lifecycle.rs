// Codex 账号模块：Profile refresh, account upsert and account removal lifecycle。
// 通过 include! 保持原 modules::codex_account 作用域，完整保留私有调用关系。
async fn finish_account_profile_refresh(
    account: CodexAccount,
    profile_result: Result<(Option<String>, Option<String>, Option<String>), String>,
) -> Result<CodexAccount, String> {
    let (account_name, account_structure, account_id_from_remote) = profile_result?;

    tokio::task::spawn_blocking(move || {
        persist_codex_account_profile(
            &account,
            account_name,
            account_structure,
            account_id_from_remote,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

fn persist_codex_account_profile(
    account: &CodexAccount,
    name: Option<String>,
    structure: Option<String>,
    remote_id: Option<String>,
) -> Result<CodexAccount, String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_PROFILE_WRITE_LOCK_POISONED".to_string())?;
    let mut current =
        load_account(&account.id).ok_or_else(|| "CODEX_STALE_ACCOUNT".to_string())?;
    if merge_codex_account_profile(&mut current, account, name, structure, remote_id) {
        save_account_with_tombstone_guard(&current)?;
    }
    Ok(current)
}

/// 刷新账号资料（团队名/结构）
async fn refresh_account_profile_once(account_id: &str) -> Result<CodexAccount, String> {
    let account = prepare_account_for_injection(account_id).await?;
    if account.is_api_key_auth() || account.is_agent_identity_auth() {
        return Ok(account);
    }

    let profile_result = fetch_remote_account_profile(&account).await;
    finish_account_profile_refresh(account, profile_result).await
}

fn merge_codex_account_profile(
    current: &mut CodexAccount,
    original: &CodexAccount,
    name: Option<String>,
    structure: Option<String>,
    remote_id: Option<String>,
) -> bool {
    if current.token_generation != original.token_generation
        || current.tokens.access_token != original.tokens.access_token
        || current.account_id != original.account_id
    {
        return false;
    }
    let mut changed = false;
    for (field, initial, value) in [
        (&mut current.account_name, &original.account_name, name),
        (
            &mut current.account_structure,
            &original.account_structure,
            structure,
        ),
        (&mut current.account_id, &original.account_id, remote_id),
    ] {
        if let Some(value) = normalize_optional_value(value) {
            if field == initial && field.as_deref() != Some(value.as_str()) {
                *field = Some(value);
                changed = true;
            }
        }
    }
    changed
}

pub async fn refresh_account_profile(account_id: &str) -> Result<CodexAccount, String> {
    tokio::time::timeout(
        Duration::from_secs(30),
        refresh_account_profile_once(account_id),
    )
    .await
    .map_err(|_| "CODEX_PROFILE_REFRESH_TIMEOUT".to_string())?
}

/// 添加或更新账号
pub fn upsert_account(tokens: CodexTokens) -> Result<CodexAccount, String> {
    upsert_account_with_hints(tokens, None, None)
}

/// The selected OAuth proxy is written with the tokens, before any quota call.
pub fn upsert_account_with_proxy(
    tokens: CodexTokens,
    proxy_url: String,
) -> Result<CodexAccount, String> {
    let normalized = crate::modules::codex_proxy_runtime::normalize_binding(&proxy_url)?;
    upsert_account_with_hints_and_reauth_target(tokens, None, None, None, None, Some(normalized))
}

fn build_agent_identity_account_draft(
    identity: CodexAgentIdentity,
) -> Result<CodexAccount, String> {
    let identity = normalize_agent_identity(identity)?;
    let email = identity
        .email
        .clone()
        .unwrap_or_else(|| identity.chatgpt_user_id.clone());
    let account_storage_id =
        build_agent_identity_account_id(&identity.account_id, &identity.chatgpt_user_id);
    let mut account = CodexAccount::new(
        account_storage_id,
        email,
        CodexTokens {
            id_token: String::new(),
            access_token: String::new(),
            refresh_token: None,
        },
    );
    account.agent_identity = Some(identity.clone());
    account.user_id = Some(identity.chatgpt_user_id.clone());
    account.account_id = Some(identity.account_id.clone());
    account.plan_type = identity.plan_type.clone();
    Ok(account)
}

pub fn upsert_agent_identity_account(identity: CodexAgentIdentity) -> Result<CodexAccount, String> {
    let draft = build_agent_identity_account_draft(identity)?;
    let identity = draft
        .agent_identity
        .clone()
        .ok_or("Agent Identity 凭据为空")?;
    let account_storage_id = draft.id.clone();
    let mut index = load_account_index();
    let legacy_account_storage_id = build_legacy_agent_identity_account_id(&identity.account_id);
    let legacy_account = load_account(&legacy_account_storage_id).filter(|account| {
        account.agent_identity.as_ref().is_some_and(|stored| {
            stored.account_id.trim() == identity.account_id
                && stored.chatgpt_user_id.trim() == identity.chatgpt_user_id
        })
    });
    let mut account = load_account(&account_storage_id)
        .or(legacy_account)
        .unwrap_or(draft);
    account.email = identity
        .email
        .clone()
        .unwrap_or_else(|| identity.chatgpt_user_id.clone());
    account.auth_mode = CodexAuthMode::OAuth;
    account.openai_api_key = None;
    account.api_base_url = None;
    account.agent_identity = Some(identity.clone());
    account.user_id = Some(identity.chatgpt_user_id.clone());
    account.account_id = Some(identity.account_id.clone());
    account.plan_type = identity.plan_type.clone();
    account.tokens = CodexTokens {
        id_token: String::new(),
        access_token: String::new(),
        refresh_token: None,
    };
    account.requires_reauth = false;
    account.reauth_reason = None;
    account.authorization_status = None;
    account.update_last_used();
    save_account_from_user_action(&mut account)?;

    if let Some(summary) = index.accounts.iter_mut().find(|item| item.id == account.id) {
        summary.email = account.email.clone();
        summary.plan_type = account.plan_type.clone();
        summary.last_used = account.last_used;
    } else {
        index.accounts.push(CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: account.plan_type.clone(),
            subscription_active_until: account.subscription_active_until.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }
    save_account_index(&index)?;
    Ok(account)
}

pub fn upsert_account_for_reauth(
    tokens: CodexTokens,
    target_account_id: &str,
) -> Result<CodexAccount, String> {
    upsert_account_with_hints_and_reauth_target(
        tokens,
        None,
        None,
        None,
        Some(target_account_id),
        None,
    )
}

pub fn upsert_api_key_account(
    api_key: String,
    api_base_url: Option<String>,
    api_provider_mode: Option<CodexApiProviderMode>,
    api_provider_id: Option<String>,
    api_provider_name: Option<String>,
    api_model_catalog: Vec<String>,
    api_sync_model_catalog_to_codex: Option<bool>,
    api_wire_api: Option<String>,
    api_supports_websockets: bool,
    api_supports_vision: bool,
    api_model_vision_support: std::collections::HashMap<String, bool>,
    api_vision_routing_model: Option<String>,
    account_name: Option<String>,
    api_model_context_windows: Option<HashMap<String, i64>>,
    api_auth_scheme: Option<String>,
    api_responses_tools: Option<String>,
) -> Result<CodexAccount, String> {
    let (api_key, api_base_url) = validate_api_key_credentials(&api_key, api_base_url.as_deref())?;
    let provider_config = resolve_api_provider_config(
        api_base_url.as_deref(),
        api_provider_mode,
        api_provider_id.as_deref(),
        api_provider_name.as_deref(),
    )?;
    let account_id = build_api_key_account_id(&api_key);
    let account_name = normalize_optional_value(account_name);
    // Initialize legacy storage before taking the lock. Re-read the saved
    // index under the lock so a parallel Key import cannot lose its row.
    let initial_index = load_account_index_inner(false)?;
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "Codex 账号写入锁已损坏".to_string())?;
    let mut index = read_saved_account_index()?.unwrap_or(initial_index);

    let mut account = if let Some(mut acc) = load_account(&account_id) {
        let sync_model_catalog_to_codex =
            api_sync_model_catalog_to_codex.unwrap_or(acc.api_sync_model_catalog_to_codex);
        apply_api_key_fields(
            &mut acc,
            &api_key,
            provider_config.clone(),
            api_model_catalog.clone(),
            sync_model_catalog_to_codex,
            api_wire_api.clone(),
            api_supports_websockets,
            api_supports_vision,
            api_model_vision_support.clone(),
            api_vision_routing_model.clone(),
            api_model_context_windows.clone(),
            api_auth_scheme.clone(),
            api_responses_tools.clone(),
        );
        if acc.email.trim().is_empty() {
            acc.email = build_api_key_email(&api_key);
        }
        if let Some(name) = account_name.clone() {
            acc.account_name = Some(name);
        }
        acc.update_last_used();
        acc
    } else {
        let mut acc = CodexAccount::new_api_key(
            account_id.clone(),
            build_api_key_email(&api_key),
            api_key,
            provider_config.mode.clone(),
            provider_config.base_url.clone(),
            provider_config.provider_id.clone(),
            provider_config.provider_name.clone(),
            normalize_api_model_catalog(api_model_catalog.clone()),
        );
        acc.plan_type = Some(API_KEY_LOGIN_PLAN_TYPE.to_string());
        acc.account_name = account_name;
        acc.api_sync_model_catalog_to_codex = api_sync_model_catalog_to_codex.unwrap_or(false);
        acc.api_wire_api = normalize_api_wire_api(api_wire_api.clone());
        acc.api_auth_scheme = api_auth_scheme.clone();
        acc.api_responses_tools = normalize_responses_tools(api_responses_tools);
        acc.api_supports_websockets = api_supports_websockets;
        let _ = normalize_api_key_websocket_capability(&mut acc);
        acc.api_supports_vision = api_supports_vision;
        acc.api_model_vision_support = normalize_api_model_vision_support(api_model_vision_support);
        acc.api_vision_routing_model = normalize_optional_value(api_vision_routing_model);
        acc
    };

    account.auth_mode = CodexAuthMode::Apikey;
    let _ = enforce_deepseek_responses_account(&mut account);
    let _ = upgrade_opencode_go_model_catalog(&mut account);
    if api_model_context_windows.is_some() || !account.api_model_context_windows.is_empty() {
        account.api_model_context_windows = normalize_api_model_context_windows(
            api_model_context_windows.unwrap_or_else(|| account.api_model_context_windows.clone()),
            &account.api_model_catalog,
            &account.api_model_mappings,
        );
    }
    save_account_from_user_action_unlocked(&mut account)?;

    if let Some(summary) = index.accounts.iter_mut().find(|item| item.id == account.id) {
        summary.email = account.email.clone();
        summary.plan_type = account.plan_type.clone();
        summary.subscription_active_until = account.subscription_active_until.clone();
        summary.last_used = account.last_used;
    } else {
        index.accounts.push(CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: account.plan_type.clone(),
            subscription_active_until: account.subscription_active_until.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }

    save_account_index(&index)?;

    logger::log_info(&format!(
        "Codex API Key 账号已保存: account_id={}, email={}, has_base_url={}",
        account.id,
        account.email,
        normalize_optional_ref(account.api_base_url.as_deref()).is_some()
    ));
    Ok(account)
}

fn upsert_account_with_hints(
    tokens: CodexTokens,
    account_id_hint: Option<String>,
    organization_id_hint: Option<String>,
) -> Result<CodexAccount, String> {
    upsert_account_with_hints_and_reauth_target(
        tokens,
        account_id_hint,
        organization_id_hint,
        None,
        None,
        None,
    )
}

fn upsert_account_with_import_hints(
    tokens: CodexTokens,
    account_id_hint: Option<String>,
    organization_id_hint: Option<String>,
    subscription_active_until_hint: Option<String>,
) -> Result<CodexAccount, String> {
    upsert_account_with_hints_and_reauth_target(
        tokens,
        account_id_hint,
        organization_id_hint,
        subscription_active_until_hint,
        None,
        None,
    )
}

/// Reauthorization identity verification prefers the target's still-parseable
/// saved tokens: cached identity fields can go stale after legacy imports,
/// while the saved id/access tokens keep the authoritative claims.
fn verified_oauth_identity_fields(
    target: &CodexAccount,
) -> (Option<String>, Option<String>, Option<String>) {
    if let Ok((_, user_id, _, _, id_token_account_id, id_token_org_id)) =
        extract_user_info(&target.tokens.id_token)
    {
        let account_id = normalize_optional_value(
            extract_chatgpt_account_id_from_access_token(&target.tokens.access_token)
                .or(id_token_account_id),
        );
        let organization_id = normalize_optional_value(
            extract_chatgpt_organization_id_from_access_token(&target.tokens.access_token)
                .or(id_token_org_id),
        );
        return (normalize_optional_value(user_id), account_id, organization_id);
    }
    (
        normalize_optional_value(target.user_id.clone()),
        normalize_optional_value(target.account_id.clone()),
        normalize_optional_value(target.organization_id.clone()),
    )
}

fn oauth_reauth_matches_user_and_workspace(
    target: &CodexAccount,
    user_id: Option<&str>,
    account_id: Option<&str>,
    organization_id: Option<&str>,
) -> bool {
    let (verified_user_id, verified_account_id, verified_organization_id) =
        verified_oauth_identity_fields(target);
    let matches_id = |stored: Option<&str>, received: Option<&str>| {
        let stored = normalize_optional_ref(stored);
        stored.is_some() && stored == normalize_optional_ref(received)
    };
    let organization_matches = match (
        normalize_optional_ref(verified_organization_id.as_deref()),
        normalize_optional_ref(organization_id),
    ) {
        (Some(stored), Some(received)) => stored == received,
        _ => true,
    };
    !target.is_web_session_auth()
        && matches_id(verified_user_id.as_deref(), user_id)
        && matches_id(verified_account_id.as_deref(), account_id)
        && organization_matches
}

fn oauth_reauth_workspace_conflicts(
    target: &CodexAccount,
    account_id: Option<&str>,
    organization_id: Option<&str>,
) -> bool {
    // Same-email legacy imports may have only part of the workspace identity.
    // Prefer saved token claims, falling back to the profile for missing fields.
    let (_, account, org) = verified_oauth_identity_fields(target);
    let conflicts = |stored: Option<&str>, received: Option<&str>| {
        normalize_optional_ref(stored)
            .zip(normalize_optional_ref(received))
            .is_some_and(|(stored, received)| stored != received)
    };
    conflicts(
        account.as_deref().or(target.account_id.as_deref()),
        account_id,
    ) || conflicts(
        org.as_deref().or(target.organization_id.as_deref()),
        organization_id,
    )
}

fn resolve_reauth_target_account_id(
    target_account_id: Option<&str>,
    email: &str,
    user_id: Option<&str>,
    account_id: Option<&str>,
    organization_id: Option<&str>,
    generated_id: &str,
    index_accounts: &[CodexAccountSummary],
) -> Result<Option<String>, String> {
    let Some(target_id) = normalize_optional_ref(target_account_id) else {
        return Ok(None);
    };
    let target =
        load_account(&target_id).ok_or_else(|| format!("重新授权目标账号不存在: {}", target_id))?;
    if target.is_api_key_auth() {
        return Err("API Key 账号不能通过 OAuth 重新授权".to_string());
    }
    if !target.email.trim().is_empty() && !target.email.eq_ignore_ascii_case(email) {
        if !is_oauth_identity_candidate(&target)
            || !oauth_reauth_matches_user_and_workspace(&target, user_id, account_id, organization_id)
        {
            return Err(format!(
                "CODEX_OAUTH_RESTART_REQUIRED: 重新授权账号邮箱不匹配: 目标账号为 {}，本次授权为 {}",
                target.email, email
            ));
        }
        // 换邮箱后，新地址若已归属其他记录，重新授权绝不接管该记录：
        // 目标账号原地更新，冲突记录保持原样，由用户显式处理。
        if index_accounts.iter().any(|item| {
            item.id != target_id
                && item.id != target.id
                && item.email.trim().eq_ignore_ascii_case(email.trim())
        }) {
            return Err(format!(
                "CODEX_OAUTH_RESTART_REQUIRED: Codex 账号已存在: {}",
                email
            ));
        }
        // 重新授权会清理衍生 ID 下的重复记录，换邮箱时先确认该记录的身份。
        if generated_id != target_id
            && load_account(generated_id).is_some_and(|duplicate| {
                !is_oauth_identity_candidate(&duplicate)
                    || !oauth_reauth_matches_user_and_workspace(
                        &duplicate,
                        user_id,
                        account_id,
                        organization_id,
                    )
            })
        {
            return Err("CODEX_OAUTH_RESTART_REQUIRED: 新邮箱对应的账号记录与重新授权身份冲突".into());
        }
    } else if is_oauth_identity_candidate(&target)
        && oauth_reauth_workspace_conflicts(&target, account_id, organization_id)
    {
        return Err(
            "CODEX_OAUTH_RESTART_REQUIRED: 重新授权的工作区与目标账号不匹配，请重新授权并选择原工作区。"
                .into(),
        );
    }
    // 历史混合记录保留原文件及引用；本次授权回到 OAuth 身份域独立保存。
    if !is_oauth_identity_candidate(&target) {
        return Ok(None);
    }
    let id = if target.id.trim().is_empty() {
        target_id
    } else {
        target.id
    };
    Ok(Some(id))
}

fn upsert_account_with_hints_and_reauth_target(
    mut tokens: CodexTokens,
    account_id_hint: Option<String>,
    organization_id_hint: Option<String>,
    subscription_active_until_hint: Option<String>,
    reauth_target_account_id: Option<&str>,
    selected_proxy: Option<String>,
) -> Result<CodexAccount, String> {
    crate::modules::codex_auth_diagnostic::log_event(
        if reauth_target_account_id.is_some() {
            "reauth_upsert_start"
        } else {
            "oauth_account_upsert_start"
        },
        serde_json::json!({
            "reauth_target_account_id": reauth_target_account_id,
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&tokens),
        }),
    );
    let (
        email,
        user_id,
        plan_type,
        token_subscription_active_until,
        id_token_account_id,
        id_token_org_id,
    ) = extract_user_info(&tokens.id_token)?;
    let subscription_active_until = normalize_optional_value(
        subscription_active_until_hint.or(token_subscription_active_until),
    );
    let account_id = normalize_optional_value(
        extract_chatgpt_account_id_from_access_token(&tokens.access_token)
            .or(id_token_account_id)
            .or(account_id_hint),
    );
    let organization_id = normalize_optional_value(
        extract_chatgpt_organization_id_from_access_token(&tokens.access_token)
            .or(id_token_org_id)
            .or(organization_id_hint),
    );

    // Prepare legacy storage first, then read and update the current index while
    // holding the same lock as imports, credential refresh and deletion.
    let initial_index = load_account_index_inner(false)?;
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "Codex 账号写入锁已损坏".to_string())?;
    let mut index = read_saved_account_index()?.unwrap_or(initial_index);
    let generated_id =
        build_account_storage_id(&email, account_id.as_deref(), organization_id.as_deref());
    let reauth_target = resolve_reauth_target_account_id(
        reauth_target_account_id,
        &email,
        user_id.as_deref(),
        account_id.as_deref(),
        organization_id.as_deref(),
        &generated_id,
        &index.accounts,
    )?;
    let has_reauth_target = reauth_target.is_some();

    // 明确的重新授权来自某个旧账号卡片，必须优先覆盖该旧账号。
    let existing_id = reauth_target
        .or_else(|| {
            find_existing_account_id(
                &index,
                &email,
                account_id.as_deref(),
                organization_id.as_deref(),
            )
        })
        .unwrap_or_else(|| generated_id.clone());

    let mut account = if let Some(mut acc) = load_account(&existing_id) {
        // 更新现有账号
        tokens = retain_existing_refresh_token_if_missing(tokens, Some(&acc));
        acc.tokens = tokens;
        mark_token_chain_updated(&mut acc);
        acc.auth_mode = CodexAuthMode::OAuth;
        acc.upstream_grok_account_id = None;
        acc.agent_identity = None;
        acc.authorization_status = None;
        acc.openai_api_key = None;
        acc.api_base_url = None;
        acc.api_provider_mode = CodexApiProviderMode::OpenaiBuiltin;
        acc.api_provider_id = None;
        acc.api_provider_name = None;
        acc.bound_oauth_account_id = None;
        acc.bound_oauth_use_local_gateway = false;
        if has_reauth_target {
            acc.email.clone_from(&email);
        }
        acc.user_id = user_id;
        acc.plan_type = plan_type.clone();
        acc.subscription_active_until = subscription_active_until.clone();
        acc.account_id = account_id.clone();
        acc.organization_id = organization_id.clone();
        acc.update_last_used();
        acc
    } else {
        // 创建新账号
        tokens = retain_existing_refresh_token_if_missing(tokens, None);
        let mut acc = CodexAccount::new(existing_id.clone(), email.clone(), tokens);
        mark_token_chain_updated(&mut acc);
        acc.auth_mode = CodexAuthMode::OAuth;
        acc.upstream_grok_account_id = None;
        acc.agent_identity = None;
        acc.authorization_status = None;
        acc.openai_api_key = None;
        acc.api_base_url = None;
        acc.api_provider_mode = CodexApiProviderMode::OpenaiBuiltin;
        acc.api_provider_id = None;
        acc.api_provider_name = None;
        acc.bound_oauth_account_id = None;
        acc.bound_oauth_use_local_gateway = false;
        acc.user_id = user_id;
        acc.plan_type = plan_type.clone();
        acc.subscription_active_until = subscription_active_until.clone();
        acc.account_id = account_id.clone();
        acc.organization_id = organization_id.clone();

        index.accounts.retain(|item| item.id != existing_id);
        index.accounts.push(CodexAccountSummary {
            id: existing_id.clone(),
            email: email.clone(),
            plan_type: plan_type.clone(),
            subscription_active_until: subscription_active_until.clone(),
            created_at: acc.created_at,
            last_used: acc.last_used,
        });
        acc
    };

    // OAuth 成功已经替换了当前账号的凭据链；此前由旧客户端页面留下的
    // login_required 只代表历史观测结果，不能继续污染这次授权后的状态。
    // 这里不能只依赖 reauth_target：用户从 OAuth 入口重新授权时可能没有
    // 携带旧卡片 ID，但仍然会复用同一个账号记录。

    // 远端 API 鉴权拒绝描述的是旧 access_token。OAuth 已换入新凭据后继续
    // 保留它，会让 sidecar 账号池错误地把新凭据当成仍被远端拒绝。
    // 普通额度、限流和网络错误仍由额度状态独立保留和刷新。
    if account_has_remote_api_auth_rejection(&account) {
        account.quota_error = None;
    }

    if let Some(proxy) = selected_proxy {
        account.egress_proxy_url = Some(proxy);
        account.egress_proxy_disabled = false;
        account.egress_proxy_client_defaults = false;
    }

    // Save the replacement before removing an existing duplicate.
    save_account_from_user_action_unlocked(&mut account)?;

    if has_reauth_target && generated_id != account.id {
        let removed_duplicate = index.accounts.iter().any(|item| item.id == generated_id);
        if removed_duplicate {
            index.accounts.retain(|item| item.id != generated_id);
            if index.current_account_id.as_deref() == Some(generated_id.as_str()) {
                index.current_account_id = Some(account.id.clone());
            }
            if let Err(err) = delete_account_file_unlocked(&generated_id) {
                logger::log_warn(&format!(
                    "清理 Codex 重新授权重复账号详情失败: duplicate_id={}, target_id={}, error={}",
                    generated_id, account.id, err
                ));
            } else {
                logger::log_info(&format!(
                    "已清理 Codex 重新授权重复账号: duplicate_id={}, target_id={}",
                    generated_id, account.id
                ));
            }
        }
    }

    // 更新索引中的摘要信息
    if let Some(summary) = index.accounts.iter_mut().find(|a| a.id == account.id) {
        summary.email = account.email.clone();
        summary.plan_type = account.plan_type.clone();
        summary.subscription_active_until = account.subscription_active_until.clone();
        summary.last_used = account.last_used;
    } else {
        index.accounts.push(CodexAccountSummary {
            id: account.id.clone(),
            email: account.email.clone(),
            plan_type: account.plan_type.clone(),
            subscription_active_until: account.subscription_active_until.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        });
    }

    save_account_index(&index)?;

    logger::log_info(&format!(
        "Codex 账号已保存: email={}, account_id={:?}, organization_id={:?}",
        email, account_id, organization_id
    ));

    crate::modules::codex_auth_diagnostic::log_event(
        if has_reauth_target {
            "reauth_upsert_saved"
        } else {
            "oauth_account_upsert_saved"
        },
        serde_json::json!({
            "account_id": account.id,
            "email": account.email,
            "account_id_claim": account.account_id,
            "organization_id": account.organization_id,
            "token_generation": account.token_generation,
            "tokens": crate::modules::codex_auth_diagnostic::tokens_summary(&account.tokens),
            "requires_reauth": account.requires_reauth,
        }),
    );

    Ok(account)
}

#[cfg(test)]
#[test]
fn codex_reauth_checks_known_workspace_fields_and_prefers_saved_claims() {
    let mut target = CodexAccount::new(
        "legacy".into(),
        "member@example.test".into(),
        CodexTokens {
            id_token: String::new(),
            access_token: String::new(),
            refresh_token: None,
        },
    );
    let conflicts = |target: &CodexAccount| {
        oauth_reauth_workspace_conflicts(target, Some("workspace"), Some("org"))
    };
    assert!(!conflicts(&target));
    target.organization_id = Some("other-org".into());
    assert!(conflicts(&target));
    target.organization_id = None;
    target.account_id = Some("cached".into());
    let payload = URL_SAFE_NO_PAD.encode(br#"{"email":"member@example.test"}"#);
    target.tokens.id_token = format!("header.{payload}.signature");
    assert!(conflicts(&target));
    let payload = URL_SAFE_NO_PAD
        .encode(br#"{"https://api.openai.com/auth":{"chatgpt_account_id":"workspace"}}"#);
    target.tokens.access_token = format!("header.{payload}.signature");
    assert!(!conflicts(&target));
}

#[cfg(test)]
#[test]
fn codex_reauth_rejects_another_workspace_before_writing_either_account() {
    // Keep the on-disk store and its environment overrides private to this test.
    const CHILD: &str = "COCKPIT_TEST_CODEX_REAUTH_DIR";
    let Some(root) = std::env::var_os(CHILD) else {
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child.creation_flags(0x08000000);
        }
        let output = child
            .arg("codex_reauth_rejects_another_workspace_before_writing_either_account")
            .env(CHILD, dir.path())
            .env("COCKPIT_TOOLS_TEST_DATA_DIR", dir.path())
            .env("COCKPIT_TOOLS_DATA_DIR", dir.path())
            .env("CODEX_HOME", dir.path().join("profile"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };
    assert_eq!(account::get_data_dir().unwrap(), PathBuf::from(root));
    let tokens = |workspace: &str, refresh: &str| {
        let payload = serde_json::json!({
            "email": "member@example.test",
            "https://api.openai.com/auth": {
                "chatgpt_user_id": "same-user",
                "chatgpt_account_id": workspace,
                "chatgpt_plan_type": "team"
            }
        });
        let token = format!(
            "header.{}.signature",
            URL_SAFE_NO_PAD.encode(payload.to_string())
        );
        CodexTokens {
            id_token: token.clone(),
            access_token: token,
            refresh_token: Some(refresh.into()),
        }
    };
    let a = upsert_account(tokens("workspace-a", "first")).unwrap();
    let b = upsert_account(tokens("workspace-b", "second")).unwrap();
    assert_ne!(a.id, b.id);
    let mut index = load_account_index_checked().unwrap();
    index.current_account_id = Some(b.id.clone());
    save_account_index(&index).unwrap();
    let snapshot = || {
        let details = |id: &str| fs::read(get_accounts_dir().join(format!("{id}.json"))).unwrap();
        (
            serde_json::to_value(load_account_index_checked().unwrap()).unwrap(),
            details(&a.id),
            details(&b.id),
        )
    };
    let before = snapshot();
    let result = upsert_account_for_reauth(tokens("workspace-b", "wrong-target"), &a.id);
    assert!(result.is_err_and(|err| err.starts_with("CODEX_OAUTH_RESTART_REQUIRED: ")));
    assert_eq!(snapshot(), before);

    let updated = upsert_account(tokens("workspace-b", "new-b")).unwrap();
    assert_eq!(updated.id, b.id);
    assert_eq!(
        load_account(&a.id).unwrap().tokens.refresh_token,
        a.tokens.refresh_token
    );
    let retry = upsert_account_for_reauth(tokens("workspace-a", "new-a"), &a.id).unwrap();
    assert_eq!(retry.id, a.id);
    assert_eq!(
        load_account(&b.id).unwrap().tokens.refresh_token.as_deref(),
        Some("new-b")
    );
}

/// 更新索引中账号的 plan_type（供配额刷新时同步订阅标识）
pub fn update_account_plan_type_in_index(
    account_id: &str,
    plan_type: &Option<String>,
    subscription_active_until: &Option<String>,
) -> Result<(), String> {
    let mut index = load_account_index();
    if let Some(summary) = index.accounts.iter_mut().find(|a| a.id == account_id) {
        summary.plan_type = plan_type.clone();
        summary.subscription_active_until = subscription_active_until.clone();
        save_account_index(&index)?;
    }
    Ok(())
}

/// 删除账号
pub fn remove_account(account_id: &str) -> Result<(), String> {
    remove_accounts(&[account_id.to_string()])
}

/// 批量删除账号
pub fn remove_accounts(account_ids: &[String]) -> Result<(), String> {
    let remove_ids: HashSet<String> = account_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect();
    if remove_ids.is_empty() {
        return Ok(());
    }

    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "Codex 账号写入锁已损坏".to_string())?;

    let mut index = load_account_index_checked()?;
    // Stage every recoverable snapshot before deleting any account. A failed
    // read/encryption/write leaves the original account available.
    let mut generations = HashMap::new();
    let mut acp_ids = HashSet::new();
    for account_id in &remove_ids {
        validate_recycle_account_id(account_id)?;
        if let Some(account) = load_account_with_summary(account_id, None)? {
            if acp_source(&account).is_some() {
                acp_ids.insert(account.id.clone());
            }
            archive_codex_account(&account)?;
            generations.insert(account_id.clone(), account.token_generation);
        }
    }
    for account_id in &remove_ids {
        let account_generation = generations.get(account_id).copied().unwrap_or(0);
        let previous_generation = read_account_tombstone(account_id)
            .map(|tombstone| tombstone.generation)
            .unwrap_or(0);
        write_account_tombstone(
            account_id,
            true,
            account_generation.max(previous_generation),
            String::new(),
        )?;
    }
    index.accounts.retain(|row| !remove_ids.contains(&row.id));
    if index
        .current_account_id
        .as_ref()
        .is_some_and(|id| remove_ids.contains(id))
    {
        index.current_account_id = None;
    }
    save_account_index(&index)?;

    let deleted_account_ids = remove_ids.iter().cloned().collect::<Vec<_>>();
    for account_id in remove_ids {
        delete_account_file_unlocked(&account_id)?;
    }
    drop(_guard);
    if !acp_ids.is_empty() {
        match crate::modules::codex_instance::detach_deleted_acp_accounts(&acp_ids) {
            Ok(detached) => crate::modules::codex_local_access::release_detached_acp_gateways(detached),
            Err(error) => logger::log_warn(&format!("ACP instance detach: {error}")),
        }
    }
    for id in &deleted_account_ids {
        crate::modules::codex_device_restrictions::retire_account(id);
    }
    // 账号删除后，引用它的混合模型路由必须自动关闭（渠道配置保留），
    // 否则后台监控会反复尝试恢复失败的网关，并弹出与删除账号无关的报错。
    match crate::modules::codex_instance::disable_model_routing_for_deleted_accounts(
        &deleted_account_ids,
    ) {
        Ok(affected) if !affected.is_empty() => {
            logger::log_info(&format!(
                "[Codex Account] 已自动关闭引用被删除账号的混合模型路由: instances={}",
                affected.join(", ")
            ));
            tauri::async_runtime::spawn(async move {
                for instance_id in affected {
                    let Ok(profile_dir) =
                        crate::modules::codex_instance::profile_dir_for_instance(&instance_id)
                    else {
                        continue;
                    };
                    if let Err(error) =
                        crate::modules::codex_local_access::release_instance_gateway_for_profile(
                            &profile_dir,
                        )
                        .await
                    {
                        logger::log_warn(&format!(
                            "[Codex Account] 关闭混合模型路由后释放实例网关失败: instance={}, error={}",
                            instance_id, error
                        ));
                    }
                }
            });
        }
        Ok(_) => {}
        Err(error) => logger::log_warn(&format!(
            "[Codex Account] 关闭引用被删除账号的混合模型路由失败: error={}",
            error
        )),
    }
    Ok(())
}
