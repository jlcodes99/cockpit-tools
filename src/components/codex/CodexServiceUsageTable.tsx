import { Fragment, useId, useState } from 'react';
import { ArrowDown, ArrowUp, ArrowUpDown, ChevronRight, ListFilter } from 'lucide-react';
import type { CodexApiServiceViewProps } from '../../pages/CodexApiServiceView';
import type { CodexLocalAccessAccountStats, CodexLocalAccessUsageStats } from '../../types/codexLocalAccess';
import { type CodexAccount, isCodexChatgptPlanAccount } from '../../types/codex';
import { buildCodexAccountPresentation } from '../../presentation/platformAccountPresentation';
import { CodexApiServiceAccountLabel } from './CodexApiServiceFields';
import { getServiceAccountDetails, imageStatuses, poolStatus } from './CodexServiceAccountDetails';
import './CodexServiceUsageTable.css';

type ReportMode = 'accounts' | 'models' | 'keys';
type Metric = 'requestCount' | 'successCount' | 'failureCount' | 'totalTokens' | 'estimatedCostUsd';
type Row = { id: string; label: string; account?: CodexAccount; usage?: CodexLocalAccessUsageStats };
type Props = {
  mode: ReportMode;
  page: Pick<CodexApiServiceViewProps, 't' | 'selectedStatsWindow' | 'statsRangeError' | 'maskAccountText'
    | 'formatCompactNumber' | 'formatUsdCost' | 'formatRequestResultDetail' | 'formatInputTextCoverage'
    | 'healthByAccountId' | 'collection'>;
  accounts: readonly CodexAccount[];
  accountStats: ReadonlyMap<string, CodexLocalAccessAccountStats>;
  overloadCounts: Record<string, number> | null;
  onOverload: (id: string, name: string) => void;
  onHighTokens: (account: { id: string; name: string }) => void;
};

const titles = {
  accounts: 'common.shared.columns.account',
  models: 'codex.apiService.logs.columns.model',
  keys: 'codex.localAccess.apiKeyLabel',
} as const;
const metrics: [Metric, string][] = [
  ['requestCount', 'codex.localAccess.stats.requests'],
  ['successCount', 'codex.localAccess.requestLogSuccess'],
  ['failureCount', 'workspaceUi.unsuccessful'],
  ['totalTokens', 'codex.apiService.logs.columns.tokens'],
  ['estimatedCostUsd', 'codex.apiService.logs.columns.cost'],
];

