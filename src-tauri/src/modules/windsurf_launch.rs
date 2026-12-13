use super::*;
use crate::modules::{platform_account_proxy, windsurf_devin_oauth as devin};
use tauri::Emitter;

pub(crate) struct DevinLaunch {
    account: WindsurfAccount,
    credentials: devin::DevinFullRefreshResult,
}

fn same_login(current: &WindsurfAccount, original: &WindsurfAccount) -> bool {
    current.id == original.id
        && current.created_at == original.created_at
        && current.devin_account_id == original.devin_account_id
        && current.devin_org_id == original.devin_org_id
        && current.devin_auth1_token == original.devin_auth1_token
        && current.windsurf_auth_token == original.windsurf_auth_token
        && current.github_access_token == original.github_access_token
}

fn update_login(
    original: &WindsurfAccount,
    update: impl FnOnce(&mut WindsurfAccount) -> bool,
) -> Result<Option<WindsurfAccount>, String> {
    let _lock = WINDSURF_ACCOUNT_INDEX_LOCK
        .lock()
        .map_err(|e| e.to_string())?;
    let _storage = index_store()?.lock_writes()?;
    let mut current = load_account(&original.id).ok_or("Windsurf account not found")?;
    if !same_login(&current, original) || !update(&mut current) {
        return Ok(None);
    }
    let mut index = load_account_index_checked()?;
    save_account_file_indexed(&current, &mut index)?;
    refresh_summary(&mut index, &current);
    save_account_index(&index)?;
    Ok(Some(current))
}

// Only the machine-specific credential exchange is needed before injection.
fn set_credentials(account: &mut WindsurfAccount, refresh: &devin::DevinFullRefreshResult) {
    account.github_access_token = refresh.ide_token.clone();
    account.copilot_token = refresh.ide_token.clone();
    account.windsurf_api_key = Some(refresh.ide_token.clone());
    account.windsurf_auth_token = Some(refresh.session_token.clone());
    account.devin_session_token = Some(refresh.session_token.clone());
    account.devin_auth1_token = Some(refresh.auth1_token.clone());
    account.devin_account_id = Some(refresh.account_id.clone());
    account.devin_org_id = Some(refresh.org_id.clone());
    account.windsurf_api_server_url = Some("https://server.self-serve.windsurf.com".into());
    let raw = account
        .windsurf_auth_status_raw
        .get_or_insert_with(|| serde_json::json!({}));
    if let Some(fields) = raw.as_object_mut() {
        fields.insert("authMethod".into(), "auth1".into());
        fields.insert("apiKey".into(), refresh.ide_token.clone().into());
        fields.insert("sessionToken".into(), refresh.session_token.clone().into());
    }
}

