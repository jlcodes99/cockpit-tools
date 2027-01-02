import { useDialogControls } from '../hooks/useDialogControls';
import { ServiceBrief, ServiceUsage, ModelList, KeyIndex } from '../components/workspace/features/ServiceActivity';
import { WorkspaceProtocolExample } from '../components/workspace/WorkspaceProtocolExample';
import { QuickActions } from '../components/quick-actions/QuickActions';
import { CodexKeyMonthlyTokenAlert } from '../components/codex/CodexKeyMonthlyTokenAlert';
import { CodexClaudeCodeSettings } from "../components/codex/CodexClaudeCodeSettings";
import { CodexApiModelRefreshButton } from "../components/codex/CodexApiModelRefreshButton";
import { appendClaudeCodeModelAliases } from "../utils/codexServiceModelAliases";
import { ModalErrorMessage } from "../components/ModalErrorMessage";
import { CodexKeyBudgetEditor, CodexKeyBudgetSummary } from '../components/codex/CodexKeyBudgetEditor';
import { useChatGptPlanOverview } from "../hooks/useChatGptPlanOverview";
import { CodexServiceUsageTable } from "../components/codex/CodexServiceUsageTable";
import { CodexApiServiceAccountLabel, CodexApiServiceKey } from "../components/codex/CodexApiServiceFields";
import { codexServiceDisplayRows } from "../utils/chatgptPlanOverview";
import { countCodexServiceSourceAccounts } from "../utils/codexServiceMemberView";
import { aggregateCodexServiceAccountStats, codexServiceAccountSources } from "../utils/codexServiceAccountStats";
import { formatAccountPoolHealthDetail, summarizeAccountPoolHealth } from "../components/codex/codexLocalAccessModalModel";
import { CodexPoolAccountCard } from "../components/codex/CodexPoolAccountCard";
import { CodexPoolAccountConcurrency } from "../components/codex/CodexPoolAccountConcurrency";
import { CodexLargeUploadQueue } from "../components/codex/CodexLargeUploadQueue";
import { CodexAcpSessions } from "../components/codex/CodexAcpSessions";
import { WorkbuddyCliBadge } from "../components/codex/WorkbuddyCliBadge";
import { CodexPoolQuotaFloor } from "../components/codex/CodexPoolQuotaFloor";
import { CodexModelPriceEditor } from "../components/codex/CodexModelPriceEditor";
import { CodexPoolMemberSpeed } from "../components/codex/CodexPoolMemberSpeed";
import { CodexPredictionChoice, CodexPredictionDefaults, useCodexPredictionRules } from "../components/codex/CodexAppEnhancementSettings";
import { CodexServiceEmptyMembers } from "../components/codex/CodexServiceEmptyMembers";
import { AcpRuntimeHelp } from "../components/codex/AcpRuntimeHelp";
import { acpRuntimeMembers } from "../utils/acpRuntime";
import { CodexApiRequestLogs } from "./CodexApiRequestLogs";
import { SwitchNoticeSelect } from "../components/codex/SwitchNoticeSelect";
import { CodexKeyReasoningLimitEditor } from "../components/codex/CodexKeyReasoningLimitEditor";
import { CodexKeyModelAllowlistEditor } from "../components/codex/CodexKeyModelAllowlistEditor";
import { useMemo, useState } from "react";
import { DialogSectionNav } from "../components/DialogSectionNav";
import { CodexReceiveTimeoutField } from "../components/codex/CodexReceiveTimeoutField";
import { CodexOverloadHistory, useCodexOverloadCounts } from "./CodexOverloadHistory";
import { isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexChatgptPlanAccount, isCodexWebSessionAccount } from "../types/codex";
import { formatCodexGatewayModeError } from "../utils/codexGatewayError";
import { CodexSessionIdentityMappingControl } from "../components/codex/CodexSessionIdentityMappingControl";
import { CodexChatHistoryControl, CodexChatToolSearchControl } from "../components/codex/CodexChatToolSearchControl";
import { CodexSpeedControl } from "../components/codex/CodexSpeedControl";
import { Activity, BadgeDollarSign, ChevronDown, Check, CircleAlert, Copy, FolderPlus, Pin, PinOff, Play, Plus, Power, RefreshCw, Route, ShieldCheck, SlidersHorizontal, Trash2, Undo2, Wrench, X } from "lucide-react";
import { CodexIcon } from "../components/icons/CodexIcon";
import { AccountPageHeader } from '../components/platform/AccountPageHeader';
import { PlatformGroupSwitcher } from "../components/platform/PlatformGroupSwitcher";
import { resolveGroupChildName } from "../stores/usePlatformLayoutStore";
import { getPlatformLabel } from "../utils/platformMeta";
import { isCodexApiKeyScopeAccountActive, selectCodexApiKeyScopeAccounts } from "../utils/codexApiKeyAccountScope";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { buildCodexAccountPresentation } from "../presentation/platformAccountPresentation";
import { formatCodexQuotaPoolPlanLabel, formatCodexQuotaPoolPercent, formatCodexQuotaPoolWindowLabel } from "../utils/codexQuotaPool";
import { CodexServiceProviderQuotaRows } from "../components/codex/CodexServiceProviderQuotaRows";
import { CodexAcpPoolQuota } from "../components/codex/CodexAcpPoolQuota";
import { CODEX_LOCAL_ACCESS_STATUS_KEYS, resolveCodexLocalAccessRuntimeStatus } from "../utils/codexLocalAccessStatus";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { CodexLocalAccessModal } from "../components/CodexLocalAccessModal";
import { CodexApiServiceTestDialog } from "../components/codex/CodexApiServiceTestDialog";
import { CodexImageForwardConfig } from "../components/CodexImageForwardConfig";
import { CodexCompactionModelSelect } from "../components/codex/CodexCompactionModel";
import { CodexImageModelSelect } from "../components/CodexImageModelConfig";
import { CodexAccountPoolHealthModal } from "../components/CodexAccountPoolHealthModal";
import { CodexCleanupRevokedMembersModal } from "../components/codex/CodexCleanupRevokedMembersModal";
import { CodexNamedAccountPools } from "../components/codex/CodexNamedAccountPools";
import { CodexStatsRangePicker } from "../components/CodexStatsRangePicker";
import { CodexApiServiceAddAccount } from "../components/codex/CodexApiServiceAddAccount";
import { requestCodexOpenAddAccount } from "../utils/codexAddAccountRequest";
import { codexApiKeyInspectionCardId } from "../hooks/useCodexApiKeyInspection";
import { isCodexGatewayKeyRecoveryError } from "../utils/codexGatewayKeyRecovery";
import type {
  CodexLocalAccessCustomRoutingRule,
  CodexLocalAccessScope,
  CodexLocalAccessUsageStats,
} from "../types/codexLocalAccess";
import "./CodexApiServicePage.css";
import type {
  CopyField,
  useCodexApiServicePageController,
} from "./CodexApiServicePage";

export type CodexApiServiceViewProps = ReturnType<typeof useCodexApiServicePageController> & { active: boolean };

