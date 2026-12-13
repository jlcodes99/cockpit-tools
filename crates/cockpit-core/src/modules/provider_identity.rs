//! WorkBuddy, CodeBuddy and MiniMax share UID/email matching. The store path is
//! part of the identity boundary (in particular CodeBuddy CN has its own DB).
use super::{
    account_query_identity::{IdentitySummary, QueryIdentity},
    antigravity_account_index_store::{IndexDocument, IndexStore},
};
use std::{fs::File, path::Path};

// Binding metadata and account summaries live in different stores. Allow
// concurrent foreground writers, but exclude retirement through its commit.
fn binding_file(root: &Path, platform: &str) -> Result<File, String> {
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(format!(".{platform}-bindings.lock")))
        .map_err(|error| error.to_string())
}

pub(crate) fn binding_writes<'a>(
    root: &Path,
    platforms: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<File>, String> {
    let mut locks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for platform in platforms {
        if !matches!(platform, "codebuddy" | "codebuddy_cn" | "workbuddy" | "minimaxcode")
            || !seen.insert(platform)
        {
            continue;
        }
        let file = binding_file(root, platform)?;
        fs2::FileExt::try_lock_shared(&file).map_err(|error| {
            if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
                "账号正在合并，请稍后重试绑定".to_owned()
            } else {
                error.to_string()
            }
        })?;
        locks.push(file);
    }
    Ok(locks)
}

pub(crate) fn try_retirement(root: &Path, platform: &str) -> Result<Option<File>, String> {
    let file = binding_file(root, platform)?;
    match fs2::FileExt::try_lock_exclusive(&file) {
        Ok(()) => Ok(Some(file)),
        Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) struct Merged {
    pub updated: super::antigravity_account_index_store::StoredSummary,
    pub primary_change: Option<(std::path::PathBuf, [u8; 32], String)>,
    pub removed: String,
    pub path: std::path::PathBuf,
    pub hash: [u8; 32],
    pub _locks: [std::fs::File; 2],
}

pub(crate) fn identity(
    platform: &str,
    uid: Option<&str>,
    email: &str,
    scope: Option<&str>,
) -> QueryIdentity {
    QueryIdentity {
        version: 1,
        platform: platform.to_owned(),
        tenant: scope
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        subject: uid
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase),
        email: email.contains('@').then(|| email.trim().to_lowercase()),
        credential_digest: None,
    }
}

/// Token-only imports have no stable user ID. Keep distinct opaque credentials
/// separate without putting a token in a file name or an account index.
pub(crate) fn unidentified_id(prefix: &str, scope: Option<&str>, token: &str) -> String {
    use sha2::{Digest, Sha256};
    let scope = scope.unwrap_or_default().trim();
    let mut hash = Sha256::new();
    hash.update(prefix.as_bytes());
    hash.update((scope.len() as u64).to_be_bytes());
    hash.update(scope.as_bytes());
    hash.update(token.as_bytes());
    format!("{prefix}_local_{:x}", hash.finalize())
}

// The existing indexed provider columns are unused for these platforms.
// Length-prefix the tenant so its contents cannot create a key collision.
fn key(tenant: Option<&str>, value: Option<&str>) -> Option<String> {
    let tenant = tenant.unwrap_or_default();
    value.map(|s| format!("{}:{tenant}{s}", tenant.len()))
}

pub(crate) fn normalized_keys(value: &serde_json::Value) -> (Option<String>, Option<String>) {
    if !matches!(
        value.get("platform").and_then(|v| v.as_str()),
        Some("workbuddy" | "codebuddy" | "minimax_code")
    ) {
        return (None, None);
    }
    let tenant = value["tenant"].as_str();
    (
        key(tenant, value["subject"].as_str()),
        key(tenant, value["email"].as_str()),
    )
}

pub(crate) fn matching_index<T: IndexDocument>(
    store: &IndexStore<T>,
    incoming: &QueryIdentity,
    generated: &str,
    legacy: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    match store.provider_identity_candidates(
        key(incoming.tenant.as_deref(), incoming.subject.as_deref()),
        key(incoming.tenant.as_deref(), incoming.email.as_deref()),
        generated,
    )? {
        Some(index) => Ok(index),
        None => legacy(),
    }
}

