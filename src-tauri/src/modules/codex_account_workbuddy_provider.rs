// Codex 账号模块：将 WorkBuddy 账号以引用方式接入 Native ACP Gateway。
// 只保存 WorkBuddy 账号 ID，不把 access token/refresh token 写入 Codex 账号或 auth.json。

pub(crate) const WORKBUDDY_ACP_PROVIDER_KIND: &str = "workbuddy_acp";
pub(crate) const WORKBUDDY_ACP_BASE_URL: &str = "workbuddy-acp://native";
pub(crate) const WORKBUDDY_PROVIDER_MODEL_CATALOG: &[&str] = &["workbuddy-default"];
pub(crate) fn acp_source(
    account: &CodexAccount,
) -> Option<(crate::modules::codex_local_access::AcpLaunchPlatform, &str)> {
    use crate::modules::codex_local_access::AcpLaunchPlatform;
    let platform = match account.api_credential_kind.as_deref()? {
        WORKBUDDY_ACP_PROVIDER_KIND => AcpLaunchPlatform::Workbuddy,
        "antigravity_acp" => AcpLaunchPlatform::Antigravity,
        _ => return None,
    };
    let source = account.api_credential_ref.as_deref()?.trim();
    (account.is_api_key_auth() && !source.is_empty()).then_some((platform, source))
}

pub(crate) fn is_workbuddy_upstream_provider(account: &CodexAccount) -> bool {
    account.is_api_key_auth()
        && account.api_credential_kind.as_deref() == Some(WORKBUDDY_ACP_PROVIDER_KIND)
        && account
            .api_credential_ref
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
}

pub(crate) fn workbuddy_upstream_account(
    account: &CodexAccount,
) -> Option<crate::models::workbuddy::WorkbuddyAccount> {
    let id = account.api_credential_ref.as_deref()?.trim();
    (!id.is_empty())
        .then(|| crate::modules::workbuddy_account::load_account(id))
        .flatten()
}

pub(crate) fn workbuddy_provider_model_catalog() -> Vec<String> {
    WORKBUDDY_PROVIDER_MODEL_CATALOG
        .iter()
        .map(|model| (*model).to_string())
        .collect()
}

pub(crate) fn upsert_acp_account(
    platform: crate::modules::codex_local_access::AcpLaunchPlatform,
    source_id: &str,
    models: Vec<crate::models::codex_local_access::AcpPoolModel>,
    draft: Option<(String, crate::models::codex_local_access::AcpLaunchSettings)>,
) -> Result<CodexAccount, String> {
    use crate::modules::codex_local_access::AcpLaunchPlatform;
    let _binding = if matches!(platform, AcpLaunchPlatform::Workbuddy) {
        Some(crate::modules::provider_identity::binding_writes(
            &crate::modules::account::get_data_dir()?, ["workbuddy"],
        )?)
    } else {
        None
    };
    let (email, label, plan, scope) = match platform {
        AcpLaunchPlatform::Workbuddy => {
            let source = crate::modules::workbuddy_account::load_account(source_id)
                .filter(|a| a.id == source_id)
                .ok_or("WORKBUDDY_DELEGATE_SOURCE_UNAVAILABLE")?;
            let scope = workbuddy_model_catalog_scope(&source);
            let plan = crate::modules::t3code_provider_bindings::extensions::workbuddy_plan(&source, false)
                .map(str::to_owned);
            (source.email, source.nickname, plan, Some(scope))
        }
        AcpLaunchPlatform::Antigravity => {
            let source = crate::modules::account::load_account(source_id)
                .map_err(|_| "ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE")?;
            (
                source.email,
                source.name,
                crate::modules::t3code_provider_bindings::antigravity_plan(source.quota.as_ref()).map(str::to_owned),
                None,
            )
        }
    };
    let id = platform.account_id(source_id);
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "CODEX_ACCOUNT_WRITE_LOCK")?;
    let existing = load_account_with_unprojected_catalog(&id, None)?;
    if existing
        .as_ref()
        .is_some_and(|item| acp_source(item) != Some((platform, source_id)))
    {
        return Err("ACP_LAUNCH_PROFILE_OUTDATED".into());
    }
    let kind = platform.kind();
    let mut account = existing.unwrap_or_else(|| {
        CodexAccount::new_api_key(
            id,
            email.clone(),
            String::new(),
            CodexApiProviderMode::Custom,
            Some(format!("{}-acp://native", platform.slug())),
            Some(kind.into()),
            Some(platform.name().into()),
            vec![],
        )
    });
    account.email = email;
    account.openai_api_key = None;
    account.account_name = label
        .filter(|label| !label.trim().is_empty())
        .or_else(|| Some(account.email.clone()));
    account.api_credential_ref = Some(source_id.into());
    account.api_credential_kind = Some(kind.into());
    account.api_auth_scheme = Some(kind.into());
    account.api_wire_api = Some("responses".into());
    account.api_instance_access_mode = Some("gateway".into());
    account.plan_type = plan.filter(|plan| !plan.is_empty());
    if account.workbuddy_model_catalog_scope != scope {
        account.acp_models.clear();
        account.api_model_catalog.clear();
    }
    account.workbuddy_model_catalog_scope = scope;
    if !models.is_empty() {
        account.api_model_catalog = models
            .iter()
            .map(|m| format!("{}/{}", platform.slug(), m.id))
            .collect();
        account.api_supports_vision = models.iter().any(|m| m.supports_images);
        account.acp_models = models;
    }
    if let Some((key, settings)) = draft {
        if key == "default" {
            account.bound_oauth_account_id = settings.oauth_account_id.clone();
            account.api_image_generation_account_ids = settings.image_account_ids.clone();
            account.api_image_generation_account_models = settings.image_account_models.clone();
        }
        account.acp_launch_settings.insert(key, settings);
    }
    account.update_last_used();
    save_account_from_user_action_unlocked(&mut account)?;

    let mut index = load_account_index();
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
    Ok(account)
}

