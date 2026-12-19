use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::models::orca::OrcaEnvVar;
use crate::modules::atomic_write;

use super::paths_and_process::{
    default_user_data_dir, read_live_runtime_connection, OrcaRuntimeConnection, ORCA_DATA_FILE,
};

const RPC_DEFAULT_TIMEOUT: Duration = Duration::from_millis(3000);
const RPC_ACCOUNT_MUTATION_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct OrcaRemoteAccountEntry {
    pub id: String,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct OrcaRemoteProviderRoster {
    pub active_id: Option<String>,
    pub accounts: Vec<OrcaRemoteAccountEntry>,
}

#[cfg(unix)]
fn socket_dir_is_trusted(endpoint: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = Path::new(endpoint).parent() else {
        return false;
    };
    let Ok(meta) = fs::symlink_metadata(parent) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return false;
    }
    let my_uid = unsafe { libc::geteuid() };
    meta.uid() == my_uid
}

pub fn call_local_rpc(
    conn: &OrcaRuntimeConnection,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    call_local_rpc_with_timeout(conn, method, params, RPC_DEFAULT_TIMEOUT)
}

pub fn call_local_rpc_with_timeout(
    conn: &OrcaRuntimeConnection,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let req_id = Uuid::new_v4().to_string();
    let payload = format!(
        "{}\n",
        json!({
            "id": req_id,
            "authToken": conn.auth_token,
            "method": method,
            "params": params,
        })
    );

    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        if conn.transport_kind != "unix" {
            return Err("不支持的本地 Orca RPC 传输类型".to_string());
        }
        if !socket_dir_is_trusted(&conn.endpoint) {
            return Err("Orca 运行时 Socket 目录权限不受信任".to_string());
        }
        let mut stream = UnixStream::connect(&conn.endpoint)
            .map_err(|e| format!("连接 Orca 本地运行时失败: {e}"))?;
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));
        stream
            .write_all(payload.as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|e| format!("发送 Orca RPC 请求失败: {e}"))?;

        let reader = BufReader::new(stream);
        for line in reader.lines() {
            let line = line.map_err(|e| format!("读取 Orca RPC 响应失败: {e}"))?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let frame: Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("解析 Orca RPC 响应失败: {e}"))?;
            if frame.get("_keepalive").is_some() {
                continue;
            }
            if frame.get("id").and_then(Value::as_str) != Some(req_id.as_str()) {
                continue;
            }
            if !conn.runtime_id.is_empty() {
                if let Some(meta_rid) = frame
                    .get("_meta")
                    .and_then(|m| m.get("runtimeId"))
                    .and_then(Value::as_str)
                {
                    if meta_rid != conn.runtime_id {
                        return Err("Orca 运行时实例标识不匹配".to_string());
                    }
                }
            }
            if frame.get("ok").and_then(Value::as_bool) == Some(true) {
                return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
            }
            let err_msg = frame
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Orca 运行时返回未知错误");
            return Err(err_msg.to_string());
        }
        Err("Orca 运行时在响应前关闭了连接".to_string())
    }

    #[cfg(windows)]
    {
        let _ = timeout;
        if conn.transport_kind != "named-pipe" {
            return Err("不支持的本地 Orca RPC 传输类型".to_string());
        }
        let mut pipe = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&conn.endpoint)
            .map_err(|e| format!("连接 Orca 命名管道失败: {e}"))?;
        pipe.write_all(payload.as_bytes())
            .and_then(|_| pipe.flush())
            .map_err(|e| format!("发送 Orca RPC 请求失败: {e}"))?;

        let reader = BufReader::new(pipe);
        for line in reader.lines() {
            let line = line.map_err(|e| format!("读取 Orca RPC 响应失败: {e}"))?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let frame: Value = serde_json::from_str(trimmed)
                .map_err(|e| format!("解析 Orca RPC 响应失败: {e}"))?;
            if frame.get("_keepalive").is_some() {
                continue;
            }
            if frame.get("id").and_then(Value::as_str) != Some(req_id.as_str()) {
                continue;
            }
            if !conn.runtime_id.is_empty() {
                if let Some(meta_rid) = frame
                    .get("_meta")
                    .and_then(|m| m.get("runtimeId"))
                    .and_then(Value::as_str)
                {
                    if meta_rid != conn.runtime_id {
                        return Err("Orca 运行时实例标识不匹配".to_string());
                    }
                }
            }
            if frame.get("ok").and_then(Value::as_bool) == Some(true) {
                return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
            }
            let err_msg = frame
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Orca 运行时返回未知错误");
            return Err(err_msg.to_string());
        }
        Err("Orca 运行时在响应前关闭了连接".to_string())
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (conn, method, params, payload, timeout);
        Err("当前系统暂不支持 Orca 本地 RPC".to_string())
    }
}

