import type { TFunction } from 'i18next';
import { getCodexQuotaClass } from '../../types/codex';
import type { UnifiedQuotaMetric } from '../../presentation/platformAccountPresentation';
import { customProviderMetrics } from '../../presentation/modelProviderMetrics';
import { resolveDashboardCodexApiUsageMode } from '../../pages/dashboardAccountHelpers';
import {
  formatModelProviderUsageMoney, presentNewApiQuota, type ModelProviderUsageSummary,
} from '../../services/modelProviderUsageService';

/** The balance resolver already applied the provider binding and visibility settings.
 * Keep amounts as text when no denominator exists and preserve an unknown unit. */
export function workspaceProviderQuota(summary: ModelProviderUsageSummary | undefined, t: TFunction): UnifiedQuotaMetric[] {
  if (!summary) return [];
  const text = (key: string, label: string, valueText: string): UnifiedQuotaMetric => ({
    key, label, valueText, percentage: 0, quotaClass: 'neutral', showProgress: false,
  });
  if (summary.mode === 'custom') {
    return customProviderMetrics(summary, t).map(([label, value], i) => text(String(i), label, value));
  }
  switch (resolveDashboardCodexApiUsageMode(summary)) {
    case 'new_api': {
      const quota = presentNewApiQuota(summary, t('codex.newApi.quota.unlimited'), t('dashboard.noData'));
      return [{
        key: 'balance', label: t('codex.cockpitApi.balance'), valueText: quota.text,
        percentage: quota.percent ?? 0, showProgress: quota.percent !== null,
        quotaClass: quota.percent === null ? 'neutral' : getCodexQuotaClass(quota.percent),
        resetText: quota.expiresAt && quota.expiresAt > 0
          ? t('codex.modelProviders.usage.fields.expiresAt') + ' ' + new Date(quota.expiresAt * 1000).toLocaleDateString()
          : undefined,
      }];
    }
    case 'sub2api': {
      const value = summary.remaining ?? summary.balance;
      const result: UnifiedQuotaMetric[] = [];
      if (value != null) result.push(text('balance', t('codex.modelProviders.usage.accountBalance'),
        formatModelProviderUsageMoney(value, summary.unit)));
      if (summary.todayRequests != null) result.push(text('requests', t('codex.modelProviders.usage.fields.todayRequests'),
        summary.todayRequests.toLocaleString()));
      if (summary.todayTotalTokens != null) result.push(text('tokens', t('codex.modelProviders.usage.fields.todayTokens'),
        summary.todayTotalTokens.toLocaleString()));
      return result;
    }
    case 'deepseek': {
      const result: UnifiedQuotaMetric[] = [];
      if (summary.balance != null) result.push(text('balance', t('codex.modelProviders.usage.fields.totalBalance'),
        formatModelProviderUsageMoney(summary.balance, summary.unit ?? 'CNY')));
      for (const key of ['grantedBalance', 'toppedUpBalance']) {
        const field = summary.details?.find(item => item.key === key);
        if (field) result.push(text(key, t(`codex.modelProviders.usage.fields.${key}`), field.value));
      }
      return result;
    }
    default:
      return [];
  }
}
