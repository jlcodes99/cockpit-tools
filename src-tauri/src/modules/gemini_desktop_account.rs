use super::{
    atomic_write,
    gemini_desktop_oauth::{self as oauth, Identity, OAuthTokens},
    gemini_desktop_usage as usage,
    secure_account_storage::LocalVaultCipher,
};
use crate::models::gemini_desktop::{
    GeminiDesktopAccount, GeminiDesktopAccountRecord as Record, GeminiUsageSnapshot,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
use uuid::Uuid;

const INDEX_VERSION: u8 = 1;
const INDEX_FILE: &str = "gemini_desktop_accounts.json";
const DETAIL_DIR: &str = "gemini_desktop_accounts";
const DETAIL_KIND: &str = "gemini_desktop_detail";

pub(crate) fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub(crate) fn uuid(id: &str) -> Result<&str, String> {
    let parsed = Uuid::parse_str(id).map_err(|_| "GEMINI_ACCOUNT_INVALID_ID")?;
    if parsed.hyphenated().to_string() != id {
        return Err("GEMINI_ACCOUNT_INVALID_ID".into());
    }
    Ok(id)
}

#[derive(Clone)]
pub(crate) struct Store {
    pub root: PathBuf,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Index {
    schema_version: u8,
    pub current_account_id: Option<String>,
    pub accounts: BTreeMap<String, Row>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Row {
    pub view: GeminiDesktopAccount,
    version: Uuid,
}

#[derive(Serialize, Deserialize)]
struct Detail {
    account_id: String,
    revision: Uuid,
    record: Record,
    // The preceding revision remains readable until the index commits.
    previous: Option<(Uuid, Record)>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            schema_version: INDEX_VERSION,
            current_account_id: None,
            accounts: BTreeMap::new(),
        }
    }
}

pub(crate) async fn blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(Store) -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || work(Store::open()?))
    .await
    .map_err(|_| "GEMINI_ACCOUNT_TASK_FAILED".to_string())?
}

impl Store {
    pub(crate) fn open() -> Result<Self, String> {
        Ok(Self {
            root: super::account::get_data_dir()?,
        })
    }

