use super::{app, blocking, check_id, Failure};
use crate::commands::{t3code, t3code_instance};
use crate::models::t3code::T3CodeProviderWorkspaceView;
use crate::modules::t3code_provider_bindings::{self as bindings, extensions as providers};
use serde_json::{json, Value};

pub(super) async fn instances() -> Result<Value, Failure> {
    let instances = t3code_instance::t3code_list_instances()
        .await
        .map_err(Failure::host)?;
    Ok(json!(instances
        .into_iter()
        .map(|instance| json!({
            "id": instance.id, "name": instance.name, "running": instance.running,
            "boundAccountId": instance.bind_account_id, "isDefault": instance.is_default,
        }))
        .collect::<Vec<_>>()))
}

async fn workspace(instance_id: Option<String>) -> Result<T3CodeProviderWorkspaceView, Failure> {
    if let Some(id) = &instance_id {
        check_id(id)?;
    }
    blocking(move || bindings::get_provider_workspace(instance_id.as_deref())).await
}

pub(super) async fn list_providers(
    instance_id: Option<String>,
    driver: Option<&str>,
) -> Result<Value, Failure> {
    if let Some(driver) = driver {
        check_driver(driver)?;
    }
    let view = workspace(instance_id).await?;
    let drivers = [
        bindings::DRIVER_ANTIGRAVITY,
        bindings::DRIVER_CODEX,
        bindings::DRIVER_CLAUDE,
    ]
    .into_iter()
    .chain(providers::EXTENDED_ACCOUNT_PLATFORMS.iter().copied());
    let platforms = drivers.filter(|&candidate| driver.is_none_or(|driver| driver == candidate)).map(|driver| {
        let accounts = eligible_accounts(&view, driver).iter().map(|account| json!({
            "accountId": account.id, "email": account.email, "name": account.display_name,
            "plan": account.plan_badge, "isApiService": account.is_api_service,
            "quotaUpdatedAt": account.quota_updated_at, "windows": account.windows,
        })).collect::<Vec<_>>();
        let instances = view.provider_instances.iter().filter(|entry| entry.driver == driver)
            .map(|entry| json!({
                "id": entry.instance_id, "name": entry.display_name, "enabled": entry.enabled,
                "boundAccountId": entry.bound_account_id, "appliedLive": entry.binding_applied_live,
                "pendingDefaultState": entry.pending_default.as_ref().map(|pending| pending.state),
            })).collect::<Vec<_>>();
        json!({"driver": driver, "defaultProviderId": driver, "accounts": accounts, "instances": instances})
    }).collect::<Vec<_>>();
    Ok(
        json!({"t3InstanceId": view.t3_instance_id, "running": view.t3_running, "providers": platforms}),
    )
}

fn check_driver(driver: &str) -> Result<(), Failure> {
    if providers::t3_raw_driver_for_platform(driver).is_none() {
        return Err(Failure::new(
            "invalid_platform",
            "common.automation.invalidPlatform",
        ));
    }
    Ok(())
}

fn eligible_accounts<'a>(
    view: &'a T3CodeProviderWorkspaceView,
    driver: &str,
) -> &'a [crate::models::t3code::T3CodeBindableAccountView] {
    match driver {
        bindings::DRIVER_ANTIGRAVITY => &view.antigravity_accounts,
        bindings::DRIVER_CODEX => &view.codex_accounts,
        bindings::DRIVER_CLAUDE => &view.claude_accounts,
        _ => view
            .extra_accounts
            .get(driver)
            .map(Vec::as_slice)
            .unwrap_or_default(),
    }
}

