use super::antigravity_account_index_store::{IndexDocument, IndexStore, State, StoredSummary};
use crate::models::codex::{CodexAccountIndex, CodexAccountSummary};
use std::path::{Path, PathBuf};

pub(crate) type CodexIndexStore = IndexStore<CodexAccountIndex>;

// Pre-unified installations had one production directory. A dev or explicitly
// selected store has no ownership of it, including its backup index.
pub(crate) fn legacy_root() -> Result<Option<PathBuf>, String> {
    use super::data_paths;
    if data_paths::is_dev_profile()
        || data_paths::active_custom_data_dir()?.is_some()
        || std::env::var_os("COCKPIT_TOOLS_TEST_DATA_DIR").is_some()
        || std::env::var_os("COCKPIT_TEST_DATA_DIR").is_some()
    {
        return Ok(None);
    }
    Ok(dirs::data_local_dir().map(|dir| dir.join("com.antigravity.cockpit-tools")))
}

pub(crate) fn open(root: PathBuf) -> Result<CodexIndexStore, String> {
    let store = CodexIndexStore::new(root);
    Ok(match legacy_root()? {
        Some(old) => store.with_old_root(old),
        None => store,
    })
}

pub(crate) const LEGACY_COMPLETE: &str = "codex-legacy-details-v1.complete";

/// The original file is a read-only upgrade input. Saves only target the new
/// store. A tombstone (including a restored generation) retires the old copy.
pub(crate) fn legacy_detail(primary: &Path) -> Result<Option<PathBuf>, String> {
    let Some(old) = legacy_root()? else {
        return Ok(None);
    };
    let Some((name, root)) = primary
        .file_name()
        .zip(primary.parent().and_then(Path::parent))
    else {
        return Ok(None);
    };
    if root != super::data_paths::resolve_data_dir()?
        || root
            .join(LEGACY_COMPLETE)
            .try_exists()
            .map_err(|e| e.to_string())?
        || root
            .join("codex_account_tombstones")
            .join(name)
            .try_exists()
            .map_err(|e| e.to_string())?
    {
        return Ok(None);
    }
    let source = old.join("codex_accounts").join(name);
    Ok(source
        .try_exists()
        .map_err(|e| e.to_string())?
        .then_some(source))
}

/// Only a missing or damaged index needs discovery. Existing account IDs
/// always resolve through the current directory before the legacy source.
pub(crate) fn repair_ids(dir: &Path) -> Result<Vec<String>, String> {
    let mut ids = super::account_index_repair::collect_account_file_ids(dir)?;
    if dir
        .parent()
        .is_some_and(|parent| parent.join(LEGACY_COMPLETE).exists())
    {
        return Ok(ids);
    }
    if let Some(root) = legacy_root()? {
        let old = root.join("codex_accounts");
        if old != dir && old.try_exists().map_err(|e| e.to_string())? {
            ids.extend(super::account_index_repair::collect_account_file_ids(&old)?);
            ids.sort_unstable();
            ids.dedup();
        }
    }
    Ok(ids)
}

pub(crate) fn read_legacy(primary: &Path) -> Result<Option<serde_json::Value>, String> {
    let Some(source) = legacy_detail(primary)? else {
        return Ok(None);
    };
    let root = source
        .parent()
        .and_then(Path::parent)
        .ok_or("CODEX_INVALID_ACCOUNT_ROOT")?;
    let value: serde_json::Value = super::secure_account_storage::read_at(root, &source)?;
    if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
        if Some(id) != primary.file_stem().and_then(|s| s.to_str()) {
            return Err("CODEX_ACCOUNT_ID_MISMATCH".into());
        }
    }
    Ok(Some(value))
}

impl IndexDocument for CodexAccountIndex {
    const LEGACY_FILE: &'static str = "codex_accounts.json";
    const DATABASE: &'static str = "codex_accounts.sqlite";
    const KEY: &'static str = "codex-account-index";
    const MIN_DETAIL_SCHEMA: u32 = 2;
    const CHECK_REVISION: bool = true;

    fn from_storage(state: State, rows: Vec<StoredSummary>) -> Result<Self, String> {
        Ok(Self {
            version: state.version.ok_or("Codex 账号索引缺少版本")?,
            detail_schema_version: state.detail_schema.unwrap_or_default(),
            current_account_id: state.current_id,
            storage_revision: state.revision,
            accounts: rows
                .into_iter()
                .map(|row| CodexAccountSummary {
                    id: row.id,
                    email: row.email,
                    plan_type: row.plan_type,
                    subscription_active_until: row.subscription_active_until,
                    created_at: row.created_at,
                    last_used: row.last_used,
                })
                .collect(),
        })
    }

    fn storage_state(&self) -> State {
        State::for_document(
            self.version.clone(),
            self.current_account_id.clone(),
            self.detail_schema_version,
            self.storage_revision,
        )
    }

    fn storage_rows(&self) -> impl Iterator<Item = Result<StoredSummary, String>> {
        self.accounts.iter().map(|row| {
            Ok(StoredSummary {
                id: row.id.clone(),
                email: row.email.clone(),
                name: None,
                plan_type: row.plan_type.clone(),
                subscription_active_until: row.subscription_active_until.clone(),
                created_at: row.created_at,
                last_used: row.last_used,
                ..StoredSummary::default()
            })
        })
    }

    fn mark_legacy(&mut self) {
        self.storage_revision = Some(0);
    }
}

pub(crate) fn deleted(root: &Path, id: &str) -> Result<bool, String> {
    let marker = root
        .join("codex_account_tombstones")
        .join(format!("{id}.json"));
    match std::fs::read(marker) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|e| e.to_string())?["deleted"]
            .as_bool()
            .ok_or_else(|| "CODEX_INVALID_TOMBSTONE".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
