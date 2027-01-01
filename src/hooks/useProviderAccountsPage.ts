import type { AccountRefreshSummary } from '../utils/accountRefreshBatch';
import { createAddDialogSession, type AddDialogAttempt } from '../utils/addDialogSession';
import { guideAdded, guideUsed } from '../components/account-guide/model';
import { readMissingLaunchPathApp } from '../utils/appLaunchPath';
import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { useDurableUiBooleanSetting } from './useDurableUiSetting';
import { type FlowNoticeSettingKey } from '../utils/durableUiSettings';
import { useAccountsOverviewFilterState } from './useAccountsOverviewFilterState';
import { applyExplicitApiBaseUrlToExternalImportItems } from '../utils/externalImportRouting';
/**
 * useProviderAccountsPage
 *
 * 通用 hook：封装所有 Provider AccountsPage（Kiro / Windsurf / GitHubCopilot / Codex）
 * 共享的 state、effects 和 handlers。
 *
 * 各平台页面只需提供一个 ProviderPageConfig 即可复用全部通用逻辑。
 */

import {
  useState,
  useEffect,
  useRef,
  useMemo,
  useCallback,
  type CSSProperties,
  type RefObject,
  type Dispatch,
  type SetStateAction,
} from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { open as openFileDialog } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  persistPrivacyModeEnabled,
} from '../utils/privacy';
import { useModalErrorState } from '../components/ModalErrorMessage';
import { useExportJsonModal } from './useExportJsonModal';
import type { AccountExportStatus } from './useExportJsonModal';
import type { AccountExportLoader } from '../services/accountExport';
import {
  emitAccountsChanged,
  emitCurrentAccountChanged,
  normalizeProviderPagePlatformId,
} from '../utils/accountSyncEvents';
import {
  consumeQueuedExternalProviderImportForPlatform,
  EXTERNAL_PROVIDER_IMPORT_EVENT,
  type ExternalProviderImportPayload,
} from '../utils/externalProviderImport';
import { useDropdownPanelPlacement } from './useDropdownPanelPlacement';
import { useEscClose } from './useEscClose';
import { useEnterConfirm } from './useEnterConfirm';
import {
  ACCOUNTS_OVERVIEW_FILTER_PERSISTENCE_CHANGED_EVENT,
  type AccountsOverviewFilterPersistenceChangedDetail,
  normalizeAccountsOverviewScope,
  readAccountsOverviewFilterField,
  readAccountsOverviewFilterPersistenceEnabled,
  readAccountsOverviewFilterStringArray,
  setAccountsOverviewFilterPersistenceEnabled,
} from '../utils/accountsOverviewFilterPersistence';
import { normalizeTimestamp } from '../utils/dataExtract';
import { getLocalOffsetMinutes } from '../utils/localTimeZone';
import { presentWindowsOperationError } from '../utils/windowsOperationDialog';

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export type AddModalStatus = 'idle' | 'loading' | 'success' | 'error';
const importStages = ['receiving', 'fetching', 'parsing', 'importing', 'activating', 'refreshing'] as const;
type ExternalImportStage = typeof importStages[number];
export type ExternalImportProgressStatus = ExternalImportStage | 'idle' | 'success' | 'partial' | 'error';

export type ExternalImportProgressFailure = {
  index: number;
  label: string;
  error: string;
};

export type ExternalImportProgressState = {
  runId: number;
  providerSyncError: string | null;
  syncError: string | null;
  visible: boolean;
  status: ExternalImportProgressStatus;
  steps: ExternalImportStage[];
  progress: number;
  total: number;
  success: number;
  failed: number;
  current: number;
  message: string;
  failures: ExternalImportProgressFailure[];
};
export type ViewMode = 'grid' | 'list';
export type SortDirection = 'asc' | 'desc';

/** 各平台需要提供的 OAuth 服务函数 */
export interface OAuthStartOptions {
  tabKey: string;
}

export interface OAuthService {
  startLogin: (options?: OAuthStartOptions) => Promise<OAuthStartResponse>;
  completeLogin: (loginId: string) => Promise<unknown>;
  cancelLogin: (loginId: string) => Promise<void>;
  submitCallbackUrl?: (loginId: string, callbackUrl: string) => Promise<void>;
  openAuthUrl?: (url: string, incognito?: boolean) => Promise<void>;
}

export interface OAuthStartResponse {
  loginId: string;
  userCode?: string;
  verificationUri?: string;
  verificationUriComplete?: string | null;
  expiresIn: number;
  intervalSeconds: number;
  callbackUrl?: string | null;
  /** Codex 模式使用 authUrl 而非 verificationUri */
  authUrl?: string;
}

/** 各平台需要提供的数据服务函数 */
export interface ProviderDataService<TAccount> {
  importFromJson: (content: string, onProgress?: (current: number, total: number) => void) => Promise<TAccount[]>;
  /** 批量保存导入账号的供应商配置，独立于后续切号和 API 服务同步。 */
  syncImportedProviders?: (accounts: TAccount[]) => Promise<void>;
  importFromFile?: (path: string) => Promise<unknown[]>;
  importFromLocal?: () => Promise<unknown[]>;
  addWithToken?: (token: string) => Promise<unknown>;
  exportAccounts: AccountExportLoader;
  injectToVSCode?: (accountId: string) => Promise<unknown>;
  openWebview?: (accountId: string) => Promise<unknown>;
}

/** 各平台 store 需要提供的操作 */
export interface ProviderStoreActions<TAccount> {
  accounts: TAccount[];
  currentAccountId?: string | null;
  loading: boolean;
  error?: string | null;
  fetchCurrentAccountId?: () => Promise<string | null>;
  setCurrentAccountId?: (accountId: string | null) => void;
  fetchAccounts: () => Promise<void>;
  switchAccount?: (accountId: string) => Promise<unknown>;
  touchLastUsed?: (accountId: string) => void;
  deleteAccounts: (ids: string[]) => Promise<void>;
  refreshToken: (id: string, importedAccount?: TAccount) => Promise<void>;
  refreshAllTokens: () => Promise<void | AccountRefreshSummary>;
  updateAccountTags: (id: string, tags: string[], options?: { deferRefresh?: boolean }) => Promise<unknown>;
}

/** 配置对象：各平台页面的差异化配置 */
export interface ProviderPageConfig<TAccount extends ProviderAccountBase> {
  /** 平台标识，用于日志和 localStorage key */
  platformKey: string;
  /** OAuth 日志前缀 */
  oauthLogPrefix: string;
  /** localStorage key：flow notice 折叠状态 */
  flowNoticeCollapsedKey?: FlowNoticeSettingKey;
  /** 导出文件名前缀 */
  exportFilePrefix: string;
  /** Store 操作 */
  store: ProviderStoreActions<TAccount>;
  /** OAuth 服务（可选，Codex 等使用自定义 OAuth 流程的平台可不传） */
  oauthService?: OAuthService;
  secondaryOauth?: OAuthService;
  /** 触发 OAuth 流程的 addTab key，默认 ['oauth'] */
  oauthTabKeys?: string[];
  /** 打开添加弹框时默认选中的页签，默认 'oauth'。 */
  defaultAddTab?: string;
  /** 是否在进入 OAuth 标签后自动开始；可用于需要先填写登录参数的平台。 */
  oauthAutoPrepare?: boolean | ((tabKey: string) => boolean);
  /** 数据服务 */
  dataService: ProviderDataService<TAccount>;
  /** 获取展示用 email/displayName */
  getDisplayEmail: (account: TAccount) => string;
  isAuthExpiredError?: (error: unknown) => boolean;
  isAccountAuthExpired?: (accountId: string) => boolean;
  /** 切号注入成功后的扩展回调（可选） */
  onInjectSuccess?: (params: {
    accountId: string;
    account: TAccount | undefined;
    displayEmail: string;
  }) => void | Promise<void>;
  /** OAuth 成功后的提示文案（可选） */
  resolveOauthSuccessMessage?: () => string;
  /** 外部浏览器导入完成后的扩展处理（可选） */
  onExternalImportCompleted?: (accountIds: string[]) => void | Promise<void>;
  /** 首次渲染时使用的搜索内容 */
  searchPersistenceField?: string;
  defaultSortBy?: string;
  /**
   * 自定义删除确认的 Enter 行为（例如 Codex 批量删除）。
   * 未提供时 Enter 调用内置 confirmDelete。
   */
  onEnterConfirmDelete?: () => void | Promise<void>;
  /** 额外的删除确认忙碌态（与 deleting 叠加，为 true 时禁用 Enter） */
  isDeleteConfirmBusy?: boolean;
  /** 关闭内置删除确认的 Enter 绑定（页面自行 useEnterConfirm 时使用） */
  disableEnterConfirmDelete?: boolean;
}

export interface ProviderAccountBase {
  id: string;
  created_at: number;
  tags?: string[] | null;
}

const DEFAULT_SORT_BY = 'created_at';
const DEFAULT_SORT_DIRECTION: SortDirection = 'desc';
const DEFAULT_VIEW_MODE: ViewMode = 'grid';

const normalizeSortDirection = (value: string | null): SortDirection =>
  value === 'asc' ? 'asc' : DEFAULT_SORT_DIRECTION;

const normalizeViewMode = (value: string | null): ViewMode =>
  value === 'list' ? 'list' : DEFAULT_VIEW_MODE;

const FILTER_FIELD_FILTER_TYPE = 'filter_type';
const FILTER_FIELD_SORT_BY = 'sort_by';
const FILTER_FIELD_SORT_DIRECTION = 'sort_direction';
const FILTER_FIELD_TAGS = 'tags';
const FILTER_FIELD_GROUP_BY_TAG = 'group_by_tag';

const normalizeStringArray = (value: unknown): string[] =>
  Array.isArray(value)
    ? value
        .filter((item): item is string => typeof item === 'string')
        .map((item) => item.trim())
        .filter(Boolean)
    : [];

type ExternalImportBundleParseMessages = {
  invalidJson: string;
  empty: string;
  providerMismatch: string;
  noItems: string;
  rawLineNoRefreshToken: (line: number) => string;
  rawLineMultipleRefreshTokens: (line: number) => string;
};

const CODEX_REFRESH_TOKEN_PATTERN = /rt_[A-Za-z0-9._-]+/g;
const readBundleMessage = (value: unknown): string | null => {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
};

const parseLineDelimitedJsonObjects = (
  rawContent: string,
  invalidJsonMessage: string,
): unknown[] | null => {
  const lines = rawContent
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

  if (lines.length <= 1) return null;

  return lines.map((line) => {
    let parsed: unknown;
    try {
      parsed = JSON.parse(line) as unknown;
    } catch {
      throw new Error(invalidJsonMessage);
    }
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error(invalidJsonMessage);
    }
    return parsed;
  });
};

