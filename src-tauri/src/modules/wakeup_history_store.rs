pub(crate) use super::local_history_store::{checkin_timestamp, HistoryRow, HistoryStore};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

static MIGRATION_ERRORS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRead<T> {
    pub(crate) records: Vec<T>,
    migration_pending: bool,
    migration_error: Option<String>,
}

impl<T> HistoryRead<T> {
    pub(crate) fn is_complete(&self) -> bool {
        !self.migration_pending && self.migration_error.is_none()
    }
}

pub(super) fn schedule_tracked(
    key: String,
    mut migrate: impl FnMut() -> Result<bool, String> + Send + 'static,
) {
    super::background_maintenance::schedule(key.clone(), move || {
        let result = migrate();
        if let Ok(mut errors) = MIGRATION_ERRORS.lock() {
            match &result {
                Err(error) => {
                    errors.insert(key.clone(), error.clone());
                }
                Ok(_) => {
                    errors.remove(&key);
                }
            }
        }
        result
    });
}

fn schedule(store: HistoryStore, migrate: fn(&HistoryStore) -> Result<bool, String>) {
    schedule_tracked(store.migration_key(), move || migrate(&store));
}

pub(crate) fn read_available<T: HistoryRow>(
    store: HistoryStore,
    retry: bool,
) -> Result<HistoryRead<T>, String> {
    let (records, migration_pending) = store.load_available()?;
    Ok(track_read(
        records,
        migration_pending,
        &store.migration_key(),
        retry,
        || store.schedule::<T>(),
    ))
}

pub(super) fn track_read<T>(
    records: Vec<T>,
    migration_pending: bool,
    key: &str,
    retry: bool,
    schedule: impl FnOnce(),
) -> HistoryRead<T> {
    let mut result = HistoryRead {
        records,
        migration_pending,
        migration_error: None,
    };
    if !migration_pending {
        return result;
    }
    if super::background_maintenance::is_scheduled(key) {
        return result;
    }
    if let Ok(mut errors) = MIGRATION_ERRORS.lock() {
        if retry {
            errors.remove(key);
        } else if let Some(error) = errors.get(key) {
            result.migration_error = Some(error.clone());
            result.migration_pending = false;
            return result;
        }
    }
    schedule();
    result
}

pub(crate) fn wakeup(
    source: std::path::PathBuf,
    scope: &'static str,
    limit: usize,
) -> HistoryStore {
    HistoryStore::new(source, scope, limit).with_scheduler(schedule)
}

pub(crate) fn daily_checkin(source: std::path::PathBuf, scope: &'static str) -> HistoryStore {
    HistoryStore::daily_checkin(source, scope).with_scheduler(schedule)
}

pub(crate) fn switches(
    source: std::path::PathBuf,
    scope: &'static str,
    limit: usize,
) -> HistoryStore {
    HistoryStore::switches(source, scope, limit).with_scheduler(schedule)
}
