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
    // Compute the sort keys once for each eligible account.
    let rank = |c: CodexSwitchCandidate| {
        let a = &c.account;
        let keys = (
            plan_rank(a, &order.plans),
            expiry(a),
            remaining(a),
            has_available_reset_credit(a, now),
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

pub(super) fn has_available_reset_credit(account: &CodexAccount, now: i64) -> bool {
    if account.is_api_key_auth() || account.quota_error.is_some() {
        return false;
    }
    let Some(quota) = account.quota.as_ref() else {
        return false;
    };
    if !quota.reset_credits.is_empty() {
        return quota.reset_credits.iter().any(|credit| {
            if credit.redeemed_at.is_some() {
                return false;
            }
            let status = credit
                .status
                .as_deref()
                .or(credit.raw_status.as_deref())
                .map(|value| value.trim().to_ascii_lowercase());
            if status.is_some_and(|value| !value.is_empty() && value != "available") {
                return false;
            }
            credit.expires_at.is_none_or(|timestamp| timestamp > now)
        });
    }
    let Some(count) = quota.reset_credits_available else {
        return false;
    };
    count > 0
        && !(count == 1
            && quota
                .reset_credits_next_expires_at
                .is_some_and(|timestamp| timestamp <= now))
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
