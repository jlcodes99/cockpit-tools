// Trae 启动只等待必要的凭据轮换。启动后只有明确的登录失效结果才会尝试修复。
use super::*;
use std::sync::{Arc, LazyLock, Weak};
use std::time::Duration;
use tauri::Emitter;

#[derive(Default)]
struct RefreshLocks {
    exchange: tokio::sync::Mutex<()>,
    metadata: tokio::sync::Mutex<()>,
}

static LOCKS: LazyLock<Mutex<BTreeMap<String, Weak<RefreshLocks>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn locks_for(id: &str) -> Arc<RefreshLocks> {
    let mut locks = LOCKS.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(existing) = locks.get(id).and_then(Weak::upgrade) {
        return existing;
    }
    locks.retain(|_, lock| lock.strong_count() > 0);
    let locks_for_account = Arc::new(RefreshLocks::default());
    locks.insert(id.to_owned(), Arc::downgrade(&locks_for_account));
    locks_for_account
}

fn needs_exchange(account: &TraeAccount, for_launch: bool) -> bool {
    !for_launch
        || account.access_token.trim().is_empty()
        || should_refresh_token_by_official_window(account)
}

fn refresh_client() -> Result<reqwest::Client, String> {
    crate::utils::http::account_proxy_builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("创建 HTTP 客户端失败: {error}"))
}

fn same_session(before: &TraeAccount, current: &TraeAccount) -> bool {
    before.id == current.id
        && before.created_at == current.created_at
        && before.user_id == current.user_id
        && before.access_token == current.access_token
        && before.refresh_token == current.refresh_token
        && resolve_account_platform_kind(before) == resolve_account_platform_kind(current)
}

// 只将本次请求负责的字段合并到最新账号，避免后台响应覆盖新登录、切号或用户编辑。
fn merge_refresh(
    current: &mut TraeAccount,
    before: &TraeAccount,
    next: TraeAccount,
    credentials: bool,
) -> bool {
    if !same_session(before, current) {
        return false;
    }
    if credentials {
        current.access_token = next.access_token;
        current.refresh_token = next.refresh_token;
        current.trae_auth_raw = next.trae_auth_raw;
        current.token_type = next.token_type;
        current.expires_at = next.expires_at;
    } else {
        if current.usage_updated_at != before.usage_updated_at
            || current.quota_query_last_error_at != before.quota_query_last_error_at
            || current.last_switched_at != before.last_switched_at
        {
            return false;
        }
        current.email = next.email;
        current.nickname = next.nickname;
        current.user_id = next.user_id;
        current.trae_profile_raw = next.trae_profile_raw;
        current.trae_server_raw = next.trae_server_raw;
        current.status = next.status;
        current.status_reason = next.status_reason;
        current.trae_entitlement_raw = next.trae_entitlement_raw;
        current.trae_usage_raw = next.trae_usage_raw;
        current.plan_type = next.plan_type;
        current.plan_reset_at = next.plan_reset_at;
        current.usage_updated_at = next.usage_updated_at;
        current.quota_query_last_error = next.quota_query_last_error;
        current.quota_query_last_error_at = next.quota_query_last_error_at;
        current.last_used = current.last_used.max(next.last_used);
    }
    true
}

async fn commit_refresh(
    before: TraeAccount,
    next: TraeAccount,
    credentials: bool,
) -> Result<TraeAccount, String> {
    tokio::task::spawn_blocking(move || {
        // 官方客户端可能在查询期间轮换了凭据。此时若写入旧快照，会把账号文件
        // 的修改时间推到 storage.json 之后，下次启动便无法识别客户端的新凭据。
        if !credentials {
            if let Some(saved_at) = saved_account_modified_at(&before) {
                let paths = collect_storage_paths_for_account_sync(&before);
                let mut local = before.clone();
                if sync_account_from_storage_candidates(&mut local, paths, saved_at) {
                    logger::log_info("[Trae] 客户端登录态已更新，跳过旧账号资料回写");
                    return load_account(&before.id).ok_or_else(|| "账号不存在".to_string());
                }
            }
        }
        let _lock = TRAE_ACCOUNT_INDEX_LOCK
            .lock()
            .map_err(|_| "获取 Trae 账号锁失败")?;
        let _storage_lock = index_store()?.lock_writes()?;
        let mut current = load_account(&before.id).ok_or("账号不存在")?;
        if !merge_refresh(&mut current, &before, next, credentials) {
            return Ok(current);
        }
        let mut index = load_account_index_checked()?;
        save_account_file_indexed(&current, &mut index)?;
        refresh_summary(&mut index, &current);
        save_account_index(&index)?;
        Ok(current)
    })
    .await
    .map_err(|error| error.to_string())?
}

