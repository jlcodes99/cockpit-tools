// Codex 账号模块：Codex home paths, storage migration and mutation/refresh locks。
// 通过 include! 保持原 modules::codex_account 作用域，完整保留私有调用关系。
pub(crate) fn client_instance_id_for_profile_dir(base_dir: &Path) -> String {
    base_dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

/// 旧版数据目录（~/Library/Application Support/com.antigravity.cockpit-tools/）
fn get_old_codex_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| dirs::home_dir().expect("无法获取用户目录"))
        .join("com.antigravity.cockpit-tools")
}

/// 将旧目录中的 codex 数据迁移到新目录（一次性，迁移成功后删除旧文件）
fn migrate_codex_data_if_needed(new_data_dir: &PathBuf) {
    use crate::modules::data_paths;
    if data_paths::environment_data_dir().is_none()
        && !matches!(data_paths::active_custom_data_dir(), Ok(None))
    {
        return;
    }
    let old_dir = get_old_codex_data_dir();
    if !old_dir.exists() {
        return;
    }

    // 迁移 codex_accounts/ 目录
    let old_accounts_dir = old_dir.join("codex_accounts");
    let new_accounts_dir = new_data_dir.join("codex_accounts");
    if old_accounts_dir.exists() && old_accounts_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&old_accounts_dir) {
            for entry in entries.flatten() {
                let old_path = entry.path();
                if !old_path.is_file() {
                    continue;
                }
                if let Some(fname) = old_path.file_name() {
                    let new_path = new_accounts_dir.join(fname);
                    if new_path.exists() {
                        // 新目录已有同名文件，跳过（不覆盖）
                        continue;
                    }
                    match fs::copy(&old_path, &new_path) {
                        Ok(_) => {
                            logger::log_info(&format!(
                                "[Codex Migration] 账号文件迁移成功: {:?}",
                                fname
                            ));
                            let _ = fs::remove_file(&old_path);
                        }
                        Err(e) => {
                            logger::log_warn(&format!(
                                "[Codex Migration] 账号文件迁移失败: {:?}, error={}",
                                fname, e
                            ));
                        }
                    }
                }
            }
            // 如果旧目录已空，尝试删除它
            if fs::read_dir(&old_accounts_dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false)
            {
                let _ = fs::remove_dir(&old_accounts_dir);
            }
        }
    }
}

/// 获取我们的多账号存储路径（使用公共数据目录入口 ~/.cockpit_tools/，兼容旧目录）
fn get_accounts_storage_path() -> PathBuf {
    let data_dir = account::get_data_dir().unwrap_or_else(|_| {
        crate::modules::data_paths::fallback_data_dir()
    });
    fs::create_dir_all(&data_dir).ok();
    migrate_codex_data_if_needed(&data_dir);
    data_dir.join("codex_accounts.json")
}

fn resolve_codex_account_data_dir() -> PathBuf {
    account::get_data_dir().unwrap_or_else(|_| crate::modules::data_paths::fallback_data_dir())
}

fn codex_accounts_dir_in(data_dir: &Path) -> PathBuf {
    let accounts_dir = data_dir.join("codex_accounts");
    fs::create_dir_all(&accounts_dir).ok();
    accounts_dir
}

/// 获取账号详情存储目录（使用公共数据目录入口 ~/.cockpit_tools/，兼容旧目录；账号文件位于 codex_accounts/）
fn get_accounts_dir() -> PathBuf {
    codex_accounts_dir_in(&resolve_codex_account_data_dir())
}