    pub(crate) fn index(&self) -> Result<Index, String> {
        let index: Index = match fs::read(self.root.join(INDEX_FILE)) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| "GEMINI_ACCOUNT_INDEX_INVALID")?
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Index::default()),
            Err(error) => return Err(format!("GEMINI_ACCOUNT_INDEX_READ: {error}")),
        };
        if index.schema_version != INDEX_VERSION {
            return Err("GEMINI_ACCOUNT_INDEX_VERSION".into());
        }
        Ok(index)
    }

    pub(crate) fn write_index(&self, index: &Index) -> Result<(), String> {
        let encoded = serde_json::to_string(index).map_err(|_| "GEMINI_ACCOUNT_INDEX_INVALID")?;
        atomic_write::write_secret_string_atomic(&self.root.join(INDEX_FILE), &encoded)
    }

    pub(crate) fn lock(&self) -> Result<File, String> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("gemini_desktop_accounts.lock"))
            .map_err(|error| format!("GEMINI_ACCOUNT_LOCK: {error}"))?;
        FileExt::try_lock_exclusive(&lock).map_err(|error| {
            if error.kind() == ErrorKind::WouldBlock {
                "GEMINI_ACCOUNT_STORE_BUSY".into()
            } else {
                format!("GEMINI_ACCOUNT_LOCK: {error}")
            }
        })?;
        Ok(lock)
    }

    fn detail_path(&self, id: &str) -> Result<PathBuf, String> {
        Ok(self
            .root
            .join(DETAIL_DIR)
            .join(format!("{}.json", uuid(id)?)))
    }

    pub(crate) fn remove_detail(&self, id: &str) -> Result<(), String> {
        atomic_write::remove_file_locked(&self.detail_path(id)?).map(|_| ())
    }

    pub(crate) fn summary(&self, id: &str) -> Result<GeminiDesktopAccount, String> {
        self.index()?
            .accounts
            .remove(id)
            .map(|row| row.view)
            .ok_or_else(|| "GEMINI_ACCOUNT_NOT_FOUND".into())
    }

    pub(crate) fn list(&self) -> Result<Vec<GeminiDesktopAccount>, String> {
        let mut accounts: Vec<_> = self
            .index()?
            .accounts
            .into_values()
            .map(|row| row.view)
            .collect();
        #[cfg(target_os = "windows")]
        if !super::gemini_desktop_client::native::is_native_mode_enabled() {
            for account in &mut accounts {
                account.has_local_snapshot =
                    super::gemini_desktop_windows_web::has_saved_profile(&self.root, &account.id);
            }
        }
        accounts.sort_by_key(|account| (account.created_at, account.id.clone()));
        Ok(accounts)
    }

    pub(crate) fn read(&self, id: &str) -> Result<Record, String> {
        let _lock = self.lock()?;
        self.read_from(&self.index()?, id)
    }

    pub(crate) fn read_from(&self, index: &Index, id: &str) -> Result<Record, String> {
        let row = index.accounts.get(id).ok_or("GEMINI_ACCOUNT_NOT_FOUND")?;
        let encrypted = fs::read_to_string(self.detail_path(id)?)
            .map_err(|error| format!("GEMINI_ACCOUNT_DETAIL_READ: {error}"))?;
        let detail: Detail =
            LocalVaultCipher::open(&self.root, false)?.unseal(DETAIL_KIND, &encrypted)?;
        if detail.account_id != id {
            return Err("GEMINI_ACCOUNT_DETAIL_ID_MISMATCH".into());
        }
        let mut record = if detail.revision == row.version {
            detail.record
        } else {
            detail
                .previous
                .filter(|(version, _)| *version == row.version)
                .map(|(_, previous)| previous)
                .ok_or("GEMINI_ACCOUNT_DETAIL_VERSION")?
        };
        record.account = row.view.clone();
        Ok(record)
    }

    pub(crate) fn save(
        &self,
        index: &mut Index,
        mut record: Record,
    ) -> Result<GeminiDesktopAccount, String> {
        let id = record.account.id.clone();
        let previous = index
            .accounts
            .get(&id)
            .map(|row| {
                self.read_from(index, &id)
                    .map(|record| (row.version, record))
            })
            .transpose()?;
        record.account.has_refresh_token = record
            .refresh_token
            .as_deref()
            .is_some_and(|token| !token.is_empty());
        record.account.has_local_snapshot = record.local_auth_snapshot_b64.is_some()
            || record.windows_web_session_captured_at.is_some();
        record.account.has_sensitive_note = record.note_details != Default::default();
        record.account.updated_at = now();
        let view = record.account.clone();
        let revision = Uuid::new_v4();
        let detail = Detail {
            account_id: id.clone(),
            revision,
            record,
            previous,
        };
        let encrypted = LocalVaultCipher::open(&self.root, true)?.seal(DETAIL_KIND, &detail)?;
        atomic_write::write_secret_string_atomic(&self.detail_path(&id)?, &encrypted)?;
        let previous_row = index.accounts.insert(
            id.clone(),
            Row {
                view: view.clone(),
                version: revision,
            },
        );
        if let Err(error) = self.write_index(index) {
            // Disk readers still see the old revision. Restore the caller's in-memory view too.
            index.accounts.remove(&id);
            if let Some(previous) = previous_row {
                index.accounts.insert(id, previous);
            }
            return Err(error);
        }
        Ok(view)
    }

    pub(crate) fn modify_summary(
        &self,
        id: &str,
        change: impl FnOnce(&mut GeminiDesktopAccount),
    ) -> Result<GeminiDesktopAccount, String> {
        let _lock = self.lock()?;
        let mut index = self.index()?;
        let row = index
            .accounts
            .get_mut(id)
            .ok_or("GEMINI_ACCOUNT_NOT_FOUND")?;
        change(&mut row.view);
        row.view.updated_at = now();
        let view = row.view.clone();
        self.write_index(&index)?;
        Ok(view)
    }

    pub(super) fn authorize(
        &self,
        target_id: Option<&str>,
        identity: Identity,
        tokens: OAuthTokens,
        initial_usage: Option<GeminiUsageSnapshot>,
    ) -> Result<GeminiDesktopAccount, String> {
        let mut incoming = Record::default();
        incoming.is_fst = Some(true);
        incoming.device_bind_mode = None;
        apply_identity(&mut incoming, identity);
        apply_tokens(&mut incoming, tokens);
        if let Some(snapshot) = initial_usage {
            apply_usage(&mut incoming, snapshot);
        }
        self.upsert(incoming, target_id)
    }

    pub(crate) fn upsert(
        &self,
        incoming: Record,
        target_id: Option<&str>,
    ) -> Result<GeminiDesktopAccount, String> {
        let _lock = self.lock()?;
        let mut index = self.index()?;
        self.upsert_in_index(&mut index, incoming, target_id)
    }

    pub(crate) fn upsert_in_index(
        &self,
        index: &mut Index,
        mut incoming: Record,
        target_id: Option<&str>,
    ) -> Result<GeminiDesktopAccount, String> {
        let match_id = self.find_identity(index, &incoming)?;
        if let Some(target_id) = target_id {
            let target = index
                .accounts
                .get(target_id)
                .ok_or("GEMINI_ACCOUNT_NOT_FOUND")?;
            let unidentified_reauth = target.view.needs_reauth && identity_unknown(&target.view);
            if !unidentified_reauth && !compatible_identity(&target.view, &incoming.account) {
                return Err("GEMINI_OAUTH_ACCOUNT_MISMATCH".into());
            }
            if match_id.as_deref().is_some_and(|id| id != target_id) {
                return Err("GEMINI_OAUTH_IDENTITY_ALREADY_EXISTS".into());
            }
        }
        if let Some(id) = target_id.or(match_id.as_deref()) {
            let existing = self.read_from(index, id)?;
            incoming = merge(existing, incoming);
        } else {
            incoming.account.id = Uuid::new_v4().to_string();
            if incoming.account.created_at <= 0 {
                incoming.account.created_at = now();
            }
        }
        if let Some(alias) = &incoming.account.user_alias {
            let occupied = index.accounts.values().any(|row| {
                row.view.id != incoming.account.id && row.view.user_alias.as_ref() == Some(alias)
            });
            if occupied {
                return Err("GEMINI_LOCAL_ALIAS_IN_USE".into());
            }
        }
        self.save(index, incoming)
    }

    pub(crate) fn find_identity(
        &self,
        index: &Index,
        incoming: &Record,
    ) -> Result<Option<String>, String> {
        if let Some(id) = find_identity(index, incoming)? {
            return Ok(Some(id));
        }
        let view = &incoming.account;
        let snapshot_only = index.accounts.values().find(|row| {
            incoming.local_auth_snapshot_b64.is_some()
                && row.view.has_local_snapshot
                && (row.view.gaia_id.is_none() || view.gaia_id.is_none())
                && view.user_alias.is_some()
                && row.view.user_alias == view.user_alias
        });
        if let Some(row) = snapshot_only {
            let previous = self.read_from(index, &row.view.id)?;
            if previous.local_auth_snapshot_b64 == incoming.local_auth_snapshot_b64
                && previous.local_snapshot_origin == incoming.local_snapshot_origin
            {
                return Ok(Some(row.view.id.clone()));
            }
        }
        Ok(None)
    }
}