pub(crate) fn resolve_id<S: IdentitySummary>(
    rows: &[S],
    incoming: &QueryIdentity,
    generated: String,
    legacy: impl Fn(&str) -> Option<QueryIdentity>,
) -> String {
    let mut selected = Vec::new();
    for row in rows {
        if let Some(identity) = row.identity().cloned().or_else(|| legacy(row.id())) {
            selected.push((row.id(), identity));
        }
    }
    select_account(&selected, incoming, generated)
}

fn select_account(
    rows: &[(&str, QueryIdentity)],
    incoming: &QueryIdentity,
    generated: String,
) -> String {
    let same_scope =
        |id: &QueryIdentity| id.platform == incoming.platform && id.tenant == incoming.tenant;
    if let Some(uid) = &incoming.subject {
        if let Some((id, _)) = rows
            .iter()
            .find(|(_, row)| same_scope(row) && row.subject.as_ref() == Some(uid))
        {
            return (*id).to_owned();
        }
    }
    if incoming.email.is_some() {
        let mut matched = None;
        let mut uid = incoming.subject.as_ref();
        let mut conflict = false;
        for (id, row) in rows {
            if !same_scope(row) || row.email != incoming.email {
                continue;
            }
            if let Some(existing) = row.subject.as_ref() {
                if uid.is_some_and(|known| known != existing) {
                    conflict = true;
                }
                uid = Some(existing);
            }
            matched.get_or_insert(*id);
        }
        if !conflict {
            if let Some(id) = matched {
                return id.to_owned();
            }
        }
    }
    // Older deterministic IDs were based on the UID alone. A different
    // enterprise using that UID must not overwrite the existing detail.
    if rows.iter().any(|(id, row)| {
        *id == generated
            && (!compatible(row, incoming)
                || (row.subject.is_some() && row.subject != incoming.subject))
    }) {
        let seed = serde_json::json!([
            incoming.platform,
            incoming.tenant,
            incoming.subject,
            incoming.email
        ]);
        let prefix = generated
            .rsplit_once('_')
            .map(|(p, _)| p)
            .unwrap_or(&generated);
        return format!("{prefix}_{:x}", md5::compute(seed.to_string()));
    }
    generated
}

/// Keep the same write order in the CLI and the host. Use the active SQLite
/// row when possible, reserving full replacement for legacy or recovered data.
macro_rules! account_writes {
    ($index:ty,$account:ty,$lock:ident) => {
        fn resolve_account(
            index: &$index,
            identity: &crate::modules::query_identity::QueryIdentity,
            generated: String,
        ) -> Result<(String, Option<$account>), String> {
            resolve_from_rows(&index.accounts, identity, generated)
        }

        fn resolve_from_rows(
            rows: &[impl crate::modules::account_query_identity::IdentitySummary],
            identity: &crate::modules::query_identity::QueryIdentity,
            generated: String,
        ) -> Result<(String, Option<$account>), String> {
            let id = crate::modules::provider_identity::resolve_id(
                rows,
                identity,
                generated,
                |id| load_account(id)?.summary().query_identity,
            );
            let existing = load_account(&id);
            if let Some(account) = &existing {
                let actual = account.summary().query_identity.ok_or("账号身份信息缺失")?;
                if account.id != id
                    || !crate::modules::provider_identity::compatible(&actual, identity)
                {
                    return Err("账号身份已变化，请刷新后重试".into());
                }
            } else if rows.iter().any(|row| row.id() == id)
                || resolve_account_file_path(&id)?
                    .try_exists()
                    .map_err(|e| e.to_string())?
            {
                return Err("无法读取已有账号详情，请重试".into());
            }
            Ok((id, existing))
        }

        fn save_indexed_account(index: &mut $index, account: &$account) -> Result<(), String> {
            let store = index_store()?;
            let next = account.summary();
            let pos = index.accounts.iter().position(|row| row.id == next.id);
            let changed =
                pos.is_none_or(|i| index.accounts[i].query_identity != next.query_identity);
            if changed {
                index.identity_revision = index.identity_revision.wrapping_add(1);
                index.identity_maintenance_version = 0;
                if let Some(i) = pos {
                    // A crash between the detail and index writes leaves a
                    // recoverable missing projection, never a false match.
                    index.accounts[i].query_identity = None;
                    store.save_provider_row(index, &index.accounts[i])?;
                }
            }
            save_account_file(account)?;
            let i = if let Some(i) = pos {
                index.accounts[i] = next;
                i
            } else {
                index.accounts.push(next);
                index.accounts.len() - 1
            };
            store.save_provider_row(index, &index.accounts[i])
        }

        fn import_payload_saver() -> impl FnMut(serde_json::Value, usize) -> Result<$account, String> {
            let mut prepared = false;
            move |value, total| {
                let payload = payload_from_import_value(value)?;
                if total > 1 && !prepared && (payload.email.contains('@')
                    || payload.uid.as_deref().is_some_and(|uid| !uid.trim().is_empty()))
                {
                    let store = index_store()?;
                    // The first save can activate an unmigrated JSON index.
                    if store.active_revision()?.is_some() {
                        prepared = true;
                        if let Err(error) = crate::modules::account_query_identity::BackfillCursor::prepare_import(
                            &store, &$lock, resolve_account_file_path,
                            |id| load_account(id).map(|account| account.summary()),
                        ) {
                            crate::modules::logger::log_warn(&format!(
                                "[{}] Import identity backfill: {error}", stringify!($account)
                            ));
                        }
                    }
                }
                upsert_account(payload)
            }
        }

        fn upsert_account_record(mut account: $account) -> Result<$account, String> {
            let _lock = $lock.lock().map_err(|e| e.to_string())?;
            let _writer = index_store()?.lock_writes()?;
            let incoming = account.summary().query_identity.ok_or("账号身份信息缺失")?;
            // Complete exports own a specific ID that may already be bound to
            // an instance. UID/email matches on other IDs are not write targets.
            let mut index = match index_store()?.provider_identity_candidates(None, None, &account.id)? {
                Some(index) => index,
                None => load_account_index_checked()?,
            };
            let target = index.accounts.iter().find(|row| row.id == account.id)
                .map(std::slice::from_ref).unwrap_or_default();
            let (id, previous) = resolve_from_rows(target, &incoming, account.id.clone())?;
            account.id = id;
            if let Some(previous) = previous {
                account.uid = account
                    .uid
                    .filter(|v| !v.trim().is_empty())
                    .or(previous.uid);
                if account.tags.is_none() {
                    account.tags = previous.tags;
                }
                account.created_at = account.created_at.min(previous.created_at);
            }
            save_indexed_account(&mut index, &account)?;
            Ok(account)
        }
    };
}
pub(crate) use account_writes;

