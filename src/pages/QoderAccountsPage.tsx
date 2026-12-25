import { guideAdded, guideUsed } from '../components/account-guide/model';
import { AccountGuide, EmptyGuide } from '../components/account-guide/AccountGuide';
import { AccountCard } from '../components/platform/AccountAppearance';
import { ExternalAuthorizationAction } from '../components/authorization/ExternalAuthorizationAction';
import { AccountOverviewToolbar } from '../components/AccountOverviewToolbar';
import { ProviderAccountProxyButton } from '../components/codex/ProviderAccountProxyButton';
import { ResponsiveDisclosure } from '../components/ResponsiveDisclosure';
import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { useDurableUiBooleanSetting } from '../hooks/useDurableUiSetting';
import { useAccountsOverviewFilterState } from '../hooks/useAccountsOverviewFilterState';
import { ChangeEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowDownWideNarrow,
  ArrowUp,
  CalendarCheck,
  ChevronDown,
  CircleAlert,
  Copy,
  Database,
  Download,
  Eye,
  EyeOff,
  Globe,
  KeyRound,
  LayoutGrid,
  List,
  Play,
  Plus,
  RefreshCw,
  RotateCw,
  Search,
  Tag,
  Trash2,
  Upload,
  X,
  Check,
} from 'lucide-react';
import { AccountLastUsed } from '../components/AccountLastUsed';
import { confirm as confirmDialog } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import i18n from '../i18n';
import { TagEditModal } from '../components/TagEditModal';
import { ExportJsonModal } from '../components/ExportJsonModal';
import { ModalErrorMessage, useModalErrorState } from '../components/ModalErrorMessage';
import { MfaQuickCodeSelect } from '../components/MfaQuickCodeSelect';
import { PaginationControls } from '../components/PaginationControls';
import { AccountSelectionToolbar } from '../components/AccountSelectionToolbar';
import { usePlatformAccountGroups } from '../hooks/usePlatformAccountGroups';
import { QoderCheckinModal } from '../components/QoderCheckinModal';
import { QoderClientLaunchDialog, type QoderCnLaunchOptions } from '../components/QoderCnLaunchDialog';
import { QuickSettingsPopover } from '../components/QuickSettingsPopover';
import { MultiSelectFilterDropdown, type MultiSelectFilterOption } from '../components/MultiSelectFilterDropdown';
import { SingleSelectDropdown } from '../components/SingleSelectDropdown';
import { SingleSelectFilterDropdown } from '../components/SingleSelectFilterDropdown';
import { useEscClose } from '../hooks/useEscClose';
import { useEnterConfirm } from '../hooks/useEnterConfirm';
import {
  PlatformOverviewTab,
  PlatformOverviewTabsHeader,
} from '../components/platform/PlatformOverviewTabsHeader';
import { QoderInstancesContent } from './QoderInstancesPage';
import { useQoderAccountStore } from '../stores/useQoderAccountStore';
import * as qoderService from '../services/qoderService';
import * as qoderCnService from '../services/qoderCnService';
import { useQoderCnAccountStore } from '../stores/useQoderCnAccountStore';
import { usePlatformRuntimeSupport } from '../hooks/usePlatformRuntimeSupport';
import {
  defaultQoderClient,
  getQoderRegion,
  isQoderClientAvailable,
  qoderRegionLabel,
  type QoderRegion,
  type QoderClient,
} from '../utils/qoderRegion';
import { formatQoderError, isQoderInitializationRequired } from '../utils/qoderErrors';
import { getQoderPlanPresentation } from '../presentation/providerPlanBadge';
import {
  QoderAccount,
  getQoderAccountDisplayEmail,
  getQoderPlanBadge,
  getQoderSubscriptionInfo,
  getQoderUsage,
  hasQoderQuotaData,
  isEnterpriseManagedQoderUsage,
  shouldShowQoderSubscriptionReset,
} from '../types/qoder';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  persistPrivacyModeEnabled,
} from '../utils/privacy';
import { useExportJsonModal } from '../hooks/useExportJsonModal';
import { useDropdownPanelPlacement } from '../hooks/useDropdownPanelPlacement';
import { parseFileCorruptedError } from '../components/FileCorruptedModal';
import { compareCurrentAccountFirst } from '../utils/currentAccountSort';
import {
  consumeQueuedExternalProviderImportForPlatform,
  EXTERNAL_PROVIDER_IMPORT_EVENT,
} from '../utils/externalProviderImport';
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
  readAccountsOverviewFilterField,
  readAccountsOverviewFilterPersistenceEnabled,
  readAccountsOverviewFilterStringArray,
} from '../utils/accountsOverviewFilterPersistence';
import { getLocalOffsetMinutes } from '../utils/localTimeZone';

const QODER_FLOW_NOTICE_COLLAPSED_KEY = 'agtools.qoder.flow_notice_collapsed';
const QODER_FILTER_PERSISTENCE_SCOPE = normalizeAccountsOverviewScope('qoder');
const QODER_FILTER_FIELD_VIEW_MODE = 'view_mode';
const QODER_FILTER_FIELD_SORT_BY = 'sort_by';
const QODER_FILTER_FIELD_SORT_DIRECTION = 'sort_direction';
const QODER_FILTER_FIELD_FILTER_TYPES = 'filter_types';
const QODER_FILTER_FIELD_TAG_FILTER = 'tag_filter';
const QODER_FILTER_FIELD_GROUP_BY_TAG = 'group_by_tag';
const UNTAGGED_KEY = '__untagged__';

type ViewMode = 'grid' | 'list';
type SortBy = 'created_at' | 'plan' | 'quota';
type SortDirection = 'asc' | 'desc';

type QoderQuotaDisplayItem = {
  key: 'included' | 'creditPackage' | 'sharedCreditPackage';
  label: string;
  normalizedPercent: number;
  quotaClass: 'high' | 'medium' | 'critical';
  percentageText: string | null;
  valueText: string;
  showProgress: boolean;
};

type QoderQuotaDisplay = {
  items: QoderQuotaDisplayItem[];
  resetText: string | null;
};

function normalizeQoderViewMode(value: unknown): ViewMode {
  return value === 'list' ? 'list' : 'grid';
}

function normalizeQoderSortBy(value: unknown): SortBy {
  return value === 'plan' || value === 'quota' || value === 'created_at'
    ? value
    : 'created_at';
}

function normalizeQoderSortDirection(value: unknown): SortDirection {
  return value === 'asc' ? 'asc' : 'desc';
}

function normalizeTag(tag: string): string {
  return tag.trim().toLowerCase();
}

function formatNumber(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return '--';
  const hasDecimal = Math.abs(value - Math.trunc(value)) > 0.001;
  return new Intl.NumberFormat('en-US', {
    maximumFractionDigits: hasDecimal ? 2 : 0,
  }).format(value);
}

function formatDateTime(value: number): string {
  // 用系统真实时区偏移把 UTC 时间戳平移到本地墙上时间，再以 UTC 渲染，
  // 绕开 WebView 默认/ICU 时区库回退 UTC 的问题（#时区）。
  const offsetMin = getLocalOffsetMinutes();
  const date = new Date(value * 1000 + offsetMin * 60000);
  return date.toLocaleString(i18n.language, {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    timeZone: 'UTC',
  });
}

function formatDisplayDate(value: number): string {
  return new Date(value).toLocaleDateString(i18n.language, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
}

function formatQuotaValue(value: number | null | undefined): string {
  return formatNumber(value ?? 0);
}

function computeQuotaClass(percent: number | null): 'high' | 'medium' | 'critical' {
  if (percent == null) return 'high';
  if (percent >= 90) return 'critical';
  if (percent >= 70) return 'medium';
  return 'high';
}

function logQoderOauthUi(stage: string, payload?: Record<string, unknown>) {
  if (payload) {
    console.info('[Qoder OAuth UI]', stage, payload);
    return;
  }
  console.info('[Qoder OAuth UI]', stage);
}

const QODER_OAUTH_START_TIMEOUT_ERROR = 'QODER_OAUTH_START_TIMEOUT';
const QODER_OAUTH_START_TIMEOUT_MS = 10000;
const QODER_OAUTH_PEEK_TIMEOUT_ERROR = 'QODER_OAUTH_PEEK_TIMEOUT';
const QODER_OAUTH_PEEK_TIMEOUT_MS = 1200;
const QODER_OAUTH_PEEK_RETRY_MAX = 8;
const QODER_OAUTH_PEEK_RETRY_INTERVAL_MS = 250;

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function withTimeout<T>(promise: Promise<T>, timeoutMs: number, timeoutCode: string): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = window.setTimeout(() => {
      reject(new Error(timeoutCode));
    }, timeoutMs);
    promise
      .then((value) => {
        window.clearTimeout(timer);
        resolve(value);
      })
      .catch((error) => {
        window.clearTimeout(timer);
        reject(error);
      });
  });
}

