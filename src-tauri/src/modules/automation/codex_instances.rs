use super::Failure;
use crate::commands::codex_instance::{self as native, CodexInstanceProfileView};
use crate::modules::automation_protocol::{codex_instances::LaunchMode, CodexInstanceOperation};
use serde_json::{json, Value};
use std::sync::LazyLock;
use tauri::AppHandle;
use tokio::sync::Mutex;

// Keep MCP switch + optional start together; native profile leases also protect
// against concurrent desktop commands at each individual mutation boundary.
static MUTATIONS: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn launch_mode(mode: LaunchMode) -> crate::models::InstanceLaunchMode {
    match mode {
        LaunchMode::App => crate::models::InstanceLaunchMode::App,
        LaunchMode::Cli => crate::models::InstanceLaunchMode::Cli,
    }
}

fn expected_switch_binding(account_id: &str) -> String {
    // The native switch projects API accounts through the provider gateway.
    // Its subsequent start checks the stored binding, not the saved account ID.
    crate::modules::codex_account::load_account(account_id)
        .filter(crate::modules::codex_local_access::account_requires_provider_gateway)
        .and_then(|account| {
            crate::modules::codex_instance::provider_gateway_bind_account_id(&account.id)
        })
        .unwrap_or_else(|| account_id.to_owned())
}

fn view(instance: CodexInstanceProfileView) -> Value {
    // Native views include user-controlled launch arguments. Never return those
    // or any credential/projection contents on the automation connection.
    json!({"id":instance.id,"name":instance.name,"userDataDir":instance.user_data_dir,
        "workingDir":instance.working_dir,"bindAccountId":instance.bind_account_id,
        "launchMode":instance.launch_mode,"running":instance.running,
        "initialized":instance.initialized,"isDefault":instance.is_default,
        "lastPid":instance.last_pid,"lastLaunchedAt":instance.last_launched_at})
}

async fn start(app: &AppHandle, id: String, expected: Option<String>) -> Result<Value, String> {
    native::codex_start_instance(app.clone(), id, None, None, expected)
        .await
        .map(view)
}

// A successful credential switch followed by a failed launch is a real partial
// outcome. Preserve it explicitly instead of claiming a restart or losing the
// fact that credentials have already changed behind a generic operation error.
async fn switch_then_launch<T>(
    switch: impl std::future::Future<Output = Result<bool, String>>,
    launch: Option<impl std::future::Future<Output = Result<T, String>>>,
) -> Result<(bool, Option<Result<T, String>>), String> {
    let deferred = switch.await?;
    let launched = match launch {
        Some(launch) => Some(launch.await),
        None => None,
    };
    Ok((deferred, launched))
}

