import { useInterfaceLayout } from '../components/layout/InterfaceLayout';
import { DialogSurface } from '../components/DialogFrame';
import { workspaceProviderQuota } from '../components/workspace/workspaceProviderQuota';
import type { CodexAccount } from '../types/codex';
import { CodexServiceConnection } from "../components/codex/CodexServicePanelModal";
import { AccountCard } from '../components/platform/AccountAppearance';
import { CodexOverviewAccountName } from '../components/codex/CodexOverviewAccountName';
import { getCodexOverviewPlanBadge, platformPlanBadgeClasses } from "../presentation/platformPlanBadge";
import { CodexAcpPoolQuota } from "../components/codex/CodexAcpPoolQuota";
import { CodexIcon } from "../components/icons/CodexIcon";
import { CodexCardHeading } from '../components/codex/CodexCardHeading';
import '../components/codex/CodexOverviewCard.css';
import { WorkspaceCodexDetails } from '../components/workspace/WorkspaceCodexDetails';
import { QuickActions } from '../components/quick-actions/QuickActions';
import { CodexPlatformAccount, usePlatformAccountData } from '../components/codex/CodexPlatformAccount';
import { acpSource } from '../services/acpCodexService';
import { CodexDeviceRestrictionBadge } from "../components/codex/CodexDeviceRestrictions";
import { RelayProbeButton } from '../components/codex/CodexRelayProbe';
import { resolveNewApiQuotaSnapshot } from "../services/modelProviderUsageService";
import { ModelProviderUsagePanel } from "../components/model-provider/ModelProviderUsagePanel";
import { resolveCodexAccountDailyUsage } from "./codexApiKeyUsagePanel";
import { codexDailyUsageMetrics } from "../components/codex/CodexDailyUsagePanel";
import { formatCodexResetTimeAbsolute, getCodexSkydiveUsage, isCodexOfficialApiAccount } from "../types/codex";
import { OpenAIOfficialUsagePanel } from '../components/codex/OpenAIOfficialUsagePanel';
import { CodexRemoteServiceDetails } from '../components/codex/CodexRemoteServiceDetails';
import { currentOpenAIUsageState, isOpenAIOfficialUsageAccount, resolveAccountUsageBaseUrl } from '../utils/openaiOfficialUsage';
import { useEffect, useMemo, useRef, useState } from "react";
import { useCodexCardReorder } from "../hooks/useCodexCardReorder";
import { codexWakeupResultLabel, useCodexAccountWakeupResults } from "../hooks/useCodexAccountWakeupResults";
import { mergeCodexCardOrder } from "../utils/codexCardOrder";
import { writeCodexCustomSortActive, writeCodexCustomSortOrder } from "../utils/codexAccountOverview";
import { RefreshCw, Upload, Trash2, X, Power, Database, Copy, Check, Pin, PinOff, Snowflake, Play, RotateCw, CircleAlert, Info, Calendar, Tag, Eye, EyeOff, FileText, Pencil, FolderPlus, ChevronRight, Wrench, Terminal, Link2, Waypoints, ArrowLeftRight } from "lucide-react";
import { AccountLastUsed } from '../components/AccountLastUsed';
import { isCodexApiKeyAccount, isCodexAgentIdentityAccount, isCodexChatCompletionsApiKeyAccount, isCodexNewApiAccount } from "../types/codex";
import { isVerboseCodexQuotaErrorMessage, summarizeCodexQuotaErrorMessage } from "../utils/codexQuotaError";
import {
  captureCodexAccountRefreshBaseline,
  getCodexAccountRefreshFeedback,
  pruneStaleCodexRefreshStates,
  type CodexAccountRefreshMessage,
  type CodexAccountRefreshState,
} from "../utils/codexQuotaRefreshFeedback";
import { useCodexAccountStore } from "../stores/useCodexAccountStore";
import { CodexQuotaMiniRows } from "../components/codex/CodexQuotaMiniRows";
import { CodexAccountProxyButton } from "../components/codex/CodexAccountProxyButton";
import { formatAccountPoolHealthDetail } from "../components/codex/codexLocalAccessModalModel";
import { CodexServiceEmptyMembers } from "../components/codex/CodexServiceEmptyMembers";
import { chatGptPlanSourceMemberIds } from "../utils/chatgptPlanOverview";
import { apiServiceProxyAccount } from "../services/codexProxyTargetService";
import { CodexSpeedControl } from "../components/codex/CodexSpeedControl";
import { CodexAccountProxyCard } from "../components/codex/CodexAccountProxyCard";
import { canUseCodexAccountProxy } from "../utils/codexAccountProxy";
import { resolveCodexAccountCardSkin } from "../utils/codexAccountCardSkin";
import { useRemotePlatformContext } from "../hooks/useRemotePlatformContext";
import { RemoteEnvironmentUsageBadges } from "../components/remote-environment/RemoteEnvironmentUsageBadges";
import "../styles/pages/codex-account-card-skins.css";
import { CodexTeamQuotaHistory } from "../components/codex/CodexTeamQuotaHistory";
import { isCodexAccountReauthRequired, isCodexApiUsableReauthNotice, isCodexRefreshTokenNoticeOnly, isCodexRefreshTokenReusedAccount, isCodexServerRevokedReauth } from "../utils/codexSwitchAuthFailure";
import { CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY } from "../utils/codexLaunchPreviewInstancePreference";
 import { isDeepSeekAccount, isMoonshotBalanceUrl, shouldShowCodexApiKeyUsagePanel } from "../utils/codexDeepSeekAccess";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { CODEX_API_SERVICE_BIND_ID } from "../types/instance";
import { COCKPIT_API_BASE_URL } from "../utils/codexProviderPresets";
import { formatCodexQuotaPoolPlanLabel, formatCodexQuotaPoolPercent, formatCodexQuotaPoolWindowLabel } from "../utils/codexQuotaPool";
import { CodexAccountPlanBadge } from '../components/codex/CodexAccountPlanBadge';
import { CodexServiceBar } from '../components/codex/CodexServiceBar';
import { formatCockpitApiInteger, formatCockpitApiTokenCount, getCockpitApiStatsRecord, getCockpitApiUsageRecord, readCockpitApiNumber, readCockpitApiString, toCockpitApiRecord, type CockpitApiJsonRecord, CODEX_LOCAL_ACCESS_FALLBACK_API_KEY_MASK, getCodexAccountNoteTitle, hasCodexAccountNoteDetails, isPendingOAuthCodexAccount, isSponsorModelProvider, resolveApiKeyUsageMode } from "./codexAccountsControllerModel";
import type { useCodexAccountsBaseController } from "./useCodexAccountsBaseController";
import type { useCodexAccountsOAuthController } from "./useCodexAccountsOAuthController";
import type { useCodexAccountsAccessController } from "./useCodexAccountsAccessController";
import type { useCodexAccountsLocalAccessController } from "./useCodexAccountsLocalAccessController";
import type { useCodexAccountsOverviewController } from "./useCodexAccountsOverviewController";

