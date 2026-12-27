import { CodexCardInlineValues } from './CodexCardInlineValues';
import {
  estimateCodexWindowFullCostUsd, formatCodexWindowAccountEstimate, formatCodexWindowCostUsd,
  formatCodexWindowRequestCount, formatCodexWindowTokenCount, type CodexWindowStats,
} from '../../utils/codexWindowStats';
import { CodexCardPopover } from './CodexCardPopover';

export function CodexCardWindowStats({ stats, percent, label, t }: {
  stats: CodexWindowStats;
  percent: number;
  label: string;
  t: (key: string) => string;
}) {
  const full = estimateCodexWindowFullCostUsd(stats, percent);
  const fields: { label: string; value: string; short?: string; hint?: string }[] = [
    { label: t('codex.sessionUsage.cards.requests'), value: stats.requestCount.toLocaleString(),
      short: formatCodexWindowRequestCount(stats.requestCount) + ' req' },
    { label: t('common.codexUsage.totalTokens'), value: stats.totalTokens.toLocaleString(),
      short: formatCodexWindowTokenCount(stats.totalTokens) },
    { label: t('codex.localAccess.stats.estimatedCost'), value: formatCodexWindowAccountEstimate(stats.estimatedCostUsd),
      hint: t('codex.quota.windowAccountCostHint') },
    ...(full == null ? [] : [{ label: t('codex.card.fullCost'), value: '≈' + formatCodexWindowCostUsd(full),
      hint: t('codex.quota.windowEstimatedFullCostHint') }]),
    ...(stats.userCostUsd == null ? [] : [{ label: t('codex.quota.windowUserCostHint'),
      value: 'U ' + formatCodexWindowCostUsd(stats.userCostUsd) }]),
  ];
  const heading = label + ' · ' + t('workspaceUi.usageSummary');
  const detail = fields.map(field => field.label + ' ' + field.value).join(' · ');
  return <CodexCardPopover className="codex-card-stats" label={heading + ' · ' + detail}
    heading={heading}
    trigger={<CodexCardInlineValues kind="stats" values={fields.map(field => field.short ?? field.value)} />}>
    <dl className="codex-card-stat-list">
      {fields.map(field => <div key={field.label} title={field.hint}>
        <dt>{field.label}</dt>
        <dd dir="ltr">{field.value}</dd>
      </div>)}
    </dl>
    <span className="codex-card-stats-caption">{t('codex.quota.windowStatsHint')}</span>
  </CodexCardPopover>;
}
