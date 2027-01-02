import type { TFunction } from 'i18next';
import type { AgQuotaDisplayItem } from '../presentation/platformAccountPresentation';
import { formatResetTimeDisplay, getQuotaClass } from '../utils/account';
import { useStaticCountdownNow } from '../hooks/useStaticCountdownNow';
import { parseStaticCountdownTargetMs } from '../utils/staticCountdownClock';

import { localWindowLabel, type LocalWindows } from '../hooks/useAntigravityAccountWindows';

interface Props {
  localWindows?: LocalWindows;
  items: AgQuotaDisplayItem[];
  modelItems?: AgQuotaDisplayItem[];
  isList?: boolean;
  isNeedsReauth?: boolean;
  nowMs?: number;
  quotaUnsupported?: boolean;
  t: TFunction;
}

const BUCKET_FAMILIES = [
  { name: 'Gemini', short: 'gemini:5h', weekly: 'gemini:weekly' },
  { name: 'Claude', short: 'claude:5h', weekly: 'claude:weekly' },
];

const BUCKET_KEYS = new Set(BUCKET_FAMILIES.flatMap(({ short, weekly }) => [short, weekly]));

function compactResetText(fullReset: string): string {
  const idx = fullReset.indexOf(' (');
  return idx > 0 ? fullReset.slice(0, idx) : fullReset;
}

export function AntigravityQuotaSection({
  items,
  modelItems = [],
  localWindows,
  isList = false,
  isNeedsReauth = false,
  nowMs,
  quotaUnsupported = false,
  t,
}: Props) {
  const fallbackTargets = nowMs == null
    ? [...items, ...modelItems].map((item) => parseStaticCountdownTargetMs(item.resetTime))
    : [];
  const fallbackNowMs = useStaticCountdownNow(fallbackTargets);
  const effectiveNowMs = nowMs ?? fallbackNowMs;
  if (items.length === 0 && modelItems.length === 0) {
    return (
      <div
        className={`quota-empty${quotaUnsupported ? ' quota-unsupported' : ''}`}
        style={{ gridColumn: '1 / -1', textAlign: 'center' }}
      >
        {quotaUnsupported ? t('accounts.agyQuota.unsupported') : t('overview.noQuotaData')}
      </div>
    );
  }

  const renderCell = (
    key: string,
    label: string,
    item?: AgQuotaDisplayItem,
    { fullWidth, title = label }: { fullWidth?: boolean; title?: string } = {},
  ) => {
    const blockedReason = item?.blockedByWeekly ? t('common.shared.quota.weeklyLimitReached') : '';
    const percentage = item?.blockedByWeekly ? undefined : item?.percentage;
    const quotaClass = percentage == null ? 'neutral' : getQuotaClass(percentage);
    const fullReset = blockedReason || (item?.resetTime ? formatResetTimeDisplay(item.resetTime, t, effectiveNowMs) : '');
    const local = item ? localWindowLabel(item, localWindows, t) : null;
    const shortReset = blockedReason || (fullReset ? compactResetText(fullReset) : '');

    return (
      <div
        key={key}
        className={`ag-quota-cell ${quotaClass}${fullWidth ? ' ag-quota-cell--full' : ''}`}
      >
        <span className="ag-quota-cell-label" title={title}>
          {label}
        </span>
        <div className="ag-quota-cell-meter">
          <div className="ag-quota-bar-track" title={local?.title} aria-hidden="true">
            {percentage != null && (
              <div
                className={`ag-quota-bar-fill ${quotaClass}`}
                style={{ width: `${Math.max(0, Math.min(100, percentage))}%` }}
              />
            )}
          </div>
          <span
            className={`ag-quota-cell-pct ${quotaClass}`}
            title={blockedReason || (percentage == null ? t('overview.noQuotaData') : undefined)}
          >
            {percentage == null ? '—' : `${percentage}%`}
          </span>
        </div>
        <div className="ag-quota-cell-footer">
          {shortReset && (
            <span className="ag-quota-cell-reset" title={fullReset}>
              {shortReset}
            </span>
          )}
        </div>
      </div>
    );
  };

  const hasShortWindow = items.some((item) => item.key.endsWith(':5h'));
  const families = BUCKET_FAMILIES.filter(({ short, weekly }) =>
    items.some((item) => item.key === short || item.key === weekly),
  );
  const extraItems = items.filter((item) => !BUCKET_KEYS.has(item.key));
  const totalCells = families.length * (hasShortWindow ? 2 : 1) + extraItems.length;
  const weeklyLabel = t('common.quota.weeklyWindow', 'Weekly');

  // Keep each pair together in cards. Table cells and weekly-only plans stand alone.
  const bucketRows = families.map(({ name, short, weekly }) => {
    const shortItem = items.find((item) => item.key === short);
    const weeklyItem = items.find((item) => item.key === weekly);
    const shortTitle = `${name} · 5h`;
    const weeklyTitle = `${name} · ${weeklyLabel}`;
    if (!hasShortWindow) {
      return renderCell(weekly, weeklyTitle, weeklyItem, { fullWidth: totalCells === 1 });
    }
    if (isList) {
      return [renderCell(short, shortTitle, shortItem), renderCell(weekly, weeklyTitle, weeklyItem)];
    }
    return (
      <div key={name} className="ag-quota-family" role="group" aria-label={name}>
        <span className="ag-quota-family-name" data-family={name} aria-hidden="true">{name}</span>
        {renderCell(short, '5h', shortItem, { title: shortTitle })}
        {renderCell(weekly, weeklyLabel, weeklyItem, { title: weeklyTitle })}
      </div>
    );
  });

  return (
    <>
      {items.some((item) => item.stale) && (
        <div
          className={`quota-empty ${isNeedsReauth ? 'quota-reauth-warning' : ''}`}
          style={{
            gridColumn: '1 / -1',
            ...(isNeedsReauth ? { color: 'var(--color-warning, #f59e0b)', fontWeight: 500 } : {}),
          }}
        >
          {isNeedsReauth
            ? t('common.shared.quota.cachedNeedsReauth', '⚠️ 账号需完成网页验证以继续使用（以下为上次成功数据）')
            : t('common.shared.quota.cachedRefreshFailed')}
        </div>
      )}
      {items.length > 0 && (
        <div className={`ag-quota-grid${isList ? ' ag-quota-grid--list' : ''}`}>
          {bucketRows}
          {extraItems.map((item, idx) =>
            renderCell(
              item.key,
              item.label,
              item,
              { fullWidth: totalCells % 2 === 1 && idx === extraItems.length - 1 },
            ),
          )}
        </div>
      )}
      {modelItems.length > 0 && (
        <details className="antigravity-model-quota-details">
          <summary>{t('modals.quota.title')}</summary>
          <div className="ag-quota-grid ag-quota-grid--list">
            {modelItems.map((item) => renderCell(item.key, item.label, item))}
          </div>
        </details>
      )}
    </>
  );
}
