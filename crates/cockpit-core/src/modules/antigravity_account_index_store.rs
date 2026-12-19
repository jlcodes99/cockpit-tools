//! Shared desktop and CLI account summaries. Credential files keep their own storage.
use super::legacy_json_input::{Input, ReadError};
use crate::models::account::{AccountIndex, AccountSummary};
use crate::models::codex::{CodexAccountIndex, CodexAccountSummary};
use fs2::FileExt;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, ErrorKind},
    marker::PhantomData,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) const LEGACY_FILE: &str = "accounts.json";
pub(super) const BATCH_ROWS: usize = 32;
pub(super) const BATCH_BYTES: u64 = 2 * 1024 * 1024;
pub(super) const BATCH_TIME: Duration = Duration::from_millis(25);
const LOCK_WAIT: Duration = Duration::from_millis(300);

pub(crate) type AccountIndexStore = IndexStore<AccountIndex>;

pub(crate) trait IndexDocument: serde::de::DeserializeOwned {
    const LEGACY_FILE: &'static str;
    const DATABASE: &'static str;
    const KEY: &'static str;
    const MIN_DETAIL_SCHEMA: u32 = 0;
    const CHECK_REVISION: bool = false;
    const IMPORT_EMPTY: bool = false;
    const RECOVER_DETAILS: bool = false;
    const DEFAULT_LEGACY_VERSION: Option<&'static str> = None;

    fn from_storage(state: State, rows: Vec<StoredSummary>) -> Result<Self, String>;
    fn storage_state(&self) -> State;
    fn storage_rows(&self) -> impl Iterator<Item = Result<StoredSummary, String>>;
    fn mark_legacy(&mut self) {}
    fn mark_saved(&self, _revision: Option<u64>) {}
    fn read_legacy_summary(input: &mut Input) -> Result<StoredSummary, ReadError> {
        input.value()
    }
}

#[derive(Clone)]
pub(crate) struct IndexStore<T> {
    root: PathBuf,
    old_root: Option<PathBuf>,
    legacy_override: Option<PathBuf>,
    document: PhantomData<T>,
}

pub(crate) enum IndexRead<T = AccountIndex> {
    Active(T),
    Legacy(T),
    Missing,
    InvalidLegacy(String),
}

