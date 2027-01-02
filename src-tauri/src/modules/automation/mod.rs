use super::automation_protocol::{
    AccountPlatform as Platform, CodexAccountImport, CodexAccountProxyUpdate, Operation, Outcome,
    Reply, Request, CODEBUDDY_CN_CLI_TARGET, VERSION,
};
use super::codebuddy_cli::{AccountRef, LaunchAccount, LaunchTarget, Region};
use super::{
    account_groups_store, codex_account, codex_local_access, codex_pelican, config, i18n, logger,
};
use crate::commands;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

mod accounts;
mod codebuddy_credits;
pub(crate) mod workbuddy_credits;
mod quotas;
mod rate_limits;
mod t3code;

pub(super) async fn proxy_account_matches_scope(platform: &str, id: &str) -> Result<bool, String> {
    let unsupported = || "PROXY_ACCOUNT_UNSUPPORTED".to_owned();
    check_id(id).map_err(|_| unsupported())?;
    #[cfg(target_os = "macos")]
    if platform == super::tray_layout::PLATFORM_GEMINI_DESKTOP {
        let id = id.to_owned();
        return super::gemini_desktop_account::blocking(move |store| {
            Ok(store.index()?.accounts.contains_key(&id))
        })
        .await;
    }
    let platform = if platform == "claude" { "claude_manager" } else { platform };
    let platform = Platform::ALL.iter().copied().find(|p| p.as_str() == platform)
        .ok_or_else(unsupported)?;
    match accounts::lookup(platform, id.to_owned(), |account| match account {
        accounts::StoredAccount::Zcode(account) => account.provider == "zai",
        accounts::StoredAccount::Minimax(account) => account.region.as_deref() == Some("en"),
        _ => true,
    })
    .await
    {
        Ok(eligible) => Ok(eligible),
        Err(error) if error.code == "account_not_found" => Ok(false),
        Err(_) => Err(unsupported()),
    }
}

// A second switch on the same client could overwrite its credentials before the
// first client restart reads them. Both Antigravity targets can share credentials.
static SWITCHES: LazyLock<Vec<Mutex<()>>> =
    LazyLock::new(|| Platform::ALL.iter().map(|_| Mutex::new(())).collect());

#[derive(Debug)]
struct Failure {
    code: String,
    key: &'static str,
}

impl Failure {
    fn new(code: &str, key: &'static str) -> Self {
        Self {
            code: code.into(),
            key,
        }
    }

    fn host(error: String) -> Self {
        let prefix = error.split(':').next().unwrap_or_default();
        match prefix {
            "account_not_found" | "WORKBUDDY_AI_ACCOUNT_NOT_FOUND" | "GEMINI_ACCOUNT_NOT_FOUND" => {
                Self::new("account_not_found", "common.automation.accountNotFound")
            }
            "APP_PATH_NOT_FOUND" => Self::new(prefix, "common.automation.appPathMissing"),
            "APP_PATH_MISSING_AFTER_SWITCH" => {
                Self::new(prefix, "common.automation.appPathMissingAfterSwitch")
            }
            "CODEX_SWITCH_AUTH_REQUIRED" => Self::new(prefix, "codex.switchAuth.reauthorizeTitle"),
            _ if error.starts_with("API Key 账号不支持刷新配额") => {
                Self::new("quota_unsupported", "common.automation.quotaUnsupported")
            }
            _ => {
                // Provider errors may contain request URLs or credentials. Only
                // the host's structured error code crosses the automation boundary.
                let code = if !prefix.is_empty()
                    && prefix.len() <= 100
                    && prefix.contains('_')
                    && prefix
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
                {
                    prefix
                } else {
                    "operation_failed"
                };
                logger::log_warn(&format!("[Automation] {code}"));
                Self::new(code, "common.automation.operationFailed")
            }
        }
    }

    fn outcome(self) -> Outcome {
        let locale = config::get_user_config().language;
        Outcome::Error {
            code: self.code,
            message: i18n::translate(&locale, self.key, &[]),
        }
    }

    fn codebuddy_cli(error: String) -> Self {
        let key = match error.as_str() {
            "accountMissing" => return Self::host("account_not_found".into()),
            "accountUnreadable" => "codebuddyCli.errors.accountUnreadable",
            "cliMissing" => "codebuddyCli.errors.cliMissing",
            "credentialMissing" => "codebuddyCli.errors.credentialMissing",
            "workingDirInvalid" => "codebuddyCli.errors.workingDirInvalid",
            "storageError" => "codebuddyCli.errors.storageError",
            "terminalUnsupported" => "codebuddyCli.errors.terminalUnsupported",
            "terminalFailed" => "codebuddyCli.errors.terminalFailed",
            "launchFailed" => "codebuddyCli.errors.launchFailed",
            _ => return Self::host(error),
        };
        Self::new(&error, key)
    }

    fn pelican(error: String) -> Self {
        let code = error.split(':').next().unwrap_or_default();
        let Some(suffix) = code.strip_prefix("pelican.error.") else {
            logger::log_warn(&format!("[Automation] Pelican error: {code}"));
            return Self::new("operation_failed", "common.automation.operationFailed");
        };
        let code = match suffix {
            "stateUnavailable" => (
                "pelican_state_unavailable",
                "pelican.error.stateUnavailable",
            ),
            "accountsRequired" => (
                "pelican_accounts_required",
                "pelican.error.accountsRequired",
            ),
            "invalidAccount" => ("pelican_invalid_account", "pelican.error.invalidAccount"),
            "invalidRequest" => ("pelican_invalid_request", "pelican.error.invalidRequest"),
            "invalidConcurrency" => (
                "pelican_invalid_concurrency",
                "pelican.error.invalidConcurrency",
            ),
            "invalidRetention" => (
                "pelican_invalid_retention",
                "pelican.error.invalidRetention",
            ),
            "alreadyRunning" => ("pelican_already_running", "pelican.error.alreadyRunning"),
            "artifactMissing" => ("pelican_artifact_missing", "pelican.error.artifactMissing"),
            "cancelTimeout" => ("pelican_cancel_timeout", "pelican.error.cancelTimeout"),
            "stillRunning" => ("pelican_still_running", "pelican.error.stillRunning"),
            "workerFailed" => ("pelican_worker_failed", "pelican.error.workerFailed"),
            "storageTimeout" => ("pelican_storage_timeout", "pelican.error.storageTimeout"),
            "accountUnavailable" => (
                "pelican_account_unavailable",
                "pelican.error.accountUnavailable",
            ),
            "storage" => ("pelican_storage", "pelican.error.storage"),
            "unsafePath" => ("pelican_unsafe_path", "pelican.error.unsafePath"),
            "historyMissing" => ("pelican_history_missing", "pelican.error.historyMissing"),
            "invalidId" => ("pelican_invalid_id", "pelican.error.invalidId"),
            "providerUnavailable" => (
                "pelican_provider_unavailable",
                "pelican.error.providerUnavailable",
            ),
            "providerChanged" => ("pelican_provider_changed", "pelican.error.providerChanged"),
            "fingerprintImageRequired" => (
                "pelican_fingerprint_image_required",
                "pelican.error.fingerprintImageRequired",
            ),
            "fingerprintImageFailed" => (
                "pelican_fingerprint_image_failed",
                "pelican.error.fingerprintImageFailed",
            ),
            _ => {
                logger::log_warn(&format!("[Automation] Unknown Pelican error: {code}"));
                ("operation_failed", "common.automation.operationFailed")
            }
        };
        Self::new(code.0, code.1)
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Failure::host(error.to_string()))?
        .map_err(Failure::host)
}

fn check_id(id: &str) -> Result<(), Failure> {
    // Several legacy loaders derive a filename directly from an account ID.
    if id.is_empty()
        || id.trim() != id
        || id == "."
        || id == ".."
        || id.contains(['/', '\\', ':'])
        || id.chars().any(char::is_control)
    {
        return Err(Failure::new(
            "invalid_account_id",
            "common.automation.invalidAccountId",
        ));
    }
    Ok(())
}

fn check_ids(ids: &[String]) -> Result<(), Failure> {
    if ids.is_empty() {
        return Err(Failure::new(
            "invalid_account_id",
            "common.automation.invalidAccountId",
        ));
    }
    ids.iter().try_for_each(|id| check_id(id))
}

const MAX_CODEX_TAG_LENGTH: usize = 20;

fn codex_account_not_found() -> Failure {
    Failure::new("account_not_found", "common.automation.accountNotFound")
}

fn normalize_codex_tag_list(tags: Vec<String>) -> Result<Vec<String>, Failure> {
    let mut normalized = Vec::new();
    let mut seen = HashSet::new();
    for raw in tags {
        let tag = raw.trim().to_lowercase();
        if tag.is_empty() || tag.chars().count() > MAX_CODEX_TAG_LENGTH {
            return Err(Failure::new(
                "invalid_tag",
                "common.automation.invalidTag",
            ));
        }
        if seen.insert(tag.clone()) {
            normalized.push(tag);
        }
    }
    Ok(normalized)
}

