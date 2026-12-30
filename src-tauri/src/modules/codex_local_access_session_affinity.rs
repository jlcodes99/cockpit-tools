// The scheduler owns the only copy of the routing keys. Diagnostics keep
// random references which expire with that binding and this gateway instance.
use crate::models::codex_local_access::{CodexAffinitySource, CodexSessionAffinity};

struct NativeSoftBinding {
    id: uuid::Uuid,
    group: uuid::Uuid,
    account: String,
    at: i64,
}

#[derive(Default)]
struct NativeSoftBindings {
    epoch: u64,
    entries: HashMap<Arc<str>, NativeSoftBinding>,
    by_id: HashMap<uuid::Uuid, Arc<str>>,
    by_group: HashMap<uuid::Uuid, HashSet<Arc<str>>>,
    order: std::collections::BTreeSet<(i64, Arc<str>)>,
}

impl NativeSoftBindings {
    fn detach_from_group(&mut self, group: uuid::Uuid, key: &str) {
        let empty = if let Some(members) = self.by_group.get_mut(&group) {
            members.remove(key);
            members.is_empty()
        } else {
            false
        };
        if empty {
            self.by_group.remove(&group);
        }
    }

    fn remove_group(&mut self, group: uuid::Uuid) {
        if let Some(members) = self.by_group.remove(&group) {
            for key in members {
                if let Some((removed_key, old)) = self.entries.remove_entry(key.as_ref()) {
                    self.order.remove(&(old.at, removed_key));
                    self.by_id.remove(&old.id);
                }
            }
        }
    }

    fn remove(&mut self, key: &str) {
        if let Some((key, old)) = self.entries.remove_entry(key) {
            self.order.remove(&(old.at, key.clone()));
            self.by_id.remove(&old.id);
            self.detach_from_group(old.group, key.as_ref());
        }
    }

    fn remove_accounts(&mut self, accounts: &HashSet<String>) {
        let doomed: Vec<Arc<str>> = self
            .entries
            .iter()
            .filter(|(_, entry)| accounts.contains(&entry.account))
            .map(|(key, _)| key.clone())
            .collect();
        for key in doomed {
            self.remove(key.as_ref());
        }
    }

    fn touch(&mut self, key: &str, at: i64) {
        if let Some(entry) = self.entries.get_mut(key) {
            let key = self.by_id[&entry.id].clone();
            self.order.remove(&(entry.at, key.clone()));
            entry.at = at;
            self.order.insert((at, key));
        }
    }

    fn prune(&mut self, epoch: u64, enabled: bool, ttl: i64) {
        if self.epoch != epoch || !enabled {
            self.entries.clear();
            self.by_id.clear();
            self.by_group.clear();
            self.order.clear();
            self.epoch = epoch;
            return;
        }
        let now = now_ms();
        while let Some((at, key)) = self.order.first() {
            if now.saturating_sub(*at) < ttl {
                break;
            }
            self.remove(&key.clone());
        }
    }

    #[cfg(test)]
    fn bind(&mut self, key: String, account: &str, at: i64) -> uuid::Uuid {
        self.bind_with_group(key, account, at, None).0
    }

    fn bind_with_group(
        &mut self,
        key: String,
        account: &str,
        at: i64,
        group: Option<uuid::Uuid>,
    ) -> (uuid::Uuid, uuid::Uuid) {
        let existing = self
            .entries
            .get(key.as_str())
            .filter(|v| v.account == account)
            .map(|v| (v.id, v.group));
        if let Some((id, old_group)) = existing {
            let resolved_group = group.unwrap_or(old_group);
            if resolved_group != old_group {
                let key_arc = self.by_id[&id].clone();
                if let Some(entry) = self.entries.get_mut(key.as_str()) {
                    entry.group = resolved_group;
                }
                self.detach_from_group(old_group, key_arc.as_ref());
                self.by_group
                    .entry(resolved_group)
                    .or_default()
                    .insert(key_arc);
            }
            self.touch(&key, at);
            return (id, resolved_group);
        }
        self.remove(&key);
        let key: Arc<str> = key.into();
        let id = uuid::Uuid::new_v4();
        let resolved_group = group.unwrap_or(id);
        self.entries.insert(
            key.clone(),
            NativeSoftBinding {
                id,
                group: resolved_group,
                account: account.into(),
                at,
            },
        );
        self.by_id.insert(id, key.clone());
        self.by_group
            .entry(resolved_group)
            .or_default()
            .insert(key.clone());
        self.order.insert((at, key));
        (id, resolved_group)
    }