#[derive(Clone, Copy)]
pub(crate) enum AccountSummaryMatch<'a> {
    Id(&'a str),
    Email(&'a str),
}

const NORMALIZED_EMAIL_INDEX: &str =
    "CREATE INDEX IF NOT EXISTS summary_by_normalized_email ON summaries(source,lower(trim(email)));";

fn summary_lookup_sql(index: &str, condition: &str) -> String {
    format!(
        "SELECT account_id,email,name,created_at,last_used,plan_type,
             subscription_active_until,provider_login,provider_user_id,NULL
         FROM summaries {index} WHERE source=?1 AND {condition} ORDER BY position"
    )
}

pub(crate) fn ensure_normalized_email_index(path: &Path) -> Result<bool, String> {
    use rusqlite::OpenFlags;
    if !path.try_exists().map_err(error)? {
        return Ok(true);
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(error)?;
    conn.busy_timeout(Duration::from_millis(10)).map_err(error)?;
    conn.execute_batch(NORMALIZED_EMAIL_INDEX).map_err(error)?;
    Ok(true)
}

#[derive(Default, Deserialize)]
pub(crate) struct StoredSummary {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    pub plan_type: Option<String>,
    pub subscription_active_until: Option<String>,
    pub provider_login: Option<String>,
    pub provider_user_id: Option<String>,
    pub payload: Option<String>,
    pub created_at: i64,
    pub last_used: i64,
}

fn summary_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredSummary> {
    Ok(StoredSummary {
        id: row.get(0)?,
        email: row.get(1)?,
        name: row.get(2)?,
        created_at: row.get(3)?,
        last_used: row.get(4)?,
        plan_type: row.get(5)?,
        subscription_active_until: row.get(6)?,
        provider_login: row.get(7)?,
        provider_user_id: row.get(8)?,
        payload: row.get(9)?,
    })
}

impl IndexDocument for AccountIndex {
    const LEGACY_FILE: &'static str = LEGACY_FILE;
    const DATABASE: &'static str = "antigravity_accounts.sqlite";
    const KEY: &'static str = "antigravity-account-index";

    fn from_storage(state: State, rows: Vec<StoredSummary>) -> Result<Self, String> {
        Ok(Self {
            version: state.version.ok_or("账号索引缺少版本")?,
            current_account_id: state.current_id,
            accounts: rows
                .into_iter()
                .map(|row| AccountSummary {
                    id: row.id,
                    email: row.email,
                    name: row.name,
                    created_at: row.created_at,
                    last_used: row.last_used,
                })
                .collect(),
        })
    }

    fn storage_state(&self) -> State {
        State {
            version: Some(self.version.clone()),
            current_id: self.current_account_id.clone(),
            ..State::default()
        }
    }

    fn storage_rows(&self) -> impl Iterator<Item = Result<StoredSummary, String>> {
        self.accounts.iter().map(|row| {
            Ok(StoredSummary {
                id: row.id.clone(),
                email: row.email.clone(),
                name: row.name.clone(),
                plan_type: None,
                subscription_active_until: None,
                created_at: row.created_at,
                last_used: row.last_used,
                ..StoredSummary::default()
            })
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    source: u8,
    stamp: Option<String>,
    offset: u64,
    position: usize,
    pub version: Option<String>,
    pub current_id: Option<String>,
    #[serde(default)]
    pub detail_schema: Option<u32>,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub identity_revision: u64,
    #[serde(default)]
    pub identity_maintenance_version: u32,
    #[serde(default)]
    identity_cursor: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retired_provider_detail: Option<provider_identity_store::RetiredProviderDetail>,
    #[serde(default)]
    pub detail_recovery_complete: bool,
    #[serde(default)]
    pub detail_recovery_requires_account: bool,
    in_accounts: bool,
    next_item: bool,
    saw_accounts: bool,
    #[serde(default)]
    saw_current_id: bool,
    complete: bool,
}

impl State {
    pub(crate) fn for_document(
        version: String,
        current_id: Option<String>,
        detail_schema: u32,
        revision: Option<u64>,
    ) -> Self {
        Self {
            version: Some(version),
            current_id,
            detail_schema: Some(detail_schema),
            revision,
            ..Self::default()
        }
    }
}

impl IndexStore<AccountIndex> {
    /// Returns None while the legacy index is still the source of truth.
    pub(crate) fn active_contains_account(&self, id: &str) -> Result<Option<bool>, String> {
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        if !state.complete {
            return Ok(None);
        }
        let exists = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM summaries WHERE source=?1 AND account_id=?2)",
            params![state.source, id],
            |row| row.get(0),
        ).map_err(error)?;
        tx.commit().map_err(error)?;
        Ok(Some(exists))
    }

    /// The caller holds the cross-process account index write lock.
    pub(crate) fn remove_active_account(&self, id: &str) -> Result<(), String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let mut state = read_state(&tx)?;
        if !state.complete {
            return Err("账号索引尚未完成迁移".into());
        }
        tx.execute(
            "DELETE FROM summaries WHERE source=?1 AND account_id=?2",
            params![state.source, id],
        ).map_err(error)?;
        if state.current_id.as_deref() == Some(id) {
            state.current_id = None;
            write_state(&tx, &state)?;
        }
        tx.commit().map_err(error)
    }
}

pub(crate) struct PendingLoginLookup {
    pub(crate) id: String,
    pub(crate) indexed: bool,
    email: String,
    source: u8,
    revision: u64,
    version: String,
    detail_schema: u32,
}

const PENDING_EMAIL_LOOKUP: &str =
    "SELECT account_id FROM summaries WHERE source=?1 AND lower(trim(email))=?2 LIMIT 2";

impl IndexStore<CodexAccountIndex> {
    // Check both directions in one snapshot, including possible ID collisions.
    fn pending_login_id(
        conn: &Connection,
        source: u8,
        email: &str,
        candidate_id: &str,
    ) -> Result<Option<String>, String> {
        let mut query = conn.prepare(PENDING_EMAIL_LOOKUP).map_err(error)?;
        let mut rows = query.query(params![source, email]).map_err(error)?;
        let existing: Option<String> = rows
            .next()
            .map_err(error)?
            .map(|row| row.get(0))
            .transpose()
            .map_err(error)?;
        if rows.next().map_err(error)?.is_some() {
            return Err("CODEX_PASTE_CONFLICT".into());
        }
        let matches: usize = conn
            .query_row(
                "SELECT count(*) FROM (
                    SELECT 1 FROM summaries WHERE source=?1 AND account_id=?2 LIMIT 2
                 )",
                params![source, existing.as_deref().unwrap_or(candidate_id)],
                |row| row.get(0),
            )
            .map_err(error)?;
        if matches != usize::from(existing.is_some()) {
            return Err("CODEX_PASTE_CONFLICT".into());
        }
        Ok(existing)
    }

    /// Return None until initialization and any detail migration have finished.
    /// Release the transaction before the caller accesses the detail file.
    pub(crate) fn lookup_pending_login(
        &self,
        email: &str,
        candidate_id: &str,
    ) -> Result<Option<PendingLoginLookup>, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(None);
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        let (Some(revision), Some(version), Some(detail_schema)) =
            (state.revision, state.version, state.detail_schema)
        else {
            return Ok(None);
        };
        if !state.complete || detail_schema < CodexAccountIndex::MIN_DETAIL_SCHEMA {
            return Ok(None);
        }
        // Older databases may predate this index. The paste command already
        // runs off the UI thread. CREATE IF NOT EXISTS is a no-op on new stores.
        tx.execute_batch(NORMALIZED_EMAIL_INDEX).map_err(error)?;
        let email = email.trim().to_ascii_lowercase();
        let existing = Self::pending_login_id(&tx, state.source, &email, candidate_id)?;
        tx.commit().map_err(error)?;
        Ok(Some(PendingLoginLookup {
            indexed: existing.is_some(),
            id: existing.unwrap_or_else(|| candidate_id.to_owned()),
            email,
            source: state.source,
            revision,
            version,
            detail_schema,
        }))
    }

    pub(crate) fn append_pending_login(
        &self,
        lookup: &PendingLoginLookup,
        summary: &CodexAccountSummary,
    ) -> Result<(), String> {
        if lookup.indexed
            || summary.id != lookup.id
            || !summary.email.trim().eq_ignore_ascii_case(&lookup.email)
        {
            return Err("CODEX_PASTE_CONFLICT".into());
        }
        if !self.database_path().try_exists().map_err(error)? {
            return Err("CODEX_PASTE_INDEX_CHANGED".into());
        }
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        // Current-account changes do not bump the revision. Preserve them and
        // all migration metadata by updating the latest state in place.
        let mut state = read_state(&tx)?;
        if !state.complete
            || state.source != lookup.source
            || state.revision != Some(lookup.revision)
            || state.version.as_ref() != Some(&lookup.version)
            || state.detail_schema != Some(lookup.detail_schema)
        {
            return Err("CODEX_PASTE_INDEX_CHANGED".into());
        }
        if Self::pending_login_id(&tx, state.source, &lookup.email, &lookup.id)?.is_some() {
            return Err("CODEX_PASTE_CONFLICT".into());
        }
        // State.position is a migration checkpoint. Deletions can leave gaps.
        let position: usize = tx
            .query_row(
                "SELECT coalesce(max(position) + 1, 0) FROM summaries WHERE source=?1",
                [state.source],
                |row| row.get(0),
            )
            .map_err(error)?;
        put_summary(
            &tx,
            state.source,
            position,
            &StoredSummary {
                id: summary.id.clone(),
                email: summary.email.clone(),
                plan_type: summary.plan_type.clone(),
                subscription_active_until: summary.subscription_active_until.clone(),
                created_at: summary.created_at,
                last_used: summary.last_used,
                ..StoredSummary::default()
            },
        )?;
        state.revision = Some(
            lookup
                .revision
                .checked_add(1)
                .ok_or("账号索引版本超出范围")?,
        );
        write_state(&tx, &state)?;
        tx.commit().map_err(error)
    }
}

