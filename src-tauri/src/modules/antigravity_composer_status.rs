//! Mount the status capsule in Cockpit-launched Antigravity desktop windows.

use std::collections::HashMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    account, antigravity_paths, app_cdp, app_lifecycle, atomic_write, config, i18n, logger, process,
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const CONNECTION_GRACE: Duration = Duration::from_secs(45);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(550);
const MANAGED_PORTS_FILE: &str = "antigravity_composer_managed_ports.json";
const DISPOSE_SCRIPT: &str = "window.__cockpitAntigravityComposer?.dispose?.(); \
    window.__cockpitAntigravityLocalization?.setEnabled?.(false); true";
const LOCALIZATION_SCRIPT: &str = concat!(
    "(",
    include_str!("antigravity_desktop_localization.js"),
    ")(",
    include_str!("antigravity_desktop_zh_cn.json"),
    ",",
    include_str!("antigravity_desktop_zh_cn_templates.json"),
    ")"
);

struct Attachment {
    profile: String,
    record: ManagedPort,
    task: tauri::async_runtime::JoinHandle<()>,
}

struct ShutdownAttachmentEntry {
    profile: String,
    port: u16,
    session_token: Option<String>,
    abort_handle: tokio::task::AbortHandle,
    finished: Arc<std::sync::atomic::AtomicBool>,
    exited: Arc<tokio::sync::Notify>,
}

struct NotifyOnDrop {
    finished: Arc<std::sync::atomic::AtomicBool>,
    exited: Arc<tokio::sync::Notify>,
}

impl Drop for NotifyOnDrop {
    fn drop(&mut self) {
        self.finished
            .store(true, std::sync::atomic::Ordering::Release);
        self.exited.notify_waiters();
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
struct ManagedPort {
    pid: u32,
    start_time: Option<u64>,
    port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_token: Option<String>,
}

impl ManagedPort {
    fn matches_process(&self, pid: u32, start_time: Option<u64>) -> bool {
        self.pid == pid
            && self
                .start_time
                .zip(start_time)
                .is_none_or(|(saved, current)| saved == current)
    }

    fn has_exited(&self) -> bool {
        match process::antigravity_process_start_time(self.pid) {
            Some(actual) => self.start_time.is_some_and(|recorded| recorded != actual),
            None => process::antigravity_process_exited(self.pid) == Some(true),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredProfilePorts {
    Single(ManagedPort),
    Multiple(Vec<ManagedPort>),
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
struct PendingPort {
    port: u16,
    #[serde(default)]
    created_at_unix: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredPendingPort {
    Port(u16),
    Stamped(PendingPort),
}

impl From<StoredPendingPort> for PendingPort {
    fn from(value: StoredPendingPort) -> Self {
        match value {
            StoredPendingPort::Port(port) => Self {
                port,
                created_at_unix: 0,
                session_token: None,
            },
            StoredPendingPort::Stamped(entry) => entry,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredPorts {
    Tracked {
        tracked_since_unix: u64,
        profiles: HashMap<String, Vec<ManagedPort>>,
        #[serde(default)]
        pending: HashMap<String, Vec<StoredPendingPort>>,
    },
    Legacy(HashMap<String, StoredProfilePorts>),
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

struct ManagedPorts {
    path: Option<PathBuf>,
    tracked_since_unix: Option<u64>,
    records: HashMap<String, Vec<ManagedPort>>,
    storage_available: bool,
    load_failed: bool,
    recovered_pending: HashMap<String, Vec<PendingPort>>,
    in_flight_launches: HashMap<String, Vec<PendingPort>>,
    attachments: HashMap<String, Attachment>,
    shutdown_registry: Arc<Mutex<HashMap<String, ShutdownAttachmentEntry>>>,
    launch_locks: HashMap<String, Weak<Mutex<()>>>,
}

impl ManagedPorts {
    fn load(path: Option<PathBuf>) -> Self {
        let mut load_failed = false;
        let loaded = path.as_ref().and_then(|path| {
            let read = || -> Result<_, String> {
                match std::fs::read(path) {
                    Ok(bytes) => serde_json::from_slice::<StoredPorts>(&bytes)
                        .map(Some)
                        .map_err(|error| error.to_string()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(error) => Err(error.to_string()),
                }
            };
            read().unwrap_or_else(|error| {
                load_failed = true;
                logger::log_warn(&format!(
                    "[Antigravity Composer] 读取调试端口归属失败: {error}"
                ));
                None
            })
        });
        let (tracked_since_unix, records, recovered_pending) = match loaded {
            Some(StoredPorts::Tracked {
                tracked_since_unix,
                profiles,
                pending,
            }) => (
                Some(tracked_since_unix),
                profiles,
                pending
                    .into_iter()
                    .map(|(key, entries)| {
                        (
                            key,
                            entries.into_iter().map(PendingPort::from).collect::<Vec<_>>(),
                        )
                    })
                    .collect(),
            ),
            Some(StoredPorts::Legacy(profiles)) => (
                None,
                profiles
                    .into_iter()
                    .map(|(key, records)| {
                        let records = match records {
                            StoredProfilePorts::Single(record) => vec![record],
                            StoredProfilePorts::Multiple(records) => records,
                        };
                        (key, records)
                    })
                    .collect(),
                HashMap::new(),
            ),
            None => (None, HashMap::new(), HashMap::new()),
        };
        Self {
            path,
            tracked_since_unix,
            records,
            storage_available: tracked_since_unix.is_some(),
            load_failed,
            recovered_pending,
            in_flight_launches: HashMap::new(),
            attachments: HashMap::new(),
            shutdown_registry: Arc::new(Mutex::new(HashMap::new())),
            launch_locks: HashMap::new(),
        }
    }

    fn persist(&mut self) -> bool {
        let Some(path) = self.path.as_ref() else {
            self.storage_available = false;
            return false;
        };
        let tracked_since_unix = self.tracked_since_unix.unwrap_or_else(|| {
            let now = current_unix_secs();
            if self.load_failed {
                now.saturating_add(1)
            } else {
                now
            }
        });
        let mut pending: HashMap<String, Vec<PendingPort>> = HashMap::new();
        for (key, entries) in self
            .recovered_pending
            .iter()
            .chain(self.in_flight_launches.iter())
        {
            let target = pending.entry(key.clone()).or_default();
            for entry in entries {
                if !target.iter().any(|existing| existing.port == entry.port) {
                    target.push(entry.clone());
                }
            }
        }
        #[derive(Serialize)]
        struct PortOwnership<'a> {
            tracked_since_unix: u64,
            profiles: &'a HashMap<String, Vec<ManagedPort>>,
            #[serde(skip_serializing_if = "HashMap::is_empty")]
            pending: &'a HashMap<String, Vec<PendingPort>>,
        }
        let result = serde_json::to_string(&PortOwnership {
            tracked_since_unix,
            profiles: &self.records,
            pending: &pending,
        })
        .map_err(|error| error.to_string())
        .and_then(|data| atomic_write::write_string_atomic(path, &data));
        match result {
            Ok(()) => {
                self.tracked_since_unix = Some(tracked_since_unix);
                self.load_failed = false;
                self.storage_available = true;
                true
            }
            Err(error) => {
                self.storage_available = false;
                logger::log_warn(&format!(
                    "[Antigravity Composer] 保存调试端口归属失败: {error}"
                ));
                false
            }
        }
    }

    fn apply_loaded_store(&mut self, loaded: StoredPorts) {
        match loaded {
            StoredPorts::Tracked {
                tracked_since_unix,
                profiles,
                pending,
            } => {
                self.tracked_since_unix = Some(tracked_since_unix);
                self.records = profiles;
                self.recovered_pending = pending
                    .into_iter()
                    .map(|(key, entries)| {
                        (
                            key,
                            entries.into_iter().map(PendingPort::from).collect::<Vec<_>>(),
                        )
                    })
                    .collect();
                self.storage_available = true;
                self.load_failed = false;
            }
            StoredPorts::Legacy(profiles) => {
                self.tracked_since_unix = None;
                self.records = profiles
                    .into_iter()
                    .map(|(key, records)| {
                        let records = match records {
                            StoredProfilePorts::Single(record) => vec![record],
                            StoredProfilePorts::Multiple(records) => records,
                        };
                        (key, records)
                    })
                    .collect();
                self.recovered_pending.clear();
                self.storage_available = false;
                self.load_failed = false;
            }
        }
    }

    fn ensure_tracking_baseline(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.tracked_since_unix.is_some() && !self.load_failed {
            return;
        }
        if self.load_failed {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    if let Ok(loaded) = serde_json::from_slice::<StoredPorts>(&bytes) {
                        self.apply_loaded_store(loaded);
                        if self.tracked_since_unix.is_some() {
                            return;
                        }
                    }
                }
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    // Keep conservative mode on I/O or permission errors rather than
                    // clobbering an unreadable file.
                    return;
                }
                Err(_) => {}
            }
        }
        self.persist();
    }

    fn remove_in_flight(&mut self, key: &str, port: u16) {
        if let Some(entries) = self.in_flight_launches.get_mut(key) {
            if let Some(position) = entries.iter().position(|item| item.port == port) {
                entries.remove(position);
            }
            if entries.is_empty() {
                self.in_flight_launches.remove(key);
            }
        }
    }

    fn launch_lock(&mut self, key: &str) -> Arc<Mutex<()>> {
        self.launch_locks.retain(|_, lock| lock.strong_count() != 0);
        if let Some(lock) = self.launch_locks.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(Mutex::new(()));
        self.launch_locks
            .insert(key.to_owned(), Arc::downgrade(&lock));
        lock
    }

    fn abort_attachment(&mut self, key: &str) {
        if let Some(old) = self.attachments.remove(key) {
            old.task.abort();
        }
        self.shutdown_registry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(key);
    }

    fn prune_stale_attachments_using(
        &mut self,
        mut probe_owner: impl FnMut(&str, u16, Option<&str>) -> process::DesktopPortOwnerProbe,
    ) -> bool {
        let keys: Vec<String> = self.attachments.keys().cloned().collect();
        let mut changed = false;
        for key in keys {
            let Some((finished, exited, profile, port, session_token)) =
                self.attachments.get(&key).map(|a| {
                    (
                        a.task.inner().is_finished(),
                        a.record.has_exited(),
                        a.profile.clone(),
                        a.record.port,
                        a.record.session_token.clone(),
                    )
                })
            else {
                continue;
            };
            if finished && exited {
                self.attachments.remove(&key);
                self.shutdown_registry
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .remove(&key);
                continue;
            }
            if !exited {
                continue;
            }
            if session_token.is_none() {
                self.abort_attachment(&key);
                if let Some(records) = self.records.get_mut(&key) {
                    let before = records.len();
                    records.retain(|record| !(record.port == port && record.has_exited()));
                    if records.len() != before {
                        changed = true;
                    }
                    if records.is_empty() {
                        self.records.remove(&key);
                    }
                }
                continue;
            }
            match probe_owner(&profile, port, session_token.as_deref()) {
                process::DesktopPortOwnerProbe::Found { pid, start_time } => {
                    changed |= self.reconcile_live_owner(
                        &key,
                        port,
                        pid,
                        start_time,
                        session_token.as_deref(),
                    );
                }
                process::DesktopPortOwnerProbe::ConfirmedAbsent => {
                    self.abort_attachment(&key);
                    if let Some(records) = self.records.get_mut(&key) {
                        let before = records.len();
                        records.retain(|record| !(record.port == port && record.has_exited()));
                        if records.len() != before {
                            changed = true;
                        }
                        if records.is_empty() {
                            self.records.remove(&key);
                        }
                    }
                }
                process::DesktopPortOwnerProbe::Indeterminate => {}
            }
        }
        changed
    }

    fn reconcile_live_owner(
        &mut self,
        key: &str,
        port: u16,
        pid: u32,
        start_time: Option<u64>,
        expected_session_token: Option<&str>,
    ) -> bool {
        let Some(records) = self.records.get_mut(key) else {
            return false;
        };
        let Some(record) = records.iter_mut().find(|record| {
            record.port == port && record.session_token.as_deref() == expected_session_token
        }) else {
            return false;
        };
        if record.pid == pid && record.start_time == start_time {
            return false;
        }
        record.pid = pid;
        record.start_time = start_time;
        if let Some(attachment) = self.attachments.get_mut(key) {
            if attachment.record.port == port
                && attachment.record.session_token.as_deref() == expected_session_token
            {
                attachment.record.pid = pid;
                attachment.record.start_time = start_time;
            }
        }
        self.persist();
        true
    }

    #[cfg(test)]
    fn prune_exited(&mut self, key: &str) -> bool {
        self.prune_exited_with_profile_using(key, None, |_, _, _| {
            process::DesktopPortOwnerProbe::ConfirmedAbsent
        })
    }

    fn prune_exited_with_profile(&mut self, key: &str, profile: Option<&str>) -> bool {
        self.prune_exited_with_profile_using(
            key,
            profile,
            process::probe_antigravity_desktop_port_owner,
        )
    }

    fn prune_exited_with_profile_using(
        &mut self,
        key: &str,
        profile: Option<&str>,
        mut probe_owner: impl FnMut(&str, u16, Option<&str>) -> process::DesktopPortOwnerProbe,
    ) -> bool {
        let mut changed = false;
        let mut promoted: Vec<ManagedPort> = Vec::new();
        if let Some(records) = self.records.get_mut(key) {
            let mut kept = Vec::with_capacity(records.len());
            for mut record in records.drain(..) {
                if !record.has_exited() {
                    kept.push(record);
                    continue;
                }
                if record.pid != 0 && record.session_token.is_some() {
                    if let Some(profile) = profile {
                        match probe_owner(profile, record.port, record.session_token.as_deref()) {
                            process::DesktopPortOwnerProbe::Found { pid, start_time } => {
                                record.pid = pid;
                                record.start_time = start_time;
                                if let Some(attachment) = self.attachments.get_mut(key) {
                                    if attachment.record.port == record.port
                                        && attachment.record.session_token == record.session_token
                                    {
                                        attachment.record.pid = pid;
                                        attachment.record.start_time = start_time;
                                    }
                                }
                                kept.push(record);
                                changed = true;
                                continue;
                            }
                            process::DesktopPortOwnerProbe::Indeterminate => {
                                // Retain port ownership until a reliable probe confirms
                                // whether a self-restarted process still holds this port.
                                kept.push(record);
                                continue;
                            }
                            process::DesktopPortOwnerProbe::ConfirmedAbsent => {}
                        }
                    }
                }
                changed = true;
            }
            if kept.is_empty() {
                self.records.remove(key);
            } else {
                *records = kept;
            }
        }
        if let Some(profile) = profile {
            if let Some(pending) = self.recovered_pending.get_mut(key) {
                let mut kept_pending = Vec::with_capacity(pending.len());
                for entry in pending.drain(..) {
                    if entry.session_token.is_none() {
                        changed = true;
                        continue;
                    }
                    match probe_owner(profile, entry.port, entry.session_token.as_deref()) {
                        process::DesktopPortOwnerProbe::Found { pid, start_time } => {
                            promoted.push(ManagedPort {
                                pid,
                                start_time,
                                port: entry.port,
                                session_token: entry.session_token,
                            });
                            changed = true;
                        }
                        process::DesktopPortOwnerProbe::Indeterminate => {
                            // Keep recovered pending ownership until a probe confirms
                            // the port has been released.
                            kept_pending.push(entry);
                        }
                        process::DesktopPortOwnerProbe::ConfirmedAbsent => {
                            changed = true;
                        }
                    }
                }
                if kept_pending.is_empty() {
                    self.recovered_pending.remove(key);
                } else {
                    *pending = kept_pending;
                }
            }
        }
        if !promoted.is_empty() {
            let records = self.records.entry(key.to_owned()).or_default();
            for record in promoted {
                if !records
                    .iter()
                    .any(|old| old.port == record.port && old.matches_process(record.pid, record.start_time))
                {
                    records.push(record);
                }
            }
        }
        if let Some(attachment) = self.attachments.get(key) {
            if attachment.record.has_exited() {
                let retained = self.records.get(key).is_some_and(|records| {
                    records.iter().any(|record| {
                        record.port == attachment.record.port
                            && record.session_token == attachment.record.session_token
                    })
                });
                if attachment.task.inner().is_finished() || !retained {
                    self.abort_attachment(key);
                }
            }
        }
        changed
    }

    fn prune_closed_profiles(&mut self, profiles: &[String]) -> bool {
        self.prune_closed_profiles_using(profiles, process::probe_antigravity_desktop_port_owner)
    }

    fn prune_closed_profiles_using(
        &mut self,
        profiles: &[String],
        mut probe_owner: impl FnMut(&str, u16, Option<&str>) -> process::DesktopPortOwnerProbe,
    ) -> bool {
        let mut changed = false;
        for profile in profiles {
            let key = managed_port_profile_key(profile);
            changed |= self.prune_exited_with_profile_using(&key, Some(profile), &mut probe_owner);
        }
        changed
    }

    fn matches_recovered_pending(&self, key: &str, start_time: Option<u64>, port: u16) -> bool {
        self.recovered_pending.get(key).is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry.port == port
                    && start_time.is_none_or(|started| started >= entry.created_at_unix.saturating_sub(2))
            })
        })
    }

    fn matches_handoff_record(
        record: &ManagedPort,
        pid: u32,
        start_time: Option<u64>,
        port: u16,
    ) -> bool {
        record.port == port
            && record.pid != 0
            && record.pid != pid
            && record.has_exited()
            && record
                .start_time
                .zip(start_time)
                .is_none_or(|(old_t, new_t)| new_t >= old_t)
    }

    #[cfg(test)]
    fn check_and_reconcile_debug_args(
        &mut self,
        key: &str,
        pid: u32,
        start_time: Option<u64>,
        debug: &process::SafeDebugArgs,
    ) -> bool {
        self.check_and_reconcile_debug_args_using(key, pid, start_time, debug, || {
            process::ComposerSessionTokenProbe::Unreadable
        })
    }

    fn check_and_reconcile_debug_args_using(
        &mut self,
        key: &str,
        pid: u32,
        start_time: Option<u64>,
        debug: &process::SafeDebugArgs,
        probe_session: impl FnOnce() -> process::ComposerSessionTokenProbe,
    ) -> bool {
        if debug.address.as_deref() != Some("127.0.0.1") || debug.port == 0 {
            return false;
        }
        if self
            .in_flight_launches
            .get(key)
            .is_some_and(|entries| entries.iter().any(|entry| entry.port == debug.port))
        {
            return true;
        }
        let mut session_probe = Some(probe_session);
        let mut cached_session: Option<process::ComposerSessionTokenProbe> = None;
        let mut read_session = || -> process::ComposerSessionTokenProbe {
            cached_session
                .get_or_insert_with(|| {
                    session_probe
                        .take()
                        .map_or(process::ComposerSessionTokenProbe::Unreadable, |probe| {
                            probe()
                        })
                })
                .clone()
        };
        if self.matches_recovered_pending(key, start_time, debug.port) {
            let expected_token = self.recovered_pending.get(key).and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| {
                        entry.port == debug.port
                            && start_time
                                .is_none_or(|started| started >= entry.created_at_unix.saturating_sub(2))
                    })
                    .and_then(|entry| entry.session_token.clone())
            });
            let pending_outcome = match expected_token.as_deref() {
                Some(expected) => match read_session() {
                    process::ComposerSessionTokenProbe::Present(actual) if actual == expected => {
                        Some(true)
                    }
                    process::ComposerSessionTokenProbe::Present(_)
                    | process::ComposerSessionTokenProbe::Absent => Some(false),
                    process::ComposerSessionTokenProbe::Unreadable => None,
                },
                None => Some(true),
            };
            match pending_outcome {
                None => return true,
                Some(true) => {
                    if let Some(entries) = self.recovered_pending.get_mut(key) {
                        entries.retain(|entry| entry.port != debug.port);
                        if entries.is_empty() {
                            self.recovered_pending.remove(key);
                        }
                    }
                    self.records
                        .entry(key.to_owned())
                        .or_default()
                        .push(ManagedPort {
                            pid,
                            start_time,
                            port: debug.port,
                            session_token: expected_token,
                        });
                    self.persist();
                    return true;
                }
                Some(false) => {
                    if let Some(entries) = self.recovered_pending.get_mut(key) {
                        entries.retain(|entry| entry.port != debug.port);
                        if entries.is_empty() {
                            self.recovered_pending.remove(key);
                        }
                    }
                    self.persist();
                }
            }
        }
        if self.records.values().flatten().any(|record| {
            record.port == debug.port && record.matches_process(pid, start_time)
        }) {
            return true;
        }
        if let Some(records) = self.records.get_mut(key) {
            let mut matched_idx = None;
            let mut stale_indices = Vec::new();
            let mut indeterminate = false;
            for (idx, record) in records.iter().enumerate() {
                if !Self::matches_handoff_record(record, pid, start_time, debug.port) {
                    continue;
                }
                match record.session_token.as_deref() {
                    Some(expected) => match read_session() {
                        process::ComposerSessionTokenProbe::Present(actual)
                            if actual == expected =>
                        {
                            matched_idx = Some(idx);
                            break;
                        }
                        process::ComposerSessionTokenProbe::Present(_)
                        | process::ComposerSessionTokenProbe::Absent => {
                            stale_indices.push(idx);
                        }
                        process::ComposerSessionTokenProbe::Unreadable => {
                            indeterminate = true;
                        }
                    },
                    None => {
                        // Legacy records without a session token cannot prove continuity across
                        // a different PID; drop the stale exited record instead of adopting
                        // an unrelated process that may have reused the same port.
                        stale_indices.push(idx);
                    }
                }
            }
            if let Some(idx) = matched_idx {
                let record = &mut records[idx];
                record.pid = pid;
                record.start_time = start_time;
                if let Some(attachment) = self.attachments.get_mut(key) {
                    if attachment.record.port == debug.port {
                        attachment.record.pid = pid;
                        attachment.record.start_time = start_time;
                    }
                }
                self.persist();
                return true;
            }
            if indeterminate {
                return true;
            }
            if !stale_indices.is_empty() {
                for idx in stale_indices.into_iter().rev() {
                    records.remove(idx);
                }
                if records.is_empty() {
                    self.records.remove(key);
                }
                self.persist();
            }
        }
        if let process::ComposerSessionTokenProbe::Present(actual) = read_session() {
            if parse_composer_session_token_port(&actual) == Some(debug.port) {
                return true;
            }
        }
        let legacy_ephemeral_fallback = is_legacy_composer_ephemeral_port(debug.port)
            && (!self.storage_available
                || self
                    .tracked_since_unix
                    .zip(start_time)
                    .is_none_or(|(tracked_since_unix, start_time)| start_time < tracked_since_unix));
        if legacy_ephemeral_fallback {
            logger::log_info(&format!(
                "[Antigravity Composer] 跳过升级前/无持久化归属的高位回环调试端口 127.0.0.1:{} (pid={})；如需固定保留请改用 <32768 端口或配置在启动附加参数中",
                debug.port, pid
            ));
        }
        legacy_ephemeral_fallback
    }

    fn track_launch(&mut self, key: String, profile: String, record: ManagedPort) {
        let records = self.records.entry(key.clone()).or_default();
        let previous = records
            .iter()
            .find(|old| {
                old.start_time.is_some()
                    && process::antigravity_process_start_time(old.pid) == old.start_time
            })
            .cloned();
        if let Some(old) = records.iter_mut().find(|old| {
            old.port == record.port && old.matches_process(record.pid, record.start_time)
        }) {
            if old.start_time.is_none() && record.start_time.is_some() {
                old.start_time = record.start_time;
            }
            if old.session_token.is_none() && record.session_token.is_some() {
                old.session_token = record.session_token.clone();
            }
        } else {
            records.push(record.clone());
        }
        // Always persist so the pre-start pending marker is atomically replaced
        // by the finalized PID record on disk.
        self.persist();
        // A reuse-window child may forward to the live main process and exit.
        // Keep its main process's poller and the original port in the store,
        // but replace any finished or exited stale attachment so a fresh launch attaches.
        if app_lifecycle::is_shutdown_started() {
            return;
        }
        if let Some(attachment) = self.attachments.get(&key) {
            if !attachment.task.inner().is_finished() && !attachment.record.has_exited() {
                return;
            }
            self.abort_attachment(&key);
        }
        let record = previous.unwrap_or(record);
        let attach_key = key.clone();
        let attach_profile = profile.clone();
        let attach_token = record.session_token.clone();
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let exited = Arc::new(tokio::sync::Notify::new());
        let task = tauri::async_runtime::spawn(attach(
            attach_key,
            attach_profile.clone(),
            record.port,
            attach_token.clone(),
            finished.clone(),
            exited.clone(),
        ));
        let abort_handle = task.inner().abort_handle();
        self.shutdown_registry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                key.clone(),
                ShutdownAttachmentEntry {
                    profile: attach_profile,
                    port: record.port,
                    session_token: attach_token,
                    abort_handle,
                    finished,
                    exited,
                },
            );
        self.attachments.insert(
            key,
            Attachment {
                profile,
                record: record.clone(),
                task,
            },
        );
    }
}

