import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import '../styles/pages/antigravity-token-usage.css';
import { useCallback, useEffect, useId, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import {
  confirm as confirmDialog,
  open as openDialog,
} from '@tauri-apps/plugin-dialog';
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronLeft,
  ChevronRight,
  Database,
  FolderOpen,
  GitBranch,
  ListFilter,
  RefreshCw,
  RotateCcw,
  Search,
  X,
} from 'lucide-react';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useLocalCalendarRollover } from '../hooks/useLocalCalendarRollover';
import { ResultSegments } from '../components/workspace/features/ResultSegments';
import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import {
  SingleSelectDropdown,
  type SingleSelectOption,
} from '../components/SingleSelectDropdown';
import { AntigravityUsageOverview } from '../components/antigravity/AntigravityUsageOverview';
import { SettingsStorageDialog } from '../components/SettingsStorageDialog';
import { ModalErrorMessage } from '../components/ModalErrorMessage';
import { useDurableUiSetting } from '../hooks/useDurableUiSetting';
import { maskSensitiveValue } from '../utils/privacy';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../presentation/platformPlanBadge';
import { AntigravityUsageActivity } from '../components/antigravity/AntigravityUsageActivity';
import { AntigravityQuotaCalibration } from '../components/antigravity/AntigravityQuotaCalibration';
import {
  AntigravityActivityHeatmap,
  formatUsdShort,
} from '../components/antigravity/AntigravityActivityHeatmap';
import {
  UsageShareBar,
  type UsageShareSegment,
} from '../components/usage/UsageShareBar';
import '../components/usage/usageEditorial.css';
import {
  getAntigravityConversationTokenDetail,
  hasRecentAntigravityTokenSync,
  normalizeAntigravityUsageRange,
  peekCachedAntigravityTokenUsage,
  queryAntigravityTokenUsage,
  setAntigravityRehydrateEnabled,
  setAntigravityTokenUsageDataDir,
  syncAntigravityTokenUsage,
  useAntigravityUsageRange,
} from '../services/antigravityTokenUsageService';
import type {
  ConversationDetail,
  ConversationKind,
  ConversationSortField,
  DashboardBundleResponse,
  DashboardQueryRequest,
  SortDirection,
  TimeGranularity,
} from '../types/antigravityTokenUsage';
import type { Page } from '../types/navigation';
import { buildAntigravityConversationContext } from '../utils/antigravityConversationContext';
import { formatAntigravityCacheHitRate } from '../utils/antigravityUsageMetrics';
import {
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../utils/codexSessionUsageFormat';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
} from '../utils/mainWindowContentVisibility';

const MODEL_SHARE_COLORS = ['var(--primary)', 'var(--accent)', 'var(--text-purple)', 'var(--warning)'];
const OTHER_MODEL_COLOR = 'var(--text-secondary)';

function TokenAmount({
  value,
  lang,
  compactDecimals = 1,
  title,
}: {
  value: number;
  lang: string;
  compactDecimals?: 1 | 2;
  title?: string;
}) {
  const compact = formatSessionUsageTokensShort(value, lang, compactDecimals);
  return (
    <strong className="ag-token-amount" title={title ?? formatSessionUsageCount(value)}>
      {compact}
    </strong>
  );
}

