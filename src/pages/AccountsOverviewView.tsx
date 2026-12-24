import { AntigravityQuotaMethodsDialog } from '../components/antigravity/AntigravityQuotaMethodsDialog';
import { quotaIssue } from '../utils/antigravityQuotaIssue';
import { previousQuotaTime } from '../components/antigravity/AntigravityQuotaStatusNotice';
import { AntigravityLoginModeSelect } from '../components/antigravity/AntigravityLoginModeSelect';
import { AntigravityAuthorizationCode } from '../components/antigravity/AntigravityAuthorizationCode';
import { accountVerificationReason } from '../utils/accountFilters'
import { AccountGuide, EmptyGuide } from '../components/account-guide/AccountGuide';
import { AntigravityAuthorizationActions } from '../components/antigravity/AntigravityAuthorizationActions';
import { AccountOverviewToolbar } from '../components/AccountOverviewToolbar';
import { ResponsiveDisclosure } from '../components/ResponsiveDisclosure';
import { useEffect, useId, useRef, useState } from 'react';
import { AccountRecycleBinButton, AccountRecycleBinModal } from '../components/AccountRecycleBinModal';
import { AccountRecycleJob } from '../components/AccountRecycleJob';
import { useAccountStore } from '../stores/useAccountStore';
import { emitAccountsChanged } from '../utils/accountSyncEvents';
import { LOCAL_HISTORY_TIMEOUT } from '../hooks/useLocalHistory';
import { Plus, RefreshCw, Upload, Trash2, Rocket, X, Globe, KeyRound, Database, Plug, Copy, Check, LayoutGrid, List, Search, CircleAlert, Info, RotateCw, History, ArrowDownWideNarrow, ArrowUp, ArrowDown, Wrench, Rows3, GripVertical, Eye, EyeOff, BookOpen, FileUp, FolderOpen, FolderPlus, FileText } from 'lucide-react';
import * as accountService from '../services/accountService';
import { getAntigravityQuotaRefreshError, getAntigravityTierBadge, getQuotaClass, formatResetTimeDisplay, formatAgyCliDiagnostic, isAntigravityQuotaUnsupported, isAntigravityUnifiedOAuth } from '../utils/account';
import { TagEditModal } from '../components/TagEditModal';
import { ExportJsonModal } from '../components/ExportJsonModal';
import { PaginationControls } from '../components/PaginationControls';
import { SingleSelectFilterDropdown } from '../components/SingleSelectFilterDropdown';
import { AntigravityErrorActions, AntigravityErrorDialog } from '../components/antigravity/AntigravityErrorDialog';
import { formatAntigravitySwitchError } from '../utils/antigravitySwitchError';
import { ModalErrorMessage } from '../components/ModalErrorMessage';
import { MfaQuickCodeSelect } from '../components/MfaQuickCodeSelect';
import { ANTIGRAVITY_RESET_SORT_PREFIX } from '../utils/antigravityAccountSort';
import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import { AntigravityCommonSettings } from '../components/antigravity/AntigravityDesktopSettings';
import { DiagnosticStatus, DiagnosticText } from '../components/DiagnosticDialog';
import { AntigravityCliGuideBanner, AntigravityCliInstallModal, AntigravityCliUpgradeAction } from '../components/antigravity/AntigravityCliInstallGuide';
import { AntigravityApiServiceDialog } from '../components/antigravity/AntigravityApiServiceDialog';
import { useAntigravityApiServiceEntry } from '../components/antigravity/useAntigravityApiServiceEntry';
import { AntigravityTokenUsageSummary } from '../components/antigravity/AntigravityTokenUsageSummary';
import { FileCorruptedModal } from '../components/FileCorruptedModal';
import { AccountSelectionToolbar } from '../components/AccountSelectionToolbar';
import { QuickSettingsPopover } from '../components/QuickSettingsPopover';
import { PlatformQuotaHistoryButton } from '../components/PlatformQuotaHistoryButton';
import { MultiSelectFilterDropdown } from '../components/MultiSelectFilterDropdown';
import { AccountTagFilterDropdown } from '../components/AccountTagFilterDropdown';
import { AccountNoteDialog } from '../components/AccountNoteDialog';
import { ANTIGRAVITY_CLIENT_LABELS, ANTIGRAVITY_DESKTOP_CLIENTS } from '../utils/antigravityRuntimeTarget';
import type { AccountsFilterType, useAccountsPageController } from "./AccountsPage";

export type AccountsOverviewViewProps = Omit<ReturnType<typeof useAccountsPageController>,
  'launchAccount' | 'closeLaunchDialog' | 'confirmLaunchSwitch'>;

function revealOAuthError(node: HTMLDivElement | null) {
  node?.scrollIntoView({ block: 'nearest' });
}

