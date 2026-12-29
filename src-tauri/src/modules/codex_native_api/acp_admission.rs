//! A turn needs an execution slot and, for a cold thread, room for a CLI.
//! Make the decision under the same short lock as the conversation index.
//! A queued cold thread never holds a permit needed by a pending tool result.
use super::*;
use crate::models::codex_local_access::{
    CodexAcpLimits, CodexAcpStatus, CodexLocalAccessCollection,
};
use tokio::time::Instant as Deadline;

const MAX_WAITERS: usize = 100;

#[derive(Default)]
pub(super) struct Capacity {
    limits: CodexAcpLimits,
    wait: Duration,
    accounts: HashMap<String, u16>,
    default_limit: u16,
    single_account: bool,
    running: Vec<Permit>,
    waiting: usize,
}

struct Permit {
    owner: Owner,
    account: String,
    antigravity: bool,
}

impl Capacity {
    fn executing(&self, owner: &Owner) -> bool {
        self.running.iter().any(|p| p.owner == *owner)
    }

    fn busy(&self, account: &str) -> bool {
        let limit = self
            .accounts
            .get(account)
            .copied()
            .unwrap_or(self.default_limit);
        limit != 0
            && self.running.iter().filter(|p| p.account == account).count() >= usize::from(limit)
    }

    fn at_capacity(&self, antigravity: bool) -> bool {
        let limit = if antigravity {
            self.limits.antigravity_max_concurrent
        } else {
            self.limits.workbuddy_max_concurrent
        };
        self.running.len() >= usize::from(self.limits.max_concurrent)
            || (limit != 0
                && self
                    .running
                    .iter()
                    .filter(|p| p.antigravity == antigravity)
                    .count()
                    >= usize::from(limit))
    }
}

impl Core {
    fn releasable(&self) -> bool {
        self.ready
            && !self.compacting
            && self.failed.is_none()
            && self.tool_step.is_none()
            && self.rpc_waiting.is_empty()
            && self.pending.values().all(|p| p.delivered.is_some())
            && self
                .latest_response
                .as_ref()
                .is_some_and(|id| self.delivered.contains(id))
    }
}

impl Index {
    // Count admitted launches too, before their Entry has been inserted. Rebuilds
    // replace the same owner's entry and do not need a second reservation.
    fn resident(&self) -> usize {
        self.entries
            .values()
            .filter(|e| !*e.cancel.borrow())
            .count()
            + self
                .capacity
                .running
                .iter()
                .filter(|p| !self.has_resident(&p.owner))
                .count()
    }

    fn has_resident(&self, owner: &Owner) -> bool {
        owner_entry(self, owner).is_some_and(|e| !*e.cancel.borrow())
    }

    fn idle(&self) -> Vec<(Instant, &Entry, tokio::sync::MutexGuard<'_, ()>)> {
        let mut idle: Vec<_> = self
            .entries
            .values()
            .filter_map(|entry| {
                if *entry.cancel.borrow() || self.capacity.executing(&entry.owner) {
                    return None;
                }
                let gate = entry.gate.try_lock().ok()?;
                let actor = entry.actor.get()?.as_ref().ok()?;
                let core = actor.core.try_lock().ok()?;
                core.releasable()
                    .then_some((core.last_activity, entry.as_ref(), gate))
            })
            .collect();
        idle.sort_unstable_by_key(|(last, _, _)| *last);
        idle
    }

    fn release_idle(&self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        self.idle()
            .into_iter()
            .take(count)
            .filter(|(_, entry, _)| !entry.cancel.send_replace(true))
            .count()
    }

    fn trim_excess(&self) {
        let excess = self
            .resident()
            .saturating_sub(usize::from(self.capacity.limits.max_resident));
        self.release_idle(excess);
    }

    fn make_room(&self, owner: &Owner) -> bool {
        if self.has_resident(owner) {
            return true;
        }
        let needed =
            (self.resident() + 1).saturating_sub(usize::from(self.capacity.limits.max_resident));
        if needed == 0 {
            return true;
        }
        // In particular, lowering a limit must not interrupt existing turns.
        self.release_idle(needed) == needed
    }
}

impl Registry {
    pub(in super::super) fn has_owner(&self, owner: &Owner) -> bool {
        owner_entry(&self.index.lock().unwrap_or_else(|e| e.into_inner()), owner).is_some()
    }

