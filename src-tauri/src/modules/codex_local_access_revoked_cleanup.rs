// Issue #4281: Opt-in automatic removal of terminally revoked/deactivated
// local OAuth accounts from the API service pool (and associated named pools).
// Never deletes local account store records, never triggers on transient
// network/429/5xx errors, and preserves per-account soft-brake quota floors.

fn persist_auto_remove_reauth_accounts_at_path(path: &Path, enabled: bool) -> Result<i64, String> {
    let mut updated_at = 0;
    update_string_atomic(path, |current| {
        let current = current.ok_or_else(|| "本地接入集合尚未创建".to_string())?;
        let mut collection: CodexLocalAccessCollection = serde_json::from_str(current)
            .map_err(|error| format!("解析掉登自动移池设置失败: {error}"))?;
        if collection.auto_remove_reauth_accounts != enabled {
            collection.auto_remove_reauth_accounts = enabled;
            collection.updated_at = now_ms().max(collection.updated_at);
        }
        updated_at = collection.updated_at;
        serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())
    })?;
    Ok(updated_at)
}

pub async fn update_local_access_auto_remove_reauth_accounts(
    enabled: bool,
) -> Result<CodexLocalAccessState, String> {
    ensure_runtime_loaded_without_start_with_profile_restore(false).await?;
    let _update = image_configuration_update_lock().lock().await;
    let updated_at = tauri::async_runtime::spawn_blocking(move || {
        let path = local_access_file_path()?;
        persist_auto_remove_reauth_accounts_at_path(&path, enabled)
    })
    .await
    .map_err(|error| format!("保存掉登自动移池设置任务失败: {error}"))??;
    {
        let mut runtime = gateway_runtime().lock().await;
        if let Some(collection) = runtime.collection.as_mut() {
            collection.auto_remove_reauth_accounts = enabled;
            collection.updated_at = collection.updated_at.max(updated_at);
        }
    }
    logger::log_codex_api_info(&format!(
        "[CodexLocalAccess] 更新掉登自动移池开关: enabled={enabled}"
    ));
    emit_local_access_state_updated();
    snapshot_state_without_gateway_reload().await
}

fn collection_contains_pool_member(
    collection: &CodexLocalAccessCollection,
    account_id: &str,
) -> bool {
    collection.account_ids.iter().any(|id| id == account_id)
        || collection
            .account_pools
            .iter()
            .any(|pool| pool.account_ids.iter().any(|id| id == account_id))
}

fn is_eligible_for_auto_remove_reauth(
    collection: &CodexLocalAccessCollection,
    account: &CodexAccount,
) -> bool {
    if !collection.auto_remove_reauth_accounts {
        return false;
    }
    if account.id.starts_with(ANTIGRAVITY_ACP_SOURCE_PREFIX)
        || account.id.starts_with(WORKBUDDY_ACP_SOURCE_PREFIX)
        || collection.official_account_bindings.contains_key(&account.id)
    {
        return false;
    }
    if !codex_account::is_local_oauth_account_terminal_reauth(account) {
        return false;
    }
    collection_contains_pool_member(collection, &account.id)
}

fn auto_remove_reauth_account_at_path(
    path: &Path,
    account: &CodexAccount,
) -> Result<Option<(CodexLocalAccessCollection, bool)>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let mut removed_collection: Option<(CodexLocalAccessCollection, bool)> = None;
    crate::modules::atomic_write::update_existing_string_atomic(path, usize::MAX, |current| {
        let mut collection: CodexLocalAccessCollection =
            serde_json::from_str(current).map_err(|error| error.to_string())?;
        if !is_eligible_for_auto_remove_reauth(&collection, account) {
            return Ok(None);
        }
        let was_shared_member = collection.account_ids.iter().any(|id| id == &account.id);
        let pools_before = collection.account_pools.clone();
        let remove_ids = HashSet::from([account.id.clone()]);
        if !remove_account_refs_from_collection(&mut collection, &remove_ids) {
            return Ok(None);
        }
        apply_named_account_pool_scopes(&mut collection);
        if collection.account_pools != pools_before {
            collection.account_pool_revision = collection
                .account_pool_revision
                .checked_add(1)
                .ok_or("ACCOUNT_POOL_REVISION_EXHAUSTED")?;
        }
        collection.chatgpt_plan_service_revision = collection
            .chatgpt_plan_service_revision
            .checked_add(1)
            .ok_or("CHATGPT_PLAN_SERVICE_CHANGED")?;
        collection.updated_at = now_ms().max(collection.updated_at);
        let serialized =
            serde_json::to_string_pretty(&collection).map_err(|error| error.to_string())?;
        removed_collection = Some((collection, was_shared_member));
        Ok(Some(serialized))
    })?;
    Ok(removed_collection)
}