fn apply_codex_tag_changes(
    mut tags: Vec<String>,
    add: &[String],
    remove: &[String],
) -> Vec<String> {
    let remove_keys: HashSet<String> = remove
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .collect();
    tags.retain(|tag| !remove_keys.contains(&tag.trim().to_lowercase()));
    let mut present: HashSet<String> = tags.iter().map(|tag| tag.trim().to_lowercase()).collect();
    for tag in add {
        if present.insert(tag.clone()) {
            tags.push(tag.clone());
        }
    }
    tags
}

fn require_codex_accounts(account_ids: &[String]) -> Result<(), Failure> {
    for account_id in account_ids {
        if codex_account::load_account_checked(account_id)
            .map_err(Failure::host)?
            .is_none()
        {
            return Err(codex_account_not_found());
        }
    }
    Ok(())
}

fn codex_group_not_found() -> Failure {
    Failure::new("group_not_found", "common.automation.groupNotFound")
}

fn codex_group_name_ambiguous() -> Failure {
    Failure::new(
        "group_name_ambiguous",
        "common.automation.groupNameAmbiguous",
    )
}

fn resolve_codex_group_index(groups: &[Value], selector: &str) -> Result<usize, Failure> {
    let selector = selector.trim();
    if selector.is_empty() {
        return Err(codex_group_not_found());
    }
    if let Some(index) = groups
        .iter()
        .position(|group| group.get("id").and_then(Value::as_str) == Some(selector))
    {
        return Ok(index);
    }
    let mut matches = groups.iter().enumerate().filter(|(_, group)| {
        group
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.trim() == selector)
    });
    let first = matches.next().map(|(index, _)| index);
    match (first, matches.next()) {
        (Some(index), None) => Ok(index),
        (Some(_), Some(_)) => Err(codex_group_name_ambiguous()),
        _ => Err(codex_group_not_found()),
    }
}

fn ensure_group_members(group: &mut Value) -> Result<&mut Vec<Value>, Failure> {
    let object = group
        .as_object_mut()
        .ok_or_else(|| Failure::new("operation_failed", "common.automation.operationFailed"))?;
    if !object.contains_key("accountIds") {
        object.insert("accountIds".to_string(), Value::Array(Vec::new()));
    }
    object
        .get_mut("accountIds")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| Failure::new("operation_failed", "common.automation.operationFailed"))
}

fn add_codex_group_accounts(
    groups: &mut [Value],
    group: &str,
    account_ids: &[String],
) -> Result<bool, Failure> {
    let index = resolve_codex_group_index(groups, group)?;
    let members = ensure_group_members(&mut groups[index])?;
    let mut changed = false;
    for account_id in account_ids {
        if !members
            .iter()
            .any(|member| member.as_str() == Some(account_id.as_str()))
        {
            members.push(json!(account_id));
            changed = true;
        }
    }
    Ok(changed)
}

fn remove_codex_group_accounts(
    groups: &mut [Value],
    group: &str,
    account_ids: &[String],
) -> Result<bool, Failure> {
    let index = resolve_codex_group_index(groups, group)?;
    let Some(members) = groups[index]
        .get_mut("accountIds")
        .and_then(Value::as_array_mut)
    else {
        return Ok(false);
    };
    let before = members.len();
    members.retain(|member| {
        member
            .as_str()
            .is_none_or(|account_id| !account_ids.iter().any(|id| id.as_str() == account_id))
    });
    Ok(members.len() != before)
}