/** 渲染 AccountsPage 的界面；业务状态与动作统一由 Controller 提供。 */
export function AccountsOverviewView(props: AccountsOverviewViewProps) {
  const authorizationCode = useRef<HTMLInputElement>(null);
  const pendingEmail = useRef<HTMLInputElement>(null);
  const pendingEmailId = useId();
  const [emailCopyFailed, setEmailCopyFailed] = useState(false);
  const {
    grouping,
    accountNoteCopiedKey,
    accountNoteError,
    accountNoteErrorScrollKey,
    accountNoteReadStatus,
    accountNoteFieldError,
    accountNoteMailPreview,
    accountNoteMailPreviewError,
    accountNoteMailPreviewLoading,
    accountNoteMfaPickerOpen,
    accountNoteOtpToken,
    accountNotePasswordVisible,
    accountNoteSecretVisible,
    accounts,
    antigravityRuntimeTarget,
    activeAccountNoteEmail,
    activeAccountNoteForm,
    addMessage,
    addStatus,
    addTab,
    addTargetGroup,
    allPaginatedSelected,
    ANTIGRAVITY_TOKEN_BATCH_EXAMPLE,
    ANTIGRAVITY_TOKEN_SINGLE_EXAMPLE,
    antigravitySeamlessSwitchUnlocked,
    availableTags,
    clearFilterTypes,
    clearTagFilter,
    closeAccountNoteModal,
    closeAddModal,
    confirmClearSwitchHistory,
    confirmDelete,
    confirmDeleteTag,
    copyAccountNoteValue,
    currentAccount,
    customSortAccounts,
    customSortDropTargetId,
    deleteConfirm,
    deleteConfirmError,
    deleteConfirmErrorScrollKey,
    deleting,
    deletingTag,
    displayGroups,
    draggedCustomSortAccountId,
    editingAccountNoteId,
    retryAccountNoteRead,
    exportAccountIdsRef,
    exporting,
    exportModal,
    exportSelectionCount,
    exportSensitiveRefreshSeqRef,
    fetchAccountNoteMailPreviewForUrl,
    fileCorruptedError,
    filteredAccounts,
    filterTypes,
    formatDate,
    formatSwitchHistoryAutoReason,
    formatSwitchHistoryOrigin,
    formatSwitchHistoryStage,
    formatSwitchHistoryTrigger,
    countdownNowMs,
    getQuotaDisplayItems,
    groupByTag,
    handleBatchDelete,
    handleClearSwitchHistory,
    handleCustomSortDragMove,
    handleCustomSortDragStart,
    handleExport,
    handleImportFromExtension,
    handleImportFromFiles,
    handleImportFromLocal,
    handleImportFromTools,
    handleOAuthStart,
    oauthMode,
    changeOAuthMode,
    oauthPrepareError,
    retryOAuthPrepare,
    handleRefresh,
    handleRefreshAll,
    handleSaveAccountNote,
    handleSavePendingOAuthAccount,
    handleSaveTags,
    handleSortByChange,
    handleSubmitOauthCallbackUrl,
    handleTokenImport,
    handleViewModeChange,
    handleWakeupSelected,
    hasAntigravityAccountNoteFormDetails,
    hasVisibleAccountGroups,
    importing,
    includeExportSensitiveNotes,
    includeExportSensitiveNotesRef,
    isCustomSortActive,
    loading,
    locale,
    maskAccountText,
    message,
    mfaTimeRemaining,
    moveCustomSortAccount,
    oauthAccountNoteForm,
    oauthAccountNoteMode,
    dismissAddFailure,
    tryLegacyLogin,
    oauthCallbackInput,
    oauthCallbackSubmitting,
    oauthUrl,
    onNavigate,
    openAddModal,
    openOAuthAccountNoteModal,
    openSwitchHistoryModal,
    paginatedIds,
    pagination,
    pendingOAuthAccount,
    pendingOAuthEmailError,
    pendingOAuthEmailInput,
    privacyModeEnabled,
    refreshing,
    refreshingAll,
    renderCompactView,
    renderGridView,
    renderListView,
    requestDeleteTag,
    resetCustomSortOrder,
    resolveValidationUrl,
    savedMfaRecords,
    savingAccountNote,
    savingPendingOAuthAccount,
    searchQuery,
    selected,
    setAccountNoteMfaPickerOpen,
    setAccountNotePasswordVisible,
    setAccountNoteSecretVisible,
    changeAddTab,
    setDeleteConfirm,
    setDeleteConfirmError,
    setFileCorruptedError,
    setGroupByTag,
    setIncludeExportSensitiveNotes,
    setMessage,
    setOauthCallbackInput,
    setPendingOAuthEmailError,
    setPendingOAuthEmailInput,
    setSavedMfaRecords,
    setSearchQuery,
    setSelected,
    setShowCustomSortModal,
    setShowErrorModal,
    setShowQuotaModal,
    quotaMethodsId,
    setQuotaMethodsId,
    setShowSwitchHistoryModal,
    setShowTagModal,
    setShowVerificationErrorModal,
    setSortDirection,
    setSwitchHistoryClearConfirmOpen,
    setTagDeleteConfirm,
    setTagDeleteConfirmError,
    setTokenInput,
    showAddModal,
    showCustomSortModal,
    showErrorModal,
    showQuotaModal,
    showSwitchHistoryModal,
    showTagModal,
    showVerificationErrorModal,
    sortBy,
    sortDirection,
    stopCustomSortDragging,
    switchHistory,
    switchHistoryClearConfirmOpen,
    switchHistoryClearing,
    switchHistoryLoading,
    switchHistoryError,
    switchHistoryMigrating,
    refreshSwitchHistory,
    recycleJob,
    t,
    tagDeleteConfirm,
    tagDeleteConfirmError,
    tagDeleteConfirmErrorScrollKey,
    tagFilter,
    tierCounts,
    tierFilterOptions,
    toggleFilterTypeValue,
    togglePrivacyMode,
    toggleSelectAll,
    toggleTagFilterValue,
    tokenInput,
    updateEditingAccountNoteForm,
    verificationDetailMap,
    verificationStatusMap,
    viewMode,
    wakeupRunning,
  } = props;
  useEffect(() => { setEmailCopyFailed(false); }, [showAddModal, pendingOAuthAccount?.id]);
  const methodsAccount = quotaMethodsId ? accounts.find(account => account.id === quotaMethodsId) : null;
  const targetEmail = pendingOAuthAccount ? maskAccountText(pendingOAuthAccount.email) : undefined;
  const targetTier = pendingOAuthAccount && getAntigravityTierBadge(pendingOAuthAccount.quota);
  useEffect(() => {
    if (addTab === 'pending' && pendingOAuthEmailError) pendingEmail.current?.focus();
  }, [addTab, pendingOAuthEmailError]);
  const [dismissedPreparation, setDismissedPreparation] = useState(false);
  const prepareFailure = showAddModal && addTab === 'oauth' && oauthPrepareError
    && oauthPrepareError !== 'ANTIGRAVITY_UNIFIED_CLI_REQUIRED' && oauthPrepareError !== 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED'
    ? oauthPrepareError : null;
  useEffect(() => {
    if (!prepareFailure) setDismissedPreparation(false);
    else if (addStatus === 'error') setDismissedPreparation(true);
  }, [prepareFailure, addStatus]);
  const [recycleBinOpen, setRecycleBinOpen] = useState(false);
  const [cliSetupModalOpen, setCliSetupModalOpen] = useState(false);
  const apiService = useAntigravityApiServiceEntry();
  const recycleBinButton = <AccountRecycleBinButton onOpen={() => setRecycleBinOpen(true)} />;

  return (
    <>
      {recycleBinOpen && (
        <AccountRecycleBinModal
          platform="antigravity"
          maskAccountText={maskAccountText}
          onClose={() => setRecycleBinOpen(false)}
          onRestored={async () => {
            await useAccountStore.getState().fetchAccounts({ background: true, fresh: true, throwOnError: true });
            await emitAccountsChanged({ platformId: 'antigravity', reason: 'restore' });
          }}
        />
      )}
      {apiService.open && (
        <AntigravityApiServiceDialog
          onClose={apiService.close}
          onOpenGateway={() => {
            apiService.close();
            onNavigate?.('codex-api-service');
          }}
        />
      )}
      {cliSetupModalOpen && (
        <AntigravityCliInstallModal
          onClose={() => { setCliSetupModalOpen(false); if (oauthPrepareError) retryOAuthPrepare(); }}
          onRefreshAllQuota={handleRefreshAll}
          refreshingAllQuota={refreshingAll}
        />
      )}
      <main className="main-content accounts-page antigravity-overview">
        <OverviewTabsHeader
          active="overview"
          onNavigate={onNavigate}
          onOpenManual={() => onNavigate?.('manual')}
          subtitle={t('overview.subtitle')}
        />

        <AntigravityTokenUsageSummary
          onOpenDetail={() => onNavigate?.('antigravity-usage')}
        />

        <AntigravityCliGuideBanner
          onOpenModal={() => setCliSetupModalOpen(true)}
        />

        {/* 工具栏 */}
        <AccountOverviewToolbar>
          <div className="toolbar-left">
            <div className="search-box">
              <Search size={16} className="search-icon" />
              <input
                type="text"
                placeholder={t('accounts.search')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
              />
            </div>

            <div className="view-switcher">
              <button
                className={`view-btn ${viewMode === 'compact' ? 'active' : ''}`}
                onClick={() => handleViewModeChange('compact')}
                title={t('accounts.view.compact')}
              >
                <Rows3 size={16} />
              </button>
              <button
                className={`view-btn ${viewMode === 'list' ? 'active' : ''}`}
                onClick={() => handleViewModeChange('list')}
                title={t('accounts.view.list')}
              >
                <List size={16} />
              </button>
              <button
                className={`view-btn ${viewMode === 'grid' ? 'active' : ''}`}
                onClick={() => handleViewModeChange('grid')}
                title={t('accounts.view.grid')}
              >
                <LayoutGrid size={16} />
              </button>
            </div>

            <ResponsiveDisclosure variant="filters" label={(filterTypes.length + tagFilter.length) ? t('common.activeFilters', { count: filterTypes.length + tagFilter.length }) : t('accounts.filterLabel')} showLabel>
              <MultiSelectFilterDropdown
                options={tierFilterOptions}
                selectedValues={filterTypes}
                allLabel={t('accounts.filter.all', { count: tierCounts.all })}
                filterLabel={t('accounts.filterLabel', '筛选')}
                clearLabel={t('accounts.clearFilter', '清空筛选')}
                emptyLabel={t('common.none', '暂无')}
                ariaLabel={t('accounts.filterLabel', '筛选')}
                onToggleValue={(value) => toggleFilterTypeValue(value as AccountsFilterType)}
                onClear={clearFilterTypes}
              />

              <AccountTagFilterDropdown
                availableTags={availableTags}
                selectedTags={tagFilter}
                onToggleTag={toggleTagFilterValue}
                onClear={clearTagFilter}
                onDeleteTag={requestDeleteTag}
                groupByTag={groupByTag}
                onToggleGroupByTag={setGroupByTag}
              />
              {/* 排序下拉菜单 */}
              <SingleSelectFilterDropdown
                value={sortBy}
                options={[
                  {
                    value: 'overall',
                    label: t('accounts.sort.overall', '按综合配额'),
                  },
                  {
                    value: 'created_at',
                    label: t('accounts.sort.createdAt', '按创建时间'),
                  },
                  {
                    value: 'last_switched_at',
                    label: t('accounts.lastSwitchTime'),
                  },
                  ...displayGroups.map((group) => ({
                    value: group.id,
                    label: t('accounts.sort.byGroup', {
                      group: group.name,
                      defaultValue: `按 ${group.name} 配额`,
                    }),
                  })),
                  ...displayGroups.map((group) => ({
                    value: `${ANTIGRAVITY_RESET_SORT_PREFIX}${group.id}`,
                    label: t('accounts.sort.byGroupReset', {
                      group: group.name,
                      defaultValue: `按 ${group.name} 重置时间`,
                    }),
                  })),
                  {
                    value: 'custom',
                    label: t('common.shared.sort.custom'),
                  },
                ]}
                ariaLabel={t('accounts.sortLabel', '排序')}
                icon={<ArrowDownWideNarrow size={14} />}
                onChange={handleSortByChange}
              />

              {/* 排序方向切换按钮 / 自定义排序配置按钮 */}
              {!isCustomSortActive ? (
                <button
                  className="sort-direction-btn"
                  onClick={() =>
                    setSortDirection((prev) => (prev === 'desc' ? 'asc' : 'desc'))
                  }
                  title={
                    sortDirection === 'desc'
                      ? t('accounts.sort.descTooltip', '当前：降序，点击切换为升序')
                      : t('accounts.sort.ascTooltip', '当前：升序，点击切换为降序')
                  }
                  aria-label={t('accounts.sort.toggleDirection', '切换排序方向')}
                >
                  {sortDirection === 'desc' ? <ArrowDown size={15} /> : <ArrowUp size={15} />}
                </button>
              ) : (
                <button
                  className="sort-direction-btn"
                  onClick={() => setShowCustomSortModal(true)}
                  title={t('common.shared.sort.customSettingsTooltip')}
                  aria-label={t('common.shared.sort.customSettingsTooltip')}
                >
                  <Wrench size={14} />
                </button>
              )}
            </ResponsiveDisclosure>
          </div>

          <div className="toolbar-right">
            {apiService.available && (
              <button
                type="button"
                className="btn btn-secondary"
                onClick={apiService.show}
                title={t('antigravity.apiService.title')}
              >
                <Plug size={14} />
                {t('antigravity.apiService.entry')}
              </button>
            )}
            <button data-guide-add
              className="btn btn-primary icon-only"
              onClick={() => openAddModal('oauth')}
              title={t('accounts.addAccount')}
              aria-label={t('accounts.addAccount')}
            >
              <Plus size={14} />
            </button>
            <AccountGuide platform="antigravity" ready={props.guideReady}
              accounts={accounts} currentId={currentAccount?.id} items={filteredAccounts} pagination={pagination}
              open={showAddModal} close={closeAddModal} busy={importing || savingPendingOAuthAccount} />
            <button
              className="btn btn-secondary icon-only"
              onClick={handleRefreshAll}
              disabled={refreshingAll}
              title={t('accounts.refreshAll')}
              aria-label={t('accounts.refreshAll')}
            >
              <RefreshCw
                size={14}
                className={refreshingAll ? 'loading-spinner' : ''}
              />
            </button>
            <ResponsiveDisclosure>
              {antigravitySeamlessSwitchUnlocked && (
                <button
                  className="btn btn-secondary icon-only"
                  onClick={openSwitchHistoryModal}
                  title={t('accounts.switchHistory.title', '切换记录')}
                  aria-label={t('accounts.switchHistory.title', '切换记录')}
                >
                  <History size={14} />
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
                className="btn btn-secondary export-btn icon-only"
                onClick={handleExport}
                disabled={exporting || filteredAccounts.length === 0}
                title={
                  exportSelectionCount > 0
                    ? `${t('accounts.export')} (${exportSelectionCount})`
                    : t('accounts.export')
                }
                aria-label={
                  exportSelectionCount > 0
                    ? `${t('accounts.export')} (${exportSelectionCount})`
                    : t('accounts.export')
                }
              >
                <Upload size={14} />
              </button>
              {!grouping.activeGroupId && (
                <button
                  className="btn btn-secondary icon-only"
                  onClick={() => grouping.setShowManageModal(true)}
                  title={t('accounts.groups.manageTitle')}
                  aria-label={t('accounts.groups.manageTitle')}
                >
                  <FolderOpen size={14} />
                </button>
              )}
              <PlatformQuotaHistoryButton platform="antigravity" accounts={accounts.map((account) => {
                const tier = getAntigravityTierBadge(account.quota);
                return {
                  value: account.id,
                  label: maskAccountText(account.email),
                  createdAt: account.created_at,
                  badge: <span className={`tier-badge ${tier.className}`} title={tier.rawTier || tier.label}>{tier.label}</span>,
                };
              })} />
              <QuickSettingsPopover
                key={antigravityRuntimeTarget}
                type="antigravity"
                antigravityRuntimeTarget={antigravityRuntimeTarget}
              />
            </ResponsiveDisclosure>
          </div>
        </AccountOverviewToolbar>

        <AntigravityCommonSettings />

        {(accounts.length > 0 || grouping.groups.length > 0) && (
          <AccountSelectionToolbar
            selectedCount={selected.size}
            allSelected={allPaginatedSelected}
            hasSelectedInScope={paginatedIds.some((id) => selected.has(id))}
            disabled={paginatedIds.length === 0}
            onToggleSelectAll={toggleSelectAll}
            onClearSelection={() => setSelected(new Set())}
            grouping={grouping}
            accounts={accounts}
            selectedIds={Array.from(selected)}
            alwaysActions={recycleBinButton}
            actions={(
              <>
                <button
                  className="btn btn-secondary icon-only"
                  onClick={() => void handleWakeupSelected()}
                  disabled={wakeupRunning || selected.size === 0}
                  title={`${t('wakeup.runTest')} (${selected.size})`}
                  aria-label={`${t('wakeup.runTest')} (${selected.size})`}
                >
                  {wakeupRunning ? (
                    <RefreshCw size={14} className="loading-spinner" />
                  ) : (
                    <Rocket size={14} />
                  )}
                </button>
                <button
                  className="btn btn-danger icon-only"
                  onClick={handleBatchDelete}
                  disabled={selected.size === 0}
                  title={`${t('common.recycleBin.move')} (${selected.size})`}
                  aria-label={`${t('common.recycleBin.move')} (${selected.size})`}
                >
                  <Trash2 size={14} />
                </button>
              </>
            )}
          />
        )}

        {message && (
          <div
            role={message.tone === 'error' ? 'alert' : 'status'}
            className={`action-message${message.tone ? ` ${message.tone}` : ''}`}
          >
            <span className="action-message-text">{message.text}</span>
            <button
              className="action-message-close"
              onClick={() => setMessage(null)}
              aria-label={t('common.close')}
            >
              <X size={14} />
            </button>
          </div>
        )}

        {recycleJob.job && (
          <AccountRecycleJob
            batchDeleteJob={recycleJob.job}
            batchDeleteBusy={recycleJob.busy}
            handlePauseBatchDelete={recycleJob.pause}
            handleResumeBatchDelete={recycleJob.resume}
            handleRetryFailedBatchDelete={recycleJob.retry}
            handleClearBatchDelete={recycleJob.clear}
          />
        )}

        {/* 内容区域 */}
        {loading && accounts.length === 0 ? (
          <div className="empty-state">
            <div
              className="loading-spinner"
              style={{ width: 40, height: 40 }}
            />
          </div>
        ) : accounts.length === 0 ? (
          <div className="empty-state">
            <div className="icon">
              <Rocket size={40} />
            </div>
            <h3>{t('accounts.empty.title')}</h3>
            <p>{t('accounts.empty.desc')}</p>
            <div style={{ display: 'flex', gap: '12px', justifyContent: 'center', marginTop: '16px' }}>
              <button
                className="btn btn-primary"
                onClick={() => openAddModal('oauth')}
              >
                <Plus size={18} />
                {t('accounts.empty.btn')}
              </button>
              <EmptyGuide platform="antigravity" />
              {recycleBinButton}
              <button
                className="btn btn-secondary"
                onClick={() => onNavigate?.('manual')}
              >
                <BookOpen size={18} />
                {t('manual.navTitle', '查阅接入手册')}
              </button>
            </div>
          </div>
        ) : filteredAccounts.length === 0 && !hasVisibleAccountGroups ? (
          <div className="empty-state">
            <h3>{t('accounts.noMatch.title')}</h3>
            <p>{t('accounts.noMatch.desc')}</p>
            {recycleBinButton}
          </div>
        ) : viewMode === 'grid' ? (
          renderGridView()
        ) : viewMode === 'list' ? (
          renderListView()
        ) : (
          renderCompactView()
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
      </main>

      {/* Add Account Modal */}
      {showAddModal && (
        <div className="modal-overlay">
          <div
            className="modal add-account-modal platform-account-add-modal antigravity-add-modal"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-header">
              <h2>{t(pendingOAuthAccount && addTab === 'oauth'
                ? pendingOAuthAccount.pending_oauth ? 'accounts.oauth.authorizeNow' : 'common.reauthorize'
                : 'modals.addAccount.title')}</h2>
              <button className="modal-close" onClick={closeAddModal} aria-label={t('common.close', '关闭')}>
                <X size={20} />
              </button>
            </div>
            <div className="modal-body">
              {(addTab === 'token' || addTab === 'import') && <MfaQuickCodeSelect />}
              {addTargetGroup && (
                <div className="accounts-add-target-group-hint">
                  <FolderPlus size={14} />
                  <span>
                    {t('common.shared.addAccountTargetGroup', {
                      defaultValue: '将添加到分组：{{group}}',
                      group: addTargetGroup.name,
                    })}
                  </span>
                </div>
              )}
              {!pendingOAuthAccount && (
                <div data-guide-methods className="add-tabs">
                  {([
                    ['oauth', Globe, t('accounts.oauth.modeUnified')],
                    ['pending', FileText, t('codex.pendingAuth.emailLabel')],
                    ['token', KeyRound, t('common.shared.addModal.token', 'Token / JSON')],
                    ['import', Database, t('accounts.tabs.import')],
                  ] as const).map(([tab, Icon, label]) => (
                    <button
                      key={tab}
                      type="button"
                      className={`add-tab ${addTab === tab ? 'active' : ''}`}
                      aria-pressed={addTab === tab}
                      title={label}
                      onClick={() => changeAddTab(tab)}
                    >
                      <Icon size={14} /> <span>{label}</span>
                    </button>
                  ))}
                </div>
              )}

              {addTab === 'oauth' && (
                <div className="add-panel antigravity-oauth-panel">
                  {pendingOAuthAccount && targetTier && (
                    <div className="antigravity-auth-target">
                      <strong title={targetEmail}>{targetEmail}</strong>
                      <span className={`tier-badge ${targetTier.className}`} title={targetTier.rawTier || targetTier.label}>
                        {targetTier.label}
                      </span>
                      {pendingOAuthAccount.pending_oauth && (
                        <span className="antigravity-auth-pending">{t('codex.pendingAuth.badge')}</span>
                      )}
                      <button type="button" className="btn btn-secondary btn-sm icon-only"
                        onClick={() => {
                          setEmailCopyFailed(false)
                          void copyAccountNoteValue('pendingEmail', pendingOAuthAccount.email).catch(() => setEmailCopyFailed(true))
                        }}
                        aria-label={t('common.copy')} title={t('common.copy')}>
                        {accountNoteCopiedKey === 'pendingEmail' ? <Check size={14} /> : <Copy size={14} />}
                      </button>
                    </div>
                  )}
                  {emailCopyFailed && <ModalErrorMessage message={t('common.shared.export.copyFailed')} />}
                  <AntigravityLoginModeSelect
                    value={oauthMode}
                    onChange={changeOAuthMode}
                    disabled={oauthCallbackSubmitting || addStatus === 'success'}
                  />
                  <p className="add-panel-desc">{t(pendingOAuthAccount ? 'accounts.oauth.targetHint' : 'accounts.oauth.unifiedHint')}</p>
                  <AntigravityAuthorizationActions
                    key={oauthMode}
                    accountId={pendingOAuthAccount?.id}
                    url={oauthUrl}
                    label={t(!oauthUrl && !oauthPrepareError ? 'common.shared.oauth.preparing' : 'accounts.oauth.openGoogle')}
                    variant={addStatus === 'loading' || oauthCallbackInput.trim() ? 'secondary' : 'primary'}
                    onOpen={async browserId => {
                      authorizationCode.current?.focus()
                      void handleOAuthStart(browserId)
                    }}
                    waitingForCode={addStatus === 'loading'}
                    disabled={!oauthUrl || addStatus === 'success' || oauthCallbackSubmitting}
                  />
                  {oauthPrepareError && (
                    <div ref={revealOAuthError} key={oauthPrepareError}>
                      {oauthPrepareError === 'ANTIGRAVITY_UNIFIED_CLI_REQUIRED' || oauthPrepareError === 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED' ? (
                        <AntigravityCliUpgradeAction
                          onReady={retryOAuthPrepare}
                          setup={{
                            outdated: oauthPrepareError === 'ANTIGRAVITY_UNIFIED_CLI_OUTDATED',
                            onConfigure: () => setCliSetupModalOpen(true),
                          }}
                        />
                      ) : (
                        <button type="button" className="btn btn-secondary btn-full" onClick={retryOAuthPrepare}>
                          {t('common.shared.oauth.retry')}
                        </button>
                      )}
                    </div>
                  )}
                  <AntigravityAuthorizationCode
                    inputRef={authorizationCode}
                    value={oauthCallbackInput}
                    onChange={setOauthCallbackInput}
                    onSubmit={handleSubmitOauthCallbackUrl}
                    submitting={oauthCallbackSubmitting}
                    ready={!!oauthUrl}
                    completed={addStatus === 'success'}
                  />
                </div>
              )}

              {addTab === 'pending' && (
                <div className="add-panel antigravity-pending-oauth-draft">
                  <p className="add-panel-desc">{t('accounts.oauth.pendingHint')}</p>
                  <div className="oauth-link">
                    <label htmlFor={pendingEmailId}>{t('common.shared.columns.email')}</label>
                    <input
                      ref={pendingEmail}
                      id={pendingEmailId}
                      type="email"
                      value={pendingOAuthEmailInput}
                      onChange={event => {
                        setPendingOAuthEmailInput(event.target.value)
                        setPendingOAuthEmailError(null)
                      }}
                      aria-invalid={!!pendingOAuthEmailError}
                      aria-describedby={pendingOAuthEmailError ? pendingEmailId + '-error' : undefined}
                      placeholder={t('accounts.oauth.pendingEmailPlaceholder')}
                      disabled={savingPendingOAuthAccount}
                    />
                    {pendingOAuthEmailError && (
                      <span id={pendingEmailId + '-error'} className="codex-account-note-field-error" role="alert">
                        {pendingOAuthEmailError}
                      </span>
                    )}
                  </div>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={openOAuthAccountNoteModal}
                    disabled={savingPendingOAuthAccount}
                  >
                    <FileText size={14} />
                    {t(hasAntigravityAccountNoteFormDetails(oauthAccountNoteForm) ? 'accounts.accountNote.short' : 'accounts.accountNote.addShort')}
                  </button>
                  <button type="button" className="btn btn-primary btn-full" onClick={() => void handleSavePendingOAuthAccount()}
                    disabled={savingPendingOAuthAccount || addStatus === 'success' || !pendingOAuthEmailInput.trim()}>
                    {addStatus === 'loading' && <RefreshCw size={16} className="loading-spinner" />}
                    {t('codex.pendingAuth.saveDraft')}
                  </button>
                </div>
              )}

              {addTab === 'token' && (
                <div className="add-panel">
                  <p className="add-panel-desc">{t('accounts.token.desc')}</p>
                  <details className="token-format-collapse">
                    <summary className="token-format-collapse-summary">
                      {t('messages.example', 'Example')}
                    </summary>
                    <div className="token-format">
                      <p className="token-format-required">{t('accounts.token.desc')}</p>
                      <div className="token-format-group">
                        <div className="token-format-label">{`${t('messages.example', 'Example')} 1`}</div>
                        <pre className="token-format-code">{ANTIGRAVITY_TOKEN_SINGLE_EXAMPLE}</pre>
                      </div>
                      <div className="token-format-group">
                        <div className="token-format-label">{`${t('messages.example', 'Example')} 2`}</div>
                        <pre className="token-format-code">{ANTIGRAVITY_TOKEN_BATCH_EXAMPLE}</pre>
                      </div>
                    </div>
                  </details>
                  <textarea
                    className="token-input"
                    placeholder={t('accounts.token.placeholder')}
                    value={tokenInput}
                    onChange={(e) => setTokenInput(e.target.value)}
                    rows={6}
                  />
                  <div className="modal-actions">
                    <button
                      className="btn btn-primary"
                      onClick={handleTokenImport}
                      disabled={importing || addStatus === 'loading'}
                    >
                      <KeyRound size={14} /> {t('accounts.token.importStart')}
                    </button>
                  </div>
                </div>
              )}

              {addTab === 'import' && (
                <div className="add-panel">
                  <div className="import-options">
                    <button
                      className="import-option"
                      onClick={handleImportFromExtension}
                      disabled={importing || addStatus === 'loading'}
                    >
                      <div className="import-option-icon">
                        <Plug size={20} />
                      </div>
                      <div className="import-option-content">
                        <div className="import-option-title">
                          {t('modals.import.fromExtension')}
                        </div>
                        <div className="import-option-desc">
                          {t('modals.import.syncBadge')}
                        </div>
                      </div>
                    </button>

                    {ANTIGRAVITY_DESKTOP_CLIENTS.map((target) => (
                      <button
                        key={target}
                        className="import-option"
                        onClick={() => void handleImportFromLocal(target)}
                        disabled={importing || addStatus === 'loading'}
                      >
                        <div className="import-option-icon">
                          <Database size={20} />
                        </div>
                        <div className="import-option-content">
                          <div className="import-option-title">
                            {t('modals.import.fromLocalApp')}
                          </div>
                          <div className="import-option-desc">
                            {t('modals.import.localAppDesc', {
                              appName: ANTIGRAVITY_CLIENT_LABELS[target],
                            })}
                          </div>
                        </div>
                      </button>
                    ))}

                    <button
                      className="import-option"
                      onClick={handleImportFromTools}
                      disabled={importing || addStatus === 'loading'}
                    >
                      <div className="import-option-icon">
                        <Rocket size={20} />
                      </div>
                      <div className="import-option-content">
                        <div className="import-option-title">
                          {t('modals.import.tools')}
                        </div>
                        <div className="import-option-desc">
                          {t('modals.import.toolsDescMigrate')}
                        </div>
                      </div>
                    </button>

                    <button
                      className="import-option"
                      onClick={handleImportFromFiles}
                      disabled={importing || addStatus === 'loading'}
                    >
                      <div className="import-option-icon">
                        <FileUp size={20} />
                      </div>
                      <div className="import-option-content">
                        <div className="import-option-title">
                          {t('modals.import.fromFiles')}
                        </div>
                        <div className="import-option-desc">
                          {t('modals.import.fromFilesDesc')}
                        </div>
                      </div>
                    </button>
                  </div>
                </div>
              )}

              {addMessage && addStatus !== 'error' && (
                <div className={`add-feedback ${addStatus}`}>{addMessage}</div>
              )}
              {addStatus === 'error' ? (
                <AntigravityErrorDialog
                  accountId={pendingOAuthAccount?.id}
                  title={t(addTab === 'oauth' ? 'common.shared.oauth.failed'
                    : addTab === 'pending' ? 'common.operationFailedTitle' : 'common.shared.externalImport.statusFailed')}
                  message={addMessage}
                  onClose={dismissAddFailure}
                  onTryLegacy={addTab === 'oauth' ? tryLegacyLogin : undefined}
                />
              ) : prepareFailure && !dismissedPreparation ? (
                <AntigravityErrorDialog
                  accountId={pendingOAuthAccount?.id}
                  title={t('common.shared.oauth.failed')}
                  message={formatAntigravitySwitchError(t, prepareFailure)}
                  onClose={() => setDismissedPreparation(true)}
                  primaryAction={<button type="button" className="btn btn-primary" onClick={retryOAuthPrepare}>{t('common.retry')}</button>}
                />
              ) : null}
            </div>
          </div>
        </div>
      )}

      <ExportJsonModal
        isOpen={exportModal.showModal}
        title={`${t('accounts.export')} JSON`}
        jsonContent={exportModal.jsonContent}
        hidden={exportModal.hidden}
        copied={exportModal.copied}
        saving={exportModal.saving}
        savedPath={exportModal.savedPath}
        canOpenSavedDirectory={exportModal.canOpenSavedDirectory}
        pathCopied={exportModal.pathCopied}
        toolbarContent={
          <>
            <label className="export-json-sensitive-toggle" title={t('accounts.accountNote.exportSensitiveToggleHint', '控制导出 JSON 是否包含 2FA 秘钥、密码、手机号和邮件地址。')}>
              <input type="checkbox" checked={includeExportSensitiveNotes} onChange={(event) => {
                includeExportSensitiveNotesRef.current = event.target.checked
                setIncludeExportSensitiveNotes(event.target.checked)
                const includeSensitive = event.target.checked
                const requestSeq = ++exportSensitiveRefreshSeqRef.current
                void accountService.exportAccounts(exportAccountIdsRef.current).then((raw) => {
                  if (exportSensitiveRefreshSeqRef.current !== requestSeq) return
                  if (includeSensitive) {
                    exportModal.replaceJsonContent(raw)
                    return
                  }
                  try {
                    const parsed = JSON.parse(raw) as Array<Record<string, unknown>>
                    parsed.forEach((item) => {
                      delete item.two_factor_secret
                      delete item.account_password
                      delete item.phone_number
                      delete item.mail_url
                    })
                    exportModal.replaceJsonContent(JSON.stringify(parsed, null, 2))
                  } catch {
                    exportModal.replaceJsonContent(raw)
                  }
                }).catch((error) => {
                  if (exportSensitiveRefreshSeqRef.current !== requestSeq) return
                  setMessage({
                    text: t('messages.exportFailed', { error: String(error) }),
                    tone: 'error',
                  })
                })
              }} />
              <span className="export-json-sensitive-switch" />
              <span>{includeExportSensitiveNotes ? t('accounts.accountNote.exportSensitiveIncluded', '包含敏感备注') : t('accounts.accountNote.exportSensitiveExcluded', '已排除敏感备注')}</span>
              <Info size={14} />
            </label>
            {includeExportSensitiveNotes ? (
              <div className="export-json-sensitive-notice">
                <Info size={14} />
                <span>{t('accounts.accountNote.exportSensitiveNotice', '导出内容包含 2FA 秘钥、密码、手机号或邮件地址，请只保存到可信位置。')}</span>
              </div>
            ) : null}
          </>
        }
        onClose={() => {
          exportSensitiveRefreshSeqRef.current += 1
          exportModal.closeModal()
        }}
        onToggleHidden={exportModal.toggleHidden}
        onCopyJson={exportModal.copyJson}
        onSaveJson={exportModal.saveJson}
        onOpenSavedDirectory={exportModal.openSavedDirectory}
        onCopySavedPath={exportModal.copySavedPath}
      />

      {showCustomSortModal && (
        <div className="modal-overlay">
          <div
            className="modal codex-custom-sort-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <div>
                <h2>
                  {t('common.shared.sort.customModalTitle')}
                </h2>
                <p className="codex-custom-sort-modal-desc">
                  {t('common.shared.sort.customModalDesc')}
                </p>
              </div>
              <button
                className="modal-close"
                onClick={() => setShowCustomSortModal(false)}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <div
                className={`codex-custom-sort-list ${
                  draggedCustomSortAccountId ? 'is-sorting' : ''
                }`}
                onMouseUp={stopCustomSortDragging}
                onMouseLeave={stopCustomSortDragging}
              >
                {customSortAccounts.map((account, index) => {
                  const isCurrent = currentAccount?.id === account.id
                  const tierBadge = getAntigravityTierBadge(account.quota)
                  const quotaDisplayItems = getQuotaDisplayItems(account)
                  const rowClass = [
                    'codex-custom-sort-row',
                    draggedCustomSortAccountId === account.id
                      ? 'is-dragging'
                      : '',
                    draggedCustomSortAccountId &&
                    draggedCustomSortAccountId !== account.id
                      ? 'is-drop-candidate'
                      : '',
                    draggedCustomSortAccountId &&
                    draggedCustomSortAccountId !== account.id &&
                    customSortDropTargetId === account.id
                      ? 'is-drop-target'
                      : '',
                  ]
                    .join(' ')
                    .trim()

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
                          title={t(
                            'common.shared.sort.dragToReorder',
                            '拖拽排序'
                          )}
                          aria-label={t(
                            'common.shared.sort.dragToReorder',
                            '拖拽排序'
                          )}
                        >
                          <GripVertical size={16} />
                        </button>
                        <span className="codex-custom-sort-index">
                          {index + 1}
                        </span>
                        <div className="codex-custom-sort-account">
                          <div className="codex-custom-sort-account-title">
                            <span
                              title={maskAccountText(account.email)}
                            >
                              {maskAccountText(account.email)}
                            </span>
                            {isCurrent && (
                              <span className="mini-tag current">
                                {t('accounts.status.current', '当前')}
                              </span>
                            )}
                            <span
                              className={`tier-badge ${tierBadge.className}`}
                              title={tierBadge.rawTier || tierBadge.label}
                            >
                              {tierBadge.label}
                            </span>
                          </div>
                          <div className="codex-custom-sort-quota-line">
                            {quotaDisplayItems.length > 0 ? (
                              quotaDisplayItems.slice(0, 2).map((item) => (
                                <span
                                  key={`${account.id}-${item.key}`}
                                  className="codex-custom-sort-quota"
                                  title={item.stale ? t('common.shared.quota.cachedRefreshFailed') : undefined}
                                >
                                  <span>{item.label}:</span>
                                  <strong className={getQuotaClass(item.percentage)}>
                                    {item.percentage}%
                                  </strong>
                                </span>
                              ))
                            ) : (
                              <span className="codex-custom-sort-quota-empty">
                                {t('common.shared.quota.noData', '暂无配额数据')}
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
                            moveCustomSortAccount(account.id, 'up')
                          }
                          disabled={index === 0}
                          title={t('common.shared.sort.moveUp', '上移')}
                          aria-label={t('common.shared.sort.moveUp', '上移')}
                        >
                          <ArrowUp size={14} />
                        </button>
                        <button
                          type="button"
                          className="folder-icon-btn"
                          onClick={() =>
                            moveCustomSortAccount(account.id, 'down')
                          }
                          disabled={index === customSortAccounts.length - 1}
                          title={t('common.shared.sort.moveDown', '下移')}
                          aria-label={t(
                            'common.shared.sort.moveDown',
                            '下移'
                          )}
                        >
                          <ArrowDown size={14} />
                        </button>
                      </div>
                    </div>
                  )
                })}
              </div>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={resetCustomSortOrder}
              >
                <RotateCw size={14} />
                {t('common.shared.sort.customReset')}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => setShowCustomSortModal(false)}
              >
                {t('common.confirm', '确认')}
              </button>
            </div>
          </div>
        </div>
      )}

      {antigravitySeamlessSwitchUnlocked && showSwitchHistoryModal && (
        <div
          className="modal-overlay"
        >
          <div className="modal modal-lg" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('accounts.switchHistory.title', '切换记录')}</h2>
              <button
                className="modal-close"
                onClick={() => {
                  if (switchHistoryClearing || switchHistoryClearConfirmOpen) return
                  setShowSwitchHistoryModal(false)
                  setSwitchHistoryClearConfirmOpen(false)
                }}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              {switchHistoryMigrating && <p role="status">{t('common.historyRestoring')}</p>}
              {switchHistoryError && (
                <div role="alert">
                  <p>{t('accounts.switchHistory.loadFailed', {
                    error: switchHistoryError === LOCAL_HISTORY_TIMEOUT ? t('common.dataQueryBusy') : switchHistoryError,
                  })}</p>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => refreshSwitchHistory(true)}>
                    {t('common.retry')}
                  </button>
                </div>
              )}
              {switchHistoryLoading && switchHistory.length === 0 ? (
                <div className="empty-state">
                  <div className="loading-spinner" style={{ width: 28, height: 28 }} />
                </div>
              ) : switchHistory.length === 0 ? (
                !switchHistoryMigrating && !switchHistoryError && (
                  <div className="empty-state" style={{ minHeight: 180 }}>
                    <p>{t('accounts.switchHistory.empty', '暂无切换记录')}</p>
                  </div>
                )
              ) : (
                <div style={{ maxHeight: 420, overflowY: 'auto', display: 'grid', gap: 10 }}>
                  {switchHistory.map((item) => (
                    <div
                      key={item.id}
                      style={{
                        border: '1px solid var(--border)',
                        borderRadius: 10,
                        padding: '10px 12px',
                        display: 'grid',
                        gap: 6,
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          justifyContent: 'space-between',
                          alignItems: 'center',
                          gap: 12,
                        }}
                      >
                        <div style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
                          {new Date(item.timestamp).toLocaleString(locale)}
                        </div>
                        <div
                          style={{
                            fontSize: 12,
                            color: item.success ? 'var(--success, #10b981)' : 'var(--danger, #ef4444)',
                          }}
                        >
                          {item.success
                            ? t('accounts.switchHistory.success', '成功')
                            : t('accounts.switchHistory.failed', '失败')}
                        </div>
                      </div>
                      <div style={{ fontWeight: 600, fontSize: 14 }}>
                        {t('accounts.switchHistory.target', {
                          email: maskAccountText(item.targetEmail) || item.targetEmail || '-',
                          defaultValue: '目标账号：{{email}}',
                        })}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                        {t('accounts.switchHistory.trigger', {
                          trigger: formatSwitchHistoryTrigger(item.triggerType),
                          defaultValue: '触发方式：{{trigger}}',
                        })}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                        {t('accounts.switchHistory.origin', {
                          origin: formatSwitchHistoryOrigin(item.triggerSource),
                          defaultValue: '触发端：{{origin}}',
                        })}
                      </div>
                      {item.triggerType === 'auto' && (
                        <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                          {t('accounts.switchHistory.autoReasonLabel', {
                            reason: formatSwitchHistoryAutoReason(item.autoSwitchReason),
                            defaultValue: '自动原因：{{reason}}',
                          })}
                        </div>
                      )}
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                        {t('accounts.switchHistory.stageResult', {
                          local: item.localOk
                            ? t('accounts.switchHistory.success', '成功')
                            : t('accounts.switchHistory.failed', '失败'),
                          seamless: item.seamlessOk
                            ? t('accounts.switchHistory.success', '成功')
                            : t('accounts.switchHistory.failed', '失败'),
                          defaultValue: '本地：{{local}} / 无感：{{seamless}}',
                        })}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                        {t('accounts.switchHistory.duration', {
                          total: item.totalDurationMs,
                          local: item.localDurationMs,
                          seamless: item.seamlessDurationMs ?? 0,
                          defaultValue: '耗时：总 {{total}}ms，本地 {{local}}ms，无感 {{seamless}}ms',
                        })}
                      </div>
                      {!item.success && (
                        <div style={{ fontSize: 12, color: 'var(--danger, #ef4444)' }}>
                          {t('accounts.switchHistory.error', {
                            stage: formatSwitchHistoryStage(item.errorStage),
                            code: item.errorCode || '-',
                            message: item.errorMessage || '-',
                            defaultValue: '失败阶段：{{stage}}（{{code}}）{{message}}',
                          })}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => {
                  setShowSwitchHistoryModal(false)
                  setSwitchHistoryClearConfirmOpen(false)
                }}
                disabled={switchHistoryClearing}
              >
                {t('common.close', '关闭')}
              </button>
              <button
                className="btn btn-danger"
                onClick={handleClearSwitchHistory}
                disabled={switchHistoryClearing || switchHistoryLoading || switchHistory.length === 0}
              >
                {switchHistoryClearing
                  ? t('common.loading', '加载中...')
                  : t('accounts.switchHistory.clear', '清空记录')}
              </button>
            </div>
          </div>
        </div>
      )}

      {antigravitySeamlessSwitchUnlocked && showSwitchHistoryModal && switchHistoryClearConfirmOpen && (
        <div
          className="modal-overlay"
        >
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('common.confirm')}</h2>
              <button
                className="modal-close"
                onClick={() => {
                  if (switchHistoryClearing) return
                  setSwitchHistoryClearConfirmOpen(false)
                }}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <p>{t('accounts.switchHistory.clearConfirm', '确定清空全部切换记录吗？')}</p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => setSwitchHistoryClearConfirmOpen(false)}
                disabled={switchHistoryClearing}
              >
                {t('common.cancel')}
              </button>
              <button
                className="btn btn-danger"
                onClick={confirmClearSwitchHistory}
                disabled={switchHistoryClearing}
              >
                {switchHistoryClearing
                  ? t('common.loading', '加载中...')
                  : t('accounts.switchHistory.clear', '清空记录')}
              </button>
            </div>
          </div>
        </div>
      )}

      {deleteConfirm && (
        <div
          className="modal-overlay"
        >
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('common.recycleBin.move')}</h2>
              <button
                className="modal-close"
                onClick={() => {
                  if (deleting) return
                  setDeleteConfirm(null)
                  setDeleteConfirmError(null)
                }}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage message={deleteConfirmError} scrollKey={deleteConfirmErrorScrollKey} />
              <p>{t('common.recycleBin.confirmMove', { count: deleteConfirm.ids.length })}</p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => {
                  setDeleteConfirm(null)
                  setDeleteConfirmError(null)
                }}
                disabled={deleting}
              >
                {t('common.cancel')}
              </button>
              <button
                className="btn btn-danger"
                onClick={confirmDelete}
                disabled={deleting}
              >
                {deleting ? t('common.processing') : t('common.recycleBin.move')}
              </button>
            </div>
          </div>
        </div>
      )}

      {tagDeleteConfirm && (
        <div
          className="modal-overlay"
        >
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h2>{t('common.confirm')}</h2>
              <button
                className="modal-close"
                onClick={() => {
                  if (deletingTag) return
                  setTagDeleteConfirm(null)
                  setTagDeleteConfirmError(null)
                }}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              <ModalErrorMessage message={tagDeleteConfirmError} scrollKey={tagDeleteConfirmErrorScrollKey} />
              <p>
                {t('accounts.confirmDeleteTag', {
                  tag: tagDeleteConfirm.tag,
                  count: tagDeleteConfirm.count,
                  defaultValue: '确认删除标签 "{{tag}}" 吗？该标签将从 {{count}} 个账号中移除。',
                })}
              </p>
            </div>
            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={() => {
                  setTagDeleteConfirm(null)
                  setTagDeleteConfirmError(null)
                }}
                disabled={deletingTag}
              >
                {t('common.cancel')}
              </button>
              <button
                className="btn btn-danger"
                onClick={confirmDeleteTag}
                disabled={deletingTag}
              >
                {deletingTag ? t('common.processing', '处理中...') : t('common.confirm')}
              </button>
            </div>
          </div>
        </div>
      )}

      {methodsAccount && (
        <AntigravityQuotaMethodsDialog
          key={methodsAccount.id}
          account={methodsAccount}
          subject={maskAccountText(methodsAccount.email)}
          onClose={() => setQuotaMethodsId(null)}
        />
      )}

      {/* Quota Details Modal */}
      {showQuotaModal &&
        (() => {
          const account = accounts.find((a) => a.id === showQuotaModal)
          if (!account) return null
          const previous = previousQuotaTime(account)
          const issue = quotaIssue(account)
          const tierBadge = getAntigravityTierBadge(account.quota)
          const tierClass =
            tierBadge.tier === 'PRO' || tierBadge.tier === 'ULTRA'
              ? 'pill-success'
              : 'pill-secondary'

          return (
            <div
              className="modal-overlay"
            >
              <div
                className="modal modal-lg"
                onClick={(e) => e.stopPropagation()}
              >
                <div className="modal-header">
                  <h2>{t('modals.quota.title')}</h2>
                  <div className="badges">
                    <span className={`pill ${tierClass}`} title={tierBadge.rawTier || tierBadge.label}>{tierBadge.label}</span>
                    {tierBadge.tier === 'UNKNOWN' && isAntigravityUnifiedOAuth(account) && (
                      <span className="pill pill-secondary" title={t('accounts.badge.unifiedAuthTitle')}>
                        {t('accounts.badge.unifiedAuth')}
                      </span>
                    )}
                  </div>
                  <button
                    className="modal-close"
                    onClick={() => setShowQuotaModal(null)}
                    aria-label={t('common.close')}
                  >
                    <X size={20} />
                  </button>
                </div>
                <div className="modal-body">
                  {issue?.kind === 'temporary' ? (
                    <div className="antigravity-error-actions" role="status">
                      <span className="antigravity-query-time">{t(issue.key)}{previous ? ' · ' + t('common.shared.quota.lastSuccessfulQuery', { time: formatDate(previous) }) : ''}</span>
                      <button type="button" className="btn btn-secondary" onClick={() => {
                        setShowQuotaModal(null)
                        setShowErrorModal(account.id)
                      }}>{t('accounts.actions.viewError')}</button>
                    </div>
                  ) : previous ? <DiagnosticStatus title={t('common.shared.quota.lastSuccessfulQuery', { time: formatDate(previous) })} /> : null}
                  {(() => {
                    const quotaDisplayItems = getQuotaDisplayItems(account)
                    if (quotaDisplayItems.length === 0) {
                      return (
                        <div className="empty-state-small">
                          {isAntigravityQuotaUnsupported(account) ? t('accounts.agyQuota.unsupported') : t('overview.noQuotaData')}
                        </div>
                      )
                    }
                    return (
                      <div className="quota-list">
                        {quotaDisplayItems.map((item) => (
                          <div key={item.key} className="quota-card">
                            <h4>{item.label}</h4>
                            <div className="quota-value-row">
                              <span
                                className={`quota-value ${getQuotaClass(item.percentage)}`}
                              >
                                {item.percentage}%
                              </span>
                            </div>
                            <div className="quota-bar">
                              <div
                                className={`quota-fill ${getQuotaClass(item.percentage)}`}
                                style={{
                                  width: `${Math.min(100, item.percentage)}%`
                                }}
                              ></div>
                            </div>
                            <div className="quota-reset-info">
                              {item.stale && !previous && <p>{t('common.shared.quota.cachedRefreshFailed')}</p>}
                              <p>
                                <strong>{t('modals.quota.resetTime')}:</strong>{' '}
                                {formatResetTimeDisplay(item.resetTime, t, countdownNowMs)}
                              </p>
                            </div>
                          </div>
                        ))}
                      </div>
                    )
                  })()}

                </div>
                <div className="modal-footer antigravity-query-footer">
                  <button type="button" className="btn btn-secondary" onClick={() => { setShowQuotaModal(null); setQuotaMethodsId(account.id) }}>
                    {t('accounts.agyQuota.methods')}
                  </button>
                  <button
                    className="btn btn-secondary"
                    onClick={() => setShowQuotaModal(null)}
                  >
                    {t('common.close')}
                  </button>
                  <button
                    className="btn btn-primary"
                    disabled={refreshing.has(account.id)}
                    onClick={() => void handleRefresh(account.id)}
                  >
                    {refreshing.has(account.id) ? (
                      <div className="loading-spinner small" />
                    ) : (
                      <RefreshCw size={16} />
                    )}
                    {t('common.refresh')}
                  </button>
                </div>
              </div>
            </div>
          )
        })()}

      {/* Error Details Modal */}
      {showErrorModal &&
        (() => {
          const account = accounts.find((a) => a.id === showErrorModal)
          if (!account) return null
          const errorInfo = getAntigravityQuotaRefreshError(account)
          const agyCheck = account.agy_quota_check
          const agyError = agyCheck?.error
          const cli = agyError?.cli
          const cliIssue = [errorInfo?.reason, agyError?.reason].find(reason =>
            reason && /^ANTIGRAVITY_(UNIFIED|QUOTA)_CLI_(OUTDATED|REQUIRED)$/.test(reason))
          const reasonKey = quotaIssue(account)?.key
          const previous = previousQuotaTime(account)
          const errorTime = errorInfo?.timestamp ?? (agyCheck && agyError ? agyCheck.started_at / 1_000_000 : undefined)
          const tierBadge = getAntigravityTierBadge(account.quota)
          const maskedEmail = maskAccountText(account.email)
          const clipboardText = agyError?.detail ?? (errorInfo?.reason === 'ANTIGRAVITY_QUOTA_LEGACY_EMPTY'
            ? undefined
            : errorInfo?.message.trim())
          return (
            <div
              className="modal-overlay"
            >
              <div
                className="modal antigravity-error-modal"
                onClick={(e) => e.stopPropagation()}
              >
                <div className="modal-header">
                  <div className="antigravity-error-modal-heading">
                    <span className="antigravity-error-modal-icon" aria-hidden="true">
                      <CircleAlert size={16} />
                    </span>
                    <h2>{t('modals.errors.title')}</h2>
                  </div>
                  <button
                    type="button"
                    className="modal-close"
                    onClick={() => setShowErrorModal(null)}
                    aria-label={t('common.close')}
                  >
                    <X size={20} />
                  </button>
                </div>
                <div className="modal-body">
                  {!errorInfo && !agyError ? (
                    <div className="empty-state-small">
                      {t('modals.errors.empty')}
                    </div>
                  ) : (
                    <div className="antigravity-error-detail">
                      <div className="antigravity-error-detail-meta">
                        <div className="antigravity-error-account-row">
                          <span className="antigravity-error-meta-label">
                            {t('modals.errors.account')}
                          </span>
                          <span className="antigravity-error-account-email" title={maskedEmail}>
                            {maskedEmail}
                          </span>
                          <span
                            className={`tier-badge ${tierBadge.className}`}
                            title={tierBadge.rawTier || tierBadge.label}
                          >
                            {tierBadge.label}
                          </span>
                        </div>
                        {(errorInfo?.code || errorTime != null) && (
                          <div className="antigravity-error-meta-items">
                            {errorInfo?.code && (
                              <span className="antigravity-error-meta-chip">
                                {t('modals.errors.code')}: {errorInfo.code}
                              </span>
                            )}
                            {errorTime != null && (
                              <span className="antigravity-error-meta-time">
                                {t('modals.errors.time')}: {formatDate(errorTime)}
                              </span>
                            )}
                          </div>
                        )}
                      </div>
                      <DiagnosticStatus title={t(reasonKey ?? (agyError ? 'accounts.agyQuota.queryFailed' : 'common.shared.quota.queryFailed'))}>
                        {previous ? t('common.shared.quota.lastSuccessfulQuery', { time: formatDate(previous) }) : null}
                      </DiagnosticStatus>
                      {cliIssue && !agyCheck?.fallback_succeeded && (
                        <div className="antigravity-oauth-prepare-error">
                          <span>{t(cliIssue.endsWith('_OUTDATED') ? 'accounts.agyQuota.cliOutdated' : 'accounts.agyQuota.cliRequired')}</span>
                          <AntigravityCliUpgradeAction key={account.id} onReady={() => void handleRefresh(account.id)} />
                        </div>
                      )}
                      {cli && (
                        <DiagnosticText label={t('accounts.agyQuota.cliDiagnostic')} text={formatAgyCliDiagnostic(cli, t)} />
                      )}
                      {agyError?.detail && (
                        <DiagnosticText text={agyError.detail} label={t(account.direct_quota ? 'accounts.agyQuota.directRisk' : 'accounts.agyQuota.cliOutput')} />
                      )}
                      <AntigravityErrorActions accountId={account.id} message={clipboardText}
                        validationUrl={agyError?.validation_url ?? errorInfo?.validation_url}
                        appealUrl={agyError?.appeal_url} />
                      {agyCheck?.fallback_succeeded && (
                        <DiagnosticStatus title={t('accounts.agyQuota.legacySource')} success />
                      )}
                    </div>
                  )}
                </div>
                <div className="modal-footer antigravity-query-footer">
                  <button type="button" className="btn btn-secondary" onClick={() => { setShowErrorModal(null); setQuotaMethodsId(account.id) }}>
                    {t('accounts.agyQuota.methods')}
                  </button>
                  <button type="button" className="btn btn-secondary" onClick={() => setShowErrorModal(null)}>
                    {t('common.close')}
                  </button>
                  <button type="button" className="btn btn-primary" disabled={refreshing.has(account.id)}
                    onClick={() => { setShowErrorModal(null); void handleRefresh(account.id) }}>
                    {t('common.retry')}
                  </button>
                </div>
              </div>
            </div>
          )
        })()}

      {/* Verification Error Modal (verification_required / tos_violation) */}
      {showVerificationErrorModal &&
        (() => {
          const account = accounts.find((a) => a.id === showVerificationErrorModal)
          if (!account) return null
          const vReason = accountVerificationReason(account, verificationStatusMap)
          const cliError = account.agy_quota_check?.error
          const currentDenial = [cliError?.reason, account.quota_error?.reason].some(reason =>
            reason === 'TOS_VIOLATION' || reason === 'VALIDATION_REQUIRED')
          const vDetail = currentDenial ? undefined : verificationDetailMap[account.id]
          const isTos = vReason === 'tos_violation'
          const title = isTos
            ? t('wakeup.errorUi.tosViolationTitle', 'TOS 违规')
            : t('wakeup.errorUi.verificationRequiredTitle', '需要验证')

          const validationUrl = isTos ? undefined : resolveValidationUrl(account)
          const appealUrl = isTos ? cliError?.appeal_url || vDetail?.appealUrl : undefined
          const lastMessage = (currentDenial && cliError?.detail) || vDetail?.lastMessage || account.quota_error?.message
          const lastErrorCode = vDetail?.lastErrorCode || account.quota_error?.code
          const tierBadge = getAntigravityTierBadge(account.quota)
          const maskedEmail = maskAccountText(account.email)

          return (
            <div
              className="modal-overlay"
            >
              <div
                className="modal antigravity-error-modal"
                onClick={(e) => e.stopPropagation()}
              >
                <div className="modal-header">
                  <div className="antigravity-error-modal-heading">
                    <span className="antigravity-error-modal-icon" aria-hidden="true">
                      <CircleAlert size={16} />
                    </span>
                    <h2>{t('modals.errors.title')}</h2>
                  </div>
                  <button
                    type="button"
                    className="modal-close"
                    onClick={() => setShowVerificationErrorModal(null)}
                    aria-label={t('common.close')}
                  >
                    <X size={20} />
                  </button>
                </div>
                <div className="modal-body">
                  <div className="antigravity-error-detail">
                    <div className="antigravity-error-detail-meta">
                      <div className="antigravity-error-account-row">
                        <span className="antigravity-error-meta-label">
                          {t('modals.errors.account')}
                        </span>
                        <span className="antigravity-error-account-email" title={maskedEmail}>
                          {maskedEmail}
                        </span>
                        <span
                          className={`tier-badge ${tierBadge.className}`}
                          title={tierBadge.rawTier || tierBadge.label}
                        >
                          {tierBadge.label}
                        </span>
                      </div>
                      {lastErrorCode && (
                        <div className="antigravity-error-meta-items">
                          <span className="antigravity-error-meta-chip">
                            {t('wakeup.errorUi.errorCode', { code: lastErrorCode })}
                          </span>
                        </div>
                      )}
                    </div>
                    <DiagnosticStatus title={title} />
                    {lastMessage && <DiagnosticText label={t('common.diagnosticOriginal')} text={lastMessage} />}
                    <AntigravityErrorActions accountId={account.id} message={lastMessage}
                      validationUrl={validationUrl} appealUrl={appealUrl} />
                    {!lastMessage && !validationUrl && !appealUrl && (
                      <div className="empty-state-small">
                        {t('modals.errors.empty', '暂无验证详情')}
                      </div>
                    )}
                  </div>
                </div>
                <div className="modal-footer antigravity-error-modal-footer">
                  <button
                    className="btn btn-secondary"
                    onClick={() => setShowVerificationErrorModal(null)}
                  >
                    {t('common.close')}
                  </button>
                </div>
              </div>
            </div>
          )
        })()}

      {/* 标签编辑弹窗 */}
      <TagEditModal
        isOpen={!!showTagModal}
        initialTags={accounts.find((acc) => acc.id === showTagModal)?.tags || []}
        initialNotes={accounts.find((acc) => acc.id === showTagModal)?.notes ?? ''}
        availableTags={availableTags}
        onClose={() => setShowTagModal(null)}
        onSave={handleSaveTags}
      />

      {(editingAccountNoteId || oauthAccountNoteMode) && (
        <AccountNoteDialog
          activeAccountNoteEmail={oauthAccountNoteMode ? pendingOAuthEmailInput : activeAccountNoteEmail}
          activeAccountNoteForm={activeAccountNoteForm}
          accountNoteReadStatus={accountNoteReadStatus}
          accountNoteError={accountNoteError}
          accountNoteErrorScrollKey={accountNoteErrorScrollKey}
          accountNoteFieldError={accountNoteFieldError}
          accountNoteCopiedKey={accountNoteCopiedKey}
          accountNotePasswordVisible={accountNotePasswordVisible}
          accountNoteSecretVisible={accountNoteSecretVisible}
          accountNoteMfaPickerOpen={accountNoteMfaPickerOpen}
          accountNoteOtpToken={accountNoteOtpToken}
          accountNoteMailPreview={accountNoteMailPreview}
          accountNoteMailPreviewError={accountNoteMailPreviewError}
          accountNoteMailPreviewLoading={accountNoteMailPreviewLoading}
          closeAccountNoteModal={closeAccountNoteModal}
          copyAccountNoteValue={copyAccountNoteValue}
          fetchAccountNoteMailPreviewForUrl={fetchAccountNoteMailPreviewForUrl}
          handleSaveAccountNote={handleSaveAccountNote}
          mfaTimeRemaining={mfaTimeRemaining}
          pendingOAuthEmailError={pendingOAuthEmailError}
          retryAccountNoteRead={retryAccountNoteRead}
          savedMfaRecords={savedMfaRecords}
          savingAccountNote={savingAccountNote}
          setAccountNoteMfaPickerOpen={setAccountNoteMfaPickerOpen}
          setAccountNotePasswordVisible={setAccountNotePasswordVisible}
          setAccountNoteSecretVisible={setAccountNoteSecretVisible}
          setSavedMfaRecords={setSavedMfaRecords}
          updateEditingAccountNoteForm={updateEditingAccountNoteForm}
          displayEmail={activeAccountNoteEmail}
          descriptionEmail={maskAccountText(activeAccountNoteEmail)}
          onEmailChange={oauthAccountNoteMode ? (value) => {
            setPendingOAuthEmailInput(value)
            setPendingOAuthEmailError(null)
          } : undefined}
        />
      )}

      {/* 文件损坏弹窗 */}
      {fileCorruptedError && (
        <FileCorruptedModal
          error={fileCorruptedError}
          onClose={() => setFileCorruptedError(null)}
        />
      )}
    </>
  );
}
