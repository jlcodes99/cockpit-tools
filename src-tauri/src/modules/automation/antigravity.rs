//! Explicit instance routing; never infer a default target from a missing ID.
use super::{accounts, check_id, Failure, Platform};
use crate::commands::{
    antigravity_legacy_instance as desktop, antigravity_token_usage as usage, instance as ide,
};
use crate::models::InstanceProfileView;
use crate::modules::antigravity_token_usage::types::DashboardQueryRequest;
use crate::modules::automation_protocol::{
    AntigravityOperation as Command, AntigravityTarget as Target, AntigravityUsageQuery,
    InstanceInitMode,
};
use serde::Serialize;
use serde_json::{json, Value};
const DEFAULT: &str = "__default__";
static MUTATIONS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn invalid() -> Failure {
    Failure::new("invalid_arguments", "common.automation.operationFailed")
}
fn missing() -> Failure {
    Failure::new("instance_not_found", "common.automation.operationFailed")
}
fn platform(target: Target) -> Platform {
    match target {
        Target::Desktop => Platform::Antigravity,
        Target::Ide => Platform::AntigravityIde,
    }
}
fn value<T: Serialize>(value: T) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|_| invalid())
}
// Launch arguments may contain provider credentials supplied outside automation.
fn view(v: InstanceProfileView) -> Value {
    json!({"id":v.id,"name":v.name,"userDataDir":v.user_data_dir,"workingDir":v.working_dir,
        "accountId":v.bind_account_id,"createdAt":v.created_at,"lastLaunchedAt":v.last_launched_at,
        "pid":v.last_pid,"running":v.running,"initialized":v.initialized,"isDefault":v.is_default,
        "followLocalAccount":v.follow_local_account})
}
async fn list(target: Target) -> Result<Vec<InstanceProfileView>, Failure> {
    match target {
        Target::Desktop => desktop::antigravity_legacy_list_instances().await,
        Target::Ide => ide::list_instances().await,
    }
    .map_err(Failure::host)
}
async fn exact(target: Target, id: &str) -> Result<InstanceProfileView, Failure> {
    check_id(id)?;
    list(target)
        .await?
        .into_iter()
        .find(|v| v.id == id)
        .ok_or_else(missing)
}
async fn account(target: Target, id: &str) -> Result<(), Failure> {
    check_id(id)?;
    accounts::lookup(platform(target), id.to_owned(), |_| ()).await
}
fn binding(account_id: Option<String>, clear: bool) -> Result<Option<Option<String>>, Failure> {
    if clear && account_id.is_some() {
        return Err(invalid());
    }
    Ok(if clear {
        Some(None)
    } else {
        account_id.map(Some)
    })
}
fn query(q: Option<AntigravityUsageQuery>) -> Result<Option<DashboardQueryRequest>, Failure> {
    q.map(|q| {
        if q.page == Some(0)
            || q.usage_page == Some(0)
            || q.page_size.is_some_and(|n| n == 0 || n > 1000)
            || q.tz_offset_minutes
                .is_some_and(|n| !(-840..=840).contains(&n))
        {
            return Err(invalid());
        }
        serde_json::from_value(value(q)?).map_err(|_| invalid())
    })
    .transpose()
}
// Scan warnings can embed upstream errors. Preview contains transcript text.
fn usage_value<T: Serialize>(v: T) -> Result<Value, Failure> {
    fn clean(v: &mut Value) {
        match v {
            Value::Object(map) => {
                map.remove("preview");
                if let Some(warnings) = map.remove("warnings") {
                    map.insert(
                        "warningCount".into(),
                        json!(warnings.as_array().map_or(0, Vec::len)),
                    );
                }
                for child in map.values_mut() {
                    clean(child);
                }
            }
            Value::Array(items) => {
                for child in items {
                    clean(child);
                }
            }
            _ => {}
        }
    }
    let mut v = value(v)?;
    clean(&mut v);
    Ok(v)
}
pub(super) async fn execute(command: Command) -> Result<Value, Failure> {
    match command {
        Command::InstancesList { target } => Ok(Value::Array(
            list(target).await?.into_iter().map(view).collect(),
        )),
        Command::InstancesDefaults { target } => match target {
            Target::Desktop => value(
                desktop::antigravity_legacy_get_instance_defaults()
                    .await
                    .map_err(Failure::host)?,
            ),
            Target::Ide => value(ide::get_instance_defaults().await.map_err(Failure::host)?),
        },
        Command::InstancesStatus {
            target,
            instance_id,
        } => Ok(view(exact(target, &instance_id).await?)),
        Command::InstancesCreate {
            target,
            name,
            user_data_dir,
            init_mode,
            copy_source_instance_id,
            account_id,
        } => {
            if name.trim().is_empty() || !std::path::Path::new(&user_data_dir).is_absolute() {
                return Err(invalid());
            }
            if init_mode == InstanceInitMode::Copy {
                exact(
                    target,
                    copy_source_instance_id.as_deref().ok_or_else(invalid)?,
                )
                .await?;
            } else if copy_source_instance_id.is_some() {
                return Err(invalid());
            }
            if let Some(id) = account_id.as_deref() {
                account(target, id).await?;
            }
            let _guard = MUTATIONS.lock().await;
            let mode = Some(init_mode.as_str().into());
            let v = match target {
                Target::Desktop => {
                    desktop::antigravity_legacy_create_instance(
                        name,
                        user_data_dir,
                        None,
                        account_id,
                        copy_source_instance_id,
                        mode,
                    )
                    .await
                }
                Target::Ide => {
                    ide::create_instance(
                        name,
                        user_data_dir,
                        None,
                        account_id,
                        copy_source_instance_id,
                        mode,
                    )
                    .await
                }
            }
            .map_err(Failure::host)?;
            Ok(view(v))
        }
        Command::InstancesUpdate {
            target,
            instance_id,
            name,
            account_id,
            clear_account,
            follow_local_account,
        } => {
            let bind = binding(account_id.clone(), clear_account)?;
            if (follow_local_account.is_some() && instance_id != DEFAULT)
                || (follow_local_account == Some(true) && bind.is_some())
                || name.as_ref().is_some_and(|n| n.trim().is_empty())
            {
                return Err(invalid());
            }
            if instance_id == DEFAULT && name.is_some() {
                return Err(invalid());
            }
            if let Some(id) = account_id.as_deref() {
                account(target, id).await?;
            }
            let _guard = MUTATIONS.lock().await;
            exact(target, &instance_id).await?;
            let v = match target {
                Target::Desktop => {
                    desktop::antigravity_legacy_update_instance(
                        instance_id,
                        name,
                        None,
                        bind,
                        follow_local_account,
                    )
                    .await
                }
                Target::Ide => {
                    ide::update_instance(instance_id, name, None, bind, follow_local_account).await
                }
            }
            .map_err(Failure::host)?;
            Ok(view(v))
        }
        Command::InstancesStart {
            target,
            instance_id,
        } => {
            let _guard = MUTATIONS.lock().await;
            exact(target, &instance_id).await?;
            let v = match target {
                Target::Desktop => {
                    desktop::antigravity_legacy_start_instance(instance_id, None, None).await
                }
                Target::Ide => ide::start_instance(instance_id).await,
            }
            .map_err(Failure::host)?;
            Ok(view(v))
        }
        Command::InstancesStop {
            target,
            instance_id,
        } => {
            let _guard = MUTATIONS.lock().await;
            exact(target, &instance_id).await?;
            let v = match target {
                Target::Desktop => desktop::antigravity_legacy_stop_instance(instance_id).await,
                Target::Ide => ide::stop_instance(instance_id).await,
            }
            .map_err(Failure::host)?;
            Ok(view(v))
        }
        Command::InstancesSwitch {
            target,
            instance_id,
            account_id,
        } => {
            check_id(&instance_id)?;
            account(target, &account_id).await?;
            let _guard = MUTATIONS.lock().await;
            exact(target, &instance_id).await?;
            if instance_id == DEFAULT {
                Box::pin(crate::commands::account::switch_account(
                    super::app()?,
                    account_id,
                    Some(platform(target).as_str().into()),
                    Some(true),
                    Some(true),
                ))
                .await
                .map_err(Failure::host)?;
                Ok(view(exact(target, DEFAULT).await?))
            } else {
                let v = match target {
                    Target::Desktop => {
                        desktop::antigravity_legacy_start_instance(
                            instance_id,
                            Some(account_id),
                            Some(true),
                        )
                        .await
                    }
                    Target::Ide => {
                        // Match the UI: persist the binding, then launch the exact profile.
                        ide::update_instance(
                            instance_id.clone(),
                            None,
                            None,
                            Some(Some(account_id)),
                            None,
                        )
                        .await
                        .map_err(Failure::host)?;
                        return match ide::start_instance(instance_id).await {
                            Ok(v) => Ok(json!({"bindingApplied":true,"launchOutcome":"started","instance":view(v)})),
                            Err(error) => Ok(json!({"bindingApplied":true,"launchOutcome":"failed","error":Failure::host(error).outcome()})),
                        };
                    }
                }
                .map_err(Failure::host)?;
                Ok(view(v))
            }
        }
        Command::InstancesFocus {
            target,
            instance_id,
        } => {
            exact(target, &instance_id).await?;
            match target {
                Target::Desktop => {
                    desktop::antigravity_legacy_open_instance_window(instance_id).await
                }
                Target::Ide => ide::open_instance_window(instance_id).await,
            }
            .map_err(Failure::host)?;
            Ok(json!({"focused":true}))
        }
        Command::InstancesDelete {
            target,
            instance_id,
        } => {
            check_id(&instance_id)?;
            if instance_id == DEFAULT {
                return Err(invalid());
            }
            let _guard = MUTATIONS.lock().await;
            if exact(target, &instance_id).await?.running {
                return Err(Failure::new(
                    "instance_running",
                    "common.automation.operationFailed",
                ));
            }
            match target {
                Target::Desktop => {
                    desktop::antigravity_legacy_delete_instance(instance_id.clone()).await
                }
                Target::Ide => ide::delete_instance(instance_id.clone()).await,
            }
            .map_err(Failure::host)?;
            Ok(json!({"deletedInstanceId":instance_id}))
        }
        Command::UsageQuery { query: q } => usage_value(
            usage::antigravity_query_token_usage(query(q)?)
                .await
                .map_err(Failure::host)?,
        ),
        Command::UsageSync { rebuild, query: q } => usage_value(
            usage::antigravity_sync_token_usage(Some(rebuild), query(q)?)
                .await
                .map_err(Failure::host)?,
        ),
        Command::UsageDetail { conversation_id } => {
            check_id(&conversation_id)?;
            usage_value(
                usage::antigravity_get_conversation_token_detail(conversation_id)
                    .await
                    .map_err(Failure::host)?,
            )
        }
        Command::UsageSettings {} => usage_value(
            usage::antigravity_get_token_usage_settings()
                .await
                .map_err(Failure::host)?,
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_bearing_fields_do_not_cross_response_boundary() {
        let v=usage_value(json!({"scan":{"warnings":["token=private"]},"conversations":[{"preview":"private prompt","exact":{"totalTokens":5}}]})).unwrap();
        assert_eq!(v["scan"]["warningCount"], 1);
        assert_eq!(v["conversations"][0]["exact"]["totalTokens"], 5);
        assert!(!v.to_string().contains("private"));
        let v = view(InstanceProfileView {
            id: "named".into(),
            name: "Named".into(),
            user_data_dir: "profile".into(),
            working_dir: None,
            extra_args: "--password=private".into(),
            bind_account_id: Some("saved".into()),
            created_at: 0,
            last_launched_at: None,
            last_pid: None,
            running: false,
            initialized: false,
            is_default: false,
            follow_local_account: false,
        });
        assert!(!v.to_string().contains("private"));
        assert_eq!(v["accountId"], "saved");
    }
    #[test]
    fn explicit_binding_and_query_validation() {
        assert!(binding(Some("saved".into()), true).is_err());
        assert_eq!(binding(None, true).unwrap(), Some(None));
        assert!(query(Some(AntigravityUsageQuery {
            page_size: Some(1001),
            ..Default::default()
        }))
        .is_err());
        assert_eq!(
            query(Some(AntigravityUsageQuery {
                source: Some("cli".into()),
                ..Default::default()
            }))
            .unwrap()
            .unwrap()
            .source
            .as_deref(),
            Some("cli")
        );
    }
    #[tokio::test]
    async fn invalid_targets_fail_before_data_access_or_lifecycle_effects() {
        for command in [
            Command::InstancesStart {
                target: Target::Desktop,
                instance_id: "../unknown".into(),
            },
            Command::InstancesDelete {
                target: Target::Ide,
                instance_id: DEFAULT.into(),
            },
            Command::InstancesCreate {
                target: Target::Desktop,
                name: "name".into(),
                user_data_dir: "relative".into(),
                init_mode: InstanceInitMode::Empty,
                copy_source_instance_id: None,
                account_id: None,
            },
        ] {
            assert!(execute(command).await.is_err());
        }
    }
}
