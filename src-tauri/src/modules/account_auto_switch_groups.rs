use super::{
    collect_group_quotas, default_auto_switch_groups, reported_auto_switch_groups,
    summary_bucket_family, Account, AutoSwitchGroupDefinition, AutoSwitchGroupQuota, QuotaData,
    QuotaSummaryGroup, AUTO_SWITCH_SCOPE_ANY_GROUP,
};

enum GroupSource {
    Legacy(Vec<AutoSwitchGroupDefinition>),
    Summary(Vec<QuotaSummaryGroup>),
}

pub(super) struct AutoSwitchGroups {
    source: GroupSource,
    claude_threshold: Option<i32>,
    antigravity_threshold: Option<i32>,
    filtered: bool,
}

impl AutoSwitchGroups {
    pub(super) fn legacy(groups: Vec<AutoSwitchGroupDefinition>) -> Self {
        Self::new(GroupSource::Legacy(groups))
    }

    fn new(source: GroupSource) -> Self {
        Self {
            source,
            claude_threshold: None,
            antigravity_threshold: None,
            filtered: false,
        }
    }

    pub(super) fn resolve(
        scope: &str,
        legacy_groups: Vec<AutoSwitchGroupDefinition>,
        account: &Account,
    ) -> Self {
        let effective = super::account_with_effective_quota_now(account);
        if scope == AUTO_SWITCH_SCOPE_ANY_GROUP {
            if let Some(groups) = effective.quota.as_ref().and_then(fresh_quota_summary_groups) {
                return Self::new(GroupSource::Summary(
                    QuotaSummaryGroup::without_retired_argon(groups.to_vec()),
                ));
            }
        }
        let reported = collect_group_quotas(&effective, &legacy_groups);
        Self::legacy(reported_auto_switch_groups(scope, legacy_groups, &reported))
    }

    pub(super) fn with_family_settings(mut self, cfg: &crate::modules::config::UserConfig) -> Self {
        let enabled = |family| match family {
            Some(super::SummaryBucketFamily::Claude) => cfg.auto_switch_claude_enabled,
            Some(super::SummaryBucketFamily::Gemini | super::SummaryBucketFamily::Carbon) => {
                cfg.auto_switch_antigravity_enabled
            }
            None => true,
        };
        match &mut self.source {
            GroupSource::Legacy(groups) => groups.retain(|g| enabled(Some(g.summary_family))),
            GroupSource::Summary(groups) => groups.retain(|g| enabled(summary_family(g))),
        }
        self.claude_threshold = cfg
            .auto_switch_claude_threshold
            .map(super::normalize_auto_switch_threshold);
        self.antigravity_threshold = cfg
            .auto_switch_antigravity_threshold
            .map(super::normalize_auto_switch_threshold);
        self.filtered = !cfg.auto_switch_claude_enabled || !cfg.auto_switch_antigravity_enabled;
        self
    }

    pub(super) fn thresholds(
        &self,
        id: &str,
        threshold: i32,
        windows: Option<super::AutoSwitchWindowThresholds>,
    ) -> (i32, Option<super::AutoSwitchWindowThresholds>) {
        // A family override applies to every window in that family; None keeps
        // the existing single / per-window threshold policy exactly.
        self.family_threshold(id)
            .map_or((threshold, windows), |value| (value, None))
    }

    fn family_threshold(&self, id: &str) -> Option<i32> {
        let family = match &self.source {
            GroupSource::Legacy(groups) => {
                groups.iter().find(|g| g.id == id).map(|g| g.summary_family)
            }
            GroupSource::Summary(groups) => {
                groups.iter().find(|g| g.id == id).and_then(summary_family)
            }
        };
        match family {
            Some(super::SummaryBucketFamily::Claude) => self.claude_threshold,
            Some(super::SummaryBucketFamily::Gemini | super::SummaryBucketFamily::Carbon) => {
                self.antigravity_threshold
            }
            None => None,
        }
    }

