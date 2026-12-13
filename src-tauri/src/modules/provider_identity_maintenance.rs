//! Only the desktop host owns cross-client binding information. The CLI and
//! desktop share the identity projection, but only the host retires duplicates.
use super::{
    account_file_crypto::lock_account_file,
    account_query_identity::{backup_duplicate, BackfillCursor, BackfillStatus, IdentitySummary},
    antigravity_account_index_store::{IndexDocument, BATCH_BYTES},
    codex_account, codex_local_access, provider_account_index, provider_current_state,
    secure_account_storage, t3code_provider_bindings,
};
use crate::models::InstanceStore;
use serde::Serialize;
use std::{collections::HashSet, fs, path::PathBuf, sync::Mutex};

pub(super) type Batch = Box<dyn FnMut() -> Result<bool, String> + Send>;

fn protected_ids<const N: usize>(
    platform: &str,
    instances: InstanceStore,
    ids: [&str; N],
) -> Result<HashSet<String>, String> {
    let mut bound: HashSet<_> = instances
        .instances
        .into_iter()
        .filter_map(|p| p.bind_account_id)
        .collect();
    bound.extend(instances.default_settings.bind_account_id);
    bound.extend(provider_current_state::get_current_account_id(platform)?);
    bound.extend(t3code_provider_bindings::stored_account_bindings(platform)?);
    bound.extend(super::orca::bindings::stored_account_bindings(platform)?);
    if platform == "workbuddy" {
        bound.extend(codex_local_access::referenced_workbuddy_sources(ids)?);
        for id in ids {
            let account_id = codex_local_access::AcpLaunchPlatform::Workbuddy.account_id(id);
            if codex_account::account_storage_status(&account_id)?
                == codex_account::CodexAccountStorageStatus::Present
            {
                bound.insert(id.to_owned());
            }
        }
    }
    Ok(bound)
}

pub(super) fn batch<I, A, S>(
    platform: &'static str,
    index_path: fn() -> Result<PathBuf, String>,
    lock: &'static Mutex<()>,
    path: fn(&str) -> Result<PathBuf, String>,
    summary: fn(&A) -> S,
    merge: fn(&mut A, &A),
    instances: fn() -> Result<InstanceStore, String>,
) -> Batch
where
    I: IndexDocument,
    A: Serialize + serde::de::DeserializeOwned + 'static,
    S: IdentitySummary + Serialize + 'static,
{
    let mut backfill = BackfillCursor::default();
    Box::new(move || {
        let index_path = index_path()?;
        let store = provider_account_index::store::<I>(&index_path)?;
        let root = index_path
            .parent()
            .ok_or("Account index has no parent directory")?;
        let load = |id: &str| secure_account_storage::read_at::<A>(root, &path(id).ok()?).ok();
        let acquire = |retiring: Option<&str>| -> Result<_, String> {
            // Re-read the binding stores after preparing the pair. Keep the
            // platform lease through index publication and detail cleanup.
            let (binding, bound) = if let Some(id) = retiring {
                let Some(lease) = super::provider_identity::try_retirement(root, platform)? else {
                    return Ok(None);
                };
                let bound = protected_ids(platform, instances()?, [id])?.contains(id);
                (Some(lease), bound)
            } else {
                (None, false)
            };
            let Ok(guard) = lock.try_lock() else {
                return Ok(None);
            };
            Ok(store.try_lock_writes()?.map(|writer| ((guard, writer, binding), bound)))
        };
        if !store.finish_retired_provider_detail(
            |id| acquire(Some(id)),
            path,
            |id| {
                let file = path(id)?;
                let meta = fs::symlink_metadata(&file).map_err(|error| error.to_string())?;
                if !meta.is_file() || meta.len() > BATCH_BYTES {
                    return Err("Invalid or oversized provider recovery detail".into());
                }
                let account = secure_account_storage::read_at::<A>(root, &file)?;
                provider_account_index::to_summary(&summary(&account))
            },
        )? {
            return Ok(false);
        }
        let revision =
            match backfill.step(&store, lock, path, |id| load(id).as_ref().map(summary))? {
                BackfillStatus::Inactive => return Ok(true),
                BackfillStatus::Pending => return Ok(false),
                BackfillStatus::Done { version, .. } if version >= 1 => return Ok(true),
                BackfillStatus::Done { revision, .. } => revision,
            };
        let before_commit = |id: Option<&str>| {
            // Leave the cursor in place so the next pass can choose the
            // newly bound account as the survivor or keep both bindings.
            Ok(acquire(id)?.and_then(|(lease, bound)| (!bound).then_some(lease)))
        };
        store.provider_duplicate_batch(revision, before_commit, |a, b| {
            let bound = protected_ids(platform, instances()?, [a, b])?;
            if bound.contains(a) && bound.contains(b) {
                return Ok(None);
            }
            let paths = [path(a)?, path(b)?];
            let locks = [lock_account_file(&paths[0])?, lock_account_file(&paths[1])?];
            let mut bytes = 0u64;
            for file in &paths {
                let meta = fs::symlink_metadata(file).map_err(|e| e.to_string())?;
                bytes = bytes.saturating_add(meta.len());
                if !meta.is_file() || bytes > BATCH_BYTES {
                    return Err("Invalid or oversized provider detail".into());
                }
            }
            let mut accounts = [
                load(a).ok_or("Provider detail unavailable")?,
                load(b).ok_or("Provider detail unavailable")?,
            ];
            let rows = [summary(&accounts[0]), summary(&accounts[1])];
            if rows[0].id() != a
                || rows[1].id() != b
                || rows[0].identity().is_none()
                || rows[0].identity() != rows[1].identity()
            {
                return Err("Provider identity changed before merge".into());
            }
            let left = provider_account_index::to_summary(&rows[0])?;
            let right = provider_account_index::to_summary(&rows[1])?;
            let prefer_right = bound.contains(b)
                || (!bound.contains(a)
                    && (right.last_used, std::cmp::Reverse(right.created_at))
                        >= (left.last_used, std::cmp::Reverse(left.created_at)));
            let keep = usize::from(prefer_right);
            let retire = 1 - keep;
            let hash = backup_duplicate(&paths[retire])?;
            if prefer_right {
                accounts.swap(0, 1);
            }
            let [mut primary, duplicate] = accounts;
            let original = serde_json::to_vec(&primary).map_err(|e| e.to_string())?;
            merge(&mut primary, &duplicate);
            let updated = provider_account_index::to_summary(&summary(&primary))?;
            let primary_change =
                if serde_json::to_vec(&primary).map_err(|e| e.to_string())? != original {
                    Some((
                        paths[keep].clone(),
                        backup_duplicate(&paths[keep])?,
                        secure_account_storage::serialize_account_file(platform, &primary)?,
                    ))
                } else {
                    None
                };
            Ok(Some(super::provider_identity::Merged {
                primary_change,
                updated,
                removed: rows[retire].id().to_owned(),
                path: paths[retire].clone(),
                hash,
                _locks: locks,
            }))
        })
    })
}
