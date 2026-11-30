use crate::models::Account;
use crate::modules::{
    self, antigravity_credential, antigravity_legacy_instance, instance, process,
};

#[cfg(target_os = "macos")]
#[path = "antigravity_shared_switch_hub.rs"]
mod hub;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwitchTarget {
    Desktop,
    Ide,
    Cli,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActiveSharedCredentialAccount {
    Unauthenticated,
    Account(String),
    Unresolved(String),
}

fn resolve_active_shared_credential_account_from(
    credential: Result<Option<antigravity_credential::AntigravitySystemCredential>, String>,
    accounts: Result<Vec<Account>, String>,
) -> ActiveSharedCredentialAccount {
    let credential = match credential {
        Ok(Some(credential)) => credential,
        Ok(None) => return ActiveSharedCredentialAccount::Unauthenticated,
        Err(error) => {
            return ActiveSharedCredentialAccount::Unresolved(format!(
                "无法读取当前客户端共享凭据: {error}"
            ));
        }
    };
    let accounts = match accounts {
        Ok(accounts) => accounts,
        Err(error) => {
            return ActiveSharedCredentialAccount::Unresolved(format!(
                "无法加载账号列表以确认回退出口代理: {error}"
            ));
        }
    };
    let mut matches: Vec<String> = accounts
        .into_iter()
        .filter(|account| account.token.refresh_token == credential.refresh_token)
        .map(|account| account.id)
        .collect();
    matches.sort();
    matches.dedup();
    match matches.len() {
        0 => ActiveSharedCredentialAccount::Unresolved(
            "当前客户端共享凭据未匹配到受管账号".to_string(),
        ),
        1 => ActiveSharedCredentialAccount::Account(matches.remove(0)),
        _ => ActiveSharedCredentialAccount::Unresolved(
            "当前客户端共享凭据匹配到多个账号，无法唯一确定回退出口代理".to_string(),
        ),
    }
}

pub(crate) fn resolve_active_shared_credential_account(
    target: SwitchTarget,
) -> ActiveSharedCredentialAccount {
    let credential = match target {
        SwitchTarget::Desktop => antigravity_credential::read_antigravity_desktop_credential(),
        SwitchTarget::Ide | SwitchTarget::Cli => {
            antigravity_credential::read_antigravity_system_credential()
        }
    };
    resolve_active_shared_credential_account_from(credential, modules::account::list_accounts())
}

pub(crate) async fn resolve_shared_rollback_egress_proxy_url(
    target: SwitchTarget,
    target_account_id: &str,
    target_egress_proxy_url: &Option<String>,
) -> Result<Option<String>, String> {
    let active =
        tokio::task::spawn_blocking(move || resolve_active_shared_credential_account(target))
            .await
            .map_err(|error| error.to_string())?;
    match active {
        ActiveSharedCredentialAccount::Unauthenticated => Ok(None),
        ActiveSharedCredentialAccount::Account(prev_id) if prev_id == target_account_id => {
            Ok(target_egress_proxy_url.clone())
        }
        ActiveSharedCredentialAccount::Account(prev_id) => {
            modules::antigravity_proxy::launch_url(&prev_id).await
        }
        ActiveSharedCredentialAccount::Unresolved(reason) => Err(reason),
    }
}

pub(crate) fn needs_rollback_egress_proxy(target: SwitchTarget, launch: bool) -> bool {
    let (open_desktop, open_ide) = clients_to_open(target, launch);
    open_desktop || open_ide
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SharedSwitchEffectiveProfile {
    target_dir: String,
    snapshot_profile: String,
}

fn resolve_shared_switch_effective_profile(
    default_dir: &str,
    extra_args: &[String],
) -> SharedSwitchEffectiveProfile {
    match process::effective_antigravity_user_data_dir("", extra_args, false) {
        Some(override_dir) if !override_dir.trim().is_empty() => SharedSwitchEffectiveProfile {
            target_dir: override_dir.to_owned(),
            snapshot_profile: override_dir.to_owned(),
        },
        _ => SharedSwitchEffectiveProfile {
            target_dir: default_dir.to_owned(),
            snapshot_profile: String::new(),
        },
    }
}

pub(crate) fn switch(
    account: &Account,
    target: SwitchTarget,
    launch: bool,
    ide_is_shared: bool,
    egress_proxy_url: Option<&str>,
) -> Result<(Account, Option<String>), String> {
    switch_with_rollback_proxy(
        account,
        target,
        launch,
        ide_is_shared,
        egress_proxy_url,
        Ok(None),
    )
}

pub(crate) fn switch_with_rollback_proxy(
    account: &Account,
    target: SwitchTarget,
    launch: bool,
    ide_is_shared: bool,
    egress_proxy_url: Option<&str>,
    rollback_egress_proxy_url: Result<Option<&str>, &str>,
) -> Result<(Account, Option<String>), String> {
    let desktop_is_shared = target == SwitchTarget::Desktop
        || matches!(
            antigravity_legacy_instance::resolve_auth_mode(),
            antigravity_legacy_instance::AntigravityDesktopAuthMode::SystemCredential
        );
    let desktop = desktop_is_shared
        .then(antigravity_legacy_instance::load_default_settings)
        .transpose()?;
    let ide = ide_is_shared
        .then(instance::load_default_settings)
        .transpose()?;
    let desktop_args = desktop
        .as_ref()
        .map(|settings| process::parse_extra_args(&settings.extra_args))
        .unwrap_or_default();
    let ide_args = ide
        .as_ref()
        .map(|settings| process::parse_extra_args(&settings.extra_args))
        .unwrap_or_default();
    let (open_desktop, open_ide) = clients_to_open(target, launch);
    let desktop_default_dir = open_desktop
        .then(modules::antigravity_paths::legacy_default_user_data_dir)
        .transpose()?
        .map(|dir| dir.to_string_lossy().into_owned());
    let ide_default_dir = open_ide
        .then(instance::get_default_user_data_dir)
        .transpose()?
        .map(|dir| dir.to_string_lossy().into_owned());
    let desktop_profile = desktop_default_dir
        .as_deref()
        .map(|default_dir| resolve_shared_switch_effective_profile(default_dir, &desktop_args));
    let ide_profile = ide_default_dir
        .as_deref()
        .map(|default_dir| resolve_shared_switch_effective_profile(default_dir, &ide_args));
    let desktop_pid = desktop
        .as_ref()
        .filter(|_| open_desktop)
        .and_then(|settings| {
            process::resolve_antigravity_legacy_pid(
                settings.last_pid,
                desktop_profile.as_ref().map(|p| p.target_dir.as_str()),
            )
        });
    let ide_pid = ide
        .as_ref()
        .filter(|_| open_ide)
        .and_then(|settings| {
            process::resolve_antigravity_pid(
                settings.last_pid,
                ide_profile.as_ref().map(|p| p.target_dir.as_str()),
            )
        });

    let desktop_snapshot_profile = desktop_profile
        .as_ref()
        .map(|p| p.snapshot_profile.as_str())
        .unwrap_or("");
    let ide_snapshot_profile = ide_profile
        .as_ref()
        .map(|p| p.snapshot_profile.as_str())
        .unwrap_or("");
    let desktop_preserved = desktop_pid
        .map(|pid| {
            process::snapshot_antigravity_restart_debug_args(
                SwitchTarget::Desktop,
                desktop_snapshot_profile,
                pid,
            )
        })
        .unwrap_or_default();
    let ide_preserved = ide_pid
        .map(|pid| {
            process::snapshot_antigravity_restart_debug_args(
                SwitchTarget::Ide,
                ide_snapshot_profile,
                pid,
            )
        })
        .unwrap_or_default();
    let desktop_prepared = if open_desktop {
        let merged = process::merge_preserved_debug_args_for_launch(
            SwitchTarget::Desktop,
            desktop_snapshot_profile,
            &desktop_args,
            &desktop_preserved,
            false,
        );
        Some(process::prepare_antigravity_launch(
            SwitchTarget::Desktop,
            "",
            &merged,
            egress_proxy_url,
            false,
        )?)
    } else {
        None
    };
    let desktop_rollback_prepared = if desktop_pid.is_some() {
        match (desktop_prepared.as_ref(), rollback_egress_proxy_url) {
            (Some(plan), Ok(url)) => plan.with_egress_proxy_url(url),
            (Some(_), Err(reason)) => Err(format!(
                "原账号出口代理不可用，已阻止降级重启: {reason}"
            )),
            (None, _) => Err("缺少已校验的 Antigravity 启动计划".to_string()),
        }
    } else {
        Err("未关闭 Antigravity，无需回退重启计划".to_string())
    };
    let ide_prepared = if open_ide {
        let merged = process::merge_preserved_debug_args_for_launch(
            SwitchTarget::Ide,
            ide_snapshot_profile,
            &ide_args,
            &ide_preserved,
            false,
        );
        Some(process::prepare_antigravity_launch(
            SwitchTarget::Ide,
            "",
            &merged,
            egress_proxy_url,
            false,
        )?)
    } else {
        None
    };
    let ide_rollback_prepared = if ide_pid.is_some() {
        match (ide_prepared.as_ref(), rollback_egress_proxy_url) {
            (Some(plan), Ok(url)) => plan.with_egress_proxy_url(url),
            (Some(_), Err(reason)) => Err(format!(
                "原账号出口代理不可用，已阻止降级重启: {reason}"
            )),
            (None, _) => Err("缺少已校验的 Antigravity IDE 启动计划".to_string()),
        }
    } else {
        Err("未关闭 Antigravity IDE，无需回退重启计划".to_string())
    };

    #[cfg(target_os = "macos")]
    let hubs = if open_desktop || open_ide {
        hub::snapshot(target)
    } else {
        Vec::new()
    };

    let mut desktop_closed = false;
    let mut ide_closed = false;
    let mut credential_stage = SharedSwitchCredentialStage::PreviousCredentialsIntact;
    #[cfg(target_os = "macos")]
    let mut stopped_hubs = Vec::new();
    let written = (|| {
        if desktop_pid.is_some() {
            let default_dir = match desktop_default_dir.as_deref() {
                Some(dir) => dir.to_owned(),
                None => modules::antigravity_paths::legacy_default_user_data_dir()?
                    .to_string_lossy()
                    .into_owned(),
            };
            let close_dir = desktop_profile
                .as_ref()
                .map(|p| p.target_dir.clone())
                .unwrap_or_else(|| default_dir.clone());
            process::close_antigravity_legacy_instances(
                std::slice::from_ref(&close_dir),
                &default_dir,
                20,
                process::AntigravityCloseMode::Restart,
            )?;
            desktop_closed = true;
            let _ = antigravity_legacy_instance::update_default_pid(None);
        }
        if ide_pid.is_some() {
            let close_dir = match ide_profile.as_ref().map(|p| p.target_dir.as_str()) {
                Some(dir) => dir.to_owned(),
                None => match ide_default_dir.as_deref() {
                    Some(dir) => dir.to_owned(),
                    None => instance::get_default_user_data_dir()?
                        .to_string_lossy()
                        .into_owned(),
                },
            };
            process::close_antigravity_instances(
                &[close_dir],
                20,
                process::AntigravityCloseMode::Restart,
            )?;
            ide_closed = true;
            let _ = instance::update_default_pid(None);
        }
        #[cfg(target_os = "macos")]
        for candidate in hubs {
            if hub::stop(&candidate)? {
                stopped_hubs.push(candidate);
            }
        }
        let write_result = match target {
            SwitchTarget::Cli => {
                antigravity_credential::write_antigravity_cli_switch_credentials(account)
            }
            _ => antigravity_credential::write_antigravity_desktop_switch_credentials(account),
        };
        credential_stage = classify_shared_switch_credential_stage(&write_result);
        write_result
    })();
    #[cfg(target_os = "macos")]
    let hub_error = hub::restart(stopped_hubs).err();
    #[cfg(not(target_os = "macos"))]
    let hub_error: Option<String> = None;
    let switched =
        written.and_then(|()| commit_shared_switch(&account.id, desktop_is_shared, ide_is_shared));

    let desktop_error = if desktop_closed || (open_desktop && switched.is_ok()) {
        select_shared_switch_restart_plan(
            desktop_prepared.as_ref(),
            desktop_rollback_prepared.as_ref(),
            credential_stage,
            "缺少已校验的 Antigravity 启动计划",
        )
        .and_then(process::start_antigravity_prepared)
        .and_then(|pid| antigravity_legacy_instance::update_default_pid(Some(pid)).map(|_| ()))
        .err()
    } else {
        None
    };
    let ide_error = if ide_closed || (open_ide && switched.is_ok()) {
        select_shared_switch_restart_plan(
            ide_prepared.as_ref(),
            ide_rollback_prepared.as_ref(),
            credential_stage,
            "缺少已校验的 Antigravity IDE 启动计划",
        )
        .and_then(process::start_antigravity_prepared)
        .and_then(|pid| instance::update_default_pid(Some(pid)).map(|_| ()))
        .err()
    } else {
        None
    };
    let errors: Vec<_> = [hub_error, desktop_error, ide_error]
        .into_iter()
        .flatten()
        .collect();
    let launch_error = (!errors.is_empty()).then(|| errors.join("\n"));
    if let (Err(_), Some(error)) = (&switched, &launch_error) {
        modules::logger::log_warn(&format!("[Antigravity] 恢复客户端失败: {error}"));
    }
    Ok((switched?, launch_error))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SharedSwitchCredentialStage {
    PreviousCredentialsIntact,
    TargetCredentialsWritten,
}

fn classify_shared_switch_credential_stage(
    write_result: &Result<(), String>,
) -> SharedSwitchCredentialStage {
    match write_result {
        Ok(()) => SharedSwitchCredentialStage::TargetCredentialsWritten,
        Err(error)
            if error.starts_with("系统凭据已写入，")
                || error.starts_with("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED:") =>
        {
            SharedSwitchCredentialStage::TargetCredentialsWritten
        }
        Err(_) => SharedSwitchCredentialStage::PreviousCredentialsIntact,
    }
}

fn select_shared_switch_restart_plan<'a, T>(
    target: Option<&'a T>,
    rollback: Result<&'a T, &'a String>,
    stage: SharedSwitchCredentialStage,
    missing_target_error: &str,
) -> Result<&'a T, String> {
    match stage {
        SharedSwitchCredentialStage::TargetCredentialsWritten => {
            target.ok_or_else(|| missing_target_error.to_string())
        }
        SharedSwitchCredentialStage::PreviousCredentialsIntact => {
            rollback.map_err(|error| error.clone())
        }
    }
}

fn commit_shared_switch(
    account_id: &str,
    desktop_is_shared: bool,
    ide_is_shared: bool,
) -> Result<Account, String> {
    let result = (|| {
        let account = modules::account::commit_switched_account(account_id)?;
        let binding = Some(Some(account.id.clone()));
        let desktop = desktop_is_shared
            .then(|| {
                antigravity_legacy_instance::update_default_settings(
                    binding.clone(),
                    None,
                    Some(false),
                )
            })
            .transpose();
        let ide = ide_is_shared
            .then(|| instance::update_default_settings(binding, None, Some(false)))
            .transpose();
        desktop?;
        ide?;
        Ok::<_, String>(account)
    })();
    result.map_err(|error| format!("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: {error}"))
}

fn clients_to_open(target: SwitchTarget, launch: bool) -> (bool, bool) {
    (
        launch && target == SwitchTarget::Desktop,
        launch && target == SwitchTarget::Ide,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_switch_opens_only_the_selected_client() {
        assert_eq!(clients_to_open(SwitchTarget::Ide, true), (false, true));
        assert_eq!(clients_to_open(SwitchTarget::Desktop, true), (true, false));
        assert_eq!(clients_to_open(SwitchTarget::Ide, false), (false, false));
        assert_eq!(
            clients_to_open(SwitchTarget::Desktop, false),
            (false, false)
        );
        assert_eq!(clients_to_open(SwitchTarget::Cli, true), (false, false));
    }

    #[test]
    fn failed_shared_switch_restarts_closed_clients_with_rollback_proxy_plan() {
        let target_plan = "http://target-account-proxy:8080";
        let rollback_plan = "http://previous-account-proxy:8080";
        let broken_rollback = "原账号出口代理不可用，已阻止降级重启: missing proxy".to_string();

        // Pre-write credential check failure keeps old credentials -> use rollback plan.
        let pre_write_stage = classify_shared_switch_credential_stage(&Err(
            "ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE".to_string(),
        ));
        assert_eq!(
            pre_write_stage,
            SharedSwitchCredentialStage::PreviousCredentialsIntact
        );
        assert_eq!(
            select_shared_switch_restart_plan(
                Some(&target_plan),
                Ok(&rollback_plan),
                pre_write_stage,
                "missing"
            ),
            Ok(&rollback_plan)
        );
        // Broken previous-account proxy must refuse downgraded restart rather than falling back to direct/global.
        assert_eq!(
            select_shared_switch_restart_plan(
                Some(&target_plan),
                Err(&broken_rollback),
                pre_write_stage,
                "missing"
            ),
            Err(broken_rollback.clone())
        );

        // Once system credentials are written (even if fallback sync or commit_shared_switch fails),
        // closed clients will read the new account and must restart with the target account's proxy.
        for written_result in [
            Ok(()),
            Err("系统凭据已写入，但同步 Antigravity 桌面回退凭据失败，请重试切号: io".to_string()),
            Err("ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED: agy: disk full".to_string()),
        ] {
            let stage = classify_shared_switch_credential_stage(&written_result);
            assert_eq!(stage, SharedSwitchCredentialStage::TargetCredentialsWritten);
            assert_eq!(
                select_shared_switch_restart_plan(
                    Some(&target_plan),
                    Ok(&rollback_plan),
                    stage,
                    "missing"
                ),
                Ok(&target_plan)
            );
        }
    }

    #[test]
    fn shared_rollback_account_follows_active_system_credential_not_global_index() {
        let make_account = |id: &str, refresh_token: &str| {
            let mut account = Account::new(
                id.to_string(),
                format!("{id}@example.com"),
                crate::models::TokenData::new(
                    format!("access-{id}"),
                    refresh_token.to_string(),
                    3600,
                    Some(format!("{id}@example.com")),
                    None,
                    None,
                ),
            );
            account.id = id.to_string();
            account
        };
        let make_cred = |refresh_token: &str| antigravity_credential::AntigravitySystemCredential {
            access_token: Some("access".to_string()),
            refresh_token: refresh_token.to_string(),
            token_type: Some("Bearer".to_string()),
            expiry: None,
            auth_method: None,
        };
        let accounts = vec![
            make_account("acct-a", "rt-a"),
            make_account("acct-b", "rt-b"),
            make_account("acct-c", "rt-c"),
        ];

        // Even if Cockpit's global index points to acct-a (or is empty), rollback must follow
        // the credential actually on disk (acct-b).
        assert_eq!(
            resolve_active_shared_credential_account_from(
                Ok(Some(make_cred("rt-b"))),
                Ok(accounts.clone()),
            ),
            ActiveSharedCredentialAccount::Account("acct-b".to_string())
        );

        // No credential on disk -> unauthenticated (global/direct rollback allowed).
        assert_eq!(
            resolve_active_shared_credential_account_from(Ok(None), Ok(accounts.clone())),
            ActiveSharedCredentialAccount::Unauthenticated
        );

        // Unknown/unmanaged credential or read error -> fail closed on rollback.
        assert!(matches!(
            resolve_active_shared_credential_account_from(
                Ok(Some(make_cred("rt-external"))),
                Ok(accounts.clone()),
            ),
            ActiveSharedCredentialAccount::Unresolved(_)
        ));
        assert!(matches!(
            resolve_active_shared_credential_account_from(
                Err("keychain locked".to_string()),
                Ok(accounts),
            ),
            ActiveSharedCredentialAccount::Unresolved(_)
        ));
    }

    #[test]
    fn switch_only_and_cli_skip_rollback_proxy_lookup_and_shared_profile_honors_override() {
        assert!(!needs_rollback_egress_proxy(SwitchTarget::Desktop, false));
        assert!(!needs_rollback_egress_proxy(SwitchTarget::Ide, false));
        assert!(!needs_rollback_egress_proxy(SwitchTarget::Cli, false));
        assert!(!needs_rollback_egress_proxy(SwitchTarget::Cli, true));
        assert!(needs_rollback_egress_proxy(SwitchTarget::Desktop, true));
        assert!(needs_rollback_egress_proxy(SwitchTarget::Ide, true));

        let (default_dir, override_dir) = if cfg!(windows) {
            (r"C:\Users\demo\AppData\Roaming\Antigravity", r"C:\profiles\CustomDesktop")
        } else {
            ("/home/demo/.config/Antigravity", "/profiles/CustomDesktop")
        };
        let extra = vec![format!("--user-data-dir={override_dir}")];
        assert_eq!(
            resolve_shared_switch_effective_profile(default_dir, &extra),
            SharedSwitchEffectiveProfile {
                target_dir: override_dir.to_string(),
                snapshot_profile: override_dir.to_string(),
            }
        );
        assert_eq!(
            resolve_shared_switch_effective_profile(default_dir, &[]),
            SharedSwitchEffectiveProfile {
                target_dir: default_dir.to_string(),
                snapshot_profile: String::new(),
            }
        );
    }
}