    pub(in super::super) fn configure_capacity(&self, collection: &CodexLocalAccessCollection) {
        let accounts = collection
            .account_ids
            .iter()
            .filter_map(|id| {
                collection
                    .account_concurrency_limits
                    .get(id)
                    .map(|limit| (id.clone(), *limit))
            })
            .collect();
        let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let cap = &mut index.capacity;
        cap.limits = collection.acp_limits;
        cap.wait = Duration::from_millis(collection.account_concurrency_wait_ms);
        cap.default_limit = collection.max_account_concurrency;
        cap.single_account = collection.routing_strategy
            == crate::models::codex_local_access::CodexLocalAccessRoutingStrategy::SingleAccount;
        cap.accounts = accounts;
        index.trim_excess();
        drop(index);
        self.capacity_changed.notify_waiters();
    }

    // A lowered resident ceiling may still have been exceeded while all
    // replies awaited delivery. Revisit it on the delivery transition.
    pub(super) fn delivery_completed(&self) {
        let index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        index.trim_excess();
        drop(index);
        self.capacity_changed.notify_waiters();
    }

    pub(in super::super) fn capacity_status(&self, release: bool) -> CodexAcpStatus {
        let index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let released = if release {
            index.release_idle(usize::MAX)
        } else {
            0
        };
        let status = CodexAcpStatus {
            running: !index.stopped,
            limits: index.capacity.limits,
            resident: index
                .entries
                .values()
                .filter(|e| !*e.cancel.borrow())
                .count(),
            executing: index.capacity.running.len(),
            waiting: index.capacity.waiting,
            releasable: index.idle().len(),
            released,
        };
        drop(index);
        if released != 0 {
            self.capacity_changed.notify_waiters();
        }
        status
    }
}

impl Actor {
    pub(super) fn idle_expired(&self, now: Instant) -> bool {
        let (Some(registry), Some(entry)) = (self.registry.upgrade(), self.entry.upgrade()) else {
            return self
                .core
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .expired_at(now, self.antigravity);
        };
        // Never wait for a core lock under the index lock: normal completion
        // takes these locks in the opposite order.
        let index = registry.index.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(core) = self.core.try_lock() else {
            return false;
        };
        if !core.ready || core.compacting || core.pending.values().any(|p| p.delivered.is_none()) {
            return core.expired_at(now, self.antigravity);
        }
        if index.capacity.executing(&entry.owner) {
            return false;
        }
        // Never reap an unacknowledged document on a short user timeout.
        // Keep the original non-zero idle watchdog for abandoned deliveries.
        let Ok(_gate) = entry.gate.try_lock() else {
            return false;
        };
        if !core.releasable() {
            return core.expired_at(now, self.antigravity);
        }
        let limits = &index.capacity.limits;
        let minutes = if self.antigravity {
            limits.antigravity_idle_minutes
        } else {
            limits.workbuddy_idle_minutes
        };
        if now.saturating_duration_since(core.last_activity)
            < Duration::from_secs(u64::from(minutes) * 60)
        {
            return false;
        }
        // Publish retirement while admission is still excluded.
        entry.cancel.send_replace(true);
        drop(index);
        registry.capacity_changed.notify_waiters();
        true
    }
}

/// One reservation for this dispatch, independent of the CLI's lifetime.
/// Dropping the future at any await releases either the queue or the permit.
pub(in super::super) struct Admission {
    registry: Arc<Registry>,
    owner: Owner,
    antigravity: bool,
    deadline: Deadline,
    queued: bool,
    held: bool,
    pub(in super::super) waited: bool,
    no_wait: bool,
}

impl Admission {
    pub(in super::super) fn new(registry: Arc<Registry>, owner: Owner, antigravity: bool) -> Self {
        let wait = registry
            .index
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .capacity
            .wait;
        Self {
            registry,
            owner,
            antigravity,
            deadline: Deadline::now() + wait,
            queued: false,
            held: false,
            waited: false,
            no_wait: wait.is_zero(),
        }
    }

    pub(in super::super) fn lookup_timeout(&self, timeout: Duration) -> Duration {
        // No queueing still permits one normal lookup of a free peer.
        if !self.no_wait {
            timeout.min(self.deadline.saturating_duration_since(Deadline::now()))
        } else {
            timeout
        }
    }

    pub(in super::super) fn lookup_timeout_error(&self) -> ServiceError {
        if !self.no_wait && Deadline::now() >= self.deadline {
            local_capacity_error("account_busy")
        } else {
            ServiceError::new(
                504,
                "workbuddy_grant_timeout",
                "Timed out selecting an available ACP account",
            )
            .with_upstream_not_sent(true)
        }
    }

