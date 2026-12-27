import { useDialogControls } from '../../hooks/useDialogControls';
import { useRef } from 'react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { ResultSegments, type ResultSegment } from '../workspace/features/ResultSegments';
import { ProviderCommands, ProviderModels } from '../workspace/features/ProviderSections';
import { providerModels, type ProtocolFilter } from '../workspace/features/providerDirectory';
import { WorkspaceIdentity } from '../workspace/WorkspaceAccountSummary';
import { useClipboardFeedback } from "../../hooks/useClipboardFeedback";
import { AccountOverviewToolbar } from '../AccountOverviewToolbar';
import { QuickActions } from '../quick-actions/QuickActions';
import { ResponsiveDisclosure } from '../ResponsiveDisclosure';
import { canShowCodexProviderBalance } from "../../utils/codexDeepSeekAccess";
import { ModelProviderUsagePanel } from "../model-provider/ModelProviderUsagePanel";
import { presentNewApiQuota, resolveModelProviderUsageMode, resolveNewApiQuotaSnapshot } from "../../services/modelProviderUsageService";
import { OpenAIOfficialUsagePanel } from './OpenAIOfficialUsagePanel';
import { OpenAIUsageSettingsButton } from './OpenAIUsageSettingsDialog';
import { currentOpenAIUsageState, isOpenAIOfficialUsageUrl } from '../../utils/openaiOfficialUsage';
import { currentCustomProviderUsageState } from '../../utils/codexCustomProviderUsage';
import { ModalErrorMessage } from "../ModalErrorMessage";
import { Bird, ArrowDownWideNarrow, ArrowDown, ArrowUp, CircleAlert, ChevronDown, Copy, Clock, Database, ExternalLink, FileCode, GripVertical, Link2, LayoutGrid, Pencil, Plus, Rows3, Trash2, X, Search, Settings, Activity, RefreshCw, RotateCw, Play } from "lucide-react";
import { MultiSelectFilterDropdown } from "../MultiSelectFilterDropdown";
import { SingleSelectFilterDropdown } from "../SingleSelectFilterDropdown";
import { SingleSelectDropdown } from "../SingleSelectDropdown";
import { AccountTagFilterDropdown } from "../AccountTagFilterDropdown";
import { PaginationControls } from "../PaginationControls";
import { DEEPSEEK_API_PROVIDER_ID, resolveCodexApiProviderPresetId } from "../../utils/codexProviderPresets";
import { resolveCodexModelProviderForApiKey } from "../../utils/codexModelProviderKeyConfig";
import { normalizeApiKeyFunOfficialUrl } from "../../utils/apikeyFunLinks";
import { getCodexSubscriptionPresentation } from "../../types/codex";
import { CodexQuickConfigCard } from "./CodexQuickConfigCard";
import {
  CodexServicePanelModal,
  type CodexServicePanelActionItem,
  type CodexServicePanelMetricItem,
} from "./CodexServicePanelModal";
import type {
  OAuthBindingSortBy,
  useCodexModelProviderManagerController,
} from "./CodexModelProviderManager";

export type CodexModelProviderManagerViewProps = ReturnType<typeof useCodexModelProviderManagerController>;