pub(super) async fn switch_provider(
    instance_id: Option<String>,
    driver: String,
    provider_id: Option<String>,
    account_id: String,
) -> Result<Value, Failure> {
    check_id(&account_id)?;
    check_driver(&driver)?;
    let provider_id = provider_id.unwrap_or_else(|| driver.clone());
    check_id(&provider_id)?;
    let view = workspace(instance_id).await?;
    if !eligible_accounts(&view, &driver)
        .iter()
        .any(|account| account.id == account_id)
    {
        return Err(Failure::new(
            "account_not_found",
            "common.automation.accountNotFound",
        ));
    }
    let source = source_for_default_promotion(&view, &driver, &provider_id, &account_id)?;
    let instance_id = view.t3_instance_id.clone();
    let (effect, applied_live, restart_required, running) = match source {
        Some(source_id) => {
            let result = t3code::promote_t3code_provider_account(
                app()?,
                Some(instance_id.clone()),
                source_id.to_owned(),
                account_id.clone(),
            )
            .await
            .map_err(Failure::host)?;
            (
                "default_selection_queued",
                result.applied_live,
                result.restart_required,
                result.workspace.t3_running,
            )
        }
        None => {
            let result = t3code::switch_t3code_provider_instance_account(
                app()?,
                Some(instance_id.clone()),
                provider_id.clone(),
                driver.clone(),
                account_id.clone(),
            )
            .await
            .map_err(Failure::host)?;
            let effect = if result.applied_live {
                "provider_account_applied_live"
            } else {
                "provider_binding_saved"
            };
            (
                effect,
                result.applied_live,
                result.restart_required,
                result.workspace.t3_running,
            )
        }
    };
    Ok(json!({
        "t3InstanceId": instance_id, "driver": driver, "providerInstanceId": provider_id,
        "accountId": account_id, "effect": effect, "appliedLive": applied_live,
        "restartRequired": restart_required, "running": running,
    }))
}

fn source_for_default_promotion<'a>(
    view: &'a T3CodeProviderWorkspaceView,
    driver: &str,
    provider_id: &str,
    account_id: &str,
) -> Result<Option<&'a str>, Failure> {
    let target = view
        .provider_instances
        .iter()
        .find(|entry| entry.instance_id == provider_id);
    if provider_id == driver && target.is_none_or(|entry| entry.driver == driver) {
        if let Some(source) = view.provider_instances.iter().find(|entry| {
            entry.driver == driver
                && entry.instance_id != provider_id
                && entry.bound_account_id.as_deref() == Some(account_id)
        }) {
            return Ok(Some(&source.instance_id));
        }
    }
    if target.is_none_or(|entry| entry.driver != driver) {
        return Err(Failure::new(
            "provider_not_found",
            "t3code.providerWorkspace.switchTargetChanged",
        ));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_change_promotes_an_account_already_bound_to_the_same_driver() {
        let row = |id, driver, account| {
            json!({
                "instanceId": id, "driver": driver, "displayName": id, "enabled": true,
                "boundAccountId": account, "isBuiltinDefault": id == driver,
                "boundIsApiService": false, "windows": [],
            })
        };
        let view: T3CodeProviderWorkspaceView = serde_json::from_value(json!({
            "t3InstanceId": "__default__", "stateDir": "", "t3Running": true,
            "injectionConnected": true,
            "providerInstances": [
                row("antigravity", "antigravity", "old"),
                row("antigravity-other", "antigravity", "with-quota"),
                row("codex", "codex", "codex-account"),
            ],
            "codexAccounts": [], "antigravityAccounts": [], "claudeAccounts": [],
        }))
        .unwrap();
        assert_eq!(
            source_for_default_promotion(&view, "antigravity", "antigravity", "with-quota")
                .unwrap(),
            Some("antigravity-other")
        );
        assert_eq!(
            source_for_default_promotion(&view, "antigravity", "antigravity", "unassigned")
                .unwrap(),
            None
        );
        assert_eq!(
            source_for_default_promotion(&view, "antigravity", "antigravity-other", "with-quota")
                .unwrap(),
            None
        );
        assert_eq!(
            source_for_default_promotion(&view, "antigravity", "codex", "with-quota")
                .unwrap_err()
                .code,
            "provider_not_found"
        );
    }
}