pub(crate) fn email_matches(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => {
            let left = left.trim();
            let right = right.trim();
            !left.is_empty()
                && (left.eq_ignore_ascii_case(right)
                    || (!left.is_ascii() || !right.is_ascii())
                        && left.to_lowercase() == right.to_lowercase())
        }
        _ => false,
    }
}

fn compatible_identity(existing: &GeminiDesktopAccount, incoming: &GeminiDesktopAccount) -> bool {
    if existing.pending_oauth && existing.email.is_some() {
        return email_matches(existing.email.as_deref(), incoming.email.as_deref());
    }
    match (&existing.gaia_id, &incoming.gaia_id) {
        (Some(left), Some(right)) => left == right,
        _ => email_matches(existing.email.as_deref(), incoming.email.as_deref()),
    }
}

fn identity_unknown(account: &GeminiDesktopAccount) -> bool {
    account.gaia_id.is_none() && account.email.is_none()
}

fn find_identity(index: &Index, incoming: &Record) -> Result<Option<String>, String> {
    let view = &incoming.account;
    let by_gaia = view.gaia_id.as_ref().and_then(|gaia| {
        index
            .accounts
            .values()
            .find(|row| row.view.gaia_id.as_ref() == Some(gaia))
    });
    let by_source = view
        .source_antigravity_account_id
        .as_ref()
        .and_then(|source| {
            index.accounts.values().find(|row| {
                row.view.source_antigravity_account_id.as_ref() == Some(source)
                    && match (&row.view.gaia_id, &view.gaia_id) {
                        (Some(left), Some(right)) => left == right,
                        _ => true,
                    }
            })
        });
    let by_email = || {
        index.accounts.values().filter(|row| {
            let candidate = &row.view;
            if candidate.pending_oauth
                && view.pending_oauth
                && candidate.source_antigravity_account_id.is_some()
                && view.source_antigravity_account_id.is_some()
            {
                return false;
            }
            compatible_identity(candidate, view)
        })
    };
    if let Some(row) = by_gaia.or(by_source) {
        return Ok(Some(row.view.id.clone()));
    }
    let mut email_matches = by_email();
    if let Some(row) = email_matches.next() {
        if email_matches.next().is_some() {
            return Err("GEMINI_ACCOUNT_IDENTITY_AMBIGUOUS".into());
        }
        return Ok(Some(row.view.id.clone()));
    }
    Ok(None)
}