fn parse_remote_roster(state_obj: &Value, active_keys: &[&str]) -> OrcaRemoteProviderRoster {
    let mut active_id = None;
    for key in active_keys {
        if let Some(id) = state_obj
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            active_id = Some(id.to_string());
            break;
        }
    }
    let accounts = state_obj
        .get("accounts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item.get("id").and_then(Value::as_str)?.trim().to_string();
                    if id.is_empty() {
                        return None;
                    }
                    let email = item
                        .get("email")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    Some(OrcaRemoteAccountEntry { id, email })
                })
                .collect()
        })
        .unwrap_or_default();
    OrcaRemoteProviderRoster {
        active_id,
        accounts,
    }
}

pub fn find_remote_account_id_by_email(
    roster: &OrcaRemoteProviderRoster,
    email: &str,
) -> Option<String> {
    let target = email.trim();
    if target.is_empty() {
        return None;
    }
    roster
        .accounts
        .iter()
        .find(|entry| {
            entry
                .email
                .as_deref()
                .is_some_and(|e| e.eq_ignore_ascii_case(target))
        })
        .map(|entry| entry.id.clone())
}

pub fn list_live_antigravity_accounts(
    conn: &OrcaRuntimeConnection,
) -> Result<OrcaRemoteProviderRoster, String> {
    let res = call_local_rpc(
        conn,
        "accounts.antigravityList",
        json!({ "runtime": "host" }),
    )?;
    Ok(parse_remote_roster(
        &res,
        &["selectedAccountId", "activeAccountId"],
    ))
}

pub fn add_current_live_antigravity_account(
    conn: &OrcaRuntimeConnection,
) -> Result<OrcaRemoteProviderRoster, String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.antigravityAddCurrent",
        json!({ "runtime": "host" }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    Ok(parse_remote_roster(
        &res,
        &["selectedAccountId", "activeAccountId"],
    ))
}

pub fn select_live_antigravity_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: &str,
) -> Result<(), String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.antigravitySelect",
        json!({
            "target": { "runtime": "host" },
            "accountId": orca_account_id,
        }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    verify_account_selection(&res, "selectedAccountId", Some(orca_account_id))
}

pub fn remove_live_antigravity_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: &str,
) -> Result<OrcaRemoteProviderRoster, String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.antigravityRemove",
        json!({
            "target": { "runtime": "host" },
            "accountId": orca_account_id,
        }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    Ok(parse_remote_roster(
        &res,
        &["selectedAccountId", "activeAccountId"],
    ))
}

pub fn list_live_codex_and_claude_accounts(
    conn: &OrcaRuntimeConnection,
) -> Result<(OrcaRemoteProviderRoster, OrcaRemoteProviderRoster), String> {
    let res = call_local_rpc(conn, "accounts.list", json!({"refreshUsage": false}))?;
    let codex = res
        .get("codex")
        .map(|v| parse_remote_roster(v, &["activeAccountId"]))
        .unwrap_or_default();
    let claude = res
        .get("claude")
        .map(|v| parse_remote_roster(v, &["activeAccountId"]))
        .unwrap_or_default();
    Ok((codex, claude))
}

pub fn add_live_codex_from_home(
    conn: &OrcaRuntimeConnection,
    source_home: &Path,
) -> Result<OrcaRemoteProviderRoster, String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.addCodexFromHome",
        json!({
            "sourceHome": source_home.to_string_lossy(),
            "runtime": "host",
        }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    Ok(parse_remote_roster(&res, &["activeAccountId"]))
}

pub fn select_live_codex_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: Option<&str>,
) -> Result<(), String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.selectCodex",
        json!({ "accountId": orca_account_id }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    verify_account_selection(&res, "activeAccountId", orca_account_id)
}

