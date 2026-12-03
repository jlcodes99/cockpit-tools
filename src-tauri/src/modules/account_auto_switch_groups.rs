use super::{
    collect_group_quotas, default_auto_switch_groups, reported_auto_switch_groups,
    summary_bucket_family, Account, AutoSwitchGroupDefinition, AutoSwitchGroupQuota, QuotaData,
    QuotaSummaryGroup, AUTO_SWITCH_SCOPE_ANY_GROUP,
};

pub(super) enum AutoSwitchGroups {
    Legacy(Vec<AutoSwitchGroupDefinition>),
    Summary(Vec<QuotaSummaryGroup>),
}

impl AutoSwitchGroups {
    pub(super) fn resolve(
        scope: &str,
        legacy_groups: Vec<AutoSwitchGroupDefinition>,
        account: &Account,
    ) -> Self {
        let effective = super::account_with_effective_quota_now(account);
        if scope == AUTO_SWITCH_SCOPE_ANY_GROUP {
            if let Some(groups) = effective.quota.as_ref().and_then(fresh_quota_summary_groups) {
                return Self::Summary(QuotaSummaryGroup::without_retired_argon(groups.to_vec()));
            }
        }
        let reported = collect_group_quotas(&effective, &legacy_groups);
        Self::Legacy(reported_auto_switch_groups(scope, legacy_groups, &reported))
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Legacy(groups) => groups.len(),
            Self::Summary(groups) => groups.len(),
        }
    }

    pub(super) fn labels(&self) -> (Vec<String>, Vec<String>) {
        match self {
            Self::Legacy(groups) => groups
                .iter()
                .map(|g| (g.id.clone(), g.name.clone()))
                .unzip(),
            Self::Summary(groups) => groups
                .iter()
                .map(|g| (g.id.clone(), g.name.clone()))
                .unzip(),
        }
    }

    pub(super) fn collect_quotas(&self, account: &Account) -> Vec<AutoSwitchGroupQuota> {
        let effective = super::account_with_effective_quota_now(account);
        let monitored = match self {
            Self::Legacy(groups) => return collect_group_quotas(&effective, groups),
            Self::Summary(groups) => groups,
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