const isCodexDirectImportItem = (value: unknown): boolean => {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const payload = value as Record<string, unknown>;
  const tokens = payload.tokens;
  if (
    typeof payload.id_token === 'string' &&
    payload.id_token.trim() &&
    typeof payload.access_token === 'string' &&
    payload.access_token.trim()
  ) {
    return true;
  }
  if (typeof payload.refresh_token === 'string' && payload.refresh_token.trim()) {
    return true;
  }
  if (
    typeof payload.auth_mode === 'string' &&
    payload.auth_mode.trim().toLowerCase() === 'apikey' &&
    typeof payload.OPENAI_API_KEY === 'string' &&
    payload.OPENAI_API_KEY.trim()
  ) {
    return true;
  }
  if (!tokens || typeof tokens !== 'object' || Array.isArray(tokens)) return false;
  const tokenPayload = tokens as Record<string, unknown>;
  const hasFullTokens =
    typeof tokenPayload.id_token === 'string' &&
    tokenPayload.id_token.trim() &&
    typeof tokenPayload.access_token === 'string' &&
    tokenPayload.access_token.trim();
  const hasRefreshTokenOnly =
    typeof tokenPayload.refresh_token === 'string' && tokenPayload.refresh_token.trim();
  return Boolean(hasFullTokens || hasRefreshTokenOnly);
};

const parseCodexRawRefreshTokenItems = (
  rawContent: string,
  messages: ExternalImportBundleParseMessages,
): unknown[] | null => {
  const lines = rawContent
    .split(/\r?\n/)
    .map((line, index) => ({ line: line.trim(), lineNumber: index + 1 }))
    .filter((item) => item.line.length > 0);

  if (lines.length === 0) return null;

  const items: unknown[] = [];
  for (const item of lines) {
    const matches = [...item.line.matchAll(CODEX_REFRESH_TOKEN_PATTERN)];
    if (matches.length === 0) {
      throw new Error(messages.rawLineNoRefreshToken(item.lineNumber));
    }
    if (matches.length > 1) {
      throw new Error(messages.rawLineMultipleRefreshTokens(item.lineNumber));
    }

    const match = matches[0];
    const refreshToken = match[0].trim();
    const accountNote = item.line.slice(0, match.index ?? 0).trim();
    items.push({
      refresh_token: refreshToken,
      ...(accountNote ? { account_note: accountNote } : {}),
    });
  }

  return items.length > 0 ? items : null;
};

const resolveExternalImportBundleItems = (
  rawContent: string,
  platformId: string,
  messages: ExternalImportBundleParseMessages,
): unknown[] => {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawContent) as unknown;
  } catch {
    let lineDelimitedError: unknown = null;
    try {
      const lineDelimitedItems = parseLineDelimitedJsonObjects(rawContent, messages.invalidJson);
      if (lineDelimitedItems && lineDelimitedItems.length > 0) {
        return lineDelimitedItems;
      }
    } catch (error) {
      lineDelimitedError = error;
    }

    if (platformId === 'codex') {
      try {
        const rawRefreshTokenItems = parseCodexRawRefreshTokenItems(rawContent, messages);
        if (rawRefreshTokenItems && rawRefreshTokenItems.length > 0) {
          return rawRefreshTokenItems;
        }
      } catch (error) {
        throw error;
      }
    }

    if (lineDelimitedError) throw lineDelimitedError;
    throw new Error(messages.invalidJson);
  }

  if (parsed && typeof parsed === 'object' && 'code' in parsed) {
    const code = (parsed as { code?: unknown }).code;
    if (code !== 200 && code !== '200') {
      throw new Error(
        readBundleMessage((parsed as { msg?: unknown }).msg) ??
          readBundleMessage((parsed as { message?: unknown }).message) ??
          readBundleMessage((parsed as { error?: unknown }).error) ??
          messages.empty,
      );
    }
  }

  const root =
    parsed && typeof parsed === 'object' && 'data' in parsed
      ? (parsed as { data?: unknown }).data
      : parsed;

  if (typeof root === 'string') {
    return resolveExternalImportBundleItems(root, platformId, messages);
  }

  if (Array.isArray(root)) {
    if (root.length === 0) {
      throw new Error(messages.noItems);
    }
    return root;
  }

  if (!root || typeof root !== 'object') {
    throw new Error(messages.empty);
  }

  const provider = (root as { provider?: unknown }).provider;
  if (typeof provider === 'string' && provider.trim() && provider.trim() !== platformId) {
    throw new Error(messages.providerMismatch);
  }

  const items = (root as { items?: unknown }).items;
  if (Array.isArray(items) && items.length > 0) {
    return items;
  }

  if (platformId === 'codex' && isCodexDirectImportItem(root)) {
    return [root];
  }

  if (!Array.isArray(items) || items.length === 0) {
    throw new Error(messages.noItems);
  }

  throw new Error(messages.noItems);
};

const buildInitialExternalImportProgress = (): ExternalImportProgressState => ({
  runId: 0,
  providerSyncError: null,
  syncError: null,
  visible: false,
  status: 'idle',
  steps: [],
  progress: 0,
  total: 0,
  success: 0,
  failed: 0,
  current: 0,
  message: '',
  failures: [],
});

export const isExternalImportRunning = (status: ExternalImportProgressStatus): status is ExternalImportStage =>
  importStages.some(step => step === status);

const resolveExternalImportItemLabel = (
  item: unknown,
  fallback: string,
): string => {
  if (!item || typeof item !== 'object') return fallback;
  const payload = item as Record<string, unknown>;
  const profile = payload['https://api.openai.com/profile'];
  const auth = payload['https://api.openai.com/auth'];
  const candidates = [
    payload.email,
    payload.account_email,
    payload.id,
    profile && typeof profile === 'object'
      ? (profile as Record<string, unknown>).email
      : null,
    auth && typeof auth === 'object'
      ? (auth as Record<string, unknown>).chatgpt_user_id
      : null,
  ];
  for (const candidate of candidates) {
    if (typeof candidate === 'string' && candidate.trim()) {
      return candidate.trim();
    }
  }
  return fallback;
};

// ---------------------------------------------------------------------------
// Hook return type
// ---------------------------------------------------------------------------

export interface UseProviderAccountsPageReturn {
  accountListError?: string | null;
  retryAccountList: () => Promise<void>;
  guideReady: boolean;
  guidePlatform: ReturnType<typeof normalizeProviderPagePlatformId>;
  // i18n
  t: ReturnType<typeof useTranslation>['t'];
  locale: string;

  // Privacy
  privacyModeEnabled: boolean;
  togglePrivacyMode: () => void;
  maskAccountText: (value?: string | null) => string;

  // View mode
  viewMode: ViewMode;
  setViewMode: (mode: ViewMode) => void;

  // Search & Filter
  searchQuery: string;
  setSearchQuery: (q: string) => void;
  filterPersistenceEnabled: boolean;
  setFilterPersistenceEnabled: (enabled: boolean) => void;
  filterPersistenceScope: string;
  filterType: string;
  setFilterType: (type: string) => void;

  // Sort
  sortBy: string;
  setSortBy: (sort: string) => void;
  sortDirection: SortDirection;
  setSortDirection: Dispatch<SetStateAction<SortDirection>>;

  // Selection
  selected: Set<string>;
  setSelected: Dispatch<SetStateAction<Set<string>>>;
  toggleSelect: (id: string) => void;
  toggleSelectAll: (filteredIds: string[]) => void;

  // Tags
  tagFilter: string[];
  setTagFilter: (tags: string[]) => void;
  groupByTag: boolean;
  setGroupByTag: (v: boolean) => void;
  showTagFilter: boolean;
  setShowTagFilter: Dispatch<SetStateAction<boolean>>;
  showTagModal: string | null;
  setShowTagModal: (id: string | null) => void;
  tagFilterRef: RefObject<HTMLDivElement | null>;
  tagFilterPanelRef: RefObject<HTMLDivElement | null>;
  tagFilterPanelPlacement: 'top' | 'bottom';
  tagFilterScrollContainerStyle: CSSProperties | undefined;
  availableTags: string[];
  toggleTagFilterValue: (tag: string) => void;
  clearTagFilter: () => void;
  tagDeleteConfirm: { tag: string; count: number } | null;
  tagDeleteConfirmError: string | null;
  tagDeleteConfirmErrorScrollKey: number;
  setTagDeleteConfirm: (v: { tag: string; count: number } | null) => void;
  deletingTag: boolean;
  requestDeleteTag: (tag: string) => void;
  confirmDeleteTag: () => Promise<void>;
  openTagModal: (accountId: string) => void;
  handleSaveTags: (tags: string[]) => Promise<void>;

  // CRUD
  refreshing: string | null;
  refreshingAll: boolean;
  injecting: string | null;
  handleRefresh: (accountId: string) => Promise<void>;
  handleRefreshAll: () => Promise<void>;
  handleDelete: (accountId: string) => void;
  handleBatchDelete: () => void;
  deleteConfirm: { ids: string[]; message: string } | null;
  deleteConfirmError: string | null;
  deleteConfirmErrorScrollKey: number;
  setDeleteConfirm: (v: { ids: string[]; message: string } | null) => void;
  deleting: boolean;
  confirmDelete: () => Promise<void>;

  // Messages
  message: { text: string; tone?: 'error' | 'success' } | null;
  setMessage: (
    msg:
      | {
          text: string;
          tone?: 'error' | 'success';
        }
      | null
  ) => void;

  // Export
  exporting: boolean;
  handleExport: (scopeIds?: string[]) => Promise<void>;
  handleExportByIds: (ids: string[], fileNameBase?: string) => Promise<void>;
  getScopedSelectedCount: (scopeIds?: string[]) => number;
  showExportModal: boolean;
  closeExportModal: () => void;
  exportJsonContent: string;
  exportBatch?: AccountExportStatus;
  exportJsonHidden: boolean;
  toggleExportJsonHidden: () => void;
  exportJsonCopied: boolean;
  copyExportJson: () => Promise<void>;
  savingExportJson: boolean;
  saveExportJson: () => Promise<void>;
  exportSavedPath: string | null;
  canOpenExportSavedDirectory: boolean;
  openExportSavedDirectory: () => Promise<void>;
  copyExportSavedPath: () => Promise<void>;
  exportPathCopied: boolean;

  // Add modal
  showAddModal: boolean;
  setShowAddModal: (v: boolean) => void;
  addTab: string;
  setAddTab: (tab: string) => void;
  addStatus: AddModalStatus;
  setAddStatus: (s: AddModalStatus) => void;
  addMessage: string | null;
  setAddMessage: (msg: string | null) => void;
  addErrorScrollKey: number;
  tokenInput: string;
  setTokenInput: (v: string) => void;
  importing: boolean;
  setImporting: (v: boolean) => void;
  openAddModal: (tab: string) => void;
  closeAddModal: () => void;
  resetAddModalState: () => void;
  beginAddAttempt: () => AddDialogAttempt;
  handleTokenImport: () => Promise<void>;
  handleImportJsonFile: (file: File) => Promise<void>;
  handleImportFromLocal: (() => Promise<void>) | null;
  handlePickImportFile: () => void;
  importFileInputRef: RefObject<HTMLInputElement | null>;
  externalImportProgress: ExternalImportProgressState;
  closeExternalImportProgressModal: () => void;

