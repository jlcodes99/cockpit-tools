import type { TFunction } from 'i18next';
import { getQoderSubscriptionInfo, shouldShowQoderSubscriptionReset, type QoderAccount, type QoderQuotaBucket } from '../types/qoder';

const numbers = new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 });
const format = (value: number | null) => value == null ? '—' : numbers.format(value);
type QuotaItem = {
  key: 'included' | 'creditPackage' | 'sharedCreditPackage';
  label: string;
  normalizedPercent: number | null;
  quotaClass: 'high' | 'medium' | 'critical' | 'neutral';
  percentageText: string | null;
  valueText: string;
  showProgress: boolean;
};

/** Do not turn a missing bucket into 0 / 0 or a full remaining balance. */
export function qoderQuotaDisplay(account: QoderAccount, t: TFunction, locale: string) {
  const subscription = getQoderSubscriptionInfo(account);
  const items: QuotaItem[] = [];
  const add = (key: QuotaItem['key'], label: string, bucket: QoderQuotaBucket) => {
    const { used, total, percentage, remaining } = bucket;
    if (used == null && total == null && percentage == null && remaining == null) return;
    const percent = percentage == null ? null : Math.max(0, Math.min(100, Math.round(percentage)));
    const hasCounts = used != null || total != null;
    items.push({
      key,
      label,
      normalizedPercent: percent,
      quotaClass: percentage == null ? 'neutral' : percentage >= 90 ? 'critical' : percentage >= 70 ? 'medium' : 'high',
      percentageText: percent == null ? null : (percent / 100).toLocaleString(locale, { style: 'percent' }),
      valueText: !hasCounts ? (remaining != null ? t('common.shared.credits.leftInline', { left: format(remaining) }) : '')
        : t('common.shared.credits.usedLine', { used: format(used), total: format(total) }),
      showProgress: percent != null,
    });
  };
  add('included', t('qoder.usageOverview.includedCredits'), subscription.userQuota);
  add('creditPackage', t('common.shared.columns.creditPackage'), subscription.addOnQuota);
  if (subscription.sharedCreditPackageUsed != null) {
    items.push({
      key: 'sharedCreditPackage', label: t('common.shared.columns.sharedCreditPackage'),
      normalizedPercent: null, quotaClass: 'neutral', percentageText: null,
      valueText: format(subscription.sharedCreditPackageUsed), showProgress: false,
    });
  }
  const resetAt = shouldShowQoderSubscriptionReset(subscription) ? subscription.expiresAt : null;
  return {
    items,
    resetText: resetAt == null ? null : t('common.shared.quota.resetAt', {
      time: new Date(resetAt).toLocaleDateString(locale, { year: 'numeric', month: 'short', day: 'numeric' }),
    }),
  };
}
