//! Short-lived sharing for status probes only. Stop/start verification bypasses it.
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Entries = Vec<(u32, Option<String>)>;
const STATUS_PROBE_TTL: Duration = Duration::from_millis(500);

struct CachedProbe {
    expected: String,
    completed_at: Instant,
    entries: Entries,
}

#[derive(Default)]
pub(super) struct StatusProbeCache(Mutex<Option<CachedProbe>>);

impl StatusProbeCache {
    pub(super) fn get_or_probe(
        &self,
        expected: &str,
        probe: impl FnOnce() -> Option<Entries>,
    ) -> Entries {
        // This dedicated lock coalesces only the bounded PowerShell fallback;
        // no account, profile or runtime-state lock is acquired here.
        let mut cached = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(value) = cached.as_ref() {
            if value.expected == expected && value.completed_at.elapsed() < STATUS_PROBE_TTL {
                return value.entries.clone();
            }
        }
        // A failed command is not evidence that all clients exited. Retain the
        // last readable status for this path and briefly back off before retry.
        let entries = probe().unwrap_or_else(|| {
            cached
                .as_ref()
                .filter(|value| value.expected == expected)
                .map(|value| value.entries.clone())
                .unwrap_or_default()
        });
        *cached = Some(CachedProbe {
            expected: expected.to_owned(),
            completed_at: Instant::now(),
            entries: entries.clone(),
        });
        entries
    }
}