pub fn remove_live_codex_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: &str,
) -> Result<(), String> {
    let _ = call_local_rpc_with_timeout(
        conn,
        "accounts.removeCodex",
        json!({ "accountId": orca_account_id }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    Ok(())
}

pub fn register_live_claude_account<F>(
    conn: &OrcaRuntimeConnection,
    email: &str,
    populate_config_dir: F,
) -> Result<OrcaRemoteProviderRoster, String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    let begin = call_local_rpc_with_timeout(
        conn,
        "accounts.beginClaudeSignIn",
        json!({ "runtime": "host" }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    let account_id = begin
        .get("accountId")
        .and_then(Value::as_str)
        .ok_or_else(|| "Orca beginClaudeSignIn 未返回 accountId".to_string())?
        .to_string();
    let config_dir_str = begin
        .get("configDir")
        .and_then(Value::as_str)
        .ok_or_else(|| "Orca beginClaudeSignIn 未返回 configDir".to_string())?
        .to_string();
    let config_dir = PathBuf::from(&config_dir_str);

    let step = (|| -> Result<OrcaRemoteProviderRoster, String> {
        fs::create_dir_all(&config_dir)
            .map_err(|e| format!("创建 Orca Claude 配置目录失败: {e}"))?;
        populate_config_dir(&config_dir)?;

        // Ensure `<configDir>/.claude.json` carries `oauthAccount.emailAddress` so Orca's
        // `readClaudeFolderLogin` resolves the account identity cleanly on finishClaudeSignIn.
        let trimmed_email = email.trim();
        if !trimmed_email.is_empty() {
            let state_file = config_dir.join(".claude.json");
            let mut state_doc = fs::read_to_string(&state_file)
                .ok()
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            if let Some(obj) = state_doc.as_object_mut() {
                let oauth_entry = obj.entry("oauthAccount").or_insert_with(|| json!({}));
                if let Some(oauth_obj) = oauth_entry.as_object_mut() {
                    oauth_obj
                        .entry("emailAddress")
                        .or_insert_with(|| json!(trimmed_email));
                }
            }
            if let Ok(serialized) = serde_json::to_string_pretty(&state_doc) {
                let _ = atomic_write::write_string_atomic(&state_file, &serialized);
            }
        }

        let finished = call_local_rpc_with_timeout(
            conn,
            "accounts.finishClaudeSignIn",
            json!({
                "accountId": account_id,
                "runtime": "host",
            }),
            RPC_ACCOUNT_MUTATION_TIMEOUT,
        )?;
        Ok(parse_remote_roster(&finished, &["activeAccountId"]))
    })();

    if step.is_err() {
        let _ = call_local_rpc(
            conn,
            "accounts.cancelClaudeSignIn",
            json!({
                "accountId": account_id,
                "runtime": "host",
            }),
        );
    }

    step
}

pub fn select_live_claude_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: Option<&str>,
) -> Result<(), String> {
    let res = call_local_rpc_with_timeout(
        conn,
        "accounts.selectClaude",
        json!({ "accountId": orca_account_id }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    verify_account_selection(&res, "activeAccountId", orca_account_id)
}

fn verify_account_selection(
    state: &Value,
    key: &str,
    expected: Option<&str>,
) -> Result<(), String> {
    if state.get(key) == Some(&json!(expected)) {
        return Ok(());
    }
    Err(crate::modules::i18n::translate(
        &crate::modules::config::get_user_config().language,
        "orca.messages.selectionNotConfirmed",
        &[],
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrcaAntigravitySyncOutcome {
    SkippedNotRunning,
    AlreadySelected(String),
    SelectedExisting(String),
    AddedAndSelected(String),
    SkippedAmbiguous,
    SkippedNotFoundAfterAdd,
}

fn find_matching_antigravity_account_ids(
    roster: &OrcaRemoteProviderRoster,
    email: &str,
) -> Vec<String> {
    roster
        .accounts
        .iter()
        .filter(|entry| {
            entry
                .email
                .as_deref()
                .is_some_and(|candidate| candidate.trim().eq_ignore_ascii_case(email))
        })
        .map(|entry| entry.id.clone())
        .collect()
}

pub fn reconcile_live_antigravity_selection_with<FList, FAdd, FSelect>(
    email: &str,
    mut list_fn: FList,
    mut add_fn: FAdd,
    mut select_fn: FSelect,
) -> Result<OrcaAntigravitySyncOutcome, String>
where
    FList: FnMut() -> Result<OrcaRemoteProviderRoster, String>,
    FAdd: FnMut() -> Result<OrcaRemoteProviderRoster, String>,
    FSelect: FnMut(&str) -> Result<(), String>,
{
    let target = email.trim();
    if target.is_empty() {
        return Ok(OrcaAntigravitySyncOutcome::SkippedNotFoundAfterAdd);
    }

    let roster = list_fn()?;
    let matches = find_matching_antigravity_account_ids(&roster, target);
    if matches.len() > 1 {
        return Ok(OrcaAntigravitySyncOutcome::SkippedAmbiguous);
    }
    if let [matched_id] = matches.as_slice() {
        if roster.active_id.as_deref() == Some(matched_id.as_str()) {
            return Ok(OrcaAntigravitySyncOutcome::AlreadySelected(
                matched_id.clone(),
            ));
        }
        select_fn(matched_id)?;
        return Ok(OrcaAntigravitySyncOutcome::SelectedExisting(
            matched_id.clone(),
        ));
    }

    let added = add_fn()?;
    let added_matches = find_matching_antigravity_account_ids(&added, target);
    if added_matches.len() > 1 {
        return Ok(OrcaAntigravitySyncOutcome::SkippedAmbiguous);
    }
    let [matched_id] = added_matches.as_slice() else {
        return Ok(OrcaAntigravitySyncOutcome::SkippedNotFoundAfterAdd);
    };
    if added.active_id.as_deref() == Some(matched_id.as_str()) {
        return Ok(OrcaAntigravitySyncOutcome::AddedAndSelected(
            matched_id.clone(),
        ));
    }
    select_fn(matched_id)?;
    Ok(OrcaAntigravitySyncOutcome::AddedAndSelected(
        matched_id.clone(),
    ))
}

#[cfg_attr(test, allow(dead_code))]
pub fn sync_live_antigravity_selection_best_effort(
    email: &str,
    account_id: &str,
) -> Result<OrcaAntigravitySyncOutcome, String> {
    let Ok(user_data_dir) = default_user_data_dir() else {
        return Ok(OrcaAntigravitySyncOutcome::SkippedNotRunning);
    };
    let Some(conn) = read_live_runtime_connection(&user_data_dir) else {
        return Ok(OrcaAntigravitySyncOutcome::SkippedNotRunning);
    };
    let ensure_current = || {
        if crate::modules::account::get_current_account_id()?.as_deref() == Some(account_id) {
            Ok(())
        } else {
            Err("ANTIGRAVITY_SWITCH_SUPERSEDED".to_string())
        }
    };
    reconcile_live_antigravity_selection_with(
        email,
        || list_live_antigravity_accounts(&conn),
        || {
            ensure_current()?;
            add_current_live_antigravity_account(&conn)
        },
        |id| {
            ensure_current()?;
            select_live_antigravity_account(&conn, id)
        },
    )
}

pub fn remove_live_claude_account(
    conn: &OrcaRuntimeConnection,
    orca_account_id: &str,
) -> Result<(), String> {
    let _ = call_local_rpc_with_timeout(
        conn,
        "accounts.removeClaude",
        json!({ "accountId": orca_account_id }),
        RPC_ACCOUNT_MUTATION_TIMEOUT,
    )?;
    Ok(())
}

fn resolve_active_profile_state_db(user_data_dir: &Path) -> Option<PathBuf> {
    let index_path = user_data_dir.join("orca-profile-index.json");
    if let Ok(raw) = fs::read_to_string(&index_path) {
        if let Ok(doc) = serde_json::from_str::<Value>(&raw) {
            if let Some(active_id) = doc
                .get("activeProfileId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let candidate = user_data_dir
                    .join("profiles")
                    .join(active_id)
                    .join("profile-state.db");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let fallback = user_data_dir
        .join("profiles")
        .join("local-default")
        .join("profile-state.db");
    fallback.is_file().then_some(fallback)
}

fn read_profile_state_db_settings(user_data_dir: &Path) -> Option<Map<String, Value>> {
    let db_path = resolve_active_profile_state_db(user_data_dir)?;
    let conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let payload: String = conn
        .query_row(
            "SELECT payload FROM profile_state_documents WHERE domain = 'settings' LIMIT 1",
            [],
            |row| row.get(0),
        )
        .ok()?;
    let parsed: Value = serde_json::from_str(&payload).ok()?;
    parsed.as_object().cloned()
}

pub fn read_orca_data_settings(user_data_dir: &Path) -> Map<String, Value> {
    if let Some(conn) = read_live_runtime_connection(user_data_dir) {
        if let Ok(res) = call_local_rpc(&conn, "settings.get", Value::Null) {
            if let Some(settings) = res.get("settings").and_then(Value::as_object) {
                return settings.clone();
            }
        }
    }
    let data_path = user_data_dir.join(ORCA_DATA_FILE);
    if let Ok(raw) = fs::read_to_string(&data_path) {
        if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
            if let Some(settings) = parsed.get("settings").and_then(Value::as_object) {
                return settings.clone();
            }
        }
    }
    read_profile_state_db_settings(user_data_dir).unwrap_or_default()
}

pub struct OrcaAgentApplyPayload<'a> {
    pub orca_agent_id: &'a str,
    pub command_path: Option<&'a str>,
    pub user_args: Option<&'a str>,
    pub set_env: &'a [OrcaEnvVar],
    pub remove_env: &'a [String],
    pub reset_codex_to_system: bool,
    pub reset_claude_to_system: bool,
}

pub fn apply_agent_launch_to_orca(
    user_data_dir: &Path,
    payload: &OrcaAgentApplyPayload<'_>,
) -> Result<bool, String> {
    if let Some(conn) = read_live_runtime_connection(user_data_dir) {
        apply_agent_launch_via_rpc(&conn, payload)?;
        return Ok(true);
    }

    if resolve_active_profile_state_db(user_data_dir).is_none() {
        apply_agent_launch_to_orca_data_file(user_data_dir, payload)?;
    }
    Ok(false)
}

fn apply_agent_launch_via_rpc(
    conn: &OrcaRuntimeConnection,
    payload: &OrcaAgentApplyPayload<'_>,
) -> Result<(), String> {
    let agent = payload.orca_agent_id;

    if payload.reset_codex_to_system {
        select_live_codex_account(conn, None)?;
    }
    if payload.reset_claude_to_system {
        select_live_claude_account(conn, None)?;
    }

    call_local_rpc(
        conn,
        "settings.mutateAgentLaunch",
        json!({
            "type": "command", "agent": agent,
            "value": payload.command_path.unwrap_or_default().trim(),
        }),
    )?;

    if let Some(args) = payload.user_args {
        call_local_rpc(
            conn,
            "settings.mutateAgentLaunch",
            json!({"type": "user-arguments", "agent": agent, "value": args.trim()}),
        )?;
    }

    for key in payload.remove_env {
        if !key.trim().is_empty() {
            call_local_rpc(
                conn,
                "settings.mutateAgentLaunch",
                json!({"type": "environment-remove", "agent": agent, "name": key.trim()}),
            )?;
        }
    }

    for env_var in payload.set_env {
        let key = env_var.name.trim();
        if !key.is_empty() {
            call_local_rpc(
                conn,
                "settings.mutateAgentLaunch",
                json!({"type": "environment-set", "agent": agent, "name": key, "value": env_var.value}),
            )?;
        }
    }

    Ok(())
}

/// Safely patches `<userData>/orca-data.json` ONLY when the file already exists on disk.
pub fn patch_existing_orca_data_json<F>(user_data_dir: &Path, mutator: F) -> Result<bool, String>
where
    F: FnOnce(&mut Map<String, Value>),
{
    let data_path = user_data_dir.join(ORCA_DATA_FILE);
    if !data_path.is_file() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&data_path)
        .map_err(|e| format!("读取 Orca 配置文件失败 ({}): {e}", data_path.display()))?;
    let mut doc: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("解析 Orca 配置文件失败 ({}): {e}", data_path.display()))?;
    let Some(root_obj) = doc.as_object_mut() else {
        return Err("Orca 配置文件根节点不是 JSON 对象".to_string());
    };
    let settings_val = root_obj.entry("settings").or_insert_with(|| json!({}));
    if !settings_val.is_object() {
        *settings_val = json!({});
    }
    let settings_obj = settings_val.as_object_mut().unwrap();
    mutator(settings_obj);

    let serialized =
        serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化 Orca 配置文件失败: {e}"))?;
    atomic_write::write_string_atomic(&data_path, &serialized)?;
    Ok(true)
}

fn ensure_nested_obj<'a>(
    parent: &'a mut Map<String, Value>,
    key: &str,
) -> &'a mut Map<String, Value> {
    let entry = parent.entry(key.to_string()).or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    entry.as_object_mut().unwrap()
}

fn apply_agent_launch_to_orca_data_file(
    user_data_dir: &Path,
    payload: &OrcaAgentApplyPayload<'_>,
) -> Result<bool, String> {
    patch_existing_orca_data_json(user_data_dir, |settings| {
        let agent = payload.orca_agent_id;

        if payload.reset_codex_to_system {
            settings.insert("activeCodexManagedAccountId".to_string(), Value::Null);
        }
        if payload.reset_claude_to_system {
            settings.insert("activeClaudeManagedAccountId".to_string(), Value::Null);
        }

        let cmd_map = ensure_nested_obj(settings, "agentCmdOverrides");
        match payload.command_path {
            Some(cmd) if !cmd.trim().is_empty() => {
                cmd_map.insert(agent.to_string(), Value::String(cmd.trim().to_string()));
            }
            _ => {
                cmd_map.remove(agent);
            }
        }

        if let Some(args) = payload.user_args {
            let args_map = ensure_nested_obj(settings, "agentDefaultArgs");
            let trimmed = args.trim();
            if trimmed.is_empty() {
                args_map.remove(agent);
            } else {
                args_map.insert(agent.to_string(), Value::String(trimmed.to_string()));
            }
        }

        let env_outer = ensure_nested_obj(settings, "agentDefaultEnv");
        let agent_env = ensure_nested_obj(env_outer, agent);
        for key in payload.remove_env {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                agent_env.remove(trimmed);
            }
        }
        for env_var in payload.set_env {
            let trimmed = env_var.name.trim();
            if !trimmed.is_empty() {
                agent_env.insert(trimmed.to_string(), Value::String(env_var.value.clone()));
            }
        }
        if agent_env.is_empty() {
            env_outer.remove(agent);
        }
    })
}

pub fn update_native_settings(
    user_data_dir: &Path,
    agent_default_surface: Option<&str>,
    default_tui_agent: Option<Option<&str>>,
    ui_language: Option<&str>,
) -> Result<bool, String> {
    let mut applied_live = false;

    if let Some(conn) = read_live_runtime_connection(user_data_dir) {
        let mut patch = Map::new();
        if let Some(surface) = agent_default_surface {
            let normalized = if surface == "terminal" {
                "terminal"
            } else {
                "chat"
            };
            patch.insert("agentDefaultSurface".to_string(), json!(normalized));
            patch.insert("agentDefaultSurfaceChosen".to_string(), json!(true));
        }
        if let Some(agent_opt) = default_tui_agent {
            let val = match agent_opt {
                Some(a) if !a.trim().is_empty() => json!(a.trim()),
                _ => Value::Null,
            };
            patch.insert("defaultTuiAgent".to_string(), val);
        }
        if let Some(lang) = ui_language {
            if !lang.trim().is_empty() {
                patch.insert("uiLanguage".to_string(), json!(lang.trim()));
            }
        }
        if !patch.is_empty() {
            for method in ["settings.update", "settings.patch"] {
                if call_local_rpc(&conn, method, Value::Object(patch.clone())).is_ok() {
                    applied_live = true;
                    break;
                }
            }
        }
    }

    let wrote_file = patch_existing_orca_data_json(user_data_dir, |settings| {
        if let Some(surface) = agent_default_surface {
            let normalized = if surface == "terminal" {
                "terminal"
            } else {
                "chat"
            };
            settings.insert("agentDefaultSurface".to_string(), json!(normalized));
            settings.insert("agentDefaultSurfaceChosen".to_string(), json!(true));
        }
        if let Some(agent_opt) = default_tui_agent {
            let val = match agent_opt {
                Some(a) if !a.trim().is_empty() => json!(a.trim()),
                _ => Value::Null,
            };
            settings.insert("defaultTuiAgent".to_string(), val);
        }
        if let Some(lang) = ui_language {
            if !lang.trim().is_empty() {
                settings.insert("uiLanguage".to_string(), json!(lang.trim()));
            }
        }
    })?;
    let _ = wrote_file;

    Ok(applied_live)
}

pub fn read_effective_native_preferences(
    user_data_dir: &Path,
    fallback_prefs: &HashMap<String, String>,
) -> (String, Option<String>, Option<String>) {
    let settings = read_orca_data_settings(user_data_dir);
    let surface = settings
        .get("agentDefaultSurface")
        .and_then(Value::as_str)
        .or_else(|| {
            fallback_prefs
                .get("agentDefaultSurface")
                .map(String::as_str)
        })
        .unwrap_or("chat")
        .to_string();
    let default_agent = settings
        .get("defaultTuiAgent")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            fallback_prefs
                .get("defaultTuiAgent")
                .filter(|s| !s.is_empty())
                .cloned()
        });
    let ui_lang = settings
        .get("uiLanguage")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            fallback_prefs
                .get("uiLanguage")
                .filter(|s| !s.is_empty())
                .cloned()
        });
    (surface, default_agent, ui_lang)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn native_account_selection_requires_the_expected_account_in_orcas_response() {
        assert!(verify_account_selection(
            &json!({"activeAccountId": "expected"}),
            "activeAccountId",
            Some("expected")
        )
        .is_ok());
        assert!(verify_account_selection(
            &json!({"activeAccountId": "other"}),
            "activeAccountId",
            Some("expected")
        )
        .is_err());
        assert!(verify_account_selection(&json!({}), "activeAccountId", None).is_err());
        assert!(verify_account_selection(
            &json!({"activeAccountId": null}),
            "activeAccountId",
            None
        )
        .is_ok());
    }

    #[test]
    fn live_agent_launch_uses_orca_mutation_parameters() {
        let temp = tempfile::tempdir().unwrap();
        let socket = temp.path().join("orca.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            for expected in [
                json!({"type": "command", "agent": "grok", "value": "/tmp/run-grok"}),
                json!({"type": "user-arguments", "agent": "grok", "value": "--test"}),
                json!({"type": "environment-remove", "agent": "grok", "name": "OLD_HOME"}),
                json!({"type": "environment-set", "agent": "grok", "name": "GROK_HOME", "value": "/tmp/grok"}),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["method"], "settings.mutateAgentLaunch");
                assert_eq!(request["params"], expected);
                writeln!(stream, "{}", json!({"id": request["id"], "ok": true})).unwrap();
            }
        });
        let conn = OrcaRuntimeConnection {
            runtime_id: String::new(),
            pid: std::process::id(),
            transport_kind: "unix".into(),
            endpoint: socket.to_string_lossy().into_owned(),
            auth_token: "test-token".into(),
        };
        apply_agent_launch_via_rpc(
            &conn,
            &OrcaAgentApplyPayload {
                orca_agent_id: "grok",
                command_path: Some("/tmp/run-grok"),
                user_args: Some("--test"),
                set_env: &[OrcaEnvVar {
                    name: "GROK_HOME".into(),
                    value: "/tmp/grok".into(),
                }],
                remove_env: &["OLD_HOME".into()],
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            },
        )
        .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn unix_rpc_framing_skips_keepalive_and_validates_runtime_id() {
        let temp = tempfile::tempdir().expect("tempdir");
        let sock_path = temp.path().join("orca-test.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind socket");

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            reader.read_line(&mut line).expect("read request");
            let req: Value = serde_json::from_str(line.trim()).expect("json req");
            assert_eq!(req["authToken"], json!("secret-token"));
            assert_eq!(req["method"], json!("settings.mutateAgentLaunch"));
            assert_eq!(req["params"]["agent"], json!("codex"));
            let req_id = req["id"].as_str().unwrap().to_string();

            writeln!(stream, "{{\"_keepalive\":true}}").unwrap();
            writeln!(
                stream,
                "{{\"id\":\"other-id\",\"ok\":true,\"result\":null}}"
            )
            .unwrap();
            writeln!(
                stream,
                "{}",
                json!({
                    "id": req_id,
                    "ok": true,
                    "_meta": { "runtimeId": "rt-expected" },
                    "result": { "applied": true }
                })
            )
            .unwrap();
            stream.flush().unwrap();
        });

        let conn = OrcaRuntimeConnection {
            runtime_id: "rt-expected".to_string(),
            pid: std::process::id(),
            transport_kind: "unix".to_string(),
            endpoint: sock_path.to_string_lossy().into_owned(),
            auth_token: "secret-token".to_string(),
        };
        let res = call_local_rpc(
            &conn,
            "settings.mutateAgentLaunch",
            json!({ "agent": "codex", "mutation": { "kind": "command", "command": "/tmp/run" } }),
        )
        .expect("rpc call ok");
        assert_eq!(res["applied"], json!(true));
        server.join().unwrap();
    }

    #[test]
    fn unix_rpc_rejects_mismatched_runtime_id() {
        let temp = tempfile::tempdir().expect("tempdir");
        let sock_path = temp.path().join("orca-mismatch.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind socket");

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            reader.read_line(&mut line).expect("read request");
            let req: Value = serde_json::from_str(line.trim()).expect("json req");
            let req_id = req["id"].as_str().unwrap().to_string();
            writeln!(
                stream,
                "{}",
                json!({
                    "id": req_id,
                    "ok": true,
                    "_meta": { "runtimeId": "rt-wrong" },
                    "result": {}
                })
            )
            .unwrap();
            stream.flush().unwrap();
        });

        let conn = OrcaRuntimeConnection {
            runtime_id: "rt-expected".to_string(),
            pid: std::process::id(),
            transport_kind: "unix".to_string(),
            endpoint: sock_path.to_string_lossy().into_owned(),
            auth_token: "tok".to_string(),
        };
        let err = call_local_rpc(&conn, "settings.get", Value::Null).expect_err("must reject");
        assert!(err.contains("不匹配"));
        server.join().unwrap();
    }
}