    #[cfg(test)]
    fn publish(
        &mut self,
        host: &NativeHostBridge,
        keys: Vec<String>,
        account: &str,
        source: CodexAffinitySource,
        at: i64,
    ) -> Option<CodexSessionAffinity> {
        self.publish_scoped(host, keys, None, account, source, at)
    }

    fn publish_scoped(
        &mut self,
        host: &NativeHostBridge,
        mut keys: Vec<String>,
        parent_key: Option<&str>,
        account: &str,
        source: CodexAffinitySource,
        at: i64,
    ) -> Option<CodexSessionAffinity> {
        // Never allow a child lacking a distinct thread ID to overwrite or
        // invalidate its parent's logical session group.
        let parent_group = parent_key
            .and_then(|pk| self.entries.get(pk))
            .map(|entry| entry.group);
        if let Some(pg) = parent_group {
            keys.retain(|key| self.entries.get(key.as_str()).map(|e| e.group) != Some(pg));
            if keys.is_empty() {
                return None;
            }
        }
        // When a single alias switches accounts, invalidate sibling aliases of
        // its previous logical group in O(K) so one session cannot remain
        // counted on two accounts or bounce back via a stale sibling key.
        let switched_groups: HashSet<uuid::Uuid> = keys
            .iter()
            .filter_map(|key| {
                self.entries
                    .get(key.as_str())
                    .filter(|entry| entry.account != account)
                    .map(|entry| entry.group)
            })
            .filter(|group| Some(*group) != parent_group)
            .collect();
        for group in switched_groups {
            self.remove_group(group);
        }
        // native_soft_binding_ids supplies just the local session/thread pair;
        // a parent's preference is never published or released by its child.
        let existing_group = keys.iter().find_map(|key| {
            self.entries
                .get(key.as_str())
                .filter(|entry| entry.account == account)
                .map(|entry| entry.group)
        });
        let mut keys = keys.into_iter();
        let (binding, group) = self.bind_with_group(keys.next()?, account, at, existing_group);
        let alias = keys
            .next()
            .map(|key| self.bind_with_group(key, account, at, Some(group)).0);
        while self.entries.len() > NATIVE_SOFT_BINDING_LIMIT {
            let Some((_, key)) = self.order.first().cloned() else {
                break;
            };
            self.remove(&key);
        }
        Some(CodexSessionAffinity {
            source,
            gateway: *host.binding_instance.get_or_init(uuid::Uuid::new_v4),
            binding,
            alias,
            active: None,
        })
    }

    fn commit_publish_if_current(
        &mut self,
        host: &NativeHostBridge,
        keys: Vec<String>,
        expected_ids: &[Option<uuid::Uuid>],
        parent_key: Option<&str>,
        account: &str,
        source: CodexAffinitySource,
        at: i64,
    ) -> Option<CodexSessionAffinity> {
        // Reject late commits when another request concurrently invalidated,
        // manually released, or switched any of these keys to another account.
        let stale = keys
            .iter()
            .zip(expected_ids.iter())
            .any(|(key, expected_id)| match (expected_id, self.entries.get(key.as_str())) {
                (Some(_), None) => true,
                (Some(old_id), Some(entry)) => entry.id != *old_id && entry.account != account,
                (None, Some(entry)) => entry.account != account,
                (None, None) => false,
            });
        if stale {
            return None;
        }
        self.publish_scoped(host, keys, parent_key, account, source, at)
    }

