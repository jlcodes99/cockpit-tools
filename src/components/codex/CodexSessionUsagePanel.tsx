import { buildCodexSessionUsageQuery as buildUsageQuery } from '../../utils/codexSessionUsageQuery';
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { useTranslation } from 'react-i18next';
import { listen } from '@tauri-apps/api/event';
import { confirm as confirmDialog } from '@tauri-apps/plugin-dialog';
import { ChartNoAxesCombined, ChevronRight, RefreshCw, RotateCcw, X } from 'lucide-react';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import * as codexInstanceService from '../../services/codexInstanceService';
import { getCodexProfileLifetimeTokens } from '../../services/codexService';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import { isStandardCodexOAuthAccount } from '../../types/codex';
import type {
  CodexSessionUsageQuery,
  CodexSessionUsageReport,
  CodexSessionUsageBreakdownRow,
} from '../../types/codex';
import {
  SESSION_USAGE_SUMMARY_PENDING,
  formatSessionUsageCostUsd,
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
  hasTrustedSessionUsageCache,
  resolveSessionUsageSummaryStatus,
  type SessionUsageSummaryLoadState,
} from '../../utils/codexSessionUsageFormat';
import { CodexUsageTrend, type UsageTrendPoint } from './CodexUsageTrend';
import {
  normalizeCodexSessionUsageRange,
  CODEX_SESSION_USAGE_RANGE_STORAGE_KEY,
  type CodexSessionUsageRange,
} from '../../utils/codexStatsRangePreference';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { localDayStart, useLocalCalendarRollover } from '../../hooks/useLocalCalendarRollover';
import { previewDurableUiSetting } from '../../utils/durableUiSettings';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
} from '../../utils/mainWindowContentVisibility';
import { useCodexProxyAccountName } from './useCodexProxyExitEditor';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import { CodexSessionUsageRequests, usageProjectLabel } from './CodexSessionUsageRequests';
import {
  UsageShareBar,
  usageGrayscaleTone,
  type UsageShareSegment,
} from '../usage/UsageShareBar';
import '../usage/usageEditorial.css';

const ANALYSIS = 'codex.sessionUsage.analysis';
type UsageTab = 'requests' | 'model' | 'instance' | 'project';
type UsageSort = 'totalTokens' | 'requestCount' | 'estimatedCostUsd';
type UsageSnapshot = {
  scope: CodexSessionUsageQuery;
  report: CodexSessionUsageReport;
};

function useSessionUsageCalendar(range: CodexSessionUsageRange) {
  const visible = useSyncExternalStore(
    subscribeMainWindowContentVisibility,
    isMainWindowContentVisible,
  );
  const [day, setDay] = useState(localDayStart);
  const today = localDayStart();
  useLocalCalendarRollover(visible && range !== 'all');
  useEffect(() => {
    if (visible) setDay(today);
  }, [today, visible]);
  return { day, visible };
}

function getCompleteSessionUsageCost(report: CodexSessionUsageReport | null) {
  // The backend sum includes only models with known prices.
  if (report?.byModel.some((row) => row.estimatedCostUsd == null)) return undefined;
  return report?.totals.estimatedCostUsd;
}

function resolveUnpricedSessionUsageTitleKey(report: CodexSessionUsageReport | null): string {
  const hasPricedModel = report?.byModel.some((row) => row.estimatedCostUsd != null) ?? false;
  return hasPricedModel ? `${ANALYSIS}.unpriced` : `${ANALYSIS}.noModelPricing`;
}

function TokenAmount({
  value,
  lang,
  compactDecimals = 1,
}: {
  value: number;
  lang: string;
  compactDecimals?: 1 | 2;
}) {
  const exact = formatSessionUsageCount(value);
  const compact = formatSessionUsageTokensShort(value, lang, compactDecimals);
  return (
    <strong className="codex-session-usage-amount" title={exact}>
      {compact}
    </strong>
  );
}

