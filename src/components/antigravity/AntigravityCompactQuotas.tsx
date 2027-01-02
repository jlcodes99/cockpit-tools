import type { TFunction } from 'i18next';
import type { AgQuotaDisplayItem } from '../../presentation/platformAccountPresentation';
import styles from '../../styles/CompactView.module.css';

import { localWindowLabel, type LocalWindows } from '../../hooks/useAntigravityAccountWindows';

interface Props {
  localWindows?: LocalWindows;
  groups: { id: string; color: string }[];
  items?: Map<string, AgQuotaDisplayItem[]>;
  quotaUnsupported?: boolean;
  t: TFunction;
}

export function AntigravityCompactQuotas({ groups, items, localWindows, quotaUnsupported = false, t }: Props) {
  if (!items?.size) {
    if (quotaUnsupported) {
      return (
        <span className={styles.quotaLabel} title={t('accounts.agyQuota.unsupported')}>
          {t('accounts.agyQuota.unsupportedShort')}
        </span>
      );
    }
    return <span className={styles.quotaLabel}>{t('common.shared.quota.noData')}</span>;
  }

  return (
    <div className={styles.quotas}>
      {groups.flatMap(({ id, color }) => (items.get(id) ?? []).map(item => {
        const value = item.blockedByWeekly ? '—' : t('common.shared.quota.leftPercent', { value: item.percentage });
        const detail = item.blockedByWeekly ? t('common.shared.quota.weeklyLimitReached') : value;
        const local = localWindowLabel(item, localWindows, t);
        const title = [item.label, detail, local?.title, item.stale && t('common.shared.quota.cachedRefreshFailed')]
          .filter(Boolean).join(' · ');
        const tone = item.percentage >= 50 ? styles.quotaHigh : item.percentage >= 20 ? styles.quotaMedium : styles.quotaLow;
        return (
          <span key={item.key} className={`${styles.quota} ${item.blockedByWeekly ? '' : tone}`} title={title}>
            <span className={styles.dot} style={{ background: color }} />
            <span className={styles.quotaGroupName}>{item.label}</span>
            {value}
          </span>
        );
      }))}
    </div>
  );
}
