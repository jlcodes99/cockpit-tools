import { useId, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import type { UsageActivityPage } from '../../types/antigravityTokenUsage';
import { formatAntigravityCacheHitRate } from '../../utils/antigravityUsageMetrics';
import { formatUsdShort } from './AntigravityActivityHeatmap';

export function AntigravityUsageActivity({
  activity,
  sourceLabels,
  busy,
  onPage,
  onOpen,
}: {
  activity?: UsageActivityPage;
  sourceLabels: ReadonlyMap<string, string>;
  busy: boolean;
  onPage: (page: number) => void;
  onOpen: (conversationId: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';
  const headingId = useId();
  const number = useMemo(() => new Intl.NumberFormat(lang), [lang]);
  const time = useMemo(() => new Intl.DateTimeFormat(lang, {
    month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
  }), [lang]);
  const title = t('antigravityTokenUsage.activity.title', 'Minute-by-minute usage');
  const columns = [
    t('antigravityTokenUsage.cards.turns', 'Turns'),
    t('antigravityTokenUsage.activity.newInput', 'Uncached input'),
    t('antigravityTokenUsage.cards.thinking', 'Thinking Tokens'),
    t('antigravityTokenUsage.cards.output', 'Output Tokens'),
    t('antigravityTokenUsage.activity.cacheRead', 'Cache read'),
    t('antigravityTokenUsage.activity.cacheWrite', 'Cache write'),
    t('antigravityTokenUsage.activity.cacheHit', 'Cache hit rate'),
    t('antigravityTokenUsage.cards.totalExact', 'Total Exact Tokens'),
    t('antigravityTokenUsage.activity.estimated', 'Estimated Tokens'),
    t('antigravityTokenUsage.cards.refCost', 'API Equiv. Cost'),
  ];

  return (
    <section className="ag-token-section ag-usage-activity" aria-labelledby={headingId} aria-busy={busy}>
      <div className="ag-token-section__head">
        <h4 id={headingId}>{title}</h4>
        {activity && <span>{t('antigravityTokenUsage.activity.count', {
          formatted: number.format(activity.totalItems),
          defaultValue: '{{formatted}} records',
        })}</span>}
      </div>
      <p className="ag-usage-activity__description">
        {t('antigravityTokenUsage.activity.description', 'Rows group turns by minute, conversation, model and provider. Open a conversation to see individual turns.')}
      </p>
      {activity && activity.items.length > 0 ? (
        <div className="ag-token-table-wrap">
          <table className="ag-token-table" aria-label={title}>
            <thead>
              <tr>
                <th scope="col">{t('antigravityTokenUsage.activity.time', 'Time')}</th>
                <th scope="col">{t('antigravityTokenUsage.tables.conversationTitle', 'Conversation')}</th>
                <th scope="col">{t('antigravityTokenUsage.activity.source', 'Instance / source')}</th>
                <th scope="col">{t('antigravityTokenUsage.activity.modelProvider', 'Model / provider')}</th>
                {columns.map((column) => <th scope="col" className="is-num" key={column}>{column}</th>)}
              </tr>
            </thead>
            <tbody>
              {activity.items.map((item, index) => (
                <tr key={JSON.stringify([item.timestamp, item.conversationId, item.modelId, item.apiProvider, index])}>
                  <td>{item.timestamp ? <time dateTime={item.timestamp}>{time.format(new Date(item.timestamp))}</time> : '—'}</td>
                  <td>
                    <button
                      type="button"
                      className="ag-sort-th-btn ag-usage-activity__conversation"
                      onClick={() => onOpen(item.conversationId)}
                      title={item.conversationTitle || item.conversationId}
                    >
                      {item.conversationTitle || item.conversationId}
                    </button>
                  </td>
                  <td title={item.source === 'main' || item.source === 'cli' ? undefined : item.source}>
                    {sourceLabels.get(item.source) ?? item.source}
                  </td>
                  <td>
                    <span title={item.modelId}>{item.modelDisplayName || item.modelId}</span>
                    {item.apiProvider && <small>{item.apiProvider}</small>}
                  </td>
                  <td className="is-num">{number.format(item.exactTurnCount + item.estimatedTurnCount)}</td>
                  {[
                    item.exact.inputTokens,
                    item.exact.thinkingTokens,
                    item.exact.outputTokens,
                    item.exact.cacheReadTokens,
                    item.exact.cacheWriteTokens,
                  ].map((value, index) => (
                    <td className="is-num" key={columns[index + 1]}>
                      {item.exactTurnCount > 0 ? number.format(value) : '—'}
                    </td>
                  ))}
                  <td className="is-num">{formatAntigravityCacheHitRate(item.exact, lang)}</td>
                  <td className="is-num">{item.exactTurnCount > 0 ? number.format(item.exact.totalTokens) : '—'}</td>
                  <td className="is-num">{item.estimatedTurnCount > 0 ? number.format(item.estimatedTotalTokens) : '—'}</td>
                  <td className="is-num">{item.estimatedCostUsd == null ? '—' : `≈ ${formatUsdShort(item.estimatedCostUsd)}`}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p className="ag-usage-activity__description">
          {busy
            ? t('antigravityTokenUsage.activity.loading', 'Loading usage…')
            : t('antigravityTokenUsage.activity.empty', 'No usage in the selected filters.')}
        </p>
      )}
      {activity && activity.totalPages > 1 && (
        <div className="ag-conv-pagination">
          <span>{t('antigravityTokenUsage.activity.page', {
            page: activity.page,
            total: activity.totalPages,
            defaultValue: 'Page {{page}} / {{total}}',
          })}</span>
          <div className="ag-conv-pagination__btns">
            <button type="button" className="btn btn-secondary btn-sm" disabled={busy || activity.page <= 1}
              aria-label={t('antigravityTokenUsage.activity.previous', 'Previous page')}
              onClick={() => onPage(activity.page - 1)}><ChevronLeft size={14} /></button>
            <button type="button" className="btn btn-secondary btn-sm" disabled={busy || activity.page >= activity.totalPages}
              aria-label={t('antigravityTokenUsage.activity.next', 'Next page')}
              onClick={() => onPage(activity.page + 1)}><ChevronRight size={14} /></button>
          </div>
        </div>
      )}
    </section>
  );
}
