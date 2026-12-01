use std::collections::HashSet;

use tauri::Emitter;

use super::{start_named_instance, DesktopAccountUsage, DEFAULT_INSTANCE_ID};
use crate::models::{Account, InstanceProfile, InstanceStore};
use crate::modules::{self, antigravity_credential, antigravity_desktop_isolation, process};

static AUTO_SWITCH_BATCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) struct AutomaticSwitch {
    previous_account_id: String,
    pub(super) account_id: String,
}

fn account_id_for_credential(
    credential: antigravity_credential::AntigravitySystemCredential,
    accounts: &[Account],
) -> Option<String> {
    accounts
        .iter()
        .find(|account| account.token.refresh_token == credential.refresh_token)
        .map(|account| account.id.clone())
}

fn named_account_id(instance: &InstanceProfile, accounts: &[Account]) -> Option<String> {
    antigravity_desktop_isolation::read_instance_credential(&instance.id)
        .ok()
        .flatten()
        .and_then(|credential| account_id_for_credential(credential, accounts))
}

fn main_account_ids(
    store: &InstanceStore,
    accounts: &[Account],
) -> Result<HashSet<String>, String> {
    let credential_id = antigravity_credential::read_antigravity_desktop_credential()?
        .and_then(|credential| account_id_for_credential(credential, accounts));
    let binding = store.default_settings.bind_account_id.clone();
    let fallback = if credential_id.is_none() && binding.is_none() {
        modules::get_current_account_id()?
    } else {
        None
    };
    Ok([credential_id, binding, fallback]
        .into_iter()
        .flatten()
        .collect())
}

fn running_named(
    store: &InstanceStore,
    accounts: &[Account],
    entries: &[(u32, Option<String>)],
) -> Vec<DesktopAccountUsage> {
    store
        .instances
        .iter()
        .filter_map(|instance| {
            process::resolve_antigravity_legacy_pid_from_entries(
                instance.last_pid,
                Some(&instance.user_data_dir),
                entries,
            )?;
            Some(DesktopAccountUsage {
                instance_id: instance.id.clone(),
                instance_name: instance.name.clone(),
                account_id: named_account_id(instance, accounts)?,
                is_default: false,
            })
        })
        .collect()
}

pub(super) fn active_accounts() -> Result<Vec<DesktopAccountUsage>, String> {
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    let entries = process::collect_antigravity_legacy_process_entries();
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let accounts = modules::list_accounts()?;
    let mut usage = running_named(&store, &accounts, &entries);
    let main_running = process::resolve_antigravity_legacy_pid_from_entries(
        store.default_settings.last_pid,
        None,
        &entries,
    )
    .is_some();
    if main_running {
        let account_id = antigravity_credential::read_antigravity_desktop_credential()
            .ok()
            .flatten()
            .and_then(|credential| account_id_for_credential(credential, &accounts));
        if let Some(account_id) = account_id {
            usage.push(DesktopAccountUsage {
                instance_id: DEFAULT_INSTANCE_ID.into(),
                instance_name: String::new(),
                account_id,
                is_default: true,
            });
        }
    }
    Ok(usage)
}

pub(crate) fn running_named_account_ids() -> Result<HashSet<String>, String> {
    let store = modules::antigravity_legacy_instance::load_instance_store()?;
    if store.instances.is_empty() {
        return Ok(HashSet::new());
    }
    let entries = process::collect_antigravity_legacy_process_entries();
    Ok(running_named(&store, &modules::list_accounts()?, &entries)
        .into_iter()
        .map(|usage| usage.account_id)
        .collect())
}

pub(crate) fn check_main_account_available(account_id: &str) -> Result<(), String> {
    if running_named_account_ids()?.contains(account_id) {
        return Err("ANTIGRAVITY_ACCOUNT_USED_BY_NAMED_INSTANCE".into());
    }
    Ok(())
}

pub(super) fn validate_named_start<'a>(
    store: &InstanceStore,
    instance: &'a InstanceProfile,
    automatic: Option<&'a AutomaticSwitch>,
) -> Result<Option<&'a str>, String> {
    let Some(target) = automatic
        .map(|request| request.account_id.as_str())
        .or(instance.bind_account_id.as_deref())
    else {
        return Ok(None);
    };
    let accounts = modules::list_accounts()?;
    if main_account_ids(store, &accounts)?.contains(target) {
        return Err("ANTIGRAVITY_ACCOUNT_USED_BY_MAIN_INSTANCE".into());
    }
    if let Some(request) = automatic {
        let entries = process::collect_antigravity_legacy_process_entries();
        let usage = running_named(store, &accounts, &entries);
        if !automatic_target_still_available(
            &usage,
            &instance.id,
            instance.bind_account_id.as_deref(),
            request,
        ) {
            return Err("Antigravity 实例运行状态或绑定账号已变化".into());
        }
    }
    Ok(Some(target))
}