fn merge(mut old: Record, new: Record) -> Record {
    let new_has_credentials = new.access_token.is_some() || new.refresh_token.is_some();
    if new_has_credentials {
        old.unverified_portable_token = new.unverified_portable_token;
        old.device_bind_mode = new.device_bind_mode;
    } else {
        old.device_bind_mode = new.device_bind_mode.or(old.device_bind_mode);
    }
    if new_has_credentials
        || new.windows_web_session_captured_at.is_some()
        || old.refresh_token.is_none()
    {
        if new_has_credentials || old.refresh_token.is_none() {
            old.account.auth_source = new.account.auth_source;
        }
        old.account.needs_reauth = new.account.needs_reauth;
        old.account.reauth_reason = new.account.reauth_reason;
    }
    old.account.pending_oauth &= new.account.pending_oauth;
    old.account.email = new.account.email.or(old.account.email);
    old.account.gaia_id = new.account.gaia_id.or(old.account.gaia_id);
    old.account.display_name = new.account.display_name.or(old.account.display_name);
    old.account.profile_photo_url = new
        .account
        .profile_photo_url
        .or(old.account.profile_photo_url);
    old.account.hosted_domain = new.account.hosted_domain.or(old.account.hosted_domain);
    old.account.plan_tier = old.account.plan_tier.or(new.account.plan_tier);
    old.account.is_workspace_user = old
        .account
        .is_workspace_user
        .or(new.account.is_workspace_user);
    old.account.source_antigravity_account_id = old
        .account
        .source_antigravity_account_id
        .or(new.account.source_antigravity_account_id);
    old.account.source_antigravity_plan = old
        .account
        .source_antigravity_plan
        .or(new.account.source_antigravity_plan);
    for tag in new.account.tags {
        if !old.account.tags.contains(&tag) {
            old.account.tags.push(tag);
        }
    }
    old.account.note = new.account.note.or(old.account.note);
    old.note_details.account_password = new
        .note_details
        .account_password
        .or(old.note_details.account_password);
    old.note_details.two_factor_secret = new
        .note_details
        .two_factor_secret
        .or(old.note_details.two_factor_secret);
    old.note_details.phone_number = new
        .note_details
        .phone_number
        .or(old.note_details.phone_number);
    old.note_details.mail_url = new.note_details.mail_url.or(old.note_details.mail_url);
    old.note_details.aux_email = new.note_details.aux_email.or(old.note_details.aux_email);
    if old.account.user_alias.is_none()
        || old.account.user_alias == new.account.user_alias
        || (new.local_auth_snapshot_b64.is_some()
            && old.local_snapshot_origin != new.local_snapshot_origin)
    {
        old.account.user_alias = new.account.user_alias.or(old.account.user_alias);
        if new.local_auth_snapshot_b64.is_some() {
            old.local_auth_snapshot_b64 = new.local_auth_snapshot_b64;
            old.local_snapshot_origin = new.local_snapshot_origin;
            old.local_credential_fingerprint = new.local_credential_fingerprint;
        }
    }
    old.windows_web_session_captured_at = new
        .windows_web_session_captured_at
        .or(old.windows_web_session_captured_at);
    if new.access_token.is_some() {
        old.access_token = new.access_token;
        old.expiry_timestamp = new.expiry_timestamp;
    } else if new.refresh_token.is_some() && old.refresh_token != new.refresh_token {
        old.access_token = None;
        old.expiry_timestamp = None;
    }
    old.refresh_token = new.refresh_token.or(old.refresh_token);
    old.id_token = new.id_token.or(old.id_token);
    if !new.scopes.is_empty() {
        old.scopes = new.scopes;
    }
    old.is_fst = new.is_fst.or(old.is_fst);
    if let Some(usage) = new.account.usage {
        apply_usage(&mut old, usage);
    }
    old
}

