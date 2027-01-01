use super::*;
use crate::modules::config::{CodexResetCreditPreference, CodexSwitchCriterion, CodexSwitchOrder};
use std::cmp::Ordering;

pub(super) fn limits(account: &CodexAccount, global: (i32, i32)) -> (i32, i32) {
    account
        .auto_switch_thresholds
        .map(|[short, week]| (short.min(100) as i32, week.min(100) as i32))
        .unwrap_or(global)
}

pub(super) fn eligible(account: &CodexAccount, global: (i32, i32)) -> Option<CodexSwitchCandidate> {
    let (short, week) = limits(account, global);
    build_switch_candidate(account, short, week)
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Exclusions {
    pub outside_scope: usize,
    pub missing_quota: usize,
    pub at_or_below_threshold: usize,
    pub using_individual_thresholds: usize,
}

pub(super) fn candidates(
    accounts: &[CodexAccount], current_id: &str, monitored: &HashSet<String>, global: (i32, i32),
) -> (Vec<CodexSwitchCandidate>, Exclusions) {
    let mut excluded = Exclusions::default();
    let mut candidates = Vec::new();
    for account in accounts.iter().filter(|account| account.id != current_id) {
        if !monitored.contains(&account.id) {
            excluded.outside_scope += 1;
        } else if let Some(candidate) = eligible(account, global) {
            candidates.push(candidate);
        } else if extract_quota_metrics(account).is_empty() {
            excluded.missing_quota += 1;
        } else {
            excluded.at_or_below_threshold += 1;
            excluded.using_individual_thresholds += usize::from(account.auto_switch_thresholds.is_some());
        }
    }
    (candidates, excluded)
}

pub(super) fn recovery_reset(account: &CodexAccount, global: (i32, i32), now: i64) -> Option<i64> {
    if account.quota_error.is_some() {
        return None;
    }
    let quota = account.quota.as_ref()?;
    let (short, week) = limits(account, global);
    let metrics = extract_quota_metrics(account);
    let blocked = metrics
        .iter()
        .filter(|m| metric_crossed_threshold(m, short, week))
        .map(|m| match m.key {
            "primary_window" => quota.hourly_reset_time,
            "secondary_window" => quota.weekly_reset_time,
            _ => None,
        });
    crate::modules::codex_session_resume::recovery_reset(blocked, now)
}

fn remaining(account: &CodexAccount) -> Option<i32> {
    let quota = account.quota.as_ref()?;
    if account.quota_error.is_some() {
        return None;
    }
    // An exhausted short window is still a real window. Only a confirmed
    // single weekly window can replace it for this comparison.
    let metrics = extract_quota_metrics(account);
    let short = metrics
        .iter()
        .find(|metric| quota_metric_threshold(metric, 1, 0) == Some(1));
    short.map(|m| m.percentage).or_else(|| {
        let weekly = metrics.first()?;
        (metrics.len() == 1
            && (quota.hourly_window_present == Some(false)
                || weekly
                    .window_minutes
                    .is_some_and(|minutes| minutes >= 7 * 24 * 60 - 1)))
        .then_some(weekly.percentage)
    })
}

fn expiry(account: &CodexAccount) -> Option<chrono::NaiveDate> {
    let raw = account.subscription_active_until.as_deref()?.trim();
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .or_else(|| {
            let ts = crate::modules::codex_quota::parse_subscription_timestamp(raw)?;
            chrono::DateTime::from_timestamp(ts, 0)
                .map(|t| t.with_timezone(&chrono::Local).date_naive())
        })
}

fn plan_rank(account: &CodexAccount, plans: &[String]) -> usize {
    let plan = account
        .plan_type
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let key = [
        "enterprise",
        "business",
        "team",
        "edu",
        "go",
        "plus",
        "pro",
        "free",
    ]
    .into_iter()
    .find(|name| plan.contains(name))
    .unwrap_or(&plan);
    plans
        .iter()
        .position(|p| p.eq_ignore_ascii_case(key))
        .unwrap_or(usize::MAX)
}

pub(super) fn pick(
    candidates: Vec<CodexSwitchCandidate>,
    order: &CodexSwitchOrder,
) -> Option<CodexAccount> {
    pick_at(candidates, order, chrono::Utc::now().timestamp())
}

pub(super) fn pick_at(
    candidates: Vec<CodexSwitchCandidate>,
    order: &CodexSwitchOrder,
    now: i64,
) -> Option<CodexAccount> {
    if order.rules.is_empty() {
        return pick_best_candidate(candidates);
    }
    let compare_credit = order.rules.contains(&CodexSwitchCriterion::ResetCredit);
    // Compute the sort keys once for each eligible account.
    let rank = |c: CodexSwitchCandidate| {
        let a = &c.account;
        let keys = (
            plan_rank(a, &order.plans),
            expiry(a),
            remaining(a),
            compare_credit && has_available_reset_credit(a, now),
        );
        (keys, c.account)
    };
    candidates
        .into_iter()
        .map(rank)
        .min_by(|(a, aa), (b, bb)| {
            for rule in &order.rules {
                let cmp = match rule {
                    CodexSwitchCriterion::Plan => a.0.cmp(&b.0),
                    CodexSwitchCriterion::Expiry => {
                        a.1.is_none().cmp(&b.1.is_none()).then(a.1.cmp(&b.1))
                    }
                    CodexSwitchCriterion::Remaining => b.2.cmp(&a.2),
                    CodexSwitchCriterion::ResetCredit => {
                        match order.reset_credit_preference.unwrap_or_default() {
                            CodexResetCreditPreference::WithCreditFirst => b.3.cmp(&a.3),
                            CodexResetCreditPreference::WithoutCreditFirst => a.3.cmp(&b.3),
                        }
                    }
                };
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            aa.last_used.cmp(&bb.last_used)
        })
        .map(|(_, a)| a)
}

// Only store the lifetime of the last usable credit. Card identifiers and
// redemption decisions never enter the automatic switching cache.
#[derive(Clone, Copy, Default)]
pub(super) struct CreditAvailability {
    expires_at: Option<i64>,
    without_expiry: bool,
}

impl CreditAvailability {
    pub(super) fn from_quota(quota: &crate::models::codex::CodexQuota) -> Option<Self> {
        Self::from_details(
            quota.reset_credits_available, &quota.reset_credits, quota.reset_credits_next_expires_at,
        )
    }

    pub(super) fn from_details(
        count: Option<i64>,
        credits: &[crate::models::codex::CodexResetCredit],
        next_expires_at: Option<i64>,
    ) -> Option<Self> {
        if count.is_some_and(|n| n <= 0) {
            return Some(Self::default());
        }
        if credits.is_empty() {
            // An elapsed first expiry does not imply all cards have expired.
            return (count == Some(1) && next_expires_at.is_some())
                .then_some(Self { expires_at: next_expires_at, without_expiry: false });
        }
        let mut result = Self::default();
        for credit in credits {
            if !credit.has_available_status() {
                continue;
            }
            if let Some(expiry) = credit.expires_at {
                result.expires_at = result.expires_at.max(Some(expiry));
            } else {
                result.without_expiry = true;
            }
        }
        Some(result)
    }

    pub(super) fn available(self, now: i64) -> bool {
        self.without_expiry || self.expires_at.is_some_and(|at| at > now)
    }

    pub(super) fn refresh_after(self, now: i64) -> Duration {
        self.expires_at.filter(|&at| !self.without_expiry && at > now)
            .map(|at| Duration::from_secs(at.saturating_sub(now) as u64).min(CREDIT_REFRESH))
            .unwrap_or(CREDIT_REFRESH)
    }
}

pub(super) fn has_available_reset_credit(account: &CodexAccount, now: i64) -> bool {
    if account.is_api_key_auth() || account.quota_error.is_some() {
        return false;
    }
    let Some(quota) = account.quota.as_ref() else {
        return false;
    };
    CreditAvailability::from_quota(quota)
        .or_else(|| cached_reset_credit_availability(account))
        .map_or_else(|| quota.reset_credits_available.is_some_and(|n| n > 0), |state| state.available(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::codex::CodexResetCredit;
    use CodexSwitchCriterion::*;

    const NOW: i64 = 1_700_000_000;

    fn account(id: &str, short: Option<i32>, week: i32) -> CodexAccount {
        let mut a = CodexAccount::new(
            id.into(),
            format!("{id}@example.invalid"),
            CodexTokens {
                access_token: String::new(),
                id_token: String::new(),
                refresh_token: None,
            },
        );
        a.quota = Some(
            serde_json::from_value(serde_json::json!({
                "hourly_percentage":short.unwrap_or(0),"hourly_window_present":short.is_some(),
                "weekly_percentage":week,"weekly_window_present":true
            }))
            .unwrap(),
        );
        a
    }
    #[test]
    fn fingerprint_exclusion_applies_to_all_and_selected_without_blocking_switch_away() {
        let accounts = [
            account("current", Some(0), 90),
            account("bad", Some(100), 100),
            account("bad-other", Some(50), 50),
        ];
        let blocked = HashSet::from(["current".to_owned(), "bad".to_owned()]);
        for mode in [
            CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_ALL,
            CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED,
        ] {
            let selected = vec!["current".into(), "bad".into(), "bad-other".into()];
            let mut ids = resolve_monitored_auto_switch_account_ids(mode, &selected, &accounts);
            exclude_fingerprint_targets(&mut ids, "current", &blocked);
            assert!(ids.contains("current"));
            let (options, _) = candidates(&accounts, "current", &ids, (10, 10));
            assert_eq!(options.len(), 1);
            assert_eq!(options[0].account.id, "bad-other");
            assert_eq!(selected.len(), 3);
        }
        let mut ids = resolve_monitored_auto_switch_account_ids(
            CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED,
            &["current".into(), "bad".into()],
            &accounts,
        );
        exclude_fingerprint_targets(&mut ids, "current", &blocked);
        assert!(candidates(&accounts, "current", &ids, (10, 10))
            .0
            .is_empty());
    }

    #[test]
    fn timed_recovery_respects_scope_of_windows_and_individual_thresholds() {
        let mut a = account("a", Some(8), 0);
        a.quota.as_mut().unwrap().hourly_reset_time = Some(NOW + 120);
        a.quota.as_mut().unwrap().weekly_reset_time = Some(NOW + 30);
        assert_eq!(recovery_reset(&a, (5, 5), NOW), Some(NOW + 30));
        a.auto_switch_thresholds = Some([10, 5]);
        assert_eq!(recovery_reset(&a, (5, 5), NOW), Some(NOW + 120));
        a.quota.as_mut().unwrap().hourly_reset_time = None;
        assert_eq!(recovery_reset(&a, (5, 5), NOW), None);
        a.quota.as_mut().unwrap().hourly_window_present = Some(false);
        assert_eq!(recovery_reset(&a, (5, 5), NOW), Some(NOW + 30));
        a.quota.as_mut().unwrap().weekly_percentage = 80;
        assert_eq!(recovery_reset(&a, (5, 5), NOW), None);
    }

    fn best(accts: &[CodexAccount], rules: Vec<CodexSwitchCriterion>) -> String {
        let order = CodexSwitchOrder {
            rules,
            plans: vec!["plus".into(), "pro".into()],
            reset_credit_preference: None,
        };
        pick_at(
            accts.iter().filter_map(|a| eligible(a, (0, 0))).collect(),
            &order,
            NOW,
        )
        .unwrap()
        .id
    }

    fn best_with_preference(
        accts: &[CodexAccount],
        rules: Vec<CodexSwitchCriterion>,
        preference: Option<CodexResetCreditPreference>,
    ) -> String {
        let order = CodexSwitchOrder {
            rules,
            plans: vec!["plus".into(), "pro".into()],
            reset_credit_preference: preference,
        };
        pick_at(
            accts.iter().filter_map(|a| eligible(a, (0, 0))).collect(),
            &order,
            NOW,
        )
        .unwrap()
        .id
    }

    fn with_credit(mut account: CodexAccount, credit: CodexResetCredit) -> CodexAccount {
        account.quota.as_mut().unwrap().reset_credits = vec![credit];
        account
    }

    fn credit(
        status: Option<&str>,
        expires_at: Option<i64>,
        redeemed_at: Option<i64>,
    ) -> CodexResetCredit {
        CodexResetCredit {
            id: None,
            status: status.map(str::to_owned),
            reset_type: None,
            granted_at: None,
            expires_at,
            redeemed_at,
            raw_status: None,
        }
    }
    #[test]
    fn candidate_diagnostics_do_not_change_scope_or_block_a_weekly_only_target() {
        let current = account("current", Some(0), 70);
        let outside = account("outside", Some(90), 90);
        let mut missing = account("missing", Some(85), 85);
        missing.quota = None;
        let mut custom = account("custom", Some(40), 80);
        custom.auto_switch_thresholds = Some([40, 0]);
        let weekly = account("weekly", None, 25);
        let accounts = [current, outside, missing, custom, weekly];
        let scope = ["current", "missing", "custom", "weekly"].map(str::to_owned).into();
        let (options, excluded) = candidates(&accounts, "current", &scope, (10, 15));
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].account.id, "weekly");
        assert_eq!(excluded, Exclusions { outside_scope: 1, missing_quota: 1,
            at_or_below_threshold: 1, using_individual_thresholds: 1 });
    }

    #[test]
    fn individual_thresholds_apply_to_both_windows_and_release_after_reset() {
        let mut a = account("a", Some(10), 35);
        assert!(eligible(&a, (20, 20)).is_none());
        a.auto_switch_thresholds = Some([0, 40]);
        assert!(eligible(&a, (20, 20)).is_none());
        a.quota.as_mut().unwrap().weekly_percentage = 40;
        assert!(eligible(&a, (20, 20)).is_none());
        a.quota.as_mut().unwrap().weekly_percentage = 41;
        assert!(eligible(&a, (20, 20)).is_some());
        a.quota.as_mut().unwrap().hourly_percentage = 0;
        assert!(eligible(&a, (20, 20)).is_none());
        assert_eq!(remaining(&a), Some(0));
        let mut weekly = account("w", None, 60);
        weekly.auto_switch_thresholds = Some([95, 40]);
        assert!(eligible(&weekly, (0, 0)).is_some());
        weekly.auto_switch_thresholds = None;
        assert_eq!(limits(&weekly, (20, 30)), (20, 30));
    }
    #[test]
    fn remaining_compares_short_and_weekly_percentages_directly() {
        let a = account("a", Some(90), 40);
        let b = account("b", Some(60), 95);
        let c = account("c", None, 80);
        assert_eq!(best(&[a.clone(), b.clone(), c.clone()], vec![]), "c");
        assert_eq!(best(&[b.clone(), c.clone(), a], vec![Remaining]), "a");
        assert_eq!(best(&[b, c], vec![Remaining]), "c");
    }
    #[test]
    fn custom_order_breaks_ties_by_next_rule_then_oldest_use() {
        let mut a = account("a", Some(90), 40);
        let mut b = account("b", None, 90);
        a.plan_type = Some("PRO".into());
        b.plan_type = Some("plus".into());
        a.subscription_active_until = Some("2027-01-02".into());
        a.last_used = 1;
        b.last_used = 2;
        let pair = [a.clone(), b.clone()];
        assert_eq!(best(&pair, vec![Remaining, Plan]), "b");
        assert_eq!(best(&pair, vec![Expiry, Plan]), "a");
        b.subscription_active_until = a.subscription_active_until.clone();
        assert_eq!(best(&[a.clone(), b.clone()], vec![Expiry, Plan]), "b");
        assert_eq!(best(&[b, a], vec![Expiry, Remaining]), "a");
    }
    #[test]
    fn no_recommendation_for_single_or_exhausted_accounts() {
        let a = account("a", Some(0), 50);
        assert!(pick_quota_alert_recommendation(std::slice::from_ref(&a), "a", 10, 10).is_none());
        let b = account("b", Some(10), 50);
        assert!(pick_quota_alert_recommendation(&[a.clone(), b], "a", 10, 10).is_none());
        assert!(
            pick_quota_alert_recommendation(&[a, account("c", Some(11), 50)], "a", 10, 10)
                .is_some()
        );
    }

    #[test]
    fn reset_credit_is_a_first_class_sort_rule_and_respects_rule_order() {
        let a = with_credit(
            account("a", Some(60), 60),
            credit(None, Some(NOW + 1), None),
        );
        let b = account("b", Some(90), 90);
        assert_eq!(
            best_with_preference(
                &[a.clone(), b.clone()],
                vec![ResetCredit, Remaining],
                Some(CodexResetCreditPreference::WithCreditFirst),
            ),
            "a"
        );
        assert_eq!(
            best_with_preference(
                &[a.clone(), b.clone()],
                vec![Remaining, ResetCredit],
                Some(CodexResetCreditPreference::WithCreditFirst),
            ),
            "b"
        );
        let c = with_credit(
            account("c", Some(40), 40),
            credit(None, Some(NOW + 1), None),
        );
        assert_eq!(best(&[a.clone(), c], vec![ResetCredit, Remaining]), "a");
        assert_eq!(
            best(
                &[b.clone(), account("d", Some(80), 80)],
                vec![ResetCredit, Remaining]
            ),
            "b"
        );
        let e = with_credit(
            account("e", Some(90), 90),
            credit(None, Some(NOW + 1), None),
        );
        assert_eq!(best(&[b.clone(), e], vec![Remaining, ResetCredit]), "e");
        assert_eq!(best(&[a, b], vec![ResetCredit]), "a");
    }

    #[test]
    fn without_credit_first_uses_following_rules_and_last_used_for_ties() {
        let mut a = account("a", Some(60), 60);
        let mut b = with_credit(
            account("b", Some(90), 90),
            credit(None, Some(NOW + 1), None),
        );
        a.plan_type = Some("pro".into());
        b.plan_type = Some("plus".into());
        a.last_used = 2;
        b.last_used = 1;
        assert_eq!(
            best_with_preference(
                &[a.clone(), b.clone()],
                vec![ResetCredit, Plan],
                Some(CodexResetCreditPreference::WithoutCreditFirst),
            ),
            "a"
        );
        // Same credit status: break ties by Plan, Remaining, then oldest last_used.
        let mut c = account("c", Some(80), 80);
        c.plan_type = Some("plus".into());
        c.last_used = 10;
        assert_eq!(
            best_with_preference(
                &[a.clone(), c.clone()],
                vec![ResetCredit, Plan],
                Some(CodexResetCreditPreference::WithoutCreditFirst),
            ),
            "c"
        );
        assert_eq!(
            best_with_preference(
                &[a.clone(), c.clone()],
                vec![ResetCredit, Remaining],
                Some(CodexResetCreditPreference::WithoutCreditFirst),
            ),
            "c"
        );
        c.quota.as_mut().unwrap().hourly_percentage = 60;
        assert_eq!(
            best_with_preference(
                &[c, a],
                vec![ResetCredit, Remaining],
                Some(CodexResetCreditPreference::WithoutCreditFirst),
            ),
            "a"
        );
    }

    #[test]
    fn reset_credit_defaults_to_with_credit_first() {
        let a = with_credit(
            account("a", Some(60), 60),
            credit(None, Some(NOW + 1), None),
        );
        let b = account("b", Some(60), 60);
        assert_eq!(best(&[b, a], vec![ResetCredit]), "a");
    }

    #[test]
    fn reset_credit_details_filter_used_expired_and_non_available_cards() {
        for card in [
            credit(Some("redeemed"), Some(NOW + 1), None),
            credit(Some("used"), Some(NOW + 1), None),
            credit(Some("consumed"), Some(NOW + 1), None),
            credit(None, Some(NOW + 1), Some(NOW - 1)),
            credit(Some("expired"), Some(NOW + 1), None),
            credit(None, Some(NOW), None),
            credit(None, Some(NOW - 1), None),
            credit(Some("pending"), Some(NOW + 1), None),
        ] {
            let mut acct = with_credit(account("a", Some(60), 60), card);
            acct.quota.as_mut().unwrap().reset_credits_available = Some(1);
            assert!(!has_available_reset_credit(&acct, NOW));
        }
        let mut account = with_credit(
            account("a", Some(60), 60),
            credit(Some("expired"), Some(NOW), None),
        );
        account
            .quota
            .as_mut()
            .unwrap()
            .reset_credits
            .push(credit(None, Some(NOW + 1), None));
        account.quota.as_mut().unwrap().reset_credits_available = Some(1);
        assert!(has_available_reset_credit(&account, NOW));
        account.quota.as_mut().unwrap().reset_credits[1].status = Some(" available ".into());
        assert!(has_available_reset_credit(&account, NOW));
    }

    #[test]
    fn reset_credit_summary_reuses_only_matching_live_details_and_never_filters_candidates() {
        let mut a = account("reset-cache-case", Some(60), 60);
        a.user_id = Some("owner".into());
        a.account_id = Some("workspace".into());
        a.quota.as_mut().unwrap().reset_credits_available = Some(1);
        let b = account("reset-cache-other", Some(90), 90);
        let mut snapshot = crate::modules::codex_quota::CodexResetCreditsSnapshot {
            available_count: Some(1),
            credits: vec![credit(Some("available"), Some(NOW + 1), None)],
            next_expires_at: Some(NOW + 1),
            selection: Err(()),
        };
        let older = begin_reset_credit_details(&a).unwrap();
        remember_reset_credit_details(&a, &snapshot, older);
        observe_reset_credit_summary(&a, &a, Instant::now(), false);
        assert!(has_available_reset_credit(&a, NOW));
        assert!(!has_available_reset_credit(&a, NOW + 1));
        assert_eq!(best(&[a.clone(), b.clone()], vec![ResetCredit, Remaining]), a.id);
        assert_eq!(best(&[a.clone(), b.clone()], vec![]), b.id);
        snapshot.credits[0].redeemed_at = Some(NOW);
        remember_reset_credit_details(&a, &snapshot, begin_reset_credit_details(&a).unwrap());
        snapshot.credits[0].redeemed_at = None;
        remember_reset_credit_details(&a, &snapshot, older);
        assert!(!has_available_reset_credit(&a, NOW));
        assert_eq!(best(&[a.clone(), b.clone()], vec![ResetCredit, Remaining]), b.id);
        assert_eq!(best(&[a.clone()], vec![ResetCredit]), a.id);
        let mut changed = a.clone();
        changed.user_id = Some("replacement".into());
        assert!(cached_reset_credit_availability(&changed).is_none());
        changed = a.clone();
        changed.account_id = Some("other".into());
        assert!(cached_reset_credit_availability(&changed).is_none());
        changed = a.clone();
        changed.organization_id = Some("different".into());
        assert!(cached_reset_credit_availability(&changed).is_none());
        a.quota.as_mut().unwrap().reset_credits_available = Some(2);
        assert!(cached_reset_credit_availability(&a).is_none());
        assert!(has_available_reset_credit(&a, NOW));
        let quota = a.quota.as_mut().unwrap();
        quota.reset_credits_available = Some(0);
        quota.reset_credits = snapshot.credits;
        observe_reset_credit_summary(&a, &a, Instant::now(), false);
        assert!(!has_available_reset_credit(&a, NOW));
    }

    #[test]
    fn reset_credit_expiry_survives_count_only_refresh_and_missing_details() {
        let mut a = account("reset-summary-case", Some(80), 80);
        let expires = chrono::Utc::now().timestamp() + 300;
        a.quota.as_mut().unwrap().reset_credits_available = Some(1);
        let mut old = a.clone();
        old.quota.as_mut().unwrap().reset_credits_next_expires_at = Some(expires);
        observe_reset_credit_summary(&a, &old, Instant::now(), false);
        assert!(has_available_reset_credit(&a, expires - 1));
        assert!(!has_available_reset_credit(&a, expires));

        let summary = crate::modules::codex_quota::CodexResetCreditsSnapshot {
            available_count: Some(1),
            credits: Vec::new(),
            next_expires_at: None,
            selection: Err(()),
        };
        remember_reset_credit_details(&a, &summary, begin_reset_credit_details(&a).unwrap());
        assert!(!has_available_reset_credit(&a, expires));
        assert!(a.quota_error.is_none());
        assert!(eligible(&a, (0, 0)).is_some());

        let mut details = summary;
        details.available_count = Some(2);
        details.credits = vec![
            credit(Some("available"), Some(expires), None),
            credit(Some("available"), Some(expires + 1), None),
        ];
        a.quota.as_mut().unwrap().reset_credits_available = Some(2);
        remember_reset_credit_details(&a, &details, begin_reset_credit_details(&a).unwrap());
        assert!(has_available_reset_credit(&a, expires));
        assert!(!has_available_reset_credit(&a, expires + 1));
        a.quota.as_mut().unwrap().reset_credits_available = Some(0);
        observe_reset_credit_summary(&a, &a, Instant::now(), false);
    }

    #[test]
    fn reset_credit_retired_queries_cannot_repopulate_matching_counts() {
        let mut a = account("reset-race-case", Some(80), 80);
        a.quota.as_mut().unwrap().reset_credits_available = Some(1);
        let old = begin_reset_credit_details(&a).unwrap();
        let stale = crate::modules::codex_quota::CodexResetCreditsSnapshot {
            available_count: Some(0),
            credits: vec![],
            next_expires_at: None,
            selection: Err(()),
        };
        let mut current = a.clone();
        current.quota.as_mut().unwrap().reset_credits_available = Some(0);
        observe_reset_credit_summary(&current, &a, Instant::now(), false);
        remember_reset_credit_details(&a, &stale, old);
        assert!(cached_reset_credit_availability(&a).is_none());
        assert!(has_available_reset_credit(&a, NOW));

        let previous = begin_reset_credit_details(&a).unwrap();
        current.account_id = Some("new-workspace".into());
        current.quota.as_mut().unwrap().reset_credits_available = Some(1);
        current.quota.as_mut().unwrap().reset_credits_next_expires_at = Some(NOW + 1);
        observe_reset_credit_summary(&current, &a, Instant::now(), false);
        remember_reset_credit_details(&a, &stale, previous);
        assert!(cached_reset_credit_availability(&a).is_none());
        assert!(cached_reset_credit_availability(&current).unwrap().available(NOW));
        current.quota.as_mut().unwrap().reset_credits_available = Some(0);
        observe_reset_credit_summary(&current, &current, Instant::now(), false);
    }

    #[test]
    fn reset_credit_details_are_requested_only_for_enabled_rule_and_scope() {
        let mut cfg = crate::modules::config::UserConfig::default();
        cfg.codex_auto_switch_enabled = true;
        cfg.codex_auto_switch_order.rules = vec![Plan, Remaining];
        assert!(!reset_credit_order_enabled("a", &cfg));
        cfg.codex_auto_switch_order.rules.push(ResetCredit);
        assert!(reset_credit_order_enabled("a", &cfg));
        cfg.codex_auto_switch_account_scope_mode = CODEX_AUTO_SWITCH_ACCOUNT_SCOPE_SELECTED.into();
        cfg.codex_auto_switch_selected_account_ids = vec![" a ".into()];
        assert!(reset_credit_order_enabled("a", &cfg));
        assert!(!reset_credit_order_enabled("b", &cfg));
        cfg.codex_auto_switch_enabled = false;
        assert!(!reset_credit_order_enabled("a", &cfg));
    }

    #[test]
    fn reset_credit_summary_handles_expiry_and_api_key_accounts() {
        let mut account = account("a", Some(60), 60);
        account.quota.as_mut().unwrap().reset_credits_available = Some(1);
        account
            .quota
            .as_mut()
            .unwrap()
            .reset_credits_next_expires_at = Some(NOW);
        assert!(!has_available_reset_credit(&account, NOW));
        account
            .quota
            .as_mut()
            .unwrap()
            .reset_credits_next_expires_at = Some(NOW + 1);
        assert!(has_available_reset_credit(&account, NOW));
        account
            .quota
            .as_mut()
            .unwrap()
            .reset_credits_next_expires_at = None;
        assert!(has_available_reset_credit(&account, NOW));
        let mut api_key = CodexAccount::new_api_key(
            "api".into(),
            "key".into(),
            "secret".into(),
            Default::default(),
            None,
            None,
            None,
            vec![],
        );
        api_key.quota = account.quota.clone();
        assert!(!has_available_reset_credit(&api_key, NOW));
        account.quota.as_mut().unwrap().reset_credits_available = Some(0);
        assert!(!has_available_reset_credit(&account, NOW));
        account.quota.as_mut().unwrap().reset_credits_available = None;
        assert!(!has_available_reset_credit(&account, NOW));
    }
}