struct ComposerState {
    ports: Mutex<ManagedPorts>,
    shutdown_registry: Arc<Mutex<HashMap<String, ShutdownAttachmentEntry>>>,
}

// Ownership outlives the pollers and Cockpit itself.
static MANAGED_PORTS: OnceLock<ComposerState> = OnceLock::new();

fn composer_state() -> &'static ComposerState {
    MANAGED_PORTS.get_or_init(|| {
        let path = account::get_data_dir()
            .map(|dir| dir.join(MANAGED_PORTS_FILE))
            .map_err(|error| {
                logger::log_warn(&format!(
                    "[Antigravity Composer] 无法定位调试端口归属文件: {error}"
                ))
            })
            .ok();
        let loaded = ManagedPorts::load(path);
        let shutdown_registry = loaded.shutdown_registry.clone();
        ComposerState {
            ports: Mutex::new(loaded),
            shutdown_registry,
        }
    })
}

fn managed_ports() -> &'static Mutex<ManagedPorts> {
    &composer_state().ports
}

fn format_composer_session_token(port: u16) -> String {
    format!("{}:{port}", uuid::Uuid::new_v4())
}

fn parse_composer_session_token_port(token: &str) -> Option<u16> {
    let (id, port) = token.rsplit_once(':')?;
    if id.trim().is_empty() {
        return None;
    }
    port.parse::<u16>().ok().filter(|&p| p > 0)
}