impl<T: IndexDocument> IndexStore<T> {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self {
            root,
            old_root: None,
            legacy_override: None,
            document: PhantomData,
        }
    }

    pub(crate) fn with_old_root(mut self, path: PathBuf) -> Self {
        if self.root != path {
            self.old_root = Some(path);
        }
        self
    }

    pub(crate) fn with_legacy_path(mut self, path: &Path) -> Self {
        if path.file_name().is_some_and(|name| name != T::LEGACY_FILE) {
            self.legacy_override = Some(path.to_path_buf());
        }
        self
    }

    pub(crate) fn legacy_path(&self) -> PathBuf {
        self.legacy_override
            .clone()
            .unwrap_or_else(|| self.root.join(T::LEGACY_FILE))
    }

    pub(crate) fn database_path(&self) -> PathBuf {
        match &self.legacy_override {
            Some(path) => path.with_extension("sqlite"),
            None => self.root.join(T::DATABASE),
        }
    }

    pub(crate) fn has_legacy_source(&self) -> Result<bool, String> {
        for source in [1, 2] {
            if self.source_path(source).try_exists().map_err(error)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn active_path(&self) -> Result<PathBuf, String> {
        let path = self.database_path();
        if path.try_exists().map_err(error)? && read_state(&self.open()?)?.complete {
            return Ok(path);
        }
        Ok(self.legacy_path())
    }

    pub(crate) fn migration_key(&self) -> String {
        format!("{}:{}", T::KEY, self.legacy_path().display())
    }

    pub(crate) fn lock_writes(&self) -> Result<File, String> {
        self.lock_writes_with_wait(LOCK_WAIT)?
            .ok_or_else(|| "账号索引正在由另一个进程更新，请重试".into())
    }

    pub(crate) fn try_lock_writes(&self) -> Result<Option<File>, String> {
        self.lock_writes_with_wait(Duration::ZERO)
    }

    fn lock_writes_with_wait(&self, wait: Duration) -> Result<Option<File>, String> {
        let lock_path = if T::LEGACY_FILE == LEGACY_FILE {
            self.root.join("antigravity_account_index.lock")
        } else {
            self.database_path().with_extension("lock")
        };
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(error)?;
        let started = Instant::now();
        loop {
            match FileExt::try_lock_exclusive(&file) {
                Ok(()) => return Ok(Some(file)),
                Err(cause)
                    if cause.kind() == ErrorKind::WouldBlock
                        || cause.raw_os_error() == fs2::lock_contended_error().raw_os_error() =>
                {
                    if started.elapsed() >= wait {
                        return Ok(None);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(cause) => return Err(error(cause)),
            }
        }
    }

    fn source_path(&self, source: u8) -> PathBuf {
        let primary = match source {
            3 | 4 => self
                .old_root
                .as_deref()
                .unwrap_or(&self.root)
                .join(T::LEGACY_FILE),
            _ => self.legacy_path(),
        };
        if source == 2 || source == 4 {
            primary.with_extension("json.bak")
        } else {
            primary
        }
    }

    fn alternate_source(&self, source: u8) -> Result<Option<u8>, String> {
        let last = if self.old_root.is_some() { 4 } else { 2 };
        for candidate in source + 1..=last {
            if self.source_path(candidate).try_exists().map_err(error)? {
                return Ok(Some(candidate));
            }
        }
        Ok(None)
    }

    fn open(&self) -> Result<Connection, String> {
        let path = self.database_path();
        #[cfg(unix)]
        if !path.try_exists().map_err(error)? {
            use std::os::unix::fs::OpenOptionsExt;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(_) => {}
                Err(cause) if cause.kind() == ErrorKind::AlreadyExists => {}
                Err(cause) => return Err(error(cause)),
            }
        }
        let mut conn = Connection::open(path).map_err(error)?;
        conn.busy_timeout(Duration::from_millis(100))
            .map_err(error)?;
        let version: u32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(error)?;
        match version {
            4 => {}
            0..=3 => {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(error)?;
                let version: u32 = tx
                    .pragma_query_value(None, "user_version", |row| row.get(0))
                    .map_err(error)?;
                if version == 0 {
                    tx.execute_batch(
                        "CREATE TABLE IF NOT EXISTS summaries (
                            source INTEGER NOT NULL, position INTEGER NOT NULL,
                            account_id TEXT NOT NULL, email TEXT NOT NULL, name TEXT,
                            created_at INTEGER NOT NULL, last_used INTEGER NOT NULL,
                            plan_type TEXT, subscription_active_until TEXT,
                            provider_login TEXT, provider_user_id TEXT, payload TEXT,
                            PRIMARY KEY(source,position)
                         );
                         CREATE TABLE IF NOT EXISTS account_index_state (
                            singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                            state TEXT NOT NULL
                         );",
                    )
                    .map_err(error)?;
                    // A populated index needs its saved source and migration checkpoint.
                    let has_summaries: bool = tx
                        .query_row("SELECT EXISTS(SELECT 1 FROM summaries)", [], |row| {
                            row.get(0)
                        })
                        .map_err(error)?;
                    if has_summaries {
                        tx.query_row(
                            "SELECT 1 FROM account_index_state WHERE singleton=1",
                            [],
                            |_| Ok(()),
                        )
                        .map_err(error)?;
                    }
                    tx.execute_batch(
                        "CREATE INDEX IF NOT EXISTS summary_by_id ON summaries(source,account_id);",
                    )
                    .map_err(error)?;
                    tx.execute_batch(NORMALIZED_EMAIL_INDEX).map_err(error)?;
                } else if version == 1 {
                    tx.execute_batch(
                        "ALTER TABLE summaries ADD COLUMN plan_type TEXT;
                         ALTER TABLE summaries ADD COLUMN subscription_active_until TEXT;",
                    )
                    .map_err(error)?;
                }
                if version == 1 || version == 2 {
                    tx.execute_batch(
                        "ALTER TABLE summaries ADD COLUMN provider_login TEXT;
                         ALTER TABLE summaries ADD COLUMN provider_user_id TEXT;
                         ALTER TABLE summaries ADD COLUMN payload TEXT;",
                    )
                    .map_err(error)?;
                }
                if version < 3 {
                    if T::RECOVER_DETAILS {
                        tx.execute_batch(
                            "CREATE TABLE IF NOT EXISTS recovery_removals (account_id TEXT PRIMARY KEY);",
                        ).map_err(error)?;
                    }
                    tx.execute_batch(
                        "CREATE INDEX IF NOT EXISTS summary_by_email ON summaries(source,email);
                         CREATE INDEX IF NOT EXISTS summary_by_provider_login ON summaries(source,provider_login);
                         CREATE INDEX IF NOT EXISTS summary_by_provider_user ON summaries(source,provider_user_id);
                         PRAGMA user_version=3;",
                    ).map_err(error)?;
                }
                if version < 4 {
                    tx.execute_batch(
                        "CREATE INDEX IF NOT EXISTS summary_missing_identity ON summaries(source,position)
                         WHERE payload IS NOT NULL
                           AND json_extract(payload,'$.query_identity.version') IS NOT 1;
                         PRAGMA user_version=4;",
                    )
                    .map_err(error)?;
                }
                tx.commit().map_err(error)?;
            }
            _ => return Err("账号索引数据库版本不受支持".into()),
        }
        Ok(conn)
    }

    pub(crate) fn load(&self) -> Result<IndexRead<T>, String> {
        // Reads before cutover also work when the data directory cannot create
        // a database. Once a database exists, errors must not reveal stale JSON.
        if !self.database_path().try_exists().map_err(error)? {
            return self.read_legacy(&State::default());
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        if state.complete {
            let accounts = {
                let mut query = tx
                    .prepare(
                        "SELECT account_id,email,name,created_at,last_used,plan_type,subscription_active_until,
                            provider_login,provider_user_id,payload
                     FROM summaries WHERE source=?1 ORDER BY position",
                    )
                    .map_err(error)?;
                let rows = query
                    .query_map([state.source], summary_row)
                    .map_err(error)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(error)?
            };
            tx.commit().map_err(error)?;
            return T::from_storage(state, accounts).map(IndexRead::Active);
        }
        tx.commit().map_err(error)?;
        self.read_legacy(&state)
    }

    pub(crate) fn active_ids_by_provider_user(
        &self,
        user_id: &str,
    ) -> Result<Option<Vec<String>>, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(None);
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        if !state.complete {
            return Ok(None);
        }
        let mut query = tx
            .prepare("SELECT account_id FROM summaries WHERE source=?1 AND provider_user_id=?2")
            .map_err(error)?;
        let rows = query
            .query_map(params![state.source, user_id], |row| row.get(0))
            .map_err(error)?;
        rows.collect::<Result<Vec<_>, _>>().map(Some).map_err(error)
    }

    /// Read only summary columns for account identity. A legacy JSON document
    /// can still supply candidates while its SQLite migration is in progress.
    pub(crate) fn matching_summaries(
        &self,
        matcher: AccountSummaryMatch<'_>,
        schedule_email_index: impl FnOnce(PathBuf),
    ) -> Result<Vec<StoredSummary>, String> {
        if self.database_path().try_exists().map_err(error)? {
            let mut conn = self.open()?;
            let tx = conn.transaction().map_err(error)?;
            let state = read_state(&tx)?;
            if state.complete {
                let (index, condition, needle) = match &matcher {
                    AccountSummaryMatch::Id(id) => {
                        ("INDEXED BY summary_by_id", "account_id=?2", (*id).to_owned())
                    }
                    AccountSummaryMatch::Email(email) => {
                        let indexed = tx.query_row(
                            "SELECT EXISTS(SELECT 1 FROM sqlite_schema
                             WHERE type='index' AND name='summary_by_normalized_email')",
                            [],
                            |row| row.get::<_, bool>(0),
                        ).map_err(error)?;
                        if !indexed {
                            schedule_email_index(self.database_path());
                        }
                        let index = if indexed {
                            "INDEXED BY summary_by_normalized_email"
                        } else {
                            ""
                        };
                        (index, "lower(trim(email))=?2", email.trim().to_ascii_lowercase())
                    }
                };
                // The primary key provides position order, so without an index
                // hint SQLite may scan the complete source to avoid sorting
                // the small set of matches.
                let mut query = tx.prepare(&summary_lookup_sql(index, condition)).map_err(error)?;
                let rows = query.query_map(params![state.source, needle], summary_row).map_err(error)?;
                return rows.collect::<Result<_, _>>().map_err(error);
            }
        }
        match self.load()? {
            IndexRead::Active(index) | IndexRead::Legacy(index) => index
                .storage_rows()
                .filter(|row| row.as_ref().map_or(true, |row| match matcher {
                    AccountSummaryMatch::Id(id) => row.id == id,
                    AccountSummaryMatch::Email(email) => row.email.trim().eq_ignore_ascii_case(email.trim()),
                }))
                .collect(),
            IndexRead::Missing => Ok(Vec::new()),
            IndexRead::InvalidLegacy(error) => Err(error),
        }
    }

    pub(crate) fn active_revision(&self) -> Result<Option<u64>, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(None);
        }
        let state = read_state(&self.open()?)?;
        Ok(if state.complete { state.revision } else { None })
    }

    pub(crate) fn missing_identity_batch(
        &self,
        after: i64,
    ) -> Result<Option<(u64, u32, Vec<(i64, String)>)>, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(None);
        }
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        let Some(revision) = state.revision.filter(|_| state.complete) else {
            return Ok(None);
        };
        let mut query = tx
            .prepare(
                "SELECT position,account_id FROM summaries
             WHERE source=?1 AND payload IS NOT NULL
               AND json_extract(payload,'$.query_identity.version') IS NOT 1
             AND position>?2 ORDER BY position LIMIT ?3",
            )
            .map_err(error)?;
        let rows = query
            .query_map(params![state.source, after, BATCH_ROWS], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(error)?;
        let ids = rows.collect::<Result<Vec<_>, _>>().map_err(error)?;
        Ok(Some((revision, state.identity_maintenance_version, ids)))
    }

    pub(crate) fn commit_identity_batch(
        &self,
        revision: u64,
        rows: &[StoredSummary],
    ) -> Result<bool, String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let mut state = read_state(&tx)?;
        if !state.complete || state.revision != Some(revision) {
            return Ok(false);
        }
        {
            let mut position = tx
                .prepare(
                    "SELECT position FROM summaries WHERE source=?1 AND account_id=?2
                   AND json_extract(payload,'$.query_identity.version') IS NOT 1",
                )
                .map_err(error)?;
            for row in rows {
                let result = position
                    .query_row(params![state.source, row.id], |row| row.get(0))
                    .optional()
                    .map_err(error)?;
                if let Some(position) = result {
                    put_summary(&tx, state.source, position, row)?;
                }
            }
        }
        // Newly restored identities can reveal duplicates that the old pass
        // could not see, even when the legacy metadata claimed it was complete.
        state.identity_maintenance_version = 0;
        state.identity_cursor = 0;
        state.revision = Some(revision.checked_add(1).ok_or("账号索引版本超出范围")?);
        write_state(&tx, &state)?;
        tx.commit().map_err(error)?;
        Ok(true)
    }

    pub(crate) fn active_current(&self) -> Result<Option<Option<String>>, String> {
        let state = read_state(&self.open()?)?;
        Ok(state.complete.then_some(state.current_id))
    }

    pub(crate) fn replace(&self, index: &T) -> Result<(), String> {
        self.replace_with_removals(index, &[])
    }

    pub(crate) fn replace_with_removals(
        &self,
        index: &T,
        removed: &[String],
    ) -> Result<(), String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let before = read_state(&tx)?;
        let mut state = index.storage_state();
        if T::CHECK_REVISION {
            let freshly_empty = T::RECOVER_DETAILS
                && before.revision == Some(0)
                && before.source == 0
                && before.position == 0;
            if before.complete && !freshly_empty && state.revision != before.revision {
                return Err("账号索引已更新，请重试".into());
            }
            state.revision = Some(
                before
                    .revision
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("账号索引版本超出范围")?,
            );
        }
        if state.identity_revision == before.identity_revision && before.source == 0 {
            state.identity_cursor = before.identity_cursor;
        }
        state.retired_provider_detail = before.retired_provider_detail.clone();
        state.detail_recovery_complete = before.detail_recovery_complete;
        state.detail_recovery_requires_account = before.detail_recovery_requires_account;
        if T::RECOVER_DETAILS && !state.detail_recovery_complete {
            let mut query = tx
                .prepare("INSERT OR IGNORE INTO recovery_removals(account_id) VALUES(?1)")
                .map_err(error)?;
            for id in removed {
                query.execute([id]).map_err(error)?;
            }
        }
        tx.execute("DELETE FROM summaries WHERE source<>0", [])
            .map_err(error)?;
        let mut count = 0;
        for summary in index.storage_rows() {
            put_summary(&tx, 0, count, &summary?)?;
            count += 1;
        }
        tx.execute(
            "DELETE FROM summaries WHERE source=0 AND position>=?1",
            [count],
        )
        .map_err(error)?;
        state.complete = true;
        write_state(&tx, &state)?;
        tx.commit().map_err(error)?;
        index.mark_saved(state.revision);
        Ok(())
    }

    pub(crate) fn detail_recovery_complete(&self) -> Result<bool, String> {
        if !self.database_path().try_exists().map_err(error)? {
            return Ok(false);
        }
        let state = read_state(&self.open()?)?;
        Ok(state.complete && state.detail_recovery_complete)
    }

    pub(crate) fn missing_recovery_ids(&self, ids: &[String]) -> Result<Vec<String>, String> {
        let mut conn = self.open()?;
        let tx = conn.transaction().map_err(error)?;
        let state = read_state(&tx)?;
        if !state.complete || state.detail_recovery_complete {
            return Ok(Vec::new());
        }
        let mut query = tx.prepare(RECOVERABLE_ID).map_err(error)?;
        let mut missing = Vec::new();
        for id in ids {
            if query
                .query_row(params![state.source, id], |row| row.get(0))
                .map_err(error)?
            {
                missing.push(id.clone());
            }
        }
        Ok(missing)
    }

    pub(crate) fn recover_details_batch(
        &self,
        rows: &[StoredSummary],
        finished: bool,
    ) -> Result<(), String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let mut state = read_state(&tx)?;
        if !state.complete || state.detail_recovery_complete {
            return Ok(());
        }
        let mut position: usize = tx
            .query_row(
                "SELECT COALESCE(MAX(position)+1,0) FROM summaries WHERE source=?1",
                [state.source],
                |row| row.get(0),
            )
            .map_err(error)?;
        let start = position;
        {
            let mut query = tx.prepare(RECOVERABLE_ID).map_err(error)?;
            for summary in rows {
                if query
                    .query_row(params![state.source, summary.id], |row| row.get(0))
                    .map_err(error)?
                {
                    put_summary(&tx, state.source, position, summary)?;
                    position += 1;
                }
            }
        }
        if finished && state.detail_recovery_requires_account && position == 0 {
            let removed: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM recovery_removals)",
                    [],
                    |row| row.get(0),
                )
                .map_err(error)?;
            if !removed {
                return Err("旧 Cursor 索引损坏，未找到可恢复的账号详情".into());
            }
        }
        if finished || start != position {
            state.detail_recovery_complete = finished;
            if finished {
                state.detail_recovery_requires_account = false;
            }
            state.revision = Some(
                state
                    .revision
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("账号索引版本超出范围")?,
            );
            write_state(&tx, &state)?;
            if finished {
                tx.execute("DELETE FROM recovery_removals", [])
                    .map_err(error)?;
            }
        }
        tx.commit().map_err(error)
    }

    /// The caller holds the cross-process write lock. Before cutover the
    /// normal snapshot writer is used so the old reference cannot win later.
    pub(crate) fn set_active_current(&self, id: &str) -> Result<bool, String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let mut state = read_state(&tx)?;
        if !state.complete {
            return Ok(false);
        }
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM summaries WHERE source=?1 AND account_id=?2)",
                params![state.source, id],
                |row| row.get(0),
            )
            .map_err(error)?;
        if !exists {
            return Err(format!("找不到账号 ID: {id}"));
        }
        state.current_id = Some(id.to_string());
        write_state(&tx, &state)?;
        tx.commit().map_err(error)?;
        Ok(true)
    }

    fn read_legacy(&self, state: &State) -> Result<IndexRead<T>, String> {
        let first = state.source.max(1);
        let last = if self.old_root.is_some() { 4 } else { 2 };
        let mut invalid = None;
        for source in first..=last {
            match read_document::<T>(&self.source_path(source)) {
                Ok(Some(mut index)) => {
                    index.mark_legacy();
                    return Ok(IndexRead::Legacy(index));
                }
                Ok(None) => {}
                Err(LegacyFailure::Format(cause)) => {
                    invalid.get_or_insert(cause);
                }
                Err(LegacyFailure::Io(cause)) => return Err(error(cause)),
            }
        }
        if let Some(cause) = invalid {
            Ok(IndexRead::InvalidLegacy(cause))
        } else if state.stamp.is_some() || first > 1 {
            Err("迁移期间旧账号索引不可用".into())
        } else {
            Ok(IndexRead::Missing)
        }
    }

    pub(crate) fn migrate_batch(&self) -> Result<bool, String> {
        self.migrate_with_detail_fallback(false)
    }

    pub(crate) fn migrate_with_detail_fallback(&self, has_details: bool) -> Result<bool, String> {
        let mut conn = self.open()?;
        let before = read_state(&conn)?;
        if before.complete {
            return Ok(true);
        }
        let mut next = before.clone();
        if next.source == 0 {
            next.source = 1;
        }
        let mut rows = Vec::new();
        match File::open(self.source_path(next.source)) {
            Ok(file) => {
                let metadata = file.metadata().map_err(error)?;
                let stamp = format!(
                    "{}:{:?}",
                    metadata.len(),
                    metadata.modified().map_err(error)?
                );
                if next.stamp.as_ref().is_some_and(|saved| saved != &stamp) {
                    return Err("迁移期间旧账号索引发生变化".into());
                }
                next.stamp = Some(stamp);
                let mut input = Input::new(file, next.offset, BATCH_BYTES).map_err(error)?;
                match read_batch::<T>(&mut input, &mut next) {
                    Ok(batch) => {
                        rows = batch;
                        if next.complete && !next.saw_accounts {
                            if let Some(source) = self.alternate_source(next.source)? {
                                next = State {
                                    source,
                                    ..State::default()
                                };
                            }
                        }
                    }
                    Err(ReadError::Format) => match self.alternate_source(next.source)? {
                        Some(source) => {
                            next = State {
                                source,
                                ..State::default()
                            }
                        }
                        None if T::RECOVER_DETAILS && has_details => {
                            next = empty_recovery_state::<T>();
                            next.detail_recovery_requires_account = true;
                        }
                        None => return Err(legacy_error(ReadError::Format)),
                    },
                    Err(cause) => return Err(legacy_error(cause)),
                }
            }
            Err(cause) if cause.kind() == ErrorKind::NotFound && next.stamp.is_none() => {
                match self.alternate_source(next.source)? {
                    Some(source) => {
                        next = State {
                            source,
                            ..State::default()
                        }
                    }
                    None if T::RECOVER_DETAILS => next = empty_recovery_state::<T>(),
                    None => return Ok(true),
                }
            }
            Err(cause) => return Err(error(cause)),
        }
        if T::RECOVER_DETAILS && next.complete && !next.saw_accounts {
            next = empty_recovery_state::<T>();
        }
        // Empty and older legacy indexes retain the existing repair-from-details behavior.
        if next.complete
            && ((!next.saw_accounts || (!T::IMPORT_EMPTY && next.position + rows.len() == 0))
                || next.detail_schema.unwrap_or(0) < T::MIN_DETAIL_SCHEMA)
        {
            return Ok(true);
        }
        if next.complete && T::CHECK_REVISION {
            next.revision = Some(0);
        }

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        if read_state(&tx)? != before {
            return Ok(false);
        }
        if T::RECOVER_DETAILS && next.complete && next.source == 0 {
            tx.execute("DELETE FROM summaries", []).map_err(error)?;
        }
        for summary in rows {
            put_summary(&tx, next.source, next.position, &summary)?;
            next.position += 1;
        }
        write_state(&tx, &next)?;
        tx.commit().map_err(error)?;
        Ok(next.complete)
    }
}