export function QoderAccountsPage({ region = 'global' }: { region?: QoderRegion }) {
  const { t } = useTranslation();
  const globalStore = useQoderAccountStore();
  const cnStore = useQoderCnAccountStore();
  const store = region === 'cn' ? cnStore : globalStore;
  // store 是 hook 返回值（state），拿不到 getState；异步回调里读最新状态必须用 store API 本身。
  const storeApi = region === 'cn' ? useQoderCnAccountStore : useQoderAccountStore;
  const service = region === 'cn' ? qoderCnService : qoderService;
  const platformId = region === 'cn' ? 'qoder_cn' : 'qoder';
  const persistenceScope = region === 'cn' ? normalizeAccountsOverviewScope('qoder_cn') : QODER_FILTER_PERSISTENCE_SCOPE;
  const isWindows = usePlatformRuntimeSupport('windows-only');
  const isMac = usePlatformRuntimeSupport('macos-only');
  const [importClient, setImportClient] = useState<QoderClient>(() => defaultQoderClient(region, isWindows, isMac));
  const [switchAccount, setSwitchAccount] = useState<QoderAccount | null>(null);
  const initialFilterPersistenceEnabled =
    readAccountsOverviewFilterPersistenceEnabled(persistenceScope);
  const importFileInputRef = useRef<HTMLInputElement | null>(null);
  const [activeTab, setActiveTab] = useState<PlatformOverviewTab>('overview');
  const [viewMode, setViewMode] = useAccountsOverviewFilterState<ViewMode>(persistenceScope, QODER_FILTER_FIELD_VIEW_MODE, () =>
    initialFilterPersistenceEnabled
      ? normalizeQoderViewMode(
          readAccountsOverviewFilterField<unknown>(
            persistenceScope,
            QODER_FILTER_FIELD_VIEW_MODE,
            'grid',
          ),
        )
      : 'grid',
  );
  const [searchQuery, setSearchQuery] = useState('');
  const [filterTypes, setFilterTypes] = useAccountsOverviewFilterState<string[]>(persistenceScope, QODER_FILTER_FIELD_FILTER_TYPES, () =>
    initialFilterPersistenceEnabled
      ? readAccountsOverviewFilterStringArray(
          persistenceScope,
          QODER_FILTER_FIELD_FILTER_TYPES,
        )
      : [],
  );
  const [sortBy, setSortBy] = useAccountsOverviewFilterState<SortBy>(persistenceScope, QODER_FILTER_FIELD_SORT_BY, () =>
    initialFilterPersistenceEnabled
      ? normalizeQoderSortBy(
          readAccountsOverviewFilterField<unknown>(
            persistenceScope,
            QODER_FILTER_FIELD_SORT_BY,
            'created_at',
          ),
        )
      : 'created_at',
  );
  const [sortDirection, setSortDirection] = useAccountsOverviewFilterState<SortDirection>(persistenceScope, QODER_FILTER_FIELD_SORT_DIRECTION, () =>
    initialFilterPersistenceEnabled
      ? normalizeQoderSortDirection(
          readAccountsOverviewFilterField<unknown>(
            persistenceScope,
            QODER_FILTER_FIELD_SORT_DIRECTION,
            'desc',
          ),
        )
      : 'desc',
  );
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const grouping = usePlatformAccountGroups(platformId, () => setSelected(new Set()));
  const [showAddModal, setShowAddModal] = useState(false);
  const [addTab, setAddTab] = useState<'oauth' | 'token' | 'import'>('import');

  useEscClose(showAddModal, () => setShowAddModal(false));
  const [addStatus, setAddStatus] = useState<'idle' | 'loading' | 'success' | 'error'>('idle');
  const [addMessage, setAddMessage] = useState<string | null>(null);
  const [importNeedsOpen, setImportNeedsOpen] = useState(false);
  const [tokenInput, setTokenInput] = useState('');
  const [oauthLoginId, setOauthLoginId] = useState<string | null>(null);
  const [oauthUrl, setOauthUrl] = useState<string | null>(null);
  const [oauthPreparing, setOauthPreparing] = useState(false);
  const [oauthCompleting, setOauthCompleting] = useState(false);
  const [oauthError, setOauthError] = useState<string | null>(null);
  const [oauthUrlCopied, setOauthUrlCopied] = useState(false);
  const oauthSessionRef = useRef<string | null>(null);
  const oauthCompletingLoginIdRef = useRef<string | null>(null);
  const oauthAttemptSeqRef = useRef(0);
  const oauthUrlCopiedTimerRef = useRef<number | null>(null);
  const handlePrepareOauthRef = useRef<(() => Promise<void>) | undefined>(undefined);
  const [message, setMessage] = useState<{ text: string; tone?: 'error' } | null>(null);
  const [refreshing, setRefreshing] = useState<string | null>(null);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [injecting, setInjecting] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [showTagModal, setShowTagModal] = useState<string | null>(null);
  const [showCheckinModal, setShowCheckinModal] = useState(false);
  const [showTagFilter, setShowTagFilter] = useState(false);
  const [tagFilter, setTagFilter] = useAccountsOverviewFilterState<string[]>(persistenceScope, QODER_FILTER_FIELD_TAG_FILTER, () =>
    initialFilterPersistenceEnabled
      ? readAccountsOverviewFilterStringArray(
          persistenceScope,
          QODER_FILTER_FIELD_TAG_FILTER,
        )
      : [],
  );
  const [tagDeleteConfirm, setTagDeleteConfirm] = useState<{ tag: string; count: number } | null>(null);
  const {
    message: tagDeleteConfirmError,
    scrollKey: tagDeleteConfirmErrorScrollKey,
    set: setTagDeleteConfirmError,
  } = useModalErrorState();
  const [deletingTag, setDeletingTag] = useState(false);
  const tagFilterRef = useRef<HTMLDivElement | null>(null);
  const [groupByTag, setGroupByTag] = useAccountsOverviewFilterState<boolean>(persistenceScope, QODER_FILTER_FIELD_GROUP_BY_TAG, () =>
    initialFilterPersistenceEnabled
      ? Boolean(
          readAccountsOverviewFilterField<unknown>(
            persistenceScope,
            QODER_FILTER_FIELD_GROUP_BY_TAG,
            false,
          ),
        )
      : false,
  );
  const [isFlowNoticeCollapsed, setIsFlowNoticeCollapsed] =
    useDurableUiBooleanSetting(QODER_FLOW_NOTICE_COLLAPSED_KEY);
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault(),
  );

  useEffect(() => {
    if (!store.error) return;

    const corrupted = parseFileCorruptedError(store.error);
    if (corrupted) {
      setMessage({
        text: t('error.fileCorrupted.description', '文件 {{fileName}} 已损坏，无法解析。', {
          fileName: corrupted.file_name,
        }),
        tone: 'error',
      });
      return;
    }

    setMessage({
      text: String(store.error).replace(/^Error:\s*/, ''),
      tone: 'error',
    });
  }, [store.error, t]);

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

  const accounts = store.accounts;
  const loading = store.loading;
  const fetchAccounts = store.fetchAccounts;

  const exportModal = useExportJsonModal({
    exportFilePrefix: region === 'cn' ? 'qoder_cn_accounts' : 'qoder_accounts',
    exportJsonByIds: service.exportQoderAccounts,
    onError: (error) =>
      setMessage({
        tone: 'error',
        text: t('accounts.exportError', '导出失败：{{error}}', { error: String(error) }),
      }),
  });

  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );

  const syncPrivacyMode = useCallback(() => {
    setPrivacyModeEnabled(isPrivacyModeEnabledByDefault());
  }, []);

  const resetOauthState = useCallback(() => {
    oauthAttemptSeqRef.current += 1;
    oauthSessionRef.current = null;
    oauthCompletingLoginIdRef.current = null;
    setOauthLoginId(null);
    setOauthUrl(null);
    setOauthPreparing(false);
    setOauthCompleting(false);
    setOauthError(null);
    setOauthUrlCopied(false);
  }, []);

  useEffect(() => {
    return () => {
      if (oauthUrlCopiedTimerRef.current !== null) {
        window.clearTimeout(oauthUrlCopiedTimerRef.current);
        oauthUrlCopiedTimerRef.current = null;
      }
    };
  }, []);

  const openAddModal = useCallback((tab: 'oauth' | 'token' | 'import' = 'oauth') => {
    setAddTab(tab);
    setShowAddModal(true);
  }, []);

  const consumeExternalProviderImport = useCallback(() => {
    const request = consumeQueuedExternalProviderImportForPlatform(platformId);
    if (!request) return;
    openAddModal('token');
    setTokenInput(request.token);
    setAddStatus('idle');
    setAddMessage(null);
  }, [openAddModal, platformId]);

  useEffect(() => {
    const handleExternalImportEvent = () => {
      consumeExternalProviderImport();
    };
    consumeExternalProviderImport();
    window.addEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent);
    return () => {
      window.removeEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent);
    };
  }, [consumeExternalProviderImport]);

  useEffect(() => {
    const handleVisibility = () => {
      if (document.visibilityState === 'visible') {
        syncPrivacyMode();
      }
    };
    window.addEventListener('focus', syncPrivacyMode);
    window.addEventListener('storage', syncPrivacyMode);
    document.addEventListener('visibilitychange', handleVisibility);
    return () => {
      window.removeEventListener('focus', syncPrivacyMode);
      window.removeEventListener('storage', syncPrivacyMode);
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, [syncPrivacyMode]);

  const [guideLoaded, setGuideLoaded] = useState(false);
  useEffect(() => {
    void fetchAccounts().then(() => setGuideLoaded(true));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const currentAccountId = store.currentAccountId;

  useEffect(() => {
    if (!showAddModal) {
      oauthAttemptSeqRef.current += 1;
      const loginId = oauthSessionRef.current ?? oauthLoginId ?? undefined;
      if (loginId) {
        logQoderOauthUi('session:cancel-on-modal-close', { loginId });
        void service.qoderOauthLoginCancel(loginId).catch(() => {});
      }
      setAddStatus('idle');
      setAddMessage(null);
      setImportNeedsOpen(false);
      setAddTab('import');
      setTokenInput('');
      resetOauthState();
    }
  }, [oauthLoginId, resetOauthState, showAddModal]);

  useEffect(() => {
    if (!showAddModal || addTab === 'oauth') return;
    oauthAttemptSeqRef.current += 1;
    const loginId = oauthSessionRef.current ?? oauthLoginId ?? undefined;
    if (loginId) {
      logQoderOauthUi('session:cancel-on-tab-change', { loginId, addTab });
      void service.qoderOauthLoginCancel(loginId).catch(() => {});
    }
    resetOauthState();
  }, [addTab, oauthLoginId, resetOauthState, showAddModal]);

  useEffect(
    () => () => {
      oauthAttemptSeqRef.current += 1;
      const loginId = oauthSessionRef.current ?? undefined;
      if (loginId) {
        logQoderOauthUi('session:cancel-on-unmount', { loginId });
        void service.qoderOauthLoginCancel(loginId).catch(() => {});
      }
      oauthSessionRef.current = null;
      oauthCompletingLoginIdRef.current = null;
    },
    [],
  );

  useEffect(() => {
    if (!showTagFilter) return;
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (containsWithScrollbar(tagFilterRef.current, target)) return;
      setShowTagFilter(false);
    };
    document.addEventListener('mousedown', onPointerDown);
    return () => document.removeEventListener('mousedown', onPointerDown);
  }, [showTagFilter]);

  const isAbnormalAccount = useCallback((_account: QoderAccount) => false, []);

  const tierSummary = useMemo(() => {
    const counts = new Map<string, number>();
    counts.set('UNKNOWN', 0);
    for (const account of accounts) {
      const plan = getQoderPlanBadge(account) || 'UNKNOWN';
      counts.set(plan, (counts.get(plan) ?? 0) + 1);
    }
    const entries = Array.from(counts.entries())
      .filter(([, count]) => count > 0)
      .sort((a, b) => a[0].localeCompare(b[0]));
    return {
      all: accounts.length,
      valid: accounts.reduce(
        (count, account) => (isAbnormalAccount(account) ? count : count + 1),
        0,
      ),
      entries,
    };
  }, [accounts, isAbnormalAccount]);

  const allFilterLabel = useMemo(() => {
    const text = t('common.shared.filter.all', {
      count: tierSummary.all,
      defaultValue: 'All ({{count}})',
    });
    if (!text.includes('{{count}}')) return text;
    return text.replace('{{count}}', String(tierSummary.all));
  }, [t, tierSummary.all]);

  const tierFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () => [
      ...tierSummary.entries.map(([plan, count]) => ({
        value: plan,
        label: `${plan} (${count})`,
      })),
      buildValidAccountsFilterOption(t, tierSummary.valid),
    ],
    [t, tierSummary.entries, tierSummary.valid],
  );

  useEffect(() => {
    const allowed = new Set(tierSummary.entries.map(([plan]) => plan));
    allowed.add(VALID_ACCOUNTS_FILTER_VALUE);
    setFilterTypes((prev) => {
      const next = prev.filter((value) => allowed.has(value));
      return next.length === prev.length ? prev : next;
    });
  }, [tierSummary.entries]);

  const availableTags = useMemo(() => {
    const tagSet = new Set<string>();
    for (const account of accounts) {
      for (const rawTag of account.tags || []) {
        const normalized = normalizeTag(rawTag);
        if (normalized) tagSet.add(normalized);
      }
    }
    return Array.from(tagSet).sort((a, b) => a.localeCompare(b));
  }, [accounts]);
  const {
    panelRef: tagFilterPanelRef,
    panelPlacement: tagFilterPanelPlacement,
    scrollContainerStyle: tagFilterScrollContainerStyle,
  } = useDropdownPanelPlacement(tagFilterRef, showTagFilter, availableTags.length);

  const compareAccountsBySort = useCallback(
    (a: QoderAccount, b: QoderAccount) => {
      const currentFirstDiff = compareCurrentAccountFirst(a.id, b.id, currentAccountId);
      if (currentFirstDiff !== 0) {
        return currentFirstDiff;
      }

      if (sortBy === 'plan') {
        const left = getQoderPlanBadge(a);
        const right = getQoderPlanBadge(b);
        const cmp = left.localeCompare(right);
        return sortDirection === 'asc' ? cmp : -cmp;
      }
      if (sortBy === 'quota') {
        const left = getQoderUsage(a).inlineSuggestionsUsedPercent ?? -1;
        const right = getQoderUsage(b).inlineSuggestionsUsedPercent ?? -1;
        const cmp = left - right;
        return sortDirection === 'asc' ? cmp : -cmp;
      }
      const cmp = a.created_at - b.created_at;
      return sortDirection === 'asc' ? cmp : -cmp;
    },
    [currentAccountId, sortBy, sortDirection],
  );

  // A store should only hold its own realm's sessions, but a legacy import can
  // leave the other one behind: filter once, so the refresh count and the list
  // that renders can never disagree.
  const regionAccounts = useMemo(
    () => accounts.filter((account) => getQoderRegion(account) === region).sort(compareAccountsBySort),
    [accounts, region, compareAccountsBySort],
  );

  const filteredAccounts = useMemo(() => {
    let result = regionAccounts;

    const query = searchQuery.trim().toLowerCase();
    if (query) {
      result = result.filter((account) => {
        const text = `${getQoderAccountDisplayEmail(account)} ${account.user_id || ''} ${getQoderPlanBadge(account)}`.toLowerCase();
        return text.includes(query);
      });
    }

    if (filterTypes.length > 0) {
      const { requireValidAccounts, selectedTypes } = splitValidityFilterValues(filterTypes);
      if (requireValidAccounts) {
        result = result.filter((account) => !isAbnormalAccount(account));
      }
      if (selectedTypes.size > 0) {
        result = result.filter((account) => selectedTypes.has(getQoderPlanBadge(account)));
      }
    }

    if (tagFilter.length > 0) {
      const selectedTags = new Set(tagFilter.map(normalizeTag));
      result = result.filter((account) =>
        (account.tags || []).some((tag) => selectedTags.has(normalizeTag(tag))),
      );
    }

    if (grouping.activeGroupId) {
      result = grouping.filterAccountsByGroup(result);
    }

    return result;
  }, [regionAccounts, filterTypes, grouping, isAbnormalAccount, searchQuery, tagFilter]);

  const groupedAccounts = useMemo(() => {
    if (!groupByTag) return [] as Array<[string, QoderAccount[]]>;
    const groups = new Map<string, QoderAccount[]>();
    const selectedTags = new Set(tagFilter.map(normalizeTag));

    for (const account of filteredAccounts) {
      const tags = (account.tags || []).map(normalizeTag).filter(Boolean);
      const matched = selectedTags.size > 0 ? tags.filter((tag) => selectedTags.has(tag)) : tags;
      if (matched.length === 0) {
        const list = groups.get(UNTAGGED_KEY) || [];
        list.push(account);
        groups.set(UNTAGGED_KEY, list);
        continue;
      }
      for (const tag of matched) {
        const list = groups.get(tag) || [];
        list.push(account);
        groups.set(tag, list);
      }
    }

    return Array.from(groups.entries()).sort(([a], [b]) => {
      if (a === UNTAGGED_KEY) return -1;
      if (b === UNTAGGED_KEY) return 1;
      return a.localeCompare(b);
    });
  }, [filteredAccounts, groupByTag, tagFilter]);

  const filteredIds = useMemo(() => filteredAccounts.map((item) => item.id), [filteredAccounts]);
  const pagination = usePagination({
    items: filteredAccounts,
    storageKey: buildPaginationPageSizeStorageKey(region === 'cn' ? 'Qoder CN' : 'Qoder'),
  });
  const paginatedAccounts = pagination.pageItems;
  const paginatedIds = useMemo(() => paginatedAccounts.map((item) => item.id), [paginatedAccounts]);
  const paginatedGroupedAccounts = useMemo(
    () => buildPaginatedGroups(groupedAccounts, paginatedAccounts),
    [groupedAccounts, paginatedAccounts],
  );
  const visibleSelectedCount = useMemo(
    () => filteredIds.filter((id) => selected.has(id)).length,
    [filteredIds, selected],
  );
  const allSelected = isEveryIdSelected(selected, paginatedIds);

  const toggleSelect = useCallback((id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const toggleSelectAll = useCallback(() => {
    if (paginatedIds.length === 0) return;
    setSelected((prev) => {
      const next = new Set(prev);
      const pageFullySelected = paginatedIds.every((id) => next.has(id));
      if (pageFullySelected) {
        paginatedIds.forEach((id) => next.delete(id));
      } else {
        paginatedIds.forEach((id) => next.add(id));
      }
      return next;
    });
  }, [paginatedIds]);

  const togglePrivacyMode = useCallback(() => {
    setPrivacyModeEnabled((prev) => {
      const next = !prev;
      persistPrivacyModeEnabled(next);
      return next;
    });
  }, []);

  const handleRefresh = useCallback(
    async (accountId: string) => {
      if (refreshing === accountId) return;
      setRefreshing(accountId);
      try {
        await store.refreshToken(accountId);
        setMessage({ text: t('accounts.refreshSuccess', '刷新成功') });
      } catch (error) {
        setMessage({
          tone: 'error',
          text: t('accounts.refreshFailed', '刷新失败：{{error}}', { error: formatQoderError(error, region) }),
        });
      } finally {
        setRefreshing(null);
      }
    },
    [refreshing, region, store, t],
  );

  const handleRefreshAll = useCallback(async () => {
    if (refreshingAll) return;
    setRefreshingAll(true);
    try {
      const total = regionAccounts.length;
      const count = await service.refreshAllQoderTokens();
      await store.fetchAccounts();
      setMessage(count === total
        ? { text: t('accounts.refreshAllSuccess', '已刷新全部账号') }
        : { tone: 'error', text: t('qoder.diagnostics.refreshCount', { count, total }) });
    } catch (error) {
      setMessage({
        tone: 'error',
        text: t('accounts.refreshAllFailed', '批量刷新失败：{{error}}', { error: formatQoderError(error, region) }),
      });
    } finally {
      setRefreshingAll(false);
    }
  }, [regionAccounts.length, refreshingAll, region, service, store, t]);

  const handleSwitch = useCallback((accountId: string) => {
    setSwitchAccount(accounts.find((account) => account.id === accountId) ?? null);
  }, [accounts]);

  async function submitSwitch(client: QoderClient, options: QoderCnLaunchOptions) {
    if (!switchAccount) return;
    const id = switchAccount.id;
    setInjecting(id);
    try {
      if (region === 'cn') {
        await qoderCnService.injectQoderNative(id, client, options);
        void cnStore.fetchAccounts();
      } else {
        await qoderService.injectQoderNative(id, client, options);
        void globalStore.fetchAccounts();
      }
      guideUsed(platformId, id);
      setMessage({
        text: options.launch
          ? t('accounts.switchSuccess', '切换成功')
          : t('qoder.clientTarget.switchSuccess', '账号已切换，请重新打开对应客户端。'),
      });
    } catch (error) {
      if (String(error).startsWith('QODER_CN_RELAUNCH_FAILED:') || String(error).startsWith('QODER_DESKTOP_RELAUNCH_FAILED:') || String(error).startsWith('QODER_SWITCH_LAUNCH_FAILED:')) {
        void store.fetchAccounts();
      }
      throw error;
    } finally {
      setInjecting(null);
    }
  }

  const handleDeleteAccounts = useCallback(
    async (ids: string[]) => {
      if (ids.length === 0 || deleting) return;
      const confirmed = await confirmDialog(
        ids.length === 1
          ? t('accounts.deleteConfirm.single', '确认删除该账号？')
          : t('accounts.deleteConfirm.multi', '确认删除选中的 {{count}} 个账号？', { count: ids.length }),
        {
          title: t('common.appName', 'Cockpit Tools'),
          kind: 'warning',
          okLabel: t('common.confirm', '确认'),
          cancelLabel: t('common.cancel', '取消'),
        },
      );
      if (!confirmed) return;

      setDeleting(true);
      try {
        await store.deleteAccounts(ids);
        setSelected(new Set());
        setMessage({ text: t('accounts.deleteSuccess', '删除成功') });
      } catch (error) {
        setMessage({
          tone: 'error',
          text: t('accounts.deleteFailed', '删除失败：{{error}}', { error: String(error) }),
        });
      } finally {
        setDeleting(false);
      }
    },
    [deleting, store, t],
  );

  const handleSaveTags = useCallback(
    async (accountId: string, tags: string[]) => {
      const scrollY = window.scrollY;
      await store.updateAccountTags(accountId, tags);
      setMessage({ text: t('accounts.tagUpdated', '标签已更新') });
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => {
          window.scrollTo({ top: scrollY, behavior: 'auto' });
        });
      });
    },
    [store, t],
  );

  const toggleTagFilterValue = useCallback((tag: string) => {
    setTagFilter((prev) =>
      prev.includes(tag) ? prev.filter((item) => item !== tag) : [...prev, tag],
    );
  }, []);

  const clearTagFilter = useCallback(() => {
    setTagFilter([]);
  }, []);

  const requestDeleteTag = useCallback(
    (tag: string) => {
      const normalized = normalizeTag(tag);
      const count = accounts.reduce((acc, account) => {
        const hasTag = (account.tags || []).some((item) => normalizeTag(item) === normalized);
        return hasTag ? acc + 1 : acc;
      }, 0);
      if (count <= 0) return;
      setTagDeleteConfirmError(null);
      setTagDeleteConfirm({ tag, count });
    },
    [accounts],
  );

  const confirmDeleteTag = useCallback(async () => {
    if (!tagDeleteConfirm || deletingTag) return;
    setTagDeleteConfirmError(null);
    const normalized = normalizeTag(tagDeleteConfirm.tag);
    const targets = accounts.filter((account) =>
      (account.tags || []).some((item) => normalizeTag(item) === normalized),
    );
    if (targets.length === 0) {
      setTagDeleteConfirm(null);
      setTagDeleteConfirmError(null);
      return;
    }

    setDeletingTag(true);
    try {
      for (const account of targets) {
        const nextTags = (account.tags || []).filter((item) => normalizeTag(item) !== normalized);
        await store.updateAccountTags(account.id, nextTags);
      }
      setTagFilter((prev) => prev.filter((item) => normalizeTag(item) !== normalized));
      setTagDeleteConfirm(null);
      setTagDeleteConfirmError(null);
      setMessage({ text: t('accounts.tagUpdated', '标签已更新') });
    } catch (error) {
      setTagDeleteConfirmError(
        t('accounts.deleteTagFailed', '删除标签失败：{{error}}', { error: String(error) }),
      );
    } finally {
      setDeletingTag(false);
    }
  }, [accounts, deletingTag, store, t, tagDeleteConfirm]);

  useEscClose(Boolean(tagDeleteConfirm) && !deletingTag, () => {
    setTagDeleteConfirm(null);
    setTagDeleteConfirmError(null);
  });
  useEnterConfirm(Boolean(tagDeleteConfirm) && !deletingTag, () => {
    void confirmDeleteTag();
  });

  const handleImportLocal = useCallback(async () => {
    if (addStatus === 'loading') return;
    setAddStatus('loading');
    setAddMessage(null);
    setImportNeedsOpen(false);
    try {
      let imported: QoderAccount[];
      if (importClient === 'ide') {
        if (region === 'cn') throw new Error(t('qoder.cn.nativeOnly', '国内账号请选择桌面端或 CLI。'));
        imported = await service.importQoderFromLocal();
      } else {
        imported = await service.importQoderNative(region, importClient);
      }
      await store.fetchAccounts();
      await new Promise((resolve) => setTimeout(resolve, 180));
      await store.fetchAccounts();
      guideAdded(platformId, imported, true);
      setAddStatus('success');
      setAddMessage(
        region === 'cn'
          ? t('qoder.cn.importLocalSuccess', '已从本机 Qoder CN 导入账号。')
          : t('qoder.import.localSuccess', '已从本机 Qoder 导入账号。'),
      );
    } catch (error) {
      const needsInitialization = isQoderInitializationRequired(error);
      setImportNeedsOpen(needsInitialization);
      setAddStatus('error');
      if (!needsInitialization) {
        setAddMessage(t('qoder.import.localFailed', '本机导入失败：{{error}}', { error: formatQoderError(error, region) }));
      }
    }
  }, [addStatus, store, service, t, region, importClient]);

  async function openImportClient() {
    if (addStatus === 'loading') return;
    setAddStatus('loading');
    setAddMessage(null);
    try {
      await qoderService.openQoderClient(region, importClient);
      setAddStatus('idle');
    } catch (error) {
      setAddStatus('error');
      setAddMessage(t('messages.actionFailed', { action: t('common.open'), error: formatQoderError(error, region) }));
    }
  }

  const handleImportJsonFile = useCallback(
    async (file: File) => {
      if (addStatus === 'loading') return;
      setAddStatus('loading');
      setAddMessage(null);
      try {
        const content = await file.text();
        const imported = await service.importQoderFromJson(content, region);
        await store.fetchAccounts();
        guideAdded(platformId, imported, true);
        setAddStatus('success');
        setAddMessage(t('accounts.importJsonSuccess', 'JSON 导入成功'));
      } catch (error) {
        setAddStatus('error');
        setAddMessage(t('accounts.importJsonFailed', 'JSON 导入失败：{{error}}', { error: String(error) }));
      }
    },
    [addStatus, store, t, region],
  );

  const handleTokenImport = useCallback(async () => {
    if (addStatus === 'loading') return;
    const payload = tokenInput.trim();
    if (!payload) {
      setAddStatus('error');
      setAddMessage(t('common.shared.token.empty', '请输入 Token 或 JSON'));
      return;
    }
    setAddStatus('loading');
    setAddMessage(null);
    try {
      const imported = await service.importQoderFromJson(payload, region);
      await store.fetchAccounts();
      guideAdded(platformId, imported, true);
      setAddStatus('success');
      setAddMessage(
        t('common.shared.token.importSuccessMsg', '成功导入 {{count}} 个账号', {
          count: imported.length,
        }),
      );
    } catch (error) {
      setAddStatus('error');
      setAddMessage(
        t('common.shared.token.importFailedMsg', '导入失败: {{error}}', {
          error: String(error),
        }),
      );
    }
  }, [addStatus, store, t, tokenInput, region]);

  const handlePrepareOauth = useCallback(async () => {
    if (oauthPreparing || oauthCompleting) return;
    const attemptSeq = ++oauthAttemptSeqRef.current;
    logQoderOauthUi('prepare:start', {
      oauthPreparing,
      oauthCompleting,
      hasExistingSession: Boolean(oauthSessionRef.current ?? oauthLoginId),
      attemptSeq,
    });
    const previousLoginId = oauthSessionRef.current ?? oauthLoginId ?? undefined;
    if (previousLoginId) {
      logQoderOauthUi('prepare:cancel-previous', { loginId: previousLoginId });
      await service.qoderOauthLoginCancel(previousLoginId).catch(() => {});
    }

    oauthSessionRef.current = null;
    setOauthLoginId(null);
    setOauthUrl(null);
    setOauthUrlCopied(false);
    setOauthError(null);
    setAddStatus('idle');
    setAddMessage(null);
    setOauthPreparing(true);
    setOauthCompleting(false);

    try {
      const startCompletePolling = (loginId: string) => {
        if (oauthCompletingLoginIdRef.current === loginId) return;
        oauthCompletingLoginIdRef.current = loginId;
        setOauthCompleting(true);
        void service
          .qoderOauthLoginComplete(loginId)
          .then(async (completedAccount) => {
            logQoderOauthUi('complete:resolved', { loginId });
            if (attemptSeq !== oauthAttemptSeqRef.current) return;
            if (oauthSessionRef.current !== loginId) return;

            // fetchAccounts 将列表读取异常写入 store.error 而不会 reject。
            // 授权完成必须以“新账号已在列表中可见”为准，避免出现绿色成功但账号未加载的假成功状态。
            let accountVisible = false;
            let listError: string | null = null;
            for (let attempt = 0; attempt < 3; attempt += 1) {
              await store.fetchAccounts();
              const state = storeApi.getState();
              listError = state.error;
              accountVisible = state.accounts.some(
                (account) =>
                  account.id === completedAccount.id ||
                  (completedAccount.email && account.email === completedAccount.email),
              );
              if (accountVisible) break;
              if (attempt < 2) await delay(150);
            }
            if (!accountVisible) {
              logQoderOauthUi('complete:account-not-visible-after-refresh', {
                loginId,
                accountId: completedAccount.id,
                error: listError,
              });
              setOauthError(listError);
              setAddStatus('error');
              setAddMessage(t('common.shared.oauth.failed', '授权失败'));
              setOauthCompleting(false);
              oauthCompletingLoginIdRef.current = null;
              return;
            }

            guideAdded(platformId, completedAccount);
            setAddStatus('success');
            setAddMessage(t('common.shared.oauth.success', '授权成功'));
            setOauthError(null);
            setOauthCompleting(false);
            oauthSessionRef.current = null;
            oauthCompletingLoginIdRef.current = null;
            setOauthLoginId(null);
            setShowAddModal(false);
          })
          .catch((error) => {
            logQoderOauthUi('complete:rejected', {
              loginId,
              error: String(error),
            });
            if (attemptSeq !== oauthAttemptSeqRef.current) return;
            if (oauthSessionRef.current !== loginId) return;
            const msg = String(error);
            setOauthError(msg);
            setAddStatus('error');
            setAddMessage(t('common.shared.oauth.failed', '授权失败') + ': ' + msg);
            setOauthCompleting(false);
            oauthCompletingLoginIdRef.current = null;
          });
      };

      let response: qoderService.QoderOAuthStartResponse;
      try {
        logQoderOauthUi('prepare:invoke-start', { timeoutMs: QODER_OAUTH_START_TIMEOUT_MS });
        response = await withTimeout(
          service.qoderOauthLoginStart(region),
          QODER_OAUTH_START_TIMEOUT_MS,
          QODER_OAUTH_START_TIMEOUT_ERROR,
        );
        if (attemptSeq !== oauthAttemptSeqRef.current) {
          void service.qoderOauthLoginCancel(response.loginId).catch(() => {});
          logQoderOauthUi('prepare:start-stale-after-start', {
            loginId: response.loginId,
            attemptSeq,
          });
          return;
        }
        logQoderOauthUi('prepare:invoke-resolved', {
          loginId: response.loginId,
          verificationUri: response.verificationUri?.slice(0, 60),
          verificationUriLen: response.verificationUri?.length,
          callbackUrl: response.callbackUrl ?? null,
          rawKeys: Object.keys(response),
        });
      } catch (startError) {
        const startErrorText = String(startError);
        const isTimeout = startErrorText.includes(QODER_OAUTH_START_TIMEOUT_ERROR);
        if (!isTimeout) {
          throw startError;
        }

        logQoderOauthUi('prepare:start-timeout', {
          timeoutMs: QODER_OAUTH_START_TIMEOUT_MS,
          error: startErrorText,
        });

        let peeked: qoderService.QoderOAuthStartResponse | null = null;
        for (let attempt = 1; attempt <= QODER_OAUTH_PEEK_RETRY_MAX; attempt += 1) {
          if (attemptSeq !== oauthAttemptSeqRef.current) return;
          const pending = await withTimeout(
            service.qoderOauthLoginPeek(),
            QODER_OAUTH_PEEK_TIMEOUT_MS,
            QODER_OAUTH_PEEK_TIMEOUT_ERROR,
          ).catch((peekError) => {
            const errorText = String(peekError);
            logQoderOauthUi('prepare:peek-error', {
              attempt,
              error: errorText,
              timeout: errorText.includes(QODER_OAUTH_PEEK_TIMEOUT_ERROR),
            });
            return null;
          });
          if (attemptSeq !== oauthAttemptSeqRef.current) {
            if (pending?.loginId) {
              void service.qoderOauthLoginCancel(pending.loginId).catch(() => {});
            }
            return;
          }
          if (pending?.loginId && pending?.verificationUri) {
            peeked = pending;
            logQoderOauthUi('prepare:peek-hit', {
              attempt,
              loginId: pending.loginId,
              verificationUriLength: pending.verificationUri.length,
            });
            break;
          }
          await delay(QODER_OAUTH_PEEK_RETRY_INTERVAL_MS);
        }

        if (!peeked) {
          throw startError;
        }
        response = peeked;
      }

      if (attemptSeq !== oauthAttemptSeqRef.current) {
        void service.qoderOauthLoginCancel(response.loginId).catch(() => {});
        logQoderOauthUi('prepare:start-stale-before-apply', {
          loginId: response.loginId,
          attemptSeq,
        });
        return;
      }

      const loginId = response.loginId;
      const verificationUri =
        response.verificationUri ||
        (response as unknown as { verification_uri?: string }).verification_uri ||
        '';
      if (!verificationUri) {
        const responseKeys = Object.keys(response);
        logQoderOauthUi('prepare:verification-uri-empty', {
          loginId,
          responseKeyCount: responseKeys.length,
          responseKeys: responseKeys.slice(0, 12),
        });
        throw new Error(t('qoder.diagnostics.oauthUrlEmpty', 'Qoder OAuth 授权链接为空'));
      }
      logQoderOauthUi('prepare:will-set-state', {
        loginId,
        verificationUriLength: verificationUri.length,
        callbackUrl: response.callbackUrl ?? null,
        currentOauthSessionRef: oauthSessionRef.current,
      });
      oauthSessionRef.current = loginId;
      setOauthLoginId(loginId);
      setOauthUrl(verificationUri);
      setOauthPreparing(false);
      logQoderOauthUi('prepare:state-set-done', { loginId });
      startCompletePolling(loginId);
    } catch (error) {
      if (attemptSeq !== oauthAttemptSeqRef.current) return;
      logQoderOauthUi('prepare:start-failed', { error: String(error) });
      const msg = String(error);
      setOauthPreparing(false);
      setOauthCompleting(false);
      setOauthError(msg);
      setAddStatus('error');
      setAddMessage(t('common.shared.oauth.failed', '授权失败') + ': ' + msg);
    }
  }, [oauthCompleting, oauthLoginId, oauthPreparing, store, t, region]);

  // Keep a stable ref to avoid putting handlePrepareOauth in useEffect deps
  handlePrepareOauthRef.current = handlePrepareOauth;

  const handleCopyOauthUrl = useCallback(async () => {
    if (!oauthUrl) return;
    try {
      await navigator.clipboard.writeText(oauthUrl);
      setOauthUrlCopied(true);
      if (oauthUrlCopiedTimerRef.current !== null) {
        window.clearTimeout(oauthUrlCopiedTimerRef.current);
      }
      oauthUrlCopiedTimerRef.current = window.setTimeout(() => {
        oauthUrlCopiedTimerRef.current = null;
        setOauthUrlCopied(false);
      }, 1200);
    } catch {
      // ignore
    }
  }, [oauthUrl]);

  useEffect(() => {
    if (!showAddModal || addTab !== 'oauth') return;
    if (oauthUrl || oauthPreparing || oauthCompleting) return;
    logQoderOauthUi('effect:auto-prepare-fire');
    void handlePrepareOauthRef.current?.();
  }, [addTab, oauthCompleting, oauthPreparing, oauthUrl, showAddModal]);

  useEffect(() => {
    if (!showAddModal || addTab !== 'oauth') return;
    if (!oauthPreparing || oauthUrl) return;

    let cancelled = false;
    const adoptPendingSession = async () => {
      const pending = await service.qoderOauthLoginPeek().catch(() => null);
      if (cancelled || !pending?.loginId) return;
      const verificationUri =
        pending.verificationUri ||
        (pending as unknown as { verification_uri?: string }).verification_uri ||
        '';
      if (!verificationUri) return;

      if (!oauthSessionRef.current) oauthSessionRef.current = pending.loginId;
      if (!oauthLoginId) setOauthLoginId(pending.loginId);
      setOauthPreparing(false);
      setOauthUrl(verificationUri);
      setOauthError(null);
      logQoderOauthUi('prepare:adopt-pending-session', {
        loginId: pending.loginId,
        verificationUriLength: verificationUri.length,
      });
    };

    const timer = window.setInterval(() => {
      void adoptPendingSession();
    }, 800);
    void adoptPendingSession();

    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [addTab, oauthLoginId, oauthPreparing, oauthUrl, showAddModal]);

  const handlePickImportFile = useCallback(() => {
    importFileInputRef.current?.click();
  }, []);

  const onImportFileChange = useCallback(
    (event: ChangeEvent<HTMLInputElement>) => {
      const file = event.target.files?.[0];
      if (!file) return;
      void handleImportJsonFile(file);
      event.target.value = '';
    },
    [handleImportJsonFile],
  );

  const handleExportByIds = useCallback(
    async (ids: string[], fileNameBase?: string) => {
      if (ids.length === 0) return;
      await exportModal.startExport(ids, fileNameBase);
    },
    [exportModal],
  );

  const handleExportSelected = useCallback(async () => {
    const visibleIdSet = new Set(filteredIds);
    const selectedVisibleIds = Array.from(selected).filter((id) => visibleIdSet.has(id));
    const ids = selectedVisibleIds.length > 0 ? selectedVisibleIds : filteredIds;
    await handleExportByIds(ids, region === 'cn' ? 'qoder_cn_accounts' : 'qoder_accounts');
  }, [filteredIds, handleExportByIds, region, selected]);

  const formatRelativeDuration = useCallback(
    (seconds: number) => {
      if (seconds < 60) {
        return t('common.shared.time.lessThanMinute', '<1分钟');
      }
      const minutes = Math.floor(seconds / 60);
      const hours = Math.floor(minutes / 60);
      const days = Math.floor(hours / 24);

      if (days > 0) {
        const remainingHours = hours % 24;
        if (remainingHours > 0) {
          return t('common.shared.time.relativeDaysHours', '{{days}}天{{hours}}小时', {
            days,
            hours: remainingHours,
          });
        }
        return t('common.shared.time.relativeDays', '{{days}}天', { days });
      }
      if (hours > 0) {
        const remainingMinutes = minutes % 60;
        if (remainingMinutes > 0) {
          return t('common.shared.time.relativeHoursMinutes', '{{hours}}小时{{minutes}}分钟', {
            hours,
            minutes: remainingMinutes,
          });
        }
        return t('common.shared.time.relativeHours', '{{hours}}小时', { hours });
      }
      return t('common.shared.time.relativeMinutes', '{{minutes}}分钟', { minutes });
    },
    [t],
  );

  const resolveUpdatedText = useCallback(
    (account: QoderAccount) => {
      // `usage_updated_at` is stamped whenever a quota fetch succeeds, so it is the
      // only field that moves when the user hits refresh. `last_used` only moves on
      // import/tag/switch, which made a freshly refreshed card keep its old time.
      const updatedAt = account.usage_updated_at || account.last_used || account.created_at || 0;
      const secondsAgo = Math.max(0, Math.floor(Date.now() / 1000) - updatedAt);
      return t('common.shared.updated.label', '更新于 {{relative}}前', {
        relative: formatRelativeDuration(secondsAgo),
      });
    },
    [formatRelativeDuration, t],
  );

  const resolveQuotaDisplay = useCallback(
    (account: QoderAccount): QoderQuotaDisplay => {
      const subscription = getQoderSubscriptionInfo(account);
      const resetAt = shouldShowQoderSubscriptionReset(subscription) ? subscription.expiresAt : null;
      const buildQuotaItem = (
        key: 'included' | 'creditPackage',
        label: string,
        used: number | null | undefined,
        total: number | null | undefined,
        percentage: number | null | undefined,
      ): QoderQuotaDisplayItem => {
        const normalizedUsed = used ?? 0;
        const normalizedTotal = total ?? 0;
        const resolvedPercent =
          percentage ?? (normalizedTotal > 0 ? (normalizedUsed / normalizedTotal) * 100 : 0);
        const normalizedPercent = Math.max(0, Math.min(100, Math.round(resolvedPercent)));

        return {
          key,
          label,
          normalizedPercent,
          quotaClass: computeQuotaClass(resolvedPercent),
          percentageText: `${normalizedPercent}%`,
          valueText: t('qoder.usageOverview.usedOfTotal', {
            used: formatQuotaValue(normalizedUsed),
            total: formatQuotaValue(normalizedTotal),
            defaultValue: '{{used}} / {{total}}',
          }),
          showProgress: true,
        };
      };

      return {
        items: [
          buildQuotaItem(
            'included',
            t('qoder.usageOverview.includedCredits', '套餐内 Credits'),
            subscription.userQuota.used,
            subscription.userQuota.total,
            subscription.userQuota.percentage,
          ),
          buildQuotaItem(
            'creditPackage',
            t('common.shared.columns.creditPackage', 'Credit Package'),
            subscription.addOnQuota.used,
            subscription.addOnQuota.total,
            subscription.addOnQuota.percentage,
          ),
          {
            key: 'sharedCreditPackage',
            label: t('common.shared.columns.sharedCreditPackage', 'Shared Credit Package'),
            normalizedPercent: 0,
            quotaClass: 'high',
            percentageText: null,
            valueText: formatQuotaValue(subscription.sharedCreditPackageUsed),
            showProgress: false,
          },
        ],
        resetText:
          resetAt != null
            ? t('trae.quota.resetAt', {
                date: formatDisplayDate(resetAt),
                defaultValue: 'Subscription reset: {{date}}',
              })
            : null,
      };
    },
    [t],
  );

  const emptyQuotaText = useCallback((account: QoderAccount) =>
    isEnterpriseManagedQoderUsage(account)
      ? t('qoder.usageOverview.enterpriseManaged')
      : t('common.shared.quota.noData', '暂无配额数据'),
  [t]);

  const renderQuotaSection = useCallback(
    (account: QoderAccount) => {
      if (!hasQoderQuotaData(account)) {
        return (
          <div className="ghcp-quota-section qoder-usage-section">
            <div className="quota-empty">{emptyQuotaText(account)}</div>
          </div>
        );
      }

      const quota = resolveQuotaDisplay(account);

      return (
        <div className="ghcp-quota-section qoder-usage-section">
          {quota.items.map((item) => (
            <div
              key={item.key}
              className={`quota-item windsurf-credit-item qoder-usage-item ${item.showProgress ? '' : 'is-stat'}`}
            >
              <div className="quota-header">
                <span className="qoder-usage-label-wrap">
                  <span className="quota-label qoder-usage-label">{item.label}</span>
                </span>
              </div>
              {item.showProgress && (
                <div className="quota-bar-track">
                  <div
                    className={`quota-bar ${item.quotaClass}`}
                    style={{ width: `${item.normalizedPercent}%` }}
                  />
                </div>
              )}
              <div className={`windsurf-credit-meta-row ${item.showProgress ? '' : 'qoder-usage-meta-row-stat'}`}>
                {item.percentageText ? (
                  <span className="windsurf-credit-left qoder-usage-meta-primary">{item.percentageText}</span>
                ) : null}
                <span className="windsurf-credit-used qoder-usage-meta-secondary">{item.valueText}</span>
              </div>
            </div>
          ))}
          {quota.resetText && <div className="quota-reset qoder-usage-reset-note">{quota.resetText}</div>}
        </div>
      );
    },
    [emptyQuotaText, resolveQuotaDisplay],
  );

  const renderGridCards = useCallback(
    (items: QoderAccount[], groupKey?: string) =>
      items.map((account) => {
        const maskedEmail = maskAccountText(getQoderAccountDisplayEmail(account));
        const isCurrent = currentAccountId === account.id;
        const isSelected = selected.has(account.id);
        const accountTags = (account.tags || []).map((tag) => tag.trim()).filter(Boolean);
        const visibleTags = accountTags.slice(0, 2);
        const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
        const { label: plan, className: planClass } = getQoderPlanPresentation(account);
        const updatedText = resolveUpdatedText(account);
        const createdAtText = formatDateTime(account.created_at);
        const isRefreshing = refreshing === account.id;
        const isInjecting = injecting === account.id;
        const quotaError = account.quota_query_last_error?.trim();
        const quotaErrorTitle = quotaError ? formatQoderError(quotaError, region) : undefined;
        const needsReauthorization = quotaError === 'QODER_REAUTH_REQUIRED';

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
              <span className="account-email" title={maskedEmail}>
                {maskedEmail}
              </span>
              {quotaError && (
                <span className="status-pill warning" title={quotaErrorTitle}>
                  <CircleAlert size={12} />
                  {needsReauthorization ? t('common.reauthorize') : t('common.shared.quota.queryFailed', '配额查询失败')}
                </span>
              )}
              <span className={`tier-badge ${planClass} raw-value`} title={plan}>{plan}</span>
              {isCurrent && <span className="current-tag">{t('accounts.status.current', '当前')}</span>}
            </div>
            {platformId === 'qoder' && (
              <div className="provider-account-proxy-row">
                <ProviderAccountProxyButton platform={platformId} accountId={account.id} />
              </div>
            )}

            <div className="account-sub-line qoder-account-subline">
              <span className="kiro-table-subline" title={createdAtText}>
                {updatedText}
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

            {renderQuotaSection(account)}

            <div className="card-footer">
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} refreshAt={account.usage_updated_at} createdAt={account.created_at} formatDate={formatDateTime} />
              <div className="card-actions">
                <button
                  className="card-action-btn success"
                  data-guide-use={account.id} onClick={() => void handleSwitch(account.id)}
                  title={t('dashboard.switch', '切换')}
                  disabled={isInjecting || deleting}
                >
                  {isInjecting ? <RotateCw size={14} className="loading-spinner" /> : <Play size={14} />}
                </button>
                <button
                  className="card-action-btn"
                  onClick={() => setShowTagModal(account.id)}
                  title={t('accounts.tagButton', '编辑标签')}
                  disabled={isInjecting || deleting}
                >
                  <Tag size={14} />
                </button>
                <button
                  className="card-action-btn"
                  onClick={() => void handleRefresh(account.id)}
                  title={t('common.refresh', '刷新')}
                  disabled={isRefreshing || isInjecting || deleting}
                >
                  <RefreshCw size={14} className={isRefreshing ? 'loading-spinner' : ''} />
                </button>
                <button
                  className="card-action-btn export-btn"
                  onClick={() => void handleExportByIds([account.id], getQoderAccountDisplayEmail(account))}
                  title={t('accounts.actions.export', '导出')}
                  disabled={exportModal.preparing || exportModal.saving}
                >
                  <Upload size={14} />
                </button>
                <button
                  className="card-action-btn danger"
                  onClick={() => void handleDeleteAccounts([account.id])}
                  title={t('accounts.actions.delete', '删除')}
                  disabled={deleting}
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
      deleting,
      exportModal.preparing,
      exportModal.saving,
      handleDeleteAccounts,
      handleExportByIds,
      handleRefresh,
      handleSwitch,
      injecting,
      maskAccountText,
      refreshing,
      renderQuotaSection,
      resolveUpdatedText,
      selected,
      t,
      toggleSelect,
    ],
  );

  const renderListRows = useCallback(
    (items: QoderAccount[], groupKey?: string) =>
      items.map((account) => {
        const { label: plan, className: planClass } = getQoderPlanPresentation(account);
        const quota = hasQoderQuotaData(account) ? resolveQuotaDisplay(account) : null;
        const isCurrent = currentAccountId === account.id;
        const isSelected = selected.has(account.id);
        const isRefreshing = refreshing === account.id;
        const isInjecting = injecting === account.id;
        const quotaError = account.quota_query_last_error?.trim();
        const quotaErrorTitle = quotaError ? formatQoderError(quotaError, region) : undefined;
        const needsReauthorization = quotaError === 'QODER_REAUTH_REQUIRED';
        const accountTags = (account.tags || []).map((tag) => tag.trim()).filter(Boolean);
        const visibleTags = accountTags.slice(0, 3);
        const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
        return (
          <tr key={groupKey ? `${groupKey}-${account.id}` : account.id} className={isCurrent ? 'current' : undefined}>
            <td>
              <input
                type="checkbox"
                checked={isSelected}
                onChange={() => toggleSelect(account.id)}
              />
            </td>
            <td title={maskAccountText(getQoderAccountDisplayEmail(account))}>
              <div className="account-cell">
                <div className="account-main-line">
                  <span className="account-email-text">{maskAccountText(getQoderAccountDisplayEmail(account))}</span>
                  {isCurrent && <span className="current-tag">{t('accounts.status.current', '当前')}</span>}
                </div>
                {quotaError && (
                  <div className="account-sub-line">
                    <span className="status-pill warning" title={quotaErrorTitle}>
                      <CircleAlert size={12} />
                      {needsReauthorization ? t('common.reauthorize') : t('common.shared.quota.queryFailed', '配额查询失败')}
                    </span>
                  </div>
                )}
                {accountTags.length > 0 && (
                  <div className="account-tags-inline">
                    {visibleTags.map((tag, index) => (
                      <span key={`${account.id}-${tag}-${index}`} className="tag-pill">
                        {tag}
                      </span>
                    ))}
                    {moreTagCount > 0 && <span className="tag-pill more">+{moreTagCount}</span>}
                  </div>
                )}
              </div>
            </td>
            <td>{maskAccountText(account.user_id || '--')}</td>
            <td>
              <span className={`tier-badge raw-value ${planClass}`} title={plan}>{plan}</span>
            </td>
            <td>
              <div className="qoder-table-quota">
                {!quota && <div className="quota-empty">{emptyQuotaText(account)}</div>}
                {quota?.items.map((item) => (
                  <div
                    key={item.key}
                    className={`quota-item qoder-table-quota-item ${item.showProgress ? '' : 'is-stat'}`}
                  >
                    <div className="qoder-usage-summary-row">
                      <span className="qoder-usage-label-wrap">
                        <span className="quota-name qoder-usage-label">{item.label}</span>
                      </span>
                      {item.percentageText && (
                        <span className={`quota-value qoder-table-quota-pct ${item.quotaClass}`}>
                          {item.percentageText}
                        </span>
                      )}
                      <span className="windsurf-credit-left qoder-table-quota-total">{item.valueText}</span>
                    </div>
                    {item.showProgress && (
                      <div className="quota-progress-track">
                        <div
                          className={`quota-progress-bar ${item.quotaClass}`}
                          style={{ width: `${item.normalizedPercent}%` }}
                        />
                      </div>
                    )}
                  </div>
                ))}
                {quota?.resetText && <div className="quota-reset qoder-table-reset">{quota.resetText}</div>}
              </div>
            </td>
            <td>
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} refreshAt={account.usage_updated_at} createdAt={account.created_at} formatDate={formatDateTime} />
            </td>
            <td className="sticky-action-cell table-action-cell">
              <div className="action-buttons">
                <button
                  className="action-btn success"
                  data-guide-use={account.id} onClick={() => void handleSwitch(account.id)}
                  title={t('dashboard.switch', '切换')}
                  disabled={isInjecting || deleting}
                >
                  {isInjecting ? <RotateCw size={14} className="loading-spinner" /> : <Play size={14} />}
                </button>
                <button
                  className="action-btn"
                  onClick={() => void handleRefresh(account.id)}
                  title={t('common.refresh', '刷新')}
                  disabled={isRefreshing || isInjecting || deleting}
                >
                  <RefreshCw size={14} className={isRefreshing ? 'loading-spinner' : ''} />
                </button>
                <ResponsiveDisclosure variant="row">
                  <button
                    className="action-btn"
                    onClick={() => setShowTagModal(account.id)}
                    title={t('accounts.tagButton', '编辑标签')}
                    disabled={isInjecting || deleting}
                  >
                    <Tag size={14} />
                  </button>
                  <button
                    className="action-btn"
                    onClick={() => void handleExportByIds([account.id], getQoderAccountDisplayEmail(account))}
                    title={t('accounts.actions.export', '导出')}
                    disabled={exportModal.preparing || exportModal.saving}
                  >
                    <Upload size={14} />
                  </button>
                  <button
                    className="action-btn danger"
                    onClick={() => void handleDeleteAccounts([account.id])}
                    title={t('accounts.actions.delete', '删除')}
                    disabled={deleting}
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
      deleting,
      exportModal.preparing,
      exportModal.saving,
      handleDeleteAccounts,
      handleExportByIds,
      handleRefresh,
      handleSwitch,
      injecting,
      maskAccountText,
      refreshing,
      emptyQuotaText,
      resolveQuotaDisplay,
      selected,
      t,
      toggleSelect,
    ],
  );

  const renderGroupedAccounts = () => {
    if (viewMode === 'grid') {
      return (
        <div className="grid-view-container">
          {!groupByTag ? (
            <div className="ghcp-accounts-grid">{renderGridCards(paginatedAccounts)}</div>
          ) : (
            <div className="tag-group-list">
              {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
                <div key={groupKey} className="tag-group-section">
                  <div className="tag-group-header">
                    <span className="tag-group-title">
                      {groupKey === UNTAGGED_KEY ? t('accounts.defaultGroup', '默认分组') : groupKey}
                    </span>
                    <span className="tag-group-count">{totalCount}</span>
                  </div>
                  <div className="tag-group-grid ghcp-accounts-grid">{renderGridCards(items, groupKey)}</div>
                </div>
              ))}
            </div>
          )}
        </div>
      );
    }

    if (!groupByTag) {
      return (
        <div className="account-table-container">
          <table className="account-table">
            <thead>
              <tr>
                <th>
                  <input type="checkbox" checked={allSelected} onChange={toggleSelectAll} />
                </th>
                <th>{t('common.shared.columns.account')}</th>
                <th>{t('common.shared.columns.userId', '用户 ID')}</th>
                <th>{t('common.shared.columns.plan', '套餐')}</th>
                <th>{t('instances.labels.quota', '配额')}</th>
                <th>{t('common.shared.columns.createdAt')}</th>
                <th className="sticky-action-header table-action-header">{t('common.shared.columns.actions')}</th>
              </tr>
            </thead>
            <tbody>{renderListRows(paginatedAccounts)}</tbody>
          </table>
        </div>
      );
    }

    return (
      <div className="tag-group-list">
        {paginatedGroupedAccounts.map(({ groupKey, items, totalCount }) => (
          <div key={groupKey} className="tag-group-section">
            <div className="tag-group-header">
              <span className="tag-group-title">
                {groupKey === UNTAGGED_KEY ? t('accounts.defaultGroup', '默认分组') : groupKey}
              </span>
              <span className="tag-group-count">{totalCount}</span>
            </div>
            <div className="account-table-container grouped">
              <table className="account-table">
                <thead>
                  <tr>
                    <th>
                      <input type="checkbox" checked={allSelected} onChange={toggleSelectAll} />
                    </th>
                    <th>{t('common.shared.columns.account')}</th>
                    <th>{t('common.shared.columns.userId', '用户 ID')}</th>
                    <th>{t('common.shared.columns.plan', '套餐')}</th>
                    <th>{t('instances.labels.quota', '配额')}</th>
                    <th>{t('common.shared.columns.createdAt')}</th>
                    <th className="sticky-action-header table-action-header">{t('common.shared.columns.actions')}</th>
                  </tr>
                </thead>
                <tbody>{renderListRows(items, groupKey)}</tbody>
              </table>
            </div>
          </div>
        ))}
      </div>
    );
  };

  return (
    <div className="ghcp-accounts-page qoder-accounts-page">
      <PlatformOverviewTabsHeader platform={platformId} active={activeTab} onTabChange={setActiveTab} tabs={region === 'cn' ? ['overview'] : undefined} />

      {activeTab === 'instances' ? (
        region === 'global' ? <QoderInstancesContent accountsForSelect={regionAccounts} /> : <div className="ghcp-flow-notice">{t('qoder.cn.instancesUnsupported', '国内版桌面端与 CLI 支持默认客户端账号切换，当前暂不支持应用多开。')}</div>
      ) : (
        <>
          <div className={`ghcp-flow-notice ${isFlowNoticeCollapsed ? 'collapsed' : ''}`} role="note" aria-live="polite">
            <button
              type="button"
              className="ghcp-flow-notice-toggle"
              onClick={() => setIsFlowNoticeCollapsed((prev) => !prev)}
              aria-expanded={!isFlowNoticeCollapsed}
            >
              <div className="ghcp-flow-notice-title">
                <CircleAlert size={16} />
                <span>
                  {region === 'cn'
                    ? t('qoder.cn.flowNoticeTitle', 'Qoder CN 账号接入说明（点击展开/收起）')
                    : t('qoder.flowNotice.title', 'Qoder 账号接入说明（点击展开/收起）')}
                </span>
              </div>
              <ChevronDown size={16} className={`ghcp-flow-notice-arrow ${isFlowNoticeCollapsed ? 'collapsed' : ''}`} />
            </button>
            {!isFlowNoticeCollapsed && (
              <div className="ghcp-flow-notice-body">
                <div className="ghcp-flow-notice-desc">
                  {region === 'cn' ? t('qoder.cn.flowNoticeDesc', '支持 Qoder CN 官方授权登录、本机桌面端／CLI 导入、JSON 导入、账号切换和配额查询。切换前请退出目标客户端，切换后重新打开。') : t(
                    'qoder.flowNotice.desc',
                    '当前支持官方授权登录（回调）、本地导入、JSON 导入、切号注入、应用多开绑定与配额概览。登录流程沿用 Qoder 客户端真实落盘数据。',
                  )}
                </div>
                <ul className="ghcp-flow-notice-list">
                  <li>{region === 'cn'
                    ? t('qoder.cn.flowNoticePermission', '权限范围：读取 Qoder CN 桌面端或 CLI 的本机认证存储（auth 凭据与用户信息），用于账号切换与会话注入；所有数据仅在本机处理。')
                    : t('qoder.flowNotice.permission', '权限范围：读取 Qoder 本地认证存储（auth 凭据与用户信息），用于账号切换与会话注入；所有数据仅在本机处理。')}</li>
                  <li>{region === 'cn'
                    ? t('qoder.cn.flowNoticeNetwork', '网络范围：官方授权登录需联网请求 Qoder CN 官方服务完成回调；配额查询通过 Qoder CN API 获取用量数据。不上传本地密钥或凭证。')
                    : t('qoder.flowNotice.network', '网络范围：OAuth 授权登录需联网请求 Qoder 官方服务完成回调；配额查询通过 Qoder API 获取用量数据。不上传本地密钥或凭证。')}</li>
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
                  value={searchQuery}
                  placeholder={t('common.shared.search')}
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
                  allLabel={allFilterLabel}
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
                  >
                    <Tag size={14} />
                    {tagFilter.length > 0
                      ? `${t('accounts.filterTags', '标签筛选')} (${tagFilter.length})`
                      : t('accounts.filterTags', '标签筛选')}
                  </button>
                  {showTagFilter && (
                    <div
                      ref={tagFilterPanelRef}
                      className={`tag-filter-panel ${tagFilterPanelPlacement === 'top' ? 'open-top' : ''}`}
                    >
                      {availableTags.length === 0 ? (
                        <div className="tag-filter-empty">{t('accounts.noTags', '暂无标签')}</div>
                      ) : (
                        <div className="tag-filter-options" style={tagFilterScrollContainerStyle}>
                          {availableTags.map((tag) => (
                            <label key={tag} className={`tag-filter-option ${tagFilter.includes(tag) ? 'selected' : ''}`}>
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
                              {t('accounts.clearTagFilter', '清空标签')}
                            </button>
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </div>
                <SingleSelectFilterDropdown
                  value={sortBy}
                  options={[
                    { value: 'created_at', label: t('accounts.sort.createdAt') },
                    { value: 'plan', label: t('accounts.sort.plan') },
                    { value: 'quota', label: t('accounts.sort.quota') },
                  ]}
                  ariaLabel={t('common.shared.sortLabel', '排序')}
                  icon={<ArrowDownWideNarrow size={14} />}
                  onChange={(value) => setSortBy(value as SortBy)}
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
              >
                <Plus size={14} />
              </button>
              <AccountGuide platform={platformId} ready={guideLoaded && !loading && !store.error}
                accounts={accounts} currentId={currentAccountId} items={filteredAccounts} pagination={pagination}
                open={showAddModal} close={() => setShowAddModal(false)} busy={addStatus === 'loading'} />
              <button
                className="btn btn-secondary icon-only"
                onClick={() => void handleRefreshAll()}
                disabled={refreshingAll || accounts.length === 0}
                title={t('accounts.actions.refreshAll', '刷新全部')}
              >
                <RefreshCw size={14} className={refreshingAll ? 'loading-spinner' : ''} />
              </button>
              <ResponsiveDisclosure>
                {region === 'cn' && (
                  <button
                    className="btn btn-secondary icon-only"
                    onClick={() => setShowCheckinModal(true)}
                    disabled={accounts.length === 0}
                    title={t('workbuddy.checkin.modalTitle', '每日签到')}
                    aria-label={t('workbuddy.checkin.modalTitle', '每日签到')}
                  >
                    <CalendarCheck size={14} />
                  </button>
                )}
                <button
                  className="btn btn-secondary icon-only"
                  onClick={togglePrivacyMode}
                  title={
                    privacyModeEnabled
                      ? t('accounts.privacy.disable', '关闭隐私模式')
                      : t('accounts.privacy.enable', '开启隐私模式')
                  }
                >
                  {privacyModeEnabled ? <EyeOff size={14} /> : <Eye size={14} />}
                </button>
                <button
                  className="btn btn-secondary icon-only"
                  onClick={() => openAddModal('token')}
                  title={t('common.shared.import.label', '导入')}
                >
                  <Download size={14} />
                </button>
                <button
                  className="btn btn-secondary export-btn icon-only"
                  onClick={() => void handleExportSelected()}
                  disabled={exportModal.preparing || exportModal.saving || filteredAccounts.length === 0}
                  title={
                    visibleSelectedCount > 0
                      ? `${t('accounts.actions.export', '导出')} (${visibleSelectedCount})`
                      : t('accounts.actions.export', '导出')
                  }
                >
                  <Upload size={14} />
                </button>
                <QuickSettingsPopover type={region === 'cn' ? 'qoder_cn' : 'qoder'} />
              </ResponsiveDisclosure>
            </div>
          </AccountOverviewToolbar>

          {(accounts.length > 0 || grouping.groups.length > 0) && (
            <AccountSelectionToolbar
              selectedCount={selected.size}
              allSelected={allSelected}
              hasSelectedInScope={paginatedIds.some((id) => selected.has(id))}
              disabled={paginatedIds.length === 0}
              onToggleSelectAll={toggleSelectAll}
              onClearSelection={() => setSelected(new Set())}
              grouping={grouping}
              accounts={accounts}
              selectedIds={Array.from(selected)}
              actions={(
                <button
                  className="btn btn-danger icon-only"
                  onClick={() => void handleDeleteAccounts(Array.from(selected))}
                  disabled={deleting}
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
              <h3>{t('accounts.empty.title', '暂无账号')}</h3>
              <p>{t('qoder.empty.desc', '点击“添加账号”，可使用授权登录、本机导入或 JSON 导入。')}</p>
              <button
                className="btn btn-primary"
                onClick={() => openAddModal('oauth')}
              >
                <Plus size={16} />
                {t('common.shared.addAccount')}
              </button>
              <EmptyGuide platform={platformId} />
            </div>
          ) : filteredAccounts.length === 0 ? (
            <div className="empty-state">
              <h3>{t('common.shared.noMatch.title', '没有匹配的账号')}</h3>
              <p>{t('common.shared.noMatch.desc', '请尝试调整搜索或筛选条件')}</p>
            </div>
          ) : (
            <>
              {renderGroupedAccounts()}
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
            </>
          )}
        </>
      )}

      {showAddModal && (
        <div className="modal-overlay">
          <div className="modal-content codex-add-modal platform-account-add-modal" onClick={(event) => event.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('qoder.addModal.title')} · {qoderRegionLabel(region, t)}</h2>
              <button className="modal-close" onClick={() => setShowAddModal(false)} aria-label={t('common.close', '关闭')}>
                <X />
              </button>
            </div>
            <div data-guide-methods className="modal-tabs">
              <button
                className={`modal-tab ${addTab === 'oauth' ? 'active' : ''}`}
                onClick={() => openAddModal('oauth')}
              >
                <Globe size={14} />
                {t('common.shared.addModal.oauth', '授权登录')}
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
                    {region === 'cn'
                      ? t('qoder.cn.oauthHint', '点击下方按钮，在浏览器中完成 Qoder CN 账号 OAuth 授权。')
                      : t('qoder.oauth.hint', '点击下方按钮，在浏览器中完成 Qoder 账号 OAuth 授权。')}
                  </p>
                  {oauthError ? (
                    <div className="add-status error">
                      <CircleAlert size={16} />
                      <span>{oauthError}</span>
                      <button className="btn btn-sm btn-outline" onClick={() => void handlePrepareOauth()}>
                        {t('common.shared.oauth.retry', '重新生成授权信息')}
                      </button>
                    </div>
                  ) : null}
                  {oauthUrl ? (
                    <div className="oauth-url-section">
                      <div className="oauth-url-box">
                        <input type="text" value={oauthUrl} readOnly />
                        <button
                          onClick={() => void handleCopyOauthUrl()}
                          title={t('qoder.oauth.copyLoginUrl', '复制登录链接')}
                          aria-label={t('qoder.oauth.copyLoginUrl', '复制登录链接')}
                        >
                          {oauthUrlCopied ? <Check size={16} /> : <Copy size={16} />}
                        </button>
                      </div>
                      <ExternalAuthorizationAction platform={platformId} url={oauthUrl} />
                      {oauthCompleting && (
                        <div className="add-status loading">
                          <RefreshCw size={16} className="loading-spinner" />
                          <span>{t('common.shared.oauth.waiting', '等待授权完成...')}</span>
                        </div>
                      )}
                      <p className="oauth-hint">{t('common.shared.oauth.hint', '完成授权后，此窗口将自动更新')}</p>
                    </div>
                  ) : (
                    <div className="oauth-loading">
                      <RefreshCw size={24} className="loading-spinner" />
                      <span>
                        {oauthPreparing
                          ? t('common.shared.oauth.preparing', '正在准备授权信息...')
                          : t('common.loading', '加载中...')}
                      </span>
                    </div>
                  )}
                </div>
              ) : addTab === 'token' ? (
                <div className="add-section">
                  <p className="section-desc">
                    {region === 'cn'
                      ? t('qoder.cn.importJsonHint', '导入由本工具导出的 Qoder CN JSON 文件。')
                      : t('accounts.importJsonHint', '导入由本工具导出的 Qoder JSON 文件。')}
                  </p>
                  <textarea
                    className="token-input"
                    value={tokenInput}
                    onChange={(event) => setTokenInput(event.target.value)}
                    placeholder={t('common.shared.token.placeholder', '粘贴 Token 或 JSON...')}
                  />
                  <button className="btn btn-primary btn-full" onClick={() => void handleTokenImport()} disabled={addStatus === 'loading' || !tokenInput.trim()}>
                    {addStatus === 'loading' ? <RefreshCw size={16} className="loading-spinner" /> : <Download size={16} />}
                    {t('common.shared.token.import', '导入')}
                  </button>
                </div>
              ) : (
                <div className="add-section">
                  <p className="section-desc">
                    {region === 'cn' ? t('qoder.cn.importLocalDesc', '从当前已登录的本机 Qoder CN 客户端导入账号。') : t('qoder.import.localDesc')}
                  </p>
                  <div className="qoder-import-source">
                    <span className="qoder-import-source-label">
                      {t('qoder.clientTarget.importSource')}
                    </span>
                    <SingleSelectDropdown
                      className="qoder-import-source-select"
                      ariaLabel={t('qoder.clientTarget.importSource')}
                      value={importClient}
                      disabled={addStatus === 'loading'}
                      onChange={(value) => {
                        setImportClient(value as QoderClient);
                        setImportNeedsOpen(false);
                        setAddStatus('idle');
                        setAddMessage(null);
                      }}
                      options={[
                        {
                          value: 'desktop',
                          disabled: !isQoderClientAvailable(region, 'desktop', isWindows, isMac),
                          label: region === 'cn'
                            ? t('qoder.clientTarget.desktopCn', 'Qoder CN 桌面端')
                            : t('qoder.clientTarget.desktop', 'Qoder 桌面端'),
                        },
                        {
                          value: 'cli',
                          label: region === 'cn' ? t('qoder.clientTarget.cliCn', 'Qoder CN CLI') : t('qoder.clientTarget.cli', 'Qoder CLI'),
                        },
                        ...(region === 'global'
                          ? [{ value: 'ide', label: t('qoder.clientTarget.ide', 'Qoder IDE') }]
                          : []),
                      ]}
                    />
                  </div>
                  <button className="btn btn-secondary btn-full" onClick={() => void handleImportLocal()} disabled={addStatus === 'loading'}>
                    {addStatus === 'loading' ? <RefreshCw size={16} className="loading-spinner" /> : <Database size={16} />}
                    {t('common.shared.addModal.import')}
                  </button>
                  {importNeedsOpen && <div className="qoder-import-initialization">
                    <p className="section-desc" role="status">{t('qoder.clientTarget.initializeHint')}</p>
                    <button type="button" className="btn btn-secondary" disabled={addStatus === 'loading'}
                      onClick={() => void openImportClient()}>
                      <Play size={16} />{t('common.open')}
                    </button>
                  </div>}
                  <div className="oauth-hint" style={{ margin: '8px 0 4px' }}>
                    {t('common.shared.import.orJson', '或从 JSON 文件导入')}
                  </div>
                  <input
                    ref={importFileInputRef}
                    type="file"
                    accept=".json,application/json"
                    style={{ display: 'none' }}
                    onChange={onImportFileChange}
                  />
                  <button className="btn btn-primary btn-full" onClick={handlePickImportFile} disabled={addStatus === 'loading'}>
                    {addStatus === 'loading' ? <RefreshCw size={16} className="loading-spinner" /> : <Upload size={16} />}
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

      {tagDeleteConfirm && (
        <div className="modal-overlay">
          <div className="modal" onClick={(event) => event.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('common.confirm')}</h2>
              <button
                className="modal-close"
                onClick={() => {
                  if (deletingTag) return;
                  setTagDeleteConfirm(null);
                  setTagDeleteConfirmError(null);
                }}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage message={tagDeleteConfirmError} scrollKey={tagDeleteConfirmErrorScrollKey} />
              <p>
                {t('accounts.confirmDeleteTag', 'Delete tag "{{tag}}"? This tag will be removed from {{count}} accounts.', {
                  tag: tagDeleteConfirm.tag,
                  count: tagDeleteConfirm.count,
                })}
              </p>
            </div>
            <div className="modal-footer">
              <button className="btn btn-secondary" onClick={() => {
                setTagDeleteConfirm(null);
                setTagDeleteConfirmError(null);
              }} disabled={deletingTag}>
                {t('common.cancel')}
              </button>
              <button className="btn btn-danger" onClick={confirmDeleteTag} disabled={deletingTag}>
                {deletingTag ? t('common.processing', '处理中...') : t('common.confirm')}
              </button>
            </div>
          </div>
        </div>
      )}

      {showTagModal && (
        <TagEditModal
          isOpen
          initialTags={accounts.find((item) => item.id === showTagModal)?.tags || []}
          availableTags={availableTags}
          onClose={() => setShowTagModal(null)}
          onSave={async (tags) => {
            await handleSaveTags(showTagModal!, tags);
          }}
        />
      )}

      {switchAccount && (
        <QoderClientLaunchDialog
          region={region}
          account={switchAccount}
          accountLabel={maskAccountText(getQoderAccountDisplayEmail(switchAccount))}
          onClose={() => setSwitchAccount(null)}
          onSubmit={submitSwitch}
          formatError={(error) => formatQoderError(error, region)}
        />
      )}

      {region === 'cn' && showCheckinModal && (
        <QoderCheckinModal
          accounts={accounts}
          platformLabel={qoderRegionLabel(region, t)}
          onClose={() => setShowCheckinModal(false)}
          onCheckinComplete={(accountId) => {
            void store.refreshToken(accountId).catch((error) => {
              console.warn('[QoderCheckin] 领取后刷新额度失败:', error);
            });
          }}
        />
      )}

      <ExportJsonModal
        batch={exportModal.batch}
        isOpen={exportModal.showModal}
        title={t('accounts.exportModal.title', '导出 JSON')}
        jsonContent={exportModal.jsonContent}
        hidden={exportModal.hidden}
        copied={exportModal.copied}
        saving={exportModal.saving}
        savedPath={exportModal.savedPath}
        canOpenSavedDirectory={exportModal.canOpenSavedDirectory}
        pathCopied={exportModal.pathCopied}
        onClose={exportModal.closeModal}
        onToggleHidden={exportModal.toggleHidden}
        onCopyJson={exportModal.copyJson}
        onSaveJson={exportModal.saveJson}
        onOpenSavedDirectory={exportModal.openSavedDirectory}
        onCopySavedPath={exportModal.copySavedPath}
      />
    </div>
  );
}
