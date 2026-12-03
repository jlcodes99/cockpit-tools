// Pure scheduling state: no filesystem, runtime, process, or account dependencies.
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Lease {
    pub key: String,
    pub revision: u64,
    pub failures: u8,
}

#[derive(Default)]
struct Profile {
    signature: Option<String>,
    revision: u64,
    flight: Option<u64>,
    failures: u8,
    due: u64,
}

#[derive(Default)]
pub(super) struct WatchState {
    profiles: BTreeMap<String, Profile>,
    running: bool,
}

impl WatchState {
    pub fn update(&mut self, mut enabled: BTreeMap<String, String>) -> bool {
        let mut changed = false;
        for (key, profile) in &mut self.profiles {
            let signature = enabled.remove(key);
            if profile.signature != signature {
                profile.signature = signature;
                profile.revision += 1;
                profile.failures = 0;
                profile.due = 0;
                changed = true;
            }
        }
        for (key, signature) in enabled {
            self.profiles.insert(
                key,
                Profile {
                    signature: Some(signature),
                    revision: 1,
                    ..Default::default()
                },
            );
            changed = true;
        }
        changed
    }

    pub fn enabled(&self) -> bool {
        self.profiles.values().any(|p| p.signature.is_some())
    }

    pub fn arm(&mut self) -> bool {
        if self.running || !self.enabled() {
            return false;
        }
        self.running = true;
        true
    }

    pub fn retire_if_idle(&mut self, shutdown: bool) -> bool {
        if shutdown || !self.enabled() {
            self.running = false;
            true
        } else {
            false
        }
    }

    pub fn due(&mut self, now: u64) -> Vec<Lease> {
        let available = 4usize.saturating_sub(
            self.profiles
                .values()
                .filter(|p| p.flight.is_some())
                .count(),
        );
        self.profiles
            .iter_mut()
            .filter_map(|(key, p)| {
                if p.signature.is_none() || p.flight.is_some() || p.due > now {
                    return None;
                }
                p.flight = Some(p.revision);
                Some(Lease {
                    key: key.clone(),
                    revision: p.revision,
                    failures: p.failures,
                })
            })
            .take(available)
            .collect()
    }

    pub fn current(&self, lease: &Lease) -> bool {
        self.profiles
            .get(&lease.key)
            .is_some_and(|p| p.signature.is_some() && p.revision == lease.revision)
    }

    // A timed-out job retains its flight until it actually completes. Disabling
    // and re-enabling cannot create another blocking job for the same profile.
    pub fn complete(&mut self, lease: &Lease, now: u64, failed: bool) -> bool {
        let current = self.current(lease);
        let Some(p) = self.profiles.get_mut(&lease.key) else {
            return false;
        };
        if p.flight != Some(lease.revision) {
            return false;
        }
        p.flight = None;
        if current {
            p.failures = if failed {
                p.failures.saturating_add(1)
            } else {
                0
            };
            p.due = now.saturating_add(if failed {
                // After fallback only health is checked; no further recovery
                // until manual recovery succeeds or routing settings change.
                if p.failures >= 3 {
                    10
                } else {
                    10 << p.failures
                }
            } else {
                10
            });
        }
        current
    }
}

pub(super) fn process_context(is_default: bool, profile: &str) -> Option<&str> {
    if is_default {
        None
    } else {
        Some(profile)
    }
}
