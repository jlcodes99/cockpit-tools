//! Shared poll cadence for the WorkBuddy and Trae CN daily check-ins.
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

use super::{checkin_state_store::AccountSchedule, logger};

const SCHEDULER_POLL_DELAY: Duration = Duration::from_secs(30);
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(5 * 60);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60 * 60);

pub(super) fn schedule_due(schedule: &AccountSchedule, today: &str, minute: i32) -> bool {
    schedule.last_checked_date.as_deref() != Some(today)
        && schedule.scheduled_date == today
        && minute >= schedule.scheduled_minute
}

#[derive(Default)]
pub(super) struct RetrySchedule {
    date: String,
    cycle_retry: Option<Duration>,
    failures: HashMap<String, (Instant, Duration)>,
}

impl RetrySchedule {
    pub(super) fn begin_day(&mut self, today: &str) {
        if self.date != today {
            self.date = today.to_string();
            self.failures.clear();
        }
    }

    pub(super) fn ready(&self, id: &str, now: Instant) -> bool {
        self.failures.get(id).is_none_or(|(until, _)| now >= *until)
    }

    pub(super) fn record(&mut self, id: &str, failed: bool, now: Instant) {
        if failed {
            let delay = self
                .failures
                .get(id)
                .map_or(INITIAL_RETRY_DELAY, |(_, previous)| {
                    next_retry_delay(*previous)
                });
            self.failures.insert(id.to_string(), (now + delay, delay));
        } else {
            self.failures.remove(id);
        }
    }

    pub(super) async fn wait_after_cycle(
        &mut self,
        result: Result<String, String>,
        wake: &Notify,
        label: &str,
    ) {
        // Account failures have their own retry deadlines. Only a failed
        // cycle (for example, unreadable settings) delays every account.
        let delay = match result {
            Ok(_) => {
                self.cycle_retry = None;
                SCHEDULER_POLL_DELAY
            }
            Err(error) => {
                let delay = self
                    .cycle_retry
                    .map_or(INITIAL_RETRY_DELAY, next_retry_delay);
                self.cycle_retry = Some(delay);
                logger::log_warn(&format!(
                    "[{label}] 调度异常: {error}，{} 秒后重试",
                    delay.as_secs()
                ));
                delay
            }
        };
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = wake.notified() => *self = Self::default(),
        }
    }
}

fn next_retry_delay(current: Duration) -> Duration {
    current.saturating_mul(2).min(MAX_RETRY_DELAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn one_failed_account_does_not_postpone_the_next_poll() {
        let wake = Notify::new();
        let mut retries = RetrySchedule::default();
        let now = Instant::now();
        retries.record("first", true, now);
        let start = tokio::time::Instant::now();
        retries
            .wait_after_cycle(Ok("retry".into()), &wake, "test")
            .await;
        assert_eq!(start.elapsed(), SCHEDULER_POLL_DELAY);
        let next_poll = now + start.elapsed();
        assert!(!retries.ready("first", next_poll));
        assert!(retries.ready("next", next_poll));
    }

    #[tokio::test(start_paused = true)]
    async fn cycle_errors_back_off_but_a_rules_change_wakes_the_scheduler() {
        let wake = Notify::new();
        let mut retries = RetrySchedule::default();
        let error = || Err("fixture storage unavailable".into());
        let start = tokio::time::Instant::now();
        retries.wait_after_cycle(error(), &wake, "test").await;
        assert_eq!(start.elapsed(), INITIAL_RETRY_DELAY);
        retries.record("first", true, Instant::now());
        wake.notify_one();
        retries.wait_after_cycle(error(), &wake, "test").await;
        assert_eq!(start.elapsed(), INITIAL_RETRY_DELAY);
        assert!(retries.ready("first", Instant::now()));
        assert_eq!(retries.cycle_retry, None);
    }

    #[test]
    fn retries_do_not_delay_other_accounts_or_survive_a_new_day() {
        let mut retries = RetrySchedule::default();
        let now = Instant::now();
        retries.begin_day("2026-01-01");
        retries.record("a", true, now);
        let next_poll = now + SCHEDULER_POLL_DELAY;
        assert!(!retries.ready("a", next_poll));
        assert!(retries.ready("b", next_poll));
        let first_retry = now + INITIAL_RETRY_DELAY;
        assert!(retries.ready("a", first_retry));
        retries.record("a", true, first_retry);
        assert!(!retries.ready("a", first_retry + INITIAL_RETRY_DELAY));
        retries.record("b", true, next_poll);
        retries.record("b", false, first_retry);
        assert!(retries.ready("b", first_retry));
        retries.begin_day("2026-01-02");
        assert!(retries.ready("a", first_retry));
    }
}