const RECOVERABLE_ID: &str =
    "SELECT NOT EXISTS(SELECT 1 FROM summaries WHERE source=?1 AND account_id=?2)
     AND NOT EXISTS(SELECT 1 FROM recovery_removals WHERE account_id=?2)";

fn empty_recovery_state<T: IndexDocument>() -> State {
    State {
        complete: true,
        saw_accounts: true,
        version: T::DEFAULT_LEGACY_VERSION.map(str::to_owned),
        ..State::default()
    }
}

enum LegacyFailure {
    Format(String),
    Io(std::io::Error),
}

fn read_document<T: IndexDocument>(path: &Path) -> Result<Option<T>, LegacyFailure> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(cause) if cause.kind() == ErrorKind::NotFound => return Ok(None),
        Err(cause) => return Err(LegacyFailure::Io(cause)),
    };
    let mut input = BufReader::new(file);
    loop {
        let buffer = input.fill_buf().map_err(LegacyFailure::Io)?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let spaces = buffer
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count();
        let has_content = spaces < buffer.len();
        input.consume(spaces);
        if has_content {
            break;
        }
    }
    serde_json::from_reader(input).map(Some).map_err(|cause| {
        if cause.is_io() {
            LegacyFailure::Io(std::io::Error::new(
                cause.io_error_kind().unwrap_or(ErrorKind::Other),
                cause,
            ))
        } else {
            LegacyFailure::Format(cause.to_string())
        }
    })
}

