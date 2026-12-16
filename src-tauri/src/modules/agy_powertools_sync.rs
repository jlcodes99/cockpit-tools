use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::{Account, TokenData};
use crate::modules::{account, antigravity_credential, atomic_write, logger};

static SYNC_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

const CRED_MAX_CREDENTIAL_BLOB_SIZE: usize = 5 * 512;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PowertoolsSyncReport {
    pub skipped_pending_switch: bool,
    pub imported_to_cockpit: usize,
    pub updated_in_cockpit: usize,
    pub exported_to_powertools: usize,
    pub updated_in_powertools: usize,
    pub cockpit_active_updated: bool,
    pub powertools_active_updated: bool,
    pub skipped_conflicts: usize,
    pub skipped_ineligible: usize,
    pub warnings: Vec<String>,
}

impl PowertoolsSyncReport {
    pub fn changed_cockpit(&self) -> bool {
        self.imported_to_cockpit > 0 || self.updated_in_cockpit > 0 || self.cockpit_active_updated
    }
}

#[derive(Debug, Clone)]
struct VerifiedCredential {
    email: String,
    refresh_token: String,
    access_token: String,
    expiry_timestamp: i64,
    id_token: Option<String>,
    raw_json: String,
    cred_hash: String,
    refresh_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PowertoolsAccountEntry {
    id: String,
    email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(rename = "credHash", default, skip_serializing_if = "Option::is_none")]
    cred_hash: Option<String>,
    #[serde(rename = "refreshHash", default, skip_serializing_if = "Option::is_none")]
    refresh_hash: Option<String>,
    #[serde(rename = "hasCredential", default)]
    has_credential: bool,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    quarantined: bool,
    #[serde(rename = "invalidCredHash", default, skip_serializing_if = "Option::is_none")]
    invalid_cred_hash: Option<String>,
    #[serde(rename = "invalidRefreshHash", default, skip_serializing_if = "Option::is_none")]
    invalid_refresh_hash: Option<String>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PowertoolsAccountsFile {
    #[serde(default = "default_accounts_version")]
    version: u32,
    #[serde(rename = "activeId", default)]
    active_id: Option<String>,
    #[serde(rename = "pendingSwitch", default, skip_serializing_if = "Option::is_none")]
    pending_switch: Option<serde_json::Value>,
    #[serde(default)]
    accounts: Vec<PowertoolsAccountEntry>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

fn default_accounts_version() -> u32 {
    1
}

impl Default for PowertoolsAccountsFile {
    fn default() -> Self {
        Self {
            version: 1,
            active_id: None,
            pending_switch: None,
            accounts: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

pub(crate) struct PowertoolsSyncEnv<'a> {
    pub gemini_dir: PathBuf,
    pub plugin_data_dir: PathBuf,
    pub read_active_credential: &'a dyn Fn() -> Result<Option<String>, String>,
    pub read_slot: &'a dyn Fn(&str) -> Result<Option<String>, String>,
    pub write_slot: &'a dyn Fn(&str, &str) -> Result<(), String>,
    pub list_cockpit_accounts: &'a dyn Fn() -> Result<Vec<Account>, String>,
    pub upsert_cockpit_account:
        &'a dyn Fn(String, Option<String>, TokenData) -> Result<Account, String>,
    pub get_current_cockpit_id: &'a dyn Fn() -> Result<Option<String>, String>,
    pub set_current_cockpit_id: &'a dyn Fn(&str) -> Result<(), String>,
}

pub fn cred_hash(raw_payload: &str) -> String {
    let digest = Sha256::digest(raw_payload.as_bytes());
    digest[..6].iter().map(|b| format!("{b:02X}")).collect()
}

pub fn refresh_hash(refresh_token: &str) -> String {
    let digest = Sha256::digest(refresh_token.trim().as_bytes());
    digest[..6].iter().map(|b| format!("{b:02x}")).collect()
}

pub fn is_valid_powertools_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn next_powertools_id(existing: &HashSet<String>) -> String {
    loop {
        let candidate = format!("acct-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
}

fn decode_jwt_email(id_token: &str) -> Option<String> {
    let payload_b64 = id_token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload_b64.as_bytes()).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    value
        .get("email")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.contains('@'))
        .map(ToOwned::to_owned)
}

fn parse_expiry_timestamp(expiry: Option<&str>) -> i64 {
    expiry
        .and_then(|s| DateTime::parse_from_rfc3339(s.trim()).ok())
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| Utc::now().timestamp() + 3600)
}

fn verify_credential_identity(
    raw_json: &str,
    expected_email: Option<&str>,
) -> Result<VerifiedCredential, String> {
    let parsed = antigravity_credential::parse_antigravity_system_credential(raw_json)?;
    let normalized = antigravity_credential::normalize_antigravity_credential_secret(raw_json)?;
    let raw_value: serde_json::Value = serde_json::from_str(normalized.trim())
        .map_err(|e| format!("解析凭据 JSON 失败: {e}"))?;
    let id_token = raw_value
        .get("id_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned);
    let jwt_email = id_token.as_deref().and_then(decode_jwt_email);
    let declared_email = parsed
        .id_token_email
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.contains('@'))
        .map(ToOwned::to_owned);

    if let (Some(decl), Some(jwt)) = (&declared_email, &jwt_email) {
        if !decl.eq_ignore_ascii_case(jwt) {
            return Err("凭据 id_token_email 与 JWT 邮箱不一致（疑似串号）".to_string());
        }
    }

    let email = declared_email
        .or(jwt_email)
        .ok_or_else(|| "凭据缺少可验证的邮箱字段".to_string())?;

    if let Some(expected) = expected_email {
        if !expected.trim().eq_ignore_ascii_case(&email) {
            return Err("凭据所属邮箱与条目邮箱不一致".to_string());
        }
    }

    let r_hash = refresh_hash(&parsed.refresh_token);
    let c_hash = cred_hash(&normalized);
    let expiry_timestamp = parse_expiry_timestamp(parsed.expiry.as_deref());

    Ok(VerifiedCredential {
        email,
        refresh_token: parsed.refresh_token,
        access_token: parsed.access_token.unwrap_or_default(),
        expiry_timestamp,
        id_token,
        raw_json: normalized,
        cred_hash: c_hash,
        refresh_hash: r_hash,
    })
}

fn verified_to_token_data(cred: &VerifiedCredential) -> TokenData {
    let now = Utc::now().timestamp();
    let expires_in = (cred.expiry_timestamp - now).max(60);
    let mut token = TokenData::new(
        cred.access_token.clone(),
        cred.refresh_token.clone(),
        expires_in,
        Some(cred.email.clone()),
        None,
        None,
    )
    .with_oauth_metadata(None, cred.id_token.clone());
    token.expiry_timestamp = cred.expiry_timestamp;
    token
}

fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = trimmed.split('@');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(local), Some(domain), None) => {
            !local.is_empty()
                && !domain.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        _ => false,
    }
}

fn is_json_unified(raw_json: &str) -> bool {
    antigravity_credential::normalize_antigravity_credential_secret(raw_json)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text.trim()).ok())
        .and_then(|val| val.get("unified").and_then(|u| u.as_bool()))
        == Some(true)
}

