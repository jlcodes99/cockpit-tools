import type { TFunction } from 'i18next';
import {
  formatModelProviderUsageInteger, formatModelProviderUsageMoney, formatModelProviderUsageTokenCount,
  type ModelProviderUsageSummary,
} from '../services/modelProviderUsageService';

export function customProviderMetrics(summary: ModelProviderUsageSummary, t: TFunction) {
  const balance = summary.remaining ?? summary.balance ?? summary.quotaRemaining;
  const money = (value: number) => formatModelProviderUsageMoney(value, summary.unit ?? '');
  const metrics: Array<[string, string | null]> = [
    [t('codex.modelProviders.usage.accountBalance', '账户余额'), balance == null
      ? summary.quotaUnlimited ? t('codex.modelProviders.usage.unlimitedQuota', '无限额度') : null
      : money(balance)],
    [t('codex.modelProviders.usage.limit', '总额度'), summary.quotaLimit == null ? null : money(summary.quotaLimit)],
    [t('codex.modelProviders.usage.used', '已用额度'), summary.quotaUsed == null ? null : money(summary.quotaUsed)],
    [t('codex.modelProviders.usage.fields.todayRequests', '今日请求'), summary.todayRequests == null ? null : formatModelProviderUsageInteger(summary.todayRequests)],
    [t('codex.modelProviders.usage.fields.todayTokens', '今日 Token'), summary.todayTotalTokens == null ? null : formatModelProviderUsageTokenCount(summary.todayTotalTokens)],
    [t('codex.modelProviders.usage.fields.todayCost', '今日费用'), summary.todayCost == null ? null : money(summary.todayCost)],
    [t('codex.modelProviders.usage.fields.totalRequests', '总请求'), summary.totalRequests == null ? null : formatModelProviderUsageInteger(summary.totalRequests)],
    [t('codex.modelProviders.usage.fields.totalTokens', '总 Token'), summary.totalTotalTokens == null ? null : formatModelProviderUsageTokenCount(summary.totalTotalTokens)],
    [t('codex.modelProviders.usage.fields.totalCost', '总费用'), summary.totalCost == null ? null : money(summary.totalCost)],
    [t('codex.modelProviders.usage.fields.isAvailable', '余额可用'), summary.isValid == null ? null : t(summary.isValid ? 'common.yes' : 'common.no')],
  ];
  return metrics.filter((item): item is [string, string] => item[1] != null);
}
