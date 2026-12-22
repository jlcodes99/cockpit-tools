import { AccountCard } from '../components/platform/AccountAppearance';
import { getCodexOverviewPlanBadge } from "../presentation/platformPlanBadge";
import { CodexAcpPoolQuota } from "../components/codex/CodexAcpPoolQuota";
import { ResponsiveDisclosure } from '../components/ResponsiveDisclosure';
import { CodexPlatformAccount, usePlatformAccountData } from '../components/codex/CodexPlatformAccount';
import { acpSource } from '../services/acpCodexService';
import { CodexDeviceRestrictionBadge } from "../components/codex/CodexDeviceRestrictions";
import { resolveNewApiQuotaSnapshot } from "../services/modelProviderUsageService";
import { ModelProviderUsagePanel } from "../components/model-provider/ModelProviderUsagePanel";
import { resolveCodexAccountDailyUsage } from "./codexApiKeyUsagePanel";
import { codexDailyUsageMetrics } from "../components/codex/CodexDailyUsagePanel";
import { getCodexSkydiveUsage, isCodexOfficialApiAccount } from "../types/codex";
import { OpenAIOfficialUsagePanel } from '../components/codex/OpenAIOfficialUsagePanel';
import { CodexRemoteServiceDetails } from '../components/codex/CodexRemoteServiceDetails';
import { currentOpenAIUsageState, isOpenAIOfficialUsageAccount, resolveAccountUsageBaseUrl } from '../utils/openaiOfficialUsage';
import { useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import { useCodexCardReorder } from "../hooks/useCodexCardReorder";
import { codexWakeupResultLabel, useCodexAccountWakeupResults } from "../hooks/useCodexAccountWakeupResults";
import { mergeCodexCardOrder } from "../utils/codexCardOrder";
import { writeCodexCustomSortActive, writeCodexCustomSortOrder } from "../utils/codexAccountOverview";
import { RefreshCw, Upload, Trash2, X, Power, Database, Copy, Check, Play, RotateCw, CircleAlert, Info, Calendar, Tag, Eye, EyeOff, FileText, ExternalLink, Pencil, FolderPlus, ChevronRight, Wrench, Terminal, Link2, Waypoints } from "lucide-react";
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
import { CODEX_LOCAL_ACCESS_STATUS_KEYS, resolveCodexLocalAccessRuntimeStatus } from "../utils/codexLocalAccessStatus";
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
  | "localAccessAccountPoolHealthHasIssue"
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
  | "setExternalImportSyncError"
  | "setGroupQuickAddGroupId"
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
    localAccessAccountPoolHealthHasIssue,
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
    setExternalImportSyncError,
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

  const isQuotaRefreshPending = (
    account: (typeof accounts)[number],
    provider: Parameters<typeof refreshApiKeyUsage>[1],
  ) =>
    accountRefreshStates.get(account.id) === "pending" ||
    (canRefreshApiKeyUsage(account, provider)
      ? apiKeyUsageMap[account.id]?.loading === true
      : refreshing === account.id);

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

  const renderCompactRows = (
      items: typeof filteredAccounts,
      groupKey?: string,
    ) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="compact" current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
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
                  checked={isSelected}
                  onChange={() => handleToggleOverviewAccount(account.id)}
                />
              </div>
              <span
                className="codex-compact-email"
                title={maskAccountText(presentation.displayName)}
              >
                {maskAccountText(presentation.displayName)}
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
                <><CodexQuotaMiniRows items={account.plan_type === 'self_serve_business_usage_based' ? [] : compactOfficialQuotaItems} account={account} t={t} /><CodexTeamQuotaHistory account={account} /></>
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
              {renderAddLocalAccessAccountButton(
                account,
                "codex-compact-api-service-btn",
                13,
              )}
              {isCodexAccountReauthRequired(account) && (
                <button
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
                <button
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
  
    const renderGridCards = (items: typeof filteredAccounts, groupKey?: string) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="grid" current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
            mask={maskAccountText} onToggle={() => handleToggleOverviewAccount(account.id)}
            onLaunch={() => void handleSwitch(account.id)} onDelete={() => handleDelete(account.id)}
            drag={cardProps(account.id, items.map(item => item.id))}
          />
        );
        const presentation = resolvePresentation(account);
        const meta = resolveAccountMeta(account);
        const isCurrent = overviewCurrentAccountId === account.id;
        const isApiKeyAccount = isCodexApiKeyAccount(account);
        const isCockpitAccount = isApiKeyAccount && Boolean(apiKeyUsageMap[account.id]?.summary?.cockpit);
        const cardSkin = isCockpitAccount ? "codex-card-skin-cockpit" : isApiKeyAccount ? resolveCodexAccountCardSkin(account.api_base_url) : "";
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
        const accountIdText =
          meta.chatgptAccountId &&
          meta.chatgptAccountId !== t("common.none", "暂无")
            ? meta.chatgptAccountId
            : meta.userId;
        const signInLine = `${meta.signedInWithText} | ${accountIdLabel}: ${accountIdText}`;
        const apiProviderName = resolveApiProviderDisplayName(account);
        const apiProviderLine = `${t("codex.api.provider.label", "供应商")}：${apiProviderName}`;
        const apiBaseUrlText = resolveAccountUsageBaseUrl(account) || "-";
        const apiBaseUrlLine = `${t("codex.api.baseUrl", "Base URL")}：${apiBaseUrlText}`;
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
        const shouldRenderQuotaSection =
          showApiKeyUsagePanel ||
          !isApiKeyAccount ||
          (isNewApiAccount && !hideRelayQuota);
        const officialApi = isCodexOfficialApiAccount(account);
        const { className: displayPlanClass, label: displayPlanLabel } = getCodexOverviewPlanBadge(
          presentation, {
            isCockpitAccount, officialApi, isSponsorApiKeyAccount, isQuotaAwareApiKeyAccount,
            providerName: isSponsorApiKeyAccount && cardSkin !== "codex-card-skin-apikey-fun" ? apiProviderName : undefined,
          },
        );
        const accountTags = (account.tags || [])
          .map((tag) => tag.trim())
          .filter(Boolean);
        // 充分利用卡片横向空间：最多展示 8 个，避免 3 个标签就被 +N 收起（#962）
        const visibleTags = accountTags.slice(0, 8);
        const moreTagCount = Math.max(0, accountTags.length - visibleTags.length);
        const isInLocalAccess = chatGptPlanSourceMemberIds(account.id, planOverview.accounts, localAccessAccountIdSet, accounts).length > 0;
        const canAddToLocalAccess = canDirectlyAddLocalAccessAccount(account);
        const subscriptionInfo = resolveSubscriptionPresentation(account);
        const isSubscriptionInfoMissing = subscriptionInfo.bucket === "missing";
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
        const resetCreditControls = renderResetCreditControls(account);
        return (
          <AccountCard
            key={groupKey ? `${groupKey}-${account.id}` : account.id}
            className={`codex-account-card ${isCurrent ? "current" : ""} ${isSelected ? "selected" : ""} ${isPendingOAuthAccount ? "pending-auth" : ""} ${isNewApiAccount ? "new-api-exclusive" : ""} ${isQuotaAwareApiKeyAccount ? "api-key-usage-account" : ""} ${isSponsorApiKeyAccount ? "sponsor-api-account" : ""} ${cardSkin}`}
            {...cardProps(account.id, items.map((item) => item.id))}
          >
            <div className="card-top">
              <div className="card-select">
                <input
                  type="checkbox"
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
                <span
                  className={`account-email ${isApiKeyAccount ? "editable" : ""}`}
                  title={maskAccountText(presentation.displayName)}
                  onDoubleClick={() => handleAccountNameDoubleClick(account)}
                >
                  {maskAccountText(presentation.displayName)}
                </span>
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
              <span className={`tier-badge ${displayPlanClass}`}
                title={officialApi ? t("codex.officialApi.hint") : undefined}>
                {displayPlanLabel}
              </span>
            </div>
            <RemoteEnvironmentUsageBadges
              badges={remoteCodexCtx.getUsageBadges(account.id)}
              isRemoteMode={remoteCodexCtx.isRemote}
              isBound={remoteCodexCtx.isAccountBoundToActiveEnv(account.id)}
              onToggleBind={() => void remoteCodexCtx.toggleAccountBinding(account.id)}
            />
            {(meta.accountContextText ||
              isInLocalAccess ||
              canAddToLocalAccess ||
              (!isApiKeyAccount && hasCodexAccountNoteDetails(account)) ||
              resetCreditControls || canUseCodexAccountProxy(account) || isApiKeyAccount) && (
              <div className="account-sub-line">
                {meta.accountContextText && (
                  <span
                    className="codex-login-subline"
                    title={meta.accountContextText}
                  >
                    Team Name：{meta.accountContextText}
                  </span>
                )}
                {isInLocalAccess && (
                  <button
                    type="button"
                    className="group-account-badge codex-local-access-inline-remove"
                    onClick={(event) => {
                      event.stopPropagation();
                      void handleRemoveLocalAccessAccount(account.id);
                    }}
                    disabled={addingLocalAccessAccountId !== null}
                    title={t("codex.localAccess.removeAction", "移除 API 服务")}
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
                {!isInLocalAccess && canAddToLocalAccess && (
                  <button
                    type="button"
                    className="group-account-badge codex-local-access-inline-add"
                    onClick={() => void handleAddLocalAccessAccount(account.id)}
                    disabled={addingLocalAccessAccountId !== null}
                    title={t("codex.localAccess.entryAction", "添加至 API 服务")}
                  >
                    <Link2 size={11} />
                    {t("codex.localAccess.entryAction", "添加至 API 服务")}
                  </button>
                )}
                {!isApiKeyAccount && renderAccountNoteButton(account)}
                {resetCreditControls}
                <CodexAccountProxyButton account={account} />
              </div>
            )}
            <CodexAccountProxyCard account={account} placement="summary" />
            {renderResetCreditControls(account, 'expiry')}
            {!isApiKeyAccount && (
              <div className="account-sub-line">
                <span className="codex-login-subline" title={signInLine}>
                  {meta.signedInWithText} | {accountIdLabel}:{" "}
                  {maskAccountText(accountIdText)}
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
            {shouldRenderQuotaSection && (
              <div className="codex-quota-section">
                {showApiKeyUsagePanel ? (
                  renderApiKeyUsagePanel(account, apiKeyUsageProvider)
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
                    <CodexQuotaMiniRows items={account.plan_type === 'self_serve_business_usage_based' ? [] : quotaItems} account={account} t={t} />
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
                  {isSubscriptionInfoMissing || isAccessTokenOnlySubscription ? (
                    <strong>{subscriptionInfo.valueText}</strong>
                  ) : (
                    <>
                      <span>{t("codex.subscription.label", "有效期")}</span>
                      <strong>{subscriptionInfo.valueText}</strong>
                    </>
                  )}
                </div>
                {(subscriptionInfo.timestampMs != null ||
                  showSubscriptionRefreshAction) && (
                  <div className="codex-subscription-footer-side">
                    {subscriptionInfo.timestampMs != null && (
                      <span className="codex-subscription-footer-date">
                        {subscriptionInfo.detailText}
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
                        title={t("common.refresh", "刷新")}
                        aria-label={t("common.refresh", "刷新")}
                      >
                        {t("common.refresh", "刷新")}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}
            <div className="codex-card-bottom">
              <CodexAccountProxyCard account={account} placement="detailed" />
              <AccountLastUsed accountId={account.id} lastSwitchedAt={account.last_switched_at} createdAt={account.created_at} formatDate={formatDate} />
              <CodexSpeedControl scope="account" account={account} disabled={!!switching}
                onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
              {renderAccountRefreshFeedback(account.id)}
              <div className="card-footer">
                <div className="card-actions">
                  <button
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
                  {isNewApiAccount && (
                    <button
                      className="card-action-btn"
                      onClick={() => setCockpitApiPanelAccountId(account.id)}
                      title={t("codex.cockpitApi.servicePanel", "服务面板")}
                    >
                      <Database size={14} />
                    </button>
                  )}
                  <button
                    className="card-action-btn"
                    onClick={() => openTagModal(account.id)}
                    title={t("accounts.editTags", "编辑标签")}
                  >
                    <Tag size={14} />
                  </button>
                  {!isApiKeyAccount && !isNewApiAccount && (
                    <button
                      className={`card-action-btn ${hasCodexAccountNoteDetails(account) ? "active" : ""}`}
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
                    <button
                      className="card-action-btn"
                      onClick={() => openApiKeyCredentialsModal(account)}
                      title={t("instances.actions.edit", "编辑")}
                    >
                      <Pencil size={14} />
                    </button>
                  )}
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
                  </button>
                  {!isPendingOAuthAccount &&
                    (!isApiKeyAccount ||
                      (isNewApiAccount && !hideRelayQuota) ||
                      canRefreshApiKeyUsage(account, apiKeyUsageProvider)) && (
                      <button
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
                    )}
                  <button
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
                  <button
                    className="card-action-btn danger"
                    onClick={() => handleDelete(account.id)}
                    title={t("common.recycleBin.move")}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              </div>
            </div>
          </AccountCard>
        );
      });
  
    const renderLocalAccessInlineCard = () => {
      if (!localAccessEntryVisible) {
        return null;
      }
  
      const isGridLocalAccessCard = overviewLayoutMode === "grid";
      const showLocalAccessDetails = isGridLocalAccessCard
        ? true
        : localAccessDetailsExpanded;
      const baseUrl = resolveLocalAccessBaseUrl();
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
      const localAccessBoundOAuthNeedsReauth = Boolean(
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
      const quotaRuntimeLine = quotaReserveStatus ? [
        (localAccessCollection?.gatewayMode ?? "native") === "native"
          ? t("codex.localAccess.oauthBinding.quotaInFlight", { count: quotaReserveStatus.inFlight ?? 0 }) : null,
        quotaReserveStatus.strict
          ? `${t("codex.localAccess.oauthBinding.safetyMargin")} ${quotaReserveStatus.safetyMarginPercent} ${t("codex.localAccess.oauthBinding.safetyMarginUnit")}` : null,
        quotaReserveStatus.awaitingConfirmation
          ? t("codex.localAccess.oauthBinding.quotaWaiting")
          : !quotaReserveStatus.snapshotFresh
            ? t("codex.localAccess.oauthBinding.quotaStale")
            : quotaReserveStatus.blocked ? t("codex.localAccess.oauthBinding.quotaProtected") : null,
        quotaReserveStatus.snapshotUpdatedAt
          ? t("codex.localAccess.oauthBinding.quotaUpdated", { time: new Date(quotaReserveStatus.snapshotUpdatedAt * 1000).toLocaleTimeString() }) : null,
      ].filter(Boolean).join(" · ") : null;
      const localAccessStatusTone = resolveCodexLocalAccessRuntimeStatus(
        localAccessCollection,
        localAccessState,
      );
      const localAccessStatusText = t(CODEX_LOCAL_ACCESS_STATUS_KEYS[localAccessStatusTone]);
      const isLocalAccessCurrent = localAccessLaunchCurrent;
      const localAccessMemberCountLabel = t("codex.localAccess.accountCount", {
        count: localAccessState?.memberCount ?? 0,
        defaultValue: "{{count}} 个账号",
      });
      return (
        <div
          key="codex-local-access-card"
          className={`codex-account-card folder-inline-card codex-local-access-card codex-local-access-card--${overviewLayoutMode} ${
            isLocalAccessCurrent ? "current" : ""
          } ${showLocalAccessDetails ? "is-expanded" : "is-collapsed"}`}
        >
          <div className="folder-inline-header codex-local-access-header">
            {isGridLocalAccessCard ? (
              <>
                <div className="folder-inline-info">
                  <div className="codex-local-access-title-row">
                    <span className="codex-local-access-current-mode">
                      {t("codex.localAccess.title", "API 服务")}
                    </span>
                  </div>
                </div>
              </>
            ) : (
              <div
                className="codex-local-access-summary-trigger"
                role="button"
                tabIndex={0}
                onClick={() =>
                  setLocalAccessDetailsExpanded((current) => !current)
                }
                onKeyDown={(event) => {
                  if (event.key !== "Enter" && event.key !== " ") return;
                  event.preventDefault();
                  setLocalAccessDetailsExpanded((current) => !current);
                }}
                title={
                  showLocalAccessDetails
                    ? t("codex.localAccess.collapseDetails", "收起详情")
                    : t("codex.localAccess.expandDetails", "展开详情")
                }
              >
                <div className="folder-inline-info">
                  <div className="codex-local-access-title-row">
                    <span className="codex-local-access-current-mode">
                      {t("codex.localAccess.title", "API 服务")}
                    </span>
                    <span className="codex-local-access-summary-text">
                      {localAccessMemberCountLabel}
                    </span>
                  </div>
                </div>
              </div>
            )}
            <div className="codex-local-access-header-actions">
              <button
                type="button"
                className={`codex-local-access-instance-gateways${
                  instanceGatewaySummary.issues > 0 ? " has-issue" : ""
                }${instanceGatewaySummary.total === 0 ? " is-empty" : ""}`}
                onClick={openInstanceGateways}
                title={t("codex.instanceGateways.title", "实例网关")}
                aria-label={t("codex.instanceGateways.title", "实例网关")}
              >
                {instanceGatewaysLoading ? (
                  <RefreshCw size={12} className="loading-spinner" />
                ) : (
                  <Waypoints size={13} />
                )}
                <span>
                  {instanceGatewaySummary.total > 0
                    ? t("codex.instanceGateways.entryCount", {
                        count: instanceGatewaySummary.total,
                        defaultValue: "实例网关 {{count}}",
                      })
                    : t("codex.instanceGateways.entry", "实例网关")}
                </span>
                {instanceGatewaySummary.issues > 0 && (
                  <span className="codex-local-access-instance-gateways-issue">
                    {t("codex.instanceGateways.issueCount", {
                      count: instanceGatewaySummary.issues,
                      defaultValue: "{{count}} 异常",
                    })}
                  </span>
                )}
              </button>
              {isLocalAccessCurrent && (
                <span className="current-tag">{t("codex.current", "当前")}</span>
              )}
              <span
                className={`codex-local-access-status ${localAccessStatusTone}`}
              >
                {localAccessStatusText}
              </span>
              {!isGridLocalAccessCard && (
                <button
                  type="button"
                  className="folder-icon-btn codex-local-access-toggle-btn"
                  onClick={() =>
                    setLocalAccessDetailsExpanded((current) => !current)
                  }
                  title={
                    showLocalAccessDetails
                      ? t("codex.localAccess.collapseDetails", "收起详情")
                      : t("codex.localAccess.expandDetails", "展开详情")
                  }
                  aria-label={
                    showLocalAccessDetails
                      ? t("codex.localAccess.collapseDetails", "收起详情")
                      : t("codex.localAccess.expandDetails", "展开详情")
                  }
                >
                  <ChevronRight
                    size={16}
                    className={`codex-local-access-toggle-icon ${
                      showLocalAccessDetails ? "is-open" : ""
                    }`}
                  />
                </button>
              )}
              <button
                type="button"
                className="folder-icon-btn codex-local-access-close-btn"
                onClick={() => void handleHideLocalAccessEntry()}
                title={t(
                  "codex.localAccess.hideEntryAction",
                  "关闭 API 服务入口",
                )}
                aria-label={t(
                  "codex.localAccess.hideEntryAction",
                  "关闭 API 服务入口",
                )}
              >
                <X size={14} />
              </button>
            </div>
          </div>
          <div className="account-sub-line"><CodexAccountProxyButton account={apiServiceProxyAccount(t("codex.localAccess.title"))} /></div>
          <CodexAccountProxyCard account={apiServiceProxyAccount(t("codex.localAccess.title"))} placement="summary" />
          <CodexAccountProxyCard account={apiServiceProxyAccount(t("codex.localAccess.title"))} placement="detailed" />
          {showLocalAccessDetails && (
            <>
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
                    {baseUrl || "-"}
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
                <div className="account-sub-line codex-provider-inline-line codex-oauth-binding-line codex-local-access-oauth-line">
                  <span
                    className="codex-login-subline codex-provider-inline-text"
                    title={localAccessOAuthBindingLine}
                  >
                    {localAccessOAuthBindingLine}
                  </span>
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
                {quotaRuntimeLine && <div className="codex-local-access-quota-runtime">{quotaRuntimeLine}</div>}
                {quotaReserveWarningLine && (
                  <div
                    className={`codex-local-access-quota-reserve-warning ${
                      quotaReserveStatus?.blocked ? "is-blocked" : "is-near"
                    }`}
                    title={t(
                      "codex.localAccess.oauthBinding.quotaReserveDesc",
                      "API 服务仅在 5 小时和周剩余额度均高于保留值时使用该 OAuth 账号。",
                    )}
                  >
                    <CircleAlert size={13} />
                    <span>{quotaReserveWarningLine}</span>
                  </div>
                )}
              </div>
  
              {(localAccessQuotaPreviewItems.length > 0 || localAccessQuotaPoolSummary.platforms.length > 0) && (
                <div
                  className="codex-local-access-pool-row"
                  aria-label={localAccessQuotaPoolLabels.title}
                >
                  {localAccessQuotaPreviewItems.map((item) => (
                    <div key={item.key} className="codex-local-access-pool-pill">
                      <strong>
                        {formatCodexQuotaPoolPlanLabel(item, t('chatgptPlan.officialFlow.badge'), { pending: t('chatgptPlan.officialFlow.bindingChecking'), invalid: t('chatgptPlan.officialFlow.bindingInvalid') })} ({item.count})
                      </strong>
                      {item.windows.map((window) => (
                        <span key={window.key}>
                          {formatCodexQuotaPoolWindowLabel(
                            window.label,
                            localAccessQuotaPoolLabels.weekly,
                          )}{" "}
                          {formatCodexQuotaPoolPercent(window.percentage)}
                        </span>
                      ))}
                    </div>
                  ))}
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
                <CodexServiceEmptyMembers onManage={openLocalAccessMemberPicker} disabled={localAccessBusy} />
              )}
              {localAccessAccountPoolHealthSummary.total > 0 && (
                <button
                  type="button"
                  className={`codex-local-access-health-summary${
                    localAccessAccountPoolHealthHasIssue ? " has-issue" : ""
                  }`}
                  title={t("codex.localAccess.accountPoolHealth.detail", {
                    available: localAccessAccountPoolHealthSummary.available,
                    total: localAccessAccountPoolHealthSummary.total,
                    abnormal: localAccessAccountPoolHealthSummary.abnormal,
                    cooldown: localAccessAccountPoolHealthSummary.cooldown,
                    missing: localAccessAccountPoolHealthSummary.missing,
                    authError: localAccessAccountPoolHealthSummary.authError,
                    quotaLimited:
                      localAccessAccountPoolHealthSummary.quotaLimited,
                    defaultValue:
                      "可用 {{available}}/{{total}}，异常 {{abnormal}}，冷却 {{cooldown}}，缺失 {{missing}}，鉴权 {{authError}}，额度 {{quotaLimited}}",
                  })}
                  onClick={() => setShowLocalAccessHealthModal(true)}
                  aria-label={t(
                    "codex.localAccess.accountPoolHealth.openDetails",
                    "查看异常账号详情",
                  )}
                >
                  <span className="codex-local-access-health-summary-title">
                    {t("codex.localAccess.accountPoolHealth.title", "账号状态")}
                  </span>
                  <span className="codex-local-access-health-summary-value">
                    {localAccessAccountPoolHealthSummary.available ===
                    localAccessAccountPoolHealthSummary.total &&
                    localAccessAccountPoolHealthSummary.abnormal === 0 &&
                    localAccessAccountPoolHealthSummary.cooldown === 0
                      ? t("codex.localAccess.accountPoolHealth.allAvailable", {
                          count: localAccessAccountPoolHealthSummary.total,
                          defaultValue: "全部可用 {{count}}",
                        })
                      : t("codex.localAccess.accountPoolHealth.availableRatio", {
                          available:
                            localAccessAccountPoolHealthSummary.available,
                          total: localAccessAccountPoolHealthSummary.total,
                          defaultValue: "可用 {{available}}/{{total}}",
                        })}
                  </span>
                  {(localAccessAccountPoolHealthSummary.abnormal > 0 ||
                    localAccessAccountPoolHealthSummary.cooldown > 0) && (
                    <span className="codex-local-access-health-summary-value">
                      {t("codex.localAccess.accountPoolHealth.issueSummary", {
                        abnormal: localAccessAccountPoolHealthSummary.abnormal,
                        cooldown: localAccessAccountPoolHealthSummary.cooldown,
                        defaultValue: "异常 {{abnormal}} · 冷却 {{cooldown}}",
                      })}
                    </span>
                  )}
                  {Boolean(localAccessCollection?.pausedAccountIds?.length) && (
                    <span className="codex-local-access-health-summary-value">
                      {t('codex.localAccess.accountPoolHealth.paused')} {new Set(
                        localAccessCollection?.pausedAccountIds?.map((id) =>
                          localAccessState?.serviceMembers?.find((member) => member.accountId === id)?.sourceAccountId
                            ?? localAccessCollection.officialAccountSourceIds?.[id] ?? id),
                      ).size}
                    </span>
                  )}
                </button>
              )}
  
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
  
              <div className="codex-card-bottom codex-local-access-card-bottom">
                <span className="card-date">
                  {t("codex.localAccess.footerHint", {
                    scope: localAccessScopeLabel,
                    defaultValue: "监听范围：{{scope}}",
                  })}
                </span>
                <CodexSpeedControl scope="api" disabled={localAccessBusy || localAccessStarting}
                  onError={(text) => setMessage(text ? { text, tone: "error" } : null)} />
                <div
                  className={`card-footer codex-local-access-footer ${
                    importApiServiceGuideCount !== null &&
                    !batchImportOpen &&
                    !externalImportProgress.visible
                      ? "has-import-guide"
                      : ""
                  }`}
                >
                  <div className="card-actions">
                    <button
                      className="card-action-btn"
                      onClick={openLocalAccessMemberPicker}
                      title={t("common.shared.addAccount", "添加账号")}
                      disabled={localAccessBusy}
                    >
                      <FolderPlus size={14} />
                    </button>
                    <button
                      className="card-action-btn"
                      onClick={() => void handleLaunchLocalAccessCli()}
                      title={t("common.cliQuickLaunch", "CLI 快速启动")}
                      disabled={
                        localAccessBusy ||
                        !localAccessCollection ||
                        cliLaunchingAccountId === CODEX_API_SERVICE_BIND_ID
                      }
                    >
                      {cliLaunchingAccountId === CODEX_API_SERVICE_BIND_ID ? (
                        <RefreshCw size={14} className="loading-spinner" />
                      ) : (
                        <Terminal size={14} />
                      )}
                    </button>
                    <button
                      className="card-action-btn"
                      onClick={openLocalAccessPanel}
                      title={t("codex.localAccess.dashboardAction", "服务面板")}
                      disabled={localAccessBusy}
                    >
                      <Database size={14} />
                    </button>
                    <button
                      className="card-action-btn"
                      onClick={openCodexApiServicePage}
                      title={t("codex.apiService.openPage", "进入 API 服务")}
                      disabled={localAccessBusy}
                    >
                      <ExternalLink size={14} />
                    </button>
                    <button
                      className="card-action-btn"
                      onClick={() => void handleQuickRefreshLocalAccessQuota()}
                      title={t("common.shared.refreshQuota", "刷新配额")}
                      disabled={localAccessBusy || !localAccessCollection}
                    >
                      <RotateCw
                        size={14}
                        className={localAccessRefreshing ? "loading-spinner" : ""}
                      />
                    </button>
                    <div className="codex-import-api-service-guide-anchor">
                      {importApiServiceGuideCount !== null &&
                        !batchImportOpen &&
                        !externalImportProgress.visible && (
                          <div
                            className="codex-local-access-gateway-guide codex-import-api-service-anchor-guide"
                            role="dialog"
                            aria-label={t(
                              "codex.importApiService.guideTitle",
                              "账号已加入 API 服务",
                            )}
                            onClick={(event) => event.stopPropagation()}
                          >
                            <button
                              type="button"
                              className="codex-local-access-gateway-guide-close"
                              onClick={() => setImportApiServiceGuideCount(null)}
                              aria-label={t("common.close", "关闭")}
                            >
                              <X size={12} />
                            </button>
                            <div className="codex-local-access-gateway-guide-title">
                              {t(
                                "codex.importApiService.guideTitle",
                                "账号已加入 API 服务",
                              )}
                            </div>
                            <p>
                              {t(
                                "codex.importApiService.guideDescription",
                                "已将 {{count}} 个账号加入 API 服务。点击“启动 API 服务”即可切换并使用。",
                              ).replace(
                                "{{count}}",
                                String(importApiServiceGuideCount),
                              )}
                            </p>
                            <button
                              type="button"
                              className="codex-local-access-gateway-guide-action"
                              onClick={() => setImportApiServiceGuideCount(null)}
                            >
                              {t("codex.importApiService.later", "稍后")}
                            </button>
                          </div>
                        )}
                      <button
                        className="card-action-btn success"
                        onClick={() => {
                          setImportApiServiceGuideCount(null);
                          restoreLaunchPreviewInstanceId(
                            CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY,
                          );
                          setLocalAccessLaunchPreviewOpen(true);
                        }}
                        title={t(
                          "codex.localAccess.activateAction",
                          "启动 API 服务",
                        )}
                        disabled={localAccessBusy || !localAccessCollection}
                      >
                        {localAccessStarting ? (
                          <RefreshCw size={14} className="loading-spinner" />
                        ) : (
                          <Play size={14} />
                        )}
                      </button>
                    </div>
                    <button
                      className={`card-action-btn ${localAccessCollection?.enabled ? "" : "success"}`}
                      onClick={() => void handleQuickToggleLocalAccessEnabled()}
                      title={
                        localAccessCollection?.enabled
                          ? t("codex.localAccess.disableService", "停用服务")
                          : t("codex.localAccess.enableService", "启用服务")
                      }
                      disabled={localAccessBusy || !localAccessCollection}
                    >
                      <Power size={14} />
                    </button>
                  </div>
                </div>
              </div>
            </>
          )}
        </div>
      );
    };
  
    const renderInlineFolderCards = () => {
      const cards: ReactElement[] = [];
      const localAccessCard = renderLocalAccessInlineCard();
      if (localAccessCard) {
        cards.push(localAccessCard);
      }
      return cards.length > 0 ? cards : null;
    };
  
    const renderTableRows = (items: typeof filteredAccounts, groupKey?: string) =>
      items.map((account) => {
        if (acpSource(account)) return (
          <CodexPlatformAccount key={groupKey ? groupKey + '-' + account.id : account.id}
            account={account} view="table" current={overviewCurrentAccountId === account.id} selected={selected.has(account.id)}
            mask={maskAccountText} onToggle={() => handleToggleOverviewAccount(account.id)}
            onLaunch={() => void handleSwitch(account.id)} onDelete={() => handleDelete(account.id)}
          />
        );
        const presentation = resolvePresentation(account);
        const meta = resolveAccountMeta(account);
        const isCurrent = overviewCurrentAccountId === account.id;
        const isApiKeyAccount = isCodexApiKeyAccount(account);
        const isCockpitAccount = isApiKeyAccount && Boolean(apiKeyUsageMap[account.id]?.summary?.cockpit);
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
        const signInLine = `${meta.signedInWithText} | ${accountIdLabel}: ${accountIdText}`;
        const apiProviderName = resolveApiProviderDisplayName(account);
        const apiProviderLine = `${t("codex.api.provider.label", "供应商")}：${apiProviderName}`;
        const apiBaseUrlText = resolveAccountUsageBaseUrl(account) || "-";
        const apiBaseUrlLine = `${t("codex.api.baseUrl", "Base URL")}：${apiBaseUrlText}`;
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
            providerName: isSponsorApiKeyAccount ? apiProviderName : undefined,
          },
        );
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
                    <span
                      className={`account-email-text ${isApiKeyAccount ? "editable" : ""}`}
                      title={maskAccountText(presentation.displayName)}
                      onDoubleClick={() => handleAccountNameDoubleClick(account)}
                    >
                      {maskAccountText(presentation.displayName)}
                    </span>
                  )}
                  {isCurrent && (
                    <span className="mini-tag current">
                      {t("codex.current", "当前")}
                    </span>
                  )}
                </div>
                {renderAccountRefreshFeedback(account.id)}
                {renderWakeupResult(account.id)}
                {(meta.accountContextText ||
                  isInLocalAccess ||
                  (!isApiKeyAccount && hasCodexAccountNoteDetails(account)) ||
                  resetCreditControls || canUseCodexAccountProxy(account) || isApiKeyAccount) && (
                  <div className="account-sub-line codex-account-meta-inline">
                    {meta.accountContextText && (
                      <span
                        className="codex-login-subline"
                        title={meta.accountContextText}
                      >
                        Team Name：{meta.accountContextText}
                      </span>
                    )}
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
                    <CodexQuotaMiniRows items={account.plan_type === 'self_serve_business_usage_based' ? [] : quotaItems} account={account} t={t} />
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
                {!isPendingOAuthAccount &&
                  (!isApiKeyAccount ||
                    (isNewApiAccount && !hideRelayQuota) ||
                    canRefreshApiKeyUsage(account, apiKeyUsageProvider)) && (
                    <button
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
                <ResponsiveDisclosure variant="row">
                  {renderAddLocalAccessAccountButton(account, "action-btn")}
                  {isNewApiAccount && (
                    <button
                      className="action-btn"
                      onClick={() => setCockpitApiPanelAccountId(account.id)}
                      title={t("codex.cockpitApi.servicePanel", "服务面板")}
                    >
                      <Database size={14} />
                    </button>
                  )}
                  <button
                    className="action-btn"
                    onClick={() => openTagModal(account.id)}
                    title={t("accounts.editTags", "编辑标签")}
                  >
                    <Tag size={14} />
                  </button>
                  {!isApiKeyAccount && !isNewApiAccount && (
                    <button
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
                    <button
                      className="action-btn"
                      onClick={() => openApiKeyCredentialsModal(account)}
                      title={t("instances.actions.edit", "编辑")}
                    >
                      <Pencil size={14} />
                    </button>
                  )}
                  <button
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
                  <button
                    className="action-btn danger"
                    onClick={() => handleDelete(account.id)}
                    title={t("common.recycleBin.move")}
                  >
                    <Trash2 size={14} />
                  </button>
                </ResponsiveDisclosure>
              </div>
            </td>
          </tr>
        );
      });
  
    const renderGroupTableRows = () => null;
  
    const inlineFolderCards = renderInlineFolderCards();
    const hasGroupEntryCards = Boolean(
      inlineFolderCards && inlineFolderCards.length > 0,
    );
    const showOverviewSelectionBar = paginatedAccounts.length > 0;
    const externalImportRunning = [
      "receiving",
      "fetching",
      "parsing",
      "importing",
      "refreshing",
    ].includes(externalImportProgress.status);
    const externalImportStepIndex = (() => {
      switch (externalImportProgress.status) {
        case "receiving":
          return 0;
        case "fetching":
          return 1;
        case "parsing":
          return 2;
        case "importing":
          return 3;
        case "refreshing":
          return 4;
        case "success":
        case "partial":
        case "error":
          return 5;
        default:
          return -1;
      }
    })();
    const externalImportSteps = [
      t("common.shared.externalImport.stepReceive", "接收导入请求"),
      t("common.shared.externalImport.stepFetch", "获取导入包"),
      t("common.shared.externalImport.stepParse", "解析 Codex JSON"),
      t("common.shared.externalImport.stepImport", "导入账号"),
      t("common.shared.externalImport.stepRefresh", "刷新账号列表"),
    ];
    const externalImportPercent = Math.max(
      0,
      Math.min(100, Math.round(externalImportProgress.progress)),
    );
    const handleCopyExternalImportErrors = async () => {
      const content = externalImportProgress.failures
        .map((item) => `${item.index}. ${item.label}: ${item.error}`)
        .join("\n");
      if (!content) return;
      await navigator.clipboard.writeText(content).catch(() => {});
      setMessage({
        text: t("common.shared.externalImport.copied", "已复制"),
        tone: "success",
      });
    };
    const handleViewExternalImportAccounts = () => {
      setActiveTab("overview");
      closeExternalImportProgressModal();
    };

    useEffect(() => {
      if (externalImportRunning) {
        setExternalImportSyncError(null);
      }
    }, [externalImportRunning]);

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
          <div
            className={summary?.cockpit ? "modal-content codex-remote-key-modal" : "modal-content cockpit-api-panel-modal codex-api-key-usage-detail-modal"}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header cockpit-api-panel-header">
              <div>
                <h2>{t("codex.modelProviders.usage.detailTitle", "服务面板")}</h2>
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
              <section className="cockpit-api-connection-card">
                <div className="cockpit-api-connection-row">
                  <span>{t("codex.localAccess.baseUrl", "地址")}</span>
                  <code title={baseUrl}>{baseUrl}</code>
                  <button
                    type="button"
                    className="folder-icon-btn cockpit-api-icon-btn"
                    onClick={() =>
                      void navigator.clipboard.writeText(baseUrl).catch(() => {})
                    }
                    title={t("common.copy", "复制")}
                  >
                    <Copy size={14} />
                  </button>
                </div>
                <div className="cockpit-api-connection-row">
                  <span>{t("codex.localAccess.apiKey", "密钥")}</span>
                  <code title={visible ? account.openai_api_key || "" : ""}>
                    {apiKeyDisplay}
                  </code>
                  <div className="cockpit-api-connection-actions">
                    <button
                      type="button"
                      className="folder-icon-btn cockpit-api-icon-btn"
                      onClick={() => toggleAccountApiKeyVisible(account.id)}
                      title={
                        visible
                          ? t("codex.localAccess.hideKey", "隐藏密钥")
                          : t("codex.localAccess.showKey", "显示密钥")
                      }
                    >
                      {visible ? <EyeOff size={14} /> : <Eye size={14} />}
                    </button>
                    <button
                      type="button"
                      className="folder-icon-btn cockpit-api-icon-btn"
                      onClick={() =>
                        void navigator.clipboard
                          .writeText(account.openai_api_key || "")
                          .catch(() => {})
                      }
                      title={t("common.copy", "复制")}
                      disabled={!account.openai_api_key}
                    >
                      <Copy size={14} />
                    </button>
                  </div>
                </div>
              </section>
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
          </div>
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
          <div
            className="modal-content cockpit-api-panel-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header cockpit-api-panel-header">
              <div>
                <h2>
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
              <section className="cockpit-api-connection-card">
                <div className="cockpit-api-connection-row">
                  <span>{t("codex.localAccess.baseUrl", "地址")}</span>
                  <code title={baseUrl}>{baseUrl}</code>
                  <button
                    type="button"
                    className="folder-icon-btn cockpit-api-icon-btn"
                    onClick={() =>
                      void navigator.clipboard.writeText(baseUrl).catch(() => {})
                    }
                    title={t("common.copy", "复制")}
                  >
                    <Copy size={14} />
                  </button>
                </div>
                <div className="cockpit-api-connection-row">
                  <span>{t("codex.localAccess.apiKey", "密钥")}</span>
                  <code title={visible ? account.openai_api_key || "" : ""}>
                    {apiKeyDisplay}
                  </code>
                  <div className="cockpit-api-connection-actions">
                    <button
                      type="button"
                      className="folder-icon-btn cockpit-api-icon-btn"
                      onClick={() => toggleAccountApiKeyVisible(account.id)}
                      title={
                        visible
                          ? t("codex.localAccess.hideKey", "隐藏密钥")
                          : t("codex.localAccess.showKey", "显示密钥")
                      }
                    >
                      {visible ? <EyeOff size={14} /> : <Eye size={14} />}
                    </button>
                    <button
                      type="button"
                      className="folder-icon-btn cockpit-api-icon-btn"
                      onClick={() =>
                        void navigator.clipboard
                          .writeText(account.openai_api_key || "")
                          .catch(() => {})
                      }
                      title={t("common.copy", "复制")}
                      disabled={!account.openai_api_key}
                    >
                      <Copy size={14} />
                    </button>
                  </div>
                </div>
              </section>
  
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
          </div>
        </div>
      );
    };
  return {
    externalImportPercent,
    externalImportRunning,
    externalImportStepIndex,
    externalImportSteps,
    handleCopyExternalImportErrors,
    handleViewExternalImportAccounts,
    hasGroupEntryCards,
    inlineFolderCards,
    renderApiKeyUsageDetailModal,
    renderCockpitApiServicePanel,
    renderCompactRows,
    renderGridCards,
    renderGroupTableRows,
    renderTableRows,
    showOverviewSelectionBar,
  };
}