/// Previous Cockpit Composer releases allocated ports exclusively via
/// `TcpListener::bind("127.0.0.1:0")` (OS ephemeral ranges: Linux default >= 32768,
/// Windows/macOS >= 49152), never well-known fixed ports such as 9222.
fn is_legacy_composer_ephemeral_port(port: u16) -> bool {
    port >= 32_768
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct VerifiedPortOwner {
    pid: u32,
    start_time: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OwnerVerificationStep {
    Verified(VerifiedPortOwner),
    Defer,
    Stop { timed_out: bool },
}

fn step_owner_verification(
    current_owner: Option<VerifiedPortOwner>,
    verify_started: &mut Option<Instant>,
    now: Instant,
    timeout: Duration,
    mut is_same_live_owner: impl FnMut(VerifiedPortOwner) -> bool,
    mut probe_owner: impl FnMut() -> process::DesktopPortOwnerProbe,
) -> OwnerVerificationStep {
    if let Some(owner) = current_owner {
        if owner.start_time.is_some() && is_same_live_owner(owner) {
            *verify_started = None;
            return OwnerVerificationStep::Verified(owner);
        }
    }
    let started = *verify_started.get_or_insert(now);
    match probe_owner() {
        process::DesktopPortOwnerProbe::Found { pid, start_time } => {
            *verify_started = None;
            OwnerVerificationStep::Verified(VerifiedPortOwner { pid, start_time })
        }
        process::DesktopPortOwnerProbe::ConfirmedAbsent => {
            *verify_started = None;
            OwnerVerificationStep::Stop { timed_out: false }
        }
        process::DesktopPortOwnerProbe::Indeterminate => {
            if now.saturating_duration_since(started) >= timeout {
                OwnerVerificationStep::Stop { timed_out: true }
            } else {
                OwnerVerificationStep::Defer
            }
        }
    }
}

fn reconcile_live_port_owner(
    key: &str,
    profile: &str,
    port: u16,
    expected_session_token: Option<&str>,
) -> process::DesktopPortOwnerProbe {
    let Some(state) = MANAGED_PORTS.get() else {
        return process::DesktopPortOwnerProbe::Indeterminate;
    };
    let probe =
        process::probe_antigravity_desktop_port_owner(profile, port, expected_session_token);
    if let process::DesktopPortOwnerProbe::Found { pid, start_time } = probe {
        state
            .ports
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .reconcile_live_owner(key, port, pid, start_time, expected_session_token);
    }
    probe
}

fn managed_port_profile_key(profile: &str) -> String {
    let default;
    let profile = if profile.trim().is_empty() {
        default = antigravity_paths::legacy_default_user_data_dir().unwrap_or_default();
        default.to_string_lossy()
    } else {
        std::borrow::Cow::Borrowed(profile)
    };
    process::normalize_profile_key_exact(&profile).unwrap_or_default()
}

pub(crate) fn needs_cdp_attachment(cfg: &config::UserConfig) -> bool {
    cfg.antigravity_desktop_chinese_enabled
        || cfg.antigravity_desktop_quota_capsule_enabled
        || cfg.antigravity_desktop_layout != config::AntigravityDesktopLayout::SoftwareEngineering
        || cfg.antigravity_desktop_permission != config::AntigravityDesktopPermission::RequestReview
}

/// Keep a user-supplied debug configuration intact. Otherwise pass a
/// Cockpit-owned loopback port before any positional arguments.
pub(super) fn launch_with_enabled(
    profile: &str,
    args: &[String],
    enabled: bool,
    profile_overrides_extra: bool,
    start: impl FnOnce(&[String], Option<&str>) -> Result<u32, String>,
) -> Result<u32, String> {
    launch_with_attachment_options_using(
        managed_ports(),
        profile,
        args,
        enabled,
        profile_overrides_extra,
        process::probe_antigravity_desktop_port_owner,
        start,
    )
}

#[cfg(test)]
fn launch_with_attachment(
    state: &Mutex<ManagedPorts>,
    profile: &str,
    args: &[String],
    enabled: bool,
    start: impl FnOnce(&[String], bool) -> Result<u32, String>,
) -> Result<u32, String> {
    launch_with_attachment_options(state, profile, args, enabled, false, |actual, session| {
        start(actual, session.is_some())
    })
}

pub(super) fn will_attach_debug_args_with_enabled(
    profile: &str,
    args: &[String],
    enabled: bool,
    profile_overrides_extra: bool,
) -> bool {
    enabled
        && process::effective_antigravity_user_data_dir(profile, args, profile_overrides_extra)
            .is_some()
        && !process::has_antigravity_debug_switch(args)
}

#[cfg(test)]
fn launch_with_attachment_options(
    state: &Mutex<ManagedPorts>,
    profile: &str,
    args: &[String],
    enabled: bool,
    profile_overrides_extra: bool,
    start: impl FnOnce(&[String], Option<&str>) -> Result<u32, String>,
) -> Result<u32, String> {
    launch_with_attachment_options_using(
        state,
        profile,
        args,
        enabled,
        profile_overrides_extra,
        process::probe_antigravity_desktop_port_owner,
        start,
    )
}

fn launch_with_attachment_options_using(
    state: &Mutex<ManagedPorts>,
    profile: &str,
    args: &[String],
    enabled: bool,
    profile_overrides_extra: bool,
    probe_owner: impl FnMut(&str, u16, Option<&str>) -> process::DesktopPortOwnerProbe,
    start: impl FnOnce(&[String], Option<&str>) -> Result<u32, String>,
) -> Result<u32, String> {
    let Some(effective_profile) =
        process::effective_antigravity_user_data_dir(profile, args, profile_overrides_extra)
    else {
        let mut locked = state.lock().unwrap_or_else(|error| error.into_inner());
        if locked.prune_stale_attachments_using(probe_owner) {
            locked.persist();
        }
        // Do not register an unresolvable profile override under the default profile.
        return start(args, None);
    };
    let key = managed_port_profile_key(effective_profile);
    let launch_lock = state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .launch_lock(&key);
    let _launch_guard = launch_lock
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut port = if enabled && !process::has_antigravity_debug_switch(args) {
        match TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr()) {
            Ok(address) => Some(address.port()),
            Err(error) => {
                logger::log_warn(&format!(
                    "[Antigravity Composer] 无法准备本地调试端口: {error}"
                ));
                None
            }
        }
    } else {
        None
    };
    let mut session_token = port.map(format_composer_session_token);
    {
        let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
        let pruned =
            state.prune_exited_with_profile_using(&key, Some(effective_profile), probe_owner);
        if let Some(assigned) = port {
            state
                .in_flight_launches
                .entry(key.clone())
                .or_default()
                .push(PendingPort {
                    port: assigned,
                    created_at_unix: current_unix_secs(),
                    session_token: session_token.clone(),
                });
            if !state.persist() {
                state.remove_in_flight(&key, assigned);
                port = None;
                session_token = None;
            }
        } else if pruned {
            state.persist();
        } else {
            state.ensure_tracking_baseline();
        }
    }
    let Some(port) = port else {
        return start(args, None);
    };

    let split = process::chromium_switches(args).len();
    let mut launch_args = args[..split].to_vec();
    launch_args.push("--remote-debugging-address=127.0.0.1".into());
    launch_args.push(format!("--remote-debugging-port={port}"));
    launch_args.extend_from_slice(&args[split..]);
    let result = start(&launch_args, session_token.as_deref());
    let start_time = result
        .as_ref()
        .ok()
        .and_then(|pid| process::antigravity_process_start_time(*pid));
    let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
    state.remove_in_flight(&key, port);
    if let Ok(pid) = result.as_ref() {
        state.prune_exited_with_profile(&key, Some(effective_profile));
        state.track_launch(
            key.clone(),
            effective_profile.to_owned(),
            ManagedPort {
                pid: *pid,
                start_time,
                port,
                session_token,
            },
        );
    } else {
        state.persist();
    }
    result
}

/// Without reliable ownership data, a legacy Composer ephemeral loopback signature
/// (>= 32768) is skipped while well-known fixed user ports (such as 9222) are
/// preserved. Explicit launch arguments are handled separately by the caller.
pub(crate) fn is_cockpit_managed_debug_args(
    profile: &str,
    pid: u32,
    start_time: Option<u64>,
    debug: &process::SafeDebugArgs,
) -> bool {
    let key = managed_port_profile_key(profile);
    let mut state = managed_ports()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let skipped = state.check_and_reconcile_debug_args_using(&key, pid, start_time, debug, || {
        process::probe_antigravity_composer_session_token(pid, start_time)
    });
    state.ensure_tracking_baseline();
    skipped
}

pub(super) fn prune_exited_profiles(profiles: &[String]) {
    let mut state = managed_ports()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if state.prune_closed_profiles(profiles) {
        state.persist();
    }
}

pub fn stop_all() {
    if let Some(state) = MANAGED_PORTS.get() {
        stop_attachments(&state.ports, &state.shutdown_registry);
    }
}

fn stop_attachments(
    state: &Mutex<ManagedPorts>,
    shutdown_registry: &Mutex<HashMap<String, ShutdownAttachmentEntry>>,
) {
    stop_attachments_with_registry_and_verifier(
        state,
        shutdown_registry,
        |profile, port, session_token| {
            matches!(
                process::probe_antigravity_desktop_port_owner(profile, port, session_token),
                process::DesktopPortOwnerProbe::Found { .. }
            )
        },
    );
}

#[cfg(test)]
fn stop_attachments_with_verifier(
    state: &Mutex<ManagedPorts>,
    verify_owner: impl Fn(&str, u16, Option<&str>) -> bool + Send + Sync + 'static,
) {
    let registry = state
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .shutdown_registry
        .clone();
    stop_attachments_with_registry_and_verifier(state, &registry, verify_owner);
}

enum PendingShutdownCleanup {
    Owned(Attachment),
    Detached(ShutdownAttachmentEntry),
}

fn stop_attachments_with_registry_and_verifier(
    state: &Mutex<ManagedPorts>,
    shutdown_registry: &Mutex<HashMap<String, ShutdownAttachmentEntry>>,
    verify_owner: impl Fn(&str, u16, Option<&str>) -> bool + Send + Sync + 'static,
) {
    // Start the bounded shutdown deadline BEFORE touching any lock or process probe so
    // exit hooks never stall behind a concurrent launch/switch holding ManagedPorts.
    let deadline = Instant::now() + SHUTDOWN_CLEANUP_TIMEOUT;
    let pending: Vec<PendingShutdownCleanup> = match state.try_lock() {
        Ok(mut locked) => {
            shutdown_registry
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clear();
            locked
                .attachments
                .drain()
                .map(|(_, attachment)| {
                    if !attachment.task.inner().is_finished() {
                        attachment.task.abort();
                    }
                    PendingShutdownCleanup::Owned(attachment)
                })
                .collect()
        }
        Err(std::sync::TryLockError::Poisoned(error)) => {
            shutdown_registry
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clear();
            error
                .into_inner()
                .attachments
                .drain()
                .map(|(_, attachment)| {
                    if !attachment.task.inner().is_finished() {
                        attachment.task.abort();
                    }
                    PendingShutdownCleanup::Owned(attachment)
                })
                .collect()
        }
        Err(std::sync::TryLockError::WouldBlock) => shutdown_registry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .drain()
            .map(|(_, entry)| {
                entry.abort_handle.abort();
                PendingShutdownCleanup::Detached(entry)
            })
            .collect(),
    };
    if pending.is_empty() {
        return;
    }

    let verifier = Arc::new(verify_owner);
    let (done, completion) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn(async move {
        let cleanup = async {
            let Ok(client) = Client::builder().no_proxy().build() else {
                return;
            };
            futures_util::future::join_all(pending.into_iter().map(|item| {
                let client = &client;
                let verifier = verifier.clone();
                async move {
                    // Wait for cancellation so the poller cannot reinstall anything after cleanup.
                    let (profile, port, token) = match item {
                        PendingShutdownCleanup::Owned(attachment) => {
                            let _ = attachment.task.await;
                            (
                                attachment.profile,
                                attachment.record.port,
                                attachment.record.session_token,
                            )
                        }
                        PendingShutdownCleanup::Detached(entry) => {
                            let notified = entry.exited.notified();
                            if !entry.finished.load(std::sync::atomic::Ordering::Acquire) {
                                notified.await;
                            }
                            (entry.profile, entry.port, entry.session_token)
                        }
                    };
                    let still_owned = tokio::task::spawn_blocking(move || {
                        verifier(&profile, port, token.as_deref())
                    })
                    .await
                    .unwrap_or(false);
                    if !still_owned {
                        return;
                    }
                    let Some(targets) =
                        app_cdp::query_targets(client, port, is_chat_target).await
                    else {
                        return;
                    };
                    futures_util::future::join_all(targets.iter().map(|target| {
                        app_cdp::evaluate_target::<bool>(target, DISPOSE_SCRIPT, false)
                    }))
                    .await;
                }
            }))
            .await;
        };
        let _ = tokio::time::timeout_at(deadline.into(), cleanup).await;
        let _ = done.send(());
    });
    // The synchronous exit hooks can terminate the process as soon as they return.
    let _ = completion.recv_timeout(deadline.saturating_duration_since(Instant::now()));
}

fn is_chat_target(target: &app_cdp::CdpTarget) -> bool {
    target.target_type.as_deref() == Some("page")
        && target.url.as_deref().is_some_and(|raw| {
            reqwest::Url::parse(raw).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.host_str() == Some("127.0.0.1")
                    && url.port().is_some()
            })
        })
}