fn move_codex_group_accounts(
    groups: &mut [Value],
    from_group: &str,
    to_group: &str,
    account_ids: &[String],
) -> Result<bool, Failure> {
    let from = resolve_codex_group_index(groups, from_group)?;
    let to = resolve_codex_group_index(groups, to_group)?;
    if from == to {
        return Ok(false);
    }
    let selected: HashSet<&str> = account_ids.iter().map(String::as_str).collect();
    let moving: Vec<String> = groups[from]
        .get("accountIds")
        .and_then(Value::as_array)
        .map(|members| {
            members
                .iter()
                .filter_map(Value::as_str)
                .filter(|account_id| selected.contains(account_id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if moving.is_empty() {
        return Ok(false);
    }
    if let Some(members) = groups[from]
        .get_mut("accountIds")
        .and_then(Value::as_array_mut)
    {
        members.retain(|member| {
            member
                .as_str()
                .is_none_or(|account_id| !selected.contains(account_id))
        });
    }
    let target_members = ensure_group_members(&mut groups[to])?;
    for account_id in moving {
        if !target_members
            .iter()
            .any(|member| member.as_str() == Some(account_id.as_str()))
        {
            target_members.push(json!(account_id));
        }
    }
    Ok(true)
}

fn update_codex_groups(
    mut apply: impl FnMut(&mut Vec<Value>) -> Result<bool, Failure>,
) -> Result<Value, Failure> {
    let store = account_groups_store::store(account_groups_store::CODEX)
        .map_err(Failure::host)?;
    for _ in 0..3 {
        let snapshot = store.snapshot().map_err(Failure::host)?;
        let mut groups: Vec<Value> = serde_json::from_str(&snapshot.data)
            .map_err(|_| Failure::new("operation_failed", "common.automation.operationFailed"))?;
        let changed = apply(&mut groups)?;
        if !changed {
            return Ok(json!({"groups": groups, "revision": snapshot.revision}));
        }
        let data = serde_json::to_string(&groups)
            .map_err(|_| Failure::new("operation_failed", "common.automation.operationFailed"))?;
        match store.replace_json(&data, Some(snapshot.revision)) {
            Ok(revision) => {
                if let Some(app) = crate::get_app_handle() {
                    if let Err(error) = app.emit("codex:account-groups-changed", revision) {
                        logger::log_warn(&format!("[Codex Groups] notify failed: {error}"));
                    }
                }
                return Ok(json!({"groups": groups, "revision": revision}));
            }
            Err(error) if error == account_groups_store::CONFLICT => continue,
            Err(error) => return Err(Failure::host(error)),
        }
    }
    Err(Failure::new(
        "operation_failed",
        "common.automation.operationFailed",
    ))
}

fn import_group_id(selector: &str) -> Result<String, Failure> {
    let snapshot = account_groups_store::store(account_groups_store::CODEX)
        .and_then(|store| store.snapshot())
        .map_err(Failure::host)?;
    let groups = account_groups_store::parse_groups(&snapshot.data).map_err(Failure::host)?;
    let index = resolve_codex_group_index(&groups, selector)?;
    let id = groups[index]["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.trim() == *id)
        .ok_or_else(codex_group_not_found)?;
    if groups.iter().filter(|group| group["id"] == id).count() != 1 {
        return Err(codex_group_name_ambiguous());
    }
    Ok(id.to_owned())
}

fn import_codex_accounts(request: CodexAccountImport) -> Result<Value, Failure> {
    if !request.no_check {
        return Err(Failure::new(
            "online_check_unsupported",
            "common.automation.operationFailed",
        ));
    }
    if request.file_paths.is_empty() {
        return Err(Failure::new(
            "invalid_file",
            "common.automation.operationFailed",
        ));
    }
    let tags = normalize_codex_tag_list(request.tags)?;
    let proxy = request
        .proxy
        .as_deref()
        .map(super::codex_proxy_runtime::normalize_binding)
        .transpose()
        .map_err(|_| Failure::new("invalid_proxy", "common.automation.operationFailed"))?;
    let country = request
        .country
        .as_deref()
        .map(super::codex_proxy_launch_guard::normalize_country_code)
        .transpose()
        .map_err(|_| Failure::new("invalid_country", "common.automation.operationFailed"))?;
    let group = request.group.as_deref().map(import_group_id).transpose()?;
    let mode = codex_account::FileImportMode::Offline {
        proxy: proxy.as_deref(),
    };
    let result = tokio::runtime::Handle::current()
        .block_on(codex_account::import_from_files_with_mode(
            request.file_paths,
            mode,
        ))
        .map_err(|error| match error.as_str() {
            "INVALID_IMPORT_FILE" => {
                Failure::new("invalid_file", "common.automation.operationFailed")
            }
            "INVALID_IMPORT_CONTENT" => Failure::new(
                "invalid_import_content",
                "common.automation.operationFailed",
            ),
            _ => Failure::host(error),
        })?;
    let mut errors = Vec::new();
    for failure in result.failed {
        let code = match failure.error.as_str() {
            "ONLINE_IMPORT_REQUIRED" => "online_import_required",
            "INVALID_IMPORT_CONTENT" => "invalid_import_content",
            codex_account::OFFLINE_IMPORT_DISK_FULL => "disk_full",
            codex_account::OFFLINE_IMPORT_NOT_PROCESSED => "not_processed_disk_full",
            codex_account::OFFLINE_IMPORT_PLAN_SAVE_FAILED => "plan_type_save_failed",
            codex_account::OFFLINE_IMPORT_METADATA_FAILED => "metadata_save_failed",
            _ => "import_failed",
        };
        let source = failure.source.unwrap_or_default();
        errors.push(json!({"stage": "import", "source": source, "code": code}));
    }
    let mut imported = Vec::new();
    let mut ids = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = HashSet::new();
    let configured = |a: &crate::models::codex::CodexAccount| {
        super::codex_account_proxy::has_effective_proxy(a, false)
    };
    for mut account in result.imported.into_iter().rev() {
        if !seen.insert(account.id.clone()) {
            skipped.push(json!({"id": account.id, "reason": "duplicate"}));
            continue;
        }
        if let Some(url) = &proxy {
            if !configured(&account) || account.egress_proxy_url.as_ref() != Some(url) {
                match codex_account::update_account_egress_proxy(
                    &account.id,
                    Some(url.clone()),
                    false,
                ) {
                    Ok(saved) => account = saved,
                    Err(_) => errors.push(
                        json!({"id": account.id, "stage": "proxy", "code": "proxy_save_failed"}),
                    ),
                }
            }
        }
        if !tags.is_empty() && codex_account::tag_imported_account(&mut account, &tags).is_err() {
            errors.push(json!({"id": account.id, "stage": "tags", "code": "tag_save_failed"}));
        }
        let mut country_saved = None;
        if let Some(code) = &country {
            match super::codex_proxy_launch_guard::save_policy(&account.id, Some(code.clone())) {
                Ok(policy) => country_saved = policy.expected_country,
                Err(_) => errors.push(
                    json!({"id": account.id, "stage": "country", "code": "country_save_failed"}),
                ),
            }
        }
        ids.push(account.id.clone());
        let mut row = json!({
            "id": account.id, "email": account.email, "tags": account.tags.as_deref().unwrap_or_default(),
            "groupId": null, "proxyConfigured": configured(&account),
        });
        if country.is_some() {
            row["countryCheckEnabled"] = json!(country_saved.is_some());
            row["expectedCountry"] = json!(country_saved);
        }
        imported.push(row);
    }
    imported.reverse();
    ids.reverse();
    skipped.reverse();
    if !ids.is_empty() {
        if let Some(id) = group {
            let saved = update_codex_groups(|groups| {
                if groups.iter().filter(|g| g["id"] == id).count() != 1 {
                    return Err(codex_group_not_found());
                }
                require_codex_accounts(&ids)?;
                add_codex_group_accounts(groups, &id, &ids)
            });
            match saved {
                Ok(_) => {
                    for row in &mut imported {
                        row["groupId"] = json!(id);
                    }
                }
                Err(error) => {
                    errors.push(json!({"accountIds": ids, "stage": "group", "code": error.code}))
                }
            }
        }
        if let Some(app) = crate::get_app_handle() {
            let _ = app.emit(
                "accounts:changed",
                json!({"platformId": "codex", "reason": "import"}),
            );
            let _ = super::tray::update_tray_menu(app);
        }
    }
    Ok(json!({"imported": imported, "skipped": skipped, "errors": errors}))
}

#[derive(Clone)]
enum ProxyMutation {
    Unchanged,
    Set(String),
    Clear,
}

#[derive(Clone)]
enum CountryMutation {
    Unchanged,
    Set(String),
    Clear,
}

async fn update_codex_account_proxy(request: CodexAccountProxyUpdate) -> Result<Value, Failure> {
    check_ids(&request.account_ids)?;
    if request.proxy_url.is_some() && request.clear_proxy {
        return Err(Failure::new(
            "invalid_proxy",
            "common.automation.operationFailed",
        ));
    }
    if request.expected_country.is_some() && request.clear_country {
        return Err(Failure::new(
            "invalid_country",
            "common.automation.operationFailed",
        ));
    }
    let proxy_mutation = if request.clear_proxy {
        ProxyMutation::Clear
    } else if let Some(raw) = request.proxy_url.as_deref() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(Failure::new(
                "invalid_proxy",
                "common.automation.operationFailed",
            ));
        }
        let normalized = super::codex_proxy_runtime::normalize_binding(trimmed)
            .map_err(|_| Failure::new("invalid_proxy", "common.automation.operationFailed"))?;
        ProxyMutation::Set(normalized)
    } else {
        ProxyMutation::Unchanged
    };
    let country_mutation = if request.clear_country {
        CountryMutation::Clear
    } else if let Some(raw) = request.expected_country.as_deref() {
        let normalized = super::codex_proxy_launch_guard::normalize_country_code(raw)
            .map_err(|_| Failure::new("invalid_country", "common.automation.operationFailed"))?;
        CountryMutation::Set(normalized)
    } else {
        CountryMutation::Unchanged
    };
    if matches!(proxy_mutation, ProxyMutation::Unchanged)
        && matches!(country_mutation, CountryMutation::Unchanged)
    {
        return Err(Failure::new(
            "invalid_request",
            "common.automation.operationFailed",
        ));
    }

    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for id in request.account_ids {
        if seen.insert(id.clone()) {
            ids.push(id);
        }
    }

    let mutates_proxy = !matches!(proxy_mutation, ProxyMutation::Unchanged);
    let check_ids_list = ids.clone();
    // Validate every target before the first write (fail closed, zero partial writes on bad input).
    let validated_accounts = tokio::task::spawn_blocking(move || {
        let mut loaded = Vec::with_capacity(check_ids_list.len());
        for id in &check_ids_list {
            super::codex_proxy_launch_guard::policy_key(id).map_err(|_| {
                Failure::new("invalid_account_id", "common.automation.invalidAccountId")
            })?;
            let account = codex_account::load_account_checked(id)
                .map_err(Failure::host)?
                .filter(|account| account.id == *id)
                .ok_or_else(codex_account_not_found)?;
            if mutates_proxy && !super::codex_account_proxy::eligible(&account) {
                return Err(Failure::new(
                    "PROXY_ACCOUNT_UNSUPPORTED",
                    "common.automation.operationFailed",
                ));
            }
            loaded.push(account);
        }
        Ok::<_, Failure>(loaded)
    })
    .await
    .map_err(|error| Failure::host(error.to_string()))??;

    let mut updated_accounts = Vec::with_capacity(ids.len());
    let mut response_rows = Vec::with_capacity(ids.len());
    for mut account in validated_accounts {
        let account_id = account.id.clone();
        match &proxy_mutation {
            ProxyMutation::Unchanged => {}
            ProxyMutation::Set(url) => {
                let lock = codex_account::codex_token_lock_for(&account_id);
                let token_guard = lock.lock_owned().await;
                let id_for_write = account_id.clone();
                let url_for_write = url.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    let _token_guard = token_guard;
                    let saved = codex_account::update_account_egress_proxy(
                        &id_for_write,
                        Some(url_for_write),
                        false,
                    )
                    .map_err(|error| {
                        if error == "PROXY_ACCOUNT_UNSUPPORTED" {
                            Failure::new(
                                "PROXY_ACCOUNT_UNSUPPORTED",
                                "common.automation.operationFailed",
                            )
                        } else {
                            Failure::new("proxy_save_failed", "common.automation.operationFailed")
                        }
                    })?;
                    super::codex_proxy_launch_guard::invalidate_report(&id_for_write);
                    Ok::<_, Failure>(saved)
                })
                .await
                .map_err(|error| Failure::host(error.to_string()))??;
                account = saved;
            }
            ProxyMutation::Clear => {
                let lock = codex_account::codex_token_lock_for(&account_id);
                let token_guard = lock.lock_owned().await;
                let id_for_write = account_id.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    let _token_guard = token_guard;
                    let saved =
                        codex_account::update_account_egress_proxy(&id_for_write, None, false)
                            .map_err(|error| {
                                if error == "PROXY_ACCOUNT_UNSUPPORTED" {
                                    Failure::new(
                                        "PROXY_ACCOUNT_UNSUPPORTED",
                                        "common.automation.operationFailed",
                                    )
                                } else {
                                    Failure::new(
                                        "proxy_save_failed",
                                        "common.automation.operationFailed",
                                    )
                                }
                            })?;
                    super::codex_proxy_launch_guard::invalidate_report(&id_for_write);
                    Ok::<_, Failure>(saved)
                })
                .await
                .map_err(|error| Failure::host(error.to_string()))??;
                account = saved;
            }
        }

        let country_id = account.id.clone();
        let policy = match &country_mutation {
            CountryMutation::Unchanged => tokio::task::spawn_blocking(move || {
                super::codex_proxy_launch_guard::policy(&country_id).map_err(Failure::host)
            })
            .await
            .map_err(|error| Failure::host(error.to_string()))??,
            CountryMutation::Set(code) => {
                let code = code.clone();
                tokio::task::spawn_blocking(move || {
                    super::codex_proxy_launch_guard::save_policy(&country_id, Some(code))
                        .map_err(Failure::host)
                })
                .await
                .map_err(|error| Failure::host(error.to_string()))??
            }
            CountryMutation::Clear => tokio::task::spawn_blocking(move || {
                super::codex_proxy_launch_guard::save_policy(&country_id, None)
                    .map_err(Failure::host)
            })
            .await
            .map_err(|error| Failure::host(error.to_string()))??,
        };

        let proxy_configured = super::codex_account_proxy::has_effective_proxy(&account, false);
        response_rows.push(json!({
            "accountId": account.id,
            "email": account.email,
            "proxyConfigured": proxy_configured,
            "countryCheckEnabled": policy.expected_country.is_some(),
            "expectedCountry": policy.expected_country,
        }));
        updated_accounts.push(account);
    }

    if mutates_proxy {
        super::codex_proxy_runtime::invalidate_changed_bindings().await;
        if crate::get_app_handle().is_some() {
            let accounts_for_sync = updated_accounts;
            let _ = tokio::task::spawn_blocking(move || {
                let mut reload_gateway = false;
                for account in &accounts_for_sync {
                    if codex_local_access::sync_sidecar_auth_file_for_account(account).is_err() {
                        logger::log_warn(&format!(
                            "[Automation] sidecar proxy sync failed for account_id={}",
                            account.id
                        ));
                    }
                    if codex_local_access::collection_contains_account(&account.id) {
                        reload_gateway = true;
                    }
                }
                if reload_gateway {
                    codex_local_access::trigger_gateway_reload_in_background(
                        "CLI 更新账号出口代理",
                    );
                }
            })
            .await;
            super::t3code_provider_bindings::schedule_codex_proxy_sync();
        }
    }

    if let Some(app) = crate::get_app_handle() {
        if let Err(error) = app.emit(
            "accounts:changed",
            json!({"platformId": "codex", "reason": "account-proxy"}),
        ) {
            logger::log_warn(&format!("[Automation] account proxy notification: {error}"));
        }
    }

    Ok(json!({"accounts": response_rows}))
}