#[path = "provider_identity_store.rs"]
mod provider_identity_store;

fn read_state(conn: &Connection) -> Result<State, String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT state FROM account_index_state WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(error)?;
    value
        .map(|value| serde_json::from_str(&value).map_err(error))
        .transpose()
        .map(Option::unwrap_or_default)
}

fn write_state(conn: &Connection, state: &State) -> Result<(), String> {
    conn.execute(
        "INSERT INTO account_index_state(singleton,state) VALUES(1,?1)
         ON CONFLICT(singleton) DO UPDATE SET state=excluded.state",
        [serde_json::to_string(state).map_err(error)?],
    )
    .map_err(error)?;
    Ok(())
}

fn put_summary(
    conn: &Connection,
    source: u8,
    position: usize,
    summary: &StoredSummary,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO summaries(source,position,account_id,email,name,created_at,last_used,plan_type,subscription_active_until,provider_login,provider_user_id,payload)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
         ON CONFLICT(source,position) DO UPDATE SET
            account_id=excluded.account_id,email=excluded.email,name=excluded.name,
            created_at=excluded.created_at,last_used=excluded.last_used,plan_type=excluded.plan_type,
            subscription_active_until=excluded.subscription_active_until,
            provider_login=excluded.provider_login,provider_user_id=excluded.provider_user_id,payload=excluded.payload
         WHERE summaries.account_id IS NOT excluded.account_id OR summaries.email IS NOT excluded.email
            OR summaries.name IS NOT excluded.name OR summaries.created_at IS NOT excluded.created_at
            OR summaries.last_used IS NOT excluded.last_used OR summaries.plan_type IS NOT excluded.plan_type
            OR summaries.subscription_active_until IS NOT excluded.subscription_active_until
            OR summaries.provider_login IS NOT excluded.provider_login
            OR summaries.provider_user_id IS NOT excluded.provider_user_id OR summaries.payload IS NOT excluded.payload",
        params![
            source,
            position,
            summary.id,
            summary.email,
            summary.name,
            summary.created_at,
            summary.last_used,
            summary.plan_type,
            summary.subscription_active_until,
            summary.provider_login,
            summary.provider_user_id,
            summary.payload
        ],
    )
    .map_err(error)?;
    Ok(())
}