export function CodexProfileUsageTotal({ lang }: { lang: string }) {
  const { t } = useTranslation();
  const accounts = useCodexAccountStore((state) => state.accounts);
  const currentAccountId = useCodexAccountStore((state) => state.currentAccount?.id);
  const accountName = useCodexProxyAccountName();
  const [selectedAccountId, setSelectedAccountId] = useState('');
  const [lookup, setLookup] = useState<{
    accountId: string;
    status: 'loading' | 'ready' | 'error';
    value?: number | null;
  } | null>(null);
  const requestId = useRef(0);
  const options = accounts.filter(isStandardCodexOAuthAccount).map((account) => ({
    value: account.id,
    label: accountName(account),
    badge: <CodexAccountPlanBadge account={account} />,
  }));
  const accountId = options.find((option) => option.value === selectedAccountId)?.value
    ?? options.find((option) => option.value === currentAccountId)?.value
    ?? options[0]?.value;
  const result = lookup?.accountId === accountId ? lookup : null;

  const load = async () => {
    if (!accountId) return;
    const request = ++requestId.current;
    setLookup({ accountId, status: 'loading' });
    try {
      const value = await getCodexProfileLifetimeTokens(accountId);
      if (request === requestId.current) setLookup({ accountId, status: 'ready', value });
    } catch {
      if (request === requestId.current) setLookup({ accountId, status: 'error' });
    }
  };

  return (
    <section className="codex-session-usage__profile-source">
      <div className="codex-session-usage__profile-heading">
        <h4>{t('codex.sessionUsage.comparison.profileTotal')}</h4>
        {accountId && (
          <div className="codex-session-usage__profile-value" role="status">
            {result?.status === 'loading' ? t('common.loading')
              : result?.status === 'error' ? t('codex.sessionUsage.comparison.loadError')
                : result?.status === 'ready'
                  ? result.value == null
                    ? t('codex.sessionUsage.comparison.unavailable')
                    : <TokenAmount value={result.value} lang={lang} compactDecimals={2} />
                  : '—'}
          </div>
        )}
      </div>
      {accountId ? (
        <div className="codex-session-usage__profile-controls">
          <SingleSelectDropdown variant="compact"
            value={accountId}
            options={options}
            ariaLabel={t('codex.sessionUsage.comparison.account')}
            onChange={(id) => {
              ++requestId.current;
              setLookup(null);
              setSelectedAccountId(id);
            }}
          />
          <button
            type="button"
            className="btn btn-secondary"
            disabled={result?.status === 'loading'}
            onClick={() => void load()}
          >
            <RefreshCw size={14} aria-hidden="true" />
            {t(result?.status === 'error' ? 'common.retry' : 'common.refresh')}
          </button>
        </div>
      ) : <span>{t('codex.sessionUsage.comparison.noAccount')}</span>}
    </section>
  );
}

function formatRelativeSyncTime(value: number | null | undefined, isZh: boolean): string {
  if (!value) {
    return '';
  }
  const diffSeconds = Math.max(0, Math.floor(Date.now() / 1000) - value);
  if (diffSeconds < 60) {
    return isZh ? '刚刚' : 'just now';
  }
  if (diffSeconds < 3600) {
    const minutes = Math.floor(diffSeconds / 60);
    return isZh ? `${minutes} 分钟前` : `${minutes}m ago`;
  }
  if (diffSeconds < 86400) {
    const hours = Math.floor(diffSeconds / 3600);
    return isZh ? `${hours} 小时前` : `${hours}h ago`;
  }
  const days = Math.floor(diffSeconds / 86400);
  return isZh ? `${days} 天前` : `${days}d ago`;
}

function UsageBreakdownTable({
  rows,
  emptyLabel,
  keyLabel,
  lang,
  showEstimatedCost = false,
  onSelect,
}: {
  rows: CodexSessionUsageBreakdownRow[];
  emptyLabel: string;
  keyLabel: string;
  lang: string;
  showEstimatedCost?: boolean;
  onSelect?: (row: CodexSessionUsageBreakdownRow) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="codex-session-usage-table-wrap">
      <table className="codex-session-usage-table">
        <thead>
          <tr>
            <th>{keyLabel}</th>
            <th>{t('codex.sessionUsage.tables.input', '输入 Tokens')}</th>
            <th>{t('codex.sessionUsage.tables.cached', '缓存 Tokens')}</th>
            <th>{t('codex.sessionUsage.tables.output', '输出 Tokens')}</th>
            <th>{t('codex.sessionUsage.tables.total', '合计 Tokens')}</th>
            <th>{t('codex.sessionUsage.tables.requests', '请求')}</th>
            {showEstimatedCost ? <th>{t('codex.sessionUsage.cards.cost')}</th> : null}
          </tr>
        </thead>
        <tbody>
          {rows.length === 0 ? (
            <tr>
              <td colSpan={showEstimatedCost ? 7 : 6}>{emptyLabel}</td>
            </tr>
          ) : (
            rows.map((row) => (
              <tr key={row.key || row.label}>
                <td title={row.key || row.label}>
                  {onSelect ? (
                    <button type="button" className="btn codex-session-usage__row-button" onClick={() => onSelect(row)}>
                      <span>{row.label || row.key || '—'}</span><ChevronRight size={14} aria-hidden="true" />
                    </button>
                  ) : row.label || row.key || '—'}
                </td>
                <td>
                  <TokenAmount value={row.inputTokens} lang={lang} />
                </td>
                <td>
                  <TokenAmount value={row.cachedInputTokens} lang={lang} />
                </td>
                <td>
                  <TokenAmount value={row.outputTokens} lang={lang} />
                </td>
                <td>
                  <TokenAmount value={row.totalTokens} lang={lang} />
                </td>
                <td>{formatSessionUsageCount(row.requestCount)}</td>
                {showEstimatedCost ? <td title={row.estimatedCostUsd == null ? t(`${ANALYSIS}.noModelPricing`) : undefined}>
                  {row.estimatedCostUsd == null ? '—' : formatSessionUsageCostUsd(row.estimatedCostUsd)}
                </td> : null}
              </tr>
            ))
          )}
        </tbody>
      </table>
    </div>
  );
}