    pub(super) fn weekly_reset(&self, account: &Account, now: i64) -> Option<i64> {
        let quota = account.quota.as_ref().filter(|q| !q.quota_data_stale && !q.quota_summary_stale)?;
        let time = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok()
            .map(|date| date.timestamp()).filter(|at| *at > now);
        if let Some(reported) = fresh_quota_summary_groups(quota) {
            return reported.iter().filter(|group| match &self.source {
                GroupSource::Summary(groups) => groups.iter().any(|g| g.id == group.id),
                GroupSource::Legacy(groups) => groups.iter().any(|g| Some(g.summary_family) == summary_family(group)),
            }).flat_map(|group| &group.windows).filter(|w| w.period == "weekly")
                .filter_map(|w| time(&w.reset_time)).min();
        }
        quota.models.iter().filter(|m| m.name.ends_with("weekly")).filter(|m| {
            let family = summary_bucket_family(&m.name);
            family.is_some() && match &self.source {
                GroupSource::Legacy(groups) => groups.iter().any(|g| Some(g.summary_family) == family),
                GroupSource::Summary(groups) => groups.iter().any(|g| summary_family(g) == family),
            }
        }).filter_map(|m| time(&m.reset_time)).min()
    }

    pub(super) fn ranking_percentage(&self, account: &Account) -> f64 {
        if !self.filtered
            && self.claude_threshold.is_none()
            && self.antigravity_threshold.is_none()
            && account.quota.as_ref().is_some_and(|q| !q.models.is_empty())
        {
            return super::average_quota_percentage(account);
        }
        let quotas = self.collect_quotas(account);
        if quotas.is_empty() {
            return 0.0;
        }
        quotas.iter().map(|g| g.percentage as f64).sum::<f64>() / quotas.len() as f64
    }

    pub(super) fn len(&self) -> usize {
        match &self.source {
            GroupSource::Legacy(groups) => groups.len(),
            GroupSource::Summary(groups) => groups.len(),
        }
    }

    pub(super) fn allows_credits_only(&self) -> bool {
        self.filtered && self.len() == 0
    }

    pub(super) fn labels(&self) -> (Vec<String>, Vec<String>) {
        match &self.source {
            GroupSource::Legacy(groups) => groups
                .iter()
                .map(|g| (g.id.clone(), g.name.clone()))
                .unzip(),
            GroupSource::Summary(groups) => groups
                .iter()
                .map(|g| (g.id.clone(), g.name.clone()))
                .unzip(),
        }
    }

    pub(super) fn collect_quotas(&self, account: &Account) -> Vec<AutoSwitchGroupQuota> {
        let effective = super::account_with_effective_quota_now(account);
        let monitored = match &self.source {
            GroupSource::Legacy(groups) => return collect_group_quotas(&effective, groups),
            GroupSource::Summary(groups) => groups,
        };
        let Some(quota) = effective.quota.as_ref() else {
            return Vec::new();
        };
        match fresh_quota_summary_groups(quota) {
            Some(reported) => monitored
                .iter()
                .filter_map(|target| {
                    reported
                        .iter()
                        .find(|group| group.id == target.id)
                        .and_then(summary_quota)
                })
                .collect(),
            None => monitored
                .iter()
                .filter_map(|target| legacy_quota(&effective, target))
                .collect(),
        }
    }
}

fn summary_family(group: &QuotaSummaryGroup) -> Option<super::SummaryBucketFamily> {
    group
        .windows
        .iter()
        .find_map(|w| summary_bucket_family(&w.id))
        .or_else(|| {
            group
                .models
                .iter()
                .find_map(|m| super::model_summary_family(m))
        })
        .or_else(|| {
            // New official Claude windows can arrive before their IDs are known.
            let name = group.name.trim();
            (name.eq_ignore_ascii_case("Claude") || name.eq_ignore_ascii_case("Claude Models"))
                .then_some(super::SummaryBucketFamily::Claude)
        })
}

fn fresh_quota_summary_groups(quota: &QuotaData) -> Option<&[QuotaSummaryGroup]> {
    if quota.quota_summary_stale {
        return None;
    }
    quota.quota_summary_groups.as_deref()
}

fn summary_quota(group: &QuotaSummaryGroup) -> Option<AutoSwitchGroupQuota> {
    let minimum = |period: &str| {
        group
            .windows
            .iter()
            .filter(|window| window.period == period)
            .map(|w| w.percentage)
            .min()
    };
    Some(AutoSwitchGroupQuota {
        id: group.id.clone(),
        name: group.name.clone(),
        percentage: group.windows.iter().map(|w| w.percentage).min()?,
        five_hour: minimum("5h"),
        weekly: minimum("weekly"),
        other_window: group
            .windows
            .iter()
            .filter(|window| !matches!(window.period.as_str(), "5h" | "weekly"))
            .map(|w| w.percentage)
            .min(),
        model_average: None,
    })
}