fn read_batch<T: IndexDocument>(
    input: &mut Input,
    state: &mut State,
) -> Result<Vec<StoredSummary>, ReadError> {
    let start = state.offset;
    let started = Instant::now();
    let mut rows = Vec::new();
    if start == 0 {
        if input.peek()?.is_none() {
            state.complete = true;
            return Ok(rows);
        }
        input.expect(b'{')?;
    }
    loop {
        match read_item::<T>(input, state) {
            Ok(Some(summary)) => rows.push(summary),
            Ok(None) => {}
            Err(ReadError::Budget) if state.offset > start => break,
            Err(cause) => return Err(cause),
        }
        state.offset = input.offset;
        if state.complete
            || rows.len() >= BATCH_ROWS
            || input.budget == 0
            || started.elapsed() >= BATCH_TIME
        {
            break;
        }
    }
    Ok(rows)
}

fn read_item<T: IndexDocument>(
    input: &mut Input,
    state: &mut State,
) -> Result<Option<StoredSummary>, ReadError> {
    if input.peek()? == Some(if state.in_accounts { b']' } else { b'}' }) {
        input.take()?;
        if state.in_accounts {
            state.in_accounts = false;
            state.next_item = true;
        } else {
            if state.version.is_none() {
                state.version = T::DEFAULT_LEGACY_VERSION.map(str::to_owned);
            }
            if input.peek()?.is_some() || !state.saw_accounts || state.version.is_none() {
                return Err(ReadError::Format);
            }
            state.complete = true;
        }
        return Ok(None);
    }
    if state.next_item {
        input.expect(b',')?;
    }
    if state.in_accounts {
        let row = T::read_legacy_summary(input)?;
        state.next_item = true;
        return Ok(Some(row));
    }
    let key = input.value::<String>()?;
    input.expect(b':')?;
    match key.as_str() {
        "accounts" if !state.saw_accounts => {
            input.expect(b'[')?;
            state.saw_accounts = true;
            state.in_accounts = true;
            state.next_item = false;
            return Ok(None);
        }
        "accounts" => return Err(ReadError::Format),
        "version" if state.version.is_none() => state.version = Some(input.value()?),
        "current_account_id" if !state.saw_current_id => {
            state.current_id = input.value()?;
            state.saw_current_id = true;
        }
        "detail_schema_version" if state.detail_schema.is_none() => {
            state.detail_schema = Some(input.value()?)
        }
        "identity_revision" => state.identity_revision = input.value()?,
        "identity_maintenance_version" => state.identity_maintenance_version = input.value()?,
        "version" | "current_account_id" | "detail_schema_version" => {
            return Err(ReadError::Format)
        }
        _ => {
            input.value::<serde::de::IgnoredAny>()?;
        }
    }
    state.next_item = true;
    Ok(None)
}