/** 渲染 CodexApiServicePage 的界面；业务状态与动作统一由 Controller 提供。 */
export function CodexApiServiceView(props: CodexApiServiceViewProps) {
  const {
    accessScope,
    inspectionNoticeKey,
    dismissInspectionNotice,
    accessScopeOptions,
    accountConcurrencyWaitDraft,
    accountModelMappingDrafts,
    accountModelMappingError,
    accountModelMappingsOpen,
    accountModelRuleAllSelected,
    accountModelRuleBulkText,
    accountModelRuleCount,
    accountModelRuleDrafts,
    accountModelRuleSelected,
    accountModelRulesOpen,
    accountModelRuleError,
    accounts,
    accountsLoaded,
    healthAccounts,
    unconfirmedAccountIds,
    activating,
    activeTab,
    addAccountModelMappingRow,
    addressKind,
    apiKeyDrafts,
    apiKeyHasFixedAccountScope,
    apiKeyInheritsAccountPool,
    apiKeyPolicyDraftFromValue,
    apiKeyPolicyDraftIsDirty,
    apiKeyPolicyDrafts,
    apiKeyStatsById,
    apiServiceIsCurrent,
    applyTimeoutPreset,
    autoRemoveReauthSaving,
    baseUrl,
    busy: controllerBusy,
    cleanupRevokedBusy,
    cleanupRevokedMembers,
    cleanupRevokedModalOpen,
    clearTestChat,
    clientBaseUrlHost,
    clientBaseUrlHostOptions,
    collection,
    compatibilityExamples,
    cooldownCount,
    copiedField,
    currentGroup,
    currentPlatformId,
    disableCoolingDraft,
    displayBaseUrl,
    error,
    excludedModelsText,
    expandedApiKeyPolicyIds,
    fillDeepSeekAccountModelMappings,
    formatInputTextCoverage,
    formatCompactNumber,
    formatDateTime,
    formatLatencyMs,
    formatUsdCost,
    groups,
    handleActivateService,
    handleApplyAccountModelRuleBulk,
    handleClearStats,
    handleRefreshStatsDetails,
    handleCloseAccountModelMappings,
    handleCloseAccountModelRules,
    handleCloseTestDialog,
    handleCopy,
    handleCreateApiKey,
    handleSaveAccountPool,
    handleDeleteAccountPool,
    handleDetachApiKeyAccountPool,
    handleCreateTimeoutPreset,
    handleCustomStatsRangeApply,
    handleDeleteApiKey,
    handleDeleteTimeoutPreset,
    openPortRecovery,
    handleOpenAccountModelMappings,
    handleOpenAccountModelRules,
    handleOpenPricingModal,
    handleOpenTestDialog,
    handleRecoverAccounts,
    handleConfirmCleanupRevokedMembers,
    handleToggleAutoRemoveReauthAccounts,
    handleRepriceRequestLogs,
    handleResetApiKeyPolicy,
    handleResetTimeoutDrafts,
    handleRestartSidecar,
    handleRotateApiKey,
    handleSaveAccountModelMappings,
    handleSaveAccountModelRules,
    handleSaveApiKeyLabel,
    handleSaveApiKeyPolicy,
    handleSaveMembersFromModal,
    handleAddGrokMemberToApiService,
    handleSaveModelPricings,
    handleSaveModelRules,
    handleSavePort,
    handleSaveProxy,
    handleSaveRoutingOptions,
    handleSaveTimeouts,
    handleSendTestChatMessage,
    handleSetApiKeyAccountPriority,
    handleStatsPresetChange,
    handleToggleApiKey,
    handleToggleEnabled,
    handleUpdateAccessScope,
    handleUpdateClientBaseUrlHost,
    handleUpdateRouting,
    handleUpdateTimeoutPreset,
    healthModalOpen,
    imageUnavailableCount,
    immediateSseResponseDraft,
    localAccessAccounts,
    mappingDraftsFromAccount,
    mappingMemberAccounts,
    maskAccountText,
    maxAccountConcurrencyDraft,
    maxConcurrentImageRequestsDraft,
    maxRetryCredentialsDraft,
    maxRetryIntervalDraft,
    memberAccountIds,
    memberAccounts,
    memberIds,
    memberModalOpen,
    memberView,
    compactionModel,
    setCompactionModel,
    modelAliasesText,
    modelIds,
    normalizeAddressKind,
    notice,
    parseModelRuleText,
    portInput,
    portKilling,
    pricingDrafts,
    pricingError,
    pricingIssue,
    pricingModalOpen,
    pricingRepriceActive,
    manualRepriceRunning,
    pricingRepricePercent,
    pricingRepriceProgress,
    pricingRepriceStatusText,
    proxyInput,
    quotaPoolSummary,
    reloadState,
    removeAccountModelMappingRow,
    statsDetailsRefreshing,
    resetPricingDraft,
    responsesWebsocketsEnabledDraft,
    chatClientToolSearchDraft, setChatClientToolSearchDraft,
    chatSkipOldReasoningDraft, setChatSkipOldReasoningDraft,
    routingOptions,
    routingSaving,
    routingStrategy,
    selectedModelId,
    selectedStatsRangeTitle,
    selectedStatsWindow,
    selectedTimeoutPresetId,
    selectedTimeoutPresetIsCustom,
    serviceTabs,
    sessionIdentityMappingEnabledDraft,
    sessionAffinityDraft,
    sessionAffinityTtlDraft,
    setAccountModelRuleBulkText,
    setAccountModelRuleDrafts,
    setAccountModelRuleSelected,
    setActiveTab,
    setAddressKind,
    setApiKeyDrafts,
    setApiKeyPolicyDrafts,
    setCleanupRevokedModalOpen,
    setAccountConcurrencyWaitDraft,
    setDisableCoolingDraft,
    setError,
    setExcludedModelsText,
    setHealthModalOpen,
    setImmediateSseResponseDraft,
    setMaxAccountConcurrencyDraft,
    setMaxConcurrentImageRequestsDraft,
    setSwitchNoticeModeDraft, switchNoticeModeDraft,
    setMaxRetryCredentialsDraft,
    setMaxRetryIntervalDraft,
    setMemberModalOpen,
    setModelAliasesText,
    setNotice,
    setPortInput,
    setPricingModalOpen,
    setProxyInput,
    setResponsesWebsocketsEnabledDraft,
    setSelectedModelId,
    setSessionIdentityMappingEnabledDraft,
    setSessionAffinityDraft,
    setSessionAffinityTtlDraft,
    setState,
    setStatsLogTab,
    setTestChatInput,
    setTimeoutPresetNameDraft,
    setTimeoutsError,
    setTimeoutsModalOpen,
    sidecarRestarting,
    state,
    stats,
    statsLogTab,
    statsLogTabs,
    statsRange,
    statsRangeError,
    statsTimeRange,
    switchOptions,
    t,
    testChatInput,
    testChatMessages,
    testChatScrollRef,
    testDialogError,
    testDialogOpen,
    testDialogRunning,
    testCatalog,
    timeoutDrafts,
    receiveTimeoutError,
    timeoutPresetNameDraft,
    timeoutPresetOptions,
    timeoutsError,
    timeoutsModalOpen,
    openTimeoutSettings,
    timeoutFocusField,
    timeoutFieldRef,
    toggleApiKeyPolicyExpanded,
    toggleStringSelection,
    updateAccountModelMappingDraft,
    updatePricingDraft,
    updateTimeoutDraft,
  } = props;

  const pricingDialog = useDialogControls(pricingModalOpen, () => setPricingModalOpen(false));
  const timeoutsDialog = useDialogControls(timeoutsModalOpen, () => setTimeoutsModalOpen(false));
  const rulesDialog = useDialogControls(accountModelRulesOpen, handleCloseAccountModelRules);
  const mappingDialog = useDialogControls(accountModelMappingsOpen, handleCloseAccountModelMappings);
  const [routing, setRouting] = useState(false);
  const predictions = useCodexPredictionRules(props.active && activeTab === 'accounts');
  const poolMemberIds = useMemo(() => new Set(collection?.accountIds), [collection?.accountIds]);
  const planGrants = useChatGptPlanOverview(collection?.accountIds, collection?.officialAccountBindings);
  const displayMemberAccounts = useMemo(() => codexServiceDisplayRows(memberAccounts), [memberAccounts]);
  const [overloadAccount, setOverloadAccount] = useState<{ id: string; name: string } | null>(null);
  const overload = useCodexOverloadCounts(statsTimeRange.startAt, statsTimeRange.endAt, props.active && (activeTab === "accounts" ||
    (activeTab === "logs" && statsLogTab === "accounts")));
  const showOverloadHistory = (id: string, name: string) => {
    setOverloadAccount({ id, name });
    setStatsLogTab("logs");
    setActiveTab("logs");
  };
  const accountStats = useMemo(() => aggregateCodexServiceAccountStats(selectedStatsWindow?.accounts ?? [], accounts,
    planGrants.accounts, planGrants.displaySourceIds), [selectedStatsWindow?.accounts, accounts, planGrants.accounts, planGrants.displaySourceIds]);
  const accountSources = useMemo(() => codexServiceAccountSources(accounts, planGrants.accounts, planGrants.displaySourceIds),
    [accounts, planGrants.accounts, planGrants.displaySourceIds]);
  const showHighTokenRequests = (account?: { id: string; name: string }) => {
    setOverloadAccount(null);
    if (!account) {
      props.openHighTokenRequests();
      return;
    }
    const source = accountSources.get(account.id) ?? account.id;
    const ids = [source, ...Array.from(accountSources).flatMap(([endpoint, owner]) => owner === source ? [endpoint] : [])];
    props.openHighTokenRequests({ ids: [...new Set(ids)], name: account.name });
  };
  const renderInputTextUsage = (usage?: CodexLocalAccessUsageStats) => {
    if (!usage?.inputText) return null;
    return <span title={formatInputTextCoverage(usage)}>
      {t("codex.apiService.logs.inputTextCharacters")} {usage.inputText.characters.toLocaleString()}
      {" · "}{formatInputTextCoverage(usage)}
    </span>;
  };
  const displayPoolHealth = summarizeAccountPoolHealth(healthAccounts, memberIds, state, unconfirmedAccountIds);
  const busy = controllerBusy;
  const claudeCodeAliasDraft = activeTab === "models" && collection?.accountIds.length
    ? appendClaudeCodeModelAliases(modelAliasesText, modelIds)
    : modelAliasesText;
  const lanBaseUrl = state?.lanBaseUrl;
  const localAccessStatus = resolveCodexLocalAccessRuntimeStatus(collection, state);
  const keyRecoveryRequired = isCodexGatewayKeyRecoveryError(state?.lastError);
  const cliStatus = state?.workbuddyCli && (
    <WorkbuddyCliBadge source={state.workbuddyCli} paused={collection?.pausedAccountIds} mask={maskAccountText} />
  );
  const multiCli = (state?.workbuddyCli?.members?.length ?? 0) > 1 || !!state?.workbuddyCli?.members?.[0]?.credits;
  return (
    <div className="codex-api-service-page" data-section={activeTab}>
      <AccountPageHeader platform={currentPlatformId} pages={serviceTabs.map(tab => ({
        ...tab, active: activeTab === tab.key, open: () => setActiveTab(tab.key),
      }))}>
        <div className="page-tabs-leading">
          <PlatformGroupSwitcher
            currentPlatformId={currentPlatformId}
            currentLabel={
              currentGroup
                ? resolveGroupChildName(
                    currentGroup,
                    currentPlatformId,
                    getPlatformLabel(currentPlatformId, t),
                  )
                : getPlatformLabel(currentPlatformId, t)
            }
            options={switchOptions}
            currentGroupId={currentGroup?.id ?? null}
          />
        </div>
        <div className="page-tabs filter-tabs">
          {serviceTabs.map((tab) => (
            <button
              key={tab.key}
              data-workspace-tab={tab.key}
              className={`filter-tab${activeTab === tab.key ? " active" : ""}`}
              aria-current={activeTab === tab.key ? 'page' : undefined}
              title={tab.label}
              onClick={() => setActiveTab(tab.key)}
            >
              {tab.icon}
              <span>{tab.label}</span>
            </button>
          ))}
        </div>
      </AccountPageHeader>

      <main className="codex-api-service-content">
        <section className="codex-api-service-hero">
          <div className="codex-api-service-hero-main">
            <div className="codex-api-service-title-row">
              <span className="codex-api-service-title-icon" aria-hidden="true">
                <CodexIcon size={24} />
              </span>
              <div className="codex-api-service-title-copy">
                <div className="codex-api-service-title-line">
                  {apiServiceIsCurrent && (
                    <span className="codex-api-service-current-tag">
                      {t("codex.current", "当前")}
                    </span>
                  )}
                  <span
                    className={`codex-api-service-status ${localAccessStatus}`}
                  >
                    {!state?.running && collection?.enabled && (state?.preparing || state?.recovering)
                      ? t("instances.status.starting", "启动中")
                      : t(CODEX_LOCAL_ACCESS_STATUS_KEYS[localAccessStatus])}
                  </span>
                  {!multiCli && cliStatus}
                  {state?.preparing && state.preparationTotal > 0 && (
                    <span className="codex-api-service-current-tag">
                      {t("common.loading", "加载中...")} {state.preparationCompleted}/
                      {state.preparationTotal}
                    </span>
                  )}
                  {state?.refreshingAccounts && state.accountRefreshTotal > 0 && (
                    <span className="codex-api-service-current-tag">
                      {t("common.loading", "加载中...")} {state.accountRefreshCompleted}/
                      {state.accountRefreshTotal}
                    </span>
                  )}
                </div>
              </div>
            </div>
          </div>
          <div className="codex-api-service-hero-actions">
            <QuickActions variant="tools" scope="codex.api-service.tools">
              {(activeTab !== "logs") && <button data-quick="refresh"
                type="button"
                className="btn btn-secondary"
                onClick={() => void reloadState()}
                disabled={busy || activating || testDialogRunning || sidecarRestarting}
              >
                <RefreshCw size={14} />
                {t("codex.localAccess.refreshStats", "刷新统计")}
              </button>}
              <button data-quick="restart"
                type="button"
                className="btn btn-secondary"
                onClick={() => void handleRestartSidecar()}
                disabled={!collection || busy || activating || sidecarRestarting}
                title={t("codex.localAccess.restartAction")}
              >
                <RefreshCw
                  size={14}
                  className={sidecarRestarting ? "loading-spinner" : ""}
                />
                {t("codex.localAccess.restartAction")}
              </button>
              <button data-quick="test"
                type="button"
                className="btn btn-secondary"
                onClick={handleOpenTestDialog}
                disabled={
                  !collection ||
                  busy ||
                  activating ||
                  state?.preparing ||
                  testDialogRunning
                }
              >
                <ShieldCheck
                  size={14}
                  className={testDialogRunning ? "loading-spinner" : ""}
                />
                {t("codex.localAccess.testAction", "测试")}
              </button>
            </QuickActions>
            <button
              type="button"
              className={`btn ${apiServiceIsCurrent ? "btn-secondary" : "btn-primary"}`}
              onClick={() => void handleActivateService()}
              disabled={
                !collection ||
                busy ||
                activating ||
                state?.preparing ||
                testDialogRunning
              }
              title={t("codex.apiService.useInCodexHint")}
            >
              {activating ? (
                <RefreshCw size={14} className="loading-spinner" />
              ) : (
                <Play size={14} />
              )}
              {t("codex.apiService.useInCodex")}
            </button>
            <button
              type="button"
              className={`btn ${collection?.enabled ? "btn-danger" : "btn-secondary"}`}
              onClick={() => void handleToggleEnabled()}
              disabled={!collection || busy || activating || sidecarRestarting || (!collection.enabled && testDialogRunning)}
            >
              <Power size={14} />
              {collection?.enabled
                ? t("codex.localAccess.disableService", "停用服务")
                : t("codex.localAccess.enableService", "启用服务")}
            </button>
          </div>
          {multiCli && cliStatus}
          <div className="codex-api-service-hero-speed">
            <CodexSpeedControl scope="api" disabled={busy || activating || sidecarRestarting}
              onError={(message) => props.setError(message ?? "")} showHint={activeTab === 'overview'} />
          </div>
        </section>

        {props.active && !memberModalOpen && collection && acpRuntimeMembers(
          collection.accountIds, collection.pausedAccountIds,
        ).map(platform => <AcpRuntimeHelp key={platform} platform={platform} />)}
        {(error || notice || inspectionNoticeKey || state?.lastError || state?.statsSnapshotPending || state?.recovering || pricingRepriceActive) && (
          <div className="codex-api-service-message-stack">
            {state?.statsSnapshotPending && (
              <div className="codex-api-service-message warning" role="status">
                <CircleAlert size={15} />
                <span>{t("codex.apiService.statsPending")}</span>
              </div>
            )}
            {inspectionNoticeKey && (
              <div className="codex-api-service-message warning" role="status">
                <CircleAlert size={15} />
                <span>{t(inspectionNoticeKey)}</span>
                <button type="button" className="codex-api-service-message-dismiss"
                  onClick={dismissInspectionNotice} aria-label={t("common.close")}>
                  <X size={14} />
                </button>
              </div>
            )}
            {state?.recovering && (
              <div className="codex-api-service-message info" role="status">
                <RefreshCw size={15} className="loading-spinner" />
                <span>{t("codex.apiService.recovery.progress", {
                  attempt: state.recoveryAttempt ?? 0,
                  total: state.recoveryTotal ?? 5,
                })}</span>
              </div>
            )}
            {error && error !== state?.lastError && (
              <div className="codex-api-service-message error">
                <CircleAlert size={15} />
                <span>{formatCodexGatewayModeError(t, error)}</span>
                <button
                  type="button"
                  className="codex-api-service-message-dismiss"
                  onClick={() => setError("")}
                  aria-label={t("common.close", "关闭")}
                  title={t("common.close", "关闭")}
                >
                  <X size={14} />
                </button>
              </div>
            )}
            {state?.lastError && (
              <div className={`codex-api-service-message ${keyRecoveryRequired ? "warning" : "error"}`}>
                <CircleAlert size={15} />
                <span>{keyRecoveryRequired
                  ? t(state.running ? "codex.apiService.recovery.partialUnavailable" : "codex.apiService.recovery.unavailable")
                  : formatCodexGatewayModeError(t, state.lastError)}</span>
                <button type="button" className="btn btn-secondary btn-sm"
                  onClick={() => void handleRestartSidecar()}
                  disabled={busy || sidecarRestarting || state.preparing}>
                  <RefreshCw size={13} />
                  {t("common.retry")}
                </button>
                {!keyRecoveryRequired && <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={openPortRecovery}
                  disabled={portKilling || busy || activating}
                >
                  <Wrench size={13} />
                  {t("codex.localAccess.portRecoveryTitle")}
                </button>}
              </div>
            )}
            {notice && (
              <div className="codex-api-service-message success">
                <Check size={15} />
                <span>{notice}</span>
                <button
                  type="button"
                  className="codex-api-service-message-dismiss"
                  onClick={() => setNotice("")}
                  aria-label={t("common.close", "关闭")}
                  title={t("common.close", "关闭")}
                >
                  <X size={14} />
                </button>
              </div>
            )}
            {pricingRepriceActive && (
              <div className="codex-api-service-message codex-api-service-reprice-message">
                <RefreshCw size={15} className={manualRepriceRunning ? "loading-spinner" : ""} />
                <div className="codex-api-service-reprice-status">
                  <span>{manualRepriceRunning ? t("codex.apiService.models.pricingReprice") : pricingRepriceStatusText}</span>
                  {!manualRepriceRunning && (
                    <div className="codex-api-service-reprice-track">
                      <div
                        className="codex-api-service-reprice-fill"
                        style={{ width: `${pricingRepricePercent}%` }}
                      />
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        )}

        {(activeTab === "logs" || activeTab === "keys") && (
            <section className="codex-api-service-usage-toolbar">
              <div className="codex-api-service-usage-context">
                <Activity size={16} />
                <div>
                  <strong>
                    {t("codex.apiService.usage.title", "Usage Stats")}
                  </strong>
                  <span>
                    {selectedStatsRangeTitle}
                    {stats?.updatedAt
                      ? ` · ${t("codex.apiService.usage.lastRecorded", "Last recorded")} ${formatDateTime(stats.updatedAt)}`
                      : ""}
                  </span>
                </div>
              </div>
              <CodexStatsRangePicker
                value={statsRange}
                range={statsTimeRange}
                onPresetChange={handleStatsPresetChange}
                onCustomApply={handleCustomStatsRangeApply}
                disabled={busy}
                error={statsRangeError}
                compact
              />
            </section>
        )}

        {(activeTab === 'overview') && <ServiceBrief page={props} />}
        {activeTab === "overview" && (
          <div className="codex-api-service-grid two">
            <section className="codex-api-service-panel">
              <div className="codex-api-service-panel-head">
                <h2>{t("codex.localAccess.configTitle", "服务配置")}</h2>
              </div>
              <div className="codex-api-service-config-list">
                <label>
                  <span>Base URL</span>
                  <div className="codex-api-service-copy-row">
                    <code>{baseUrl}</code>
                    <button
                      type="button"
                      className="folder-icon-btn"
                      aria-label={`${t("common.copy")} Base URL`}
                      title={t("common.copy")}
                      onClick={() => void handleCopy("baseUrl", baseUrl)}
                      disabled={!baseUrl}
                    >
                      {copiedField === "baseUrl" ? (
                        <Check size={14} />
                      ) : (
                        <Copy size={14} />
                      )}
                    </button>
                  </div>
                </label>
                <label>
                  <span>{t("codex.localAccess.accessScopeLabel", "访问范围")}</span>
                  <SingleSelectDropdown
                    value={accessScope}
                    options={accessScopeOptions}
                    onChange={(value) => void handleUpdateAccessScope(value)}
                    disabled={busy || !collection}
                    ariaLabel={t("codex.localAccess.accessScopeLabel", "访问范围")}
                  />
                </label>
                {lanBaseUrl && (
                  <label>
                    <span>{t("codex.localAccess.addressLan", "局域网")} Base URL</span>
                    <div className="codex-api-service-copy-row">
                      <code>{lanBaseUrl}</code>
                      <button
                        type="button"
                        className="folder-icon-btn"
                        aria-label={`${t("common.copy", "复制")} ${t("codex.localAccess.addressLan", "局域网")} Base URL`}
                        onClick={() => void handleCopy("lanBaseUrl", lanBaseUrl)}
                      >
                        {copiedField === "lanBaseUrl" ? (
                          <Check size={14} />
                        ) : (
                          <Copy size={14} />
                        )}
                      </button>
                    </div>
                  </label>
                )}
                <label>
                  <span>
                    {t(
                      "codex.localAccess.clientBaseUrlHostLabel",
                      "客户端地址",
                    )}
                  </span>
                  <div className="codex-api-service-input-row codex-api-service-stacked-control">
                    <SingleSelectDropdown
                      value={clientBaseUrlHost}
                      options={clientBaseUrlHostOptions}
                      onChange={(value) =>
                        void handleUpdateClientBaseUrlHost(value)
                      }
                      className="codex-api-service-client-host-select"
                      menuClassName="codex-api-service-client-host-menu"
                      disabled={busy || !collection}
                      ariaLabel={t(
                        "codex.localAccess.clientBaseUrlHostLabel",
                        "客户端地址",
                      )}
                    />
                    <small className="codex-api-service-field-hint">
                      {t(
                        "codex.localAccess.clientBaseUrlHostDesc",
                        "仅影响写入 Codex Provider 和复制给客户端的 Base URL，不改变服务监听地址。",
                      )}
                    </small>
                  </div>
                </label>
                <div className="codex-api-service-secret-row" role="group" aria-labelledby="codex-api-service-secret-label">
                  <span id="codex-api-service-secret-label">{t("codex.localAccess.apiKey", "密钥")}</span>
                  <div className="codex-api-service-copy-row">
                    <CodexApiServiceKey value={collection?.apiKey} active={props.active} />
                    <button
                      type="button"
                      className="folder-icon-btn"
                      title={t("common.copy")}
                      aria-label={t("common.copy")}
                      onClick={() =>
                        void handleCopy("apiKey", collection?.apiKey || "")
                      }
                      disabled={!collection}
                    >
                      {copiedField === "apiKey" ? (
                        <Check size={14} />
                      ) : (
                        <Copy size={14} />
                      )}
                    </button>
                  </div>
                </div>
                <label>
                  <span>{t("codex.localAccess.portLabel", "服务端口")}</span>
                  <div className="codex-api-service-input-row">
                    <input
                      type="number"
                      min={1}
                      max={65535}
                      value={portInput}
                      onChange={(event) => setPortInput(event.target.value)}
                      disabled={busy}
                    />
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => void handleSavePort()}
                      disabled={busy}
                    >
                      {t("codex.localAccess.portSave", "保存端口")}
                    </button>
                  </div>
                </label>
                <label>
                  <span id="codex-api-service-proxy-label">
                    {t("codex.localAccess.upstreamProxyLabel", "API 代理地址")}
                  </span>
                  <div className="codex-api-service-input-row codex-api-service-stacked-control">
                    <div className="codex-api-service-input-row codex-api-service-proxy-input-row">
                      <input
                        type="text"
                        value={proxyInput}
                        onChange={(event) => setProxyInput(event.target.value)}
                        placeholder={t(
                          "codex.localAccess.upstreamProxyUrlPlaceholderSidecar",
                          "留空用全局代理",
                        )}
                        aria-labelledby="codex-api-service-proxy-label"
                        aria-describedby="codex-api-service-proxy-hint"
                        disabled={busy}
                      />
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        onClick={() => void handleSaveProxy()}
                        disabled={busy}
                      >
                        {t("codex.localAccess.upstreamProxySaveAction", "保存代理")}
                      </button>
                    </div>
                    <small id="codex-api-service-proxy-hint" className="codex-api-service-field-hint">
                      {t("settings.network.proxyUrlDesc")}
                    </small>
                  </div>
                </label>
                <label>
                  <span>
                    {t("codex.apiService.timeouts.entryLabel", "高级参数")}
                  </span>
                  <div className="codex-api-service-input-row">
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => openTimeoutSettings()}
                      disabled={!collection}
                    >
                      <SlidersHorizontal size={14} />
                      {t("codex.apiService.timeouts.openAction", "超时与重试")}
                    </button>
                  </div>
                </label>
              </div>
            </section>

            <section className="codex-api-service-panel">
              <div className="codex-api-service-panel-head">
                <h2>{t("codex.apiService.healthTitle", "服务健康")}</h2>
              </div>
              <div className="codex-api-service-health-grid">
                <button
                  type="button"
                  className="codex-api-service-health-action"
                  title={formatAccountPoolHealthDetail(t, displayPoolHealth)}
                  onClick={() => setHealthModalOpen(true)}
                  aria-label={t(
                    "codex.localAccess.accountPoolHealth.openDetails",
                    "查看异常账号详情",
                  )}
                >
                  <span>
                    {t("codex.apiService.health.availableAccounts", "可用账号")}
                    {displayPoolHealth.unconfirmed > 0 && (
                      <> · {t("codex.localAccess.accountPoolHealth.unconfirmed", {
                        count: displayPoolHealth.unconfirmed,
                      })}</>
                    )}
                  </span>
                  <strong>
                    {displayPoolHealth.available}/{displayPoolHealth.total}
                  </strong>
                </button>
                <div>
                  <span>{t("codex.apiService.health.cooldowns", "冷却")}</span>
                  <strong>{cooldownCount}</strong>
                </div>
                <div>
                  <span>
                    {t(
                      "codex.apiService.health.imageUnavailable",
                      "图片不可用",
                    )}
                  </span>
                  <strong>{imageUnavailableCount}</strong>
                </div>
                <div>
                  <span>{t("codex.apiService.health.keys", "客户端 Key")}</span>
                  <strong>{collection?.apiKeys.length ?? 0}</strong>
                </div>
              </div>
              <div className="codex-api-service-quota-strip">
                {collection && memberIds.length === 0 ? (
                  <CodexServiceEmptyMembers onManage={() => setMemberModalOpen(true)} disabled={busy} />
                ) : (
                  quotaPoolSummary.visiblePlans.map((item) => (
                    <span key={item.key}>
                      {formatCodexQuotaPoolPlanLabel(item, t('chatgptPlan.officialFlow.badge'), { pending: t('chatgptPlan.officialFlow.bindingChecking'), invalid: t('chatgptPlan.officialFlow.bindingInvalid') })} ({item.count})
                      {item.windows.length > 0
                        ? ` · ${item.windows
                            .map(
                              (window) =>
                                `${formatCodexQuotaPoolWindowLabel(
                                  window.label,
                                  t("codex.localAccess.quotaPool.weeklyShort", "周"),
                                )} ${formatCodexQuotaPoolPercent(window.percentage)}`,
                            )
                            .join(" · ")}`
                        : ""}
                    </span>
                  ))
                )}
                {quotaPoolSummary.platforms.map(pool => (
                  <CodexAcpPoolQuota key={pool.platform} pool={pool} compact="service" />
                ))}
                <CodexServiceProviderQuotaRows accounts={quotaPoolSummary.codexMembers} t={t} maskAccountText={maskAccountText} />
              </div>
            </section>

            <section className="codex-api-service-panel codex-api-service-compat-panel">
              <div className="codex-api-service-panel-head">
                <div>
                  <h2>
                    {t(
                      "codex.apiService.compat.title",
                      "协议兼容",
                    )}
                  </h2>
                  <p className="codex-api-service-panel-desc">
                    {t(
                      "codex.apiService.compat.desc",
                      "同一个 API 服务地址支持 OpenAI Chat、Responses、Anthropic Messages、Gemini 和 Ollama 入口。",
                    )}
                  </p>
                </div>
              </div>
              <div className="codex-api-service-compat-grid">
                {compatibilityExamples.map((item) => {
                  const copyField: CopyField = `compat:${item.id}`;
                  return (
                    <WorkspaceProtocolExample key={item.id} name={item.title} endpoint={item.endpoint}
                      copy={
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() => void handleCopy(copyField, item.value)}
                          disabled={!displayBaseUrl}
                          title={t("common.copy", "复制")}
                        >
                          {copiedField === copyField ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                      }>
                      <code>{item.value}</code>
                      <small>{item.note}</small>
                      {item.id === "anthropic" && <CodexClaudeCodeSettings collection={collection} />}
                    </WorkspaceProtocolExample>
                  );
                })}
              </div>
              <div className="codex-api-service-compat-models">
                <span>
                  {t(
                    "codex.apiService.compat.modelCatalogLabel",
                    "模型目录",
                  )}
                </span>
                <code>/v1/models · /v1beta/models · /api/tags</code>
              </div>
            </section>
          </div>
        )}

        {activeTab === "keys" && (
          <section className="codex-api-service-panel codex-service-keys">
            <div className="codex-api-service-panel-head">
              <h2>{t("codex.localAccess.apiKeysTitle", "客户端 Key")}</h2>
              <KeyIndex items={collection?.apiKeys ?? []} />
            </div>
            <CodexNamedAccountPools
              pools={collection?.accountPools ?? []}
              accounts={localAccessAccounts}
              busy={busy || !collection}
              maskAccountText={maskAccountText}
              onCreateKey={handleCreateApiKey}
              onSave={handleSaveAccountPool}
              onRemove={handleDeleteAccountPool}
            />
            <div className="codex-api-service-table">
              {(collection?.apiKeys ?? []).map((apiKey) => {
                const managedRotationNotice = apiKey.workbuddyDelegate ? t(
                  "codex.acpLaunch.managedKeyRotation",
                  "Codex manages this connection key. It cannot be rotated separately.",
                ) : undefined;
                const rotationNoticeId = `${codexApiKeyInspectionCardId(apiKey.id)}-rotation-policy`;
                const labelDraft = apiKeyDrafts[apiKey.id] ?? apiKey.label;
                const unsavedPolicy =
                  apiKeyPolicyDrafts[apiKey.id] ??
                  apiKeyPolicyDraftFromValue(apiKey);
                const namedPoolLinked = Boolean(apiKey.accountPoolId);
                const namedPool = collection?.accountPools?.find((pool) => pool.id === apiKey.accountPoolId);
                const persistedInheritAccountPool =
                  apiKeyInheritsAccountPool(apiKey);
                const persistedAccountIds = apiKey.accountIds ?? [];
                const policyDraft = namedPoolLinked ? {
                  ...unsavedPolicy, inheritAccountPool: false, accountIds: persistedAccountIds,
                } : unsavedPolicy;
                const accountScopeLocked = apiKeyHasFixedAccountScope(
                  apiKey,
                  collection,
                );
                const keySelectableAccounts = selectCodexApiKeyScopeAccounts({
                  accounts: localAccessAccounts,
                  scopedAccountIds: apiKey.accountIds ?? [],
                }).filter((account) => !namedPoolLinked || persistedAccountIds.includes(account.id));
                const keySelectableAccountIds = keySelectableAccounts.map(
                  (account) => account.id,
                );
                const keySelectableAccountIdSet = new Set(
                  keySelectableAccounts.map((account) => account.id),
                );
                const policyDirty = apiKeyPolicyDraftIsDirty(
                  apiKey,
                  policyDraft,
                );
                const customScopeInvalid =
                  !namedPoolLinked && !policyDraft.inheritAccountPool &&
                  policyDraft.accountIds.length === 0;
                const keyStats = apiKeyStatsById.get(apiKey.id);
                const keyUsage = keyStats?.usage;
                const tokenLimit = apiKey.tokenLimit ?? 0;
                const tokenUsed = apiKey.tokenUsed ?? 0;
                const tokenLimitReached =
                  tokenLimit > 0 && tokenUsed >= tokenLimit;
                const tokenLimitProgress =
                  tokenLimit > 0
                    ? Math.min(100, Math.max(0, (tokenUsed / tokenLimit) * 100))
                    : 0;
                const keySuccessRate = keyUsage?.requestCount
                  ? Math.round((keyUsage.successCount / keyUsage.requestCount) * 100) + "%"
                  : "—";
                const routingScope = persistedInheritAccountPool
                  ? t("codex.apiService.keys.accountScopeInheritedCount", {
                      count: countCodexServiceSourceAccounts(memberIds, localAccessAccounts),
                    })
                  : persistedAccountIds.length === 0
                    ? t("codex.apiService.keys.accountScopeUnavailable")
                    : t("codex.apiService.keys.accountScopeCount", {
                        selected: countCodexServiceSourceAccounts(persistedAccountIds, localAccessAccounts),
                        total: countCodexServiceSourceAccounts(keySelectableAccountIds, localAccessAccounts),
                      });
                const policyExpanded = expandedApiKeyPolicyIds.has(apiKey.id);
                return (
                  <div key={apiKey.id} className="codex-api-service-key-card"
                    id={codexApiKeyInspectionCardId(apiKey.id)} tabIndex={-1}>
                    <div className="codex-api-service-key-main">
                      <input
                        value={labelDraft}
                        onChange={(event) =>
                          setApiKeyDrafts((drafts) => ({
                            ...drafts,
                            [apiKey.id]: event.target.value,
                          }))
                        }
                        onBlur={() =>
                          void handleSaveApiKeyLabel(apiKey.id, apiKey.label)
                        }
                        disabled={busy}
                        aria-label={t(
                          "codex.localAccess.apiKeyLabel",
                          "Key 名称",
                        )}
                      />
                      <div className="codex-api-service-copy-row">
                        <CodexApiServiceKey value={apiKey.key} active={props.active} />
                      </div>
                      <span
                        className={`codex-api-service-pill ${apiKey.enabled ? "success" : "muted"}`}
                      >
                        {apiKey.enabled
                          ? t("common.enabled", "Enabled")
                          : t("common.disabled", "Disabled")}
                      </span>
                      <span className="codex-api-service-key-last-used">
                        <small>
                          {t("codex.apiService.keys.lastUsed", "Last used")}
                        </small>
                        <strong>{formatDateTime(apiKey.lastUsedAt)}</strong>
                      </span>
                      <div className="codex-api-service-row-actions">
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() =>
                            void handleCopy(`apiKey:${apiKey.id}`, apiKey.key)
                          }
                          title={t("common.copy", "Copy")}
                        >
                          {copiedField === `apiKey:${apiKey.id}` ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() =>
                            void handleToggleApiKey(apiKey.id, !apiKey.enabled)
                          }
                          disabled={busy}
                          title={
                            apiKey.enabled
                              ? t("common.disable", "Disable")
                              : t("common.enable", "Enable")
                          }
                        >
                          <Power size={14} />
                        </button>
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() => void handleRotateApiKey(apiKey.id)}
                          disabled={busy || Boolean(apiKey.workbuddyDelegate)}
                          title={managedRotationNotice ?? t("codex.localAccess.rotateKey")}
                          aria-label={managedRotationNotice ?? t("codex.localAccess.rotateKey")}
                          aria-describedby={managedRotationNotice ? rotationNoticeId : undefined}
                        >
                          <RefreshCw size={14} />
                        </button>
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() => void handleDeleteApiKey(apiKey.id)}
                          disabled={
                            busy || (collection?.apiKeys.length ?? 0) <= 1
                          }
                          title={t("common.delete", "Delete")}
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                    {managedRotationNotice && (
                      <p id={rotationNoticeId} className="codex-api-service-field-hint">
                        {managedRotationNotice}
                      </p>
                    )}
                    <dl className="codex-key-readings" aria-label={selectedStatsRangeTitle} aria-live="polite">
                      <div className={!persistedInheritAccountPool && !persistedAccountIds.length ? "warning" : undefined}>
                        <dt>{t("codex.apiService.keys.routingAccounts")}</dt>
                        <dd title={routingScope}>{routingScope}</dd>
                      </div>
                      <div className={tokenLimitReached ? "warning" : undefined}>
                        <dt>{t("codex.apiService.keys.tokenLimitUsage")}</dt>
                        <dd>
                          {tokenLimit > 0
                            ? <bdi dir="ltr" title={`${tokenUsed.toLocaleString()} / ${tokenLimit.toLocaleString()}`}>
                                {formatCompactNumber(tokenUsed)} / {formatCompactNumber(tokenLimit)}
                              </bdi>
                            : t("codex.apiService.keys.tokenLimitUnlimited")}
                        </dd>
                        {tokenLimit > 0 && (
                          <span className="api-key-token-limit-progress" role="progressbar"
                            aria-label={t("codex.apiService.keys.tokenLimitUsage")} aria-valuenow={Math.round(tokenLimitProgress)}>
                            <span style={{ width: `${tokenLimitProgress}%` }} />
                          </span>
                        )}
                      </div>
                      {selectedStatsWindow ? <>
                        <div>
                          <dt>{t("codex.localAccess.stats.requests")}</dt>
                          <dd title={(keyUsage?.requestCount ?? 0).toLocaleString()}>{formatCompactNumber(keyUsage?.requestCount ?? 0)}</dd>
                        </div>
                        <div>
                          <dt>{t("codex.apiService.logs.columns.tokens")}</dt>
                          <dd title={(keyUsage?.totalTokens ?? 0).toLocaleString()}>{formatCompactNumber(keyUsage?.totalTokens ?? 0)}</dd>
                        </div>
                        <div>
                          <dt>{t("codex.localAccess.stats.successRateLabel")}</dt>
                          <dd>{keySuccessRate}</dd>
                        </div>
                        <div>
                          <dt>{t("codex.localAccess.stats.estimatedCost")}</dt>
                          <dd>{formatUsdCost(keyUsage?.estimatedCostUsd ?? 0)}</dd>
                        </div>
                      </> : <div className="codex-key-readings-status">
                        <dt>{selectedStatsRangeTitle}</dt><dd>{t(statsRangeError ? "common.unknown" : "common.loading")}</dd>
                      </div>}
                    </dl>
                    <CodexKeyBudgetSummary apiKey={apiKey} />
                    <button
                      type="button"
                      className="codex-api-service-key-advanced-toggle"
                      aria-expanded={policyExpanded}
                      onClick={() => toggleApiKeyPolicyExpanded(apiKey.id)}
                    >
                      <span className="codex-api-service-section-title">
                        <SlidersHorizontal size={14} />
                        <span>
                          {t(
                            "codex.apiService.keys.advancedPolicyTitle",
                            "账号池与模型策略",
                          )}
                        </span>
                      </span>
                      <span className="codex-api-service-key-advanced-state">
                        {policyDirty && (
                          <span className="api-key-policy-dirty">
                            {t(
                              "codex.apiService.keys.unsaved",
                              "未保存",
                            )}
                          </span>
                        )}
                        {policyExpanded
                          ? t("common.collapse", "收起")
                          : t("common.expand", "展开")}
                        <ChevronDown size={14} />
                      </span>
                    </button>
                    {policyExpanded && (
                      <div className="codex-api-service-key-policy">
                        <CodexKeyBudgetEditor value={policyDraft.budget} disabled={busy}
                          onChange={budget => setApiKeyPolicyDrafts(drafts => ({ ...drafts, [apiKey.id]: { ...(drafts[apiKey.id] ?? policyDraft), budget } }))} />
                        <div className="api-key-token-limit-editor">
                          <label>
                            <span>
                              {t(
                                "codex.apiService.keys.tokenLimit",
                                "Total token limit",
                              )}
                            </span>
                            <input
                              type="text"
                              inputMode="decimal"
                              value={policyDraft.tokenLimit}
                              onChange={(event) =>
                                setApiKeyPolicyDrafts((drafts) => ({
                                  ...drafts,
                                  [apiKey.id]: {
                                    ...(drafts[apiKey.id] ?? policyDraft),
                                    tokenLimit: event.target.value,
                                  },
                                }))
                              }
                              placeholder={t(
                                "codex.apiService.keys.tokenLimitPlaceholder",
                                "Example: 10m",
                              )}
                              disabled={busy}
                            />
                          </label>
                          <div>
                            <strong>
                              {t(
                                "codex.apiService.keys.tokenLimitCurrentUsage",
                                "Used: {{used}} tokens",
                                { used: formatCompactNumber(tokenUsed) },
                              )}
                            </strong>
                            <small>
                              {t(
                                "codex.apiService.keys.tokenLimitHint",
                                "Leave blank for unlimited. Input and output tokens are combined across all models.",
                              )}
                            </small>
                          </div>
                        </div>
                        <CodexKeyMonthlyTokenAlert keyId={apiKey.id} disabled={busy} />
                        <div className="api-key-account-scope">
                          <div className="api-key-account-scope-header">
                            <span>
                              {t(
                                "codex.apiService.keys.accountScope",
                                "账号轮转范围",
                              )}
                            </span>
                            <span className="api-key-account-scope-hint">
                              {accountScopeLocked
                                ? t(
                                    "codex.apiService.keys.accountScopeFixed",
                                    "此 Key 已固定绑定账号，不能继承服务池或清空账号范围",
                                  )
                                : policyDraft.inheritAccountPool
                                  ? t(
                                      "codex.apiService.keys.accountScopeInherit",
                                      "随服务账号池自动更新",
                                    )
                                  : customScopeInvalid
                                    ? t(
                                        "codex.apiService.keys.accountScopeRequired",
                                        "自定义账号池至少需要选择 1 个账号",
                                      )
                                    : t(
                                        "codex.apiService.keys.accountScopeSelected",
                                        "已选择 {{count}} 个账号",
                                        { count: policyDraft.accountIds.length },
                                      )}
                            </span>
                          </div>
                          {namedPoolLinked ? (
                            <div className="codex-named-pools-actions">
                              <strong>{namedPool?.label ?? t("common.none")}</strong>
                              <button type="button" className="btn btn-secondary btn-sm" disabled={busy}
                                onClick={() => void handleDetachApiKeyAccountPool(apiKey.id)}>
                                {t("codex.apiService.accountPools.detach")}
                              </button>
                            </div>
                          ) : <div
                            className="api-key-account-scope-mode"
                            role="group"
                            aria-label={t(
                              "codex.apiService.keys.accountScope",
                              "账号轮转范围",
                            )}
                          >
                            <button
                              type="button"
                              className={
                                policyDraft.inheritAccountPool ? "active" : ""
                              }
                              aria-pressed={policyDraft.inheritAccountPool}
                              onClick={() =>
                                setApiKeyPolicyDrafts((drafts) => ({
                                  ...drafts,
                                  [apiKey.id]: {
                                    ...(drafts[apiKey.id] ?? policyDraft),
                                    inheritAccountPool: true,
                                  },
                                }))
                              }
                              disabled={busy || accountScopeLocked}
                              title={
                                accountScopeLocked
                                  ? t(
                                      "codex.apiService.keys.accountScopeFixed",
                                      "此 Key 已固定绑定账号，不能继承服务池或清空账号范围",
                                    )
                                  : undefined
                              }
                            >
                              {t(
                                "codex.apiService.keys.accountScopeModeInherit",
                                "继承服务池",
                              )}
                            </button>
                            <button
                              type="button"
                              className={
                                policyDraft.inheritAccountPool ? "" : "active"
                              }
                              aria-pressed={!policyDraft.inheritAccountPool}
                              onClick={() =>
                                setApiKeyPolicyDrafts((drafts) => {
                                  const currentDraft =
                                    drafts[apiKey.id] ?? policyDraft;
                                  const reusableAccountIds =
                                    currentDraft.accountIds.filter((accountId) =>
                                      keySelectableAccountIdSet.has(accountId),
                                    );
                                  return {
                                    ...drafts,
                                    [apiKey.id]: {
                                      ...currentDraft,
                                      inheritAccountPool: false,
                                      accountIds:
                                        reusableAccountIds.length > 0
                                          ? reusableAccountIds
                                          : memberAccountIds,
                                    },
                                  };
                                })
                              }
                              disabled={
                                busy ||
                                accountScopeLocked ||
                                keySelectableAccounts.length === 0
                              }
                            >
                              {t(
                                "codex.apiService.keys.accountScopeModeCustom",
                                "自定义账号池",
                              )}
                            </button>
                          </div>}
                          {keySelectableAccounts.length === 0 ? (
                            <div className="codex-api-service-empty">
                              {t(
                                "codex.localAccess.emptyMembers",
                                "当前集合暂无账号",
                              )}
                            </div>
                          ) : (
                            <div className="api-key-account-scope-grid">
                              {keySelectableAccounts.map((account) => {
                                const presentation =
                                  buildCodexAccountPresentation(account, t);
                                const accountSelected =
                                  isCodexApiKeyScopeAccountActive({
                                    accountId: account.id,
                                    inheritAccountPool:
                                      policyDraft.inheritAccountPool,
                                    accountIds: policyDraft.accountIds,
                                    inheritedAccountIds: memberAccountIds,
                                  });
                                const canPinAccount =
                                  !policyDraft.inheritAccountPool &&
                                  !accountScopeLocked &&
                                  !policyDirty &&
                                  apiKey.accountIds?.includes(account.id);
                                const priorityRank = (
                                  apiKey.priorityAccountIds ?? []
                                ).indexOf(account.id);
                                const isPrioritizedAccount = priorityRank >= 0;
                                const isTopPriorityAccount = priorityRank === 0;
                                return (
                                  <div
                                    key={account.id}
                                    className={`api-key-account-scope-item${
                                      isPrioritizedAccount ? " is-preferred" : ""
                                    }`}
                                  >
                                    <label className="api-key-account-scope-selection">
                                      <input
                                        type="checkbox"
                                        checked={accountSelected}
                                        onChange={() =>
                                          setApiKeyPolicyDrafts((drafts) => {
                                            const currentDraft =
                                              drafts[apiKey.id] ?? policyDraft;
                                            const accountIds = toggleStringSelection(
                                              currentDraft.accountIds,
                                              account.id,
                                            );
                                            return {
                                              ...drafts,
                                              [apiKey.id]: {
                                                ...currentDraft,
                                                accountIds,
                                              },
                                            };
                                          })
                                        }
                                        disabled={
                                          busy ||
                                          policyDraft.inheritAccountPool ||
                                          accountScopeLocked || namedPoolLinked
                                        }
                                      />
                                      <CodexApiServiceAccountLabel presentation={presentation} mask={maskAccountText} />
                                    </label>
                                    <button
                                      type="button"
                                      className="api-key-account-priority-btn"
                                      data-priority-rank={
                                        isPrioritizedAccount
                                          ? priorityRank + 1
                                          : undefined
                                      }
                                      aria-label={
                                        isTopPriorityAccount
                                          ? t(
                                              "codex.apiService.keys.accountPriorityClear",
                                              "取消置顶账号",
                                            )
                                          : isPrioritizedAccount
                                            ? t(
                                                "codex.apiService.keys.accountPriorityPromote",
                                                "提升为最高优先级",
                                              )
                                          : t(
                                              "codex.apiService.keys.accountPrioritySet",
                                              "置顶账号优先调用",
                                            )
                                      }
                                      aria-pressed={isPrioritizedAccount}
                                      title={
                                        isTopPriorityAccount
                                          ? t(
                                              "codex.apiService.keys.accountPriorityClear",
                                              "取消置顶账号",
                                            )
                                          : isPrioritizedAccount
                                            ? t(
                                                "codex.apiService.keys.accountPriorityPromote",
                                                "提升为最高优先级",
                                              )
                                          : t(
                                              "codex.apiService.keys.accountPrioritySet",
                                              "置顶账号优先调用",
                                            )
                                      }
                                      onClick={() =>
                                        void handleSetApiKeyAccountPriority(
                                          apiKey,
                                          policyDraft,
                                          account.id,
                                        )
                                      }
                                      disabled={busy || !canPinAccount}
                                    >
                                      {isTopPriorityAccount ? (
                                        <PinOff size={14} />
                                      ) : (
                                        <Pin size={14} />
                                      )}
                                    </button>
                                  </div>
                                );
                              })}
                            </div>
                          )}
                        </div>
                        <div className="codex-api-service-policy-grid">
                          <label>
                            <span>
                              {t(
                                "codex.apiService.keys.modelPrefix",
                                "模型前缀",
                              )}
                            </span>
                            <input
                              value={policyDraft.modelPrefix}
                              onChange={(event) =>
                                setApiKeyPolicyDrafts((drafts) => ({
                                  ...drafts,
                                  [apiKey.id]: {
                                    ...(drafts[apiKey.id] ?? policyDraft),
                                    modelPrefix: event.target.value,
                                  },
                                }))
                              }
                              placeholder={t(
                                "codex.apiService.keys.modelPrefixPlaceholder",
                                "例如 codex",
                              )}
                              disabled={busy}
                            />
                          </label>
                          <SwitchNoticeSelect
                            value={policyDraft.switchNoticeMode}
                            defaultMode={collection?.switchNoticeMode ?? "simple"}
                            disabled={busy}
                            onChange={(switchNoticeMode: typeof policyDraft.switchNoticeMode) => setApiKeyPolicyDrafts(drafts => ({
                              ...drafts, [apiKey.id]: { ...(drafts[apiKey.id] ?? policyDraft), switchNoticeMode },
                            }))}
                          />
                          <CodexKeyReasoningLimitEditor
                            value={policyDraft.maxReasoningEffort}
                            disabled={busy}
                            onChange={(maxReasoningEffort) => setApiKeyPolicyDrafts((drafts) => ({
                              ...drafts,
                              [apiKey.id]: { ...(drafts[apiKey.id] ?? policyDraft), maxReasoningEffort },
                            }))}
                            t={t}
                          />
                          <CodexKeyModelAllowlistEditor
                            value={policyDraft.allowedModels}
                            modelIds={modelIds}
                            onChange={(allowedModels) => setApiKeyPolicyDrafts((drafts) => ({
                              ...drafts,
                              [apiKey.id]: { ...(drafts[apiKey.id] ?? policyDraft), allowedModels },
                            }))}
                            disabled={busy}
                            t={t}
                          />
                          <label>
                            <span>
                              {t(
                                "codex.apiService.keys.excludedModels",
                                "排除模型",
                              )}
                            </span>
                            <textarea
                              value={policyDraft.excludedModels}
                              onChange={(event) =>
                                setApiKeyPolicyDrafts((drafts) => ({
                                  ...drafts,
                                  [apiKey.id]: {
                                    ...(drafts[apiKey.id] ?? policyDraft),
                                    excludedModels: event.target.value,
                                  },
                                }))
                              }
                              placeholder={t(
                                "codex.apiService.keys.excludedModelsPlaceholder",
                                "每行一个模型或通配符",
                              )}
                              disabled={busy}
                            />
                          </label>
                          <div className="codex-api-service-policy-actions">
                            <button
                              type="button"
                              className="btn btn-ghost btn-sm"
                              onClick={() => handleResetApiKeyPolicy(apiKey)}
                              disabled={busy || !policyDirty}
                            >
                              <Undo2 size={14} />
                              {t(
                                "codex.apiService.keys.resetPolicy",
                                "撤销修改",
                              )}
                            </button>
                            <button
                              type="button"
                              className="btn btn-secondary btn-sm"
                              onClick={() =>
                                void handleSaveApiKeyPolicy(apiKey.id)
                              }
                              disabled={
                                busy || !policyDirty || customScopeInvalid
                              }
                            >
                              <Check size={14} />
                              {t(
                                "codex.apiService.keys.savePolicy",
                                "保存策略",
                              )}
                            </button>
                          </div>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </section>
        )}

        {activeTab === "accounts" && (
          <div className="codex-api-service-grid accounts">
            <div className="workspace-api-pool-tabs">
              <button type="button" className="workspace-plain-btn" aria-pressed={!routing} onClick={() => setRouting(false)}>
                {t('codex.apiService.tabs.accounts')} · {displayMemberAccounts.length}
              </button>
              <button type="button" className="workspace-plain-btn" aria-pressed={routing} onClick={() => setRouting(true)}>
                <Route size={15} />{t('codex.apiService.routing.optionsTitle')}
              </button>
            </div>
            {overload.error && <p role="status">{t("codex.overload.countUnavailable")}</p>}
            <section className="codex-api-service-panel" hidden={routing}>
              <div className="codex-api-service-panel-head">
                <h2 className="codex-api-service-pool-heading">
                  {t("codex.localAccess.accountStatsTitle", "按账号统计")}
                  <small title={selectedStatsRangeTitle}>{selectedStatsRangeTitle}</small>
                </h2>
                <div className="codex-api-service-head-actions">
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => showHighTokenRequests()}>
                    {t("codex.apiService.logs.highTokenRequests")}
                  </button>
                  <CodexApiServiceAddAccount disabled={busy || activating || testDialogRunning} />
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={handleOpenAccountModelMappings}
                    disabled={
                      busy || !collection || mappingMemberAccounts.length === 0
                    }
                  >
                    <Route size={14} />
                    {t(
                      "codex.apiService.accountModelMappings.action",
                      "模型映射",
                    )}
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={handleOpenAccountModelRules}
                    disabled={busy || !collection || memberAccounts.length === 0}
                  >
                    <Wrench size={14} />
                    {t(
                      "codex.apiService.accountModelRules.action",
                      "禁用模型",
                    )}
                    {accountModelRuleCount > 0 ? ` ${accountModelRuleCount}` : ""}
                  </button>
                  {cleanupRevokedMembers.length > 0 && (
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() => setCleanupRevokedModalOpen(true)}
                      disabled={busy || cleanupRevokedBusy || !collection}
                    >
                      <Trash2 size={14} />
                      {t("codex.apiService.revokedCleanup.action", {
                        count: cleanupRevokedMembers.length,
                        defaultValue: "清理失效成员 ({{count}})",
                      })}
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={() => setMemberModalOpen(true)}
                    disabled={busy || !collection}
                  >
                    <FolderPlus size={14} />
                    {t("codex.localAccess.modal.manageMembers", "管理成员")}
                  </button>
                </div>
              </div>
              <details className="codex-prediction-disclosure">
                <summary>{t('settings.general.codexEnhancements.nativePredictions')}</summary>
                <CodexPredictionDefaults rules={predictions} accounts={memberAccounts} disabled={busy} />
              </details>
              <div className="codex-api-service-account-grid codex-pool-card-grid">
                {memberAccounts.length === 0 ? (
                  <div className="codex-api-service-empty">
                    {t("codex.localAccess.emptyMembers", "当前集合暂无账号")}
                  </div>
                ) : (
                  displayMemberAccounts.map((account) => {
                    const usage = accountStats.get(account.id)?.usage;
                    const localOAuth = !isCodexApiKeyAccount(account) && !isCodexAgentIdentityAccount(account)
                      && !isCodexWebSessionAccount(account) && !isCodexChatgptPlanAccount(account);
                    return (
                      <CodexPoolAccountCard
                        key={account.id}
                        page={props}
                        account={account}
                        usage={usage}
                        inputText={renderInputTextUsage(usage)}
                        disabledModelCount={parseModelRuleText(accountModelRuleDrafts[account.id] ?? "").length}
                        overloadCount={overload.counts ? overload.counts[account.id] ?? 0 : undefined}
                        onOverload={showOverloadHistory}
                        onReauthorize={(accountId) =>
                          requestCodexOpenAddAccount({ targetAccountId: accountId, tab: "tempLogin" })
                        }
                      >
                        {collection && poolMemberIds.has(account.id) && (
                          <>
                            {predictions.settings && (
                              <CodexPredictionChoice rules={predictions} target={{ scope: 'account', id: account.id }}
                                label={t('settings.general.codexEnhancements.predictions.member')} disabled={busy} />
                            )}
                            {localOAuth && (
                              <CodexPoolMemberSpeed disabled={busy} value={collection.accountSpeeds?.[account.id]}
                                onSave={async (value) => setState(await codexLocalAccessService.updateCodexLocalAccessAccountSpeed(account.id, value))} />
                            )}
                            {localOAuth && !collection.officialAccountBindings?.[account.id] && (
                              <CodexPoolQuotaFloor disabled={busy} value={collection.accountQuotaFloors?.[account.id]}
                                onSave={async (value) => setState(await codexLocalAccessService.updateCodexLocalAccessAccountQuotaFloor(account.id, value))} />
                            )}
                            <CodexPoolAccountConcurrency disabled={busy} globalLimit={collection.maxAccountConcurrency} value={collection.accountConcurrencyLimits?.[account.id] ?? null}
                              onSave={async (value) => setState(await codexLocalAccessService.updateCodexLocalAccessAccountConcurrencyLimit(account.id, value))} />
                          </>
                        )}
                      </CodexPoolAccountCard>
                    );
                  })
                )}
              </div>
            </section>

            <section className="codex-api-service-panel" hidden={!routing}>
              <div className="codex-api-service-panel-head">
                <h2 className="codex-api-service-title-with-icon">
                  <Route size={16} />
                  {t("codex.apiService.routing.optionsTitle", "调度选项")}
                </h2>
                <div className="codex-api-service-head-actions">
                  {props.active && routing && collection?.gatewayMode === "native" && (
                    <CodexAcpSessions disabled={busy || routingSaving} waitMs={collection.accountConcurrencyWaitMs} />
                  )}
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => void handleSaveRoutingOptions()}
                    disabled={busy || routingSaving || !collection}
                  >
                    <Check size={14} />
                    {t("codex.apiService.routing.saveOptions", "保存选项")}
                  </button>
                </div>
              </div>
              <div className="codex-api-service-config-list codex-api-service-routing-form">
                <label>
                  <span>{t("codex.localAccess.routingLabel", "调度策略")}</span>
                  <SingleSelectDropdown
                    value={routingStrategy}
                    options={routingOptions}
                    onChange={(value) => void handleUpdateRouting(value)}
                    disabled={busy || !collection}
                    ariaLabel={t("codex.localAccess.routingLabel", "调度策略")}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.sessionAffinity",
                      "会话亲和",
                    )}
                  </span>
                  <input
                    type="checkbox"
                    checked={sessionAffinityDraft}
                    onChange={(event) =>
                      setSessionAffinityDraft(event.target.checked)
                    }
                    disabled={routingSaving || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.sessionAffinityTtl",
                      "过期时间（秒）",
                    )}
                  </span>
                  <input
                    type="number"
                    min={60}
                    max={86400}
                    value={sessionAffinityTtlDraft}
                    onChange={(event) =>
                      setSessionAffinityTtlDraft(event.target.value)
                    }
                    disabled={routingSaving || !collection}
                  />
                </label>
                <SwitchNoticeSelect
                  value={switchNoticeModeDraft}
                  disabled={busy || routingSaving || !collection}
                  onChange={setSwitchNoticeModeDraft}
                />
                <CodexSessionIdentityMappingControl
                  checked={sessionIdentityMappingEnabledDraft}
                  disabled={busy || routingSaving || !collection}
                  onChange={setSessionIdentityMappingEnabledDraft}
                />
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.responsesWebsockets",
                      "Responses WebSocket",
                    )}
                  </span>
                  <input
                    type="checkbox"
                    checked={responsesWebsocketsEnabledDraft}
                    onChange={(event) =>
                      setResponsesWebsocketsEnabledDraft(event.target.checked)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                {collection?.gatewayMode === "native" && (
                  <>
                  <CodexChatHistoryControl
                    checked={chatSkipOldReasoningDraft}
                    onChange={setChatSkipOldReasoningDraft}
                    disabled={busy || routingSaving}
                  />
                  <CodexChatToolSearchControl
                    checked={chatClientToolSearchDraft}
                    onChange={setChatClientToolSearchDraft}
                    disabled={busy || routingSaving}
                  />
                  </>
                )}
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.maxRetryCredentials",
                      "重试账号数",
                    )}
                  </span>
                  <input
                    type="number"
                    min={0}
                    max={8}
                    value={maxRetryCredentialsDraft}
                    onChange={(event) =>
                      setMaxRetryCredentialsDraft(event.target.value)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t("codex.apiService.routing.maxRetryInterval", "重试等待")}
                  </span>
                  <input
                    type="number"
                    min={0}
                    max={30}
                    value={maxRetryIntervalDraft}
                    onChange={(event) =>
                      setMaxRetryIntervalDraft(event.target.value)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t("codex.apiService.routing.disableCooling", "禁用冷却")}
                  </span>
                  <input
                    type="checkbox"
                    checked={disableCoolingDraft}
                    onChange={(event) =>
                      setDisableCoolingDraft(event.target.checked)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.immediateSseResponse",
                      "SSE 立即返回 200",
                    )}
                  </span>
                  <input
                    type="checkbox"
                    checked={immediateSseResponseDraft}
                    onChange={(event) =>
                      setImmediateSseResponseDraft(event.target.checked)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.maxConcurrentImageRequests",
                      "Image requests per account",
                    )}
                  </span>
                  <input
                    type="number"
                    min={1}
                    max={16}
                    value={maxConcurrentImageRequestsDraft}
                    onChange={(event) =>
                      setMaxConcurrentImageRequestsDraft(event.target.value)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.maxAccountConcurrency",
                      "Account concurrency",
                    )}
                  </span>
                  <input
                    type="number"
                    min={0}
                    max={64}
                    value={maxAccountConcurrencyDraft}
                    onChange={(event) =>
                      setMaxAccountConcurrencyDraft(event.target.value)
                    }
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t(
                      "codex.apiService.routing.accountConcurrencyWait",
                      "Concurrency wait (s)",
                    )}
                  </span>
                  <input
                    type="number"
                    min={0}
                    max={1800}
                    value={accountConcurrencyWaitDraft}
                    onChange={(event) =>
                      setAccountConcurrencyWaitDraft(event.target.value)
                    }
                    disabled={busy || !collection}
                  />
                </label>
              </div>
              <div className="codex-api-service-auto-remove-reauth">
                <label className="codex-api-service-auto-remove-reauth-toggle">
                  <div className="codex-api-service-auto-remove-reauth-copy">
                    <strong>
                      {t(
                        "codex.apiService.routing.autoRemoveReauth",
                        "账号掉登时自动移出 API 服务池",
                      )}
                    </strong>
                    <span>
                      {t(
                        "codex.apiService.routing.autoRemoveReauthHint",
                        "默认关闭；开启后，账号确认掉登或停用时自动移出服务池，不删除账号本身。",
                      )}
                    </span>
                  </div>
                  <input
                    type="checkbox"
                    role="switch"
                    checked={Boolean(collection?.autoRemoveReauthAccounts)}
                    onChange={(event) =>
                      void handleToggleAutoRemoveReauthAccounts(event.target.checked)
                    }
                    disabled={busy || autoRemoveReauthSaving || !collection}
                  />
                </label>
                {collection?.autoRemoveReauthAccounts && cleanupRevokedMembers.length > 0 && (
                  <div className="codex-api-service-auto-remove-reauth-existing">
                    <span>
                      {t("codex.apiService.routing.autoRemoveReauthExistingHint", {
                        count: cleanupRevokedMembers.length,
                        defaultValue:
                          "当前服务池中仍有 {{count}} 个已掉登/封禁成员，可立即一键清理。",
                      })}
                    </span>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => setCleanupRevokedModalOpen(true)}
                      disabled={busy || cleanupRevokedBusy}
                    >
                      <Trash2 size={13} />
                      {t("codex.apiService.revokedCleanup.action", {
                        count: cleanupRevokedMembers.length,
                        defaultValue: "清理失效成员 ({{count}})",
                      })}
                    </button>
                  </div>
                )}
              </div>
              <CodexLargeUploadQueue active={props.active} />
            </section>
          </div>
        )}


        {activeTab === "models" && (
          <div className="codex-service-models">
            <section className="codex-api-service-panel">
              <div className="codex-api-service-panel-head">
                <h2>
                  {t("codex.apiService.models.availableTitle", "可用模型")}
                </h2>
                <div className="codex-api-service-head-actions">
                  <CodexApiModelRefreshButton onNotice={setNotice} onError={setError} />
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={handleOpenPricingModal}
                    disabled={!collection}
                  >
                    <BadgeDollarSign size={14} />
                    {t("codex.apiService.models.pricingAction", "价格设置")}
                  </button>
                  <button
                    type="button"
                    className="folder-icon-btn"
                    aria-label={`${t("common.copy")} · ${t("codex.localAccess.modelId")}`}
                    title={t("common.copy")}
                    onClick={() => void handleCopy("modelId", selectedModelId)}
                    disabled={!selectedModelId}
                  >
                    {copiedField === "modelId" ? (
                      <Check size={14} />
                    ) : (
                      <Copy size={14} />
                    )}
                  </button>
                </div>
              </div>
              <ModelList ids={modelIds} selected={selectedModelId} select={setSelectedModelId} />
            </section>
            <section className="codex-api-service-panel">
              <div className="codex-api-service-panel-head">
                <h2>{t("codex.apiService.models.rulesTitle", "模型规则")}</h2>
                <div className="codex-api-service-head-actions">
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => setModelAliasesText((draft) => appendClaudeCodeModelAliases(draft, modelIds))}
                    disabled={busy || claudeCodeAliasDraft === modelAliasesText}
                  >
                    {t("codex.apiService.models.claudeCodePreset")}
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => void handleSaveModelRules()}
                    disabled={busy || !collection}
                  >
                    <Check size={14} />
                    {t("codex.apiService.models.saveRules", "保存规则")}
                  </button>
                </div>
              </div>
              {collection?.gatewayMode === "native" && (
                <div className="codex-service-compaction">
                  <div className="codex-service-compaction-field">
                    <span title={t("codex.apiService.models.compactionModel")}>
                      {t("codex.apiService.models.compactionModel")}
                    </span>
                    <CodexCompactionModelSelect
                      ids={modelIds}
                      value={compactionModel}
                      disabled={busy}
                      onChange={setCompactionModel}
                    />
                  </div>
                  <p>{t("codex.apiService.models.compactionHint")}</p>
                </div>
              )}
              <div className="codex-api-service-policy-grid model-rules">
                <label>
                  <span>
                    {t("codex.apiService.models.aliasTitle", "模型别名")}
                  </span>
                  <textarea
                    value={modelAliasesText}
                    onChange={(event) =>
                      setModelAliasesText(event.target.value)
                    }
                    placeholder={t(
                      "codex.apiService.models.aliasPlaceholder",
                      "gpt-5 => g5；保留原模型加 +",
                    )}
                    disabled={busy || !collection}
                  />
                </label>
                <label>
                  <span>
                    {t("codex.apiService.models.excludedTitle", "隐藏模型")}
                  </span>
                  <textarea
                    value={excludedModelsText}
                    onChange={(event) =>
                      setExcludedModelsText(event.target.value)
                    }
                    placeholder={t(
                      "codex.apiService.models.excludedPlaceholder",
                      "每行一个模型或通配符，例如 gpt-5-*",
                    )}
                    disabled={busy || !collection}
                  />
                </label>
              </div>
            </section>
            {collection && (
              <section className="codex-api-service-panel codex-service-images"
                aria-label={t('capabilityFallback.capability.image_generation')}>
                <CodexImageForwardConfig
                  accounts={accounts}
                  accountIds={collection.imageGenerationAccountIds}
                  imageGenerationModel={collection.imageGenerationModel}
                  accountModels={collection.imageGenerationAccountModels}
                  disabled={busy}
                  maskAccountText={maskAccountText}
                  onSave={(ids, models) => codexLocalAccessService.updateCodexLocalAccessImageGenerationAccounts(ids, models).then(setState)}
                />
                <CodexImageModelSelect
                  model={collection.imageGenerationModel}
                  models={collection.imageGenerationModels}
                  deletedModels={collection.imageGenerationDeletedModels}
                  catalogUpdatedAt={collection.updatedAt}
                  mainModel={collection.imageGenerationMainModel}
                  disabled={busy}
                  onSave={(model) => codexLocalAccessService.updateCodexLocalAccessImageGenerationModel(model).then(setState)}
                  onSaveMainModel={(model) => codexLocalAccessService.updateCodexLocalAccessImageGenerationMainModel(model).then(setState)}
                />
              </section>
            )}
          </div>
        )}

        {props.active && activeTab === "logs" && (
          <section className="codex-api-service-panel">
            <div className="codex-api-service-panel-head codex-api-service-log-panel-head">
              <div
                className="codex-api-service-subtabs"
                role="tablist"
                aria-label={t("codex.apiService.tabs.logs", "统计与日志")}
              >
                {statsLogTabs.map((tab) => (
                  <button
                    key={tab.key}
                    type="button"
                    role="tab"
                    aria-selected={statsLogTab === tab.key}
                    className={statsLogTab === tab.key ? "active" : ""}
                    onClick={() => {
                      setOverloadAccount(null);
                      setStatsLogTab(tab.key);
                    }}
                  >
                    {tab.label}
                  </button>
                ))}
              </div>
              <div className="codex-api-service-head-actions">
                {statsLogTab === "accounts" && (
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => showHighTokenRequests()}>
                    {t("codex.apiService.logs.highTokenRequests")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => void handleRefreshStatsDetails()}
                  disabled={busy || statsDetailsRefreshing}
                  title={t("codex.localAccess.refreshStats", "刷新统计")}
                >
                  <RefreshCw
                    size={14}
                    className={statsDetailsRefreshing ? "loading-spinner" : ""}
                  />
                  {t("common.refresh", "刷新")}
                </button>
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  onClick={() => void handleClearStats()}
                  disabled={busy}
                >
                  <Trash2 size={14} />
                  {t("codex.localAccess.clearStats", "清除统计")}
                </button>
              </div>
            </div>

            {(statsLogTab === 'usage') && <ServiceUsage page={props} />}
            {statsLogTab === "accounts" && overload.error && <p role="status">{t("codex.overload.countUnavailable")}</p>}
            {(statsLogTab === 'accounts' || statsLogTab === 'models' || statsLogTab === 'keys') && (
              <CodexServiceUsageTable key={statsLogTab} mode={statsLogTab} page={props}
                accounts={displayMemberAccounts} accountStats={accountStats} overloadCounts={overload.counts}
                onOverload={showOverloadHistory} onHighTokens={showHighTokenRequests} />
            )}

            {statsLogTab === "logs" && (
              overloadAccount
                ? <CodexOverloadHistory key={`${overloadAccount.id}:${statsTimeRange.startAt}:${statsTimeRange.endAt}`}
                    accountId={overloadAccount.id} accountName={maskAccountText(overloadAccount.name)}
                    startAt={statsTimeRange.startAt} endAt={statsTimeRange.endAt}
                    onClose={() => setOverloadAccount(null)} />
                : <CodexApiRequestLogs {...props} onOpenRouting={() => { setRouting(true); setActiveTab("accounts"); }} />
            )}
          </section>
        )}
      </main>

      {timeoutsModalOpen && (
        <div
          className="modal-overlay codex-api-service-pricing-overlay"
          role="presentation"
        >
          <div
            className="modal codex-api-service-timeouts-modal"
            {...timeoutsDialog} aria-labelledby="codex-api-service-timeouts-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="codex-api-service-timeouts-title">
                  {t("codex.apiService.timeouts.title", "超时与重试")}
                </h2>
                <p className="codex-api-service-pricing-desc">
                  {t(
                    "codex.apiService.timeouts.desc",
                    "单位为秒，保存后会重启或重载 API 服务。",
                  )}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setTimeoutsModalOpen(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X size={18} />
              </button>
            </div>
            <DialogSectionNav label={t("codex.apiService.timeouts.title")} />
            <div className="modal-body codex-api-service-timeouts-body">
              <ModalErrorMessage message={timeoutsError} className="codex-api-service-message error" />
              <section className="codex-api-service-timeout-section codex-api-service-timeout-preset-section"
                data-dialog-section={t("codex.apiService.timeouts.presetTitle")}>
                <h3>
                  {t("codex.apiService.timeouts.presetTitle", "参数方案")}
                </h3>
                <div className="codex-api-service-timeout-preset-row">
                  <div className="codex-api-service-timeout-preset-select">
                    <span>
                      {t("codex.apiService.timeouts.presetSelect", "选择方案")}
                    </span>
                    <SingleSelectDropdown
                      value={selectedTimeoutPresetId}
                      options={timeoutPresetOptions.map((preset) => ({
                        value: preset.id,
                        label: preset.name,
                      }))}
                      onChange={(value) => applyTimeoutPreset(value)}
                      ariaLabel={t("codex.apiService.timeouts.presetSelect", "选择方案")}
                    />
                  </div>
                  <label className="codex-api-service-timeout-preset-name">
                    <span>
                      {t("codex.apiService.timeouts.presetName", "方案名称")}
                    </span>
                    <input
                      type="text"
                      maxLength={40}
                      value={timeoutPresetNameDraft}
                      onChange={(event) => {
                        setTimeoutsError("");
                        setTimeoutPresetNameDraft(event.target.value);
                      }}
                      placeholder={t(
                        "codex.apiService.timeouts.presetNamePlaceholder",
                        "新的自定义方案",
                      )}
                    />
                  </label>
                </div>
                <div className="codex-api-service-timeout-preset-actions">
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => void handleCreateTimeoutPreset()}
                    disabled={!collection || busy}
                  >
                    <Plus size={14} />
                    {t("codex.apiService.timeouts.saveAsPreset", "另存为方案")}
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => void handleUpdateTimeoutPreset()}
                    disabled={
                      !collection || !selectedTimeoutPresetIsCustom || busy
                    }
                  >
                    <Check size={14} />
                    {t(
                      "codex.apiService.timeouts.updatePreset",
                      "更新当前方案",
                    )}
                  </button>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm danger"
                    onClick={() => void handleDeleteTimeoutPreset()}
                    disabled={
                      !collection || !selectedTimeoutPresetIsCustom || busy
                    }
                  >
                    <Trash2 size={14} />
                    {t("codex.apiService.timeouts.deletePreset", "删除方案")}
                  </button>
                </div>
              </section>
              <section className="codex-api-service-timeout-section codex-api-service-timeout-request-section">
                <div className="codex-api-service-policy-grid">
                  <CodexReceiveTimeoutField
                    label={t("codex.apiService.timeouts.requestBody")}
                    description={t("codex.apiService.timeouts.requestBodyHelp")}
                    value={timeoutDrafts.legacyRequestReadTimeoutMs}
                    error={receiveTimeoutError?.field === "legacyRequestReadTimeoutMs" ? receiveTimeoutError : null}
                    onChange={(value) => updateTimeoutDraft("legacyRequestReadTimeoutMs", value)}
                  />
                </div>
              </section>
              <section className="codex-api-service-timeout-section codex-api-service-timeout-stream-section"
                data-dialog-section={t("codex.apiService.timeouts.sidecarTitle")}>
                <h3>
                  {t("codex.apiService.timeouts.sidecarTitle", "流式超时")}
                </h3>
                <div className="codex-api-service-policy-grid">
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.streamOpen", "流打开超时")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      ref={timeoutFocusField === "sidecarStreamOpenTimeoutMs" ? timeoutFieldRef : undefined}
                      value={timeoutDrafts.sidecarStreamOpenTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarStreamOpenTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.streamIdle", "流空闲超时")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      ref={timeoutFocusField === "sidecarStreamIdleTimeoutMs" ? timeoutFieldRef : undefined}
                      value={timeoutDrafts.sidecarStreamIdleTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarStreamIdleTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.imageOpen", "图片流打开")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      ref={timeoutFocusField === "sidecarImageStreamOpenTimeoutMs" ? timeoutFieldRef : undefined}
                      value={timeoutDrafts.sidecarImageStreamOpenTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarImageStreamOpenTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.imageIdle", "图片流空闲")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      ref={timeoutFocusField === "sidecarImageStreamIdleTimeoutMs" ? timeoutFieldRef : undefined}
                      value={timeoutDrafts.sidecarImageStreamIdleTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarImageStreamIdleTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.openAttempts", "打开尝试")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={3}
                      value={timeoutDrafts.sidecarStreamOpenMaxAttempts}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarStreamOpenMaxAttempts",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.keepalive", "Keep-alive")}
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={300}
                      value={timeoutDrafts.sidecarStreamKeepaliveSeconds}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarStreamKeepaliveSeconds",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.bootstrapRetries",
                        "启动重试",
                      )}
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={5}
                      value={timeoutDrafts.sidecarStreamingBootstrapRetries}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "sidecarStreamingBootstrapRetries",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                </div>
              </section>
              <section className="codex-api-service-timeout-section codex-api-service-timeout-retry-section"
                data-dialog-section={t("codex.apiService.timeouts.retryTitle")}>
                <h3>
                  {t("codex.apiService.timeouts.retryTitle")}
                </h3>
                <div className="codex-api-service-policy-grid">
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.sendRetryAttempts",
                        "发送重试",
                      )}
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={5}
                      value={timeoutDrafts.upstreamSendRetryAttempts}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "upstreamSendRetryAttempts",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.sendRetryBaseDelay",
                        "发送基础延迟(ms)",
                      )}
                    </span>
                    <input
                      type="number"
                      min={50}
                      max={10000}
                      value={timeoutDrafts.upstreamSendRetryBaseDelayMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "upstreamSendRetryBaseDelayMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.sendRetryMaxDelay",
                        "发送最大延迟(ms)",
                      )}
                    </span>
                    <input
                      type="number"
                      min={50}
                      max={10000}
                      value={timeoutDrafts.upstreamSendRetryMaxDelayMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "upstreamSendRetryMaxDelayMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.singleStatusAttempts",
                        "单账号重试",
                      )}
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={5}
                      value={timeoutDrafts.singleAccountStatusRetryAttempts}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "singleAccountStatusRetryAttempts",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.singleStatusBaseDelay",
                        "单账号基础延迟(ms)",
                      )}
                    </span>
                    <input
                      type="number"
                      min={50}
                      max={10000}
                      value={timeoutDrafts.singleAccountStatusRetryBaseDelayMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "singleAccountStatusRetryBaseDelayMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.singleStatusMaxDelay",
                        "单账号最大延迟(ms)",
                      )}
                    </span>
                    <input
                      type="number"
                      min={50}
                      max={10000}
                      value={timeoutDrafts.singleAccountStatusRetryMaxDelayMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "singleAccountStatusRetryMaxDelayMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                </div>
              </section>
              <section className="codex-api-service-timeout-section codex-api-service-timeout-websocket-section"
                data-dialog-section={t("codex.apiService.timeouts.websocketTitle")}>
                <h3>
                  {t(
                    "codex.apiService.timeouts.websocketTitle",
                    "WebSocket 设置",
                  )}
                </h3>
                <div className="codex-api-service-policy-grid">
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.websocketConnect",
                        "连接超时",
                      )}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      value={timeoutDrafts.websocketConnectTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "websocketConnectTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label title={t("codex.apiService.timeouts.websocketBudgetHelp")}>
                    <span>{t("codex.apiService.timeouts.websocketBudget")}</span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      value={timeoutDrafts.websocketConnectBudgetMs}
                      onChange={(event) =>
                        updateTimeoutDraft("websocketConnectBudgetMs", event.target.value)
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.websocketInitial",
                        "首包超时",
                      )}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      value={timeoutDrafts.websocketInitialMessageTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "websocketInitialMessageTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <CodexReceiveTimeoutField
                    label={t("codex.apiService.timeouts.websocketFragment")}
                    description={t("codex.apiService.timeouts.websocketFragmentHelp")}
                    value={timeoutDrafts.websocketFragmentTimeoutMs}
                    error={receiveTimeoutError?.field === "websocketFragmentTimeoutMs" ? receiveTimeoutError : null}
                    onChange={(value) => updateTimeoutDraft("websocketFragmentTimeoutMs", value)}
                  />
                  <label>
                    <span>
                      {t("codex.apiService.timeouts.websocketIdle", "空闲超时")}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={1800}
                      value={timeoutDrafts.websocketIdleTimeoutMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "websocketIdleTimeoutMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                  <label>
                    <span>
                      {t(
                        "codex.apiService.timeouts.websocketHeartbeat",
                        "心跳间隔",
                      )}
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={600}
                      value={timeoutDrafts.websocketHeartbeatIntervalMs}
                      onChange={(event) =>
                        updateTimeoutDraft(
                          "websocketHeartbeatIntervalMs",
                          event.target.value,
                        )
                      }
                    />
                  </label>
                </div>
              </section>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => void handleRepriceRequestLogs()}
                disabled={busy || pricingRepriceActive}
              >
                <RefreshCw size={15} className={pricingRepriceActive ? "loading-spinner" : ""} />
                {t("codex.apiService.models.pricingReprice", "重算历史估值")}
              </button>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={handleResetTimeoutDrafts}
              >
                {t("codex.apiService.timeouts.resetDefaults", "恢复默认")}
              </button>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setTimeoutsModalOpen(false)}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleSaveTimeouts()}
                disabled={busy}
              >
                <Check size={15} />
                {t("common.save", "保存")}
              </button>
            </div>
          </div>
        </div>
      )}

      {accountModelRulesOpen && (
        <div
          className="modal-overlay codex-api-service-pricing-overlay"
          role="presentation"
        >
          <div
            className="modal codex-api-service-pricing-modal"
            {...rulesDialog} aria-labelledby="codex-api-service-account-model-rules-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="codex-api-service-account-model-rules-title">
                  {t(
                    "codex.apiService.accountModelRules.title",
                    "账号禁用模型",
                  )}
                </h2>
                <p className="codex-api-service-pricing-desc">
                  {t(
                    "codex.apiService.accountModelRules.desc",
                    "命中规则的账号不会参与该模型请求；每行一个模型或通配符。",
                  )}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={handleCloseAccountModelRules}
                aria-label={t("common.close", "关闭")}
              >
                <X size={18} />
              </button>
            </div>
            <div className="modal-body codex-api-service-pricing-body">
              <ModalErrorMessage message={accountModelRuleError} className="codex-api-service-message error" />
              <div className="codex-api-service-policy-actions">
                <label className="codex-api-service-account-model-bulk">
                  <span>
                    {t(
                      "codex.apiService.accountModelRules.bulkLabel",
                      "批量规则",
                    )}
                  </span>
                  <textarea
                    value={accountModelRuleBulkText}
                    onChange={(event) =>
                      setAccountModelRuleBulkText(event.target.value)
                    }
                    placeholder={t(
                      "codex.apiService.accountModelRules.placeholder",
                      "gpt-6-luna\ngpt-6-*",
                    )}
                  />
                </label>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={handleApplyAccountModelRuleBulk}
                  disabled={busy || accountModelRuleSelected.size === 0}
                >
                  {t(
                    "codex.apiService.accountModelRules.applySelected",
                    "应用到已选",
                  )}
                </button>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() =>
                    setAccountModelRuleSelected(
                      accountModelRuleAllSelected
                        ? new Set()
                        : new Set(memberAccounts.map((account) => account.id)),
                    )
                  }
                  disabled={memberAccounts.length === 0}
                >
                  {accountModelRuleAllSelected
                    ? t(
                        "codex.apiService.accountModelRules.clearSelection",
                        "清除选择",
                      )
                    : t(
                        "codex.apiService.accountModelRules.selectAll",
                        "全选账号",
                      )}
                </button>
              </div>
              <div className="codex-api-service-account-model-list">
                {memberAccounts.map((account) => {
                  const presentation = buildCodexAccountPresentation(
                    account,
                    t,
                  );
                  return (
                    <div
                      key={account.id}
                      className="codex-api-service-account-model-row"
                    >
                      <label className="codex-api-service-account-model-check">
                        <input
                          type="checkbox"
                          checked={accountModelRuleSelected.has(account.id)}
                          onChange={(event) => {
                            setAccountModelRuleSelected((selected) => {
                              const next = new Set(selected);
                              if (event.target.checked) {
                                next.add(account.id);
                              } else {
                                next.delete(account.id);
                              }
                              return next;
                            });
                          }}
                        />
                        <CodexApiServiceAccountLabel presentation={presentation} mask={maskAccountText} />
                      </label>
                      <textarea
                        value={accountModelRuleDrafts[account.id] ?? ""}
                        onChange={(event) =>
                          setAccountModelRuleDrafts((drafts) => ({
                            ...drafts,
                            [account.id]: event.target.value,
                          }))
                        }
                        placeholder={t(
                          "codex.apiService.accountModelRules.placeholder",
                          "gpt-6-luna\ngpt-6-*",
                        )}
                        disabled={busy}
                      />
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={handleCloseAccountModelRules}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleSaveAccountModelRules()}
                disabled={busy}
              >
                <Check size={15} />
                {t("common.save", "保存")}
              </button>
            </div>
          </div>
        </div>
      )}

      {accountModelMappingsOpen && (
        <div
          className="modal-overlay codex-api-service-pricing-overlay"
          role="presentation"
        >
          <div
            className="modal codex-api-service-pricing-modal"
            {...mappingDialog} aria-labelledby="codex-api-service-account-model-mappings-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="codex-api-service-account-model-mappings-title">
                  {t(
                    "codex.apiService.accountModelMappings.title",
                    "账号模型映射",
                  )}
                </h2>
                <p className="codex-api-service-pricing-desc">
                  {t(
                    "codex.apiService.accountModelMappings.desc",
                    "只改这个账号被抽中后发给上游的模型名。左侧是调用方请求的模型，右侧是实际上游模型。上下文窗口可选，官方 / DeepSeek 留空则保留厂商默认值。",
                  )}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={handleCloseAccountModelMappings}
                aria-label={t("common.close", "关闭")}
              >
                <X size={18} />
              </button>
            </div>
            <div className="modal-body codex-api-service-pricing-body">
              <ModalErrorMessage message={accountModelMappingError} className="codex-api-service-message error" />
              {mappingMemberAccounts.length === 0 ? (
                <div className="codex-api-service-empty">
                  {t("codex.apiService.accountModelMappings.empty")}
                </div>
              ) : (
                mappingMemberAccounts.map((account) => {
                  const presentation = buildCodexAccountPresentation(account, t);
                  const rows =
                    accountModelMappingDrafts[account.id] ??
                    mappingDraftsFromAccount(account);
                  return (
                    <div
                      key={account.id}
                      className="codex-api-service-mapping-account"
                    >
                      <div className="codex-api-service-mapping-account-head">
                        <CodexApiServiceAccountLabel presentation={presentation} mask={maskAccountText} />
                        <div className="codex-api-service-head-actions">
                          {isCodexApiKeyAccount(account) && <button
                            type="button"
                            className="btn btn-secondary btn-sm"
                            onClick={() =>
                              fillDeepSeekAccountModelMappings(account.id)
                            }
                            disabled={busy}
                          >
                            {t(
                              "codex.apiService.accountModelMappings.fillDeepSeek",
                              "填入 DeepSeek",
                            )}
                          </button>}
                          <button
                            type="button"
                            className="btn btn-secondary btn-sm"
                            onClick={() => addAccountModelMappingRow(account.id)}
                            disabled={busy}
                          >
                            <Plus size={14} />
                            {t(
                              "codex.apiService.accountModelMappings.addRow",
                              "添加一行",
                            )}
                          </button>
                        </div>
                      </div>
                      <div className="codex-api-service-mapping-rows">
                        {rows.map((row, index) => (
                          <div
                            key={`${account.id}-${index}`}
                            className="codex-api-service-mapping-row"
                          >
                            <label>
                              <span>
                                {t(
                                  "codex.apiService.accountModelMappings.clientModel",
                                  "请求模型",
                                )}
                              </span>
                              <input
                                value={row.clientModel}
                                onChange={(event) =>
                                  updateAccountModelMappingDraft(
                                    account.id,
                                    index,
                                    "clientModel",
                                    event.target.value,
                                  )
                                }
                                placeholder="gpt-5.6-sol"
                                disabled={busy}
                              />
                            </label>
                            <span className="codex-api-service-mapping-arrow">
                              →
                            </span>
                            <label>
                              <span>
                                {t(
                                  "codex.apiService.accountModelMappings.upstreamModel",
                                  "发送模型",
                                )}
                              </span>
                              <input
                                value={row.upstreamModel}
                                onChange={(event) =>
                                  updateAccountModelMappingDraft(
                                    account.id,
                                    index,
                                    "upstreamModel",
                                    event.target.value,
                                  )
                                }
                                placeholder="deepseek-v4-flash"
                                disabled={busy}
                              />
                            </label>
                            <label>
                              <span>
                                {t(
                                  "codex.experimentalModelCatalog.models.contextWindow",
                                  "上下文窗口",
                                )}
                              </span>
                              <input
                                value={row.contextWindow ?? ""}
                                onChange={(event) =>
                                  updateAccountModelMappingDraft(
                                    account.id,
                                    index,
                                    "contextWindow",
                                    event.target.value,
                                  )
                                }
                                placeholder={t("codex.experimentalModelCatalog.models.contextDefaultShort")}
                                inputMode="numeric"
                                disabled={busy}
                              />
                            </label>
                            <button
                              type="button"
                              className="folder-icon-btn"
                              onClick={() =>
                                removeAccountModelMappingRow(account.id, index)
                              }
                              disabled={busy}
                              aria-label={t("common.delete", "删除")}
                            >
                              <Trash2 size={14} />
                            </button>
                          </div>
                        ))}
                      </div>
                    </div>
                  );
                })
              )}
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={handleCloseAccountModelMappings}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleSaveAccountModelMappings()}
                disabled={busy || mappingMemberAccounts.length === 0}
              >
                <Check size={15} />
                {t("common.save", "保存")}
              </button>
            </div>
          </div>
        </div>
      )}

      {pricingModalOpen && (
        <div
          className="modal-overlay codex-api-service-pricing-overlay"
          role="presentation"
        >
          <div
            className="modal codex-api-service-pricing-modal"
            {...pricingDialog} aria-labelledby="codex-api-service-pricing-title"
          >
            <div className="modal-header">
              <div>
                <h2 id="codex-api-service-pricing-title">
                  {t("codex.apiService.models.pricingTitle", "模型价格设置")}
                </h2>
                <p className="codex-api-service-pricing-desc">
                  {t(
                    "codex.apiService.models.pricingDesc",
                    "单位为 USD / 1M tokens，仅用于本地价值统计。",
                  )}
                </p>
              </div>
              <button
                type="button"
                className="modal-close"
                onClick={() => setPricingModalOpen(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X size={18} />
              </button>
            </div>
            <div className="modal-body codex-api-service-pricing-body">
              <ModalErrorMessage message={pricingError} className="codex-api-service-message error" />
              {pricingRepriceProgress && (
                <div
                  className={`codex-api-service-pricing-reprice is-${pricingRepriceProgress.phase}`}
                >
                  <div className="codex-api-service-pricing-reprice-head">
                    <span>{pricingRepriceStatusText}</span>
                    <strong>{pricingRepricePercent}%</strong>
                  </div>
                  <div className="codex-api-service-reprice-track">
                    <div
                      className="codex-api-service-reprice-fill"
                      style={{ width: `${pricingRepricePercent}%` }}
                    />
                  </div>
                </div>
              )}
              <CodexModelPriceEditor
                drafts={pricingDrafts}
                issue={pricingIssue}
                onUpdate={updatePricingDraft}
                onReset={resetPricingDraft}
              />
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => setPricingModalOpen(false)}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleSaveModelPricings()}
                disabled={busy || pricingRepriceActive}
              >
                <Check size={15} />
                {t("common.save", "保存")}
              </button>
            </div>
          </div>
        </div>
      )}

      <CodexApiServiceTestDialog
        open={testDialogOpen}
        onClose={handleCloseTestDialog}
        t={t}
        testCatalog={testCatalog}
        running={testDialogRunning}
        onClearChat={clearTestChat}
        messages={testChatMessages}
        scrollRef={testChatScrollRef}
        formatLatencyMs={formatLatencyMs}
        error={testDialogError}
        chatInput={testChatInput}
        onChatInputChange={setTestChatInput}
        onSend={handleSendTestChatMessage}
      />

      <CodexAccountPoolHealthModal
        unconfirmedCount={displayPoolHealth.unconfirmed}
        isOpen={healthModalOpen}
        accountIds={memberIds}
        pausedAccountIds={collection?.pausedAccountIds}
        officialAccountBindings={collection?.officialAccountBindings}
        accounts={healthAccounts}
        unconfirmedAccountIds={unconfirmedAccountIds}
        accountHealth={state?.accountHealth ?? []}
        accountPoolHealth={state?.accountPoolHealth ?? []}
        recoverySuppressedAccountIds={
          state?.recoverySuppressedAccountIds ?? []
        }
        actionBusy={busy}
        maskAccountText={maskAccountText}
        onClose={() => setHealthModalOpen(false)}
        onRecover={(accountId) => handleRecoverAccounts([accountId])}
        onRecoverAll={handleRecoverAccounts}
        onReauthorize={(accountId) => {
          setHealthModalOpen(false);
          requestCodexOpenAddAccount({ targetAccountId: accountId, tab: "tempLogin" });
        }}
        cleanupRevokedCount={cleanupRevokedMembers.length}
        onCleanupRevoked={() => {
          setHealthModalOpen(false);
          setCleanupRevokedModalOpen(true);
        }}
      />

      <CodexCleanupRevokedMembersModal
        isOpen={cleanupRevokedModalOpen}
        members={cleanupRevokedMembers}
        busy={busy || cleanupRevokedBusy}
        maskAccountText={maskAccountText}
        onClose={() => setCleanupRevokedModalOpen(false)}
        onConfirm={handleConfirmCleanupRevokedMembers}
      />

      <CodexLocalAccessModal
        isOpen={memberModalOpen}
        pageActive={props.active}
        mode="members"
        state={state}
        onStateChange={setState}
        addressKind={addressKind}
        addressOptions={[
          {
            value: "local",
            label: t("codex.localAccess.addressLocal", "本机"),
          },
          ...(state?.lanBaseUrl
            ? [
                {
                  value: "lan",
                  label: t("codex.localAccess.addressLan", "局域网"),
                },
              ]
            : []),
        ]}
        onAddressKindChange={(value) =>
          setAddressKind(normalizeAddressKind(value))
        }
        accounts={accounts}
        healthAccounts={healthAccounts}
        unconfirmedAccountIds={unconfirmedAccountIds}
        currentQuotaPoolSummary={quotaPoolSummary}
        accountsLoaded={accountsLoaded}
        accountGroups={groups}
        memberView={memberView}
        onAddGrokMember={handleAddGrokMemberToApiService}
        initialSelectedIds={memberIds}
        maskAccountText={maskAccountText}
        onClose={() => setMemberModalOpen(false)}
        onSaveAccounts={async ({
          accountIds, backupAccountIds, preferredAccountIds,
          sessionAffinity, sessionAffinityTtlMs, imageGenerationAccountPolicies,
          officialAccountBindings, sessionIdentityMappingEnabled, switchNoticeMode, chatClientToolSearch, chatSkipOldReasoning,
        }) => {
          return handleSaveMembersFromModal(
            accountIds, backupAccountIds, preferredAccountIds,
            imageGenerationAccountPolicies, officialAccountBindings,
            sessionAffinity, sessionAffinityTtlMs, sessionIdentityMappingEnabled, switchNoticeMode, chatClientToolSearch, chatSkipOldReasoning,
          );
        }}
        onClearStats={() =>
          codexLocalAccessService.clearCodexLocalAccessStats().then(setState)
        }
        onRefreshStats={reloadState}
        onUpdatePort={(port) =>
          codexLocalAccessService
            .updateCodexLocalAccessPort(port)
            .then(setState)
        }
        onUpdateRoutingStrategy={(strategy) =>
          codexLocalAccessService
            .updateCodexLocalAccessRoutingStrategy(strategy)
            .then(setState)
        }
        onUpdateCustomRouting={(rules: CodexLocalAccessCustomRoutingRule[]) =>
          codexLocalAccessService
            .updateCodexLocalAccessCustomRouting(rules)
            .then(setState)
        }
        onUpdateAccessScope={(scope: CodexLocalAccessScope) =>
          codexLocalAccessService
            .updateCodexLocalAccessAccessScope(scope)
            .then(setState)
        }
        onUpdateDebugLogs={(debugLogs) =>
          codexLocalAccessService
            .updateCodexLocalAccessDebugLogs(debugLogs)
            .then(setState)
        }
        onUpdateImageGenerationModel={(model) =>
          codexLocalAccessService
            .updateCodexLocalAccessImageGenerationModel(model)
            .then(setState)
        }
        onUpdateImageGenerationMainModel={(model) =>
          codexLocalAccessService.updateCodexLocalAccessImageGenerationMainModel(model).then(setState)
        }
        onUpdateImageGenerationAccounts={(accountIds, models) =>
          codexLocalAccessService
            .updateCodexLocalAccessImageGenerationAccounts(accountIds, models)
            .then(setState)
        }
        onUpdateUpstreamProxyConfig={(url) =>
          codexLocalAccessService
            .updateCodexLocalAccessUpstreamProxyConfig(url)
            .then(setState)
        }
        onRotateApiKey={() =>
          codexLocalAccessService.rotateCodexLocalAccessApiKey().then(setState)
        }
        onRestartSidecar={handleRestartSidecar}
        onRequestPortRecovery={openPortRecovery}
        onToggleEnabled={() => handleToggleEnabled(true)}
        onRecoverAccounts={handleRecoverAccounts}
        healthActionBusy={busy}
        onStreamTestMessage={({ sessionId, modelId, messages }) =>
          codexLocalAccessService.streamCodexLocalAccessChatTest(
            sessionId,
            modelId,
            messages,
          )
        }
        saving={busy}
        testing={testDialogRunning}
        starting={false}
        portCleanupBusy={portKilling}
        sidecarRestarting={sidecarRestarting}
      />
    </div>
  );
}