pub(super) async fn handle(request: Request, authorized: bool) -> Reply {
    let outcome = if !authorized {
        Failure::new("unauthorized", "common.automation.unauthorized").outcome()
    } else if request.version != VERSION {
        Failure::new("version_mismatch", "common.automation.versionMismatch").outcome()
    } else {
        match Box::pin(execute(request.command)).await {
            Ok(data) => Outcome::Ok { data },
            Err(error) => error.outcome(),
        }
    };
    Reply {
        version: VERSION,
        request_id: request.request_id,
        outcome,
    }
}

async fn execute(command: Operation) -> Result<Value, Failure> {
    match command {
        Operation::Health => Ok(json!({
            "connected": true, "protocolVersion": VERSION,
            "targets": Platform::ALL.iter().map(|&platform| json!({
                "id": platform, "launch": launch_behavior(platform),
            })).chain(std::iter::once(json!({
                "id": CODEBUDDY_CN_CLI_TARGET, "launch": "terminal",
            }))).collect::<Vec<_>>(),
        })),
        Operation::Platforms => Ok(json!(Platform::ALL
            .iter()
            .map(|p| p.as_str())
            .chain(std::iter::once(CODEBUDDY_CN_CLI_TARGET))
            .collect::<Vec<_>>())),
        Operation::List { platform } => Ok(json!(accounts::list(platform).await?)),
        Operation::ListCodebuddyCnCli => Ok(json!(accounts::list(Platform::CodebuddyCn).await?)),
        Operation::Quota {
            platform,
            account_id,
            refresh,
        } => account_quota(platform, &account_id, refresh).await,
        Operation::CodebuddyCnCliQuota {
            account_id,
            refresh,
        } => account_quota(Platform::CodebuddyCn, &account_id, refresh).await,
        Operation::Switch {
            platform,
            account_id,
        } => switch_target(platform, account_id, false).await,
        Operation::SwitchAndStart {
            platform,
            account_id,
        } => switch_target(platform, account_id, true).await,
        Operation::CodexDefaultStatus => {
            let profile = codex_default_profile().await?;
            let key = blocking(|| {
                Ok(super::codex_client_policy::profile_key(
                    &super::codex_account::get_codex_home(),
                ))
            })
            .await?;
            Ok(
                json!({"profileKey": key, "instanceId": profile.id, "boundAccountId": profile.bind_account_id,
                "running": profile.running, "launchMode": profile.launch_mode}),
            )
        }
        Operation::T3CodeInstances => t3code::instances().await,
        Operation::T3CodeProviders {
            t3_instance_id,
            driver,
        } => t3code::list_providers(t3_instance_id, driver.as_deref()).await,
        Operation::T3CodeSwitchProvider {
            t3_instance_id,
            driver,
            provider_instance_id,
            account_id,
        } => {
            t3code::switch_provider(t3_instance_id, driver, provider_instance_id, account_id).await
        }
        Operation::LaunchCodebuddyCnCli { account_id } => {
            check_id(&account_id)?;
            let account = AccountRef {
                region: Region::China,
                account_id: account_id.clone(),
            };
            let working_dir =
                commands::codebuddy_cli::codebuddy_cli_working_dir(LaunchAccount::Editor(account.clone()))
                .await
                .map_err(Failure::codebuddy_cli)?;
            commands::codebuddy_cli::codebuddy_cli_launch(
                LaunchTarget::Account {
                    account: LaunchAccount::Editor(account),
                    working_dir,
                    remember_working_dir: false,
                },
                None,
                None,
            )
            .await
            .map_err(Failure::codebuddy_cli)?;
            Ok(json!({
                "platform": CODEBUDDY_CN_CLI_TARGET, "accountId": account_id,
                "effect": "cli_launch_dispatched", "warnings": []
            }))
        }
        Operation::ApiMembers => Ok(json!(codex_local_access::configured_service_members()
            .await
            .map_err(Failure::host)?)),
        Operation::ApiAdd { account_ids } => {
            check_ids(&account_ids)?;
            let result = Box::pin(codex_local_access::append_local_access_accounts(
                account_ids,
            ))
            .await
            .map_err(Failure::host)?;
            if !result.added_account_ids.is_empty() {
                let _ = app()?.emit("codex-local-access-state-updated", ());
            }
            Ok(json!({
                "members": result.state.service_members,
                "addedAccountIds": result.added_account_ids,
                "skippedAccounts": result.skipped_accounts
            }))
        }
        Operation::ApiRemove { account_ids } => {
            check_ids(&account_ids)?;
            let (state, removed_ids) = Box::pin(codex_local_access::remove_local_access_members(
                &account_ids,
            ))
            .await
            .map_err(Failure::host)?;
            if !removed_ids.is_empty() {
                let _ = app()?.emit("codex-local-access-state-updated", ());
            }
            Ok(json!({ "members": state.service_members, "removedAccountIds": removed_ids }))
        }
        Operation::CodexPelicanStart {
            account_ids,
            prompt,
            model,
            effort,
            concurrency,
        } => {
            let request = codex_pelican::StartRequest {
                mode: Default::default(),
                fingerprint: None,
                account_ids,
                provider_targets: Vec::new(),
                prompt,
                model,
                effort,
                concurrency,
            };
            let batch = codex_pelican::start(app()?, request)
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(batch))
        }
        Operation::CodexPelicanFingerprintStart {
            account_ids,
            provider_targets,
            model,
            effort,
            concurrency,
            image,
            tokenizer,
        } => {
            let request = codex_pelican::StartRequest {
                mode: codex_pelican::TestMode::Fingerprint,
                fingerprint: Some(codex_pelican::FingerprintOptions {
                    image,
                    tokenizer,
                    prepared_challenges: None,
                }),
                account_ids,
                provider_targets: provider_targets
                    .into_iter()
                    .map(|target| codex_pelican::ProviderTarget {
                        provider_id: target.provider_id,
                        api_key_id: target.api_key_id,
                        model: target.model,
                    })
                    .collect(),
                prompt: String::new(),
                model,
                effort,
                concurrency,
            };
            let batch = codex_pelican::start(app()?, request)
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(batch))
        }
        Operation::CodexPelicanProviderTargets => {
            let targets = codex_pelican::provider_targets()
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(targets))
        }
        Operation::CodexPelicanActive => {
            Ok(json!(codex_pelican::active().map_err(Failure::pelican)?))
        }
        Operation::CodexPelicanGet { batch_id } => {
            let batch = codex_pelican::get(batch_id)
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(batch))
        }
        Operation::CodexPelicanHistory { offset, limit } => {
            let history = codex_pelican::history(offset, limit)
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(history))
        }
        Operation::CodexPelicanCancel { batch_id } => {
            let batch = codex_pelican::cancel(batch_id)
                .await
                .map_err(Failure::pelican)?;
            Ok(json!(batch))
        }
        Operation::CodexAccountImport(request) => {
            tokio::task::spawn_blocking(move || import_codex_accounts(request))
                .await
                .map_err(|error| Failure::host(error.to_string()))?
        }
        Operation::CodexAccountProxyUpdate(request) => {
            update_codex_account_proxy(request).await
        }
        Operation::CodexAccountAliasUpdate { account_id, alias } => {
            check_id(&account_id)?;
            let id = account_id.clone();
            let alias = blocking(move || codex_account::update_account_alias(&id, &alias, false))
                .await?.ok_or_else(codex_account_not_found)?;
            if let Some(app) = crate::get_app_handle() {
                if let Err(error) = app.emit("accounts:changed", json!({
                    "platformId": "codex", "reason": "account-alias"
                })) {
                    logger::log_warn(&format!("[Automation] alias notification: {error}"));
                }
            }
            Ok(json!({"id":account_id, "alias":alias}))
        }
        Operation::CodexAccountTagsUpdate {
            account_ids,
            add,
            remove,
        } => {
            check_ids(&account_ids)?;
            let add_tags = normalize_codex_tag_list(add)?;
            let remove_tags = normalize_codex_tag_list(remove)?;
            if add_tags.is_empty() && remove_tags.is_empty() {
                return Err(Failure::new(
                    "invalid_tag",
                    "common.automation.invalidTag",
                ));
            }
            let mut current_accounts = Vec::with_capacity(account_ids.len());
            for account_id in &account_ids {
                current_accounts.push(
                    codex_account::load_account_checked(account_id)
                        .map_err(Failure::host)?
                        .ok_or_else(codex_account_not_found)?,
                );
            }
            let mut updated_accounts = Vec::with_capacity(account_ids.len());
            for (account_id, current) in account_ids.iter().zip(current_accounts) {
                let tags = apply_codex_tag_changes(
                    current.tags.unwrap_or_default(),
                    &add_tags,
                    &remove_tags,
                );
                let updated = codex_account::update_account_tags(account_id, tags)
                    .map_err(Failure::host)?;
                updated_accounts.push(json!({
                    "id": updated.id,
                    "email": updated.email,
                    "tags": updated.tags.unwrap_or_default(),
                }));
            }
            Ok(json!({"accounts": updated_accounts}))
        }
        Operation::CodexAccountPinUpdate {
            account_ids,
            pinned,
        } => {
            check_ids(&account_ids)?;
            let result = tokio::task::spawn_blocking(move || {
                // Validate every target before the first write without retaining a batch of credentials.
                let mut seen = HashSet::new();
                let mut ids = Vec::new();
                for id in &account_ids {
                    if seen.insert(id) {
                        codex_account::load_account_checked(id)
                            .map_err(Failure::host)?
                            .filter(|account| account.id == *id)
                            .ok_or_else(codex_account_not_found)?;
                        ids.push(id);
                    }
                }
                let mut updated_accounts = Vec::with_capacity(ids.len());
                for id in ids {
                    let updated = codex_account::update_account_pinned(id, pinned)
                        .map_err(Failure::host)?;
                    updated_accounts.push(json!({
                        "id": updated.id, "email": updated.email, "pinned": updated.pinned,
                    }));
                }
                Ok(json!({"accounts": updated_accounts}))
            })
            .await
            .map_err(|error| Failure::host(error.to_string()))?;
            if result.is_ok() {
                if let Some(app) = crate::get_app_handle() {
                    if let Err(error) = app.emit(
                        "accounts:changed",
                        json!({"platformId": "codex", "reason": "account-pins"}),
                    ) {
                        logger::log_warn(&format!("[Automation] account pin notification: {error}"));
                    }
                }
            }
            result
        }
        Operation::CodexAccountGroupsList => {
            let store = account_groups_store::store(account_groups_store::CODEX)
                .map_err(Failure::host)?;
            let snapshot = store.snapshot().map_err(Failure::host)?;
            let groups: Vec<Value> = serde_json::from_str(&snapshot.data).map_err(|_| {
                Failure::new("operation_failed", "common.automation.operationFailed")
            })?;
            Ok(json!({"groups": groups, "revision": snapshot.revision}))
        }
        Operation::CodexAccountGroupAdd {
            group,
            account_ids,
        } => {
            check_ids(&account_ids)?;
            require_codex_accounts(&account_ids)?;
            update_codex_groups(|groups| add_codex_group_accounts(groups, &group, &account_ids))
        }
        Operation::CodexAccountGroupRemove {
            group,
            account_ids,
        } => {
            check_ids(&account_ids)?;
            require_codex_accounts(&account_ids)?;
            update_codex_groups(|groups| remove_codex_group_accounts(groups, &group, &account_ids))
        }
        Operation::CodexAccountGroupMove {
            from_group,
            to_group,
            account_ids,
        } => {
            check_ids(&account_ids)?;
            require_codex_accounts(&account_ids)?;
            update_codex_groups(|groups| {
                move_codex_group_accounts(groups, &from_group, &to_group, &account_ids)
            })
        }
    }
}