fn error(cause: impl std::fmt::Display) -> String {
    format!("读写账号索引失败: {cause}")
}
fn legacy_error(cause: ReadError) -> String {
    match cause {
        ReadError::Budget => "旧账号索引单项超出迁移预算，原文件已保留".into(),
        ReadError::Format => "旧账号索引格式无效，原文件已保留".into(),
        ReadError::Io(cause) => error(cause),
    }
}

#[cfg(test)]
mod account_summary_lookup_tests {
    use super::*;

    #[test]
    fn email_lookup_uses_index_and_preserves_ambiguity_during_upgrade() {
        let root = tempfile::tempdir().unwrap();
        let store = AccountIndexStore::new(root.path().to_owned());
        let index: AccountIndex = serde_json::from_value(serde_json::json!({
            "version": "1.0",
            "accounts": [
                {"id": "a", "email": "account@example.invalid", "created_at": 1, "last_used": 2},
                {"id": "b", "email": "Account@example.invalid", "created_at": 1, "last_used": 2},
                {"id": "other", "email": "other@example.invalid", "created_at": 1, "last_used": 2}
            ]
        })).unwrap();
        store.replace(&index).unwrap();
        let conn = store.open().unwrap();
        conn.execute_batch("DROP INDEX summary_by_normalized_email").unwrap();

        let mut pending = None;
        let matcher = AccountSummaryMatch::Email(" ACCOUNT@example.invalid ");
        let ids = |rows: Vec<StoredSummary>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(
            ids(store.matching_summaries(matcher, |path| pending = Some(path)).unwrap()),
            ["a", "b"]
        );
        assert_eq!(pending.as_deref(), Some(store.database_path().as_path()));
        ensure_normalized_email_index(&pending.unwrap()).unwrap();
        assert_eq!(
            ids(store.matching_summaries(matcher, |_| panic!("index is ready")).unwrap()),
            ["a", "b"]
        );
        let sql = summary_lookup_sql(
            "INDEXED BY summary_by_normalized_email", "lower(trim(email))=?2",
        );
        let plan: String = conn.query_row(
            &format!("EXPLAIN QUERY PLAN {sql}"),
            params![0, "account@example.invalid"],
            |row| row.get(3),
        ).unwrap();
        assert!(plan.contains("summary_by_normalized_email"), "{plan}");
        assert_eq!(
            ids(store.matching_summaries(AccountSummaryMatch::Id("b"), |_| panic!("not email")).unwrap()),
            ["b"]
        );
        let version: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap();
        assert_eq!(version, 4);
    }
}

#[cfg(test)]
mod pending_login_index_tests {
    use super::*;

    type Store = IndexStore<CodexAccountIndex>;

    fn summary(id: &str, email: &str) -> CodexAccountSummary {
        CodexAccountSummary {
            id: id.into(),
            email: email.into(),
            plan_type: Some("test".into()),
            subscription_active_until: Some("2030-01-01".into()),
            created_at: 1,
            last_used: 2,
        }
    }