export function CodexSessionUsageSummary({
  onOpenDetail,
}: {
  onOpenDetail: () => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'zh-CN';
  const [snapshot, setSnapshot] = useState<UsageSnapshot | null>(null);
  const [loadState, setLoadState] = useState<SessionUsageSummaryLoadState>('scanning');
  const range = normalizeCodexSessionUsageRange(useDurableUiSetting(CODEX_SESSION_USAGE_RANGE_STORAGE_KEY));
  const { day } = useSessionUsageCalendar(range);
  const queryDay = range === 'all' ? null : day;
  const query = useMemo(() => buildUsageQuery(range, ''), [range, queryDay]);

  useEffect(() => {
    let cancelled = false;
    setLoadState('scanning');
    void (async () => {
      let trusted = false;
      try {
        const cached = await codexInstanceService.querySessionUsage(query);
        if (cancelled) return;
        trusted = hasTrustedSessionUsageCache(cached);
        setSnapshot({ scope: query, report: cached });
        setLoadState(trusted ? 'updating' : 'scanning');
      } catch {
        if (cancelled) return;
        setSnapshot(null);
      }
      try {
        const synced = await codexInstanceService.syncSessionUsage({
          rebuild: false,
          query,
        });
        if (cancelled) return;
        if (synced.report) {
          setSnapshot({ scope: query, report: synced.report });
        }
        setLoadState('ready');
      } catch {
        if (cancelled) return;
        // 列表页只展示已有汇总，扫描失败不挡会话列表。
        setLoadState(trusted ? 'ready' : 'failed');
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [query]);

  const report = snapshot?.scope === query ? snapshot.report : null;
  const trusted = hasTrustedSessionUsageCache(report);
  const status = resolveSessionUsageSummaryStatus(loadState, trusted);
  const totals = report?.totals;
  const referenceCost = getCompleteSessionUsageCost(report);
  const metrics = [
    [
      t('codex.sessionUsage.summary.input', '输入'),
      trusted
        ? formatSessionUsageTokensShort(totals?.inputTokens ?? 0, lang)
        : SESSION_USAGE_SUMMARY_PENDING,
    ],
    [
      t('codex.sessionUsage.summary.cached', '缓存'),
      trusted
        ? formatSessionUsageTokensShort(totals?.cachedInputTokens ?? 0, lang)
        : SESSION_USAGE_SUMMARY_PENDING,
    ],
    [
      t('codex.sessionUsage.summary.output', '输出'),
      trusted
        ? formatSessionUsageTokensShort(totals?.outputTokens ?? 0, lang)
        : SESSION_USAGE_SUMMARY_PENDING,
    ],
    [
      t('codex.sessionUsage.summary.total', '合计'),
      trusted
        ? formatSessionUsageTokensShort(totals?.totalTokens ?? 0, lang, 2)
        : SESSION_USAGE_SUMMARY_PENDING,
      true,
    ],
    [
      t('codex.sessionUsage.summary.requests', '请求'),
      trusted
        ? formatSessionUsageCount(totals?.requestCount ?? 0)
        : SESSION_USAGE_SUMMARY_PENDING,
    ],
    [
      t('codex.sessionUsage.summary.cost', '费用'),
      trusted && referenceCost != null
        ? formatSessionUsageCostUsd(referenceCost)
        : SESSION_USAGE_SUMMARY_PENDING,
      undefined,
      trusted
        ? t(referenceCost == null ? resolveUnpricedSessionUsageTitleKey(report) : `${ANALYSIS}.costHelp`)
        : undefined,
    ],
  ] as const;

  return (
    <div className="codex-usage-summary-container">
      <div className="codex-session-usage-summary">
        <div className="codex-session-usage-summary__title">
          {t(`codex.sessionUsage.range.${range}`)}
          {status ? (
            <span
              className={`codex-session-usage-summary__status is-${status}`}
              role="status"
            >
              {status === 'scanning'
                ? t('codex.sessionUsage.summary.scanning', '扫描中')
                : t('codex.sessionUsage.summary.updating', '更新中')}
            </span>
          ) : null}
        </div>
        <div className="codex-session-usage-summary__metrics">
          {metrics.map(([label, value, isTotal, title]) => (
            <span key={label} className="codex-session-usage-summary__metric" data-total={isTotal} title={title}>
              <em>{label}</em>
              <strong className={trusted ? undefined : 'is-pending'}>{value}</strong>
            </span>
          ))}
        </div>
        <button
          type="button"
          className="btn btn-sm btn-secondary codex-session-usage-summary__detail"
          aria-label={t('codex.sessionUsage.summary.detail', '详情')}
          title={t('codex.sessionUsage.summary.detail', '详情')}
          onClick={onOpenDetail}
        >
          <ChartNoAxesCombined size={14} aria-hidden="true" />
          <span>{t('codex.sessionUsage.summary.detail', '详情')}</span>
        </button>
      </div>
    </div>
  );
}

export function CodexSessionUsagePanel({
  onBack,
  sessionNames,
}: {
  onBack?: () => void;
  sessionNames?: ReadonlyMap<string, string>;
} = {}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'zh-CN';
  const isZh = lang.toLowerCase().startsWith('zh');
  const range = normalizeCodexSessionUsageRange(useDurableUiSetting(CODEX_SESSION_USAGE_RANGE_STORAGE_KEY));
  const { day, visible } = useSessionUsageCalendar(range);
  const queryDay = range === 'all' ? null : day;
  const [instanceId, setInstanceId] = useState('');
  const [model, setModel] = useState('');
  const [project, setProject] = useState<string>();
  const [session, setSession] = useState<{ id: string; name: string }>();
  const [tab, setTab] = useState<UsageTab>('requests');
  const [sort, setSort] = useState<UsageSort>('totalTokens');
  const [snapshot, setSnapshot] = useState<UsageSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [rebuilding, setRebuilding] = useState(false);
  const [readError, setReadError] = useState('');
  const [scanError, setScanError] = useState('');
  const readVersion = useRef(0);
  const scanInProgress = useRef(false);
  const lastAutoSyncDay = useRef<number | null>(null);
  const mounted = useRef(false);

  const query = useMemo<CodexSessionUsageQuery>(() => ({
    ...buildUsageQuery(range, instanceId),
    model: model || undefined,
    projectKey: project,
    sessionId: session?.id,
    includeProjects: true,
  }), [instanceId, model, project, range, queryDay, session?.id]);
  const latestQuery = useRef(query);
  const latestReadQuery = useRef(query);

  const loadCached = useCallback(async (
    scope: CodexSessionUsageQuery,
    nextQuery = scope,
  ) => {
    const version = ++readVersion.current;
    latestReadQuery.current = nextQuery;
    setLoading(true);
    setReadError('');
    try {
      const nextReport = await codexInstanceService.querySessionUsage(nextQuery);
      if (version === readVersion.current) {
        setSnapshot({ scope, report: nextReport });
      }
    } catch (loadError) {
      if (version === readVersion.current) {
        setReadError(
          t('codex.sessionUsage.errors.loadFailed', {
            error: loadError instanceof Error ? loadError.message : String(loadError),
            defaultValue: '读取会话用量失败：{{error}}',
          }),
        );
      }
    } finally {
      if (version === readVersion.current) {
        setLoading(false);
      }
    }
  }, [t]);

  const runSync = useCallback(async (rebuild: boolean) => {
    if (!mounted.current || scanInProgress.current) return;
    scanInProgress.current = true;
    const initialQuery = latestQuery.current;
    const syncQuery = { ...initialQuery, ...buildUsageQuery(range, instanceId) };
    setSyncing(true);
    setRebuilding(rebuild);
    setScanError('');
    try {
      const result = await codexInstanceService.syncSessionUsage({
        rebuild,
        query: syncQuery,
      });
      if (!mounted.current) return;
      setScanError(result.errors[0] ?? '');
      const sameQuery = initialQuery === latestQuery.current;
      if (result.report && sameQuery) {
        // An older cache read may still be in flight.
        ++readVersion.current;
        latestReadQuery.current = syncQuery;
        setSnapshot({ scope: initialQuery, report: result.report });
        setReadError('');
        setLoading(false);
      } else {
        // Keep the query identity used for the current filters, even when refresh
        // moves its end timestamp forward.
        if (sameQuery) {
          await loadCached(initialQuery, syncQuery);
        } else {
          await loadCached(latestQuery.current);
        }
      }
    } catch (syncError) {
      if (mounted.current) {
        const detail = syncError instanceof Error ? syncError.message : String(syncError);
        const marker = 'SESSION_USAGE_REBUILD_INCOMPLETE';
        setScanError(
          rebuild && detail.startsWith(marker)
            ? t('codex.sessionUsage.errors.rebuildIncomplete') + detail.slice(marker.length)
            : t('codex.sessionUsage.errors.syncFailed', {
                error: detail,
                defaultValue: '扫描会话用量失败：{{error}}',
              }),
        );
      }
    } finally {
      scanInProgress.current = false;
      if (mounted.current) {
        setSyncing(false);
        setRebuilding(false);
      }
    }
  }, [instanceId, loadCached, range, t]);

  useEffect(() => {
    latestQuery.current = query;
    void loadCached(query);
    return () => { ++readVersion.current; };
  }, [loadCached, query]);

  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    // Wait for any active scan before starting the new day's incremental scan.
    if (syncing || scanInProgress.current || lastAutoSyncDay.current === day) return;
    const initialScan = lastAutoSyncDay.current === null;
    if (!visible && !initialScan) return;
    lastAutoSyncDay.current = day;
    if (initialScan || range !== 'all') void runSync(false);
  }, [day, range, runSync, syncing, visible]);

  useEffect(() => {
    let active = true;
    const subscription = listen('codex-session-usage-projects-updated', () => {
      if (active) void loadCached(latestQuery.current, latestReadQuery.current);
    });
    void subscription.catch(console.error);
    return () => {
      active = false;
      void subscription.then((unlisten) => unlisten(), () => {});
    };
  }, [loadCached]);

  const handleRebuild = useCallback(async () => {
    const confirmed = await confirmDialog(
      t(
        'codex.sessionUsage.rebuildConfirm.message',
        '将重新读取全部会话日志，扫描成功后再替换统计。官方配额和 API 服务日志不受影响。确认继续？',
      ),
      {
        title: t('codex.sessionUsage.rebuildConfirm.title', '重新扫描'),
        kind: 'warning',
      },
    );
    if (!confirmed) {
      return;
    }
    await runSync(true);
  }, [runSync, t]);

  const report = snapshot?.scope === query ? snapshot.report : null;
  const knownReport = snapshot?.report;
  const detailFromTimestamp = report?.fromTimestamp ?? query.fromTimestamp;
  const detailToTimestamp = report?.toTimestamp ?? query.toTimestamp;
  const detailQuery = useMemo<CodexSessionUsageQuery>(() => ({
    ...query,
    fromTimestamp: detailFromTimestamp,
    toTimestamp: detailToTimestamp,
  }), [query, detailFromTimestamp, detailToTimestamp]);
  const requestsRevision = report
    ? `${report.eventCount}:${report.totals.requestCount}:${report.totals.totalTokens}`
    : null;

  const rangeOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: 'today', label: t('codex.sessionUsage.range.today') },
      { value: '7d', label: t('codex.sessionUsage.range.7d', '近 7 天') },
      { value: '30d', label: t('codex.sessionUsage.range.30d', '近 30 天') },
      { value: 'month', label: t('codex.sessionUsage.range.month', '本月') },
      { value: 'all', label: t('codex.sessionUsage.range.all', '全部') },
    ],
    [t],
  );
  const instanceOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: '', label: t('codex.sessionUsage.instance.all', '全部实例') },
      ...(knownReport?.instances ?? []).map((instance) => ({
        value: instance.id,
        label: instance.name || instance.id,
      })),
    ],
    [knownReport?.instances, t],
  );

  const modelOptions = [
    { value: '', label: t(`${ANALYSIS}.allModels`) },
    ...(knownReport?.modelOptions ?? []).map(({ id, name }) => ({ value: id, label: name })),
  ];
  if (model && !modelOptions.some((option) => option.value === model)) {
    modelOptions.push({ value: model, label: model });
  }

  const projectOptions = [
    { value: '', label: t(`${ANALYSIS}.allProjects`) },
    ...(knownReport?.projectOptions ?? []).map(({ id, name }) => ({
      value: `project:${id}`, label: name || t(`${ANALYSIS}.unknownProject`),
    })),
  ];
  if (project !== undefined && !projectOptions.some((option) => option.value === `project:${project}`)) {
    projectOptions.push({ value: `project:${project}`, label: project || t(`${ANALYSIS}.unknownProject`) });
  }
  const sortOptions: SingleSelectOption[] = [
    { value: 'totalTokens', label: t('codex.sessionUsage.cards.total') },
    { value: 'requestCount', label: t('codex.sessionUsage.cards.requests') },
    { value: 'estimatedCostUsd', label: t(`${ANALYSIS}.referenceCost`) },
  ];
  const breakdown = {
    model: report?.byModel ?? [],
    instance: report?.byInstance ?? [],
    project: report?.byProject ?? [],
  };
  const sortedRows = tab === 'requests' ? [] : [...breakdown[tab]].sort((left, right) =>
    (right[sort] ?? -1) - (left[sort] ?? -1) || left.label.localeCompare(right.label, lang),
  );
  const selectBreakdown = (row: CodexSessionUsageBreakdownRow) => {
    if (tab === 'model') setModel(row.key);
    if (tab === 'instance') setInstanceId(row.key);
    if (tab === 'project') setProject(row.key);
    setTab('requests');
  };

  const totals = report?.totals;
  const referenceCost = getCompleteSessionUsageCost(report);
  const costText = referenceCost != null ? formatSessionUsageCostUsd(referenceCost) : undefined;
  const hasData = (totals?.requestCount ?? 0) > 0;

  const tokenTypeShareSegments = useMemo<UsageShareSegment[]>(() => {
    if (!totals || totals.totalTokens <= 0) return [];
    const cachedInput = Math.min(totals.cachedInputTokens, totals.inputTokens);
    const uncachedInput = Math.max(0, totals.inputTokens - cachedInput);
    const items = [
      {
        id: 'cached',
        label: t('codex.sessionUsage.cards.cached'),
        value: cachedInput,
      },
      {
        id: 'input',
        label: t('usageEditorial.uncachedInput', 'Uncached Input'),
        value: uncachedInput,
      },
      {
        id: 'output',
        label: t('codex.sessionUsage.cards.output'),
        value: totals.outputTokens,
      },
    ];
    return items
      .filter((item) => item.value > 0)
      .map((item, idx) => ({
        id: item.id,
        label: item.label,
        value: item.value,
        color: usageGrayscaleTone(idx),
      }));
  }, [t, totals]);

  const modelShareSegments = useMemo<UsageShareSegment[]>(() => {
    const models = [...(report?.byModel ?? [])].sort((a, b) => b.totalTokens - a.totalTokens);
    if (models.length === 0) return [];
    const top = models.slice(0, 4);
    const rest = models.slice(4).reduce((sum, row) => sum + row.totalTokens, 0);
    const segments: UsageShareSegment[] = top
      .filter((row) => row.totalTokens > 0)
      .map((row, idx) => ({
        id: row.key,
        label: row.label,
        value: row.totalTokens,
        color: usageGrayscaleTone(idx),
      }));
    if (rest > 0) {
      segments.push({
        id: '__other__',
        label: t('usageEditorial.other', 'Other'),
        value: rest,
        color: usageGrayscaleTone(segments.length),
      });
    }
    return segments;
  }, [report?.byModel, t]);
  const lastSyncedLabel = formatRelativeSyncTime(report?.lastSyncedAt, isZh);
  const error = scanError || readError;
  const isTodayRange = range === 'today';
  const sessionTrend = useMemo<UsageTrendPoint[]>(() => {
    if (isTodayRange) {
      const hourRows = report?.byHour ?? [];
      const hourMap = new Map<number, CodexSessionUsageBreakdownRow>();
      for (const row of hourRows) {
        const bucketSec = Number(row.key);
        if (Number.isFinite(bucketSec) && bucketSec > 0) {
          hourMap.set(bucketSec * 1000, row);
        }
      }
      const startSec = report?.fromTimestamp ?? query.fromTimestamp;
      const endSec = report?.toTimestamp ?? query.toTimestamp;
      if (startSec != null && endSec != null && endSec >= startSec) {
        const firstHourMs = Math.floor(startSec / 3600) * 3600 * 1000;
        const lastHourMs = Math.max(
          firstHourMs,
          Math.floor(endSec / 3600) * 3600 * 1000,
          ...Array.from(hourMap.keys()),
        );
        const points: UsageTrendPoint[] = [];
        for (let bucketMs = firstHourMs; bucketMs <= lastHourMs && points.length < 48; bucketMs += 3_600_000) {
          const row = hourMap.get(bucketMs);
          points.push({
            bucketStart: bucketMs,
            usage: {
              totalTokens: row?.totalTokens ?? 0,
              inputTokens: row?.inputTokens ?? 0,
              outputTokens: row?.outputTokens ?? 0,
              requestCount: row?.requestCount ?? 0,
              estimatedCostUsd: row?.estimatedCostUsd ?? 0,
            },
          });
        }
        if (points.length > 0) {
          return points;
        }
      }
      if (hourMap.size > 0) {
        return Array.from(hourMap.entries())
          .map(([bucketStart, row]) => ({
            bucketStart,
            usage: {
              totalTokens: row.totalTokens,
              inputTokens: row.inputTokens,
              outputTokens: row.outputTokens,
              requestCount: row.requestCount,
              estimatedCostUsd: row.estimatedCostUsd ?? 0,
            },
          }))
          .sort((left, right) => left.bucketStart - right.bucketStart);
      }
    }
    return (report?.byDay ?? [])
      .map((row) => ({
        bucketStart: new Date(`${row.key}T00:00:00`).getTime(),
        usage: {
          totalTokens: row.totalTokens,
          inputTokens: row.inputTokens,
          outputTokens: row.outputTokens,
          requestCount: row.requestCount,
          estimatedCostUsd: row.estimatedCostUsd ?? 0,
        },
      }))
      .filter((point) => Number.isFinite(point.bucketStart))
      .sort((left, right) => left.bucketStart - right.bucketStart);
  }, [isTodayRange, query.fromTimestamp, query.toTimestamp, report?.byDay, report?.byHour, report?.fromTimestamp, report?.toTimestamp]);

  return (
    <div className="codex-session-usage">
      <div className="codex-session-usage__intro">
        <div>
          <h3>{t('codex.sessionUsage.title', '会话用量')}</h3>
          <p>{t('codex.sessionUsage.desc', '从本机 Codex 会话日志汇总真实 Token 用量，不依赖官方配额或 API 服务请求日志。')}</p>
        </div>
        {onBack ? (
          <button
            type="button"
            className="btn btn-secondary"
            onClick={onBack}
          >
            {t('codex.sessionUsage.summary.back', '返回')}
          </button>
        ) : null}
      </div>

      <div className="codex-session-usage__toolbar">
        <label className="codex-session-usage__field">
          <span>{t('codex.sessionUsage.range.label', '时间范围')}</span>
          <SingleSelectDropdown variant="compact"
            value={range}
            options={rangeOptions}
            onChange={(value) => {
              const nextRange = normalizeCodexSessionUsageRange(value);
              previewDurableUiSetting(CODEX_SESSION_USAGE_RANGE_STORAGE_KEY, nextRange);
            }}
            ariaLabel={t('codex.sessionUsage.range.label', '时间范围')}
            menuWidth={140}
            menuMaxHeight={220}
          />
        </label>
        <label className="codex-session-usage__field">
          <span>{t('codex.sessionUsage.instance.label', '实例')}</span>
          <SingleSelectDropdown variant="compact"
            value={instanceId}
            options={instanceOptions}
            onChange={setInstanceId}
            ariaLabel={t('codex.sessionUsage.instance.label', '实例')}
            menuWidth={200}
            menuMaxHeight={260}
          />
        </label>
        <div className="codex-session-usage__field">
          <span>{t('codex.sessionUsage.tables.modelName')}</span>
          <SingleSelectDropdown variant="compact" value={model} options={modelOptions} onChange={setModel}
            ariaLabel={t('codex.sessionUsage.tables.modelName')}
            search={{ label: t('common.search'), emptyLabel: t(`${ANALYSIS}.noResults`) }}
          />
        </div>
        <div className="codex-session-usage__field">
          <span>{t(`${ANALYSIS}.project`)}</span>
          <SingleSelectDropdown variant="compact" value={project === undefined ? '' : `project:${project}`}
            options={projectOptions} onChange={(value) => setProject(value ? value.slice('project:'.length) : undefined)}
            ariaLabel={t(`${ANALYSIS}.project`)}
            search={{ label: t('common.search'), emptyLabel: t(`${ANALYSIS}.noResults`) }}
          />
        </div>
        <div className="codex-session-usage__actions">
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => void runSync(false)}
            disabled={syncing}
          >
            <RefreshCw size={14} className={syncing && !rebuilding ? 'spin' : undefined} />
            {t('codex.sessionUsage.actions.refresh', '刷新')}
          </button>
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => void handleRebuild()}
            disabled={syncing}
          >
            <RotateCcw size={14} className={rebuilding ? 'spin' : undefined} />
            {t('codex.sessionUsage.actions.rebuild', '重新扫描')}
          </button>
        </div>
      </div>

      <div className="codex-session-usage__status" role="status">
        {syncing
          ? t('codex.sessionUsage.status.scanning', '正在扫描会话日志…')
          : hasData || lastSyncedLabel
            ? t('codex.sessionUsage.status.ready', {
                files: report?.filesTracked ?? 0,
                requests: report?.eventCount ?? 0,
                defaultValue: '已扫描 {{files}} 个文件，累计 {{requests}} 次请求',
              })
            : t('codex.sessionUsage.status.idle', '尚未扫描')}
        {lastSyncedLabel ? (
          <span>
            {t('codex.sessionUsage.status.lastSynced', {
              time: lastSyncedLabel,
              defaultValue: '上次同步 {{time}}',
            })}
          </span>
        ) : null}
        {(report?.deferredFiles ?? 0) > 0 ? (
          <span>
            {t('codex.sessionUsage.status.deferred', {
              count: report?.deferredFiles ?? 0,
              defaultValue: '{{count}} 个分叉会话待父会话就绪',
            })}
          </span>
        ) : null}
        {(report?.lastErrorCount ?? 0) > 0 ? (
          <span>
            {t('codex.sessionUsage.status.errors', {
              count: report?.lastErrorCount ?? 0,
              defaultValue: '{{count}} 个文件解析失败',
            })}
          </span>
        ) : null}
      </div>

      {error ? <div className="codex-session-usage__error">{error}</div> : null}

      {session && (
        <button type="button" className="btn btn-secondary codex-session-usage__session-filter"
          title={session.name} onClick={() => setSession(undefined)}
          aria-label={t(`${ANALYSIS}.clearSession`)}>
          <span>{session.name}</span><X size={14} aria-hidden="true" />
        </button>
      )}

      <section className="codex-session-usage__overview" aria-label={t(`${ANALYSIS}.localUsage`)} aria-busy={loading}>
        <div className="codex-session-usage__overview-header">
          <h4>{t(`${ANALYSIS}.localUsage`)}</h4>
          <span>{t(`${ANALYSIS}.selectedScope`)}</span>
        </div>
        <dl className="codex-session-usage__metrics">
          <div>
            <dt>{t('codex.sessionUsage.cards.total')}</dt>
            <dd>{totals ? <TokenAmount value={totals.totalTokens} lang={lang} compactDecimals={2} /> : '—'}</dd>
          </div>
          <div>
            <dt>{t('codex.sessionUsage.cards.requests')}</dt>
            <dd>{totals ? formatSessionUsageCount(totals.requestCount) : '—'}</dd>
          </div>
          <div>
            <dt>{t(`${ANALYSIS}.referenceCost`)}</dt>
            <dd title={t(totals && costText == null ? resolveUnpricedSessionUsageTitleKey(report) : `${ANALYSIS}.costHelp`)}>
              {costText ?? '—'}
            </dd>
          </div>
          {([
            ['codex.sessionUsage.cards.input', totals?.inputTokens],
            ['codex.sessionUsage.cards.cached', totals?.cachedInputTokens],
            ['codex.sessionUsage.cards.output', totals?.outputTokens],
          ] as const).map(([label, value]) => (
            <div key={label}>
              <dt title={t(label)}>{t(label)}</dt>
              <dd>{value != null ? <TokenAmount value={value} lang={lang} /> : '—'}</dd>
            </div>
          ))}
        </dl>
        {tokenTypeShareSegments.length > 0 || modelShareSegments.length > 0 ? (
          <div className="codex-session-usage__share-wrap">
            <div className="usage-editorial-shares">
              {tokenTypeShareSegments.length > 0 ? (
                <UsageShareBar
                  title={t('usageEditorial.tokensByType', 'Tokens by Type')}
                  segments={tokenTypeShareSegments}
                  formatValue={(value) => formatSessionUsageTokensShort(value, lang, 1)}
                />
              ) : null}
              {modelShareSegments.length > 0 ? (
                <UsageShareBar
                  title={t('codex.sessionUsage.tables.modelName')}
                  aside={costText}
                  segments={modelShareSegments}
                  formatValue={(value) => formatSessionUsageTokensShort(value, lang, 1)}
                />
              ) : null}
            </div>
          </div>
        ) : null}
      </section>

      <CodexProfileUsageTotal lang={lang} />

      {report && hasData && (
        <CodexUsageTrend
          points={sessionTrend}
          metrics={['totalTokens', 'requestCount']}
          hourly={isTodayRange}
          title={t('codex.sessionUsage.title')}
          emptyLabel={t('codex.sessionUsage.empty.title')}
          labels={{
            totalTokens: t('codex.sessionUsage.cards.total'),
            requestCount: t('codex.sessionUsage.cards.requests'),
          }}
        />
      )}

      <section className="codex-session-usage__analysis" aria-busy={loading}>
        <div className="codex-session-usage__analysis-header">
          <div className="codex-session-usage__tabs" role="group" aria-label={t('codex.sessionUsage.title')}>
            {(['requests', 'model', 'instance', 'project'] as const).map((item) => (
              <button key={item} type="button" className="btn codex-session-usage__tab"
                aria-pressed={tab === item} onClick={() => setTab(item)}>
                {t(item === 'model' ? 'codex.sessionUsage.tables.modelName'
                  : item === 'instance' ? 'codex.sessionUsage.tables.instanceName'
                    : `${ANALYSIS}.${item}`)}
              </button>
            ))}
          </div>
          {tab !== 'requests' && (
            <SingleSelectDropdown variant="compact" value={sort} options={sortOptions}
              ariaLabel={t(`${ANALYSIS}.sort`)} onChange={(value) => setSort(value as UsageSort)} />
          )}
        </div>
        {report?.projectsPending && (
          <p className="codex-session-usage__index-status" role="status">{t(`${ANALYSIS}.indexingProjects`)}</p>
        )}
        {tab === 'requests' ? (
          <CodexSessionUsageRequests key={JSON.stringify(query)} query={detailQuery} revision={requestsRevision}
            skip={loading && !report}
            lang={lang} sessionNames={sessionNames}
            onSelectSession={(id, name) => setSession({ id, name })} />
        ) : (
          <UsageBreakdownTable
            rows={tab === 'project' ? sortedRows.map((row) => ({
              ...row, label: usageProjectLabel(row.label) || t(`${ANALYSIS}.unknownProject`),
            })) : sortedRows}
            keyLabel={t(tab === 'model' ? 'codex.sessionUsage.tables.modelName'
              : tab === 'instance' ? 'codex.sessionUsage.tables.instanceName' : `${ANALYSIS}.project`)}
            emptyLabel={t(loading ? 'common.loading' : `${ANALYSIS}.noResults`)}
            showEstimatedCost
            lang={lang}
            onSelect={selectBreakdown}
          />
        )}
      </section>

      {report?.byDay.length ? (
        <details className="codex-session-usage__daily">
          <summary>{t('codex.sessionUsage.tables.day')}</summary>
          <UsageBreakdownTable
            rows={report.byDay}
            showEstimatedCost
            keyLabel={t('codex.sessionUsage.tables.dayName')}
            emptyLabel={t(`${ANALYSIS}.noResults`)}
            lang={lang}
          />
          {report.byDay.some((row) => row.estimatedCostUsd == null) && (
            <p className="codex-session-usage__index-status">{t('codex.sessionUsage.costUnavailable')}</p>
          )}
        </details>
      ) : null}
    </div>
  );
}