fn account_tombstone_path(account_id: &str) -> PathBuf {
    resolve_codex_account_data_dir()
        .join(CODEX_ACCOUNT_TOMBSTONES_DIR)
        .join(format!("{}.json", account_id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodexAccountStorageStatus {
    Present,
    Missing,
    Deleted,
}

/// Inspect revocation and file presence without loading credentials or migrating accounts.
/// Unknown storage errors must remain errors; they cannot authorize reuse of stale auth.
pub(crate) fn account_storage_status(
    account_id: &str,
) -> Result<CodexAccountStorageStatus, String> {
    validate_recycle_account_id(account_id)?;
    // Match the account store's override order without creating storage directories.
    let override_dir = [
        "COCKPIT_TOOLS_TEST_DATA_DIR",
        "COCKPIT_TEST_DATA_DIR",
        "COCKPIT_TOOLS_DATA_DIR",
    ]
    .into_iter()
    .filter_map(|key| std::env::var(key).ok())
    .map(|value| value.trim().to_string())
    .find(|value| !value.is_empty());
    let data_dir = match override_dir {
        Some(path) => PathBuf::from(path),
        None => {
            let path = account::resolve_data_dir()?;
            path
        }
    };
    account_storage_status_in_dir(&data_dir, account_id)
}

fn account_storage_status_in_dir(
    data_dir: &Path,
    account_id: &str,
) -> Result<CodexAccountStorageStatus, String> {
    validate_recycle_account_id(account_id)?;
    let tombstone_path = data_dir
        .join(CODEX_ACCOUNT_TOMBSTONES_DIR)
        .join(format!("{account_id}.json"));
    match fs::read_to_string(&tombstone_path) {
        Ok(content) => {
            let tombstone: CodexAccountTombstone = serde_json::from_str(&content)
                .map_err(|error| format!("解析 Codex 账号删除状态失败: {error}"))?;
            if tombstone.deleted {
                return Ok(CodexAccountStorageStatus::Deleted);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("读取 Codex 账号删除状态失败: {error}")),
    }
    let account_path = data_dir
        .join("codex_accounts")
        .join(format!("{account_id}.json"));
    match fs::metadata(account_path) {
        Ok(metadata) if metadata.is_file() => Ok(CodexAccountStorageStatus::Present),
        Ok(_) => Err("Codex 账号详情路径不是文件".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(CodexAccountStorageStatus::Missing)
        }
        Err(error) => Err(format!("读取 Codex 账号详情状态失败: {error}")),
    }
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct CodexAccountTombstone {
    deleted: bool,
    generation: u64,
    #[serde(default)]
    credential_hash: String,
}

fn account_credential_hash(account: &CodexAccount) -> String {
    let value = serde_json::json!({
        "auth_mode": &account.auth_mode,
        "tokens": &account.tokens,
        "openai_api_key": &account.openai_api_key,
        "agent_identity": &account.agent_identity,
    });
    URL_SAFE_NO_PAD.encode(Sha256::digest(value.to_string().as_bytes()))
}

fn read_account_tombstone(account_id: &str) -> Option<CodexAccountTombstone> {
    read_account_tombstone_file(&account_tombstone_path(account_id))
}

fn read_account_tombstone_file(path: &Path) -> Option<CodexAccountTombstone> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn account_is_tombstoned(account_id: &str) -> bool {
    read_account_tombstone(account_id).is_some_and(|tombstone| tombstone.deleted)
}

fn validate_loaded_account_tombstone(
    account: &CodexAccount,
    tombstones_dir: &Path,
) -> Result<bool, String> {
    let Some(tombstone) =
        read_account_tombstone_file(&tombstones_dir.join(format!("{}.json", account.id)))
    else {
        return Ok(true);
    };
    if tombstone.deleted {
        return Ok(false);
    }

    let credential_hash = account_credential_hash(account);
    if account.token_generation < tombstone.generation
        || (account.token_generation == tombstone.generation
            && !tombstone.credential_hash.is_empty()
            && credential_hash != tombstone.credential_hash)
    {
        return Err(format!(
            "账号详情中的凭据快照已过期，拒绝加载: account_id={}",
            account.id
        ));
    }

    Ok(true)
}

fn write_account_tombstone(
    account_id: &str,
    deleted: bool,
    generation: u64,
    credential_hash: String,
) -> Result<(), String> {
    let path = account_tombstone_path(account_id);
    let content = CodexAccountTombstone {
        deleted,
        generation,
        credential_hash,
    };
    let serialized = serde_json::to_string(&content)
        .map_err(|error| format!("序列化账号删除标记失败: {}", error))?;
    crate::modules::atomic_write::write_string_atomic(&path, &serialized)
        .map_err(|error| format!("写入账号删除标记失败: {}", error))
}

/// 解析 JWT Token 的 payload
pub fn decode_jwt_payload(token: &str) -> Result<CodexJwtPayload, String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() < 2 {
        return Err("无效的 JWT Token 格式".to_string());
    }

    let payload_b64 = parts[1];
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|e| format!("Base64 解码失败: {}", e))?;

    let payload: CodexJwtPayload =
        serde_json::from_slice(&payload_bytes).map_err(|e| format!("JSON 解析失败: {}", e))?;

    Ok(payload)
}

fn decode_jwt_payload_value(token: &str) -> Option<serde_json::Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }

    let payload_bytes = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
    let payload_str = String::from_utf8(payload_bytes).ok()?;
    serde_json::from_str(&payload_str).ok()
}

fn normalize_optional_value(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn normalize_optional_ref(value: Option<&str>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn first_json_string(value: &serde_json::Value, paths: &[&[&str]]) -> Option<String> {
    paths.iter().find_map(|path| {
        let mut current = value;
        for key in *path {
            current = current.get(*key)?;
        }
        current
            .as_str()
            .and_then(|raw| normalize_optional_ref(Some(raw)))
    })
}

fn now_timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}

pub(crate) fn codex_token_lock_for(account_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut locks = CODEX_TOKEN_REFRESH_LOCKS
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    locks
        .entry(account_id.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn loaded_account_token_generation(account_id: &str) -> Option<u64> {
    load_account(account_id).map(|account| account.token_generation)
}

struct CodexTokenRefreshFileLock {
    path: PathBuf,
}

impl Drop for CodexTokenRefreshFileLock {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                logger::log_warn(&format!(
                    "释放 Codex Token 跨进程刷新锁失败: lock_path={}, error={}",
                    self.path.display(),
                    err
                ));
            }
        }
    }
}

/// 跨 dev/正式版进程协调官方 Codex profile 的写入租约。
///
/// 两个 Cockpit 安装共享默认 `~/.codex`，但各自的账号库和进程内锁彼此不可见。
/// 所有会改变默认 profile 凭据的完整事务都必须持有这把锁，避免“检查通过后被另一进程
/// 在启动前覆盖”的竞态。
pub(crate) struct CodexProfileMutationLease {
    path: PathBuf,
}

impl Drop for CodexProfileMutationLease {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                logger::log_warn(&format!(
                    "释放 Codex profile 跨进程写入锁失败: lock_path={}, error={}",
                    self.path.display(),
                    err
                ));
            }
        }
    }
}