pub(crate) fn compatible(actual: &QueryIdentity, incoming: &QueryIdentity) -> bool {
    if actual.tenant != incoming.tenant || actual.platform != incoming.platform {
        return false;
    }
    match (&actual.subject, &incoming.subject) {
        (Some(a), Some(b)) => a == b,
        _ => actual.email == incoming.email,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_identity_binding_writers_exclude_retirement_only_for_their_platform() {
        let root = tempfile::tempdir().unwrap();
        let first = binding_writes(root.path(), ["workbuddy", "workbuddy"]).unwrap();
        let second = binding_writes(root.path(), ["workbuddy"]).unwrap();
        assert_eq!(first.len(), 1);
        assert!(try_retirement(root.path(), "workbuddy").unwrap().is_none());
        assert!(try_retirement(root.path(), "codebuddy").unwrap().is_some());
        drop((first, second));
        let guard = try_retirement(root.path(), "workbuddy").unwrap().unwrap();
        assert!(binding_writes(root.path(), ["workbuddy"]).is_err());
        drop(guard);
        assert!(binding_writes(root.path(), ["workbuddy"]).is_ok());
    }

    #[test]
    fn provider_identity_matches_tenant_and_cannot_bridge_conflicting_uids() {
        let row = |uid, tenant| identity("workbuddy", uid, "User@Example.test", tenant);
        let entries = [
            ("old", row(Some("A"), Some("alpha"))),
            ("other", row(Some("B"), Some("alpha"))),
            ("beta", row(Some("A"), Some("beta"))),
        ];
        let find = |id| select_account(&entries, &id, "new".into());
        assert_eq!(find(row(Some("a"), Some("beta"))), "beta");
        assert_eq!(find(row(None, Some("alpha"))), "new");
        assert_eq!(find(row(Some("C"), Some("alpha"))), "new");
        assert_eq!(find(row(None, Some("beta"))), "beta");
        assert_ne!(
            select_account(&entries, &row(Some("A"), Some("third")), "old".into()),
            "old"
        );
        assert_eq!(find(row(Some("A"), Some("alpha"))), "old");
    }
}