// 手动刷新和保活也使用这把锁。交换成功后立即落盘并释放，启动不等待资料查询。
pub(super) async fn prepare_credentials(
    account_id: &str,
    for_launch: bool,
) -> Result<(TraeAccount, Option<Option<PathBuf>>), String> {
    let locks = locks_for(account_id);
    let _guard = locks.exchange.lock().await;
    let id = account_id.to_owned();
    let (account, protected, exchange) = tokio::task::spawn_blocking(move || {
        let mut account = load_account(&id).ok_or("账号不存在")?;
        let _ = prepare_account_tokens_before_exchange(&mut account);
        if !needs_exchange(&account, for_launch) {
            return Ok::<_, String>((account, None, false));
        }
        let accounts = list_accounts_checked().unwrap_or_else(|_| vec![account.clone()]);
        let protected = is_account_protected_from_token_refresh(&id, &accounts);
        let exchange = protected.is_none();
        Ok((account, protected, exchange))
    })
    .await
    .map_err(|error| error.to_string())??;
    if !exchange {
        return Ok((account, protected));
    }
    let platform = resolve_account_platform_kind(&account).provider_key();
    let mut updated = account.clone();
    crate::modules::platform_account_proxy::with_route(platform, account_id, async {
        exchange_credentials(&mut updated, &refresh_client()?).await
    })
    .await?;
    Ok((commit_refresh(account, updated, true).await?, None))
}

pub(crate) async fn prepare_for_launch(account_id: &str) -> Result<(), String> {
    prepare_credentials(account_id, true).await.map(|_| ())
}

fn requires_login_repair(verdict: Option<&TraeCheckLoginVerdict>) -> bool {
    verdict.is_some_and(|result| !result.is_valid)
}

fn target_is_idle_and_bound(path: &Path, account: &TraeAccount) -> Result<bool, String> {
    use crate::modules::{process, trae_instance};
    let platform = resolve_account_platform_kind(account);
    let store = trae_instance::load_instance_store_for_platform(platform)?;
    let (bound, pid, dir) =
        if storage_paths_equivalent(path, &get_default_trae_storage_path_for_platform(platform)?) {
            let settings = &store.default_settings;
            (settings.bind_account_id.as_deref(), settings.last_pid, None)
        } else if let Some(instance) = store.instances.iter().find(|instance| {
            storage_paths_equivalent(
                path,
                &trae_instance::build_storage_json_path(&instance.user_data_dir),
            )
        }) {
            (
                instance.bind_account_id.as_deref(),
                instance.last_pid,
                Some(instance.user_data_dir.as_str()),
            )
        } else {
            return Ok(false);
        };
    if bound.map(str::trim) != Some(account.id.as_str())
        || process::resolve_trae_pid_for_platform(pid, dir, platform).is_some()
        || is_account_protected_from_token_refresh(&account.id, &list_accounts_checked()?).is_some()
    {
        return Ok(false);
    }
    Ok(load_account(&account.id).is_some_and(|current| {
        same_session(&current, account) && current.last_switched_at == account.last_switched_at
    }))
}

pub(super) fn repair_snapshot(
    path: &Path,
    account: &TraeAccount,
) -> Result<Option<(Value, [u8; 32])>, String> {
    let bytes = fs::read(path).map_err(|err| err.to_string())?;
    let root = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
    let payload = payload_from_storage_root(&root)?;
    if payload.access_token != account.access_token
        || payload.refresh_token != account.refresh_token
        || !runtime_payload_matches_account_platform(account, &payload)
        || !account_matches_import_identity(
            account,
            normalize_non_empty(payload.user_id.as_deref()).as_deref(),
            normalize_identity_email(Some(&payload.email)).as_deref(),
        )
    {
        return Ok(None);
    }
    Ok(Some((root, sha2::Sha256::digest(&bytes).into())))
}

fn write_repaired_auth(
    path: &Path,
    (mut root, expected_hash): (Value, [u8; 32]),
    account: &TraeAccount,
) -> Result<bool, String> {
    crate::modules::atomic_write::write_string_atomic_if_hash_matches(path, expected_hash, || {
        let root_obj = root.as_object_mut().ok_or("Trae storage.json 格式非法")?;
        let (key, _, _) = resolve_storage_keys_for_inject(root_obj);
        write_storage_auth_fields(root_obj, key, account)?;
        serde_json::to_string_pretty(&root).map_err(|err| err.to_string())
    })
}

