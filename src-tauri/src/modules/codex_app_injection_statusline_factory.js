// Rust replaces the static modules when it constructs this document's renderer.
(() => {
  const hostHeartbeatTimeoutMs = 8000;
  const badgeLayout = __COCKPIT_BADGE_LAYOUT__;
  const usageMetrics = __COCKPIT_USAGE_METRICS__;
  const antigravityTierBadge = __COCKPIT_ANTIGRAVITY_TIER__;
  const footerStyles = __COCKPIT_FOOTER_STYLES__;
  const dialogStyles = __COCKPIT_DIALOG_STYLES__;
  const selection = __COCKPIT_QUOTA_SELECTION__;
  const adapt = __COCKPIT_ACP_ADAPTER__;
  const footerActivity = __COCKPIT_FOOTER_ACTIVITY__;
  const formatContextUsage = __COCKPIT_CONTEXT_USAGE__;

  return (state, labels) => {
    const {
      providerName, weeklyPercent, fiveHourPercent, accountCount, availableAccountCount,
      abnormalAccountCount, cooldownAccountCount, plans, acpPools, providerQuotas,
      grokLines, grokBadgePercent, grokBadgeProduct, hostBadgeKind, fallbackModel,
      availableText, issueText, balanceLines, refreshInProgress, handledRefreshToken,
      usageState, refreshError,
    } = state;
    const {
      accountPoolLabel, planLabel, weeklyLabel, fiveHourLabel, accountPoolTitle,
      quotaEmptyLabel, refreshLabel, closeLabel, missingLabel, balanceLabel,
      accountBalanceLabel, totalBalanceLabel, quotaOverviewLabel, grokEmptyLabel,
      officialLabel, usageLabels, acpLabels,
    } = labels;
    const quotaSelection = selection;
    const acpQuota = adapt && usageState.__acp ? (model, thread) =>
      adapt(usageState.__acp, model, selection, { ...usageLabels, ...acpLabels,
        platform: providerName, missing: missingLabel, weekly: weeklyLabel, fiveHour: fiveHourLabel },
      thread, formatContextUsage) : null;
    const usageDialog = __COCKPIT_USAGE_DIALOG__;
    return (__COCKPIT_STATUSLINE__);
  };
})()