    // For a fresh request only, allow a second round of normal route selection
    // with the saturated members excluded. Never inspect another tenant's key.
    pub(in super::super) fn busy_members(&self) -> Vec<String> {
        let index = self
            .registry
            .index
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut busy = Vec::new();
        for permit in &index.capacity.running {
            if permit.antigravity == self.antigravity
                && !busy.contains(&permit.account)
                && index.capacity.busy(&permit.account)
            {
                busy.push(permit.account.clone());
            }
        }
        busy
    }

    pub(in super::super) async fn acquire(
        &mut self,
        account: &str,
        allow_peer: bool,
        stop: StopSignal,
    ) -> Result<bool, ServiceError> {
        self.acquire_or_wait(account, allow_peer, None, stop).await
    }

    pub(in super::super) async fn acquire_or_wait(
        &mut self,
        account: &str,
        allow_peer: bool,
        waiting_on: Option<&[String]>,
        mut stop: StopSignal,
    ) -> Result<bool, ServiceError> {
        loop {
            let changed = self.registry.capacity_changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let reason = {
                let mut index = self
                    .registry
                    .index
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if index.stopped || stop.stopped() {
                    return Err(super::super::lifecycle::stopping_error());
                }
                if self.queued && !self.no_wait && Deadline::now() >= self.deadline {
                    return Err(local_capacity_error("account_busy"));
                }
                let mut lookup_peer = false;
                let reason = if index.capacity.executing(&self.owner)
                    || index.capacity.at_capacity(self.antigravity)
                {
                    "acp_concurrency_limit"
                } else if index.capacity.busy(account) {
                    lookup_peer = allow_peer
                        && !index.capacity.single_account
                        && waiting_on
                            .is_none_or(|busy| busy.iter().any(|id| !index.capacity.busy(id)));
                    "account_busy"
                } else if !index.make_room(&self.owner) {
                    "workbuddy_actor_limit"
                } else {
                    if self.queued {
                        self.queued = false;
                        index.capacity.waiting -= 1;
                    }
                    index.capacity.running.push(Permit {
                        owner: self.owner.clone(),
                        account: account.to_owned(),
                        antigravity: self.antigravity,
                    });
                    self.held = true;
                    return Ok(true);
                };
                if self.no_wait && !lookup_peer || !self.no_wait && Deadline::now() >= self.deadline
                {
                    return Err(local_capacity_error(reason));
                }
                if !self.queued {
                    if index.capacity.waiting >= MAX_WAITERS {
                        return Err(error(
                            429,
                            "acp_queue_full",
                            "Local ACP admission queue is full",
                        )
                        .with_upstream_not_sent(true));
                    }
                    index.capacity.waiting += 1;
                    self.queued = true;
                    self.waited = true;
                }
                // Account selection may block. Keep its queue slot until a
                // permit is acquired or the request is cancelled.
                if lookup_peer {
                    return Ok(false);
                }
                reason
            };
            tokio::select! {
                biased;
                _ = stop.wait() => return Err(super::super::lifecycle::stopping_error()),
                _ = tokio::time::sleep_until(self.deadline) => return Err(local_capacity_error(reason)),
                _ = changed => {}
                // A concurrent status read/actor update can briefly hold a
                // core lock without emitting an admission event.
                _ = tokio::time::sleep(Duration::from_millis(250)), if reason == "workbuddy_actor_limit" => {}
            }
        }
    }
}

fn local_capacity_error(reason: &'static str) -> ServiceError {
    ServiceError::new(
        429,
        reason,
        format!("Local ACP capacity unavailable ({reason}); request not sent to the provider"),
    )
    .with_upstream_not_sent(true)
}

impl Drop for Admission {
    fn drop(&mut self) {
        if !self.held && !self.queued {
            return;
        }
        let mut index = self
            .registry
            .index
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.queued {
            index.capacity.waiting -= 1;
        }
        if self.held {
            if let Some(index_of_permit) = index
                .capacity
                .running
                .iter()
                .position(|p| p.owner == self.owner)
            {
                index.capacity.running.swap_remove(index_of_permit);
            }
            index.trim_excess();
        }
        drop(index);
        if self.held {
            self.registry.capacity_changed.notify_waiters();
        }
    }
}