async fn repair_invalid_login(
    account: &TraeAccount,
    storage_path: PathBuf,
    client: &reqwest::Client,
) -> Result<Option<TraeAccount>, String> {
    // 已有手动刷新时让它先完成。先锁再读，避免检查期间凭据已被其他入口轮换。
    let locks = locks_for(&account.id);
    let Ok(guard) = locks.exchange.try_lock() else {
        return Ok(None);
    };
    let original = account.clone();
    let path = storage_path.clone();
    let snapshot = tokio::task::spawn_blocking(move || {
        if !target_is_idle_and_bound(&path, &original)? {
            return Ok(None);
        }
        repair_snapshot(&path, &original)
    })
    .await
    .map_err(|err| err.to_string())??;
    let Some(snapshot) = snapshot else {
        return Ok(None);
    };
    let mut repaired = account.clone();
    exchange_credentials(&mut repaired, client).await?;
    let saved = commit_refresh(account.clone(), repaired.clone(), true).await?;
    drop(guard);
    if !same_session(&saved, &repaired) || saved.last_switched_at != account.last_switched_at {
        return Ok(None);
    }
    // 网络期间实例可能已重新启动、切号或被官方客户端更新。仅修复原来的凭据字段。
    let current = saved.clone();
    let result = tokio::task::spawn_blocking(move || {
        if !target_is_idle_and_bound(&storage_path, &current)? {
            return Ok(false);
        }
        refuse_inject_if_storage_live(&storage_path, &current.id)?;
        write_repaired_auth(&storage_path, snapshot, &current)
    })
    .await
    .map_err(|err| err.to_string())?;
    match result {
        Ok(true) => logger::log_info("[Trae CheckLogin] 已修复原实例登录态"),
        Ok(false) => logger::log_info("[Trae CheckLogin] 实例状态已变化，跳过凭据回写"),
        Err(err) => logger::log_warn(&format!("[Trae CheckLogin] 静默刷新后回写失败: {err}")),
    }
    Ok(Some(saved))
}

pub(super) async fn refresh_metadata(
    mut account: TraeAccount,
    repair_target: Option<PathBuf>,
) -> Result<TraeAccount, String> {
    let platform = resolve_account_platform_kind(&account).provider_key();
    let id = account.id.clone();
    let mut updated = account.clone();
    crate::modules::platform_account_proxy::with_route(platform, &id, async {
        let client = refresh_client()?;
        let mut check_after_profile = repair_target.is_none();
        if let Some(path) = repair_target {
            let verdict = refresh_login_status(&mut updated).await;
            if requires_login_repair(verdict.as_ref()) {
                match repair_invalid_login(&account, path, &client).await {
                    Ok(Some(repaired)) => {
                        account = repaired;
                        updated = account.clone();
                        check_after_profile = true;
                    }
                    Ok(None) => {
                        logger::log_info("[Trae CheckLogin] 实例正在运行或目标已变化，跳过静默刷新")
                    }
                    Err(err) => {
                        logger::log_warn(&format!("[Trae CheckLogin] 启动后静默刷新失败: {err}"))
                    }
                }
            }
        }
        refresh_account_profile(&mut updated, &client).await;
        if check_after_profile {
            let _ = refresh_login_status(&mut updated).await;
        }
        let cookie = pick_cookie_from_account(&updated);
        refresh_quota_snapshot(&mut updated, &client, cookie.as_deref()).await;
        Ok(())
    })
    .await?;
    commit_refresh(account, updated, false).await
}