fn codex_account_lock_name(account_id: &str) -> String {
    let lock_identity = load_account(account_id)
        .and_then(|account| {
            normalize_optional_ref(account.account_id.as_deref())
                .map(|value| format!("chatgpt:{}", value))
                .or_else(|| {
                    normalize_optional_ref(Some(account.email.as_str()))
                        .map(|value| format!("email:{}", value.to_ascii_lowercase()))
                })
        })
        .unwrap_or_else(|| format!("local:{}", account_id));
    sha256_hex_bytes(lock_identity.as_bytes())
}

fn codex_token_refresh_file_lock_path(account_id: &str) -> PathBuf {
    // dev 与正式版使用独立账号库，因此也必须使用独立的 refresh_token 锁。
    // 这样两个环境可以分别复现各自的 RT 轮换行为，不会互相改变测试状态。
    // 优先使用服务端 ChatGPT account_id，让不同安装里可能不同的本地存储 ID
    // 仍映射到同一把锁；旧账号缺少该字段时再回退邮箱或本地 ID。
    let lock_name = codex_account_lock_name(account_id);
    let data_root = account::resolve_data_dir().unwrap_or_else(|_| {
        crate::modules::data_paths::fallback_data_dir()
    });
    data_root
        .join(".cockpit-token-locks")
        .join(format!("token-refresh-{}.lock", lock_name))
}

fn codex_profile_mutation_lock_path(profile_dir: &Path) -> PathBuf {
    let normalized = profile_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let lock_name = sha256_hex_bytes(normalized.as_bytes());
    let shared_root = codex_profile_mutation_lock_root().join(CODEX_PROFILE_MUTATION_LOCK_DIR);
    shared_root.join(format!("profile-{}.lock", lock_name))
}