/** 渲染 CodexModelProviderManager 的界面；业务状态与动作统一由 Controller 提供。 */
export function CodexModelProviderManagerView(props: CodexModelProviderManagerViewProps) {
  const bindingDialog = useRef<HTMLDivElement>(null);
  useModalFocusTrap(bindingDialog, !!props.providerOauthTarget);
  useEscCloseTopmost(!!props.providerOauthTarget, () => {
    if (!props.providerOauthSaving) props.setProviderOauthPickerId(null);
  }, bindingDialog);

  const {
    formatUsageDetailLabel,
    formatUsageDetailValue,
    formatUsageQuotaValue,
    apiKeyPickerProviderId,
    openProviderPelican,
    batchTestCancelling,
    batchTestDeleting,
    batchTestError,
    batchTestFilter,
    batchTestModalOpen,
    batchTestModelCustom,
    batchTestModelId,
    batchTestModelOptions,
    batchTestResultSelectedProviderIds,
    batchTestSearchQuery,
    batchTestSelectedCount,
    batchTestSelectedProviderIds,
    batchTestSession,
    batchTestStep,
    closeBatchTestModal,
    providerLaunchDialog,
    displayInstances,
    deletingProviders,
    deletingProviderIds,
    draggedProviderCustomSortId,
    enablingProviderId,
    error,
    filteredProviderBatchTestRecords,
    filteredProviderIds,
    filteredProviders,
    formatDateTime,
    formatDurationMs,
    formatProviderBatchTestErrorMessage,
    getInstanceName,
    getProviderInstanceId,
    getSelectedProviderApiKey,
    handleBatchDeleteProviders,
    handleDeleteBatchTestResults,
    handleDeleteProvider,
    handleEnableProvider,
    handleOpenUninitializedInstance,
    handleOpenInstanceConfig,
    handleProviderCustomSortDragMove,
    handleProviderCustomSortDragStart,
    handleProviderInstanceChange,
    handleProviderOauthBindingChange,
    handleProviderSortByChange,
    handleStartBatchProviderTest,
    instancePickerProviderId,
    isAllBatchTestProvidersSelected,
    isAllProvidersSelected,
    isCurrentProviderActive,
    isInstanceReady,
    isProviderCustomSortActive,
    isSponsorProvider,
    loading,
    maskAccountText,
    maskApiKey,
    openingInstanceId,
    moveProviderCustomSortProvider,
    notice,
    openBatchTestModal,
    openCreateModal,
    openEditModal,
    pickerSearchQuery,
    providerBatchTestCounts,
    providerBatchTestFilterOptions,
    providerBatchTestSelectableIds,
    providerBatchTestVisibleProviders,
    providerCustomSortDropTargetId,
    providerCustomSortProviders,
    providerDetailId,
    providerFilterOptions,
    providerNameFilter,
    providerOauthAccounts,
    providerOauthAvailableTags,
    providerOauthEligibleAccounts,
    providerOauthFilteredAccounts,
    providerOauthFilterTypes,
    providerOauthHasExistingBinding,
    providerOauthPagination,
    providerOauthSaving,
    providerOauthError,
    providerOauthSearchQuery,
    providerOauthSelectedAccountId,
    providerOauthSortBy,
    providerOauthSortDirection,
    providerOauthTagFilter,
    providerOauthTarget,
    providerOauthTierCounts,
    providerOauthTierFilterOptions,
    providerReferenceMap,
    byProtocol, matchingProviders, protocol, setProtocol, clearProviderSelection,
    providers,
    providerSortBy,
    providerSortDirection,
    providerUsageMap,
    relayBalanceDisabled,
    providerUsageRefreshingAll,
    providerViewMode,
    refreshAllProviderUsage,
    refreshProviderUsage,
    requestBatchTestCancellation,
    resetProviderCustomSortOrder,
    resolveBoundOAuthAccount,
    resolveInstanceById,
    resolvePresentation,
    resolveProviderApiKeyLabel,
    resolveProviderWireApi,
    searchQuery,
    selectedProviderApiKeyMap,
    selectedProviderIds,
    selectedProviderOauthAccount,
    selectFailedBatchTestResults,
    setApiKeyPickerProviderId,
    setBatchTestFilter,
    setBatchTestModelCustom,
    setBatchTestModelId,
    setBatchTestSearchQuery,
    setBatchTestStep,
    setInstancePickerProviderId,
    setNotice,
    setPickerSearchQuery,
    setProviderDetailId,
    setProviderNameFilter,
    setProviderOauthFilterTypes,
    setProviderOauthPickerId,
    setProviderOauthSearchQuery,
    setProviderOauthSelectedAccountId,
    setProviderOauthSortBy,
    setProviderOauthSortDirection,
    setProviderOauthTagFilter,
    setProviderSortDirection,
    setProviderViewMode,
    setSearchQuery,
    setSelectedProviderApiKeyMap,
    setShowProviderCustomSortModal,
    setShowQuickConfigModal,
    showProviderCustomSortModal,
    showQuickConfigModal,
    sponsorProviderTemplates,
    stopProviderCustomSortDragging,
    t,
    toggleAllVisibleBatchTestProviders,
    toggleAllVisibleBatchTestResults,
    toggleBatchTestProvider,
    toggleBatchTestResultProvider,
    toggleProviderOAuthFilterTypeValue,
    toggleProviderOAuthTagFilterValue,
    toggleProviderSelected,
    toggleSelectAllProviders,
  } = props;
  const { copy } = useClipboardFeedback();
  const protocols = {
    responses: t('codex.modelProviders.wireApi.responses'),
    chat_completions: t('codex.modelProviders.wireApi.chatCompletions'),
    anthropic: t('codex.modelProviders.wireApi.anthropic'),
  };
  // A single protocol has no alternatives. Keep an applied filter reachable even with no matches.
  const showProtocols = protocol !== 'all' || Object.values(byProtocol).filter(rows => rows.length > 0).length > 1;
  const batchDialog = useDialogControls(batchTestModalOpen, closeBatchTestModal);
  const sortDialog = useDialogControls(showProviderCustomSortModal, () => setShowProviderCustomSortModal(false));
  const keysDialog = useDialogControls(Boolean(apiKeyPickerProviderId), () => setApiKeyPickerProviderId(null));
  const instancesDialog = useDialogControls(Boolean(instancePickerProviderId), () => setInstancePickerProviderId(null));
  return (
    <div className="codex-provider-manager-page">
      {notice && (
        <div
          role={notice.tone === "error" ? "alert" : "status"}
          className={`message-bar ${notice.tone === "error" ? "error" : "success"}`}
        >
          {notice.text}
          <button
            onClick={() => setNotice(null)}
            aria-label={t("common.close", "关闭")}
          >
            <X size={14} />
          </button>
        </div>
      )}

      {showQuickConfigModal && (
        <CodexQuickConfigCard onClose={() => setShowQuickConfigModal(false)} />
      )}

      <AccountOverviewToolbar>
        <div className="toolbar-left">
          <div className="search-box">
            <Search className="search-icon" size={16} />
            <input
              type="text"
              placeholder={t("workspaceUi.searchProviders")}
              aria-label={t("workspaceUi.searchProviders")}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
          <div className="view-switcher">
            <button
              className={`view-btn ${providerViewMode === "compact" ? "active" : ""}`}
              aria-pressed={providerViewMode === "compact"}
              onClick={() => setProviderViewMode("compact")}
              title={t("accounts.view.compact", "紧凑视图")}
            >
              <Rows3 size={16} />
            </button>
            <button
              className={`view-btn ${providerViewMode === "grid" ? "active" : ""}`}
              aria-pressed={providerViewMode === "grid"}
              onClick={() => setProviderViewMode("grid")}
              title={t("common.shared.view.grid", "卡片视图")}
            >
              <LayoutGrid size={16} />
            </button>
          </div>
          <ResponsiveDisclosure variant="filters" label={(providerNameFilter.length) ? t('common.activeFilters', { count: providerNameFilter.length }) : t('accounts.filterLabel')} showLabel>
            <MultiSelectFilterDropdown
              options={providerFilterOptions}
              selectedValues={providerNameFilter}
              allLabel={t("common.shared.filter.all", {
                count: providers.length,
              })}
              filterLabel={t("common.shared.filterLabel", "筛选")}
              clearLabel={t("accounts.clearFilter", "清空筛选")}
              emptyLabel={t("common.none", "暂无")}
              ariaLabel={t("common.shared.filterLabel", "筛选")}
              onToggleValue={(value) =>
                setProviderNameFilter((previous) =>
                  previous.includes(value)
                    ? previous.filter((item) => item !== value)
                    : [...previous, value],
                )
              }
              onClear={() => setProviderNameFilter([])}
            />
            <SingleSelectFilterDropdown
              value={providerSortBy}
              options={[
                ...(providerSortBy === "test_result"
                  ? [{ value: "test_result", label: t("codex.modelProviders.batchTest.resultsTitle") }]
                  : []),
                {
                  value: "name",
                  label: t("common.shared.sort.name"),
                },
                {
                  value: "created_at",
                  label: t("common.shared.sort.createdAt", "按创建时间"),
                },
                {
                  value: "custom",
                  label: t("codex.modelProviders.sort.custom", "自定义顺序"),
                },
              ]}
              ariaLabel={t("common.shared.sortLabel", "排序")}
              icon={<ArrowDownWideNarrow size={14} />}
              onChange={handleProviderSortByChange}
            />
            {!isProviderCustomSortActive && providerSortBy !== "test_result" && (
              <button
                className="sort-direction-btn"
                onClick={() =>
                  setProviderSortDirection((previous) =>
                    previous === "asc" ? "desc" : "asc",
                  )
                }
                title={t("common.shared.sort.toggleDirection", "切换排序方向")}
              >
                {providerSortDirection === "desc" ? <ArrowDown size={15} /> : <ArrowUp size={15} />}
              </button>
            )}
          </ResponsiveDisclosure>
        </div>
        <div className="toolbar-right">
          <button
            className="btn btn-primary icon-only"
            onClick={openCreateModal}
            title={t("codex.modelProviders.add", "新增供应商")}
          >
            <Plus size={14} />
          </button>
          <QuickActions variant="toolbar" scope="codex.providers.toolbar">
            <button data-quick="refresh"
              className="btn btn-secondary icon-only"
              onClick={() => void refreshAllProviderUsage()}
              disabled={
                providerUsageRefreshingAll ||
                providers.every((provider) => !getSelectedProviderApiKey(provider))
              }
              title={t("common.shared.refreshQuota", "刷新配额")}
            >
              <RefreshCw
                size={14}
                className={providerUsageRefreshingAll ? "loading-spinner" : undefined}
              />
            </button>
            <button data-quick="settings"
              className="btn btn-secondary icon-only"
              onClick={() => setShowQuickConfigModal(true)}
              title={t("codex.modelProviders.quickConfig.title", "当前 Codex 配置")}
            >
              <Settings size={14} />
            </button>
            {selectedProviderIds.size > 0 && (
              <button data-quick="delete" data-quick-menu
                className="btn btn-danger icon-only"
                onClick={() => void handleBatchDeleteProviders()}
                disabled={deletingProviders}
                title={`${t("common.delete", "删除")} (${selectedProviderIds.size})`}
              >
                {deletingProviders ? <RefreshCw size={14} className="loading-spinner" /> : <Trash2 size={14} />}
              </button>
            )}
          </QuickActions>
        </div>
      </AccountOverviewToolbar>

      {error && (
        <div className="add-status error">
          <CircleAlert size={16} />
          <span>{error}</span>
        </div>
      )}

      {providers.length > 0 && (
        <div className="codex-provider-results">
          {filteredProviderIds.length > 0 && (
            <label className="codex-overview-select-all">
              <input type="checkbox" checked={isAllProvidersSelected}
                onChange={() => toggleSelectAllProviders(filteredProviderIds)} />
              <span>{t("common.selectAll")}</span>
            </label>
          )}
          {showProtocols && (
            <ResultSegments<ProtocolFilter> name={t('codex.instanceGateways.fieldProtocol')} value={protocol} onChange={setProtocol}
              items={[
                { value: 'all', label: t('accounts.filters.all'), count: matchingProviders.length },
                ...(Object.keys(protocols) as (keyof typeof protocols)[])
                  .filter(key => byProtocol[key].length > 0 || protocol === key)
                  .map((value): ResultSegment<ProtocolFilter> => ({
                    value, label: protocols[value], count: byProtocol[value].length,
                  })),
              ]} />
          )}
          {selectedProviderIds.size > 0 && (
            <button className="workspace-plain-btn codex-provider-clear" type="button" onClick={clearProviderSelection}>
              {t('messages.clearSelection')} ({selectedProviderIds.size})
            </button>
          )}
          {filteredProviderIds.length > 0 && (
            <div className="codex-overview-selection-actions">
              <button type="button" className="btn btn-secondary" onClick={openProviderPelican}
                disabled={filteredProviders.every((provider) => !getSelectedProviderApiKey(provider))}>
                <Bird size={14} />{t("pelican.title")}
              </button>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => openBatchTestModal()}
                disabled={filteredProviders.every((provider) => !getSelectedProviderApiKey(provider))}
                title={t(
                  "codex.modelProviders.batchTest.entryHint",
                  "批量测试供应商真实对话能力",
                )}
              >
                <Activity size={14} />
                {t("codex.modelProviders.batchTest.entry", "一键测试")}
              </button>
            </div>
          )}
        </div>
      )}

      {/* 后台刷新保留卡片，避免列表高度塌缩导致滚动位置被重置。 */}
      {loading && providers.length === 0 ? (
        <div className="section-desc">{t("common.loading", "加载中...")}</div>
      ) : providers.length === 0 ? (
        <div className="empty-state">
          <h3>{t("codex.modelProviders.emptyTitle", "暂无模型供应商")}</h3>
          <button type="button" className="btn btn-primary" onClick={openCreateModal}>
            <Plus size={16} />{t("codex.modelProviders.add")}
          </button>
        </div>
      ) : filteredProviders.length === 0 ? (
        <div className="empty-state">
          <h3>{t("codex.modelProviders.noMatchingSavedProviders", "没有匹配的供应商")}</h3>
          <button type="button" className="btn btn-secondary" onClick={() => {
            setSearchQuery(""); setProviderNameFilter([]); setProtocol("all");
          }}>{t("workspaceUi.resetFilters")}</button>
        </div>
      ) : (
        <div className={`codex-provider-grid ${providerViewMode === "compact" ? "compact" : ""}`}>
          {filteredProviders.map((provider) => {
            const primaryApiKey = getSelectedProviderApiKey(provider);
            const enabling = enablingProviderId === provider.id;
            const usageState = isOpenAIOfficialUsageUrl(provider.baseUrl)
              ? currentOpenAIUsageState(provider, primaryApiKey?.apiKey ?? '', providerUsageMap[provider.id])
              : currentCustomProviderUsageState(provider, providerUsageMap[provider.id]);
            const usageSummary = usageState?.summary;
            const usageMode = resolveModelProviderUsageMode(usageSummary) ?? provider.integrationType ?? null;
            const usagePrimaryText = usageSummary
              ? formatUsageQuotaValue(
                  usageSummary,
                  usageMode === "sub2api"
                    ? usageSummary.remaining ?? usageSummary.balance ?? usageSummary.quotaRemaining
                    : usageSummary.quotaRemaining ?? usageSummary.remaining ?? usageSummary.balance,
                )
              : "-";
            const usageRequestText =
              usageSummary?.todayRequests != null
                ? String(usageSummary.todayRequests)
                : "-";
            const targetInstanceId = getProviderInstanceId(provider);
            const targetInstance = resolveInstanceById(targetInstanceId);
            const targetInstanceName = getInstanceName(targetInstance);
            const targetInstanceReady = isInstanceReady(targetInstance);
            const active = isCurrentProviderActive(provider, targetInstance);
            const sponsorProvider = isSponsorProvider(
              provider,
              sponsorProviderTemplates,
            );
            const selectedApiKeyLine = primaryApiKey
              ? resolveProviderApiKeyLabel(primaryApiKey, t("codex.addModal.token", "API Key"), "")
              : `${t("codex.addModal.token", "API Key")}：${t(
                  "common.none",
                  "暂无",
                )}`;
            const boundAccount = resolveBoundOAuthAccount(provider);
            const binding = boundAccount?.account_name || boundAccount?.email || boundAccount?.id;
            const oauthBindingLine = `${t("codex.api.oauthBinding.label")}：${binding || t("codex.api.oauthBinding.unbound")}`;
            const updated = new Date(provider.updatedAt || provider.createdAt);
            const official = isOpenAIOfficialUsageUrl(provider.baseUrl);
            const showBalance = canShowCodexProviderBalance(relayBalanceDisabled, provider.baseUrl, usageSummary?.mode);
            const deepSeekDetailValue = (key: string) => {
              const item = usageSummary?.details?.find((detail) => detail.key === key);
              return item ? formatUsageDetailValue(item, usageSummary?.unit) : "-";
            };
            const newApiQuota = presentNewApiQuota(
              usageSummary,
              t("codex.newApi.quota.unlimited", "不限量"),
              t("dashboard.noData", "暂无数据"),
            );
            const tokenPlanResetDetail = usageSummary?.details?.find((detail) =>
              ["intervalExpiresAt", "weeklyExpiresAt", "expiresAt"].includes(
                detail.key,
              ),
            );
            const tokenPlanResetText = tokenPlanResetDetail
              ? formatUsageDetailValue(
                  tokenPlanResetDetail,
                  usageSummary?.unit,
                )
              : "-";
            return (
              <div
                className={`codex-account-card codex-provider-card ${active ? "current" : ""} ${sponsorProvider ? "sponsor-api-account" : ""}`}
                key={provider.id}
              >
                <div className="codex-provider-identity">
                  <div className="card-top">
                    <div className="card-select">
                      <input
                        type="checkbox"
                        aria-label={provider.name}
                        checked={selectedProviderIds.has(provider.id)}
                        onChange={() => toggleProviderSelected(provider.id)}
                      />
                    </div>
                    <span className="account-email" title={provider.name}>
                      {provider.name}
                    </span>
                    <span className="workspace-provider-protocol workspace-truncate" title={protocols[resolveProviderWireApi(provider)]}>
                      {protocols[resolveProviderWireApi(provider)]}
                    </span>
                  </div>
                  <span className="codex-provider-url workspace-truncate" title={provider.baseUrl}>{provider.baseUrl}</span>
                </div>
                <div className="codex-provider-connection">
                  <div className="account-sub-line">
                    {provider.apiKeys.length > 0 && primaryApiKey ? (
                      <div className="codex-provider-inline-line codex-provider-api-key-line">
                        <div
                          className="codex-api-key-reveal-line codex-provider-api-key-trigger"
                          title={selectedApiKeyLine}
                        >
                          <span className="codex-login-subline">
                            {selectedApiKeyLine}
                          </span>
                          <button
                            type="button"
                            className="codex-provider-inline-icon-btn"
                            onClick={async () => {
                              setNotice(null);
                              const ok = await copy(provider.id, primaryApiKey.apiKey);
                              if (ok === undefined) return;
                              setNotice({
                                tone: ok ? "success" : "error",
                                text: ok ? t("common.copied") : t("common.copyFailed"),
                              });
                            }}
                            title={[t("common.copy"), t("codex.localAccess.apiKey")].join(" · ")}
                          >
                            <Copy size={12} />
                          </button>
                          {provider.apiKeys.length > 1 && (
                            <button
                              type="button"
                              className="codex-provider-inline-dropdown-btn"
                              onClick={() => {
                                setPickerSearchQuery("");
                                setApiKeyPickerProviderId(provider.id);
                              }}
                              title={t("codex.modelProviders.existingApiKeys", "已有 API Key")}
                            >
                              <ChevronDown size={12} />
                            </button>
                          )}
                        </div>
                      </div>
                    ) : (
                      <span
                        className="codex-login-subline codex-provider-inline-text"
                        title={selectedApiKeyLine}
                      >
                        {selectedApiKeyLine}
                      </span>
                    )}
                  </div>
                  <div className="account-sub-line codex-provider-inline-line codex-oauth-binding-line">
                    {boundAccount
                      ? <WorkspaceIdentity platform="codex" info={resolvePresentation(boundAccount)} mask={maskAccountText} />
                      : <span className="codex-login-subline codex-provider-inline-text" title={oauthBindingLine}>
                          {oauthBindingLine}
                        </span>}
                    <button
                      type="button"
                      className="codex-provider-inline-switch codex-oauth-binding-action"
                      onClick={() => {
                        setPickerSearchQuery("");
                        setProviderOauthPickerId(provider.id);
                      }}
                      title={t("codex.api.oauthBinding.action", "绑定 OAuth")}
                    >
                      <Link2 size={11} />
                      {boundAccount
                        ? t("common.detail", "详情")
                        : t("codex.api.oauthBinding.actionShort", "绑定")}
                    </button>
                  </div>
                  <ProviderModels models={providerModels(provider, primaryApiKey)} query={searchQuery}
                    onDetails={() => setProviderDetailId(provider.id)} />
                </div>
                <div className="codex-provider-readings">
                  <div className="codex-provider-reading-head">
                    {showBalance && (
                      <span className="workspace-truncate" title={t(official ? 'codex.openaiUsage.organization' : 'codex.apiService.usage.title')}>
                        {t(official ? 'codex.openaiUsage.organization' : 'codex.apiService.usage.title')}
                      </span>
                    )}
                    {showBalance && official && (
                      <OpenAIUsageSettingsButton provider={provider} apiKey={primaryApiKey?.apiKey ?? ""} t={t} />
                    )}
                    <time title={updated.toLocaleString()}>{updated.toLocaleString(undefined, {
                      month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit',
                    })}</time>
                  </div>
                  {showBalance && <div className="codex-quota-section">
                    {official ? (
                      <OpenAIOfficialUsagePanel provider={provider} apiKey={primaryApiKey?.apiKey ?? ""}
                        sourceBinding={usageState?.sourceBinding} summary={usageSummary} loading={usageState?.loading}
                        error={usageState?.error} variant="provider" t={t} />
                    ) : usageMode === "deepseek" ? (
                      <div className="codex-api-key-usage-panel sub2api">
                        <div className="codex-api-key-usage-grid">
                          <div>
                            <span>{t("codex.modelProviders.usage.fields.totalBalance", "总余额")}</span>
                            <strong>{usagePrimaryText}</strong>
                          </div>
                          <div>
                            <span>{t("codex.modelProviders.usage.fields.grantedBalance", "赠金余额")}</span>
                            <strong>{deepSeekDetailValue("grantedBalance")}</strong>
                          </div>
                          <div>
                            <span>{t("codex.modelProviders.usage.fields.toppedUpBalance", "充值余额")}</span>
                            <strong>{deepSeekDetailValue("toppedUpBalance")}</strong>
                          </div>
                        </div>
                      </div>
                    ) : usageMode === "token_plan" ? (
                      <div className="codex-api-key-usage-panel token-plan">
                        <div className="codex-api-key-usage-grid">
                          <div>
                            <span>
                              {t(
                                "codex.modelProviders.usage.fields.remaining",
                                "Remaining",
                              )}
                            </span>
                            <strong>{usagePrimaryText}</strong>
                          </div>
                          <div>
                            <span>
                              {t(
                                "codex.modelProviders.usage.fields.planName",
                                "Plan",
                              )}
                            </span>
                            <strong>{usageSummary?.planName || "-"}</strong>
                          </div>
                          <div>
                            <span>
                              {t(
                                "codex.modelProviders.usage.fields.expiresAt",
                                "Next Reset",
                              )}
                            </span>
                            <strong>{tokenPlanResetText}</strong>
                          </div>
                        </div>
                      </div>
                    ) : provider.customUsage || usageSummary?.mode === "custom" ? (
                      <ModelProviderUsagePanel
                        summary={usageSummary}
                        loading={usageState?.loading}
                        error={usageState?.error}
                        unavailable={usageState?.unavailable}
                        variant="card"
                      />
                    ) : usageMode === "sub2api" ? (
                      <div className="codex-api-key-usage-panel sub2api">
                        <div className="codex-api-key-usage-grid">
                          <div>
                            <span>{t("codex.modelProviders.usage.accountBalance", "账户余额")}</span>
                            <strong>{usagePrimaryText}</strong>
                          </div>
                          <div>
                            <span>{t("codex.modelProviders.usage.fields.todayRequests", "今日请求")}</span>
                            <strong>{usageRequestText}</strong>
                          </div>
                          <div>
                            <span>{t("codex.modelProviders.usage.fields.todayTokens", "今日 Token")}</span>
                            <strong>
                              {typeof usageSummary?.todayTotalTokens === "number"
                                ? usageSummary.todayTotalTokens.toLocaleString("en-US")
                                : "-"}
                            </strong>
                          </div>
                        </div>
                      </div>
                    ) : usageMode === "new_api" ? (
                      <div className="codex-api-key-usage-panel">
                        <div
                          className="quota-item codex-api-key-quota-item new-api"
                          title={`${t("codex.cockpitApi.balance", "额度")}：${newApiQuota.text}`}
                        >
                          <div className="quota-header">
                            <Database size={14} />
                            <span className="quota-label">
                              {t("codex.cockpitApi.balance", "额度")}
                            </span>
                            <span className="quota-pct high">
                              {newApiQuota.text}
                            </span>
                          </div>
                          {newApiQuota.percent != null && (
                            <div className="quota-bar-track">
                              <div className="quota-bar high" style={{ width: `${newApiQuota.percent}%` }} />
                            </div>
                          )}
                          <span className="quota-reset">
                            {newApiQuota.expiresAt != null && newApiQuota.expiresAt > 0
                              ? `${t("codex.modelProviders.usage.fields.expiresAt", "过期时间")} ${new Date(newApiQuota.expiresAt * 1000).toLocaleDateString()}`
                              : t("dashboard.noData", "暂无数据")}
                          </span>
                        </div>
                      </div>
                    ) : (
                      <div className="codex-api-key-usage-panel empty">
                        {usageState?.loading ? t('codex.modelProviders.usage.loading') : usageState?.error
                          ? t('common.shared.quota.queryFailed') : t("codex.modelProviders.usage.noKey")}
                      </div>
                    )}
                    {!official && !provider.customUsage && usageMode && usageState?.error && (
                      <span role="status" className="codex-provider-usage-error">{t('common.shared.quota.queryFailed')}</span>
                    )}
                  </div>}
                </div>
                <div className="codex-card-bottom">
                  <button
                    type="button"
                    className="codex-speed-select codex-provider-instance-select codex-provider-instance-trigger"
                    onClick={() => {
                      setPickerSearchQuery("");
                      setInstancePickerProviderId(provider.id);
                    }}
                    title={targetInstanceName}
                  >
                    <span>{targetInstanceName}</span>
                    <ChevronDown size={12} />
                  </button>
                  <div className="card-actions">
                    <ProviderCommands>
                      <button data-quick="config"
                        type="button"
                        className="card-action-btn"
                        onClick={() => void handleOpenInstanceConfig(targetInstanceId)}
                        title={`${t("instances.form.codexQuickConfig.openConfig")} · ${targetInstanceName}`}
                        aria-label={`${t("instances.form.codexQuickConfig.openConfig")} · ${targetInstanceName}`}
                      >
                        <FileCode size={14} />
                      </button>
                      <button data-quick="panel"
                        className="card-action-btn"
                        onClick={() => setProviderDetailId(provider.id)}
                        title={t("codex.modelProviders.usage.detailTitle", "服务面板")}
                      >
                        <Database size={14} />
                      </button>
                      {!targetInstanceReady && targetInstance ? (
                        <button type="button" className="btn btn-secondary btn-sm"
                          disabled={openingInstanceId !== null}
                          title={t("instances.initGuide.title")}
                          onClick={() => void handleOpenUninitializedInstance(targetInstance)}>
                          {openingInstanceId === targetInstance.id ? <RefreshCw size={14} className="loading-spinner" /> : <Play size={14} />}
                          {t("common.open")}
                        </button>
                      ) : <button
                        className="card-action-btn success" data-card-primary
                        disabled={!primaryApiKey || enabling}
                        title={t("codex.modelProviders.enableAndStart", "启用并启动")}
                        onClick={() =>
                          primaryApiKey &&
                          void handleEnableProvider(
                            provider,
                            primaryApiKey,
                            targetInstanceId,
                            targetInstanceName,
                          )
                        }
                      >
                        {enabling ? (
                          <RefreshCw size={14} className="loading-spinner" />
                        ) : (
                          <Play size={14} />
                        )}
                      </button>}
                      {showBalance && <button data-quick="refresh"
                        className="card-action-btn"
                        disabled={!primaryApiKey || usageState?.loading}
                        onClick={() =>
                          primaryApiKey &&
                          void refreshProviderUsage(provider, primaryApiKey)
                        }
                        title={t("common.shared.refreshQuota", "刷新配额")}
                      >
                        <RefreshCw
                          size={14}
                          className={usageState?.loading ? "loading-spinner" : undefined}
                        />
                      </button>}
                      <button data-quick="test"
                        type="button"
                        className="card-action-btn"
                        disabled={!primaryApiKey}
                        onClick={() => openBatchTestModal(provider)}
                        title={t("codex.localAccess.testAction", "测试")}
                      >
                        <Activity size={14} />
                      </button>
                      <button data-quick="edit"
                        className="card-action-btn"
                        onClick={() => openEditModal(
                          provider, undefined, provider.apiKeys.length > 1 ? primaryApiKey?.id : undefined,
                        )}
                        title={t("instances.actions.edit", "编辑")}
                      >
                        <Pencil size={14} />
                      </button>
                      <button data-quick="website"
                        className="card-action-btn"
                        onClick={() => {
                          const targetUrl = normalizeApiKeyFunOfficialUrl(
                            provider.website ||
                            provider.apiKeyUrl ||
                            provider.baseUrl,
                          );
                          if (!targetUrl) return;
                          window.open(targetUrl, "_blank", "noopener,noreferrer");
                        }}
                        title={t("codex.modelProviders.website", "官网")}
                        disabled={!(provider.website || provider.apiKeyUrl || provider.baseUrl)}
                      >
                        <ExternalLink size={14} />
                      </button>
                      <button data-quick="delete" data-quick-menu
                        className="card-action-btn danger"
                        onClick={() => void handleDeleteProvider(provider)}
                        disabled={deletingProviders}
                        title={t("common.delete", "删除")}
                      >
                        {deletingProviderIds.has(provider.id)
                          ? <RefreshCw size={14} className="loading-spinner" />
                          : <Trash2 size={14} />}
                      </button>
                    </ProviderCommands>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {batchTestModalOpen && (
        <div className="modal-overlay codex-provider-batch-test-overlay">
          <div
            {...batchDialog} aria-labelledby="codex-provider-check-title" className={`modal codex-wakeup-modal codex-provider-batch-test-modal ${
              batchTestStep === "results" ? "codex-wakeup-results-modal" : ""
            }`}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <h2 id="codex-provider-check-title">{t("codex.modelProviders.batchTest.title", "一键测试模型供应商")}</h2>
              <button
                className="modal-close"
                onClick={closeBatchTestModal}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body codex-wakeup-modal-body codex-provider-batch-test-body">
              {batchTestError && (
                <div className="add-status error">
                  <CircleAlert size={16} />
                  <span>{batchTestError}</span>
                </div>
              )}

              {batchTestStep === "select" ? (
                <>
                  <div className="codex-provider-batch-test-copy">
                    <strong>
                      {t(
                        "codex.modelProviders.batchTest.selectTitle",
                        "选择要测试的供应商",
                      )}
                    </strong>
                    <span>
                      {t(
                        "codex.modelProviders.batchTest.selectDesc",
                        "会把选中的供应商临时接入本地网关发起对话测试，并按供应商协议能力转发到上游。",
                      )}
                    </span>
                  </div>
                  <div className="form-group codex-provider-batch-test-model">
                    <label>
                      {t(
                        "codex.modelProviders.batchTest.modelLabel",
                        "测试模型",
                      )}
                    </label>
                    <SingleSelectDropdown
                      value={batchTestModelId}
                      options={batchTestModelOptions}
                      onChange={setBatchTestModelId}
                      ariaLabel={t(
                        "codex.modelProviders.batchTest.modelLabel",
                        "测试模型",
                      )}
                      placeholder={t(
                        "codex.modelProviders.batchTest.modelAuto",
                        "自动选择（按目录/探测）",
                      )}
                    />
                    {batchTestModelId === "__custom__" && (
                      <input
                        className="form-input"
                        type="text"
                        value={batchTestModelCustom}
                        onChange={(event) =>
                          setBatchTestModelCustom(event.target.value)
                        }
                        placeholder={t(
                          "codex.modelProviders.batchTest.modelCustomPlaceholder",
                          "输入模型 ID，例如 gpt-6.1-sol",
                        )}
                        style={{ marginTop: 8 }}
                      />
                    )}
                    <p className="codex-provider-batch-test-model-hint">
                      {t(
                        "codex.modelProviders.batchTest.modelHint",
                        "可选统一模型。留空则按各供应商目录或探测结果自动选择。",
                      )}
                    </p>
                  </div>
                  <div className="search-box codex-provider-batch-test-search">
                    <Search className="search-icon" size={16} />
                    <input
                      type="text"
                      placeholder={t("common.search", "搜索...")}
                      value={batchTestSearchQuery}
                      onChange={(event) => setBatchTestSearchQuery(event.target.value)}
                    />
                  </div>
                  <div className="codex-wakeup-account-selection-bar">
                    <label className="codex-overview-select-all">
                      <input
                        type="checkbox"
                        checked={isAllBatchTestProvidersSelected}
                        onChange={toggleAllVisibleBatchTestProviders}
                        disabled={providerBatchTestSelectableIds.length === 0}
                      />
                      <span>{t("common.selectAll", "全选")}</span>
                    </label>
                    <span className="codex-wakeup-account-selection-summary">
                      {t("codex.modelProviders.batchTest.selectionSummary", {
                        defaultValue: "已选 {{selected}} / 可测 {{total}}",
                        selected: batchTestSelectedCount,
                        total: providerBatchTestSelectableIds.length,
                      })}
                    </span>
                  </div>
                  <div className="codex-provider-batch-test-list">
                    {providerBatchTestVisibleProviders.map((provider) => {
                      const apiKey = getSelectedProviderApiKey(provider);
                      const wireApi = resolveProviderWireApi(provider);
                      const selected = batchTestSelectedProviderIds.has(provider.id);
                      const disabled = !apiKey;
                      return (
                        <label
                          key={provider.id}
                          className={`codex-provider-batch-test-row ${
                            selected ? "selected" : ""
                          } ${disabled ? "disabled" : ""}`}
                        >
                          <input
                            type="checkbox"
                            checked={selected}
                            disabled={disabled}
                            onChange={() => toggleBatchTestProvider(provider.id)}
                          />
                          <div className="codex-provider-batch-test-row-copy">
                            <strong>{provider.name}</strong>
                            <span>{provider.baseUrl}</span>
                            <div className="codex-provider-batch-test-row-meta">
                              <span>
                                {apiKey
                                  ? resolveProviderApiKeyLabel(
                                      apiKey,
                                      provider.name,
                                      t("codex.modelProviders.unnamedKey", "未命名 Key"),
                                    )
                                  : t(
                                      "codex.modelProviders.batchTest.noApiKey",
                                      "缺少 API Key",
                                    )}
                              </span>
                              <span>
                                {wireApi === "anthropic" ? t("codex.modelProviders.wireApi.anthropic") : wireApi === "chat_completions"
                                  ? t(
                                      "codex.modelProviders.batchTest.gatewayProtocol",
                                      "Chat Completions · 网关",
                                    )
                                  : t(
                                      "codex.modelProviders.batchTest.directProtocol",
                                      "Responses · 网关",
                                    )}
                              </span>
                            </div>
                          </div>
                        </label>
                      );
                    })}
                    {providerBatchTestVisibleProviders.length === 0 && (
                      <p className="wakeup-hint">{t("common.none", "暂无")}</p>
                    )}
                  </div>
                </>
              ) : (
                <>
                  {batchTestSession && (
                    <>
                      <section className="codex-wakeup-results-summary-bar">
                        <div className="codex-wakeup-results-summary-copy">
                          <div className="codex-wakeup-results-summary-head">
                            <span className="codex-wakeup-results-kicker">
                              {t("codex.modelProviders.batchTest.kicker", "PROVIDER TEST")}
                            </span>
                            <h3>
                              {t(
                                "codex.modelProviders.batchTest.resultsTitle",
                                "供应商对话测试结果",
                              )}
                            </h3>
                          </div>
                          <div className="codex-wakeup-results-summary-meta">
                            <span>
                              {batchTestSession.cancelled
                                ? t("common.cancelled", "已取消")
                                : batchTestSession.running
                                ? t(
                                    "codex.modelProviders.batchTest.status.running",
                                    "测试中",
                                  )
                                : t(
                                    "codex.modelProviders.batchTest.status.completed",
                                    "已完成",
                                  )}
                            </span>
                            <span>
                              {t("codex.modelProviders.batchTest.totalCount", {
                                defaultValue: "供应商 {{count}} 个",
                                count: batchTestSession.total,
                              })}
                            </span>
                          </div>
                        </div>
                        <div className="codex-wakeup-results-summary-progress">
                          <strong>
                            {batchTestSession.completed}/{batchTestSession.total}
                          </strong>
                          <span>
                            {batchTestSession.cancelled
                              ? t("common.cancelled", "已取消")
                              : batchTestSession.running
                              ? t(
                                  "codex.modelProviders.batchTest.status.running",
                                  "测试中",
                                )
                              : t(
                                  "codex.modelProviders.batchTest.status.completed",
                                  "已完成",
                                )}
                          </span>
                        </div>
                      </section>

                      <section className="codex-wakeup-results-progress-strip">
                        <div className="codex-wakeup-results-progress-head">
                          <span>
                            {t(
                              "codex.modelProviders.batchTest.progress",
                              "测试进度",
                            )}
                          </span>
                          <strong>
                            {batchTestSession.completed}/{batchTestSession.total}
                          </strong>
                        </div>
                        <div className="codex-wakeup-results-progress-track">
                          <div
                            className="codex-wakeup-results-progress-fill"
                            style={{
                              width: `${
                                batchTestSession.total > 0
                                  ? (batchTestSession.completed /
                                      batchTestSession.total) *
                                    100
                                  : 0
                              }%`,
                            }}
                          />
                        </div>
                      </section>

                      <div className="codex-wakeup-results-filter-bar">
                        {providerBatchTestFilterOptions.map((option) => (
                          <button
                            key={option.key}
                            type="button"
                            className={`codex-wakeup-results-filter-chip ${
                              batchTestFilter === option.key ? "active" : ""
                            } tone-${option.tone}`}
                            onClick={() => setBatchTestFilter(option.key)}
                          >
                            <span>{option.label}</span>
                            <strong>{option.count}</strong>
                          </button>
                        ))}
                      </div>

                      <div className="codex-provider-batch-test-result-toolbar">
                        <label className="codex-overview-select-all">
                          <input
                            type="checkbox"
                            checked={
                              filteredProviderBatchTestRecords.length > 0 &&
                              filteredProviderBatchTestRecords.every((record) =>
                                batchTestResultSelectedProviderIds.has(record.providerId),
                              )
                            }
                            onChange={toggleAllVisibleBatchTestResults}
                            disabled={filteredProviderBatchTestRecords.length === 0}
                          />
                          <span>
                            {t("codex.modelProviders.batchTest.selectVisible", "选择当前结果")}
                          </span>
                        </label>
                        <div className="codex-provider-batch-test-result-actions">
                          <span className="codex-overview-selected-count">
                            {t("codex.modelProviders.batchTest.resultSelectedCount", {
                              defaultValue: "已选 {{count}} 个",
                              count: batchTestResultSelectedProviderIds.size,
                            })}
                          </span>
                          <button
                            type="button"
                            className="btn btn-secondary"
                            onClick={selectFailedBatchTestResults}
                            disabled={providerBatchTestCounts.error === 0}
                          >
                            {t("codex.modelProviders.batchTest.selectFailed", "选择失败")}
                          </button>
                          <button
                            type="button"
                            className="btn btn-danger"
                            onClick={() => void handleDeleteBatchTestResults()}
                            disabled={
                              batchTestResultSelectedProviderIds.size === 0 ||
                              batchTestSession.running ||
                              batchTestDeleting || deletingProviders
                            }
                          >
                            {batchTestDeleting ? (
                              <RefreshCw size={14} className="loading-spinner" />
                            ) : (
                              <Trash2 size={14} />
                            )}
                            {t("common.delete", "删除")}
                          </button>
                        </div>
                      </div>

                      <div className="codex-wakeup-results-list">
                        {filteredProviderBatchTestRecords.map((record) => {
                          const selected = batchTestResultSelectedProviderIds.has(
                            record.providerId,
                          );
                          const recordMessage =
                            record.status === "pending"
                              ? t(
                                  "codex.modelProviders.batchTest.pendingDesc",
                                  "等待开始测试。",
                                )
                              : record.status === "running"
                                ? t(
                                    "codex.modelProviders.batchTest.runningDesc",
                                    "正在发送对话请求。",
                                  )
                              : record.status === "cancelled"
                                ? t("common.cancelled", "已取消")
                              : record.status === "success"
                                  ? record.reply ||
                                    t(
                                      "codex.modelProviders.batchTest.noReply",
                                      "上游未返回可读回复。",
                                    )
                                  : formatProviderBatchTestErrorMessage(
                                      record.error,
                                    );
                          const statusLabel =
                            record.status === "success"
                              ? t(
                                  "codex.modelProviders.batchTest.status.success",
                                  "成功",
                                )
                              : record.status === "error"
                                ? t(
                                    "codex.modelProviders.batchTest.status.error",
                                    "失败",
                                  )
                              : record.status === "cancelled"
                                ? t("common.cancelled", "已取消")
                              : record.status === "running"
                                  ? t(
                                      "codex.modelProviders.batchTest.status.running",
                                      "测试中",
                                    )
                                  : t(
                                      "codex.modelProviders.batchTest.status.pending",
                                      "等待中",
                                    );
                          return (
                            <article
                              key={record.providerId}
                              className={`codex-wakeup-execution-row codex-provider-batch-test-result-row is-${record.status}`}
                            >
                              <div className="codex-wakeup-execution-row-head">
                                <div className="codex-provider-batch-test-result-title">
                                  <label className="codex-provider-batch-test-result-check">
                                    <input
                                      type="checkbox"
                                      checked={selected}
                                      onChange={() =>
                                        toggleBatchTestResultProvider(record.providerId)
                                      }
                                      disabled={record.status === "running"}
                                    />
                                  </label>
                                  <div>
                                    <h4 className="codex-wakeup-execution-row-title">
                                      {record.providerName}
                                    </h4>
                                    <span className="codex-wakeup-execution-row-subtitle">
                                      {record.apiKeyName ||
                                        t(
                                          "codex.modelProviders.unnamedKey",
                                          "未命名 Key",
                                        )}
                                    </span>
                                  </div>
                                </div>
                                <span className={`codex-wakeup-execution-badge is-${record.status}`}>
                                  {record.status === "running" && (
                                    <RefreshCw size={14} className="loading-spinner" />
                                  )}
                                  {statusLabel}
                                </span>
                              </div>
                              <div className="codex-wakeup-execution-row-prompt">
                                {t("codex.modelProviders.batchTest.protocolSummary", {
                                  defaultValue:
                                    "{{protocol}} · {{mode}} · {{model}}",
                                  protocol:
                                    record.wireApi === "anthropic" ? t("codex.modelProviders.wireApi.anthropic") : record.wireApi === "chat_completions"
                                      ? t(
                                          "codex.modelProviders.wireApi.chatCompletions",
                                          "Chat Completions",
                                        )
                                      : t(
                                          "codex.modelProviders.wireApi.responses",
                                          "Responses 原生",
                                        ),
                                  mode:
                                    record.accessMode === "gateway"
                                      ? t(
                                          "codex.modelProviders.enableMode.gatewayMode",
                                          "网关模式",
                                        )
                                      : t(
                                          "codex.modelProviders.enableMode.directMode",
                                          "直连模式",
                                        ),
                                  model:
                                    record.modelId ||
                                    t(
                                      "codex.modelProviders.batchTest.modelUnknown",
                                      "模型待定",
                                    ),
                                })}
                              </div>
                              {record.prompt && (
                                <div className="codex-wakeup-execution-row-prompt">
                                  {t("codex.modelProviders.batchTest.promptLabel", "提示词")}：
                                  {record.prompt}
                                </div>
                              )}
                              <p
                                className="codex-wakeup-execution-row-message"
                                title={
                                  record.status === "error" && record.error
                                    ? record.error
                                    : undefined
                                }
                              >
                                {recordMessage}
                              </p>
                              <div className="codex-wakeup-execution-row-meta">
                                <span>{formatDateTime(record.timestamp)}</span>
                                {record.firstTextMs != null && (
                                  <span>{t("codex.modelProviders.batchTest.firstText")} {formatDurationMs(record.firstTextMs)}</span>
                                )}
                                {record.durationMs != null && (
                                  <span>{t("common.codexUsage.totalDuration")} {formatDurationMs(record.durationMs)}</span>
                                )}
                              </div>
                            </article>
                          );
                        })}
                        {filteredProviderBatchTestRecords.length === 0 && (
                          <p className="wakeup-hint">{t("common.none", "暂无")}</p>
                        )}
                      </div>
                    </>
                  )}
                </>
              )}
            </div>
            <div className="modal-footer">
              {batchTestStep === "results" && !batchTestSession?.running && (
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setBatchTestStep("select")}
                  disabled={batchTestDeleting}
                >
                  {t("common.back", "返回")}
                </button>
              )}
              <button
                type="button"
                className="btn btn-secondary"
                onClick={closeBatchTestModal}
              >
                {t("common.close", "关闭")}
              </button>
              {batchTestStep === "results" && batchTestSession?.running && (
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() =>
                    void requestBatchTestCancellation(batchTestSession.runId)
                  }
                  disabled={batchTestCancelling}
                >
                  {batchTestCancelling && (
                    <RefreshCw size={14} className="loading-spinner" />
                  )}
                  {batchTestCancelling
                    ? t("common.cancelling", "正在取消...")
                    : t("common.cancel", "取消")}
                </button>
              )}
              {batchTestStep === "select" && (
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void handleStartBatchProviderTest()}
                  disabled={batchTestSelectedCount === 0}
                >
                  <Activity size={14} />
                  {t("codex.modelProviders.batchTest.start", "开始测试")}
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      {showProviderCustomSortModal && (
        <div className="modal-overlay">
          <div
            {...sortDialog} aria-labelledby="codex-provider-sort-title" className="modal codex-custom-sort-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <div>
                <h2 id="codex-provider-sort-title">
                  {t(
                    "codex.modelProviders.sort.customModalTitle",
                    "自定义供应商排序",
                  )}
                </h2>
                <p className="codex-custom-sort-modal-desc">
                  {t(
                    "codex.modelProviders.sort.customModalDesc",
                    "拖动供应商或使用上下按钮调整展示顺序。",
                  )}
                </p>
              </div>
              <button
                className="modal-close"
                onClick={() => setShowProviderCustomSortModal(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <div
                className={`codex-custom-sort-list ${
                  draggedProviderCustomSortId ? "is-sorting" : ""
                }`}
                onMouseUp={stopProviderCustomSortDragging}
                onMouseLeave={stopProviderCustomSortDragging}
              >
                {providerCustomSortProviders.map((provider, index) => {
                  const wireApi = resolveProviderWireApi(provider);
                  const rowClass = [
                    "codex-custom-sort-row",
                    draggedProviderCustomSortId === provider.id
                      ? "is-dragging"
                      : "",
                    draggedProviderCustomSortId &&
                    draggedProviderCustomSortId !== provider.id
                      ? "is-drop-candidate"
                      : "",
                    draggedProviderCustomSortId &&
                    draggedProviderCustomSortId !== provider.id &&
                    providerCustomSortDropTargetId === provider.id
                      ? "is-drop-target"
                      : "",
                  ]
                    .join(" ")
                    .trim();

                  return (
                    <div
                      key={provider.id}
                      className={rowClass}
                      onMouseEnter={() =>
                        handleProviderCustomSortDragMove(provider.id)
                      }
                    >
                      <div className="codex-custom-sort-row-main">
                        <button
                          type="button"
                          className="codex-custom-sort-drag-handle"
                          onMouseDown={(event) =>
                            handleProviderCustomSortDragStart(
                              event,
                              provider.id,
                            )
                          }
                          title={t(
                            "codex.modelProviders.sort.customDragHandle",
                            "拖拽排序",
                          )}
                          aria-label={t(
                            "codex.modelProviders.sort.customDragHandle",
                            "拖拽排序",
                          )}
                        >
                          <GripVertical size={16} />
                        </button>
                        <span className="codex-custom-sort-index">
                          {index + 1}
                        </span>
                        <div className="codex-custom-sort-account">
                          <div className="codex-custom-sort-account-title">
                            <span title={provider.name}>{provider.name}</span>
                            <span className="mini-tag">
                              {wireApi === "anthropic" ? t("codex.modelProviders.wireApi.anthropic") : wireApi === "chat_completions"
                                ? t(
                                    "codex.modelProviders.batchTest.gatewayProtocol",
                                    "Chat Completions · 网关",
                                  )
                                : t(
                                    "codex.modelProviders.batchTest.directProtocol",
                                    "Responses · 网关",
                                  )}
                            </span>
                          </div>
                          <div className="codex-custom-sort-quota-line codex-custom-sort-provider-meta">
                            <span title={provider.baseUrl}>
                              {provider.baseUrl}
                            </span>
                            <span>
                              {t("codex.modelProviders.apiKeysCount", {
                                defaultValue: "API Key {{count}} 个",
                                count: provider.apiKeys.length,
                              })}
                            </span>
                            <span>
                              {t("codex.modelProviders.referencesCount", {
                                defaultValue: "引用账号 {{count}} 个",
                                count: providerReferenceMap.get(provider.id) ?? 0,
                              })}
                            </span>
                          </div>
                        </div>
                      </div>
                      <div className="codex-custom-sort-row-actions">
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() =>
                            moveProviderCustomSortProvider(provider.id, "up")
                          }
                          disabled={index === 0}
                          title={t(
                            "codex.modelProviders.sort.customMoveUp",
                            "上移",
                          )}
                          aria-label={t(
                            "codex.modelProviders.sort.customMoveUp",
                            "上移",
                          )}
                        >
                          <ArrowUp size={14} />
                        </button>
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() =>
                            moveProviderCustomSortProvider(provider.id, "down")
                          }
                          disabled={
                            index === providerCustomSortProviders.length - 1
                          }
                          title={t(
                            "codex.modelProviders.sort.customMoveDown",
                            "下移",
                          )}
                          aria-label={t(
                            "codex.modelProviders.sort.customMoveDown",
                            "下移",
                          )}
                        >
                          <ArrowDown size={14} />
                        </button>
                      </div>
                    </div>
                  );
                })}
                {providerCustomSortProviders.length === 0 && (
                  <p className="wakeup-hint">{t("common.none", "暂无")}</p>
                )}
              </div>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={resetProviderCustomSortOrder}
              >
                <RotateCw size={14} />
                {t(
                  "codex.modelProviders.sort.customReset",
                  "重置自定义顺序",
                )}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => setShowProviderCustomSortModal(false)}
              >
                {t("common.confirm", "确认")}
              </button>
            </div>
          </div>
        </div>
      )}



      {apiKeyPickerProviderId && (() => {
        const provider = providers.find((item) => item.id === apiKeyPickerProviderId);
        if (!provider) return null;
        const unnamedKeyLabel = t(
          "codex.modelProviders.unnamedKey",
          "未命名 Key",
        );
        const filteredApiKeys = provider.apiKeys.filter((item) =>
          resolveProviderApiKeyLabel(item, provider.name, unnamedKeyLabel)
            .toLowerCase()
            .includes(pickerSearchQuery.trim().toLowerCase()),
        );
        return (
          <div className="modal-overlay">
            <div
              {...keysDialog} aria-labelledby="codex-provider-keys-title" className="modal codex-provider-picker-modal"
              onClick={(event) => event.stopPropagation()}
            >
              <div className="modal-header">
                <h2 id="codex-provider-keys-title">{t("codex.modelProviders.existingApiKeys", "已有 API Key")}</h2>
                <button
                  className="modal-close"
                  onClick={() => setApiKeyPickerProviderId(null)}
                  aria-label={t("common.close", "关闭")}
                >
                  <X />
                </button>
              </div>
              <div className="modal-body codex-provider-picker-body">
                <div className="search-box codex-provider-picker-search">
                  <Search className="search-icon" size={16} />
                  <input
                    type="text"
                    placeholder={t("common.search", "搜索...")}
                    value={pickerSearchQuery}
                    onChange={(event) => setPickerSearchQuery(event.target.value)}
                  />
                </div>
                <div className="codex-provider-picker-list">
                  {filteredApiKeys.map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      className={`codex-provider-picker-item ${selectedProviderApiKeyMap[provider.id] === item.id || (!selectedProviderApiKeyMap[provider.id] && provider.apiKeys[0]?.id === item.id) ? "active" : ""}`}
                      onClick={() => {
                        setSelectedProviderApiKeyMap((previous) => ({
                          ...previous,
                          [provider.id]: item.id,
                        }));
                        setApiKeyPickerProviderId(null);
                      }}
                    >
                      <span>{resolveProviderApiKeyLabel(item, provider.name, unnamedKeyLabel)}</span>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </div>
        );
      })()}

      {instancePickerProviderId && (() => {
        const provider = providers.find((item) => item.id === instancePickerProviderId);
        if (!provider) return null;
        const filteredInstances = displayInstances.filter((instance) =>
          getInstanceName(instance)
            .toLowerCase()
            .includes(pickerSearchQuery.trim().toLowerCase()),
        );
        return (
          <div className="modal-overlay">
            <div
              {...instancesDialog} aria-labelledby="codex-provider-instances-title" className="modal codex-provider-picker-modal"
              onClick={(event) => event.stopPropagation()}
            >
              <div className="modal-header">
                <h2 id="codex-provider-instances-title">{t("codex.modelProviders.instance.shortLabel", "实例")}</h2>
                <button
                  className="modal-close"
                  onClick={() => setInstancePickerProviderId(null)}
                  aria-label={t("common.close", "关闭")}
                >
                  <X />
                </button>
              </div>
              <div className="modal-body codex-provider-picker-body">
                <div className="search-box codex-provider-picker-search">
                  <Search className="search-icon" size={16} />
                  <input
                    type="text"
                    placeholder={t("common.search", "搜索...")}
                    value={pickerSearchQuery}
                    onChange={(event) => setPickerSearchQuery(event.target.value)}
                  />
                </div>
                <div className="codex-provider-picker-list">
                  {filteredInstances.map((instance) => (
                    <button
                      key={instance.id}
                      type="button"
                      className={`codex-provider-picker-item ${getProviderInstanceId(provider) === instance.id ? "active" : ""}`}
                      onClick={() => {
                        void handleProviderInstanceChange(provider, instance.id);
                        setInstancePickerProviderId(null);
                      }}
                    >
                      <span>
                        {getInstanceName(instance)}
                        {instance.running
                          ? ` · ${t("codex.modelProviders.instance.running", "运行中")}`
                          : ""}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </div>
        );
      })()}

      {providerOauthTarget && (
        <div
          className="modal-overlay"
        >
          <div
            className="modal-content codex-account-dialog codex-oauth-binding-modal"
            ref={bindingDialog} role="dialog" aria-modal="true" tabIndex={-1}
            aria-label={t("codex.api.oauthBinding.title")}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <h2>{t("codex.api.oauthBinding.title", "绑定 OAuth 账号")}</h2>
              <button
                className="modal-close"
                onClick={() => !providerOauthSaving && setProviderOauthPickerId(null)}
                aria-label={t("common.close", "关闭")}
                disabled={providerOauthSaving}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage message={providerOauthError} />
              <div className="add-section">
                <div className="codex-oauth-binding-context">
                  <p className="section-desc codex-oauth-binding-desc">
                    {t(
                      "codex.modelProviders.oauthBinding.desc",
                      "可选绑定。只要 OAuth 账号带 refresh_token 即可选择；未绑定时供应商仍按原 API Key 逻辑运行。",
                    )}
                  </p>
                  <div className="section-desc codex-oauth-binding-current-target">
                    {t("codex.modelProviders.oauthBinding.currentProvider", {
                      defaultValue: "供应商：{{name}}",
                      name: providerOauthTarget.name,
                    })}
                  </div>
                </div>
                <div className="codex-oauth-binding-picker">
                  <div className="codex-oauth-binding-picker-header">
                    <label>
                      {t("codex.api.oauthBinding.selectLabel", "选择 OAuth 账号")}
                    </label>
                  </div>
                  {providerOauthAccounts.length === 0 ? (
                    <div className="add-status error">
                      <CircleAlert size={16} />
                      <span>
                        {t(
                          "codex.api.oauthBinding.empty",
                          "暂无 OAuth 账号，请先添加 OAuth 授权账号。",
                        )}
                      </span>
                    </div>
                  ) : providerOauthEligibleAccounts.length === 0 ? (
                    <div className="add-status error">
                      <CircleAlert size={16} />
                      <span>
                        {t(
                          "codex.api.oauthBinding.emptyEligible",
                          "没有带 refresh_token 的 OAuth 账号，请重新 OAuth 授权或添加符合条件的 OAuth 账号。",
                        )}
                      </span>
                    </div>
                  ) : (
                    <>
                      <div className="codex-oauth-binding-toolbar">
                        <div className="search-box codex-oauth-binding-search">
                          <Search size={16} className="search-icon" />
                          <input
                            type="text"
                            placeholder={t("common.shared.search", "搜索账号...")}
                            value={providerOauthSearchQuery}
                            onChange={(event) =>
                              setProviderOauthSearchQuery(event.target.value)
                            }
                            disabled={providerOauthSaving}
                          />
                        </div>
                        <MultiSelectFilterDropdown
                          options={providerOauthTierFilterOptions}
                          selectedValues={providerOauthFilterTypes}
                          allLabel={t("common.shared.filter.all", {
                            count: providerOauthTierCounts.all,
                          })}
                          filterLabel={t("common.shared.filterLabel", "筛选")}
                          clearLabel={t("accounts.clearFilter", "清空筛选")}
                          emptyLabel={t("common.none", "暂无")}
                          ariaLabel={t("common.shared.filterLabel", "筛选")}
                          onToggleValue={toggleProviderOAuthFilterTypeValue}
                          onClear={() => setProviderOauthFilterTypes([])}
                        />
                        <AccountTagFilterDropdown
                          availableTags={providerOauthAvailableTags}
                          selectedTags={providerOauthTagFilter}
                          onToggleTag={toggleProviderOAuthTagFilterValue}
                          onClear={() => setProviderOauthTagFilter([])}
                        />
                        <SingleSelectFilterDropdown
                          value={providerOauthSortBy}
                          options={[
                            {
                              value: "last_used",
                              label: t("accounts.columns.lastUsed", "最后使用"),
                            },
                            {
                              value: "created_at",
                              label: t("common.shared.sort.createdAt", "按创建时间"),
                            },
                            {
                              value: "account",
                              label: t("common.shared.columns.account", "账号"),
                            },
                            {
                              value: "plan",
                              label: t("accounts.sort.plan", "按套餐"),
                            },
                          ]}
                          ariaLabel={t("common.shared.sortLabel", "排序")}
                          icon={<ArrowDownWideNarrow size={14} />}
                          disabled={providerOauthSaving}
                          onChange={(value) =>
                            setProviderOauthSortBy(value as OAuthBindingSortBy)
                          }
                        />
                        <button
                          type="button"
                          className="sort-direction-btn"
                          onClick={() =>
                            setProviderOauthSortDirection((prev) =>
                              prev === "desc" ? "asc" : "desc",
                            )
                          }
                          disabled={providerOauthSaving}
                          title={
                            providerOauthSortDirection === "desc"
                              ? t(
                                  "common.shared.sort.descTooltip",
                                  "当前：降序，点击切换为升序",
                                )
                              : t(
                                  "common.shared.sort.ascTooltip",
                                  "当前：升序，点击切换为降序",
                                )
                          }
                          aria-label={t(
                            "common.shared.sort.toggleDirection",
                            "切换排序方向",
                          )}
                        >
                          {providerOauthSortDirection === "desc" ? (
                            <ArrowDown size={15} />
                          ) : (
                            <ArrowUp size={15} />
                          )}
                        </button>
                      </div>
                      {providerOauthFilteredAccounts.length === 0 ? (
                        <div className="group-account-empty">
                          <span>
                            {t("common.shared.noMatch.title", "没有匹配的账号")}
                          </span>
                        </div>
                      ) : (
                        <div className="codex-oauth-binding-list">
                          {providerOauthPagination.pageItems.map((account) => {
                            const presentation = resolvePresentation(account);
                            const subscriptionInfo =
                              getCodexSubscriptionPresentation(
                                account.subscription_active_until,
                                t,
                              );
                            const selected =
                              providerOauthSelectedAccountId === account.id;
                            const emailText = maskAccountText(
                              account.email ||
                                account.account_name ||
                                presentation.displayName ||
                                account.id,
                            );
                            return (
                              <label
                                key={account.id}
                                className={`codex-oauth-binding-row ${selected ? "is-selected" : ""}`}
                                aria-label={emailText}
                                aria-disabled={providerOauthSaving}
                                onClick={(event) => {
                                  if (providerOauthSaving) {
                                    event.preventDefault();
                                    return;
                                  }
                                  setProviderOauthSelectedAccountId(account.id);
                                }}
                              >
                                <input
                                  type="radio"
                                  name="codex-provider-oauth-binding-account"
                                  checked={selected}
                                  onChange={() =>
                                    setProviderOauthSelectedAccountId(account.id)
                                  }
                                  disabled={providerOauthSaving}
                                />
                                <div className="codex-oauth-binding-row-main">
                                  <span
                                    className="codex-oauth-binding-row-name"
                                    title={emailText}
                                  >
                                    {emailText}
                                  </span>
                                  <span
                                    className={`tier-badge codex-account-plan-badge codex-oauth-binding-row-plan ${presentation.planClass || "unknown"}`}
                                    title={presentation.planLabel}
                                  >
                                    {presentation.planLabel}
                                  </span>
                                  <span
                                    className={`codex-oauth-binding-row-term ${subscriptionInfo.tone}`}
                                    title={subscriptionInfo.titleText}
                                  >
                                    <Clock size={12} />
                                    <span>
                                      {t("codex.subscription.label", "有效期")}
                                    </span>
                                    <strong>{subscriptionInfo.valueText}</strong>
                                    {subscriptionInfo.detailText !== subscriptionInfo.valueText && <span>{subscriptionInfo.detailText}</span>}
                                  </span>
                                </div>
                              </label>
                            );
                          })}
                        </div>
                      )}
                      <PaginationControls
                        totalItems={providerOauthPagination.totalItems}
                        currentPage={providerOauthPagination.currentPage}
                        totalPages={providerOauthPagination.totalPages}
                        pageSize={providerOauthPagination.pageSize}
                        pageSizeOptions={providerOauthPagination.pageSizeOptions}
                        rangeStart={providerOauthPagination.rangeStart}
                        rangeEnd={providerOauthPagination.rangeEnd}
                        canGoPrevious={providerOauthPagination.canGoPrevious}
                        canGoNext={providerOauthPagination.canGoNext}
                        onPageSizeChange={providerOauthPagination.setPageSize}
                        onPreviousPage={providerOauthPagination.goToPreviousPage}
                        onNextPage={providerOauthPagination.goToNextPage}
                      />
                    </>
                  )}
                </div>
              </div>
            </div>
            <div className="modal-footer">
              {providerOauthHasExistingBinding && (
                <button
                  className="btn btn-secondary codex-oauth-binding-clear"
                  onClick={() =>
                    void handleProviderOauthBindingChange(
                      providerOauthTarget,
                      null,
                    )
                  }
                  disabled={providerOauthSaving}
                >
                  {t("codex.api.oauthBinding.clearAction", "解除绑定")}
                </button>
              )}
              <button
                className="btn btn-secondary"
                onClick={() => setProviderOauthPickerId(null)}
                disabled={providerOauthSaving}
              >
                {t("common.cancel", "取消")}
              </button>
              <button
                className="btn btn-primary"
                onClick={() =>
                  selectedProviderOauthAccount &&
                  void handleProviderOauthBindingChange(
                    providerOauthTarget,
                    selectedProviderOauthAccount.id,
                  )
                }
                disabled={
                  providerOauthSaving ||
                  !selectedProviderOauthAccount ||
                  providerOauthEligibleAccounts.length === 0
                }
              >
                {providerOauthSaving
                  ? t("common.saving", "保存中...")
                  : t("common.save", "保存")}
              </button>
            </div>
          </div>
        </div>
      )}

      {providerDetailId && (() => {
        const storedProvider = providers.find((item) => item.id === providerDetailId);
        const provider = storedProvider ? resolveCodexModelProviderForApiKey(storedProvider, getSelectedProviderApiKey(storedProvider)?.apiKey) : null;
        if (!provider) return null;
        const primaryApiKey = getSelectedProviderApiKey(provider);
        const usageState = isOpenAIOfficialUsageUrl(provider.baseUrl)
          ? currentOpenAIUsageState(provider, primaryApiKey?.apiKey ?? '', providerUsageMap[provider.id])
          : currentCustomProviderUsageState(provider, providerUsageMap[provider.id]);
        const showBalance = canShowCodexProviderBalance(relayBalanceDisabled, provider.baseUrl, usageState?.summary?.mode);
        const usageSummary = showBalance ? usageState?.summary : undefined;
        const resolvedWireApi = resolveProviderWireApi(provider);
        const usageMode = showBalance ? resolveModelProviderUsageMode(usageSummary) ?? provider.integrationType ?? null : null;
        const coreDetailKeys =
          usageMode === "new_api"
            ? new Set(["mode", "totalGranted", "totalAvailable", "expiresAt"])
            : usageMode === "sub2api"
              ? new Set(["mode", "remaining", "todayRequests", "todayTokens"])
            : usageMode === "deepseek"
                ? new Set([
                    "isAvailable",
                    "currency",
                    "totalBalance",
                    "grantedBalance",
                    "toppedUpBalance",
                  ])
                : usageMode === "token_plan"
                  ? new Set(["mode"])
                : new Set<string>();
        const detailMetrics: CodexServicePanelMetricItem[] = [
          {
            key: "wireApi",
            label: t("codex.modelProviders.fields.wireApi", "协议"),
            value:
              resolvedWireApi === "anthropic"
                ? t("codex.modelProviders.wireApi.anthropic")
                : resolvedWireApi === "chat_completions"
                ? t(
                    "codex.modelProviders.wireApi.chatCompletions",
                    "Chat Completions 协议",
                  )
                : t(
                    "codex.modelProviders.wireApi.responses",
                    "Responses 原生",
                  ),
            rawKey: "wireApi",
          },
          {
            key: "supportsWebsockets",
            label: t(
              "codex.modelProviders.fields.supportsWebsockets",
              "WebSocket 传输",
            ),
            value:
              resolvedWireApi === "responses" && provider.supportsWebsockets
                ? t("codex.modelProviders.websockets.enabled", "已启用")
                : t("codex.modelProviders.websockets.disabled", "已停用"),
            rawKey: "supportsWebsockets",
          },
          {
            key: "oauthBinding",
            label: t("codex.api.oauthBinding.label", "OAuth 绑定"),
            value:
              resolveBoundOAuthAccount(provider)?.account_name ||
              resolveBoundOAuthAccount(provider)?.email ||
              resolveBoundOAuthAccount(provider)?.id ||
              t("codex.api.oauthBinding.unbound", "未绑定"),
            rawKey: "boundOauthAccountId",
          },
          ...(resolveCodexApiProviderPresetId(provider.baseUrl) ===
          DEEPSEEK_API_PROVIDER_ID
            ? [
                {
                  key: "enableMode",
                  label: t("codex.modelProviders.enableMode.label", "接入方式"),
                  value: t(
                    "codex.deepSeek.start.chooseAtStart",
                    "启动时选择",
                  ),
                  rawKey: "enableMode",
                },
              ]
            : resolvedWireApi === "chat_completions" || resolvedWireApi === "anthropic"
              ? [
                  {
                    key: "enableMode",
                    label: t("codex.modelProviders.enableMode.label", "接入方式"),
                    value: t(
                      "codex.modelProviders.enableMode.gatewayMode",
                      "网关模式",
                    ),
                    rawKey: "enableMode",
                  },
                ]
              : [
                  {
                    key: "enableMode",
                    label: t("codex.modelProviders.enableMode.label", "接入方式"),
                    value: t(
                      "codex.modelProviders.enableMode.directMode",
                      "直连模式",
                    ),
                    rawKey: "enableMode",
                  },
                ]),
          {
            key: "vision",
            label: t("codex.modelProviders.vision.allModels", "图片输入"),
            value: provider.supportsVision
              ? t("common.yes", "是")
              : t("common.no", "否"),
            rawKey: "supportsVision",
          },
          {
            key: "modelCatalog",
            label: t("codex.modelProviders.modelCatalog", "模型"),
            value:
              (provider.modelCatalog?.length ?? 0) > 0
                ? (provider.modelCatalog ?? []).join(", ")
                : t("codex.modelProviders.modelCatalogEmpty", "未配置模型目录"),
            rawKey: "modelCatalog",
          },
          ...((usageSummary?.details ?? [])
            .filter((item) => !coreDetailKeys.has(item.key))
            .map((item) => ({
              key: item.key,
              label: formatUsageDetailLabel(item.key, item.label),
              value: formatUsageDetailValue(item, usageSummary?.unit),
              rawKey: item.key,
            })) as CodexServicePanelMetricItem[]),
        ];

        const newApiQuota = resolveNewApiQuotaSnapshot(usageSummary);
        const coreMetrics: CodexServicePanelMetricItem[] =
          usageMode === "deepseek"
            ? [
                "isAvailable",
                "currency",
                "totalBalance",
                "grantedBalance",
                "toppedUpBalance",
              ].map((key) => {
                const item = usageSummary?.details?.find((detail) => detail.key === key);
                return {
                  key,
                  label: formatUsageDetailLabel(key, key),
                  value: item ? formatUsageDetailValue(item, usageSummary?.unit) : "-",
                };
              })
            : usageMode === "new_api"
            ? [
                {
                  key: "totalGranted",
                  label: t("codex.modelProviders.usage.fields.totalGranted", "授予额度"),
                  value: formatUsageDetailValue(
                    {
                      key: "totalGranted",
                      value: String(newApiQuota.granted ?? "-"),
                    },
                    usageSummary?.unit,
                  ),
                },
                {
                  key: "totalAvailable",
                  label: t("codex.modelProviders.usage.fields.totalAvailable", "可用额度"),
                  value: formatUsageDetailValue(
                    {
                      key: "totalAvailable",
                      value: String(newApiQuota.available ?? "-"),
                    },
                    usageSummary?.unit,
                  ),
                },
                {
                  key: "expiresAt",
                  label: t("codex.modelProviders.usage.fields.expiresAt", "过期时间"),
                  value: formatUsageDetailValue(
                    {
                      key: "expiresAt",
                      value: String(newApiQuota.expiresAt ?? "-"),
                    },
                    usageSummary?.unit,
                  ),
                },
              ]
            : usageMode === "sub2api"
              ? [
                  {
                    key: "accountBalance",
                    label: t("codex.modelProviders.usage.accountBalance", "账户余额"),
                    value: formatUsageQuotaValue(
                      usageSummary,
                      usageSummary?.remaining ??
                        usageSummary?.balance ??
                        usageSummary?.quotaRemaining,
                    ),
                  },
                  {
                    key: "todayRequests",
                    label: t("codex.modelProviders.usage.fields.todayRequests", "今日请求"),
                    value: usageSummary?.todayRequests == null ? "—" : String(usageSummary.todayRequests),
                  },
                  {
                    key: "todayTokens",
                    label: t("codex.modelProviders.usage.fields.todayTokens", "今日 Token"),
                    value: usageSummary?.todayTotalTokens == null ? "—" : usageSummary.todayTotalTokens.toLocaleString("en-US"),
                  },
                ]
              : [];

        const actions: CodexServicePanelActionItem[] = [
          ...(showBalance ? [{
            key: "refresh",
            label: t("common.shared.refreshQuota", "刷新配额"),
            variant: "secondary" as const,
            icon: (
              <RefreshCw
                size={14}
                className={usageState?.loading ? "loading-spinner" : ""}
              />
            ),
            disabled: !primaryApiKey || usageState?.loading,
            onClick: () => {
              if (primaryApiKey) {
                void refreshProviderUsage(provider, primaryApiKey);
              }
            },
          }] : []),
          {
            key: "edit",
            label: t("instances.actions.edit", "编辑"),
            variant: "primary",
            icon: <Pencil size={14} />,
            onClick: () => {
              setProviderDetailId(null);
              openEditModal(provider);
            },
          },
          {
            key: "oauth",
            label: t("codex.api.oauthBinding.action", "绑定 OAuth"),
            variant: "secondary",
            icon: <Link2 size={14} />,
            onClick: () => {
              setProviderDetailId(null);
              setProviderOauthPickerId(provider.id);
            },
          },
        ];

        if (provider.apiKeyUrl) {
          actions.push({
            key: "keyPage",
            label: t("codex.api.provider.apiKeyPage"),
            variant: "secondary",
            icon: <ExternalLink size={14} />,
            onClick: () => {
              const targetUrl = normalizeApiKeyFunOfficialUrl(provider.apiKeyUrl);
              if (targetUrl) window.open(targetUrl, "_blank", "noopener,noreferrer");
            },
          });
        }

        return (
          <CodexServicePanelModal
            key={provider.id}
            open={true}
            title={t("codex.modelProviders.usage.detailTitle", "服务面板")}
            subtitle={provider.name}
            baseUrl={provider.baseUrl}
            apiKeyDisplay={primaryApiKey ? maskApiKey(primaryApiKey.apiKey) : "-"}
            rawApiKey={primaryApiKey?.apiKey}
            connectionExtra={isOpenAIOfficialUsageUrl(provider.baseUrl)
              ? <OpenAIOfficialUsagePanel provider={provider} apiKey={primaryApiKey?.apiKey ?? ""} sourceBinding={usageState?.sourceBinding} summary={usageSummary} loading={usageState?.loading} error={usageState?.error} detailed t={t} />
              : showBalance && (provider.customUsage || usageSummary?.mode === "custom"
                ? <ModelProviderUsagePanel
                    summary={usageSummary}
                    loading={usageState?.loading}
                    error={usageState?.error}
                    unavailable={usageState?.unavailable}
                    variant="table"
                  />
                : <>
                    {usageState?.loading && <p className="codex-daily-usage-note" role="status">{t("common.loading")}</p>}
                    {usageState?.error && <p className="codex-daily-usage-note" role="status">{t("common.shared.quota.queryFailed")}</p>}
                  </>)}
            coreMetrics={coreMetrics}
            detailMetrics={detailMetrics}
            actions={actions}
            onClose={() => setProviderDetailId(null)}
            emptyDetailText={t("codex.cockpitApi.noStats", "暂无统计")}
          />
        );
      })()}
      {providerLaunchDialog}
    </div>
  );
}
