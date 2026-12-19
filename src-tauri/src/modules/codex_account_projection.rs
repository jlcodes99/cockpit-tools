// Codex 账号模块：Auth projection, bundle writing and managed sidecar persistence。
// 通过 include! 保持原 modules::codex_account 作用域，完整保留私有调用关系。
#[path = "codex_external_bridge.rs"]
mod external_bridge;

/// 获取当前激活的账号（基于 Tools 显式 current_account_id）
pub fn get_current_account() -> Option<CodexAccount> {
    let base_dir = get_codex_home();
    get_current_account_from_loaded(
        load_account_index(),
        |account_id| load_account(account_id),
        &base_dir,
    )
}

fn get_current_account_from_loaded(
    index: CodexAccountIndex,
    mut load: impl FnMut(&str) -> Option<CodexAccount>,
    base_dir: &Path,
) -> Option<CodexAccount> {
    let current_id = index.current_account_id?;
    let mut account = load(&current_id)?;

    if account.is_api_key_auth() {
        let original = account.clone();
        if let Err(error) = sync_api_key_account_from_local_state(&mut account, base_dir) {
            logger::log_warn(&format!("同步当前 API Key 账号本地状态失败，保留已有账号: {error}"));
            account = original;
        }
    }
    Some(account)
}

fn is_codex_auth_token_payload_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "access_token"
            | "refresh_token"
            | "id_token"
            | "session_id"
            | "expired"
            | "last_refresh"
            | "expires_in"
            | "timestamp"
            | "token_type"
            | "user_code"
            | "verification_uri"
            | "verification_uri_complete"
            | "openai_api_key"
            | "personal_access_token"
            | "tokens"
            | "agent_identity"
            | "agentidentity"
            | "auth_mode"
            | "authmode"
            | "base_url"
            | "api_base_url"
            | "apibaseurl"
    )
}

fn is_codex_auth_account_identity_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "email"
            | "account_email"
            | "accountemail"
            | "account_name"
            | "accountname"
            | "account_id"
            | "accountid"
            | "chatgpt_account_id"
            | "chatgptaccountid"
            | "chatgpt_user_id"
            | "chatgptuserid"
            | "user_id"
            | "userid"
            | "type"
    )
}

fn should_drop_existing_auth_metadata_key(key: &str) -> bool {
    is_codex_auth_token_payload_key(key) || is_codex_auth_account_identity_key(key)
}

fn read_existing_auth_file_object(
    base_dir: &Path,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    match read_configured_codex_auth_value(base_dir).ok()?? {
        serde_json::Value::Object(map) => Some(map),
        _ => None,
    }
}

fn merge_existing_auth_file_value(
    existing: Option<serde_json::Map<String, serde_json::Value>>,
    mut next: serde_json::Value,
) -> (serde_json::Value, bool) {
    if let Some(previous) = &existing {
        codex_login_metadata::preserve_unchanged_login_metadata(previous, &mut next);
    }
    // A normal launch rewrites last_refresh even when the actual credentials are
    // unchanged. It must not repeatedly ask users to restart the same daemon.
    let changed = existing.as_ref().is_none_or(|previous| {
        [
            "auth_mode",
            "OPENAI_API_KEY",
            "tokens",
            "agent_identity",
            "personal_access_token",
        ]
        .iter()
        .any(|key| previous.get(*key) != next.get(*key))
    });

    let mut merged = existing.unwrap_or_default();
    let stale_keys: Vec<String> = merged
        .keys()
        .filter(|key| should_drop_existing_auth_metadata_key(key))
        .cloned()
        .collect();
    for key in stale_keys {
        merged.remove(&key);
    }
    if let serde_json::Value::Object(next_map) = next {
        for (key, value) in next_map {
            merged.insert(key, value);
        }
    }
    (serde_json::Value::Object(merged), changed)
}