async fn account_quota(
    platform: Platform,
    account_id: &str,
    refresh: bool,
) -> Result<Value, Failure> {
    check_id(account_id)?;
    if refresh {
        accounts::lookup(platform, account_id.to_owned(), |_| ()).await?;
        Box::pin(quotas::refresh(app()?, platform, account_id.to_owned())).await?;
    }
    let snapshot = accounts::lookup(platform, account_id.to_owned(), quotas::snapshot).await?;
    if refresh && snapshot.refresh_failed() {
        return Err(Failure::new(
            "quota_refresh_failed",
            "common.automation.quotaRefreshFailed",
        ));
    }
    let mut reply = json!({ "platform": platform, "accountId": account_id, "quota": snapshot });
    if platform == Platform::CodebuddyCn {
        let evidence = rate_limits::read(&[account_id])
            .await
            .and_then(|mut by_account| by_account.remove(account_id));
        reply["rateLimit"] = json!(rate_limits::summarize(evidence));
    }
    Ok(reply)
}

fn app() -> Result<AppHandle, Failure> {
    crate::get_app_handle()
        .cloned()
        .ok_or_else(|| Failure::new("host_unavailable", "common.automation.hostUnavailable"))
}

struct SwitchEffect {
    kind: &'static str,
    warnings: Vec<&'static str>,
}

fn launch_behavior(platform: Platform) -> &'static str {
    use Platform::*;
    match platform {
        Antigravity | AntigravityIde | Codex | Copilot | QoderCn => "optional",
        #[cfg(target_os = "macos")]
        GeminiDesktop => "optional",
        Claude => "depends_on_account",
        Grok => "terminal",
        _ => "native",
    }
}

async fn codex_default_profile(
) -> Result<commands::codex_instance::CodexInstanceProfileView, Failure> {
    commands::codex_instance::codex_list_instances(Some(true))
        .await
        .map_err(Failure::host)?
        .into_iter()
        .find(|instance| instance.is_default)
        .ok_or_else(|| Failure::new("instance_not_found", "common.automation.operationFailed"))
}

async fn switch_target(
    platform: Platform,
    account_id: String,
    launch: bool,
) -> Result<Value, Failure> {
    check_id(&account_id)?;
    let group = match platform {
        Platform::AntigravityIde => Platform::Antigravity,
        _ => platform,
    };
    let index = Platform::ALL
        .iter()
        .position(|p| *p == group)
        .expect("registered platform");
    let _guard = SWITCHES[index]
        .try_lock()
        .map_err(|_| Failure::new("switch_busy", "common.automation.switchBusy"))?;
    let claude_desktop = accounts::lookup(platform, account_id.clone(), |account| {
        use crate::models::claude::ClaudeAuthMode::{DesktopGateway, DesktopOAuth};
        matches!(account, accounts::StoredAccount::Claude(account)
            if matches!(account.auth_mode, DesktopGateway | DesktopOAuth))
    })
    .await?;
    let effect = Box::pin(switch(
        app()?,
        platform,
        account_id.clone(),
        launch,
        claude_desktop,
    ))
    .await?;
    Ok(json!({"platform": platform, "accountId": account_id,
        "effect": effect.kind, "warnings": effect.warnings}))
}

fn launch_effect(kind: &'static str) -> SwitchEffect {
    SwitchEffect {
        kind,
        warnings: Vec::new(),
    }
}

fn switch_effect(platform: Platform, message: &str) -> Result<SwitchEffect, Failure> {
    use Platform::*;
    let mut warnings = Vec::new();
    // These desktop commands return an on-screen summary after the credential
    // write. Never relay that text, which can contain paths and upstream errors.
    if message.starts_with("切换完成，但 ") {
        if message.contains("APP_PATH_NOT_FOUND:") && matches!(platform, Copilot | Kiro | Windsurf)
        {
            return Err(Failure::new(
                "APP_PATH_NOT_FOUND",
                "common.automation.appPathMissing",
            ));
        }
        warnings.push("client_launch_failed");
    }
    if matches!(platform, Trae | TraeSolo | TraeCn | TraeSoloCn)
        && (message.contains("；切号前刷新失败：") || message.contains("；Token 已过期，"))
    {
        warnings.push("credential_refresh_failed");
    }
    if platform == Claude && message.contains('（') && message.ends_with('）') {
        warnings.push("client_sync_warning");
    }
    let kind = if platform == Grok && message.starts_with("已准备独立目录: ") {
        "account_profile_prepared"
    } else {
        "client_credentials_applied"
    };
    Ok(SwitchEffect { kind, warnings })
}

