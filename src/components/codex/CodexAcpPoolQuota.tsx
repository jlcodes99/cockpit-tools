import { ChevronRight } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { AcpQuotaPool } from '../../presentation/codexAcpQuotaPool';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';

export function CodexAcpPoolQuota({ pool, open, compact }: {
  pool: AcpQuotaPool;
  open?: () => void;
  compact?: 'service' | 'panel';
}) {
  const { t, i18n } = useTranslation();
  const name = getPlatformLabel(pool.platform, t) + ' (' + pool.count + ')';
  const credits = pool.credits?.toLocaleString(i18n.language, { maximumFractionDigits: 2 });
  const coverage = (n: number) => n < pool.count ? ' (' + n + '/' + pool.count + ')' : '';
  const amount = credits == null ? '—' : credits + coverage(pool.reported);
  const label = pool.platform === 'workbuddy' ? t('workbuddy.credits.total') : t('common.shared.credits.availableAiCredits');
  const windows = pool.windows.map(win => ({
    ...win, label: win.label.replace('(Weekly)', '(' + t('codex.localAccess.quotaPool.weeklyShort') + ')'),
    value: (win.count === 1 ? win.percentage + '%'
      : win.aggregate === 'total' ? t('codex.sessionUsage.summary.total') + ' ' + win.percentage + '%'
      : t('codex.localAccess.quotaPool.average', { value: win.percentage })) + coverage(win.count),
  }));
  const icon = renderPlatformIcon(pool.platform, 15);
  if (open || compact) {
    const fiveHour = windows.find(win => win.aggregate === 'total');
    const first = fiveHour ?? (pool.credits ? undefined : windows[0]);
    const preview = first ? first.label + ' ' + first.value
      : t('codex.localAccess.quotaPool.credits', { value: amount });
    const title = [name, label + ' ' + amount, ...windows.map(win => win.label + ' ' + win.value)].join(' · ');
    if (compact) {
      return (
        <span className={compact === 'panel' ? 'codex-local-access-quota-pool-card' : undefined} title={title}>
          <strong>{name}</strong> {preview}
        </span>
      );
    }
    return (
      <button type="button" className="btn codex-acp-quota-pill"
        onClick={open} title={title} aria-label={title + ' · ' + t('codex.localAccess.quotaPool.viewFull')}>
        {icon}<strong>{name}</strong><ChevronRight size={13} aria-hidden />
        <span className="codex-acp-quota-reading">
          {first ? <><span>{first.label}</span><bdi>{first.value}</bdi></> : <span>{preview}</span>}
        </span>
      </button>
    );
  }
  return (
    <div className="codex-local-access-stats-row codex-acp-quota-details">
      <div className="codex-local-access-stats-plan"><strong title={name}>{icon}{name}</strong></div>
      <div className="codex-local-access-stats-values">
        <span title={label + ' ' + amount}><b>{label}</b><strong>{amount}</strong></span>
        {windows.map(win => (
          <span key={win.key} title={win.label + ' ' + win.value}>
            <b>{win.label}</b><strong>{win.value}</strong>
          </span>
        ))}
      </div>
    </div>
  );
}