async fn attach(
    key: String,
    profile: String,
    port: u16,
    session_token: Option<String>,
    finished: Arc<std::sync::atomic::AtomicBool>,
    exited: Arc<tokio::sync::Notify>,
) {
    let _exit_guard = NotifyOnDrop { finished, exited };
    let Ok(client) = Client::builder().no_proxy().build() else {
        return;
    };
    let mut last_connection = Instant::now();
    let mut attachment_ready = false;
    let mut verified_owner: Option<VerifiedPortOwner> = None;
    let mut owner_verify_started: Option<Instant> = None;
    let mut preferences_pending = true;
    let preferences_deadline = Instant::now() + CONNECTION_GRACE;
    let mut preferences_target: Option<app_cdp::CdpTarget> = None;
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        if app_lifecycle::is_shutdown_started() {
            continue;
        }
        let Some(targets) = app_cdp::query_targets(&client, port, is_chat_target).await else {
            verified_owner = None;
            if last_connection.elapsed() >= CONNECTION_GRACE {
                if !attachment_ready {
                    logger::log_warn("[Antigravity Composer] 启动后未连接到本地调试窗口");
                }
                return;
            }
            continue;
        };
        last_connection = Instant::now();
        let current_owner = verified_owner;
        let mut verify_started = owner_verify_started;
        let now = Instant::now();
        let key_owned = key.clone();
        let profile_owned = profile.clone();
        let token_owned = session_token.clone();
        let (step, next_verify_started) = tokio::task::spawn_blocking(move || {
            let step = step_owner_verification(
                current_owner,
                &mut verify_started,
                now,
                CONNECTION_GRACE,
                |owner| {
                    process::antigravity_process_start_time(owner.pid) == owner.start_time
                        && process::is_antigravity_desktop_port_listener_owned(owner.pid, port)
                },
                || reconcile_live_port_owner(&key_owned, &profile_owned, port, token_owned.as_deref()),
            );
            (step, verify_started)
        })
        .await
        .unwrap_or((OwnerVerificationStep::Defer, owner_verify_started));
        owner_verify_started = next_verify_started;
        match step {
            OwnerVerificationStep::Verified(owner) => {
                verified_owner = Some(owner);
            }
            OwnerVerificationStep::Defer => {
                verified_owner = None;
                continue;
            }
            OwnerVerificationStep::Stop { timed_out } => {
                if timed_out {
                    if preferences_pending {
                        logger::log_warn("[Antigravity Preferences] 启动后未能确认客户端偏好设置");
                    }
                    logger::log_warn(
                        "[Antigravity Composer] 启动后持续无法确认本地调试端口归属，已停止附加",
                    );
                }
                return;
            }
        }
        if targets.is_empty() {
            continue;
        }
        let user_config = config::get_user_config();
        if preferences_pending && Instant::now() >= preferences_deadline {
            logger::log_warn("[Antigravity Preferences] 启动后未能确认客户端偏好设置");
            preferences_pending = false;
        }
        if preferences_pending {
            let preferences = json!({
                "layout": user_config.antigravity_desktop_layout,
                "permission": user_config.antigravity_desktop_permission,
            });
            let script = include_str!("antigravity_launch_preferences.js");
            let expression = format!("({script})({preferences})");
            let candidates = preferences_target
                .as_ref()
                .map(std::slice::from_ref)
                .unwrap_or(&targets);
            for target in candidates {
                match app_cdp::evaluate_target::<String>(target, &expression, false)
                    .await
                    .as_deref()
                {
                    Some("applying") => {
                        preferences_target = Some(target.clone());
                        break;
                    }
                    Some("applied") => {
                        preferences_pending = false;
                        break;
                    }
                    Some(
                        status @ ("restricted"
                        | "layout_restricted"
                        | "permission_restricted"
                        | "unsupported"
                        | "failed"),
                    ) => {
                        logger::log_warn(&format!(
                            "[Antigravity Preferences] 客户端偏好设置结果: {status}"
                        ));
                        preferences_pending = false;
                        break;
                    }
                    _ => {}
                }
            }
        }
        let settings = user_config
            .antigravity_desktop_quota_capsule_enabled
            .then(|| script_settings(&user_config.language));
        let composer_refresh = match &settings {
            Some(settings) => {
                format!("window.__cockpitAntigravityComposer?.refresh?.({settings}) ?? false")
            }
            None => "window.__cockpitAntigravityComposer?.dispose?.() ?? false".into(),
        };
        let chinese_enabled = user_config.antigravity_desktop_chinese_enabled;
        let refresh = format!(
            "[{composer_refresh}, \
             window.__cockpitAntigravityLocalization?.setEnabled({chinese_enabled}) ?? {}]",
            !chinese_enabled
        );
        let install = settings.as_ref().map(build_script);
        let results = futures_util::future::join_all(targets.iter().map(|target| async {
            let (status_ready, language_ready) =
                app_cdp::evaluate_target::<(bool, bool)>(target, &refresh, false)
                    .await
                    .unwrap_or_default();
            let status_ready = if let Some(script) = install.as_deref() {
                status_ready
                    || app_cdp::evaluate_target::<bool>(target, script, false).await == Some(true)
            } else {
                false
            };
            if !language_ready && chinese_enabled {
                app_cdp::evaluate_target::<bool>(target, LOCALIZATION_SCRIPT, false).await;
            }
            status_ready
        }))
        .await;
        attachment_ready |= settings.is_none() || results.into_iter().any(|ready| ready);
    }
}

fn script_settings(locale: &str) -> serde_json::Value {
    let tr = |key| i18n::translate(locale, key, &[]);
    json!({
        "title": tr("common.codexUsage.title"),
        "context": tr("common.codexUsage.contextShort"),
        "token": tr("common.codexUsage.token"),
        "noData": tr("common.noData"),
        "missing": tr("settings.general.codexAppUiInjectionMissingLabel"),
        "responseSpeed": tr("common.codexUsage.responseSpeed"),
        "overallSpeed": tr("common.codexUsage.overallSpeedWithThinking"),
        "streamingSpeed": tr("common.codexUsage.streamingSpeed"),
        "firstResponse": tr("common.codexUsage.firstResponse"),
        "weekly": tr("settings.general.codexAppUiInjectionWeeklyLabel"),
        "fiveHour": tr("settings.general.codexAppUiInjectionFiveHourLabel"),
        "close": tr("common.close"),
        "unknown": tr("common.unknown"),
        "quota": tr("common.codexUsage.quotaTitle"),
        "locale": locale,
    })
}