pub(crate) async fn prepare_windsurf_launch(
    id: Option<&str>,
    launch: &platform_account_proxy::PreparedLaunch,
) -> Result<Option<DevinLaunch>, String> {
    let Some(id) = id.filter(|id| !id.trim().is_empty()) else {
        return Ok(None);
    };
    let target = id.to_owned();
    let account = tokio::task::spawn_blocking(move || load_account(&target))
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("绑定账号不存在: {id}"))?;
    let Some(auth1) = account
        .devin_auth1_token
        .as_deref()
        .filter(|s| s.starts_with("auth1_"))
    else {
        return Ok(None);
    };
    if account.windsurf_token_type.as_deref() == Some(windsurf_oauth::DEVIN_DESKTOP_SESSION_TYPE) {
        return Ok(None);
    }
    let result = launch
        .with_requests(devin::launch_credentials_from_auth1(auth1))
        .await;
    let credentials = match result {
        Ok(value) => value,
        Err(error) => {
            logger::log_warn(&format!(
                "[Windsurf Switch] 预刷新失败，沿用本地凭据: {error}"
            ));
            return Ok(None);
        }
    };
    tokio::task::spawn_blocking(move || {
        let updated = match update_login(&account, |current| {
            set_credentials(current, &credentials);
            true
        }) {
            Ok(saved) => saved,
            Err(error) => {
                logger::log_warn(&format!(
                    "[Windsurf Switch] 无法保存预刷新结果，沿用本地凭据: {error}"
                ));
                None
            }
        };
        Ok(updated.map(|account| DevinLaunch {
            account,
            credentials,
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn schedule_devin_details(launch: Option<DevinLaunch>) {
    let Some(DevinLaunch {
        account,
        mut credentials,
    }) = launch
    else {
        return;
    };
    // A second launch can rotate credentials while the previous query is in
    // progress. Cancel its read, and still recheck the login before every save.
    static JOBS: std::sync::LazyLock<Mutex<HashMap<String, tokio::task::AbortHandle>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut jobs = JOBS.lock().unwrap_or_else(|err| err.into_inner());
    jobs.retain(|_, job| !job.is_finished());
    if let Some(previous) = jobs.remove(&account.id) {
        previous.abort();
    }
    let key = account.id.clone();
    let task = tokio::spawn(async move {
        let id = account.id.clone();
        let result = platform_account_proxy::with_route("windsurf", &id, async move {
            devin::refresh_user_status_proto(&mut credentials).await;
            let payload = windsurf_oauth::build_devin_payload(
                account.github_email.as_deref(),
                account.github_name.as_deref(),
                &credentials,
            )
            .await;
            tokio::task::spawn_blocking(move || {
                update_login(&account, |current| {
                    if current.usage_updated_at != account.usage_updated_at
                        || current.quota_query_last_error_at != account.quota_query_last_error_at
                    {
                        return false;
                    }
                    if let Some(proto) = credentials.user_status_proto_b64 {
                        current.devin_user_status_proto_b64 = Some(proto.clone());
                        if let Some(Value::Object(raw)) = current.windsurf_auth_status_raw.as_mut()
                        {
                            raw.insert("userStatusProtoBinaryBase64".into(), proto.into());
                        }
                    }
                    if has_quota_data(&payload) {
                        current.copilot_plan = payload.copilot_plan;
                        current.copilot_quota_snapshots = payload.copilot_quota_snapshots;
                        current.copilot_quota_reset_date = payload.copilot_quota_reset_date;
                        current.copilot_limited_user_quotas = payload.copilot_limited_user_quotas;
                        current.copilot_limited_user_reset_date =
                            payload.copilot_limited_user_reset_date;
                        current.windsurf_plan_status = payload.windsurf_plan_status;
                        current.windsurf_user_status = payload.windsurf_user_status;
                        current.usage_updated_at = Some(now_ts());
                        current.quota_query_last_error = None;
                        current.quota_query_last_error_at = None;
                    } else {
                        current.quota_query_last_error =
                            Some("未获取到有效配额快照，已保留旧配额缓存".into());
                        current.quota_query_last_error_at =
                            Some(chrono::Utc::now().timestamp_millis());
                    }
                    true
                })
            })
            .await
            .map_err(|e| e.to_string())?
        })
        .await;
        match result {
            Ok(Some(_)) => {
                if let Some(app) = crate::get_app_handle() {
                    let _ = app.emit(
                        "accounts:changed",
                        serde_json::json!({
                            "platformId": "windsurf", "accountId": id, "reason": "refresh"
                        }),
                    );
                }
            }
            Ok(None) => (),
            Err(error) => logger::log_warn(&format!("[Windsurf] 后台刷新失败: {error}")),
        }
    });
    jobs.insert(key, task.abort_handle());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_changes_credentials_without_losing_current_profile_or_quota() {
        let mut account: WindsurfAccount = serde_json::from_value(serde_json::json!({
            "id":"a", "github_login":"user", "github_id":42, "github_access_token":"old",
            "copilot_token":"old", "created_at":1, "last_used":1, "copilot_plan":"pro",
            "devin_user_status_proto_b64":"status", "tags":["keep"], "usage_updated_at":123
        }))
        .unwrap();
        let old = account.clone();
        let credentials = devin::DevinFullRefreshResult {
            auth1_token: "auth1_new".into(),
            ide_token: "ide".into(),
            session_token: "devin-session-token$fixture".into(),
            account_id: "account".into(),
            org_id: "org".into(),
            user_status_proto_b64: None,
        };
        set_credentials(&mut account, &credentials);
        assert_eq!(
            account.windsurf_auth_token.as_deref(),
            Some("devin-session-token$fixture")
        );
        assert_eq!(account.windsurf_api_key.as_deref(), Some("ide"));
        assert_eq!(
            account.windsurf_auth_status_raw.as_ref().unwrap()["apiKey"],
            "ide"
        );
        assert_eq!(
            account.devin_user_status_proto_b64,
            old.devin_user_status_proto_b64
        );
        assert_eq!(account.copilot_plan, old.copilot_plan);
        assert_eq!(account.usage_updated_at, old.usage_updated_at);
        assert_eq!(account.tags, old.tags);
        assert!(!same_login(&account, &old));
        let mut replaced = account.clone();
        replaced.devin_org_id = Some("different".into());
        assert!(!same_login(&account, &replaced));
    }
}
