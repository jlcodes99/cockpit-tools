import { AccountGuide, EmptyGuide } from '../components/account-guide/AccountGuide';
import { AccountCard } from '../components/platform/AccountAppearance';
import { ExternalAuthorizationAction } from '../components/authorization/ExternalAuthorizationAction';
import { AccountOverviewToolbar } from '../components/AccountOverviewToolbar';
import { ProviderAccountProxyButton } from '../components/codex/ProviderAccountProxyButton';
import { isProviderProxyPlatform } from '../utils/proxyManagementNavigation';
import { ResponsiveDisclosure } from '../components/ResponsiveDisclosure';
import { CURRENT_ACCOUNT_CHANGED_EVENT, type AccountSyncEventPayload } from '../utils/accountSyncEvents';
import type { FlowNoticeSettingKey } from '../utils/durableUiSettings';
import { useAccountsOverviewFilterState } from '../hooks/useAccountsOverviewFilterState';
import { useState, useMemo, useCallback, useEffect, useRef, Fragment } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  Plus,
  RefreshCw,
  Download,
  Upload,
  Trash2,
  X,
  Globe,
  Database,
  Copy,
  Check,
  KeyRound,
  ArrowDown,
  ArrowUp,
  Play,
  RotateCw,
  CircleAlert,
  ChevronDown,
  LayoutGrid,
  List,
  Search,
  ArrowDownWideNarrow,
  Tag,
  Eye,
  EyeOff,
  BookOpen,
  CalendarCheck,
} from 'lucide-react';
import { AccountLastUsed } from '../components/AccountLastUsed';
import { TagEditModal } from '../components/TagEditModal';
import { ExportJsonModal } from '../components/ExportJsonModal';
import { ModalErrorMessage } from '../components/ModalErrorMessage';
import { MfaQuickCodeSelect } from '../components/MfaQuickCodeSelect';
import { PaginationControls } from '../components/PaginationControls';
import { AccountSelectionToolbar } from '../components/AccountSelectionToolbar';
import { usePlatformAccountGroups } from '../hooks/usePlatformAccountGroups';
import { QuickSettingsPopover } from '../components/QuickSettingsPopover';
import {
  PlatformOverviewTab,
  PlatformOverviewTabsHeader,
} from '../components/platform/PlatformOverviewTabsHeader';
import { useProviderAccountsPage } from '../hooks/useProviderAccountsPage';
import { MultiSelectFilterDropdown, type MultiSelectFilterOption } from '../components/MultiSelectFilterDropdown';
import { SingleSelectFilterDropdown } from '../components/SingleSelectFilterDropdown';
import { TraeInstancesContent } from './TraeInstancesPage';
import { useTraeAccountStore } from '../stores/useTraeAccountStore';
import * as traeService from '../services/traeService';
import type { TraePlatformId } from '../services/traeService';
import type { TraeAccount } from '../types/trae';
import { getTraePlanPresentation } from '../presentation/editorPlanBadge';
import {
  getTraeAccountDisplayEmail,
  getTraeAccountDisplayName,
  getTraeAccountPlatformId,
  getTraeCreditCategoryGroups,
  getTraeLoginProvider,
  getTraePlanBadge,
  getTraeUsage,
  hasTraeQuotaData,
  isTraeCnAccountPlatform,
  TRAE_PRODUCT_TYPE,
} from '../types/trae';
import { CodeBuddyQuotaCategoryList } from '../components/codebuddy/CodeBuddyQuotaCategoryList';
import { TraeCheckinModal } from '../components/codebuddy-suite/TraeCheckinModal';
import { TRAE_AUTO_CHECKIN_ACCOUNTS_CHANGED_EVENT } from '../services/traeAutoCheckinService';
import { compareCurrentAccountFirst } from '../utils/currentAccountSort';
import { getPlatformLabel } from '../utils/platformMeta';
import {
  buildValidAccountsFilterOption,
  splitValidityFilterValues,
  VALID_ACCOUNTS_FILTER_VALUE,
} from '../utils/accountValidityFilter';
import {
  buildPaginatedGroups,
  buildPaginationPageSizeStorageKey,
  isEveryIdSelected,
  usePagination,
} from '../hooks/usePagination';
import {
  normalizeAccountsOverviewScope,
  readAccountsOverviewFilterPersistenceEnabled,
  readAccountsOverviewFilterStringArray,
} from '../utils/accountsOverviewFilterPersistence';

const FILTER_TYPES_FIELD = 'filter_types';
const TRAE_KNOWN_SORT_KEYS = ['created_at', 'plan', 'quota'] as const;

const TRAE_PLATFORM_PAGE_CONFIG: Record<TraePlatformId, {
  // Existing account filters and pagination preferences use this name as their key.
  platformKey: string;
  flowNoticeCollapsedKey: FlowNoticeSettingKey;
  exportFilePrefix: string;
  networkNoticeKey: string;
}> = {
  trae: {
    platformKey: 'Trae',
    flowNoticeCollapsedKey: 'agtools.trae.flow_notice_collapsed',
    exportFilePrefix: 'trae_accounts',
    networkNoticeKey: 'trae.flowNotice.networkGlobal',
  },
  trae_solo: {
    platformKey: 'TRAE SOLO',
    flowNoticeCollapsedKey: 'agtools.trae_solo.flow_notice_collapsed',
    exportFilePrefix: 'trae_solo_accounts',
    networkNoticeKey: 'trae.flowNotice.networkGlobal',
  },
  trae_cn: {
    platformKey: 'Trae CN',
    flowNoticeCollapsedKey: 'agtools.trae_cn.flow_notice_collapsed',
    exportFilePrefix: 'trae_cn_accounts',
    networkNoticeKey: 'trae.flowNotice.networkCn',
  },
  trae_solo_cn: {
    platformKey: 'TRAE SOLO CN',
    flowNoticeCollapsedKey: 'agtools.trae_solo_cn.flow_notice_collapsed',
    exportFilePrefix: 'trae_solo_cn_accounts',
    networkNoticeKey: 'trae.flowNotice.networkCn',
  },
};

interface TraeAccountsPageProps {
  platformId?: TraePlatformId;
}

type TraeQuotaSummary = {
  percentage: number | null;
  percentageText: string;
  quotaClass: 'high' | 'medium' | 'critical';
  costText: string;
  statusText: string;
  statusTone: 'normal' | 'warning' | 'unknown';
  bonusText: string;
  resetText: string;
  packageText: string;
  payAsYouGoText: string;
};

function formatNumber(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return '--';
  const hasDecimal = Math.abs(value - Math.trunc(value)) > 0.001;
  return new Intl.NumberFormat('en-US', {
    maximumFractionDigits: hasDecimal ? 2 : 0,
  }).format(value);
}

function computeQuotaClass(percent: number | null): 'high' | 'medium' | 'critical' {
  if (percent == null) return 'high';
  if (percent >= 90) return 'critical';
  if (percent >= 70) return 'medium';
  return 'high';
}