function formatDateTimeShort(iso: string | null | undefined, lang: string): string {
  if (!iso) return '—';
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return iso;
  return parsed.toLocaleString(lang, {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function KindBadge({ kind }: { kind: ConversationKind }) {
  const { t } = useTranslation();
  const label =
    kind === 'swarm'
      ? t('antigravityTokenUsage.kinds.swarm', 'Swarm')
      : kind === 'subagent'
        ? t('antigravityTokenUsage.kinds.subagent', 'Subagent')
        : t('antigravityTokenUsage.kinds.main', 'Main');
  return <span className={`ag-kind-badge is-${kind}`}>{label}</span>;
}

function toLocalYmd(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

type UsageSection = 'summary' | 'sessions' | 'models' | 'workspaces' | 'kinds' | 'activity' | 'calibration';

export function AntigravityTokenUsagePage({
  onNavigate,
}: {
  onNavigate?: (page: Page) => void;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';

  const [range, setRange] = useAntigravityUsageRange();
  const [useCustomRange, setUseCustomRange] = useState<boolean>(false);
  const [customFrom, setCustomFrom] = useState<string>(() =>
    toLocalYmd(new Date(Date.now() - 6 * 86_400_000)),
  );
  const [customTo, setCustomTo] = useState<string>(() => toLocalYmd(new Date()));
  const [granularity, setGranularity] = useState<TimeGranularity>('day');
  const [kindFilter, setKindFilter] = useState<string>('');
  const [modelFilter, setModelFilter] = useState<string>('');
  const [workspaceFilter, setWorkspaceFilter] = useState<string>('');
  const [sourceFilter, setSourceFilter] = useState('');
  const [accountFilter, setAccountFilter] = useState<string>('');
  const [usagePage, setUsagePage] = useState(1);
  const [searchInput, setSearchInput] = useState<string>('');
  const [debouncedSearch, setDebouncedSearch] = useState<string>('');
  const [sortField, setSortField] =
    useState<ConversationSortField>('lastModifiedTime');
  const [sortOrder, setSortOrder] = useState<SortDirection>('desc');
  const [page, setPage] = useState<number>(1);
  const pageSize = 20;

  const initialCachedBundle = useMemo(
    () =>
      peekCachedAntigravityTokenUsage({
        preset: range,
        granularity: range === 'today' ? 'hour' : 'day',
        kind: '',
        model: '',
        workspace: '',
        search: '',
        sort: 'lastModifiedTime',
        order: 'desc',
        page: 1,
        pageSize,
        usagePage: 1,
      }),
    // Only evaluate once for initial state hydration.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  const [bundle, setBundle] = useState<DashboardBundleResponse | null>(
    () => initialCachedBundle,
  );
  const [loading, setLoading] = useState<boolean>(
    () => initialCachedBundle === null,
  );
  const [syncing, setSyncing] = useState<boolean>(false);
  const [rebuilding, setRebuilding] = useState<boolean>(false);
  const [error, setError] = useState<string>('');

  const [selectedConvId, setSelectedConvId] = useState<string | null>(null);
  const [convDetail, setConvDetail] = useState<ConversationDetail | null>(null);
  const [convDetailLoading, setConvDetailLoading] = useState<boolean>(false);
  const [convDetailError, setConvDetailError] = useState<string>('');
  const contextAnalysis = useMemo(
    () => convDetail && buildAntigravityConversationContext(
      convDetail.turns,
      convDetail.audit?.compactionSteps,
      convDetail.audit?.compactionCount,
    ),
    [convDetail],
  );
  const largestContextGrowth = contextAnalysis?.largestGrowth;
  const signedTokens = useMemo(
    () => new Intl.NumberFormat(lang, { signDisplay: 'exceptZero' }),
    [lang],
  );
  const [selectedHeatmapDate, setSelectedHeatmapDate] = useState<string | null>(
    null,
  );
  const [rehydrateBusy, setRehydrateBusy] = useState<boolean>(false);
  const [sourcesOpen, setSourcesOpen] = useState(false);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filtersId = useId();
  const privateMode = useDurableUiSetting('agtools.privacy_mode_enabled') === '1';
  const [usageSection, setUsageSection] = useState<UsageSection>('summary');
  const windowVisible = useSyncExternalStore(
    subscribeMainWindowContentVisibility,
    isMainWindowContentVisible,
  );
  // Relative date ranges and the annual heatmap follow the local calendar.
  const observedDay = useLocalCalendarRollover(windowVisible && usageSection !== 'calibration');

  const queryVersionRef = useRef(0);
  const syncVersionRef = useRef(0);
  const latestQueryRef = useRef<DashboardQueryRequest | null>(null);
  const detailReqRef = useRef(0);
  const detailDialogRef = useRef<HTMLDivElement>(null);
  const hourly =
    selectedHeatmapDate !== null ||
    (!useCustomRange && range === 'today') ||
    (useCustomRange && Boolean(customFrom) && customFrom === customTo);

  const resetUsagePages = useCallback(() => {
    setPage(1);
    setUsagePage(1);
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchInput.trim());
      resetUsagePages();
    }, 240);
    return () => window.clearTimeout(timer);
  }, [resetUsagePages, searchInput]);

  const queryPayload = useMemo<DashboardQueryRequest>(
    () => ({
      preset: selectedHeatmapDate || useCustomRange ? 'custom' : range,
      from: selectedHeatmapDate ?? (useCustomRange ? customFrom || undefined : undefined),
      to: selectedHeatmapDate ?? (useCustomRange ? customTo || undefined : undefined),
      granularity: hourly ? 'hour' : granularity,
      kind: kindFilter,
      model: modelFilter,
      workspace: workspaceFilter,
      source: sourceFilter,
      accountId: accountFilter || undefined,
      search: debouncedSearch,
      sort: sortField,
      order: sortOrder,
      page,
      pageSize,
      usagePage,
    }),
    [
      accountFilter,
      customFrom,
      customTo,
      debouncedSearch,
      granularity,
      hourly,
      kindFilter,
      modelFilter,
      page,
      range,
      selectedHeatmapDate,
      sortField,
      sortOrder,
      sourceFilter,
      usagePage,
      useCustomRange,
      workspaceFilter,
    ],
  );
  latestQueryRef.current = queryPayload;

  const loadQuery = useCallback(
    async (nextQuery: DashboardQueryRequest) => {
      const qVer = ++queryVersionRef.current;
      const memHit = peekCachedAntigravityTokenUsage(nextQuery);
      if (memHit) {
        setBundle(memHit);
        setLoading(false);
      } else {
        setLoading(true);
      }
      setError('');
      try {
        const res = await queryAntigravityTokenUsage(nextQuery);
        if (qVer === queryVersionRef.current) {
          setBundle(res);
        }
      } catch (err) {
        if (qVer === queryVersionRef.current) {
          setError(
            t('antigravityTokenUsage.errors.loadFailed', {
              error: err instanceof Error ? err.message : String(err),
              defaultValue: 'Failed to load token usage: {{error}}',
            }),
          );
        }
      } finally {
        if (qVer === queryVersionRef.current) {
          setLoading(false);
        }
      }
    },
    [t],
  );

  const runSync = useCallback(
    async (rebuild: boolean) => {
      const sVer = ++syncVersionRef.current;
      const qAtStart = latestQueryRef.current ?? queryPayload;
      const qVerAtStart = queryVersionRef.current;
      setSyncing(true);
      if (rebuild) setRebuilding(true);
      setError('');
      try {
        const res = await syncAntigravityTokenUsage(rebuild, qAtStart);
        if (sVer !== syncVersionRef.current) {
          return;
        }
        if (queryVersionRef.current === qVerAtStart) {
          // Supersede any pending read of the pre-scan snapshot.
          queryVersionRef.current++;
          setError('');
          setBundle(res);
          setLoading(false);
        } else if (latestQueryRef.current) {
          void loadQuery(latestQueryRef.current);
        }
      } catch (err) {
        if (sVer === syncVersionRef.current) {
          setError(
            t('antigravityTokenUsage.errors.syncFailed', {
              error: err instanceof Error ? err.message : String(err),
              defaultValue: 'Failed to scan token usage: {{error}}',
            }),
          );
        }
      } finally {
        if (sVer === syncVersionRef.current) {
          setSyncing(false);
          setRebuilding(false);
        }
      }
    },
    [loadQuery, queryPayload, t],
  );

  useEffect(() => {
    void loadQuery(queryPayload);
  }, [loadQuery, queryPayload, observedDay]);

  useEffect(() => {
    if (!hasRecentAntigravityTokenSync(4_000)) {
      void runSync(false);
    }
    // Only trigger background incremental sync on initial page mount if not already freshly synced.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const runSourceAction = (action: () => Promise<void>) => {
    setError('');
    // The native picker and confirmation can fail before the scan itself starts.
    void action().catch(reason => setError(reason instanceof Error ? reason.message : String(reason)));
  };

  const handleRebuild = useCallback(async () => {
    const confirmed = await confirmDialog(
      t(
        'antigravityTokenUsage.rebuildConfirm.message',
        'Rescan all Antigravity sessions in read-only mode? If a folder cannot be read, previous totals are kept.',
      ),
      {
        title: t(
          'antigravityTokenUsage.rebuildConfirm.title',
          'Full Rescan',
        ),
        kind: 'warning',
      },
    );
    if (!confirmed) return;
    await runSync(true);
  }, [runSync, t]);

  const changeDataDir = useCallback(
    async (customDir: string | null, retainDeleted?: boolean) => {
      if (retainDeleted === false && !(await confirmDialog(
        t('antigravityTokenUsage.dataDir.clearDeleted'),
        { kind: 'warning' },
      ))) return;
      const query = latestQueryRef.current ?? queryPayload;
      const sVer = ++syncVersionRef.current;
      setSyncing(true);
      setError('');
      try {
        const res = await setAntigravityTokenUsageDataDir(customDir, {
          ...query,
          page: 1,
          usagePage: 1,
        }, retainDeleted);
        if (sVer !== syncVersionRef.current) return;
        const currentQuery = latestQueryRef.current ?? queryPayload;
        // A read started during the scan may still use the previous folder.
        queryVersionRef.current++;
        resetUsagePages();
        // The catalog covers the whole folder, even when the old filters match no rows.
        const { catalog, scan } = res.summary;
        const { model, workspace, source } = currentQuery;
        const missingModel = model && !catalog.models.some((item) => item.modelId === model);
        const missingWorkspace = workspace
          && !catalog.workspaces.some((item) => item.workspaceKey === workspace);
        const missingInstance = source && source !== 'main' && source !== 'cli'
          && !scan.instanceDataDirs?.includes(source);
        if (missingModel) setModelFilter('');
        if (missingWorkspace) setWorkspaceFilter('');
        if (missingInstance) setSourceFilter('');
        // A reset schedules a fresh read through the queryPayload effect.
        const filtersReset = Boolean(missingModel || missingWorkspace || missingInstance);
        if (currentQuery === query || filtersReset) {
          // Keep directory controls available even if the fresh read fails.
          setBundle(res);
          setLoading(filtersReset);
        } else if (currentQuery.page === 1 && currentQuery.usagePage === 1) {
          void loadQuery(currentQuery);
        }
      } catch (err) {
        if (sVer === syncVersionRef.current) {
          setError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        if (sVer === syncVersionRef.current) {
          setSyncing(false);
        }
      }
    },
    [loadQuery, queryPayload, resetUsagePages],
  );

  const handleChooseDataDir = useCallback(async () => {
    const picked = await openDialog({
      directory: true,
      multiple: false,
      defaultPath: bundle?.settings.effectiveDataDir || undefined,
    });
    if (!picked || typeof picked !== 'string') return;
    await changeDataDir(picked);
  }, [bundle?.settings.effectiveDataDir, changeDataDir]);

  const handleToggleRehydrate = useCallback(async () => {
    if (!bundle?.settings) return;
    const nextEnabled = !(bundle.settings.rehydrate?.enabled ?? false);
    setRehydrateBusy(true);
    setError('');
    try {
      const nextStatus = await setAntigravityRehydrateEnabled(nextEnabled);
      setBundle((prev) =>
        prev
          ? {
              ...prev,
              settings: {
                ...prev.settings,
                rehydrate: nextStatus,
              },
            }
          : prev,
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRehydrateBusy(false);
    }
  }, [bundle?.settings]);

  const openConversationDetail = useCallback(async (conversationId: string) => {
    const seq = ++detailReqRef.current;
    setSelectedConvId(conversationId);
    setConvDetail(null);
    setConvDetailError('');
    setConvDetailLoading(true);
    try {
      const res = await getAntigravityConversationTokenDetail(conversationId);
      if (seq === detailReqRef.current) {
        setConvDetail(res.conversation);
      }
    } catch (err) {
      if (seq === detailReqRef.current) {
        setConvDetailError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (seq === detailReqRef.current) {
        setConvDetailLoading(false);
      }
    }
  }, []);

  const closeConversationDetail = useCallback(() => {
    detailReqRef.current += 1;
    setSelectedConvId(null);
    setConvDetail(null);
    setConvDetailError('');
    setConvDetailLoading(false);
  }, []);

  useModalFocusTrap(detailDialogRef, Boolean(selectedConvId));
  useEscCloseTopmost(Boolean(selectedConvId), closeConversationDetail, detailDialogRef);

  const handleSortColumn = useCallback(
    (field: ConversationSortField) => {
      setPage(1);
      if (sortField === field) {
        setSortOrder((prev) => (prev === 'desc' ? 'asc' : 'desc'));
      } else {
        setSortField(field);
        setSortOrder('desc');
      }
    },
    [sortField],
  );

  const rangeOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: 'today', label: t('antigravityTokenUsage.range.today', 'Today') },
      { value: '7d', label: t('antigravityTokenUsage.range.7d', 'Last 7 Days') },
      { value: '30d', label: t('antigravityTokenUsage.range.30d', 'Last 30 Days') },
      { value: 'month', label: t('antigravityTokenUsage.range.month', 'This Month') },
      { value: 'all', label: t('antigravityTokenUsage.range.all', 'All Time') },
      { value: 'custom', label: t('antigravityTokenUsage.range.custom', 'Custom Range') },
    ],
    [t],
  );

  const granularityOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: 'day', label: t('antigravityTokenUsage.granularity.day', 'Daily') },
      { value: 'week', label: t('antigravityTokenUsage.granularity.week', 'Weekly') },
      { value: 'month', label: t('antigravityTokenUsage.granularity.month', 'Monthly') },
    ],
    [t],
  );

  const kindOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: '', label: t('antigravityTokenUsage.kinds.all', 'All Types') },
      { value: 'main', label: t('antigravityTokenUsage.kinds.main', 'Main') },
      { value: 'swarm', label: t('antigravityTokenUsage.kinds.swarm', 'Swarm') },
      { value: 'subagent', label: t('antigravityTokenUsage.kinds.subagent', 'Subagent') },
    ],
    [t],
  );

  const modelOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: '', label: t('antigravityTokenUsage.filters.allModels', 'All Models') },
      ...(bundle?.summary.catalog.models ?? []).map((item) => ({
        value: item.modelId,
        label: `${item.modelDisplayName} (${item.count})`,
      })),
    ],
    [bundle?.summary.catalog.models, t],
  );

  const workspaceOptions = useMemo<SingleSelectOption[]>(
    () => [
      {
        value: '',
        label: t('antigravityTokenUsage.filters.allWorkspaces', 'All Workspaces'),
      },
      ...(bundle?.summary.catalog.workspaces ?? []).map((item) => ({
        value: item.workspaceKey,
        label: `${item.workspaceName} (${item.count})`,
      })),
    ],
    [bundle?.summary.catalog.workspaces, t],
  );

  const accountOptions = useMemo<SingleSelectOption[]>(() => {
    const base: SingleSelectOption[] = [
      {
        value: '',
        label: t('antigravityTokenUsage.filters.allAccounts', 'All Accounts'),
      },
    ];
    for (const acc of bundle?.summary.catalog.accounts ?? []) {
      const badge = getPlatformPlanBadge('antigravity', {
        quota: { subscription_tier: acc.subscriptionTier ?? undefined },
      }, t);
      const label = maskSensitiveValue(acc.email, privateMode);
      base.push({
        value: acc.accountId, label, title: label,
        badge: <span className={platformPlanBadgeClasses('antigravity', badge.className)} title={badge.title}>
          {badge.label}
        </span>,
      });
    }
    return base;
  }, [bundle?.summary.catalog.accounts, t, privateMode]);

  const summary = bundle?.summary;
  const instanceDataDirs = summary?.scan.instanceDataDirs;
  const sourceLabels = useMemo(() => new Map([
    ['main', t('antigravityTokenUsage.activity.main', 'Primary desktop')],
    ...(instanceDataDirs ?? []).map((path, index): [string, string] => [
      path,
      t('antigravityTokenUsage.activity.secondary', {
        number: index + 1,
        defaultValue: 'Secondary desktop {{number}}',
      }),
    ]),
    ['cli', 'Antigravity CLI'],
  ]), [instanceDataDirs, t]);
  const sourceOptions: SingleSelectOption[] = [
    { value: '', label: t('antigravityTokenUsage.activity.allSources', 'All sources') },
    ...Array.from(sourceLabels, ([value, label]) => ({ value, label })),
  ];
  const dropdownSearch = { label: t('common.search'), emptyLabel: t('workspaceUi.noMatches') };
  const filters = [
    { label: t('antigravityTokenUsage.filters.kindLabel'), value: kindFilter, options: kindOptions, change: setKindFilter },
    { label: t('antigravityTokenUsage.filters.modelLabel'), value: modelFilter, options: modelOptions, change: setModelFilter },
    { label: t('antigravityTokenUsage.filters.workspaceLabel'), value: workspaceFilter, options: workspaceOptions, change: setWorkspaceFilter },
    { label: t('antigravityTokenUsage.activity.source'), value: sourceFilter, options: sourceOptions, change: setSourceFilter },
  ];
  const activeFilters = filters.filter(filter => filter.value);
  const kpi = summary?.kpi;
  const conversations = bundle?.conversations;
  const settings = bundle?.settings;
  const hasAnyData =
    (kpi?.totalConversations ?? 0) > 0 || (kpi?.totalTurns ?? 0) > 0;
  const showHeatmap =
    hasAnyData || selectedHeatmapDate !== null || (summary?.heatmap?.length ?? 0) > 0;

  const kindCount = summary?.byKind?.length ?? 0;
  const section = usageSection === 'kinds' && !kindCount ? 'summary' : usageSection;
  const showSummary = section === 'summary';

  const modelShareSegments = useMemo<UsageShareSegment[]>(() => {
    const models = summary?.byModel ?? [];
    if (models.length === 0) return [];
    const top = models.slice(0, MODEL_SHARE_COLORS.length);
    const restTokens = models
      .slice(top.length)
      .reduce((acc, row) => acc + row.exact.totalTokens, 0);
    const segments: UsageShareSegment[] = top
      .map((row, idx) => ({
        id: row.modelId,
        label: row.modelDisplayName,
        value: row.exact.totalTokens,
        color: MODEL_SHARE_COLORS[idx],
      }))
      .filter((segment) => segment.value > 0);
    if (restTokens > 0) {
      segments.push({
        id: '__other__',
        label: t('usageEditorial.other', 'Other'),
        value: restTokens,
        color: OTHER_MODEL_COLOR,
      });
    }
    return segments;
  }, [summary?.byModel, t]);

  const renderSortIcon = (field: ConversationSortField) => {
    if (sortField !== field) return null;
    return sortOrder === 'desc' ? (
      <ArrowDown size={12} />
    ) : (
      <ArrowUp size={12} />
    );
  };

  return (
    <main className="main-content accounts-page">
      <OverviewTabsHeader
        active="antigravity-usage"
        onNavigate={onNavigate}
        onOpenManual={() => onNavigate?.('manual')}
        subtitle={t(
          'antigravityTokenUsage.subtitle',
          'Local token usage from Antigravity sessions',
        )}
      />

      <div className="ag-token-usage-panel">
        <ResultSegments<UsageSection>
          name={t('antigravityTokenUsage.tabs.usage')}
          value={section}
          onChange={setUsageSection}
          items={[
            { value: 'summary', label: t('workspaceUi.usageSummary') },
            { value: 'sessions', label: t('antigravityTokenUsage.tables.sessions'), count: conversations?.totalItems },
            { value: 'models', label: t('antigravityTokenUsage.filters.modelLabel'), count: summary?.byModel.length },
            { value: 'workspaces', label: t('antigravityTokenUsage.filters.workspaceLabel'), count: summary?.byWorkspace.length },
            ...(kindCount ? [{ value: 'kinds' as const, label: t('antigravityTokenUsage.filters.kindLabel'), count: kindCount }] : []),
            { value: 'activity', label: t('antigravityTokenUsage.activity.tab') },
            { value: 'calibration', label: t('antigravityTokenUsage.tabs.calibration') },
          ]}
        >
          {section !== 'calibration' && (
            <span className="ag-usage-sync" role="status">
              {syncing ? t('antigravityTokenUsage.summary.scanning')
                : loading ? t('antigravityTokenUsage.summary.updating')
                : summary?.scan.scannedAt ? t('antigravityTokenUsage.status.scannedAt', {
                  time: formatDateTimeShort(summary.scan.scannedAt, lang),
                }) : null}
            </span>
          )}
        </ResultSegments>
        {section === 'calibration' ? (
          <AntigravityQuotaCalibration initiallyMasked={privateMode}
            onInspectAccount={(accountId) => {
              resetUsagePages();
              setAccountFilter(accountId);
              setUsageSection('summary');
            }}
          />
        ) : (
          <>
            <div className="ag-token-usage__toolbar">
              <SingleSelectDropdown variant="compact" className="ag-usage-range"
                value={selectedHeatmapDate ? 'heatmap' : useCustomRange ? 'custom' : range}
                options={selectedHeatmapDate
                  ? [{ value: 'heatmap', label: selectedHeatmapDate }, ...rangeOptions]
                  : rangeOptions}
                onChange={value => {
                  if (value === 'heatmap') return;
                  resetUsagePages();
                  setSelectedHeatmapDate(null);
                  setUseCustomRange(value === 'custom');
                  if (value !== 'custom') setRange(normalizeAntigravityUsageRange(value));
                }}
                ariaLabel={t('antigravityTokenUsage.range.label')} menuWidth={170}
              />
              {showSummary && !hourly && (
                <SingleSelectDropdown variant="compact" className="ag-usage-granularity"
                  value={granularity} options={granularityOptions}
                  onChange={value => setGranularity(value === 'week' || value === 'month' ? value : 'day')}
                  ariaLabel={t('antigravityTokenUsage.granularity.label')} menuWidth={150}
                />
              )}
              {(accountOptions.length > 1 || accountFilter) && (
                <SingleSelectDropdown variant="compact" className="ag-usage-account"
                  value={accountFilter} options={accountOptions} menuWidth={300}
                  search={dropdownSearch} ariaLabel={t('antigravityTokenUsage.filters.accountLabel')}
                  onChange={value => { resetUsagePages(); setAccountFilter(value); }}
                />
              )}
              <div className="ag-conv-search">
                <Search size={15} aria-hidden />
                <input type="search" value={searchInput} onChange={event => setSearchInput(event.target.value)}
                  placeholder={t('antigravityTokenUsage.filters.searchPlaceholder')}
                  aria-label={t('antigravityTokenUsage.filters.searchPlaceholder')} />
                {searchInput && <button className="workspace-icon-btn" type="button" onClick={() => setSearchInput('')}
                  aria-label={t('common.clear')} title={t('common.clear')}><X size={14} /></button>}
              </div>
              <div className="ag-usage-controls">
                <button type="button" className="workspace-plain-btn" onClick={() => setFiltersOpen(open => !open)}
                  aria-expanded={filtersOpen} aria-controls={filtersId}>
                  <ListFilter size={16} aria-hidden />{t('common.shared.filterLabel')}
                  {activeFilters.length > 0 && <b>{activeFilters.length}</b>}
                </button>
                <button type="button" className="workspace-plain-btn" disabled={syncing} onClick={() => void runSync(false)}>
                  <RefreshCw size={15} aria-hidden className={syncing ? 'spin' : undefined} />
                  {t('common.refresh')}
                </button>
                <button type="button" className="workspace-plain-btn ag-usage-settings" onClick={() => setSourcesOpen(true)}
                  aria-label={t('workspaceUi.usageSources')} title={t('workspaceUi.usageSources')} aria-haspopup="dialog">
                  <Database size={16} aria-hidden /><span>{t('antigravityTokenUsage.actions.settings')}</span>
                </button>
              </div>
              {useCustomRange && !selectedHeatmapDate && (
                <div className="ag-cal-custom-range">
                  <span>{t('antigravityTokenUsage.range.customInterval')}</span>
                  <input type="date" className="ag-cal-datetime-input" value={customFrom}
                    onChange={event => { resetUsagePages(); setCustomFrom(event.target.value); }}
                    aria-label={t('antigravityTokenUsage.range.customFrom')} />
                  <span className="ag-cal-range-sep" aria-hidden>–</span>
                  <input type="date" className="ag-cal-datetime-input" value={customTo}
                    onChange={event => { resetUsagePages(); setCustomTo(event.target.value); }}
                    aria-label={t('antigravityTokenUsage.range.customTo')} />
                </div>
              )}
              <div className="ag-usage-filters" id={filtersId} hidden={!filtersOpen}>
                {filters.map(({ label, options, value, change }) => (
                  <div className="ag-token-usage__field" key={label}>
                    <span title={label}>{label}</span>
                    <SingleSelectDropdown variant="compact" value={value} options={options}
                      onChange={next => { resetUsagePages(); change(next); }}
                      ariaLabel={label} menuWidth={248} search={options.length > 6 ? dropdownSearch : undefined} />
                  </div>
                ))}
              </div>
              {activeFilters.length > 0 && (
                <div className="ag-usage-active-filters">
                  {!filtersOpen && activeFilters.map(({ label, options, value, change }) => {
                    const text = options.find(item => item.value === value)?.label ?? value;
                    return (
                      <button type="button" key={label} className="workspace-plain-btn"
                        title={label + ' · ' + text} aria-label={t('common.clear') + ' · ' + label + ' · ' + text}
                        onClick={() => { resetUsagePages(); change(''); }}>
                        <span className="workspace-truncate">{text}</span><X size={13} aria-hidden />
                      </button>
                    );
                  })}
                  {(filtersOpen || activeFilters.length > 1) && (
                    <button type="button" className="workspace-plain-btn"
                      onClick={() => { resetUsagePages(); activeFilters.forEach(filter => filter.change('')); }}>
                      <RotateCcw size={14} aria-hidden />{t('workspaceUi.resetFilters')}
                    </button>
                  )}
                </div>
              )}
            </div>
            {error && !sourcesOpen && <div className="ag-token-usage__error" role="alert">{error}</div>}
            {loading && !bundle && (
              <div className="ag-token-usage__empty">
                {t('common.loading', 'Loading...')}
              </div>
            )}
            {!loading && !error && !hasAnyData && (
              <div className="ag-token-usage__empty">
                <h4>
                  {t(
                    'antigravityTokenUsage.empty.title',
                    'No token usage found for current filters',
                  )}
                </h4>
                <p>
                  {summary?.scan.dataDirExists === false
                    ? t(
                        'antigravityTokenUsage.empty.dirMissing',
                        'Antigravity data directory not found.',
                      )
                    : t(
                        'antigravityTokenUsage.empty.desc',
                        'Try switching Time Range to "All Time" or click Refresh after using Antigravity.',
                      )}
                </p>
                {summary?.scan.dataDirExists === false && (
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => setSourcesOpen(true)}>
                    <Database size={14} aria-hidden />{t('workspaceUi.usageSources')}
                  </button>
                )}
              </div>
            )}
            {hasAnyData && showSummary && summary && <AntigravityUsageOverview summary={summary} hourly={hourly} />}
            {hasAnyData && section === 'activity' && (
              <AntigravityUsageActivity
                activity={summary?.usageActivity}
                sourceLabels={sourceLabels}
                busy={loading || syncing}
                onPage={setUsagePage}
                onOpen={openConversationDetail}
              />
            )}

            {showHeatmap && (showSummary || !hasAnyData) && (
              <AntigravityActivityHeatmap
                points={summary?.heatmap ?? []}
                selectedDate={selectedHeatmapDate}
                onSelectDate={(nextDate) => {
                  resetUsagePages();
                  setSelectedHeatmapDate(nextDate);
                }}
                lang={lang}
              />
            )}

            {hasAnyData && section === 'models' && <section className="ag-token-section">
              {modelShareSegments.length > 0 ? (
                <UsageShareBar
                  title={t('antigravityTokenUsage.tables.byModel')}
                  aside={kpi?.estimatedCostUsd == null ? undefined : '≈ ' + formatUsdShort(kpi.estimatedCostUsd)}
                  segments={modelShareSegments}
                  formatValue={value => formatSessionUsageTokensShort(value, lang)}
                />
              ) : <h4>{t('antigravityTokenUsage.tables.byModel')}</h4>}
              <div className="ag-token-table-wrap">
                <table className="ag-token-table">
                  <thead>
                    <tr>
                      <th>
                        {t(
                          'antigravityTokenUsage.tables.modelName',
                          'Model',
                        )}
                      </th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.tables.turns', 'Turns')}
                      </th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.input')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.thinking')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.output')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.cache')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.activity.cacheHit', 'Cache hit rate')}</th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.tables.total', 'Total')}
                      </th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.cards.refCost', 'API Equiv. Cost')}
                      </th>
                      <th className="is-num">%</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(summary?.byModel ?? []).length === 0 ? (
                      <tr>
                        <td colSpan={10}>
                          {t(
                            'antigravityTokenUsage.empty.noRows',
                            'No matching data',
                          )}
                        </td>
                      </tr>
                    ) : (
                      (summary?.byModel ?? []).map((row, index) => (
                        <tr
                          key={row.modelId}
                          className="is-clickable"
                          onClick={() => {
                            resetUsagePages();
                            setModelFilter(
                              modelFilter === row.modelId ? '' : row.modelId,
                            );
                          }}
                        >
                          <td>
                            <div className="ag-token-cell-primary">
                              <span
                                className="ag-token-cell-title"
                                title={row.modelDisplayName}
                              >
                                {row.modelDisplayName}
                              </span>
                              <span className="ag-token-cell-sub">
                                {row.apiProvider} · {row.conversationCount}{' '}
                                {t(
                                  'antigravityTokenUsage.summary.sessionsUnit',
                                  'sessions',
                                )}
                              </span>
                            </div>
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(row.turnCount)}
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.inputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.thinkingTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.outputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={
                                row.exact.cacheReadTokens +
                                row.exact.cacheWriteTokens
                              }
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            {formatAntigravityCacheHitRate(row.exact, lang)}
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.totalTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            ≈ {formatUsdShort(row.estimatedCostUsd)}
                          </td>
                          <td className="is-num">
                            <div className="ag-share-bar">
                              <div className="ag-share-bar__track">
                                <div
                                  className="ag-share-bar__fill"
                                  style={{
                                    backgroundColor: MODEL_SHARE_COLORS[index] ?? OTHER_MODEL_COLOR,
                                    width: `${Math.min(100, Math.max(0, row.sharePercent))}%`,
                                  }}
                                />
                              </div>
                              <span>{`${row.sharePercent.toFixed(1)}%`}</span>
                            </div>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </section>}

            {hasAnyData && section === 'workspaces' && <section className="ag-token-section">
              <div className="ag-token-section__head">
                <h4>
                  {t(
                    'antigravityTokenUsage.tables.byWorkspace',
                    'By Workspace',
                  )}
                </h4>
              </div>
              <div className="ag-token-table-wrap">
                <table className="ag-token-table">
                  <thead>
                    <tr>
                      <th>
                        {t(
                          'antigravityTokenUsage.tables.workspaceName',
                          'Workspace',
                        )}
                      </th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.tables.sessions', 'Sessions')}
                      </th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.tables.turns', 'Turns')}
                      </th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.input')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.thinking')}</th>
                      <th className="is-num">{t('antigravityTokenUsage.summary.output')}</th>
                      <th className="is-num">
                        {t('antigravityTokenUsage.tables.total', 'Total')}
                      </th>
                      <th className="is-num">
                        {t(
                          'antigravityTokenUsage.cards.refCost',
                          'API Equiv. Cost',
                        )}
                      </th>
                      <th className="is-num">%</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(summary?.byWorkspace ?? []).length === 0 ? (
                      <tr>
                        <td colSpan={9}>
                          {t(
                            'antigravityTokenUsage.empty.noRows',
                            'No matching data',
                          )}
                        </td>
                      </tr>
                    ) : (
                      (summary?.byWorkspace ?? []).map((row) => (
                        <tr
                          key={row.workspaceKey}
                          className="is-clickable"
                          onClick={() => {
                            resetUsagePages();
                            setWorkspaceFilter(
                              workspaceFilter === row.workspaceKey
                                ? ''
                                : row.workspaceKey,
                            );
                          }}
                        >
                          <td>
                            <div className="ag-token-cell-primary">
                              <span
                                className="ag-token-cell-title"
                                title={row.workspacePath || row.workspaceName}
                              >
                                {row.workspaceName}
                              </span>
                              {row.workspacePath ? (
                                <span
                                  className="ag-token-cell-sub"
                                  title={row.workspacePath}
                                >
                                  {row.workspacePath}
                                </span>
                              ) : null}
                            </div>
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(row.conversationCount)}
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(row.turnCount)}
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.inputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.thinkingTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.outputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.totalTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            ≈ {formatUsdShort(row.estimatedCostUsd)}
                          </td>
                          <td className="is-num">
                            <div className="ag-share-bar">
                              <div className="ag-share-bar__track">
                                <div
                                  className="ag-share-bar__fill"
                                  style={{
                                    width: `${Math.min(100, Math.max(0, row.sharePercent))}%`,
                                  }}
                                />
                              </div>
                              <span>{`${row.sharePercent.toFixed(1)}%`}</span>
                            </div>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </section>}

            {hasAnyData && section === 'kinds' && kindCount > 0 ? (
              <section className="ag-token-section">
                <div className="ag-token-section__head">
                  <h4>
                    {t(
                      'antigravityTokenUsage.tables.byKind',
                      'By Session Type (Main / Swarm / Subagent)',
                    )}
                  </h4>
                </div>
                <div className="ag-token-table-wrap">
                  <table className="ag-token-table">
                    <thead>
                      <tr>
                        <th>
                          {t(
                            'antigravityTokenUsage.filters.kindLabel',
                            'Session Type',
                          )}
                        </th>
                        <th className="is-num">
                          {t('antigravityTokenUsage.tables.sessions', 'Sessions')}
                        </th>
                        <th className="is-num">
                          {t('antigravityTokenUsage.tables.turns', 'Turns')}
                        </th>
                        <th className="is-num">{t('antigravityTokenUsage.summary.input')}</th>
                        <th className="is-num">{t('antigravityTokenUsage.summary.thinking')}</th>
                        <th className="is-num">{t('antigravityTokenUsage.summary.output')}</th>
                        <th className="is-num">{t('antigravityTokenUsage.summary.cache')}</th>
                        <th className="is-num">
                          {t('antigravityTokenUsage.tables.total', 'Total')}
                        </th>
                        <th className="is-num">%</th>
                      </tr>
                    </thead>
                    <tbody>
                      {(summary?.byKind ?? []).map((row) => (
                        <tr
                          key={row.kind}
                          className="is-clickable"
                          onClick={() => {
                            resetUsagePages();
                            setKindFilter(
                              kindFilter === row.kind ? '' : row.kind,
                            );
                          }}
                        >
                          <td>
                            <KindBadge kind={row.kind} />
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(row.conversationCount)}
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(row.turnCount)}
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.inputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.thinkingTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.outputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={
                                row.exact.cacheReadTokens +
                                row.exact.cacheWriteTokens
                              }
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={row.exact.totalTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">{`${row.sharePercent.toFixed(1)}%`}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ) : null}

            {hasAnyData && section === 'sessions' && <section className="ag-token-section">
              <div className="ag-token-section__head">
                <h4>
                  {t(
                    'antigravityTokenUsage.tables.conversations',
                    'Conversation Sessions',
                  )}{' '}
                  ({formatSessionUsageCount(conversations?.totalItems ?? 0)})
                </h4>
              </div>

              <div className="ag-token-table-wrap">
                <table className="ag-token-table">
                  <thead>
                    <tr>
                      <th>
                        {t(
                          'antigravityTokenUsage.tables.conversationTitle',
                          'Conversation',
                        )}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.filters.kindLabel', 'Session Type')}
                      </th>
                      <th>
                        {t(
                          'antigravityTokenUsage.tables.modelName',
                          'Model',
                        )}
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('turnCount')}
                        >
                          {t('antigravityTokenUsage.tables.turns', 'Turns')}
                          {renderSortIcon('turnCount')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('inputTokens')}
                        >
                          {t('antigravityTokenUsage.summary.input')}
                          {renderSortIcon('inputTokens')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('thinkingTokens')}
                        >
                          {t('antigravityTokenUsage.summary.thinking')}
                          {renderSortIcon('thinkingTokens')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('outputTokens')}
                        >
                          {t('antigravityTokenUsage.summary.output')}
                          {renderSortIcon('outputTokens')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('cacheReadTokens')}
                        >
                          {t('antigravityTokenUsage.summary.cache')}
                          {renderSortIcon('cacheReadTokens')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('totalTokens')}
                        >
                          {t('antigravityTokenUsage.tables.total', 'Total')}
                          {renderSortIcon('totalTokens')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('estimatedCostUsd')}
                        >
                          {t('antigravityTokenUsage.cards.refCost', 'API Equiv. Cost')}
                          {renderSortIcon('estimatedCostUsd')}
                        </button>
                      </th>
                      <th className="is-num">
                        <button
                          type="button"
                          className="ag-sort-th-btn"
                          onClick={() => handleSortColumn('lastModifiedTime')}
                        >
                          {t(
                            'antigravityTokenUsage.tables.updatedAt',
                            'Updated',
                          )}
                          {renderSortIcon('lastModifiedTime')}
                        </button>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {(conversations?.items ?? []).length === 0 ? (
                      <tr>
                        <td colSpan={11}>
                          {t(
                            'antigravityTokenUsage.empty.noRows',
                            'No matching data',
                          )}
                        </td>
                      </tr>
                    ) : (
                      (conversations?.items ?? []).map((conv) => (
                        <tr
                          key={conv.conversationId}
                          className="is-clickable"
                          onClick={() =>
                            void openConversationDetail(conv.conversationId)
                          }
                        >
                          <td>
                            <div className="ag-token-cell-primary">
                              <span
                                className="ag-token-cell-title"
                                title={conv.displayTitle}
                              >
                                {conv.displayTitle}
                              </span>
                              <span
                                className="ag-token-cell-sub"
                                title={conv.workspacePath || conv.conversationId}
                              >
                                {conv.workspaceName} ·{' '}
                                {conv.conversationId.slice(0, 8)}
                              </span>
                            </div>
                          </td>
                          <td>
                            <KindBadge kind={conv.kind} />
                            {conv.clientSource === 'cli' ? (
                              <>
                                {' '}
                                <span className="ag-source-badge is-cli">
                                  CLI
                                </span>
                              </>
                            ) : null}
                          </td>
                          <td title={conv.modelDisplayNames.join(', ')}>
                            {conv.primaryModelDisplayName || '—'}
                          </td>
                          <td className="is-num">
                            {formatSessionUsageCount(conv.turnCount)}
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={conv.exact.inputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={conv.exact.thinkingTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={conv.exact.outputTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={
                                conv.exact.cacheReadTokens +
                                conv.exact.cacheWriteTokens
                              }
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            <TokenAmount
                              value={conv.exact.totalTokens}
                              lang={lang}
                            />
                          </td>
                          <td className="is-num">
                            ≈ {formatUsdShort(conv.estimatedCostUsd)}
                          </td>
                          <td className="is-num">
                            {formatDateTimeShort(conv.lastModifiedTime, lang)}
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>

              {(conversations?.totalPages ?? 1) > 1 ? (
                <div className="ag-conv-pagination">
                  <span>
                    {t('antigravityTokenUsage.pagination.info', {
                      page: conversations?.page ?? 1,
                      totalPages: conversations?.totalPages ?? 1,
                      totalItems: conversations?.totalItems ?? 0,
                      defaultValue: 'Page {{page}} / {{totalPages}} ({{totalItems}} sessions)',
                    })}
                  </span>
                  <div className="ag-conv-pagination__btns">
                    <button
                      aria-label={t('pagination.prev')}
                      title={t('pagination.prev')}
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={(conversations?.page ?? 1) <= 1}
                      onClick={() => setPage((p) => Math.max(1, p - 1))}
                    >
                      <ChevronLeft size={14} />
                    </button>
                    <button
                      aria-label={t('pagination.next')}
                      title={t('pagination.next')}
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={
                        (conversations?.page ?? 1) >=
                        (conversations?.totalPages ?? 1)
                      }
                      onClick={() => setPage((p) => p + 1)}
                    >
                      <ChevronRight size={14} />
                    </button>
                  </div>
                </div>
              ) : null}
            </section>}
          </>
        )}
      </div>

      {sourcesOpen && (
        <SettingsStorageDialog title={t('workspaceUi.usageSources')} onClose={() => setSourcesOpen(false)}
          actions={<button type="button" className="btn btn-primary" onClick={() => setSourcesOpen(false)}>{t('common.close')}</button>}>
          <div className="ag-usage-sources">
            <ModalErrorMessage message={error} />
            <div className="ag-usage-sources__scan">
              <div role="status">
                <strong>{syncing ? t('antigravityTokenUsage.status.scanning')
                  : summary ? t('antigravityTokenUsage.status.ready', {
                    dbFiles: summary.scan.totalDbFiles, sessions: summary.kpi.totalConversations,
                    turns: summary.kpi.totalTurns,
                  }) : t('antigravityTokenUsage.status.idle')}</strong>
                {summary && (
                  <p>{t('antigravityTokenUsage.status.cacheStats', {
                    hits: summary.scan.cacheHits, misses: summary.scan.cacheMisses, durationMs: summary.scan.scanDurationMs,
                  })}</p>
                )}
              </div>
              <button type="button" className="btn btn-secondary btn-sm" onClick={() => runSourceAction(handleRebuild)} disabled={syncing}>
                <RotateCcw size={14} aria-hidden className={rebuilding ? 'spin' : undefined} />
                {t('antigravityTokenUsage.actions.rebuild')}
              </button>
            </div>
            {settings && (
              <section>
                <div className="ag-token-usage__dir-path">
                  <FolderOpen size={15} aria-hidden />
                  <strong>{t('antigravityTokenUsage.dataDir.label')}</strong>
                  <code title={settings.effectiveDataDir}>{settings.effectiveDataDir}</code>
                  {settings.isCustomDataDir && <span className="ag-token-usage__custom-pill">
                    {t('antigravityTokenUsage.dataDir.customBadge')}
                  </span>}
                </div>
                <div className="ag-usage-sources__actions">
                  <button type="button" className="btn btn-secondary btn-sm" disabled={syncing}
                    onClick={() => runSourceAction(handleChooseDataDir)}>
                    {t('antigravityTokenUsage.dataDir.choose')}
                  </button>
                  {settings.isCustomDataDir && (
                    <button type="button" className="btn btn-secondary btn-sm" disabled={syncing}
                      onClick={() => runSourceAction(() => changeDataDir(null))}>
                      {t('antigravityTokenUsage.dataDir.reset')}
                    </button>
                  )}
                  <button className="btn btn-secondary btn-sm" type="button" aria-pressed={!!settings.retainDeleted}
                    disabled={syncing} onClick={() => runSourceAction(() => changeDataDir(settings.customDataDir, !settings.retainDeleted))}>
                    {settings.retainDeleted && <Check size={14} aria-hidden />}
                    {t('antigravityTokenUsage.dataDir.keepDeleted')}
                  </button>
                </div>
                {!!instanceDataDirs?.length && (
                  <details className="ag-token-usage__instance-dirs">
                    <summary>{t('antigravityTokenUsage.dataDir.instanceDirs', { count: instanceDataDirs.length })}</summary>
                    <ul>{instanceDataDirs.map(dir => <li key={dir}><code>{dir}</code></li>)}</ul>
                  </details>
                )}
              </section>
            )}
            {settings?.rehydrate && (
              <section>
                <div className="ag-usage-sources__actions">
                  <strong>{t('antigravityTokenUsage.rehydrate.title')}</strong>
                  <span className={settings.rehydrate.enabled ? 'is-enabled' : undefined}>
                    {t(settings.rehydrate.enabled ? 'antigravityTokenUsage.rehydrate.enabledBadge' : 'antigravityTokenUsage.rehydrate.disabledBadge')}
                  </span>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => runSourceAction(handleToggleRehydrate)}
                    disabled={rehydrateBusy || !settings.rehydrate.pythonAvailable}
                    title={settings.rehydrate.pythonAvailable ? settings.rehydrate.scriptPath : t('antigravityTokenUsage.rehydrate.noPython')}>
                    {t(settings.rehydrate.enabled ? 'antigravityTokenUsage.rehydrate.disableBtn' : 'antigravityTokenUsage.rehydrate.enableBtn')}
                  </button>
                </div>
                <p title={settings.rehydrate.hooksConfigPath}>{t('antigravityTokenUsage.rehydrate.desc')}</p>
                {!settings.rehydrate.pythonAvailable && <p>{t('antigravityTokenUsage.rehydrate.noPython')}</p>}
              </section>
            )}
            <section>
              <p>{t('antigravityTokenUsage.desc')}</p>
              <p>{t('antigravityTokenUsage.hint')}</p>
            </section>
          </div>
        </SettingsStorageDialog>
      )}

      {selectedConvId
        ? createPortal(
            <div className="modal-overlay ag-conv-modal-backdrop">
              <div
                ref={detailDialogRef} tabIndex={-1}
                className="modal ag-conv-modal"
                role="dialog"
                aria-modal="true"
                aria-labelledby="ag-conv-modal-title"
              >
                <div className="ag-conv-modal__header">
                  <div className="ag-conv-modal__title-wrap">
                    <h3
                      id="ag-conv-modal-title"
                      className="ag-conv-modal__title"
                      title={convDetail?.displayTitle || selectedConvId}
                    >
                      {convDetail?.displayTitle || selectedConvId}
                    </h3>
                    {convDetail ? (
                      <div className="ag-conv-modal__meta">
                        <KindBadge kind={convDetail.kind} />
                        <span title={convDetail.conversationId}>{convDetail.conversationId}</span>
                        {convDetail.workspacePath ? (
                          <span title={convDetail.workspacePath}>{convDetail.workspacePath}</span>
                        ) : null}
                        <span>
                          {formatDateTimeShort(
                            convDetail.lastModifiedTime,
                            lang,
                          )}
                        </span>
                        {convDetail.parentConversationId ? (
                          <button
                            type="button"
                            className="ag-conv-child-btn"
                            onClick={() =>
                              void openConversationDetail(
                                convDetail.parentConversationId,
                              )
                            }
                          >
                            <GitBranch size={12} />
                            {t(
                              'antigravityTokenUsage.detail.openParent',
                              'Open Parent Session',
                            )}
                          </button>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                  <button
                    type="button"
                    className="ag-token-summary__icon-btn"
                    onClick={closeConversationDetail}
                    aria-label={t('common.close', 'Close')}
                  >
                    <X size={16} />
                  </button>
                </div>

                <div className="modal-body ag-conv-modal__body">
                  {convDetailLoading ? (
                    <div className="ag-token-usage__empty">
                      {t('common.loading', 'Loading...')}
                    </div>
                  ) : convDetailError ? (
                    <div className="ag-token-usage__error" role="alert">
                      {convDetailError}
                    </div>
                  ) : convDetail && contextAnalysis ? (
                    <>
                      <div className="ag-conv-modal__kpis">
                        <div className="ag-conv-modal__kpi">
                          <span>
                            {t(
                              'antigravityTokenUsage.cards.totalExact',
                              'Total Exact Tokens',
                            )}
                          </span>
                          <strong
                            title={formatSessionUsageCount(
                              convDetail.exact.totalTokens,
                            )}
                          >
                            {formatSessionUsageTokensShort(
                              convDetail.exact.totalTokens,
                              lang,
                              2,
                            )}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>Input</span>
                          <strong
                            title={formatSessionUsageCount(
                              convDetail.exact.inputTokens,
                            )}
                          >
                            {formatSessionUsageTokensShort(
                              convDetail.exact.inputTokens,
                              lang,
                              1,
                            )}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>Thinking</span>
                          <strong
                            title={formatSessionUsageCount(
                              convDetail.exact.thinkingTokens,
                            )}
                          >
                            {formatSessionUsageTokensShort(
                              convDetail.exact.thinkingTokens,
                              lang,
                              1,
                            )}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>Output</span>
                          <strong
                            title={formatSessionUsageCount(
                              convDetail.exact.outputTokens,
                            )}
                          >
                            {formatSessionUsageTokensShort(
                              convDetail.exact.outputTokens,
                              lang,
                              1,
                            )}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>Cache Read / Write</span>
                          <strong
                            title={`${formatSessionUsageCount(convDetail.exact.cacheReadTokens)} / ${formatSessionUsageCount(convDetail.exact.cacheWriteTokens)}`}
                          >
                            {formatSessionUsageTokensShort(
                              convDetail.exact.cacheReadTokens +
                                convDetail.exact.cacheWriteTokens,
                              lang,
                              1,
                            )}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>
                            {t(
                              'antigravityTokenUsage.cards.turns',
                              'Turns',
                            )}
                          </span>
                          <strong>
                            {convDetail.turnCount} / {convDetail.stepCount}
                          </strong>
                        </div>
                        <div className="ag-conv-modal__kpi">
                          <span>
                            {t(
                              'antigravityTokenUsage.cards.refCost',
                              'API Equiv. Cost',
                            )}
                          </span>
                          <strong
                            title={t(
                              'antigravityTokenUsage.cards.cacheSavingsHint',
                              {
                                savings: formatUsdShort(
                                  convDetail.cacheSavingsUsd,
                                ),
                                defaultValue:
                                  'Prompt cache saved ≈ {{savings}}',
                              },
                            )}
                          >
                            ≈ {formatUsdShort(convDetail.estimatedCostUsd)}
                          </strong>
                        </div>
                      </div>

                      {convDetail.audit ? (
                        <section className="ag-token-section">
                          <h4>
                            {t(
                              'antigravityTokenUsage.audit.title',
                              'Session Context & Execution Audit',
                            )}
                          </h4>
                          <div className="ag-conv-audit">
                            {convDetail.audit.peakContextTokens > 0 ? (
                              <>
                                <div className="ag-conv-audit__bar-row">
                                  <span>
                                    {t(
                                      'antigravityTokenUsage.audit.peakContext',
                                      'Peak Context Footprint',
                                    )}
                                    :{' '}
                                    <strong>
                                      {formatSessionUsageCount(
                                        convDetail.audit.peakContextTokens,
                                      )}{' '}
                                      /{' '}
                                      {formatSessionUsageCount(
                                        convDetail.audit.contextLimitTokens,
                                      )}{' '}
                                      (
                                      {convDetail.audit.peakContextPercent.toFixed(
                                        1,
                                      )}
                                      %)
                                    </strong>
                                  </span>
                                  {convDetail.audit.compactionCount > 0 ? (
                                    <span className="ag-conv-audit__pill is-compaction">
                                      {t(
                                        'antigravityTokenUsage.audit.compactions',
                                        {
                                          count:
                                            convDetail.audit.compactionCount,
                                          defaultValue:
                                            '{{count}} Compaction(s)',
                                        },
                                      )}
                                    </span>
                                  ) : null}
                                </div>
                                <div className="ag-conv-audit__bar-track">
                                  <div
                                    className="ag-conv-audit__bar-fill"
                                    style={{
                                      width: `${Math.min(100, Math.max(2, convDetail.audit.peakContextPercent))}%`,
                                    }}
                                  />
                                </div>
                              </>
                            ) : null}

                            <div className="ag-conv-audit__pills">
                              <span className="ag-conv-audit__pill">
                                {t(
                                  'antigravityTokenUsage.audit.userPrompts',
                                  'User Prompts',
                                )}
                                :{' '}
                                <strong>
                                  {convDetail.audit.userPromptCount}
                                </strong>
                              </span>
                              <span className="ag-conv-audit__pill">
                                {t(
                                  'antigravityTokenUsage.audit.toolCalls',
                                  'Tool Calls',
                                )}
                                :{' '}
                                <strong>
                                  {convDetail.audit.toolCallCount}
                                </strong>
                              </span>
                              <span className="ag-conv-audit__pill">
                                {t(
                                  'antigravityTokenUsage.audit.fileOps',
                                  'File R/W',
                                )}
                                :{' '}
                                <strong>
                                  {convDetail.audit.fileReadCount} /{' '}
                                  {convDetail.audit.fileEditCount}
                                </strong>
                              </span>
                              <span className="ag-conv-audit__pill">
                                {t(
                                  'antigravityTokenUsage.audit.commands',
                                  'Commands',
                                )}
                                :{' '}
                                <strong>
                                  {convDetail.audit.commandExecutionCount}
                                </strong>
                              </span>
                              {convDetail.audit.subagentSpawnCount > 0 ? (
                                <span className="ag-conv-audit__pill">
                                  {t(
                                    'antigravityTokenUsage.audit.subagents',
                                    'Subagents',
                                  )}
                                  :{' '}
                                  <strong>
                                    {convDetail.audit.subagentSpawnCount}
                                  </strong>
                                </span>
                              ) : null}
                              {convDetail.audit.topTools.map((tool) => (
                                <span
                                  key={tool.toolName}
                                  className="ag-conv-audit__pill"
                                >
                                  <code>{tool.toolName}</code> ×{tool.count}
                                </span>
                              ))}
                            </div>
                          </div>
                        </section>
                      ) : null}

                      {convDetail.children.length > 0 ? (
                        <section className="ag-token-section">
                          <h4>
                            {t(
                              'antigravityTokenUsage.detail.children',
                              'Child Sessions (Swarm / Subagent)',
                            )}{' '}
                            ({convDetail.children.length})
                          </h4>
                          <div className="ag-conv-children">
                            {convDetail.children.map((child) => (
                              <button
                                key={child.conversationId}
                                type="button"
                                className="ag-conv-child-btn"
                                onClick={() =>
                                  void openConversationDetail(
                                    child.conversationId,
                                  )
                                }
                              >
                                <KindBadge kind={child.kind} />
                                <span>
                                  {child.agentName ||
                                    child.title ||
                                    child.conversationId.slice(0, 8)}
                                </span>
                                <strong>
                                  {formatSessionUsageTokensShort(
                                    child.exactTotalTokens,
                                    lang,
                                    1,
                                  )}
                                </strong>
                              </button>
                            ))}
                          </div>
                        </section>
                      ) : null}

                      {convDetail.modelBreakdown.length > 0 ? (
                        <section className="ag-token-section">
                          <h4>
                            {t(
                              'antigravityTokenUsage.tables.byModel',
                              'By Model',
                            )}
                          </h4>
                          <div className="ag-token-table-wrap">
                            <table className="ag-token-table">
                              <thead>
                                <tr>
                                  <th>
                                    {t(
                                      'antigravityTokenUsage.tables.modelName',
                                      'Model',
                                    )}
                                  </th>
                                  <th className="is-num">
                                    {t(
                                      'antigravityTokenUsage.tables.turns',
                                      'Turns',
                                    )}
                                  </th>
                                  <th className="is-num">{t('antigravityTokenUsage.summary.input')}</th>
                                  <th className="is-num">{t('antigravityTokenUsage.summary.thinking')}</th>
                                  <th className="is-num">{t('antigravityTokenUsage.summary.output')}</th>
                                  <th className="is-num">{t('antigravityTokenUsage.summary.cache')}</th>
                                  <th className="is-num">
                                    {t(
                                      'antigravityTokenUsage.tables.total',
                                      'Total',
                                    )}
                                  </th>
                                </tr>
                              </thead>
                              <tbody>
                                {convDetail.modelBreakdown.map((slice) => (
                                  <tr key={slice.modelId}>
                                    <td>{slice.modelDisplayName}</td>
                                    <td className="is-num">
                                      {formatSessionUsageCount(slice.turnCount)}
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={slice.exact.inputTokens}
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={slice.exact.thinkingTokens}
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={slice.exact.outputTokens}
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={
                                          slice.exact.cacheReadTokens +
                                          slice.exact.cacheWriteTokens
                                        }
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={slice.exact.totalTokens}
                                        lang={lang}
                                      />
                                    </td>
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </div>
                        </section>
                      ) : null}

                      <section className="ag-token-section">
                        <h4>
                          {t(
                            'antigravityTokenUsage.detail.turnsTimeline',
                            'Turn-by-Turn Token Timeline',
                          )}{' '}
                          ({convDetail.turns.length})
                        </h4>
                        <div className="ag-conv-context-summary">
                          {largestContextGrowth && (
                            <div className="ag-conv-context-growth">
                              <strong>
                                {t('antigravityTokenUsage.context.largestGrowth', {
                                  step: largestContextGrowth.stepIndex,
                                  total: signedTokens.format(largestContextGrowth.change.total),
                                })}
                              </strong>
                              <span>
                                {t('antigravityTokenUsage.context.growthParts', {
                                  input: signedTokens.format(largestContextGrowth.change.input),
                                  read: signedTokens.format(largestContextGrowth.change.cacheRead),
                                  write: signedTokens.format(largestContextGrowth.change.cacheWrite),
                                })}
                              </span>
                            </div>
                          )}
                          {convDetail.turns.length > 0 && (
                            <p>{t('antigravityTokenUsage.context.coverage', contextAnalysis.coverage)}</p>
                          )}
                          <p>{t('antigravityTokenUsage.context.method')}</p>
                          {contextAnalysis.unplacedCompactions > 0 && (
                            <p>{t('antigravityTokenUsage.context.unplacedCompactions', {
                              count: contextAnalysis.unplacedCompactions,
                            })}</p>
                          )}
                        </div>
                        <div className="ag-token-table-wrap">
                          <table className="ag-token-table">
                            <thead>
                              <tr>
                                <th>#</th>
                                <th>
                                  {t(
                                    'antigravityTokenUsage.tables.updatedAt',
                                    'Updated',
                                  )}
                                </th>
                                <th>
                                  {t(
                                    'antigravityTokenUsage.tables.modelName',
                                    'Model',
                                  )}
                                </th>
                                <th className="is-num">{t('antigravityTokenUsage.context.requestContext')}</th>
                                <th className="is-num">{t('antigravityTokenUsage.summary.input')}</th>
                                <th className="is-num">{t('antigravityTokenUsage.summary.thinking')}</th>
                                <th className="is-num">{t('antigravityTokenUsage.summary.output')}</th>
                                <th className="is-num">{t('antigravityTokenUsage.summary.cache')}</th>
                                <th className="is-num">
                                  {t(
                                    'antigravityTokenUsage.tables.total',
                                    'Total',
                                  )}
                                </th>
                              </tr>
                            </thead>
                            <tbody>
                              {contextAnalysis.entries.map((entry, idx) => {
                                if (entry.kind === 'compaction') {
                                  return (
                                    <tr className="ag-conv-context-compaction" key={`compaction-${entry.stepIndex}`}>
                                      <td>#{entry.stepIndex}</td>
                                      <td colSpan={8}>{t('antigravityTokenUsage.context.compactionStep')}</td>
                                    </tr>
                                  );
                                }
                                const { turn, context, change } = entry;
                                return (
                                  <tr
                                    key={`turn-${turn.stepIndex}-${idx}`}
                                    className={turn.stepIndex === largestContextGrowth?.stepIndex ? 'ag-conv-context-peak' : undefined}
                                  >
                                    <td>#{turn.stepIndex}</td>
                                    <td>
                                      {formatDateTimeShort(turn.timestamp, lang)}
                                    </td>
                                    <td className="ag-conv-context-model" title={turn.modelDisplayName}>
                                      {turn.modelDisplayName}
                                      {!turn.isExact ? ' (~)' : ''}
                                    </td>
                                    <td className="is-num">
                                      {context.kind === 'reported' ? (
                                        <>
                                          <TokenAmount
                                            value={context.amount.total}
                                            lang={lang}
                                            title={`${formatSessionUsageCount(context.amount.total)} · ${t('antigravityTokenUsage.context.growthParts', {
                                              input: formatSessionUsageCount(context.amount.input),
                                              read: formatSessionUsageCount(context.amount.cacheRead),
                                              write: formatSessionUsageCount(context.amount.cacheWrite),
                                            })}`}
                                          />
                                          {change && change.total !== 0 && (
                                            <span className="ag-conv-context-change">
                                              {signedTokens.format(change.total)}
                                            </span>
                                          )}
                                        </>
                                      ) : context.kind === 'estimated' ? (
                                        <>≈ <TokenAmount value={context.total} lang={lang} /></>
                                      ) : (
                                        <span aria-label={t('common.noData')}>—</span>
                                      )}
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={
                                          turn.isExact
                                            ? turn.exact.inputTokens
                                            : turn.estimated.inputTokens
                                        }
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      {turn.isExact ? (
                                        <TokenAmount
                                          value={turn.exact.thinkingTokens}
                                          lang={lang}
                                        />
                                      ) : (
                                        '—'
                                      )}
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={
                                          turn.isExact
                                            ? turn.exact.outputTokens
                                            : turn.estimated.outputTokens
                                        }
                                        lang={lang}
                                      />
                                    </td>
                                    <td className="is-num">
                                      {turn.isExact ? (
                                        <TokenAmount
                                          value={
                                            turn.exact.cacheReadTokens +
                                            turn.exact.cacheWriteTokens
                                          }
                                          lang={lang}
                                        />
                                      ) : (
                                        '—'
                                      )}
                                    </td>
                                    <td className="is-num">
                                      <TokenAmount
                                        value={
                                          turn.isExact
                                            ? turn.exact.totalTokens
                                            : turn.estimated.totalTokens
                                        }
                                        lang={lang}
                                      />
                                    </td>
                                  </tr>
                                );
                              })}
                              {contextAnalysis.entries.length === 0 && (
                                <tr><td colSpan={9}>{t('antigravityTokenUsage.empty.noRows')}</td></tr>
                              )}
                            </tbody>
                          </table>
                        </div>
                      </section>
                    </>
                  ) : null}
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}
    </main>
  );
}
