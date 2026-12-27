import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { DashboardSummaryResponse } from '../../types/antigravityTokenUsage';
import { formatAntigravityCacheHitRate } from '../../utils/antigravityUsageMetrics';
import { formatSessionUsageTokensShort } from '../../utils/codexSessionUsageFormat';
import { formatUsdShort } from './AntigravityActivityHeatmap';
import { AntigravityUsageTrend, type AntigravityTrendMetric } from './AntigravityUsageTrend';
import './AntigravityUsageOverview.css';

export function AntigravityUsageOverview({ summary, hourly }: {
  summary: DashboardSummaryResponse;
  hourly: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [metric, setMetric] = useState<AntigravityTrendMetric>('totalTokens');
  const lang = i18n.resolvedLanguage || i18n.language;
  const { kpi, timeSeries } = summary;
  const { exact, estimated } = kpi;
  const amount = (n: number) => formatSessionUsageTokensShort(n, lang, 2);
  const percent = new Intl.NumberFormat(lang, { style: 'percent', maximumFractionDigits: 2 });
  const stats = [
    { label: t('antigravityTokenUsage.cards.conversations'), value: kpi.totalConversations.toLocaleString(lang) },
    { label: t('antigravityTokenUsage.cards.turns'), value: kpi.totalTurns.toLocaleString(lang) },
    { label: t('antigravityTokenUsage.cards.coverage'), value: percent.format(kpi.exactCoveragePercent / 100) },
    { label: t('antigravityTokenUsage.activity.cacheHit'), value: formatAntigravityCacheHitRate(exact, lang),
      hint: t('antigravityTokenUsage.activity.cacheFormula') },
    { label: t('antigravityTokenUsage.cards.avgPerDay'), value: amount(kpi.avgExactTokensPerActiveDay),
      hint: kpi.avgExactTokensPerActiveDay.toLocaleString(lang) },
    { label: t('antigravityTokenUsage.cards.refCost'),
      value: kpi.estimatedCostUsd == null ? '—' : '≈ ' + formatUsdShort(kpi.estimatedCostUsd) },
  ];
  const slices = [
    { id: 'inputTokens', label: t('antigravityTokenUsage.summary.input'), value: exact.inputTokens, color: 'var(--primary)' },
    { id: 'thinkingTokens', label: t('antigravityTokenUsage.summary.thinking'), value: exact.thinkingTokens, color: 'var(--warning)' },
    { id: 'outputTokens', label: t('antigravityTokenUsage.summary.output'), value: exact.outputTokens, color: 'var(--text-purple)' },
    { id: 'cacheTokens', label: t('antigravityTokenUsage.summary.cache'), value: exact.cacheReadTokens + exact.cacheWriteTokens, color: 'var(--accent)' },
  ] as const;
  // The scanner excludes thinking from output and reports cache reads/writes separately.
  const total = exact.totalTokens;
  let end = 0;
  const stops = total > 0 ? slices.map(slice => {
    const start = end;
    end += slice.value / total * 100;
    return slice.color + ' ' + start + '% ' + end + '%';
  }) : [];
  const totalLabel = t('antigravityTokenUsage.cards.totalExact');

  return (
    <section className="ag-usage-overview" aria-label={t('workspaceUi.usageSummary')}>
      <dl className="ag-usage-overview__numbers">
        {stats.map(({ label, value, hint }) => (
          <div key={label}>
            <dt className="workspace-truncate" title={hint ?? label}>{label}</dt>
            <dd className="workspace-truncate" title={hint ?? value}>{value}</dd>
          </div>
        ))}
      </dl>
      <div className="ag-usage-overview__charts">
        <AntigravityUsageTrend series={timeSeries} metric={metric} onMetricChange={setMetric}
          title={hourly ? t('antigravityTokenUsage.activity.hourly') : undefined} />
        <div className="ag-usage-overview__mix" role="group" aria-label={t('usageEditorial.tokensByType')}>
          <div className="ag-usage-overview__total">
            <h3>{totalLabel}</h3>
            <span title={totalLabel}>{total.toLocaleString(lang)}</span>
          </div>
          <div className="ag-usage-overview__breakdown">
            {total > 0 && (
              <button type="button" className="ag-usage-overview__ring"
                style={{ backgroundImage: 'conic-gradient(' + stops.join(', ') + ')' }}
                title={t('antigravityTokenUsage.cards.total') + ' · ' + total.toLocaleString(lang)}
                aria-label={totalLabel + ' · ' + total.toLocaleString(lang)}
                aria-pressed={metric === 'totalTokens'} onClick={() => setMetric('totalTokens')}>
                <strong>{amount(total)}</strong>
              </button>
            )}
            <div className="ag-usage-overview__legend">
              {slices.map(({ id, label, value, color }) => {
                const percentage = total > 0 ? percent.format(value / total) : null;
                const title = [label, value.toLocaleString(lang), percentage].filter(Boolean).join(' · ');
                return (
                  <button key={id} type="button" aria-pressed={metric === id} title={title}
                    onClick={() => setMetric(metric === id ? 'totalTokens' : id)}>
                    <i style={{ backgroundColor: color }} aria-hidden />
                    <span className="workspace-truncate">{label}</span>
                    <strong>{amount(value)}</strong>
                    {percentage && <span>{percentage}</span>}
                  </button>
                );
              })}
            </div>
          </div>
          <dl className="ag-usage-overview__cache">
            <div><dt>{t('antigravityTokenUsage.activity.cacheRead')}</dt>
              <dd title={exact.cacheReadTokens.toLocaleString(lang)}>{amount(exact.cacheReadTokens)}</dd></div>
            <div><dt>{t('antigravityTokenUsage.activity.cacheWrite')}</dt>
              <dd title={exact.cacheWriteTokens.toLocaleString(lang)}>{amount(exact.cacheWriteTokens)}</dd></div>
          </dl>
          {!!kpi.cacheSavingsUsd && <p className="ag-usage-overview__savings">
            {t('antigravityTokenUsage.cards.cacheSavingsHint', { savings: formatUsdShort(kpi.cacheSavingsUsd) })}
          </p>}
        </div>
      </div>
      {estimated.totalTokens > 0 && (
        <div className="ag-token-usage__estimated-banner">
          <span>{t('antigravityTokenUsage.estimated.notice', { turns: estimated.estimatedTurnCount })}</span>
          <strong title={estimated.totalTokens.toLocaleString(lang)}>≈ {amount(estimated.totalTokens)}</strong>
        </div>
      )}
    </section>
  );
}