fn is_cockpit_account_blocked(account: &Account) -> bool {
    account.disabled
        || account.disabled_reason.as_deref().is_some_and(|r| {
            r.contains("verification_required") || r.contains("VALIDATION_REQUIRED")
        })
        || account.quota.as_ref().is_some_and(|q| q.is_forbidden)
        || account.quota_error.as_ref().is_some_and(|err| {
            err.code == Some(403)
                || err
                    .validation_url
                    .as_deref()
                    .is_some_and(|u| !u.trim().is_empty())
                || err.reason.as_deref().is_some_and(|r| {
                    r.contains("VALIDATION_REQUIRED") || r.contains("verification")
                })
        })
}

fn is_cockpit_account_eligible_for_export(account: &Account) -> bool {
    !account.pending_oauth
        && !account.token.refresh_token.trim().is_empty()
        && is_valid_email(&account.email)
        && !is_cockpit_account_blocked(account)
}

fn serialize_powertools_value(
    account: &Account,
    unified: bool,
    include_id_token: bool,
) -> Result<String, String> {
    let raw = if include_id_token {
        antigravity_credential::build_antigravity_credential_payload(account)?
    } else {
        let mut stripped = account.clone();
        stripped.token.id_token = None;
        antigravity_credential::build_antigravity_credential_payload(&stripped)?
    };
    if !unified {
        return Ok(raw);
    }
    let mut val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("序列化 unified Powertools 凭据失败: {e}"))?;
    val["unified"] = serde_json::json!(true);
    serde_json::to_string(&val).map_err(|e| format!("序列化 unified Powertools 凭据失败: {e}"))
}

fn build_powertools_payload(account: &Account, unified: bool) -> Result<String, String> {
    let payload = serialize_powertools_value(account, unified, true)?;
    #[cfg(any(test, target_os = "windows"))]
    if payload.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE && account.token.id_token.is_some() {
        let compact = serialize_powertools_value(account, unified, false)?;
        if compact.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE {
            return Ok(compact);
        }
        return Err("ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE".to_string());
    }
    #[cfg(any(test, target_os = "windows"))]
    if payload.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE {
        return Err("ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE".to_string());
    }
    Ok(payload)
}

fn non_empty_trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn is_quarantined_for(entry: &PowertoolsAccountEntry, r_hash: &str, c_hash: &str) -> bool {
    if !entry.quarantined {
        return false;
    }
    let inv_r = non_empty_trimmed(entry.invalid_refresh_hash.as_deref());
    let inv_c = non_empty_trimmed(entry.invalid_cred_hash.as_deref());
    inv_r == Some(r_hash) || inv_c == Some(c_hash) || (inv_r.is_none() && inv_c.is_none())
}

fn entry_timestamp_ms(entry: &PowertoolsAccountEntry) -> i64 {
    [
        "lastUsedAtMs",
        "syncedAtMs",
        "quotaObservedAtMs",
        "lastSwitchedAt",
        "addedAt",
    ]
    .iter()
    .filter_map(|key| entry.extra.get(*key).and_then(|v| v.as_i64()))
    .max()
    .unwrap_or(0)
}

fn cockpit_timestamp_ms(account: &Account) -> i64 {
    account
        .last_switched_at
        .unwrap_or(account.created_at)
        .saturating_mul(1000)
}

fn read_accounts_file(path: &Path) -> Result<(bool, PowertoolsAccountsFile), String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => {
            let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
            if trimmed.trim().is_empty() {
                return Err("agy-powertools accounts.json 为空，已中止同步以防覆盖".to_string());
            }
            let parsed: PowertoolsAccountsFile = serde_json::from_str(trimmed)
                .map_err(|e| format!("解析 agy-powertools accounts.json 失败: {e}"))?;
            Ok((true, parsed))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            Ok((false, PowertoolsAccountsFile::default()))
        }
        Err(err) => Err(format!("读取 agy-powertools accounts.json 失败: {err}")),
    }
}

fn is_pending_switch_active(plugin_data_dir: &Path) -> Result<bool, String> {
    let path = plugin_data_dir.join("pending-switch.json");
    match std::fs::read_to_string(&path) {
        Ok(raw) => Ok(!raw.trim().is_empty()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("读取 agy-powertools pending-switch.json 失败: {err}")),
    }
}

pub fn sync_accounts() -> Result<PowertoolsSyncReport, String> {
    let home = dirs::home_dir().ok_or("无法获取 Home 目录")?;
    let gemini_dir = home.join(".gemini");
    let plugin_data_dir = gemini_dir
        .join("antigravity")
        .join("plugin_data")
        .join("agy-powertools");

    let env = PowertoolsSyncEnv {
        gemini_dir,
        plugin_data_dir,
        read_active_credential: &antigravity_credential::read_antigravity_desktop_credential_raw,
        read_slot: &read_powertools_slot,
        write_slot: &write_powertools_slot,
        list_cockpit_accounts: &account::list_accounts,
        upsert_cockpit_account: &account::upsert_account,
        get_current_cockpit_id: &account::get_current_account_id,
        set_current_cockpit_id: &account::set_current_account_id,
    };
    sync_accounts_with_env(&env)
}