#[cfg(test)]
mod antigravity_sync_tests {
    use super::*;

    #[test]
    fn reconcile_antigravity_selection_already_selected_skips_rpc_mutations() {
        let mut add_called = false;
        let mut select_called = false;
        let outcome = reconcile_live_antigravity_selection_with(
            "B@example.com",
            || {
                Ok(OrcaRemoteProviderRoster {
                    active_id: Some("id-b".to_string()),
                    accounts: vec![
                        OrcaRemoteAccountEntry {
                            id: "id-a".to_string(),
                            email: Some("a@example.com".to_string()),
                        },
                        OrcaRemoteAccountEntry {
                            id: "id-b".to_string(),
                            email: Some("b@example.com".to_string()),
                        },
                    ],
                })
            },
            || {
                add_called = true;
                unreachable!("add should not be called")
            },
            |_| {
                select_called = true;
                unreachable!("select should not be called")
            },
        )
        .expect("reconcile ok");
        assert_eq!(
            outcome,
            OrcaAntigravitySyncOutcome::AlreadySelected("id-b".to_string())
        );
        assert!(!add_called);
        assert!(!select_called);
    }

    #[test]
    fn reconcile_antigravity_selection_existing_unselected_calls_select_without_add() {
        let mut add_called = false;
        let mut selected = Vec::new();
        let outcome = reconcile_live_antigravity_selection_with(
            "b@example.com",
            || {
                Ok(OrcaRemoteProviderRoster {
                    active_id: Some("id-a".to_string()),
                    accounts: vec![
                        OrcaRemoteAccountEntry {
                            id: "id-a".to_string(),
                            email: Some("a@example.com".to_string()),
                        },
                        OrcaRemoteAccountEntry {
                            id: "id-b".to_string(),
                            email: Some("b@example.com".to_string()),
                        },
                    ],
                })
            },
            || {
                add_called = true;
                unreachable!("add should not be called")
            },
            |id| {
                selected.push(id.to_string());
                Ok(())
            },
        )
        .expect("reconcile ok");
        assert_eq!(
            outcome,
            OrcaAntigravitySyncOutcome::SelectedExisting("id-b".to_string())
        );
        assert!(!add_called);
        assert_eq!(selected, vec!["id-b"]);
    }