pub(crate) fn schedule_metadata(account_id: Option<&str>, user_data_dir: &str) {
    let path = crate::modules::trae_instance::build_storage_json_path(user_data_dir);
    let Some(id) = account_id.filter(|id| !id.is_empty()).map(str::to_owned) else {
        return;
    };
    let locks = locks_for(&id);
    tauri::async_runtime::spawn(async move {
        let Ok(_guard) = locks.metadata.try_lock() else {
            return;
        };
        let target = id.clone();
        let result = async {
            let account = tokio::task::spawn_blocking(move || load_account(&target))
                .await
                .map_err(|error| error.to_string())?
                .ok_or("账号不存在")?;
            refresh_metadata(account, Some(path)).await
        }
        .await;
        match result {
            Ok(account) => {
                if let Some(app) = crate::get_app_handle() {
                    let _ = app.emit(
                        "accounts:changed",
                        serde_json::json!({
                            "platformId": resolve_account_platform_kind(&account).provider_key(),
                            "accountId": id, "reason": "refresh",
                        }),
                    );
                    let _ = crate::modules::tray::update_tray_menu(app);
                }
            }
            Err(error) => logger::log_warn(&format!(
                "[Trae] 启动后后台刷新失败: account_id={id}, error={error}"
            )),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(platform: &str) -> TraeAccount {
        serde_json::from_value(serde_json::json!({
            "id": "fixture",
            "user_id": "owner",
            "email": "owner@example.test",
            "access_token": "access",
            "refresh_token": "refresh",
            "trae_auth_raw": {"platformId": platform},
            "expires_at": chrono::Utc::now().timestamp() + 7 * 86400,
            "created_at": 1,
            "last_used": 1,
        }))
        .unwrap()
    }

    #[test]
    fn launch_repairs_only_explicit_login_failures() {
        let repair = |value| requires_login_repair(Some(&evaluate_check_login_response(&value)));
        assert!(!requires_login_repair(None));
        assert!(!repair(serde_json::json!({"Result": {"IsLogin": true}})));
        assert!(!repair(serde_json::json!({"error": {"code": "500"}})));
        assert!(repair(serde_json::json!({"Result": {"IsLogin": false}})));
        for code in ["20324", "20101", "20315", "20125", "20126"] {
            assert!(repair(serde_json::json!({
                "ResponseMetadata": {"Error": {"Code": code}}
            })));
        }
    }

    #[test]
    fn login_repair_never_replaces_a_switched_or_rotated_storage() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("storage.json");
        let account = fixture("trae");
        let mut root = serde_json::json!({
            (TRAE_STORAGE_AUTH_KEY): {
                "platformId": "trae", "userId": "owner", "email": "owner@example.test",
                "accessToken": "access", "refreshToken": "refresh"
            },
            "other": true
        });
        fs::write(&path, root.to_string()).unwrap();
        let snapshot = repair_snapshot(&path, &account).unwrap().unwrap();
        assert!(repair_snapshot(&path, &fixture("trae_cn"))
            .unwrap()
            .is_none());
        root[TRAE_STORAGE_AUTH_KEY]["refreshToken"] = "rotated".into();
        fs::write(&path, root.to_string()).unwrap();
        assert!(repair_snapshot(&path, &account).unwrap().is_none());
        root[TRAE_STORAGE_AUTH_KEY]["refreshToken"] = "refresh".into();
        root[TRAE_STORAGE_AUTH_KEY]["userId"] = "other-owner".into();
        fs::write(&path, root.to_string()).unwrap();
        assert!(repair_snapshot(&path, &account).unwrap().is_none());
        assert!(!write_repaired_auth(&path, snapshot, &account).unwrap());
        assert_eq!(read_storage_json(&path).unwrap(), root);
    }

    #[test]
    fn launch_skips_fresh_tokens_and_respects_the_official_refresh_window() {
        for platform in ["trae", "trae_cn", "trae_solo", "trae_solo_cn"] {
            let mut account = fixture(platform);
            assert_eq!(
                resolve_account_platform_kind(&account).provider_key(),
                platform
            );
            assert!(!needs_exchange(&account, true));
            assert!(needs_exchange(&account, false));
            account.expires_at = Some(chrono::Utc::now().timestamp() + 60);
            assert!(needs_exchange(&account, true));
            account.expires_at = None;
            assert!(needs_exchange(&account, true));
        }
    }

    #[test]
    fn metadata_does_not_overwrite_new_credentials_or_newer_quota() {
        let before = fixture("trae_cn");
        let mut next = before.clone();
        next.plan_type = Some("new".into());
        let mut current = before.clone();
        current.refresh_token = Some("rotated".into());
        assert!(!merge_refresh(&mut current, &before, next.clone(), false));
        assert_eq!(current.refresh_token.as_deref(), Some("rotated"));
        assert_eq!(current.plan_type, None);
        current = before.clone();
        current.usage_updated_at = Some(42);
        assert!(!merge_refresh(&mut current, &before, next.clone(), false));
        current = before.clone();
        current.last_switched_at = Some(42);
        assert!(!merge_refresh(&mut current, &before, next.clone(), false));
        current = before.clone();
        current.tags = Some(vec!["edited".into()]);
        assert!(merge_refresh(&mut current, &before, next, false));
        assert_eq!(current.plan_type.as_deref(), Some("new"));
        assert_eq!(current.tags.unwrap(), ["edited"]);
    }

    #[test]
    fn token_rotation_does_not_replace_a_new_login_or_other_account_metadata() {
        let before = fixture("trae");
        let mut next = before.clone();
        next.refresh_token = Some("rotated".into());
        let mut current = before.clone();
        current.plan_type = Some("live".into());
        assert!(merge_refresh(&mut current, &before, next.clone(), true));
        assert_eq!(current.plan_type.as_deref(), Some("live"));
        assert_eq!(current.refresh_token.as_deref(), Some("rotated"));
        assert!(!merge_refresh(&mut current, &before, next.clone(), true));
        let mut other_platform = fixture("trae_cn");
        assert!(!merge_refresh(&mut other_platform, &before, next, true));
    }

    #[tokio::test]
    async fn background_metadata_never_holds_the_credential_exchange_lock() {
        let locks = locks_for("test-guard");
        let _metadata = locks.metadata.lock().await;
        assert!(locks_for("test-guard").metadata.try_lock().is_err());
        let _credentials = locks.exchange.try_lock().unwrap();
        assert!(locks_for("test-guard").exchange.try_lock().is_err());
        assert!(locks_for("other-account").exchange.try_lock().is_ok());
    }
}