pub(crate) fn sync_accounts_with_env(
    env: &PowertoolsSyncEnv<'_>,
) -> Result<PowertoolsSyncReport, String> {
    let _sync_guard = SYNC_LOCK
        .lock()
        .map_err(|_| "agy-powertools 同步锁已损坏".to_string())?;
    let mut report = PowertoolsSyncReport::default();

    if is_pending_switch_active(&env.plugin_data_dir)? {
        report.skipped_pending_switch = true;
        return Ok(report);
    }

    let accounts_path = env.plugin_data_dir.join("accounts.json");
    let (file_existed, mut pt_file) = read_accounts_file(&accounts_path)?;
    if pt_file.pending_switch.as_ref().is_some_and(|v| !v.is_null()) {
        report.skipped_pending_switch = true;
        return Ok(report);
    }
    let unified = antigravity_credential::unified_session(&env.gemini_dir)?;

    let active_cred = match (env.read_active_credential)()? {
        Some(raw) => match verify_credential_identity(&raw, None) {
            Ok(verified) => Some(verified),
            Err(err) => {
                report
                    .warnings
                    .push(format!("跳过不可验证的系统活动凭据: {err}"));
                None
            }
        },
        None => None,
    };

    struct PowertoolsCandidate {
        cred: VerifiedCredential,
        is_active: bool,
        timestamp_ms: i64,
    }

    let mut pt_candidates: HashMap<String, PowertoolsCandidate> = HashMap::new();
    for entry in &pt_file.accounts {
        if entry.disabled || entry.quarantined || !entry.has_credential || !is_valid_powertools_id(&entry.id) {
            continue;
        }
        let email_key = entry.email.trim().to_ascii_lowercase();
        if email_key.is_empty() {
            continue;
        }
        match (env.read_slot)(&entry.id) {
            Ok(Some(raw)) => match verify_credential_identity(&raw, Some(&entry.email)) {
                Ok(verified) => {
                    if is_quarantined_for(entry, &verified.refresh_hash, &verified.cred_hash) {
                        continue;
                    }
                    pt_candidates.insert(
                        email_key,
                        PowertoolsCandidate {
                            cred: verified,
                            is_active: false,
                            timestamp_ms: entry_timestamp_ms(entry),
                        },
                    );
                }
                Err(err) => {
                    report.skipped_conflicts += 1;
                    report
                        .warnings
                        .push(format!("Powertools 槽位 {} 校验失败: {err}", entry.id));
                }
            },
            Ok(None) => {}
            Err(err) => {
                report
                    .warnings
                    .push(format!("读取 Powertools 槽位 {} 失败: {err}", entry.id));
            }
        }
    }

    if let Some(active) = &active_cred {
        let email_key = active.email.trim().to_ascii_lowercase();
        let quarantined_in_pt = pt_file
            .accounts
            .iter()
            .find(|e| e.email.trim().eq_ignore_ascii_case(&email_key))
            .is_some_and(|e| {
                e.disabled || is_quarantined_for(e, &active.refresh_hash, &active.cred_hash)
            });
        if !quarantined_in_pt {
            pt_candidates.insert(
                email_key,
                PowertoolsCandidate {
                    cred: active.clone(),
                    is_active: true,
                    timestamp_ms: Utc::now().timestamp_millis(),
                },
            );
        }
    }

    // Step 1: Powertools / active system credential -> Cockpit
    let mut cockpit_accounts = (env.list_cockpit_accounts)()?;
    let mut cockpit_by_email: HashMap<String, Account> = HashMap::new();
    let mut cockpit_email_by_rt: HashMap<String, String> = HashMap::new();
    for acct in &cockpit_accounts {
        let key = acct.email.trim().to_ascii_lowercase();
        if !key.is_empty() {
            cockpit_by_email.insert(key.clone(), acct.clone());
            if !acct.token.refresh_token.trim().is_empty() {
                cockpit_email_by_rt.insert(acct.token.refresh_token.clone(), key);
            }
        }
    }

    let mut cockpit_mutated = false;
    for (email_key, cand) in &pt_candidates {
        if let Some(owner_email) = cockpit_email_by_rt.get(&cand.cred.refresh_token) {
            if owner_email != email_key {
                report.skipped_conflicts += 1;
                report.warnings.push(format!(
                    "跳过导入 {}: refresh_token 已被 Cockpit 另一个账号占用",
                    cand.cred.email
                ));
                continue;
            }
        }

        if let Some(existing) = cockpit_by_email.get(email_key) {
            if is_cockpit_account_blocked(existing) {
                report.skipped_ineligible += 1;
                continue;
            }
            if existing.token.refresh_token == cand.cred.refresh_token {
                continue;
            }
            let should_update = existing.pending_oauth
                || existing.token.refresh_token.trim().is_empty()
                || cand.is_active
                || cand.timestamp_ms > cockpit_timestamp_ms(existing);
            if !should_update {
                continue;
            }
            let token = verified_to_token_data(&cand.cred);
            let pt_name = pt_file
                .accounts
                .iter()
                .find(|e| e.email.trim().eq_ignore_ascii_case(email_key))
                .and_then(|e| e.name.clone());
            let updated = (env.upsert_cockpit_account)(
                existing.email.clone(),
                existing.name.clone().or(pt_name),
                token,
            )?;
            cockpit_email_by_rt.insert(updated.token.refresh_token.clone(), email_key.clone());
            cockpit_by_email.insert(email_key.clone(), updated);
            report.updated_in_cockpit += 1;
            cockpit_mutated = true;
        } else {
            let pt_name = pt_file
                .accounts
                .iter()
                .find(|e| e.email.trim().eq_ignore_ascii_case(email_key))
                .and_then(|e| e.name.clone());
            let token = verified_to_token_data(&cand.cred);
            let added = (env.upsert_cockpit_account)(cand.cred.email.clone(), pt_name, token)?;
            cockpit_email_by_rt.insert(added.token.refresh_token.clone(), email_key.clone());
            cockpit_by_email.insert(email_key.clone(), added);
            report.imported_to_cockpit += 1;
            cockpit_mutated = true;
        }
    }

    if cockpit_mutated {
        cockpit_accounts = (env.list_cockpit_accounts)()?;
    }

    // Step 2: Cockpit -> Powertools
    let mut pt_modified = !file_existed
        && cockpit_accounts
            .iter()
            .any(is_cockpit_account_eligible_for_export);
    let mut existing_ids: HashSet<String> = pt_file
        .accounts
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
    let mut pt_email_by_rhash: HashMap<String, String> = HashMap::new();
    for entry in &pt_file.accounts {
        if let Some(rh) = entry.refresh_hash.as_deref() {
            pt_email_by_rhash.insert(rh.to_string(), entry.email.trim().to_ascii_lowercase());
        }
    }

    for acct in &cockpit_accounts {
        if !is_cockpit_account_eligible_for_export(acct) {
            if is_cockpit_account_blocked(acct) {
                report.skipped_ineligible += 1;
            }
            continue;
        }
        let email_key = acct.email.trim().to_ascii_lowercase();
        let target_r_hash = refresh_hash(&acct.token.refresh_token);

        if let Some(owner_email) = pt_email_by_rhash.get(&target_r_hash) {
            if owner_email != &email_key {
                report.skipped_conflicts += 1;
                report.warnings.push(format!(
                    "跳过同步 {} 到 Powertools：refreshHash 与另一个账号冲突",
                    acct.email
                ));
                continue;
            }
        }

        let payload = match active_cred
            .as_ref()
            .filter(|active| {
                active.email.trim().eq_ignore_ascii_case(&email_key)
                    && active.refresh_hash == target_r_hash
                    && (!unified || is_json_unified(&active.raw_json))
                    && (cfg!(not(target_os = "windows"))
                        || active.raw_json.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE)
            }) {
            Some(active) => active.raw_json.clone(),
            None => match build_powertools_payload(acct, unified) {
                Ok(json) => json,
                Err(err) => {
                    report
                        .warnings
                        .push(format!("构建 {} Powertools 凭据失败: {err}", acct.email));
                    continue;
                }
            },
        };
        let target_c_hash = cred_hash(&payload);

        if let Some(entry) = pt_file
            .accounts
            .iter_mut()
            .find(|e| e.email.trim().eq_ignore_ascii_case(&email_key))
        {
            if entry.disabled || entry.quarantined {
                report.skipped_ineligible += 1;
                continue;
            }
            let slot_valid = is_valid_powertools_id(&entry.id)
                && entry.has_credential
                && match (env.read_slot)(&entry.id) {
                    Ok(Some(raw)) => {
                        verify_credential_identity(&raw, Some(&entry.email)).is_ok()
                            && (!unified || is_json_unified(&raw))
                    }
                    _ => false,
                };
            if slot_valid && entry.refresh_hash.as_deref() == Some(target_r_hash.as_str()) {
                continue;
            }
            if !is_valid_powertools_id(&entry.id) {
                let replacement_id = next_powertools_id(&existing_ids);
                existing_ids.insert(replacement_id.clone());
                entry.id = replacement_id;
            }
            if let Err(err) = (env.write_slot)(&entry.id, &payload) {
                report
                    .warnings
                    .push(format!("写入 {} Powertools 槽位失败: {err}", acct.email));
                continue;
            }
            entry.cred_hash = Some(target_c_hash);
            entry.refresh_hash = Some(target_r_hash.clone());
            entry.has_credential = true;
            if entry.name.is_none() {
                entry.name = acct.name.clone();
            }
            pt_email_by_rhash.insert(target_r_hash, email_key);
            report.updated_in_powertools += 1;
            pt_modified = true;
        } else {
            let new_id = next_powertools_id(&existing_ids);
            existing_ids.insert(new_id.clone());
            if let Err(err) = (env.write_slot)(&new_id, &payload) {
                report
                    .warnings
                    .push(format!("创建 {} Powertools 槽位失败: {err}", acct.email));
                continue;
            }
            let mut extra = serde_json::Map::new();
            extra.insert(
                "addedAt".to_string(),
                serde_json::json!(Utc::now().timestamp_millis()),
            );
            pt_file.accounts.push(PowertoolsAccountEntry {
                id: new_id,
                email: acct.email.trim().to_string(),
                name: acct.name.clone(),
                cred_hash: Some(target_c_hash),
                refresh_hash: Some(target_r_hash.clone()),
                has_credential: true,
                disabled: false,
                quarantined: false,
                invalid_cred_hash: None,
                invalid_refresh_hash: None,
                extra,
            });
            pt_email_by_rhash.insert(target_r_hash, email_key);
            report.exported_to_powertools += 1;
            pt_modified = true;
        }
    }

    // Step 3: Active account reconciliation from live system credential
    if let Some(active) = &active_cred {
        let matched_cockpit = cockpit_accounts
            .iter()
            .find(|a| a.token.refresh_token == active.refresh_token)
            .or_else(|| {
                cockpit_accounts
                    .iter()
                    .find(|a| a.email.trim().eq_ignore_ascii_case(&active.email))
            });
        if let Some(matched) = matched_cockpit {
            let current = (env.get_current_cockpit_id)()?;
            if current.as_deref() != Some(matched.id.as_str()) {
                (env.set_current_cockpit_id)(&matched.id)?;
                report.cockpit_active_updated = true;
            }
        }

        let matched_pt_id = pt_file
            .accounts
            .iter()
            .find(|e| {
                !e.disabled
                    && !e.quarantined
                    && e.refresh_hash.as_deref() == Some(active.refresh_hash.as_str())
            })
            .or_else(|| {
                pt_file.accounts.iter().find(|e| {
                    !e.disabled
                        && !e.quarantined
                        && e.email.trim().eq_ignore_ascii_case(&active.email)
                })
            })
            .map(|e| e.id.clone());
        if let Some(target_pt_id) = matched_pt_id {
            if pt_file.active_id.as_deref() != Some(target_pt_id.as_str()) {
                pt_file.active_id = Some(target_pt_id);
                report.powertools_active_updated = true;
                pt_modified = true;
            }
        }
    }

    if pt_modified {
        if let Some(parent) = accounts_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建 agy-powertools 数据目录失败: {e}"))?;
        }
        let serialized = serde_json::to_string_pretty(&pt_file)
            .map_err(|e| format!("序列化 agy-powertools accounts.json 失败: {e}"))?;
        atomic_write::write_string_atomic(&accounts_path, &serialized)?;
        logger::log_info(&format!(
            "[PowertoolsSync] 同步完成: imported={}, updated_cockpit={}, exported={}, updated_pt={}, active_cockpit={}, active_pt={}",
            report.imported_to_cockpit,
            report.updated_in_cockpit,
            report.exported_to_powertools,
            report.updated_in_powertools,
            report.cockpit_active_updated,
            report.powertools_active_updated
        ));
    }

    Ok(report)
}