    fn fixture(accounts: Vec<CodexAccountSummary>) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_owned());
        let mut index = CodexAccountIndex::new();
        index.accounts = accounts;
        store.replace(&index).unwrap();
        (dir, store)
    }

    fn lookup(store: &Store, row: &CodexAccountSummary) -> PendingLoginLookup {
        store
            .lookup_pending_login(&row.email, &row.id)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn defers_to_initialization_without_creating_or_cutting_over_a_database() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_owned());
        let check = || {
            assert!(store
                .lookup_pending_login("a@example.invalid", "a")
                .unwrap()
                .is_none())
        };
        check();
        assert!(!store.database_path().exists());
        let conn = store.open().unwrap();
        let mut state = State::for_document("1.0".into(), None, 2, Some(0));
        write_state(&conn, &state).unwrap();
        check();
        state.complete = true;
        state.detail_schema = Some(1);
        write_state(&conn, &state).unwrap();
        check();
        state.detail_schema = Some(2);
        state.revision = None;
        write_state(&conn, &state).unwrap();
        check();
        assert_eq!(read_state(&conn).unwrap(), state);
    }

    #[test]
    fn rejects_ambiguous_emails_duplicate_ids_and_occupied_candidates_even_before_upgrade() {
        let (_dir, store) = fixture(vec![
            summary("a", "one@example.invalid"),
            summary("b", " ONE@example.invalid "),
            summary("c", "two@example.invalid"),
            summary("c", "three@example.invalid"),
            summary("old", "Four@example.invalid"),
        ]);
        let conn = store.open().unwrap();
        let plan: String = conn
            .query_row(
                &format!("EXPLAIN QUERY PLAN {PENDING_EMAIL_LOOKUP}"),
                params![0, "one@example.invalid"],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("summary_by_normalized_email"), "{plan}");
        for _ in 0..2 {
            for (email, candidate) in [
                ("one@example.invalid", "new"),
                ("two@example.invalid", "new"),
                ("other@example.invalid", "a"),
            ] {
                assert_eq!(
                    store
                        .lookup_pending_login(email, candidate)
                        .err()
                        .as_deref(),
                    Some("CODEX_PASTE_CONFLICT")
                );
            }
            let row = summary("new", " FOUR@example.invalid ");
            let found = lookup(&store, &row);
            assert!(found.indexed);
            assert_eq!(found.id, "old");
            assert!(conn
                .prepare("SELECT 1 FROM summaries INDEXED BY summary_by_normalized_email")
                .is_ok());
            assert_eq!(
                store
                    .append_pending_login(&found, &summary("old", &row.email))
                    .err()
                    .as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
            conn.execute_batch("DROP INDEX IF EXISTS summary_by_normalized_email")
                .unwrap();
        }
    }

    #[test]
    fn appends_after_gaps_preserving_active_source_selection_and_migration_state() {
        let (_dir, store) = fixture(vec![summary("a", "a@example.invalid")]);
        let conn = store.open().unwrap();
        let mut state = read_state(&conn).unwrap();
        state.source = 2;
        state.position = 3;
        state.revision = Some(0);
        write_state(&conn, &state).unwrap();
        conn.execute_batch(
            "UPDATE summaries SET source=2,position=8;
             INSERT INTO summaries(source,position,account_id,email,created_at,last_used)
                 VALUES(0,0,'b','b@example.invalid',0,0);
             CREATE TRIGGER no_updates BEFORE UPDATE ON summaries
                 BEGIN SELECT RAISE(ABORT,'unexpected update'); END;
             CREATE TRIGGER no_deletes BEFORE DELETE ON summaries
                 BEGIN SELECT RAISE(ABORT,'unexpected delete'); END;",
        )
        .unwrap();
        let row = summary("b", "B@example.invalid");
        let pending = lookup(&store, &row);
        assert!(!pending.indexed);
        assert!(store.set_active_current("a").unwrap());
        store.append_pending_login(&pending, &row).unwrap();
        state.current_id = Some("a".into());
        state.revision = Some(1);
        assert_eq!(read_state(&conn).unwrap(), state);
        let position: usize = conn
            .query_row(
                "SELECT position FROM summaries WHERE source=2 AND account_id='b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(position, 9);
        let IndexRead::Active(index) = store.load().unwrap() else {
            panic!()
        };
        assert_eq!(index.accounts.len(), 2);
        assert_eq!(index.accounts[0].id, "a");
        assert_eq!(
            serde_json::to_value(&index.accounts[1]).unwrap(),
            serde_json::to_value(row).unwrap()
        );
    }

    #[test]
    fn stale_lookups_require_retry_and_mismatched_rows_cannot_commit() {
        let (_dir, store) = fixture(vec![]);
        let a = summary("a", "a@example.invalid");
        let b = summary("b", "b@example.invalid");
        let first = lookup(&store, &a);
        let stale = lookup(&store, &b);
        for wrong in [summary("b", &a.email), summary("a", &b.email)] {
            assert_eq!(
                store.append_pending_login(&first, &wrong).err().as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
        }
        store.append_pending_login(&first, &a).unwrap();
        assert_eq!(
            store.append_pending_login(&stale, &b).err().as_deref(),
            Some("CODEX_PASTE_INDEX_CHANGED")
        );
        store.append_pending_login(&lookup(&store, &b), &b).unwrap();
        assert!(lookup(&store, &a).indexed);
        assert!(lookup(&store, &b).indexed);
    }

    #[test]
    fn rechecks_uniqueness_and_rolls_back_if_state_write_fails() {
        let (_dir, store) = fixture(vec![]);
        let conn = store.open().unwrap();
        let before = read_state(&conn).unwrap();
        let row = summary("a", "a@example.invalid");
        let pending = lookup(&store, &row);
        for (id, email) in [("a", "other@example.invalid"), ("b", "A@example.invalid")] {
            conn.execute(
                "INSERT INTO summaries(source,position,account_id,email,created_at,last_used)
                    VALUES(0,0,?1,?2,0,0)",
                params![id, email],
            )
            .unwrap();
            assert_eq!(
                store.append_pending_login(&pending, &row).err().as_deref(),
                Some("CODEX_PASTE_CONFLICT")
            );
            conn.execute("DELETE FROM summaries", []).unwrap();
        }
        conn.execute_batch(
            "CREATE TRIGGER reject_state BEFORE UPDATE ON account_index_state
                BEGIN SELECT RAISE(ABORT,'state write failed'); END;",
        )
        .unwrap();
        assert!(store.append_pending_login(&pending, &row).is_err());
        assert!(!lookup(&store, &row).indexed);
        assert_eq!(read_state(&conn).unwrap(), before);
    }
}
