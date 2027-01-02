import { useInterfaceLayout } from '../components/layout/InterfaceLayout';
import { DialogFrame, DialogSurface } from '../components/DialogFrame';
import { useDialogControls } from '../hooks/useDialogControls';
import { AccountListError } from '../components/AccountListError';
import { CodexAuthorizationQueue } from '../components/codex/CodexAuthorizationQueue';
import { CodexSwitchThresholds } from '../components/codex/CodexSwitchThresholds';
import { AccountGuide, EmptyGuide } from '../components/account-guide/AccountGuide';
import { CodexAcpPoolQuota } from "../components/codex/CodexAcpPoolQuota";
import { CodexSourceComparison } from '../components/codex/CodexPlatformAccount';
import { acpSource } from '../services/acpCodexService';
import { SelectionCompare } from '../components/workspace/features/SelectionCompare';
import { AccountOverviewToolbar } from '../components/AccountOverviewToolbar';
import { QuickActions } from '../components/quick-actions/QuickActions';
import { ResponsiveDisclosure } from '../components/ResponsiveDisclosure';
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { codexPoolDisplayIds } from "../utils/chatgptPlanOverview";
import { CodexResetHistory } from '../components/codex/CodexResetHistory';
import { CodexResetCreditPicker, CodexResetCreditTarget } from '../components/codex/CodexResetCreditPicker';
import { createPortal } from "react-dom";
import { useModalScrollLock } from "../hooks/useModalScrollLock";
import { useEscCloseTopmost } from "../hooks/useEscClose";
import { useCodexTagGroupLayout } from "../hooks/useCodexTagGroupLayout";
import { useModalFocusTrap } from "../hooks/useModalFocusTrap";
import "./CodexAccountDialogs.css";
import { Plus, RefreshCw, Upload, Trash2, X, Globe, Power, Copy, Check, Play, RotateCw, CircleAlert, Info, Rows3, LayoutGrid, List, Search, ArrowDownWideNarrow, ArrowUp, ArrowDown, GripVertical, Tag, Eye, EyeOff, BookOpen, FileText, ExternalLink, FolderOpen, FolderPlus, LogOut, Terminal, ChevronDown, BarChart3 } from "lucide-react";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { TagEditModal } from "../components/TagEditModal";
import { ExportJsonModal } from "../components/ExportJsonModal";
import { ModalErrorMessage, useModalErrorState } from "../components/ModalErrorMessage";
import { PaginationControls } from "../components/PaginationControls";
import { PlatformGroupTabs } from "../components/PlatformGroupTabs";
import { reorderCodexGroups } from "../services/codexAccountGroupService";
import { AccountGroupModal, AddToGroupModal } from "../components/AccountGroupModal";
import { CodexGroupAccountPickerModal } from "../components/CodexGroupAccountPickerModal";
import { CodexLocalAccessModal } from "../components/CodexLocalAccessModal";
import { CodexInstanceGatewaysModal } from "../components/CodexInstanceGatewaysModal";
import { CodexAccountPoolHealthModal } from "../components/CodexAccountPoolHealthModal";
import { isCodexApiKeyAccount, isCodexChatgptPlanAccount, isCodexChatCompletionsApiKeyAccount, isCodexNewApiAccount } from "../types/codex";
import { QuickSettingsPopover } from "../components/QuickSettingsPopover";
import { MultiSelectFilterDropdown } from "../components/MultiSelectFilterDropdown";
import { SingleSelectFilterDropdown } from "../components/SingleSelectFilterDropdown";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { formatCodexQuotaPoolPlanLabel, formatCodexQuotaPoolPercent, formatCodexQuotaPoolWindowLabel } from "../utils/codexQuotaPool";
import { getMfaOtpToken } from "../utils/mfaVault";
import type { CodexExportFormat } from "../utils/codexExportFormats";
import type { CodexAccountsViewProps } from "./CodexAccountsView";
import { useCodexPelicanStore } from "../stores/useCodexPelicanStore";
import { CodexRelayProbe, RelayProbeSelection } from '../components/codex/CodexRelayProbe';
import { canProbeRelay } from '../components/codex/relayProbeRun';
import { AccountRecycleJob } from "../components/AccountRecycleJob";
import { AccountRecycleBinButton, AccountRecycleBinModal } from "../components/AccountRecycleBinModal";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { PELICAN_GROUPS_CHANGED } from "../components/codex/pelican/PelicanResults";
import { filterCodexSavedProviders } from "./codexAccountsControllerModel";