fn codex_profile_mutation_lock_root() -> PathBuf {
    // Unit tests intentionally change HOME to isolate account stores and run in parallel.
    // Keep the cross-process profile lease on one stable test root; production continues to
    // share ~/.codex between dev and installed Cockpit environments.

    {
        dirs::home_dir()
            .map(|home| home.join(".codex"))
            .unwrap_or_else(get_codex_home)
    }
}

#[cfg(target_os = "windows")]
fn direct_codex_profile_lock_path(
    path: &Path,
    configured_home: &Path,
    error: &std::io::Error,
) -> Option<PathBuf> {
    const ERROR_UNTRUSTED_MOUNT_POINT: i32 = 448;
    if error.raw_os_error() != Some(ERROR_UNTRUSTED_MOUNT_POINT) || !configured_home.is_absolute() {
        return None;
    }
    let default_home = path.parent()?.parent()?;
    // Read the link itself. Traversing it can fail under RedirectionGuard.
    // Only use the independently configured Home when it names the exact target.
    if fs::read_link(default_home).ok()?.as_path() != configured_home {
        return None;
    }
    Some(configured_home.join(path.strip_prefix(default_home).ok()?))
}

fn prepare_codex_profile_lock_directory(path: PathBuf) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("Codex profile 写入锁路径无效: {}", path.display()))?;
    match fs::create_dir_all(parent) {
        Ok(()) => Ok(path),
        Err(error) => {
            #[cfg(target_os = "windows")]
            {
                let configured_home = get_codex_home();
                if let Some(direct_path) =
                    direct_codex_profile_lock_path(&path, &configured_home, &error)
                {
                    let direct_parent = configured_home.join(CODEX_PROFILE_MUTATION_LOCK_DIR);
                    fs::create_dir_all(&direct_parent).map_err(|error| {
                        format_io_error("创建 Codex profile 写入锁目录", &direct_parent, &error)
                    })?;
                    return Ok(direct_path);
                }
            }
            Err(format_io_error("创建 Codex profile 写入锁目录", parent, &error))
        }
    }
}

/// 用户主动触发的 profile 变更不能排队到另一环境操作完成后再执行。
/// 否则后到的环境会立即关闭前一个环境刚启动的官方客户端，造成“切进去又退出”。
pub(crate) fn try_acquire_profile_mutation_lease(
    profile_dir: &Path,
    reason: &str,
) -> Result<CodexProfileMutationLease, String> {
    match try_profile_lease(profile_dir, reason)? {
        ProfileLeaseAttempt::Acquired(lease) => Ok(lease),
        ProfileLeaseAttempt::Busy(path) => Err(profile_busy_message(&path)),
    }
}

// Background catalog updates can yield to a live writer. User operations
// still fail immediately and report the owner through the wrapper above.
pub(super) enum ProfileLeaseAttempt {
    Acquired(CodexProfileMutationLease),
    Busy(PathBuf),
}

pub(super) fn try_profile_lease(
    profile_dir: &Path,
    reason: &str,
) -> Result<ProfileLeaseAttempt, String> {
    let path = prepare_codex_profile_lock_directory(codex_profile_mutation_lock_path(profile_dir))?;

    for _ in 0..2 {
        match fs::create_dir(&path) {
            Ok(()) => {
                let owner = format!(
                    "pid={}\nprofile_dir={}\nprofile={}\nreason={}\ncreated_at={}\n",
                    std::process::id(),
                    profile_dir.display(),
                    std::env::var("COCKPIT_TOOLS_PROFILE").unwrap_or_else(|_| "prod".to_string()),
                    reason,
                    now_timestamp()
                );
                if let Err(error) = fs::write(path.join("owner"), owner) {
                    logger::log_warn(&format!(
                        "写入 Codex profile 写入锁元数据失败: lock_path={}, error={}",
                        path.display(),
                        error
                    ));
                }
                return Ok(ProfileLeaseAttempt::Acquired(CodexProfileMutationLease { path }));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if reclaim_stale_profile_lock(&path)? {
                    logger::log_warn(&format!(
                        "清理失效 Codex profile 写入锁: profile_dir={}, lock_path={}, reason={}",
                        profile_dir.display(),
                        path.display(),
                        reason
                    ));
                    continue;
                }
                logger::log_warn(&format!(
                    "[CodexProfile] lease busy: same_process={}, age_secs={:?}",
                    lock_owner_pid(&path) == Some(std::process::id()),
                    codex_token_refresh_file_lock_age(&path).map(|age| age.as_secs()),
                ));
                return Ok(ProfileLeaseAttempt::Busy(path));
            }
            Err(error) => {
                return Err(format_io_error("创建 Codex profile 写入锁", &path, &error));
            }
        }
    }

    Ok(ProfileLeaseAttempt::Busy(path))
}

