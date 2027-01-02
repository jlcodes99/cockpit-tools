// Codex 保存稳定的 CLI 账号引用和模型目录，登录凭据由 CodeBuddy Code 独立管理。
pub(crate) const WORKBUDDY_ACP_PROVIDER_KIND: &str = "workbuddy_acp";
pub(crate) const WORKBUDDY_ACP_BASE_URL: &str = "workbuddy-acp://native";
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

pub(crate) fn upsert_acp_account(
    platform: crate::modules::codex_local_access::AcpLaunchPlatform,
    source_id: &str,
    models: Vec<crate::models::codex_local_access::AcpPoolModel>,
    draft: Option<(String, crate::models::codex_local_access::AcpLaunchSettings)>,
) -> Result<CodexAccount, String> {
    use crate::modules::codex_local_access::AcpLaunchPlatform;
    let _binding = if matches!(platform, AcpLaunchPlatform::Workbuddy) {
        Some(crate::modules::provider_identity::binding_writes(
            &crate::modules::account::get_data_dir()?,
            ["workbuddy"],
        )?)
    } else {
        None
    };
    let personal = (platform == AcpLaunchPlatform::Workbuddy)
        .then(|| crate::modules::codex_native_api::workbuddy_cli::accounts::personal(source_id))
        .flatten();
    let (email, label, plan, scope) = match (platform, personal) {
        (AcpLaunchPlatform::Workbuddy, Some(cli)) => {
            let scope = cli_catalog_scope(source_id, &cli.subject);
            (
                cli.email.clone(),
                Some(cli.email),
                cli.plan_type,
                Some(scope),
            )
        }
        (AcpLaunchPlatform::Workbuddy, None) => return Err("workbuddy_cli_login_required".into()),
        (AcpLaunchPlatform::Antigravity, _) => {
            let source = crate::modules::account::load_account(source_id)
                .map_err(|_| "ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE")?;
            (
                source.email,
                source.name,
                crate::modules::t3code_provider_bindings::antigravity_plan(source.quota.as_ref())
                    .map(str::to_owned),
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
        account.api_model_mappings.clear();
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

fn cli_catalog_scope(id: &str, subject: &str) -> String {
    use sha2::Digest;
    let identity = serde_json::json!(["codebuddy_cli", id, subject]);
    format!("{:x}", sha2::Sha256::digest(identity.to_string()))
}

fn current_workbuddy_scope(account: &CodexAccount) -> Option<String> {
    let id = account.api_credential_ref.as_deref()?;
    if let Some(cli) = crate::modules::codex_native_api::workbuddy_cli::accounts::personal(id) {
        return Some(cli_catalog_scope(id, &cli.subject));
    }
    None
}

pub(crate) fn save_cli_catalog(
    expected: &CodexAccount,
    models: Vec<crate::models::codex_local_access::AcpPoolModel>,
) -> Result<(), String> {
    let _guard = CODEX_ACCOUNT_MUTATION_LOCK
        .lock()
        .map_err(|_| "WORKBUDDY_MODEL_CATALOG_SAVE_FAILED")?;
    let mut current = load_account_with_unprojected_catalog(&expected.id, None)?
        .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
    if models.is_empty() || !cli_catalog_refresh_is_current(expected, &current) {
        return Err("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED".into());
    }
    let id = current
        .api_credential_ref
        .as_deref()
        .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
    let source = crate::modules::codex_native_api::workbuddy_cli::accounts::personal(id)
        .ok_or("WORKBUDDY_MODEL_CATALOG_ACCOUNT_CHANGED")?;
    let scope = cli_catalog_scope(id, &source.subject);
    if current.workbuddy_model_catalog_scope.as_deref() != Some(&scope) {
        current.api_model_mappings.clear();
    }
    current.workbuddy_model_catalog_scope = Some(scope);
    current.api_model_catalog = models
        .iter()
        .map(|m| format!("workbuddy/{}", m.id))
        .collect();
    current.api_supports_vision = models.iter().any(|m| m.supports_images);
    current.acp_models = models;
    save_account_with_tombstone_guard(&current)
}

/// A scoped cache must not advertise another tenant's models after a source
/// account is re-imported. This is a read projection, never a destructive save.
fn hide_stale_workbuddy_model_catalog(account: &mut CodexAccount) {
    if is_workbuddy_upstream_provider(account)
        && (account.workbuddy_model_catalog_scope.is_none()
            || current_workbuddy_scope(account) != account.workbuddy_model_catalog_scope)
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

// A label edit is unrelated to the request. A concurrent relink, manual
// catalog edit or replacement of the underlying source must win.
fn cli_catalog_refresh_is_current(expected: &CodexAccount, current: &CodexAccount) -> bool {
    is_workbuddy_upstream_provider(current)
        && current.api_base_url.as_deref() == Some(WORKBUDDY_ACP_BASE_URL)
        && current.api_credential_ref == expected.api_credential_ref
        && current.token_generation == expected.token_generation
        && current.api_model_catalog == expected.api_model_catalog
        && current.acp_models == expected.acp_models
        && current.workbuddy_model_catalog_scope == expected.workbuddy_model_catalog_scope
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
            vec!["workbuddy/fixture".into()],
        );
        account.openai_api_key = None;
        account.api_credential_kind = Some(WORKBUDDY_ACP_PROVIDER_KIND.into());
        account.api_credential_ref = Some("fixture-source".into());
        account.plan_type = Some(COCKPIT_API_LOGIN_PLAN_TYPE.into());
        account
    }

    #[test]
    fn model_directory_refresh_rejects_stale_account_or_source_scope() {
        let expected = linked_account();
        let mut current = expected.clone();
        current.account_name = Some("Edited while fetching".into());
        assert!(cli_catalog_refresh_is_current(&expected, &current));
        current.api_model_catalog.clear();
        assert!(!cli_catalog_refresh_is_current(&expected, &current));
        current = expected.clone();
        current.api_credential_ref = Some("another-source".into());
        assert!(!cli_catalog_refresh_is_current(&expected, &current));
        current = expected.clone();
        current.token_generation += 1;
        assert!(!cli_catalog_refresh_is_current(&expected, &current));
        current = expected.clone();
        current.workbuddy_model_catalog_scope = Some(cli_catalog_scope("fixture-source", "alice"));
        assert!(!cli_catalog_refresh_is_current(&expected, &current));
        assert_ne!(
            cli_catalog_scope("fixture-source", "alice"),
            cli_catalog_scope("fixture-source", "bob")
        );
    }

    #[test]
    fn workbuddy_old_catalogs_cannot_advertise_models_before_cli_login() {
        for scope in [None, Some("desktop".to_owned())] {
            let mut account = linked_account();
            account.workbuddy_model_catalog_scope = scope;
            hide_stale_workbuddy_model_catalog(&mut account);
            assert!(account.api_model_catalog.is_empty());
            assert_eq!(
                account.api_credential_ref.as_deref(),
                Some("fixture-source")
            );
        }
    }
}