fn build_merged_auth_file_value(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<(serde_json::Value, bool), String> {
    let next = build_auth_file_value(account)?;
    let existing = read_existing_auth_file_object(base_dir);
    Ok(merge_existing_auth_file_value(existing, next))
}

#[cfg(test)]
#[test]
fn unchanged_oauth_login_preserves_metadata_without_signalling_a_credential_change() {
    use serde_json::json;

    let next = json!({"auth_mode": "chatgpt", "last_refresh": 2, "tokens": {
        "id_token": "id", "access_token": "access", "refresh_token": "refresh",
    }});
    let mut old = next.clone();
    old["last_refresh"] = json!(1);
    old["tokens"]["login_owner_id"] = json!("owner");
    old["tokens"]["oauth_provenance"] =
        json!({"issuer": "https://example.org", "client_id": "cli"});
    // Keyring reads pass through CodexAuthFile before reaching the same merge.
    let typed: CodexAuthFile = serde_json::from_value(old.clone()).unwrap();
    let mut stored = serde_json::to_value(typed).unwrap();
    stored["extension"] = json!(42);
    let (merged, changed) = merge_existing_auth_file_value(stored.as_object().cloned(), next);
    assert!(!changed);
    assert_eq!(merged["tokens"], old["tokens"]);
    assert_eq!(merged["extension"], 42);
    assert_eq!(merged["last_refresh"], 2);

    let (switched, changed) = merge_existing_auth_file_value(
        merged.as_object().cloned(),
        json!({"auth_mode": "apikey", "OPENAI_API_KEY": "example"}),
    );
    assert!(changed);
    assert!(switched.get("tokens").is_none());
}

fn build_auth_file_value(account: &CodexAccount) -> Result<serde_json::Value, String> {
    reject_chatgpt_plan_client_injection(account)?;
    if account.is_api_key_auth() {
        let api_key = normalize_optional_ref(account.openai_api_key.as_deref())
            .ok_or("API Key 账号缺少 OPENAI_API_KEY")?;
        return Ok(serde_json::json!({
            "auth_mode": API_KEY_AUTH_MODE,
            "OPENAI_API_KEY": api_key,
        }));
    }

    if let Some(identity) = account.agent_identity.clone() {
        return Ok(serde_json::json!({
            "auth_mode": "agentIdentity",
            "agent_identity": normalize_agent_identity(identity)?,
        }));
    }

    if account.tokens.access_token.trim().is_empty() {
        return Err("OAuth 账号缺少 access_token，无法写入 auth.json".to_string());
    }

    // Access-token-only accounts: prefer official personal_access_token shape
    // (no empty id_token / fabricated refresh) when neither id nor refresh exist.
    if account.tokens.id_token.trim().is_empty()
        && normalize_optional_ref(account.tokens.refresh_token.as_deref()).is_none()
    {
        // 官方 personal access token 形态：只写凭据字段，不写 auth_mode（兼容旧版 Codex 反序列化）。
        return Ok(serde_json::json!({
            "OPENAI_API_KEY": null,
            "personal_access_token": account.tokens.access_token,
        }));
    }

    // 与官方 codex `AuthDotJson` 一致：last_refresh 由 chrono 默认序列化（纳秒为 0 时不带小数位）。
    let last_refresh = account
        .token_updated_at
        .and_then(|timestamp| chrono::DateTime::<chrono::Utc>::from_timestamp(timestamp, 0))
        .and_then(|value| serde_json::to_value(value).ok());
    let value = serde_json::to_value(CodexAuthFile {
        auth_mode: Some(CODEX_AUTH_MODE_CHATGPT.to_string()),
        openai_api_key: Some(serde_json::Value::Null),
        base_url: None,
        tokens: Some(CodexAuthTokens {
            oauth_provenance: None,
            login_owner_id: None,
            id_token: account.tokens.id_token.clone(),
            access_token: account.tokens.access_token.clone(),
            // Codex CLI's auth.json parser requires the refresh_token key to
            // exist even for access-token-only accounts. Use an empty string so
            // Cockpit can switch short-lived opaque `at-...` credentials without
            // inventing a refresh token that would be sent to OAuth refresh.
            refresh_token: Some(
                normalize_optional_ref(account.tokens.refresh_token.as_deref()).unwrap_or_default(),
            ),
            // Missing id_token metadata must not discard an available workspace identity.
            // Preserve an explicit stored identity; otherwise use the access-token claim.
            account_id: normalize_optional_ref(account.account_id.as_deref()).or_else(|| {
                extract_chatgpt_account_id_from_access_token(&account.tokens.access_token)
            }),
        }),
        agent_identity: None,
        personal_access_token: None,
        last_refresh,
    })
    .map_err(|e| format!("auth.json 序列化失败: {}", e))?;
    Ok(value)
}

#[cfg(target_os = "macos")]
fn build_codex_keychain_account(base_dir: &Path) -> String {
    let resolved_home = fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
    let mut hasher = Sha256::new();
    hasher.update(resolved_home.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let digest_hex = format!("{:x}", digest);
    format!("cli|{}", &digest_hex[..16])
}

/// 判断指定 profile 是否已有官方安全存储凭据。
///
/// macOS 只查询条目是否存在，不读取密钥。Windows 检查加密文件或直接凭据条目，
/// 不解密加密文件；仅用于失败后的凭据保留判断。
pub(crate) fn codex_keychain_entry_exists_for_dir(base_dir: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let keychain_account = build_codex_keychain_account(base_dir);
        if let Ok(output) = std::process::Command::new("security")
            .arg("find-generic-password")
            .arg("-s")
            .arg(CODEX_KEYCHAIN_SERVICE)
            .arg("-a")
            .arg(&keychain_account)
            .output()
        {
            if output.status.success() {
                return true;
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        return windows_auth_store::credentials_present(base_dir);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = base_dir;
    }
    false
}

/// 删除指定 profile 目录对应的官方钥匙串条目（macOS）。
///
/// 返回值表示「本次确实删除了一条」：条目不存在时按“无需删除”处理，
/// 供临时登录结束后清理使用，避免登录凭据残留在钥匙串里。
pub(crate) fn delete_codex_keychain_entry_for_dir(base_dir: &Path) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let keychain_account = build_codex_keychain_account(base_dir);
        let output = std::process::Command::new("security")
            .arg("delete-generic-password")
            .arg("-s")
            .arg(CODEX_KEYCHAIN_SERVICE)
            .arg("-a")
            .arg(&keychain_account)
            .output()
            .map_err(|e| format!("执行 security 命令失败: {}", e))?;
        if output.status.success() {
            logger::log_info(&format!(
                "[Codex临时登录] 已清理 keychain 登录信息: service={}, account={}",
                CODEX_KEYCHAIN_SERVICE, keychain_account
            ));
            return Ok(true);
        }

        let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
        if stderr.contains("could not be found")
            || stderr.contains("item not found")
            || stderr.contains("secitemnotfound")
        {
            return Ok(false);
        }
        return Err(format!(
            "删除 Codex keychain 失败: status={}, stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    #[cfg(target_os = "windows")]
    {
        return windows_auth_store::delete(base_dir);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = base_dir;
    }
    #[allow(unreachable_code)]
    Ok(false)
}

#[cfg(target_os = "macos")]
fn write_codex_keychain_value_to_dir(
    base_dir: &Path,
    payload: &serde_json::Value,
) -> Result<(), String> {
    let secret = serde_json::to_string(&payload)
        .map_err(|e| format!("序列化 Codex keychain 数据失败: {}", e))?;
    let keychain_account = build_codex_keychain_account(base_dir);

    let output = std::process::Command::new("security")
        .arg("add-generic-password")
        .arg("-U")
        .arg("-s")
        .arg(CODEX_KEYCHAIN_SERVICE)
        .arg("-a")
        .arg(&keychain_account)
        .arg("-w")
        .arg(&secret)
        .output()
        .map_err(|e| format!("执行 security 命令失败: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "写入 Codex keychain 失败: status={}, stderr={}, stdout={}",
            output.status,
            if stderr.trim().is_empty() {
                "<empty>"
            } else {
                stderr.trim()
            },
            if stdout.trim().is_empty() {
                "<empty>"
            } else {
                stdout.trim()
            }
        ));
    }

    logger::log_info(&format!(
        "[Codex切号] 已更新 keychain 登录信息: service={}, account={}",
        CODEX_KEYCHAIN_SERVICE, keychain_account
    ));
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn write_codex_keychain_value_to_dir(
    _base_dir: &Path,
    _payload: &serde_json::Value,
) -> Result<(), String> {
    Err("当前平台尚未实现 Codex keyring 写入".to_string())
}

#[cfg(target_os = "windows")]
fn write_codex_keychain_value_to_dir(
    base_dir: &Path,
    payload: &serde_json::Value,
) -> Result<(), String> {
    windows_auth_store::write(base_dir, payload)
}

fn is_disk_full_io_error(error: &std::io::Error) -> bool {
    matches!(error.raw_os_error(), Some(28) | Some(112))
}

fn is_disk_full_error_message(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("disk_full:")
        || lower.contains("os error 28")
        || lower.contains("os error 112")
        || lower.contains("no space left on device")
        || lower.contains("not enough space on the disk")
        || lower.contains("磁盘空间不足")
}

fn format_io_error(action: &str, path: &Path, error: &std::io::Error) -> String {
    if is_disk_full_io_error(error) {
        return format!(
            "{}:{}失败: path={}, 磁盘空间不足，请清理磁盘后重试",
            DISK_FULL_ERROR_CODE,
            action,
            path.display()
        );
    }
    if let Some(error) = crate::modules::windows_operation::format_permission_io_error(
        "write_file",
        action,
        path.to_string_lossy().as_ref(),
        error,
    ) {
        return error;
    }
    format!("{}失败: path={}, error={}", action, path.display(), error)
}

fn build_temp_file_path(parent: &Path, target: &Path, suffix: &str) -> PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    parent.join(format!(
        ".{}.tmp.{}.{}.{}",
        target
            .file_name()
            .and_then(|item| item.to_str())
            .unwrap_or("file"),
        std::process::id(),
        unique,
        suffix
    ))
}

fn write_string_atomic(path: &Path, content: &str) -> Result<(), String> {
    crate::modules::atomic_write::write_string_atomic(path, content)
}

fn build_managed_projection_with_credential_owner(
    runtime_account: &CodexAccount,
    credential_account: &CodexAccount,
) -> CodexManagedAuthProjection {
    CodexManagedAuthProjection {
        version: CODEX_AUTH_PROJECTION_VERSION,
        writer: CODEX_AUTH_PROJECTION_WRITER.to_string(),
        account_id: runtime_account.id.clone(),
        email: runtime_account.email.clone(),
        token_generation: runtime_account.token_generation,
        credential_account_id: Some(credential_account.id.clone()),
        credential_email: Some(credential_account.email.clone()),
        credential_token_generation: Some(credential_account.token_generation),
        written_at: now_timestamp(),
    }
}

fn build_managed_projection(account: &CodexAccount) -> CodexManagedAuthProjection {
    build_managed_projection_with_credential_owner(account, account)
}

fn managed_projection_credential_account_id(projection: &CodexManagedAuthProjection) -> &str {
    projection
        .credential_account_id
        .as_deref()
        .unwrap_or(projection.account_id.as_str())
}

fn write_managed_projection_value_to_dir(
    base_dir: &Path,
    projection: &CodexManagedAuthProjection,
) -> Result<(), String> {
    let content = serde_json::to_string_pretty(projection)
        .map_err(|e| format!("受管投影序列化失败: {}", e))?;
    write_string_atomic(&projection_path_for_dir(base_dir), &content)
        .map_err(|e| format!("写入受管投影失败: {}", e))
}

fn projection_path_for_dir(base_dir: &Path) -> PathBuf {
    base_dir.join(CODEX_AUTH_PROJECTION_FILE_NAME)
}

fn write_managed_projection_to_dir(base_dir: &Path, account: &CodexAccount) -> Result<(), String> {
    let projection = build_managed_projection(account);
    write_managed_projection_value_to_dir(base_dir, &projection)
}

fn write_managed_projection_with_credential_owner_to_dir(
    base_dir: &Path,
    runtime_account: &CodexAccount,
    credential_account: &CodexAccount,
) -> Result<(), String> {
    let projection =
        build_managed_projection_with_credential_owner(runtime_account, credential_account);
    write_managed_projection_value_to_dir(base_dir, &projection)
}

fn read_managed_projection_from_dir(base_dir: &Path) -> Option<CodexManagedAuthProjection> {
    let path = projection_path_for_dir(base_dir);
    let content = fs::read_to_string(path).ok()?;
    let projection: CodexManagedAuthProjection = serde_json::from_str(&content).ok()?;
    if projection.writer == CODEX_AUTH_PROJECTION_WRITER {
        Some(projection)
    } else {
        None
    }
}

fn persist_managed_projection_credential_owner(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<bool, String> {
    let Some(mut projection) = read_managed_projection_from_dir(base_dir) else {
        return Ok(false);
    };
    if projection.version >= CODEX_AUTH_PROJECTION_VERSION
        && projection.credential_account_id.as_deref() == Some(account.id.as_str())
        && projection.credential_email.as_deref() == Some(account.email.as_str())
        && projection.credential_token_generation == Some(account.token_generation)
    {
        return Ok(false);
    }

    projection.version = CODEX_AUTH_PROJECTION_VERSION;
    projection.credential_account_id = Some(account.id.clone());
    projection.credential_email = Some(account.email.clone());
    projection.credential_token_generation = Some(account.token_generation);
    projection.written_at = now_timestamp();
    write_managed_projection_value_to_dir(base_dir, &projection)?;
    Ok(true)
}

fn persist_managed_projection_credential_owner_best_effort(
    base_dir: &Path,
    account: &CodexAccount,
    context: &str,
) {
    match persist_managed_projection_credential_owner(base_dir, account) {
        Ok(true) => logger::log_info(&format!(
            "Codex 已记录受管投影凭据所有者: account_id={}, source_dir={}, context={}",
            account.id,
            base_dir.display(),
            context
        )),
        Ok(false) => {}
        Err(error) => logger::log_warn(&format!(
            "Codex 记录受管投影凭据所有者失败，继续使用已读取凭据: account_id={}, source_dir={}, context={}, error={}",
            account.id,
            base_dir.display(),
            context,
            error
        )),
    }
}

pub fn read_managed_projection_account_id_from_dir(base_dir: &Path) -> Option<String> {
    read_managed_projection_from_dir(base_dir).map(|projection| projection.account_id)
}

pub(crate) fn has_managed_oauth_api_projection(base_dir: &Path) -> bool {
    read_managed_projection_from_dir(base_dir).is_some_and(|projection| {
        projection.credential_account_id.as_deref().is_some_and(|owner| {
            !owner.is_empty() && owner != projection.account_id
        })
    })
}

/// Recognize the OAuth credential owner, not token bytes: the official client may
/// have rotated its refresh token since takeover. A stale projection alone is not
/// sufficient to claim a different account signed in by the user.
pub(crate) fn preserve_owned_oauth_auth_for_runtime(
    base_dir: &Path,
    runtime_account_id: &str,
    auth_text: &str,
) -> Result<bool, String> {
    let Some(projection) = read_managed_projection_from_dir(base_dir)
        .filter(|projection| projection.account_id == runtime_account_id)
    else {
        return Ok(false);
    };
    // Older combined projections without a credential owner cannot prove which
    // OAuth login the takeover wrote. Preserve such unknown credentials.
    let Some(owner_id) = projection.credential_account_id.as_deref() else {
        return Ok(false);
    };
    let Some(mut owner) = load_account(owner_id).filter(|account| !account.is_api_key_auth())
    else {
        return Ok(false);
    };
    let Some(snapshot) = serde_json::from_str::<CodexAuthFile>(auth_text)
        .ok()
        .and_then(load_local_oauth_snapshot_from_auth_file)
    else {
        return Ok(false);
    };
    if !local_oauth_snapshot_matches_account(&snapshot, &owner) {
        return Ok(false);
    }
    // Keep a rotated RT in the account authority before removing this projection.
    if should_accept_managed_authority_snapshot(&owner, &snapshot, base_dir)
        && apply_local_oauth_snapshot(&mut owner, &snapshot)
    {
        save_account(&owner)?;
    }
    Ok(true)
}

/// Restore identity from the backup without replaying an old refresh token when
/// that same identity is still live here or has newer credentials in the account store.
pub(crate) fn resolve_oauth_auth_backup_for_restore(
    backup_text: &str,
    current_text: Option<&str>,
) -> Result<String, String> {
    let snapshot_from_text = |text: &str| {
        serde_json::from_str::<CodexAuthFile>(text)
            .ok()
            .and_then(load_local_oauth_snapshot_from_auth_file)
    };
    let Some(backup) = snapshot_from_text(backup_text) else {
        return Ok(backup_text.to_string());
    };
    if let Some(current) = current_text.and_then(snapshot_from_text) {
        if current.email.eq_ignore_ascii_case(&backup.email)
            && current.account_id == backup.account_id
            && current.organization_id == backup.organization_id
            && current.user_id == backup.user_id
        {
            return Ok(current_text.unwrap_or(backup_text).to_string());
        }
    }
    let stored = load_account_index()
        .accounts
        .into_iter()
        .filter(|entry| entry.email.eq_ignore_ascii_case(&backup.email))
        .filter_map(|entry| load_account(&entry.id))
        .find(|account| {
            !account.is_api_key_auth() && local_oauth_snapshot_matches_account(&backup, account)
        });
    if let Some(account) = stored {
        if !should_accept_authority_snapshot(&account, &backup) {
            let existing = serde_json::from_str::<serde_json::Value>(backup_text)
                .ok()
                .and_then(|value| value.as_object().cloned());
            let (restored, _) =
                merge_existing_auth_file_value(existing, build_auth_file_value(&account)?);
            return serde_json::to_string_pretty(&restored)
                .map_err(|error| format!("序列化恢复的 OAuth 凭据失败: {error}"));
        }
    }
    Ok(backup_text.to_string())
}

fn ensure_directory_writable_for_import(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format_io_error("创建导入目录", path, &e))?;
    let probe_path = build_temp_file_path(path, path, "import-probe");
    write_import_probe(&probe_path, |file| fs::remove_file(file))
}

fn write_import_probe(
    path: &Path,
    cleanup: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), String> {
    fs::write(path, b"probe")
        .map_err(|e| format_io_error("导入前磁盘写入预检", path, &e))?;
    if let Err(error) = cleanup(path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            logger::log_warn(&format!("导入预检已写入，清理探测文件失败: path={}, error={error}", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn codex_import_probe_only_requires_successful_write() {
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("probe");
    write_import_probe(&probe, |_| Err(std::io::ErrorKind::PermissionDenied.into())).unwrap();
    assert_eq!(fs::read(&probe).unwrap(), b"probe");
    write_import_probe(&probe, |file| {
        fs::remove_file(file)?;
        fs::remove_file(file)
    }).unwrap();
    assert!(!probe.exists());
    assert!(write_import_probe(dir.path(), |_| panic!("write should fail first")).is_err());
}

fn ensure_storage_writable_for_import() -> Result<(), String> {
    let accounts_dir = get_accounts_dir();
    ensure_directory_writable_for_import(&accounts_dir)?;

    let index_path = get_accounts_storage_path();
    let index_dir = index_path
        .parent()
        .ok_or_else(|| format!("无法定位索引目录: {}", index_path.display()))?;
    ensure_directory_writable_for_import(index_dir)?;
    Ok(())
}

fn write_auth_json_value(auth_path: &Path, auth_value: &serde_json::Value) -> Result<(), String> {
    let content =
        serde_json::to_string_pretty(auth_value).map_err(|e| format!("序列化失败: {}", e))?;
    write_string_atomic(auth_path, &content).map_err(|e| {
        format!(
            "写入 auth.json 失败: path={}, error={}",
            auth_path.display(),
            e
        )
    })?;
    restrict_auth_file_permissions(auth_path);
    Ok(())
}

/// 官方 codex 以 0600 创建 `auth.json`（含 keyring 兜底文件），这里保持同等权限。
///
/// 原子写先落临时文件再 rename，权限受 umask 影响，因此写完必须显式收敛；
/// 备份文件保存同一份凭据，一并收敛。权限收敛失败只告警，不回滚已写入的凭据。
#[cfg(unix)]
fn restrict_auth_file_permissions(auth_path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let backup_path = auth_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| auth_path.with_file_name(format!("{}.bak", name)));

    for path in [Some(auth_path.to_path_buf()), backup_path]
        .into_iter()
        .flatten()
    {
        if !path.exists() {
            continue;
        }
        if let Err(error) = fs::set_permissions(&path, fs::Permissions::from_mode(0o600)) {
            logger::log_warn(&format!(
                "[Codex切号] 收敛凭据文件权限失败: path={}, error={}",
                path.display(),
                error
            ));
        }
    }
}

#[cfg(not(unix))]
fn restrict_auth_file_permissions(_auth_path: &Path) {}

fn remove_auth_json_after_keyring_write(auth_path: &Path) {
    match fs::remove_file(auth_path) {
        Ok(()) => logger::log_info(&format!(
            "[Codex切号] keyring 写入成功，已移除 auth.json fallback: {}",
            auth_path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => logger::log_warn(&format!(
            "[Codex切号] keyring 写入成功，但移除 auth.json fallback 失败: path={}, error={}",
            auth_path.display(),
            error
        )),
    }
}

pub(super) fn snapshot_profile_keychain(base_dir: &Path) -> Result<Option<Option<serde_json::Value>>, String> {
    if !matches!(codex_auth_credentials_store_mode(base_dir),
        CodexAuthCredentialsStoreMode::Keyring | CodexAuthCredentialsStoreMode::Auto)
    {
        return Ok(None);
    }
    let auth = read_codex_keychain_auth_file_from_dir(base_dir)?
        .map(serde_json::to_value).transpose().map_err(|error| error.to_string())?;
    Ok(Some(auth))
}

pub(super) fn restore_profile_keychain(base_dir: &Path, auth: Option<serde_json::Value>) -> Result<(), String> {
    match auth {
        Some(auth) => write_codex_keychain_value_to_dir(base_dir, &auth),
        None => delete_codex_keychain_entry_for_dir(base_dir).map(|_| ()),
    }
}

// A profile write may fail after auth.json or the keychain was updated (for
// example while writing the separate account projection). Track that boundary
// within this switch only, without retaining credentials or rereading a keychain.
tokio::task_local! {
    static SWITCH_AUTH_WRITE: (PathBuf, std::sync::Arc<std::sync::atomic::AtomicBool>);
}

pub(crate) async fn observe_switch_auth_write<T>(
    profile: &Path,
    operation: impl std::future::Future<Output = T>,
) -> (T, bool) {
    let changed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let result = SWITCH_AUTH_WRITE.scope((profile.to_owned(), changed.clone()), operation).await;
    (result, changed.load(std::sync::atomic::Ordering::Relaxed))
}

fn record_switch_auth_write(base_dir: &Path) {
    let _ = SWITCH_AUTH_WRITE.try_with(|(profile, changed)| {
        if profile == base_dir {
            changed.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

// Provider profiles are projected on a blocking worker, outside the caller's task.
pub(crate) fn spawn_profile_write<T: Send + 'static>(
    write: impl FnOnce() -> T + Send + 'static,
) -> tokio::task::JoinHandle<T> {
    let scope = SWITCH_AUTH_WRITE.try_with(Clone::clone).ok();
    tokio::task::spawn_blocking(move || match scope {
        Some(state) => SWITCH_AUTH_WRITE.sync_scope(state, write),
        None => write(),
    })
}

fn write_auth_value_to_configured_store(
    base_dir: &Path,
    auth_path: &Path,
    auth_value: &serde_json::Value,
) -> Result<&'static str, String> {
    match codex_auth_credentials_store_mode(base_dir) {
        CodexAuthCredentialsStoreMode::File => {
            write_auth_json_value(auth_path, auth_value)?;
            Ok("file")
        }
        CodexAuthCredentialsStoreMode::Ephemeral => Err("CODEX_AUTH_STORE_EPHEMERAL".to_string()),
        CodexAuthCredentialsStoreMode::Keyring => {
            write_codex_keychain_value_to_dir(base_dir, auth_value)?;
            remove_auth_json_after_keyring_write(auth_path);
            Ok("keyring")
        }
        CodexAuthCredentialsStoreMode::Auto => {
            match write_codex_keychain_value_to_dir(base_dir, auth_value) {
                Ok(()) => {
                    remove_auth_json_after_keyring_write(auth_path);
                    Ok("auto:keyring")
                }
                Err(error) => {
                    // A valid old secure-store entry would win over a new auth.json.
                    // Never report a successful fallback while that old entry exists.
                    if read_codex_keychain_auth_file_from_dir(base_dir)?.is_some() {
                        return Err(error);
                    }
                    write_auth_json_value(auth_path, auth_value)?;
                    Ok("auto:file")
                }
            }
        }
    }
}

pub fn write_auth_file_to_dir(base_dir: &Path, account: &CodexAccount) -> Result<(), String> {
    write_auth_file_to_dir_with_after_commit(base_dir, account, || {}, true)
}

fn write_auth_file_to_dir_with_after_commit(
    base_dir: &Path,
    account: &CodexAccount,
    after_commit: impl FnOnce(),
    cleanup_api_service_overrides: bool,
) -> Result<(), String> {
    // Inspect the previous auth before replacing it: this compatibility policy
    // applies only to OAuth -> OAuth, never to an old API Service/key route.
    let existing_auth = read_configured_codex_auth_value(base_dir).ok().flatten();
    let bridge_url = external_bridge::preserved_url(base_dir, account, existing_auth.as_ref());
    write_auth_file_to_dir_with_after_commit_and_bridge(
        base_dir,
        account,
        after_commit,
        bridge_url,
        cleanup_api_service_overrides,
    )
}

fn write_auth_file_to_dir_with_after_commit_and_bridge(
    base_dir: &Path,
    account: &CodexAccount,
    after_commit: impl FnOnce(),
    bridge_url: Option<String>,
    cleanup_api_service_overrides: bool,
) -> Result<(), String> {
    let auth_path = base_dir.join("auth.json");
    logger::log_info(&format!(
        "[Codex切号] 准备写入登录信息: account_id={}, email={}, target_dir={}, target_file={}",
        account.id,
        account.email,
        base_dir.display(),
        auth_path.display()
    ));

    crate::modules::codex_local_access::cleanup_provider_gateway_profile_model_overrides(base_dir)?;

    let (auth_file, credentials_changed) = build_merged_auth_file_value(base_dir, account)?;
    let auth_store = write_auth_value_to_configured_store(base_dir, &auth_path, &auth_file)?;
    if credentials_changed {
        after_commit();
    }

    let provider_config = if account.is_api_key_auth() {
        let provider_config = infer_api_provider_config(
            account.api_base_url.as_deref(),
            Some(account.api_provider_mode.clone()),
            account.api_provider_id.as_deref(),
            account.api_provider_name.as_deref(),
        );
        write_api_key_runtime_provider_to_config_toml(
            base_dir,
            account,
            &provider_config,
            false,
            true,
        )?;
        provider_config
    } else {
        let provider_config = ApiProviderConfig {
            mode: CodexApiProviderMode::OpenaiBuiltin,
            base_url: bridge_url,
            provider_id: None,
            provider_name: None,
        };
        write_api_provider_to_config_toml_with_options(
            base_dir,
            &provider_config,
            false,
            cleanup_api_service_overrides,
        )?;
        provider_config
    };

    // auth.json 与官方 forced_login_method 必须同为本次账号的登录方式，否则客户端会把
    // 有效凭据判定成未登录（切号直接不可用）。键值一致时不重复落盘。
    let login_method_aligned = apply_forced_login_method_to_config_toml(base_dir, account)?;

    logger::log_info(&format!(
        "[Codex切号] 已写入登录信息: account_id={}, auth_store={}, target_file={}, has_base_url={}, forced_login_method={}, login_method_aligned={}",
        account.id,
        auth_store,
        auth_path.display(),
        provider_config.base_url.is_some(),
        forced_login_method_for_account(account),
        login_method_aligned
    ));

    Ok(())
}

fn resolve_account_for_bundle_write(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<CodexAccount, String> {
    let _ = base_dir;
    let mut resolved = account.clone();
    if resolved.is_api_key_auth()
        || resolved.agent_identity.is_some()
        || resolved.tokens.id_token.trim().is_empty()
    {
        return Ok(resolved);
    }

    let (_, _, _, _, id_token_account_id, _) = extract_user_info(&resolved.tokens.id_token)
        .map_err(|error| format!("Codex OAuth id_token 无法解析，已取消写入: {}", error))?;
    let access_token_account_id =
        extract_chatgpt_account_id_from_access_token(&resolved.tokens.access_token);
    if let (Some(id_account_id), Some(access_account_id)) = (
        id_token_account_id.as_deref(),
        access_token_account_id.as_deref(),
    ) {
        if id_account_id != access_account_id {
            return Err(format!(
                "Codex OAuth 授权账号不一致，已取消写入: id_token_account_id={}, access_token_account_id={}",
                id_account_id, access_account_id
            ));
        }
    }

    // Derive account/workspace metadata from the token pair immediately before serialization.
    // This prevents stale library metadata from producing a valid access token combined with an
    // old ChatGPT-Account-Id, which the desktop cloud-config request treats as a relogin error.
    sync_identity_from_tokens(&mut resolved);
    Ok(resolved)
}

pub(crate) fn write_prepared_account_bundle_to_dir(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<(), String> {
    write_bundle_with_cli_daemon_notice(
        base_dir,
        |credentials_changed| {
            let write = write_prepared_account_bundle(base_dir, account, credentials_changed, true);
            if write.is_ok() || credentials_changed.get() {
                record_switch_auth_write(base_dir);
            }
            write
        },
        |complete| notify_after_account_bundle_write(base_dir, account, complete),
    )
}

pub(crate) fn write_saved_account_bundle_to_dir(
    base_dir: &Path, account_id: &str,
) -> Result<(), String> {
    let account = load_account(account_id).ok_or_else(|| format!("账号不存在: {account_id}"))?;
    if account.is_api_key_auth() {
        if let Some(oauth) = load_optional_bound_oauth_account_for_api_key(&account)? {
            return write_api_key_account_bundle_with_oauth_to_dir(base_dir, &account, &oauth);
        }
    }
    write_prepared_account_bundle_to_dir(base_dir, &account)
}

fn notify_after_account_bundle_write(base_dir: &Path, account: &CodexAccount, complete: bool) {
    if crate::modules::codex_local_access::is_local_access_runtime_account_id(&account.id) {
        crate::modules::codex_cli_daemon::after_profile_write(base_dir, false);
        return;
    }
    // The switch prepares the gateway's final model catalog after this bundle.
    if !complete || !crate::modules::codex_local_access::account_requires_provider_gateway(account) {
        crate::modules::codex_cli_daemon::after_profile_write(base_dir, complete);
    }
}

fn write_bundle_with_cli_daemon_notice(
    base_dir: &Path,
    write: impl FnOnce(&std::cell::Cell<bool>) -> Result<(), String>,
    notify: impl FnOnce(bool),
) -> Result<(), String> {
    let previous_provider = read_api_provider_from_config_toml(base_dir);
    let previous_account = read_managed_projection_account_id_from_dir(base_dir);
    let credentials_changed = std::cell::Cell::new(false);
    let result = write(&credentials_changed);
    let account_or_provider_changed = result.is_ok()
        && (previous_provider != read_api_provider_from_config_toml(base_dir)
            || previous_account != read_managed_projection_account_id_from_dir(base_dir));
    if credentials_changed.get() || account_or_provider_changed {
        notify(result.is_ok());
    }
    result
}

pub(crate) fn configured_provider_base_url(base_dir: &Path) -> Option<String> {
    read_api_provider_from_config_toml(base_dir).base_url
}

fn write_prepared_account_bundle(
    base_dir: &Path,
    account: &CodexAccount,
    credentials_changed: &std::cell::Cell<bool>,
    cleanup_api_service_overrides: bool,
) -> Result<(), String> {
    reject_chatgpt_plan_client_injection(account)?;
    let account = resolve_account_for_bundle_write(base_dir, account)?;
    write_auth_file_to_dir_with_after_commit(
        base_dir,
        &account,
        || credentials_changed.set(true),
        cleanup_api_service_overrides,
    )?;
    write_managed_projection_to_dir(base_dir, &account)?;
    sync_or_cleanup_managed_model_catalog_for_dir(base_dir, &account)?;
    Ok(())
}

fn validate_api_key_bound_oauth_account(
    api_key_account: &CodexAccount,
    bound_oauth_account_id: &str,
) -> Result<CodexAccount, String> {
    if !api_key_account.is_api_key_auth() {
        return Err("仅 API Key 账号支持绑定 OAuth 账号".to_string());
    }

    let bound_id = normalize_optional_ref(Some(bound_oauth_account_id))
        .ok_or_else(|| "请选择要绑定的 OAuth 账号".to_string())?;
    if bound_id == api_key_account.id {
        return Err("API Key 账号不能绑定自身".to_string());
    }

    let oauth_account =
        load_account(&bound_id).ok_or_else(|| format!("绑定的 OAuth 账号不存在: {}", bound_id))?;
    if oauth_account.is_api_key_auth() {
        return Err("只能绑定 OAuth 账号，不能绑定 API Key 账号".to_string());
    }
    if oauth_account.is_agent_identity_auth() {
        return Err("Agent Identity 账号仅用于 API 服务，不能作为 OAuth 绑定账号".to_string());
    }
    if !account_has_refresh_token(&oauth_account) {
        return Err("只能绑定带 refresh_token 的 OAuth 账号".to_string());
    }

    Ok(oauth_account)
}

fn load_optional_bound_oauth_account_for_api_key(
    api_key_account: &CodexAccount,
) -> Result<Option<CodexAccount>, String> {
    let Some(bound_id) = normalize_optional_ref(api_key_account.bound_oauth_account_id.as_deref())
    else {
        return Ok(None);
    };
    validate_api_key_bound_oauth_account(api_key_account, &bound_id).map(Some)
}

fn write_api_key_provider_override_to_config_toml(
    base_dir: &Path,
    api_key_account: &CodexAccount,
) -> Result<ApiProviderConfig, String> {
    let provider_config = infer_api_provider_config(
        api_key_account.api_base_url.as_deref(),
        Some(api_key_account.api_provider_mode.clone()),
        api_key_account.api_provider_id.as_deref(),
        api_key_account.api_provider_name.as_deref(),
    );
    write_api_key_runtime_provider_to_config_toml(
        base_dir,
        api_key_account,
        &provider_config,
        true,
        true,
    )?;
    Ok(provider_config)
}

/// 按账号当前模型目录刷新 profile 上的 provider 生图 header（有则写、无则清）。
fn refresh_api_key_provider_projection_in_dir(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<(), String> {
    if !account.is_api_key_auth() {
        return Ok(());
    }
    if account_uses_deepseek_cdp_injection(account) {
        return Ok(());
    }
    if let Some(oauth) = load_optional_bound_oauth_account_for_api_key(account)? {
        if !oauth.tokens.id_token.trim().is_empty() {
            write_api_key_provider_override_to_config_toml(base_dir, account)?;
            return Ok(());
        }
    }
    let provider_config = infer_api_provider_config(
        account.api_base_url.as_deref(),
        Some(account.api_provider_mode.clone()),
        account.api_provider_id.as_deref(),
        account.api_provider_name.as_deref(),
    );
    write_api_key_runtime_provider_to_config_toml(
        base_dir,
        account,
        &provider_config,
        false,
        false,
    )?;
    Ok(())
}

pub(crate) fn write_api_key_account_bundle_with_oauth_to_dir(
    base_dir: &Path,
    api_key_account: &CodexAccount,
    oauth_account: &CodexAccount,
) -> Result<(), String> {
    if !api_key_account.is_api_key_auth() {
        return Err("仅 API Key 账号支持 OAuth 绑定写入".to_string());
    }
    if oauth_account.is_api_key_auth() {
        return Err("API Key 账号绑定目标必须是 OAuth 账号".to_string());
    }
    if api_key_account.bound_oauth_account_id.as_deref() != Some(oauth_account.id.as_str()) {
        return Err("API Key 账号绑定的 OAuth 账号不匹配".to_string());
    }

    if oauth_account.tokens.id_token.trim().is_empty() {
        write_prepared_account_bundle_to_dir(base_dir, api_key_account)?;
        logger::log_info(&format!(
            "[Codex切号] 已写入 API Key 账号配置，绑定 OAuth 缺少 id_token，跳过 OAuth 登录态投影: api_account_id={}, oauth_account_id={}, target_dir={}",
            api_key_account.id,
            oauth_account.id,
            base_dir.display()
        ));
        return Ok(());
    }

    write_bundle_with_cli_daemon_notice(
        base_dir,
        |credentials_changed| {
            // The OAuth projection is intermediate when binding a local API Service key.
            write_prepared_account_bundle(
                base_dir,
                oauth_account,
                credentials_changed,
                !crate::modules::codex_local_access::is_local_access_runtime_account_id(
                    &api_key_account.id,
                ),
            )?;
            let provider_config =
                write_api_key_provider_override_to_config_toml(base_dir, api_key_account)?;
            // Two providers may share the exact same OAuth credentials. Only the
            // final provider override identifies this switch, not the OAuth write.
            record_switch_auth_write(base_dir);
            // Provider 归 API Key 账号，凭据及其刷新链归绑定的 OAuth 账号。
            write_managed_projection_with_credential_owner_to_dir(
                base_dir,
                api_key_account,
                oauth_account,
            )?;
            sync_or_cleanup_managed_model_catalog_for_dir(base_dir, api_key_account)?;
            logger::log_info(&format!(
            "[Codex切号] 已写入 API Key 账号绑定 OAuth 的组合配置: api_account_id={}, oauth_account_id={}, target_dir={}, has_base_url={}",
            api_key_account.id,
            oauth_account.id,
            base_dir.display(),
            provider_config.base_url.is_some()
            ));
            Ok(())
        },
        |complete| notify_after_account_bundle_write(base_dir, api_key_account, complete),
    )
}

pub fn write_account_bundle_to_dir(base_dir: &Path, account: &CodexAccount) -> Result<(), String> {
    if account.is_api_key_auth() {
        if let Some(oauth_account) = load_optional_bound_oauth_account_for_api_key(account)? {
            return write_api_key_account_bundle_with_oauth_to_dir(
                base_dir,
                account,
                &oauth_account,
            );
        }
        return write_prepared_account_bundle_to_dir(base_dir, account);
    }

    let account = resolve_account_for_bundle_write(base_dir, account)?;
    write_prepared_account_bundle_to_dir(base_dir, &account)
}

/// File entry inside a remote Codex projection bundle (#1404 full SSH sync).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CodexProjectionFile {
    pub relative_path: String,
    pub content: String,
    pub mode: u32,
    pub sha256: String,
}

/// Remote-safe Codex account projection (auth.json + config.toml + marker).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CodexAccountProjectionBundle {
    pub account_id: String,
    pub account_email: String,
    pub token_generation: u64,
    pub files: Vec<CodexProjectionFile>,
    pub bundle_hash: String,
}

fn sha256_hex_bytes(content: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content);
    format!("{:x}", hasher.finalize())
}

fn build_bundle_hash(files: &[CodexProjectionFile]) -> String {
    let mut hasher = Sha256::new();
    for file in files {
        hasher.update(file.relative_path.as_bytes());
        hasher.update(b"\0");
        hasher.update(file.sha256.as_bytes());
        hasher.update(b"\0");
    }
    format!("{:x}", hasher.finalize())
}

fn prepare_remote_projection_config(
    config_path: &Path,
    account: &CodexAccount,
    existing_config_toml: Option<&str>,
    builtin_openai_relay: bool,
) -> Result<(), String> {
    let _ = builtin_openai_relay;
    let mut config = crate::modules::codex_config_format::read_codex_config_doc_from_str(
        existing_config_toml.unwrap_or_default(),
    )
    .map_err(|_| "无法解析远端 Codex 配置")?;
    // The remote app-server must always read the uploaded auth.json even if the remote host
    // has an OS keyring, and local temporary bundle building must never touch the host keychain (#3495).
    config[CODEX_CONFIG_CLI_AUTH_CREDENTIALS_STORE_KEY] = value("file");
    if crate::modules::codex_local_access::is_local_access_runtime_account_id(&account.id) {
        if let Some(providers) = config
            .get_mut(CODEX_CONFIG_MODEL_PROVIDERS_KEY)
            .and_then(|entry| entry.as_table_like_mut())
        {
            providers.remove(CODEX_RUNTIME_MODEL_PROVIDER_ID);
        }
    }
    let config = crate::modules::codex_config_format::codex_config_doc_to_string(&mut config);
    crate::modules::atomic_write::write_string_atomic(config_path, &config)
}

/// #3491: after an SSH sync to a third-party API-key account, existing remote
/// chats still record Codex's built-in `openai` provider and resume against
/// https://api.openai.com/v1/responses with 401 invalid_api_key. Servers with
/// `builtin_openai_relay` keep the built-in provider id and point
/// `openai_base_url` at the relay instead of writing a custom provider entry,
/// so old chats keep working (verified workaround from the issue report).
/// Switching back to a ChatGPT account removes the relay URL again.
fn apply_builtin_openai_relay_projection(
    base_dir: &Path,
    account: &CodexAccount,
) -> Result<bool, String> {
    if !account.is_api_key_auth()
        || crate::modules::codex_local_access::is_local_access_runtime_account_id(&account.id)
        || crate::modules::codex_local_access::account_requires_provider_gateway(account)
        || account_uses_deepseek_cdp_injection(account)
        || is_deepseek_official_runtime_access(account)
    {
        return Ok(false);
    }
    let wire_api = account
        .api_wire_api
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(CODEX_PROVIDER_WIRE_API);
    if !wire_api.eq_ignore_ascii_case(CODEX_PROVIDER_WIRE_API) {
        return Ok(false);
    }
    // API-key accounts bound to a live OAuth login project OAuth tokens into
    // auth.json; the built-in provider would send those to the relay. Keep the
    // standard bearer-provider projection for them.
    if let Some(oauth) = load_optional_bound_oauth_account_for_api_key(account)? {
        if !oauth.tokens.id_token.trim().is_empty() {
            return Ok(false);
        }
    }
    let provider_config = infer_api_provider_config(
        account.api_base_url.as_deref(),
        Some(account.api_provider_mode.clone()),
        account.api_provider_id.as_deref(),
        account.api_provider_name.as_deref(),
    );
    let Some(base_url) = provider_config.base_url.clone() else {
        return Ok(false);
    };
    if is_default_openai_base_url(&base_url) {
        return Ok(false);
    }

    let config_path = get_config_toml_path(base_dir);
    let existing = fs::read_to_string(&config_path).unwrap_or_default();
    let mut doc = if existing.trim().is_empty() {
        Document::new()
    } else {
        crate::modules::codex_config_format::read_codex_config_doc_from_str(&existing)
            .map_err(|e| format!("解析 config.toml 失败: {}", e))?
    };
    // The built-in `openai` provider owns the endpoint here. Drop any custom
    // provider reference and managed bearer-provider block left by the
    // preceding bundle write so duplicate routing/bearer state cannot coexist.
    crate::modules::codex_local_access::remove_api_service_overrides_for_account_switch(
        base_dir, &mut doc,
    );
    let _ = doc.remove(CODEX_CONFIG_MODEL_PROVIDER_KEY);
    remove_managed_api_key_model_providers_from_doc(&mut doc);
    doc[CODEX_CONFIG_OPENAI_BASE_URL_KEY] = value(base_url.as_str());
    migrate_retired_chatgpt_default_in_doc(base_dir, &mut doc);
    let content = crate::modules::codex_config_format::codex_config_doc_to_string(&mut doc);
    crate::modules::atomic_write::write_string_atomic(&config_path, &content)?;
    Ok(true)
}

fn project_remote_api_service_catalog(profile: &Path, config_path: &Path, catalog: &str) -> Result<(), String> {
    crate::modules::atomic_write::write_string_atomic(
        &profile.join(CODEX_MANAGED_MODEL_CATALOG_FILE), catalog,
    )?;
    let mut config = crate::modules::codex_config_format::load_codex_config_doc(config_path)?;
    config[CODEX_CONFIG_MODEL_CATALOG_JSON_KEY] = value(CODEX_MANAGED_MODEL_CATALOG_FILE);
    let config = crate::modules::codex_config_format::codex_config_doc_to_string(&mut config);
    crate::modules::codex_config_format::write_codex_config_toml_atomic(config_path, &config)
}

fn read_remote_projection_file(profile: &Path, relative_path: &str) -> Result<CodexProjectionFile, String> {
    let content = match fs::read_to_string(profile.join(relative_path)) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
            && relative_path == CODEX_CONFIG_FILE_NAME => String::new(),
        Err(error) => return Err(format!("读取 Codex 投影文件失败: {relative_path}: {error}")),
    };
    Ok(CodexProjectionFile {
        relative_path: relative_path.to_string(),
        sha256: sha256_hex_bytes(content.as_bytes()),
        content,
        mode: 0o600,
    })
}

/// Build an SSH projection in an isolated profile before sending it to the host.
pub(crate) fn build_projection_bundle_for_remote(
    account: &CodexAccount,
    existing_config_toml: Option<&str>,
    api_service_catalog: Option<&str>,
    builtin_openai_relay: bool,
) -> Result<CodexAccountProjectionBundle, String> {
    let temp_dir = tempfile::Builder::new()
        .prefix("cockpit-codex-remote-bundle-")
        .tempdir()
        .map_err(|e| format!("创建远程投影临时目录失败: {}", e))?;
    let profile = temp_dir.path();
    let config_path = profile.join(CODEX_CONFIG_FILE_NAME);
    prepare_remote_projection_config(
        &config_path,
        account,
        existing_config_toml,
        builtin_openai_relay,
    )?;
    write_account_bundle_to_dir(profile, account)?;
    if builtin_openai_relay {
        apply_builtin_openai_relay_projection(profile, account)?;
    }
    let mut paths = vec!["auth.json", CODEX_CONFIG_FILE_NAME, CODEX_AUTH_PROJECTION_FILE_NAME];
    if let Some(catalog) = api_service_catalog {
        project_remote_api_service_catalog(profile, &config_path, catalog)?;
        paths.push(CODEX_MANAGED_MODEL_CATALOG_FILE);
    }
    let files = paths.into_iter()
        .map(|path| read_remote_projection_file(profile, path))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(CodexAccountProjectionBundle {
        account_id: account.id.clone(),
        account_email: account.email.clone(),
        token_generation: account.token_generation,
        bundle_hash: build_bundle_hash(&files),
        files,
    })
}

fn configured_codex_wsl_config_dir() -> Option<PathBuf> {
    #[cfg(not(target_os = "windows"))]
    {
        None
    }

    #[cfg(target_os = "windows")]
    {
        let cfg = crate::modules::config::get_user_config();
        if !cfg.codex_sync_wsl {
            return None;
        }
        let trimmed = cfg.codex_wsl_config_dir.trim();
        if trimmed.is_empty() {
            return None;
        }
        Some(PathBuf::from(trimmed))
    }
}

fn sync_default_codex_account_to_wsl<F>(account_id: &str, write_bundle: F)
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    let Some(wsl_dir) = configured_codex_wsl_config_dir() else {
        return;
    };

    match write_bundle(&wsl_dir) {
        Ok(()) => logger::log_info(&format!(
            "[Codex切号] 已同步默认账号到 WSL 配置目录: account_id={}, target_dir={}",
            account_id,
            wsl_dir.display()
        )),
        Err(err) => logger::log_warn(&format!(
            "[Codex切号] 同步默认账号到 WSL 配置目录失败，默认实例切号已完成: account_id={}, target_dir={}, error={}",
            account_id,
            wsl_dir.display(),
            err
        )),
    }
}

fn is_default_codex_projection_dir(dir: &Path) -> bool {
    if projection_dirs_equal(dir, &get_codex_home()) {
        return true;
    }

    configured_codex_wsl_config_dir()
        .as_deref()
        .map(|wsl_dir| projection_dirs_equal(dir, wsl_dir))
        .unwrap_or(false)
}

fn is_bound_api_key_account_id(
    bound_account_id: Option<&str>,
    oauth_account_id: &str,
    api_key_accounts: &[CodexAccount],
) -> bool {
    let Some(bound_account_id) = bound_account_id else {
        return false;
    };
    api_key_accounts.iter().any(|account| {
        account.id == bound_account_id
            && account.bound_oauth_account_id.as_deref() == Some(oauth_account_id)
    })
}

fn managed_projection_dirs_for_account(account_id: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let index = load_account_index();
    let bound_api_key_accounts: Vec<CodexAccount> = list_accounts()
        .into_iter()
        .filter(|account| {
            account.is_api_key_auth()
                && account.bound_oauth_account_id.as_deref() == Some(account_id)
        })
        .collect();
    if index.current_account_id.as_deref() == Some(account_id)
        || is_bound_api_key_account_id(
            index.current_account_id.as_deref(),
            account_id,
            &bound_api_key_accounts,
        )
    {
        dirs.push(get_codex_home());
        if let Some(wsl_dir) = configured_codex_wsl_config_dir() {
            dirs.push(wsl_dir);
        }
    }

    match crate::modules::codex_instance::load_instance_store() {
        Ok(store) => {
            if store.default_settings.bind_account_id.as_deref() == Some(account_id)
                || is_bound_api_key_account_id(
                    store.default_settings.bind_account_id.as_deref(),
                    account_id,
                    &bound_api_key_accounts,
                )
            {
                if let Ok(default_home) = crate::modules::codex_instance::get_default_codex_home() {
                    dirs.push(default_home);
                }
            }
            for instance in store.instances {
                if instance.bind_account_id.as_deref() == Some(account_id)
                    || is_bound_api_key_account_id(
                        instance.bind_account_id.as_deref(),
                        account_id,
                        &bound_api_key_accounts,
                    )
                {
                    dirs.push(PathBuf::from(instance.user_data_dir));
                }
            }
        }
        Err(err) => {
            logger::log_warn(&format!(
                "读取 Codex 实例绑定失败，跳过投影写穿: account_id={}, error={}",
                account_id, err
            ));
        }
    }

    let mut seen = HashSet::new();
    dirs.retain(|dir| seen.insert(dir.to_string_lossy().to_string()));
    dirs
}

/// 返回可能持有该 OAuth 账号最新轮换凭据的所有受管目录。
///
/// `managed_projection_dirs_for_account` 只描述当前绑定关系，适合 Token 写穿；这里还会
/// 读取投影中持久化的凭据所有者，使 API Key 解绑或实例改绑后，原组合实例产生的新 RT
/// 仍能在 OAuth 账号下次启动前被接回。v1 组合投影没有凭据所有者字段，只在 Token 身份
/// 确认匹配时兼容接回，避免把其它账号的投影误归属。
fn authority_projection_dirs_for_account(account: &CodexAccount) -> Vec<PathBuf> {
    let process_entries = crate::modules::process::collect_codex_process_entries();
    authority_projection_dirs_for_account_with_entries(account, &process_entries)
}

fn authority_projection_dirs_for_account_with_entries(
    account: &CodexAccount,
    process_entries: &[(u32, Option<String>)],
) -> Vec<PathBuf> {
    let mut dirs = managed_projection_dirs_for_account(&account.id);
    let mut candidates = vec![get_codex_home()];
    if let Some(wsl_dir) = configured_codex_wsl_config_dir() {
        candidates.push(wsl_dir);
    }
    if let Ok(store) = crate::modules::codex_instance::load_instance_store() {
        if let Ok(default_home) = crate::modules::codex_instance::get_default_codex_home() {
            candidates.push(default_home);
        }
        candidates.extend(
            store
                .instances
                .into_iter()
                .map(|instance| PathBuf::from(instance.user_data_dir)),
        );
    }
    candidates.extend(
        process_entries
            .iter()
            .filter_map(|(_, runtime_home)| runtime_home.as_deref().map(PathBuf::from)),
    );

    let mut seen = dirs
        .iter()
        .map(|dir| dir.to_string_lossy().to_string())
        .collect::<HashSet<_>>();
    for dir in candidates {
        let key = dir.to_string_lossy().to_string();
        if seen.contains(&key) {
            continue;
        }
        let Some(projection) = read_managed_projection_from_dir(&dir) else {
            continue;
        };
        let explicit_owner_matches =
            managed_projection_credential_account_id(&projection) == account.id;
        let legacy_combined_projection_matches = projection.credential_account_id.is_none()
            && projection.account_id != account.id
            && load_local_oauth_snapshot_from_official_store(&dir)
                .as_ref()
                .is_some_and(|snapshot| local_oauth_snapshot_matches_account(snapshot, account));
        if explicit_owner_matches || legacy_combined_projection_matches {
            seen.insert(key);
            dirs.push(dir);
        }
    }
    dirs
}

pub fn cleanup_managed_model_catalogs_on_startup() -> Result<usize, String> {
    let current_account_id = load_account_index().current_account_id;
    let account_requires_managed_catalog = |account_id: Option<&str>| {
        account_id
            .and_then(load_account)
            .map(|account| {
                crate::modules::codex_local_access::account_requires_provider_gateway(&account)
                    || account_syncs_model_catalog_to_codex(&account)
            })
            .unwrap_or(false)
    };
    let current_requires_managed_catalog =
        account_requires_managed_catalog(current_account_id.as_deref());
    let mut dirs: HashMap<String, (PathBuf, bool)> = HashMap::new();
    let mut add_dir = |dir: PathBuf, preserve_catalog: bool| {
        let key = dir.to_string_lossy().to_string();
        dirs.entry(key)
            .and_modify(|(_, preserve)| *preserve |= preserve_catalog)
            .or_insert((dir, preserve_catalog));
    };

    add_dir(get_codex_home(), current_requires_managed_catalog);
    if let Some(wsl_dir) = configured_codex_wsl_config_dir() {
        add_dir(wsl_dir, current_requires_managed_catalog);
    }
    if let Ok(store) = crate::modules::codex_instance::load_instance_store() {
        if let Ok(default_home) = crate::modules::codex_instance::get_default_codex_home() {
            add_dir(
                default_home,
                account_requires_managed_catalog(store.default_settings.bind_account_id.as_deref()),
            );
        }
        for instance in store.instances {
            add_dir(
                PathBuf::from(instance.user_data_dir),
                account_requires_managed_catalog(instance.bind_account_id.as_deref()),
            );
        }
    }

    let mut cleaned = 0;
    let mut failures = Vec::new();
    for (_, (dir, preserve_catalog)) in dirs {
        if preserve_catalog || experimental_model_policy_enabled(&dir) {
            continue;
        }
        match cleanup_managed_model_catalog_for_dir(&dir) {
            Ok(true) => cleaned += 1,
            Ok(false) => {}
            Err(error) => failures.push(format!("profile_dir={}, error={}", dir.display(), error)),
        }
    }

    if failures.is_empty() {
        Ok(cleaned)
    } else {
        Err(format!(
            "清理受管 Codex 模型目录部分失败: cleaned={}, failures={}",
            cleaned,
            failures.join("; ")
        ))
    }
}

fn projection_dirs_equal(left: &Path, right: &Path) -> bool {
    left.to_string_lossy() == right.to_string_lossy()
}

fn sync_managed_account_sidecar(account: &CodexAccount) {
    if let Err(err) = sync_managed_account_sidecar_checked(account) {
        logger::log_warn(&format!(
            "Codex Token 同步 API Service sidecar 未完成，后续会重试: account_id={}, error={}",
            account.id, err
        ));
    }
}

fn sync_managed_account_sidecar_checked(account: &CodexAccount) -> Result<(), String> {
    crate::modules::codex_local_access::sync_sidecar_auth_file_for_account(account).map_err(|err| {
        format!(
            "Codex Token 同步 API Service sidecar 认证失败: account_id={}, error={}",
            account.id, err
        )
    })
}

/// OAuth 重新授权后只更新 Cockpit 账号库关联的 API Service sidecar 认证。
/// 官方 profile 不做后台写穿；默认实例、多开实例和 API Key 绑定会在下次显式
/// 启动/切换时从账号库投影最新凭据，避免后台任务覆盖正在使用的 profile。
pub async fn sync_bound_oauth_consumers_after_reauth(account_id: &str) -> Result<(), String> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err("OAuth 账号 ID 为空".to_string());
    }
    let account_id = account_id.to_string();
    let account = tauri::async_runtime::spawn_blocking(move || {
        load_account(&account_id)
            .ok_or_else(|| format!("重新授权后找不到 OAuth 账号: {}", account_id))
    })
    .await
    .map_err(|_| "PROXY_RUNTIME_FAILED".to_string())??;
    // The authorization callback only loads shared proxy state. Runtime startup
    // belongs to the background writer for an already-running profile gateway.
    crate::modules::codex_proxy_runtime::ensure_account_proxy_state(&account).await?;
    tauri::async_runtime::spawn_blocking(move || sync_managed_account_sidecar_checked(&account))
        .await
        .map_err(|_| "PROXY_RUNTIME_FAILED".to_string())?
}

/// Derive the Desktop renderer owner from the actual projected credential,
/// including API keys bound to OAuth. Never use Cockpit account IDs or email.
pub(crate) fn desktop_renderer_project_owner(
    base_dir: &Path,
) -> Result<Option<Option<String>>, String> {
    let Some(auth) = read_configured_codex_auth_value(base_dir)? else {
        return Ok(None);
    };
    renderer_project_owner_from_auth(&auth)
}

fn renderer_project_owner_from_auth(
    auth: &serde_json::Value,
) -> Result<Option<Option<String>>, String> {
    if auth["auth_mode"] == "apikey" {
        return Ok(Some(None));
    }
    let tokens = &auth["tokens"];
    if !tokens.is_object() {
        return Ok(
            if auth["auth_mode"] == "apikey" || auth["OPENAI_API_KEY"].is_string() {
                Some(None)
            } else {
                None
            },
        );
    }
    let access = tokens["access_token"]
        .as_str()
        .and_then(decode_jwt_payload_value);
    let Some(claims) = access
        .as_ref()
        .and_then(|value| value.get("https://api.openai.com/auth"))
    else {
        return Ok(None);
    };
    // Both desktop builds derive the renderer principal from these access-token claims.
    let user = claims["user_id"]
        .as_str()
        .or_else(|| claims["chatgpt_user_id"].as_str());
    let account = claims["chatgpt_account_id"]
        .as_str()
        .or_else(|| claims["account_id"].as_str());
    Ok(match (user, account) {
        (Some(user), Some(account)) if !user.is_empty() && !account.is_empty() => {
            let identity = serde_json::to_vec(&serde_json::json!([user, account]))
                .map_err(|e| e.to_string())?;
            Some(Some(format!("{:x}", Sha256::digest(identity))))
        }
        _ => None,
    })
}