pub(crate) async fn maybe_auto_remove_reauth_account(account: CodexAccount, source: &'static str) {
    if !codex_account::is_local_oauth_account_terminal_reauth(&account) {
        return;
    }
    {
        let runtime = gateway_runtime().lock().await;
        if runtime.loaded {
            let should_try = runtime
                .collection
                .as_ref()
                .is_some_and(|collection| is_eligible_for_auto_remove_reauth(collection, &account));
            if !should_try {
                return;
            }
        }
    }
    let _update = image_configuration_update_lock().lock().await;
    let account_clone = account.clone();
    let result = tokio::task::spawn_blocking(move || {
        let path = local_access_file_path()?;
        auto_remove_reauth_account_at_path(&path, &account_clone)
    })
    .await;
    let updated = match result {
        Ok(Ok(Some(updated))) => updated,
        Ok(Ok(None)) => return,
        Ok(Err(error)) => {
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess] 掉登自动移池写入失败: account_id={}, source={}, error={}",
                account.id, source, error
            ));
            return;
        }
        Err(error) => {
            logger::log_codex_api_warn(&format!(
                "[CodexLocalAccess] 掉登自动移池任务异常: account_id={}, source={}, error={}",
                account.id, source, error
            ));
            return;
        }
    };

    let (collection, was_shared_member) = updated;
    if was_shared_member {
        restore_removed_local_access_accounts(std::slice::from_ref(&account.id)).await;
    }
    let should_reload = {
        let mut runtime = gateway_runtime().lock().await;
        if runtime.loaded {
            sync_runtime_collection(&mut runtime, collection);
            runtime.running
        } else {
            false
        }
    };
    logger::log_codex_api_info(&format!(
        "[CodexLocalAccess] 已自动移出掉登/停用服务池成员（保留账号库记录与软刹车偏好）: account_id={}, source={}",
        account.id, source
    ));
    emit_local_access_state_updated();
    if should_reload {
        reload_gateway_in_background(
            "掉登自动移池后同步 API 服务",
            ensure_gateway_matches_runtime(),
        );
    }
}

pub(crate) fn schedule_auto_remove_reauth_account_if_needed(
    account: &CodexAccount,
    source: &'static str,
) {
    if !codex_account::is_local_oauth_account_terminal_reauth(account) {
        return;
    }
    let cloned = account.clone();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(maybe_auto_remove_reauth_account(cloned, source));
    } else if crate::get_app_handle().is_some() {
        tauri::async_runtime::spawn(maybe_auto_remove_reauth_account(cloned, source));
    }
}

async fn handle_native_terminal_auth_report(
    account_id: &str,
    error_code: Option<&str>,
    error_message: Option<&str>,
) {
    let Some(code) = error_code
        .map(str::trim)
        .filter(|code| codex_account::is_terminal_revocation_or_deactivation_code(code))
    else {
        return;
    };
    let account_id_owned = account_id.to_string();
    let code_owned = code.to_string();
    let detail_owned = error_message
        .map(str::trim)
        .filter(|msg| !msg.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("API 返回错误 401 [error_code:{code_owned}]"));
    let updated = tokio::task::spawn_blocking(move || {
        let mut account = codex_account::load_account(&account_id_owned)?;
        if account.is_api_key_auth()
            || account.is_agent_identity_auth()
            || account.is_web_session_auth()
            || codex_account::is_chatgpt_plan_account(&account)
        {
            return None;
        }
        account.quota_error = Some(crate::models::codex::CodexQuotaErrorInfo {
            code: Some(code_owned),
            message: detail_owned,
            timestamp: chrono::Utc::now().timestamp(),
        });
        codex_account::observe_known_access_token_revocation(&mut account);
        if !account.requires_reauth {
            account.requires_reauth = true;
        }
        let saved = codex_account::save_account(&account).ok().map(|_| account);
        saved
    })
    .await
    .ok()
    .flatten();
    if let Some(account) = updated {
        maybe_auto_remove_reauth_account(account, "native_gateway").await;
    }
}

#[cfg(test)]
mod revoked_cleanup_tests {
    use super::*;
    use crate::models::codex::{CodexQuotaErrorInfo, CodexTokens};