fn build_script(settings: &serde_json::Value) -> String {
    let styles = json!([
        include_str!("codex_app_injection_footer.css"),
        include_str!("antigravity_composer_status.css"),
    ]);
    let script = include_str!("antigravity_composer_status.js");
    let data = include_str!("antigravity_composer_data.js");
    let context_usage = include_str!("composer_context_usage.js");
    format!("({script})({settings}, {data}, {styles}, {context_usage})")
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::{AntigravityDesktopLayout, AntigravityDesktopPermission};

    fn loopback_debug(port: u16) -> process::SafeDebugArgs {
        process::SafeDebugArgs {
            port,
            address: Some("127.0.0.1".into()),
        }
    }

    #[test]
    fn default_profile_aliases_use_the_same_managed_port_key() {
        let path = antigravity_paths::legacy_default_user_data_dir().unwrap();
        let path = path.to_str().unwrap();
        let with_separator = format!("{path}{}", std::path::MAIN_SEPARATOR);
        #[cfg(windows)]
        let with_separator = with_separator.to_uppercase();
        let aliases = ["", " \t", path, &with_separator];

        for registered in aliases {
            for queried in aliases {
                assert_eq!(
                    managed_port_profile_key(registered),
                    managed_port_profile_key(queried)
                );
            }
        }
    }

    #[test]
    fn missing_corrupt_or_unsaved_ownership_only_filters_the_legacy_signature() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let check = |state: &mut ManagedPorts| {
            for (debug, skipped) in [
                (loopback_debug(54321), true),
                (loopback_debug(9222), false),
                (loopback_debug(0), false),
                (
                    process::SafeDebugArgs {
                        port: 9222,
                        address: None,
                    },
                    false,
                ),
                (
                    process::SafeDebugArgs {
                        port: 9222,
                        address: Some("localhost".into()),
                    },
                    false,
                ),
            ] {
                assert_eq!(
                    state.check_and_reconcile_debug_args("profile", 1, Some(123), &debug),
                    skipped
                );
            }
        };
        check(&mut ManagedPorts::load(Some(path.clone())));
        std::fs::write(&path, "{corrupt").unwrap();
        check(&mut ManagedPorts::load(Some(path.clone())));

        std::fs::write(&path, r#"{"tracked_since_unix":123,"profiles":{}}"#).unwrap();
        let mut valid = ManagedPorts::load(Some(path));
        assert!(!valid.check_and_reconcile_debug_args(
            "profile",
            1,
            Some(123),
            &loopback_debug(54321)
        ));
        assert!(valid.check_and_reconcile_debug_args(
            "profile",
            1,
            None,
            &loopback_debug(54321)
        ));
        valid.path = Some(directory.path().to_owned());
        valid.persist();
        assert!(!valid.storage_available);
        check(&mut valid);
    }

    #[test]
    fn reads_single_record_format_and_preserves_all_process_identities() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        std::fs::write(
            &path,
            r#"{"profile":{"pid":1,"start_time":123,"port":54321}}"#,
        )
        .unwrap();
        let mut state = ManagedPorts::load(Some(path.clone()));
        let records = state.records.get_mut("profile").unwrap();
        records.push(ManagedPort {
            pid: 2,
            start_time: Some(124),
            port: 54322,
            session_token: None,
        });
        state.persist();
        let mut reloaded = ManagedPorts::load(Some(path));
        assert_eq!(reloaded.records["profile"].len(), 2);
        assert!(reloaded.check_and_reconcile_debug_args(
            "profile",
            1,
            Some(123),
            &loopback_debug(54321)
        ));
        assert!(reloaded.check_and_reconcile_debug_args(
            "profile",
            2,
            Some(124),
            &loopback_debug(54322)
        ));
        assert!(reloaded.check_and_reconcile_debug_args(
            "profile",
            1,
            None,
            &loopback_debug(54321)
        ));
    }

    #[test]
    fn saving_profile_b_does_not_turn_an_old_profile_a_port_into_a_user_port() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        let profile_b = "profile-b";
        let key_b = managed_port_profile_key(profile_b);
        let debug = loopback_debug(54321);
        assert!(state
            .lock()
            .unwrap()
            .check_and_reconcile_debug_args("profile-a", 1, Some(1), &debug));
        let earliest = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let pid = std::process::id();
        launch_with_attachment(&state, profile_b, &[], true, |_, _| Ok(pid)).unwrap();
        let latest = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        state.lock().unwrap().abort_attachment(&key_b);
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        let tracked_since = reloaded.tracked_since_unix.unwrap();
        assert!((earliest..=latest).contains(&tracked_since));
        assert!(reloaded.check_and_reconcile_debug_args(
            "profile-a",
            1,
            Some(tracked_since - 1),
            &debug
        ));
        assert!(!reloaded.check_and_reconcile_debug_args(
            "profile-a",
            1,
            Some(tracked_since),
            &debug
        ));
        let record = reloaded.records[&key_b][0].clone();
        assert_eq!(record.pid, pid);
        assert!(reloaded.check_and_reconcile_debug_args(
            &key_b,
            pid,
            record.start_time,
            &loopback_debug(record.port)
        ));
        reloaded.persist();
        assert_eq!(
            ManagedPorts::load(Some(path)).tracked_since_unix,
            Some(tracked_since)
        );
    }

    #[test]
    fn pending_port_is_persisted_during_start_and_cleared_even_if_start_fails() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let now = current_unix_secs();
        std::fs::write(&path, format!(r#"{{"tracked_since_unix":{},"profiles":{{}}}}"#, now - 10))
            .unwrap();
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        let profile = "pending-profile";
        let key = managed_port_profile_key(profile);
        let mut assigned = None;
        let result = launch_with_attachment_options(
            &state,
            profile,
            &[],
            true,
            false,
            |args, session| {
                let token = session.expect("composer launch must mint a session token").to_owned();
                let debug = process::SafeDebugArgs::parse(args).unwrap();
                let other_port = loopback_debug(if debug.port == 9222 { 9223 } else { 9222 });
                std::thread::scope(|scope| {
                    scope.spawn(|| {
                        let mut state = state.lock().unwrap();
                        assert!(state.check_and_reconcile_debug_args(&key, 11, Some(now), &debug));
                        assert!(!state.check_and_reconcile_debug_args(
                            "another-profile",
                            11,
                            Some(now),
                            &debug
                        ));
                        assert!(!state.check_and_reconcile_debug_args(
                            &key,
                            11,
                            Some(now),
                            &other_port
                        ));
                        assert!(state.records.is_empty());
                    });
                });
                // Simulates Cockpit exiting after spawning the client, before track_launch.
                let mut reloaded = ManagedPorts::load(Some(path.clone()));
                // Unrelated profiles and clients started before the pending launch was created
                // are not blocked.
                assert!(!reloaded.check_and_reconcile_debug_args(
                    "another-profile",
                    11,
                    Some(now),
                    &debug
                ));
                assert!(!reloaded.check_and_reconcile_debug_args(
                    &key,
                    11,
                    Some(now.saturating_sub(10)),
                    &debug
                ));
                // Unreadable env fails closed while keeping the pending marker intact.
                assert!(reloaded.check_and_reconcile_debug_args(&key, 11, Some(now), &debug));
                assert_eq!(reloaded.recovered_pending[&key].len(), 1);
                // Reconciling with the matching session token promotes it to records and clears pending.
                assert!(reloaded.check_and_reconcile_debug_args_using(
                    &key,
                    11,
                    Some(now),
                    &debug,
                    || process::ComposerSessionTokenProbe::Present(token.clone()),
                ));
                assert!(reloaded.recovered_pending.is_empty());
                assert_eq!(reloaded.records[&key].len(), 1);
                assert_eq!(
                    reloaded.records[&key][0].session_token.as_deref(),
                    Some(token.as_str())
                );
                assigned = Some(debug);
                Err("launch failed".into())
            },
        );
        assert_eq!(result, Err("launch failed".into()));
        let debug = assigned.unwrap();
        let mut state = state.lock().unwrap();
        assert!(state.in_flight_launches.is_empty());
        assert!(!state.check_and_reconcile_debug_args(&key, 11, Some(now), &debug));
        let mut reloaded = ManagedPorts::load(Some(path));
        assert!(!reloaded.check_and_reconcile_debug_args(&key, 11, Some(now), &debug));
    }

    #[test]
    fn failed_pre_start_persist_skips_composer_port_allocation() {
        let directory = tempfile::tempdir().unwrap();
        let unwritable_path = directory.path().to_owned();
        let state = Mutex::new(ManagedPorts::load(Some(unwritable_path)));
        let args = ["--reuse-window".into()];
        let pid = launch_with_attachment(&state, "profile", &args, true, |actual, managed| {
            assert!(!managed);
            assert_eq!(actual, args);
            Ok(42)
        })
        .unwrap();
        assert_eq!(pid, 42);
        let state = state.lock().unwrap();
        assert!(state.in_flight_launches.is_empty());
        assert!(state.records.is_empty());
    }

    #[test]
    fn post_start_persist_failure_keeps_pre_start_pending_port_on_disk() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let now = current_unix_secs();
        std::fs::write(&path, format!(r#"{{"tracked_since_unix":{},"profiles":{{}}}}"#, now - 10))
            .unwrap();
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        let pid = std::process::id();
        let mut assigned = None;
        let mut minted_token = None;
        launch_with_attachment_options(
            &state,
            "profile",
            &[],
            true,
            false,
            |args, session| {
                minted_token = session.map(str::to_owned);
                assigned = process::SafeDebugArgs::parse(args);
                // Break only the post-start write by redirecting state.path to a directory.
                state.lock().unwrap().path = Some(directory.path().to_owned());
                Ok(pid)
            },
        )
        .unwrap();
        let debug = assigned.unwrap();
        let token = minted_token.unwrap();
        let key = managed_port_profile_key("profile");
        state.lock().unwrap().abort_attachment(&key);
        // The pre-start pending entry remains on disk even after post-start write failure.
        let mut reloaded = ManagedPorts::load(Some(path));
        assert!(!reloaded.check_and_reconcile_debug_args("other-profile", pid, Some(now), &debug));
        assert!(reloaded.check_and_reconcile_debug_args_using(
            &key,
            pid,
            Some(now),
            &debug,
            || process::ComposerSessionTokenProbe::Present(token.clone()),
        ));
        assert_eq!(reloaded.records[&key][0].pid, pid);
    }

    #[test]
    fn disabled_composer_establishes_tracking_baseline_for_manual_loopback_ports() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        launch_with_attachment(&state, "", &[], false, |actual, managed| {
            assert!(!managed);
            assert!(actual.is_empty());
            Ok(99)
        })
        .unwrap();
        let mut reloaded = ManagedPorts::load(Some(path));
        let baseline = reloaded.tracked_since_unix.expect("baseline persisted");
        assert!(reloaded.storage_available);
        assert!(reloaded.check_and_reconcile_debug_args(
            "profile",
            100,
            Some(baseline - 1),
            &loopback_debug(54321)
        ));
        assert!(!reloaded.check_and_reconcile_debug_args(
            "profile",
            100,
            Some(baseline - 1),
            &loopback_debug(9222)
        ));
        assert!(!reloaded.check_and_reconcile_debug_args(
            "profile",
            100,
            Some(baseline),
            &loopback_debug(54321)
        ));
        assert!(!reloaded.check_and_reconcile_debug_args(
            "profile",
            100,
            Some(baseline),
            &loopback_debug(9222)
        ));
    }

    #[test]
    fn extra_args_profile_overrides_get_distinct_keys_and_live_attachments() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile_a = directory.path().join("profile-a");
        let profile_b = directory.path().join("profile-b");
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        let pid = std::process::id();
        let start_time = process::antigravity_process_start_time(pid).unwrap();
        state.lock().unwrap().tracked_since_unix = Some(start_time);

        let args_a = [format!("--user-data-dir={}", profile_a.display())];
        let args_b = [format!("--user-data-dir={}", profile_b.display())];
        let mut debug_a = None;
        let mut debug_b = None;
        launch_with_attachment(&state, "", &args_a, true, |actual, managed| {
            assert!(managed);
            debug_a = process::SafeDebugArgs::parse(actual);
            Ok(pid)
        })
        .unwrap();
        launch_with_attachment(&state, "", &args_b, true, |actual, managed| {
            assert!(managed);
            debug_b = process::SafeDebugArgs::parse(actual);
            Ok(pid)
        })
        .unwrap();

        let key_a = managed_port_profile_key(profile_a.to_str().unwrap());
        let key_b = managed_port_profile_key(profile_b.to_str().unwrap());
        assert_ne!(key_a, key_b);
        {
            let mut locked = state.lock().unwrap();
            assert_eq!(locked.attachments[&key_a].record.port, debug_a.as_ref().unwrap().port);
            assert_eq!(locked.attachments[&key_b].record.port, debug_b.as_ref().unwrap().port);
            locked.abort_attachment(&key_a);
            locked.abort_attachment(&key_b);
        }

        let mut reloaded = ManagedPorts::load(Some(path));
        assert!(reloaded.check_and_reconcile_debug_args(
            &key_a,
            pid,
            Some(start_time),
            debug_a.as_ref().unwrap()
        ));
        assert!(reloaded.check_and_reconcile_debug_args(
            &key_b,
            pid,
            Some(start_time),
            debug_b.as_ref().unwrap()
        ));
        assert!(!reloaded.check_and_reconcile_debug_args(
            &key_a,
            pid + 1,
            Some(start_time),
            debug_a.as_ref().unwrap()
        ));
    }

    #[test]
    fn self_restarted_client_pid_inherits_composer_port_ownership() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_launcher_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_launcher_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(10));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_launcher_pid,
                start_time: Some(live_start.saturating_sub(5)),
                port: 54321,
                session_token: Some("session-handoff".into()),
            }],
        );
        state.persist();

        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(reloaded.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Present("session-handoff".into()),
        ));
        let persisted = ManagedPorts::load(Some(path));
        assert_eq!(persisted.records[&key][0].pid, live_pid);
        assert_eq!(persisted.records[&key][0].start_time, Some(live_start));
        assert_eq!(
            persisted.records[&key][0].session_token.as_deref(),
            Some("session-handoff")
        );
    }

    #[test]
    fn closing_instance_b_preserves_self_restarted_instance_a_ownership_and_poller() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile_a = directory.path().join("profile-a");
        let profile_b = directory.path().join("profile-b");
        let profile_a_str = profile_a.to_str().unwrap().to_owned();
        let profile_b_str = profile_b.to_str().unwrap().to_owned();
        let key_a = managed_port_profile_key(&profile_a_str);
        let key_b = managed_port_profile_key(&profile_b_str);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid_a = u32::MAX - 1;
        let exited_pid_b = u32::MAX - 2;
        assert_eq!(process::antigravity_process_exited(exited_pid_a), Some(true));
        assert_eq!(process::antigravity_process_exited(exited_pid_b), Some(true));

        let record_a = ManagedPort {
            pid: exited_pid_a,
            start_time: Some(live_start.saturating_sub(5)),
            port: 54321,
            session_token: Some("session-a".into()),
        };
        let record_b = ManagedPort {
            pid: exited_pid_b,
            start_time: Some(live_start.saturating_sub(5)),
            port: 54322,
            session_token: Some("session-b".into()),
        };
        let task_a = tauri::async_runtime::spawn(std::future::pending());
        let poller_a = task_a.inner().abort_handle();
        let task_b = tauri::async_runtime::spawn(std::future::pending());
        let poller_b = task_b.inner().abort_handle();

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(10));
        state.records.insert(key_a.clone(), vec![record_a.clone()]);
        state.records.insert(key_b.clone(), vec![record_b.clone()]);
        state.attachments.insert(
            key_a.clone(),
            Attachment {
                profile: profile_a_str.clone(),
                record: record_a,
                task: task_a,
            },
        );
        state.attachments.insert(
            key_b.clone(),
            Attachment {
                profile: profile_b_str.clone(),
                record: record_b,
                task: task_b,
            },
        );
        state.persist();

        // Closing B must prune only B and must not drop A's ownership or abort A's poller.
        assert!(state.prune_closed_profiles_using(
            std::slice::from_ref(&profile_b_str),
            |_, _, _| process::DesktopPortOwnerProbe::ConfirmedAbsent,
        ));
        state.persist();
        assert!(!state.records.contains_key(&key_b));
        assert!(!state.attachments.contains_key(&key_b));
        assert_eq!(state.records[&key_a][0].port, 54321);
        assert!(state.attachments.contains_key(&key_a));
        assert!(!poller_a.is_finished());

        tauri::async_runtime::block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                while !poller_b.is_finished() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        });
        state.abort_attachment(&key_a);

        // Subsequently switching A still recognizes and reconciles A's self-restarted PID.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(reloaded.check_and_reconcile_debug_args_using(
            &key_a,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Present("session-a".into()),
        ));
        let persisted = ManagedPorts::load(Some(path));
        assert_eq!(persisted.records[&key_a][0].pid, live_pid);
        assert_eq!(persisted.records[&key_a][0].start_time, Some(live_start));
    }

    #[test]
    fn recovered_pending_survives_indeterminate_close_and_post_reload_self_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().join("crash-profile");
        let profile_str = profile.to_str().unwrap().to_owned();
        let key = managed_port_profile_key(&profile_str);
        let now = current_unix_secs();
        let port = 54329;

        // Simulate Cockpit exiting after writing pre-start pending ownership.
        let mut before_crash = ManagedPorts::load(Some(path.clone()));
        before_crash.tracked_since_unix = Some(now.saturating_sub(30));
        before_crash.in_flight_launches.insert(
            key.clone(),
            vec![PendingPort {
                port,
                created_at_unix: now.saturating_sub(10),
                session_token: Some("pending-token".into()),
            }],
        );
        assert!(before_crash.persist());

        // Reload after crash; an indeterminate close probe must NOT erase pending ownership.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(!reloaded.prune_closed_profiles_using(
            std::slice::from_ref(&profile_str),
            |_, _, _| process::DesktopPortOwnerProbe::Indeterminate,
        ));
        assert_eq!(reloaded.recovered_pending[&key].len(), 1);

        // Desktop self-restarts AFTER Cockpit reloaded, keeping the same ephemeral port & token.
        let self_restarted_start = now + 120;
        assert!(reloaded.check_and_reconcile_debug_args_using(
            &key,
            9999,
            Some(self_restarted_start),
            &loopback_debug(port),
            || process::ComposerSessionTokenProbe::Present("pending-token".into()),
        ));
        assert!(!reloaded.recovered_pending.contains_key(&key));
        assert_eq!(reloaded.records[&key][0].pid, 9999);

        // Separately verify Found promotes pending and ConfirmedAbsent releases it.
        let mut reloaded_found = ManagedPorts::load(Some(path.clone()));
        reloaded_found.recovered_pending.insert(
            key.clone(),
            vec![PendingPort {
                port,
                created_at_unix: now.saturating_sub(10),
                session_token: Some("pending-token".into()),
            }],
        );
        reloaded_found.records.clear();
        assert!(reloaded_found.prune_closed_profiles_using(
            std::slice::from_ref(&profile_str),
            |_, _, token| {
                assert_eq!(token, Some("pending-token"));
                process::DesktopPortOwnerProbe::Found {
                    pid: 8888,
                    start_time: Some(now + 5),
                }
            },
        ));
        assert!(!reloaded_found.recovered_pending.contains_key(&key));
        assert_eq!(reloaded_found.records[&key][0].pid, 8888);

        let mut reloaded_absent = ManagedPorts::load(Some(path));
        reloaded_absent.recovered_pending.insert(
            key.clone(),
            vec![PendingPort {
                port,
                created_at_unix: now.saturating_sub(10),
                session_token: Some("pending-token".into()),
            }],
        );
        reloaded_absent.records.clear();
        assert!(reloaded_absent.prune_closed_profiles_using(
            std::slice::from_ref(&profile_str),
            |_, _, _| process::DesktopPortOwnerProbe::ConfirmedAbsent,
        ));
        assert!(!reloaded_absent.recovered_pending.contains_key(&key));
        assert!(!reloaded_absent.check_and_reconcile_debug_args(
            &key,
            7777,
            Some(now + 300),
            &loopback_debug(port),
        ));
    }

    #[test]
    fn offline_long_running_desktop_self_restart_retains_composer_ownership() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(7200));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_pid,
                start_time: Some(live_start.saturating_sub(3600)),
                port: 54321,
                session_token: Some("offline-self-restart-token".into()),
            }],
        );
        state.persist();

        // Cockpit was offline while a long-running Desktop self-restarted hours later
        // inheriting its Composer session token. Ownership must reconcile to the new PID.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(reloaded.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Present("offline-self-restart-token".into()),
        ));
        let persisted = ManagedPorts::load(Some(path));
        assert_eq!(persisted.records[&key][0].pid, live_pid);
        assert_eq!(persisted.records[&key][0].start_time, Some(live_start));
    }

    #[test]
    fn external_quit_then_manual_port_reuse_without_cockpit_prune_preserves_user_port() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(7200));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_pid,
                start_time: Some(live_start.saturating_sub(3600)),
                port: 54321,
                session_token: Some("composer-token-1".into()),
            }],
        );
        state.persist();

        // User quit Desktop outside Cockpit (no ConfirmedAbsent prune ran) and manually
        // launched Desktop on 127.0.0.1:54321 without the Composer session token.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(!reloaded.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        let persisted = ManagedPorts::load(Some(path));
        assert!(!persisted.records.contains_key(&key));
    }

    #[test]
    fn released_composer_port_does_not_hijack_later_manual_port() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap().to_owned();
        let key = managed_port_profile_key(&profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(7200));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_pid,
                start_time: Some(live_start.saturating_sub(3600)),
                port: 54321,
                session_token: Some("composer-token-2".into()),
            }],
        );
        state.persist();

        // Once a close/launch probe confirms no Desktop holds the old port, the record
        // is removed and a later manual launch reusing 54321 is preserved as user-owned.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(reloaded.prune_closed_profiles_using(
            std::slice::from_ref(&profile),
            |_, _, token| {
                assert_eq!(token, Some("composer-token-2"));
                process::DesktopPortOwnerProbe::ConfirmedAbsent
            },
        ));
        reloaded.persist();

        let mut after_release = ManagedPorts::load(Some(path));
        assert!(!after_release.records.contains_key(&key));
        assert!(!after_release.check_and_reconcile_debug_args(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
        ));
    }

    #[test]
    fn manual_port_reuse_survives_prune_and_reconcile_before_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap().to_owned();
        let key = managed_port_profile_key(&profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(7200));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_pid,
                start_time: Some(live_start.saturating_sub(3600)),
                port: 54321,
                session_token: Some("composer-session-xyz".into()),
            }],
        );
        state.persist();

        // Simulate user quitting Desktop and manually starting a new Desktop on 127.0.0.1:54321
        // without the Composer session token. Prune runs BEFORE the next snapshot: the probe
        // rejects the mismatched/absent session token (ConfirmedAbsent), releasing the old record
        // instead of adopting live_pid.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(reloaded.prune_exited_with_profile_using(
            &key,
            Some(&profile),
            |_, port, expected_token| {
                assert_eq!(port, 54321);
                assert_eq!(expected_token, Some("composer-session-xyz"));
                process::DesktopPortOwnerProbe::ConfirmedAbsent
            },
        ));
        reloaded.persist();

        // A subsequent snapshot sees no stale record and preserves the user's manual port.
        let mut after_prune = ManagedPorts::load(Some(path));
        assert!(!after_prune.records.contains_key(&key));
        assert!(!after_prune.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Absent,
        ));
    }

    #[test]
    fn corrupted_port_store_recovers_conservative_baseline_for_future_manual_ports() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        std::fs::write(&path, "{corrupt json").unwrap();

        let mut state = ManagedPorts::load(Some(path.clone()));
        assert!(state.load_failed);
        assert!(!state.storage_available);

        // Even with Composer disabled, ensure_tracking_baseline recovers a fresh
        // conservative baseline so future manual debug launches are preserved while
        // pre-recovery processes stay conservatively treated.
        state.ensure_tracking_baseline();
        assert!(!state.load_failed);
        assert!(state.storage_available);
        let baseline = state.tracked_since_unix.unwrap();
        assert!(state.check_and_reconcile_debug_args(
            &key,
            std::process::id(),
            Some(baseline.saturating_sub(1)),
            &loopback_debug(54321),
        ));
        assert!(!state.check_and_reconcile_debug_args(
            &key,
            std::process::id(),
            Some(baseline.saturating_sub(1)),
            &loopback_debug(9222),
        ));
        assert!(!state.check_and_reconcile_debug_args_using(
            &key,
            std::process::id(),
            Some(baseline),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(!state.check_and_reconcile_debug_args_using(
            &key,
            std::process::id(),
            Some(baseline),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        // Even after store corruption and baseline rebuild, a Cockpit-launched Desktop
        // carrying its port-bound session token stays Composer-owned for that assigned port,
        // while a child inheriting the token on a different manual port preserves the manual port.
        let token_for_54321 = format_composer_session_token(54321);
        assert!(state.check_and_reconcile_debug_args_using(
            &key,
            std::process::id(),
            Some(baseline.saturating_add(60)),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Present(token_for_54321.clone()),
        ));
        assert!(!state.check_and_reconcile_debug_args_using(
            &key,
            std::process::id(),
            Some(baseline.saturating_add(60)),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Present(token_for_54321.clone()),
        ));

        // Verify live owner re-verification on port rebinding and Indeterminate timeout.
        let t0 = Instant::now();
        let mut verify_started = None;
        let owner_v1 = VerifiedPortOwner {
            pid: 101,
            start_time: Some(500),
        };
        assert_eq!(
            step_owner_verification(
                None,
                &mut verify_started,
                t0,
                CONNECTION_GRACE,
                |_| false,
                || process::DesktopPortOwnerProbe::Found {
                    pid: 101,
                    start_time: Some(500),
                },
            ),
            OwnerVerificationStep::Verified(owner_v1)
        );
        // Same live PID+start_time stays verified without re-probing.
        assert_eq!(
            step_owner_verification(
                Some(owner_v1),
                &mut verify_started,
                t0 + Duration::from_secs(2),
                CONNECTION_GRACE,
                |owner| owner == owner_v1,
                || panic!("live verified owner should not re-probe"),
            ),
            OwnerVerificationStep::Verified(owner_v1)
        );
        // If verified Desktop exits and another Desktop reuses the port between polls,
        // re-probe detects ConfirmedAbsent and immediately stops without injecting.
        assert_eq!(
            step_owner_verification(
                Some(owner_v1),
                &mut verify_started,
                t0 + Duration::from_secs(4),
                CONNECTION_GRACE,
                |_| false,
                || process::DesktopPortOwnerProbe::ConfirmedAbsent,
            ),
            OwnerVerificationStep::Stop { timed_out: false }
        );
        // Persistent Indeterminate while CDP stays reachable defers until CONNECTION_GRACE,
        // then stops with timed_out=true instead of looping forever.
        let mut indeterminate_started = None;
        assert_eq!(
            step_owner_verification(
                None,
                &mut indeterminate_started,
                t0,
                CONNECTION_GRACE,
                |_| false,
                || process::DesktopPortOwnerProbe::Indeterminate,
            ),
            OwnerVerificationStep::Defer
        );
        assert_eq!(
            step_owner_verification(
                None,
                &mut indeterminate_started,
                t0 + CONNECTION_GRACE - Duration::from_secs(1),
                CONNECTION_GRACE,
                |_| false,
                || process::DesktopPortOwnerProbe::Indeterminate,
            ),
            OwnerVerificationStep::Defer
        );
        assert_eq!(
            step_owner_verification(
                None,
                &mut indeterminate_started,
                t0 + CONNECTION_GRACE,
                CONNECTION_GRACE,
                |_| false,
                || process::DesktopPortOwnerProbe::Indeterminate,
            ),
            OwnerVerificationStep::Stop { timed_out: true }
        );
    }

    #[test]
    fn untagged_legacy_record_never_hands_off_across_pids_and_preserves_pre_baseline_9222() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_old_pid = u32::MAX - 2;
        assert_eq!(process::antigravity_process_exited(exited_old_pid), Some(true));

        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(10));
        state.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_old_pid,
                start_time: Some(live_start.saturating_sub(30)),
                port: 9222,
                session_token: None,
            }],
        );
        state.persist();

        // An exited untagged record (session_token: None) must NOT adopt a different PID
        // reusing port 9222; it must be dropped so the user's manual port is preserved.
        let mut reloaded = ManagedPorts::load(Some(path.clone()));
        assert!(!reloaded.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(!reloaded.records.contains_key(&key));

        // Similarly, pruning an exited untagged record drops it instead of adopting a new PID.
        reloaded.records.insert(
            key.clone(),
            vec![ManagedPort {
                pid: exited_old_pid,
                start_time: Some(live_start.saturating_sub(30)),
                port: 9222,
                session_token: None,
            }],
        );
        assert!(reloaded.prune_exited_with_profile_using(&key, Some(profile), |_, _, _| {
            panic!("untagged exited record must not probe or adopt a different PID")
        }));
        assert!(!reloaded.records.contains_key(&key));

        // Before baseline is established (fresh upgrade), pre-baseline fixed 9222 is preserved
        // while pre-baseline legacy ephemeral 54321 is skipped without writing unproven records.
        let fresh_path = directory.path().join("fresh-upgrade.json");
        let mut fresh = ManagedPorts::load(Some(fresh_path));
        assert!(!fresh.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(fresh.check_and_reconcile_debug_args_using(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(fresh.records.is_empty());
    }

    #[test]
    fn unresolvable_extra_profile_override_skips_composer_without_polluting_default() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let state = Mutex::new(ManagedPorts::load(Some(path)));
        let finished_task = tauri::async_runtime::spawn(async {});
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !finished_task.inner().is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(finished_task.inner().is_finished());
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));
        let exited_absent_task = tauri::async_runtime::spawn(std::future::pending());
        let exited_absent_abort = exited_absent_task.inner().abort_handle();
        let exited_indeterminate_task = tauri::async_runtime::spawn(std::future::pending());
        let live_task = tauri::async_runtime::spawn(std::future::pending());
        {
            let mut locked = state.lock().unwrap();
            locked.attachments.insert(
                "finished-profile".into(),
                Attachment {
                    profile: "finished-profile".into(),
                    record: ManagedPort {
                        pid: exited_pid,
                        start_time: Some(10),
                        port: 54321,
                        session_token: None,
                    },
                    task: finished_task,
                },
            );
            let absent_record = ManagedPort {
                pid: exited_pid,
                start_time: Some(10),
                port: 54323,
                session_token: Some("token-absent".into()),
            };
            locked
                .records
                .insert("exited-absent".into(), vec![absent_record.clone()]);
            locked.attachments.insert(
                "exited-absent".into(),
                Attachment {
                    profile: "exited-absent".into(),
                    record: absent_record,
                    task: exited_absent_task,
                },
            );
            let indet_record = ManagedPort {
                pid: exited_pid,
                start_time: Some(10),
                port: 54324,
                session_token: Some("token-indet".into()),
            };
            locked
                .records
                .insert("exited-indeterminate".into(), vec![indet_record.clone()]);
            locked.attachments.insert(
                "exited-indeterminate".into(),
                Attachment {
                    profile: "exited-indeterminate".into(),
                    record: indet_record,
                    task: exited_indeterminate_task,
                },
            );
            locked.attachments.insert(
                "live-profile".into(),
                Attachment {
                    profile: "live-profile".into(),
                    record: ManagedPort {
                        pid: std::process::id(),
                        start_time: process::antigravity_process_start_time(std::process::id()),
                        port: 54322,
                        session_token: None,
                    },
                    task: live_task,
                },
            );
        }

        let args = ["--user-data-dir=relative/profile".into()];
        let pid = launch_with_attachment_options_using(
            &state,
            "",
            &args,
            true,
            false,
            |profile, _, _| {
                if profile == "exited-absent" {
                    process::DesktopPortOwnerProbe::ConfirmedAbsent
                } else {
                    process::DesktopPortOwnerProbe::Indeterminate
                }
            },
            |actual, session| {
                assert!(session.is_none());
                assert_eq!(actual, args);
                Ok(42)
            },
        )
        .unwrap();
        assert_eq!(pid, 42);
        tauri::async_runtime::block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                while !exited_absent_abort.is_finished() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        });
        let mut locked = state.lock().unwrap();
        assert!(!locked.attachments.contains_key("finished-profile"));
        assert!(!locked.attachments.contains_key("exited-absent"));
        assert!(!locked.records.contains_key("exited-absent"));
        assert!(locked.attachments.contains_key("exited-indeterminate"));
        assert!(locked.records.contains_key("exited-indeterminate"));
        assert!(locked.attachments.contains_key("live-profile"));
        assert!(!locked.records.contains_key(&managed_port_profile_key("")));
        locked.abort_attachment("exited-indeterminate");
        locked.abort_attachment("live-profile");
    }

    #[test]
    fn managed_desktop_profile_precedence_keeps_concurrent_instances_on_distinct_keys() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile_a = directory.path().join("desktop-a");
        let profile_b = directory.path().join("desktop-b");
        let profile_a_str = profile_a.to_str().unwrap();
        let profile_b_str = profile_b.to_str().unwrap();
        let key_a = managed_port_profile_key(profile_a_str);
        let key_b = managed_port_profile_key(profile_b_str);
        let pid = std::process::id();
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));

        let mut port_b = None;
        launch_with_attachment_options(
            &state,
            profile_b_str,
            &[],
            true,
            true,
            |actual, session| {
                assert!(session.is_some());
                port_b = process::SafeDebugArgs::parse(actual).map(|d| d.port);
                Ok(pid)
            },
        )
        .unwrap();

        let conflicting_args = [
            format!("--user-data-dir={profile_b_str}"),
            " -- ".into(),
            "workspace".into(),
        ];
        let mut port_a = None;
        launch_with_attachment_options(
            &state,
            profile_a_str,
            &conflicting_args,
            true,
            true,
            |actual, session| {
                assert!(session.is_some());
                if cfg!(windows) {
                    let sep = actual.iter().position(|arg| arg == " -- ").unwrap();
                    let port_pos = actual
                        .iter()
                        .position(|arg| arg.starts_with("--remote-debugging-port="))
                        .unwrap();
                    assert!(port_pos < sep);
                }
                port_a = process::SafeDebugArgs::parse(actual).map(|d| d.port);
                Ok(pid)
            },
        )
        .unwrap();

        let port_a = port_a.unwrap();
        let port_b = port_b.unwrap();
        assert_ne!(port_a, port_b);
        {
            let mut locked = state.lock().unwrap();
            assert_eq!(locked.attachments[&key_a].record.port, port_a);
            assert_eq!(locked.attachments[&key_b].record.port, port_b);
            assert!(!locked.attachments[&key_a].task.inner().is_finished());
            assert!(!locked.attachments[&key_b].task.inner().is_finished());
            locked.abort_attachment(&key_a);
            locked.abort_attachment(&key_b);
        }

        let reloaded = ManagedPorts::load(Some(path));
        assert_eq!(reloaded.records[&key_a][0].port, port_a);
        assert_eq!(reloaded.records[&key_b][0].port, port_b);
    }

    #[test]
    fn missing_start_time_still_registers_and_attaches_the_launched_port() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let mut assigned = None;
        launch_with_attachment(&state, profile, &[], true, |args, managed| {
            assert!(managed);
            assigned = process::SafeDebugArgs::parse(args);
            Ok(0) // No start time is available for this PID.
        })
        .unwrap();
        let debug = assigned.unwrap();
        let mut state = state.lock().unwrap();
        assert!(state.in_flight_launches.is_empty());
        assert_eq!(state.attachments[&key].record.port, debug.port);
        state.abort_attachment(&key);

        let mut reloaded = ManagedPorts::load(Some(path));
        let record = reloaded.records[&key][0].clone();
        assert_eq!(
            (record.pid, record.start_time, record.port),
            (0, None, debug.port)
        );
        let started = reloaded.tracked_since_unix;
        assert!(reloaded.check_and_reconcile_debug_args(&key, 0, started, &debug));
        assert!(!reloaded.check_and_reconcile_debug_args(&key, 1, started, &debug));
    }

    #[test]
    fn managed_port_is_persisted_and_matches_the_launched_process_after_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let pid = std::process::id();
        let start_time = process::antigravity_process_start_time(pid).unwrap();
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        state.lock().unwrap().tracked_since_unix = Some(start_time);
        let mut assigned = None;
        let args = ["--".into(), "file".into()];
        assert_eq!(
            launch_with_attachment(&state, profile, &args, true, |actual, managed| {
                assert!(managed);
                assert_eq!(actual[2..], args);
                assigned = process::SafeDebugArgs::parse(actual);
                Ok(pid)
            })
            .unwrap(),
            pid
        );
        state.lock().unwrap().abort_attachment(&key);

        let debug = assigned.unwrap();
        let mut restarted = ManagedPorts::load(Some(path));
        assert!(restarted.attachments.is_empty());
        assert!(restarted.check_and_reconcile_debug_args(&key, pid, Some(start_time), &debug));
        assert!(restarted.check_and_reconcile_debug_args(&key, pid, None, &debug));
        assert!(!restarted.check_and_reconcile_debug_args(&key, pid + 1, Some(start_time), &debug));
        assert!(!restarted.check_and_reconcile_debug_args(&key, pid, Some(start_time + 1), &debug));
        assert!(!restarted.check_and_reconcile_debug_args(
            &key,
            pid,
            Some(start_time),
            &loopback_debug(0)
        ));
        assert!(!restarted.check_and_reconcile_debug_args(
            &key,
            pid,
            Some(start_time),
            &process::SafeDebugArgs {
                port: debug.port,
                address: None
            },
        ));
    }

    #[test]
    fn short_lived_reuse_window_launch_keeps_the_main_record_and_poller() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let pid = std::process::id();
        let start_time = process::antigravity_process_start_time(pid);
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        launch_with_attachment(&state, profile, &[], true, |_, _| Ok(pid)).unwrap();
        let port = state.lock().unwrap().attachments[&key].record.port;
        let args = ["--reuse-window".into()];
        launch_with_attachment(&state, profile, &args, true, |actual, managed| {
            assert_eq!(actual[0], "--reuse-window");
            assert!(managed);
            // The launcher has already exited before Cockpit can look up its identity.
            Ok(0)
        })
        .unwrap();

        let mut reloaded = ManagedPorts::load(Some(path));
        assert_eq!(reloaded.records[&key].len(), 2);
        assert!(reloaded.records[&key].iter().any(|record| record.pid == 0));
        assert!(reloaded.check_and_reconcile_debug_args(
            &key,
            pid,
            start_time,
            &loopback_debug(port)
        ));
        let mut current = state.lock().unwrap();
        assert!(current.prune_exited(&key));
        assert_eq!(current.records[&key].len(), 1);
        assert_eq!(current.attachments[&key].record.port, port);
        assert!(!current.attachments[&key].task.inner().is_finished());
        current.abort_attachment(&key);
    }

    #[test]
    fn indeterminate_owner_probe_retains_port_ownership_until_confirmed_absent() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid).unwrap();
        let exited_pid = u32::MAX - 1;
        assert_eq!(process::antigravity_process_exited(exited_pid), Some(true));

        let record = ManagedPort {
            pid: exited_pid,
            start_time: Some(live_start.saturating_sub(5)),
            port: 54321,
            session_token: Some("session-indeterminate-handoff".into()),
        };
        let task = tauri::async_runtime::spawn(std::future::pending());
        let poller = task.inner().abort_handle();
        let mut state = ManagedPorts::load(Some(path.clone()));
        state.tracked_since_unix = Some(live_start.saturating_sub(10));
        state.records.insert(key.clone(), vec![record.clone()]);
        state.attachments.insert(
            key.clone(),
            Attachment {
                profile: profile.to_owned(),
                record: record.clone(),
                task,
            },
        );
        state.persist();

        // Indeterminate probe (e.g. Desktop self-restarted and listener is not yet bound)
        // must retain BOTH ownership and the recoverable poller attachment.
        assert!(!state.prune_exited_with_profile_using(&key, Some(profile), |_, _, _| {
            process::DesktopPortOwnerProbe::Indeterminate
        }));
        assert_eq!(state.records[&key].len(), 1);
        assert_eq!(state.records[&key][0].port, 54321);
        assert!(state.attachments.contains_key(&key));
        assert!(!poller.is_finished());

        // When the next probe succeeds with the successor PID, ownership and attachment
        // reconcile cleanly while keeping the active poller alive.
        assert!(state.prune_exited_with_profile_using(&key, Some(profile), |_, _, _| {
            process::DesktopPortOwnerProbe::Found {
                pid: live_pid,
                start_time: Some(live_start),
            }
        }));
        assert_eq!(state.records[&key][0].pid, live_pid);
        assert_eq!(state.attachments[&key].record.pid, live_pid);
        assert!(!poller.is_finished());
        assert!(state.check_and_reconcile_debug_args(
            &key,
            live_pid,
            Some(live_start),
            &loopback_debug(54321),
        ));

        // ConfirmedAbsent removes both the exited record and its attachment, aborting the poller.
        state.records.insert(key.clone(), vec![record.clone()]);
        state.attachments.get_mut(&key).unwrap().record = record.clone();
        assert!(state.prune_exited_with_profile_using(&key, Some(profile), |_, _, _| {
            process::DesktopPortOwnerProbe::ConfirmedAbsent
        }));
        assert!(!state.records.contains_key(&key));
        assert!(!state.attachments.contains_key(&key));
        tauri::async_runtime::block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                while !poller.is_finished() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        });

        // If an exited attachment was retained under Indeterminate and a fresh Desktop launch
        // succeeds, track_launch replaces the stale exited attachment so the new port attaches.
        let stale_task = tauri::async_runtime::spawn(std::future::pending());
        let stale_poller = stale_task.inner().abort_handle();
        state.records.insert(key.clone(), vec![record.clone()]);
        state.attachments.insert(
            key.clone(),
            Attachment {
                profile: profile.to_owned(),
                record: record.clone(),
                task: stale_task,
            },
        );
        state.track_launch(
            key.clone(),
            profile.to_owned(),
            ManagedPort {
                pid: live_pid,
                start_time: Some(live_start),
                port: 54399,
                session_token: Some("session-fresh-launch:54399".into()),
            },
        );
        assert_eq!(state.attachments[&key].record.port, 54399);
        assert_eq!(state.attachments[&key].record.pid, live_pid);
        tauri::async_runtime::block_on(async {
            tokio::time::timeout(Duration::from_secs(2), async {
                while !stale_poller.is_finished() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        });
        state.abort_attachment(&key);
    }

    #[test]
    fn early_launch_prunes_only_exited_records_and_pollers() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let other_key = managed_port_profile_key("another-profile");
        let pid = std::process::id();
        let live = ManagedPort {
            port: 9222,
            pid,
            start_time: process::antigravity_process_start_time(pid),
            session_token: None,
        };
        let exited = ManagedPort {
            pid: 0,
            port: 9334,
            start_time: Some(123),
            session_token: None,
        };
        let state = Mutex::new(ManagedPorts::load(Some(path.clone())));
        for (enabled, args) in [
            (false, Vec::new()),
            (true, vec!["--remote-debugging-port=0".into()]),
            (true, vec!["-remote-debugging-port=9333".into()]),
        ] {
            let task = tauri::async_runtime::spawn(std::future::pending());
            let poller = task.inner().abort_handle();
            {
                let mut current = state.lock().unwrap();
                current.attachments.insert(
                    key.clone(),
                    Attachment {
                        profile: profile.to_owned(),
                        record: exited.clone(),
                        task,
                    },
                );
                current
                    .records
                    .insert(key.clone(), vec![live.clone(), exited.clone()]);
                current.records.insert(other_key.clone(), vec![live.clone()]);
                current.persist();
            }
            assert!(
                launch_with_attachment(&state, profile, &args, enabled, |actual, managed| {
                    assert!(!managed);
                    assert_eq!(actual, args);
                    let current = state.lock().unwrap();
                    assert!(!current.attachments.contains_key(&key));
                    assert_eq!(current.records[&key].len(), 1);
                    assert_eq!(current.records[&key][0].pid, pid);
                    Err("launch failed".into())
                })
                .is_err()
            );
            let mut persisted = ManagedPorts::load(Some(path.clone()));
            assert_eq!(persisted.records[&key].len(), 1);
            assert!(persisted.check_and_reconcile_debug_args(
                &key,
                pid,
                live.start_time,
                &loopback_debug(live.port)
            ));
            assert!(persisted.records.contains_key(&other_key));
            tauri::async_runtime::block_on(async {
                tokio::time::timeout(Duration::from_secs(2), async {
                    while !poller.is_finished() {
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap();
            });
        }
    }

    #[test]
    fn early_launch_failure_and_window_reuse_preserve_a_live_poller() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile = directory.path().to_str().unwrap();
        let key = managed_port_profile_key(profile);
        let pid = std::process::id();
        let state = Mutex::new(ManagedPorts::load(Some(path)));
        launch_with_attachment(&state, profile, &[], true, |_, _| Ok(pid)).unwrap();
        let port = state.lock().unwrap().attachments[&key].record.port;

        for (enabled, args, result) in [
            (false, vec!["--reuse-window".into()], Ok(pid)),
            (false, Vec::new(), Err("launch failed".into())),
            (
                true,
                vec!["--remote-debugging-port=0".into()],
                Err("launch failed".into()),
            ),
        ] {
            assert_eq!(
                launch_with_attachment(&state, profile, &args, enabled, |actual, managed| {
                    assert!(!managed);
                    assert_eq!(actual, args);
                    let state = state.lock().unwrap();
                    assert_eq!(state.attachments[&key].record.port, port);
                    assert!(!state.attachments[&key].task.inner().is_finished());
                    result.clone()
                }),
                result
            );
            assert_eq!(state.lock().unwrap().attachments[&key].record.port, port);
        }
        state.lock().unwrap().abort_attachment(&key);
    }

    fn client_defaults() -> config::UserConfig {
        config::UserConfig {
            antigravity_desktop_chinese_enabled: false,
            antigravity_desktop_quota_capsule_enabled: false,
            antigravity_desktop_layout: AntigravityDesktopLayout::SoftwareEngineering,
            antigravity_desktop_permission: AntigravityDesktopPermission::RequestReview,
            ..Default::default()
        }
    }

    #[test]
    fn client_defaults_skip_cdp_attachment() {
        assert!(!needs_cdp_attachment(&client_defaults()));
    }

    #[test]
    fn each_desktop_enhancement_requires_cdp_attachment() {
        for cfg in [
            config::UserConfig {
                antigravity_desktop_chinese_enabled: true,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_quota_capsule_enabled: true,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_layout: AntigravityDesktopLayout::KnowledgeWork,
                ..client_defaults()
            },
            config::UserConfig {
                antigravity_desktop_permission: AntigravityDesktopPermission::Auto,
                ..client_defaults()
            },
        ] {
            assert!(needs_cdp_attachment(&cfg));
        }
    }

    #[test]
    fn stop_all_aborts_polling_and_disposes_the_chat_target() {
        use axum::extract::ws::{Message, WebSocketUpgrade};
        use axum::{routing::get, Json, Router};

        let (sent, mut observed) = tokio::sync::oneshot::channel();
        let sent = std::sync::Arc::new(Mutex::new(Some(sent)));
        let (port, server) = tauri::async_runtime::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = Router::new()
                .route(
                    "/json/list",
                    get(move || async move {
                        Json(json!([{
                            "type": "page",
                            "url": "https://127.0.0.1:12345/",
                            "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/chat")
                        }]))
                    }),
                )
                .route(
                    "/chat",
                    get(move |upgrade: WebSocketUpgrade| async move {
                        upgrade.on_upgrade(move |mut socket| async move {
                            let Some(Ok(Message::Text(request))) = socket.recv().await else {
                                return;
                            };
                            let request: serde_json::Value =
                                serde_json::from_str(&request).unwrap();
                            if let Some(sent) = sent.lock().unwrap().take() {
                                let _ = sent.send(request.clone());
                            }
                            let response = json!({
                                "id": request["id"],
                                "result": {"result": {"value": true}}
                            });
                            let _ = socket
                                .send(Message::Text(response.to_string().into()))
                                .await;
                        })
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            (port, server)
        });
        let task = tauri::async_runtime::spawn(std::future::pending());
        let poller = task.inner().abort_handle();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let mut current = ManagedPorts::load(Some(path.clone()));
        let key = managed_port_profile_key("test-profile");
        let record = ManagedPort {
            port,
            pid: 1,
            start_time: Some(123),
            session_token: None,
        };
        current.attachments.insert(
            key.clone(),
            Attachment {
                profile: "test-profile".into(),
                record: record.clone(),
                task,
            },
        );
        current.records.insert(key.clone(), vec![record]);
        current.persist();
        let state = Mutex::new(current);

        stop_attachments_with_verifier(&state, |_, _, _| true);
        server.abort();

        assert!(poller.is_finished());
        let request = observed
            .try_recv()
            .expect("cleanup must reach the chat target");
        assert_eq!(request["method"], "Runtime.evaluate");
        let expression = request["params"]["expression"].as_str().unwrap();
        assert!(expression.contains("window.__cockpitAntigravityComposer?.dispose?.()"));
        assert!(expression.contains("window.__cockpitAntigravityLocalization?.setEnabled?.(false)"));
        assert!(state.lock().unwrap().attachments.is_empty());
        assert!(ManagedPorts::load(Some(path)).check_and_reconcile_debug_args(
            &key,
            1,
            Some(123),
            &loopback_debug(port)
        ));
    }

    #[test]
    fn stop_attachments_still_disposes_live_process_after_poller_finished() {
        use axum::{
            extract::ws::{Message, WebSocketUpgrade},
            routing::get,
            Json, Router,
        };
        use futures_util::{SinkExt, StreamExt};

        let (sent, observed) = std::sync::mpsc::channel();
        let sent = Arc::new(Mutex::new(Some(sent)));
        let (port, server) = tauri::async_runtime::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let ws_url = format!("ws://127.0.0.1:{port}/devtools/page/1");
            let app = Router::new()
                .route(
                    "/json/list",
                    get(move || {
                        let ws_url = ws_url.clone();
                        async move {
                            Json(json!([{
                                "type": "page",
                                "url": "https://127.0.0.1:12345/chat",
                                "webSocketDebuggerUrl": ws_url,
                            }]))
                        }
                    }),
                )
                .route(
                    "/devtools/page/1",
                    get(move |ws: WebSocketUpgrade| {
                        let sent = sent.clone();
                        async move {
                            ws.on_upgrade(move |mut socket| async move {
                                let Some(Ok(Message::Text(request))) = socket.next().await else {
                                    return;
                                };
                                let request: serde_json::Value =
                                    serde_json::from_str(&request).unwrap();
                                if let Some(sent) = sent.lock().unwrap().take() {
                                    let _ = sent.send(request.clone());
                                }
                                let response = json!({
                                    "id": request["id"],
                                    "result": {"result": {"value": true}}
                                });
                                let _ = socket
                                    .send(Message::Text(response.to_string().into()))
                                    .await;
                            })
                        }
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            (port, server)
        });
        let finished_task = tauri::async_runtime::spawn(async {});
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !finished_task.inner().is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(finished_task.inner().is_finished());

        let live_pid = std::process::id();
        let live_start = process::antigravity_process_start_time(live_pid);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let mut current = ManagedPorts::load(Some(path));
        let key = managed_port_profile_key("live-finished-poller");
        let record = ManagedPort {
            port,
            pid: live_pid,
            start_time: live_start,
            session_token: None,
        };
        current.attachments.insert(
            key.clone(),
            Attachment {
                profile: "live-finished-poller".into(),
                record: record.clone(),
                task: finished_task,
            },
        );
        current.records.insert(key, vec![record]);
        let state = Mutex::new(current);

        stop_attachments_with_verifier(&state, |_, _, _| true);
        server.abort();

        let request = observed
            .try_recv()
            .expect("finished poller on live process must still dispose injected UI");
        assert_eq!(request["method"], "Runtime.evaluate");
    }

    #[test]
    fn stop_attachments_skips_dispose_when_port_owner_changed_or_unverified() {
        use axum::{
            extract::ws::{Message, WebSocketUpgrade},
            routing::get,
            Json, Router,
        };
        use futures_util::StreamExt;

        let (sent, observed) = std::sync::mpsc::channel();
        let sent = Arc::new(Mutex::new(Some(sent)));
        let (port, server) = tauri::async_runtime::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let ws_url = format!("ws://127.0.0.1:{port}/devtools/page/1");
            let app = Router::new()
                .route(
                    "/json/list",
                    get(move || {
                        let ws_url = ws_url.clone();
                        async move {
                            Json(json!([{
                                "type": "page",
                                "url": "https://127.0.0.1:12345/chat",
                                "webSocketDebuggerUrl": ws_url,
                            }]))
                        }
                    }),
                )
                .route(
                    "/devtools/page/1",
                    get(move |ws: WebSocketUpgrade| {
                        let sent = sent.clone();
                        async move {
                            ws.on_upgrade(move |mut socket| async move {
                                if let Some(Ok(Message::Text(request))) = socket.next().await {
                                    if let Some(sent) = sent.lock().unwrap().take() {
                                        let _ = sent.send(request);
                                    }
                                }
                            })
                        }
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            (port, server)
        });

        let task = tauri::async_runtime::spawn(std::future::pending());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let mut current = ManagedPorts::load(Some(path));
        let key = managed_port_profile_key("hijacked-port");
        let record = ManagedPort {
            port,
            pid: std::process::id(),
            start_time: process::antigravity_process_start_time(std::process::id()),
            session_token: Some(format_composer_session_token(port)),
        };
        current.attachments.insert(
            key.clone(),
            Attachment {
                profile: "hijacked-port".into(),
                record: record.clone(),
                task,
            },
        );
        current.records.insert(key, vec![record]);
        let state = Mutex::new(current);

        stop_attachments_with_verifier(&state, |_, _, _| false);
        server.abort();

        assert!(
            observed.try_recv().is_err(),
            "shutdown cleanup must not send DISPOSE_SCRIPT to a port whose owner changed"
        );
    }

    #[test]
    fn first_port_allocating_launch_does_not_seed_unproven_manual_loopback_ports() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let profile_a = directory.path().join("profile-a");
        let profile_b = directory.path().join("profile-b");
        std::fs::create_dir_all(&profile_a).unwrap();
        std::fs::create_dir_all(&profile_b).unwrap();
        let profile_a_str = profile_a.to_str().unwrap();
        let profile_b_str = profile_b.to_str().unwrap();
        let key_a = managed_port_profile_key(profile_a_str);
        let state = Mutex::new(ManagedPorts::load(Some(path)));

        // First post-upgrade action launches instance B with Composer enabled (allocating a port).
        let pid_b = launch_with_attachment_options_using(
            &state,
            profile_b_str,
            &[],
            true,
            false,
            |_, _, _| process::DesktopPortOwnerProbe::ConfirmedAbsent,
            |launch_args, token| {
                assert!(launch_args
                    .iter()
                    .any(|arg| arg.starts_with("--remote-debugging-port=")));
                assert!(token.is_some());
                Ok(std::process::id())
            },
        )
        .unwrap();
        assert_eq!(pid_b, std::process::id());

        let mut locked = state.lock().unwrap();
        locked.abort_attachment(&managed_port_profile_key(profile_b_str));
        let baseline = locked.tracked_since_unix.expect("baseline persisted");
        assert!(
            !locked.records.contains_key(&key_a),
            "launching profile B must never synthesize unproven ownership records for profile A"
        );
        // Pre-baseline manual fixed 9222 on profile A stays preserved; pre-baseline legacy
        // ephemeral 54321 stays skipped; post-baseline manual 9222 stays preserved.
        assert!(!locked.check_and_reconcile_debug_args_using(
            &key_a,
            std::process::id(),
            Some(baseline.saturating_sub(60)),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(locked.check_and_reconcile_debug_args_using(
            &key_a,
            std::process::id(),
            Some(baseline.saturating_sub(60)),
            &loopback_debug(54321),
            || process::ComposerSessionTokenProbe::Absent,
        ));
        assert!(!locked.check_and_reconcile_debug_args_using(
            &key_a,
            std::process::id(),
            Some(baseline.saturating_add(30)),
            &loopback_debug(9222),
            || process::ComposerSessionTokenProbe::Absent,
        ));
    }

    #[test]
    fn stop_attachments_completes_within_deadline_while_managed_ports_lock_is_held() {
        use axum::{
            extract::ws::{Message, WebSocketUpgrade},
            routing::get,
            Json, Router,
        };
        use futures_util::{SinkExt, StreamExt};

        let (sent, observed) = std::sync::mpsc::channel();
        let sent = Arc::new(Mutex::new(Some(sent)));
        let (port, server) = tauri::async_runtime::block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let ws_url = format!("ws://127.0.0.1:{port}/devtools/page/1");
            let app = Router::new()
                .route(
                    "/json/list",
                    get(move || {
                        let ws_url = ws_url.clone();
                        async move {
                            Json(json!([{
                                "type": "page",
                                "url": "https://127.0.0.1:12345/chat",
                                "webSocketDebuggerUrl": ws_url,
                            }]))
                        }
                    }),
                )
                .route(
                    "/devtools/page/1",
                    get(move |ws: WebSocketUpgrade| {
                        let sent = sent.clone();
                        async move {
                            ws.on_upgrade(move |mut socket| async move {
                                let Some(Ok(Message::Text(request))) = socket.next().await else {
                                    return;
                                };
                                let request: serde_json::Value =
                                    serde_json::from_str(&request).unwrap();
                                if let Some(sent) = sent.lock().unwrap().take() {
                                    let _ = sent.send(request.clone());
                                }
                                let response = json!({
                                    "id": request["id"],
                                    "result": {"result": {"value": true}}
                                });
                                let _ = socket
                                    .send(Message::Text(response.to_string().into()))
                                    .await;
                            })
                        }
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            (port, server)
        });

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(MANAGED_PORTS_FILE);
        let state = Mutex::new(ManagedPorts::load(Some(path)));
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let exited = Arc::new(tokio::sync::Notify::new());
        let finished_task_flag = finished.clone();
        let exited_task_notify = exited.clone();
        let task = tauri::async_runtime::spawn(async move {
            let _guard = NotifyOnDrop {
                finished: finished_task_flag,
                exited: exited_task_notify,
            };
            std::future::pending::<()>().await;
        });
        let abort_handle = task.inner().abort_handle();
        let key = managed_port_profile_key("contended-shutdown");
        let registry = {
            let mut locked = state.lock().unwrap();
            let registry = locked.shutdown_registry.clone();
            registry.lock().unwrap().insert(
                key.clone(),
                ShutdownAttachmentEntry {
                    profile: "contended-shutdown".into(),
                    port,
                    session_token: None,
                    abort_handle: abort_handle.clone(),
                    finished,
                    exited,
                },
            );
            locked.attachments.insert(
                key,
                Attachment {
                    profile: "contended-shutdown".into(),
                    record: ManagedPort {
                        pid: std::process::id(),
                        start_time: process::antigravity_process_start_time(std::process::id()),
                        port,
                        session_token: None,
                    },
                    task,
                },
            );
            registry
        };

        // Hold ManagedPorts lock across the entire shutdown call to simulate a blocked disk write
        // or process probe: stop_attachments must still abort, dispose, and return within budget.
        let _held_lock = state.lock().unwrap();
        let started = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                stop_attachments_with_registry_and_verifier(&state, &registry, |_, _, _| true);
            });
        });
        let elapsed = started.elapsed();
        drop(_held_lock);
        server.abort();

        assert!(
            elapsed < Duration::from_secs(2),
            "shutdown must not deadlock on contended ManagedPorts lock (elapsed={elapsed:?})"
        );
        assert!(abort_handle.is_finished());
        let request = observed
            .try_recv()
            .expect("contended shutdown must still dispose injected UI via shutdown_registry");
        assert_eq!(request["method"], "Runtime.evaluate");
    }
}