fn legacy_quota(account: &Account, target: &QuotaSummaryGroup) -> Option<AutoSwitchGroupQuota> {
    let family = target
        .windows
        .iter()
        .find_map(|window| summary_bucket_family(&window.id))?;
    let definitions: Vec<_> = default_auto_switch_groups()
        .into_iter()
        .filter(|group| group.summary_family == family)
        .collect();
    let quotas = collect_group_quotas(account, &definitions);
    if quotas.len() != definitions.len() {
        return None;
    }
    Some(AutoSwitchGroupQuota {
        id: target.id.clone(),
        name: target.name.clone(),
        percentage: quotas.iter().map(|group| group.percentage).min()?,
        five_hour: quotas.iter().filter_map(|group| group.five_hour).min(),
        weekly: quotas.iter().filter_map(|group| group.weekly).min(),
        other_window: None,
        model_average: quotas.iter().filter_map(|group| group.model_average).min(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TokenData;
    use serde_json::json;

    use super::super::{
        can_be_auto_switch_candidate, evaluate_auto_switch_trigger, AutoSwitchWindowThresholds,
        AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
    };

    fn account(id: &str, groups: serde_json::Value) -> Account {
        let mut account = Account::new(
            id.into(),
            "fixture@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut quota = QuotaData::new();
        quota.quota_summary_groups = QuotaSummaryGroup::parse(&json!({ "groups": groups }));
        for group in quota.quota_summary_groups.iter().flatten() {
            for window in &group.windows {
                quota.models.push(crate::models::quota::ModelQuota {
                    name: window.id.clone(),
                    display_name: None,
                    percentage: window.percentage,
                    reset_time: String::new(),
                    summary_exhausted: None,
                });
            }
        }
        account.quota = Some(quota);
        account
    }

    #[test]
    fn weekly_preference_ignores_expired_and_other_windows() {
        let mut acc = account("one", json!([{"displayName":"Gemini Models","buckets":[
            {"bucketId":"gemini-5h","window":"5h","remainingFraction":0.6},
            {"bucketId":"gemini-weekly","window":"weekly","remainingFraction":0.7}
        ]}]));
        let groups = AutoSwitchGroups::resolve(AUTO_SWITCH_SCOPE_ANY_GROUP, default_auto_switch_groups(), &acc);
        let summary = &mut acc.quota.as_mut().unwrap().quota_summary_groups.as_mut().unwrap()[0];
        for w in &mut summary.windows {
            w.reset_time = if w.period == "weekly" { "2026-01-01T00:00:00Z" } else { "2025-01-01T00:00:00Z" }.into();
        }
        assert_eq!(groups.weekly_reset(&acc, 1), Some(1767225600));
        assert_eq!(groups.weekly_reset(&acc, 1767225600), None);
        acc.quota.as_mut().unwrap().quota_summary_stale = true;
        assert_eq!(groups.weekly_reset(&acc, 1), None);
    }

    #[test]
    fn fresh_summary_windows_are_sufficient_even_without_legacy_models() {
        let fixture = |id: &str, fraction: f64| {
            let mut acc = account(id, json!([{"displayName":"Gemini Models","buckets":[
                {"bucketId":"gemini-5h","window":"5h","remainingFraction":fraction}
            ]}]));
            acc.quota.as_mut().unwrap().models.clear();
            acc
        };
        let current = fixture("current", 0.0);
        let groups = AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &current,
        );
        let hit = evaluate_auto_switch_trigger(
            &current, 0, AUTO_SWITCH_SCOPE_ANY_GROUP, &groups, false, 0, None,
        ).unwrap();
        assert_eq!(hit.hit_groups[0].percentage, 0);
        let eligible = |a: &Account| can_be_auto_switch_candidate(a, "current", 0, &groups, false, 0, None);
        let mut ready = fixture("ready", 0.75);
        assert!(eligible(&ready));
        assert_eq!(groups.ranking_percentage(&ready), 75.0);
        assert!(!eligible(&fixture("exhausted", 0.0)));
        assert!(!eligible(&fixture("current", 0.75)));
        ready.quota.as_mut().unwrap().quota_summary_stale = true;
        assert!(!eligible(&ready));
        ready.quota.as_mut().unwrap().quota_summary_groups = None;
        assert!(!eligible(&ready));
    }

    #[test]
    fn shared_gemini_window_replaces_local_model_groups_after_refresh() {
        let mut current = account(
            "current",
            json!([
                {"displayName":"Gemini Models","buckets":[
                    {"bucketId":"gemini-5h","window":"5h","remainingFraction":0.75},
                    {"bucketId":"gemini-weekly","window":"weekly","remainingFraction":0.1}
                ]}
            ]),
        );
        let quota = current.quota.as_mut().unwrap();
        quota.add_model("gemini-4-argon-high".into(), None, 90, String::new());
        quota.add_model("gemini-4-carbon-medium".into(), None, 90, String::new());
        let groups = AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &current,
        );
        let result = evaluate_auto_switch_trigger(
            &current,
            20,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            None,
        )
        .unwrap();
        assert_eq!(result.hit_groups.len(), 1);
        assert_eq!(result.hit_groups[0].group_name, "Gemini Models");
        assert_eq!(result.hit_groups[0].percentage, 10);

        let selected = default_auto_switch_groups()
            .into_iter()
            .filter(|group| group.id == "g4_carbon")
            .collect();
        let selected =
            AutoSwitchGroups::resolve(AUTO_SWITCH_SCOPE_SELECTED_GROUPS, selected, &current);
        assert!(evaluate_auto_switch_trigger(
            &current,
            20,
            AUTO_SWITCH_SCOPE_SELECTED_GROUPS,
            &selected,
            false,
            0,
            None,
        )
        .is_none());

        let next = account(
            "next",
            json!([
                {"buckets":[{"bucketId":"gemini:weekly","remainingFraction":0.9}]}
            ]),
        );
        assert!(can_be_auto_switch_candidate(
            &next, "current", 20, &groups, false, 0, None
        ));
        let mut legacy = next.clone();
        legacy.quota.as_mut().unwrap().quota_summary_groups = None;
        assert!(can_be_auto_switch_candidate(
            &legacy, "current", 20, &groups, false, 0, None
        ));
    }

    #[test]
    fn independent_and_new_google_groups_use_their_reported_windows() {
        let current = account(
            "current",
            json!([
                {"displayName":"Gemini Models","buckets":[
                    {"bucketId":"gemini-weekly","remainingFraction":0.8}
                ]},
                {"displayName":"Gemini 4 Carbon","buckets":[
                    {"bucketId":"gemini-carbon-wtu-weekly","remainingFraction":0.04}
                ]},
                {"displayName":"New group","buckets":[
                    {"bucketId":"new-group-short","window":"5h","remainingFraction":0.09}
                ]}
            ]),
        );
        let groups = AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &current,
        );
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 10,
            weekly: 5,
        });
        let result = evaluate_auto_switch_trigger(
            &current,
            0,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            windows,
        )
        .unwrap();
        assert_eq!(
            result
                .hit_groups
                .iter()
                .map(|group| group.group_name.as_str())
                .collect::<Vec<_>>(),
            ["Gemini 4 Carbon", "New group"]
        );
        let mut next = current.clone();
        next.id = "next".into();
        for group in next
            .quota
            .as_mut()
            .unwrap()
            .quota_summary_groups
            .iter_mut()
            .flatten()
        {
            for window in &mut group.windows {
                window.percentage = 90;
            }
        }
        assert!(can_be_auto_switch_candidate(
            &next, "current", 0, &groups, false, 0, windows
        ));
        next.quota
            .as_mut()
            .unwrap()
            .quota_summary_groups
            .as_mut()
            .unwrap()
            .pop();
        assert!(!can_be_auto_switch_candidate(
            &next, "current", 0, &groups, false, 0, windows
        ));
    }

    #[test]
    fn retired_argon_bucket_does_not_resurrect_an_independent_group() {
        let current = account(
            "current",
            json!([
                {"displayName":"Gemini Models","buckets":[
                    {"bucketId":"gemini-5h","window":"5h","remainingFraction":0.71},
                    {"bucketId":"gemini-weekly","window":"weekly","remainingFraction":0.83}
                ]},
                {"displayName":"Gemini 4 Argon","buckets":[
                    {"bucketId":"gemini-argon-wtu-weekly","window":"weekly","remainingFraction":0.0}
                ]}
            ]),
        );
        let groups = AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &current,
        );
        let (ids, _) = groups.labels();
        assert_eq!(ids, ["gemini"]);
    }

    #[test]
    fn persisted_argon_group_is_filtered_from_auto_switch() {
        let mut account = Account::new(
            "current".into(),
            "fixture@example.test".into(),
            TokenData::new("access".into(), "refresh".into(), 3600, None, None, None),
        );
        let mut quota = QuotaData::new();
        quota.quota_summary_groups = Some(
            serde_json::from_value(json!([
                {"id":"argon","name":"Gemini 4 Argon","models":["Gemini 4 Argon"],
                 "windows":[{"id":"gemini-argon-wtu-weekly","period":"weekly","percentage":0}]},
                {"id":"gemini","name":"Gemini Models","models":["Gemini 4 Neon","Gemini 4 Carbon"],
                 "windows":[{"id":"gemini-5h","period":"5h","percentage":71},
                            {"id":"gemini-weekly","period":"weekly","percentage":83}]}
            ]))
            .unwrap(),
        );
        account.quota = Some(quota);

        let groups = AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            &account,
        );
        let (ids, _) = groups.labels();
        assert_eq!(ids, ["gemini"]);
        let quotas = groups.collect_quotas(&account);
        assert_eq!(quotas.len(), 1);
        assert_eq!(quotas[0].id, "gemini");
        assert_eq!(quotas[0].percentage, 71);
        // The stale zeroed Argon bucket must not trigger a switch.
        assert!(evaluate_auto_switch_trigger(
            &account,
            0,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            None,
        )
        .is_none());
    }

    fn family_account(id: &str, claude: f64, gemini: f64, carbon: f64) -> Account {
        account(
            id,
            json!([
                {"displayName":"Claude","buckets":[
                    {"bucketId":"3p-5h","remainingFraction":claude},
                    {"bucketId":"3p-weekly","remainingFraction":claude}
                ]},
                {"displayName":"Gemini","buckets":[
                    {"bucketId":"gemini-5h","remainingFraction":gemini},
                    {"bucketId":"gemini-weekly","remainingFraction":gemini}
                ]},
                {"displayName":"Carbon","buckets":[
                    {"bucketId":"gemini-carbon-wtu-weekly","remainingFraction":carbon}
                ]}
            ]),
        )
    }

    fn configured_groups(
        account: &Account,
        cfg: &crate::modules::config::UserConfig,
    ) -> AutoSwitchGroups {
        AutoSwitchGroups::resolve(
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            default_auto_switch_groups(),
            account,
        )
        .with_family_settings(cfg)
    }

    #[test]
    fn family_switch_rules_exclude_disabled_families_from_trigger_candidate_and_ranking() {
        for ignored_claude in [true, false] {
            let mut cfg = crate::modules::config::UserConfig::default();
            cfg.auto_switch_claude_enabled = !ignored_claude;
            cfg.auto_switch_antigravity_enabled = ignored_claude;
            let current = if ignored_claude {
                family_account("current", 0.0, 0.8, 0.8)
            } else {
                family_account("current", 0.8, 0.0, 0.0)
            };
            let groups = configured_groups(&current, &cfg);
            assert_eq!(groups.len(), if ignored_claude { 2 } else { 1 });
            assert!(evaluate_auto_switch_trigger(
                &current,
                20,
                AUTO_SWITCH_SCOPE_ANY_GROUP,
                &groups,
                false,
                0,
                None
            )
            .is_none());
            let low = if ignored_claude {
                family_account("low", 1.0, 0.1, 0.1)
            } else {
                family_account("low", 0.1, 1.0, 1.0)
            };
            let ready = if ignored_claude {
                account(
                    "ready",
                    json!([
                        {"buckets":[{"bucketId":"gemini-weekly","remainingFraction":0.9}]},
                        {"buckets":[{"bucketId":"gemini-carbon-wtu-weekly","remainingFraction":0.9}]}
                    ]),
                )
            } else {
                account(
                    "ready",
                    json!([{"buckets":[{"bucketId":"3p-weekly","remainingFraction":0.9}]}]),
                )
            };
            assert!(evaluate_auto_switch_trigger(
                &low,
                20,
                AUTO_SWITCH_SCOPE_ANY_GROUP,
                &groups,
                false,
                0,
                None
            )
            .is_some());
            assert!(!can_be_auto_switch_candidate(
                &low, "current", 20, &groups, false, 0, None
            ));
            // Missing excluded quota families must not reject the replacement.
            assert!(can_be_auto_switch_candidate(
                &ready, "current", 20, &groups, false, 0, None
            ));
            assert_eq!(
                super::super::compare_auto_switch_candidates(&ready, &low, &groups),
                std::cmp::Ordering::Less
            );
        }
    }

    #[test]
    fn claude_summary_label_keeps_new_windows_under_the_claude_switch() {
        let current = account(
            "current",
            json!([
                {"displayName":"Claude Models","buckets":[
                    {"bucketId":"claude-new-weekly","remainingFraction":0.0}
                ]},
                {"displayName":"Gemini Models","buckets":[
                    {"bucketId":"gemini-weekly","remainingFraction":0.8}
                ]},
                {"displayName":"New group","buckets":[
                    {"bucketId":"new-group-weekly","remainingFraction":0.8}
                ]}
            ]),
        );
        let mut cfg = crate::modules::config::UserConfig::default();
        cfg.auto_switch_antigravity_threshold = Some(5);
        let trigger = |cfg: &crate::modules::config::UserConfig| {
            evaluate_auto_switch_trigger(
                &current,
                5,
                AUTO_SWITCH_SCOPE_ANY_GROUP,
                &configured_groups(&current, cfg),
                false,
                0,
                None,
            )
        };
        assert_eq!(
            trigger(&cfg).unwrap().hit_groups[0].group_name,
            "Claude Models"
        );

        cfg.auto_switch_claude_enabled = false;
        let (ids, _) = configured_groups(&current, &cfg).labels();
        assert_eq!(ids, ["gemini", "new-group"]);
        assert!(trigger(&cfg).is_none());
    }

    #[test]
    fn family_threshold_overrides_all_its_windows_and_preserves_other_family_window_rules() {
        let current = family_account("current", 0.3, 0.3, 0.3);
        let mut cfg = crate::modules::config::UserConfig::default();
        cfg.auto_switch_claude_threshold = Some(40);
        cfg.auto_switch_antigravity_threshold = Some(10);
        let groups = configured_groups(&current, &cfg);
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 50,
            weekly: 50,
        });
        let trigger = evaluate_auto_switch_trigger(
            &current,
            80,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            windows,
        )
        .unwrap();
        assert_eq!(trigger.hit_groups.len(), 1);
        assert_eq!(trigger.hit_groups[0].group_name, "Claude");
        assert_eq!(trigger.hit_groups[0].threshold, Some(40));
        assert!(!can_be_auto_switch_candidate(
            &current, "other", 80, &groups, false, 0, windows
        ));
        let ready = family_account("ready", 0.5, 0.2, 0.2);
        assert!(can_be_auto_switch_candidate(
            &ready, "current", 80, &groups, false, 0, windows
        ));

        cfg.auto_switch_antigravity_threshold = None;
        let inherited = configured_groups(&current, &cfg);
        assert_eq!(inherited.thresholds("gemini", 80, windows), (80, windows));
        assert_eq!(inherited.thresholds("claude", 80, windows), (40, None));
    }

    #[test]
    fn both_families_off_keep_credits_independent_and_allow_credits_only_candidates() {
        let mut cfg = crate::modules::config::UserConfig::default();
        cfg.auto_switch_claude_enabled = false;
        cfg.auto_switch_antigravity_enabled = false;
        let mut current = family_account("current", 0.0, 0.0, 0.0);
        current.quota.as_mut().unwrap().credits = vec![crate::models::quota::CreditInfo {
            credit_type: "test".into(),
            credit_amount: Some("2".into()),
            minimum_credit_amount_for_usage: None,
        }];
        let groups = configured_groups(&current, &cfg);
        assert_eq!(groups.len(), 0);
        assert!(evaluate_auto_switch_trigger(
            &current,
            20,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            5,
            None
        )
        .is_none());
        let trigger = evaluate_auto_switch_trigger(
            &current,
            20,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            true,
            5,
            None,
        )
        .unwrap();
        assert!(trigger.hit_groups.is_empty());
        assert!(trigger.credits_triggered);
        let mut ready = current.clone();
        ready.id = "ready".into();
        let quota = ready.quota.as_mut().unwrap();
        quota.models.clear();
        quota.quota_summary_groups = None;
        quota.credits[0].credit_amount = Some("20".into());
        assert!(can_be_auto_switch_candidate(
            &ready, "current", 20, &groups, true, 5, None
        ));
        assert!(!can_be_auto_switch_candidate(
            &ready, "current", 20, &groups, false, 5, None
        ));
        let legacy = configured_groups(&current, &crate::modules::config::UserConfig::default());
        assert!(!can_be_auto_switch_candidate(
            &ready, "current", 20, &legacy, true, 5, None
        ));
        ready.quota.as_mut().unwrap().credits.clear();
        assert!(!can_be_auto_switch_candidate(
            &ready, "current", 20, &groups, true, 5, None
        ));
    }

    #[test]
    fn legacy_config_keeps_model_group_window_threshold_and_ranking_behavior() {
        let mut value =
            serde_json::to_value(crate::modules::config::UserConfig::default()).unwrap();
        let object = value.as_object_mut().unwrap();
        for key in [
            "auto_switch_claude_enabled",
            "auto_switch_claude_threshold",
            "auto_switch_antigravity_enabled",
            "auto_switch_antigravity_threshold",
        ] {
            object.remove(key);
        }
        let cfg: crate::modules::config::UserConfig = serde_json::from_value(value).unwrap();
        assert!(cfg.auto_switch_claude_enabled && cfg.auto_switch_antigravity_enabled);
        let mut current = family_account("current", 0.3, 0.5, 0.7);
        current.quota.as_mut().unwrap().quota_summary_groups = None;
        let groups = configured_groups(&current, &cfg);
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 10,
            weekly: 20,
        });
        for (id, _) in groups.labels().0.iter().zip(groups.labels().1.iter()) {
            assert_eq!(groups.thresholds(id, 40, windows), (40, windows));
        }
        assert!(evaluate_auto_switch_trigger(
            &current,
            40,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            windows
        )
        .is_none());
        assert!(evaluate_auto_switch_trigger(
            &current,
            40,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            None
        )
        .is_some());
        assert_eq!(
            groups.ranking_percentage(&current),
            super::super::average_quota_percentage(&current)
        );
        assert!(can_be_auto_switch_candidate(
            &current, "other", 40, &groups, false, 0, windows
        ));
        assert!(!can_be_auto_switch_candidate(
            &current, "other", 40, &groups, false, 0, None
        ));
    }

    #[test]
    fn candidate_must_be_above_family_and_legacy_trigger_boundaries() {
        let boundary = family_account("boundary", 0.4, 0.8, 0.8);
        let above = family_account("above", 0.41, 0.8, 0.8);
        let mut cfg = crate::modules::config::UserConfig::default();
        cfg.auto_switch_claude_threshold = Some(40);
        let groups = configured_groups(&boundary, &cfg);
        let hit = evaluate_auto_switch_trigger(
            &boundary,
            20,
            AUTO_SWITCH_SCOPE_ANY_GROUP,
            &groups,
            false,
            0,
            None,
        )
        .unwrap();
        assert_eq!(hit.hit_groups[0].percentage, 40);
        assert_eq!(hit.hit_groups[0].threshold, Some(40));
        assert!(!can_be_auto_switch_candidate(
            &boundary, "current", 20, &groups, false, 0, None
        ));
        assert!(can_be_auto_switch_candidate(
            &above, "current", 20, &groups, false, 0, None
        ));
        let legacy = configured_groups(&boundary, &crate::modules::config::UserConfig::default());
        assert!(!can_be_auto_switch_candidate(
            &boundary, "current", 40, &legacy, false, 0, None
        ));
        assert!(can_be_auto_switch_candidate(
            &above, "current", 40, &legacy, false, 0, None
        ));
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 40,
            weekly: 40,
        });
        assert!(!can_be_auto_switch_candidate(
            &boundary, "current", 0, &legacy, false, 0, windows
        ));
        assert!(can_be_auto_switch_candidate(
            &above, "current", 0, &legacy, false, 0, windows
        ));
    }

    #[test]
    fn recorded_window_hit_pairs_minimum_percentage_with_its_actual_threshold() {
        let group = AutoSwitchGroupQuota {
            five_hour: Some(25),
            weekly: Some(5),
            ..AutoSwitchGroupQuota::default()
        };
        let windows = Some(AutoSwitchWindowThresholds {
            five_hour: 30,
            weekly: 10,
        });
        assert_eq!(
            super::super::group_threshold_hit(&group, 80, windows),
            Some((5, 10))
        );
    }
}