    fn fixture_oauth_account(id: &str) -> CodexAccount {
        let mut account = CodexAccount::new(
            id.to_string(),
            format!("{id}@example.test"),
            CodexTokens {
                id_token: "id-token".to_string(),
                access_token: "expired-access".to_string(),
                refresh_token: Some("refresh-token".to_string()),
            },
        );
        account.account_id = Some("acct-1".to_string());
        account.plan_type = Some("plus".to_string());
        account
    }

    fn fixture_collection(auto_remove: bool) -> CodexLocalAccessCollection {
        let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
            "enabled": true,
            "port": 1455,
            "apiKey": "fixture",
            "accountIds": ["oauth-a", "oauth-b"],
            "accountPools": [{
                "id": "named-1",
                "label": "Team Pool",
                "accountIds": ["oauth-a", "oauth-b"]
            }],
            "apiKeys": [{
                "id": "key-1",
                "label": "Key 1",
                "key": "sk-test",
                "inheritAccountPool": false,
                "accountPoolId": "named-1",
                "accountIds": ["oauth-a", "oauth-b"],
                "allowedModels": [],
                "excludedModels": [],
                "tokenUsed": 0,
                "enabled": true,
                "createdAt": 1,
                "updatedAt": 1
            }],
            "autoRemoveReauthAccounts": auto_remove,
            "createdAt": 1,
            "updatedAt": 2
        }))
        .unwrap();
        pool.account_quota_floors.insert(
            "oauth-a".to_string(),
            CodexLocalAccessQuotaFloors {
                hourly_percent: Some(15),
                weekly_percent: Some(5),
            },
        );
        pool
    }

    #[test]
    fn default_off_keeps_revoked_account_in_pool_for_backward_compatibility() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let collection = fixture_collection(false);
        assert!(!collection.auto_remove_reauth_accounts);
        save_collection_to_path(&path, &collection).unwrap();

        let mut revoked = fixture_oauth_account("oauth-a");
        revoked.requires_reauth = true;
        revoked.reauth_reason = Some("refresh_token_invalidated".to_string());

        let outcome = auto_remove_reauth_account_at_path(&path, &revoked).unwrap();
        assert!(outcome.is_none(), "default off must preserve pool membership");

        let on_disk = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(on_disk.account_ids, vec!["oauth-a", "oauth-b"]);
        assert_eq!(on_disk.account_pools[0].account_ids, vec!["oauth-a", "oauth-b"]);
    }

    #[test]
    fn enabled_auto_removes_terminal_reauth_from_shared_and_named_pools_while_preserving_quota_floors()
    {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let collection = fixture_collection(true);
        save_collection_to_path(&path, &collection).unwrap();
        // Persist quota floor on disk explicitly before testing auto-remove.
        persist_account_quota_floor(
            &path,
            "oauth-a",
            CodexLocalAccessQuotaFloors {
                hourly_percent: Some(15),
                weekly_percent: Some(5),
            },
        )
        .unwrap();

        let mut revoked = fixture_oauth_account("oauth-a");
        revoked.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("token_revoked".to_string()),
            message: "API 返回错误 401 Unauthorized [error_code:token_revoked]".to_string(),
            timestamp: 100,
        });
        codex_account::observe_known_access_token_revocation(&mut revoked);
        assert!(revoked.requires_reauth);

        let (updated, was_shared) = auto_remove_reauth_account_at_path(&path, &revoked)
            .unwrap()
            .expect("terminal revoked OAuth member should be auto-removed");
        assert!(was_shared);
        assert_eq!(updated.account_ids, vec!["oauth-b"]);
        assert_eq!(updated.account_pools[0].account_ids, vec!["oauth-b"]);
        assert_eq!(updated.api_keys[0].account_ids, vec!["oauth-b"]);
        assert_eq!(updated.account_pool_revision, 1);
        assert_eq!(
            updated.account_quota_floors.get("oauth-a"),
            Some(&CodexLocalAccessQuotaFloors {
                hourly_percent: Some(15),
                weekly_percent: Some(5),
            }),
            "soft-brake quota floor preference must be preserved across pool removal"
        );

        // Stale snapshot write must preserve both autoRemoveReauthAccounts and accountQuotaFloors.
        let mut stale = fixture_collection(false);
        stale.account_ids = vec!["oauth-b".to_string()];
        stale.account_pools[0].account_ids = vec!["oauth-b".to_string()];
        stale.account_pool_revision = updated.account_pool_revision;
        stale.chatgpt_plan_service_revision = updated.chatgpt_plan_service_revision;
        stale.account_quota_floors.clear();
        save_collection_to_path(&path, &stale).unwrap();
        let disk = load_collection_from_path(&path).unwrap().unwrap();
        assert!(disk.auto_remove_reauth_accounts);
        assert_eq!(
            disk.account_quota_floors.get("oauth-a"),
            Some(&CodexLocalAccessQuotaFloors {
                hourly_percent: Some(15),
                weekly_percent: Some(5),
            })
        );
    }

    #[test]
    fn enabled_auto_removes_account_deactivated_and_skips_non_oauth_or_official_bound_members() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let mut collection = fixture_collection(true);
        collection
            .official_account_bindings
            .insert("oauth-b".to_string(), "reg-official".to_string());
        save_collection_to_path(&path, &collection).unwrap();

        // Official-bound member must NOT be auto-removed even if its local OAuth is revoked.
        let mut bound_revoked = fixture_oauth_account("oauth-b");
        bound_revoked.requires_reauth = true;
        bound_revoked.reauth_reason = Some("refresh_token_invalidated".to_string());
        assert!(auto_remove_reauth_account_at_path(&path, &bound_revoked)
            .unwrap()
            .is_none());

        // Deactivated local OAuth member IS auto-removed.
        let mut deactivated = fixture_oauth_account("oauth-a");
        deactivated.quota_error = Some(CodexQuotaErrorInfo {
            code: Some("account_deactivated".to_string()),
            message: "API 返回错误 401 Unauthorized [error_code:account_deactivated]".to_string(),
            timestamp: 100,
        });
        codex_account::observe_known_access_token_revocation(&mut deactivated);
        assert!(deactivated.requires_reauth);
        let (updated, _) = auto_remove_reauth_account_at_path(&path, &deactivated)
            .unwrap()
            .expect("deactivated OAuth account should be auto-removed");
        assert_eq!(updated.account_ids, vec!["oauth-b"]);
    }

    #[test]
    fn transient_network_errors_429_and_refresh_token_reused_never_trigger_auto_remove() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let collection = fixture_collection(true);
        save_collection_to_path(&path, &collection).unwrap();

        for (code, message, requires_reauth, reauth_reason) in [
            (
                Some("rate_limit_exceeded"),
                "API 返回错误 429 Too Many Requests [error_code:rate_limit_exceeded]",
                false,
                None,
            ),
            (
                None,
                "API 返回错误 503 Service Unavailable: upstream timeout",
                false,
                None,
            ),
            (
                None,
                "API 返回错误 502 Bad Gateway",
                false,
                None,
            ),
            (
                None,
                "API 返回错误 401 Unauthorized",
                false,
                None,
            ),
            (
                Some("refresh_token_reused"),
                "refresh_token 已被其它客户端或实例使用过",
                true,
                Some("error_code=refresh_token_reused"),
            ),
        ] {
            let mut account = fixture_oauth_account("oauth-a");
            account.quota_error = Some(CodexQuotaErrorInfo {
                code: code.map(str::to_string),
                message: message.to_string(),
                timestamp: 100,
            });
            account.requires_reauth = requires_reauth;
            account.reauth_reason = reauth_reason.map(str::to_string);
            codex_account::observe_known_access_token_revocation(&mut account);

            let outcome = auto_remove_reauth_account_at_path(&path, &account).unwrap();
            assert!(
                outcome.is_none(),
                "transient/non-terminal error must never trigger auto-remove: {message}"
            );
        }

        let on_disk = load_collection_from_path(&path).unwrap().unwrap();
        assert_eq!(on_disk.account_ids, vec!["oauth-a", "oauth-b"]);
    }

    #[test]
    fn persist_toggle_survives_stale_collection_save_and_runtime_preserve() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("collection.json");
        let initial = fixture_collection(false);
        save_collection_to_path(&path, &initial).unwrap();

        persist_auto_remove_reauth_accounts_at_path(&path, true).unwrap();
        let after_enable = load_collection_from_path(&path).unwrap().unwrap();
        assert!(after_enable.auto_remove_reauth_accounts);

        // Stale snapshot holding false must not overwrite disk true.
        save_collection_to_path(&path, &initial).unwrap();
        let after_stale = load_collection_from_path(&path).unwrap().unwrap();
        assert!(after_stale.auto_remove_reauth_accounts);

        // Runtime field preservation also preserves true over stale false.
        let mut stale_runtime = initial.clone();
        preserve_runtime_collection_fields(&mut stale_runtime, &after_enable);
        assert!(stale_runtime.auto_remove_reauth_accounts);

        // Explicitly disabling persists false.
        persist_auto_remove_reauth_accounts_at_path(&path, false).unwrap();
        let after_disable = load_collection_from_path(&path).unwrap().unwrap();
        assert!(!after_disable.auto_remove_reauth_accounts);
    }
}