async fn switch(
    app: AppHandle,
    platform: Platform,
    id: String,
    launch: bool,
    claude_desktop: bool,
) -> Result<SwitchEffect, Failure> {
    use Platform::*;
    let launches_client = match platform {
        Antigravity | Codex => launch,
        AntigravityIde => {
            launch || {
                let settings = config::get_user_config();
                settings.antigravity_launch_on_switch
                    && !settings.antigravity_dual_switch_no_restart_enabled
            }
        }
        Copilot => launch || config::get_user_config().ghcp_launch_on_switch,
        Claude => claude_desktop,
        _ => launch_behavior(platform) == "native",
    };
    let result = match platform {
        Antigravity => Box::pin(commands::account::switch_account(
            app,
            id,
            Some("antigravity".into()),
            Some(launch),
            Some(true),
        ))
        .await
        .map(|_| String::new()),
        AntigravityIde => Box::pin(commands::account::switch_account(
            app,
            id,
            Some("antigravity_ide".into()),
            launch.then_some(true),
            Some(true),
        ))
        .await
        .map(|_| String::new()),
        #[cfg(target_os = "macos")]
        GeminiDesktop => {
            let switched = commands::gemini_desktop::switch_gemini_desktop_account(app, id, launch)
                .await
                .map_err(Failure::host)?;
            let mut effect = launch_effect(if switched.launched {
                "client_started"
            } else {
                "client_credentials_applied"
            });
            if switched.launch_error.is_some() {
                effect.warnings.push("client_launch_failed");
            }
            return Ok(effect);
        }
        T3Code => Box::pin(commands::t3code::switch_t3code(app, id, true)).await,
        Codex => {
            let mode = if launch {
                Some(
                    blocking(|| {
                        super::codex_instance::load_default_settings()
                            .map(|settings| settings.launch_mode)
                    })
                    .await?,
                )
            } else {
                None
            };
            Box::pin(commands::codex::switch_codex_account(
                app,
                id,
                None,
                None,
                Some(launch),
                Some(true),
                None,
                None,
                None,
            ))
            .await
            .map_err(Failure::host)?;
            return Ok(launch_effect(match mode {
                Some(crate::models::InstanceLaunchMode::Cli) => "cli_launch_dispatched",
                Some(crate::models::InstanceLaunchMode::App) => "client_started",
                None => "client_credentials_applied",
            }));
        }
        Claude if launch && !claude_desktop => {
            let directory = blocking(|| {
                super::claude_instance::load_default_settings()?
                    .working_dir
                    .or_else(|| {
                        dirs::home_dir().and_then(|path| path.into_os_string().into_string().ok())
                    })
                    .ok_or_else(|| "CLAUDE_WORKING_DIRECTORY_UNAVAILABLE".to_string())
            })
            .await?;
            commands::claude::switch_claude_account(app.clone(), id.clone())
                .await
                .map_err(Failure::host)?;
            blocking(move || {
                commands::claude::claude_execute_cli_launch_command(app, id, directory, None)
            })
            .await?;
            return Ok(launch_effect("cli_launch_dispatched"));
        }
        Claude => Box::pin(commands::claude::switch_claude_account(app, id)).await,
        Zed => Box::pin(commands::zed::inject_zed_account(app, id)).await,
        Copilot => {
            Box::pin(commands::github_copilot::switch_github_copilot(
                app, id, true, launch,
            ))
            .await
        }
        Windsurf => Box::pin(commands::windsurf::switch_windsurf(app, id, true)).await,
        Kiro => Box::pin(commands::kiro::switch_kiro(app, id, true)).await,
        Cursor => Box::pin(commands::cursor::inject_cursor_account(app, id)).await,
        Grok => {
            let launch_id = id.clone();
            let message = commands::grok::switch_grok_account(app, id).await.map_err(Failure::host)?;
            let effect = switch_effect(platform, &message)?;
            if launch {
                commands::grok_instance::grok_execute_instance_launch_command(
                    "__default__".into(),
                    None,
                    None,
                    None,
                    Some(launch_id),
                )
                .await
                .map_err(Failure::host)?;
                return Ok(launch_effect("cli_launch_dispatched"));
            }
            return Ok(effect);
        }
        Codebuddy => {
            Box::pin(commands::codebuddy::inject_codebuddy_to_vscode(
                app, id, None,
            ))
            .await
        }
        CodebuddyCn => {
            Box::pin(commands::codebuddy_cn::switch_codebuddy_cn_desktop(
                app,
                id,
                commands::codebuddy_cn::DesktopSwitchSource::CockpitCli,
            ))
            .await
        }
        Qoder => Box::pin(commands::qoder::inject_qoder_account(app, id)).await,
        QoderCn => {
            let client = if cfg!(windows) { "desktop" } else { "cli" };
            let start = launch
                || (cfg!(windows)
                    && blocking(|| Ok(super::process::resolve_qoder_cn_launch_path().is_ok()))
                        .await?);
            let result = Box::pin(commands::qoder_cn::inject_qoder_cn_native(
                app,
                id,
                client.into(),
                Some(start),
                None,
                None,
            ))
            .await
            .map_err(Failure::host)?;
            return Ok(launch_effect(match (result.relaunched, client) {
                (true, "cli") => "cli_launch_dispatched",
                (true, _) => "client_started",
                (false, _) => "client_credentials_applied",
            }));
        }
        Zcode => {
            commands::zcode::switch_zcode(app, id, true).await.map_err(Failure::host)?;
            return Ok(launch_effect("client_started"));
        }
        Trae | TraeSolo | TraeCn | TraeSoloCn => {
            Box::pin(commands::trae::switch_trae(
                app,
                id,
                Some(platform.as_str().into()),
                true,
            ))
            .await
        }
        Workbuddy => Box::pin(commands::workbuddy::inject_workbuddy_to_vscode(app, id)).await,
        WorkbuddyAi => commands::workbuddy_ai::switch_workbuddy_ai_account(app, id)
            .await
            .map(|_| String::new()),
        Minimax => {
            Box::pin(commands::minimax_code::inject_minimax_code_to_client(
                app, id,
            ))
            .await
        }
    };
    let message = match result {
        Ok(message) => message,
        Err(error)
            if launches_client
                && (error.starts_with("APP_PATH_MISSING_AFTER_SWITCH:")
                    || error.starts_with("账号已切换，但启动 ")
                    || error.starts_with("T3 Code 账号已切换，但默认实例启动失败:")) =>
        {
            return Ok(SwitchEffect {
                kind: "client_credentials_applied",
                warnings: vec!["client_launch_failed"],
            });
        }
        Err(error) => return Err(Failure::host(error)),
    };
    let mut effect = switch_effect(platform, &message)?;
    if launches_client && !effect.warnings.contains(&"client_launch_failed") {
        effect.kind = "client_started";
    }
    Ok(effect)
}

#[cfg(test)]
mod tests {
    use super::{
        add_codex_group_accounts, apply_codex_tag_changes, move_codex_group_accounts,
        normalize_codex_tag_list, remove_codex_group_accounts, resolve_codex_group_index, Failure,
    };
    use serde_json::json;