fn apply_identity(record: &mut Record, identity: Identity) {
    record.account.email = identity.email.map(|email| email.trim().to_owned());
    record.account.gaia_id = identity.gaia_id;
    record.account.display_name = identity.name;
    record.account.profile_photo_url = identity.picture;
    record.account.hosted_domain = identity.hd;
}

fn apply_tokens(record: &mut Record, tokens: OAuthTokens) {
    record.expiry_timestamp = Some(now().saturating_add(tokens.expires_in));
    record.access_token = Some(tokens.access_token);
    let mut rotated_refresh_token = false;
    if let Some(refresh_token) = tokens
        .refresh_token
        .filter(|token| !token.trim().is_empty())
    {
        if record.refresh_token.as_deref() != Some(refresh_token.as_str()) {
            rotated_refresh_token = true;
        }
        record.refresh_token = Some(refresh_token);
    }
    if let Some(id_token) = tokens.id_token.filter(|token| !token.trim().is_empty()) {
        record.id_token = Some(id_token);
    }
    if let Some(scope) = tokens.scope {
        if record.scopes.is_empty() || rotated_refresh_token {
            record.scopes = scope.split_whitespace().map(str::to_owned).collect();
        }
    }
    record.account.pending_oauth = false;
    record.account.needs_reauth = false;
    record.account.reauth_reason = None;
}

fn apply_usage(record: &mut Record, snapshot: GeminiUsageSnapshot) {
    if snapshot.status == "ok" {
        record.account.plan_tier = snapshot.user_tier.clone();
        record.account.is_workspace_user = snapshot.is_workspace_user;
        record.account.usage = Some(snapshot);
    } else if record
        .account
        .usage
        .as_ref()
        .is_none_or(|old| old.status != "ok")
    {
        record.account.usage = Some(snapshot);
    }
}

type RefreshResult = Result<GeminiDesktopAccount, String>;
type RefreshState = tokio::sync::watch::Receiver<Option<RefreshResult>>;
static REFRESHING: LazyLock<Mutex<HashMap<String, RefreshState>>> = LazyLock::new(Default::default);
static TOKEN_UPDATES: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub(crate) struct TokenUpdate(String);

impl Drop for TokenUpdate {
    fn drop(&mut self) {
        if let Ok(mut ids) = TOKEN_UPDATES.lock() {
            ids.remove(&self.0);
        }
    }
}

pub(crate) fn begin_token_update(id: &str) -> Result<TokenUpdate, String> {
    let mut ids = TOKEN_UPDATES
        .lock()
        .map_err(|_| "GEMINI_REFRESH_LOCK_FAILED")?;
    if !ids.insert(id.to_owned()) {
        return Err("GEMINI_ACCOUNT_REFRESH_BUSY".into());
    }
    Ok(TokenUpdate(id.to_owned()))
}