pub(super) async fn execute(
    app: &AppHandle,
    command: CodexInstanceOperation,
) -> Result<Value, Failure> {
    command.validate().map_err(|_| {
        Failure::new(
            "invalid_instance_arguments",
            "common.automation.operationFailed",
        )
    })?;
    use CodexInstanceOperation::*;
    if matches!(command, List {}) {
        let rows = native::codex_list_instances(Some(true))
            .await
            .map_err(Failure::host)?;
        return Ok(json!(rows.into_iter().map(view).collect::<Vec<_>>()));
    }
    let _mutation = MUTATIONS.lock().await;
    match command {
        List {} => unreachable!(),
        Create {
            name,
            user_data_dir,
            working_dir,
            bind_account_id,
            launch_mode: mode,
        } => {
            let dir = match user_data_dir {
                Some(dir) => dir,
                None => crate::modules::codex_instance::get_default_instances_root_dir()
                    .map_err(Failure::host)?
                    .join(uuid::Uuid::new_v4().to_string())
                    .to_string_lossy()
                    .into_owned(),
            };
            native::codex_create_instance(
                name,
                dir,
                working_dir,
                None,
                bind_account_id,
                None,
                None,
                Some("empty".into()),
                mode.map(launch_mode),
                None,
                None,
            )
            .await
            .map(view)
            .map_err(Failure::host)
        }
        Update {
            instance_id,
            name,
            working_dir,
            launch_mode: mode,
        } => native::codex_update_instance(
            instance_id,
            name,
            working_dir,
            None,
            None,
            None,
            None,
            mode.map(launch_mode),
            None,
            None,
            None,
        )
        .await
        .map(view)
        .map_err(Failure::host),
        Delete { instance_id } => {
            native::codex_delete_instance(instance_id.clone())
                .await
                .map_err(Failure::host)?;
            Ok(json!({"instanceId":instance_id,"deleted":true}))
        }
        Start { instance_id } => start(app, instance_id, None).await.map_err(Failure::host),
        Stop { instance_id } => native::codex_stop_instance(instance_id)
            .await
            .map(view)
            .map_err(Failure::host),
        SwitchAccount {
            instance_id,
            account_id,
            launch,
        } => {
            let launch_app = app.clone();
            let launch_id = instance_id.clone();
            let expected_account = expected_switch_binding(&account_id);
            let (deferred, launched) = switch_then_launch(
                native::profile_switch::codex_switch_instance_account(
                    instance_id.clone(),
                    account_id.clone(),
                    None,
                ),
                launch.then(|| async move {
                    start(&launch_app, launch_id, Some(expected_account)).await
                }),
            )
            .await
            .map_err(Failure::host)?;
            let mut result = json!({"instanceId":instance_id,"accountId":account_id,
                "switchApplied":true,"desktopStatePreparationDeferred":deferred,
                "launchRequested":launch});
            match launched {
                Some(Ok(instance)) => {
                    result["launchOutcome"] = json!("completed");
                    result["instance"] = instance;
                }
                Some(Err(_)) => {
                    result["launchOutcome"] = json!("failed");
                    result["launchErrorCode"] = json!("instance_launch_failed_after_switch");
                    // No running=false assertion: the failed start may have
                    // launched a process before a later verification failed.
                }
                None => {
                    result["launchOutcome"] = json!("not_requested");
                }
            }
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    #[tokio::test]
    async fn instance_switch_preserves_native_order_and_partial_launch_failure() {
        let order = Arc::new(AtomicUsize::new(0));
        let first = order.clone();
        let last = order.clone();
        let outcome = switch_then_launch(
            async move {
                assert_eq!(first.fetch_add(1, Ordering::SeqCst), 0);
                Ok(true)
            },
            Some(async move {
                assert_eq!(last.fetch_add(1, Ordering::SeqCst), 1);
                Err::<Value, _>("secret-provider-error".into())
            }),
        )
        .await
        .unwrap();
        assert!(outcome.0);
        assert!(outcome.1.unwrap().is_err());
        assert_eq!(order.load(Ordering::SeqCst), 2);
        let outcome = switch_then_launch(
            async { Ok(false) },
            None::<std::future::Ready<Result<Value, String>>>,
        )
        .await
        .unwrap();
        assert!(outcome.1.is_none());
        let outcome = switch_then_launch(
            async { Err("switch failed".into()) },
            Some(async {
                panic!("launch must not run after failed switch");
                #[allow(unreachable_code)]
                Ok::<_, String>(json!({}))
            }),
        )
        .await;
        assert!(outcome.is_err());
    }
    #[test]
    fn instance_view_excludes_arguments_and_credential_fields() {
        let instance = CodexInstanceProfileView {
            id: "one".into(),
            name: "named".into(),
            user_data_dir: "managed".into(),
            working_dir: None,
            extra_args: "secret-token".into(),
            bind_account_id: Some("saved".into()),
            model_routing: None,
            launch_mode: crate::models::InstanceLaunchMode::Cli,
            app_speed: crate::models::codex::CodexAppSpeed::default(),
            created_at: 0,
            last_launched_at: None,
            last_pid: None,
            running: false,
            initialized: true,
            is_default: false,
            follow_local_account: false,
            auto_sync_threads: false,
            codex_launch_credential_change: None,
        };
        let value = view(instance);
        assert_eq!(value["running"], false);
        assert_eq!(value["launchMode"], "cli");
        assert!(!value.to_string().contains("secret-token"));
        assert!(value.get("extraArgs").is_none());
    }
}