  // OAuth (device flow style: Kiro / Windsurf / GHCP)
  oauthUrl: string | null;
  oauthCallbackUrl: string | null;
  oauthUrlCopied: boolean;
  oauthUserCode: string | null;
  oauthUserCodeCopied: boolean;
  oauthMeta: { expiresIn: number; intervalSeconds: number } | null;
  oauthPrepareError: string | null;
  oauthCompleteError: string | null;
  oauthPolling: boolean;
  oauthTimedOut: boolean;
  oauthManualCallbackInput: string;
  setOauthManualCallbackInput: (value: string) => void;
  oauthManualCallbackSubmitting: boolean;
  oauthManualCallbackError: string | null;
  oauthSupportsManualCallback: boolean;
  prepareOauthUrl: () => void;
  oauthMethod: 'primary' | 'secondary';
  selectOauthMethod: (method: 'primary' | 'secondary') => void;
  handleCopyOauthUrl: () => Promise<void>;
  handleCopyOauthUserCode: () => Promise<void>;
  handleRetryOauth: () => void;
  handleRetryOauthComplete: () => void;
  handleOpenOauthUrlWithMode: (incognito: boolean) => Promise<void>;
  handleSubmitOauthCallbackUrl: () => Promise<void>;

  // Inject / Switch
  handleInjectToVSCode: ((accountId: string) => Promise<void>) | null;

  // WebView（网页会话）
  handleOpenWebview: ((accountId: string) => Promise<void>) | null;
  webviewing: string | null;

  // Flow notice
  isFlowNoticeCollapsed: boolean;
  setIsFlowNoticeCollapsed: Dispatch<SetStateAction<boolean>>;

  // Current account
  currentAccountId: string | null;
  setCurrentAccountId: (id: string | null) => void;

  // Utilities
  formatDate: (timestamp: number, style?: 'month-day') => string;
  normalizeTag: (tag: string) => string;
  resolveDefaultExportPath: (fileName: string) => Promise<string>;
  saveJsonFile: (json: string, defaultFileName: string) => Promise<string | null>;
}

// ---------------------------------------------------------------------------
// Hook implementation
// ---------------------------------------------------------------------------