pub(crate) async fn refresh(id: String) -> RefreshResult {
    let mut receiver = {
        let mut tasks = REFRESHING
            .lock()
            .map_err(|_| "GEMINI_REFRESH_LOCK_FAILED")?;
        if let Some(existing) = tasks.get(&id) {
            existing.clone()
        } else {
            let (sender, receiver) = tokio::sync::watch::channel(None);
            tasks.insert(id.clone(), receiver.clone());
            tokio::spawn(async move {
                let result = refresh_once(&id).await;
                sender.send_replace(Some(result));
                if let Ok(mut tasks) = REFRESHING.lock() {
                    tasks.remove(&id);
                }
            });
            receiver
        }
    };
    let result = receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| "GEMINI_REFRESH_TASK_FAILED")?
        .clone();
    result.ok_or_else(|| "GEMINI_REFRESH_TASK_FAILED".to_string())?
}

fn credentials_match(left: &Record, right: &Record) -> bool {
    left.access_token == right.access_token
        && left.refresh_token == right.refresh_token
        && left.id_token == right.id_token
        && left.expiry_timestamp == right.expiry_timestamp
        && left.account.gaia_id == right.account.gaia_id
        && left.scopes == right.scopes
        && left.device_bind_mode == right.device_bind_mode
        && left.unverified_portable_token == right.unverified_portable_token
}

fn access_fresh(record: &Record) -> bool {
    record.access_token.is_some()
        && record
            .expiry_timestamp
            .is_some_and(|expiry| expiry > now() + 60)
}

async fn refresh_once(id: &str) -> RefreshResult {
    let _token_update = begin_token_update(id)?;
    let original = {
        let id = id.to_owned();
        blocking(move |store| store.read(&id)).await?
    };
    if original.account.pending_oauth {
        return Err("GEMINI_ACCOUNT_PENDING_OAUTH".into());
    }
    let client = oauth::client(Some(id)).await?;
    let mut updated = original.clone();
    let result = refresh_usage(&client, &mut updated).await;
    if let Err(error) = &result {
        if error == "GEMINI_OAUTH_INVALID_GRANT"
            || error == "GEMINI_USAGE_AUTH_REQUIRED"
            || error == "GEMINI_REFRESH_TOKEN_MISSING"
            || error == "GEMINI_OAUTH_ACCOUNT_MISMATCH"
        {
            updated.account.needs_reauth = true;
            updated.account.reauth_reason = Some(error.clone());
        }
    }
    let id = id.to_owned();
    let committed = blocking(move |store| {
        let _lock = store.lock()?;
        let mut index = store.index()?;
        let mut current = store.read_from(&index, &id)?;
        if !credentials_match(&original, &current) {
            return Err("GEMINI_ACCOUNT_CHANGED_RETRY".into());
        }
        apply_verified_portable_identity(&index, &mut current, &updated)?;
        current.access_token = updated.access_token;
        current.refresh_token = updated.refresh_token;
        current.id_token = updated.id_token;
        current.expiry_timestamp = updated.expiry_timestamp;
        current.scopes = updated.scopes;
        current.account.needs_reauth = updated.account.needs_reauth;
        current.account.reauth_reason = updated.account.reauth_reason;
        current.account.usage = updated.account.usage;
        current.account.plan_tier = updated.account.plan_tier;
        current.account.is_workspace_user = updated.account.is_workspace_user;
        store.save(&mut index, current)
    })
    .await?;
    result.map(|_| committed)
}

async fn refresh_usage(client: &reqwest::Client, record: &mut Record) -> Result<(), String> {
    if !access_fresh(record) {
        preflight(client, record).await?;
    }
    let mut snapshot =
        usage::fetch(client, record.access_token.as_deref().unwrap_or_default()).await;
    if snapshot.status == "auth_required" && record.refresh_token.is_some() {
        record.expiry_timestamp = None;
        preflight(client, record).await?;
        snapshot = usage::fetch(client, record.access_token.as_deref().unwrap_or_default()).await;
    }
    let outcome = if snapshot.status == "ok" {
        Ok(())
    } else {
        Err(snapshot
            .error_message
            .clone()
            .unwrap_or_else(|| "GEMINI_USAGE_FAILED".into()))
    };
    apply_usage(record, snapshot);
    outcome
}