    #[test]
    fn reconcile_antigravity_selection_missing_account_calls_add_current_then_select() {
        let mut add_called = false;
        let mut selected = Vec::new();
        let outcome = reconcile_live_antigravity_selection_with(
            "b@example.com",
            || {
                Ok(OrcaRemoteProviderRoster {
                    active_id: Some("id-a".to_string()),
                    accounts: vec![OrcaRemoteAccountEntry {
                        id: "id-a".to_string(),
                        email: Some("a@example.com".to_string()),
                    }],
                })
            },
            || {
                add_called = true;
                Ok(OrcaRemoteProviderRoster {
                    active_id: Some("id-a".to_string()),
                    accounts: vec![
                        OrcaRemoteAccountEntry {
                            id: "id-a".to_string(),
                            email: Some("a@example.com".to_string()),
                        },
                        OrcaRemoteAccountEntry {
                            id: "id-b".to_string(),
                            email: Some("b@example.com".to_string()),
                        },
                    ],
                })
            },
            |id| {
                selected.push(id.to_string());
                Ok(())
            },
        )
        .expect("reconcile ok");
        assert_eq!(
            outcome,
            OrcaAntigravitySyncOutcome::AddedAndSelected("id-b".to_string())
        );
        assert!(add_called);
        assert_eq!(selected, vec!["id-b"]);
    }

