use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::models::Account;
use crate::modules::{
    antigravity_credential::{self, AntigravityCredentialObservation},
    antigravity_legacy_instance::{self, AntigravityDesktopAuthMode},
    antigravity_paths, instance, logger,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReconciledObservation {
    pub fingerprint: String,
    pub matched_id: Option<String>,
}

static LAST_RECONCILED_STATE: LazyLock<Mutex<Option<ReconciledObservation>>> =
    LazyLock::new(|| Mutex::new(None));
static ACCOUNT_CATALOG_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReconcileOutcome {
    Updated { account_id: String },
    AlreadySynced { account_id: String },
    Unchanged,
    NoCredential,
    NoMatchingAccount,
    SkippedBusy,
    SkippedPendingSwitch,
    AbortedCredentialChanged,
}

impl ReconcileOutcome {
    pub(crate) fn is_transient_skip(&self) -> bool {
        matches!(
            self,
            Self::SkippedBusy | Self::SkippedPendingSwitch | Self::AbortedCredentialChanged
        )
    }

    pub(crate) fn updated_account_id(&self) -> Option<&str> {
        match self {
            Self::Updated { account_id } => Some(account_id.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BindingSyncPlan {
    pub update_legacy_binding: bool,
    pub update_ide_binding: bool,
}

/// Preserve manual selection when unrelated accounts change.
pub(crate) fn notify_account_catalog_updated(id: &str) {
    on_account_catalog_updated(&ACCOUNT_CATALOG_EPOCH, &LAST_RECONCILED_STATE, id);
}

fn on_account_catalog_updated(
    epoch: &AtomicU64,
    cache: &Mutex<Option<ReconciledObservation>>,
    id: &str,
) {
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    epoch.fetch_add(1, Ordering::SeqCst);
    if guard
        .as_ref()
        .is_some_and(|s| s.matched_id.as_deref().is_none_or(|matched| matched == id))
    {
        *guard = None;
    }
}

fn set_reconcile_state(state: Option<ReconciledObservation>) {
    if let Ok(mut guard) = LAST_RECONCILED_STATE.lock() {
        *guard = state;
    }
}

/// Match an external live credential to a single non-pending Antigravity account.
/// Exact `refresh_token` match runs first; cryptographically paired `verified_email`
/// fallback runs only when unique so duplicate-email or pending accounts never mis-bind.
pub(crate) fn match_account_id_for_credential(
    accounts: &[Account],
    refresh_token: Option<&str>,
    verified_email: Option<&str>,
) -> Option<String> {
    let target_token = refresh_token
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let target_email = verified_email
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let eligible: Vec<&Account> = accounts
        .iter()
        .filter(|account| !account.pending_oauth)
        .collect();

    if let Some(token) = target_token {
        let token_matches: Vec<&Account> = eligible
            .iter()
            .copied()
            .filter(|account| account.token.refresh_token.trim() == token
                || account.alternate_login.as_ref().is_some_and(|other| other.refresh_token.trim() == token))
            .collect();
        if token_matches.len() == 1 {
            return Some(token_matches[0].id.clone());
        }
        if token_matches.len() > 1 {
            if let Some(email) = target_email {
                let narrowed: Vec<&Account> = token_matches
                    .into_iter()
                    .filter(|account| account.email.trim().eq_ignore_ascii_case(email))
                    .collect();
                if narrowed.len() == 1 {
                    return Some(narrowed[0].id.clone());
                }
            }
            return None;
        }
    }

    if let Some(email) = target_email {
        let email_matches: Vec<&Account> = eligible
            .into_iter()
            .filter(|account| account.email.trim().eq_ignore_ascii_case(email))
            .collect();
        if email_matches.len() == 1 {
            return Some(email_matches[0].id.clone());
        }
    }

    None
}

/// Decide which default-instance `bind_account_id` targets belong to the shared session.
/// Leaves `None` (`follow_local_account: true`) untouched and never modifies an
/// independent legacy IDE (`< 2.6`) even if its database sits in `%APPDATA%\Antigravity`.
pub(crate) fn plan_shared_default_binding_sync(
    target_account_id: &str,
    legacy_bind_account_id: Option<&str>,
    desktop_uses_shared_credentials: bool,
    ide_bind_account_id: Option<&str>,
    ide_uses_shared_credentials: bool,
    ide_installed: bool,
    ide_profile_state_db_exists: bool,
) -> BindingSyncPlan {
    let has_independent_legacy_ide =
        !ide_uses_shared_credentials && (ide_installed || ide_profile_state_db_exists);
    let ide_follows_shared_credentials = !has_independent_legacy_ide
        && (ide_uses_shared_credentials || desktop_uses_shared_credentials);

    BindingSyncPlan {
        update_legacy_binding: desktop_uses_shared_credentials
            && matches!(legacy_bind_account_id, Some(bound) if bound != target_account_id),
        update_ide_binding: ide_follows_shared_credentials
            && matches!(ide_bind_account_id, Some(bound) if bound != target_account_id),
    }
}

fn ide_profile_state_db_exists_on_disk() -> bool {
    antigravity_paths::ide_user_data_dir()
        .map(|dir| antigravity_paths::profile_state_db(&dir).is_file())
        .unwrap_or(false)
}

fn compute_runtime_binding_plan(target_account_id: &str) -> Result<BindingSyncPlan, String> {
    let desktop_shared = antigravity_legacy_instance::resolve_auth_mode()
        == AntigravityDesktopAuthMode::SystemCredential;
    let ide_shared = crate::commands::system::antigravity_ide_uses_shared_credentials();
    let ide_installed =
        crate::commands::system::resolve_antigravity_installed_version_info_for_target(Some(
            "antigravity_ide",
        ))
        .is_some();
    let ide_db_exists = ide_profile_state_db_exists_on_disk();
    // A broken independent profile must not block the shared session.
    let legacy_bind = if desktop_shared {
        antigravity_legacy_instance::load_default_settings()?.bind_account_id
    } else {
        None
    };
    let ide_bind = if ide_shared || (desktop_shared && !ide_installed && !ide_db_exists) {
        instance::load_default_settings()?.bind_account_id
    } else {
        None
    };
    Ok(plan_shared_default_binding_sync(
        target_account_id,
        legacy_bind.as_deref(),
        desktop_shared,
        ide_bind.as_deref(),
        ide_shared,
        ide_installed,
        ide_db_exists,
    ))
}

fn commit_active_sync_state(
    target_account_id: &str,
    plan: &BindingSyncPlan,
) -> Result<bool, String> {
    let current_id = super::get_current_account_id()?;
    let mut changed = false;
    if current_id.as_deref() != Some(target_account_id) {
        super::set_current_account_id(target_account_id)?;
        changed = true;
    }
    if plan.update_legacy_binding
        && antigravity_legacy_instance::update_default_bind_if_other(target_account_id)?
    {
        changed = true;
    }
    if plan.update_ide_binding && instance::update_default_bind_if_other(target_account_id)? {
        changed = true;
    }
    Ok(changed)
}

pub(crate) fn commit_external_sync_with_guards<G>(
    target_account_id: &str,
    expected_fingerprint: &str,
    try_acquire_gate: impl FnOnce() -> Result<G, String>,
    is_pending: impl Fn() -> bool,
    read_fingerprint: impl Fn() -> Option<String>,
    needs_commit: impl FnOnce(&str) -> bool,
    commit_state: impl FnOnce(&str) -> Result<bool, String>,
) -> Result<ReconcileOutcome, String> {
    if expected_fingerprint.trim().is_empty() {
        return Ok(ReconcileOutcome::AbortedCredentialChanged);
    }

    let _permit = match try_acquire_gate() {
        Ok(permit) => permit,
        Err(error) if error == "ANTIGRAVITY_SWITCH_BUSY" => {
            return Ok(ReconcileOutcome::SkippedBusy);
        }
        Err(error) => return Err(error),
    };

    if is_pending() {
        return Ok(ReconcileOutcome::SkippedPendingSwitch);
    }

    if read_fingerprint().as_deref() != Some(expected_fingerprint) {
        return Ok(ReconcileOutcome::AbortedCredentialChanged);
    }

    if !needs_commit(target_account_id) {
        return Ok(ReconcileOutcome::AlreadySynced {
            account_id: target_account_id.to_string(),
        });
    }

    if is_pending() {
        return Ok(ReconcileOutcome::SkippedPendingSwitch);
    }
    if read_fingerprint().as_deref() != Some(expected_fingerprint) {
        return Ok(ReconcileOutcome::AbortedCredentialChanged);
    }

    if commit_state(target_account_id)? {
        Ok(ReconcileOutcome::Updated {
            account_id: target_account_id.to_string(),
        })
    } else {
        Ok(ReconcileOutcome::AlreadySynced {
            account_id: target_account_id.to_string(),
        })
    }
}

pub(crate) fn sync_external_antigravity_active_account(
    account_id: &str,
    expected_fingerprint: &str,
    read_live_fingerprint: fn() -> Option<String>,
) -> Result<ReconcileOutcome, String> {
    let plan = compute_runtime_binding_plan(account_id)?;
    let outcome = commit_external_sync_with_guards(
        account_id,
        expected_fingerprint,
        || super::try_begin_antigravity_switch(&super::ANTIGRAVITY_SWITCH_GATE),
        antigravity_credential::is_external_switch_pending,
        read_live_fingerprint,
        |target| {
            let current_needs_update =
                super::get_current_account_id().ok().flatten().as_deref() != Some(target);
            current_needs_update || plan.update_legacy_binding || plan.update_ide_binding
        },
        |target| commit_active_sync_state(target, &plan),
    )?;

    if !outcome.is_transient_skip() {
        set_reconcile_state(Some(ReconciledObservation {
            fingerprint: expected_fingerprint.to_string(),
            matched_id: Some(account_id.to_owned()),
        }));
    }
    Ok(outcome)
}

pub(crate) fn read_live_credential_fingerprint_silent() -> Option<String> {
    antigravity_credential::read_live_antigravity_credential_silent()
        .ok()
        .flatten()
        .map(|obs| obs.fingerprint)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reconcile_with_hooks<G>(
    cache: &Mutex<Option<ReconciledObservation>>,
    catalog_epoch: &AtomicU64,
    try_acquire_gate: impl FnOnce() -> Result<G, String>,
    is_pending: impl Fn() -> bool,
    read_observation: impl Fn() -> Result<Option<AntigravityCredentialObservation>, String>,
    load_accounts: impl FnOnce() -> Result<Vec<Account>, String>,
    load_current_id: impl FnOnce() -> Result<Option<String>, String>,
    plan_bindings: impl FnOnce(&str) -> Result<BindingSyncPlan, String>,
    commit_state: impl FnOnce(&str, &BindingSyncPlan) -> Result<bool, String>,
) -> Result<ReconcileOutcome, String> {
    let _permit = match try_acquire_gate() {
        Ok(permit) => permit,
        Err(error) if error == "ANTIGRAVITY_SWITCH_BUSY" => {
            return Ok(ReconcileOutcome::SkippedBusy);
        }
        Err(error) => return Err(error),
    };

    if is_pending() {
        return Ok(ReconcileOutcome::SkippedPendingSwitch);
    }

    let Some(observation) = read_observation()? else {
        if let Ok(mut guard) = cache.lock() {
            *guard = None;
        }
        return Ok(ReconcileOutcome::NoCredential);
    };

    if let Ok(guard) = cache.lock() {
        if guard.as_ref().map(|s| s.fingerprint.as_str()) == Some(observation.fingerprint.as_str())
        {
            return Ok(ReconcileOutcome::Unchanged);
        }
    }

    let epoch_before_load = catalog_epoch.load(Ordering::SeqCst);
    let accounts = load_accounts()?;
    let Some(matched_id) = match_account_id_for_credential(
        &accounts,
        Some(&observation.refresh_token),
        observation.verified_email.as_deref(),
    ) else {
        if let Ok(mut guard) = cache.lock() {
            // Only cache `a missing match` if no concurrent upsert landed while reading.
            if catalog_epoch.load(Ordering::SeqCst) == epoch_before_load {
                *guard = Some(ReconciledObservation {
                    fingerprint: observation.fingerprint,
                    matched_id: None,
                });
            } else {
                *guard = None;
            }
        }
        return Ok(ReconcileOutcome::NoMatchingAccount);
    };

    let plan = plan_bindings(&matched_id)?;
    let current_id = load_current_id()?;
    let needs_update = current_id.as_deref() != Some(matched_id.as_str())
        || plan.update_legacy_binding
        || plan.update_ide_binding;

    // Abort if an account upsert landed while we were reading the catalog so we never commit
    // or cache a positive match built against a superseded refresh_token.
    if catalog_epoch.load(Ordering::SeqCst) != epoch_before_load {
        return Ok(ReconcileOutcome::AbortedCredentialChanged);
    }

    if !needs_update {
        if let Ok(mut guard) = cache.lock() {
            if catalog_epoch.load(Ordering::SeqCst) != epoch_before_load {
                return Ok(ReconcileOutcome::AbortedCredentialChanged);
            }
            *guard = Some(ReconciledObservation {
                fingerprint: observation.fingerprint,
                matched_id: Some(matched_id.clone()),
            });
        }
        return Ok(ReconcileOutcome::AlreadySynced {
            account_id: matched_id,
        });
    }

    // Re-verify right before committing in case an external tool swapped credentials
    // or another upsert modified the account catalog mid-flight.
    if is_pending() {
        return Ok(ReconcileOutcome::SkippedPendingSwitch);
    }
    let live_after = read_observation()?;
    if live_after.as_ref().map(|obs| obs.fingerprint.as_str())
        != Some(observation.fingerprint.as_str())
        || catalog_epoch.load(Ordering::SeqCst) != epoch_before_load
    {
        logger::log_info(
            "[Antigravity] 外部凭据或账号目录在同步提交前发生变化，已中止本轮状态回写",
        );
        return Ok(ReconcileOutcome::AbortedCredentialChanged);
    }

    let updated = commit_state(&matched_id, &plan)?;
    if let Ok(mut guard) = cache.lock() {
        if catalog_epoch.load(Ordering::SeqCst) != epoch_before_load {
            return Ok(ReconcileOutcome::AbortedCredentialChanged);
        }
        *guard = Some(ReconciledObservation {
            fingerprint: observation.fingerprint,
            matched_id: Some(matched_id.clone()),
        });
    }
    if updated {
        logger::log_info("[Antigravity] 检测到外部凭据切换，已热更新当前激活账号");
        Ok(ReconcileOutcome::Updated {
            account_id: matched_id,
        })
    } else {
        Ok(ReconcileOutcome::AlreadySynced {
            account_id: matched_id,
        })
    }
}

/// Passively reconcile Cockpit Tools' active Antigravity account and shared
/// default bindings against the live credential when an external change occurs.
pub(crate) fn reconcile_antigravity_active_account() -> Result<ReconcileOutcome, String> {
    reconcile_with_hooks(
        &LAST_RECONCILED_STATE,
        &ACCOUNT_CATALOG_EPOCH,
        || super::try_begin_antigravity_switch(&super::ANTIGRAVITY_SWITCH_GATE),
        antigravity_credential::is_external_switch_pending,
        || {
            let result = antigravity_credential::read_live_antigravity_credential_silent();
            crate::modules::antigravity_switch_diagnostics::observe(&result);
            result
        },
        super::list_accounts,
        super::get_current_account_id,
        compute_runtime_binding_plan,
        commit_active_sync_state,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Account, TokenData};

    fn test_account(id: &str, email: &str, refresh_token: &str, pending_oauth: bool) -> Account {
        let mut token = TokenData::new(
            "access".into(),
            refresh_token.into(),
            3600,
            Some(email.into()),
            None,
            None,
        );
        token.expiry_timestamp = 1_800_000_000;
        let mut account = Account::new(id.into(), email.into(), token);
        account.pending_oauth = pending_oauth;
        account
    }

    #[test]
    fn match_account_prefers_exact_refresh_token_then_verified_email_and_rejects_ambiguous() {
        let accounts = vec![
            test_account("acc-a", "a@example.test", "rt-a", false),
            test_account("acc-b", "b@example.test", "rt-b", false),
            test_account("acc-pending", "c@example.test", "rt-pending", true),
            test_account("acc-dup-1", "dup@example.test", "rt-dup-1", false),
            test_account("acc-dup-2", "dup@example.test", "rt-dup-2", false),
        ];

        assert_eq!(
            match_account_id_for_credential(&accounts, Some("rt-a"), Some("wrong@example.test"))
                .as_deref(),
            Some("acc-a")
        );

        assert_eq!(
            match_account_id_for_credential(&accounts, Some("rt-rotated"), Some("B@Example.test"))
                .as_deref(),
            Some("acc-b")
        );

        // Pending OAuth placeholders must never match email fallback.
        assert_eq!(
            match_account_id_for_credential(&accounts, Some("rt-new"), Some("c@example.test")),
            None
        );

        // Duplicate accounts sharing an email must be rejected when token does not match.
        assert_eq!(
            match_account_id_for_credential(&accounts, Some("rt-new"), Some("dup@example.test")),
            None
        );

        // Unverified credentials pass `verified_email = None`; unmatched token must fail closed.
        assert_eq!(
            match_account_id_for_credential(&accounts, Some("rt-new"), None),
            None
        );
    }

    #[test]
    fn binding_sync_plan_updates_stale_shared_bindings_and_preserves_legacy_ide() {
        // Desktop-only install on Windows (`ide_installed = false`, no IDE DB) syncs both bindings.
        assert_eq!(
            plan_shared_default_binding_sync(
                "acc-new",
                Some("acc-old"),
                true,
                Some("acc-old"),
                false,
                false,
                false,
            ),
            BindingSyncPlan {
                update_legacy_binding: true,
                update_ide_binding: true,
            }
        );

        // Follow-local (`None`) and already-matching (`Some("acc-new")`) require no writes.
        assert_eq!(
            plan_shared_default_binding_sync(
                "acc-new",
                None,
                true,
                Some("acc-new"),
                true,
                true,
                true,
            ),
            BindingSyncPlan {
                update_legacy_binding: false,
                update_ide_binding: false,
            }
        );

        // Legacy Antigravity IDE (< 2.6) installed on Windows using `%APPDATA%\Antigravity` DB
        // has `ide_installed = true, ide_uses_shared = false, ide_profile_state_db_exists = false`;
        // its binding must be preserved untouched.
        assert_eq!(
            plan_shared_default_binding_sync(
                "acc-new",
                Some("acc-old"),
                true,
                Some("acc-legacy-ide"),
                false,
                true,
                false,
            ),
            BindingSyncPlan {
                update_legacy_binding: true,
                update_ide_binding: false,
            }
        );

        // Separate Antigravity IDE profile DB on disk without shared creds must also be preserved.
        assert_eq!(
            plan_shared_default_binding_sync(
                "acc-new",
                Some("acc-old"),
                true,
                Some("acc-legacy-ide"),
                false,
                false,
                true,
            ),
            BindingSyncPlan {
                update_legacy_binding: true,
                update_ide_binding: false,
            }
        );
    }

    #[test]
    fn guarded_external_sync_skips_busy_gate_and_pending_switch_and_aborts_on_toctou() {
        let mut committed = false;
        assert_eq!(
            commit_external_sync_with_guards(
                "acc-new",
                "",
                || Ok(()),
                || false,
                || Some("".into()),
                |_| true,
                |_| {
                    committed = true;
                    Ok(true)
                },
            )
            .unwrap(),
            ReconcileOutcome::AbortedCredentialChanged
        );
        assert!(!committed);

        let busy = commit_external_sync_with_guards(
            "acc-new",
            "fp-1",
            || Err::<(), String>("ANTIGRAVITY_SWITCH_BUSY".into()),
            || false,
            || Some("fp-1".into()),
            |_| true,
            |_| {
                committed = true;
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(busy, ReconcileOutcome::SkippedBusy);
        assert!(!committed);

        let pending = commit_external_sync_with_guards(
            "acc-new",
            "fp-1",
            || Ok(()),
            || true,
            || Some("fp-1".into()),
            |_| true,
            |_| {
                committed = true;
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(pending, ReconcileOutcome::SkippedPendingSwitch);
        assert!(!committed);

        // TOCTOU: credential changes between initial verification and pre-commit re-read.
        let calls = std::cell::Cell::new(0);
        let toctou = commit_external_sync_with_guards(
            "acc-new",
            "fp-1",
            || Ok(()),
            || false,
            || {
                let n = calls.get();
                calls.set(n + 1);
                Some(if n == 0 { "fp-1".into() } else { "fp-2".into() })
            },
            |_| true,
            |_| {
                committed = true;
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(toctou, ReconcileOutcome::AbortedCredentialChanged);
        assert!(!committed);

        let clean = commit_external_sync_with_guards(
            "acc-new",
            "fp-1",
            || Ok(()),
            || false,
            || Some("fp-1".into()),
            |_| true,
            |_| {
                committed = true;
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(
            clean,
            ReconcileOutcome::Updated {
                account_id: "acc-new".into(),
            }
        );
        assert!(committed);
    }

    #[test]
    fn reconcile_flow_preserves_manual_selection_across_unrelated_imports_and_retries_after_toctou()
    {
        let cache: Mutex<Option<ReconciledObservation>> = Mutex::new(None);
        let epoch = AtomicU64::new(0);
        let accounts =
            std::cell::RefCell::new(vec![test_account("acc-a", "a@example.test", "rt-a", false)]);
        let current_id = std::cell::RefCell::new(Some("acc-old".to_string()));
        let live = std::cell::RefCell::new(Some(AntigravityCredentialObservation {
            refresh_token: "rt-a".into(),
            verified_email: None,
            fingerprint: "fp-a".into(),
        }));

        // Startup reconcile switches stale acc-old -> acc-a and marks known match in cache.
        let first = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| {
                Ok(BindingSyncPlan {
                    update_legacy_binding: false,
                    update_ide_binding: false,
                })
            },
            |id, _| {
                *current_id.borrow_mut() = Some(id.to_string());
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(
            first,
            ReconcileOutcome::Updated {
                account_id: "acc-a".into()
            }
        );
        assert_eq!(current_id.borrow().as_deref(), Some("acc-a"));

        // Manual UI selection changes current_id while live credential remains unchanged.
        *current_id.borrow_mut() = Some("acc-manual".into());
        // Unrelated account import calls the real helper and preserves `the matched ID`.
        on_account_catalog_updated(&epoch, &cache, "other");
        let unchanged = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(unchanged, ReconcileOutcome::Unchanged);
        assert_eq!(current_id.borrow().as_deref(), Some("acc-manual"));

        on_account_catalog_updated(&epoch, &cache, "acc-a");
        assert!(cache.lock().unwrap().is_none());
        let failed = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| Err("settings".into()),
            |_, _| unreachable!(),
        );
        assert_eq!(failed.unwrap_err(), "settings");
        assert!(cache.lock().unwrap().is_none());

        // Concurrent `upsert_account` during `load_accounts` prevents stale `a missing match`.
        *live.borrow_mut() = Some(AntigravityCredentialObservation {
            refresh_token: "rt-b".into(),
            verified_email: None,
            fingerprint: "fp-b".into(),
        });
        let racy_missing = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || {
                let snapshot = accounts.borrow().clone();
                accounts
                    .borrow_mut()
                    .push(test_account("acc-b", "b@example.test", "rt-b", false));
                on_account_catalog_updated(&epoch, &cache, "other");
                Ok(snapshot)
            },
            || Ok(current_id.borrow().clone()),
            |_| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(racy_missing, ReconcileOutcome::NoMatchingAccount);
        assert!(cache.lock().unwrap().is_none());

        // Subsequent poll sees `fp-b` matched cleanly; TOCTOU aborts before commit without locking cache.
        let read_count = std::cell::Cell::new(0);
        let toctou = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || {
                let n = read_count.get();
                read_count.set(n + 1);
                Ok(Some(AntigravityCredentialObservation {
                    refresh_token: if n == 0 { "rt-b".into() } else { "rt-c".into() },
                    verified_email: None,
                    fingerprint: if n == 0 { "fp-b".into() } else { "fp-c".into() },
                }))
            },
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| {
                Ok(BindingSyncPlan {
                    update_legacy_binding: false,
                    update_ide_binding: false,
                })
            },
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(toctou, ReconcileOutcome::AbortedCredentialChanged);
        assert!(cache.lock().unwrap().is_none());

        // Subsequent poll commits cleanly once credential stabilizes on fp-b.
        // First simulate a concurrent upsert replacing acc-b's refresh token mid-read: positive match aborts.
        let racy_positive = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || {
                let snapshot = accounts.borrow().clone();
                if let Some(acc) = accounts.borrow_mut().iter_mut().find(|a| a.id == "acc-b") {
                    acc.token.refresh_token = "rt-b-rotated".into();
                }
                on_account_catalog_updated(&epoch, &cache, "other");
                Ok(snapshot)
            },
            || Ok(current_id.borrow().clone()),
            |_| {
                Ok(BindingSyncPlan {
                    update_legacy_binding: false,
                    update_ide_binding: false,
                })
            },
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(racy_positive, ReconcileOutcome::AbortedCredentialChanged);
        assert!(cache.lock().unwrap().is_none());

        // Restore acc-b's token and verify clean commit succeeds.
        if let Some(acc) = accounts.borrow_mut().iter_mut().find(|a| a.id == "acc-b") {
            acc.token.refresh_token = "rt-b".into();
        }
        let recovered = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| {
                Ok(BindingSyncPlan {
                    update_legacy_binding: false,
                    update_ide_binding: false,
                })
            },
            |id, _| {
                *current_id.borrow_mut() = Some(id.to_string());
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(
            recovered,
            ReconcileOutcome::Updated {
                account_id: "acc-b".into()
            }
        );
        assert_eq!(current_id.borrow().as_deref(), Some("acc-b"));

        // Non-concurrent missing account caches `a missing match`, then real helper clears it.
        *live.borrow_mut() = Some(AntigravityCredentialObservation {
            refresh_token: "rt-d".into(),
            verified_email: None,
            fingerprint: "fp-d".into(),
        });
        let cached_missing = reconcile_with_hooks(
            &cache,
            &epoch,
            || Ok(()),
            || false,
            || Ok(live.borrow().clone()),
            || Ok(accounts.borrow().clone()),
            || Ok(current_id.borrow().clone()),
            |_| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(cached_missing, ReconcileOutcome::NoMatchingAccount);
        assert_eq!(
            cache
                .lock()
                .unwrap()
                .as_ref()
                .map(|s| s.matched_id.is_some()),
            Some(false)
        );
        on_account_catalog_updated(&epoch, &cache, "other");
        assert!(cache.lock().unwrap().is_none());
    }
}