export function useProviderAccountsPage<TAccount extends ProviderAccountBase>(
  config: ProviderPageConfig<TAccount>,
): UseProviderAccountsPageReturn {
  const { t, i18n } = useTranslation();
  const locale = i18n.language || 'zh-CN';


  const {
    platformKey,
    oauthLogPrefix,
    flowNoticeCollapsedKey,
    exportFilePrefix,
    store,
    oauthService,
    secondaryOauth,
    oauthTabKeys: oauthTabKeysConfig,
    defaultAddTab: defaultAddTabConfig,
    oauthAutoPrepare: oauthAutoPrepareConfig,
    dataService,
    isAccountAuthExpired,
    isAuthExpiredError,
    searchPersistenceField,
    defaultSortBy: defaultSortByConfig,
    onExternalImportCompleted,
  } = config;
  const defaultSortBy = defaultSortByConfig?.trim() || DEFAULT_SORT_BY;
  const defaultAddTab = defaultAddTabConfig?.trim() || 'oauth';

  const oauthTabKeys = useMemo(() => {
    const normalized = (oauthTabKeysConfig || [])
      .map((item) => item.trim())
      .filter(Boolean);
    return normalized.length > 0 ? normalized : ['oauth'];
  }, [oauthTabKeysConfig]);
  const platformId = useMemo(
    () => normalizeProviderPagePlatformId(platformKey),
    [platformKey],
  );

  const {
    accounts,
    currentAccountId: storeCurrentAccountId,
    error: storeError,
    fetchAccounts,
    fetchCurrentAccountId: storeFetchCurrentAccountId,
    deleteAccounts,
    refreshToken,
    refreshAllTokens,
    switchAccount,
    touchLastUsed,
    setCurrentAccountId: setStoreCurrentAccountId,
    updateAccountTags,
  } = store;
  const filterPersistenceScope = useMemo(
    () => normalizeAccountsOverviewScope(platformKey),
    [platformKey],
  );
  const [filterPersistenceEnabled, setFilterPersistenceEnabledState] = useState<boolean>(() =>
    readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope),
  );
  const managesCurrentAccountId = typeof setStoreCurrentAccountId === 'function';

  const setFilterPersistenceEnabled = useCallback(
    (enabled: boolean) => {
      setFilterPersistenceEnabledState(enabled);
      setAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope, enabled);
    },
    [filterPersistenceScope],
  );

  useEffect(() => {
    const handleFilterPersistenceChanged = (event: Event) => {
      const detail = (event as CustomEvent<AccountsOverviewFilterPersistenceChangedDetail>).detail;
      if (!detail || detail.scope !== filterPersistenceScope) {
        return;
      }
      setFilterPersistenceEnabledState(Boolean(detail.enabled));
    };
    window.addEventListener(
      ACCOUNTS_OVERVIEW_FILTER_PERSISTENCE_CHANGED_EVENT,
      handleFilterPersistenceChanged as EventListener,
    );
    return () => {
      window.removeEventListener(
        ACCOUNTS_OVERVIEW_FILTER_PERSISTENCE_CHANGED_EVENT,
        handleFilterPersistenceChanged as EventListener,
      );
    };
  }, [filterPersistenceScope]);

  // ─── Privacy ──────────────────────────────────────────────────────────
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault(),
  );

  const togglePrivacyMode = useCallback(() => {
    setPrivacyModeEnabled((prev) => {
      const next = !prev;
      persistPrivacyModeEnabled(next);
      return next;
    });
  }, []);

  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );

  // ─── View Mode ────────────────────────────────────────────────────────
  const viewField = 'v2_view_mode';
  const [viewMode, setViewMode] = useAccountsOverviewFilterState<ViewMode>(filterPersistenceScope, viewField, () => {
    const initial = DEFAULT_VIEW_MODE;
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) return initial;
    return normalizeViewMode(readAccountsOverviewFilterField<string | null>(filterPersistenceScope, viewField, initial));
  });

  // ─── Search & Filter ──────────────────────────────────────────────────
  const [searchQuery, setSearchQuery] = useAccountsOverviewFilterState(
    filterPersistenceScope,
    searchPersistenceField,
    () => {
      if (!searchPersistenceField || !readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) return '';
      return readAccountsOverviewFilterField(filterPersistenceScope, searchPersistenceField, '');
    },
  );
  const [filterType, setFilterType] = useAccountsOverviewFilterState<string>(filterPersistenceScope, FILTER_FIELD_FILTER_TYPE, () => {
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) {
      return 'all';
    }
    const saved = readAccountsOverviewFilterField<string | null>(
      filterPersistenceScope,
      FILTER_FIELD_FILTER_TYPE,
      null,
    );
    return saved?.trim() ? saved : 'all';
  });

  // ─── Sort ─────────────────────────────────────────────────────────────
  const [sortBy, setSortBy] = useAccountsOverviewFilterState<string>(filterPersistenceScope, FILTER_FIELD_SORT_BY, () => {
    // Explicit default (e.g. Codex custom-sort active flag) wins over stale saved sort (#1123).
    if (defaultSortBy === 'custom') {
      return 'custom';
    }
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) {
      return defaultSortBy;
    }
    const saved = readAccountsOverviewFilterField<string | null>(
      filterPersistenceScope,
      FILTER_FIELD_SORT_BY,
      null,
    );
    return saved?.trim() ? saved : defaultSortBy;
  });
  const [sortDirection, setSortDirection] = useAccountsOverviewFilterState<SortDirection>(filterPersistenceScope, FILTER_FIELD_SORT_DIRECTION, () => {
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) {
      return DEFAULT_SORT_DIRECTION;
    }
    const saved = readAccountsOverviewFilterField<string | null>(
      filterPersistenceScope,
      FILTER_FIELD_SORT_DIRECTION,
      null,
    );
    return normalizeSortDirection(saved);
  });

  // ─── Selection ────────────────────────────────────────────────────────
  const [selected, setSelected] = useState<Set<string>>(new Set());

  useEffect(() => {
    setSelected((prev) => {
      if (prev.size === 0) return prev;
      const existingIds = new Set(accounts.map((account) => account.id));
      const next = new Set([...prev].filter((id) => existingIds.has(id)));
      return next.size === prev.size ? prev : next;
    });
  }, [accounts]);

  const toggleSelect = useCallback((id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const toggleSelectAll = useCallback(
    (filteredIds: string[]) => {
      const scopedIds = Array.from(new Set(filteredIds.filter(Boolean)));
      if (scopedIds.length === 0) {
        return;
      }
      const allSelected = scopedIds.every((id) => selected.has(id));
      setSelected((prev) => {
        const next = new Set(prev);
        if (allSelected) {
          scopedIds.forEach((id) => next.delete(id));
        } else {
          scopedIds.forEach((id) => next.add(id));
        }
        return next;
      });
    },
    [selected],
  );

  // ─── Tags ─────────────────────────────────────────────────────────────
  const [tagFilter, setTagFilter] = useAccountsOverviewFilterState<string[]>(filterPersistenceScope, FILTER_FIELD_TAGS, () => {
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) {
      return [];
    }
    return normalizeStringArray(
      readAccountsOverviewFilterStringArray(filterPersistenceScope, FILTER_FIELD_TAGS),
    );
  });
  const [groupByTag, setGroupByTag] = useAccountsOverviewFilterState<boolean>(filterPersistenceScope, FILTER_FIELD_GROUP_BY_TAG, () => {
    if (!readAccountsOverviewFilterPersistenceEnabled(filterPersistenceScope)) {
      return false;
    }
    return Boolean(
      readAccountsOverviewFilterField<unknown>(
        filterPersistenceScope,
        FILTER_FIELD_GROUP_BY_TAG,
        false,
      ),
    );
  });
  const [showTagFilter, setShowTagFilter] = useState(false);
  const [showTagModal, setShowTagModal] = useState<string | null>(null);
  const [tagDeleteConfirm, rawSetTagDeleteConfirm] = useState<{
    tag: string;
    count: number;
  } | null>(null);
  const {
    message: tagDeleteConfirmError,
    scrollKey: tagDeleteConfirmErrorScrollKey,
    set: setTagDeleteConfirmError,
  } = useModalErrorState();
  const [deletingTag, setDeletingTag] = useState(false);
  const setTagDeleteConfirm = useCallback((value: { tag: string; count: number } | null) => {
    setTagDeleteConfirmError(null);
    rawSetTagDeleteConfirm(value);
  }, []);
  const tagFilterRef = useRef<HTMLDivElement | null>(null);

  const normalizeTag = useCallback((tag: string) => tag.trim().toLowerCase(), []);

  const availableTags = useMemo(() => {
    const set = new Set<string>();
    accounts.forEach((account) => {
      (account.tags || []).forEach((tag) => {
        const normalized = normalizeTag(tag);
        if (normalized) set.add(normalized);
      });
    });
    return Array.from(set).sort((a, b) => a.localeCompare(b));
  }, [accounts, normalizeTag]);
  const {
    panelRef: tagFilterPanelRef,
    panelPlacement: tagFilterPanelPlacement,
    scrollContainerStyle: tagFilterScrollContainerStyle,
  } = useDropdownPanelPlacement(tagFilterRef, showTagFilter, availableTags.length);

  const toggleTagFilterValue = useCallback((tag: string) => {
    setTagFilter((prev) => {
      if (prev.includes(tag)) return prev.filter((item) => item !== tag);
      return [...prev, tag];
    });
  }, []);

  const clearTagFilter = useCallback(() => {
    setTagFilter([]);
  }, []);

  const requestDeleteTag = useCallback(
    (tag: string) => {
      const normalized = normalizeTag(tag);
      if (!normalized) return;
      const count = accounts.filter((acc) =>
        (acc.tags || []).some((t) => normalizeTag(t) === normalized),
      ).length;
      setTagDeleteConfirm({ tag: normalized, count });
    },
    [accounts, normalizeTag],
  );

  const confirmDeleteTag = useCallback(async () => {
    if (!tagDeleteConfirm || deletingTag) return;
    setDeletingTag(true);
    setTagDeleteConfirmError(null);
    const target = tagDeleteConfirm.tag;
    try {
      const affectedAccounts = accounts.filter((acc) =>
        (acc.tags || []).some((t) => normalizeTag(t) === target),
      );
      const failures: string[] = [];
      for (const acc of affectedAccounts) {
        const newTags = (acc.tags || []).filter((t) => normalizeTag(t) !== target);
        try {
          await updateAccountTags(acc.id, newTags, { deferRefresh: true });
        } catch (error) {
          failures.push(`${maskAccountText(config.getDisplayEmail(acc))}: ${String(error).replace(/^Error:\s*/, '')}`);
        }
      }
      if (affectedAccounts.length) await fetchAccounts();
      if (failures.length) {
        setTagDeleteConfirm({ tag: target, count: failures.length });
        setTagDeleteConfirmError(t('messages.importPartialFailed', {
          failCount: failures.length, failList: failures.join('\n'),
        }));
        return;
      }
      setTagFilter((prev) => prev.filter((t) => normalizeTag(t) !== target));
      setTagDeleteConfirm(null);
    } catch (error) {
      setTagDeleteConfirmError(
        t('messages.actionFailed', {
          action: t('common.delete'),
          error: String(error),
        }),
      );
    } finally {
      setDeletingTag(false);
    }
  }, [tagDeleteConfirm, deletingTag, accounts, normalizeTag, updateAccountTags, fetchAccounts, maskAccountText,
    config.getDisplayEmail, setTagDeleteConfirm, setTagDeleteConfirmError, t]);

  const openTagModal = useCallback((accountId: string) => {
    setShowTagModal(accountId);
  }, []);

  const handleSaveTags = useCallback(
    async (tags: string[]) => {
      if (!showTagModal) return;
      const scrollY = window.scrollY;
      await updateAccountTags(showTagModal, tags);
      setShowTagModal(null);
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => {
          window.scrollTo({ top: scrollY, behavior: 'auto' });
        });
      });
    },
    [showTagModal, updateAccountTags],
  );

  // ─── Tag filter click-outside ─────────────────────────────────────────
  useEffect(() => {
    if (!showTagFilter) return;
    const handleClick = (event: MouseEvent) => {
      if (!tagFilterRef.current) return;
      if (!containsWithScrollbar(tagFilterRef.current, event.target as Node)) {
        setShowTagFilter(false);
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  }, [showTagFilter]);

  // ─── Fetch on mount ───────────────────────────────────────────────────
  const [guideLoaded, setGuideLoaded] = useState(false);
  useEffect(() => {
    let mounted = true;
    void fetchAccounts().then(() => { if (mounted) setGuideLoaded(true); });
    return () => { mounted = false; };
  }, [fetchAccounts]);

  // ─── CRUD ─────────────────────────────────────────────────────────────
  const [refreshing, setRefreshing] = useState<string | null>(null);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [injecting, setInjecting] = useState<string | null>(null);
  const [deleteConfirm, rawSetDeleteConfirm] = useState<{
    ids: string[];
    message: string;
  } | null>(null);
  const {
    message: deleteConfirmError,
    scrollKey: deleteConfirmErrorScrollKey,
    set: setDeleteConfirmError,
  } = useModalErrorState();
  const [deleting, setDeleting] = useState(false);
  const [message, setMessage] = useState<{ text: string; tone?: 'error' | 'success' } | null>(null);

  useEffect(() => {
    if (platformId !== 'codex' || !message || message.tone === 'error') return;
    const timer = window.setTimeout(() => {
      setMessage((current) => current === message ? null : current);
    }, 5000);
    return () => window.clearTimeout(timer);
  }, [message, platformId]);
  const refreshRequestId = useRef(0);
  const refreshingAllRef = useRef(false);
  const refreshMessageId = useRef(0);
  const setDeleteConfirm = useCallback((value: { ids: string[]; message: string } | null) => {
    setDeleteConfirmError(null);
    rawSetDeleteConfirm(value);
  }, []);

  const handleRefresh = useCallback(
    async (accountId: string) => {
      const requestId = ++refreshRequestId.current;
      const messageId = ++refreshMessageId.current;
      setRefreshing(accountId);
      setMessage(null);
      try {
        await refreshToken(accountId);
        if (messageId === refreshMessageId.current) {
          setMessage(isAccountAuthExpired?.(accountId)
            ? { text: t('common.shared.quota.authExpired'), tone: 'error' }
            : { text: t('common.shared.refreshSuccess'), tone: 'success' });
        }
      } catch (e) {
        console.error(e);
        if (messageId === refreshMessageId.current) {
          setMessage({
            text: isAuthExpiredError?.(e)
              ? t('common.shared.quota.authExpired')
              : t('common.shared.refreshFailed', { error: String(e).replace(/^Error:\s*/, '').trim() }),
            tone: 'error',
          });
        }
      } finally {
        if (requestId === refreshRequestId.current) setRefreshing(null);
      }
    },
    [isAccountAuthExpired, isAuthExpiredError, refreshToken, t],
  );

  const handleRefreshAll = useCallback(async () => {
    if (refreshingAllRef.current) return;
    refreshingAllRef.current = true;
    const messageId = ++refreshMessageId.current;
    setRefreshingAll(true);
    setMessage(null);
    try {
      const report = await refreshAllTokens();
      if (report && messageId === refreshMessageId.current && (report.succeeded || report.failed)) {
        const counts = t('common.shared.refreshCounts', { succeeded: report.succeeded, failed: report.failed });
        setMessage({
          text: report.firstError ? `${counts} · ${report.firstError}` : counts,
          tone: report.failed > 0 ? 'error' : 'success',
        });
      }
    } catch (error) {
      if (messageId === refreshMessageId.current) {
        setMessage({
          text: t('common.shared.refreshFailed', { error: String(error).replace(/^Error:\s*/, '').trim() }),
          tone: 'error',
        });
      }
    } finally {
      refreshingAllRef.current = false;
      setRefreshingAll(false);
    }
  }, [refreshAllTokens, t]);

  const handleDelete = useCallback(
    (accountId: string) => {
      setDeleteConfirm({
        ids: [accountId],
        message: t('messages.deleteConfirm', '确定要删除此账号吗？'),
      });
    },
    [t],
  );

  const handleBatchDelete = useCallback(() => {
    if (selected.size === 0) return;
    const existingIds = new Set(accounts.map((account) => account.id));
    const ids = Array.from(selected).filter((id) => existingIds.has(id));
    if (ids.length === 0) return;
    setDeleteConfirm({
      ids,
      message: t('messages.batchDeleteConfirm', { count: ids.length }),
    });
  }, [accounts, selected, t]);

  const confirmDelete = useCallback(async () => {
    if (!deleteConfirm || deleting) return;
    setDeleting(true);
    setDeleteConfirmError(null);
    try {
      await deleteAccounts(deleteConfirm.ids);
      setSelected((prev) => {
        const next = new Set(prev);
        deleteConfirm.ids.forEach((id) => next.delete(id));
        return next;
      });
      setDeleteConfirm(null);
      // 删除成功后清掉页顶红色报错，避免旧错误残留（#1160）
      setMessage(null);
    } catch (error) {
      setDeleteConfirmError(
        t('messages.actionFailed', {
          action: t('common.delete'),
          error: String(error),
        }),
      );
    } finally {
      setDeleting(false);
    }
  }, [deleteConfirm, deleting, deleteAccounts, setDeleteConfirm, t]);

  // ─── Inject ───────────────────────────────────────────────────────────
  const handleInjectToVSCode = useMemo(() => {
    if (!dataService.injectToVSCode) return null;
    const injectFn = dataService.injectToVSCode;
    const resolveCurrent = platformKey === 'grok' || platformKey === 't3code';
    return async (accountId: string) => {
      setMessage(null);
      setInjecting(accountId);
      const account = accounts.find((item) => item.id === accountId);
      const displayEmail = account ? config.getDisplayEmail(account) : accountId;
      try {
        await injectFn(accountId);
        let resolvedCurrentAccountId: string | null = accountId;
        if (resolveCurrent && storeFetchCurrentAccountId) {
          resolvedCurrentAccountId = await storeFetchCurrentAccountId();
        } else {
          setCurrentAccountId(accountId);
          touchLastUsed?.(accountId);
        }
        if (resolvedCurrentAccountId === accountId) guideUsed(platformId, accountId);
        if (platformId) {
          await emitCurrentAccountChanged({
            platformId,
            accountId: resolvedCurrentAccountId,
            reason: 'switch',
          });
        }
        setMessage({
          text: platformKey === 't3code' && resolvedCurrentAccountId !== accountId
            ? t('t3code.pendingSyncIdentity')
            : t('messages.switched', { email: maskAccountText(displayEmail) }),
        });
        if (config.onInjectSuccess) {
          try {
            await config.onInjectSuccess({
              accountId,
              account,
              displayEmail,
            });
          } catch (callbackError) {
            console.error(`[${platformKey}] onInjectSuccess callback failed:`, callbackError);
          }
        }
        await fetchAccounts();
      } catch (e: unknown) {
        const missingApp = readMissingLaunchPathApp(e);
        if (missingApp === 'workbuddy_ai' || missingApp === 'minimaxcode' || missingApp === 'zcode' || missingApp === 't3code' || missingApp === 'qoder') {
          setInjecting(null);
          if (String(e).startsWith('APP_PATH_MISSING_AFTER_SWITCH:')) await fetchAccounts();
          return;
        }
        const retrySwitch = async () => {
          await injectFn(accountId);
          let resolvedCurrentAccountId: string | null = accountId;
          if (resolveCurrent && storeFetchCurrentAccountId) {
            resolvedCurrentAccountId = await storeFetchCurrentAccountId();
          } else {
            setCurrentAccountId(accountId);
            touchLastUsed?.(accountId);
          }
          if (resolvedCurrentAccountId === accountId) guideUsed(platformId, accountId);
          if (platformId) {
            await emitCurrentAccountChanged({
              platformId,
              accountId: resolvedCurrentAccountId,
              reason: 'switch',
            });
          }
          setMessage({
            text: platformKey === 't3code' && resolvedCurrentAccountId !== accountId
              ? t('t3code.pendingSyncIdentity')
              : t('messages.switched', { email: maskAccountText(displayEmail) }),
          });
          await Promise.resolve(config.onInjectSuccess?.({
            accountId,
            account,
            displayEmail,
          }));
        };
        if (
          presentWindowsOperationError({
            error: e,
            operation: 'launch_app',
            retry: retrySwitch,
            manualContinue: retrySwitch,
          })
        ) {
          setInjecting(null);
          return;
        }
        setMessage({
          text: t('messages.switchFailed', {
            error: String(e) || t('common.failed', 'Failed'),
          }),
          tone: 'error',
        });
      }
      setInjecting(null);
    };
  }, [
    accounts,
    config,
    dataService.injectToVSCode,
    fetchAccounts,
    maskAccountText,
    platformId,
    platformKey,
    storeFetchCurrentAccountId,
    t,
    touchLastUsed,
  ]);

  // ─── WebView（网页会话） ───────────────────────────────────────────────
  const [webviewing, setWebviewing] = useState<string | null>(null);
  const handleOpenWebview = useMemo(() => {
    if (!dataService.openWebview) return null;
    const openFn = dataService.openWebview;
    return async (accountId: string) => {
      setMessage(null);
      setWebviewing(accountId);
      const account = accounts.find((item) => item.id === accountId);
      const displayEmail = account ? config.getDisplayEmail(account) : accountId;
      try {
        await openFn(accountId);
        setMessage({
          text: t('common.shared.webSession.opened', {
            email: maskAccountText(displayEmail),
          }),
          tone: 'success',
        });
      } catch (e: unknown) {
        setMessage({
          text: t('common.shared.webSession.openFailed', {
            error: String(e) || t('common.failed', 'Failed'),
          }),
          tone: 'error',
        });
      }
      setWebviewing(null);
    };
  }, [accounts, config, dataService.openWebview, maskAccountText, t]);

  // ─── Export ───────────────────────────────────────────────────────────
  const handleExportError = useCallback(
    (error: unknown) => {
      setMessage({
        text: t('messages.exportFailed', { error: String(error) }),
        tone: 'error',
      });
    },
    [t],
  );

  const exportModal = useExportJsonModal({
    exportFilePrefix,
    exportJsonByIds: dataService.exportAccounts,
    onError: handleExportError,
  });

  const handleExportByIds = useCallback(
    async (ids: string[], fileNameBase?: string) => {
      if (!ids.length) return;
      await exportModal.startExport(ids, fileNameBase);
    },
    [exportModal.startExport],
  );

  const resolveScopedSelection = useCallback(
    (scopeIds?: string[]) => {
      const visibleIds = Array.isArray(scopeIds)
        ? scopeIds.filter(Boolean)
        : accounts.map((account) => account.id);
      const visibleIdSet = new Set(visibleIds);
      const selectedVisibleIds = Array.from(selected).filter((id) => visibleIdSet.has(id));

      return { visibleIds, selectedVisibleIds };
    },
    [accounts, selected],
  );

  const getScopedSelectedCount = useCallback(
    (scopeIds?: string[]) => resolveScopedSelection(scopeIds).selectedVisibleIds.length,
    [resolveScopedSelection],
  );

  const handleExport = useCallback(async (scopeIds?: string[]) => {
    try {
      const { visibleIds, selectedVisibleIds } = resolveScopedSelection(scopeIds);
      const ids = selectedVisibleIds.length > 0 ? selectedVisibleIds : visibleIds;
      await handleExportByIds(ids);
    } catch (error) {
      handleExportError(error);
    }
  }, [resolveScopedSelection, handleExportByIds, handleExportError]);

  const exporting = exportModal.preparing;

  // ─── Add Modal ────────────────────────────────────────────────────────
  const [showAddModal, setShowAddModal] = useState(false);
  const [addTab, setAddTab] = useState<string>(defaultAddTab);
  const [addStatus, setAddStatusState] = useState<AddModalStatus>('idle');
  const [addMessage, setAddMessage] = useState<string | null>(null);
  const [addErrorScrollKey, setAddErrorScrollKey] = useState(0);
  const [tokenInput, setTokenInput] = useState('');
  const [importing, setImporting] = useState(false);
  const [externalAutoImportNonce, setExternalAutoImportNonce] = useState(0);
  const [externalImportProgress, setExternalImportProgress] =
    useState<ExternalImportProgressState>(() => buildInitialExternalImportProgress());
  const externalImportRunIdRef = useRef(0);

  const showAddModalRef = useRef(showAddModal);
  const addTabRef = useRef(addTab);
  const addStatusRef = useRef(addStatus);
  const importFileInputRef = useRef<HTMLInputElement | null>(null);
  const [oauthMethod, setOauthMethod] = useState<'primary' | 'secondary'>('primary');
  const oauthMethodRef = useRef(oauthMethod);
  const oauthAttemptServiceRef = useRef<OAuthService | undefined>(undefined);

  const setAddStatus = useCallback((nextStatus: AddModalStatus) => {
    setAddStatusState(nextStatus);
    if (nextStatus === 'error') {
      setAddErrorScrollKey((current) => current + 1);
    }
  }, []);

  useEffect(() => {
    showAddModalRef.current = showAddModal;
    addTabRef.current = addTab;
    addStatusRef.current = addStatus;
  }, [showAddModal, addTab, addStatus]);

  const cancelPendingOauthLogin = useCallback(
    () => {
      const loginId = oauthLoginIdRef.current;
      // A start still in flight is cleaned up by its own response. An
      // unscoped cancellation can reach the backend after a newer start.
      if (!loginId) return;
      oauthAttemptServiceRef.current?.cancelLogin(loginId).catch((error) => {
        console.error(`[${oauthLogPrefix}] 取消 OAuth 授权失败`, {
          loginId,
          error: String(error),
        });
      });
    },
    [oauthLogPrefix],
  );

  const [addDialog] = useState(() => createAddDialogSession(
    setAddStatus, setAddMessage, (text) => setMessage({ text, tone: 'error' }),
  ));
  useEffect(() => addDialog.reset, [addDialog]);

  const resetAddModalState = useCallback(() => {
    addDialog.reset();
    oauthAttemptSeqRef.current += 1;
    oauthMethodRef.current = 'primary';
    setOauthMethod('primary');
    setAddStatus('idle');
    setAddMessage('');
    setTokenInput('');
    setOauthUrl(null);
    setOauthCallbackUrl(null);
    setOauthUrlCopied(false);
    setOauthUserCode(null);
    setOauthUserCodeCopied(false);
    setOauthMeta(null);
    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(false);
    setOauthManualCallbackInput('');
    setOauthManualCallbackSubmitting(false);
    setOauthManualCallbackError(null);
    oauthActiveRef.current = false;
    oauthCompletingRef.current = false;
    oauthLoginIdRef.current = null;
  }, [addDialog]);

  const openAddModal = useCallback(
    (tab: string) => {
      if (showAddModalRef.current && addTabRef.current === tab && oauthTabKeys.includes(tab)) return;
      cancelPendingOauthLogin();
      setAddTab(tab);
      setShowAddModal(true);
      resetAddModalState();
    },
    [cancelPendingOauthLogin, oauthTabKeys, resetAddModalState],
  );

  const closeAddModal = useCallback(() => {
    cancelPendingOauthLogin();
    setShowAddModal(false);
    resetAddModalState();
  }, [cancelPendingOauthLogin, resetAddModalState]);

  // Delete / tag-delete secondary confirms: Enter = confirm (stack-safe with nested dialogs)
  const deleteConfirmBusy = deleting || Boolean(config.isDeleteConfirmBusy);
  useEscClose(Boolean(deleteConfirm) && !deleteConfirmBusy, () => setDeleteConfirm(null));
  useEnterConfirm(
    Boolean(deleteConfirm) && !deleteConfirmBusy && !config.disableEnterConfirmDelete,
    () => {
      if (config.onEnterConfirmDelete) {
        void config.onEnterConfirmDelete();
        return;
      }
      void confirmDelete();
    },
  );
  useEscClose(Boolean(tagDeleteConfirm) && !deletingTag, () => setTagDeleteConfirm(null));
  useEnterConfirm(Boolean(tagDeleteConfirm) && !deletingTag, () => {
    void confirmDeleteTag();
  });

  const closeExternalImportProgressModal = useCallback(() => {
    setExternalImportProgress((current) => {
      if (isExternalImportRunning(current.status)) {
        return current;
      }
      return buildInitialExternalImportProgress();
    });
  }, []);

  const syncSavedAccounts = useCallback((reason: 'import' | 'oauth', fromLocal = false) => {
    const refresh = () => {
      if (platformId) void emitAccountsChanged({ platformId, reason });
      void fetchAccounts().catch((error) => console.warn('[Accounts] List refresh failed after save', error));
    };
    // Some local clients write the index just after returning the imported
    // account. Keep that short settling period for a single background read.
    if (fromLocal) setTimeout(refresh, 180);
    else refresh();
  }, [fetchAccounts, platformId]);

  const runExternalProviderImport = useCallback(
    (request: ExternalProviderImportPayload) => {
      if (!platformId) return;
      const importUrl = request.importUrl?.trim();
      const runId = externalImportRunIdRef.current + 1;
      externalImportRunIdRef.current = runId;

      const updateProgress = (patch: Partial<ExternalImportProgressState>) => {
        setExternalImportProgress((current) => {
          if (externalImportRunIdRef.current !== runId) {
            return current;
          }
          const steps = patch.status === 'receiving' ? [] : current.steps;
          const step = patch.status;
          return {
            ...current,
            ...patch,
            steps: step && isExternalImportRunning(step) && steps[steps.length - 1] !== step
              ? [...steps, step]
              : steps,
            visible: true,
          };
        });
      };

      updateProgress({
        runId,
        providerSyncError: null,
        syncError: null,
        status: 'receiving',
        progress: 5,
        total: 0,
        success: 0,
        failed: 0,
        current: 0,
        message: t(
          'common.shared.externalImport.statusReceiving',
          '正在接收导入请求...',
        ),
        failures: [],
      });

      void (async () => {
        try {
          let content = request.token.trim();
          if (importUrl) {
            updateProgress({
              status: 'fetching',
              progress: 20,
              message: t(
                'common.shared.externalImport.statusFetching',
                '正在获取导入包...',
              ),
            });
            content = await invoke<string>('external_import_fetch_import_url', {
              importUrl,
            });
          }
          if (!content.trim()) {
            throw new Error(t('common.shared.externalImport.bundleEmpty', '导入包内容为空'));
          }

          updateProgress({
            status: 'parsing',
            progress: 35,
            message: t(
              'common.shared.externalImport.statusParsing',
              '正在解析 Codex JSON...',
            ),
          });
          const resolvedItems = resolveExternalImportBundleItems(content, platformId, {
            invalidJson: t(
              'common.shared.externalImport.bundleInvalidJson',
              '导入包不是有效 JSON',
            ),
            empty: t('common.shared.externalImport.bundleEmpty', '导入包内容为空'),
            providerMismatch: t(
              'common.shared.externalImport.bundleProviderMismatch',
              '导入包平台不匹配',
            ),
            noItems: t(
              'common.shared.externalImport.bundleNoItems',
              '导入包没有可导入内容',
            ),
            rawLineNoRefreshToken: (line) =>
              t('common.shared.externalImport.rawLineNoRefreshToken', {
                line,
                defaultValue: '第 {{line}} 行没有匹配到 refresh_token',
              }),
            rawLineMultipleRefreshTokens: (line) =>
              t('common.shared.externalImport.rawLineMultipleRefreshTokens', {
                line,
                defaultValue: '第 {{line}} 行匹配到多个 refresh_token，请只保留一个',
              }),
          });
          const items =
            platformId === 'codex'
              ? applyExplicitApiBaseUrlToExternalImportItems(resolvedItems, request, t('codex.modelProviders.validation.baseUrlInvalid'))
              : resolvedItems;

          let success = 0;
          const failures: ExternalImportProgressFailure[] = [];
          // Only this run owns the saved snapshots. Never publish credentials in progress events.
          const importedAccounts = new Map<string, TAccount>();
          let lastImportedId = '';
          const total = items.length;
          updateProgress({
            status: 'importing',
            progress: 40,
            total,
            success,
            failed: 0,
            current: 0,
            failures: [],
            message: t(
              'common.shared.externalImport.statusImporting',
              {
                current: 1,
                total,
                defaultValue: '正在导入第 {{current}} / {{total}} 个账号',
              },
            ),
          });

          for (let index = 0; index < items.length; index += 1) {
            const current = index + 1;
            const label = resolveExternalImportItemLabel(
              items[index],
              t('common.shared.externalImport.unknownItem', {
                index: current,
                defaultValue: '第 {{index}} 个 JSON',
              }),
            );
            updateProgress({
              status: 'importing',
              current,
              progress: Math.min(90, 40 + Math.round((index / total) * 50)),
              success,
              failed: failures.length,
              message: t(
                'common.shared.externalImport.statusImporting',
                {
                  current,
                  total,
                  defaultValue: '正在导入第 {{current}} / {{total}} 个账号',
                },
              ),
            });

            try {
              const imported = await dataService.importFromJson(JSON.stringify(items[index]));
              const saved = Array.isArray(imported) ? imported : [imported];
              for (const account of saved) {
                const id = account?.id?.trim();
                if (!id) continue;
                importedAccounts.set(id, account);
                lastImportedId = id;
              }
              success += saved.length;
            } catch (error) {
              failures.push({
                index: current,
                label,
                error: String(error).replace(/^Error:\s*/, ''),
              });
            }
          }

          if (importedAccounts.size && dataService.syncImportedProviders) {
            try {
              await dataService.syncImportedProviders([...importedAccounts.values()]);
            } catch (error) {
              updateProgress({ providerSyncError: String(error).replace(/^Error:\s*/, '').trim() || t('common.failed') });
            }
          }
          const activateImportedAccount = request.activate ? switchAccount : undefined;
          const activatedAccountId = lastImportedId;
          if (activatedAccountId && activateImportedAccount) {
            updateProgress({
              status: 'activating',
              progress: 92,
              current: total,
              success,
              failed: failures.length,
              failures: [...failures],
              message: t(
                'common.shared.externalImport.statusActivating',
                '正在切换到导入账号...',
              ),
            });
            try {
              await activateImportedAccount(activatedAccountId);
            } catch (error) {
              // Saving the accounts succeeded before activation. Reload the
              // list without publishing a switch that did not happen.
              void fetchAccounts().catch(cause => console.warn('[Accounts] List reload failed after activation error', cause));
              throw error;
            }
            void refreshToken(activatedAccountId, importedAccounts.get(activatedAccountId)).catch((error) => {
              console.warn('[Accounts] Refresh failed after external activation', error);
            });
            if (platformId) {
              await emitCurrentAccountChanged({
                platformId,
                accountId: activatedAccountId,
                reason: 'external-import',
              });
            }
          }
          if (success > 0) {
            updateProgress({
              status: 'refreshing',
              progress: 95,
              current: total,
              success,
              failed: failures.length,
              failures: [...failures],
              message: t(
                'common.shared.externalImport.statusRefreshing',
                '正在刷新账号列表...',
              ),
            });
            syncSavedAccounts('import');
            if (importedAccounts.size > 0 && onExternalImportCompleted) {
              try {
                await onExternalImportCompleted([...importedAccounts.keys()]);
              } catch (error) {
                // A service sync is separate from the saved accounts. Keep
                // its error with this batch even if another import starts.
                updateProgress({ syncError: String(error).replace(/^Error:\s*/, '').trim() || t('common.failed') });
              }
            }
          }

          const status: ExternalImportProgressStatus =
            failures.length === 0 ? 'success' : success > 0 ? 'partial' : 'error';
          updateProgress({
            status,
            progress: 100,
            current: total,
            success,
            failed: failures.length,
            failures: [...failures],
            message:
              status === 'success'
                ? t('common.shared.externalImport.statusSuccess', '导入完成')
                : status === 'partial'
                  ? t('common.shared.externalImport.statusPartial', '部分导入完成')
                  : t('common.shared.externalImport.statusFailed', '导入失败'),
          });
        } catch (error) {
          updateProgress({
            status: 'error',
            progress: 100,
            message: String(error).replace(/^Error:\s*/, ''),
          });
        }
      })();
    },
    [
      dataService,
      fetchAccounts,
      syncSavedAccounts,
      onExternalImportCompleted,
      platformId,
      refreshToken,
      switchAccount,
      t,
    ],
  );

  const consumeExternalProviderImport = useCallback(() => {
    if (!platformId) return;
    const request = consumeQueuedExternalProviderImportForPlatform(platformId);
    if (!request) return;
    if (request.importUrl || (platformId === 'codex' && request.token.trim())) {
      runExternalProviderImport(request);
      return;
    }

    openAddModal('token');
    setTokenInput(request.token);
    setAddStatus('idle');
    setAddMessage(null);
    if (request.autoImport) {
      setExternalAutoImportNonce((value) => value + 1);
    }
  }, [openAddModal, platformId, runExternalProviderImport]);

  useEffect(() => {
    if (!platformId) return;
    const handleExternalImportEvent = () => {
      consumeExternalProviderImport();
    };
    consumeExternalProviderImport();
    window.addEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent);
    return () => {
      window.removeEventListener(EXTERNAL_PROVIDER_IMPORT_EVENT, handleExternalImportEvent);
    };
  }, [consumeExternalProviderImport, platformId]);

  // ─── Import ───────────────────────────────────────────────────────────
  const runImport = useCallback(
    async (importAccounts: (attempt: AddDialogAttempt) => Promise<unknown[]>, fromLocal = false) => {
      const attempt = addDialog.begin();
      setImporting(true);
      setAddStatus('loading');
      setAddMessage(t('common.shared.import.importing', '正在导入...'));

      try {
        const imported = await importAccounts(attempt);
        syncSavedAccounts('import', fromLocal);
        guideAdded(platformId, imported);
        attempt.success(
          t('common.shared.token.importSuccessMsg', {
            count: imported.length,
            defaultValue: '成功导入 {{count}} 个账号',
          }),
          closeAddModal,
        );
      } catch (e) {
        const errorMsg = String(e).replace(/^Error:\s*/, '');
        attempt.error(
          t('common.shared.import.failedMsg', {
            error: errorMsg,
            defaultValue: '导入失败: {{error}}',
          }),
        );
      }

      setImporting(false);
    },
    [addDialog, syncSavedAccounts, platformId, closeAddModal, t],
  );

  const importJson = useCallback(async (content: string, attempt: AddDialogAttempt) => {
    if (!platformId || !['workbuddy', 'codebuddy', 'codebuddy_cn', 'minimaxcode'].includes(platformId)) {
      return dataService.importFromJson(content);
    }
    let saved = 0;
    const report = (completed: number, total: number) => {
      saved = completed;
      if (!attempt.isCurrent()) return;
      setAddMessage(t('common.shared.externalImport.statusImporting', { current: completed + 1, total }));
    };
    try {
      return await dataService.importFromJson(content, report);
    } catch (error) {
      // Successful rows preceding a failed row were already committed.
      if (saved > 0) syncSavedAccounts('import');
      throw error;
    }
  }, [dataService.importFromJson, platformId, syncSavedAccounts, t]);

  const handleImportJsonFile = useCallback(
    (file: File) => runImport(async (attempt) => importJson(await file.text(), attempt)),
    [importJson, runImport],
  );

  const handlePickImportFile = useCallback(async () => {
    const importFromFile = dataService.importFromFile;
    if (!importFromFile) {
      importFileInputRef.current?.click();
      return;
    }
    try {
      const path = await openFileDialog({
        multiple: false,
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (typeof path === 'string') {
        await runImport(() => importFromFile(path));
      }
    } catch (error) {
      setAddStatus('error');
      setAddMessage(
        t('common.shared.import.failedMsg', {
          error: String(error).replace(/^Error:\s*/, ''),
          defaultValue: '导入失败: {{error}}',
        }),
      );
    }
  }, [dataService.importFromFile, runImport, t]);

  const handleImportFromLocal = useMemo(() => {
    const importLocal = dataService.importFromLocal;
    return importLocal ? () => runImport(() => importLocal(), true) : null;
  }, [dataService.importFromLocal, runImport]);

  const handleTokenImport = useCallback(async () => {
    const attempt = addDialog.begin();
    const trimmed = tokenInput.trim();
    if (!trimmed) {
      attempt.error(t('common.shared.token.empty', '请输入 Token 或 JSON'));
      return;
    }

    setImporting(true);
    setAddStatus('loading');
    setAddMessage(t('common.shared.token.importing', '正在导入...'));

    try {
      let imported: unknown[];
      // 「粘贴 JSON」页签只走 JSON 导入；Token/API Key 页签仍兼容 JSON 与纯 token
      const preferJsonOnly = addTab === 'paste';
      if (preferJsonOnly || trimmed.startsWith('{') || trimmed.startsWith('[')) {
        imported = await importJson(trimmed, attempt);
      } else if (dataService.addWithToken) {
        imported = [await dataService.addWithToken(trimmed)];
      } else {
        imported = await importJson(trimmed, attempt);
      }
      syncSavedAccounts('import');
      guideAdded(platformId, imported);
      attempt.success(
        t('common.shared.token.importSuccessMsg', {
          count: imported.length,
          defaultValue: '成功导入 {{count}} 个账号',
        }),
        closeAddModal,
      );
    } catch (e) {
      const errorMsg = String(e).replace(/^Error:\s*/, '');
      attempt.error(
        t('common.shared.token.importFailedMsg', {
          error: errorMsg,
          defaultValue: '导入失败: {{error}}',
        }),
      );
    }
    setImporting(false);
  }, [addDialog, addTab, closeAddModal, dataService, importJson, platformId, syncSavedAccounts, t, tokenInput]);

  useEffect(() => {
    if (
      externalAutoImportNonce <= 0 ||
      !showAddModal ||
      addTab !== 'token' ||
      importing ||
      !tokenInput.trim()
    ) {
      return;
    }

    const timer = window.setTimeout(() => {
      setExternalAutoImportNonce(0);
      void handleTokenImport();
    }, 0);

    return () => {
      window.clearTimeout(timer);
    };
  }, [
    externalAutoImportNonce,
    showAddModal,
    addTab,
    importing,
    tokenInput,
    handleTokenImport,
  ]);

  // ─── OAuth (Device Flow) ──────────────────────────────────────────────
  const [oauthUrl, setOauthUrl] = useState<string | null>(null);
  const [oauthCallbackUrl, setOauthCallbackUrl] = useState<string | null>(null);
  const [oauthUrlCopied, setOauthUrlCopied] = useState(false);
  const [oauthUserCode, setOauthUserCode] = useState<string | null>(null);
  const [oauthUserCodeCopied, setOauthUserCodeCopied] = useState(false);
  const [oauthMeta, setOauthMeta] = useState<{
    expiresIn: number;
    intervalSeconds: number;
  } | null>(null);
  const [oauthPrepareError, setOauthPrepareError] = useState<string | null>(null);
  const [oauthCompleteError, setOauthCompleteError] = useState<string | null>(null);
  const [oauthPolling, setOauthPolling] = useState(false);
  const [oauthTimedOut, setOauthTimedOut] = useState(false);
  const [oauthManualCallbackInput, setOauthManualCallbackInput] = useState('');
  const [oauthManualCallbackSubmitting, setOauthManualCallbackSubmitting] = useState(false);
  const [oauthManualCallbackError, setOauthManualCallbackError] = useState<string | null>(null);

  const oauthActiveRef = useRef(false);
  const oauthLoginIdRef = useRef<string | null>(null);
  const oauthCompletingRef = useRef(false);
  const oauthAttemptSeqRef = useRef(0);

  const oauthLog = useCallback(
    (...args: unknown[]) => {
      console.info(`[${oauthLogPrefix}]`, ...args);
    },
    [oauthLogPrefix],
  );

  const handleOauthPrepareError = useCallback(
    (e: unknown) => {
      const msg = String(e).replace(/^Error:\s*/, '');
      console.error(`[${oauthLogPrefix}] 准备授权信息失败`, { error: msg });
      oauthActiveRef.current = false;
      oauthCompletingRef.current = false;
      setOauthPolling(false);
      setOauthCallbackUrl(null);
      setOauthManualCallbackSubmitting(false);
      setOauthManualCallbackError(null);
      setOauthPrepareError(t('common.shared.oauth.failed', '授权失败') + ': ' + msg);
    },
    [oauthLogPrefix, t],
  );

  const completeOauthSuccess = useCallback(async (attemptSeq: number, account: unknown) => {
    oauthLog('授权完成并保存成功', {
      loginId: oauthLoginIdRef.current,
    });
    oauthLoginIdRef.current = null;
    syncSavedAccounts('oauth');
    if (attemptSeq !== oauthAttemptSeqRef.current) return;
    guideAdded(platformId, account);
    setAddStatus('success');
    setAddMessage(
      config.resolveOauthSuccessMessage?.() ?? t('common.shared.oauth.success', '授权成功'),
    );
    oauthActiveRef.current = false;
    oauthCompletingRef.current = false;
    setOauthUrl(null);
    setOauthCallbackUrl(null);
    setOauthUrlCopied(false);
    setOauthUserCode(null);
    setOauthUserCodeCopied(false);
    setOauthMeta(null);
    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(false);
    setOauthManualCallbackSubmitting(false);
    setOauthManualCallbackError(null);
    setTimeout(() => {
      if (attemptSeq !== oauthAttemptSeqRef.current) return;
      setShowAddModal(false);
      resetAddModalState();
    }, 1200);
  }, [config, oauthLog, syncSavedAccounts, resetAddModalState, t]);

  const handleOauthCompleteError = useCallback(
    (e: unknown) => {
      const msg = String(e).replace(/^Error:\s*/, '');
      setOauthCompleteError(msg);
      setOauthTimedOut(/超时|过期|expired|timeout/i.test(msg));
      setOauthPolling(false);
      setOauthManualCallbackSubmitting(false);
      oauthCompletingRef.current = false;
      oauthActiveRef.current = false;
      oauthLog(`${platformKey} OAuth 授权失败`, {
        loginId: oauthLoginIdRef.current,
        error: msg,
      });
    },
    [oauthLog, platformKey],
  );

  const prepareOauthUrl = useCallback(() => {
    const isSecondary = oauthMethodRef.current === 'secondary';
    const service = isSecondary ? secondaryOauth : oauthService;
    if (!service || addStatusRef.current === 'success') return;
    if (!showAddModalRef.current || !oauthTabKeys.includes(addTabRef.current)) return;
    if (oauthActiveRef.current) return;
    if (oauthCompletingRef.current) return;
    const attemptSeq = ++oauthAttemptSeqRef.current;
    oauthActiveRef.current = true;
    oauthAttemptServiceRef.current = service;
    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(false);
    setOauthUrlCopied(false);
    setOauthUserCodeCopied(false);
    setOauthMeta(null);
    setOauthUserCode(null);
    setOauthCallbackUrl(null);
    setOauthManualCallbackSubmitting(false);
    setOauthManualCallbackError(null);
    setOauthManualCallbackInput('');
    oauthLog(`开始准备 ${platformKey} OAuth 授权信息`);

    let started = false;

    void (async () => {
      try {
        const resp = await service.startLogin({ tabKey: addTabRef.current });
        started = true;

        if (attemptSeq !== oauthAttemptSeqRef.current) {
          service.cancelLogin(resp.loginId).catch(() => {});
          oauthLog('忽略过期 OAuth start 响应', { attemptSeq, loginId: resp.loginId });
          return;
        }

        oauthLoginIdRef.current = resp.loginId ?? null;

        const url =
          resp.verificationUriComplete || resp.verificationUri || resp.authUrl || '';
        setOauthUrl(url);
        setOauthCallbackUrl(resp.callbackUrl ?? null);
        setOauthUserCode(resp.userCode ?? null);
        if (resp.expiresIn || resp.intervalSeconds) {
          setOauthMeta({
            expiresIn: resp.expiresIn,
            intervalSeconds: resp.intervalSeconds,
          });
        }

        oauthLog('授权信息已就绪并展示在弹框', {
          loginId: resp.loginId,
          expiresIn: resp.expiresIn,
          intervalSeconds: resp.intervalSeconds,
          attemptSeq,
        });

        setOauthPolling(true);
        oauthCompletingRef.current = true;
        oauthActiveRef.current = false;
        const account = await service.completeLogin(resp.loginId);

        if (attemptSeq !== oauthAttemptSeqRef.current) {
          oauthLog('忽略过期 OAuth complete 成功回调', {
            attemptSeq,
            loginId: resp.loginId,
          });
          return;
        }

        setOauthPolling(false);
        await completeOauthSuccess(attemptSeq, account);
      } catch (e) {
        if (attemptSeq !== oauthAttemptSeqRef.current) {
          oauthLog('忽略过期 OAuth 异常回调', { attemptSeq });
          return;
        }
        if (!started) {
          handleOauthPrepareError(e);
          return;
        }
        handleOauthCompleteError(e);
      } finally {
        if (attemptSeq === oauthAttemptSeqRef.current) {
          oauthActiveRef.current = false;
        }
      }
    })();
  }, [
    oauthService,
    secondaryOauth,
    completeOauthSuccess,
    handleOauthCompleteError,
    handleOauthPrepareError,
    oauthLog,
    oauthTabKeys,
    platformKey,
  ]);

  const selectOauthMethod = useCallback((method: 'primary' | 'secondary') => {
    if (!secondaryOauth || method === oauthMethodRef.current || addStatusRef.current === 'success') {
      return;
    }
    cancelPendingOauthLogin();
    resetAddModalState();
    oauthMethodRef.current = method;
    setOauthMethod(method);
    prepareOauthUrl();
  }, [cancelPendingOauthLogin, prepareOauthUrl, resetAddModalState, secondaryOauth]);

  // Auto-prepare OAuth when modal opens on oauth tab
  useEffect(() => {
    const shouldAutoPrepare =
      typeof oauthAutoPrepareConfig === 'function'
        ? oauthAutoPrepareConfig(addTab)
        : oauthAutoPrepareConfig !== false;
    if (!showAddModal || addStatus === 'success' || !oauthTabKeys.includes(addTab) || oauthUrl || oauthPrepareError || !shouldAutoPrepare) return;
    prepareOauthUrl();
  }, [showAddModal, addStatus, addTab, oauthUrl, oauthPrepareError, prepareOauthUrl, oauthTabKeys, oauthAutoPrepareConfig]);

  // Cancel OAuth when modal closes or tab changes
  useEffect(() => {
    if (showAddModal && oauthTabKeys.includes(addTab)) return;
    const loginId = oauthLoginIdRef.current ?? undefined;
    const hasOauthUiResidue = Boolean(oauthUrl)
      || Boolean(oauthCallbackUrl)
      || oauthUrlCopied
      || Boolean(oauthUserCode)
      || oauthUserCodeCopied
      || oauthMeta !== null
      || Boolean(oauthPrepareError)
      || Boolean(oauthCompleteError)
      || oauthTimedOut
      || oauthPolling
      || oauthManualCallbackInput.length > 0
      || oauthManualCallbackSubmitting
      || Boolean(oauthManualCallbackError);
    if (!loginId && !oauthActiveRef.current && !oauthCompletingRef.current && !hasOauthUiResidue) return;
    oauthAttemptSeqRef.current += 1;
    if (loginId) {
      oauthLog('弹框关闭或切换标签，准备取消授权流程', { loginId });
      oauthAttemptServiceRef.current?.cancelLogin(loginId).catch(() => {});
    }
    oauthActiveRef.current = false;
    oauthLoginIdRef.current = null;
    oauthCompletingRef.current = false;
    setOauthUrl(null);
    setOauthCallbackUrl(null);
    setOauthUrlCopied(false);
    setOauthUserCode(null);
    setOauthUserCodeCopied(false);
    setOauthMeta(null);
    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(false);
    setOauthManualCallbackInput('');
    setOauthManualCallbackSubmitting(false);
    setOauthManualCallbackError(null);
  }, [
    showAddModal,
    addTab,
    oauthLog,
    oauthTabKeys,
    oauthUrl,
    oauthCallbackUrl,
    oauthUrlCopied,
    oauthUserCode,
    oauthUserCodeCopied,
    oauthMeta,
    oauthPrepareError,
    oauthCompleteError,
    oauthTimedOut,
    oauthPolling,
    oauthManualCallbackInput,
    oauthManualCallbackSubmitting,
    oauthManualCallbackError,
  ]);

  useEffect(
    () => () => {
      oauthAttemptSeqRef.current += 1;
      const loginId = oauthLoginIdRef.current ?? undefined;
      if (loginId) {
        oauthLog('页面卸载，准备取消授权流程', { loginId });
        oauthAttemptServiceRef.current?.cancelLogin(loginId).catch(() => {});
      }
      oauthActiveRef.current = false;
      oauthCompletingRef.current = false;
      oauthLoginIdRef.current = null;
    },
    [oauthLog],
  );

  const oauthCopies = useRef({ link: 0, code: 0 });
  const copyOauthValue = useCallback(async (item: 'link' | 'code', value: string, openError?: string) => {
    const attempt = oauthAttemptSeqRef.current;
    const login = oauthLoginIdRef.current;
    const version = ++oauthCopies.current[item];
    const active = () => attempt === oauthAttemptSeqRef.current && login === oauthLoginIdRef.current
      && version === oauthCopies.current[item];
    const copied = item === 'link' ? setOauthUrlCopied : setOauthUserCodeCopied;
    copied(false);
    setAddStatus('idle');
    setAddMessage(null);
    try {
      await navigator.clipboard.writeText(value);
      if (!active()) return;
      copied(true);
      if (openError) {
        setAddStatus('error');
        setAddMessage([openError, t('common.copied')].join(' · '));
      }
      window.setTimeout(() => { if (active()) copied(false); }, 1200);
    } catch {
      if (!active()) return;
      setAddStatus('error');
      setAddMessage([openError, t('common.shared.export.copyFailed')].filter(Boolean).join(' · '));
    }
  }, [setAddStatus, t]);

  const handleCopyOauthUrl = useCallback(async () => {
    if (!oauthUrl || oauthMethodRef.current === 'secondary') return;
    await copyOauthValue('link', oauthUrl);
  }, [copyOauthValue, oauthUrl]);

  const handleCopyOauthUserCode = useCallback(async () => {
    if (oauthUserCode) await copyOauthValue('code', oauthUserCode);
  }, [copyOauthValue, oauthUserCode]);

  const handleRetryOauth = useCallback(() => {
    const previousLoginId = oauthLoginIdRef.current ?? undefined;
    oauthLog('用户点击刷新授权信息', {
      loginId: previousLoginId,
      error: oauthCompleteError,
      timedOut: oauthTimedOut,
    });
    oauthAttemptSeqRef.current += 1;
    if (previousLoginId) {
      oauthAttemptServiceRef.current?.cancelLogin(previousLoginId).catch(() => {});
    }
    oauthActiveRef.current = false;
    oauthLoginIdRef.current = null;
    oauthCompletingRef.current = false;
    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(false);
    setOauthMeta(null);
    setOauthUrl(null);
    setOauthCallbackUrl(null);
    setOauthUrlCopied(false);
    setOauthUserCode(null);
    setOauthUserCodeCopied(false);
    setOauthManualCallbackInput('');
    setOauthManualCallbackSubmitting(false);
    setOauthManualCallbackError(null);
    prepareOauthUrl();
  }, [oauthCompleteError, oauthTimedOut, oauthLog, prepareOauthUrl]);

  const handleRetryOauthComplete = useCallback(() => {
    const service = oauthAttemptServiceRef.current;
    if (!service) return;
    const loginId = oauthLoginIdRef.current;
    if (!loginId) return;
    if (oauthCompletingRef.current) return;
    const attemptSeq = ++oauthAttemptSeqRef.current;

    oauthLog('用户点击重新轮询授权结果', {
      loginId,
      error: oauthCompleteError,
      timedOut: oauthTimedOut,
      attemptSeq,
    });

    setOauthPrepareError(null);
    setOauthCompleteError(null);
    setOauthTimedOut(false);
    setOauthPolling(true);
    setOauthManualCallbackError(null);
    oauthCompletingRef.current = true;
    oauthActiveRef.current = false;

    service
      .completeLogin(loginId)
      .then(async (account) => {
        if (attemptSeq !== oauthAttemptSeqRef.current) {
          oauthLog('忽略过期 OAuth 重试成功回调', { loginId, attemptSeq });
          return;
        }
        setOauthPolling(false);
        await completeOauthSuccess(attemptSeq, account);
      })
      .catch((e) => {
        if (attemptSeq !== oauthAttemptSeqRef.current) {
          oauthLog('忽略过期 OAuth 重试异常回调', {
            loginId,
            attemptSeq,
            error: String(e),
          });
          return;
        }
        handleOauthCompleteError(e);
      });
  }, [
    oauthLog,
    oauthCompleteError,
    oauthTimedOut,
    completeOauthSuccess,
    handleOauthCompleteError,
  ]);

  const handleOpenOauthUrlWithMode = useCallback(async (incognito: boolean) => {
    if (!oauthUrl || oauthMethodRef.current === 'secondary') return;
    const attempt = oauthAttemptSeqRef.current;
    const login = oauthLoginIdRef.current;
    const version = ++oauthCopies.current.link;
    setOauthUrlCopied(false);
    setAddStatus('idle');
    setAddMessage(null);
    oauthLog('用户点击打开授权链接', {
      loginId: oauthLoginIdRef.current,
      incognito,
    });
    try {
      if (oauthService?.openAuthUrl) {
        await oauthService.openAuthUrl(oauthUrl, incognito);
      } else {
        await openUrl(oauthUrl);
      }
    } catch (e) {
      if (attempt !== oauthAttemptSeqRef.current || login !== oauthLoginIdRef.current ||
        version !== oauthCopies.current.link) return;
      const reason = String(e).replace(/^Error:\s*/, '').trim() || t('common.openLinkFailed');
      await copyOauthValue('link', oauthUrl, reason);
    }
  }, [oauthUrl, oauthLog, oauthService, copyOauthValue, setAddStatus, t]);

  const oauthSupportsManualCallback = useMemo(
    () => Boolean(oauthMethod === 'primary' && oauthService?.submitCallbackUrl && oauthCallbackUrl),
    [oauthMethod, oauthService, oauthCallbackUrl],
  );

  const handleSubmitOauthCallbackUrl = useCallback(async () => {
    if (oauthMethodRef.current === 'secondary' || !oauthService?.submitCallbackUrl) return;
    const loginId = oauthLoginIdRef.current;
    const callbackUrl = oauthManualCallbackInput.trim();
    if (!callbackUrl) return;
    if (!loginId) {
      setOauthManualCallbackError(t('common.shared.oauth.failed', '授权失败'));
      return;
    }

    const attemptSeq = oauthAttemptSeqRef.current;
    setOauthManualCallbackSubmitting(true);
    setOauthManualCallbackError(null);
    try {
      await oauthService.submitCallbackUrl(loginId, callbackUrl);
      if (attemptSeq === oauthAttemptSeqRef.current && !oauthCompletingRef.current) {
        handleRetryOauthComplete();
      }
    } catch (e) {
      if (attemptSeq === oauthAttemptSeqRef.current) {
        const msg = String(e).replace(/^Error:\s*/, '');
        setOauthManualCallbackError(msg);
      }
    } finally {
      if (attemptSeq === oauthAttemptSeqRef.current) setOauthManualCallbackSubmitting(false);
    }
  }, [
    oauthService,
    oauthManualCallbackInput,
    t,
    handleRetryOauthComplete,
  ]);

  // ─── Flow Notice ──────────────────────────────────────────────────────
  const [isFlowNoticeCollapsed, setIsFlowNoticeCollapsed] =
    useDurableUiBooleanSetting(flowNoticeCollapsedKey, !!flowNoticeCollapsedKey && accounts.length > 0);

  // ─── Current Account ──────────────────────────────────────────────────
  const [localCurrentAccountId, setLocalCurrentAccountId] = useState<string | null>(null);

  const currentAccountId = managesCurrentAccountId
    ? storeCurrentAccountId ?? null
    : localCurrentAccountId;

  const setCurrentAccountId = useCallback(
    (accountId: string | null) => {
      if (managesCurrentAccountId) {
        setStoreCurrentAccountId?.(accountId);
        return;
      }
      setLocalCurrentAccountId(accountId);
    },
    [managesCurrentAccountId, setStoreCurrentAccountId],
  );

  useEffect(() => {
    if (!managesCurrentAccountId && !currentAccountId) return;
    const exists = currentAccountId
      ? accounts.some((account) => account.id === currentAccountId)
      : true;
    if (!exists) {
      setCurrentAccountId(null);
    }
  }, [accounts, currentAccountId, managesCurrentAccountId, setCurrentAccountId]);

  // ─── Utilities ────────────────────────────────────────────────────────
  const formatDate = useCallback(
    (timestamp: number, style?: 'month-day') => {
      const normalized = normalizeTimestamp(timestamp);
      // 用系统真实时区偏移把 UTC 时间戳平移到本地墙上时间，再以 UTC 渲染，
      // 绕开 WebView 默认/ICU 时区库回退 UTC 的问题（#时区）。
      const offsetMin = getLocalOffsetMinutes();
      const d = new Date((normalized ?? 0) * 1000 + offsetMin * 60000);
      // 固定 24 小时制，避免 en-US 等 locale 显示 12 小时制分不清上下午（#859）
      return (
        d.toLocaleDateString(locale, {
          year: style === 'month-day' ? undefined : 'numeric',
          month: '2-digit',
          day: '2-digit',
          timeZone: 'UTC',
        }) +
        ' ' +
        d.toLocaleTimeString(locale, {
          hour: '2-digit',
          minute: '2-digit',
          hour12: false,
          timeZone: 'UTC',
        })
      );
    },
    [locale],
  );

  // ─── Return ───────────────────────────────────────────────────────────
  return {
    accountListError: storeError,
    retryAccountList: fetchAccounts,
    guideReady: guideLoaded && !store.loading && !storeError,
    guidePlatform: platformId,
    t,
    locale,
    privacyModeEnabled,
    togglePrivacyMode,
    maskAccountText,
    viewMode,
    setViewMode,
    searchQuery,
    setSearchQuery,
    filterPersistenceEnabled,
    setFilterPersistenceEnabled,
    filterPersistenceScope,
    filterType,
    setFilterType,
    sortBy,
    setSortBy,
    sortDirection,
    setSortDirection,
    selected,
    setSelected,
    toggleSelect,
    toggleSelectAll,
    tagFilter,
    setTagFilter,
    groupByTag,
    setGroupByTag,
    showTagFilter,
    setShowTagFilter,
    showTagModal,
    setShowTagModal,
    tagFilterRef,
    tagFilterPanelRef,
    tagFilterPanelPlacement,
    tagFilterScrollContainerStyle,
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
    showExportModal: exportModal.showModal,
    closeExportModal: exportModal.closeModal,
    exportJsonContent: exportModal.jsonContent,
    exportBatch: exportModal.batch,
    exportJsonHidden: exportModal.hidden,
    toggleExportJsonHidden: exportModal.toggleHidden,
    exportJsonCopied: exportModal.copied,
    copyExportJson: exportModal.copyJson,
    savingExportJson: exportModal.saving,
    saveExportJson: exportModal.saveJson,
    exportSavedPath: exportModal.savedPath,
    canOpenExportSavedDirectory: exportModal.canOpenSavedDirectory,
    openExportSavedDirectory: exportModal.openSavedDirectory,
    copyExportSavedPath: exportModal.copySavedPath,
    exportPathCopied: exportModal.pathCopied,
    showAddModal,
    setShowAddModal,
    addTab,
    setAddTab,
    addStatus,
    setAddStatus,
    addMessage,
    setAddMessage,
    addErrorScrollKey,
    tokenInput,
    setTokenInput,
    importing,
    setImporting,
    openAddModal,
    closeAddModal,
    resetAddModalState,
    beginAddAttempt: addDialog.begin,
    handleTokenImport,
    handleImportJsonFile,
    handleImportFromLocal,
    handlePickImportFile,
    importFileInputRef,
    externalImportProgress,
    closeExternalImportProgressModal,
    oauthUrl,
    oauthCallbackUrl,
    oauthUrlCopied,
    oauthUserCode,
    oauthUserCodeCopied,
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
    prepareOauthUrl,
    oauthMethod,
    selectOauthMethod,
    handleCopyOauthUrl,
    handleCopyOauthUserCode,
    handleRetryOauth,
    handleRetryOauthComplete,
    handleOpenOauthUrlWithMode,
    handleSubmitOauthCallbackUrl,
    handleInjectToVSCode,
    handleOpenWebview,
    webviewing,
    isFlowNoticeCollapsed,
    setIsFlowNoticeCollapsed,
    currentAccountId,
    setCurrentAccountId,
    formatDate,
    normalizeTag,
    resolveDefaultExportPath: exportModal.resolveDefaultExportPath,
    saveJsonFile: exportModal.saveJsonFile,
  };
}
