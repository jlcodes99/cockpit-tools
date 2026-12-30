//! Per-login observations, never a new source of credentials. A local wait,
//! disconnect, or request validation error must not disable a healthy peer.
use super::ServiceError;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hold {
    SignedOut,
    Mismatch,
    Unverified,
    Quota,
}

impl Hold {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::SignedOut => "auth_required",
            Self::Mismatch => "identity_mismatch",
            Self::Unverified => "identity_unverified",
            Self::Quota => "cooldown",
        }
    }

    pub(super) fn error(self) -> ServiceError {
        let (status, code, detail) = match self {
            Self::SignedOut => (401, "workbuddy_cli_login_required",
                "Sign in to the independent CodeBuddy CLI for this account, then refresh its models or restart."),
            Self::Mismatch => (403, "workbuddy_cli_identity_mismatch",
                "The independent CodeBuddy CLI is signed into a different account or organization. Check the selected personal profile."),
            Self::Unverified => (503, "workbuddy_cli_identity_unverified",
                "Could not verify the CodeBuddy CLI identity. Check this profile's login and CLI version."),
            Self::Quota => (429, "workbuddy_cli_member_cooldown",
                "This WorkBuddy account is cooling down after an upstream quota or rate rejection."),
        };
        ServiceError::new(status, code, detail).with_upstream_not_sent(true)
    }
}

#[derive(Default)]
pub(crate) struct Activity {
    running: AtomicUsize,
    // Test-only, checked on the ACP write path (including empty-answer
    // followups). A real test profile receives only one permit at a time.
    #[cfg(test)]
    prompt_permit: Mutex<Option<bool>>,
    #[cfg(test)]
    pub(crate) blocked_prompts: AtomicUsize,
    #[cfg(test)]
    pub(crate) probe_slot: AtomicUsize,
    hold: Mutex<Option<(Hold, Option<Instant>)>>,
}

impl Activity {
    #[cfg(test)]
    pub(crate) fn permit_one_prompt(&self, allow: bool) {
        *self.prompt_permit.lock().unwrap() = Some(allow);
    }

    #[cfg(test)]
    pub(crate) fn take_prompt(&self) -> bool {
        let mut permit = self.prompt_permit.lock().unwrap();
        match *permit {
            Some(allowed) => {
                *permit = Some(false);
                if !allowed {
                    self.blocked_prompts.fetch_add(1, Ordering::Relaxed);
                }
                allowed
            }
            None => true,
        }
    }

    pub(crate) fn running(&self) -> usize {
        self.running.load(Ordering::Relaxed)
    }

    pub(crate) fn enter(&self) -> Running<'_> {
        self.running.fetch_add(1, Ordering::Relaxed);
        Running(self)
    }

    pub(super) fn current(&self) -> Option<Hold> {
        let mut slot = self.hold.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some_and(|(_, until)| until.is_some_and(|t| t <= Instant::now())) {
            *slot = None;
        }
        slot.map(|(reason, _)| reason)
    }

    pub(crate) fn check(&self) -> Result<(), ServiceError> {
        self.current().map_or(Ok(()), |reason| Err(reason.error()))
    }

    pub(crate) fn rejected(&self, error: &ServiceError) {
        let (reason, wait) = match error.code {
            "workbuddy_cli_login_required" | "acp_authentication_failed" => (Hold::SignedOut, None),
            "workbuddy_cli_identity_mismatch" => (Hold::Mismatch, None),
            "workbuddy_cli_identity_unverified" => {
                (Hold::Unverified, Some(Duration::from_secs(30)))
            }
            "acp_pool_member_rejected" if error.status == 401 => (Hold::SignedOut, None),
            "acp_pool_member_rejected" | "acp_member_rate_limited" if error.status == 429 => {
                let wait = error.retry_after.unwrap_or(Duration::from_secs(60));
                (
                    Hold::Quota,
                    Some(wait.clamp(Duration::from_secs(1), Duration::from_secs(86400))),
                )
            }
            _ => return,
        };
        let mut slot = self.hold.lock().unwrap_or_else(|e| e.into_inner());
        // A late response from an already running sibling must not lift or
        // shorten a stronger login block.
        if wait.is_some() && slot.is_some_and(|(_, until)| until.is_none()) {
            return;
        }
        let until = wait.map(|delay| Instant::now() + delay);
        if until.is_some() && slot.is_some_and(|(_, old)| old >= until) {
            return;
        }
        *slot = Some((reason, until));
    }

    // Only a fresh catalog probe (or restart), not an old in-flight turn,
    // may clear a known login failure. A probe does not replenish quota.
    pub(crate) fn catalog_verified(&self) {
        let mut slot = self.hold.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some_and(|(reason, _)| reason != Hold::Quota) {
            *slot = None;
        }
    }
}

pub(crate) struct Running<'a>(&'a Activity);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_profiles_have_independent_load_and_backoff() {
        let one = Activity::default();
        let two = Activity::default();
        one.permit_one_prompt(true);
        assert!(one.take_prompt());
        assert!(!one.take_prompt());
        assert!(two.take_prompt());
        let turn = one.enter();
        assert_eq!((one.running(), two.running()), (1, 0));
        drop(turn);
        assert_eq!(one.running(), 0);
        one.rejected(&ServiceError::new(429, "account_busy", "local"));
        one.rejected(&ServiceError::new(401, "invalid_api_key", "key"));
        assert_eq!(one.current(), None);
        let limit = ServiceError::new(429, "acp_pool_member_rejected", "quota");
        one.rejected(&limit);
        one.catalog_verified();
        assert_eq!(one.current(), Some(Hold::Quota));
        assert!(two.check().is_ok());
        one.hold.lock().unwrap().as_mut().unwrap().1 = Some(Instant::now());
        assert!(one.check().is_ok());
        one.rejected(&Hold::Mismatch.error());
        one.rejected(&limit);
        assert_eq!(one.current(), Some(Hold::Mismatch));
        assert!(two.check().is_ok());
        one.catalog_verified();
        assert_eq!(one.current(), None);
    }
}