pub(crate) async fn preflight(client: &reqwest::Client, record: &mut Record) -> Result<(), String> {
    if access_fresh(record) {
        return Ok(());
    }
    let token = record
        .refresh_token
        .as_deref()
        .ok_or("GEMINI_REFRESH_TOKEN_MISSING")?;
    let tokens = oauth::refresh(client, token).await?;
    if record.unverified_portable_token {
        let identity = oauth::resolve_identity(client, &tokens).await?;
        verify_portable_identity(record, identity)?;
    }
    apply_tokens(record, tokens);
    Ok(())
}

fn verify_portable_identity(record: &mut Record, identity: Identity) -> Result<(), String> {
    let verified = GeminiDesktopAccount {
        gaia_id: identity.gaia_id,
        email: identity.email,
        ..Default::default()
    };
    if !identity_unknown(&record.account) && !compatible_identity(&record.account, &verified) {
        return Err("GEMINI_OAUTH_ACCOUNT_MISMATCH".into());
    }
    record.account.email = verified.email;
    record.account.gaia_id = verified.gaia_id;
    record.unverified_portable_token = false;
    Ok(())
}

pub(super) fn apply_verified_portable_identity(
    index: &Index,
    current: &mut Record,
    updated: &Record,
) -> Result<(), String> {
    if !current.unverified_portable_token || updated.unverified_portable_token {
        return Ok(());
    }
    if index.accounts.values().any(|row| {
        row.view.id != current.account.id && compatible_identity(&row.view, &updated.account)
    }) {
        return Err("GEMINI_OAUTH_IDENTITY_ALREADY_EXISTS".into());
    }
    current.account.email = updated.account.email.clone();
    current.account.gaia_id = updated.account.gaia_id.clone();
    current.unverified_portable_token = false;
    Ok(())
}

pub(crate) fn same_credentials(left: &Record, right: &Record) -> bool {
    credentials_match(left, right)
        && left.account.user_alias == right.account.user_alias
        && left.local_auth_snapshot_b64 == right.local_auth_snapshot_b64
        && left.local_snapshot_origin == right.local_snapshot_origin
        && left.windows_web_session_captured_at == right.windows_web_session_captured_at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            root: folder.path().to_owned(),
        };
        (folder, store)
    }

    #[test]
    fn reauthorization_rejects_mismatched_identity() {
        let (_folder, store) = setup();
        let mut pending = Record::default();
        pending.account.email = Some("x@example.com".into());
        pending.account.pending_oauth = true;
        let account = store.upsert(pending, None).unwrap();
        let wrong = Identity {
            gaia_id: Some("new".into()),
            email: Some("wrong@example.com".into()),
            ..Default::default()
        };
        let tokens = OAuthTokens {
            access_token: "fixture Gemini access token".into(),
            refresh_token: Some("fixture Gemini refresh token".into()),
            id_token: None,
            expires_in: 3600,
            scope: None,
        };
        assert!(store
            .authorize(Some(&account.id), wrong, tokens, None)
            .is_err());
        assert!(store.summary(&account.id).unwrap().pending_oauth);
    }

    #[test]
    fn stores_encrypted_details_and_preserves_last_successful_usage_on_refresh_failure() {
        let (_folder, store) = setup();
        let mut record = Record {
            refresh_token: Some("private_fixture".into()),
            ..Default::default()
        };
        record.account.email = Some("Example@example.com".into());
        let mut snapshot = usage::new_snapshot("ok", None);
        snapshot.user_tier = Some("TIER2".into());
        apply_usage(&mut record, snapshot.clone());
        let account = store.upsert(record.clone(), None).unwrap();
        apply_usage(
            &mut record,
            usage::new_snapshot("error", Some("network fixture".into())),
        );
        record.account.email = Some("example@example.com".into());
        let updated = store.upsert(record, None).unwrap();
        assert_eq!(updated.id, account.id);
        assert_eq!(updated.usage, Some(snapshot));
        assert!(!fs::read_to_string(store.detail_path(&account.id).unwrap())
            .unwrap()
            .contains("private_fixture"));
        assert!(!fs::read_to_string(store.root.join(INDEX_FILE))
            .unwrap()
            .contains("private_fixture"));
    }

}