fn profile_busy_message(path: &Path) -> String {
    let locale = crate::modules::config::get_user_config().language;
    let tr = |key: &str| crate::modules::i18n::translate(&locale, key, &[]);
    let message = tr("codex.switchAuth.profileBusy");
    // A stale or partial owner file must never supply arbitrary UI text.
    let Ok(owner) = fs::read_to_string(path.join("owner")) else { return message };
    let Some(pid) = owner.lines().next().and_then(|s| s.strip_prefix("pid="))
        .and_then(|s| s.parse::<u32>().ok()) else { return message };
    let action = match owner.lines().rev().find_map(|line| line.strip_prefix("reason=")) {
        Some("instance-start") => "instances.launchDialog.title",
        Some("instance-switch" | "oauth-account-switch" | "api-key-oauth-bind") => "common.shared.switchAccount",
        Some("catalog-upgrade" | "api-model-rules" | "acp-context-window") => "codex.modelProviders.fields.modelCatalog",
        Some("api-service-activate" | "api-service-disable" | "api-profile-maintenance"
            | "api-profile-websocket-sync" | "api-port-sync") => "codex.localAccess.title",
        _ => return format!("{message} (PID {pid})"),
    };
    format!("{message} ({} · PID {pid})", tr(action))
}

fn lock_owner_pid(path: &Path) -> Option<u32> {
    fs::read_to_string(path.join("owner"))
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("pid=")
                    .and_then(|value| value.trim().parse::<u32>().ok())
            })
        })
}

fn codex_profile_mutation_lock_owner_pid(path: &Path) -> Option<u32> {
    lock_owner_pid(path)
}

// Two contenders can both observe a dead PID. Recheck under a short
// non-blocking file lock before removing the directory so the second
// contender cannot delete the new owner's lease.
fn reclaim_stale_profile_lock(path: &Path) -> Result<bool, String> {
    if !codex_profile_mutation_lock_is_stale(path) {
        return Ok(false);
    }
    let guard_path = path.with_extension("reclaim");
    let guard = fs::OpenOptions::new().create(true).truncate(false).write(true)
        .open(&guard_path).map_err(|e| format_io_error("open profile lock", &guard_path, &e))?;
    match guard.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(false),
        Err(std::fs::TryLockError::Error(e)) => return Err(format_io_error("lock profile", &guard_path, &e)),
    }
    if !codex_profile_mutation_lock_is_stale(path) {
        return Ok(false);
    }
    fs::remove_dir_all(path).map_err(|e| format_io_error("remove stale profile lock", path, &e))?;
    Ok(true)
}

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
fn profile_pid_reused(owner: &str, started: u64) -> bool {
    owner.lines().rev().find_map(|line| line.strip_prefix("created_at="))
        .and_then(|text| text.parse::<u64>().ok())
        .is_some_and(|created| created > 0 && started > created)
}