fn automatic_target_still_available(
    usage: &[DesktopAccountUsage],
    instance_id: &str,
    binding: Option<&str>,
    request: &AutomaticSwitch,
) -> bool {
    binding == Some(request.previous_account_id.as_str())
        && usage.iter().any(|active| {
            active.instance_id == instance_id && active.account_id == request.previous_account_id
        })
        && !usage.iter().any(|active| {
            active.instance_id != instance_id && active.account_id == request.account_id
        })
}

pub(crate) fn emit_usage_changed() {
    if let Some(app) = crate::get_app_handle() {
        let _ = app.emit("antigravity:desktop-usage-changed", ());
    }
}

pub(crate) async fn run_named_auto_switches(
    refreshed: Option<&HashSet<String>>,
) -> Result<(), String> {
    if !modules::config::get_user_config().auto_switch_enabled
        || !modules::tray_layout::is_platform_enabled("antigravity")
    {
        return Ok(());
    }
    let Ok(_batch) = AUTO_SWITCH_BATCH.try_lock() else {
        return Ok(());
    };
    let (mut usage, main_ids) = tokio::task::spawn_blocking(|| {
        let store = modules::antigravity_legacy_instance::load_instance_store()?;
        if store.instances.is_empty() {
            return Ok((Vec::new(), HashSet::new()));
        }
        let accounts = modules::list_accounts()?;
        let entries = process::collect_antigravity_legacy_process_entries();
        let usage = running_named(&store, &accounts, &entries);
        Ok::<_, String>((usage, main_account_ids(&store, &accounts)?))
    })
    .await
    .map_err(|error| error.to_string())??;

    for index in 0..usage.len() {
        let current_id = usage[index].account_id.clone();
        let instance_id = usage[index].instance_id.clone();
        if let Some(refreshed) = refreshed {
            if !refreshed.contains(&current_id) {
                continue;
            }
        } else if let Err(error) =
            super::super::account::fetch_account_quota(current_id.clone()).await
        {
            modules::logger::log_warn(&format!(
                "[Antigravity Instance] 副实例额度刷新失败: {instance_id}: {error}"
            ));
            continue;
        }
        let excluded = occupied_accounts(&main_ids, &usage, &instance_id);
        let result = modules::account::run_named_instance_auto_switch(
            current_id.clone(),
            &excluded,
            |account_id, _| async move {
                let account = modules::load_account(&account_id)?;
                start_named_instance(
                    instance_id,
                    Some(AutomaticSwitch {
                        previous_account_id: current_id,
                        account_id,
                    }),
                    None,
                    true,
                )
                .await?;
                Ok(account)
            },
        )
        .await;
        match result {
            Ok(Some(account)) => usage[index].account_id = account.id,
            Ok(None) => {}
            Err(error) => modules::logger::log_warn(&format!(
                "[Antigravity Instance] 副实例自动切号失败: {}: {error}",
                usage[index].instance_id
            )),
        }
    }
    Ok(())
}

fn occupied_accounts(
    main_ids: &HashSet<String>,
    usage: &[DesktopAccountUsage],
    switching_instance: &str,
) -> HashSet<String> {
    let mut excluded = main_ids.clone();
    excluded.extend(
        usage
            .iter()
            .filter(|active| active.instance_id != switching_instance)
            .map(|active| active.account_id.clone()),
    );
    excluded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_auto_switch_requires_an_unchanged_running_instance_and_free_target() {
        let usage = |instance_id: &str, account_id: &str| DesktopAccountUsage {
            instance_id: instance_id.into(),
            instance_name: String::new(),
            account_id: account_id.into(),
            is_default: false,
        };
        let request = AutomaticSwitch {
            previous_account_id: "current".into(),
            account_id: "replacement".into(),
        };
        let available = [usage("named", "current"), usage("another", "other")];
        let occupied = occupied_accounts(&HashSet::from(["main".into()]), &available, "named");
        assert_eq!(occupied, HashSet::from(["main".into(), "other".into()]));
        assert!(automatic_target_still_available(
            &available,
            "named",
            Some("current"),
            &request
        ));
        assert!(!automatic_target_still_available(
            &available,
            "named",
            Some("manual"),
            &request
        ));
        assert!(!automatic_target_still_available(
            &available[1..],
            "named",
            Some("current"),
            &request
        ));
        assert!(!automatic_target_still_available(
            &[usage("named", "current"), usage("another", "replacement")],
            "named",
            Some("current"),
            &request
        ));
    }
}