fn read_powertools_slot(id: &str) -> Result<Option<String>, String> {
    if !is_valid_powertools_id(id) {
        return Err("非法的 agy-powertools 账号 ID".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        read_windows_powertools_slot(id)
    }
    #[cfg(target_os = "macos")]
    {
        read_macos_powertools_slot(id)
    }
    #[cfg(target_os = "linux")]
    {
        read_linux_powertools_slot(id)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = id;
        Ok(None)
    }
}

fn write_powertools_slot(id: &str, payload_json: &str) -> Result<(), String> {
    if !is_valid_powertools_id(id) {
        return Err("非法的 agy-powertools 账号 ID".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        write_windows_powertools_slot(id, payload_json)
    }
    #[cfg(target_os = "macos")]
    {
        write_macos_powertools_slot(id, payload_json)
    }
    #[cfg(target_os = "linux")]
    {
        write_linux_powertools_slot(id, payload_json)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (id, payload_json);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn read_windows_powertools_slot(id: &str) -> Result<Option<String>, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *const u16,
        comment: *const u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *const u8,
        persist: u32,
        attribute_count: u32,
        attributes: *const std::ffi::c_void,
        target_alias: *const u16,
        user_name: *const u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredReadW(
            target_name: *const u16,
            type_: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredFree(buffer: *mut std::ffi::c_void);
    }

    const CRED_TYPE_GENERIC: u32 = 1;
    const ERROR_NOT_FOUND: i32 = 1168;

    let target_wide: Vec<u16> = OsStr::new(&format!("agy-powertools:account:{id}"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut credential_ptr: *mut CredentialW = ptr::null_mut();

    unsafe {
        if CredReadW(
            target_wide.as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut credential_ptr,
        ) == 0
        {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
                return Ok(None);
            }
            return Err(format!("读取 Powertools 凭据槽位失败: {error}"));
        }
        if credential_ptr.is_null() {
            return Ok(None);
        }
        let credential = &*credential_ptr;
        let secret = if credential.credential_blob.is_null() || credential.credential_blob_size == 0
        {
            String::new()
        } else {
            let bytes = std::slice::from_raw_parts(
                credential.credential_blob,
                credential.credential_blob_size as usize,
            );
            String::from_utf8_lossy(bytes).trim().to_string()
        };
        CredFree(credential_ptr.cast());
        if secret.is_empty() {
            Ok(None)
        } else {
            Ok(Some(secret))
        }
    }
}

#[cfg(target_os = "windows")]
fn write_windows_powertools_slot(id: &str, payload_json: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *const u16,
        comment: *const u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *const u8,
        persist: u32,
        attribute_count: u32,
        attributes: *const std::ffi::c_void,
        target_alias: *const u16,
        user_name: *const u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
    }

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    let secret = payload_json.as_bytes();
    if secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE {
        return Err("ANTIGRAVITY_WINDOWS_CREDENTIAL_TOO_LARGE".to_string());
    }

    let target_wide: Vec<u16> = OsStr::new(&format!("agy-powertools:account:{id}"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let user_wide: Vec<u16> = OsStr::new("antigravity")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let credential = CredentialW {
        flags: 0,
        cred_type: CRED_TYPE_GENERIC,
        target_name: target_wide.as_ptr(),
        comment: ptr::null(),
        last_written: FileTime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        },
        credential_blob_size: secret.len() as u32,
        credential_blob: secret.as_ptr(),
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: ptr::null(),
        target_alias: ptr::null(),
        user_name: user_wide.as_ptr(),
    };

    unsafe {
        if CredWriteW(&credential, 0) == 0 {
            return Err(format!(
                "写入 Powertools 凭据槽位失败: {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn decode_security_hex_if_needed(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') || trimmed.starts_with("go-keyring-base64:") {
        return Ok(trimmed.to_string());
    }
    let hex_body = trimmed.strip_prefix("0x").unwrap_or(trimmed);
    if hex_body.len() >= 2 && hex_body.len() % 2 == 0 && hex_body.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut bytes = Vec::with_capacity(hex_body.len() / 2);
        for chunk in hex_body.as_bytes().chunks_exact(2) {
            let s = std::str::from_utf8(chunk).map_err(|_| "无效 Hex 编码".to_string())?;
            let byte = u8::from_str_radix(s, 16).map_err(|_| "无效 Hex 字节".to_string())?;
            bytes.push(byte);
        }
        if let Ok(decoded) = String::from_utf8(bytes) {
            return Ok(decoded);
        }
    }
    Ok(trimmed.to_string())
}

#[cfg(target_os = "macos")]
fn read_macos_powertools_slot(id: &str) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("/usr/bin/security");
    command.args([
        "find-generic-password",
        "-s",
        "agy-powertools-account",
        "-a",
        id,
        "-w",
    ]);
    let output = crate::modules::process_timeout::output_with_timeout(
        &mut command,
        std::time::Duration::from_secs(15),
    )
    .map_err(|e| format!("读取 macOS Powertools Keychain 失败: {e}"))?;
    if output.status.success() {
        let raw = String::from_utf8(output.stdout)
            .map_err(|_| "macOS Powertools Keychain 凭据不是有效 UTF-8".to_string())?;
        let decoded = decode_security_hex_if_needed(&raw)?;
        let trimmed = decoded.trim().to_string();
        return Ok((!trimmed.is_empty()).then_some(trimmed));
    }
    if output.status.code() == Some(44) {
        return Ok(None);
    }
    Err(format!("读取 macOS Powertools Keychain 失败: {}", output.status))
}

#[cfg(target_os = "macos")]
fn write_macos_powertools_slot(id: &str, payload_json: &str) -> Result<(), String> {
    // Pass secret via `security -i` stdin using `-X` hex encoding so tokens never appear in argv.
    let hex_secret: String = payload_json
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let script = format!("add-generic-password -U -s agy-powertools-account -a {id} -X {hex_secret}\n");
    let mut command = std::process::Command::new("/usr/bin/security");
    command.arg("-i");
    let output = crate::modules::process_timeout::output_with_input_timeout(
        &mut command,
        script.as_bytes(),
        std::time::Duration::from_secs(15),
    )
    .map_err(|e| format!("写入 macOS Powertools Keychain 失败: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "写入 macOS Powertools Keychain 失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn read_linux_powertools_slot(id: &str) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("secret-tool");
    command.args([
        "lookup",
        "service",
        "agy-powertools-account",
        "username",
        id,
    ]);
    let output = match crate::modules::process_timeout::output_with_timeout(
        &mut command,
        std::time::Duration::from_secs(15),
    ) {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("读取 Linux Powertools secret-tool 失败: {e}")),
    };
    if output.status.success() {
        return String::from_utf8(output.stdout)
            .map(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            })
            .map_err(|_| "Linux Powertools 凭据不是有效 UTF-8".to_string());
    }
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(None);
    }
    Err(format!(
        "读取 Linux Powertools secret-tool 失败: {}",
        output.status
    ))
}

#[cfg(target_os = "linux")]
fn write_linux_powertools_slot(id: &str, payload_json: &str) -> Result<(), String> {
    let mut command = std::process::Command::new("secret-tool");
    command.args([
        "store",
        "--label=agy-powertools",
        "service",
        "agy-powertools-account",
        "username",
        id,
    ]);
    let output = crate::modules::process_timeout::output_with_input_timeout(
        &mut command,
        payload_json.as_bytes(),
        std::time::Duration::from_secs(15),
    )
    .map_err(|e| format!("写入 Linux Powertools secret-tool 失败: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "写入 Linux Powertools secret-tool 失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn make_jwt(email: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let payload = URL_SAFE_NO_PAD.encode(serde_json::json!({ "email": email }).to_string());
        format!("{header}.{payload}.sig")
    }

    fn make_cockpit_account(id: &str, email: &str, rt: &str) -> Account {
        let mut token = TokenData::new(
            format!("access-{id}"),
            rt.to_string(),
            3600,
            Some(email.to_string()),
            None,
            None,
        );
        token.expiry_timestamp = 1_850_000_000;
        token.id_token = Some(make_jwt(email));
        Account::new(id.to_string(), email.to_string(), token)
    }

    fn make_envelope(email: &str, rt: &str, unified: bool) -> String {
        let mut obj = serde_json::json!({
            "token": {
                "access_token": "acc-pt",
                "token_type": "Bearer",
                "refresh_token": rt,
                "expiry": "2028-01-01T00:00:00Z"
            },
            "auth_method": "consumer",
            "id_token_email": email,
            "id_token": make_jwt(email)
        });
        if unified {
            obj["unified"] = serde_json::json!(true);
        }
        obj.to_string()
    }

    struct MockMemory {
        cockpit: RefCell<Vec<Account>>,
        current_id: RefCell<Option<String>>,
        slots: RefCell<HashMap<String, String>>,
        active_raw: RefCell<Option<String>>,
    }

    impl MockMemory {
        fn new(initial: Vec<Account>) -> Self {
            Self {
                cockpit: RefCell::new(initial),
                current_id: RefCell::new(None),
                slots: RefCell::new(HashMap::new()),
                active_raw: RefCell::new(None),
            }
        }

        fn run_sync(&self, root: &Path) -> Result<PowertoolsSyncReport, String> {
            let gemini_dir = root.join(".gemini");
            let plugin_data_dir = gemini_dir
                .join("antigravity")
                .join("plugin_data")
                .join("agy-powertools");
            std::fs::create_dir_all(&gemini_dir).unwrap();
            std::fs::create_dir_all(&plugin_data_dir).unwrap();
            let read_active = || Ok(self.active_raw.borrow().clone());
            let read_slot = |id: &str| Ok(self.slots.borrow().get(id).cloned());
            let write_slot = |id: &str, val: &str| {
                self.slots
                    .borrow_mut()
                    .insert(id.to_string(), val.to_string());
                Ok(())
            };
            let list_cockpit = || Ok(self.cockpit.borrow().clone());
            let upsert_cockpit = |email: String, name: Option<String>, token: TokenData| {
                let mut list = self.cockpit.borrow_mut();
                if let Some(existing) = list
                    .iter_mut()
                    .find(|a| a.email.eq_ignore_ascii_case(&email))
                {
                    existing.token = token;
                    if existing.name.is_none() {
                        existing.name = name;
                    }
                    return Ok(existing.clone());
                }
                let mut acct = Account::new(format!("cockpit-{}", list.len() + 1), email, token);
                acct.name = name;
                list.push(acct.clone());
                Ok(acct)
            };
            let get_current = || Ok(self.current_id.borrow().clone());
            let set_current = |id: &str| {
                *self.current_id.borrow_mut() = Some(id.to_string());
                Ok(())
            };

            let env = PowertoolsSyncEnv {
                gemini_dir,
                plugin_data_dir,
                read_active_credential: &read_active,
                read_slot: &read_slot,
                write_slot: &write_slot,
                list_cockpit_accounts: &list_cockpit,
                upsert_cockpit_account: &upsert_cockpit,
                get_current_cockpit_id: &get_current,
                set_current_cockpit_id: &set_current,
            };
            sync_accounts_with_env(&env)
        }
    }

    #[test]
    fn hashes_match_powertools_algorithm() {
        // sha256("hello") = 2cf24dba5fb0a30e26e83b2ac5b9e29e...
        assert_eq!(cred_hash("hello"), "2CF24DBA5FB0");
        assert_eq!(refresh_hash("  hello  "), "2cf24dba5fb0");
    }

    #[test]
    fn two_way_sync_adds_missing_accounts_preserves_extra_fields_and_reconciles_active() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_data = dir
            .path()
            .join(".gemini/antigravity/plugin_data/agy-powertools");
        std::fs::create_dir_all(&plugin_data).unwrap();
        let pt_env = make_envelope("pt-only@example.com", "1//rt-pt", true);
        std::fs::write(
            plugin_data.join("accounts.json"),
            serde_json::json!({
                "version": 1,
                "activeId": "acct-pt111111",
                "accounts": [{
                    "id": "acct-pt111111",
                    "email": "pt-only@example.com",
                    "name": "PT User",
                    "credHash": cred_hash(&pt_env),
                    "refreshHash": refresh_hash("1//rt-pt"),
                    "hasCredential": true,
                    "customQuotaNote": "keep-me"
                }]
            })
            .to_string(),
        )
        .unwrap();

        let cockpit_acct = make_cockpit_account("ck-1", "ck-only@example.com", "1//rt-ck");
        let mem = MockMemory::new(vec![cockpit_acct]);
        mem.slots
            .borrow_mut()
            .insert("acct-pt111111".to_string(), pt_env.clone());
        *mem.active_raw.borrow_mut() = Some(pt_env);

        let report = mem.run_sync(dir.path()).unwrap();
        assert_eq!(report.imported_to_cockpit, 1);
        assert_eq!(report.exported_to_powertools, 1);
        assert!(report.cockpit_active_updated);

        let cockpit_list = mem.cockpit.borrow();
        assert_eq!(cockpit_list.len(), 2);
        let imported = cockpit_list
            .iter()
            .find(|a| a.email == "pt-only@example.com")
            .unwrap();
        assert_eq!(mem.current_id.borrow().as_deref(), Some(imported.id.as_str()));

        let pt_saved: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(plugin_data.join("accounts.json")).unwrap(),
        )
        .unwrap();
        let pt_entries = pt_saved["accounts"].as_array().unwrap();
        assert_eq!(pt_entries.len(), 2);
        let preserved = pt_entries
            .iter()
            .find(|e| e["id"] == "acct-pt111111")
            .unwrap();
        assert_eq!(preserved["customQuotaNote"], "keep-me");
        let exported = pt_entries
            .iter()
            .find(|e| e["email"] == "ck-only@example.com")
            .unwrap();
        assert!(is_valid_powertools_id(exported["id"].as_str().unwrap()));
        assert_eq!(
            exported["refreshHash"],
            refresh_hash("1//rt-ck")
        );
        assert!(mem
            .slots
            .borrow()
            .contains_key(exported["id"].as_str().unwrap()));
    }

    #[test]
    fn skips_when_pending_switch_exists_and_blocks_quarantined_chimera_and_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_data = dir
            .path()
            .join(".gemini/antigravity/plugin_data/agy-powertools");
        std::fs::create_dir_all(&plugin_data).unwrap();
        std::fs::write(plugin_data.join("pending-switch.json"), r#"{"switchId":"s1"}"#).unwrap();

        let mem = MockMemory::new(vec![make_cockpit_account(
            "ck-1",
            "ck@example.com",
            "1//rt-ck",
        )]);
        let pending_report = mem.run_sync(dir.path()).unwrap();
        assert!(pending_report.skipped_pending_switch);
        assert!(!plugin_data.join("accounts.json").exists());

        std::fs::remove_file(plugin_data.join("pending-switch.json")).unwrap();

        // Also skip when pendingSwitch is recorded inside accounts.json itself.
        let pending_accounts_json = serde_json::json!({
            "version": 1,
            "pendingSwitch": { "switchId": "sw-in-file", "targetId": "acct-x" },
            "accounts": []
        })
        .to_string();
        std::fs::write(plugin_data.join("accounts.json"), &pending_accounts_json).unwrap();
        let in_file_pending = mem.run_sync(dir.path()).unwrap();
        assert!(in_file_pending.skipped_pending_switch);
        assert_eq!(
            std::fs::read_to_string(plugin_data.join("accounts.json")).unwrap(),
            pending_accounts_json
        );
        std::fs::remove_file(plugin_data.join("accounts.json")).unwrap();

        // Disabled Cockpit account must NEVER be resurrected or exported.
        let mut disabled_cockpit =
            make_cockpit_account("ck-disabled", "disabled@example.com", "1//rt-dis");
        disabled_cockpit.disabled = true;
        let chimera_pt = serde_json::json!({
            "token": { "refresh_token": "1//rt-chimera" },
            "id_token_email": "victim@example.com",
            "id_token": make_jwt("attacker@example.com")
        })
        .to_string();
        std::fs::write(
            plugin_data.join("accounts.json"),
            serde_json::json!({
                "version": 1,
                "accounts": [{
                    "id": "acct-chimera1",
                    "email": "victim@example.com",
                    "hasCredential": true,
                    "credHash": cred_hash(&chimera_pt),
                    "refreshHash": refresh_hash("1//rt-chimera")
                }]
            })
            .to_string(),
        )
        .unwrap();

        let mem2 = MockMemory::new(vec![disabled_cockpit]);
        mem2.slots
            .borrow_mut()
            .insert("acct-chimera1".to_string(), chimera_pt);
        let report2 = mem2.run_sync(dir.path()).unwrap();
        assert_eq!(report2.imported_to_cockpit, 0);
        assert_eq!(report2.exported_to_powertools, 0);
        assert!(report2.skipped_conflicts >= 1);
        assert!(report2.skipped_ineligible >= 1);
    }

    #[test]
    fn preserves_unified_flag_only_when_unified_session_marker_exists() {
        // Legacy mode (no antigravity-unified-session marker) omits unified flag.
        let legacy_dir = tempfile::tempdir().unwrap();
        let legacy_mem = MockMemory::new(vec![make_cockpit_account(
            "ck-leg",
            "legacy@example.com",
            "1//rt-legacy",
        )]);
        legacy_mem.run_sync(legacy_dir.path()).unwrap();
        let legacy_slot = legacy_mem.slots.borrow().values().next().unwrap().clone();
        let legacy_val: serde_json::Value = serde_json::from_str(&legacy_slot).unwrap();
        assert!(legacy_val.get("unified").is_none());
        assert_eq!(legacy_val["id_token_email"], "legacy@example.com");

        // Unified mode (marker file exists) sets unified: true for agy-powertools tokenUsesUnifiedSlot.
        let unified_dir = tempfile::tempdir().unwrap();
        let gemini_dir = unified_dir.path().join(".gemini");
        std::fs::create_dir_all(&gemini_dir).unwrap();
        std::fs::write(gemini_dir.join("antigravity-unified-session"), "").unwrap();
        let unified_mem = MockMemory::new(vec![make_cockpit_account(
            "ck-uni",
            "unified@example.com",
            "1//rt-unified",
        )]);
        unified_mem.run_sync(unified_dir.path()).unwrap();
        let unified_slot = unified_mem.slots.borrow().values().next().unwrap().clone();
        let unified_val: serde_json::Value = serde_json::from_str(&unified_slot).unwrap();
        assert_eq!(unified_val["unified"], serde_json::json!(true));
        assert_eq!(unified_val["id_token_email"], "unified@example.com");
    }

    #[test]
    fn guards_quarantined_empty_hashes_invalid_emails_timestamps_and_slot_repair() {
        let dir = tempfile::tempdir().unwrap();
        let gemini_dir = dir.path().join(".gemini");
        let plugin_data = gemini_dir.join("antigravity/plugin_data/agy-powertools");
        std::fs::create_dir_all(&plugin_data).unwrap();
        std::fs::write(gemini_dir.join("antigravity-unified-session"), "").unwrap();

        let pt_newer_env = make_envelope("newer@example.com", "1//rt-pt-newer", true);
        let stale_non_unified = make_envelope("repair@example.com", "1//rt-repair", false);
        std::fs::write(
            plugin_data.join("accounts.json"),
            serde_json::json!({
                "version": 1,
                "accounts": [
                    {
                        "id": "acct-quar1",
                        "email": "quar@example.com",
                        "hasCredential": true,
                        "quarantined": true,
                        "invalidCredHash": "",
                        "invalidRefreshHash": ""
                    },
                    {
                        "id": "acct-newer",
                        "email": "newer@example.com",
                        "hasCredential": true,
                        "credHash": cred_hash(&pt_newer_env),
                        "refreshHash": refresh_hash("1//rt-pt-newer"),
                        "lastUsedAtMs": 2_000_000_000_000_i64
                    },
                    {
                        "id": "acct-repair",
                        "email": "repair@example.com",
                        "hasCredential": true,
                        "credHash": cred_hash(&stale_non_unified),
                        "refreshHash": refresh_hash("1//rt-repair")
                    }
                ]
            })
            .to_string(),
        )
        .unwrap();

        let mut ck_quar = make_cockpit_account("ck-q", "quar@example.com", "1//rt-ck-quar");
        ck_quar.created_at = 1_700_000_000;
        let mut ck_newer = make_cockpit_account("ck-n", "newer@example.com", "1//rt-ck-old");
        ck_newer.created_at = 1_700_000_000;
        let mut ck_repair = make_cockpit_account("ck-r", "repair@example.com", "1//rt-repair");
        ck_repair.created_at = 1_700_000_000;
        let ck_bad_email = make_cockpit_account("ck-bad", "not-an-email", "1//rt-bad");
        let mut ck_verify = make_cockpit_account("ck-v", "verify@example.com", "1//rt-v");
        ck_verify.disabled_reason = Some("verification_required".to_string());

        let mem = MockMemory::new(vec![ck_quar, ck_newer, ck_repair, ck_bad_email, ck_verify]);
        mem.slots.borrow_mut().insert("acct-newer".to_string(), pt_newer_env);
        mem.slots.borrow_mut().insert("acct-repair".to_string(), stale_non_unified);

        let report = mem.run_sync(dir.path()).unwrap();
        assert_eq!(report.updated_in_cockpit, 1);
        assert_eq!(report.updated_in_powertools, 1);
        assert_eq!(report.exported_to_powertools, 0);
        assert!(report.skipped_ineligible >= 1);

        // newer@example.com won in Cockpit via lastUsedAtMs.
        let cockpit_list = mem.cockpit.borrow();
        assert_eq!(
            cockpit_list.iter().find(|a| a.email == "newer@example.com").unwrap().token.refresh_token,
            "1//rt-pt-newer"
        );

        // quar@example.com stays quarantined in Powertools (never auto-cleared passively).
        let pt_saved: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(plugin_data.join("accounts.json")).unwrap(),
        )
        .unwrap();
        let quar_entry = pt_saved["accounts"].as_array().unwrap().iter().find(|e| e["id"] == "acct-quar1").unwrap();
        assert_eq!(quar_entry["quarantined"], true);
        assert!(pt_saved["accounts"].as_array().unwrap().iter().all(|e| e["email"] != "not-an-email"));
        assert!(pt_saved["accounts"].as_array().unwrap().iter().all(|e| e["email"] != "verify@example.com"));

        // acct-repair slot was repaired to include unified: true.
        assert!(is_json_unified(mem.slots.borrow().get("acct-repair").unwrap()));
    }
}