/** 渲染 CodexAccountsView 的 activeTab === "overview" 业务面板。 */
export function CodexAccountsOverviewPanel(
  props: CodexAccountsViewProps & { isRemoteEnvironment: boolean; onOpenSessionUsage: () => void },
) {
  // The gateway and its profile belong to this computer, even when SSH shares the account list.
  const local = !props.isRemoteEnvironment;
  const { classic } = useInterfaceLayout();
  const serviceVisible = local && props.localAccessEntryVisible;
  const { message: hideEntryError, scrollKey: hideEntryErrorScrollKey, set: setHideEntryError } =
    useModalErrorState();
  const {
    accountNoteCopiedKey,
    accountNoteError,
    accountNoteErrorScrollKey,
    accountNoteReadStatus,
    retryAccountNoteRead,
    accountNoteFieldErrors,
    accountNoteMailPreview,
    accountNoteMailPreviewError,
    accountNoteMailPreviewLoading,
    accountNoteMfaPickerOpen,
    accountNotePasswordVisible,
    accountNoteSecretVisible,
    accounts,
    activeAccountNoteDisplayName,
    activeAccountNoteEmail,
    activeAccountNoteForm,
    activeAccountNoteMode,
    activeAccountNoteOtpToken,
    activeAccountNoteSaving,
    activeAccountUsesPersonalAccessToken,
    activeGroup,
    activeGroupId,
    availableTags,
    batchDeleteBusy,
    batchDeleteJob,
    batchDeleteModalError,
    batchImportBusy,
    batchImportOpen,
    batchImportPreview,
    batchImportProgress,
    batchImportResult,
    batchImportSessionId,
    canOpenFormattedExportSavedDirectory,
    canSelectAllFilteredAccounts,
    clearAllOverviewFilters,
    clearFilterTypes,
    clearTagFilter,
    closeAccountNoteModal,
    closeQuickSwitchModal,
    closeResetCreditConfirmModal,
    codexAccountSortOptions,
    codexGroups,
    confirmCodexDelete,
    confirmDeleteGroup,
    confirmDeleteTag,
    confirmHideLocalAccessEntry,
    copyAccountNoteValue,
    copyFormattedExportJson,
    copyFormattedExportSavedPath,
    customSortAccounts,
    customSortDropTargetId,
    deleteConfirm,
    deleteConfirmError,
    deleteConfirmErrorScrollKey,
    deletingGroup,
    deletingTag,
    draggedCustomSortAccountId,
    errorAccountIds,
    exportCanIncludeSensitiveNotes,
    exportFormat,
    exportFormatOptions,
    exportHasAgentIdentity,
    exporting,
    exportJsonHidden,
    exportModalError,
    exportModalErrorScrollKey,
    exportSelectionCount,
    filteredAccounts,
    filteredIds,
    filterTypes,
    formatCodexAccountNoteMailPreviewTime,
    formatCodexManagedApiKeyOptionLabel,
    formatMfaRecordOption,
    formatMfaSecretPreview,
    formatResetCreditAbsoluteTime,
    formatResetCreditTime,
    formattedExportJsonContent,
    formattedExportJsonCopied,
    formattedExportModalCustomContent,
    formattedExportPathCopied,
    formattedExportSavedPath,
    formattedSavingExportJson,
    getResetCreditStatusLabel,
    getResetCreditStatusTone,
    groupByTag,
    groupDeleteConfirm,
    groupDeleteError,
    groupDeleteErrorScrollKey,
    groupFilter,
    groupQuickAddGroup,
    groupQuickAddGroupId,
    handleChangeOverviewLayoutMode,
    handleClearBatchDelete,
    handleClearErrorAccounts,
    handleClearLocalAccessStats,
    handleClearOverviewSelection,
    handleCloseExportModal,
    handleCodexBatchDelete,
    handleConfirmConsumeResetCredit,
    handleCustomSortDragMove,
    handleCustomSortDragStart,
    handleDismissBatchImportTask,
    handleExport,
    openLocalAccessPortRecovery,
    handleEnterGroup,
    handleLeaveGroup,
    handleLocalAccessAddressKindChange,
    handleOpenAccountNoteMailUrl,
    handlePauseBatchDelete,
    handlePendingOAuthEmailInputChange,
    handleQuickAddAccountsToGroup,
    handleRecoverLocalAccessAccounts,
    handleCreateGrokUpstreamAccount,
    handleRefreshAccountNoteMailPreview,
    handleRefreshAll,
    handleRemoveFromGroup,
    handleRestartLocalAccessSidecar,
    handleResumeBatchDelete,
    handleRetryFailedBatchDelete,
    handleRotateLocalAccessApiKey,
    handleSaveLocalAccessAccounts,
    handleSaveTags,
    handleSelectAllFilteredAccounts,
    handleSelectQuickSwitchApiKey,
    handleSelectQuickSwitchProvider,
    handleSortByChange,
    handleSubmitAccountNote,
    handleSubmitQuickSwitch,
    handleToggleExportJsonHidden,
    handleToggleLocalAccessEnabled,
    handleToggleSelectAllPaginated,
    handleUpdateLocalAccessAccessScope,
    handleUpdateLocalAccessCustomRouting,
    handleUpdateLocalAccessPort,
    handleUpdateLocalAccessRoutingStrategy,
    handleUpdateLocalAccessUpstreamProxyConfig,
    hasActiveOverviewFilters,
    hasDetectableFullQuotaWakeupAccounts,
    instanceGateways,
    instanceGatewaysError,
    instanceGatewaysLoading,
    instanceGatewaysOpen,
    closeInstanceGateways,
    refreshInstanceGateways,
    stopInstanceGateway,
    restartInstanceGateway,
    includeExportSensitiveNotes,
    renderServiceEntry,
    isAllFilteredSelectionActive,
    isAllPaginatedSelected,
    isCustomSortActive,
    isResetCreditConfirmSubmitting,
    loading,
    localAccessAddressOptions,
    localAccessCollection,
    localAccessHealthActionBusy,
    localAccessHideSubmitting,
    localAccessModalMode,
    localAccessMemberAccounts,
    localAccessHealthAccounts,
    localAccessAccountPoolHealthSummary,
    localAccessUnconfirmedAccountIds,
    localAccessMemberView,
    localAccessModalSelectedIds,
    localAccessPortKilling,
    localAccessQuotaPoolLabels,
    localAccessQuotaPoolSummary,
    localAccessSaving,
    localAccessSidecarRestarting,
    localAccessStarting,
    localAccessState,
    managedProviders,
    managedProvidersLoading,
    maskAccountText,
    message,
    mfaTimeRemaining,
    moveCustomSortAccount,
    openCodexAddModal,
    openCodexApiServicePage,
    openFormattedExportSavedDirectory,
    openFullQuotaWakeupTestModal,
    overviewAccounts,
    planOverview,
    overviewCurrentAccountId,
    overviewLayoutMode,
    page,
    paginatedAccounts,
    paginatedGroupedAccounts,
    pagination,
    pendingOAuthEmailInput,
    pendingOAuthFieldErrors,
    pendingWebSessionImport,
    performTokenImport,
    privacyModeEnabled,
    quickSwitchAccount,
    quickSwitchAccountId,
    quickSwitchApiKeyId,
    quickSwitchError,
    quickSwitchProviderId,
    quickSwitchSubmitting,
    refreshingAll,
    refreshSavedMfaRecords,
    reloadCodexGroups,
    reloadLocalAccessState,
    renderCompactRows,
    renderGridCards,
    presentForComparison,
    renderGroupTableRows,
    renderTableRows,
    reportExportModalError,
    requestDeleteTag,
    resetCreditConfirmAccount,
    resetCreditConfirmActionLocked,
    resetCreditConfirmAvailableCount,
    resetCreditConfirmSnapshot,
    resetCreditConfirmSelectedId,
    changeResetCreditConfirmSelection,
    retryResetCreditConfirmLoad,
    resetCreditConfirmError,
    resetCreditConfirmErrorScrollKey,
    resetCreditConfirmLoading,
    resetCustomSortOrder,
    resolveGroupLabel,
    resolvePresentation,
    savedMfaRecords,
    saveFormattedExportJson,
    searchQuery,
    selected,
    selectedLocalAccessAddressKind,
    selectedQuickSwitchApiKey,
    selectedQuickSwitchProvider,
    setAccountNoteMfaPickerOpen,
    setAccountNotePasswordVisible,
    setAccountNoteSecretVisible,
    setActiveTab,
    setBatchImportOpen,
    setDeleteConfirm,
    setExportFormat,
    setGroupByTag,
    setGroupDeleteConfirm,
    setGroupDeleteError,
    setGroupQuickAddGroupId,
    setIncludeExportSensitiveNotes,
    setLocalAccessState,
    setMessage,
    setPendingWebSessionImport,
    setSearchQuery,
    setGroupAssignmentIds,
    setShowCodexGroupModal,
    setShowCustomSortModal,
    setShowLocalAccessHealthModal,
    setShowLocalAccessHideConfirm,
    setShowLocalAccessModal,
    setShowLocalAccessQuotaStatsModal,
    setShowTagFilter,
    setShowTagModal,
    setSortDirection,
    setTagDeleteConfirm,
    groupAssignmentIds,
    showCodexGroupModal,
    showCustomSortModal,
    showExportModal, exportBatch,
    showLocalAccessHealthModal,
    showLocalAccessHideConfirm,
    showLocalAccessModal,
    showLocalAccessQuotaStatsModal,
    showOverviewSelectionBar,
    showTagFilter,
    showTagModal,
    sortBy,
    sortDirection,
    stopCustomSortDragging,
    store,
    t,
    tagDeleteConfirm,
    tagDeleteConfirmError,
    tagDeleteConfirmErrorScrollKey,
    tagFilter,
    tagFilterRef,
    tierCounts,
    tierFilterOptions,
    toggleFilterTypeValue,
    togglePrivacyMode,
    toggleTagFilterValue,
    updateActiveAccountNoteForm,
  } = props;
  const tagLayout = useCodexTagGroupLayout(paginatedGroupedAccounts, availableTags);
  const renderTagGroupHeader = (groupKey: string, totalCount: number, index: number) => {
    const collapsed = tagLayout.isCollapsed(groupKey);
    const moveUp = t("common.shared.sort.moveUp");
    const moveDown = t("common.shared.sort.moveDown");
    const before = tagLayout.visible[index - 1];
    const after = tagLayout.visible[index + 1];
    return (
      <div
        className={`tag-group-header${tagLayout.dropTarget === groupKey ? " tag-group-drop-target" : ""}`}
        data-codex-tag-group={groupKey}
      >
        <span className="tag-group-grip" aria-hidden="true"
          title={t("common.shared.sort.dragToReorder")}
          onPointerDown={(event) => tagLayout.startDrag(event, groupKey)}
          onPointerMove={tagLayout.dragOver}
          onPointerUp={tagLayout.drop}
          onPointerCancel={tagLayout.endDrag}
          onLostPointerCapture={tagLayout.endDrag}>
          <GripVertical size={15} />
        </span>
        <button type="button" className="btn btn-secondary tag-group-toggle"
          aria-expanded={!collapsed} onClick={() => tagLayout.toggle(groupKey)}>
          <ChevronDown size={15} className={collapsed ? "tag-group-chevron-collapsed" : undefined} aria-hidden="true" />
          <span className="tag-group-title">{resolveGroupLabel(groupKey)}</span>
          <span className="tag-group-count">{totalCount}</span>
        </button>
        <button type="button" className="btn btn-icon" title={moveUp} aria-label={moveUp}
          disabled={!before} onClick={() => before && tagLayout.move(groupKey, before.groupKey)}>
          <ArrowUp size={14} aria-hidden="true" />
        </button>
        <button type="button" className="btn btn-icon" title={moveDown} aria-label={moveDown}
          disabled={!after} onClick={() => after && tagLayout.move(groupKey, after.groupKey)}>
          <ArrowDown size={14} aria-hidden="true" />
        </button>
      </div>
    );
  };
  const assignmentAccountIds = useMemo(() => groupAssignmentIds
    ? new Set(overviewAccounts.map(account => account.id)) : undefined, [groupAssignmentIds, overviewAccounts]);
  const groupPickerPoolIds = useMemo(
    () => local && groupQuickAddGroupId
      ? codexPoolDisplayIds(localAccessCollection?.accountIds ?? [], accounts, planOverview.displaySourceIds)
      : new Set<string>(),
    [accounts, groupQuickAddGroupId, local, localAccessCollection?.accountIds, planOverview.displaySourceIds],
  );
  const noteOpen = Boolean(activeAccountNoteMode && !(props.accountNotePausedForReauth && props.showAddModal));
  const noteDialog = useDialogControls(noteOpen, closeAccountNoteModal, !activeAccountNoteSaving);
  const noteMfaInputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!activeAccountNoteMode || !accountNoteFieldErrors.twoFactorSecret) return;
    const frame = window.requestAnimationFrame(() => {
      noteMfaInputRef.current?.scrollIntoView({ block: "nearest" });
      noteMfaInputRef.current?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [activeAccountNoteMode, accountNoteFieldErrors.twoFactorSecret]);
  const quickSwitchDialogRef = useRef<HTMLDivElement>(null);
  useModalFocusTrap(quickSwitchDialogRef, Boolean(quickSwitchAccountId));
  useEscCloseTopmost(Boolean(quickSwitchAccountId), closeQuickSwitchModal, quickSwitchDialogRef);
  const [quickSwitchProviderSearch, setQuickSwitchProviderSearch] = useState("");
  const visibleQuickSwitchProviders = filterCodexSavedProviders(managedProviders, quickSwitchProviderSearch);
  useEffect(() => {
    setQuickSwitchProviderSearch("");
  }, [quickSwitchAccountId]);
  const resetCreditDialogRef = useRef<HTMLDivElement>(null);
  useModalFocusTrap(resetCreditDialogRef, Boolean(resetCreditConfirmAccount));
  const [recycleBinOpen, setRecycleBinOpen] = useState(false);
  const recycleBinButton = <AccountRecycleBinButton data-quick="recycle" data-quick-label={t("common.recycleBin.title")} key="recycle" onOpen={() => setRecycleBinOpen(true)} />;

  const hasOverviewToolbar = overviewAccounts.length > 0 || codexGroups.length > 0;
  const cleanErrors = errorAccountIds.length > 0 && (
    <button data-quick="clean" data-quick-menu type="button" className="btn btn-danger icon-only codex-overview-clear-error-btn"
      onClick={handleClearErrorAccounts}
      title={`${t("messages.cleanErrorAccountsAction")} (${errorAccountIds.length})`}>
      <CircleAlert size={14} />
    </button>
  );
  const selectedRelayIds = selected.size ? overviewAccounts
    .filter(account => selected.has(account.id) && canProbeRelay(account)).map(account => account.id) : [];
  const secondaryActions = [
    selectedRelayIds.length > 0 && <RelayProbeSelection data-quick="probe" data-quick-label={t("relayProbe.title")} key="relay" ids={selectedRelayIds} />,
    <button data-quick="test" type="button" key="test" className="btn btn-secondary" onClick={() => useCodexPelicanStore.getState().open([...selected])}>
      <Play size={14} /><span>{t('pelican.title')}</span>
    </button>,
    recycleBinButton,
    hasDetectableFullQuotaWakeupAccounts && (
      <button data-quick="wake" data-quick-menu type="button" key="wake" className="btn btn-secondary codex-overview-full-quota-wakeup-btn"
        onClick={openFullQuotaWakeupTestModal}
        title={t("codex.wakeup.fullQuotaActionTitle")}>
        <Power size={14} />
        <span>{t("codex.wakeup.fullQuotaAction")}</span>
      </button>
    ),
  ];
  useEffect(() => {
    const reload = () => { void reloadCodexGroups(); };
    window.addEventListener(PELICAN_GROUPS_CHANGED, reload);
    return () => window.removeEventListener(PELICAN_GROUPS_CHANGED, reload);
  }, [reloadCodexGroups]);
  useModalScrollLock(Boolean(quickSwitchAccountId || resetCreditConfirmAccount));
  const serviceEntry = serviceVisible ? renderServiceEntry(Boolean(props.active && !props.showAddModal)) : null;
  return (
        <>
          <CodexRelayProbe accounts={overviewAccounts} present={resolvePresentation} mask={maskAccountText} />
          {recycleBinOpen && <AccountRecycleBinModal
            onClose={() => setRecycleBinOpen(false)}
            maskAccountText={maskAccountText}
            onRestored={async () => {
              await store.fetchAccounts();
              await emitAccountsChanged({ platformId: "codex", reason: "restore" });
            }}
          />}
          {message && (
            <div
              className={`message-bar ${message.tone === "error" ? "error" : "success"}`} role={message.tone === 'error' ? 'alert' : 'status'}
            >
              {message.text}
              <button aria-label={t('common.close')} onClick={() => setMessage(null)}>
                <X size={14} />
              </button>
            </div>
          )}

          <AccountOverviewToolbar className="codex-overview-tools">
            <div className="toolbar-left">
              <div className="search-box">
                <Search size={16} className="search-icon" />
                <input
                  type="text"
                  placeholder={t("common.shared.search", "搜索账号...")}
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                />
              </div>
              <div className="view-switcher">
                <button
                  className={`view-btn ${overviewLayoutMode === "compact" ? "active" : ""}`}
                  onClick={() => handleChangeOverviewLayoutMode("compact")}
                  title={t("accounts.view.compact", "紧凑视图")}
                >
                  <Rows3 size={16} />
                </button>
                <button
                  className={`view-btn ${overviewLayoutMode === "list" ? "active" : ""}`}
                  onClick={() => handleChangeOverviewLayoutMode("list")}
                  title={t("common.shared.view.list", "列表视图")}
                >
                  <List size={16} />
                </button>
                <button
                  className={`view-btn ${overviewLayoutMode === "grid" ? "active" : ""}`}
                  onClick={() => handleChangeOverviewLayoutMode("grid")}
                  title={t("common.shared.view.grid", "卡片视图")}
                >
                  <LayoutGrid size={16} />
                </button>
              </div>
              <ResponsiveDisclosure variant="filters" label={(filterTypes.length + tagFilter.length) ? t('common.activeFilters', { count: filterTypes.length + tagFilter.length }) : t('accounts.filterLabel')} showLabel>
                <MultiSelectFilterDropdown
                  options={tierFilterOptions}
                  selectedValues={filterTypes}
                  allLabel={t("codex.filters.allPlans", {
                    count: tierCounts.all,
                    defaultValue: "全部套餐 ({{count}})",
                  })}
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
                    aria-label={t("accounts.filterTags", "标签筛选")}
                    title={t("accounts.filterTags", "标签筛选")}
                  >
                    <Tag size={14} />
                    <span className={tagFilter.length ? undefined : "codex-overview-tag-label"}>{tagFilter.length > 0
                      ? `${t("accounts.filterTagsCount", "标签")}(${tagFilter.length})`
                      : t("accounts.filterTags", "标签筛选")}</span>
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
                        <div
                          className="tag-filter-options"
                          style={page.tagFilterScrollContainerStyle}
                        >
                          {availableTags.map((tag) => (
                            <label
                              key={tag}
                              className={`tag-filter-option ${tagFilter.includes(tag) ? "selected" : ""}`}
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
                                onClick={(e) => {
                                  e.preventDefault();
                                  e.stopPropagation();
                                  requestDeleteTag(tag);
                                }}
                                aria-label={t("accounts.deleteTagAria", {
                                  tag,
                                  defaultValue: "删除标签 {{tag}}",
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
                          onChange={(e) => setGroupByTag(e.target.checked)}
                        />
                        <span>{t("accounts.groupByTag", "按标签分组展示")}</span>
                      </label>
                      {(availableTags.length > 0 || tagFilter.length > 0) && (
                        <div className="tag-filter-actions">
                          {availableTags.length > 0 && (
                            <button
                              type="button"
                              className="tag-filter-action-btn"
                              disabled={availableTags.every((tag) => tagFilter.includes(tag))}
                              onClick={() => {
                                availableTags.forEach((tag) => {
                                  if (!tagFilter.includes(tag)) toggleTagFilterValue(tag);
                                });
                              }}
                            >
                              {t("common.selectAll", "全选")}
                            </button>
                          )}
                          {tagFilter.length > 0 && (
                            <button
                              type="button"
                              className="tag-filter-clear"
                              onClick={clearTagFilter}
                            >
                              {t("accounts.clearFilter", "清空筛选")}
                            </button>
                          )}
                        </div>
                      )}
                    </div>
                  )}
                </div>

                <SingleSelectFilterDropdown
                  value={sortBy}
                  options={codexAccountSortOptions}
                  ariaLabel={t("common.shared.sortLabel", "排序")}
                  icon={<ArrowDownWideNarrow size={14} />}
                  onChange={handleSortByChange}
                />
                {!isCustomSortActive && (
                  <button
                    className="sort-direction-btn"
                    onClick={() =>
                      setSortDirection((prev) =>
                        prev === "desc" ? "asc" : "desc",
                      )
                    }
                    title={
                      sortDirection === "desc"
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
                    {sortDirection === "desc" ? <ArrowDown size={15} /> : <ArrowUp size={15} />}
                  </button>
                )}
              </ResponsiveDisclosure>
            </div>
            <div className="toolbar-right">
              <button data-guide-add
                className="btn btn-primary icon-only"
                onClick={() => openCodexAddModal("tempLogin")}
                title={t("common.shared.addAccount", "添加账号")}
              >
                <Plus size={14} />
              </button>
              <AccountGuide platform="codex" active={props.active} ready={page.guideReady}
                accounts={accounts} currentId={overviewCurrentAccountId} items={props.filteredAccounts} pagination={pagination}
                open={props.showAddModal || props.batchImportOpen} close={props.closeCodexAddModal} busy={props.importing || props.addStatus === 'loading'} />
              <QuickActions variant="toolbar" scope="codex.toolbar">
                <button data-quick="refresh"
                  className="btn btn-secondary icon-only"
                  onClick={() => { void planOverview.reload(); handleRefreshAll(); }}
                  disabled={refreshingAll || planOverview.loading || overviewAccounts.length === 0}
                  title={t("common.shared.refreshAll", "刷新全部")}
                >
                  <RefreshCw
                    size={14}
                    className={refreshingAll ? "loading-spinner" : ""}
                  />
                </button>
                {!classic && hasOverviewToolbar && secondaryActions}
                {local && (
                  <button data-quick="usage"
                    type="button"
                    className="btn btn-secondary icon-only"
                    onClick={props.onOpenSessionUsage}
                    title={t("codex.sessionUsage.title")}
                    aria-label={t("codex.sessionUsage.title")}
                  >
                    <BarChart3 size={14} aria-hidden="true" />
                  </button>
                )}
                <button data-quick="privacy"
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
                <button data-quick="export"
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
                {!activeGroupId && (
                  <button data-quick="groups"
                    className={`btn btn-secondary icon-only ${groupFilter.length > 0 ? "btn-filter-active" : ""}`}
                    onClick={() => setShowCodexGroupModal(true)}
                    title={
                      groupFilter.length > 0
                        ? `${t("accounts.groups.manageTitle", "分组管理")} (${groupFilter.length})`
                        : t("accounts.groups.manageTitle", "分组管理")
                    }
                  >
                    <FolderOpen size={14} />
                  </button>
                )}
                <QuickSettingsPopover data-quick="settings" data-quick-label={t("nav.settings")} type="codex" />
                {!classic && hasOverviewToolbar && cleanErrors}
              </QuickActions>
            </div>
          </AccountOverviewToolbar>

          {hasOverviewToolbar && (
            <div className="codex-overview-selection-bar account-selection-toolbar has-middle codex-overview-account-toolbar">
              <div className="codex-overview-selection-left">
                <label className="codex-overview-select-all">
                  <input
                    type="checkbox"
                    aria-label={t('common.selectPage')}
                    checked={isAllPaginatedSelected}
                            disabled={!paginatedAccounts.some((account) => !isCodexChatgptPlanAccount(account))}
                    onChange={handleToggleSelectAllPaginated}
                  />
                  <span>{t("common.selectPage")}</span>
                </label>
                {selected.size > 0 && !isAllFilteredSelectionActive && (
                  <>
                    <span className="codex-overview-selected-count">
                      {t(
                        "codex.localAccess.customRoutingSelected",
                        "已选 {{count}}",
                      ).replace("{{count}}", String(selected.size))}
                    </span>
                    <button
                      type="button"
                      className="codex-overview-clear-selection-btn"
                      onClick={handleClearOverviewSelection}
                    >
                      {t("messages.clearSelection", "取消选择")}
                    </button>
                  </>
                )}
                {canSelectAllFilteredAccounts && (
                  <button
                    type="button"
                    className="codex-overview-select-filtered-btn"
                    onClick={handleSelectAllFilteredAccounts}
                  >
                    {t("messages.selectAllFilteredAccounts", {
                      count: filteredIds.length,
                      defaultValue: "选择全部符合条件 {{count}} 条",
                    })}
                  </button>
                )}
                {isAllFilteredSelectionActive && (
                  <>
                    <span className="codex-overview-selected-count">
                      {t("messages.selectedAllFilteredAccounts", {
                        count: filteredIds.length,
                        defaultValue: "已选择全部符合条件 {{count}} 条",
                      })}
                    </span>
                    <button
                      type="button"
                      className="codex-overview-clear-selection-btn"
                      onClick={handleClearOverviewSelection}
                    >
                      {t("messages.clearSelection", "取消选择")}
                    </button>
                  </>
                )}
              </div>

              <div className="account-selection-toolbar-middle">
                <PlatformGroupTabs
                  groups={codexGroups}
                  showUngrouped
                  activeGroupId={activeGroupId}
                  accounts={overviewAccounts}
                  onSelectGroup={(groupId) => {
                    if (groupId === null) {
                      handleLeaveGroup();
                    } else {
                      handleEnterGroup(groupId);
                    }
                  }}
                  onOpenManage={() => setShowCodexGroupModal(true)}
                  onReorderGroups={async (orderedGroupIds) => {
                    await reorderCodexGroups(orderedGroupIds);
                    await reloadCodexGroups();
                  }}
                />
              </div>

              <div className="codex-overview-selection-actions">
                {classic && secondaryActions}
                {classic && cleanErrors}
                {local && <CodexAuthorizationQueue accounts={accounts} selected={selected}
                  refresh={store.fetchAccounts} mask={maskAccountText} />}
                {selected.size > 0 && (
                  <>
                    <button
                      className="btn btn-secondary icon-only"
                      onClick={() => setGroupAssignmentIds(Array.from(selected))}
                      title={t("accounts.groups.assignment") + " (" + selected.size + ")"}
                      aria-label={t("accounts.groups.assignment") + " (" + selected.size + ")"}
                    >
                      <FolderPlus size={14} />
                    </button>
                    {activeGroup && (
                      <button
                        className="btn btn-secondary icon-only"
                        onClick={() => void handleRemoveFromGroup()}
                        title={t("accounts.groups.removeFromGroup")}
                        aria-label={t("accounts.groups.removeFromGroup")}
                      >
                        <LogOut size={14} />
                      </button>
                    )}
                    <button
                      className="btn btn-danger icon-only"
                      onClick={handleCodexBatchDelete}
                      title={`${t("common.delete", "删除")} (${selected.size})`}
                    >
                      <Trash2 size={14} />
                    </button>
                  </>
                )}
              </div>
            </div>
          )}

          {hasOverviewToolbar && !isAllFilteredSelectionActive && (
            <SelectionCompare rows={overviewAccounts} checked={selected} currentId={overviewCurrentAccountId}
              platform="codex" mask={maskAccountText} present={presentForComparison}
              renderSource={(account, current) => acpSource(account) && (
                <CodexSourceComparison account={account} mask={maskAccountText} current={current} />
              )} />
          )}
          {overviewLayoutMode !== 'grid' && serviceEntry}
          <AccountListError error={store.error} retry={store.fetchAccounts} />
          {batchDeleteJob && (
            <AccountRecycleJob
              batchDeleteJob={batchDeleteJob}
              batchDeleteBusy={batchDeleteBusy}
              handlePauseBatchDelete={handlePauseBatchDelete}
              handleResumeBatchDelete={handleResumeBatchDelete}
              handleRetryFailedBatchDelete={handleRetryFailedBatchDelete}
              handleClearBatchDelete={handleClearBatchDelete}
            />
          )}
          {batchImportSessionId &&
            !batchImportOpen &&
            !batchImportResult && (
              <div className="codex-batch-import-task">
                <div className="codex-batch-import-task__copy">
                  <strong>
                    {t(
                      "codex.batchImport.hiddenTask",
                      "Codex 批量导入进行中",
                    )}
                  </strong>
                  <span>
                    {batchImportBusy
                      ? t(
                          "codex.batchImport.taskRunning",
                          "进度 {{current}}/{{total}}",
                        )
                          .replace(
                            "{{current}}",
                            String(batchImportProgress?.current ?? 0),
                          )
                          .replace(
                            "{{total}}",
                            String(
                              batchImportProgress?.total ??
                                batchImportPreview?.total ??
                                0,
                            ),
                          )
                      : batchImportPreview
                        ? t(
                            "codex.batchImport.taskPreview",
                            "已解析 {{total}} 个账号，可继续导入",
                          ).replace(
                            "{{total}}",
                            String(batchImportPreview.total),
                          )
                        : t(
                            "codex.batchImport.preparing",
                            "正在准备导入任务...",
                          )}
                  </span>
                </div>
                <div className="codex-batch-import-task__actions">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setBatchImportOpen(true)}
                  >
                    <FileText size={14} />
                    <span>{t("codex.batchImport.reopen", "查看任务")}</span>
                  </button>
                  <button
                    className="btn btn-secondary"
                    onClick={handleDismissBatchImportTask}
                    title={
                      batchImportBusy
                        ? t(
                            "codex.batchImport.cancelAndDismiss",
                            "取消并丢弃任务",
                          )
                        : t("codex.batchImport.dismissTask", "丢弃任务")
                    }
                  >
                    <X size={14} />
                    <span>
                      {batchImportBusy
                        ? t("common.cancel", "取消")
                        : t("codex.batchImport.dismissTask", "丢弃")}
                    </span>
                  </button>
                </div>
              </div>
            )}
          {/* The shared dialogs below must still work when another page requested them. */}
          {!props.active ? null : !overviewAccounts.length || !filteredAccounts.length ? (
            <div className={serviceEntry && overviewLayoutMode === 'grid' ? 'codex-accounts-grid codex-grid-feedback' : undefined}>
              {overviewLayoutMode === 'grid' && serviceEntry}
              {loading && overviewAccounts.length === 0 ? (
                <div className="loading-container">
                  <RefreshCw size={24} className="loading-spinner" />
                  <p>{t("common.loading", "加载中...")}</p>
                </div>
              ) : store.error && overviewAccounts.length === 0 ? null : overviewAccounts.length === 0 ? (
                <div className="empty-state">
                  <Globe size={48} />
                  <h3>{t("common.shared.empty.title", "暂无账号")}</h3>
                  <p>
                    {t(
                      "codex.empty.description",
                      '点击"添加账号"开始管理您的 Codex 账号',
                    )}
                  </p>
                  <div
                    style={{
                      display: "flex",
                      flexWrap: "wrap",
                      gap: "12px",
                      justifyContent: "center",
                      marginTop: "16px",
                    }}
                  >
                    <button
                      className="btn btn-primary"
                      onClick={() => openCodexAddModal("tempLogin")}
                    >
                      <Plus size={16} />
                      {t("common.shared.addAccount", "添加账号")}
                    </button>
                    <EmptyGuide platform="codex" />
                    {recycleBinButton}
                    {local && (
                      <button
                        className="btn btn-secondary"
                        onClick={() => window.dispatchEvent(new CustomEvent("app-request-navigate", { detail: "manual" }))}
                      >
                        <BookOpen size={16} />
                        {t("manual.navTitle", "功能使用手册")}
                      </button>
                    )}
                  </div>
                </div>
              ) : (
                <div className="empty-state">
                  <h3>{t("common.shared.noMatch.title", "没有匹配的账号")}</h3>
                  {recycleBinButton}
                  <p>
                    {t("common.shared.noMatch.desc", "请尝试调整搜索或筛选条件")}
                  </p>
                  {hasActiveOverviewFilters && (
                    <button
                      type="button"
                      className="btn btn-secondary"
                      onClick={clearAllOverviewFilters}
                    >
                      {t("codex.filters.clearAll", "清除筛选")}
                    </button>
                  )}
                </div>
              )}
            </div>
          ) : (
            <>
              {groupByTag && tagLayout.visible.length > 0 && (
                <div className="tag-group-toolbar">
                  <button type="button" className="btn btn-secondary btn-sm" onClick={tagLayout.toggleAll}>
                    {t(tagLayout.allCollapsed ? "common.expandAll" : "common.collapseAll")}
                  </button>
                </div>
              )}
              {overviewLayoutMode === "compact" ? (
                <>
                  {groupByTag ? (
                    <div className="tag-group-list">
                      {tagLayout.visible.map(
                        ({ groupKey, items, totalCount }, index) => (
                          <div key={groupKey} className="tag-group-section">
                            {renderTagGroupHeader(groupKey, totalCount, index)}
                            {!tagLayout.isCollapsed(groupKey) && <div className="codex-compact-list">
                              {renderCompactRows(items, groupKey)}
                            </div>}
                          </div>
                        ),
                      )}
                    </div>
                  ) : (
                    <div className="codex-compact-list">
                      {renderCompactRows(paginatedAccounts)}
                    </div>
                  )}
                </>
              ) : overviewLayoutMode === "grid" ? (
                <div className="grid-view-container">
                  {!showOverviewSelectionBar &&
                    paginatedAccounts.length > 0 && (
                      <div
                        className="grid-view-header"
                        style={{ marginBottom: "12px", paddingLeft: "4px" }}
                      >
                        <label
                          style={{
                            display: "inline-flex",
                            alignItems: "center",
                            gap: "8px",
                            cursor: "pointer",
                            fontSize: "13px",
                            color: "var(--text-color)",
                          }}
                        >
                          <input
                            type="checkbox"
                            aria-label={t('common.selectPage')}
                            checked={isAllPaginatedSelected}
                            disabled={!paginatedAccounts.some((account) => !isCodexChatgptPlanAccount(account))}
                            onChange={handleToggleSelectAllPaginated}
                          />
                          {t("common.selectPage")}
                        </label>
                      </div>
                    )}
                  {groupByTag ? (
                    <>
                      {serviceEntry && <div className="codex-accounts-grid codex-service-group">
                        {serviceEntry}
                      </div>}
                      <div className="tag-group-list">
                        {tagLayout.visible.map(
                          ({ groupKey, items, totalCount }, index) => (
                            <div key={groupKey} className="tag-group-section">
                              {renderTagGroupHeader(groupKey, totalCount, index)}
                              {!tagLayout.isCollapsed(groupKey) && <div className="tag-group-grid codex-accounts-grid">
                                {renderGridCards(items, groupKey)}
                              </div>}
                            </div>
                          ),
                        )}
                      </div>
                    </>
                  ) : (
                    <div className="codex-accounts-grid">
                      {serviceEntry}
                      {renderGridCards(paginatedAccounts)}
                    </div>
                  )}
                </div>
              ) : groupByTag ? (
                <>
                  <div className="account-table-container grouped">
                    <table className="account-table codex-overview-table">
                      <caption>{t('common.scrollHorizontally')}</caption>
                      <thead>
                        <tr>
                          <th className="codex-col-select">
                            {showOverviewSelectionBar ? null : (
                              <input
                                type="checkbox"
                                aria-label={t('common.selectPage')}
                                checked={isAllPaginatedSelected}
                            disabled={!paginatedAccounts.some((account) => !isCodexChatgptPlanAccount(account))}
                                onChange={handleToggleSelectAllPaginated}
                              />
                            )}
                          </th>
                          <th className="codex-col-account">
                            {t("common.shared.columns.email", "账号")}
                          </th>
                          <th className="codex-col-plan">
                            {t("common.shared.columns.plan", "订阅")}
                          </th>
                          <th className="codex-col-subscription">
                            {t("codex.subscription.column", "订阅信息")}
                          </th>
                          <th>{t("accounts.columns.quota", "配额状态")}</th>
                          <th className="sticky-action-header table-action-header">
                            {t("common.shared.columns.actions", "操作")}
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {tagLayout.visible.map(
                          ({ groupKey, items, totalCount }, index) => (
                            <Fragment key={groupKey}>
                              <tr className="tag-group-row">
                                <td colSpan={6}>
                                  {renderTagGroupHeader(groupKey, totalCount, index)}
                                </td>
                              </tr>
                              {!tagLayout.isCollapsed(groupKey) && renderTableRows(items, groupKey)}
                            </Fragment>
                          ),
                        )}
                      </tbody>
                    </table>
                  </div>
                </>
              ) : (
                <>
                  <div className="account-table-container">
                    <table className="account-table codex-overview-table">
                      <caption>{t('common.scrollHorizontally')}</caption>
                      <thead>
                        <tr>
                          <th className="codex-col-select">
                            {showOverviewSelectionBar ? null : (
                              <input
                                type="checkbox"
                                aria-label={t('common.selectPage')}
                                checked={isAllPaginatedSelected}
                            disabled={!paginatedAccounts.some((account) => !isCodexChatgptPlanAccount(account))}
                                onChange={handleToggleSelectAllPaginated}
                              />
                            )}
                          </th>
                          <th className="codex-col-account">
                            {t("common.shared.columns.email", "账号")}
                          </th>
                          <th className="codex-col-plan">
                            {t("common.shared.columns.plan", "订阅")}
                          </th>
                          <th className="codex-col-subscription">
                            {t("codex.subscription.column", "订阅信息")}
                          </th>
                          <th>{t("accounts.columns.quota", "配额状态")}</th>
                          <th className="sticky-action-header table-action-header">
                            {t("common.shared.columns.actions", "操作")}
                          </th>
                        </tr>
                      </thead>
                      <tbody>
                        {renderGroupTableRows()}
                        {renderTableRows(paginatedAccounts)}
                      </tbody>
                    </table>
                  </div>
                </>
              )}
            </>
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

          {quickSwitchAccountId && createPortal(
            <div className="modal-overlay codex-account-dialog-overlay">
              <div
                ref={quickSwitchDialogRef} role="dialog" tabIndex={-1} aria-modal="true"
                aria-labelledby="codex-switch-provider-title"
                className="modal-content codex-add-modal codex-api-key-edit-modal codex-account-dialog"
                onClick={(e) => e.stopPropagation()}
              >
                <div className="modal-header">
                  <h2 id="codex-switch-provider-title">{t("codex.quickSwitch.title", "快速切换供应商")}</h2>
                  <button
                    className="modal-close"
                    onClick={closeQuickSwitchModal}
                    aria-label={t("common.close", "关闭")}
                    disabled={quickSwitchSubmitting}
                  >
                    <X />
                  </button>
                </div>
                <div className="modal-body">
                  <div className="add-section">
                    <p className="section-desc">
                      {t(
                        "codex.quickSwitch.desc",
                        "为当前 API Key 账号快速切换到已保存的供应商与 API Key。",
                      )}
                    </p>
                    {quickSwitchAccount && (
                      <div className="section-desc">
                        {t("codex.quickSwitch.currentAccount", {
                          defaultValue: "当前账号：{{name}}",
                          name: maskAccountText(
                            resolvePresentation(quickSwitchAccount).displayName,
                          ),
                        })}
                      </div>
                    )}
                    <div className="oauth-link">
                      <label>
                        {t(
                          "codex.modelProviders.selectSavedProvider",
                          "已保存供应商",
                        )}
                      </label>
                      {managedProvidersLoading ? (
                        <div className="section-desc">
                          {t("common.loading", "加载中...")}
                        </div>
                      ) : managedProviders.length === 0 ? (
                        <div className="add-status error">
                          <CircleAlert size={16} />
                          <span>
                            {t(
                              "codex.quickSwitch.noProviders",
                              "暂无已保存供应商，请先在“模型供应商”中添加。",
                            )}
                          </span>
                        </div>
                      ) : (
                        <>
                          <div className="search-box codex-saved-provider-search">
                            <Search size={16} className="search-icon" aria-hidden="true" />
                            <input
                              type="search"
                              value={quickSwitchProviderSearch}
                              onChange={(event) => setQuickSwitchProviderSearch(event.target.value)}
                              placeholder={t("codex.modelProviders.searchSavedProviders")}
                              aria-label={t("codex.modelProviders.searchSavedProviders")}
                              disabled={quickSwitchSubmitting}
                            />
                          </div>
                          {visibleQuickSwitchProviders.length > 0 ? (
                            <div className="api-provider-chip-list">
                              {visibleQuickSwitchProviders.map((provider) => (
                                <button
                                  key={provider.id}
                                  className={`api-provider-chip ${quickSwitchProviderId === provider.id ? "active" : ""}`}
                                  onClick={() => handleSelectQuickSwitchProvider(provider.id)}
                                  type="button"
                                  disabled={quickSwitchSubmitting}
                                >
                                  <span>{provider.name}</span>
                                </button>
                              ))}
                            </div>
                          ) : (
                            <div className="section-desc" role="status">
                              {t("codex.modelProviders.noMatchingSavedProviders")}
                            </div>
                          )}
                        </>
                      )}
                    </div>

                    {selectedQuickSwitchProvider &&
                      selectedQuickSwitchProvider.apiKeys.length > 0 && (
                        <div className="oauth-link">
                          <label>
                            {t(
                              "codex.modelProviders.selectSavedApiKey",
                              "已保存 API Key",
                            )}
                          </label>
                          <SingleSelectDropdown
                            className="codex-managed-api-key-select"
                            value={quickSwitchApiKeyId}
                            search={{
                              label: t("codex.modelProviders.existingApiKeysSearch"),
                              emptyLabel: t("common.shared.noMatch.desc"),
                            }}
                            options={selectedQuickSwitchProvider.apiKeys.map(
                              (item) => ({
                                value: item.id,
                                label: formatCodexManagedApiKeyOptionLabel(
                                  item,
                                  t(
                                    "codex.modelProviders.unnamedKey",
                                    "未命名 Key",
                                  ),
                                ),
                              }),
                            )}
                            onChange={handleSelectQuickSwitchApiKey}
                            disabled={quickSwitchSubmitting}
                            placeholder={t(
                              "codex.modelProviders.selectSavedApiKeyPlaceholder",
                              "选择 API Key",
                            )}
                            ariaLabel={t(
                              "codex.modelProviders.selectSavedApiKey",
                              "已保存 API Key",
                            )}
                          />
                          {selectedQuickSwitchProvider.apiKeys.length > 1 && (
                            <p className="api-provider-hint">
                              {t(
                                "codex.modelProviders.selectSavedApiKeyHint",
                                "该供应商有多个 API Key，可在此切换选择。",
                              )}
                            </p>
                          )}
                        </div>
                      )}

                    {selectedQuickSwitchProvider &&
                      selectedQuickSwitchProvider.apiKeys.length === 0 && (
                        <div className="add-status error">
                          <CircleAlert size={16} />
                          <span>
                            {t(
                              "codex.quickSwitch.providerHasNoKeys",
                              "该供应商没有可用 API Key，请先在模型供应商中添加。",
                            )}
                          </span>
                        </div>
                      )}

                    {quickSwitchError && (
                      <div className="add-status error">
                        <CircleAlert size={16} />
                        <span>{quickSwitchError}</span>
                      </div>
                    )}

                  </div>
                </div>
                    <div className="modal-footer api-key-edit-actions">
                      <button
                        className="btn btn-secondary"
                        onClick={() => {
                          setActiveTab("providers");
                          closeQuickSwitchModal();
                        }}
                        disabled={quickSwitchSubmitting}
                      >
                        {t("codex.quickSwitch.gotoProviders", "管理供应商")}
                      </button>
                      <button
                        className="btn btn-primary"
                        onClick={() => void handleSubmitQuickSwitch()}
                        disabled={
                          quickSwitchSubmitting ||
                          managedProvidersLoading ||
                          !selectedQuickSwitchProvider ||
                          !selectedQuickSwitchApiKey
                        }
                      >
                        {quickSwitchSubmitting
                          ? t("common.saving", "保存中...")
                          : t("codex.quickSwitch.apply", "立即切换")}
                      </button>
                    </div>
              </div>
            </div>,
            document.body,
          )}





          {showCustomSortModal && (
            <div className="modal-overlay">
              <DialogSurface onDismiss={() => setShowCustomSortModal(false)} aria-labelledby="codex-custom-sort-title"
                className="modal codex-custom-sort-modal"
                onClick={(event) => event.stopPropagation()}
              >
                <div className="modal-header">
                  <div>
                    <h2 id="codex-custom-sort-title">
                      {t("common.shared.sort.customModalTitle")}
                    </h2>
                    <p className="codex-custom-sort-modal-desc">
                      {t("common.shared.sort.customModalDesc")}
                    </p>
                  </div>
                  <button
                    className="modal-close"
                    onClick={() => setShowCustomSortModal(false)}
                    aria-label={t("common.close", "关闭")}
                  >
                    <X />
                  </button>
                </div>
                <div className="modal-body">
                  <div
                    className={`codex-custom-sort-list ${
                      draggedCustomSortAccountId ? "is-sorting" : ""
                    }`}
                    onMouseUp={stopCustomSortDragging}
                    onMouseLeave={stopCustomSortDragging}
                  >
                    {customSortAccounts.map((account, index) => {
                      const presentation = resolvePresentation(account);
                      const isCurrent = overviewCurrentAccountId === account.id;
                      const isChatCompletionsApiKey =
                        isCodexChatCompletionsApiKeyAccount(account);
                      const quotaItems =
                        isChatCompletionsApiKey ||
                        (isCodexApiKeyAccount(account) &&
                          !isCodexNewApiAccount(account))
                          ? []
                          : presentation.quotaItems
                              .filter((item) => item.key !== "code_review")
                              .slice(0, 2);
                      const rowClass = [
                        "codex-custom-sort-row",
                        draggedCustomSortAccountId === account.id
                          ? "is-dragging"
                          : "",
                        draggedCustomSortAccountId &&
                        draggedCustomSortAccountId !== account.id
                          ? "is-drop-candidate"
                          : "",
                        draggedCustomSortAccountId &&
                        draggedCustomSortAccountId !== account.id &&
                        customSortDropTargetId === account.id
                          ? "is-drop-target"
                          : "",
                      ]
                        .join(" ")
                        .trim();

                      return (
                        <div
                          key={account.id}
                          className={rowClass}
                          onMouseEnter={() =>
                            handleCustomSortDragMove(account.id)
                          }
                        >
                          <div className="codex-custom-sort-row-main">
                            <button
                              type="button"
                              className="codex-custom-sort-drag-handle"
                              onMouseDown={(event) =>
                                handleCustomSortDragStart(event, account.id)
                              }
                              title={t("common.shared.sort.dragToReorder")}
                              aria-label={t("common.shared.sort.dragToReorder")}
                            >
                              <GripVertical size={16} />
                            </button>
                            <span className="codex-custom-sort-index">
                              {index + 1}
                            </span>
                            <div className="codex-custom-sort-account">
                              <div className="codex-custom-sort-account-title">
                                <span
                                  title={maskAccountText(
                                    presentation.displayName,
                                  )}
                                >
                                  {maskAccountText(presentation.displayName)}
                                </span>
                                {isCurrent && (
                                  <span className="mini-tag current">
                                    {t("codex.current", "当前")}
                                  </span>
                                )}
                                <span
                                  className={`tier-badge ${presentation.planClass || "unknown"}`}
                                >
                                  {presentation.planLabel}
                                </span>
                              </div>
                              <div className="codex-custom-sort-quota-line">
                                {quotaItems.length > 0 ? (
                                  quotaItems.map((item) => (
                                    <span
                                      key={`${account.id}-${item.key}`}
                                      className="codex-custom-sort-quota"
                                      title={item.hintText}
                                    >
                                      <span>{item.label}</span>
                                      <strong className={item.quotaClass}>
                                        {item.valueText}
                                      </strong>
                                    </span>
                                  ))
                                ) : isChatCompletionsApiKey ? null : (
                                  <span className="codex-custom-sort-quota-empty">
                                    {t(
                                      "common.shared.quota.noData",
                                      "暂无配额数据",
                                    )}
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>
                          <div className="codex-custom-sort-row-actions">
                            <button
                              type="button"
                              className="folder-icon-btn"
                              onClick={() =>
                                moveCustomSortAccount(account.id, "up")
                              }
                              disabled={index === 0}
                              title={t("common.shared.sort.moveUp")}
                              aria-label={t("common.shared.sort.moveUp")}
                            >
                              <ArrowUp size={14} />
                            </button>
                            <button
                              type="button"
                              className="folder-icon-btn"
                              onClick={() =>
                                moveCustomSortAccount(account.id, "down")
                              }
                              disabled={index === customSortAccounts.length - 1}
                              title={t("common.shared.sort.moveDown")}
                              aria-label={t("common.shared.sort.moveDown")}
                            >
                              <ArrowDown size={14} />
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={resetCustomSortOrder}
                  >
                    <RotateCw size={14} />
                    {t("common.shared.sort.customReset")}
                  </button>
                  <button
                    className="btn btn-primary"
                    onClick={() => setShowCustomSortModal(false)}
                  >
                    {t("common.confirm", "确认")}
                  </button>
                </div>
              </DialogSurface>
            </div>
          )}

          <ExportJsonModal
            isOpen={showExportModal}
            batch={exportBatch}
            title={`${t("common.shared.export.title", "导出")} JSON`}
            jsonContent={formattedExportJsonContent}
            customContent={formattedExportModalCustomContent}
            errorMessage={exportModalError}
            errorScrollKey={exportModalErrorScrollKey}
            hidden={exportJsonHidden}
            copied={formattedExportJsonCopied}
            saving={formattedSavingExportJson}
            savedPath={formattedExportSavedPath}
            canOpenSavedDirectory={canOpenFormattedExportSavedDirectory}
            pathCopied={formattedExportPathCopied}
            toolbarContent={
              <>
                <span className="export-json-toolbar-label">
                  {t("codex.exportFormat.label", "导出格式")}
                </span>
                <div className="export-json-toolbar-dropdown">
                  <SingleSelectFilterDropdown
                    value={exportFormat}
                    options={exportFormatOptions}
                    ariaLabel={t("codex.exportFormat.label", "导出格式")}
                    onChange={(value) => {
                      if (value === "cpa" && exportHasAgentIdentity) {
                        reportExportModalError(
                          t(
                            "codex.exportFormat.agentIdentityCpaUnsupported",
                            "Agent Identity 账号不支持 cpa 格式，请使用 Cockpit Tools 或 sub2api 格式导出。",
                          ),
                        );
                        return;
                      }
                      setExportFormat(value as CodexExportFormat);
                    }}
                  />
                </div>
                {exportHasAgentIdentity ? (
                  <div className="export-json-sensitive-notice">
                    <Info size={14} />
                    <span>
                      {t(
                        "codex.exportFormat.agentIdentityPrivateKeyNotice",
                        "导出内容包含 Agent Identity 私钥，可用于在其他设备恢复账号。请像密码一样妥善保管。",
                      )}
                    </span>
                  </div>
                ) : null}
                {exportCanIncludeSensitiveNotes ? (
                  <label
                    className="export-json-sensitive-toggle"
                    title={t(
                      "codex.accountNote.exportSensitiveToggleHint",
                      "控制导出 JSON 是否包含 2FA 秘钥、密码和手机号。",
                    )}
                  >
                    <input
                      type="checkbox"
                      checked={includeExportSensitiveNotes}
                      onChange={(event) =>
                        setIncludeExportSensitiveNotes(event.target.checked)
                      }
                    />
                    <span className="export-json-sensitive-switch" />
                    <span>
                      {includeExportSensitiveNotes
                        ? t(
                            "codex.accountNote.exportSensitiveIncluded",
                            "包含敏感备注",
                          )
                        : t(
                            "codex.accountNote.exportSensitiveExcluded",
                            "已排除敏感备注",
                          )}
                    </span>
                    <Info size={14} />
                  </label>
                ) : null}
                {exportCanIncludeSensitiveNotes &&
                includeExportSensitiveNotes ? (
                  <div className="export-json-sensitive-notice">
                    <Info size={14} />
                    <span>
                      {t(
                        "codex.accountNote.exportSensitiveNotice",
                        "导出内容包含 2FA 秘钥、密码或手机号，请只保存到可信位置。",
                      )}
                    </span>
                  </div>
                ) : null}
              </>
            }
            onClose={handleCloseExportModal}
            onToggleHidden={handleToggleExportJsonHidden}
            onCopyJson={copyFormattedExportJson}
            onSaveJson={saveFormattedExportJson}
            onOpenSavedDirectory={openFormattedExportSavedDirectory}
            onCopySavedPath={copyFormattedExportSavedPath}
          />

          {local && showLocalAccessQuotaStatsModal && (
            <div className="modal-overlay codex-local-access-stats-overlay">
              <DialogFrame className="modal codex-local-access-stats-modal"
                title={t("codex.localAccess.quotaPool.modalTitle", "API 服务额度池")}
                onClose={() => setShowLocalAccessQuotaStatsModal(false)}>
                <div className="modal-body">
                  {localAccessQuotaPoolSummary.visiblePlans.length === 0 && !localAccessQuotaPoolSummary.platforms.length ? (
                    <div className="codex-local-access-stats-empty">
                      {t("codex.localAccess.quotaPool.empty", "暂无额度统计")}
                    </div>
                  ) : (
                    <div className="codex-local-access-stats-list">
                      {localAccessQuotaPoolSummary.platforms.map(pool => (
                        <CodexAcpPoolQuota key={pool.platform} pool={pool} />
                      ))}
                      {localAccessQuotaPoolSummary.visiblePlans.map((item) => (
                        <div
                          key={item.key}
                          className="codex-local-access-stats-row"
                        >
                          <div className="codex-local-access-stats-plan">
                            <strong>
                              {formatCodexQuotaPoolPlanLabel(item, t('chatgptPlan.officialFlow.badge'), { pending: t('chatgptPlan.officialFlow.bindingChecking'), invalid: t('chatgptPlan.officialFlow.bindingInvalid') })} ({item.count})
                            </strong>
                          </div>
                          <div className="codex-local-access-stats-values">
                            {item.windows.map((window) => (
                              <span key={window.key}>
                                <b>
                                  {formatCodexQuotaPoolWindowLabel(
                                    window.label,
                                    localAccessQuotaPoolLabels.weekly,
                                  )}
                                </b>
                                <strong>
                                  {formatCodexQuotaPoolPercent(
                                    window.percentage,
                                  )}
                                </strong>
                              </span>
                            ))}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-primary"
                    onClick={() => setShowLocalAccessQuotaStatsModal(false)}
                  >
                    {t("common.confirm", "确认")}
                  </button>
                </div>
              </DialogFrame>
            </div>
          )}

          {local && showLocalAccessHideConfirm && (
            <div className="modal-overlay codex-local-access-hide-confirm-overlay">
              <DialogFrame className="modal codex-local-access-hide-confirm-modal"
                title={t("codex.localAccess.hideEntryAction", "关闭 API 服务入口")}
                onClose={() => { setHideEntryError(null); setShowLocalAccessHideConfirm(false); }} closeDisabled={localAccessHideSubmitting}>
                <div className="modal-body">
                  <p className="codex-local-access-hide-confirm-desc">
                    {t(
                      "codex.localAccess.hideEntryConfirm",
                      "关闭后会同时隐藏总览中的 API 服务入口，并停用当前 API 服务。你仍可在 Codex 设置或快捷设置中重新打开。",
                    )}
                  </p>
                  <div className="codex-local-access-hide-confirm-points">
                    <div className="codex-local-access-hide-confirm-point">
                      <span className="codex-local-access-hide-confirm-dot" />
                      <span>
                        {t(
                          "codex.localAccess.hideEntryEffectHide",
                          "隐藏总览中的 API 服务入口",
                        )}
                      </span>
                    </div>
                    <div className="codex-local-access-hide-confirm-point">
                      <span className="codex-local-access-hide-confirm-dot" />
                      <span>
                        {t(
                          "codex.localAccess.hideEntryEffectDisable",
                          "停用当前 API 服务",
                        )}
                      </span>
                    </div>
                    <div className="codex-local-access-hide-confirm-point">
                      <span className="codex-local-access-hide-confirm-dot" />
                      <span>
                        {t(
                          "codex.localAccess.hideEntryEffectRestore",
                          "可在 Codex 设置或快捷设置中重新开启",
                        )}
                      </span>
                    </div>
                  </div>
                  <ModalErrorMessage message={hideEntryError} scrollKey={hideEntryErrorScrollKey} />
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => {
                      setHideEntryError(null);
                      setShowLocalAccessHideConfirm(false);
                    }}
                    disabled={localAccessHideSubmitting}
                  >
                    {props.localAccessEntryVisible ? t("common.cancel") : t("common.close")}
                  </button>
                  {props.localAccessEntryVisible && <button
                    className="btn btn-danger"
                    onClick={() => void confirmHideLocalAccessEntry(setHideEntryError)}
                    disabled={localAccessHideSubmitting}
                  >
                    {localAccessHideSubmitting
                      ? t("common.processing", "处理中...")
                      : t("common.confirm", "确认")}
                  </button>}
                </div>
              </DialogFrame>
            </div>
          )}

          {pendingWebSessionImport && (
            <div className="modal-overlay codex-local-access-hide-confirm-overlay codex-local-access-risk-notice-overlay">
              <DialogSurface onDismiss={() => setPendingWebSessionImport(null)} aria-labelledby="codex-import-notice-title"
                className="modal codex-local-access-hide-confirm-modal codex-local-access-risk-notice-modal"
                onClick={(event) => event.stopPropagation()}
              >
                <div className="modal-header">
                  <h2 id="codex-import-notice-title">
                    <CircleAlert size={18} />
                    {t(
                      "codex.webSessionImport.noticeTitle",
                      "Web Session 导入须知",
                    )}
                  </h2>
                  <button
                    className="modal-close"
                    onClick={() => setPendingWebSessionImport(null)}
                    aria-label={t("common.close", "关闭")}
                  >
                    <X />
                  </button>
                </div>
                <div className="modal-body">
                  <p className="codex-local-access-hide-confirm-desc">
                    {t(
                      "codex.webSessionImport.noticeMessage",
                      "检测到 {{count}} 个 Web Session 账号。此格式不支持实际使用，仅支持查看额度。",
                      { count: pendingWebSessionImport.accountLabels.length },
                    )}
                  </p>
                  <div className="codex-local-access-hide-confirm-points codex-local-access-risk-notice-points">
                    {pendingWebSessionImport.accountLabels.map(
                      (accountLabel, index) => (
                        <div
                          className="codex-local-access-hide-confirm-point"
                          key={`${accountLabel}-${index}`}
                        >
                          <span className="codex-local-access-hide-confirm-dot" />
                          <span>{maskAccountText(accountLabel)}</span>
                        </div>
                      ),
                    )}
                  </div>
                  <div className="codex-local-access-hide-confirm-points codex-local-access-risk-notice-points">
                    <div className="codex-local-access-hide-confirm-point">
                      <span className="codex-local-access-hide-confirm-dot" />
                      <span>
                        {t(
                          "codex.webSessionImport.noticeQuotaOnly",
                          "仅支持查看额度，不能启动官方客户端或 CLI，也不能切号。",
                        )}
                      </span>
                    </div>
                    <div className="codex-local-access-hide-confirm-point">
                      <span className="codex-local-access-hide-confirm-dot" />
                      <span>
                        {t(
                          "codex.webSessionImport.noticeNoApi",
                          "不能加入 Codex API 服务账号池，也不能作为 OAuth 绑定账号。",
                        )}
                      </span>
                    </div>
                  </div>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setPendingWebSessionImport(null)}
                  >
                    {t("common.cancel", "取消")}
                  </button>
                  <button
                    className="btn btn-primary"
                    onClick={() => {
                      const pending = pendingWebSessionImport;
                      setPendingWebSessionImport(null);
                      void performTokenImport(pending.content);
                    }}
                  >
                    {t(
                      "codex.webSessionImport.noticeConfirm",
                      "已知晓，继续导入",
                    )}
                  </button>
                </div>
              </DialogSurface>
            </div>
          )}

          {resetCreditConfirmAccount && (
            <div className="modal-overlay codex-reset-credit-confirm-overlay">
              <div
                ref={resetCreditDialogRef}
                tabIndex={-1}
                role="dialog"
                aria-modal="true"
                aria-label={t('codex.quota.resetCreditDialogTitle')}
                className="modal codex-reset-credit-confirm-modal"
                onClick={(event) => event.stopPropagation()}
              >
                <div className="codex-reset-credit-confirm-visual">
                  <button
                    type="button"
                    className="modal-close codex-reset-credit-confirm-close"
                    onClick={closeResetCreditConfirmModal}
                    aria-label={t("common.close", "关闭")}
                    disabled={isResetCreditConfirmSubmitting}
                  >
                    <X />
                  </button>
                  <div className="codex-reset-credit-confirm-icon">
                    <Terminal size={30} />
                    <RotateCw
                      size={18}
                      className="codex-reset-credit-confirm-icon-badge"
                    />
                  </div>
                </div>
                <div className="modal-body codex-reset-credit-confirm-body">
                  <h2>
                    {t(
                      "codex.quota.resetCreditDialogTitle",
                      "要重置你的使用量吗？",
                    )}
                  </h2>
                  {resetCreditConfirmAvailableCount != null && (
                    <p>{t("codex.quota.resetCreditDialogDesc", { count: resetCreditConfirmAvailableCount })}</p>
                  )}
                  <div className="codex-reset-credit-confirm-account">
                    <span>{t("common.shared.columns.email", "账号")}</span>
                    <strong title={maskAccountText(resolvePresentation(resetCreditConfirmAccount).displayName)}>
                      {maskAccountText(
                        resolvePresentation(resetCreditConfirmAccount)
                          .displayName,
                      )}
                    </strong>
                  </div>
                  {resetCreditConfirmLoading ? (
                    <div
                      className="codex-reset-credit-loading-section"
                      role="status"
                      aria-live="polite"
                    >
                      <div className="codex-reset-credit-loading-label">
                        {t("codex.quota.resetCreditChooseCard")}
                      </div>
                      <div className="codex-reset-credit-loading-card">
                        <span className="codex-reset-credit-loading-icon" aria-hidden="true">
                          <RefreshCw size={14} className="loading-spinner" />
                        </span>
                        <div className="codex-reset-credit-loading-copy">
                          <strong>{t("common.loading", "加载中...")}</strong>
                          <span className="codex-reset-credit-skeleton-bar is-wide" aria-hidden="true" />
                        </div>
                      </div>
                    </div>
                  ) : resetCreditConfirmSnapshot ? (
                    <CodexResetCreditPicker
                      confirmation={resetCreditConfirmSnapshot}
                      selectedId={resetCreditConfirmSelectedId}
                      disabled={isResetCreditConfirmSubmitting || resetCreditConfirmActionLocked}
                      formatTime={formatResetCreditAbsoluteTime}
                      onSelect={changeResetCreditConfirmSelection}
                    />
                  ) : (
                    <button type="button" className="btn btn-secondary" onClick={retryResetCreditConfirmLoad}>
                      {t("common.retry")}
                    </button>
                  )}
                  <ModalErrorMessage
                    message={resetCreditConfirmError}
                    scrollKey={resetCreditConfirmErrorScrollKey}
                    position="bottom"
                  />
                  <CodexResetHistory key={resetCreditConfirmAccount.id} accountId={resetCreditConfirmAccount.id}>
                    {resetCreditConfirmLoading ? (
                      <div className="codex-reset-credit-details-skeleton" aria-hidden="true">
                        <div className="codex-reset-credit-confirm-details-title">
                          {t("codex.quota.resetCreditDetailsTitle", "重置次数明细")}
                        </div>
                        <div className="codex-reset-credit-detail-skeleton-row">
                          <span className="codex-reset-credit-skeleton-pill" />
                          <span className="codex-reset-credit-skeleton-bar" />
                          <span className="codex-reset-credit-skeleton-bar is-short" />
                        </div>
                      </div>
                    ) : (
                      <>
                        {resetCreditConfirmSnapshot?.snapshot && (
                          <div className="codex-reset-credit-confirm-details-title">
                            {t("codex.quota.resetCreditDetailsTitle", "重置次数明细")}
                          </div>
                        )}
                        {resetCreditConfirmSnapshot?.snapshot?.credits.map((credit, index) => (
                          <div
                            className="codex-reset-credit-confirm-detail"
                            key={
                              credit.id || `${credit.status || "credit"}-${index}`
                            }
                          >
                            <span
                              className={`codex-reset-credit-confirm-detail-status ${getResetCreditStatusTone(credit)}`}
                            >
                              {getResetCreditStatusLabel(credit)}
                            </span>
                            <span>
                              {t("codex.quota.resetCreditGrantedAt", "发放")}：
                              <strong>
                                {formatResetCreditAbsoluteTime(credit.granted_at)}
                              </strong>
                            </span>
                            <span>
                              {t("codex.quota.resetCreditExpiresAt", "到期")}：
                              <strong>
                                {formatResetCreditTime(credit.expires_at)}
                              </strong>
                            </span>
                          </div>
                        ))}
                        {resetCreditConfirmSnapshot?.snapshot?.credits.length === 0 && (
                          <div className="codex-reset-credit-confirm-empty">
                            {t("codex.quota.resetCreditNoRecords", "暂无重置记录")}
                          </div>
                        )}
                      </>
                    )}
                  </CodexResetHistory>
                </div>
                <div className="modal-footer codex-reset-credit-confirm-footer">
                  {resetCreditConfirmSnapshot && (
                    <CodexResetCreditTarget
                      confirmation={resetCreditConfirmSnapshot}
                      selectedId={resetCreditConfirmSelectedId}
                      formatTime={formatResetCreditAbsoluteTime}
                    />
                  )}
                  <button
                    type="button"
                    className="btn btn-secondary"
                    onClick={closeResetCreditConfirmModal}
                    disabled={isResetCreditConfirmSubmitting}
                  >
                    {t("common.cancel", "取消")}
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary codex-reset-credit-confirm-action"
                    onClick={() => void handleConfirmConsumeResetCredit()}
                    disabled={
                      isResetCreditConfirmSubmitting ||
                      resetCreditConfirmLoading ||
                      resetCreditConfirmActionLocked ||
                      !resetCreditConfirmSelectedId
                    }
                  >
                    {isResetCreditConfirmSubmitting ? (
                      <>
                        <RefreshCw size={14} className="loading-spinner" />
                        {t("common.processing", "处理中...")}
                      </>
                    ) : (
                      t("codex.quota.resetCreditConfirmUse")
                    )}
                  </button>
                </div>
              </div>
            </div>
          )}

          {deleteConfirm && (
            <div className="modal-overlay">
              <DialogFrame className="modal"
                title={t("common.recycleBin.move")}
                onClose={() => setDeleteConfirm(null)} closeDisabled={batchDeleteBusy}>
                <div className="modal-body">
                  <ModalErrorMessage
                    message={batchDeleteModalError || deleteConfirmError}
                    scrollKey={deleteConfirmErrorScrollKey}
                  />
                  <p>{t("common.recycleBin.confirmMove", { count: deleteConfirm.ids.length })}</p>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setDeleteConfirm(null)}
                    disabled={batchDeleteBusy}
                  >
                    {t("common.cancel")}
                  </button>
                  <button
                    className="btn btn-danger"
                    onClick={confirmCodexDelete}
                    disabled={batchDeleteBusy}
                  >
                    {batchDeleteBusy
                      ? t("common.processing", "处理中...")
                      : t("common.recycleBin.move")}
                  </button>
                </div>
              </DialogFrame>
            </div>
          )}

          {tagDeleteConfirm && (
            <div className="modal-overlay">
              <DialogFrame className="modal"
                title={t("common.confirm")}
                onClose={() => setTagDeleteConfirm(null)} closeDisabled={deletingTag}>
                <div className="modal-body">
                  <ModalErrorMessage
                    message={tagDeleteConfirmError}
                    scrollKey={tagDeleteConfirmErrorScrollKey}
                  />
                  <p>
                    {t(
                      "accounts.confirmDeleteTag",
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
                    {t("common.cancel")}
                  </button>
                  <button
                    className="btn btn-danger"
                    onClick={confirmDeleteTag}
                    disabled={deletingTag}
                  >
                    {deletingTag
                      ? t("common.processing", "处理中...")
                      : t("common.confirm")}
                  </button>
                </div>
              </DialogFrame>
            </div>
          )}

          {groupDeleteConfirm && (
            <div className="modal-overlay">
              <DialogFrame className="modal"
                title={t("accounts.groups.deleteTitle")}
                onClose={() => { setGroupDeleteConfirm(null); setGroupDeleteError(null); }} closeDisabled={deletingGroup}>
                <div className="modal-body">
                  <ModalErrorMessage
                    message={groupDeleteError}
                    scrollKey={groupDeleteErrorScrollKey}
                  />
                  <p>
                    {t("accounts.groups.deleteConfirm", {
                      name: groupDeleteConfirm.name,
                    })}
                  </p>
                </div>
                <div className="modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => {
                      setGroupDeleteConfirm(null);
                      setGroupDeleteError(null);
                    }}
                    disabled={deletingGroup}
                  >
                    {t("common.cancel")}
                  </button>
                  <button
                    className="btn btn-danger"
                    onClick={() => void confirmDeleteGroup()}
                    disabled={deletingGroup}
                  >
                    {t("common.delete")}
                  </button>
                </div>
              </DialogFrame>
            </div>
          )}

          <TagEditModal
            isOpen={!!showTagModal}
            resetKey={showTagModal}
            initialTags={
              accounts.find((a) => a.id === showTagModal)?.tags || []
            }
            availableTags={availableTags}
            onClose={() => setShowTagModal(null)}
            onSave={handleSaveTags}
          />

          {noteOpen &&
            createPortal(
              <div className="modal-overlay">
                <div
                  {...noteDialog} aria-labelledby="codex-note-title" className="modal codex-profile-note-modal"
                  onClick={(event) => event.stopPropagation()}
                >
                  <div className="modal-header">
                    <h2 id="codex-note-title">{t("codex.accountNote.title", "账号备注")}</h2>
                    <button
                      className="modal-close"
                      onClick={closeAccountNoteModal}
                      aria-label={t("common.close", "关闭")}
                      disabled={activeAccountNoteSaving}
                    >
                      <X />
                    </button>
                  </div>
                  <div className="modal-body account-note-editor">
                    <ModalErrorMessage
                      message={accountNoteError}
                      scrollKey={accountNoteErrorScrollKey}
                    />
                    {accountNoteReadStatus === 'loading' && <p role="status">{t('common.loading')}</p>}
                    {accountNoteReadStatus === 'ready' && <>
                    <p className="codex-account-note-desc">
                      {t("codex.accountNote.desc", {
                        account: maskAccountText(activeAccountNoteDisplayName),
                        defaultValue:
                          "给 {{account}} 填写密码、2FA、邮件地址、手机号和其他备注。",
                      })}
                    </p>
                    {activeAccountNoteMode === "account" && (
                      <label className="codex-account-note-field">
                        <span>{t("codex.accountAlias.name")}</span>
                        <input className="codex-account-note-input" type="text" maxLength={48}
                          value={activeAccountNoteForm.alias}
                          placeholder={t("codex.accountAlias.placeholder")}
                          onChange={event => updateActiveAccountNoteForm({ alias: event.target.value })}
                          disabled={activeAccountNoteSaving} />
                      </label>
                    )}
                    <div className={`codex-account-note-field${activeAccountNoteMode === "account" ? "" : " account-note-wide"}`}>
                      <span>{t("common.shared.columns.email", "邮箱")}</span>
                      {activeAccountNoteMode === "pendingOAuth" ? (
                        <>
                          <div className="codex-account-note-input-row">
                            <input
                              className={`codex-account-note-input ${
                                pendingOAuthFieldErrors.email ? "has-error" : ""
                              }`}
                              type="email"
                              value={pendingOAuthEmailInput}
                              onChange={(event) => {
                                handlePendingOAuthEmailInputChange(
                                  event.target.value,
                                );
                              }}
                              placeholder={t(
                                "codex.pendingAuth.emailPlaceholder",
                                "输入 OpenAI 账号邮箱",
                              )}
                              disabled={activeAccountNoteSaving}
                              autoFocus
                            />
                            <button
                              type="button"
                              className="codex-account-note-icon-btn"
                              onClick={() =>
                                void copyAccountNoteValue(
                                  "modal:email",
                                  activeAccountNoteEmail,
                                )
                              }
                              disabled={
                                activeAccountNoteSaving ||
                                !activeAccountNoteEmail
                              }
                              aria-label={t("common.copy", "复制")}
                              title={t("common.copy", "复制")}
                            >
                              {accountNoteCopiedKey === "modal:email" ? (
                                <Check size={14} />
                              ) : (
                                <Copy size={14} />
                              )}
                            </button>
                          </div>
                          {pendingOAuthFieldErrors.email ? (
                            <span className="codex-account-note-field-error">
                              {pendingOAuthFieldErrors.email}
                            </span>
                          ) : null}
                        </>
                      ) : (
                        <div className="codex-account-note-readonly-row">
                          <span
                            className={`codex-account-note-readonly-value ${
                              activeAccountNoteEmail ? "" : "is-empty"
                            }`}
                            title={activeAccountNoteEmail}
                          >
                            {activeAccountNoteEmail || "-"}
                          </span>
                          <button
                            type="button"
                            className="codex-account-note-icon-btn"
                            onClick={() =>
                              void copyAccountNoteValue(
                                "modal:email",
                                activeAccountNoteEmail,
                              )
                            }
                            disabled={
                              activeAccountNoteSaving || !activeAccountNoteEmail
                            }
                            aria-label={t("common.copy", "复制")}
                            title={t("common.copy", "复制")}
                          >
                            {accountNoteCopiedKey === "modal:email" ? (
                              <Check size={14} />
                            ) : (
                              <Copy size={14} />
                            )}
                          </button>
                        </div>
                      )}
                    </div>
                    {props.reauthorizeAccountNoteEmail && !props.showAddModal && (
                      <div className="account-note-reauthorize">
                        <small className="codex-account-note-field-hint">
                          {t("codex.accountNote.refreshEmailHint")}
                        </small>
                        <div>
                          <button
                            type="button"
                            className="btn btn-secondary"
                            onClick={props.reauthorizeAccountNoteEmail}
                            disabled={activeAccountNoteSaving}
                          >
                            {t("common.reauthorize")}
                          </button>
                        </div>
                      </div>
                    )}
                    <label className="codex-account-note-field account-note-wide">
                      <span>
                        {t("codex.accountNote.otherNoteLabel", "其他备注")}
                      </span>
                      <textarea
                        className="codex-account-note-textarea"
                        value={activeAccountNoteForm.note}
                        onChange={(event) => {
                          updateActiveAccountNoteForm({
                            note: event.target.value,
                          });
                        }}
                        placeholder={t(
                          "codex.accountNote.placeholder",
                          "其他交付备注、辅助邮箱或账号说明",
                        )}
                        disabled={activeAccountNoteSaving}
                        rows={2}
                      />
                    </label>
                    {activeAccountUsesPersonalAccessToken ? (
                      <label className="codex-account-note-field account-note-wide">
                        <span>
                          {t(
                            "codex.accountNote.workspaceIdLabel",
                            "ChatGPT Workspace ID",
                          )}
                        </span>
                        <div className="codex-account-note-input-row">
                          <input
                            className="codex-account-note-input"
                            type="text"
                            value={activeAccountNoteForm.chatgptAccountId}
                            onChange={(event) => {
                              updateActiveAccountNoteForm({
                                chatgptAccountId: event.target.value,
                              });
                            }}
                            placeholder={t(
                              "codex.accountNote.workspaceIdPlaceholder",
                              "输入 Team / Workspace UUID",
                            )}
                            autoComplete="off"
                            spellCheck={false}
                            disabled={activeAccountNoteSaving}
                          />
                          <button
                            type="button"
                            className="codex-account-note-icon-btn"
                            onClick={() =>
                              void copyAccountNoteValue(
                                "modal:chatgptAccountId",
                                activeAccountNoteForm.chatgptAccountId,
                              )
                            }
                            disabled={
                              activeAccountNoteSaving ||
                              !activeAccountNoteForm.chatgptAccountId.trim()
                            }
                            aria-label={t("common.copy", "复制")}
                            title={t("common.copy", "复制")}
                          >
                            {accountNoteCopiedKey ===
                            "modal:chatgptAccountId" ? (
                              <Check size={14} />
                            ) : (
                              <Copy size={14} />
                            )}
                          </button>
                        </div>
                        <small className="codex-account-note-field-hint">
                          {t(
                            "codex.accountNote.workspaceIdHint",
                            "仅用于 at-* 个人访问令牌；API 服务会将其作为 ChatGPT-Account-Id 发送。",
                          )}
                        </small>
                      </label>
                    ) : null}
                    <label className="codex-account-note-field">
                      <span>
                        {t("codex.accountNote.passwordLabel", "账号密码")}
                      </span>
                      <div className="codex-account-note-input-row">
                        <input
                          className="codex-account-note-input"
                          type={
                            accountNotePasswordVisible ? "text" : "password"
                          }
                          value={activeAccountNoteForm.accountPassword}
                          onChange={(event) => {
                            updateActiveAccountNoteForm({
                              accountPassword: event.target.value,
                            });
                          }}
                          placeholder={t(
                            "codex.accountNote.passwordPlaceholder",
                            "登录密码或临时密码",
                          )}
                          disabled={activeAccountNoteSaving}
                          autoFocus={activeAccountNoteMode !== "pendingOAuth"}
                        />
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            setAccountNotePasswordVisible((prev) => !prev)
                          }
                          disabled={activeAccountNoteSaving}
                          aria-label={
                            accountNotePasswordVisible
                              ? t("codex.accountNote.hide", "隐藏")
                              : t("codex.accountNote.show", "显示")
                          }
                          title={
                            accountNotePasswordVisible
                              ? t("codex.accountNote.hide", "隐藏")
                              : t("codex.accountNote.show", "显示")
                          }
                        >
                          {accountNotePasswordVisible ? (
                            <EyeOff size={14} />
                          ) : (
                            <Eye size={14} />
                          )}
                        </button>
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            void copyAccountNoteValue(
                              "modal:password",
                              activeAccountNoteForm.accountPassword,
                            )
                          }
                          disabled={
                            activeAccountNoteSaving ||
                            !activeAccountNoteForm.accountPassword.trim()
                          }
                          aria-label={t("common.copy", "复制")}
                          title={t("common.copy", "复制")}
                        >
                          {accountNoteCopiedKey === "modal:password" ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                      </div>
                    </label>
                    <label className="codex-account-note-field">
                      <span>
                        {t(
                          "codex.accountNote.twoFactorSecretLabel",
                          "2FA 秘钥",
                        )}
                      </span>
                      <div className="codex-account-note-input-row">
                        <input
                          ref={noteMfaInputRef}
                          className={`codex-account-note-input ${
                            accountNoteFieldErrors.twoFactorSecret
                              ? "has-error"
                              : ""
                          }`}
                          type={accountNoteSecretVisible ? "text" : "password"}
                          value={activeAccountNoteForm.twoFactorSecret}
                          onChange={(event) => {
                            updateActiveAccountNoteForm({
                              twoFactorSecret: event.target.value,
                            });
                          }}
                          placeholder={t(
                            "codex.accountNote.twoFactorSecretPlaceholder",
                            "Base32 secret 或 otpauth:// 链接",
                          )}
                          disabled={activeAccountNoteSaving}
                        />
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() => {
                            refreshSavedMfaRecords();
                            setAccountNoteMfaPickerOpen((prev) => !prev);
                          }}
                          disabled={
                            activeAccountNoteSaving ||
                            savedMfaRecords.length === 0
                          }
                          aria-label={t(
                            "mfaQuick.selectLabel",
                            "选择 2FA 秘钥",
                          )}
                          title={t("mfaQuick.selectLabel", "选择 2FA 秘钥")}
                        >
                          <ChevronDown size={14} />
                        </button>
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            setAccountNoteSecretVisible((prev) => !prev)
                          }
                          disabled={activeAccountNoteSaving}
                          aria-label={
                            accountNoteSecretVisible
                              ? t("codex.accountNote.hide", "隐藏")
                              : t("codex.accountNote.show", "显示")
                          }
                          title={
                            accountNoteSecretVisible
                              ? t("codex.accountNote.hide", "隐藏")
                              : t("codex.accountNote.show", "显示")
                          }
                        >
                          {accountNoteSecretVisible ? (
                            <EyeOff size={14} />
                          ) : (
                            <Eye size={14} />
                          )}
                        </button>
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            void copyAccountNoteValue(
                              "modal:twoFactorSecret",
                              activeAccountNoteForm.twoFactorSecret,
                            )
                          }
                          disabled={
                            activeAccountNoteSaving ||
                            !activeAccountNoteForm.twoFactorSecret.trim()
                          }
                          aria-label={t("common.copy", "复制")}
                          title={t("common.copy", "复制")}
                        >
                          {accountNoteCopiedKey === "modal:twoFactorSecret" ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                      </div>
                      {accountNoteMfaPickerOpen &&
                      savedMfaRecords.length > 0 ? (
                        <div
                          className="codex-account-note-mfa-picker"
                          role="listbox"
                          aria-label={t(
                            "mfaQuick.selectLabel",
                            "选择 2FA 秘钥",
                          )}
                        >
                          {savedMfaRecords.map((record) => {
                            const title = formatMfaRecordOption(
                              record,
                              t("mfaQuick.unnamedSecret", "未命名秘钥"),
                            );
                            const remark = record.remark?.trim();
                            const isSelected =
                              record.secret.trim() ===
                              activeAccountNoteForm.twoFactorSecret.trim();
                            const token = getMfaOtpToken(record.secret);
                            return (
                              <button
                                key={record.id}
                                type="button"
                                className={`codex-account-note-mfa-option ${isSelected ? "is-selected" : ""}`}
                                onClick={() => {
                                  updateActiveAccountNoteForm({
                                    twoFactorSecret: record.secret,
                                  });
                                  setAccountNoteMfaPickerOpen(false);
                                }}
                              >
                                <span className="codex-account-note-mfa-option__main">
                                  <strong title={title}>{title}</strong>
                                  {remark ? (
                                    <em title={remark}>{remark}</em>
                                  ) : null}
                                </span>
                                <span className="codex-account-note-mfa-option__side">
                                  {isSelected ? <Check size={14} /> : null}
                                  {token ||
                                    formatMfaSecretPreview(record.secret)}
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      ) : null}
                      {accountNoteFieldErrors.twoFactorSecret ? (
                        <span className="codex-account-note-field-error">
                          {accountNoteFieldErrors.twoFactorSecret}
                        </span>
                      ) : activeAccountNoteForm.twoFactorSecret.trim() &&
                        activeAccountNoteOtpToken ? (
                        <div className="codex-account-note-otp-preview">
                          <span>
                            {t("codex.accountNote.currentOtp", "当前验证码")}
                          </span>
                          <strong>{activeAccountNoteOtpToken}</strong>
                          <button
                            type="button"
                            className="codex-account-note-icon-btn"
                            onClick={() =>
                              void copyAccountNoteValue(
                                "modal:otp",
                                getMfaOtpToken(activeAccountNoteForm.twoFactorSecret),
                              )
                            }
                            disabled={activeAccountNoteSaving}
                            aria-label={t("common.copy", "复制")}
                            title={t("common.copy", "复制")}
                          >
                            {accountNoteCopiedKey === "modal:otp" ? (
                              <Check size={14} />
                            ) : (
                              <Copy size={14} />
                            )}
                          </button>
                          <em>
                            {t("codex.accountNote.otpRemaining", {
                              defaultValue: "{{seconds}}秒",
                              seconds: mfaTimeRemaining,
                            })}
                          </em>
                        </div>
                      ) : activeAccountNoteForm.twoFactorSecret.trim() ? (
                        <span className="codex-account-note-field-error">
                          {t(
                            "codex.accountNote.twoFactorSecretInvalid",
                            "2FA 秘钥格式无效，请输入 Base32 secret 或 otpauth:// 链接",
                          )}
                        </span>
                      ) : null}
                    </label>
                    <label className="codex-account-note-field">
                      <span>
                        {t("codex.accountNote.mailUrlLabel", "邮件地址")}
                      </span>
                      <div className="codex-account-note-input-row">
                        <input
                          className="codex-account-note-input"
                          type="url"
                          value={activeAccountNoteForm.mailUrl}
                          onChange={(event) => {
                            updateActiveAccountNoteForm({
                              mailUrl: event.target.value,
                            });
                          }}
                          placeholder={t(
                            "codex.accountNote.mailUrlPlaceholder",
                            "填写可打开的邮件查询网页地址",
                          )}
                          disabled={activeAccountNoteSaving}
                        />
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={handleRefreshAccountNoteMailPreview}
                          disabled={
                            activeAccountNoteSaving ||
                            accountNoteMailPreviewLoading ||
                            !activeAccountNoteForm.mailUrl.trim()
                          }
                          aria-label={t(
                            "codex.accountNote.mailPreviewRefresh",
                            "刷新邮件",
                          )}
                          title={t(
                            "codex.accountNote.mailPreviewRefresh",
                            "刷新邮件",
                          )}
                        >
                          <RefreshCw
                            size={14}
                            className={
                              accountNoteMailPreviewLoading
                                ? "loading-spinner"
                                : ""
                            }
                          />
                        </button>
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() => void handleOpenAccountNoteMailUrl()}
                          disabled={
                            activeAccountNoteSaving ||
                            !activeAccountNoteForm.mailUrl.trim()
                          }
                          aria-label={t(
                            "codex.accountNote.mailPreviewOpen",
                            "浏览器查看",
                          )}
                          title={t(
                            "codex.accountNote.mailPreviewOpen",
                            "浏览器查看",
                          )}
                        >
                          <ExternalLink size={14} />
                        </button>
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            void copyAccountNoteValue(
                              "modal:mailUrl",
                              activeAccountNoteForm.mailUrl,
                            )
                          }
                          disabled={
                            activeAccountNoteSaving ||
                            !activeAccountNoteForm.mailUrl.trim()
                          }
                          aria-label={t("common.copy", "复制")}
                          title={t("common.copy", "复制")}
                        >
                          {accountNoteCopiedKey === "modal:mailUrl" ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                      </div>
                      {accountNoteMailPreviewLoading ? (
                        <div className="codex-account-note-mail-preview is-loading">
                          {t(
                            "codex.accountNote.mailPreviewLoading",
                            "读取邮件中...",
                          )}
                        </div>
                      ) : accountNoteMailPreviewError ? (
                        <span className="codex-account-note-field-error">
                          {accountNoteMailPreviewError}
                        </span>
                      ) : accountNoteMailPreview ? (
                        <div
                          key={`${accountNoteMailPreview.code}-${accountNoteMailPreview.fetchedAt}`}
                          className={`codex-account-note-mail-preview ${
                            accountNoteMailPreview.status === "changed"
                              ? "is-changed"
                              : ""
                          }`}
                        >
                          <div className="codex-account-note-mail-preview__code">
                            <span>
                              {t(
                                "codex.accountNote.mailPreviewCode",
                                "最近一条邮箱验证码",
                              )}
                            </span>
                            <strong>{accountNoteMailPreview.code}</strong>
                            <button
                              type="button"
                              className="codex-account-note-icon-btn"
                              onClick={() =>
                                void copyAccountNoteValue(
                                  "modal:mailCode",
                                  accountNoteMailPreview.code,
                                )
                              }
                              disabled={activeAccountNoteSaving}
                              aria-label={t("common.copy", "复制")}
                              title={t("common.copy", "复制")}
                            >
                              {accountNoteCopiedKey === "modal:mailCode" ? (
                                <Check size={14} />
                              ) : (
                                <Copy size={14} />
                              )}
                            </button>
                          </div>
                          <p title={accountNoteMailPreview.snippet}>
                            {accountNoteMailPreview.snippet}
                          </p>
                          <em
                            className={`codex-account-note-mail-preview__status status-${accountNoteMailPreview.status}`}
                          >
                            {accountNoteMailPreview.status === "changed"
                              ? t(
                                  "codex.accountNote.mailPreviewStatusChanged",
                                  {
                                    defaultValue: "新验证码 · {{time}}",
                                    time: formatCodexAccountNoteMailPreviewTime(
                                      accountNoteMailPreview.fetchedAt,
                                    ),
                                  },
                                )
                              : accountNoteMailPreview.status === "unchanged"
                                ? t(
                                    "codex.accountNote.mailPreviewStatusUnchanged",
                                    {
                                      defaultValue: "未变化 · {{time}}",
                                      time: formatCodexAccountNoteMailPreviewTime(
                                        accountNoteMailPreview.fetchedAt,
                                      ),
                                    },
                                  )
                                : t(
                                    "codex.accountNote.mailPreviewStatusInitial",
                                    {
                                      defaultValue: "获取于 {{time}}",
                                      time: formatCodexAccountNoteMailPreviewTime(
                                        accountNoteMailPreview.fetchedAt,
                                      ),
                                    },
                                  )}
                          </em>
                          {accountNoteMailPreview.truncated ? (
                            <em>
                              {t(
                                "codex.accountNote.mailPreviewTruncated",
                                "内容已截断",
                              )}
                            </em>
                          ) : null}
                        </div>
                      ) : null}
                    </label>
                    <label className="codex-account-note-field">
                      <span>
                        {t("codex.accountNote.phoneNumberLabel", "手机号")}
                      </span>
                      <div className="codex-account-note-input-row">
                        <input
                          className="codex-account-note-input"
                          type="tel"
                          value={activeAccountNoteForm.phoneNumber}
                          onChange={(event) => {
                            updateActiveAccountNoteForm({
                              phoneNumber: event.target.value,
                            });
                          }}
                          placeholder={t(
                            "codex.accountNote.phoneNumberPlaceholder",
                            "绑定手机号",
                          )}
                          disabled={activeAccountNoteSaving}
                        />
                        <button
                          type="button"
                          className="codex-account-note-icon-btn"
                          onClick={() =>
                            void copyAccountNoteValue(
                              "modal:phoneNumber",
                              activeAccountNoteForm.phoneNumber,
                            )
                          }
                          disabled={
                            activeAccountNoteSaving ||
                            !activeAccountNoteForm.phoneNumber.trim()
                          }
                          aria-label={t("common.copy", "复制")}
                          title={t("common.copy", "复制")}
                        >
                          {accountNoteCopiedKey === "modal:phoneNumber" ? (
                            <Check size={14} />
                          ) : (
                            <Copy size={14} />
                          )}
                        </button>
                      </div>
                    </label>
                    {activeAccountNoteMode === "account" && (
                      <CodexSwitchThresholds
                        value={activeAccountNoteForm.switchThresholds}
                        disabled={activeAccountNoteSaving}
                        onChange={switchThresholds => updateActiveAccountNoteForm({ switchThresholds })}
                      />
                    )}
                    </>}
                  </div>
                  <div className="modal-footer">
                    <button
                      className="btn btn-secondary"
                      onClick={closeAccountNoteModal}
                      disabled={activeAccountNoteSaving}
                    >
                      {t("common.cancel", "取消")}
                    </button>
                    <button
                      className="btn btn-primary"
                      onClick={accountNoteReadStatus === 'failed' ? retryAccountNoteRead : () => void handleSubmitAccountNote()}
                      disabled={activeAccountNoteSaving || accountNoteReadStatus === 'loading'}
                    >
                      {activeAccountNoteSaving
                        ? t("common.saving", "保存中...")
                        : accountNoteReadStatus === 'failed' ? t('common.retry') : t("common.save", "保存")}
                    </button>
                  </div>
                </div>
              </div>,
              document.body,
            )}

          <CodexGroupAccountPickerModal
            isOpen={!!groupQuickAddGroupId}
            targetGroup={groupQuickAddGroup}
            accounts={overviewAccounts}
            accountGroups={codexGroups}
            resolvePresentation={resolvePresentation}
            poolIds={groupPickerPoolIds}
            maskAccountText={maskAccountText}
            onClose={() => setGroupQuickAddGroupId(null)}
            onConfirm={({ accountIds, originalIds, mode }) =>
              handleQuickAddAccountsToGroup(groupQuickAddGroupId!, originalIds, accountIds, mode)
            }
          />

          <CodexAccountPoolHealthModal
            isOpen={local && showLocalAccessHealthModal}
            accountIds={localAccessCollection?.accountIds ?? []}
            pausedAccountIds={localAccessCollection?.pausedAccountIds}
            officialAccountBindings={localAccessCollection?.officialAccountBindings}
            accounts={localAccessHealthAccounts}
            unconfirmedCount={localAccessAccountPoolHealthSummary.unconfirmed}
            unconfirmedAccountIds={localAccessUnconfirmedAccountIds}
            accountHealth={localAccessState?.accountHealth ?? []}
            accountPoolHealth={localAccessState?.accountPoolHealth ?? []}
            recoverySuppressedAccountIds={
              localAccessState?.recoverySuppressedAccountIds ?? []
            }
            actionBusy={localAccessHealthActionBusy}
            maskAccountText={maskAccountText}
            onClose={() => setShowLocalAccessHealthModal(false)}
            onRecover={(accountId) =>
              handleRecoverLocalAccessAccounts([accountId])
            }
            onRecoverAll={handleRecoverLocalAccessAccounts}
            onReauthorize={(accountId) => {
              const account = accounts.find((item) => item.id === accountId);
              if (!account) return;
              setShowLocalAccessHealthModal(false);
              openCodexAddModal("tempLogin", account);
            }}
          />

          <CodexLocalAccessModal
            isOpen={local && showLocalAccessModal}
            pageActive={local && props.active}
            mode={localAccessModalMode}
            state={localAccessState}
            onStateChange={setLocalAccessState}
            addressKind={selectedLocalAccessAddressKind}
            addressOptions={localAccessAddressOptions}
            onAddressKindChange={handleLocalAccessAddressKindChange}
            accounts={localAccessMemberAccounts}
            healthAccounts={localAccessHealthAccounts}
            unconfirmedAccountIds={localAccessUnconfirmedAccountIds}
            currentQuotaPoolSummary={localAccessQuotaPoolSummary}
            accountsLoaded={store.accountsLoaded}
            accountGroups={codexGroups}
            onAddGrokMember={handleCreateGrokUpstreamAccount}
            memberView={localAccessModalMode === "members" ? localAccessMemberView : undefined}
            initialSelectedIds={localAccessModalSelectedIds}
            maskAccountText={maskAccountText}
            onClose={() => setShowLocalAccessModal(false)}
            onOpenFullPage={openCodexApiServicePage}
            onSaveAccounts={({
              accountIds,
              backupAccountIds,
              preferredAccountIds,
              sessionIdentityMappingEnabled, switchNoticeMode, chatClientToolSearch, chatSkipOldReasoning,
              sessionAffinity,
              sessionAffinityTtlMs,
              imageGenerationAccountPolicies,
              officialAccountBindings,
            }) =>
              handleSaveLocalAccessAccounts(accountIds, {
                backupAccountIds,
                preferredAccountIds,
                sessionIdentityMappingEnabled, switchNoticeMode, chatClientToolSearch, chatSkipOldReasoning,
                sessionAffinity,
                sessionAffinityTtlMs,
                imageGenerationAccountPolicies,
                officialAccountBindings,
              })
            }
            onClearStats={handleClearLocalAccessStats}
            onRefreshStats={reloadLocalAccessState}
            onUpdatePort={handleUpdateLocalAccessPort}
            onUpdateRoutingStrategy={handleUpdateLocalAccessRoutingStrategy}
            onUpdateCustomRouting={handleUpdateLocalAccessCustomRouting}
            onUpdateAccessScope={handleUpdateLocalAccessAccessScope}
            onUpdateDebugLogs={(debugLogs) =>
              codexLocalAccessService
                .updateCodexLocalAccessDebugLogs(debugLogs)
                .then(setLocalAccessState)
            }
            onUpdateImageGenerationModel={(model) =>
              codexLocalAccessService
                .updateCodexLocalAccessImageGenerationModel(model)
                .then(setLocalAccessState)
            }
            onUpdateImageGenerationMainModel={(model) =>
              codexLocalAccessService.updateCodexLocalAccessImageGenerationMainModel(model).then(setLocalAccessState)
            }
            onUpdateImageGenerationAccounts={(accountIds, models) =>
              codexLocalAccessService
                .updateCodexLocalAccessImageGenerationAccounts(accountIds, models)
                .then(setLocalAccessState)
            }
            onUpdateUpstreamProxyConfig={
              handleUpdateLocalAccessUpstreamProxyConfig
            }
            onRotateApiKey={handleRotateLocalAccessApiKey}
            onRestartSidecar={handleRestartLocalAccessSidecar}
            onRequestPortRecovery={openLocalAccessPortRecovery}
            onToggleEnabled={handleToggleLocalAccessEnabled}
            onRecoverAccounts={handleRecoverLocalAccessAccounts}
            healthActionBusy={localAccessHealthActionBusy}
            onStreamTestMessage={({ sessionId, modelId, messages }) =>
              codexLocalAccessService.streamCodexLocalAccessChatTest(
                sessionId,
                modelId,
                messages,
              )
            }
            saving={localAccessSaving}
            testing={false}
            starting={localAccessStarting}
            portCleanupBusy={localAccessPortKilling}
            sidecarRestarting={localAccessSidecarRestarting}
          />

          <CodexInstanceGatewaysModal
            isOpen={local && instanceGatewaysOpen}
            gateways={instanceGateways}
            loading={instanceGatewaysLoading}
            error={instanceGatewaysError}
            maskAccountText={maskAccountText}
            onRefresh={() => void refreshInstanceGateways()}
            onStopGateway={stopInstanceGateway}
            onRestartGateway={restartInstanceGateway}
            onClose={closeInstanceGateways}
          />

          {/* Codex 分组管理弹窗 */}
          <AccountGroupModal
            isOpen={showCodexGroupModal}
            onClose={() => setShowCodexGroupModal(false)}
            onGroupsChanged={reloadCodexGroups}
            platform="codex"
            onAddAccounts={(group) => {
              setShowCodexGroupModal(false);
              setGroupQuickAddGroupId(group.id);
            }}
          />

          {/* Codex 添加到分组弹窗 */}
          <AddToGroupModal
            isOpen={groupAssignmentIds != null}
            onClose={() => setGroupAssignmentIds(null)}
            platform="codex"
            maskGroupName={maskAccountText}
            validAccountIds={assignmentAccountIds}
            accountIds={groupAssignmentIds ?? []}
            sourceGroupId={activeGroup?.id}
            onAdded={reloadCodexGroups}
          />

        </>
      );
}
