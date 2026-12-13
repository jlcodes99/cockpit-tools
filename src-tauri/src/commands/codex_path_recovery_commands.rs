/// Native menus and background switches do not pass through the frontend
/// recovery coordinator. Keep their exact operation, not a generic start,
/// when an early preflight/stop or late startup reports a missing path.
fn codex_path_recovery_payload(
    command: &str,
    args: serde_json::Value,
    managed: Option<bool>,
    error: &str,
) -> Option<serde_json::Value> {
    if managed == Some(true)
        || !matches!(
            command,
            "switch_codex_account" | "codex_local_access_activate"
        )
    {
        return None;
    }
    let error = error.trim();
    let missing = error == "APP_PATH_NOT_FOUND:codex"
        || error.strip_prefix("Codex API Service 已激活，但客户端启动失败: ")
            == Some("APP_PATH_NOT_FOUND:codex");
    missing.then(|| {
        serde_json::json!({
            "app": "codex",
            "retry": { "kind": "codexCommand", "command": command, "args": args }
        })
    })
}

#[tauri::command]
pub async fn switch_codex_account(
    app: AppHandle,
    account_id: String,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
    reauth_token_generation: Option<u64>,
    launch_after_switch: Option<bool>,
    path_recovery_managed: Option<bool>,
    launch_mode: Option<crate::models::InstanceLaunchMode>,
    model_routing: Option<crate::models::CodexInstanceModelRouting>,
) -> Result<CodexAccount, String> {
    Box::pin(switch_codex_account_with_path_recovery(
        app,
        account_id,
        auto_repair_mode,
        reauth_token_generation,
        launch_after_switch,
        path_recovery_managed,
        launch_mode,
        model_routing,
        None,
    ))
    .await
}

async fn switch_codex_account_with_path_recovery(
    app: AppHandle,
    account_id: String,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
    reauth_token_generation: Option<u64>,
    launch_after_switch: Option<bool>,
    path_recovery_managed: Option<bool>,
    launch_mode: Option<crate::models::InstanceLaunchMode>,
    model_routing: Option<crate::models::CodexInstanceModelRouting>,
    automatic: Option<codex_account::CodexAutoSwitchSelection>,
) -> Result<CodexAccount, String> {
    let args = serde_json::json!({
        "accountId": account_id,
        "autoRepairMode": auto_repair_mode,
        "reauthTokenGeneration": reauth_token_generation,
        "launchAfterSwitch": launch_after_switch,
        "launchMode": launch_mode,
        "modelRouting": model_routing,
    });
    let result = Box::pin(switch_codex_account_internal(
        app.clone(),
        account_id,
        auto_repair_mode,
        reauth_token_generation,
        launch_after_switch,
        launch_mode,
        model_routing,
        automatic,
    ))
    .await;
    if let Err(error) = &result {
        if let Some(payload) =
            codex_path_recovery_payload("switch_codex_account", args, path_recovery_managed, error)
        {
            let _ = app.emit("app:path_missing", payload);
        }
    }
    result
}

#[tauri::command]
pub async fn codex_local_access_activate(
    app: AppHandle,
    auto_repair_mode: Option<codex_session_visibility::CodexSessionVisibilityAutoRepairMode>,
    instance_id: Option<String>,
    launch_after_switch: Option<bool>,
    path_recovery_managed: Option<bool>,
) -> Result<CodexLocalAccessState, String> {
    let args = serde_json::json!({
        "autoRepairMode": auto_repair_mode,
        "instanceId": instance_id,
        "launchAfterSwitch": launch_after_switch,
    });
    let result = Box::pin(codex_local_access_activate_internal(
        app.clone(),
        auto_repair_mode,
        instance_id,
        launch_after_switch,
    ))
    .await;
    if let Err(error) = &result {
        if let Some(payload) = codex_path_recovery_payload(
            "codex_local_access_activate",
            args,
            path_recovery_managed,
            error,
        ) {
            let _ = app.emit("app:path_missing", payload);
        }
    }
    result
}
