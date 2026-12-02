import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { BarChart3, ChevronRight, RefreshCw } from 'lucide-react';
import {
  hasRecentAntigravityTokenSync,
  peekCachedAntigravitySummaryByPreset,
  queryAntigravityTokenUsage,
  syncAntigravityTokenUsage,
  useAntigravityUsageRange,
} from '../../services/antigravityTokenUsageService';
import type { AntigravityUsageRangePreset } from '../../types/antigravityTokenUsage';
import {
  SESSION_USAGE_SUMMARY_PENDING,
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../../utils/codexSessionUsageFormat';

const QUICK_RANGES: AntigravityUsageRangePreset[] = [
  'today',
  '7d',
  '30d',
  'month',
  'all',
];

export function AntigravityTokenUsageSummary({
  onOpenDetail,
}: {
  onOpenDetail: () => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';
  const [range, setRange] = useAntigravityUsageRange();
  const [snapshot, setSnapshot] = useState(() => ({
    range,
    bundle: peekCachedAntigravitySummaryByPreset(range),
  }));
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState('');
  const requestId = useRef(0);
  const firstLoad = useRef(true);

  const load = useCallback(async (refresh: boolean) => {
    const id = ++requestId.current;
    const query = { preset: range, pageSize: 1 };
    setSyncing(refresh);
    setError('');
    try {
      const result = refresh
        ? await syncAntigravityTokenUsage(false, query)
        : await queryAntigravityTokenUsage(query);
      if (id === requestId.current) setSnapshot({ range, bundle: result });
    } catch (cause) {
      if (id === requestId.current) {
        setError(t(refresh ? 'antigravityTokenUsage.errors.syncFailed' : 'antigravityTokenUsage.errors.loadFailed', {
          error: String(cause),
        }));
      }
    } finally {
      if (id === requestId.current) setSyncing(false);
    }
    return id;
  }, [range, t]);

  useEffect(() => {
    void load(false).then((id) => {
      if (id !== requestId.current || !firstLoad.current) return;
      firstLoad.current = false;
      if (!hasRecentAntigravityTokenSync(4_000)) void load(true);
    });
    return () => { requestId.current++; };
  }, [load]);

  const bundle = snapshot.range === range ? snapshot.bundle : peekCachedAntigravitySummaryByPreset(range);
  const kpi = bundle?.summary.kpi;
  const exact = kpi?.exact;
  const cacheTotal =
    (exact?.cacheReadTokens ?? 0) + (exact?.cacheWriteTokens ?? 0);
  const ready = bundle !== null;

  const metrics = useMemo(
    () => [
      {
        key: 'total',
        label: t('antigravityTokenUsage.summary.total', 'Total'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.totalTokens ?? 0, lang, 2)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.totalTokens ?? 0)
          : undefined,
      },
      {
        key: 'input',
        label: t('antigravityTokenUsage.summary.input', 'Input'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.inputTokens ?? 0, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.inputTokens ?? 0)
          : undefined,
      },
      {
        key: 'thinking',
        label: t('antigravityTokenUsage.summary.thinking', 'Thinking'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.thinkingTokens ?? 0, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.thinkingTokens ?? 0)
          : undefined,
      },
      {
        key: 'output',
        label: t('antigravityTokenUsage.summary.output', 'Output'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.outputTokens ?? 0, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.outputTokens ?? 0)
          : undefined,
      },
      {
        key: 'cache',
        label: t('antigravityTokenUsage.summary.cache', 'Cache'),
        value: ready
          ? formatSessionUsageTokensShort(cacheTotal, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready ? formatSessionUsageCount(cacheTotal) : undefined,
      },
      {
        key: 'turns',
        label: t('antigravityTokenUsage.summary.turns', 'Turns'),
        value: ready
          ? formatSessionUsageCount(kpi?.totalTurns ?? 0)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? `${formatSessionUsageCount(kpi?.totalConversations ?? 0)} ${t('antigravityTokenUsage.summary.sessionsUnit', 'sessions')}`
          : undefined,
      },
    ],
    [
      cacheTotal,
      exact,
      kpi?.totalConversations,
      kpi?.totalTurns,
      lang,
      ready,
      t,
    ],
  );

  return (
    <section className="ag-token-summary" aria-label={t('antigravityTokenUsage.tab')}>
      <div className="ag-token-summary__header">
        <button type="button" className="ag-token-summary__detail" onClick={onOpenDetail}>
          <BarChart3 size={16} />
          {t('antigravityTokenUsage.tab')}
          <ChevronRight size={14} />
        </button>
        <div
          className="ag-token-summary__ranges"
          role="group"
          aria-label={t('antigravityTokenUsage.range.label', 'Time Range')}
        >
          {QUICK_RANGES.map((preset) => (
            <button
              key={preset}
              type="button"
              className="ag-token-summary__range-btn"
              aria-pressed={range === preset}
              onClick={() => setRange(preset)}
            >
              {t(`antigravityTokenUsage.range.${preset}`, preset)}
            </button>
          ))}
        </div>
        <button
          type="button"
          className="ag-token-summary__icon-btn"
          aria-label={t('antigravityTokenUsage.actions.refresh', 'Refresh')}
          title={t('antigravityTokenUsage.actions.refresh', 'Refresh')}
          onClick={() => void load(true)}
          disabled={syncing}
        >
          <RefreshCw size={14} className={syncing ? 'spin' : undefined} />
        </button>
        {(!ready || syncing) && !error && (
          <span className="ag-token-summary__status" role="status">
            {ready
              ? t('antigravityTokenUsage.summary.updating', 'Updating…')
              : t('antigravityTokenUsage.summary.scanning', 'Scanning…')}
          </span>
        )}
      </div>
      <dl className="ag-token-summary__metrics">
        {metrics.map((metric) => (
          <div key={metric.key} title={metric.exactTitle}>
            <dt>{metric.label}</dt>
            <dd>{metric.value}</dd>
          </div>
        ))}
      </dl>
      {error && <div className="ag-token-summary__error" role="status">{error}</div>}
    </section>
  );
}