    #[tokio::test]
    async fn codex_account_import_validates_before_writing_and_stays_offline() {
        use super::{account_groups_store, codex_account, execute, CodexAccountImport, Operation};
        use crate::modules::{account_storage_tests, codex_quota_refresh_scheduler};
        let Some(root) = account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::codex_account_import_validates_before_writing_and_stays_offline"
        )) else {
            return;
        };
        let store = account_groups_store::store(account_groups_store::CODEX).unwrap();
        store
            .seed_json(
                &json!([
                    {"id": "g1", "name": "team", "accountIds": ["prior"]},
                    {"id": "g2", "name": "same"}, {"id": "g3", "name": "same"}
                ])
                .to_string(),
            )
            .unwrap();
        let file = root.join("one.json");
        let sample =
            codex_account::import_fixture("one@example.invalid", "A", "u", "org", "sample");
        std::fs::write(&file, serde_json::to_vec(&sample).unwrap()).unwrap();
        let proxy = format!(
            "https://{}:{}@proxy.invalid",
            uuid::Uuid::new_v4(),
            uuid::Uuid::new_v4()
        );
        let request = CodexAccountImport {
            file_paths: vec![file.to_str().unwrap().into()],
            no_check: true,
            group: Some("team".into()),
            tags: vec![" One ".into(), "one".into(), "two".into()],
            proxy: Some(proxy.clone()),
            country: None,
        };
        let run = |params| execute(Operation::CodexAccountImport(params));
        for (group, code) in [
            ("missing", "group_not_found"),
            ("same", "group_name_ambiguous"),
        ] {
            let mut invalid = request.clone();
            invalid.group = Some(group.into());
            assert_eq!(run(invalid).await.unwrap_err().code, code);
        }
        let unreadable = root.join("binary");
        std::fs::write(&unreadable, [0xff]).unwrap();
        for path in [
            root.clone(),
            root.join("missing"),
            root.join("missing/file"),
            unreadable,
        ] {
            let mut invalid = request.clone();
            invalid.file_paths.push(path.to_str().unwrap().into());
            assert_eq!(run(invalid).await.unwrap_err().code, "invalid_file");
        }
        let empty = root.join("empty.json");
        std::fs::write(&empty, "[]").unwrap();
        let mut invalid = request.clone();
        invalid.file_paths.push(empty.to_str().unwrap().into());
        assert_eq!(
            run(invalid).await.unwrap_err().code,
            "invalid_import_content"
        );
        let mut invalid = request.clone();
        invalid.file_paths.clear();
        assert_eq!(run(invalid).await.unwrap_err().code, "invalid_file");
        let mut invalid = request.clone();
        invalid.no_check = false;
        assert_eq!(
            run(invalid).await.unwrap_err().code,
            "online_check_unsupported"
        );
        let mut invalid = request.clone();
        invalid.tags.push("x".repeat(21));
        assert_eq!(run(invalid).await.unwrap_err().code, "invalid_tag");
        let mut invalid = request.clone();
        invalid.proxy = Some(format!("{proxy}/invalid"));
        let error = run(invalid).await.unwrap_err();
        assert_eq!(error.code, "invalid_proxy");
        assert!(!serde_json::to_string(&error.outcome())
            .unwrap()
            .contains(&proxy));
        assert!(codex_account::list_accounts_checked().unwrap().is_empty());

        let result = run(request.clone()).await.unwrap();
        assert!(!result.to_string().contains(&proxy));
        let id = result["imported"][0]["id"].as_str().unwrap();
        assert_eq!(
            result,
            json!({
                "imported": [{"id": id, "email": "one@example.invalid", "groupId": "g1",
                              "tags": ["one", "two"], "proxyConfigured": true}],
                "skipped": [], "errors": []
            })
        );
        let saved = codex_account::load_account_checked(id).unwrap().unwrap();
        assert_eq!(saved.tags.unwrap(), ["one", "two"]);
        assert!(saved
            .egress_proxy_url
            .as_deref()
            .is_some_and(|url| url.starts_with(&proxy)));
        assert!(saved.quota.is_none() && saved.quota_error.is_none());
        assert_eq!(store.groups_for_member(id).unwrap()[0]["id"], "g1");
        assert_eq!(store.groups_for_member("prior").unwrap()[0]["id"], "g1");

        let other = root.join("two.json");
        std::fs::write(
            &other,
            r#"[{"email":"draft@example.invalid","authorization_status":"pending"},"unresolved"]"#,
        )
        .unwrap();
        let mut mixed = request;
        mixed.file_paths.push(other.to_str().unwrap().into());
        mixed.file_paths.push(file.to_str().unwrap().into());
        mixed.tags = vec!["extra".into()];
        let result = run(mixed).await.unwrap();
        assert_eq!(
            result["skipped"],
            json!([{"id": id, "reason": "duplicate"}])
        );
        // Results follow input order: the draft (2:1) precedes the last copy of `one.json` (3:1).
        assert_eq!(result["imported"][0]["email"], "draft@example.invalid");
        assert_eq!(result["imported"][1]["id"], id);
        assert_eq!(
            result["imported"][1]["tags"],
            json!(["one", "two", "extra"])
        );
        assert_eq!(result["errors"][0]["code"], "online_import_required");
        assert_eq!(result["errors"][0]["source"], "2:2");
        assert_eq!(result["errors"][1]["stage"], "proxy");
        assert!(!result.to_string().contains(&proxy));
        assert_eq!(codex_quota_refresh_scheduler::scheduled_refresh_count(), 0);
    }

    #[tokio::test]
    async fn codex_account_import_keeps_input_order_without_desktop_progress() {
        use super::{codex_account, execute, CodexAccountImport, Operation};
        use crate::modules::account_storage_tests;
        let Some(root) = account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::codex_account_import_keeps_input_order_without_desktop_progress"
        )) else {
            return;
        };
        let write = |name: &str, value: serde_json::Value| {
            let path = root.join(name);
            std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            path.to_str().unwrap().to_owned()
        };
        let early = codex_account::import_fixture("mix@example.invalid", "W", "u", "org", "early");
        let late = codex_account::import_fixture("mix@example.invalid", "W", "u", "org", "late");
        // Earlier file: access_token only. Later file: complete tokens for the same account.
        let access_only = write("a.json", json!([{"access_token": early.access_token}]));
        let complete = write("b.json", serde_json::to_value(&late).unwrap());
        let progress = codex_account::file_import_progress_event_count();
        let result = codex_account::import_from_files_with_mode(
            vec![access_only, complete.clone()],
            codex_account::FileImportMode::Offline { proxy: None },
        )
        .await
        .unwrap();
        assert!(result.failed.is_empty());
        assert_eq!(result.imported.len(), 2);
        let id = result.imported[1].id.clone();
        assert_eq!(result.imported[0].id, id);
        let saved = codex_account::load_account_checked(&id).unwrap().unwrap();
        assert_eq!(saved.tokens.access_token, late.access_token);
        assert_eq!(saved.tokens.id_token, late.id_token);
        assert_eq!(saved.tokens.refresh_token.as_deref(), Some("late"));
        // Offline imports never reuse the desktop progress event for `1:1` style sources.
        assert_eq!(codex_account::file_import_progress_event_count(), progress);
        codex_account::import_from_files(vec![complete.clone()])
            .await
            .unwrap();
        assert_eq!(
            codex_account::file_import_progress_event_count(),
            progress + 1
        );

        let other = codex_account::import_fixture("other@example.invalid", "V", "v", "org", "o");
        let other = write("c.json", serde_json::to_value(&other).unwrap());
        let request = CodexAccountImport {
            file_paths: vec![complete.clone(), other.clone(), complete, other],
            no_check: true,
            group: None,
            tags: Vec::new(),
            proxy: None,
            country: None,
        };
        let result = execute(Operation::CodexAccountImport(request))
            .await
            .unwrap();
        let imported = result["imported"].as_array().unwrap();
        let (first, second) = (&imported[0]["id"], &imported[1]["id"]);
        assert_eq!(imported[0]["email"], "mix@example.invalid");
        assert_eq!(
            result["skipped"],
            json!([
                {"id": first, "reason": "duplicate"},
                {"id": second, "reason": "duplicate"}
            ])
        );
        assert_eq!(result["errors"], json!([]));
    }

    #[tokio::test]
    async fn codex_account_proxy_updates_proxy_and_country_strictly_offline() {
        use super::{
            codex_account, execute, CodexAccountImport, CodexAccountProxyUpdate, Operation,
        };
        use crate::modules::{
            account_storage_tests, codex_proxy_launch_guard, codex_quota_refresh_scheduler,
        };
        let Some(root) = account_storage_tests::isolated_data(concat!(
            module_path!(),
            "::codex_account_proxy_updates_proxy_and_country_strictly_offline"
        )) else {
            return;
        };
        let write_fixture = |name: &str, email: &str, sub: &str| {
            let path = root.join(name);
            let sample = codex_account::import_fixture(email, "A", sub, "org", "tok");
            std::fs::write(&path, serde_json::to_vec(&sample).unwrap()).unwrap();
            path.to_str().unwrap().to_owned()
        };
        let file1 = write_fixture("one.json", "one@example.invalid", "u1");
        let file2 = write_fixture("two.json", "two@example.invalid", "u2");

        // Import first account with --country tw (verifying normalized uppercase + offline persistence).
        let imported1 = execute(Operation::CodexAccountImport(CodexAccountImport {
            file_paths: vec![file1],
            no_check: true,
            group: None,
            tags: Vec::new(),
            proxy: None,
            country: Some(" tw ".into()),
        }))
        .await
        .unwrap();
        let id1 = imported1["imported"][0]["id"].as_str().unwrap().to_owned();
        assert_eq!(imported1["imported"][0]["countryCheckEnabled"], json!(true));
        assert_eq!(imported1["imported"][0]["expectedCountry"], json!("TW"));
        assert_eq!(
            codex_proxy_launch_guard::policy(&id1)
                .unwrap()
                .expected_country
                .as_deref(),
            Some("TW")
        );

        let imported2 = execute(Operation::CodexAccountImport(CodexAccountImport {
            file_paths: vec![file2],
            no_check: true,
            group: None,
            tags: Vec::new(),
            proxy: None,
            country: None,
        }))
        .await
        .unwrap();
        let id2 = imported2["imported"][0]["id"].as_str().unwrap().to_owned();

        let run = |params| execute(Operation::CodexAccountProxyUpdate(params));

        // 1. Set initial proxy on existing account, keeping previously saved country intact.
        let secret_user = format!("u-{}", uuid::Uuid::new_v4());
        let secret_pass = format!("p-{}", uuid::Uuid::new_v4());
        let proxy1 = format!("https://{secret_user}:{secret_pass}@proxy-one.invalid:8443");
        let res1 = run(CodexAccountProxyUpdate {
            account_ids: vec![id1.clone()],
            proxy_url: Some(proxy1.clone()),
            clear_proxy: false,
            expected_country: None,
            clear_country: false,
        })
        .await
        .unwrap();
        assert!(!res1.to_string().contains(&secret_user));
        assert!(!res1.to_string().contains(&secret_pass));
        assert!(!res1.to_string().contains("proxy-one.invalid"));
        assert_eq!(
            res1,
            json!({
                "accounts": [{
                    "accountId": id1,
                    "email": "one@example.invalid",
                    "proxyConfigured": true,
                    "countryCheckEnabled": true,
                    "expectedCountry": "TW",
                }]
            })
        );
        let saved1 = codex_account::load_account_checked(&id1).unwrap().unwrap();
        assert!(saved1
            .egress_proxy_url
            .as_deref()
            .is_some_and(|url| url.starts_with(&proxy1)));
        assert!(saved1.quota.is_none() && saved1.quota_error.is_none());

        // 2. Overwrite existing proxy and set normalized exit country across multiple accounts (with duplicate ID dedup).
        let proxy2 = format!("socks5://{secret_user}:{secret_pass}@proxy-two.invalid:1080");
        let res2 = run(CodexAccountProxyUpdate {
            account_ids: vec![id1.clone(), id2.clone(), id1.clone()],
            proxy_url: Some(proxy2.clone()),
            clear_proxy: false,
            expected_country: Some("jp".into()),
            clear_country: false,
        })
        .await
        .unwrap();
        assert!(!res2.to_string().contains(&secret_pass));
        assert!(!res2.to_string().contains("proxy-two.invalid"));
        assert_eq!(
            res2,
            json!({
                "accounts": [
                    {
                        "accountId": id1,
                        "email": "one@example.invalid",
                        "proxyConfigured": true,
                        "countryCheckEnabled": true,
                        "expectedCountry": "JP",
                    },
                    {
                        "accountId": id2,
                        "email": "two@example.invalid",
                        "proxyConfigured": true,
                        "countryCheckEnabled": true,
                        "expectedCountry": "JP",
                    }
                ]
            })
        );
        for id in [&id1, &id2] {
            let saved = codex_account::load_account_checked(id).unwrap().unwrap();
            assert_eq!(saved.egress_proxy_url.as_deref(), Some(proxy2.as_str()));
            assert_eq!(
                codex_proxy_launch_guard::policy(id)
                    .unwrap()
                    .expected_country
                    .as_deref(),
                Some("JP")
            );
        }

        // 3. Clear proxy only (country check remains enabled).
        let res3 = run(CodexAccountProxyUpdate {
            account_ids: vec![id1.clone()],
            proxy_url: None,
            clear_proxy: true,
            expected_country: None,
            clear_country: false,
        })
        .await
        .unwrap();
        assert_eq!(
            res3,
            json!({
                "accounts": [{
                    "accountId": id1,
                    "email": "one@example.invalid",
                    "proxyConfigured": false,
                    "countryCheckEnabled": true,
                    "expectedCountry": "JP",
                }]
            })
        );
        assert!(codex_account::load_account_checked(&id1)
            .unwrap()
            .unwrap()
            .egress_proxy_url
            .is_none());

        // 4. Clear country check only (proxy state remains untouched).
        let res4 = run(CodexAccountProxyUpdate {
            account_ids: vec![id2.clone()],
            proxy_url: None,
            clear_proxy: false,
            expected_country: None,
            clear_country: true,
        })
        .await
        .unwrap();
        assert_eq!(
            res4,
            json!({
                "accounts": [{
                    "accountId": id2,
                    "email": "two@example.invalid",
                    "proxyConfigured": true,
                    "countryCheckEnabled": false,
                    "expectedCountry": null,
                }]
            })
        );
        assert_eq!(
            codex_proxy_launch_guard::policy(&id2)
                .unwrap()
                .expected_country,
            None
        );

        // 5. Validation & fail-closed guarantees: bad proxy, bad country, missing account, conflicts, no-op, ineligible account.
        let bad_proxy = format!("http://{secret_user}:{secret_pass}@bad.invalid:8080/forbidden");
        let bad_proxy_err = run(CodexAccountProxyUpdate {
            account_ids: vec![id1.clone()],
            proxy_url: Some(bad_proxy.clone()),
            clear_proxy: false,
            expected_country: None,
            clear_country: false,
        })
        .await
        .unwrap_err();
        assert_eq!(bad_proxy_err.code, "invalid_proxy");
        let bad_proxy_json = serde_json::to_string(&bad_proxy_err.outcome()).unwrap();
        assert!(!bad_proxy_json.contains(&secret_pass));
        assert!(!bad_proxy_json.contains("bad.invalid"));

        for bad_country in ["", "   ", "ZZ", "USA"] {
            let err = run(CodexAccountProxyUpdate {
                account_ids: vec![id1.clone()],
                proxy_url: None,
                clear_proxy: false,
                expected_country: Some(bad_country.into()),
                clear_country: false,
            })
            .await
            .unwrap_err();
            assert_eq!(err.code, "invalid_country");
        }

        // Batch with one missing account must fail before mutating the valid account.
        let missing_err = run(CodexAccountProxyUpdate {
            account_ids: vec![id1.clone(), "nonexistent_account_id".into()],
            proxy_url: Some(proxy1.clone()),
            clear_proxy: false,
            expected_country: Some("US".into()),
            clear_country: false,
        })
        .await
        .unwrap_err();
        assert_eq!(missing_err.code, "account_not_found");
        assert!(codex_account::load_account_checked(&id1)
            .unwrap()
            .unwrap()
            .egress_proxy_url
            .is_none());
        assert_eq!(
            codex_proxy_launch_guard::policy(&id1)
                .unwrap()
                .expected_country
                .as_deref(),
            Some("JP")
        );

        // Conflicts & no-op.
        assert_eq!(
            run(CodexAccountProxyUpdate {
                account_ids: vec![id1.clone()],
                proxy_url: Some(proxy1.clone()),
                clear_proxy: true,
                expected_country: None,
                clear_country: false,
            })
            .await
            .unwrap_err()
            .code,
            "invalid_proxy"
        );
        assert_eq!(
            run(CodexAccountProxyUpdate {
                account_ids: vec![id1.clone()],
                proxy_url: None,
                clear_proxy: false,
                expected_country: Some("US".into()),
                clear_country: true,
            })
            .await
            .unwrap_err()
            .code,
            "invalid_country"
        );
        assert_eq!(
            run(CodexAccountProxyUpdate {
                account_ids: vec![id1.clone()],
                proxy_url: None,
                clear_proxy: false,
                expected_country: None,
                clear_country: false,
            })
            .await
            .unwrap_err()
            .code,
            "invalid_request"
        );

        // Ineligible account (API Key) cannot receive an OAuth account proxy binding.
        let api_key_account = codex_account::upsert_api_key_account(
            "sk-test-ineligible".into(),
            None,
            None,
            None,
            None,
            Vec::new(),
            None,
            None,
            false,
            false,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            run(CodexAccountProxyUpdate {
                account_ids: vec![api_key_account.id],
                proxy_url: Some(proxy1),
                clear_proxy: false,
                expected_country: None,
                clear_country: false,
            })
            .await
            .unwrap_err()
            .code,
            "PROXY_ACCOUNT_UNSUPPORTED"
        );

        // Zero background quota/upstream refreshes were triggered.
        assert_eq!(codex_quota_refresh_scheduler::scheduled_refresh_count(), 0);
    }

    fn mapped(error: &str) -> (String, &'static str) {
        let failure = Failure::pelican(error.to_owned());
        (failure.code, failure.key)
    }

    #[test]
    fn maps_pelican_errors_without_exposing_details() {
        assert_eq!(
            mapped("pelican.error.alreadyRunning"),
            (
                "pelican_already_running".to_owned(),
                "pelican.error.alreadyRunning"
            )
        );
        assert_eq!(
            mapped("pelican.error.storage: C:\\private\\pelican\\history.sqlite3"),
            ("pelican_storage".to_owned(), "pelican.error.storage")
        );
        assert_eq!(
            mapped("pelican.error.fingerprintImageFailed"),
            (
                "pelican_fingerprint_image_failed".to_owned(),
                "pelican.error.fingerprintImageFailed"
            )
        );
        assert_eq!(
            mapped("unexpected failure"),
            (
                "operation_failed".to_owned(),
                "common.automation.operationFailed"
            )
        );
    }

    #[test]
    fn normalizes_and_applies_codex_tag_changes() {
        let add = normalize_codex_tag_list(vec![" 正常 ".into(), "Normal".into(), "normal".into()])
            .unwrap();
        let remove = normalize_codex_tag_list(vec!["降智".into()]).unwrap();
        assert_eq!(add, ["正常", "normal"]);
        assert_eq!(remove, ["降智"]);
        assert_eq!(
            apply_codex_tag_changes(
                vec!["降智".into(), "Keep".into(), "正常".into()],
                &add,
                &remove,
            ),
            ["Keep", "正常", "normal"]
        );
        assert!(normalize_codex_tag_list(vec!["".into()]).is_err());
        assert!(normalize_codex_tag_list(vec!["x".repeat(21)]).is_err());
    }

    #[test]
    fn resolves_codex_groups_by_id_or_unique_name() {
        let groups = [
            json!({"id": "g1", "name": "正常"}),
            json!({"id": "g2", "name": "降智"}),
            json!({"id": "g3", "name": "同名"}),
            json!({"id": "g4", "name": "同名"}),
        ];
        assert_eq!(resolve_codex_group_index(&groups, "g1").unwrap(), 0);
        assert_eq!(resolve_codex_group_index(&groups, "降智").unwrap(), 1);
        assert_eq!(
            resolve_codex_group_index(&groups, "missing")
                .unwrap_err()
                .code,
            "group_not_found"
        );
        assert_eq!(
            resolve_codex_group_index(&groups, "同名")
                .unwrap_err()
                .code,
            "group_name_ambiguous"
        );
    }

    #[test]
    fn updates_codex_group_membership_without_dropping_other_groups() {
        let mut groups = [
            json!({"id": "g1", "name": "正常", "accountIds": ["a"]}),
            json!({"id": "g2", "name": "降智", "accountIds": ["a", "b"]}),
            json!({"id": "g3", "name": "其他", "accountIds": ["a"]}),
        ];
        assert!(add_codex_group_accounts(&mut groups, "正常", &["b".into()]).unwrap());
        assert_eq!(groups[0]["accountIds"], json!(["a", "b"]));
        assert_eq!(groups[2]["accountIds"], json!(["a"]));
        assert!(remove_codex_group_accounts(&mut groups, "降智", &["b".into()]).unwrap());
        assert_eq!(groups[1]["accountIds"], json!(["a"]));
        assert!(move_codex_group_accounts(&mut groups, "降智", "正常", &["a".into()]).unwrap());
        assert_eq!(groups[0]["accountIds"], json!(["a", "b"]));
        assert_eq!(groups[1]["accountIds"], json!([]));
        assert_eq!(groups[2]["accountIds"], json!(["a"]));
    }
}
