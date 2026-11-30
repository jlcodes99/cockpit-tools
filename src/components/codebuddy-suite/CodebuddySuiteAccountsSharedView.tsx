import { AccountOverviewToolbar } from '../AccountOverviewToolbar';
import { ProviderAccountProxyButton } from '../codex/ProviderAccountProxyButton';
import { isProviderProxyPlatform } from '../../utils/proxyManagementNavigation';
import { ResponsiveDisclosure } from '../ResponsiveDisclosure';
import { LaunchPathSettingsButton } from '../LaunchPathSettingsButton';
import { useAccountsOverviewFilterState } from '../../hooks/useAccountsOverviewFilterState';
import {
  useMemo,
  useCallback,
  Fragment,
  useState,
  useEffect,
  useId,
  useRef,
  type ComponentType,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import {
  Plus,
  RefreshCw,
  Download,
  Upload,
  Trash2,
  X,
  Globe,
  KeyRound,
  Database,
  FileText,
  Copy,
  Check,
  RotateCw,
  LayoutGrid,
  List,
  Search,
  Tag,
  Play,
  Eye,
  EyeOff,
  CircleAlert,
  ChevronDown,
  ChevronLeft,
  ArrowRight,
  ArrowRightLeft,
  CalendarCheck,
  ShieldCheck,
  QrCode,
} from "lucide-react";
import { TagEditModal } from "../TagEditModal";
import { ExportJsonModal } from "../ExportJsonModal";
import { ModalErrorMessage } from "../ModalErrorMessage";
import { MfaQuickCodeSelect } from "../MfaQuickCodeSelect";
import { QuickSettingsPopover } from "../QuickSettingsPopover";
import { PaginationControls } from "../PaginationControls";
import { AccountSelectionToolbar } from "../AccountSelectionToolbar";
import { usePlatformAccountGroups } from "../../hooks/usePlatformAccountGroups";
import { useEscClose, useEscCloseTopmost } from "../../hooks/useEscClose";
import { useEnterConfirm } from "../../hooks/useEnterConfirm";
import { useCodebuddySuitePage } from "../../hooks/useCodebuddySuitePage";
import { useModalFocusTrap } from "../../hooks/useModalFocusTrap";
import type { UseProviderAccountsPageReturn } from "../../hooks/useProviderAccountsPage";
import {
  buildPaginatedGroups,
  buildPaginationPageSizeStorageKey,
  isEveryIdSelected,
  usePagination,
} from "../../hooks/usePagination";
import { KNOWN_PLAN_FILTERS } from "./CodebuddySuiteConfig";
import { DosageNotifyUsageStatus } from "../platform/DosageNotifyUsageStatus";
import { CodeBuddyQuotaCategoryList } from "../codebuddy/CodeBuddyQuotaCategoryList";
import { AccountLastUsed } from "../AccountLastUsed";
import { useUiConfigStore } from "../../stores/useUiConfigStore";
import {
  MultiSelectFilterDropdown,
  type MultiSelectFilterOption,
} from "../MultiSelectFilterDropdown";
import type {
  CodebuddySuiteAccountBase,
  QuotaCategoryGroup,
  CodebuddyUsage,
} from "../../types/codebuddy-suite";
import { buildValidAccountsFilterOption } from "../../utils/accountValidityFilter";
import {
  readAccountsOverviewFilterStringArray,
} from "../../utils/accountsOverviewFilterPersistence";
import { getAccountQuotaUpdatedAtMs } from "../../utils/codebuddy-suite/parser";
import "./CodebuddySuiteAccountsSharedView.css";

const FILTER_TYPES_FIELD = "filter_types";

interface CheckinModalProps<TAccount extends CodebuddySuiteAccountBase> {
  accounts: TAccount[];
  onClose: () => void;
  onCheckinComplete?: () => void;
}

export interface CodebuddySuiteAccountsPlatformConfig<
  TAccount extends CodebuddySuiteAccountBase,
> {
  pageClassName: string;
  accountPlatformKey?: string;
  quickSettingsType?: "codebuddy_cn" | "workbuddy" | "workbuddy_ai" | "zcode" | "t3code" | "grok" | "minimaxcode";
  canUseAccountProxy?: (account: TAccount) => boolean;
  /** 签到按钮 tooltip 的 i18n key，默认沿用 workbuddy */
  checkinModalTitleKey?: string;
  checkinModalTitleDefault?: string;
  searchPlaceholderKey: string;
  searchPlaceholderDefault: string;
  flowNotice: {
    titleKey: string;
    titleDefault: string;
    descKey: string;
    descDefault: string;
    permissionKey: string;
    permissionDefault: string;
    networkKey: string;
    networkDefault: string;
  };
  noAccountsKey: string;
  noAccountsDefault: string;
  addAccountTitleKey: string;
  addAccountTitleDefault: string;
  hideOauthTab?: boolean;
  oauthDescKey: string;
  allowOauthRestartOnError?: boolean;
  oauthDescDefault: string;
  oauthFeatureCardClassName: string;
  oauthFeatureTitleKey: string;
  oauthFeatureTitleDefault: string;
  oauthFeatureItem1Key: string;
  oauthFeatureItem1Default: string;
  oauthFeatureItem2Key: string;
  oauthFeatureItem2Default: string;
  oauthFeatureItem3Key: string;
  oauthFeatureItem3Default: string;
  oauthUrlInputPlaceholderKey: string;
  oauthUrlInputPlaceholderDefault: string;
  oauthWaitingKey: string;
  oauthWaitingDefault: string;
  /** 次级 OAuth 授权渠道按钮文案（页面配置了次级渠道时才展示） */
  secondaryOauthLabelKey?: string;
  secondaryOauthLabelDefault?: string;
  /** 次级 OAuth 授权渠道的说明文案 */
  secondaryOauthDescKey?: string;
  secondaryOauthDescDefault?: string;
  oauthOpenButtonKey?: string;
  oauthOpenButtonDefault?: string;
  showOauthIncognitoOpenButton?: boolean;
  tokenTabLabelKey?: string;
  tokenTabLabelDefault?: string;
  tokenDescKey: string;
  tokenDescDefault: string;
  tokenInputPlaceholderKey?: string;
  tokenInputPlaceholderDefault?: string;
  tokenSubmitLabelKey?: string;
  tokenSubmitLabelDefault?: string;
  tokenInputSecret?: boolean;
  tokenControl?: ReactNode;
  tokenFields?: ReactNode;
  tokenSubmitDisabled?: boolean;
  /** 是否显示独立的「粘贴 JSON」页签（与 Token/API Key 页签分离） */
  showPasteJsonTab?: boolean;
  pasteJsonTabLabelKey?: string;
  pasteJsonTabLabelDefault?: string;
  pasteJsonDescKey?: string;
  pasteJsonDescDefault?: string;
  pasteJsonPlaceholderKey?: string;
  pasteJsonPlaceholderDefault?: string;
  pasteJsonSubmitLabelKey?: string;
  pasteJsonSubmitLabelDefault?: string;
  importLocalDescKey: string;
  importLocalDescDefault: string;
  importLocalClientKey: string;
  importLocalClientDefault: string;
  accountSync?: {
    source: string;
    destination: string;
    run: () => Promise<number>;
    successMessage: (t: UseProviderAccountsPageReturn["t"], count: number) => string;
    failedMessage: (t: UseProviderAccountsPageReturn["t"], error: string) => string;
  };
  getDisplayEmail: (account: TAccount) => string;
  getPlanBadge: (account: TAccount) => string;
  getPlanBadgeTitle?: (account: TAccount) => string | null;
  getPlanBadgeClass?: (planBadge: string, account: TAccount) => string;
  getSearchText?: (account: TAccount) => string;
  getUsage: (account: TAccount) => CodebuddyUsage;
  getQuotaGroups: (
    account: TAccount,
    t: (key: string, defaultValue?: string) => string,
  ) => QuotaCategoryGroup[];
  hasQuotaData: (account: TAccount, groups: QuotaCategoryGroup[]) => boolean;
  getQuotaUpdatedAtMs?: (account: TAccount) => number | null;
  usageUnavailableText?: string;
  renderQuotaSummary?: (account: TAccount) => ReactNode;
  renderQuotaAction?: (account: TAccount) => ReactNode;
  /** 积分到期时间（用于卡片时间区的「到期时间」选项）；不实现则该项不显示 */
  /** 卡片底部时间区旁的提示（如「包含即将到期的积分」） */
  renderCardFooterHint?: (account: TAccount) => ReactNode;
  /** 卡片内、配额区上方的提示条（如模型受限警示） */
  renderCardNotice?: (account: TAccount) => ReactNode;
  /** 卡片操作按钮组里的额外按钮（如单账号探测） */
  renderCardActionExtra?: (account: TAccount) => ReactNode;
  usagePrefix: string;
  quotaPrefix: string;
  tableUsageClassName: string;
  oauthProviderControl?: ReactNode;
  showMfaQuickCode?: boolean;
  CheckinModal?: ComponentType<CheckinModalProps<TAccount>>;
  getReauthorizationReason?: (account: TAccount) => string | null;
  reauthorizingAccount?: TAccount | null;
  onReauthorize?: (account: TAccount) => void;
  /**
   * Optional full override for account-card/table quota section.
   * When provided, skips the default dosage-status + category list UI.
   */
  renderQuotaSection?: (
    account: TAccount,
    variant: "card" | "table",
  ) => ReactNode;
}

interface CodebuddySuiteAccountsSharedViewProps<
  TAccount extends CodebuddySuiteAccountBase,
> {
  accounts: TAccount[];
  loading: boolean;
  page: UseProviderAccountsPageReturn;
  platformConfig: CodebuddySuiteAccountsPlatformConfig<TAccount>;
  onRefreshAccounts: () => void;
  onSelectionChange?: (ids: string[]) => void;
  onLaunchAccount?: (account: TAccount) => void;
}

export function CodebuddySuiteAccountsSharedView<
  TAccount extends CodebuddySuiteAccountBase,
>({
  accounts,
  loading,
  page,
  platformConfig,
  onRefreshAccounts,
  onSelectionChange,
  onLaunchAccount,
}: CodebuddySuiteAccountsSharedViewProps<TAccount>) {
  const [filterTypes, setFilterTypes] = useAccountsOverviewFilterState<string[]>(page.filterPersistenceScope, FILTER_TYPES_FIELD, () =>
    page.filterPersistenceEnabled
      ? readAccountsOverviewFilterStringArray(
          page.filterPersistenceScope,
          FILTER_TYPES_FIELD,
        )
      : [],
  );
  const [tokenInputVisible, setTokenInputVisible] = useState(false);
  const [showSyncConfirm, setShowSyncConfirm] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [syncMessage, setSyncMessage] = useState<string | null>(null);
  const [showCheckinModal, setShowCheckinModal] = useState(false);
  const syncDialogRef = useRef<HTMLDivElement>(null);
  const cancelSyncButtonRef = useRef<HTMLButtonElement>(null);
  const syncDialogTitleId = useId();
  const syncDialogDescriptionId = useId();
  const { accountSync } = platformConfig;

  const timeDisplayMode = useUiConfigStore((s) => s.timeDisplayMode);

  const {
    t,
    locale,
    privacyModeEnabled,
    togglePrivacyMode,
    maskAccountText,
    viewMode,
    setViewMode,
    searchQuery,
    setSearchQuery,
    sortDirection,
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
    showExportModal,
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
    closeExportModal,
    showAddModal,
    addTab,
    addStatus,
    addMessage,
    addErrorScrollKey,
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
    oauthUrl,
    oauthUrlCopied,
    oauthUserCode,
    oauthUserCodeCopied,
    oauthMeta,
    oauthPolling,
    oauthTimedOut,
    oauthPrepareError,
    oauthCompleteError,
    handleCopyOauthUrl,
    handleCopyOauthUserCode,
    handleRetryOauth,
    handleOpenOauthUrlWithMode,
    oauthManualCallbackInput,
    setOauthManualCallbackInput,
    oauthManualCallbackSubmitting,
    oauthManualCallbackError,
    oauthSupportsManualCallback,
    hasSecondaryOauth,
    activeOauthMethod,
    startSecondaryOauth,
    handleSubmitOauthCallbackUrl,
    handleInjectToVSCode,
    handleOpenWebview,
    webviewing,
    isFlowNoticeCollapsed,
    setIsFlowNoticeCollapsed,
    currentAccountId,
    formatDate,
    normalizeTag,
  } = page;

  // Keep the submitted text in state for IPC and error recovery, but keep the
  // native text area empty until the successful import closes the dialog.
  const hideWorkbuddyImportText = platformConfig.quickSettingsType === "workbuddy"
    && (importing || addStatus === "success");

  const selectedIdsKey = useMemo(() => Array.from(selected).sort().join(","), [selected]);
  useEffect(() => {
    onSelectionChange?.(selectedIdsKey ? selectedIdsKey.split(",") : []);
  }, [selectedIdsKey, onSelectionChange]);

  const quotaNumberFormatter = useMemo(
    () =>
      new Intl.NumberFormat(locale || undefined, { maximumFractionDigits: 2 }),
    [locale],
  );
  const quotaDateTimeFormatter = useMemo(
    () =>
      new Intl.DateTimeFormat(locale || undefined, {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      }),
    [locale],
  );
  const formatLocalizedQuotaNumber = useCallback(
    (value: number) =>
      Number.isFinite(value)
        ? quotaNumberFormatter.format(Math.max(0, value))
        : "0",
    [quotaNumberFormatter],
  );
  const formatQuotaDateTime = useCallback(
    (timeMs: number | null) =>
      timeMs != null && Number.isFinite(timeMs)
        ? quotaDateTimeFormatter.format(new Date(timeMs))
        : "",
    [quotaDateTimeFormatter],
  );

  useEffect(() => {
    if (!showAddModal || addTab !== "token") setTokenInputVisible(false);
  }, [addTab, showAddModal]);

  useEscClose(showAddModal, closeAddModal);
  useEscClose(!!deleteConfirm && !deleting, () => setDeleteConfirm(null));
  useEnterConfirm(!!deleteConfirm && !deleting, () => {
    void confirmDelete();
  });
  useEscClose(!!tagDeleteConfirm && !deletingTag, () => setTagDeleteConfirm(null));
  useEnterConfirm(!!tagDeleteConfirm && !deletingTag, () => {
    void confirmDeleteTag();
  });
  useEscClose(showCheckinModal, () => setShowCheckinModal(false));
  useEscCloseTopmost(showSyncConfirm, () => setShowSyncConfirm(false), syncDialogRef);
  useModalFocusTrap(syncDialogRef, showSyncConfirm);

  useEffect(() => {
    if (showSyncConfirm) cancelSyncButtonRef.current?.focus();
  }, [showSyncConfirm]);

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

  const confirmSync = useCallback(async () => {
    if (!accountSync || !showSyncConfirm || syncing || accounts.length === 0) return;
    setShowSyncConfirm(false);
    setSyncing(true);
    setSyncMessage(null);
    try {
      const count = await accountSync.run();
      setSyncMessage(accountSync.successMessage(t, count));
      setTimeout(() => setSyncMessage(null), 3000);
    } catch (err) {
      setSyncMessage(accountSync.failedMessage(t, String(err)));
    } finally {
      setSyncing(false);
    }
  }, [accountSync, accounts.length, showSyncConfirm, syncing, t]);

  const isAbnormalAccount = useCallback(
    (account: TAccount) => !platformConfig.getUsage(account).isNormal,
    [platformConfig],
  );

  const platformKey = useMemo(() => {
    if (platformConfig.accountPlatformKey) return platformConfig.accountPlatformKey;
    if (platformConfig.quickSettingsType) return platformConfig.quickSettingsType;
    const match = platformConfig.pageClassName.replace(/-accounts-page$/, '');
    return match || 'workbuddy';
  }, [platformConfig.accountPlatformKey, platformConfig.pageClassName, platformConfig.quickSettingsType]);

  const grouping = usePlatformAccountGroups(platformKey, () => toggleSelectAll(Array.from(selected)));

  const groupFilteredAccounts = useMemo(
    () => grouping.filterAccountsByGroup(accounts),
    [accounts, grouping.filterAccountsByGroup],
  );

  const suitePage = useCodebuddySuitePage({
    accounts: groupFilteredAccounts,
    currentAccountId,
    searchQuery,
    filterTypes,
    tagFilter,
    sortDirection,
    getPlanBadge: platformConfig.getPlanBadge,
    getSearchText: platformConfig.getSearchText,
    isAbnormalAccount,
    normalizeTag,
    groupByTag,
  });

  const {
    tierSummary,
    filteredAccounts,
    filteredIds,
    groupedAccounts,
    resolvePlanKey,
    resolveTierBadgeClass,
  } = suitePage;

  const tierFilterOptions = useMemo<MultiSelectFilterOption[]>(() => {
    const options: MultiSelectFilterOption[] = [];
    KNOWN_PLAN_FILTERS.forEach((plan) => {
      const count = tierSummary.dynamicCounts.get(plan) ?? 0;
      if (count === 0) return;
      options.push({ value: plan, label: `${plan} (${count})` });
    });
    tierSummary.extraKeys.forEach((key) => {
      options.push({
        value: key,
        label: `${key} (${tierSummary.dynamicCounts.get(key) ?? 0})`,
      });
    });
    options.push(buildValidAccountsFilterOption(t, tierSummary.validCount));
    return options;
  }, [
    t,
    tierSummary.dynamicCounts,
    tierSummary.extraKeys,
    tierSummary.validCount,
  ]);

  const exportSelectionCount = getScopedSelectedCount(filteredIds);
  const pagination = usePagination({
    items: filteredAccounts,
    storageKey: buildPaginationPageSizeStorageKey(
      platformConfig.accountPlatformKey ?? platformConfig.quickSettingsType ?? platformConfig.pageClassName,
    ),
  });
  const paginatedAccounts = pagination.pageItems;
  const paginatedIds = useMemo(
    () => paginatedAccounts.map((account) => account.id),
    [paginatedAccounts],
  );
  const paginatedGroupedAccounts = useMemo(
    () => buildPaginatedGroups(groupedAccounts, paginatedAccounts),
    [groupedAccounts, paginatedAccounts],
  );
  const isAllPaginatedSelected = useMemo(
    () => isEveryIdSelected(selected, paginatedIds),
    [paginatedIds, selected],
  );

  const resolveGroupLabel = (groupKey: string) =>
    groupKey === "__untagged__"
      ? t("accounts.defaultGroup", "默认分组")
      : groupKey;

  const renderResourceQuotaItems = useCallback(
    (account: TAccount, _variant: "card" | "table") => {
      const groups = platformConfig.getQuotaGroups(
        account,
        t as (key: string, defaultValue?: string) => string,
      );
      return (
        <CodeBuddyQuotaCategoryList
          groups={groups}
          formatNumber={formatLocalizedQuotaNumber}
          formatDateTime={formatQuotaDateTime}
        />
      );
    },
    [formatLocalizedQuotaNumber, formatQuotaDateTime, platformConfig, t],
  );

  const renderUsageInfo = useCallback(
    (account: TAccount) => {
      const usage = platformConfig.getUsage(account);
      return (
        <DosageNotifyUsageStatus
          usage={usage}
          locale={locale}
          accountLabel={maskAccountText(
            platformConfig.getDisplayEmail(account),
          )}
          normalText={t(`${platformConfig.usagePrefix}.usageNormal`, "正常")}
          abnormalText={t(
            `${platformConfig.usagePrefix}.usageAbnormal`,
            "异常",
          )}
          viewDetailText={t(
            `${platformConfig.usagePrefix}.usageViewDetail`,
            "查看详情",
          )}
          detailTitle={t(
            `${platformConfig.usagePrefix}.usageDetailTitle`,
            "用量状态详情",
          )}
          accountText={t("common.shared.columns.account", "账号")}
          confirmText={t("common.confirm", "确认")}
          closeText={t("common.close", "关闭")}
          classPrefix={platformConfig.usagePrefix}
        />
      );
    },
    [locale, maskAccountText, platformConfig, t],
  );

  const getQuotaUpdatedAtMs = platformConfig.getQuotaUpdatedAtMs ?? getAccountQuotaUpdatedAtMs;

  const renderQuotaQuerySection = useCallback(
    (account: TAccount, variant: "card" | "table") => {
      if (platformConfig.renderQuotaSection) {
        return platformConfig.renderQuotaSection(account, variant);
      }

      const quotaSummary = platformConfig.renderQuotaSummary?.(account);
      const groups = quotaSummary != null ? [] : platformConfig.getQuotaGroups(
        account,
        t as (key: string, defaultValue?: string) => string,
      );
      const hasQuotaData = quotaSummary != null || platformConfig.hasQuotaData(account, groups);
      const refreshFailed = !!account.quota_query_last_error?.trim();
      const reauthorizationReason =
        platformConfig.getReauthorizationReason?.(account) || null;
      const shouldShowQuota = hasQuotaData;
      const statusText = refreshFailed
        ? t(
            `${platformConfig.quotaPrefix}.quotaQuery.failedRefreshCompact`,
            "配额查询失败",
          )
        : t(
            `${platformConfig.quotaPrefix}.quotaQuery.empty`,
            "暂无可用配额数据",
          );
      const cachedWarningText = t(
        "common.shared.quota.cachedRefreshFailed",
        "刷新失败，以下为上次成功数据",
      );
      const updatedAtMs = getQuotaUpdatedAtMs(account);
      const updatedAtText = updatedAtMs != null
        ? formatQuotaDateTime(updatedAtMs)
        : "";
      return (
        <>
          {reauthorizationReason && (
            <div
              className={`quota-error-inline ${variant === "table" ? "table" : ""}`}
            >
              <CircleAlert size={14} />
              <span title={reauthorizationReason}>{reauthorizationReason}</span>
              {platformConfig.onReauthorize && (
                <button
                  type="button"
                  className="btn btn-sm btn-outline quota-error-action"
                  onClick={() => platformConfig.onReauthorize?.(account)}
                >
                  <KeyRound size={12} />
                  {t("common.reauthorize", "重新授权")}
                </button>
              )}
            </div>
          )}
          <div className="quota-item">
            <div className="quota-header">
              <span className="quota-name">
                {t(`${platformConfig.usagePrefix}.usage`, "用量状态")}
              </span>
              {!hasQuotaData && !refreshFailed && platformConfig.usageUnavailableText
                ? <span>{platformConfig.usageUnavailableText}</span>
                : renderUsageInfo(account)}
            </div>
          </div>
          <div
            className={`quota-item ${platformConfig.usagePrefix}-quota-item`}
          >
            {quotaSummary == null && (
              <div
                className={`quota-header ${platformConfig.usagePrefix}-quota-header`}
              >
                <span className="quota-name">
                  {t(
                    `${platformConfig.quotaPrefix}.quotaQuery.sectionTitle`,
                    "配额查询",
                  )}
                </span>
                {platformConfig.renderQuotaAction?.(account)}
              </div>
            )}
            {refreshFailed && hasQuotaData && (
              <div className={`quota-cache-warning ${variant === "table" ? "table" : ""}`} role="status">
                <CircleAlert size={14} />
                <div className="quota-cache-warning-content">
                  <span className="quota-cache-warning-title">{cachedWarningText}</span>
                  {timeDisplayMode === "refresh" && updatedAtText && (
                    <span className="quota-cache-warning-time">
                      {t("common.shared.quota.lastSuccessfulQuery", "上次成功：{{time}}", {
                        time: updatedAtText,
                      })}
                    </span>
                  )}
                </div>
              </div>
            )}
            {shouldShowQuota ? (
              quotaSummary ?? renderResourceQuotaItems(account, variant)
            ) : (
              <div
                className={`quota-empty quota-query-state ${refreshFailed ? "error" : "empty"}`}
                role={refreshFailed ? "status" : undefined}
              >
                <span className="quota-query-state-icon" aria-hidden="true">
                  {refreshFailed ? (
                    <CircleAlert size={16} />
                  ) : (
                    <Database size={16} />
                  )}
                </span>
                <span className="quota-query-state-text">{statusText}</span>
              </div>
            )}
          </div>
        </>
      );
    },
    [getQuotaUpdatedAtMs, platformConfig, renderResourceQuotaItems, renderUsageInfo, t, timeDisplayMode],
  );

  const renderGridCards = (items: typeof filteredAccounts, groupKey?: string) =>
    items.map((account) => {
      const displayEmail = platformConfig.getDisplayEmail(account);
      const planBadge = resolvePlanKey(account);
      const planBadgeTitle =
        platformConfig.getPlanBadgeTitle?.(account) || planBadge;
      const tierBadgeClass =
        platformConfig.getPlanBadgeClass?.(planBadge, account) ||
        resolveTierBadgeClass(planBadge);
      const accountTags = (account.tags || [])
        .map((tag) => tag.trim())
        .filter(Boolean);
      const visibleTags = accountTags.slice(0, 2);
      const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
      const isSelected = selected.has(account.id);
      const isCurrent = currentAccountId === account.id;
      return (
        <div
          key={groupKey ? `${groupKey}-${account.id}` : account.id}
          className={`ghcp-account-card ${isCurrent ? "current" : ""} ${isSelected ? "selected" : ""}`}
        >
          <div className="card-top">
            <div className="card-select">
              <input
                type="checkbox"
                checked={isSelected}
                onChange={() => toggleSelect(account.id)}
              />
            </div>
            <span
              className="account-email"
              title={maskAccountText(displayEmail)}
            >
              {maskAccountText(displayEmail)}
            </span>
            {isCurrent && (
              <span className="current-tag">
                {t("accounts.status.current", "当前")}
              </span>
            )}
            {planBadge && <span
              className={`tier-badge ${tierBadgeClass}`}
              title={planBadgeTitle}
            >
              {planBadge}
            </span>}
          </div>
          {isProviderProxyPlatform(platformConfig.quickSettingsType)
            && (platformConfig.canUseAccountProxy?.(account) ?? true) && (
              <div className="provider-account-proxy-row">
                <ProviderAccountProxyButton platform={platformConfig.quickSettingsType} accountId={account.id} />
              </div>
            )}
          {accountTags.length > 0 && (
            <div className="card-tags">
              {visibleTags.map((tag, idx) => (
                <span key={`${account.id}-${tag}-${idx}`} className="tag-pill">
                  {tag}
                </span>
              ))}
              {moreTagCount > 0 && (
                <span className="tag-pill more">+{moreTagCount}</span>
              )}
            </div>
          )}
          {platformConfig.renderCardNotice?.(account)}
          <div className="ghcp-quota-section">
            {renderQuotaQuerySection(account, "card")}
          </div>
          <div className="card-footer">
            <AccountLastUsed
              accountId={account.id}
              lastSwitchedAt={account.last_switched_at}
              createdAt={account.created_at}
              formatDate={formatDate}
              refreshAt={getQuotaUpdatedAtMs(account)}
            />
            {platformConfig.renderCardFooterHint?.(account)}
            <div className="card-actions">
              <button
                className="card-action-btn success"
                onClick={() => onLaunchAccount ? onLaunchAccount(account) : handleInjectToVSCode?.(account.id)}
                disabled={!!injecting}
                title={onLaunchAccount ? t("instances.actions.start") : t("common.shared.switchAccount", "切换账号")}
                aria-haspopup={onLaunchAccount ? "dialog" : undefined}
                aria-label={onLaunchAccount ? t("instances.actions.start") : undefined}
              >
                {injecting === account.id ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <Play size={14} />
                )}
              </button>
              <button
                className="card-action-btn"
                onClick={() => handleRefresh(account.id)}
                disabled={refreshing === account.id}
                title={t("common.shared.refreshQuota", "刷新")}
              >
                <RotateCw
                  size={14}
                  className={refreshing === account.id ? "loading-spinner" : ""}
                />
              </button>
              <ResponsiveDisclosure variant="card">
                <button
                  className="card-action-btn"
                  onClick={() => openTagModal(account.id)}
                  title={t("accounts.editTags", "编辑标签")}
                >
                  <Tag size={14} />
                </button>
                <button
                  className="card-action-btn export-btn"
                  onClick={() => handleExportByIds([account.id])}
                  title={t("common.shared.export.title", "导出")}
                >
                  <Upload size={14} />
                </button>
                {handleOpenWebview && (
                  <button
                    className="card-action-btn"
                    onClick={() => handleOpenWebview(account.id)}
                    disabled={webviewing === account.id}
                    title={t("common.shared.webSession.open")}
                  >
                    {webviewing === account.id ? (
                      <RefreshCw size={14} className="loading-spinner" />
                    ) : (
                      <Globe size={14} />
                    )}
                  </button>
                )}
                {platformConfig.renderCardActionExtra?.(account)}
                <button
                  className="card-action-btn danger"
                  onClick={() => handleDelete(account.id)}
                  title={t("common.delete", "删除")}
                >
                  <Trash2 size={14} />
                </button>
              </ResponsiveDisclosure>
            </div>
          </div>
        </div>
      );
    });

  const renderTableRows = (
    items: typeof filteredAccounts,
    _groupKey?: string,
  ) =>
    items.map((account) => {
      const displayEmail = platformConfig.getDisplayEmail(account);
      const planBadge = resolvePlanKey(account);
      const planBadgeTitle =
        platformConfig.getPlanBadgeTitle?.(account) || planBadge;
      const tierBadgeClass =
        platformConfig.getPlanBadgeClass?.(planBadge, account) ||
        resolveTierBadgeClass(planBadge);
      const isSelected = selected.has(account.id);
      const isCurrent = currentAccountId === account.id;
      return (
        <tr
          key={account.id}
          className={`${isCurrent ? "current-row" : ""} ${isSelected ? "selected-row" : ""}`}
        >
          <td>
            <input
              type="checkbox"
              checked={isSelected}
              onChange={() => toggleSelect(account.id)}
            />
          </td>
          <td>
            <div className="table-email-cell">
              <span className="table-email" title={maskAccountText(displayEmail)}>
                {maskAccountText(displayEmail)}
              </span>
              {isCurrent && (
                <span className="current-tag">
                  {t("accounts.status.current", "当前")}
                </span>
              )}
            </div>
            {(account.tags?.length ?? 0) > 0 && (
              <div className="card-tags">
                {(account.tags || []).map((tag) => tag.trim()).filter(Boolean).slice(0, 2).map((tag, idx) => (
                  <span key={`${account.id}-${tag}-${idx}`} className="tag-pill">
                    {tag}
                  </span>
                ))}
                {((account.tags || []).map((tag) => tag.trim()).filter(Boolean).length > 2) && (
                  <span className="tag-pill more">
                    +{(account.tags || []).map((tag) => tag.trim()).filter(Boolean).length - 2}
                  </span>
                )}
              </div>
            )}
            {platformConfig.renderCardNotice?.(account)}
          </td>
          <td>
            {planBadge && <span
              className={`tier-badge ${tierBadgeClass}`}
              title={planBadgeTitle}
            >
              {planBadge}
            </span>}
          </td>
          <td>
            <div className={platformConfig.tableUsageClassName}>
              {renderQuotaQuerySection(account, "table")}
            </div>
          </td>
          <td>
            <AccountLastUsed
              accountId={account.id}
              lastSwitchedAt={account.last_switched_at}
              createdAt={account.created_at}
              formatDate={formatDate}
              refreshAt={getQuotaUpdatedAtMs(account)}
            />
          </td>
          <td className="sticky-action-cell table-action-cell">
            <div className="action-buttons">
              <button
                className="action-btn success"
                onClick={() => onLaunchAccount ? onLaunchAccount(account) : handleInjectToVSCode?.(account.id)}
                disabled={!!injecting}
                title={onLaunchAccount ? t("instances.actions.start") : t("common.shared.switchAccount", "切换账号")}
                aria-haspopup={onLaunchAccount ? "dialog" : undefined}
                aria-label={onLaunchAccount ? t("instances.actions.start") : undefined}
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
                title={t("common.shared.refreshQuota", "刷新")}
              >
                <RotateCw
                  size={14}
                  className={refreshing === account.id ? "loading-spinner" : ""}
                />
              </button>
              <ResponsiveDisclosure variant="row">
                <button
                  className="action-btn"
                  onClick={() => openTagModal(account.id)}
                  title={t("accounts.editTags", "编辑标签")}
                >
                  <Tag size={14} />
                </button>
                <button
                  className="action-btn"
                  onClick={() => handleExportByIds([account.id])}
                  title={t("common.shared.export.title", "导出")}
                >
                  <Upload size={14} />
                </button>
                {handleOpenWebview && (
                  <button
                    className="action-btn"
                    onClick={() => handleOpenWebview(account.id)}
                    disabled={webviewing === account.id}
                    title={t("common.shared.webSession.open")}
                  >
                    {webviewing === account.id ? (
                      <RefreshCw size={14} className="loading-spinner" />
                    ) : (
                      <Globe size={14} />
                    )}
                  </button>
                )}
                {platformConfig.renderCardActionExtra?.(account)}
                <button
                  className="action-btn danger"
                  onClick={() => handleDelete(account.id)}
                  title={t("common.delete", "删除")}
                >
                  <Trash2 size={14} />
                </button>
              </ResponsiveDisclosure>
            </div>
          </td>
        </tr>
      );
    });

  const CheckinModal = platformConfig.CheckinModal;

  return (
    <>
      <div
        className={`ghcp-flow-notice ${isFlowNoticeCollapsed ? "collapsed" : ""}`}
        role="note"
      >
        <button
          type="button"
          className="ghcp-flow-notice-toggle"
          onClick={() => setIsFlowNoticeCollapsed((prev) => !prev)}
        >
          <div className="ghcp-flow-notice-title">
            <CircleAlert size={16} />
            <span>
              {t(
                platformConfig.flowNotice.titleKey,
                platformConfig.flowNotice.titleDefault,
              )}
            </span>
          </div>
          <ChevronDown
            size={16}
            className={`ghcp-flow-notice-arrow ${isFlowNoticeCollapsed ? "collapsed" : ""}`}
          />
        </button>
        {!isFlowNoticeCollapsed && (
          <div className="ghcp-flow-notice-body">
            <div className="ghcp-flow-notice-desc">
              {t(
                platformConfig.flowNotice.descKey,
                platformConfig.flowNotice.descDefault,
              )}
            </div>
            <ul className="ghcp-flow-notice-list">
              <li>
                {t(
                  platformConfig.flowNotice.permissionKey,
                  platformConfig.flowNotice.permissionDefault,
                )}
              </li>
              <li>
                {t(
                  platformConfig.flowNotice.networkKey,
                  platformConfig.flowNotice.networkDefault,
                )}
              </li>
            </ul>
          </div>
        )}
      </div>

      {message && (
        <div
          className={`message-bar ${message.tone === "error" ? "error" : "success"}`}
        >
          {message.text}
          <button onClick={() => setMessage(null)}>
            <X size={14} />
          </button>
        </div>
      )}

      {syncMessage && (
        <div className="message-bar success">
          {syncMessage}
          <button onClick={() => setSyncMessage(null)}>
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
              placeholder={t(
                platformConfig.searchPlaceholderKey,
                platformConfig.searchPlaceholderDefault,
              )}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
          <div className="view-switcher">
            <button
              className={`view-btn ${viewMode === "list" ? "active" : ""}`}
              onClick={() => setViewMode("list")}
              title={t("common.shared.view.list", "列表视图")}
            >
              <List size={16} />
            </button>
            <button
              className={`view-btn ${viewMode === "grid" ? "active" : ""}`}
              onClick={() => setViewMode("grid")}
              title={t("common.shared.view.grid", "卡片视图")}
            >
              <LayoutGrid size={16} />
            </button>
          </div>
          <ResponsiveDisclosure variant="filters" label={(filterTypes.length + tagFilter.length) ? t('common.activeFilters', { count: filterTypes.length + tagFilter.length }) : t('accounts.filterLabel')} showLabel>
            <MultiSelectFilterDropdown
              options={tierFilterOptions}
              selectedValues={filterTypes}
              allLabel={t('common.shared.filter.all', '全部 ({{count}})', { count: tierSummary.all })}
              filterLabel={t("common.shared.filterLabel", "筛选")}
              clearLabel={t("accounts.clearFilter", "清空筛选")}
              emptyLabel={t("common.none", "暂无")}
              ariaLabel={t("common.shared.filterLabel", "筛选")}
              onToggleValue={toggleFilterTypeValue}
              onClear={clearFilterTypes}
            />
            <div className="tag-filter" ref={tagFilterRef}>
              <button
                type="button"
                className={`tag-filter-btn ${tagFilter.length > 0 ? "active" : ""}`}
                onClick={() => setShowTagFilter((prev) => !prev)}
              >
                <Tag size={14} />
                {tagFilter.length > 0
                  ? `${t("accounts.filterTagsCount", "标签")}(${tagFilter.length})`
                  : t("accounts.filterTags", "标签筛选")}
              </button>
              {showTagFilter && (
                <div
                  ref={page.tagFilterPanelRef}
                  className={`tag-filter-panel ${page.tagFilterPanelPlacement === "top" ? "open-top" : ""}`}
                >
                  {availableTags.length === 0 ? (
                    <div className="tag-filter-empty">
                      {t("accounts.noAvailableTags", "暂无可用标签")}
                    </div>
                  ) : (
                    <>
                      <div className="tag-filter-header">
                        <label className="group-toggle">
                          <input
                            type="checkbox"
                            checked={groupByTag}
                            onChange={() => setGroupByTag(!groupByTag)}
                          />{" "}
                          {t("accounts.groupByTag", "按标签分组")}
                        </label>
                      </div>
                      <div
                        className="tag-filter-list"
                        style={page.tagFilterScrollContainerStyle}
                      >
                        {availableTags.map((tag) => (
                          <label key={tag} className="tag-filter-item">
                            <input
                              type="checkbox"
                              checked={tagFilter.includes(tag)}
                              onChange={() => toggleTagFilterValue(tag)}
                            />
                            <span>{tag}</span>
                          </label>
                        ))}
                      </div>
                      <div className="tag-filter-actions">
                        <button
                          type="button"
                          className="tag-filter-action-btn"
                          disabled={availableTags.every((tag) => tagFilter.includes(tag))}
                          onClick={() =>
                            availableTags.forEach((tag) => {
                              if (!tagFilter.includes(tag)) toggleTagFilterValue(tag);
                            })
                          }
                        >
                          {t("common.selectAll", "全选")}
                        </button>
                        {tagFilter.length > 0 && (
                          <button
                            type="button"
                            className="tag-filter-clear"
                            onClick={clearTagFilter}
                          >
                            {t("common.shared.clear", "清除")}
                          </button>
                        )}
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>
          </ResponsiveDisclosure>
        </div>
        <div className="toolbar-right">
          <button
            className="btn btn-primary icon-only"
            onClick={() => openAddModal(platformConfig.hideOauthTab ? "json" : "oauth")}
            title={t("common.shared.addAccount", "添加账号")}
          >
            <Plus size={14} />
          </button>
          <button
            className="btn btn-secondary icon-only"
            onClick={handleRefreshAll}
            disabled={refreshingAll || accounts.length === 0}
            title={t("common.shared.refreshAll", "刷新全部")}
          >
            <RefreshCw
              size={14}
              className={refreshingAll ? "loading-spinner" : ""}
            />
          </button>
          <ResponsiveDisclosure>
            {accountSync && (
              <button
                className="btn btn-secondary icon-only"
                onClick={() => setShowSyncConfirm(true)}
                disabled={syncing || accounts.length === 0}
                aria-haspopup="dialog"
                title={t("common.shared.accountSync.title", { destination: accountSync.destination })}
              >
                {syncing ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <ArrowRightLeft size={14} />
                )}
              </button>
            )}
            {CheckinModal && (
              <button
                className="btn btn-secondary icon-only"
                onClick={() => setShowCheckinModal(true)}
                disabled={accounts.length === 0}
                title={t(
                  platformConfig.checkinModalTitleKey ?? "workbuddy.checkin.modalTitle",
                  platformConfig.checkinModalTitleDefault ?? "每日签到",
                )}
              >
                <CalendarCheck size={14} />
              </button>
            )}
            <button
              className="btn btn-secondary icon-only"
              onClick={togglePrivacyMode}
              title={
                privacyModeEnabled
                  ? t("privacy.showSensitive", "显示邮箱")
                  : t("privacy.hideSensitive", "隐藏邮箱")
              }
            >
              {privacyModeEnabled ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
            <button
              className="btn btn-secondary icon-only"
              onClick={() => openAddModal("token")}
              disabled={importing}
              title={t("common.shared.import.label", "导入")}
            >
              <Download size={14} />
            </button>
            <button
              className="btn btn-secondary export-btn icon-only"
              onClick={() => void handleExport(filteredIds)}
              disabled={exporting || filteredIds.length === 0}
              title={
                exportSelectionCount > 0
                  ? `${t("common.shared.export.title", "导出")} (${exportSelectionCount})`
                  : t("common.shared.export.title", "导出")
              }
            >
              <Upload size={14} />
            </button>
            {platformConfig.quickSettingsType && (
              <QuickSettingsPopover type={platformConfig.quickSettingsType} />
            )}
            {platformConfig.accountPlatformKey === 'workbuddy_ai' && (
              <LaunchPathSettingsButton app="workbuddy_ai" iconOnly />
            )}
          </ResponsiveDisclosure>
        </div>
      </AccountOverviewToolbar>

      {(accounts.length > 0 || grouping.groups.length > 0) && (
        <AccountSelectionToolbar
          selectedCount={selected.size}
          allSelected={isAllPaginatedSelected}
          disabled={paginatedIds.length === 0}
          onToggleSelectAll={() => toggleSelectAll(paginatedIds)}
          onClearSelection={() => toggleSelectAll(Array.from(selected))}
          grouping={grouping}
          accounts={accounts}
          selectedIds={Array.from(selected)}
          actions={
            <button
              className="btn btn-danger icon-only"
              onClick={handleBatchDelete}
              title={`${t("common.delete", "删除")} (${selected.size})`}
              aria-label={`${t("common.delete", "删除")} (${selected.size})`}
            >
              <Trash2 size={14} />
            </button>
          }
        />
      )}

      {loading && accounts.length === 0 ? (
        <div className="loading-container">
          <RefreshCw size={24} className="loading-spinner" />
          <p>{t("common.loading", "加载中...")}</p>
        </div>
      ) : accounts.length === 0 ? (
        <div className="empty-state">
          <Globe size={48} />
          <h3>{t("common.shared.empty.title", "暂无账号")}</h3>
          <p>
            {t(platformConfig.noAccountsKey, platformConfig.noAccountsDefault)}
          </p>
          <div
            style={{
              display: "flex",
              gap: "12px",
              justifyContent: "center",
              marginTop: "16px",
            }}
          >
            <button
              className="btn btn-primary"
              onClick={() => openAddModal(platformConfig.hideOauthTab ? "json" : "oauth")}
            >
              <Plus size={16} /> {t("common.shared.addAccount", "添加账号")}
            </button>
          </div>
        </div>
      ) : filteredAccounts.length === 0 ? (
        <div className="empty-state">
          <h3>{t("common.shared.noMatch.title", "没有匹配的账号")}</h3>
          <p>{t("common.shared.noMatch.desc", "请尝试调整搜索或筛选条件")}</p>
        </div>
      ) : viewMode === "grid" ? (
        <div className="grid-view-container">
          {groupByTag ? (
            <div className="tag-group-list">
              {paginatedGroupedAccounts.map(
                ({ groupKey, items, totalCount }) => (
                  <div key={groupKey} className="tag-group-section">
                    <div className="tag-group-header">
                      <span className="tag-group-title">
                        {resolveGroupLabel(groupKey)}
                      </span>
                      <span className="tag-group-count">{totalCount}</span>
                    </div>
                    <div className="tag-group-grid ghcp-accounts-grid">
                      {renderGridCards(items, groupKey)}
                    </div>
                  </div>
                ),
              )}
            </div>
          ) : (
            <div className="ghcp-accounts-grid">
              {renderGridCards(paginatedAccounts)}
            </div>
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
                <th style={{ width: 240 }}>
                  {t("common.shared.columns.email", "邮箱")}
                </th>
                <th style={{ width: 120 }}>
                  {t("common.shared.columns.plan", "套餐")}
                </th>
                <th>{t("instances.labels.quota", "配额")}</th>
                <th style={{ width: 140 }}>{t("accounts.lastSwitchTime", "最后切换")}</th>
                <th className="sticky-action-header table-action-header">
                  {t("common.shared.columns.actions", "操作")}
                </th>
              </tr>
            </thead>
            <tbody>
              {paginatedGroupedAccounts.map(
                ({ groupKey, items, totalCount }) => (
                  <Fragment key={groupKey}>
                    <tr className="tag-group-row">
                      <td colSpan={6}>
                        <div className="tag-group-header">
                          <span className="tag-group-title">
                            {resolveGroupLabel(groupKey)}
                          </span>
                          <span className="tag-group-count">{totalCount}</span>
                        </div>
                      </td>
                    </tr>
                    {renderTableRows(items, groupKey)}
                  </Fragment>
                ),
              )}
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
                <th style={{ width: 240 }}>
                  {t("common.shared.columns.email", "邮箱")}
                </th>
                <th style={{ width: 120 }}>
                  {t("common.shared.columns.plan", "套餐")}
                </th>
                <th>{t("instances.labels.quota", "配额")}</th>
                <th style={{ width: 140 }}>{t("accounts.lastSwitchTime", "最后切换")}</th>
                <th className="sticky-action-header table-action-header">
                  {t("common.shared.columns.actions", "操作")}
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

      {showAddModal &&
        createPortal(
          <div className="modal-overlay account-add-modal-overlay">
            <div
              className={`modal-content ghcp-add-modal platform-account-add-modal ${platformConfig.pageClassName}-add-modal${
                platformConfig.showPasteJsonTab
                  ? " suite-account-add-modal-wide"
                  : ""
              }`}
              onClick={(e) => e.stopPropagation()}
            >
              <div className="modal-header">
                <button
                  className="btn btn-secondary icon-only"
                  onClick={closeAddModal}
                  title={t("common.back", "返回")}
                  aria-label={t("common.back", "返回")}
                >
                  <ChevronLeft size={14} />
                </button>
                <h2>
                  {platformConfig.reauthorizingAccount
                    ? t("common.reauthorize", "重新授权")
                    : t(
                        platformConfig.addAccountTitleKey,
                        platformConfig.addAccountTitleDefault,
                      )}
                </h2>
                <button
                  className="modal-close"
                  onClick={closeAddModal}
                  aria-label={t("common.close", "关闭")}
                >
                  <X size={18} />
                </button>
              </div>
              {!platformConfig.reauthorizingAccount && (
                <div
                  className={`modal-tabs${
                    platformConfig.showPasteJsonTab
                      ? " modal-tabs-four"
                      : ""
                  }`}
                >
                  {!platformConfig.hideOauthTab && (
                    <button
                      className={`modal-tab ${addTab === "oauth" ? "active" : ""}`}
                      onClick={() => openAddModal("oauth")}
                    >
                      <Globe size={14} />
                      <span className="modal-tab-label">
                        {t("common.shared.addModal.oauth", "授权登录")}
                      </span>
                    </button>
                  )}
                  {/* 与 Codex 一致：OAuth | Token / JSON | API Key | 本地导入 */}
                  {platformConfig.showPasteJsonTab ? (
                    <>
                      <button
                        className={`modal-tab ${addTab === "paste" ? "active" : ""}`}
                        onClick={() => openAddModal("paste")}
                      >
                        <FileText size={14} />
                        <span className="modal-tab-label">
                          {t(
                            platformConfig.pasteJsonTabLabelKey ||
                              "common.shared.addModal.token",
                            platformConfig.pasteJsonTabLabelDefault ||
                              "Token / JSON",
                          )}
                        </span>
                      </button>
                      <button
                        className={`modal-tab ${addTab === "token" ? "active" : ""}`}
                        onClick={() => openAddModal("token")}
                      >
                        <KeyRound size={14} />
                        <span className="modal-tab-label">
                          {t(
                            platformConfig.tokenTabLabelKey ||
                              "common.shared.addModal.apiKey",
                            platformConfig.tokenTabLabelDefault || "API Key",
                          )}
                        </span>
                      </button>
                    </>
                  ) : (
                    <button
                      className={`modal-tab ${addTab === "token" ? "active" : ""}`}
                      onClick={() => openAddModal("token")}
                    >
                      <KeyRound size={14} />
                      <span className="modal-tab-label">
                        {t(
                          platformConfig.tokenTabLabelKey ||
                            "common.shared.addModal.token",
                          platformConfig.tokenTabLabelDefault || "Token / JSON",
                        )}
                      </span>
                    </button>
                  )}
                  <button
                    className={`modal-tab ${addTab === "json" ? "active" : ""}`}
                    onClick={() => openAddModal("json")}
                  >
                    <Database size={14} />
                    <span className="modal-tab-label">
                      {t("common.shared.addModal.import", "本地导入")}
                    </span>
                  </button>
                </div>
              )}
              <div className="modal-body">
                <ModalErrorMessage
                  message={addStatus === "error" ? addMessage : null}
                  scrollKey={addErrorScrollKey}
                />
                {platformConfig.showMfaQuickCode !== false && (
                  <MfaQuickCodeSelect />
                )}
                {addTab === "oauth" && (
                  <div className="add-section oauth-section">
                    {platformConfig.oauthProviderControl}
                    {platformConfig.reauthorizingAccount && (
                      <div className="oauth-reauthorization-target">
                        <KeyRound size={14} />
                        <span>{t("common.reauthorize", "重新授权")}</span>
                        <strong>
                          {maskAccountText(
                            platformConfig.getDisplayEmail(
                              platformConfig.reauthorizingAccount,
                            ),
                          )}
                        </strong>
                      </div>
                    )}
                    {!hasSecondaryOauth && (
                      <p className="section-desc">
                        {t(
                          platformConfig.oauthDescKey,
                          platformConfig.oauthDescDefault,
                        )}
                      </p>
                    )}
                    {oauthPrepareError ? (
                      <div className="add-status error">
                        <CircleAlert size={16} />
                        <span>{oauthPrepareError}</span>
                        <button
                          className="btn btn-sm btn-outline"
                          onClick={handleRetryOauth}
                        >
                          {t("common.shared.oauth.retry", "重新生成授权信息")}
                        </button>
                      </div>
                    ) : oauthUrl ? (
                      <div className="oauth-url-section">
                        {activeOauthMethod && (
                          <p className="oauth-hint">
                            {t(
                              "common.shared.oauth.currentMethod",
                              "当前方式：{{method}}",
                              {
                                method: t(
                                  "common.shared.oauth.method",
                                  "方式 {{n}}",
                                  { n: activeOauthMethod === "secondary" ? 2 : 1 },
                                ),
                              },
                            )}
                          </p>
                        )}
                        <div className="oauth-url-box">
                          <input
                            type="text"
                            value={oauthUrl}
                            readOnly
                            placeholder={t(
                              platformConfig.oauthUrlInputPlaceholderKey,
                              platformConfig.oauthUrlInputPlaceholderDefault,
                            )}
                          />
                          <button onClick={handleCopyOauthUrl}>
                            {oauthUrlCopied ? (
                              <Check size={16} />
                            ) : (
                              <Copy size={16} />
                            )}
                          </button>
                        </div>
                        {!oauthUrl.includes("user_code=") && oauthUserCode && (
                          <div className="oauth-url-box">
                            <input type="text" value={oauthUserCode} readOnly />
                            <button onClick={handleCopyOauthUserCode}>
                              {oauthUserCodeCopied ? (
                                <Check size={16} />
                              ) : (
                                <Copy size={16} />
                              )}
                            </button>
                          </div>
                        )}
                        {oauthMeta && (
                          <p className="oauth-hint">
                            {t(
                              "common.shared.oauth.meta",
                              "授权有效期：{{expires}}s；轮询间隔：{{interval}}s",
                              {
                                expires: oauthMeta.expiresIn,
                                interval: oauthMeta.intervalSeconds,
                              },
                            )}
                          </p>
                        )}
                        <div
                          className={
                            platformConfig.showOauthIncognitoOpenButton
                              ? "zcode-oauth-window-actions"
                              : undefined
                          }
                        >
                          <button
                            className="btn btn-primary btn-full"
                            onClick={() =>
                              void handleOpenOauthUrlWithMode(false)
                            }
                          >
                            <Globe size={16} />
                            {hasSecondaryOauth
                              ? `${t("common.shared.oauth.method", "方式 {{n}}", { n: 1 })} · `
                              : ""}
                            {platformConfig.showOauthIncognitoOpenButton
                              ? t(
                                  "common.shared.oauth.normalWindow",
                                  "打开授权窗口",
                                )
                              : platformConfig.oauthOpenButtonKey
                                ? t(
                                    platformConfig.oauthOpenButtonKey,
                                    platformConfig.oauthOpenButtonDefault ??
                                      "打开授权窗口",
                                  )
                                : t(
                                    "common.shared.oauth.openBrowser",
                                    "在浏览器中打开",
                                  )}
                          </button>
                          {platformConfig.showOauthIncognitoOpenButton && (
                            <button
                              className="btn btn-secondary btn-full"
                              onClick={() =>
                                void handleOpenOauthUrlWithMode(true)
                              }
                            >
                              <ShieldCheck size={16} />
                              {t(
                                "common.shared.oauth.incognitoWindow",
                                "打开无痕授权窗口",
                              )}
                            </button>
                          )}
                        </div>
                        {hasSecondaryOauth && (
                          <p className="oauth-hint">
                            {t(
                              platformConfig.oauthDescKey,
                              platformConfig.oauthDescDefault,
                            )}
                          </p>
                        )}
                        {hasSecondaryOauth &&
                          platformConfig.secondaryOauthLabelKey && (
                            <>
                              <button
                                type="button"
                                className="btn btn-primary btn-full"
                                onClick={startSecondaryOauth}
                              >
                                <QrCode size={16} />
                                {`${t("common.shared.oauth.method", "方式 {{n}}", { n: 2 })} · `}
                                {t(
                                  platformConfig.secondaryOauthLabelKey,
                                  platformConfig.secondaryOauthLabelDefault ??
                                    "微信扫码授权登录",
                                )}
                              </button>
                              {platformConfig.secondaryOauthDescKey && (
                                <p className="oauth-hint">
                                  {t(
                                    platformConfig.secondaryOauthDescKey,
                                    platformConfig.secondaryOauthDescDefault ??
                                      "",
                                  )}
                                </p>
                              )}
                            </>
                          )}
                        {oauthPolling && (
                          <div className="add-status loading">
                            <RefreshCw size={16} className="loading-spinner" />
                            <span>
                              {t(
                                platformConfig.oauthWaitingKey,
                                platformConfig.oauthWaitingDefault,
                              )}
                            </span>
                          </div>
                        )}
                        {oauthCompleteError && (
                          <div className="add-status error">
                            <CircleAlert size={16} />
                            <span>{oauthCompleteError}</span>
                            {(oauthTimedOut || (platformConfig.allowOauthRestartOnError && !oauthPolling)) && (
                              <button
                                className="btn btn-sm btn-outline"
                                onClick={handleRetryOauth}
                              >
                                {t(
                                  "common.shared.oauth.timeoutRetry",
                                  "刷新授权链接",
                                )}
                              </button>
                            )}
                          </div>
                        )}
                        {oauthSupportsManualCallback && (
                          <div className="oauth-manual-callback">
                            <label>
                              {t(
                                "common.shared.oauth.manualCallbackLabel",
                                "手动提交回调链接",
                              )}
                            </label>
                            <div className="oauth-url-box">
                              <input
                                type="text"
                                value={oauthManualCallbackInput}
                                onChange={(event) =>
                                  setOauthManualCallbackInput(
                                    event.target.value,
                                  )
                                }
                                placeholder={t(
                                  "common.shared.oauth.manualCallbackPlaceholder",
                                  "粘贴完整回调链接",
                                )}
                              />
                              <button
                                onClick={() =>
                                  void handleSubmitOauthCallbackUrl()
                                }
                                disabled={
                                  oauthManualCallbackSubmitting ||
                                  !oauthManualCallbackInput.trim()
                                }
                                title={t("common.confirm", "确认")}
                              >
                                {oauthManualCallbackSubmitting ? (
                                  <RefreshCw
                                    size={16}
                                    className="loading-spinner"
                                  />
                                ) : (
                                  <Check size={16} />
                                )}
                              </button>
                            </div>
                            {oauthManualCallbackError && (
                              <div className="add-status error">
                                <CircleAlert size={16} />
                                <span>{oauthManualCallbackError}</span>
                              </div>
                            )}
                          </div>
                        )}
                        <p className="oauth-hint">
                          {t(
                            "common.shared.oauth.hint",
                            "Once authorized, this window will update automatically",
                          )}
                        </p>
                      </div>
                    ) : (
                      <div className="oauth-loading">
                        <RefreshCw size={24} className="loading-spinner" />
                        <span>
                          {t(
                            "common.shared.oauth.preparing",
                            "正在准备授权信息...",
                          )}
                        </span>
                      </div>
                    )}
                    <div
                      className={`oauth-feature-card ${platformConfig.oauthFeatureCardClassName} oauth`}
                    >
                      <p className="feature-title">
                        {t(
                          platformConfig.oauthFeatureTitleKey,
                          platformConfig.oauthFeatureTitleDefault,
                        )}
                      </p>
                      <ul className="feature-list">
                        <li>
                          {t(
                            platformConfig.oauthFeatureItem1Key,
                            platformConfig.oauthFeatureItem1Default,
                          )}
                        </li>
                        <li>
                          {t(
                            platformConfig.oauthFeatureItem2Key,
                            platformConfig.oauthFeatureItem2Default,
                          )}
                        </li>
                        <li>
                          {t(
                            platformConfig.oauthFeatureItem3Key,
                            platformConfig.oauthFeatureItem3Default,
                          )}
                        </li>
                      </ul>
                    </div>
                  </div>
                )}
                {addTab === "token" && (
                  <div className="add-section token-section">
                    {platformConfig.tokenControl}
                    <p className="section-desc">
                      {t(
                        platformConfig.tokenDescKey,
                        platformConfig.tokenDescDefault,
                      )}
                    </p>
                    {platformConfig.tokenFields}
                    {platformConfig.tokenInputSecret ? (
                      <div className="token-secret-field">
                        <input
                          className="token-input"
                          type={tokenInputVisible ? "text" : "password"}
                          value={tokenInput}
                          autoComplete="off"
                          onChange={(e) => setTokenInput(e.target.value)}
                          placeholder={t(
                            platformConfig.tokenInputPlaceholderKey ||
                              "common.shared.token.placeholder",
                            platformConfig.tokenInputPlaceholderDefault ||
                              "粘贴 Token 或 JSON...",
                          )}
                        />
                        <button
                          type="button"
                          className="btn btn-secondary icon-only token-secret-toggle"
                          onClick={() =>
                            setTokenInputVisible((visible) => !visible)
                          }
                          title={t(
                            tokenInputVisible ? "common.hide" : "common.show",
                            tokenInputVisible ? "隐藏" : "显示",
                          )}
                          aria-label={t(
                            tokenInputVisible ? "common.hide" : "common.show",
                            tokenInputVisible ? "隐藏" : "显示",
                          )}
                        >
                          {tokenInputVisible ? (
                            <EyeOff size={16} />
                          ) : (
                            <Eye size={16} />
                          )}
                        </button>
                      </div>
                    ) : (
                      <textarea
                        className="token-input"
                        value={hideWorkbuddyImportText ? "" : tokenInput}
                        readOnly={hideWorkbuddyImportText}
                        onChange={(e) => setTokenInput(e.target.value)}
                        placeholder={t(
                          platformConfig.tokenInputPlaceholderKey ||
                            "common.shared.token.placeholder",
                          platformConfig.tokenInputPlaceholderDefault ||
                            "粘贴 Token 或 JSON...",
                        )}
                      />
                    )}
                    <button
                      className="btn btn-primary btn-full"
                      onClick={handleTokenImport}
                      disabled={
                        importing ||
                        hideWorkbuddyImportText ||
                        !tokenInput.trim() ||
                        platformConfig.tokenSubmitDisabled
                      }
                    >
                      {importing ? (
                        <RefreshCw size={16} className="loading-spinner" />
                      ) : (
                        <Download size={16} />
                      )}
                      {t(
                        platformConfig.tokenSubmitLabelKey ||
                          "common.shared.token.import",
                        platformConfig.tokenSubmitLabelDefault || "Import",
                      )}
                    </button>
                  </div>
                )}
                {platformConfig.showPasteJsonTab && addTab === "paste" && (
                  <div className="add-section token-section">
                    <p className="section-desc">
                      {t(
                        platformConfig.pasteJsonDescKey ||
                          "common.shared.import.pasteDesc",
                        platformConfig.pasteJsonDescDefault ||
                          "粘贴官方 auth.json，或本应用导出的完整账号 JSON（含凭据，可再导入恢复）。",
                      )}
                    </p>
                    <textarea
                      className="token-input"
                      value={hideWorkbuddyImportText ? "" : tokenInput}
                      readOnly={hideWorkbuddyImportText}
                      onChange={(e) => setTokenInput(e.target.value)}
                      placeholder={t(
                        platformConfig.pasteJsonPlaceholderKey ||
                          "common.shared.import.pastePlaceholder",
                        platformConfig.pasteJsonPlaceholderDefault ||
                          "粘贴账号 JSON...",
                      )}
                    />
                    <button
                      className="btn btn-primary btn-full"
                      onClick={handleTokenImport}
                      disabled={importing || hideWorkbuddyImportText || !tokenInput.trim()}
                    >
                      {importing ? (
                        <RefreshCw size={16} className="loading-spinner" />
                      ) : (
                        <Download size={16} />
                      )}
                      {t(
                        platformConfig.pasteJsonSubmitLabelKey ||
                          "common.shared.token.import",
                        platformConfig.pasteJsonSubmitLabelDefault ||
                          "导入 JSON",
                      )}
                    </button>
                  </div>
                )}
                {addTab === "json" && (
                  <div className="add-section json-section">
                    <p className="section-desc">
                      {t(
                        platformConfig.importLocalDescKey,
                        platformConfig.importLocalDescDefault,
                      )}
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
                      {t(
                        platformConfig.importLocalClientKey,
                        platformConfig.importLocalClientDefault,
                      )}
                    </button>
                    <div className="oauth-hint" style={{ margin: "8px 0 4px" }}>
                      {t("common.shared.import.orJson", "或从 JSON 文件导入")}
                    </div>
                    <input
                      ref={importFileInputRef}
                      type="file"
                      accept="application/json"
                      style={{ display: "none" }}
                      onChange={(e) => {
                        const file = e.target.files?.[0];
                        e.target.value = "";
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
                        <Database size={16} />
                      )}
                      {t("common.shared.import.pickFile", "选择 JSON 文件导入")}
                    </button>
                  </div>
                )}

                {addStatus === "success" && (
                  <div className="add-status success">
                    <Check size={16} />
                    <span>
                      {addMessage ||
                        t("common.shared.loginSuccess", "登录成功")}
                    </span>
                  </div>
                )}
              </div>
            </div>
          </div>,
          document.body,
        )}

      {showSyncConfirm && accountSync && createPortal(
        <div className="modal-overlay">
          <div
            ref={syncDialogRef}
            className="modal confirm-modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={syncDialogTitleId}
            aria-describedby={syncDialogDescriptionId}
            tabIndex={-1}
          >
            <div className="modal-header">
              <h2 id={syncDialogTitleId}>
                {t("common.shared.accountSync.dialogTitle")}
              </h2>
              <button
                type="button"
                className="modal-close"
                onClick={() => setShowSyncConfirm(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body" id={syncDialogDescriptionId}>
              <div className="suite-account-sync-direction">
                <div className="suite-account-sync-platform">
                  <span>{t("common.shared.accountSync.source")}</span>
                  <strong>{accountSync.source}</strong>
                </div>
                <ArrowRight size={24} aria-hidden="true" />
                <div className="suite-account-sync-platform suite-account-sync-destination">
                  <span>{t("common.shared.accountSync.destination")}</span>
                  <strong>{accountSync.destination}</strong>
                </div>
              </div>
              <p className="suite-account-sync-note">{t("common.shared.accountSync.confirmMessage")}</p>
            </div>
            <div className="modal-footer">
              <button
                ref={cancelSyncButtonRef}
                type="button"
                className="btn btn-secondary"
                onClick={() => setShowSyncConfirm(false)}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void confirmSync()}
                disabled={accounts.length === 0}
              >
                {t("common.shared.accountSync.confirm")}
              </button>
            </div>
          </div>
        </div>,
        document.body,
      )}

      {deleteConfirm && (
        <div className="modal-overlay">
          <div
            className="modal confirm-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-header">
              <h2>{t("common.confirmDelete", "确认删除")}</h2>
              <button
                className="modal-close"
                onClick={() => !deleting && setDeleteConfirm(null)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage
                message={deleteConfirmError}
                scrollKey={deleteConfirmErrorScrollKey}
              />
              <p>{deleteConfirm.message}</p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => setDeleteConfirm(null)}
                disabled={deleting}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                className="btn btn-danger"
                onClick={confirmDelete}
                disabled={deleting}
              >
                {deleting
                  ? t("common.processing", "处理中...")
                  : t("common.confirm", "确认")}
              </button>
            </div>
          </div>
        </div>
      )}

      {tagDeleteConfirm && (
        <div className="modal-overlay">
          <div
            className="modal confirm-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-header">
              <h2>{t("common.confirmDeleteTag", "确认删除标签")}</h2>
              <button
                className="modal-close"
                onClick={() => !deletingTag && setTagDeleteConfirm(null)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage
                message={tagDeleteConfirmError}
                scrollKey={tagDeleteConfirmErrorScrollKey}
              />
              <p>
                {t("common.deleteTagWarning", {
                  tag: tagDeleteConfirm,
                  defaultValue: '确定要从所有账号中移除标签 "{{tag}}" 吗？',
                })}
              </p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => setTagDeleteConfirm(null)}
                disabled={deletingTag}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                className="btn btn-danger"
                onClick={confirmDeleteTag}
                disabled={deletingTag}
              >
                {deletingTag
                  ? t("common.processing", "处理中...")
                  : t("common.confirm", "确认")}
              </button>
            </div>
          </div>
        </div>
      )}

      <ExportJsonModal
        isOpen={showExportModal}
        title={`${t("common.shared.export.title", "导出")} JSON`}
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

      <TagEditModal
        isOpen={!!showTagModal}
        initialTags={accounts.find((a) => a.id === showTagModal)?.tags || []}
        availableTags={availableTags}
        onClose={() => setShowTagModal(null)}
        onSave={handleSaveTags}
      />

      {showCheckinModal && CheckinModal && (
        <CheckinModal
          accounts={filteredAccounts}
          onClose={() => setShowCheckinModal(false)}
          onCheckinComplete={onRefreshAccounts}
        />
      )}
    </>
  );
}
