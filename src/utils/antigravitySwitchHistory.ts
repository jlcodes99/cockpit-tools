import type { AntigravityAutoSwitchReason } from '../services/accountService';

export function formatAntigravityAutoSwitchQuotaReason(reason: AntigravityAutoSwitchReason) {
  const groups = reason.hitGroups ?? [];
  const thresholds = [...new Set(groups.map((group) => group.threshold ?? reason.threshold))];
  return {
    // The existing translation appends the final percent sign.
    quotaThreshold: thresholds.length ? thresholds.join('% / ') : reason.threshold,
    hitGroups: groups.map((group) => {
      const threshold = group.threshold == null ? '' : ` (≤${group.threshold}%)`;
      return `${group.groupName}=${group.percentage}%${threshold}`;
    }).join('、'),
  };
}