function formatTraeResetAt(timestamp: number): string {
  const date = new Date(timestamp * 1000);
  const pad = (value: number) => String(value).padStart(2, '0');
  return `${date.getFullYear()}/${pad(date.getMonth() + 1)}/${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

function formatTraeMoney(value: number | null | undefined): string {
  return `$${formatNumber(value)}`;
}

function getTraeAccountSwitchLabel(account: TraeAccount): string {
  const email = getTraeAccountDisplayEmail(account);
  const label = email === 'unknown' ? getTraeAccountDisplayName(account) : email;
  return label === 'unknown' ? (account.user_id || account.id) : label;
}

export function TraeAccountsPage({ platformId = 'trae' }: TraeAccountsPageProps) {
  const platformConfig = TRAE_PLATFORM_PAGE_CONFIG[platformId];
  const isCnPlatform = platformId === 'trae_cn' || platformId === 'trae_solo_cn';
  const filterPersistenceScopeSeed = platformConfig.platformKey;
  const targetFilterPersistenceScope = normalizeAccountsOverviewScope(filterPersistenceScopeSeed);
  const [activeTab, setActiveTab] = useState<PlatformOverviewTab>('overview');
  const [showCheckinModal, setShowCheckinModal] = useState(false);
  const [filterTypes, setFilterTypes] = useAccountsOverviewFilterState<string[]>(targetFilterPersistenceScope, FILTER_TYPES_FIELD, () =>
    readAccountsOverviewFilterPersistenceEnabled(targetFilterPersistenceScope)
      ? readAccountsOverviewFilterStringArray(targetFilterPersistenceScope, FILTER_TYPES_FIELD)
      : [],
  );
  const untaggedKey = '__untagged__';

  const store = useTraeAccountStore();
  const platformAccounts = useMemo(
    () => store.accounts.filter((account) => getTraeAccountPlatformId(account) === platformId),
    [platformId, store.accounts],
  );
  const [currentAccountIds, setCurrentAccountIds] =
    useState<Partial<Record<TraePlatformId, string | null>>>({});
  const currentReadVersion = useRef<Partial<Record<TraePlatformId, number>>>({});
  const targetCurrentAccountId = currentAccountIds[platformId] ?? null;
  const setTargetCurrentAccountId = useCallback((accountId: string | null) => {
    currentReadVersion.current[platformId] = (currentReadVersion.current[platformId] ?? 0) + 1;
    setCurrentAccountIds(previous => ({ ...previous, [platformId]: accountId?.trim() || null }));
  }, [platformId]);

  const loadTargetCurrentAccountId = useCallback(async () => {
    const requestVersion = (currentReadVersion.current[platformId] ?? 0) + 1;
    currentReadVersion.current[platformId] = requestVersion;
    try {
      const id = await traeService.getTraeCurrentAccountId(platformId);
      if (currentReadVersion.current[platformId] === requestVersion) {
        setTargetCurrentAccountId(id);
      }
    } catch (error) {
      console.warn('[Trae Accounts] Failed to load target current account:', error);
    }
  }, [platformId, setTargetCurrentAccountId]);

  useEffect(() => {
    void loadTargetCurrentAccountId();
  }, [loadTargetCurrentAccountId, platformAccounts.length]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<AccountSyncEventPayload>(CURRENT_ACCOUNT_CHANGED_EVENT, ({ payload }) => {
      if (payload.platformId === platformId) void loadTargetCurrentAccountId();
    }).then(stop => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(error => console.warn('[Trae Accounts] Failed to listen for current account changes:', error));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [platformId, loadTargetCurrentAccountId]);

  const pageStore = useMemo(
    () => ({
      accounts: platformAccounts,
      currentAccountId: targetCurrentAccountId,
      loading: store.loading,
      error: store.error,
      fetchAccounts: store.fetchAccounts,
      fetchCurrentAccountId: () => traeService.getTraeCurrentAccountId(platformId),
      deleteAccounts: store.deleteAccounts,
      refreshToken: store.refreshToken,
      refreshAllTokens: store.refreshAllTokens,
      setCurrentAccountId: setTargetCurrentAccountId,
      updateAccountTags: store.updateAccountTags,
    }),
    [
      platformId,
      setTargetCurrentAccountId,
      store.deleteAccounts,
      store.error,
      store.fetchAccounts,
      store.loading,
      store.refreshAllTokens,
      store.refreshToken,
      store.updateAccountTags,
      targetCurrentAccountId,
      platformAccounts,
    ],
  );
  const dataService = useMemo(
    () => ({
      importFromJson: traeService.importTraeFromJson,
      importFromLocal: async () => {
        const imported = await traeService.importTraeFromLocal(platformId);
        await loadTargetCurrentAccountId();
        return imported;
      },
      exportAccounts: traeService.exportTraeAccounts,
      injectToVSCode: (accountId: string) => traeService.injectTraeAccount(accountId, platformId),
    }),
    [loadTargetCurrentAccountId, platformId],
  );

  const page = useProviderAccountsPage<TraeAccount>({
    platformKey: platformConfig.platformKey,
    oauthLogPrefix: 'TraeOAuth',
    flowNoticeCollapsedKey: platformConfig.flowNoticeCollapsedKey,
    exportFilePrefix: platformConfig.exportFilePrefix,
    store: pageStore,
    oauthService: {
      startLogin: () => traeService.traeOauthLoginStart(platformId),
      completeLogin: (loginId: string) =>
        traeService.traeOauthLoginComplete(loginId, platformId),
      cancelLogin: (loginId?: string) =>
        traeService.traeOauthLoginCancel(loginId, platformId),
      submitCallbackUrl: (loginId: string, callbackUrl: string) =>
        traeService.traeOauthSubmitCallbackUrl(loginId, callbackUrl, platformId),
    },
    dataService,
    getDisplayEmail: getTraeAccountSwitchLabel,
  });

  const {
    t,
    maskAccountText,
    privacyModeEnabled,
    togglePrivacyMode,
    viewMode,
    setViewMode,
    searchQuery,
    setSearchQuery,
    sortBy,
    setSortBy,
    sortDirection,
    setSortDirection,
    selected,
    toggleSelect,
    toggleSelectAll,
    tagFilter,
    groupByTag,
    setGroupByTag,
    showTagFilter,
    setShowTagFilter,
    showTagModal,
    setShowTagModal,
    tagFilterRef,
    availableTags,
    toggleTagFilterValue,
    clearTagFilter,
    tagDeleteConfirm,
    tagDeleteConfirmError,
    tagDeleteConfirmErrorScrollKey,
    setTagDeleteConfirm,
    deletingTag,
    requestDeleteTag,
    confirmDeleteTag,
    openTagModal,
    handleSaveTags,
    refreshing,
    refreshingAll,
    injecting,
    handleRefresh,
    handleRefreshAll,
    handleDelete,
    handleBatchDelete,
    deleteConfirm,
    deleteConfirmError,
    deleteConfirmErrorScrollKey,
    setDeleteConfirm,
    deleting,
    confirmDelete,
    message,
    setMessage,
    exporting,
    handleExport,
    handleExportByIds,
    getScopedSelectedCount,
    showExportModal, exportBatch,
    closeExportModal,
    exportJsonContent,
    exportJsonHidden,
    toggleExportJsonHidden,
    exportJsonCopied,
    copyExportJson,
    savingExportJson,
    saveExportJson,
    exportSavedPath,
    canOpenExportSavedDirectory,
    openExportSavedDirectory,
    copyExportSavedPath,
    exportPathCopied,
    showAddModal,
    addTab,
    addStatus,
    addMessage,
    tokenInput,
    setTokenInput,
    importing,
    openAddModal,
    closeAddModal,
    handleTokenImport,
    handleImportJsonFile,
    handleImportFromLocal,
    handlePickImportFile,
    importFileInputRef,
    handleInjectToVSCode,
    oauthUrl,
    oauthUrlCopied,
    oauthMeta,
    oauthPrepareError,
    oauthCompleteError,
    oauthPolling,
    oauthTimedOut,
    oauthManualCallbackInput,
    setOauthManualCallbackInput,
    oauthManualCallbackSubmitting,
    oauthManualCallbackError,
    oauthSupportsManualCallback,
    handleCopyOauthUrl,
    handleRetryOauth,
    handleSubmitOauthCallbackUrl,
    isFlowNoticeCollapsed,
    setIsFlowNoticeCollapsed,
    currentAccountId,
    formatDate,
    normalizeTag,
  } = page;
  const platformLabel = getPlatformLabel(platformId, t);

  const grouping = usePlatformAccountGroups(platformId, () => toggleSelectAll(Array.from(selected)));

  const toggleFilterTypeValue = useCallback((value: string) => {
    setFilterTypes((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value];
    });
  }, []);

  const clearFilterTypes = useCallback(() => {
    setFilterTypes([]);
  }, []);

  const accounts = platformAccounts;
  const loading = store.loading;
  const fetchAccounts = store.fetchAccounts;

  // 后台自动签到成功后会刷新额度：重取账号列表，避免积分停在旧值
  useEffect(() => {
    if (!isCnPlatform) {
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen(TRAE_AUTO_CHECKIN_ACCOUNTS_CHANGED_EVENT, () => {
      void fetchAccounts();
    })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
        } else {
          unlisten = stopListening;
        }
      })
      .catch((err) => {
        console.warn('[TraeAutoCheckin] 监听后台签到完成事件失败:', err);
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [fetchAccounts, isCnPlatform]);

  const isAbnormalAccount = useCallback(
    (account: TraeAccount) => (account.status || '').toLowerCase() === 'error',
    [],
  );

  const tierSummary = useMemo(() => {
    const counts = new Map<string, number>();
    accounts.forEach((account) => {
      const plan = getTraePlanBadge(account);
      counts.set(plan, (counts.get(plan) ?? 0) + 1);
    });
    const validCount = accounts.reduce(
      (count, account) => (isAbnormalAccount(account) ? count : count + 1),
      0,
    );

    return {
      all: accounts.length,
      validCount,
      entries: Array.from(counts.entries()).sort(([left], [right]) => left.localeCompare(right)),
    };
  }, [accounts, isAbnormalAccount]);

  useEffect(() => {
    const allowed = new Set(tierSummary.entries.map(([plan]) => plan));
    allowed.add(VALID_ACCOUNTS_FILTER_VALUE);
    setFilterTypes((prev) => {
      const next = prev.filter((value) => allowed.has(value));
      return next.length === prev.length ? prev : next;
    });
  }, [tierSummary.entries]);

  const tierFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () => [
      ...tierSummary.entries.map(([plan, count]) => ({
        value: plan,
        label: `${plan} (${count})`,
      })),
      buildValidAccountsFilterOption(t, tierSummary.validCount),
    ],
    [t, tierSummary.entries, tierSummary.validCount],
  );

  const compareAccountsBySort = useCallback(
    (left: TraeAccount, right: TraeAccount) => {
      const currentFirstDiff = compareCurrentAccountFirst(left.id, right.id, currentAccountId);
      if (currentFirstDiff !== 0) {
        return currentFirstDiff;
      }

      if (sortBy === 'plan') {
        const diff = getTraePlanBadge(left).localeCompare(getTraePlanBadge(right));
        return sortDirection === 'desc' ? -diff : diff;
      }

      if (sortBy === 'quota') {
        const leftPercent = getTraeUsage(left).usedPercent ?? -1;
        const rightPercent = getTraeUsage(right).usedPercent ?? -1;
        const diff = leftPercent - rightPercent;
        return sortDirection === 'desc' ? -diff : diff;
      }

      const diff = left.created_at - right.created_at;
      return sortDirection === 'desc' ? -diff : diff;
    },
    [currentAccountId, sortBy, sortDirection],
  );

  const sortedAccountsForInstances = useMemo(
    () => [...accounts].sort(compareAccountsBySort),
    [accounts, compareAccountsBySort],
  );

  const filteredAccounts = useMemo(() => {
    let result = [...accounts];
    if (grouping.activeGroupId) {
      result = grouping.filterAccountsByGroup(result);
    }
    const query = searchQuery.trim().toLowerCase();

    if (query) {
      result = result.filter((account) => {
        const searchText = [
          getTraeAccountDisplayName(account),
          getTraeAccountDisplayEmail(account),
          getTraeLoginProvider(account) ?? '',
          account.user_id ?? '',
          account.nickname ?? '',
          account.id,
          getTraePlanBadge(account),
        ]
          .join(' ')
          .toLowerCase();
        return searchText.includes(query);
      });
    }

    if (filterTypes.length > 0) {
      const { requireValidAccounts, selectedTypes } = splitValidityFilterValues(filterTypes);
      if (requireValidAccounts) {
        result = result.filter((account) => !isAbnormalAccount(account));
      }
      if (selectedTypes.size > 0) {
        result = result.filter((account) => selectedTypes.has(getTraePlanBadge(account)));
      }
    }

    if (tagFilter.length > 0) {
      const selectedTags = new Set(tagFilter.map(normalizeTag));
      result = result.filter((account) =>
        (account.tags || []).map(normalizeTag).some((tag) => selectedTags.has(tag)),
      );
    }

    result.sort(compareAccountsBySort);
    return result;
  }, [accounts, grouping.activeGroupId, grouping.filterAccountsByGroup, compareAccountsBySort, filterTypes, isAbnormalAccount, normalizeTag, searchQuery, tagFilter]);

  const filteredIds = useMemo(() => filteredAccounts.map((account) => account.id), [filteredAccounts]);
  const exportSelectionCount = getScopedSelectedCount(filteredIds);
  const pagination = usePagination({
    items: filteredAccounts,
    storageKey: buildPaginationPageSizeStorageKey(platformConfig.platformKey),
  });
  const paginatedAccounts = pagination.pageItems;
  const paginatedIds = useMemo(() => paginatedAccounts.map((account) => account.id), [paginatedAccounts]);
  const isAllPaginatedSelected = useMemo(
    () => isEveryIdSelected(selected, paginatedIds),
    [paginatedIds, selected],
  );

  const groupedAccounts = useMemo(() => {
    if (!groupByTag) return [] as Array<[string, TraeAccount[]]>;

    const groups = new Map<string, TraeAccount[]>();
    const selectedTags = new Set(tagFilter.map(normalizeTag));

    filteredAccounts.forEach((account) => {
      const normalizedTags = (account.tags || []).map(normalizeTag).filter(Boolean);
      const matchedTags =
        selectedTags.size > 0
          ? normalizedTags.filter((tag) => selectedTags.has(tag))
          : normalizedTags;

      if (matchedTags.length === 0) {
        if (!groups.has(untaggedKey)) groups.set(untaggedKey, []);
        groups.get(untaggedKey)?.push(account);
        return;
      }

      matchedTags.forEach((tag) => {
        if (!groups.has(tag)) groups.set(tag, []);
        groups.get(tag)?.push(account);
      });
    });

    return Array.from(groups.entries()).sort(([left], [right]) => {
      if (left === untaggedKey) return -1;
      if (right === untaggedKey) return 1;
      return left.localeCompare(right);
    });
  }, [filteredAccounts, groupByTag, normalizeTag, tagFilter]);

  const paginatedGroupedAccounts = useMemo(
    () => buildPaginatedGroups(groupedAccounts, paginatedAccounts),
    [groupedAccounts, paginatedAccounts],
  );

  const resolveGroupLabel = useCallback(
    (groupKey: string) =>
      groupKey === untaggedKey ? t('accounts.defaultGroup', '默认分组') : groupKey,
    [t],
  );

  const resolveQuotaSummary = useCallback(
    (account: TraeAccount): TraeQuotaSummary => {
      const usage = getTraeUsage(account);
      const isCnAccount =
        platformId === 'trae_cn' ||
        platformId === 'trae_solo_cn' ||
        isTraeCnAccountPlatform(account);
      const percentage =
        typeof usage.usedPercent === 'number' && Number.isFinite(usage.usedPercent)
          ? Math.max(0, Math.min(100, Math.round(usage.usedPercent)))
          : null;

      if (usage.usageModel === 'credits') {
        const known = usage.creditsUnlimited || usage.creditsRemaining != null || usage.creditsUsed != null;
        const costText = usage.creditsUnlimited
          ? t('common.shared.quota.unlimited')
          : t('trae.quota.creditsLeft', { value: formatNumber(usage.creditsRemaining) });
        return {
          percentage, percentageText: usage.creditsUnlimited ? t('common.shared.quota.unlimited') : percentage == null ? '--' : `${percentage}%`,
          quotaClass: computeQuotaClass(percentage),
          costText,
          statusText: !known ? t('trae.quota.statusUnknown') : usage.usageExhausted
            ? t('trae.quota.statusExhaustedFree') : t('trae.quota.statusSynced'),
          statusTone: !known ? 'unknown' : usage.usageExhausted ? 'warning' : 'normal',
          resetText: usage.resetAt ? t('trae.quota.resetAt', { date: formatTraeResetAt(usage.resetAt) }) : t('trae.quota.resetUnknown'),
          bonusText: '', packageText: '', payAsYouGoText: '',
        };
      }

      const isFreePlan = (usage.identityStr ?? account.plan_type ?? '')
        .trim()
        .toLowerCase()
        .includes('free');

      const hasUsageRaw = account.trae_usage_raw != null || account.trae_entitlement_raw != null;
      const hasFastRequest =
        usage.usageModel === 'fast_request' && usage.fastRequestAvailable != null;
      const formatFastTimes = (value: number) =>
        value === -1
          ? t('trae.quota.fastUnlimited', '无限次')
          : t('trae.quota.fastTimes', '{{count}} 次', {
              count: value,
            });

      // CN：优先速通次数展示，无可靠剩余时不猜测（对齐社区 #1281）
      let costText: string;
      if (isCnAccount) {
        if (hasFastRequest) {
          costText = t('trae.quota.fastAvailable', '速通可用 {{times}}', {
            times: formatFastTimes(usage.fastRequestAvailable ?? 0),
          });
        } else if ((usage.fastRequestPerMonth ?? 0) > 0) {
          costText = t('trae.quota.fastPerMonth', '快请求/月：{{count}}', {
            count: usage.fastRequestPerMonth ?? 0,
          });
        } else if (isFreePlan) {
          costText = hasUsageRaw
            ? t('trae.quota.freeRemainingUnknown', '免费剩余：--')
            : t('trae.quota.usageUnknown', 'Usage: --');
        } else if (usage.spentUsd != null && usage.totalUsd != null && (usage.totalUsd ?? 0) > 0) {
          costText = t('trae.quota.usedOfTotal', {
            used: formatNumber(usage.spentUsd),
            total: formatNumber(usage.totalUsd),
            defaultValue: '${{used}} / ${{total}}',
          });
        } else {
          costText = hasUsageRaw
            ? t('trae.quota.timesRemainingUnknown', '剩余次数：--')
            : t('trae.quota.usageUnknown', 'Usage: --');
        }
      } else {
        costText =
          usage.spentUsd != null && usage.totalUsd != null
            ? t('trae.quota.usedOfTotal', {
                used: formatNumber(usage.spentUsd),
                total: formatNumber(usage.totalUsd),
                defaultValue: '${{used}} / ${{total}}',
              })
            : t('trae.quota.usageUnknown', 'Usage: --');
      }

      const statusTone: TraeQuotaSummary['statusTone'] = !hasUsageRaw
        ? 'unknown'
        : isCnAccount
          ? hasFastRequest
            ? usage.usageExhausted
              ? 'warning'
              : 'normal'
            : 'unknown'
          : usage.usageExhausted
            ? usage.payAsYouGoOpen && !isFreePlan
              ? 'normal'
              : 'warning'
            : 'normal';

      const statusText = !hasUsageRaw
        ? t('trae.quota.statusUnknown', 'Status: --')
        : isCnAccount
          ? hasFastRequest
            ? usage.usageExhausted
              ? t('trae.quota.statusExhaustedFree', 'Status: Usage exhausted, upgrade recommended')
              : t('trae.quota.statusSynced', '状态：已同步')
            : t('trae.quota.statusSyncedPending', '状态：已同步，剩余额待确认')
          : usage.usageExhausted
            ? isFreePlan
              ? t(
                  'trae.quota.statusExhaustedFree',
                  'Status: Usage exhausted, upgrade recommended',
                )
              : usage.payAsYouGoOpen
                ? t('trae.quota.statusNormal', 'Status: Normal')
                : t(
                    'trae.quota.statusExhaustedPro',
                    'Status: Usage exhausted, upgrade or enable on-demand usage',
                  )
            : t('trae.quota.statusNormal', 'Status: Normal');

      const bonusText = isCnAccount
        ? hasFastRequest
          ? ''
          : (usage.fastRequestPerMonth ?? 0) > 0
            ? t('trae.quota.fastChannelPerMonth', '快通道: {{count}}/月', {
                count: usage.fastRequestPerMonth ?? 0,
              })
            : usage.canGetExpressStatus != null
              ? t('trae.quota.fastChannelStatus', '快通道: {{status}}', {
                  status: usage.canGetExpressStatus,
                })
              : t('trae.quota.bonusEmpty', 'Bonus: --')
        : (usage.bonusUsage ?? 0) > 0
          ? t('trae.quota.bonusUsed', {
              amount: formatTraeMoney(usage.bonusUsage),
              defaultValue: 'Bonus: +{{amount}}',
            })
          : (usage.bonusQuota ?? 0) > 0
            ? t('trae.quota.bonusIncluded', 'Bonus: Included')
            : t('trae.quota.bonusEmpty', 'Bonus: --');

      const packageText = isCnAccount
        ? usage.hasSoloPackage || usage.hasPackage
          ? usage.soloParallelLimit != null
            ? t('trae.quota.soloParallel', '权益包: Solo 并发 {{count}}', {
                count: usage.soloParallelLimit,
              })
            : t('trae.quota.packageAvailable', 'Package: Available')
          : t('trae.quota.packageEmpty', 'Package: --')
        : usage.hasPackage
          ? usage.consumingProductType === TRAE_PRODUCT_TYPE.PACKAGE
            ? t('trae.quota.packageConsuming', 'Package: Consuming')
            : t('trae.quota.packageAvailable', 'Package: Available')
          : t('trae.quota.packageEmpty', 'Package: --');

      return {
        percentage: isCnAccount && !hasFastRequest && usage.usageModel !== 'usd' ? null : percentage,
        percentageText:
          isCnAccount && !hasFastRequest && usage.usageModel !== 'usd'
            ? '--'
            : percentage == null
              ? '--'
              : `${percentage}%`,
        quotaClass: computeQuotaClass(
          isCnAccount && !hasFastRequest && usage.usageModel !== 'usd' ? null : percentage,
        ),
        costText,
        statusText,
        statusTone,
        bonusText,
        resetText:
          (usage.resetAt ?? account.plan_reset_at ?? null) != null
            ? t('trae.quota.resetAt', {
                date: formatTraeResetAt(usage.resetAt ?? account.plan_reset_at ?? 0),
                defaultValue: '重置时间：{{date}}',
              })
            : t('trae.quota.resetUnknown', '重置时间未知'),
        packageText,
        payAsYouGoText: isCnAccount
          ? t('trae.quota.payAsYouGoEmpty', 'On-Demand Usage: --')
          : usage.payAsYouGoOpen
            ? usage.consumingProductType === TRAE_PRODUCT_TYPE.PAY_GO
              ? t('trae.quota.payAsYouGoConsuming', 'On-Demand Usage: Consuming')
              : t('trae.quota.payAsYouGoEnabled', 'On-Demand Usage: Enabled')
            : t('trae.quota.payAsYouGoEmpty', 'On-Demand Usage: --'),
      };
    },
    [platformId, t],
  );

  const resolveDisplayName = useCallback(
    (account: TraeAccount) => getTraeAccountDisplayName(account),
    [],
  );

  const resolveDisplayEmail = useCallback(
    (account: TraeAccount) => getTraeAccountDisplayEmail(account),
    [],
  );

  const resolveSignedInWithText = useCallback(
    (account: TraeAccount) => {
      const provider = getTraeLoginProvider(account) ?? t('kiro.account.providerUnknown', 'Unknown');
      return t('kiro.account.signedInWith', {
        provider,
        defaultValue: 'Signed in with {{provider}}',
      });
    },
    [t],
  );

  const resolveSingleExportBaseName = useCallback(
    (account: TraeAccount) => {
      const display = resolveDisplayEmail(account);
      const atIndex = display.indexOf('@');
      return atIndex > 0 ? display.slice(0, atIndex) : display;
    },
    [resolveDisplayEmail],
  );

  const renderCompactQuota = useCallback(
    (quota: TraeQuotaSummary, variant: 'card' | 'table' = 'card') => {
      const labelClass = variant === 'table' ? 'quota-name' : 'quota-label';
      const valueClass = variant === 'table' ? 'quota-value' : 'quota-pct';
      const trackClass = variant === 'table' ? 'quota-progress-track' : 'quota-bar-track';
      const barClass = variant === 'table' ? 'quota-progress-bar' : 'quota-bar';
      const metaPills = [quota.bonusText, quota.packageText, quota.payAsYouGoText];

      return (
        <div className={`quota-item trae-compact-quota ${variant === 'table' ? 'is-table windsurf-table-credit-item' : 'is-card'}`}>
          <div className="quota-header trae-compact-quota-header">
            <span className={labelClass}>{t('instances.labels.quota', '配额')}</span>
            <div className="trae-compact-quota-main">
              <span className="trae-compact-quota-total" title={quota.costText}>
                {quota.costText}
              </span>
              <span className={`${valueClass} ${quota.quotaClass}`}>{quota.percentageText}</span>
            </div>
          </div>
          <div className={trackClass}>
            <div
              className={`${barClass} ${quota.quotaClass}`}
              style={{ width: `${Math.min(quota.percentage ?? 0, 100)}%` }}
            />
          </div>
          <div className="trae-compact-quota-meta-row">
            <span className={`trae-compact-quota-status ${quota.statusTone}`} title={quota.statusText}>
              {quota.statusText}
            </span>
            <span className="trae-compact-quota-reset" title={quota.resetText}>
              {quota.resetText}
            </span>
          </div>
          <div className="trae-compact-quota-pills">
            {metaPills.map((text, index) => (
              <span key={`${variant}-meta-${index}`} className="pill pill-secondary trae-compact-quota-pill" title={text}>
                {text}
              </span>
            ))}
          </div>
        </div>
      );
    },
    [t],
  );

  const isCnAccount = useCallback(
    (account: TraeAccount) =>
      platformId === 'trae_cn' ||
      platformId === 'trae_solo_cn' ||
      isTraeCnAccountPlatform(account),
    [platformId],
  );

  const formatTraeCreditDateTime = useCallback((timeMs: number | null) => {
    if (timeMs == null || !Number.isFinite(timeMs)) return '';
    return formatTraeResetAt(Math.floor(timeMs / 1000));
  }, []);

  // CN 积分账号按 CodeBuddy CN 的积分分组组件渲染；CN 遗留 fast_request/unknown 及国际站沿用紧凑配额卡
  const renderAccountQuota = useCallback(
    (account: TraeAccount, variant: 'card' | 'table') => {
      if (isCnAccount(account)) {
        const usage = getTraeUsage(account);
        if (usage.usageModel === 'credits') {
          const remaining = usage.creditsUnlimited
            ? t('common.shared.quota.unlimited')
            : formatNumber(usage.creditsRemaining);
          return (
            <div className="workbuddy-credits-summary">
              <div className="workbuddy-credit-balance-value">
                <span>{t('workbuddy.credits.total')}</span>
                <strong>{remaining}</strong>
              </div>
              <CodeBuddyQuotaCategoryList
                groups={getTraeCreditCategoryGroups(
                  account,
                  t as (key: string, defaultValue?: string) => string,
                )}
                formatNumber={formatNumber}
                formatDateTime={formatTraeCreditDateTime}
              />
            </div>
          );
        }
      }
      if (!hasTraeQuotaData(account)) {
        return <div className="quota-empty">{t('common.shared.quota.noData', '暂无配额数据')}</div>;
      }
      return renderCompactQuota(resolveQuotaSummary(account), variant);
    },
    [formatTraeCreditDateTime, isCnAccount, renderCompactQuota, resolveQuotaSummary, t],
  );

  const renderGridCards = useCallback(
    (items: TraeAccount[], groupKey?: string) =>
      items.map((account) => {
        const displayName = resolveDisplayName(account);
        const displayEmail = resolveDisplayEmail(account);
        const showDisplayEmail = displayEmail !== 'unknown' && displayEmail !== displayName;
        const { label: planLabel, className: planClass } = getTraePlanPresentation(account);
        const accountTags = (account.tags || []).map((tag) => tag.trim()).filter(Boolean);
        const visibleTags = accountTags.slice(0, 2);
        const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
        const isSelected = selected.has(account.id);
        const isCurrent = currentAccountId === account.id;
        const hasStatusError = (account.status || '').toLowerCase() === 'error';
        const statusTitle = account.status_reason || t('accounts.status.refreshFailed', '刷新失败');
        const signedInWithText = resolveSignedInWithText(account);
        const userIdText = account.user_id || '--';
        const quotaError = account.quota_query_last_error?.trim();

        return (
          <AccountCard
            key={groupKey ? `${groupKey}-${account.id}` : account.id}
            className={`ghcp-account-card ${isCurrent ? 'current' : ''} ${isSelected ? 'selected' : ''}`}
          >
            <div className="card-top">
              <div className="card-select">
                <input
                  type="checkbox"
                  checked={isSelected}
                  onChange={() => toggleSelect(account.id)}
                />
              </div>
              <span className="account-email" title={maskAccountText(displayName)}>
                {maskAccountText(displayName)}
              </span>
              {planLabel && planLabel !== 'UNKNOWN' && (
                <span className={`tier-badge ${planClass} raw-value`} title={planLabel}>{planLabel}</span>
              )}
              {isCurrent && (
                <span className="current-tag">{t('accounts.status.current', '当前')}</span>
              )}
              {hasStatusError && (
                <span className="status-pill warning" title={statusTitle}>
                  <CircleAlert size={12} />
                  {t('accounts.status.refreshFailed', '刷新失败')}
                </span>
              )}
              {quotaError && (
                <span className="status-pill warning" title={quotaError}>
                  <CircleAlert size={12} />
                  {t('common.shared.quota.queryFailed', '配额查询失败')}
                </span>
              )}
            </div>
            {isProviderProxyPlatform(platformId) && (
              <div className="provider-account-proxy-row">
                <ProviderAccountProxyButton platform={platformId} accountId={account.id} />
              </div>
            )}

            <div className="account-sub-line">
              <span className="kiro-table-subline">
                {showDisplayEmail && (
                  <>
                    {maskAccountText(displayEmail)}
                    {' | '}
                  </>
                )}
                {signedInWithText} | {t('kiro.account.userId', 'User ID')}: {maskAccountText(userIdText)}
              </span>
            </div>

            {accountTags.length > 0 && (
              <div className="card-tags">
                {visibleTags.map((tag, index) => (
                  <span key={`${account.id}-${tag}-${index}`} className="tag-pill">
                    {tag}
                  </span>
                ))}
                {moreTagCount > 0 && <span className="tag-pill more">+{moreTagCount}</span>}
              </div>
            )}

            <div className="ghcp-quota-section">
              {renderAccountQuota(account, 'card')}
            </div>

            <div className="card-footer">
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} createdAt={account.created_at} formatDate={formatDate} />
              <div className="card-actions">
                <button
                  className="card-action-btn success"
                  data-guide-use={account.id} onClick={() => handleInjectToVSCode?.(account.id)}
                  disabled={injecting === account.id}
                  title={t('dashboard.switch', '切换')}
                >
                  {injecting === account.id ? (
                    <RefreshCw size={14} className="loading-spinner" />
                  ) : (
                    <Play size={14} />
                  )}
                </button>
                <button
                  className="card-action-btn"
                  onClick={() => openTagModal(account.id)}
                  title={t('accounts.editTags', '编辑标签')}
                >
                  <Tag size={14} />
                </button>
                <button
                  className="card-action-btn"
                  onClick={() => handleRefresh(account.id)}
                  disabled={refreshing === account.id}
                  title={t('common.refresh', '刷新')}
                >
                  <RotateCw
                    size={14}
                    className={refreshing === account.id ? 'loading-spinner' : ''}
                  />
                </button>
                <button
                  className="card-action-btn export-btn"
                  onClick={() =>
                    handleExportByIds([account.id], resolveSingleExportBaseName(account))
                  }
                  title={t('common.shared.export.title', '导出')}
                >
                  <Upload size={14} />
                </button>
                <button
                  className="card-action-btn danger"
                  onClick={() => handleDelete(account.id)}
                  title={t('common.delete', '删除')}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </div>
          </AccountCard>
        );
      }),
    [
      currentAccountId,
      formatDate,
      handleDelete,
      handleExportByIds,
      handleInjectToVSCode,
      handleRefresh,
      injecting,
      maskAccountText,
      openTagModal,
      refreshing,
      renderAccountQuota,
      resolveDisplayName,
      resolveDisplayEmail,
      resolveSignedInWithText,
      resolveSingleExportBaseName,
      selected,
      t,
      toggleSelect,
    ],
  );

  const renderTableRows = useCallback(
    (items: TraeAccount[], groupKey?: string) =>
      items.map((account) => {
        const displayName = resolveDisplayName(account);
        const displayEmail = resolveDisplayEmail(account);
        const showDisplayEmail = displayEmail !== 'unknown' && displayEmail !== displayName;
        const { label: planLabel, className: planClass } = getTraePlanPresentation(account);
        const accountTags = (account.tags || []).map((tag) => tag.trim()).filter(Boolean);
        const visibleTags = accountTags.slice(0, 3);
        const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
        const isCurrent = currentAccountId === account.id;
        const hasStatusError = (account.status || '').toLowerCase() === 'error';
        const statusTitle = account.status_reason || t('accounts.status.refreshFailed', '刷新失败');
        const signedInWithText = resolveSignedInWithText(account);
        const userIdText = account.user_id || '--';
        const quotaError = account.quota_query_last_error?.trim();

        return (
          <tr key={groupKey ? `${groupKey}-${account.id}` : account.id} className={isCurrent ? 'current' : ''}>
            <td>
              <input
                type="checkbox"
                checked={selected.has(account.id)}
                onChange={() => toggleSelect(account.id)}
              />
            </td>
            <td>
              <div className="account-cell">
                <div className="account-main-line">
                  <span className="account-email-text" title={maskAccountText(displayName)}>
                    {maskAccountText(displayName)}
                  </span>
                  {planLabel && planLabel !== 'UNKNOWN' && (
                    <span className={`tier-badge ${planClass} raw-value`} title={planLabel}>{planLabel}</span>
                  )}
                  {isCurrent && (
                    <span className="mini-tag current">{t('accounts.status.current', '当前')}</span>
                  )}
                </div>
                {hasStatusError && (
                  <div className="account-sub-line">
                    <span className="status-pill warning" title={statusTitle}>
                      <CircleAlert size={12} />
                      {t('accounts.status.refreshFailed', '刷新失败')}
                    </span>
                  </div>
                )}
                {quotaError && (
                  <div className="account-sub-line">
                    <span className="status-pill warning" title={quotaError}>
                      <CircleAlert size={12} />
                      {t('common.shared.quota.queryFailed', '配额查询失败')}
                    </span>
                  </div>
                )}
                <div className="account-sub-line">
                  <span className="kiro-table-subline">
                    {showDisplayEmail && (
                      <>
                        {maskAccountText(displayEmail)}
                        {' | '}
                      </>
                    )}
                    {signedInWithText} | {t('kiro.account.userId', 'User ID')}: {maskAccountText(userIdText)}
                  </span>
                </div>
                {accountTags.length > 0 && (
                  <div className="account-tags-inline">
                    {visibleTags.map((tag, index) => (
                      <span key={`${account.id}-tag-${tag}-${index}`} className="tag-pill">
                        {tag}
                      </span>
                    ))}
                    {moreTagCount > 0 && <span className="tag-pill more">+{moreTagCount}</span>}
                  </div>
                )}
              </div>
            </td>
            <td>
              {renderAccountQuota(account, 'table')}
            </td>
            <td>
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} createdAt={account.created_at} formatDate={formatDate} />
            </td>
            <td className="sticky-action-cell table-action-cell">
              <div className="action-buttons">
                <button
                  className="action-btn success"
                  data-guide-use={account.id} onClick={() => handleInjectToVSCode?.(account.id)}
                  disabled={injecting === account.id}
                  title={t('dashboard.switch', '切换')}
                >
                  {injecting === account.id ? (
                    <RefreshCw size={14} className="loading-spinner" />
                  ) : (
                    <Play size={14} />
                  )}
                </button>
                <button
                  className="action-btn"
                  onClick={() => handleRefresh(account.id)}
                  disabled={refreshing === account.id}
                  title={t('common.refresh', '刷新')}
                >
                  <RotateCw
                    size={14}
                    className={refreshing === account.id ? 'loading-spinner' : ''}
                  />
                </button>
                <ResponsiveDisclosure variant="row">
                  <button
                    className="action-btn"
                    onClick={() => openTagModal(account.id)}
                    title={t('accounts.editTags', '编辑标签')}
                  >
                    <Tag size={14} />
                  </button>
                  <button
                    className="action-btn"
                    onClick={() =>
                      handleExportByIds([account.id], resolveSingleExportBaseName(account))
                    }
                    title={t('common.shared.export.title', '导出')}
                  >
                    <Upload size={14} />
                  </button>
                  <button
                    className="action-btn danger"
                    onClick={() => handleDelete(account.id)}
                    title={t('common.delete', '删除')}
                  >
                    <Trash2 size={14} />
                  </button>
                </ResponsiveDisclosure>
              </div>
            </td>
          </tr>
        );
      }),
    [
      currentAccountId,
      formatDate,
      handleDelete,
      handleExportByIds,
      handleInjectToVSCode,
      handleRefresh,
      injecting,
      maskAccountText,
      openTagModal,
      refreshing,
      renderAccountQuota,
      resolveDisplayName,
      resolveDisplayEmail,
      resolveSignedInWithText,
      resolveSingleExportBaseName,
      selected,
      t,
      toggleSelect,
    ],
  );

  return (
    <div className="ghcp-accounts-page trae-accounts-page">
      <PlatformOverviewTabsHeader
        platform={platformId}
        active={activeTab}
        onTabChange={setActiveTab}
        tabs={undefined}
      />

      {activeTab === 'overview' && (
        <>
          <div
            className={`ghcp-flow-notice ${isFlowNoticeCollapsed ? 'collapsed' : ''}`}
            role="note"
            aria-live="polite"
          >
            <button
              type="button"
              className="ghcp-flow-notice-toggle"
              onClick={() => setIsFlowNoticeCollapsed((prev) => !prev)}
              aria-expanded={!isFlowNoticeCollapsed}
            >
              <div className="ghcp-flow-notice-title">
                <CircleAlert size={16} />
                <span>
                  {t('trae.flowNotice.titleWithPlatform', {
                    platform: platformLabel,
                    defaultValue: '{{platform}} 账号接入说明（点击展开/收起）',
                  })}
                </span>
              </div>
              <ChevronDown
                size={16}
                className={`ghcp-flow-notice-arrow ${isFlowNoticeCollapsed ? 'collapsed' : ''}`}
              />
            </button>
            {!isFlowNoticeCollapsed && (
              <div className="ghcp-flow-notice-body">
                <div className="ghcp-flow-notice-desc">
                  {t(
                    'trae.flowNotice.descWithPlatform',
                    {
                      platform: platformLabel,
                      defaultValue:
                        '支持 {{platform}} 官方 OAuth 授权、本机导入、JSON 导入与本地注入切号；切号过程按 {{platform}} 客户端真实落盘规则写回。',
                    },
                  )}
                </div>
                <ul className="ghcp-flow-notice-list">
                  <li>
                    {t(
                      'trae.flowNotice.permissionWithPlatform',
                      {
                        platform: platformLabel,
                        defaultValue:
                          '权限范围：读取并写入本机 {{platform}} 配置目录中的 storage.json 登录相关字段，用于账号导入、切号注入与套餐信息展示；所有数据仅在本机处理。',
                      },
                    )}
                  </li>
                  <li>
                    {t(
                      platformConfig.networkNoticeKey,
                      {
                        platform: platformLabel,
                        defaultValue:
                          '网络范围：{{platform}} OAuth 登录、令牌刷新和套餐查询会请求 Trae 官方接口；不会向第三方服务上传本地账号文件或原始存储内容。',
                      },
                    )}
                  </li>
                </ul>
              </div>
            )}
          </div>

          {message && (
            <div className={`message-bar ${message.tone === 'error' ? 'error' : 'success'}`}>
              {message.text}
              <button onClick={() => setMessage(null)} aria-label={t('common.close', '关闭')}>
                <X size={14} />
              </button>
            </div>
          )}

          <AccountOverviewToolbar>
            <div className="toolbar-left">
              <div className="search-box">
                <Search size={16} className="search-icon" />
                <input
                  type="text"
                  placeholder={t('common.shared.search')}
                  value={searchQuery}
                  onChange={(event) => setSearchQuery(event.target.value)}
                />
              </div>

              <div className="view-switcher">
                <button
                  className={`view-btn ${viewMode === 'list' ? 'active' : ''}`}
                  onClick={() => setViewMode('list')}
                  title={t('common.shared.view.list', '列表视图')}
                >
                  <List size={16} />
                </button>
                <button
                  className={`view-btn ${viewMode === 'grid' ? 'active' : ''}`}
                  onClick={() => setViewMode('grid')}
                  title={t('common.shared.view.grid', '卡片视图')}
                >
                  <LayoutGrid size={16} />
                </button>
              </div>

              <ResponsiveDisclosure variant="filters" label={(filterTypes.length + tagFilter.length) ? t('common.activeFilters', { count: filterTypes.length + tagFilter.length }) : t('accounts.filterLabel')} showLabel>
                <MultiSelectFilterDropdown
                  options={tierFilterOptions}
                  selectedValues={filterTypes}
                  allLabel={t('common.shared.filter.all', '全部 ({{count}})', { count: tierSummary.all })}
                  filterLabel={t('common.shared.filterLabel', '筛选')}
                  clearLabel={t('accounts.clearFilter', '清空筛选')}
                  emptyLabel={t('common.none', '暂无')}
                  ariaLabel={t('common.shared.filterLabel', '筛选')}
                  onToggleValue={toggleFilterTypeValue}
                  onClear={clearFilterTypes}
                />

                <div className="tag-filter" ref={tagFilterRef}>
                  <button
                    type="button"
                    className={`tag-filter-btn ${tagFilter.length > 0 ? 'active' : ''}`}
                    onClick={() => setShowTagFilter((prev) => !prev)}
                    aria-label={t('accounts.filterTags', '标签筛选')}
                  >
                    <Tag size={14} />
                    {tagFilter.length > 0
                      ? `${t('accounts.filterTagsCount', '标签')}(${tagFilter.length})`
                      : t('accounts.filterTags', '标签筛选')}
                  </button>
                  {showTagFilter && (
                    <div
                      ref={page.tagFilterPanelRef}
                      className={`tag-filter-panel ${page.tagFilterPanelPlacement === 'top' ? 'open-top' : ''}`}
                    >
                      {availableTags.length === 0 ? (
                        <div className="tag-filter-empty">
                          {t('accounts.noAvailableTags', '暂无可用标签')}
                        </div>
                      ) : (
                        <div className="tag-filter-options" style={page.tagFilterScrollContainerStyle}>
                          {availableTags.map((tag) => (
                            <label
                              key={tag}
                              className={`tag-filter-option ${tagFilter.includes(tag) ? 'selected' : ''}`}
                            >
                              <input
                                type="checkbox"
                                checked={tagFilter.includes(tag)}
                                onChange={() => toggleTagFilterValue(tag)}
                              />
                              <span className="tag-filter-name">{tag}</span>
                              <button
                                type="button"
                                className="tag-filter-delete"
                                onClick={(event) => {
                                  event.preventDefault();
                                  event.stopPropagation();
                                  requestDeleteTag(tag);
                                }}
                                aria-label={t('accounts.deleteTagAria', {
                                  tag,
                                  defaultValue: '删除标签 {{tag}}',
                                })}
                              >
                                <X size={12} />
                              </button>
                            </label>
                          ))}
                        </div>
                      )}
                      <div className="tag-filter-divider" />
                      <label className="tag-filter-group-toggle">
                        <input
                          type="checkbox"
                          checked={groupByTag}
                          onChange={(event) => setGroupByTag(event.target.checked)}
                        />
                        <span>{t('accounts.groupByTag', '按标签分组展示')}</span>
                      </label>
                      {(availableTags.length > 0 || tagFilter.length > 0) && (
                        <div className="tag-filter-actions">
                          {availableTags.length > 0 && (
                            <button
                              type="button"
                              className="tag-filter-action-btn"
                              disabled={availableTags.every((tag) => tagFilter.includes(tag))}
                              onClick={() => availableTags.forEach((tag) => { if (!tagFilter.includes(tag)) toggleTagFilterValue(tag); })}
                            >
                              {t('common.selectAll', '全选')}
                            </button>
                          )}
                          {tagFilter.length > 0 && (
                            <button type="button" className="tag-filter-clear" onClick={clearTagFilter}>
                              {t('accounts.clearFilter', '清空筛选')}
                            </button>
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </div>

                <SingleSelectFilterDropdown
                  value={TRAE_KNOWN_SORT_KEYS.includes(sortBy as (typeof TRAE_KNOWN_SORT_KEYS)[number]) ? sortBy : 'created_at'}
                  options={[
                    { value: 'created_at', label: t('accounts.sort.createdAt') },
                    { value: 'plan', label: t('accounts.sort.plan') },
                    { value: 'quota', label: t('accounts.sort.quota') },
                  ]}
                  ariaLabel={t('common.shared.sortLabel')}
                  icon={<ArrowDownWideNarrow size={14} />}
                  onChange={setSortBy}
                />

                <button
                  className="sort-direction-btn"
                  onClick={() => setSortDirection((prev) => (prev === 'desc' ? 'asc' : 'desc'))}
                  title={
                    sortDirection === 'desc'
                      ? t('common.shared.sort.descTooltip', '当前：降序，点击切换为升序')
                      : t('common.shared.sort.ascTooltip', '当前：升序，点击切换为降序')
                  }
                  aria-label={t('common.shared.sort.toggleDirection', '切换排序方向')}
                >
                  {sortDirection === 'desc' ? <ArrowDown size={15} /> : <ArrowUp size={15} />}
                </button>
              </ResponsiveDisclosure>
            </div>

            <div className="toolbar-right">
              <button data-guide-add
                className="btn btn-primary icon-only"
                onClick={() => openAddModal('oauth')}
                title={t('common.shared.addAccount')}
                aria-label={t('common.shared.addAccount')}
              >
                <Plus size={14} />
              </button>
              <AccountGuide platform={platformId} ready={page.guideReady}
                accounts={accounts} currentId={currentAccountId} items={filteredAccounts} pagination={pagination}
                open={showAddModal} close={closeAddModal} busy={addStatus === 'loading'} />
              <button
                className="btn btn-secondary icon-only"
                onClick={handleRefreshAll}
                disabled={refreshingAll || accounts.length === 0}
                title={t('common.shared.refreshAll', '刷新全部')}
                aria-label={t('common.shared.refreshAll', '刷新全部')}
              >
                <RefreshCw size={14} className={refreshingAll ? 'loading-spinner' : ''} />
              </button>
              <ResponsiveDisclosure>
                {isCnPlatform && (
                  <button
                    className="btn btn-secondary icon-only"
                    onClick={() => setShowCheckinModal(true)}
                    disabled={accounts.length === 0}
                    title={t('trae.checkin.modalTitle', '每日签到')}
                    aria-label={t('trae.checkin.modalTitle', '每日签到')}
                  >
                    <CalendarCheck size={14} />
                  </button>
                )}
                <button
                  className="btn btn-secondary icon-only"
                  onClick={togglePrivacyMode}
                  title={
                    privacyModeEnabled
                      ? t('privacy.showSensitive', '显示邮箱')
                      : t('privacy.hideSensitive', '隐藏邮箱')
                  }
                  aria-label={
                    privacyModeEnabled
                      ? t('privacy.showSensitive', '显示邮箱')
                      : t('privacy.hideSensitive', '隐藏邮箱')
                  }
                >
                  {privacyModeEnabled ? <EyeOff size={14} /> : <Eye size={14} />}
                </button>
                <button
                  className="btn btn-secondary icon-only"
                  onClick={() => openAddModal('import')}
                  disabled={importing}
                  title={t('common.shared.import.label', '导入')}
                  aria-label={t('common.shared.import.label', '导入')}
                >
                  <Download size={14} />
                </button>
                <button
                  className="btn btn-secondary export-btn icon-only"
                  onClick={() => void handleExport(filteredIds)}
                  disabled={exporting || filteredIds.length === 0}
                  title={
                    exportSelectionCount > 0
                      ? `${t('common.shared.export.title', '导出')} (${exportSelectionCount})`
                      : t('common.shared.export.title', '导出')
                  }
                  aria-label={
                    exportSelectionCount > 0
                      ? `${t('common.shared.export.title', '导出')} (${exportSelectionCount})`
                      : t('common.shared.export.title', '导出')
                  }
                >
                  <Upload size={14} />
                </button>
                <QuickSettingsPopover type={platformId} />
              </ResponsiveDisclosure>
            </div>
          </AccountOverviewToolbar>

          {(accounts.length > 0 || grouping.groups.length > 0) && (
            <AccountSelectionToolbar
              selectedCount={selected.size}
              allSelected={isAllPaginatedSelected}
              hasSelectedInScope={paginatedIds.some((id) => selected.has(id))}
              disabled={paginatedIds.length === 0}
              onToggleSelectAll={() => toggleSelectAll(paginatedIds)}
              onClearSelection={() => toggleSelectAll(Array.from(selected))}
              grouping={grouping}
              accounts={accounts}
              selectedIds={Array.from(selected)}
              actions={(
                <button
                  className="btn btn-danger icon-only"
                  onClick={handleBatchDelete}
                  title={`${t('common.delete', '删除')} (${selected.size})`}
                  aria-label={`${t('common.delete', '删除')} (${selected.size})`}
                >
                  <Trash2 size={14} />
                </button>
              )}
            />
          )}

          {loading && accounts.length === 0 ? (
            <div className="loading-container">
              <RefreshCw size={24} className="loading-spinner" />
              <p>{t('common.loading', '加载中...')}</p>
            </div>
          ) : accounts.length === 0 ? (
            <div className="empty-state">
              <Globe size={48} />
              <h3>{t('common.shared.empty.title', '暂无账号')}</h3>
              <p>
                {t('trae.empty.descriptionWithPlatform', {
                  platform: platformLabel,
                  defaultValue:
                    '点击“添加账号”开始管理您的 {{platform}} 账号，也可以从本机 {{platform}} 数据或 JSON 文件导入。',
                })}
              </p>
              <div style={{ display: 'flex', gap: '12px', justifyContent: 'center', marginTop: '16px' }}>
                <button className="btn btn-primary" onClick={() => openAddModal('oauth')}>
                  <Plus size={16} />
                  {t('common.shared.addAccount')}
                </button>
                <EmptyGuide platform={platformId} />
                <button
                  className="btn btn-secondary"
                  onClick={() =>
                    window.dispatchEvent(
                      new CustomEvent('app-request-navigate', { detail: 'manual' }),
                    )
                  }
                >
                  <BookOpen size={16} />
                  {t('manual.navTitle', '功能使用手册')}
                </button>
              </div>
            </div>
          ) : filteredAccounts.length === 0 ? (
            <div className="empty-state">
              <h3>{t('common.shared.noMatch.title', '没有匹配的账号')}</h3>
              <p>{t('common.shared.noMatch.desc', '请尝试调整搜索或筛选条件')}</p>
            </div>
          ) : viewMode === 'grid' ? (
        <div className="grid-view-container">
          {groupByTag ? (
              <div className="tag-group-list">
                {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
                  <div key={groupKey} className="tag-group-section">
                    <div className="tag-group-header">
                      <span className="tag-group-title">{resolveGroupLabel(groupKey)}</span>
                      <span className="tag-group-count">{totalCount}</span>
                    </div>
                    <div className="tag-group-grid ghcp-accounts-grid">
                      {renderGridCards(items, groupKey)}
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="ghcp-accounts-grid">{renderGridCards(paginatedAccounts)}</div>
            )}
        </div>
      ) : groupByTag ? (
            <div className="account-table-container grouped">
              <table className="account-table">
                <thead>
                  <tr>
                    <th style={{ width: 40 }}>
                      <input
                        type="checkbox"
                        checked={isAllPaginatedSelected}
                        onChange={() => toggleSelectAll(paginatedIds)}
                      />
                    </th>
                    <th style={{ width: 260 }}>{t('common.shared.columns.account')}</th>
                    <th>{t('instances.labels.quota', '配额')}</th>
                    <th style={{ width: 160 }}>{t('common.shared.columns.createdAt')}</th>
                    <th className="sticky-action-header table-action-header">
                      {t('common.shared.columns.actions')}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
                    <Fragment key={groupKey}>
                      <tr className="tag-group-row">
                        <td colSpan={5}>
                          <div className="tag-group-header">
                            <span className="tag-group-title">{resolveGroupLabel(groupKey)}</span>
                            <span className="tag-group-count">{totalCount}</span>
                          </div>
                        </td>
                      </tr>
                      {renderTableRows(items, groupKey)}
                    </Fragment>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <div className="account-table-container">
              <table className="account-table">
                <thead>
                  <tr>
                    <th style={{ width: 40 }}>
                      <input
                        type="checkbox"
                        checked={isAllPaginatedSelected}
                        onChange={() => toggleSelectAll(paginatedIds)}
                      />
                    </th>
                    <th style={{ width: 260 }}>{t('common.shared.columns.account')}</th>
                    <th>{t('instances.labels.quota', '配额')}</th>
                    <th style={{ width: 160 }}>{t('common.shared.columns.createdAt')}</th>
                    <th className="sticky-action-header table-action-header">
                      {t('common.shared.columns.actions')}
                    </th>
                  </tr>
                </thead>
                <tbody>{renderTableRows(paginatedAccounts)}</tbody>
              </table>
            </div>
          )}

          <PaginationControls
            totalItems={pagination.totalItems}
            currentPage={pagination.currentPage}
            totalPages={pagination.totalPages}
            pageSize={pagination.pageSize}
            pageSizeOptions={pagination.pageSizeOptions}
            rangeStart={pagination.rangeStart}
            rangeEnd={pagination.rangeEnd}
            canGoPrevious={pagination.canGoPrevious}
            canGoNext={pagination.canGoNext}
            onPageSizeChange={pagination.setPageSize}
            onPreviousPage={pagination.goToPreviousPage}
            onNextPage={pagination.goToNextPage}
          />

          {showAddModal && (
            <div className="modal-overlay">
              <div className="modal-content ghcp-add-modal platform-account-add-modal" onClick={(event) => event.stopPropagation()}>
                <div className="modal-header">
                  <h2>
                    {t('trae.addModal.titleWithPlatform', {
                      platform: platformLabel,
                      defaultValue: '添加 {{platform}} 账号',
                    })}
                  </h2>
                  <button
                    className="modal-close"
                    onClick={closeAddModal}
                    aria-label={t('common.close', '关闭')}
                  >
                    <X />
                  </button>
                </div>

                <div data-guide-methods className="modal-tabs">
                  <button
                    className={`modal-tab ${addTab === 'oauth' ? 'active' : ''}`}
                    onClick={() => openAddModal('oauth')}
                  >
                    <Globe size={14} />
                    {t('common.shared.addModal.oauth', 'OAuth 授权')}
                  </button>
                  <button
                    className={`modal-tab ${addTab === 'token' ? 'active' : ''}`}
                    onClick={() => openAddModal('token')}
                  >
                    <KeyRound size={14} />
                    {t('common.shared.addModal.token', 'Token / JSON')}
                  </button>
                  <button
                    className={`modal-tab ${addTab === 'import' ? 'active' : ''}`}
                    onClick={() => openAddModal('import')}
                  >
                    <Database size={14} />
                    {t('accounts.tabs.import', '导入')}
                  </button>
                </div>

                <div className="modal-body">
                  <MfaQuickCodeSelect />
                  {addTab === 'oauth' ? (
                    <div className="add-section">
                      <p className="section-desc">
                        {t('trae.oauth.descWithPlatform', {
                          platform: platformLabel,
                          defaultValue:
                            '点击下方按钮，在浏览器中完成 {{platform}} OAuth 授权登录。',
                        })}
                      </p>

                      {oauthPrepareError ? (
                        <div className="add-status error">
                          <CircleAlert size={16} />
                          <span>{oauthPrepareError}</span>
                          <button className="btn btn-sm btn-outline" onClick={handleRetryOauth}>
                            {t('common.shared.oauth.retry', '重新生成授权信息')}
                          </button>
                        </div>
                      ) : oauthUrl ? (
                        <div className="oauth-url-section">
                          <div className="oauth-link">
                            <label>{t('accounts.oauth.linkLabel', '授权链接')}</label>
                            <div className="oauth-url-box">
                              <input type="text" value={oauthUrl} readOnly />
                              <button onClick={handleCopyOauthUrl}>
                                {oauthUrlCopied ? <Check size={16} /> : <Copy size={16} />}
                              </button>
                            </div>
                          </div>
                          {oauthMeta && (
                            <p className="oauth-hint">
                              {t('common.shared.oauth.meta', '授权有效期：{{expires}}s；轮询间隔：{{interval}}s', {
                                expires: oauthMeta.expiresIn,
                                interval: oauthMeta.intervalSeconds,
                              })}
                            </p>
                          )}
                          <ExternalAuthorizationAction platform={platformId} url={oauthUrl} />
                          {oauthSupportsManualCallback && (
                            <div className="oauth-link">
                              <label>{t('common.shared.oauth.manualCallbackLabel', '手动输入回调地址')}</label>
                              <div className="oauth-url-box oauth-manual-input">
                                <input
                                  type="text"
                                  value={oauthManualCallbackInput}
                                  onChange={(e) => setOauthManualCallbackInput(e.target.value)}
                                  placeholder={t('common.shared.oauth.manualCallbackPlaceholder', '粘贴完整回调地址，例如：http://localhost:1455/auth/callback?code=...&state=...')}
                                />
                                <button
                                  className="oauth-copy-button"
                                  onClick={() => void handleSubmitOauthCallbackUrl()}
                                  disabled={oauthManualCallbackSubmitting || !oauthManualCallbackInput.trim()}
                                >
                                  {oauthManualCallbackSubmitting ? <RefreshCw size={16} className="loading-spinner" /> : <Check size={16} />}
                                  {t('accounts.oauth.continue', '我已授权，继续')}
                                </button>
                              </div>
                            </div>
                          )}
                          {oauthManualCallbackError && (
                            <div className="add-status error">
                              <CircleAlert size={16} />
                              <span>{oauthManualCallbackError}</span>
                            </div>
                          )}
                          {oauthPolling && (
                            <div className="add-status loading">
                              <RefreshCw size={16} className="loading-spinner" />
                              <span>{t('common.shared.oauth.waiting', '等待授权完成...')}</span>
                            </div>
                          )}
                          {oauthCompleteError && (
                            <div className="add-status error">
                              <CircleAlert size={16} />
                              <span>{oauthCompleteError}</span>
                              <button className="btn btn-sm btn-outline" onClick={handleRetryOauth}>
                                {oauthTimedOut
                                  ? t('common.shared.oauth.timeoutRetry', '刷新授权链接')
                                  : t('common.shared.oauth.retry', '重新生成授权信息')}
                              </button>
                            </div>
                          )}
                          <p className="oauth-hint">
                            {t(
                              'common.shared.oauth.hint',
                              'Once authorized, this window will update automatically',
                            )}
                          </p>
                        </div>
                      ) : (
                        <div className="oauth-loading">
                          <RefreshCw size={24} className="loading-spinner" />
                          <span>{t('common.shared.oauth.preparing', '正在准备授权信息...')}</span>
                        </div>
                      )}
                    </div>
                  ) : addTab === 'token' ? (
                    <div className="add-section">
                      <p className="section-desc">
                        {platformId === 'trae_cn' || platformId === 'trae_solo_cn'
                          ? t(
                              'trae.token.jsonOnlyDesc',
                              '粘贴完整 Trae CN 账号 JSON。暂不支持裸 Token，避免导入后无法稳定识别账号或写入不可用登录态。',
                            )
                          : t('accounts.importJsonHint', '导入由本工具导出的 Trae JSON 文件。')}
                      </p>
                      <textarea
                        className="token-input"
                        value={tokenInput}
                        onChange={(event) => setTokenInput(event.target.value)}
                        placeholder={
                          platformId === 'trae_cn' || platformId === 'trae_solo_cn'
                            ? t('trae.token.jsonOnlyPlaceholder', '粘贴完整 Trae CN JSON...')
                            : t('common.shared.token.placeholder', '粘贴 Token 或 JSON...')
                        }
                      />
                      <button
                        className="btn btn-primary btn-full"
                        onClick={() => void handleTokenImport()}
                        disabled={addStatus === 'loading' || !tokenInput.trim()}
                      >
                        {addStatus === 'loading' ? (
                          <RefreshCw size={16} className="loading-spinner" />
                        ) : (
                          <Download size={16} />
                        )}
                        {t('common.shared.token.import', '导入')}
                      </button>
                    </div>
                  ) : (
                    <div className="add-section">
                      <p className="section-desc">
                        {t('trae.import.localDescWithPlatform', {
                          platform: platformLabel,
                          defaultValue:
                            '支持从本机 {{platform}} 配置目录读取当前登录账号、套餐信息和配额缓存数据。',
                        })}
                      </p>
                      <button
                        className="btn btn-secondary btn-full"
                        onClick={() => handleImportFromLocal?.()}
                        disabled={importing}
                      >
                        {importing ? (
                          <RefreshCw size={16} className="loading-spinner" />
                        ) : (
                          <Database size={16} />
                        )}
                        {t('common.shared.addModal.import')}
                      </button>
                      <div className="oauth-hint" style={{ margin: '8px 0 4px' }}>
                        {t('common.shared.import.orJson', '或从 JSON 文件导入')}
                      </div>
                      <input
                        ref={importFileInputRef}
                        type="file"
                        accept=".json,application/json"
                        style={{ display: 'none' }}
                        onChange={(event) => {
                          const file = event.target.files?.[0];
                          event.target.value = '';
                          if (!file) return;
                          void handleImportJsonFile(file);
                        }}
                      />
                      <button
                        className="btn btn-primary btn-full"
                        onClick={handlePickImportFile}
                        disabled={importing}
                      >
                        {importing ? (
                          <RefreshCw size={16} className="loading-spinner" />
                        ) : (
                          <Upload size={16} />
                        )}
                        {t('common.shared.import.pickFile', '选择 JSON 文件导入')}
                      </button>
                    </div>
                  )}

                  {addStatus !== 'idle' && addMessage && (
                    <div className={`add-status ${addStatus}`}>
                      {addStatus === 'success' ? (
                        <Check size={16} />
                      ) : addStatus === 'loading' ? (
                        <RefreshCw size={16} className="loading-spinner" />
                      ) : (
                        <CircleAlert size={16} />
                      )}
                      <span>{addMessage}</span>
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}

          <ExportJsonModal
            isOpen={showExportModal}
            batch={exportBatch}
            title={`${t('common.shared.export.title', '导出')} JSON`}
            jsonContent={exportJsonContent}
            hidden={exportJsonHidden}
            copied={exportJsonCopied}
            saving={savingExportJson}
            savedPath={exportSavedPath}
            canOpenSavedDirectory={canOpenExportSavedDirectory}
            pathCopied={exportPathCopied}
            onClose={closeExportModal}
            onToggleHidden={toggleExportJsonHidden}
            onCopyJson={copyExportJson}
            onSaveJson={saveExportJson}
            onOpenSavedDirectory={openExportSavedDirectory}
            onCopySavedPath={copyExportSavedPath}
          />

          {deleteConfirm && (
            <div className="modal-overlay">
              <div className="modal" onClick={(event) => event.stopPropagation()}>
                <div className="modal-header">
                  <h2>{t('common.confirm', '确认')}</h2>
                  <button
                    className="modal-close"
                    onClick={() => !deleting && setDeleteConfirm(null)}
                    aria-label={t('common.close', '关闭')}
                  >
                    <X />
                  </button>
                </div>
                <div className="modal-body">
                  <ModalErrorMessage message={deleteConfirmError} scrollKey={deleteConfirmErrorScrollKey} />
                  <p>{deleteConfirm.message}</p>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setDeleteConfirm(null)}
                    disabled={deleting}
                  >
                    {t('common.cancel', '取消')}
                  </button>
                  <button className="btn btn-danger" onClick={confirmDelete} disabled={deleting}>
                    {t('common.confirm', '确认')}
                  </button>
                </div>
              </div>
            </div>
          )}

          {tagDeleteConfirm && (
            <div className="modal-overlay">
              <div className="modal" onClick={(event) => event.stopPropagation()}>
                <div className="modal-header">
                  <h2>{t('common.confirm', '确认')}</h2>
                  <button
                    className="modal-close"
                    onClick={() => !deletingTag && setTagDeleteConfirm(null)}
                    aria-label={t('common.close', '关闭')}
                  >
                    <X />
                  </button>
                </div>
                <div className="modal-body">
                  <ModalErrorMessage message={tagDeleteConfirmError} scrollKey={tagDeleteConfirmErrorScrollKey} />
                  <p>
                    {t(
                      'accounts.confirmDeleteTag',
                      'Delete tag "{{tag}}"? This tag will be removed from {{count}} accounts.',
                      {
                        tag: tagDeleteConfirm.tag,
                        count: tagDeleteConfirm.count,
                      },
                    )}
                  </p>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setTagDeleteConfirm(null)}
                    disabled={deletingTag}
                  >
                    {t('common.cancel', '取消')}
                  </button>
                  <button className="btn btn-danger" onClick={confirmDeleteTag} disabled={deletingTag}>
                    {deletingTag ? t('common.processing', '处理中...') : t('common.confirm', '确认')}
                  </button>
                </div>
              </div>
            </div>
          )}

          <TagEditModal
            isOpen={!!showTagModal}
            initialTags={accounts.find((account) => account.id === showTagModal)?.tags || []}
            availableTags={availableTags}
            onClose={() => setShowTagModal(null)}
            onSave={handleSaveTags}
          />

          {isCnPlatform && showCheckinModal && (
            <TraeCheckinModal
              accounts={accounts}
              platformLabel={platformLabel}
              onClose={() => setShowCheckinModal(false)}
              onCheckinComplete={() => {
                void store.fetchAccounts();
              }}
            />
          )}
        </>
      )}

      {activeTab === 'instances' && (
        <TraeInstancesContent
          platformId={platformId}
          accountsForSelect={sortedAccountsForInstances}
        />
      )}
    </div>
  );
}