fn codex_profile_mutation_lock_is_stale(path: &Path) -> bool {
    match codex_profile_mutation_lock_owner_pid(path) {
        Some(0) => true,
        #[cfg(target_os = "windows")]
        Some(pid) => {
            let pid = sysinfo::Pid::from_u32(pid);
            let mut system = sysinfo::System::new();
            system.refresh_processes_specifics(
                sysinfo::ProcessesToUpdate::Some(&[pid]), true,
                sysinfo::ProcessRefreshKind::nothing(),
            );
            let Some(process) = system.process(pid) else { return true };
            fs::read_to_string(path.join("owner")).is_ok_and(|owner| {
                profile_pid_reused(&owner, process.start_time())
            })
        }
        #[cfg(target_os = "macos")]
        Some(pid) => {
            // PID reuse after a crash or reboot is common. Query just the BSD
            // process record, without spawning ps or enumerating user processes.
            let Ok(pid) = i32::try_from(pid) else { return false };
            let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
            let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
            // SAFETY: PROC_PIDTBSDINFO writes one proc_bsdinfo. Read it only
            // after the kernel confirms that it filled the entire buffer.
            let n = unsafe {
                libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size)
            };
            if n != size {
                return n <= 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            }
            // SAFETY: the full-size record was initialized by proc_pidinfo above.
            let info = unsafe { info.assume_init() };
            info.pbi_status == libc::SZOMB || fs::read_to_string(path.join("owner"))
                .is_ok_and(|owner| profile_pid_reused(&owner, info.pbi_start_tvsec))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        Some(pid) => !crate::modules::process::is_pid_running(pid),
        None => codex_token_refresh_file_lock_is_stale(path),
    }
}

/// A read-only background probe must yield to a switch even in this process.
pub(crate) fn profile_mutation_in_progress(profile_dir: &Path) -> bool {
    let path = codex_profile_mutation_lock_path(profile_dir);
    path.try_exists().unwrap_or(true) && !codex_profile_mutation_lock_is_stale(&path)
}

pub(crate) fn profile_mutation_lease_held_by_other_process(profile_dir: &Path) -> bool {
    let path = codex_profile_mutation_lock_path(profile_dir);
    if !path.exists() {
        return false;
    }
    if codex_profile_mutation_lock_is_stale(&path) {
        return false;
    }
    let owner_pid = codex_profile_mutation_lock_owner_pid(&path);
    owner_pid != Some(std::process::id())
}

fn codex_token_refresh_file_lock_age(path: &Path) -> Option<Duration> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    SystemTime::now().duration_since(modified).ok()
}

fn codex_token_refresh_file_lock_is_stale(path: &Path) -> bool {
    if let Some(pid) = lock_owner_pid(path) {
        if !crate::modules::process::is_pid_running(pid) {
            return true;
        }
    }
    codex_token_refresh_file_lock_age(path)
        .map(|age| age >= Duration::from_secs(CODEX_TOKEN_REFRESH_FILE_LOCK_STALE_SECONDS))
        .unwrap_or(false)
}