    fn active_session_counts(
        &self,
        now: i64,
        window_ms: i64,
        candidates: Option<&HashSet<&str>>,
    ) -> HashMap<String, usize> {
        if window_ms <= 0 {
            return HashMap::new();
        }
        let mut seen: HashSet<(&str, uuid::Uuid)> = HashSet::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (at, key) in self.order.iter().rev() {
            if now.saturating_sub(*at) >= window_ms {
                break;
            }
            if let Some(entry) = self.entries.get(key) {
                if candidates.is_some_and(|allowed| !allowed.contains(entry.account.as_str())) {
                    continue;
                }
                if seen.insert((entry.account.as_str(), entry.group)) {
                    *counts.entry(entry.account.clone()).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    fn matching_keys(
        &self,
        trace: &CodexSessionAffinity,
        account: &str,
        ttl: i64,
    ) -> Vec<Arc<str>> {
        let now = now_ms();
        std::iter::once(trace.binding)
            .chain(trace.alias)
            .filter_map(|id| self.by_id.get(&id))
            .filter(|key| {
                self.entries.get(*key).is_some_and(|entry| {
                    entry.account == account && now.saturating_sub(entry.at) < ttl
                })
            })
            .cloned()
            .collect()
    }
}

impl NativeHostBridge {
    async fn request_affinity(
        &self,
        trace: &CodexSessionAffinity,
        account: &str,
        ttl: i64,
        clear: bool,
    ) -> bool {
        let mut bindings = self.bindings.lock().await;
        if self.binding_instance.get() != Some(&trace.gateway)
            || !self.session_affinity_enabled.load(Ordering::Acquire)
            || bindings.epoch != self.binding_epoch.load(Ordering::Acquire)
        {
            return false;
        }
        let keys = bindings.matching_keys(trace, account, ttl.max(60_000));
        if clear {
            for key in &keys {
                bindings.remove(key);
            }
        }
        !keys.is_empty()
    }
}

// Copy only a reference to the live scheduler. Never hold a runtime lock
// while reading SQLite or acquiring the scheduler lock.
async fn native_request_affinity_host(id: uuid::Uuid) -> Option<(Arc<NativeHostBridge>, i64)> {
    let matching = |handle: Option<&native_api::Handle>,
                    source: Option<&std::sync::Weak<NativeHostBridge>>,
                    collection: Option<&CodexLocalAccessCollection>| {
        let host = source?.upgrade()?;
        if host.binding_instance.get() != Some(&id) || handle?.is_finished() {
            return None;
        }
        Some((host, collection?.session_affinity_ttl_ms))
    };
    {
        let runtime = gateway_runtime().lock().await;
        if let Some(found) = matching(
            runtime.native_handle.as_ref(),
            runtime.native_health_source.as_ref(),
            runtime.collection.as_ref(),
        ) {
            return Some(found);
        }
    }
    let profiles = provider_gateway_runtime_store().lock().await;
    profiles.values().find_map(|r| {
        matching(
            r.native_handle.as_ref(),
            r.native_binding_source.as_ref(),
            r.collection.as_ref(),
        )
    })
}

async fn native_request_affinity(
    attempt: &CodexLocalAccessRequestAttempt,
    clear: bool,
) -> Result<bool, String> {
    let Some(trace) = attempt.session_affinity else {
        return Ok(false);
    };
    // Loading an existing log must remain quick even when a listener is
    // stopping. A busy scheduler is not evidence that the binding expired.
    let budget = if clear {
        Duration::from_secs(2)
    } else {
        Duration::from_millis(100)
    };
    timeout(budget, async {
        let Some((host, ttl)) = native_request_affinity_host(trace.gateway).await else {
            return false;
        };
        host.request_affinity(&trace, &attempt.account_id, ttl, clear)
            .await
    })
    .await
    .map_err(|_| "codex.localAccess.requestDetail.affinityBusy".to_owned())
}

fn last_affinity_attempt(
    detail: &mut CodexLocalAccessRequestDetail,
) -> Option<&mut CodexLocalAccessRequestAttempt> {
    detail
        .attempts
        .iter_mut()
        .rev()
        .find(|attempt| attempt.transport != "preflight")
        .filter(|attempt| attempt.session_affinity.is_some())
}

pub async fn get_local_access_request_detail(
    request_id: String,
) -> Result<Option<CodexLocalAccessRequestDetail>, String> {
    let mut detail = load_local_access_request_detail(request_id).await?;
    if let Some(detail) = &mut detail {
        switch_notices::add_usage_notes(&mut detail.attempts).await;
    }
    if let Some(attempt) = detail.as_mut().and_then(last_affinity_attempt) {
        match native_request_affinity(attempt, false).await {
            Ok(active) => {
                if let Some(trace) = &mut attempt.session_affinity {
                    trace.active = Some(active);
                }
            }
            Err(error) => {
                // Keep active absent. The detail view can show the recorded
                // evidence and offer refresh without presenting a stale action.
                logger::log_codex_api_warn(&format!("查询会话账号偏好超时: {error}"));
            }
        }
    }
    Ok(detail)
}

/// Desktop-local action. The frontend cannot supply a caller, model, account,
/// session, or a token authorizing another gateway's binding.
pub async fn clear_local_access_request_affinity(
    request_id: String,
    sequence: u32,
) -> Result<(), String> {
    let stale = "codex.localAccess.requestDetail.affinityChanged";
    let mut detail = load_local_access_request_detail(request_id).await?;
    let attempt = detail
        .as_mut()
        .and_then(last_affinity_attempt)
        .filter(|attempt| attempt.sequence == sequence)
        .ok_or(stale)?;
    if !native_request_affinity(attempt, true).await? {
        return Err(stale.into());
    }
    Ok(())
}