/** 封装 useCodexAccountsPageController 的 useCodexAccountsRenderers 业务域状态与动作。 */
export function useCodexAccountsRenderers(context: Pick<ReturnType<typeof useCodexAccountsBaseController> & ReturnType<typeof useCodexAccountsOAuthController> & ReturnType<typeof useCodexAccountsAccessController> & ReturnType<typeof useCodexAccountsLocalAccessController> & ReturnType<typeof useCodexAccountsOverviewController>,
  | "accountIdLabel"
  | "accounts"
  | "activeGroupId"
  | "activeTab"
  | "addingLocalAccessAccountId"
  | "apiKeyUsageDetailAccount"
  | "apiKeyUsageMap"
  | "applyWindowStatsToQuotaItems"
  | "batchImportOpen"
  | "boundLocalAccessOAuthAccount"
  | "canDirectlyAddLocalAccessAccount"
  | "canRefreshApiKeyUsage"
  | "clearInlineRename"
  | "cliLaunchingAccountId"
  | "closeExternalImportProgressModal"
  | "cockpitApiPanelAccount"
  | "codexGroups"
  | "compareAccountsBySort"
  | "editingApiKeyNameId"
  | "editingApiKeyNameValue"
  | "externalImportProgress"
  | "filteredAccounts"
  | "findApiKeyUsageDetail"
  | "formatApiKeyUsageDetailByKey"
  | "formatApiKeyUsageDetailLabel"
  | "formatApiKeyUsageDetailValue"
  | "formatApiKeyUsageMoney"
  | "formatApiKeyUsageQuotaValue"
  | "formatDate"
  | "getCodexSwitchOrLaunchBlockedReason"
  | "groupByTag"
  | "handleAccountNameDoubleClick"
  | "handleAddLocalAccessAccount"
  | "handleCopyLocalAccessValue"
  | "handleDelete"
  | "handleEnterGroup"
  | "handleExportByIds"
  | "handleHideLocalAccessEntry"
  | "openLocalAccessPortRecovery"
  | "handleLaunchCodexCli"
  | "handleLaunchLocalAccessCli"
  | "handleLocalAccessAddressKindChange"
  | "handleQuickRefreshLocalAccessQuota"
  | "handleQuickToggleLocalAccessEnabled"
  | "handleRefresh"
  | "handleRefreshGroup"
  | "handleRefreshSubscriptionInfo"
  | "handleRemoveLocalAccessAccount"
  | "handleRemoveSingleFromGroup"
  | "handleSubmitInlineRename"
  | "handleSwitch"
  | "handleToggleOverviewAccount"
  | "hideRelayQuota"
  | "importApiServiceGuideCount"
  | "inlineRenameDiscardRef"
  | "localAccessAccountIdSet"
  | "localAccessPoolMembers"
  | "localAccessStatusFailed"
  | "localAccessVisibilityReady"
  | "reloadLocalAccessState"
  | "localAccessAccountPoolHealthSummary"
  | "localAccessAddressOptions"
  | "localAccessBusy"
  | "localAccessCollection"
  | "localAccessCopiedField"
  | "localAccessDetailsExpanded"
  | "localAccessEntryVisible"
  | "instanceGatewaySummary"
  | "instanceGatewaysLoading"
  | "localAccessKeyVisible"
  | "localAccessLaunchCurrent"
  | "localAccessPortKilling"
  | "localAccessQuotaHiddenCount"
  | "localAccessQuotaPoolLabels"
  | "localAccessQuotaPoolSummary"
  | "localAccessQuotaPreviewItems"
  | "localAccessRefreshing"
  | "localAccessScopeLabel"
  | "localAccessStarting"
  | "localAccessState"
  | "maskAccountText"
  | "openAccountNoteModal"
  | "openApiKeyCredentialsModal"
  | "openCodexAddModal"
  | "openCodexApiServicePage"
  | "openLocalAccessMemberPicker"
  | "openLocalAccessOAuthBindingModal"
  | "openLocalAccessPanel"
  | "openInstanceGateways"
  | "openQuickSwitchProviderModal"
  | "openQuotaErrorDetail"
  | "openTagModal"
  | "planOverview"
  | "overviewCurrentAccountId"
  | "overviewAccounts"
  | "overviewLayoutMode"
  | "paginatedAccounts"
  | "refreshApiKeyUsage"
  | "refreshApiKeyUsageByAccountId"
  | "refreshing"
  | "refreshingAll"
  | "refreshingGroupId"
  | "refreshingSubscriptionAccountId"
  | "removingGroupAccountIds"
  | "renderAccountNoteButton"
  | "renderAddLocalAccessAccountButton"
  | "renderApiKeyRevealLine"
  | "renderApiKeyUsagePanel"
  | "renderOAuthBindingLine"
  | "renderQuotaErrorInline"
  | "renderResetCreditControls"
  | "requestDeleteGroup"
  | "resolveAccountMeta"
  | "resolveApiKeyDisplayText"
  | "resolveApiProviderDisplayName"
  | "resolveCockpitApiAccountBalanceText"
  | "resolveGroupAccounts"
  | "resolveLocalAccessBaseUrl"
  | "resolvePresentation"
  | "resolveQuotaErrorMeta"
  | "resolveSingleExportBaseName"
  | "resolveSubscriptionPresentation"
  | "resolveUsageProviderForApiKeyAccount"
  | "resolveVisibleQuotaItems"
  | "savingApiKeyNameId"
  | "selected"
  | "selectedLocalAccessAddressKind"
  | "setActiveTab"
  | "setApiKeyUsageDetailAccountId"
  | "setCockpitApiPanelAccountId"
  | "customSortOrder"
  | "setCustomSortOrder"
  | "setEditingApiKeyNameValue"
  | "setGroupQuickAddGroupId"
  | "setGroupAssignmentIds"
   | "setImportApiServiceGuideCount"
   | "restoreLaunchPreviewInstanceId"
   | "setLocalAccessDetailsExpanded"
  | "setLocalAccessKeyVisible"
  | "setLocalAccessLaunchPreviewOpen"
  | "setMessage"
  | "setShowCodexGroupModal"
  | "setShowLocalAccessHealthModal"
  | "setShowLocalAccessQuotaStatsModal"
  | "setSortBy"
  | "shouldOfferReauthorizeAction"
  | "sponsorApiProviderTemplates"
  | "store"
  | "switching"
  | "t"
  | "toggleAccountApiKeyVisible"
  | "visibleApiKeyAccountIds"
>) {
  const {
    findApiKeyUsageDetail,
    formatApiKeyUsageDetailByKey,
    formatApiKeyUsageDetailLabel,
    formatApiKeyUsageDetailValue,
    formatApiKeyUsageMoney,
    formatApiKeyUsageQuotaValue,
    resolveCockpitApiAccountBalanceText,
    accountIdLabel,
    accounts,
    activeTab,
    addingLocalAccessAccountId,
    apiKeyUsageDetailAccount,
    apiKeyUsageMap,
    applyWindowStatsToQuotaItems,
    batchImportOpen,
    boundLocalAccessOAuthAccount,
    canDirectlyAddLocalAccessAccount,
    canRefreshApiKeyUsage,
    clearInlineRename,
    cliLaunchingAccountId,
    closeExternalImportProgressModal,
    cockpitApiPanelAccount,
    compareAccountsBySort,
    editingApiKeyNameId,
    editingApiKeyNameValue,
    externalImportProgress,
    filteredAccounts,
    formatDate,
    getCodexSwitchOrLaunchBlockedReason,
    handleAccountNameDoubleClick,
    handleAddLocalAccessAccount,
    handleCopyLocalAccessValue,
    handleDelete,
    handleExportByIds,
    handleHideLocalAccessEntry,
    openLocalAccessPortRecovery,
    handleLaunchCodexCli,
    handleLaunchLocalAccessCli,
    handleLocalAccessAddressKindChange,
    handleQuickRefreshLocalAccessQuota,
    handleQuickToggleLocalAccessEnabled,
    handleRefresh,
    handleRefreshSubscriptionInfo,
    handleRemoveLocalAccessAccount,
    handleSubmitInlineRename,
    handleSwitch,
    handleToggleOverviewAccount,
    hideRelayQuota,
    importApiServiceGuideCount,
    inlineRenameDiscardRef,
    localAccessAccountIdSet,
    localAccessPoolMembers,
    localAccessStatusFailed,
    localAccessVisibilityReady,
    reloadLocalAccessState,
    localAccessAccountPoolHealthSummary,
    localAccessAddressOptions,
    localAccessBusy,
    localAccessCollection,
    localAccessCopiedField,
    localAccessDetailsExpanded,
    localAccessEntryVisible,
    instanceGatewaySummary,
    instanceGatewaysLoading,
    localAccessKeyVisible,
    localAccessLaunchCurrent,
    localAccessPortKilling,
    localAccessQuotaHiddenCount,
    localAccessQuotaPoolLabels,
    localAccessQuotaPoolSummary,
    localAccessQuotaPreviewItems,
    localAccessRefreshing,
    localAccessScopeLabel,
    localAccessStarting,
    localAccessState,
    maskAccountText,
    codexGroups,
    setGroupAssignmentIds,
    openAccountNoteModal,
    openApiKeyCredentialsModal,
    openCodexAddModal,
    openCodexApiServicePage,
    openLocalAccessMemberPicker,
    openLocalAccessOAuthBindingModal,
    openLocalAccessPanel,
    openInstanceGateways,
    openQuickSwitchProviderModal,
    openQuotaErrorDetail,
    openTagModal,
    planOverview,
    overviewAccounts,
    overviewCurrentAccountId,
    overviewLayoutMode,
    paginatedAccounts,
    refreshApiKeyUsage,
    refreshApiKeyUsageByAccountId,
    refreshing,
    refreshingSubscriptionAccountId,
    renderAccountNoteButton,
    renderAddLocalAccessAccountButton,
    renderApiKeyRevealLine,
    renderApiKeyUsagePanel,
    renderOAuthBindingLine,
    renderQuotaErrorInline,
    renderResetCreditControls,
    resolveAccountMeta,
    resolveApiKeyDisplayText,
    resolveApiProviderDisplayName,
    resolveLocalAccessBaseUrl,
    resolvePresentation,
    resolveQuotaErrorMeta,
    resolveSingleExportBaseName,
    resolveSubscriptionPresentation,
    resolveUsageProviderForApiKeyAccount,
    resolveVisibleQuotaItems,
    savingApiKeyNameId,
    selected,
    selectedLocalAccessAddressKind,
    setActiveTab,
    setApiKeyUsageDetailAccountId,
    setCockpitApiPanelAccountId,
    customSortOrder,
    setCustomSortOrder,
    setEditingApiKeyNameValue,
    setImportApiServiceGuideCount,
    restoreLaunchPreviewInstanceId,
    setLocalAccessDetailsExpanded,
    setLocalAccessKeyVisible,
    setLocalAccessLaunchPreviewOpen,
    setMessage,
    setShowLocalAccessHealthModal,
    setShowLocalAccessQuotaStatsModal,
    setSortBy,
    shouldOfferReauthorizeAction,
    sponsorApiProviderTemplates,
    switching,
    t,
    toggleAccountApiKeyVisible,
    visibleApiKeyAccountIds,
  } = context;

  const localCodexCurrentAccountId = useCodexAccountStore((s) => s.currentAccount?.id ?? null);
  const remoteCodexCtx = useRemotePlatformContext("codex", localCodexCurrentAccountId);
  usePlatformAccountData(accounts);
  const [accountRefreshStates, setAccountRefreshStates] = useState(
    () => new Map<string, CodexAccountRefreshState>(),
  );
  const accountRefreshInFlight = useRef(new Set<string>());
  const accountRefreshTimers = useRef(new Map<string, number>());
  const apiKeyUsageMapRef = useRef(apiKeyUsageMap);
  apiKeyUsageMapRef.current = apiKeyUsageMap;
  useEffect(() => {
    const timers = accountRefreshTimers.current;
    const inFlight = accountRefreshInFlight.current;
    return () => {
      for (const timer of timers.values()) window.clearTimeout(timer);
      timers.clear();
      inFlight.clear();
    };
  }, []);

  useEffect(() => {
    setAccountRefreshStates((previous) => {
      const next = pruneStaleCodexRefreshStates(previous, accounts, apiKeyUsageMap);
      if (next === previous) return previous;
      const timers = accountRefreshTimers.current;
      for (const accountId of previous.keys()) {
        if (!next.has(accountId)) {
          const timer = timers.get(accountId);
          if (timer !== undefined) window.clearTimeout(timer);
          timers.delete(accountId);
        }
      }
      return next;
    });
  }, [accounts, apiKeyUsageMap]);

  const handleOverviewAccountRefresh = async (
    account: (typeof accounts)[number],
    provider: Parameters<typeof refreshApiKeyUsage>[1],
  ) => {
    const accountId = account.id;
    if (accountRefreshInFlight.current.has(accountId)) return;
    accountRefreshInFlight.current.add(accountId);
    const timers = accountRefreshTimers.current;
    const timer = timers.get(accountId);
    if (timer !== undefined) window.clearTimeout(timer);
    timers.delete(accountId);
    setAccountRefreshStates((previous) => new Map(previous).set(accountId, "pending"));
    const message = await getCodexAccountRefreshFeedback(async () => {
      if (canRefreshApiKeyUsage(account, provider)) return refreshApiKeyUsage(account, provider);
      await context.store.refreshQuota(accountId);
      return { ok: true };
    }, t);
    if (!accountRefreshInFlight.current.delete(accountId)) return;
    const latestAccount =
      useCodexAccountStore.getState().accounts.find((item) => item.id === accountId) ?? account;
    const feedback: CodexAccountRefreshMessage | null =
      message?.tone === "error"
        ? {
            ...message,
            baseline: captureCodexAccountRefreshBaseline(
              latestAccount,
              apiKeyUsageMapRef.current[accountId],
            ),
          }
        : message;
    setAccountRefreshStates((previous) => {
      const next = new Map(previous);
      if (feedback) next.set(accountId, feedback);
      else next.delete(accountId);
      return next;
    });
    if (feedback?.tone === "success") {
      timers.set(accountId, window.setTimeout(() => {
        timers.delete(accountId);
        setAccountRefreshStates((previous) => {
          if (previous.get(accountId) !== feedback) return previous;
          const next = new Map(previous);
          next.delete(accountId);
          return next;
        });
      }, 5000));
    }
  };

  const renderAccountRefreshFeedback = (accountId: string) => {
    const message = accountRefreshStates.get(accountId);
    return (
      <div className="codex-account-refresh-status" role="status">
        {message && message !== "pending" && (
          <span className={`codex-account-refresh-feedback ${message.tone}`}>
            {message.tone === "success" ? <Check size={12} aria-hidden /> : <CircleAlert size={12} aria-hidden />}
            <span className="codex-account-refresh-feedback-text" title={message.text}>{message.text}</span>
          </span>
        )}
      </div>
    );
  };

  const groupNamesByAccount = useMemo(() => {
    const names = new Map<string, string[]>();
    for (const group of codexGroups) {
      const name = maskAccountText(group.name);
      for (const id of new Set(group.accountIds)) {
        const list = names.get(id) ?? [];
        list.push(name);
        names.set(id, list);
      }
    }
    return names;
  }, [codexGroups, maskAccountText]);
  const [pinPending, setPinPending] = useState<ReadonlySet<string>>(new Set());
  const accountMenuActions = (account: (typeof accounts)[number], className: string) => {
    const label = t(account.pinned ? "floatingCard.actions.unpin" : "floatingCard.actions.pin");
    const Icon = account.pinned ? PinOff : Pin;
    const names = groupNamesByAccount.get(account.id) ?? [];
    const groupLabel = t("accounts.groups.assignment") + " (" + names.length + ")";
    const groupHint = [groupLabel, ...names].join(" · ");
    return (
      <>
      <button type="button" data-quick="group-assignment" data-quick-menu className={className}
        title={groupHint} aria-label={groupHint} data-quick-label={groupLabel}
        onClick={() => setGroupAssignmentIds([account.id])}>
        <FolderPlus size={14} />
      </button>
      <button type="button" data-quick="pin-account" data-quick-menu className={className}
        title={label} aria-label={label} disabled={pinPending.has(account.id)}
        onClick={async () => {
          setPinPending((prev) => new Set(prev).add(account.id));
          try {
            await useCodexAccountStore.getState().updateAccountPinned(account.id, !account.pinned);
          } catch (error) {
            setMessage({ text: error instanceof Error ? error.message : String(error), tone: "error" });
          } finally {
            setPinPending((prev) => {
              const next = new Set(prev);
              next.delete(account.id);
              return next;
            });
          }
        }}>
        <Icon size={14} />
      </button>
      </>
    );
  };

  const [freezePending, setFreezePending] = useState<ReadonlySet<string>>(new Set());
  const freezeAction = (account: (typeof accounts)[number], className: string) => {
    const label = t(account.frozen ? "codex.freeze.unfreeze" : "codex.freeze.action");
    const title = account.frozen ? `${label} · ${t("codex.freeze.tooltip")}` : t("codex.freeze.tooltip");
    return (
      <button type="button" data-quick="freeze-account" data-quick-menu className={className}
        title={title} aria-label={label} aria-pressed={!!account.frozen}
        data-active={account.frozen || undefined} disabled={freezePending.has(account.id)}
        onClick={async () => {
          setFreezePending((prev) => new Set(prev).add(account.id));
          try {
            await useCodexAccountStore.getState().updateAccountFrozen(account.id, !account.frozen);
          } catch (error) {
            setMessage({ text: error instanceof Error ? error.message : String(error), tone: "error" });
          } finally {
            setFreezePending((prev) => {
              const next = new Set(prev);
              next.delete(account.id);
              return next;
            });
          }
        }}>
        <Snowflake size={14} />
      </button>
    );
  };

  const isQuotaRefreshPending = (
    account: (typeof accounts)[number],
    provider: Parameters<typeof refreshApiKeyUsage>[1],
  ) =>
    accountRefreshStates.get(account.id) === "pending" ||
    (canRefreshApiKeyUsage(account, provider)
      ? apiKeyUsageMap[account.id]?.loading === true
      : refreshing === account.id);

  const { classic } = useInterfaceLayout();
  const wakeupResults = useCodexAccountWakeupResults(activeTab === "overview" && overviewLayoutMode === "list");
  const renderWakeupResult = (accountId: string) => {
    const result = wakeupResults.get(accountId);
    if (!result) return null;
    const label = codexWakeupResultLabel(result, t);
    return <div className="codex-account-wakeup-result" title={`${label} · ${formatDate(result.timestamp)}`}>{label}</div>;
  };
  const orderedCardIds = useMemo(
    () => [...overviewAccounts].sort(compareAccountsBySort).map((account) => account.id),
    [overviewAccounts, compareAccountsBySort],
  );
  const { cardProps } = useCodexCardReorder({
    orderedIds: orderedCardIds,
    enabled: activeTab === "overview" && overviewLayoutMode === "grid",
    viewKey: JSON.stringify([
      context.activeGroupId, context.groupByTag,
      filteredAccounts.map((account) => account.id),
      paginatedAccounts.map((account) => [account.id, account.tags]),
    ]),
    onReorder: (ids) => {
      const next = mergeCodexCardOrder(customSortOrder, ids);
      setCustomSortOrder(next);
      writeCodexCustomSortOrder(next);
      setSortBy("custom");
      writeCodexCustomSortActive(true);
    },
  });

  const providerShortcut = (account: CodexAccount, className: string) =>
    isCodexApiKeyAccount(account) && !isCodexNewApiAccount(account) && !acpSource(account) && (
      <button type="button" data-quick="provider" className={className}
        onClick={() => openQuickSwitchProviderModal(account)} title={t("common.quickActions.provider")}>
        <ArrowLeftRight size={14} />
      </button>
    );

  const renderCompactRows = (
      items: typeof filteredAccounts,
      groupKey?: string,
    ) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="compact" pinAction={accountMenuActions(account, "codex-compact-note-btn")} current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
            mask={maskAccountText} onToggle={() => handleToggleOverviewAccount(account.id)}
            onLaunch={() => void handleSwitch(account.id)} onDelete={() => handleDelete(account.id)}
          />
        );
        const presentation = resolvePresentation(account);
        const isCurrent = overviewCurrentAccountId === account.id;
        const isSelected = selected.has(account.id);
        const isApiKeyAccount = isCodexApiKeyAccount(account);
        const serverRevokedReauth = isCodexServerRevokedReauth(account);
        const refreshTokenReusedState = isCodexRefreshTokenReusedAccount(account);
        const reauthNoticeOnly =
          !serverRevokedReauth &&
          !refreshTokenReusedState &&
          isCodexApiUsableReauthNotice(account);
        const isAgentIdentityAccount = isCodexAgentIdentityAccount(account);
        const switchOrLaunchBlockedReason =
          getCodexSwitchOrLaunchBlockedReason(account);
        const isChatCompletionsApiKey =
          isCodexChatCompletionsApiKeyAccount(account);
        const compactOfficialQuotaItems = applyWindowStatsToQuotaItems(
          account,
          presentation.quotaItems,
        ).filter((item) => item.key === "primary" || item.key === "secondary");
        const subscriptionInfo = resolveSubscriptionPresentation(account);
        const showCompactExpiry =
          !isApiKeyAccount && !isAgentIdentityAccount;
        const showSubscriptionRefreshAction =
          !isApiKeyAccount &&
          !isAgentIdentityAccount &&
          subscriptionInfo.bucket !== "access_token_only";
        const isSubscriptionRefreshPending =
          refreshingSubscriptionAccountId === account.id ||
          accountRefreshStates.get(account.id) === "pending" ||
          refreshing === account.id;
        return (
          <div
            key={groupKey ? `${groupKey}-${account.id}` : account.id}
            className={`codex-compact-row ${isCurrent ? "current" : ""} ${isSelected ? "selected" : ""}`}
          >
            <div className="codex-compact-header">
              <div className="codex-compact-select">
                <input
                  type="checkbox"
                  aria-label={maskAccountText(presentation.displayName)}
                  checked={isSelected}
                  onChange={() => handleToggleOverviewAccount(account.id)}
                />
              </div>
              <CodexOverviewAccountName className="codex-compact-email"
                account={account} displayName={presentation.displayName} mask={maskAccountText} />
              <span className={platformPlanBadgeClasses('codex', presentation.planClass || "unknown")}>
                {presentation.planLabel}
              </span>
              {!isApiKeyAccount &&
                !refreshTokenReusedState &&
                (account.requires_reauth || serverRevokedReauth) && (
                <span
                  className={`codex-status-pill ${reauthNoticeOnly ? "quota-refresh" : "quota-error"} codex-client-auth-status-pill`}
                  title={account.reauth_reason || t("codex.authError.badge", "授权异常")}
                >
                  <CircleAlert size={11} />
                  {t("codex.authError.badge", "授权异常")}
                </span>
              )}
              <CodexDeviceRestrictionBadge accountId={account.id} />
            </div>
            {isApiKeyAccount && <RelayProbeButton account={account} />}
            <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} createdAt={account.created_at} formatDate={formatDate} />
            <div className="codex-compact-quotas">
              {isApiKeyAccount ? (
                (!hideRelayQuota || apiKeyUsageMap[account.id]?.summary?.cockpit || shouldShowCodexApiKeyUsagePanel(account, hideRelayQuota)) &&
                (isOpenAIOfficialUsageAccount(account) || isMoonshotBalanceUrl(account.api_base_url)
                  ? renderApiKeyUsagePanel(account, resolveUsageProviderForApiKeyAccount(account), 'table')
                  : codexDailyUsageMetrics(resolveCodexAccountDailyUsage(account, apiKeyUsageMap[account.id]?.summary), t).map(item => (
                  <span key={`${account.id}-${item.key}`} className="codex-compact-quota" title={`${item.label} ${item.value}`}>
                    <span className="codex-compact-dot" /><span>{item.label}</span>
                    <span className="codex-compact-quota-value high">{item.value}</span>
                  </span>
                )))
              ) : !isChatCompletionsApiKey && (
                <><CodexQuotaMiniRows localized foldAdditional items={account.plan_type === 'self_serve_business_usage_based' ? [] : compactOfficialQuotaItems} account={account} t={t} /><CodexTeamQuotaHistory account={account} /></>
              )}
              {showCompactExpiry && (
                <span className="codex-compact-expiry-wrap">
                  <span
                    className={`codex-compact-expiry ${subscriptionInfo.tone}`}
                    title={subscriptionInfo.titleText}
                  >
                    {subscriptionInfo.valueText}
                  </span>
                  {showSubscriptionRefreshAction && (
                    <button
                      type="button"
                      className="codex-subscription-refresh-btn"
                      onClick={() =>
                        void handleRefreshSubscriptionInfo(account.id)
                      }
                      disabled={isSubscriptionRefreshPending}
                      title={t("common.refresh", "刷新")}
                      aria-label={t("common.refresh", "刷新")}
                    >
                      {t("common.refresh", "刷新")}
                    </button>
                  )}
                </span>
              )}
            </div>
            <div className="codex-compact-actions">
              {renderResetCreditControls(account)}
              <CodexSpeedControl scope="account" account={account} compact disabled={!!switching}
                onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
              <QuickActions variant="compact" scope={`codex.${isApiKeyAccount ? "api" : "oauth"}.compact`}
                priority={["reauthorize", "provider", "api-pool", "note", "cli"]}>
                {accountMenuActions(account, "codex-compact-note-btn")}
                {freezeAction(account, "codex-compact-note-btn")}
                {providerShortcut(account, "codex-compact-note-btn")}
                {renderAddLocalAccessAccountButton(
                  account,
                  "codex-compact-api-service-btn",
                  13,
                )}
                {isCodexAccountReauthRequired(account) && (
                  <button data-quick="reauthorize"
                    type="button"
                    className="codex-compact-note-btn codex-compact-reauthorize-btn"
                    onClick={() => openCodexAddModal("tempLogin", account)}
                    title={t("common.reauthorize", "重新授权")}
                    aria-label={t("common.reauthorize", "重新授权")}
                  >
                    <RefreshCw size={13} />
                  </button>
                )}
                {!isApiKeyAccount && (
                  <button data-quick="note"
                    className={`codex-compact-note-btn ${hasCodexAccountNoteDetails(account) ? "has-note" : ""}`}
                    onClick={() => openAccountNoteModal(account)}
                    title={
                      getCodexAccountNoteTitle(account, "") ||
                      t("codex.accountNote.emptyTitle", "填写账号备注")
                    }
                    aria-label={t("codex.accountNote.title", "账号备注")}
                  >
                    <FileText size={13} />
                  </button>
                )}
                <button type="button" data-quick="cli" className="codex-compact-note-btn"
                  onClick={() => void handleLaunchCodexCli(account)}
                  disabled={cliLaunchingAccountId === account.id || Boolean(switchOrLaunchBlockedReason)}
                  title={switchOrLaunchBlockedReason || t("common.cliQuickLaunch")} aria-label={t("common.cliQuickLaunch")}>
                  <Terminal size={14} />
                </button>
                <button type="button" data-quick="tags" className="codex-compact-note-btn"
                  onClick={() => openTagModal(account.id)} title={t("accounts.editTags")}>
                  <Tag size={14} />
                </button>
              </QuickActions>
              <button
                className={`codex-compact-switch-btn ${!isCurrent ? "success" : ""}`}
                data-guide-use={account.id} onClick={() => handleSwitch(account.id)}
                disabled={!!switching || Boolean(switchOrLaunchBlockedReason)}
                title={switchOrLaunchBlockedReason || t("codex.switch", "切换")}
              >
                {switching === account.id ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <Play size={14} />
                )}
              </button>
            </div>
          </div>
        );
      });
  
    // Cards, table rows and the two selected accounts must agree on the provider, its plan and visible usage.
    const overviewPlan = (account: CodexAccount, presentation: ReturnType<typeof resolvePresentation>, card: boolean) => {
      const isApiKeyAccount = isCodexApiKeyAccount(account);
      const isCockpitAccount = isApiKeyAccount && Boolean(apiKeyUsageMap[account.id]?.summary?.cockpit);
      const cardSkin = isCockpitAccount ? "codex-card-skin-cockpit" : isApiKeyAccount ? resolveCodexAccountCardSkin(account.api_base_url) : "";
      const apiProviderName = resolveApiProviderDisplayName(account);
      const apiKeyUsageProvider = resolveUsageProviderForApiKeyAccount(account);
      const isSponsorApiKeyAccount =
        isApiKeyAccount &&
        isSponsorModelProvider(
          apiKeyUsageProvider,
          sponsorApiProviderTemplates,
        );
      const apiKeyUsageMode = resolveApiKeyUsageMode(
        apiKeyUsageMap[account.id]?.summary,
      );
      const showApiKeyUsagePanel = isCockpitAccount || (isApiKeyAccount && !hideRelayQuota) || shouldShowCodexApiKeyUsagePanel(
        account,
        hideRelayQuota,
      );
      const isSub2ApiUsageAccount =
        showApiKeyUsagePanel &&
        (apiKeyUsageMode === "sub2api" ||
          apiKeyUsageProvider?.integrationType === "sub2api");
      const isTokenPlanUsageAccount =
        showApiKeyUsagePanel && apiKeyUsageMode === "token_plan";
      const isQuotaAwareApiKeyAccount =
        showApiKeyUsagePanel &&
        !isSponsorApiKeyAccount &&
        (apiKeyUsageMode !== null ||
          isDeepSeekAccount(account) ||
          apiKeyUsageProvider?.integrationType === "new_api" ||
          apiKeyUsageProvider?.integrationType === "sub2api");
      const officialApi = isCodexOfficialApiAccount(account);
      const { className: displayPlanClass, label: displayPlanLabel } = getCodexOverviewPlanBadge(
        presentation, {
          isCockpitAccount, officialApi, isSponsorApiKeyAccount, isQuotaAwareApiKeyAccount,
          providerName: isSponsorApiKeyAccount && (!card || cardSkin !== "codex-card-skin-apikey-fun") ? apiProviderName : undefined,
        },
      );
      return {
        isApiKeyAccount, isCockpitAccount, cardSkin, apiProviderName, apiKeyUsageProvider,
        showApiKeyUsagePanel, isSub2ApiUsageAccount, isTokenPlanUsageAccount, isQuotaAwareApiKeyAccount,
        isSponsorApiKeyAccount, officialApi, displayPlanClass, displayPlanLabel,
      };
    };

    const presentForComparison = (account: CodexAccount) => {
      const info = resolvePresentation(account);
      const plan = overviewPlan(account, info, true);
      if (!plan.isApiKeyAccount) return info;
      const visible = plan.showApiKeyUsagePanel || (isCodexNewApiAccount(account) && !hideRelayQuota);
      const quotaItems = !visible ? [] : isCodexNewApiAccount(account)
        ? info.quotaItems : workspaceProviderQuota(apiKeyUsageMap[account.id]?.summary, t);
      return { ...info, planLabel: plan.displayPlanLabel, planClass: plan.displayPlanClass, quotaItems };
    };

    const renderGridCards = (items: typeof filteredAccounts, groupKey?: string) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="grid" pinAction={accountMenuActions(account, "card-action-btn")} current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
            mask={maskAccountText} onToggle={() => handleToggleOverviewAccount(account.id)}
            onLaunch={() => void handleSwitch(account.id)} onDelete={() => handleDelete(account.id)}
            drag={cardProps(account.id, items.map(item => item.id))}
          />
        );
        const presentation = resolvePresentation(account);
        const meta = resolveAccountMeta(account);
        const isCurrent = overviewCurrentAccountId === account.id;
        const {
          isApiKeyAccount, isCockpitAccount, cardSkin, apiProviderName, apiKeyUsageProvider,
          showApiKeyUsagePanel, isSub2ApiUsageAccount, isTokenPlanUsageAccount, isQuotaAwareApiKeyAccount,
          isSponsorApiKeyAccount, officialApi, displayPlanClass, displayPlanLabel,
        } = overviewPlan(account, presentation, true);
        const serverRevokedReauth = isCodexServerRevokedReauth(account);
        const refreshTokenReusedState = isCodexRefreshTokenReusedAccount(account);
        const switchOrLaunchBlockedReason =
          getCodexSwitchOrLaunchBlockedReason(account);
        const isPendingOAuthAccount = isPendingOAuthCodexAccount(account);
        const isNewApiAccount = isCodexNewApiAccount(account);
        const isEditingApiKeyName =
          isApiKeyAccount && editingApiKeyNameId === account.id;
        const isSavingApiKeyName = savingApiKeyNameId === account.id;
        const isSelected = selected.has(account.id);
        const quotaItems = applyWindowStatsToQuotaItems(
          account,
          resolveVisibleQuotaItems(
            presentation,
            isApiKeyAccount,
            isNewApiAccount,
          ),
        );
        const reauthErrorMeta = resolveQuotaErrorMeta(
          !refreshTokenReusedState && account.requires_reauth && account.reauth_reason
            ? {
                message: account.reauth_reason,
                timestamp: account.token_updated_at || account.last_used,
              }
            : undefined,
        );
        const quotaErrorMeta = resolveQuotaErrorMeta(
          refreshTokenReusedState ? undefined : account.quota_error,
        );
        const accountIssueMeta = reauthErrorMeta.rawMessage
          ? reauthErrorMeta
          : quotaErrorMeta;
        const hasQuotaError = Boolean(accountIssueMeta.rawMessage);
        const isRefreshTokenNotice = isCodexRefreshTokenNoticeOnly(account);
        const isClientReauthNotice =
          !serverRevokedReauth &&
          !refreshTokenReusedState &&
          isCodexApiUsableReauthNotice(account);
        const isQuotaRefreshNotice =
          isClientReauthNotice ||
          (!reauthErrorMeta.rawMessage &&
            quotaErrorMeta.isRefreshRequestFailure &&
            !quotaErrorMeta.statusCode &&
            !quotaErrorMeta.errorCode);
        const accountIssueDisplayText = isRefreshTokenNotice
          ? t(
              "codex.quotaError.authRefreshDeferred",
              "refresh_token 已失效；当前 access_token 仍可用于 API 服务，但不能切换到官方客户端，请重新授权后再切号。",
            )
          : accountIssueMeta.displayText;
        const accountIssueBadge = isRefreshTokenNotice
          ? t("codex.authError.badge", "授权异常")
          : isQuotaRefreshNotice
            ? t("codex.quotaError.refreshFailedBadge", "刷新失败")
            : reauthErrorMeta.rawMessage
              ? t("codex.authError.badge", "授权异常")
              : accountIssueMeta.statusCode ||
                t("codex.quotaError.badge", "配额异常");
        const showReauthorizeAction =
          !isApiKeyAccount &&
          !isRefreshTokenNotice &&
          (isPendingOAuthAccount ||
            isCodexAccountReauthRequired(account) ||
            (hasQuotaError && shouldOfferReauthorizeAction(accountIssueMeta)));
        const accountId = meta.chatgptAccountId && meta.chatgptAccountId !== t("common.none")
          ? maskAccountText(meta.chatgptAccountId) : null;
        const userId = meta.userId && meta.userId !== t("common.none") ? maskAccountText(meta.userId) : null;
        const apiProviderLine = `${t("codex.api.provider.label", "供应商")}：${apiProviderName}`;
        const apiBaseUrlText = resolveAccountUsageBaseUrl(account) || "-";
        const apiBaseUrlLine = `${t("codex.api.baseUrl", "Base URL")}：${apiBaseUrlText}`;
        const shouldRenderQuotaSection =
          showApiKeyUsagePanel ||
          !isApiKeyAccount ||
          (isNewApiAccount && !hideRelayQuota);
        const accountTags = (account.tags || [])
          .map((tag) => tag.trim())
          .filter(Boolean);
        const isInLocalAccess = chatGptPlanSourceMemberIds(account.id, planOverview.accounts, localAccessAccountIdSet, accounts).length > 0;
        const canAddToLocalAccess = canDirectlyAddLocalAccessAccount(account);
        const subscriptionInfo = resolveSubscriptionPresentation(account);
        const confirmedSubscription = subscriptionInfo.tone === "active" || subscriptionInfo.tone === "warning";
        const isAccessTokenOnlySubscription =
          subscriptionInfo.bucket === "access_token_only";
        const showSubscriptionRefreshAction =
          !isApiKeyAccount &&
          !isPendingOAuthAccount &&
          subscriptionInfo.bucket !== "access_token_only";
        const isSubscriptionRefreshPending =
          refreshingSubscriptionAccountId === account.id ||
          accountRefreshStates.get(account.id) === "pending" ||
          refreshing === account.id;
        const quotaRefreshPending = isQuotaRefreshPending(account, apiKeyUsageProvider);
        const planBadge = (
          <span className={platformPlanBadgeClasses("codex", displayPlanClass)}
            title={officialApi ? t("codex.officialApi.hint") : displayPlanLabel}>
            {displayPlanLabel}
          </span>
        );
        const editActions = (
          <>
            {isNewApiAccount && (
              <button data-quick="panel"
                className="card-action-btn"
                onClick={() => setCockpitApiPanelAccountId(account.id)}
                title={t("codex.cockpitApi.servicePanel", "服务面板")}
              >
                <Database size={14} />
              </button>
            )}
            <button data-quick="tags"
              className="card-action-btn"
              onClick={() => openTagModal(account.id)}
              title={t("accounts.editTags", "编辑标签")}
            >
              <Tag size={14} />
            </button>
            {isApiKeyAccount && !isNewApiAccount && (
              <button data-quick="edit"
                className="card-action-btn"
                onClick={() => openApiKeyCredentialsModal(account)}
                title={t("instances.actions.edit", "编辑")}
              >
                <Pencil size={14} />
              </button>
            )}
          </>
        );
        const fileActions = (
          <>
            <button data-quick="export"
              className="card-action-btn export-btn"
              onClick={() =>
                handleExportByIds(
                  [account.id],
                  resolveSingleExportBaseName(account),
                )
              }
              title={t("common.shared.export.title", "导出")}
            >
              <Upload size={14} />
            </button>
            <button data-quick="delete" data-quick-menu
              className="card-action-btn danger"
              onClick={() => handleDelete(account.id)}
              title={t("common.recycleBin.move")}
            >
              <Trash2 size={14} />
            </button>
          </>
        );
        const switchAction = (
          <button
            className={`card-action-btn ${!isCurrent ? "success" : ""}`}
            data-guide-use={account.id} onClick={() => handleSwitch(account.id)}
            disabled={!!switching || Boolean(switchOrLaunchBlockedReason)}
            title={
              switchOrLaunchBlockedReason || t("codex.switch", "切换")
            }
          >
            {switching === account.id ? (
              <RefreshCw size={14} className="loading-spinner" />
            ) : (
              <Play size={14} />
            )}
            {!classic && <span className="workspace-truncate">{t("codex.switch")}</span>}
          </button>
        );
        const cliAction = (
          <button data-quick="cli" data-quick-label={t("common.cliQuickLaunch")}
            className="card-action-btn"
            onClick={() => void handleLaunchCodexCli(account)}
            disabled={
              cliLaunchingAccountId === account.id ||
              Boolean(switchOrLaunchBlockedReason)
            }
            title={
              switchOrLaunchBlockedReason ||
              t("common.cliQuickLaunch", "CLI 快速启动")
            }
          >
            {cliLaunchingAccountId === account.id ? (
              <RefreshCw size={14} className="loading-spinner" />
            ) : (
              <Terminal size={14} />
            )}
          </button>
        );
        const refreshAction = !isPendingOAuthAccount &&
            (!isApiKeyAccount ||
              (isNewApiAccount && !hideRelayQuota) ||
              canRefreshApiKeyUsage(account, apiKeyUsageProvider)) && (
              <button data-quick="refresh"
                className="card-action-btn"
                onClick={() => void handleOverviewAccountRefresh(account, apiKeyUsageProvider)}
                disabled={quotaRefreshPending}
                title={t("common.shared.refreshQuota", "刷新配额")}
              >
                <RotateCw
                  size={14}
                  className={quotaRefreshPending ? "loading-spinner" : ""}
                />
              </button>
            );
        return (
          <AccountCard
            key={groupKey ? `${groupKey}-${account.id}` : account.id}
            className={`codex-account-card ${classic ? "codex-classic-card" : "codex-overview-card"} ${isCurrent ? "current" : ""} ${isSelected ? "selected" : ""} ${isPendingOAuthAccount ? "pending-auth" : ""} ${isNewApiAccount ? "new-api-exclusive" : ""} ${isQuotaAwareApiKeyAccount ? "api-key-usage-account" : ""} ${isSponsorApiKeyAccount ? "sponsor-api-account" : ""} ${cardSkin}`}
            {...cardProps(account.id, items.map((item) => item.id))}
          >
            <div className="card-top">
              <div className="card-select">
                <input
                  type="checkbox"
                  aria-label={maskAccountText(presentation.displayName)}
                  checked={isSelected}
                  onChange={() => handleToggleOverviewAccount(account.id)}
                />
              </div>
              {isEditingApiKeyName ? (
                <input
                  className="account-email inline-name-editor"
                  value={editingApiKeyNameValue}
                  onChange={(event) =>
                    setEditingApiKeyNameValue(event.target.value)
                  }
                  onBlur={() => void handleSubmitInlineRename(account)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      void handleSubmitInlineRename(account);
                    } else if (event.key === "Escape") {
                      event.preventDefault();
                      inlineRenameDiscardRef.current = true;
                      clearInlineRename();
                    }
                  }}
                  disabled={isSavingApiKeyName}
                  autoFocus
                />
              ) : (
                <CodexOverviewAccountName
                  className={`account-email ${isApiKeyAccount ? "editable" : ""}`}
                  account={account} displayName={presentation.displayName} mask={maskAccountText}
                  onDoubleClick={() => handleAccountNameDoubleClick(account)}
                />
              )}
              {isCurrent && (
                <span className="current-tag">{t("codex.current", "当前")}</span>
              )}
              <CodexDeviceRestrictionBadge accountId={account.id} />
              {hasQuotaError && (
                <span
                  className={`codex-status-pill ${isQuotaRefreshNotice ? "quota-refresh" : "quota-error"}`}
                  title={accountIssueDisplayText}
                >
                  {isQuotaRefreshNotice ? (
                    <Info size={12} />
                  ) : (
                    <CircleAlert size={12} />
                  )}
                  {accountIssueBadge}
                </span>
              )}
              {planBadge}
            </div>
            {isApiKeyAccount && <RelayProbeButton account={account} />}
            <RemoteEnvironmentUsageBadges
              badges={remoteCodexCtx.getUsageBadges(account.id)}
              isRemoteMode={remoteCodexCtx.isRemote}
              isBound={remoteCodexCtx.isAccountBoundToActiveEnv(account.id)}
              onToggleBind={() => void remoteCodexCtx.toggleAccountBinding(account.id)}
            />
            <CodexCardHeading
              account={account} name={presentation.displayName} plan={planBadge}
              summary={isApiKeyAccount ? apiProviderName : meta.accountContextText}
              apiKey={isApiKeyAccount} mask={maskAccountText} tags={accountTags.map(maskAccountText)}
              member={isInLocalAccess} canJoin={canAddToLocalAccess} busyAccountId={addingLocalAccessAccountId}
              join={() => void handleAddLocalAccessAccount(account.id)}
              remove={() => void handleRemoveLocalAccessAccount(account.id)}
              hasNote={hasCodexAccountNoteDetails(account)} editNote={() => openAccountNoteModal(account)}
              reset={renderResetCreditControls(account, classic ? 'controls' : 'card')}
              classic={classic} note={classic && !isApiKeyAccount && renderAccountNoteButton(account)}
            >
              {!isApiKeyAccount && !classic && (
                <div className="codex-card-login">
                  <span>{meta.signedInWithText}</span>
                  {accountId && <span>{t("codex.card.accountId")} <bdi>{accountId}</bdi></span>}
                  {userId && <span>{t("common.shared.columns.userId")} <bdi>{userId}</bdi></span>}
                </div>
              )}
              <CodexAccountProxyCard account={account} placement="summary" />
              {renderResetCreditControls(account, 'expiry')}
              {classic && !isApiKeyAccount && (
                <div className="account-sub-line">
                  <span className="codex-login-subline" title={[meta.signedInWithText, accountId, userId].filter(Boolean).join(' · ')}>
                    {meta.signedInWithText}{(accountId || userId) && <> | {t('common.shared.columns.userId')} <bdi>{accountId || userId}</bdi></>}
                  </span>
                </div>
              )}
              {isApiKeyAccount && (
                <>
                  <div className="account-sub-line">
                    {renderApiKeyRevealLine(account)}
                  </div>
                  {renderOAuthBindingLine(account)}
                  <div className="account-sub-line codex-provider-inline-line">
                    <span
                      className="codex-login-subline codex-provider-inline-text"
                      title={apiProviderLine}
                    >
                      {apiProviderLine}
                    </span>
                    {!isNewApiAccount && (
                      <button
                        type="button"
                        className="codex-provider-inline-switch"
                        onClick={() => openQuickSwitchProviderModal(account)}
                        title={t("codex.quickSwitch.action", "快速切换供应商")}
                      >
                        {t("codex.quickSwitch.inlineAction", "切换")}
                      </button>
                    )}
                  </div>
                  <div className="account-sub-line codex-provider-inline-line">
                    <span
                      className="codex-login-subline codex-provider-inline-text"
                      title={apiBaseUrlLine}
                    >
                      {apiBaseUrlLine}
                    </span>
                    {(isCockpitAccount || isSub2ApiUsageAccount || isTokenPlanUsageAccount || isOpenAIOfficialUsageAccount(account)) && (
                      <button
                        type="button"
                        className="codex-provider-inline-switch"
                        onClick={() => setApiKeyUsageDetailAccountId(account.id)}
                        title={t(
                          "codex.modelProviders.usage.detailTitle",
                          "服务面板",
                        )}
                      >
                        {t("common.detail", "详情")}
                      </button>
                    )}
                  </div>
                </>
              )}
            </CodexCardHeading>
            {shouldRenderQuotaSection && (
              <div className="codex-quota-section">
                {showApiKeyUsagePanel ? (
                  renderApiKeyUsagePanel(account, apiKeyUsageProvider, "card", applyWindowStatsToQuotaItems)
                ) : (
                  <>
                    {!isPendingOAuthAccount &&
                      hasQuotaError &&
                      renderQuotaErrorInline({
                        accountName: presentation.displayName,
                        accountContext: {
                          id: account.id,
                          timestamp: isRefreshTokenNotice ? account.token_updated_at : account.quota_error?.timestamp,
                        },
                        displayText: accountIssueDisplayText,
                        rawMessage: accountIssueMeta.rawMessage,
                        isVerbose: accountIssueMeta.isVerbose,
                        detailSummary: isRefreshTokenNotice
                          ? accountIssueDisplayText
                          : undefined,
                        detailReauthorizeAccountId:
                          isRefreshTokenNotice || showReauthorizeAction
                            ? account.id
                            : undefined,
                        isRefreshNotice: isQuotaRefreshNotice,
                        showReauthorize: showReauthorizeAction,
                        onReauthorize: () =>
                          openCodexAddModal("tempLogin", account),
                      })}
                    <CodexQuotaMiniRows card classic={classic} localized={!classic} foldAdditional={!classic}
                      items={account.plan_type === 'self_serve_business_usage_based' ? [] : quotaItems} account={account} t={t} />
                    <CodexTeamQuotaHistory account={account} />
                    {quotaItems.length === 0 && !getCodexSkydiveUsage(account) && (
                      <div className="quota-empty">
                        {t("common.shared.quota.noData", "暂无配额数据")}
                      </div>
                    )}
                    {isPendingOAuthAccount && (
                      <div className="codex-card-action-inline">
                        <button
                          className="btn btn-sm btn-outline"
                          onClick={() => openCodexAddModal("oauth", account)}
                          title={t("common.shared.addModal.oauth", "OAuth 授权")}
                        >
                          {t("common.shared.addModal.oauth", "OAuth 授权")}
                        </button>
                      </div>
                    )}
                  </>
                )}
              </div>
            )}
            {!isApiKeyAccount && (
              <div
                className={`codex-subscription-footer ${subscriptionInfo.tone}`}
                title={subscriptionInfo.titleText}
              >
                <div className="codex-subscription-footer-main">
                  <Calendar size={14} />
                  {classic && confirmedSubscription && !isAccessTokenOnlySubscription && <span>{t("codex.subscription.label")}</span>}
                  <strong title={subscriptionInfo.titleText}>
                    {!classic && confirmedSubscription && !isAccessTokenOnlySubscription
                      ? t("codex.card.subscription", { time: subscriptionInfo.valueText })
                      : subscriptionInfo.valueText}
                  </strong>
                </div>
                {(subscriptionInfo.timestampMs != null ||
                  showSubscriptionRefreshAction) && (
                  <div className="codex-subscription-footer-side">
                    {subscriptionInfo.timestampMs != null && (
                      <span className="codex-subscription-footer-date" title={subscriptionInfo.titleText}>
                        {!classic && confirmedSubscription
                          ? t("codex.card.expiry", { date: formatCodexResetTimeAbsolute(subscriptionInfo.timestampMs / 1000) })
                          : subscriptionInfo.detailText}
                      </span>
                    )}
                    {showSubscriptionRefreshAction && (
                      <button
                        type="button"
                        className="codex-subscription-refresh-btn"
                        onClick={() =>
                          void handleRefreshSubscriptionInfo(account.id)
                        }
                        disabled={isSubscriptionRefreshPending}
                        title={t("codex.subscription.refresh")}
                        aria-label={t("codex.subscription.refresh")}
                      >
                        {classic ? t("common.refresh") : <RefreshCw size={14} className={isSubscriptionRefreshPending ? "loading-spinner" : ""} />}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}
            <div className="codex-card-bottom">
              <CodexAccountProxyCard account={account} placement="detailed" />
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at}
                createdAt={account.created_at} formatDate={formatDate}
                switchLabel={!classic && account.last_switched_at ? t("codex.card.lastSwitch", {
                  time: formatDate(account.last_switched_at, "month-day"),
                }) : undefined} />
              <CodexSpeedControl scope="account" account={account} disabled={!!switching}
                onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
              {renderAccountRefreshFeedback(account.id)}
              <div className="card-footer">
                <div className="card-actions">
                  {classic ? <>
                    {cliAction}
                    {editActions}
                    {!isApiKeyAccount && (
                      <button type="button" className={`card-action-btn ${hasCodexAccountNoteDetails(account) ? "active" : ""}`}
                        onClick={() => openAccountNoteModal(account)}
                        title={getCodexAccountNoteTitle(account, "") || t("codex.accountNote.emptyTitle")}
                        aria-label={t("codex.accountNote.title")}>
                        <FileText size={14} />
                      </button>
                    )}
                    {switchAction}
                    {refreshAction}
                    <QuickActions variant="card" scope={`codex.${isApiKeyAccount ? "api" : "oauth"}.classic`}>
                      {accountMenuActions(account, "card-action-btn")}
                      {freezeAction(account, "card-action-btn")}
                      {fileActions}
                    </QuickActions>
                  </> : <>
                    {switchAction}
                    <QuickActions variant="card" scope={`codex.${isApiKeyAccount ? "api" : "oauth"}.card`} priority={["provider", "cli", "refresh", "edit", "panel"]}>
                      {accountMenuActions(account, "card-action-btn")}
                      {freezeAction(account, "card-action-btn")}
                      {cliAction}
                      {refreshAction}
                      {providerShortcut(account, "card-action-btn")}
                      {editActions}
                      {fileActions}
                    </QuickActions>
                  </>}
                </div>
              </div>
            </div>
          </AccountCard>
        );
      });
  
    const renderServiceEntry = (active: boolean) => {
      if (!localAccessEntryVisible) {
        return null;
      }
  
      const serviceCard = overviewLayoutMode === 'grid';
      const modernServiceCard = serviceCard && !classic;
      const showLocalAccessDetails = serviceCard || localAccessDetailsExpanded;
      const baseUrl = resolveLocalAccessBaseUrl();
      const address = modernServiceCard && baseUrl?.match(/^(https?:\/\/(?:\[[^\]]+\]|[^/:]+))((?::\d+)?\/.*)$/i);
      const showUnboundLabel = modernServiceCard && !boundLocalAccessOAuthAccount;
      const apiKeyDisplay = !localAccessCollection
        ? CODEX_LOCAL_ACCESS_FALLBACK_API_KEY_MASK
        : localAccessKeyVisible
          ? localAccessCollection.apiKey
          : `${localAccessCollection.apiKey.slice(0, 10)}••••••••••••`;
      const localAccessOAuthBindingLabel = t(
        "codex.api.oauthBinding.label",
        "OAuth 绑定",
      );
      const localAccessOAuthBindingValue = boundLocalAccessOAuthAccount
        ? maskAccountText(
            boundLocalAccessOAuthAccount.account_name ||
              boundLocalAccessOAuthAccount.email ||
              boundLocalAccessOAuthAccount.id,
          )
        : t("codex.api.oauthBinding.unbound", "未绑定");
      const localAccessOAuthBindingLine = `${localAccessOAuthBindingLabel}：${localAccessOAuthBindingValue}`;
      const localAccessBoundOAuthNeedsReauth = !modernServiceCard && Boolean(
        boundLocalAccessOAuthAccount?.requires_reauth,
      );
      const localAccessBoundOAuthIssueText =
        boundLocalAccessOAuthAccount?.reauth_reason?.trim() ||
        t(
          "codex.switchAuth.reauthorizeDescription",
          "当前登录凭据无法自动更新，请重新授权后继续使用。",
        );
      const quotaReserveStatus = localAccessState?.quotaReserveStatus ?? null;
      const quotaReserveWarningLine =
        quotaReserveStatus?.warning &&
        quotaReserveStatus.effectiveWindow &&
        quotaReserveStatus.effectiveRemainingPercent != null &&
        quotaReserveStatus.effectiveReservePercent != null
          ? `${
              quotaReserveStatus.effectiveWindow === "weekly"
                ? t(
                    "codex.localAccess.oauthBinding.quotaReserveWeeklyLabel",
                    "周保留",
                  )
                : t(
                    "codex.localAccess.oauthBinding.quotaReserveHourlyLabel",
                    "5 小时保留",
                  )
            }：${Number(quotaReserveStatus.effectiveRemainingPercent.toFixed(2))}% / ${quotaReserveStatus.effectiveReservePercent}%`
          : null;
      const quotaState = !quotaReserveStatus ? null
        : quotaReserveStatus.awaitingConfirmation ? t("codex.localAccess.oauthBinding.quotaWaiting")
        : !quotaReserveStatus.snapshotFresh ? t("codex.localAccess.oauthBinding.quotaStale")
        : quotaReserveStatus.blocked ? t("codex.localAccess.oauthBinding.quotaProtected") : null;
      const quotaInFlight = quotaReserveStatus && (localAccessCollection?.gatewayMode ?? "native") === "native"
        ? t("codex.localAccess.oauthBinding.quotaInFlight", { count: quotaReserveStatus.inFlight ?? 0 }) : null;
      const quotaSummary = modernServiceCard ? quotaState || quotaInFlight : null;
      const quotaRuntimeLine = quotaReserveStatus ? [
        (!modernServiceCard || quotaState) && quotaInFlight,
        quotaReserveStatus.strict
          ? `${t("codex.localAccess.oauthBinding.safetyMargin")} ${quotaReserveStatus.safetyMarginPercent} ${t("codex.localAccess.oauthBinding.safetyMarginUnit")}` : null,
        !modernServiceCard && quotaState,
        quotaReserveStatus.snapshotUpdatedAt
          ? t("codex.localAccess.oauthBinding.quotaUpdated", { time: new Date(quotaReserveStatus.snapshotUpdatedAt * 1000).toLocaleTimeString() }) : null,
      ].filter(Boolean).join(" · ") : null;
      const quotaWarning = quotaReserveWarningLine && (
        <span className={`codex-local-access-quota-reserve-warning ${quotaReserveStatus?.blocked ? "is-blocked" : "is-near"}`}
          title={t("codex.localAccess.oauthBinding.quotaReserveDesc")}>
          <CircleAlert size={13} />
          <span>{quotaReserveWarningLine}</span>
        </span>
      );
      const serviceName = t("codex.localAccess.title");
      const serviceProxy = apiServiceProxyAccount(serviceName);
      const hasQuota = localAccessQuotaPreviewItems.length > 0 || localAccessQuotaPoolSummary.platforms.length > 0;
      const dismissImport = () => setImportApiServiceGuideCount(null);
      return (
        <CodexServiceBar
          card={serviceCard} classic={classic} active={active}
          guided={localAccessVisibilityReady && !batchImportOpen && !externalImportProgress.visible}
          state={localAccessState} failed={localAccessStatusFailed} retry={reloadLocalAccessState}
          current={localAccessLaunchCurrent} expanded={showLocalAccessDetails} expand={setLocalAccessDetailsExpanded}
          busy={localAccessBusy} starting={localAccessStarting}
          cliBusy={cliLaunchingAccountId === CODEX_API_SERVICE_BIND_ID}
          summary={localAccessAccountPoolHealthSummary} members={localAccessPoolMembers} mask={maskAccountText}
          imported={importApiServiceGuideCount} dismissImport={dismissImport}
          launch={() => {
            dismissImport();
            restoreLaunchPreviewInstanceId(CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY);
            setLocalAccessLaunchPreviewOpen(true);
          }}
          cli={() => void handleLaunchLocalAccessCli()} toggle={handleQuickToggleLocalAccessEnabled}
          manage={openCodexApiServicePage} add={openLocalAccessMemberPicker}
          refresh={() => void handleQuickRefreshLocalAccessQuota()} panel={openLocalAccessPanel}
          diagnostics={() => setShowLocalAccessHealthModal(true)}
          gateways={instanceGatewaySummary}
          openGateways={openInstanceGateways} hide={handleHideLocalAccessEntry}
        >
          <div className="codex-shelf-details">
            <section className="codex-shelf-connection">
              <h3>{t('workspaceUi.serviceConnection')}</h3>
              <div className="codex-local-access-meta">
                <div className="codex-local-access-row">
                  <div className="codex-local-access-label codex-local-access-address-select">
                    <SingleSelectDropdown
                      value={selectedLocalAccessAddressKind}
                      options={localAccessAddressOptions}
                      onChange={handleLocalAccessAddressKindChange}
                      menuClassName="codex-local-access-address-menu"
                      menuWidth={92}
                      menuMaxHeight={120}
                      disabled={localAccessAddressOptions.length < 2}
                      ariaLabel={t("codex.localAccess.addressKind", "地址类型")}
                    />
                  </div>
                  <code className="codex-local-access-code" title={baseUrl}>
                    {address ? <><span className="workspace-truncate">{address[1]}</span><span>{address[2]}</span></> : baseUrl || "-"}
                  </code>
                  <div className="codex-local-access-row-actions">
                    <button
                      type="button"
                      className="folder-icon-btn"
                      onClick={() =>
                        void handleCopyLocalAccessValue("baseUrl", baseUrl)
                      }
                      title={t("common.copy", "复制")}
                      disabled={!baseUrl}
                    >
                      {localAccessCopiedField === "baseUrl" ? (
                        <Check size={14} />
                      ) : (
                        <Copy size={14} />
                      )}
                    </button>
                  </div>
                </div>
                <div className="codex-local-access-row">
                  <span className="codex-local-access-label">
                    {t("codex.localAccess.apiKey", "密钥")}
                  </span>
                  <code
                    className="codex-local-access-code"
                    title={localAccessKeyVisible ? localAccessCollection?.apiKey : undefined}
                  >
                    {apiKeyDisplay}
                  </code>
                  <div className="codex-local-access-row-actions">
                    <button
                      type="button"
                      className="folder-icon-btn"
                      onClick={() =>
                        setLocalAccessKeyVisible((current) => !current)
                      }
                      title={
                        localAccessKeyVisible
                          ? t("codex.localAccess.hideKey", "隐藏密钥")
                          : t("codex.localAccess.showKey", "显示密钥")
                      }
                      disabled={!localAccessCollection}
                    >
                      {localAccessKeyVisible ? (
                        <EyeOff size={14} />
                      ) : (
                        <Eye size={14} />
                      )}
                    </button>
                    <button
                      type="button"
                      className="folder-icon-btn"
                      onClick={() =>
                        void handleCopyLocalAccessValue(
                          "apiKey",
                          localAccessCollection?.apiKey || "",
                        )
                      }
                      title={t("common.copy", "复制")}
                      disabled={!localAccessCollection}
                    >
                      {localAccessCopiedField === "apiKey" ? (
                        <Check size={14} />
                      ) : (
                        <Copy size={14} />
                      )}
                    </button>
                  </div>
                </div>
                <div className="account-sub-line codex-provider-inline-line codex-oauth-binding-line codex-local-access-oauth-line"
                  data-bound={modernServiceCard && boundLocalAccessOAuthAccount ? true : undefined}>
                  {showUnboundLabel && (
                    <span className="codex-local-access-label workspace-truncate" title={localAccessOAuthBindingLabel}>
                      {localAccessOAuthBindingLabel}
                    </span>
                  )}
                  <div className="codex-shelf-binding">
                    <span className="codex-login-subline workspace-truncate" title={localAccessOAuthBindingLine}>
                      {showUnboundLabel ? localAccessOAuthBindingValue : localAccessOAuthBindingLine}
                    </span>
                    {boundLocalAccessOAuthAccount && <CodexAccountPlanBadge account={boundLocalAccessOAuthAccount} />}
                  </div>
                  {localAccessBoundOAuthNeedsReauth && (
                    <span
                      className="codex-status-pill quota-error"
                      title={localAccessBoundOAuthIssueText}
                    >
                      <CircleAlert size={12} />
                      {t("codex.authError.badge", "授权异常")}
                    </span>
                  )}
                  {localAccessBoundOAuthNeedsReauth &&
                    boundLocalAccessOAuthAccount && (
                      <button
                        type="button"
                        className="codex-provider-inline-switch codex-oauth-binding-action"
                        onClick={() =>
                          openCodexAddModal(
                            "oauth",
                            boundLocalAccessOAuthAccount,
                          )
                        }
                        title={t("common.reauthorize", "重新授权")}
                        disabled={localAccessBusy}
                      >
                        <RefreshCw size={11} />
                        {t("common.reauthorize", "重新授权")}
                      </button>
                    )}
                  <button
                    type="button"
                    className="codex-provider-inline-switch codex-oauth-binding-action"
                    onClick={() => openLocalAccessOAuthBindingModal()}
                    title={t("codex.api.oauthBinding.action", "绑定 OAuth")}
                    disabled={localAccessBusy}
                  >
                    <Link2 size={11} />
                    {t("codex.api.oauthBinding.actionShort", "绑定")}
                  </button>
                </div>
                {modernServiceCard && quotaRuntimeLine && (quotaSummary || quotaWarning) ? (
                  <details className="codex-service-runtime">
                    <summary>
                      {quotaWarning}
                      {quotaSummary}
                      <span className="codex-service-runtime-toggle">{t("common.detail")}<ChevronRight size={13} /></span>
                    </summary>
                    <div>{quotaRuntimeLine}</div>
                  </details>
                ) : (
                  <>
                    {(quotaSummary || quotaRuntimeLine) && (
                      <div className="codex-local-access-quota-runtime">{quotaSummary || quotaRuntimeLine}</div>
                    )}
                    {quotaWarning}
                  </>
                )}
              </div>
  
              {!serviceCard && <span className="codex-shelf-scope">{t("codex.localAccess.footerHint", { scope: localAccessScopeLabel })}</span>}
            </section>
            <section className="codex-shelf-pool">
              <h3>{localAccessQuotaPoolLabels.title}</h3>
              {hasQuota && (
                <div
                  className="codex-local-access-pool-row"
                  aria-label={localAccessQuotaPoolLabels.title}
                >
                  {localAccessQuotaPreviewItems.map((item) => {
                    const readings = item.windows.map((window) => (
                      <span key={window.key}>
                        {formatCodexQuotaPoolWindowLabel(window.label, localAccessQuotaPoolLabels.weekly)}{" "}
                        {formatCodexQuotaPoolPercent(window.percentage)}
                      </span>
                    ));
                    return (
                      <div key={item.key} className="codex-local-access-pool-pill">
                        <strong>
                          {serviceCard && <CodexIcon size={15} />}
                          {formatCodexQuotaPoolPlanLabel(item, t('chatgptPlan.officialFlow.badge'), { pending: t('chatgptPlan.officialFlow.bindingChecking'), invalid: t('chatgptPlan.officialFlow.bindingInvalid') })} ({item.count})
                        </strong>
                        {serviceCard && item.count > 1 && readings.length > 0 ? (
                          <span className="codex-service-quota-sum">
                            <span>{t("codex.sessionUsage.summary.total")}</span>
                            {readings}
                          </span>
                        ) : readings}
                      </div>
                    );
                  })}
                  {localAccessQuotaPoolSummary.platforms.map(pool => (
                    <CodexAcpPoolQuota key={pool.platform} pool={pool} open={() => setShowLocalAccessQuotaStatsModal(true)} />
                  ))}
                  {localAccessQuotaHiddenCount > 0 && (
                    <button
                      type="button"
                      className="codex-local-access-pool-more"
                      onClick={() => setShowLocalAccessQuotaStatsModal(true)}
                      title={t(
                        "codex.localAccess.quotaPool.viewFull",
                        "查看完整统计",
                      )}
                      aria-label={t(
                        "codex.localAccess.quotaPool.viewFull",
                        "查看完整统计",
                      )}
                    >
                      +{localAccessQuotaHiddenCount}
                    </button>
                  )}
                </div>
              )}
  
              {localAccessCollection && localAccessAccountPoolHealthSummary.total === 0 && (
                <CodexServiceEmptyMembers onManage={serviceCard ? undefined : openLocalAccessMemberPicker} disabled={localAccessBusy} />
              )}
              {!hasQuota && localAccessAccountPoolHealthSummary.total > 0 && (
                <span className="codex-shelf-scope">{t('codex.localAccess.quotaPool.empty')}</span>
              )}
              {!serviceCard && localAccessAccountPoolHealthSummary.total > 0 && (
                <button type="button" className="workspace-plain-btn" onClick={() => setShowLocalAccessHealthModal(true)}
                  title={formatAccountPoolHealthDetail(t, localAccessAccountPoolHealthSummary)}>
                  <CircleAlert size={14} />{t('codex.localAccess.accountPoolHealth.title')}
                  <ChevronRight size={14} />
                </button>
              )}
            </section>
            <section className="codex-shelf-network">
              <h3>{t('workspaceUi.serviceNetwork')}</h3>
              {!serviceCard && <button type="button" className="workspace-plain-btn codex-shelf-gateways"
                onClick={openInstanceGateways} title={t('codex.instanceGateways.title')}>
                {instanceGatewaysLoading ? <RefreshCw size={14} className="spin" /> : <Waypoints size={15} />}
                {instanceGatewaySummary.total > 0
                  ? t('codex.instanceGateways.entryCount', { count: instanceGatewaySummary.total })
                  : t('codex.instanceGateways.entry')}
                {instanceGatewaySummary.issues > 0 && (
                  <span className="codex-shelf-warning">{t('codex.instanceGateways.issueCount', { count: instanceGatewaySummary.issues })}</span>
                )}
              </button>}
              {modernServiceCard ? (
                <CodexAccountProxyCard account={serviceProxy} placement="service" />
              ) : (
                <>
                  <CodexAccountProxyButton account={serviceProxy} />
                  <CodexAccountProxyCard account={serviceProxy} placement="summary" />
                  <CodexAccountProxyCard account={serviceProxy} placement="detailed" />
                </>
              )}
              {serviceCard && (
                <span className="codex-shelf-scope">
                  {modernServiceCard ? (
                    <>
                      <span className="codex-local-access-label">{t("codex.localAccess.accessScopeLabel")}</span>
                      {localAccessScopeLabel}
                    </>
                  ) : t("codex.localAccess.footerHint", { scope: localAccessScopeLabel })}
                </span>
              )}
              <CodexSpeedControl scope="api" disabled={localAccessBusy}
                onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
            </section>
          </div>
              {localAccessState?.lastError && (
                <div className="quota-error-inline">
                  <CircleAlert size={14} />
                  <span
                    className="quota-error-inline-text"
                    title={summarizeCodexQuotaErrorMessage(
                      localAccessState.lastError,
                    )}
                  >
                    {summarizeCodexQuotaErrorMessage(localAccessState.lastError)}
                  </span>
                  {isVerboseCodexQuotaErrorMessage(
                    localAccessState.lastError,
                  ) && (
                    <button
                      type="button"
                      className="btn btn-sm btn-outline quota-error-action"
                      onClick={() =>
                        openQuotaErrorDetail(
                          t("codex.localAccess.title", "API 服务"),
                          localAccessState.lastError ?? "",
                        )
                      }
                      title={t("codex.quotaError.viewDetails", "查看详情")}
                    >
                      {t("codex.quotaError.viewDetails", "查看详情")}
                    </button>
                  )}
                  <button
                    type="button"
                    className="folder-icon-btn codex-local-access-error-action"
                    onClick={openLocalAccessPortRecovery}
                    title={t("codex.localAccess.portRecoveryTitle")}
                    aria-label={t("codex.localAccess.portRecoveryTitle")}
                    disabled={localAccessBusy || !localAccessCollection}
                  >
                    {localAccessPortKilling ? (
                      <RefreshCw size={14} className="loading-spinner" />
                    ) : (
                      <Wrench size={14} />
                    )}
                  </button>
                </div>
              )}
  
          {!serviceCard && <div className="codex-shelf-bottom">
            <button type="button" className="workspace-plain-btn" onClick={openLocalAccessMemberPicker} disabled={localAccessBusy}>
              <FolderPlus size={15} />{t('common.shared.addAccount')}
            </button>
            <button type="button" className="workspace-plain-btn" onClick={() => void handleQuickRefreshLocalAccessQuota()}
              disabled={localAccessBusy || !localAccessCollection}>
              <RotateCw size={15} className={localAccessRefreshing ? 'spin' : ''} />{t('common.shared.refreshQuota')}
            </button>
            <button type="button" className="workspace-plain-btn" onClick={openLocalAccessPanel} disabled={localAccessBusy}>
              <Database size={15} />{t('codex.localAccess.dashboardAction')}
            </button>
            <button type="button" className="workspace-plain-btn codex-shelf-power"
              data-danger={localAccessCollection?.enabled || undefined}
              onClick={() => void handleQuickToggleLocalAccessEnabled()} disabled={localAccessBusy || !localAccessCollection}>
              <Power size={15} />{t(localAccessCollection?.enabled ? 'codex.localAccess.disableService' : 'codex.localAccess.enableService')}
            </button>
          </div>}
        </CodexServiceBar>
      );
    };

    const renderTableRows = (items: typeof filteredAccounts, groupKey?: string) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="table" pinAction={accountMenuActions(account, "action-btn")} current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
            mask={maskAccountText} onToggle={() => handleToggleOverviewAccount(account.id)}
            onLaunch={() => void handleSwitch(account.id)} onDelete={() => handleDelete(account.id)}
          />
        );
        const presentation = resolvePresentation(account);
        const meta = resolveAccountMeta(account);
        const isCurrent = overviewCurrentAccountId === account.id;
        const {
          isApiKeyAccount, isCockpitAccount, apiProviderName, apiKeyUsageProvider,
          showApiKeyUsagePanel, isSub2ApiUsageAccount, isTokenPlanUsageAccount, isQuotaAwareApiKeyAccount,
          isSponsorApiKeyAccount, officialApi, displayPlanClass, displayPlanLabel,
        } = overviewPlan(account, presentation, false);
        const serverRevokedReauth = isCodexServerRevokedReauth(account);
        const refreshTokenReusedState = isCodexRefreshTokenReusedAccount(account);
        const switchOrLaunchBlockedReason =
          getCodexSwitchOrLaunchBlockedReason(account);
        const isPendingOAuthAccount = isPendingOAuthCodexAccount(account);
        const isNewApiAccount = isCodexNewApiAccount(account);
        const isChatCompletionsApiKey =
          isCodexChatCompletionsApiKeyAccount(account);
        const isEditingApiKeyName =
          isApiKeyAccount && editingApiKeyNameId === account.id;
        const isSavingApiKeyName = savingApiKeyNameId === account.id;
        const quotaItems = applyWindowStatsToQuotaItems(
          account,
          resolveVisibleQuotaItems(
            presentation,
            isApiKeyAccount,
            isNewApiAccount,
          ),
        );
        const reauthErrorMeta = resolveQuotaErrorMeta(
          !refreshTokenReusedState && account.requires_reauth && account.reauth_reason
            ? {
                message: account.reauth_reason,
                timestamp: account.token_updated_at || account.last_used,
              }
            : undefined,
        );
        const quotaErrorMeta = resolveQuotaErrorMeta(
          refreshTokenReusedState ? undefined : account.quota_error,
        );
        const accountIssueMeta = reauthErrorMeta.rawMessage
          ? reauthErrorMeta
          : quotaErrorMeta;
        const hasQuotaError = Boolean(accountIssueMeta.rawMessage);
        const isRefreshTokenNotice = isCodexRefreshTokenNoticeOnly(account);
        const isClientReauthNotice =
          !serverRevokedReauth &&
          !refreshTokenReusedState &&
          isCodexApiUsableReauthNotice(account);
        const isQuotaRefreshNotice =
          isClientReauthNotice ||
          (!reauthErrorMeta.rawMessage &&
            quotaErrorMeta.isRefreshRequestFailure &&
            !quotaErrorMeta.statusCode &&
            !quotaErrorMeta.errorCode);
        const accountIssueDisplayText = isRefreshTokenNotice
          ? t(
              "codex.quotaError.authRefreshDeferred",
              "refresh_token 已失效；当前 access_token 仍可用于 API 服务，但不能切换到官方客户端，请重新授权后再切号。",
            )
          : accountIssueMeta.displayText;
        const accountIssueBadge = isRefreshTokenNotice
          ? t("codex.authError.badge", "授权异常")
          : isQuotaRefreshNotice
            ? t("codex.quotaError.refreshFailedBadge", "刷新失败")
            : reauthErrorMeta.rawMessage
              ? t("codex.authError.badge", "授权异常")
              : accountIssueMeta.statusCode ||
                t("codex.quotaError.badge", "配额异常");
        const showReauthorizeAction =
          !isApiKeyAccount &&
          !isRefreshTokenNotice &&
          (isPendingOAuthAccount ||
            isCodexAccountReauthRequired(account) ||
            (hasQuotaError && shouldOfferReauthorizeAction(accountIssueMeta)));
        const accountIdText =
          meta.chatgptAccountId &&
          meta.chatgptAccountId !== t("common.none", "暂无")
            ? meta.chatgptAccountId
            : meta.userId;
        const signInLine = `${meta.signedInWithText} | ${accountIdLabel}: ${maskAccountText(accountIdText)}`;
        const apiProviderLine = `${t("codex.api.provider.label", "供应商")}：${apiProviderName}`;
        const apiBaseUrlText = resolveAccountUsageBaseUrl(account) || "-";
        const apiBaseUrlLine = `${t("codex.api.baseUrl", "Base URL")}：${apiBaseUrlText}`;
        const isInLocalAccess = chatGptPlanSourceMemberIds(account.id, planOverview.accounts, localAccessAccountIdSet, accounts).length > 0;
        const subscriptionInfo = resolveSubscriptionPresentation(account);
        const showSubscriptionRefreshAction =
          !isApiKeyAccount &&
          !isPendingOAuthAccount &&
          subscriptionInfo.bucket !== "access_token_only";
        const isSubscriptionRefreshPending =
          refreshingSubscriptionAccountId === account.id ||
          accountRefreshStates.get(account.id) === "pending" ||
          refreshing === account.id;
        const quotaRefreshPending = isQuotaRefreshPending(account, apiKeyUsageProvider);
        const resetCreditControls = renderResetCreditControls(account);
        return (
          <tr
            key={groupKey ? `${groupKey}-${account.id}` : account.id}
            className={`${isCurrent ? "current" : ""} ${isPendingOAuthAccount ? "pending-auth" : ""} ${isNewApiAccount ? "new-api-exclusive" : ""} ${isQuotaAwareApiKeyAccount ? "api-key-usage-account" : ""} ${isSponsorApiKeyAccount ? "sponsor-api-account" : ""}`}
          >
            <td>
              <input
                type="checkbox"
                aria-label={maskAccountText(presentation.displayName)}
                checked={selected.has(account.id)}
                onChange={() => handleToggleOverviewAccount(account.id)}
              />
            </td>
            <td>
              <div className="account-cell">
                <div className="account-main-line">
                  {isEditingApiKeyName ? (
                    <input
                      className="account-email-text inline-name-editor"
                      value={editingApiKeyNameValue}
                      onChange={(event) =>
                        setEditingApiKeyNameValue(event.target.value)
                      }
                      onBlur={() => void handleSubmitInlineRename(account)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") {
                          event.preventDefault();
                          void handleSubmitInlineRename(account);
                        } else if (event.key === "Escape") {
                          event.preventDefault();
                          inlineRenameDiscardRef.current = true;
                          clearInlineRename();
                        }
                      }}
                      disabled={isSavingApiKeyName}
                      autoFocus
                    />
                  ) : (
                    <CodexOverviewAccountName
                      className={`account-email-text ${isApiKeyAccount ? "editable" : ""}`}
                      account={account} displayName={presentation.displayName} mask={maskAccountText}
                      onDoubleClick={() => handleAccountNameDoubleClick(account)}
                    />
                  )}
                  {isCurrent && (
                    <span className="mini-tag current">
                      {t("codex.current", "当前")}
                    </span>
                  )}
                </div>
                {renderAccountRefreshFeedback(account.id)}
                {renderWakeupResult(account.id)}
                {isApiKeyAccount && <RelayProbeButton account={account} />}
                <WorkspaceCodexDetails mask={maskAccountText}
                  summary={(isApiKeyAccount ? apiProviderName : meta.accountContextText || account.tags?.map(maskAccountText).join(' · '))}>
                {(meta.accountContextText ||
                  isInLocalAccess ||
                  (!isApiKeyAccount && hasCodexAccountNoteDetails(account)) ||
                  resetCreditControls || canUseCodexAccountProxy(account) || isApiKeyAccount) && (
                  <div className="account-sub-line codex-account-meta-inline">
                    {isInLocalAccess && (
                      <button
                        type="button"
                        className="group-account-badge codex-local-access-inline-remove"
                        onClick={(event) => {
                          event.stopPropagation();
                          void handleRemoveLocalAccessAccount(account.id);
                        }}
                        disabled={addingLocalAccessAccountId !== null}
                        title={t(
                          "codex.localAccess.removeAction",
                          "移除 API 服务",
                        )}
                        aria-label={t(
                          "codex.localAccess.removeAction",
                          "移除 API 服务",
                        )}
                      >
                        {addingLocalAccessAccountId === account.id ? (
                          <RefreshCw size={11} className="loading-spinner" />
                        ) : (
                          <Link2 size={11} />
                        )}
                        {t("codex.localAccess.removeAction", "移除 API 服务")}
                      </button>
                    )}
                    {!isApiKeyAccount && renderAccountNoteButton(account)}
                    {resetCreditControls}
                    <CodexAccountProxyButton account={account} />
                    <CodexSpeedControl scope="account" account={account} compact disabled={!!switching}
                      onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
                  </div>
                )}
                {renderResetCreditControls(account, 'expiry')}
                {!isApiKeyAccount && (
                  <div className="account-sub-line codex-account-meta-inline">
                    <span className="codex-login-subline" title={signInLine}>
                      {meta.signedInWithText} | {accountIdLabel}:{" "}
                      {maskAccountText(accountIdText)}
                    </span>
                  </div>
                )}
                {isApiKeyAccount && (
                  <>
                    <div className="account-sub-line codex-account-meta-inline">
                      {renderApiKeyRevealLine(account)}
                    </div>
                    {renderOAuthBindingLine(account)}
                    <div className="account-sub-line codex-account-meta-inline codex-provider-inline-line">
                      <span
                        className="codex-login-subline codex-provider-inline-text"
                        title={apiProviderLine}
                      >
                        {apiProviderLine}
                      </span>
                      {!isNewApiAccount && (
                        <button
                          type="button"
                          className="codex-provider-inline-switch"
                          onClick={() => openQuickSwitchProviderModal(account)}
                          title={t("codex.quickSwitch.action", "快速切换供应商")}
                        >
                          {t("codex.quickSwitch.inlineAction", "切换")}
                        </button>
                      )}
                    </div>
                    <div className="account-sub-line codex-account-meta-inline codex-provider-inline-line">
                      <span
                        className="codex-login-subline codex-provider-inline-text"
                        title={apiBaseUrlLine}
                      >
                        {apiBaseUrlLine}
                      </span>
                      {(isCockpitAccount || isSub2ApiUsageAccount || isTokenPlanUsageAccount || isOpenAIOfficialUsageAccount(account)) && (
                        <button
                          type="button"
                          className="codex-provider-inline-switch"
                          onClick={() =>
                            setApiKeyUsageDetailAccountId(account.id)
                          }
                          title={t(
                            "codex.modelProviders.usage.detailTitle",
                            "服务面板",
                          )}
                        >
                          {t("common.detail", "详情")}
                        </button>
                      )}
                    </div>
                  </>
                )}
                </WorkspaceCodexDetails>
                {hasQuotaError && (
                  <div className="account-sub-line">
                    <span
                      className={`codex-status-pill ${isQuotaRefreshNotice ? "quota-refresh" : "quota-error"}`}
                      title={accountIssueDisplayText}
                    >
                      {isQuotaRefreshNotice ? (
                        <Info size={12} />
                      ) : (
                        <CircleAlert size={12} />
                      )}
                      {accountIssueBadge}
                    </span>
                  </div>
                )}
              </div>
            </td>
            <td>
              <span className={`tier-badge ${displayPlanClass}`}
                title={officialApi ? t("codex.officialApi.hint") : undefined}>
                {displayPlanLabel}
              </span>
            </td>
            <td>
              {isApiKeyAccount ? (
                isNewApiAccount ? (
                  <div
                    className="codex-subscription-table-cell"
                    title={presentation.planLabel}
                  >
                    <span className="codex-subscription-badge new-api-exclusive">
                      {presentation.planLabel}
                    </span>
                  </div>
                ) : (
                  <span className="codex-subscription-table-empty">-</span>
                )
              ) : (
                <div
                  className="codex-subscription-table-cell"
                  title={subscriptionInfo.titleText}
                >
                  <div className="codex-subscription-table-head">
                    <span
                      className={`codex-subscription-badge ${subscriptionInfo.tone}`}
                    >
                      {subscriptionInfo.valueText}
                    </span>
                    {showSubscriptionRefreshAction && (
                      <button
                        type="button"
                        className="codex-subscription-refresh-btn"
                        onClick={() =>
                          void handleRefreshSubscriptionInfo(account.id)
                        }
                        disabled={isSubscriptionRefreshPending}
                        title={t("common.refresh", "刷新")}
                        aria-label={t("common.refresh", "刷新")}
                      >
                        {t("common.refresh", "刷新")}
                      </button>
                    )}
                  </div>
                  {subscriptionInfo.timestampMs != null && (
                    <span className="codex-subscription-date">
                      {subscriptionInfo.detailText}
                    </span>
                  )}
                </div>
              )}
            </td>
            <td>
              {showApiKeyUsagePanel ? (
                renderApiKeyUsagePanel(account, apiKeyUsageProvider, "table")
              ) : isChatCompletionsApiKey || (isApiKeyAccount && hideRelayQuota) ? (
                <span className="codex-subscription-table-empty">-</span>
              ) : (
                <>
                  <div className="quota-grid">
                    <CodexQuotaMiniRows localized foldAdditional items={account.plan_type === 'self_serve_business_usage_based' ? [] : quotaItems} account={account} t={t} />
                    <CodexTeamQuotaHistory account={account} />
                    {quotaItems.length === 0 && !getCodexSkydiveUsage(account) && (
                      <span style={{ color: "var(--text-muted)", fontSize: 13 }}>
                        {t("common.shared.quota.noData", "暂无配额数据")}
                      </span>
                    )}
                  </div>
                  {!isPendingOAuthAccount &&
                    hasQuotaError &&
                    renderQuotaErrorInline({
                      accountName: presentation.displayName,
                      accountContext: {
                        id: account.id,
                        timestamp: isRefreshTokenNotice ? account.token_updated_at : account.quota_error?.timestamp,
                      },
                      displayText: accountIssueDisplayText,
                      rawMessage: accountIssueMeta.rawMessage,
                      isVerbose: accountIssueMeta.isVerbose,
                      detailSummary: isRefreshTokenNotice
                        ? accountIssueDisplayText
                        : undefined,
                      detailReauthorizeAccountId:
                        isRefreshTokenNotice || showReauthorizeAction
                          ? account.id
                          : undefined,
                      isRefreshNotice: isQuotaRefreshNotice,
                      showReauthorize: showReauthorizeAction,
                      onReauthorize: () =>
                        openCodexAddModal("tempLogin", account),
                      table: true,
                    })}
                  {isPendingOAuthAccount && (
                    <div className="quota-error-inline table quota-refresh-notice">
                      <Info size={12} />
                      <span>
                        {t("common.shared.quota.noData", "暂无配额数据")}
                      </span>
                      <button
                        className="btn btn-sm btn-outline"
                        onClick={() => openCodexAddModal("oauth", account)}
                        title={t("common.shared.addModal.oauth", "OAuth 授权")}
                      >
                        {t("common.shared.addModal.oauth", "OAuth 授权")}
                      </button>
                    </div>
                  )}
                </>
              )}
            </td>
            <td className="sticky-action-cell table-action-cell">
              <div className="action-buttons">
                <button
                  className={`action-btn ${!isCurrent ? "success" : ""}`}
                  data-guide-use={account.id} onClick={() => handleSwitch(account.id)}
                  disabled={!!switching || Boolean(switchOrLaunchBlockedReason)}
                  title={switchOrLaunchBlockedReason || t("codex.switch", "切换")}
                >
                  {switching === account.id ? (
                    <RefreshCw size={14} className="loading-spinner" />
                  ) : (
                    <Play size={14} />
                  )}
                </button>
                <QuickActions variant="row" scope={`codex.${isApiKeyAccount ? "api" : "oauth"}.row`} priority={["provider", "cli", "refresh", "edit", "panel"]}>
                  {accountMenuActions(account, "action-btn")}
                  {freezeAction(account, "action-btn")}
                  <button data-quick="cli" data-quick-label={t("common.cliQuickLaunch")}
                    className="action-btn"
                    onClick={() => void handleLaunchCodexCli(account)}
                    disabled={
                      cliLaunchingAccountId === account.id ||
                      Boolean(switchOrLaunchBlockedReason)
                    }
                    title={
                      switchOrLaunchBlockedReason ||
                      t("common.cliQuickLaunch", "CLI 快速启动")
                    }
                  >
                    {cliLaunchingAccountId === account.id ? (
                      <RefreshCw size={14} className="loading-spinner" />
                    ) : (
                      <Terminal size={14} />
                    )}
                  </button>
                  {!isPendingOAuthAccount &&
                    (!isApiKeyAccount ||
                      (isNewApiAccount && !hideRelayQuota) ||
                      canRefreshApiKeyUsage(account, apiKeyUsageProvider)) && (
                      <button data-quick="refresh"
                        className="action-btn"
                        onClick={() => void handleOverviewAccountRefresh(account, apiKeyUsageProvider)}
                        disabled={quotaRefreshPending}
                        title={t("common.shared.refreshQuota", "刷新配额")}
                      >
                        <RotateCw
                          size={14}
                          className={quotaRefreshPending ? "loading-spinner" : ""}
                        />
                      </button>
                    )}
                  {providerShortcut(account, "action-btn")}
                  {renderAddLocalAccessAccountButton(account, "action-btn")}
                  {isNewApiAccount && (
                    <button data-quick="panel"
                      className="action-btn"
                      onClick={() => setCockpitApiPanelAccountId(account.id)}
                      title={t("codex.cockpitApi.servicePanel", "服务面板")}
                    >
                      <Database size={14} />
                    </button>
                  )}
                  <button data-quick="tags"
                    className="action-btn"
                    onClick={() => openTagModal(account.id)}
                    title={t("accounts.editTags", "编辑标签")}
                  >
                    <Tag size={14} />
                  </button>
                  {!isApiKeyAccount && !isNewApiAccount && (
                    <button data-quick="note"
                      className={`action-btn ${hasCodexAccountNoteDetails(account) ? "active" : ""}`}
                      onClick={() => openAccountNoteModal(account)}
                      title={
                        getCodexAccountNoteTitle(account, "") ||
                        t("codex.accountNote.emptyTitle", "填写账号备注")
                      }
                      aria-label={t("codex.accountNote.title", "账号备注")}
                    >
                      <FileText size={14} />
                    </button>
                  )}
                  {isApiKeyAccount && !isNewApiAccount && (
                    <button data-quick="edit"
                      className="action-btn"
                      onClick={() => openApiKeyCredentialsModal(account)}
                      title={t("instances.actions.edit", "编辑")}
                    >
                      <Pencil size={14} />
                    </button>
                  )}
                  <button data-quick="export"
                    className="action-btn"
                    onClick={() =>
                      handleExportByIds(
                        [account.id],
                        resolveSingleExportBaseName(account),
                      )
                    }
                    title={t("common.shared.export.title", "导出")}
                  >
                    <Upload size={14} />
                  </button>
                  <button data-quick="delete" data-quick-menu
                    className="action-btn danger"
                    onClick={() => handleDelete(account.id)}
                    title={t("common.recycleBin.move")}
                  >
                    <Trash2 size={14} />
                  </button>
                </QuickActions>
              </div>
            </td>
          </tr>
        );
      });
  
    const renderGroupTableRows = () => null;
  
    const showOverviewSelectionBar = paginatedAccounts.length > 0;
    const handleViewExternalImportAccounts = () => {
      setActiveTab("overview");
      closeExternalImportProgressModal();
    };

    useEffect(() => {
      if (importApiServiceGuideCount === null) return;
      setActiveTab("overview");
      setLocalAccessDetailsExpanded(true);
    }, [importApiServiceGuideCount]);

    const renderApiKeyUsageDetailModal = () => {
      const account = apiKeyUsageDetailAccount;
      if (!account || (hideRelayQuota && !apiKeyUsageMap[account.id]?.summary?.cockpit
        && !shouldShowCodexApiKeyUsagePanel(account, true))) return null;
      const provider = resolveUsageProviderForApiKeyAccount(account);
      const state = isOpenAIOfficialUsageAccount(account, provider?.baseUrl)
        ? currentOpenAIUsageState(provider, account.openai_api_key ?? '', apiKeyUsageMap[account.id]) : apiKeyUsageMap[account.id];
      const summary = state?.summary;
      const usageMode =
        resolveApiKeyUsageMode(summary) ??
        (isOpenAIOfficialUsageAccount(account, provider?.baseUrl) ? "openai_official" : provider?.integrationType === "sub2api" ? "sub2api" : null);
      if (!usageMode) return null;
      const coreDetailKeys =
        usageMode === "new_api"
          ? new Set(["mode", "totalGranted", "totalAvailable", "expiresAt"])
          : usageMode === "sub2api"
            ? new Set(["mode", "remaining", "todayRequests", "todayTokens"])
            : usageMode === "deepseek"
              ? new Set([
                  "mode",
                  "totalBalance",
                  "grantedBalance",
                  "toppedUpBalance",
                ])
              : usageMode === "token_plan"
                ? new Set(["mode", "remaining", "planName", "expiresAt"])
                : new Set<string>();
      const details = (summary?.details ?? []).filter(
        (item) => !coreDetailKeys.has(item.key),
      );
      const visible = visibleApiKeyAccountIds.has(account.id);
      const apiKeyDisplay = resolveApiKeyDisplayText(account, visible);
      const baseUrl =
        resolveAccountUsageBaseUrl(account, provider?.baseUrl) || "-";
      const newApiQuota = resolveNewApiQuotaSnapshot(summary);
      const summaryDetails =
        usageMode === "new_api"
          ? [
              {
                key: "totalGranted",
                label: t(
                  "codex.modelProviders.usage.fields.totalGranted",
                  "授予额度",
                ),
                value: formatApiKeyUsageMoney(newApiQuota.granted, summary?.unit),
              },
              {
                key: "totalAvailable",
                label: t(
                  "codex.modelProviders.usage.fields.totalAvailable",
                  "可用额度",
                ),
                value: formatApiKeyUsageMoney(
                  newApiQuota.available,
                  summary?.unit,
                ),
              },
              {
                key: "expiresAt",
                label: t(
                  "codex.modelProviders.usage.fields.expiresAt",
                  "过期时间",
                ),
                value:
                  newApiQuota.expiresAt != null
                    ? formatApiKeyUsageDetailValue({
                        key: "expiresAt",
                        value: String(newApiQuota.expiresAt),
                      })
                    : "-",
              },
            ]
          : usageMode === "token_plan"
            ? [
                {
                  key: "remaining",
                  label: t(
                    "codex.modelProviders.usage.fields.remaining",
                    "Remaining",
                  ),
                  value: formatApiKeyUsageQuotaValue(
                    summary,
                    summary?.quotaRemaining ?? summary?.remaining,
                  ),
                },
                {
                  key: "planName",
                  label: t("codex.modelProviders.usage.fields.planName", "Plan"),
                  value: summary?.planName || "-",
                },
                {
                  key: "expiresAt",
                  label: t(
                    "codex.modelProviders.usage.fields.expiresAt",
                    "Next Reset",
                  ),
                  value: formatApiKeyUsageDetailByKey(
                    summary,
                    findApiKeyUsageDetail(summary, "intervalExpiresAt")
                      ? "intervalExpiresAt"
                      : findApiKeyUsageDetail(summary, "weeklyExpiresAt")
                        ? "weeklyExpiresAt"
                        : "expiresAt",
                  ),
                },
              ]
            : usageMode === "sub2api"
              ? [
                  {
                    key: "accountBalance",
                    label: t(
                      "codex.modelProviders.usage.accountBalance",
                      "账户余额",
                    ),
                    value: formatApiKeyUsageQuotaValue(
                      summary,
                      summary?.remaining ??
                        summary?.balance ??
                        summary?.quotaRemaining,
                    ),
                  },
                  {
                    key: "todayRequests",
                    label: t(
                      "codex.modelProviders.usage.fields.todayRequests",
                      "今日请求",
                    ),
                    value: summary?.todayRequests != null
                      ? formatCockpitApiInteger(summary.todayRequests)
                      : "—",
                  },
                  {
                    key: "todayTokens",
                    label: t(
                      "codex.modelProviders.usage.fields.todayTokens",
                      "今日 Token",
                    ),
                    value: summary?.todayTotalTokens != null
                      ? formatCockpitApiTokenCount(summary.todayTotalTokens)
                      : "—",
                  },
                ]
              : usageMode === "deepseek"
                ? [
                    {
                      key: "totalBalance",
                      label: t(
                        "codex.modelProviders.usage.fields.totalBalance",
                        "总余额",
                      ),
                      value: formatApiKeyUsageMoney(
                        summary?.balance,
                        summary?.unit,
                      ),
                    },
                    {
                      key: "grantedBalance",
                      label: t(
                        "codex.modelProviders.usage.fields.grantedBalance",
                        "赠金余额",
                      ),
                      value: formatApiKeyUsageDetailByKey(
                        summary,
                        "grantedBalance",
                      ),
                    },
                    {
                      key: "toppedUpBalance",
                      label: t(
                        "codex.modelProviders.usage.fields.toppedUpBalance",
                        "充值余额",
                      ),
                      value: formatApiKeyUsageDetailByKey(
                        summary,
                        "toppedUpBalance",
                      ),
                    },
                  ]
                : [];
      const summaryGridClassName =
        usageMode === "sub2api" ||
        usageMode === "new_api" ||
        usageMode === "token_plan"
          ? "cockpit-api-summary-grid compact"
          : "cockpit-api-summary-grid";
  
      return (
        <div className="modal-overlay">
          <DialogSurface onDismiss={() => setApiKeyUsageDetailAccountId(null)} aria-labelledby="codex-key-usage-title"
            className={summary?.cockpit ? "modal-content codex-remote-key-modal" : "modal-content cockpit-api-panel-modal codex-api-key-usage-detail-modal"}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header cockpit-api-panel-header">
              <div>
                <h2 id="codex-key-usage-title">{t("codex.modelProviders.usage.detailTitle", "服务面板")}</h2>
                <span className="cockpit-api-panel-subtitle">
                  {maskAccountText(resolvePresentation(account).displayName)}
                  {provider && !summary?.cockpit ? ` · ${provider.name}` : ""}
                </span>
              </div>
              <button
                className="modal-close"
                onClick={() => setApiKeyUsageDetailAccountId(null)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className={`cockpit-api-panel-body${summary?.cockpit ? " modal-body" : ""}`}>
              <CodexServiceConnection
                key={account.id}
                baseUrl={baseUrl}
                rawApiKey={account.openai_api_key ?? undefined}
                apiKeyDisplay={apiKeyDisplay}
                apiKeyVisible={visible}
                onToggleApiKeyVisible={() => toggleAccountApiKeyVisible(account.id)}
              />
              {summary?.cockpit ? (
                <CodexRemoteServiceDetails key={account.id} state={state!} baseUrl={baseUrl} apiKey={account.openai_api_key || ""} t={t} />
              ) : usageMode === "openai_official" ? (
                <OpenAIOfficialUsagePanel provider={provider} apiKey={account.openai_api_key ?? ""} sourceBinding={state?.sourceBinding} onRefresh={() => void refreshApiKeyUsageByAccountId(account.id)} summary={summary} loading={state?.loading} error={state?.error} detailed t={t} />
              ) : <>
                {usageMode === "custom" && <ModelProviderUsagePanel summary={summary} variant="table" />}
                {state?.loading && <p className="codex-daily-usage-note" role="status">{t("common.loading")}</p>}
                {state?.error && <p className="codex-daily-usage-note" role="status">{t("common.shared.quota.queryFailed")}</p>}
              <section className={summaryGridClassName}>
                {summaryDetails.map((item) => (
                  <div
                    className="cockpit-api-stat-card cockpit-api-stat-card-center"
                    key={item.key}
                  >
                    <span className="cockpit-api-card-label">{item.label}</span>
                    <strong>{item.value}</strong>
                  </div>
                ))}
              </section>
              <section className="cockpit-api-panel-section">
                <div className="cockpit-api-section-head">
                  <strong>
                    {t("codex.modelProviders.usage.rawFields", "服务数据")}
                  </strong>
                </div>
                <div className="cockpit-api-usage-card-grid">
                  {details.length > 0 ? (
                    details.map((item) => (
                      <div className="cockpit-api-usage-card" key={item.key}>
                        <span className="cockpit-api-card-label">
                          {formatApiKeyUsageDetailLabel(item.key, item.label)}
                        </span>
                        <strong>
                          {formatApiKeyUsageDetailValue(item, summary?.unit)}
                        </strong>
                        <small>{item.key}</small>
                      </div>
                    ))
                  ) : (
                    <div className="cockpit-api-empty-row">
                      {t("codex.cockpitApi.noStats", "暂无统计")}
                    </div>
                  )}
                </div>
              </section>
              </>}
            </div>
            <div className="modal-footer cockpit-api-panel-footer">
              <button
                className="btn btn-secondary"
                onClick={() => void refreshApiKeyUsageByAccountId(account.id)}
                disabled={state?.loading}
              >
                <RotateCw
                  size={14}
                  className={state?.loading ? "loading-spinner" : ""}
                />
                {t("common.shared.refreshQuota", "刷新配额")}
              </button>
              <button
                className="btn btn-secondary"
                onClick={() => openApiKeyCredentialsModal(account)}
              >
                <Pencil size={14} />
                {t("instances.actions.edit", "编辑")}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => void handleLaunchCodexCli(account)}
                disabled={cliLaunchingAccountId === account.id}
              >
                {cliLaunchingAccountId === account.id ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <Terminal size={14} />
                )}
                {t("common.cliQuickLaunch", "CLI 快速启动")}
              </button>
            </div>
          </DialogSurface>
        </div>
      );
    };
  
    const renderCockpitApiServicePanel = () => {
      const account = cockpitApiPanelAccount;
      if (!account) return null;
  
      const usage = getCockpitApiUsageRecord(account);
      const stats = getCockpitApiStatsRecord(account);
      const requests = toCockpitApiRecord(stats?.requests);
      const tokens = toCockpitApiRecord(stats?.tokens);
      const total = toCockpitApiRecord(stats?.total);
      const modelItems = (Array.isArray(stats?.models) ? stats.models : [])
        .map(toCockpitApiRecord)
        .filter((item): item is CockpitApiJsonRecord => Boolean(item))
        .slice(0, 8);
      const dailyItems = (Array.isArray(stats?.daily) ? stats.daily : [])
        .map(toCockpitApiRecord)
        .filter((item): item is CockpitApiJsonRecord => Boolean(item));
      const visible = visibleApiKeyAccountIds.has(account.id);
      const apiKeyDisplay = resolveApiKeyDisplayText(account, visible);
      const baseUrl = (account.api_base_url || "").trim() || COCKPIT_API_BASE_URL;
      const quotaText = readCockpitApiString(usage, "summary_display") || "-";
      const cockpitApiAccountBalanceText =
        resolveCockpitApiAccountBalanceText(account);
      const usedPercent = readCockpitApiNumber(usage, "used_percent");
      const requestCount = readCockpitApiNumber(requests, "total");
      const todayCount = readCockpitApiNumber(requests, "today");
      const last7Count = readCockpitApiNumber(requests, "last_7_days");
      const last30Count = readCockpitApiNumber(requests, "last_30_days");
      const totalTokens = readCockpitApiNumber(tokens, "total");
      const totalQuotaDisplay = readCockpitApiString(total, "quota_display");
      const panelDisplayName = resolvePresentation(account).displayName;
      const hasStats = Boolean(stats);
      const usedPercentText = `${formatCockpitApiInteger(usedPercent)}%`;
      const summaryItems = [
        {
          key: "requests",
          label: t("codex.cockpitApi.requests", "请求"),
          value: formatCockpitApiInteger(requestCount),
          meta: `${t("codex.cockpitApi.today", "今日")} ${formatCockpitApiInteger(todayCount)}`,
        },
        {
          key: "periods",
          label: t("codex.cockpitApi.periods", "周期"),
          value: `7d ${formatCockpitApiInteger(last7Count)}`,
          meta: `30d ${formatCockpitApiInteger(last30Count)}`,
        },
        {
          key: "tokens",
          label: t("codex.cockpitApi.tokens", "Tokens"),
          value: formatCockpitApiTokenCount(totalTokens),
          meta: `${t("codex.cockpitApi.quotaUsed", "消耗")} ${totalQuotaDisplay || "-"}`,
        },
      ];
  
      return (
        <div className="modal-overlay">
          <DialogSurface onDismiss={() => setCockpitApiPanelAccountId(null)} aria-labelledby="codex-api-panel-title"
            className="modal-content cockpit-api-panel-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header cockpit-api-panel-header">
              <div>
                <h2 id="codex-api-panel-title">
                  {t("codex.cockpitApi.panelTitle", "Cockpit Api 服务面板")}
                </h2>
                <span className="cockpit-api-panel-subtitle">
                  {maskAccountText(panelDisplayName)}
                </span>
              </div>
              <button
                className="modal-close"
                onClick={() => setCockpitApiPanelAccountId(null)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
  
            <div className="cockpit-api-panel-body">
              <CodexServiceConnection
                key={account.id}
                baseUrl={baseUrl}
                rawApiKey={account.openai_api_key ?? undefined}
                apiKeyDisplay={apiKeyDisplay}
                apiKeyVisible={visible}
                onToggleApiKeyVisible={() => toggleAccountApiKeyVisible(account.id)}
              />
  
              <section className="cockpit-api-summary-grid">
                <div className="cockpit-api-balance-card">
                  <span className="cockpit-api-card-label">
                    {t("codex.cockpitApi.balance", "额度")}
                  </span>
                  <strong>{quotaText}</strong>
                  {cockpitApiAccountBalanceText && (
                    <small className="cockpit-api-balance-meta">
                      {t("codex.modelProviders.usage.accountBalance", "账户余额")}
                      ：{cockpitApiAccountBalanceText}
                    </small>
                  )}
                  <div className="cockpit-api-progress-row">
                    <div className="cockpit-api-progress-track">
                      <div
                        className="cockpit-api-progress-bar"
                        style={{ width: usedPercentText }}
                      />
                    </div>
                    <span>{usedPercentText}</span>
                  </div>
                </div>
                {summaryItems.map((item) => (
                  <div className="cockpit-api-stat-card" key={item.key}>
                    <span className="cockpit-api-card-label">{item.label}</span>
                    <strong>{item.value}</strong>
                    <small>{item.meta}</small>
                  </div>
                ))}
              </section>
  
              {hasStats ? (
                <div className="cockpit-api-stats-grid">
                  <section className="cockpit-api-panel-section">
                    <div className="cockpit-api-section-head">
                      <strong>
                        {t("codex.cockpitApi.modelStats", "模型统计")}
                      </strong>
                    </div>
                    <div className="cockpit-api-usage-list">
                      {modelItems.length > 0 ? (
                        modelItems.map((item) => {
                          const modelName =
                            readCockpitApiString(item, "model_name") || "-";
                          const count = readCockpitApiNumber(
                            item,
                            "request_count",
                          );
                          const modelTokens = readCockpitApiNumber(
                            item,
                            "total_tokens",
                          );
                          const quotaDisplay = readCockpitApiString(
                            item,
                            "quota_display",
                          );
                          return (
                            <div
                              className="cockpit-api-usage-row"
                              key={modelName}
                            >
                              <div>
                                <span className="cockpit-api-usage-name">
                                  {modelName}
                                </span>
                                <small>
                                  {t("codex.cockpitApi.requests", "请求")}{" "}
                                  {formatCockpitApiInteger(count)}
                                </small>
                              </div>
                              <div className="cockpit-api-usage-values">
                                <span>
                                  {t("codex.cockpitApi.tokens", "Tokens")}{" "}
                                  {formatCockpitApiTokenCount(modelTokens)}
                                </span>
                                <strong>{quotaDisplay || "-"}</strong>
                              </div>
                            </div>
                          );
                        })
                      ) : (
                        <div className="cockpit-api-empty-row">
                          {t("codex.cockpitApi.noStats", "暂无统计")}
                        </div>
                      )}
                    </div>
                  </section>
  
                  <section className="cockpit-api-panel-section">
                    <div className="cockpit-api-section-head">
                      <strong>
                        {t("codex.cockpitApi.dailyStats", "每日统计")}
                      </strong>
                    </div>
                    <div className="cockpit-api-usage-list">
                      {dailyItems.length > 0 ? (
                        dailyItems.map((item) => {
                          const date = readCockpitApiString(item, "date") || "-";
                          const count = readCockpitApiNumber(
                            item,
                            "request_count",
                          );
                          const dayTokens = readCockpitApiNumber(
                            item,
                            "total_tokens",
                          );
                          const quotaDisplay = readCockpitApiString(
                            item,
                            "quota_display",
                          );
                          return (
                            <div className="cockpit-api-usage-row" key={date}>
                              <div>
                                <span className="cockpit-api-usage-name">
                                  {date}
                                </span>
                                <small>
                                  {t("codex.cockpitApi.requests", "请求")}{" "}
                                  {formatCockpitApiInteger(count)}
                                </small>
                              </div>
                              <div className="cockpit-api-usage-values">
                                <span>
                                  {t("codex.cockpitApi.tokens", "Tokens")}{" "}
                                  {formatCockpitApiTokenCount(dayTokens)}
                                </span>
                                <strong>{quotaDisplay || "-"}</strong>
                              </div>
                            </div>
                          );
                        })
                      ) : (
                        <div className="cockpit-api-empty-row">
                          {t("codex.cockpitApi.noStats", "暂无统计")}
                        </div>
                      )}
                    </div>
                  </section>
                </div>
              ) : (
                <div className="cockpit-api-empty-state">
                  {t(
                    "codex.cockpitApi.refreshHint",
                    "点击刷新后会同步当前 API key 的统计。",
                  )}
                </div>
              )}
            </div>
  
            <div className="modal-footer cockpit-api-panel-footer">
              <button
                className="btn btn-secondary"
                onClick={() => void handleRefresh(account.id)}
                disabled={refreshing === account.id}
              >
                <RotateCw
                  size={14}
                  className={refreshing === account.id ? "loading-spinner" : ""}
                />
                {t("common.shared.refreshQuota", "刷新配额")}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => void handleLaunchCodexCli(account)}
                disabled={cliLaunchingAccountId === account.id}
              >
                {cliLaunchingAccountId === account.id ? (
                  <RefreshCw size={14} className="loading-spinner" />
                ) : (
                  <Terminal size={14} />
                )}
                {t("common.cliQuickLaunch", "CLI 快速启动")}
              </button>
            </div>
          </DialogSurface>
        </div>
      );
    };
  return {
    handleViewExternalImportAccounts,
    renderServiceEntry,
    renderApiKeyUsageDetailModal,
    renderCockpitApiServicePanel,
    renderCompactRows,
    renderGridCards,
    presentForComparison,
    renderGroupTableRows,
    renderTableRows,
    showOverviewSelectionBar,
  };
}
