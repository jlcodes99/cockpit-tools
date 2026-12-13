import '../../styles/pages/antigravity-token-usage.css';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { BarChart3, ChartNoAxesCombined, RefreshCw } from 'lucide-react';
import { SingleSelectFilterDropdown } from '../SingleSelectFilterDropdown';
import {
  hasRecentAntigravityTokenSync,
  peekCachedAntigravitySummaryByPreset,
  readCachedAntigravityUsageOverview,
  queryAntigravityTokenUsage,
  syncAntigravityTokenUsage,
  useAntigravityUsageRange,
} from '../../services/antigravityTokenUsageService';
import type {
  AntigravityUsageRangePreset,
  KpiSummary,
} from '../../types/antigravityTokenUsage';
import { formatAntigravityCacheHitRate } from '../../utils/antigravityUsageMetrics';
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
  const [snapshot, setSnapshot] = useState<{
    range: AntigravityUsageRangePreset;
    kpi: KpiSummary | null;
  } | null>(null);
  const [syncingRange, setSyncingRange] = useState<AntigravityUsageRangePreset | null>(null);
  const [failure, setFailure] = useState<{
    range: AntigravityUsageRangePreset;
    refreshed: boolean;
    detail: string;
  } | null>(null);
  const reqSeqRef = useRef(0);
  const didMountCheckRef = useRef(false);

  const loadForRange = useCallback(
    async (targetRange: AntigravityUsageRangePreset, forceSync: boolean) => {
      const seq = ++reqSeqRef.current;
      setFailure(null);
      const memHit = peekCachedAntigravitySummaryByPreset(targetRange);
      if (memHit) {
        setSnapshot({ range: targetRange, kpi: memHit.summary.kpi });
      }
      setSyncingRange(forceSync ? targetRange : null);

      let refreshed = forceSync;
      const query = { preset: targetRange, pageSize: 1 };
      try {
        if (!memHit && !forceSync) {
          const cached = await readCachedAntigravityUsageOverview(targetRange).catch(() => null);
          if (seq !== reqSeqRef.current) return { seq, refreshed };
          if (cached) {
            setSnapshot({ range: targetRange, kpi: cached });
            setSyncingRange(targetRange);
            refreshed = true;
          }
        }
        const result = refreshed
          ? await syncAntigravityTokenUsage(false, query)
          : await queryAntigravityTokenUsage(query);
        if (seq === reqSeqRef.current) {
          setSnapshot({ range: targetRange, kpi: result.summary.kpi });
        }
      } catch (error) {
        if (seq === reqSeqRef.current) {
          setFailure({ range: targetRange, refreshed, detail: String(error) });
          setSnapshot((previous) => previous?.range === targetRange
            ? previous
            : { range: targetRange, kpi: null });
        }
      } finally {
        if (refreshed && seq === reqSeqRef.current) {
          setSyncingRange(null);
        }
      }
      return { seq, refreshed };
    },
    [],
  );

  useEffect(() => {
    void loadForRange(range, false).then(({ seq, refreshed }) => {
      if (seq !== reqSeqRef.current || didMountCheckRef.current) return;
      didMountCheckRef.current = true;
      if (!refreshed && !hasRecentAntigravityTokenSync(4_000)) void loadForRange(range, true);
    });
    return () => {
      reqSeqRef.current++;
    };
  }, [loadForRange, range]);

  const currentSnapshot = snapshot?.range === range ? snapshot : null;
  const kpi = currentSnapshot
    ? currentSnapshot.kpi
    : peekCachedAntigravitySummaryByPreset(range)?.summary.kpi;
  const initialLoaded = currentSnapshot !== null || kpi != null;
  const syncing = syncingRange === range;
  const exact = kpi?.exact;
  const cacheTotal =
    (exact?.cacheReadTokens ?? 0) + (exact?.cacheWriteTokens ?? 0);
  const ready = kpi != null;
  const failureHint = failure?.range === range ? t(
    failure.refreshed ? 'antigravityTokenUsage.errors.syncFailed' : 'antigravityTokenUsage.errors.loadFailed',
    { error: failure.detail },
  ) : undefined;

  const metrics = useMemo(
    () => [
      {
        key: 'input',
        label: t('antigravityTokenUsage.summary.input', 'Input'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.inputTokens ?? 0, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.inputTokens ?? 0)
          : undefined,
        className: '',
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
        className: 'is-thinking',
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
        className: '',
      },
      {
        key: 'cache',
        label: t('antigravityTokenUsage.summary.cache', 'Cache'),
        value: ready
          ? formatSessionUsageTokensShort(cacheTotal, lang)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready ? formatSessionUsageCount(cacheTotal) : undefined,
        className: '',
      },
      {
        key: 'cache-hit-rate',
        label: t('antigravityTokenUsage.activity.cacheHit', 'Cache hit rate'),
        value: formatAntigravityCacheHitRate(exact, lang),
        exactTitle: t(
          'antigravityTokenUsage.activity.cacheFormula',
          'Cache read ÷ (uncached input + cache write + cache read), using reported tokens.',
        ),
        className: '',
      },
      {
        key: 'total',
        label: t('antigravityTokenUsage.summary.total', 'Total'),
        value: ready
          ? formatSessionUsageTokensShort(exact?.totalTokens ?? 0, lang, 2)
          : SESSION_USAGE_SUMMARY_PENDING,
        exactTitle: ready
          ? formatSessionUsageCount(exact?.totalTokens ?? 0)
          : undefined,
        className: 'is-total',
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
        className: '',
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
    <div className="ag-token-summary-container">
      <div className="ag-token-summary">
        <div className="ag-token-summary__leading">
          <span className="ag-token-summary__badge">
            <BarChart3 size={14} />
            <span>{t('antigravityTokenUsage.summary.badge', 'Local Tokens')}</span>
          </span>
          <div
            className="ag-token-summary__ranges"
            role="group"
            aria-label={t('antigravityTokenUsage.range.label', 'Time Range')}
          >
            {QUICK_RANGES.map((preset) => (
              <button
                key={preset}
                type="button"
                className={`ag-token-summary__range-btn${range === preset ? ' is-active' : ''}`}
                onClick={() => setRange(preset)}
              >
                {t(`antigravityTokenUsage.range.${preset}`, preset)}
              </button>
            ))}
          </div>
          <div className="ag-token-summary__range-select">
            <SingleSelectFilterDropdown
              value={range}
              ariaLabel={t('antigravityTokenUsage.range.label', 'Time Range')}
              options={QUICK_RANGES.map((preset) => ({
                value: preset,
                label: t(`antigravityTokenUsage.range.${preset}`, preset),
              }))}
              onChange={(preset) => setRange(preset as AntigravityUsageRangePreset)}
            />
          </div>
          {!initialLoaded || syncing ? (
            <span
              className="ag-token-summary__status is-scanning"
              title={t(initialLoaded ? 'antigravityTokenUsage.summary.updating' : 'antigravityTokenUsage.summary.scanning')}
              role="status"
            >
              {!initialLoaded
                ? t('antigravityTokenUsage.summary.scanning', 'Scanning…')
                : t('antigravityTokenUsage.summary.updating', 'Updating…')}
            </span>
          ) : failureHint ? (
            <span className="ag-token-summary__status" title={failureHint} aria-label={failureHint} role="alert">
              {t('common.failed')}
            </span>
          ) : null}
        </div>

        <div className="ag-token-summary__metrics">
          {metrics.map((metric) => (
            <span
              key={metric.key}
              className={`ag-token-summary__metric ${metric.className}`.trim()}
              title={metric.exactTitle}
            >
              <em>{metric.label}</em>
              <strong className={ready ? undefined : 'is-pending'}>
                {metric.value}
              </strong>
            </span>
          ))}
        </div>

        <div className="ag-token-summary__actions">
          <button
            type="button"
            className="ag-token-summary__icon-btn"
            title={t('antigravityTokenUsage.actions.refresh', 'Refresh')}
            aria-label={t('antigravityTokenUsage.actions.refresh', 'Refresh')}
            onClick={() => void loadForRange(range, true)}
            disabled={syncing}
          >
            <RefreshCw size={13} className={syncing ? 'spin' : undefined} />
          </button>
          <button
            type="button"
            className="ag-token-summary__detail"
            onClick={onOpenDetail}
            title={t('antigravityTokenUsage.summary.detail', 'Details')}
            aria-label={t('antigravityTokenUsage.summary.detail', 'Details')}
          >
            <ChartNoAxesCombined size={14} aria-hidden="true" />
            <span>{t('antigravityTokenUsage.summary.detail', 'Details')}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