pub(crate) fn workbuddy_model_catalog_scope(
    source: &crate::models::workbuddy::WorkbuddyAccount,
) -> String {
    use sha2::Digest;
    // Deliberately excludes tokens; token rotation alone does not change a
    // directory's identity/tenant scope. Lengths are framed by JSON encoding.
    let identity = serde_json::to_vec(&[
        Some(source.id.as_str()),
        source.uid.as_deref(),
        source
            .enterprise_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty()),
        source.domain.as_deref(),
    ])
    .expect("identity tuple is serializable");
    format!("{:x}", sha2::Sha256::digest(identity))
}

pub(crate) fn workbuddy_model_catalog_scope_matches(
    account: &CodexAccount,
    source: &crate::models::workbuddy::WorkbuddyAccount,
) -> bool {
    account
        .workbuddy_model_catalog_scope
        .as_deref()
        .is_none_or(|scope| scope == workbuddy_model_catalog_scope(source))
}

pub(crate) fn workbuddy_route_scope_matches(
    account: &CodexAccount,
    source: &crate::models::workbuddy::WorkbuddyAccount,
    selected_scope: Option<&str>,
) -> bool {
    workbuddy_model_catalog_scope_matches(account, source)
        && selected_scope.is_none_or(|scope| scope == workbuddy_model_catalog_scope(source))
}

/// A scoped cache must not advertise another tenant's models after a source
/// account is re-imported. This is a read projection, never a destructive save.
fn hide_stale_workbuddy_model_catalog(account: &mut CodexAccount) {
    if is_workbuddy_upstream_provider(account)
        && account.workbuddy_model_catalog_scope.is_some()
        && workbuddy_upstream_account(account)
            .is_none_or(|source| !workbuddy_model_catalog_scope_matches(account, &source))
    {
        account.acp_models.clear();
        account.api_model_catalog.clear();
        account.api_model_mappings.clear();
    }
}

pub(crate) fn load_workbuddy_catalog_refresh_account(id: &str) -> Result<CodexAccount, String> {
    load_account_with_unprojected_catalog(id, None)
        .ok()
        .flatten()
        .filter(|account| {
            is_workbuddy_upstream_provider(account)
                && account.api_base_url.as_deref() == Some(WORKBUDDY_ACP_BASE_URL)
        })
        .ok_or_else(|| "WORKBUDDY_MODEL_CATALOG_ACCOUNT_UNAVAILABLE".into())
}

/// Commit only the fetched directory, never an account snapshot from before the
/// network await. A concurrent relink, deletion or manual catalog edit wins.
pub(crate) fn save_workbuddy_provider_model_catalog(
    expected: &CodexAccount,
    source: &crate::models::workbuddy::WorkbuddyAccount,
    mut models: Vec<String>,
) -> Result<(), String> {
    if models.is_empty() {
        return Err("WORKBUDDY_MODEL_CATALOG_EMPTY".into());
    }
    if !models.iter().any(|model| model == "workbuddy-default") {
        models.push("workbuddy-default".into());
    }
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "WORKBUDDY_MODEL_CATALOG_SAVE_FAILED")?;
    let mut current = load_account_with_unprojected_catalog(&expected.id, None)?
        .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
    let source_id = expected
        .api_credential_ref
        .as_deref()
        .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
    crate::modules::workbuddy_account::with_locked_account(source_id, |latest| {
        let latest = latest.ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
        if !workbuddy_model_catalog_refresh_is_current(expected, &current, source, &latest) {
            return Err("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED".into());
        }
        let scope = workbuddy_model_catalog_scope(&latest);
        if current.workbuddy_model_catalog_scope.as_deref() == Some(&scope)
            && current.api_model_catalog == models
        {
            return Ok(());
        }
        if !workbuddy_model_catalog_scope_matches(&current, &latest) {
            current.api_model_mappings.clear();
        }
        current.api_model_catalog = models;
        current.workbuddy_model_catalog_scope = Some(scope);
        save_account_with_tombstone_guard(&current)
    })
}