export function CodexServiceUsageTable({ page, mode, accounts, accountStats, overloadCounts, onOverload, onHighTokens }: Props) {
  const { t, selectedStatsWindow: period, maskAccountText: mask, formatCompactNumber: compact } = page;
  const [sort, setSort] = useState<{ metric: Metric; descending: boolean } | null>(null);
  const [expanded, setExpanded] = useState<string | null>(null);
  const uid = useId();
  if (!period) return <p className="workspace-api-empty" role="status">{t(page.statsRangeError ? 'common.unknown' : 'common.loading')}</p>;

  // Only a loaded interval can report a quiet member as having zero requests.
  const rows: Row[] = mode === 'accounts'
    ? accounts.map(account => ({ id: account.id, label: '', account, usage: accountStats.get(account.id)?.usage }))
    : mode === 'models'
      ? period.models.map(item => ({ id: item.modelId, label: item.modelId, usage: item.usage }))
      : period.apiKeys.map(item => ({ id: item.apiKeyId, label: item.label || item.apiKeyId, usage: item.usage }));
  if (!rows.length) return <div className="codex-api-service-empty">
    {t(mode === 'accounts' ? 'codex.localAccess.emptyMembers' : 'codex.localAccess.statsEmpty')}
  </div>;
  if (sort) rows.sort((a, b) => ((a.usage?.[sort.metric] ?? 0) - (b.usage?.[sort.metric] ?? 0)) * (sort.descending ? -1 : 1));
  const paused = new Set(page.collection?.pausedAccountIds);
  const firstLabel = t(titles[mode]);
  return <div className="codex-report-scroll">
    <table className="codex-report-table" aria-label={firstLabel}>
      <thead><tr>
        <th scope="col">{firstLabel}</th>
        {metrics.map(([metric, key]) => {
          const active = sort?.metric === metric;
          const Icon = !active ? ArrowUpDown : sort.descending ? ArrowDown : ArrowUp;
          return <th key={metric} scope="col" aria-sort={active ? sort.descending ? 'descending' : 'ascending' : undefined}>
            <button type="button" className="workspace-plain-btn" title={t(key)}
              onClick={() => setSort(!active ? { metric, descending: true } : sort.descending ? { metric, descending: false } : null)}>
              <span>{t(key)}</span><Icon size={12} aria-hidden />
            </button>
          </th>;
        })}
        <th scope="col" className="codex-report-characters">{t('codex.apiService.logs.inputTextCharacters')}</th>
        {mode === 'accounts' && <th scope="col" className="codex-report-actions">{t('common.shared.columns.actions')}</th>}
      </tr></thead>
      <tbody>
        {rows.map(({ id, label, account, usage }, index) => {
          const presentation = account && buildCodexAccountPresentation(account, t);
          const info = account && getServiceAccountDetails(account, mask, t);
          const name = presentation?.displayName || label;
          const health = page.healthByAccountId.get(id);
          const status = account && poolStatus(t, paused.has(id), health);
          const quota = info?.windows.map(w => `${w.label} ${w.value}`).join(' · ');
          const locked = account && (isCodexChatgptPlanAccount(account) || page.collection?.officialAccountBindings?.[id]);
          const open = id === expanded;
          const detail = uid + '-row-' + index;
          const input = usage?.inputText?.characters;
          const coverage = usage?.inputText && page.formatInputTextCoverage(usage);
          const cost = page.formatUsdCost(usage?.estimatedCostUsd ?? 0);
          return <Fragment key={id}>
            <tr className="codex-report-row" data-expanded={open}>
              <th scope="row">
                <button type="button" className="workspace-plain-btn codex-report-identity" aria-expanded={open}
                  aria-controls={open ? detail : undefined} onClick={() => setExpanded(open ? null : id)}>
                  <ChevronRight size={15} aria-hidden />
                  {presentation ? <CodexApiServiceAccountLabel presentation={presentation} mask={mask} />
                    : <strong className="workspace-truncate" title={label}>{label}</strong>}
                </button>
                {status && <div className="codex-report-subtitle">
                  <span data-tone={status.tone} title={status.text}>{status.text}</span>
                  {quota && <span className="workspace-truncate" title={[info?.sourceQuota, quota].filter(Boolean).join(' · ')}>{quota}</span>}
                </div>}
              </th>
              {metrics.map(([metric]) => {
                const number = usage?.[metric] ?? 0;
                const money = metric === 'estimatedCostUsd';
                return <td key={metric} data-failure={metric === 'failureCount' && number > 0}
                  title={money ? cost : number.toLocaleString()}>
                  <bdi dir="ltr">{money ? cost : compact(number)}</bdi>
                </td>;
              })}
              <td className="codex-report-characters" title={input != null ? `${input.toLocaleString()} · ${coverage}` : undefined}>
                <bdi dir="ltr">{input == null ? '—' : compact(input)}</bdi>
              </td>
              {account && <td className="codex-report-actions">
                <button type="button" className="workspace-plain-btn" onClick={() => onHighTokens({ id, name })}
                  title={t('codex.apiService.logs.highTokenRequests')}>
                  <ListFilter size={14} /><span>{t('codex.apiService.logs.highTokenRequests')}</span>
                </button>
                {overloadCounts && <button type="button" className="workspace-plain-btn" onClick={() => onOverload(id, name)}
                  title={t('codex.overload.countHint')}>{t('codex.overload.count', { count: overloadCounts[id] ?? 0 })}</button>}
              </td>}
            </tr>
            {open && <tr id={detail} className="codex-report-details">
              <td colSpan={metrics.length + (account ? 3 : 2)}>
                <div>
                  <strong>{page.formatRequestResultDetail(usage)}</strong>
                  {input != null && <span>{t('codex.apiService.logs.inputTextCharacters')} {input.toLocaleString()} · {coverage}</span>}
                  {account && <>
                    {info?.email && info.email !== mask(name) && <span>{info.email}</span>}
                    {info?.sourceQuota && quota && <span>{info.sourceQuota} · {quota}</span>}
                    {info?.subscription && <span title={info.subscription.titleText}>{info.subscription.valueText} · {info.subscription.detailText}</span>}
                    {health && <span>{t('codex.apiService.accountHealth.failures', { count: health.consecutiveFailures })}</span>}
                    <span>{locked ? t('chatgptPlan.imagePolicyLocked') : t('codex.apiService.accountHealth.image', {
                      status: t(imageStatuses[health?.imageGenerationStatus ?? 'unknown']),
                    })}</span>
                    {info?.proxy && <span>{info.proxy}</span>}
                    {info?.tags?.length ? <span>{info.tags.join(' · ')}</span> : null}
                    {info?.note && <span>{info.note}</span>}
                  </>}
                </div>
              </td>
            </tr>}
          </Fragment>;
        })}
      </tbody>
    </table>
  </div>;
}