async fn acquire_codex_token_refresh_file_lock_with_timeout(
    account_id: &str,
    reason: &str,
    timeout: Duration,
) -> Result<CodexTokenRefreshFileLock, String> {
    let path = codex_token_refresh_file_lock_path(account_id);
    let parent = path
        .parent()
        .ok_or_else(|| format!("Codex Token 刷新锁路径无效: {}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|err| format_io_error("创建 Codex Token 刷新锁目录", parent, &err))?;

    let started = Instant::now();
    loop {
        match fs::create_dir(&path) {
            Ok(()) => {
                let owner_path = path.join("owner");
                let owner = format!(
                    "pid={}\naccount_id={}\nreason={}\ncreated_at={}\n",
                    std::process::id(),
                    account_id,
                    reason,
                    now_timestamp()
                );
                if let Err(err) = fs::write(&owner_path, owner) {
                    logger::log_warn(&format!(
                        "写入 Codex Token 跨进程刷新锁元数据失败: account_id={}, lock_path={}, error={}",
                        account_id,
                        owner_path.display(),
                        err
                    ));
                }
                return Ok(CodexTokenRefreshFileLock { path });
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                if codex_token_refresh_file_lock_is_stale(&path) {
                    logger::log_warn(&format!(
                        "清理过期 Codex Token 跨进程刷新锁: account_id={}, lock_path={}",
                        account_id,
                        path.display()
                    ));
                    if let Err(remove_err) = fs::remove_dir_all(&path) {
                        logger::log_warn(&format!(
                            "清理过期 Codex Token 跨进程刷新锁失败: account_id={}, lock_path={}, error={}",
                            account_id,
                            path.display(),
                            remove_err
                        ));
                    }
                    continue;
                }

                if started.elapsed() >= timeout {
                    return Err(format!(
                        "等待 Codex Token 刷新锁超时: account_id={}, lock_path={}, reason={}",
                        account_id,
                        path.display(),
                        reason
                    ));
                }

                tokio::time::sleep(Duration::from_millis(CODEX_TOKEN_REFRESH_FILE_LOCK_POLL_MS))
                    .await;
            }
            Err(err) => {
                return Err(format_io_error("创建 Codex Token 刷新锁", &path, &err));
            }
        }
    }
}

async fn acquire_codex_token_refresh_file_lock(
    account_id: &str,
    reason: &str,
) -> Result<CodexTokenRefreshFileLock, String> {
    acquire_codex_token_refresh_file_lock_with_timeout(
        account_id,
        reason,
        Duration::from_secs(CODEX_TOKEN_REFRESH_FILE_LOCK_TIMEOUT_SECONDS),
    )
    .await
}

async fn try_acquire_codex_token_refresh_file_lock(
    account_id: &str,
    reason: &str,
) -> Result<Option<CodexTokenRefreshFileLock>, String> {
    match acquire_codex_token_refresh_file_lock_with_timeout(
        account_id,
        reason,
        Duration::from_secs(CODEX_TOKEN_REFRESH_FILE_LOCK_FAST_TIMEOUT_SECONDS),
    )
    .await
    {
        Ok(lock) => Ok(Some(lock)),
        Err(error) if error.starts_with("等待 Codex Token 刷新锁超时") => {
            logger::log_warn(&format!(
                "Codex Token 刷新锁忙，跳过本次非阻塞同步: account_id={}, reason={}",
                account_id, reason
            ));
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn mark_token_chain_updated(account: &mut CodexAccount) {
    account.token_generation = account.token_generation.saturating_add(1);
    account.token_updated_at = Some(now_timestamp());
    account.token_source_mode = CODEX_TOKEN_SOURCE_MANAGED.to_string();
    // A new token chain supersedes revocation of the previous access token.
    if account_has_known_access_token_revocation(account) {
        account.quota_error = None;
    }
    account.requires_reauth = false;
    account.reauth_reason = None;
}

fn sync_identity_from_tokens(account: &mut CodexAccount) {
    if let Ok((
        email,
        user_id,
        plan_type,
        subscription_active_until,
        id_token_account_id,
        id_token_org_id,
    )) = extract_user_info(&account.tokens.id_token)
    {
        if !email.trim().is_empty() {
            account.email = email;
        }
        account.user_id = user_id;
        account.plan_type = plan_type;
        account.subscription_active_until = subscription_active_until;
        account.account_id = normalize_optional_value(
            extract_chatgpt_account_id_from_access_token(&account.tokens.access_token)
                .or(id_token_account_id)
                .or_else(|| account.account_id.clone()),
        );
        account.organization_id = normalize_optional_value(
            extract_chatgpt_organization_id_from_access_token(&account.tokens.access_token)
                .or(id_token_org_id)
                .or_else(|| account.organization_id.clone()),
        );
    }
}

#[test]
fn regression_profile_lock_reuse_preserves_live_owner() {
    assert!(profile_pid_reused("created_at=120", 121));
    assert!(!profile_pid_reused("created_at=120", 120));
    assert!(!profile_pid_reused("pid=123", 121));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("profile.lock");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("owner"), "pid=0").unwrap();
    assert!(reclaim_stale_profile_lock(&path).unwrap());
    fs::create_dir(&path).unwrap();
    fs::write(path.join("owner"), format!("pid={}", std::process::id())).unwrap();
    assert!(!reclaim_stale_profile_lock(&path).unwrap());
    assert!(path.exists());
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn mac_profile_lease_reclaims_only_previous_pid_generation() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("profile.lock");
    fs::create_dir(&path).unwrap();
    let owner = path.join("owner");
    let pid = std::process::id();
    fs::write(&owner, format!("pid={pid}\ncreated_at={}\n", now_timestamp())).unwrap();
    assert!(!reclaim_stale_profile_lock(&path).unwrap());
    fs::write(&owner, format!("pid={pid}\ncreated_at=1000000000\n")).unwrap();
    assert!(reclaim_stale_profile_lock(&path).unwrap());
    assert!(!path.exists());
}