fn workbuddy_model_catalog_refresh_is_current(
    expected: &CodexAccount,
    current: &CodexAccount,
    source: &crate::models::workbuddy::WorkbuddyAccount,
    latest: &crate::models::workbuddy::WorkbuddyAccount,
) -> bool {
    is_workbuddy_upstream_provider(current)
        && current.api_base_url.as_deref() == Some(WORKBUDDY_ACP_BASE_URL)
        && current.api_credential_ref == expected.api_credential_ref
        && current.token_generation == expected.token_generation
        && current.api_model_catalog == expected.api_model_catalog
        && current.workbuddy_model_catalog_scope == expected.workbuddy_model_catalog_scope
        && source.id == latest.id
        && source.access_token == latest.access_token
        && source.status == latest.status
        && source.expires_at == latest.expires_at
        && latest
            .expires_at
            .is_none_or(|at| at > chrono::Utc::now().timestamp_millis())
        && workbuddy_model_catalog_scope(source) == workbuddy_model_catalog_scope(latest)
}

#[cfg(test)]
mod workbuddy_provider_tests {
    use super::*;

    fn linked_account() -> CodexAccount {
        let mut account = CodexAccount::new_api_key(
            "workbuddy-client-fixture".into(),
            "fixture@example.invalid".into(),
            String::new(),
            CodexApiProviderMode::Custom,
            Some(WORKBUDDY_ACP_BASE_URL.into()),
            Some(WORKBUDDY_ACP_PROVIDER_KIND.into()),
            Some("WorkBuddy".into()),
            workbuddy_provider_model_catalog(),
        );
        account.openai_api_key = None;
        account.api_credential_kind = Some(WORKBUDDY_ACP_PROVIDER_KIND.into());
        account.api_credential_ref = Some("fixture-source".into());
        // Existing 1.5.1 links must work without being removed and re-added.
        account.plan_type = Some(COCKPIT_API_LOGIN_PLAN_TYPE.into());
        account
    }

    #[test]
    fn model_directory_refresh_rejects_stale_account_or_source_scope() {
        let expected = linked_account();
        let source = source_account();
        assert!(workbuddy_model_catalog_refresh_is_current(
            &expected, &expected, &source, &source
        ));
        let mut current = expected.clone();
        current.account_name = Some("Edited while fetching".into());
        assert!(workbuddy_model_catalog_refresh_is_current(
            &expected, &current, &source, &source
        ));
        current.api_model_catalog = vec!["manual-selection".into()];
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &current, &source, &source
        ));
        current = expected.clone();
        current.api_credential_ref = Some("another-source".into());
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &current, &source, &source
        ));
        current = expected.clone();
        current.token_generation += 1;
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &current, &source, &source
        ));
        let mut latest = source.clone();
        latest.enterprise_id = Some("enterprise-b".into());
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &expected, &source, &latest
        ));
        latest = source.clone();
        latest.access_token = "rotated-token".into();
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &expected, &source, &latest
        ));
        latest = source.clone();
        latest.uid = Some("different-user".into());
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &expected, &source, &latest
        ));
        latest = source.clone();
        latest.domain = Some("different-domain".into());
        assert!(!workbuddy_model_catalog_refresh_is_current(
            &expected, &expected, &source, &latest
        ));
    }

    #[test]
    fn workbuddy_route_scope_rejects_an_old_selection_after_tenant_refresh() {
        let mut account = linked_account();
        let mut source = source_account();
        let selected = workbuddy_model_catalog_scope(&source);
        account.workbuddy_model_catalog_scope = Some(selected.clone());

        source.access_token = "synthetic-rotated-token".into();
        source.enterprise_id = Some(" enterprise-a ".into());
        assert!(workbuddy_route_scope_matches(
            &account,
            &source,
            Some(&selected)
        ));

        source.enterprise_id = Some("enterprise-b".into());
        assert!(!workbuddy_model_catalog_scope_matches(&account, &source));
        let new_scope = workbuddy_model_catalog_scope(&source);
        account.workbuddy_model_catalog_scope = Some(new_scope.clone());
        assert!(!workbuddy_route_scope_matches(
            &account,
            &source,
            Some(&selected)
        ));
        assert!(workbuddy_route_scope_matches(
            &account,
            &source,
            Some(&new_scope)
        ));
    }

    fn source_account() -> crate::models::workbuddy::WorkbuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id": "fixture-source",
            "email": "fixture@example.invalid",
            "access_token": "synthetic-token",
            "enterprise_id": "enterprise-a",
            "uid": "uid-a",
            "created_at": 1,
            "last_used": 1,
        }))
        .unwrap()
    }
}