    #[test]
    fn reconcile_antigravity_selection_ambiguous_email_skips_without_select() {
        let mut select_called = false;
        let outcome = reconcile_live_antigravity_selection_with(
            "a@example.com",
            || {
                Ok(OrcaRemoteProviderRoster {
                    active_id: Some("id-1".to_string()),
                    accounts: vec![
                        OrcaRemoteAccountEntry {
                            id: "id-1".to_string(),
                            email: Some("a@example.com".to_string()),
                        },
                        OrcaRemoteAccountEntry {
                            id: "id-2".to_string(),
                            email: Some("a@example.com".to_string()),
                        },
                    ],
                })
            },
            || unreachable!("add should not be called"),
            |_| {
                select_called = true;
                Ok(())
            },
        )
        .expect("reconcile ok");
        assert_eq!(outcome, OrcaAntigravitySyncOutcome::SkippedAmbiguous);
        assert!(!select_called);
    }

    #[test]
    fn reconcile_antigravity_selection_missing_after_add_returns_skipped_not_found() {
        let mut select_called = false;
        let outcome = reconcile_live_antigravity_selection_with(
            "b@example.com",
            || Ok(OrcaRemoteProviderRoster::default()),
            || Ok(OrcaRemoteProviderRoster::default()),
            |_| {
                select_called = true;
                Ok(())
            },
        )
        .expect("reconcile ok");
        assert_eq!(outcome, OrcaAntigravitySyncOutcome::SkippedNotFoundAfterAdd);
        assert!(!select_called);
    }
}
