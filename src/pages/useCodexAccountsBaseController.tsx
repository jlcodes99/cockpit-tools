import { listen as listenAccountImport } from '@tauri-apps/api/event';
import { useActiveGroupTab } from "../hooks/useActiveGroupTab";
import { useAccountGroupRevisionSync } from "../hooks/useAccountGroupRevisionSync";
import { useDurableUiBooleanSetting, useDurableUiSetting } from "../hooks/useDurableUiSetting";
import { previewDurableUiSetting } from "../utils/durableUiSettings";
import { useAccountsOverviewFilterState } from "../hooks/useAccountsOverviewFilterState";
import { useAccountFormLoad } from "../hooks/useAccountFormLoad";
import { loadSavedMfaRecords, subscribeMfaVault } from "../services/mfaRecoveryService";
import { CODEX_RESET_CREDIT_DETAILS_REQUEST, getPendingCodexResetCreditDetails, clearPendingCodexResetCreditDetails } from '../utils/codexResetCreditNavigation';
import { prepareCodexServiceJoins } from "../utils/codexServiceJoin";
import { chatGptPlanErrorKey, listChatGptPlanAccounts } from "../services/chatgptPlanService";
import { implicitCodexServiceAccountIds } from "../utils/chatgptPlanOverview";
import { canChooseCodexServiceAuthorization } from "../utils/codexAccountServiceNavigation";
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { subscribeCodexLocalAccessStateUpdates } from "../utils/codexLocalAccessStateUpdates";
import { refreshCodexQuotaWithFeedback } from "../utils/codexQuotaRefreshFeedback";
import { useState, useEffect, useRef, useMemo, useCallback } from "react";
import { Download, Copy, Check, Eye, EyeOff, FileText, FolderOpen } from "lucide-react";
import { readCodexAccountForEditing, useCodexAccountStore } from "../stores/useCodexAccountStore";
import { useCodexInstanceStore } from "../stores/useCodexInstanceStore";
import * as codexService from "../services/codexService";
import { codexResetCreditDetails } from "../services/codexResetCreditService";
import * as codexInstanceService from "../services/codexInstanceService";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { ExportJsonPreview } from "../components/ExportJsonModal";
import { useModalErrorState } from "../components/ModalErrorMessage";
import { type CodexAccountGroup, assignAccountsToCodexGroup, getCodexAccountGroups } from "../services/codexAccountGroupService";
import { formatCodexResetTime, formatCodexResetTimeAbsolute, isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexChatgptPlanAccount, isCodexOpaqueAccessTokenOnlyAccount, isCodexPendingOAuthAccount, isCodexWebSessionAccount, type CodexBatchDeleteJobStatus, type CodexResetCredit, type CodexResetCreditConfirmation } from "../types/codex";
import { buildCodexAccountPresentation } from "../presentation/platformAccountPresentation";
import { readCodexImportSyncApiService, writeCodexImportSyncApiService } from "../utils/codexImportPreferences";
import { CODEX_OPEN_ADD_ACCOUNT_EVENT, takePendingCodexOpenAddAccountRequest, type CodexOAuthBindingRetryDetail, type CodexOpenAddAccountDetail } from "../utils/codexAddAccountRequest";
import { UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import type { CodexTab } from "../components/CodexOverviewTabsHeader";
import { type CodexWakeupTestOpenRequest } from "../components/codex/CodexWakeupContent";
import { useProviderAccountsPage } from "../hooks/useProviderAccountsPage";
import { setActiveGroupTab } from "../services/platformGroupService";
import { usePlatformRuntimeSupport } from "../hooks/usePlatformRuntimeSupport";
import { parseCodexLoginSecret } from "../utils/codexLoginOtp";
import { useLaunchTerminalOptions } from "../hooks/useLaunchTerminalOptions";
import type { SingleSelectFilterOption } from "../components/SingleSelectFilterDropdown";
import type { CodexAccount } from "../types/codex";
import type { CodexLocalAccessState } from "../types/codexLocalAccess";
import { CODEX_API_SERVICE_BIND_ID, type InstanceDefaults } from "../types/instance";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { CODEX_CUSTOM_SORT_ACTIVE_KEY } from "../utils/codexAccountOverview";
import { useSponsorStore } from "../stores/useSponsorStore";
import { buildCodexExportContent, buildCodexExportFileNameBase, hasCodexExportAgentIdentity, hasCodexExportSensitiveNotes, type CodexExportFormat } from "../utils/codexExportFormats";
import { readAccountsOverviewFilterPersistenceEnabled, readAccountsOverviewFilterStringArray, resolveAccountSortMode } from "../utils/accountsOverviewFilterPersistence";
import type { MfaRecord } from "../utils/mfaVault";
import { findFirstMailVerificationCode } from "../utils/mailVerificationCode";
import { buildCodexAccountNoteForm, buildExportFileName, CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY, CODEX_FILTER_PERSISTENCE_SCOPE, CODEX_HIDE_RELAY_QUOTA_LEGACY_KEY, CODEX_LOCAL_ACCESS_ADDRESS_KIND_KEY, CODEX_LOCAL_ACCESS_EXPANDED_KEY, CODEX_OVERVIEW_LAYOUT_MODE_KEY, EMPTY_CODEX_ACCOUNT_NOTE_FORM, FILTER_TYPES_FIELD, getCodexAccountNoteTitle, getDirectoryPath, GROUP_FILTER_FIELD, hasCodexAccountNoteDetails, hasCodexAccountNoteFormDetails, isHttpLikeUrl, joinFilePath, normalizeCodexOverviewLayoutMode, normalizeHttpBaseUrl, normalizeLocalAccessAddressKind, persistLocalAccessAddressKind, SEARCH_QUERY_FIELD, shouldAutoHideBatchDeleteJob, type CodexAccountNoteFieldErrors, type CodexAccountNoteFormState, type CodexAccountNoteMailPreviewSnapshot, type CodexAccountNoteMailPreviewState, type CodexBatchImportFilter, type CodexCliLaunchModalState, type CodexOverviewGeneralConfig, type CodexOverviewLayoutMode } from "./codexAccountsControllerModel";
import { matchesCodexBatchImportQuota } from "../utils/codexBatchImportQueue";

/** 封装 useCodexAccountsPageController 的 useCodexAccountsBaseController 业务域状态与动作。 */
export function useCodexAccountsBaseController() {
  const isMacOS = usePlatformRuntimeSupport("macos-only");
    const isWindows = usePlatformRuntimeSupport("windows-only");
    const isCliLaunchSupported = isMacOS || isWindows;
    const sponsorModule = useSponsorStore((state) => state.state.sponsorModule);
    const fetchSponsorState = useSponsorStore((state) => state.fetchState);
    const [activeTab, setActiveTab] = useState<CodexTab>("overview");
    const [wakeupPresetManagerSignal, setWakeupPresetManagerSignal] = useState(0);
    const [fullQuotaWakeupOpenRequest, setFullQuotaWakeupOpenRequest] =
      useState<CodexWakeupTestOpenRequest | null>(null);
    const fullQuotaWakeupOpenSignalRef = useRef(0);
    const untaggedKey = "__untagged__";
    const [filterTypes, setFilterTypes] = useAccountsOverviewFilterState<string[]>(CODEX_FILTER_PERSISTENCE_SCOPE, FILTER_TYPES_FIELD, () =>
      readAccountsOverviewFilterPersistenceEnabled(CODEX_FILTER_PERSISTENCE_SCOPE)
        ? readAccountsOverviewFilterStringArray(
            CODEX_FILTER_PERSISTENCE_SCOPE,
            FILTER_TYPES_FIELD,
          )
        : [],
    );
    const [exportFormat, setExportFormat] =
      useState<CodexExportFormat>("cockpit_tools");
    const [includeExportSensitiveNotes, setIncludeExportSensitiveNotes] =
      useState(false);
    const [exportFileNameBase, setExportFileNameBase] =
      useState("codex_accounts");
    const [formattedExportJsonCopied, setFormattedExportJsonCopied] =
      useState(false);
    const [formattedSavingExportJson, setFormattedSavingExportJson] =
      useState(false);
    const [formattedExportSavedPath, setFormattedExportSavedPath] = useState<
      string | null
    >(null);
    const [
      formattedExportSavedPathIsDirectory,
      setFormattedExportSavedPathIsDirectory,
    ] = useState(false);
    const [formattedExportPathCopied, setFormattedExportPathCopied] =
      useState(false);
    const [formattedBatchSavingExportJson, setFormattedBatchSavingExportJson] =
      useState(false);
    const [formattedSavingExportDocumentId, setFormattedSavingExportDocumentId] =
      useState<string | null>(null);
    const {
      message: exportModalError,
      scrollKey: exportModalErrorScrollKey,
      report: reportExportModalError,
      clear: clearExportModalError,
    } = useModalErrorState();

    // ─── Codex 账号分组 ────────────────────────────────────────────
    const [codexGroups, setCodexGroups] = useState<CodexAccountGroup[]>([]);
    const [groupFilter, setGroupFilter] = useAccountsOverviewFilterState<string[]>(CODEX_FILTER_PERSISTENCE_SCOPE, GROUP_FILTER_FIELD, () =>
      readAccountsOverviewFilterPersistenceEnabled(CODEX_FILTER_PERSISTENCE_SCOPE)
        ? readAccountsOverviewFilterStringArray(
            CODEX_FILTER_PERSISTENCE_SCOPE,
            GROUP_FILTER_FIELD,
          )
        : [],
    );
    const [codexGroupsReady, setCodexGroupsReady] = useState(false);
    const activeGroupId = useActiveGroupTab("codex", codexGroupsReady ? codexGroups : undefined);
    const setActiveGroupId = useCallback((groupId: string | null) => {
      setActiveGroupTab("codex", groupId);
    }, []);
    const [showCodexGroupModal, setShowCodexGroupModal] = useState(false);
    const [showAddToCodexGroupModal, setShowAddToCodexGroupModal] =
      useState(false);
    const [groupQuickAddGroupId, setGroupQuickAddGroupId] = useState<
      string | null
    >(null);
    const [codexAddTargetGroupId, setCodexAddTargetGroupId] = useState<
      string | null
    >(null);
    const [batchImportTargetGroupId, setBatchImportTargetGroupId] = useState<
      string | null
    >(null);
    const [groupDeleteConfirm, setGroupDeleteConfirm] = useState<{
      id: string;
      name: string;
    } | null>(null);
    const {
      message: groupDeleteError,
      scrollKey: groupDeleteErrorScrollKey,
      set: setGroupDeleteError,
    } = useModalErrorState();
    const [deletingGroup, setDeletingGroup] = useState(false);
    const [refreshingGroupId, setRefreshingGroupId] = useState<string | null>(
      null,
    );
    const [refreshingSubscriptionAccountId, setRefreshingSubscriptionAccountId] =
      useState<string | null>(null);
    const [resettingResetCreditAccountId, setResettingResetCreditAccountId] =
      useState<string | null>(null);
    const [resetCreditConfirmAccountId, setResetCreditConfirmAccountId] =
      useState<string | null>(null);
    const [resetCreditConfirmSnapshot, setResetCreditConfirmSnapshot] =
      useState<CodexResetCreditConfirmation | null>(null);
    const [resetCreditConfirmSelectedId, setResetCreditConfirmSelectedId] = useState("");
    const [resetCreditConfirmLoading, setResetCreditConfirmLoading] =
      useState(false);
    const resetCreditConfirmRequestSeqRef = useRef(0);
    const [resetCreditConfirmActionLocked, setResetCreditConfirmActionLocked] =
      useState(false);
    const {
      message: resetCreditConfirmError,
      scrollKey: resetCreditConfirmErrorScrollKey,
      set: setResetCreditConfirmError,
    } = useModalErrorState();
    const [removingGroupAccountIds, setRemovingGroupAccountIds] = useState<
      Set<string>
    >(new Set());
    const [localAccessState, setLocalAccessState] =
      useState<CodexLocalAccessState | null>(null);
    const localAccessStateRequestSeqRef = useRef(0);
    const [showLocalAccessModal, setShowLocalAccessModal] = useState(false);
    const [showLocalAccessHealthModal, setShowLocalAccessHealthModal] =
      useState(false);
    const [localAccessHealthActionBusy, setLocalAccessHealthActionBusy] =
      useState(false);
    const [localAccessModalMode, setLocalAccessModalMode] = useState<
      "panel" | "members"
    >("panel");
    const [localAccessSaving, setLocalAccessSaving] = useState(false);
    const [addingLocalAccessAccountId, setAddingLocalAccessAccountId] = useState<
      string | null
    >(null);
    const [localAccessStarting, setLocalAccessStarting] = useState(false);
    const [syncImportedToApiService, setSyncImportedToApiService] = useState(
      readCodexImportSyncApiService,
    );
    const [importApiServiceGuideCount, setImportApiServiceGuideCount] = useState<
      number | null
    >(null);
    const [externalImportSyncError, setExternalImportSyncError] = useState<
      string | null
    >(null);
    const [localAccessRefreshing, setLocalAccessRefreshing] = useState(false);
    const [localAccessSidecarRestarting, setLocalAccessSidecarRestarting] =
      useState(false);
    const [showLocalAccessHideConfirm, setShowLocalAccessHideConfirm] =
      useState(false);
    const [localAccessHideSubmitting, setLocalAccessHideSubmitting] =
      useState(false);
    const [localAccessCopiedField, setLocalAccessCopiedField] = useState<
      "baseUrl" | "apiKey" | null
    >(null);
    const [localAccessKeyVisible, setLocalAccessKeyVisible] = useState(false);
    const localAccessAddressKind = normalizeLocalAccessAddressKind(
      useDurableUiSetting(CODEX_LOCAL_ACCESS_ADDRESS_KIND_KEY),
    );
    const setLocalAccessAddressKind = persistLocalAccessAddressKind;
    const [localAccessEntryVisible, setLocalAccessEntryVisible] = useState(true);
    const [localAccessLaunchCurrent, setLocalAccessLaunchCurrent] =
      useState(false);
    const [showLocalAccessQuotaStatsModal, setShowLocalAccessQuotaStatsModal] =
      useState(false);
    const [localAccessDetailsExpanded, setLocalAccessDetailsExpanded] =
      useDurableUiBooleanSetting(CODEX_LOCAL_ACCESS_EXPANDED_KEY);
    const ensureLocalAccessEntryVisible = useCallback(async () => {
      if (localAccessEntryVisible) return;
      await invoke("set_codex_local_access_entry_visible", { enabled: true });
      setLocalAccessEntryVisible(true);
      window.dispatchEvent(new Event("codex-local-access-state-updated"));
      window.dispatchEvent(new Event("config-updated"));
    }, [localAccessEntryVisible]);
    const handleExternalImportedAccounts = useCallback(
      async (accountIds: string[]) => {
        setExternalImportSyncError(null);
        if (!readCodexImportSyncApiService()) return;
        try {
          accountIds = implicitCodexServiceAccountIds(accountIds, await listChatGptPlanAccounts());
          if (!accountIds.length) return;
          const result =
            await codexLocalAccessService.appendCodexLocalAccessAccounts(
              accountIds,
            );
          setLocalAccessState(result.state);
          if (result.syncedAccountIds.length > 0) {
            await ensureLocalAccessEntryVisible();
            setImportApiServiceGuideCount(result.syncedAccountIds.length);
          }
        } catch (error) {
          setExternalImportSyncError(String(error).replace(/^Error:\s*/, ""));
        }
      },
      [ensureLocalAccessEntryVisible],
    );

    const reloadCodexGroups = useCallback(async () => {
      // 分组文件也可能被导入流程直接改写，这里始终以磁盘为准。
      setCodexGroups(await getCodexAccountGroups(true));
      setCodexGroupsReady(true);
    }, []);

    // 导出 Cockpit Tools 格式时把分组（文件夹）名称一并写入，导入端据此恢复归类（#2213）。
    const codexExportAccountGroupNames = useMemo(() => {
      const names: Record<string, string> = {};
      for (const group of codexGroups) {
        const name = group.name?.trim();
        if (!name) continue;
        for (const accountId of group.accountIds) {
          if (accountId && !names[accountId]) {
            names[accountId] = name;
          }
        }
      }
      return names;
    }, [codexGroups]);

    const codexAddTargetGroup = useMemo(() => {
      if (!codexAddTargetGroupId) return null;
      return (
        codexGroups.find((group) => group.id === codexAddTargetGroupId) ?? null
      );
    }, [codexAddTargetGroupId, codexGroups]);

    const resolveValidCodexGroupId = useCallback(
      (groupId?: string | null) => {
        const normalized = groupId?.trim();
        if (!normalized) return null;
        return codexGroups.some((group) => group.id === normalized)
          ? normalized
          : null;
      },
      [codexGroups],
    );

    const assignCodexAccountsToTargetGroup = useCallback(
      async (
        targetAccounts: Array<Pick<CodexAccount, "id"> | null | undefined>,
        targetGroupId = codexAddTargetGroupId,
      ) => {
        const resolvedGroupId = resolveValidCodexGroupId(targetGroupId);
        if (!resolvedGroupId) return !targetGroupId;

        const accountIds = Array.from(
          new Set(
            targetAccounts
              .map((account) => account?.id?.trim())
              .filter((id): id is string => Boolean(id)),
          ),
        );
        if (accountIds.length === 0) return false;

        const assigned = await assignAccountsToCodexGroup(resolvedGroupId, accountIds);
        await reloadCodexGroups();
        return Boolean(assigned);
      },
      [codexAddTargetGroupId, reloadCodexGroups, resolveValidCodexGroupId],
    );

    useAccountGroupRevisionSync("codex", reloadCodexGroups);

    const toggleGroupFilterValue = useCallback((groupId: string) => {
      setGroupFilter((prev) => {
        if (prev.includes(groupId)) return prev.filter((id) => id !== groupId);
        return [...prev, groupId];
      });
    }, []);

    const clearGroupFilter = useCallback(() => {
      setGroupFilter([]);
    }, []);

    /** Drop stale group filter IDs after groups are loaded (not on empty initial state). */
    useEffect(() => {
      if (!codexGroupsReady) return;
      const validIds = new Set(codexGroups.map((group) => group.id));
      setGroupFilter((prev) => {
        if (prev.length === 0) return prev;
        const next = prev.filter((id) => validIds.has(id));
        return next.length === prev.length ? prev : next;
      });
    }, [codexGroups, codexGroupsReady]);

    const overviewLayoutMode =
      normalizeCodexOverviewLayoutMode(useDurableUiSetting(CODEX_OVERVIEW_LAYOUT_MODE_KEY)) ?? "grid";
    const [hideRelayQuota, setHideRelayQuota] = useState(true);
    const store = useCodexAccountStore();
    const codexInstanceStore = useCodexInstanceStore();
    const [cliLaunchingAccountId, setCliLaunchingAccountId] = useState<
      string | null
    >(null);
    const [cliLaunchModal, setCliLaunchModal] =
      useState<CodexCliLaunchModalState | null>(null);
    const codexCliInstanceDefaultsRef = useRef<InstanceDefaults | null>(null);
    const { terminalOptions, selectedTerminal, setSelectedTerminal } =
      useLaunchTerminalOptions(isCliLaunchSupported);
    const closeCliLaunchModal = useCallback(() => {
      setCliLaunchModal(null);
      setCliLaunchingAccountId(null);
    }, []);
    const [cockpitApiPanelAccountId, setCockpitApiPanelAccountId] = useState<
      string | null
    >(null);
    const [apiKeyUsageDetailAccountId, setApiKeyUsageDetailAccountId] = useState<
      string | null
    >(null);
    const [quotaErrorDetail, setQuotaErrorDetail] = useState<{
      accountName: string;
      accountId?: string;
      timestamp?: number;
      title?: string;
      summary?: string;
      reauthorizeAccountId?: string;
      message: string;
    } | null>(null);
    const [accountNotePausedForReauth, setAccountNotePausedForReauth] = useState(false);
    const [editingAccountNoteId, setEditingAccountNoteId] = useState<
      string | null
    >(null);
    // The editor and its baseline initially share the same immutable form.
    // Use a fresh object for every read, even when reopening the same account.
    const noteEditRef = useRef<{
      id: string;
      original: CodexAccountNoteFormState;
      saving: boolean;
    } | null>(null);
    const [editingAccountNoteForm, setEditingAccountNoteForm] =
      useState<CodexAccountNoteFormState>(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
    const [accountNoteFieldErrors, setAccountNoteFieldErrors] =
      useState<CodexAccountNoteFieldErrors>({});
    const [accountNoteSecretVisible, setAccountNoteSecretVisible] =
      useState(false);
    const [accountNotePasswordVisible, setAccountNotePasswordVisible] =
      useState(false);
    const [accountNoteCopiedKey, setAccountNoteCopiedKey] = useState<
      string | null
    >(null);
    // A new dialog can replace another one without first unmounting the page.
    const codexAddRevisionRef = useRef(0);
    const [pendingOAuthEmailInput, setPendingOAuthEmailInput] = useState("");
    const [pendingOAuthNoteForm, setPendingOAuthNoteForm] =
      useState<CodexAccountNoteFormState>(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
    const [pendingOAuthFieldErrors, setPendingOAuthFieldErrors] = useState<
      CodexAccountNoteFieldErrors & { email?: string }
    >({});
    const [pendingOAuthNoteModalOpen, setPendingOAuthNoteModalOpen] =
      useState(false);
    const [savingPendingOAuthAccount, setSavingPendingOAuthAccount] =
      useState(false);
    const [savedMfaRecords, setSavedMfaRecords] = useState<MfaRecord[]>([]);
    useEffect(() => subscribeMfaVault(() => setSavedMfaRecords(loadSavedMfaRecords())), []);
    const [accountNoteMfaPickerOpen, setAccountNoteMfaPickerOpen] =
      useState(false);
    const [accountNoteMailPreview, setAccountNoteMailPreview] =
      useState<CodexAccountNoteMailPreviewState | null>(null);
    const [accountNoteMailPreviewLoading, setAccountNoteMailPreviewLoading] =
      useState(false);
    const [accountNoteMailPreviewError, setAccountNoteMailPreviewError] =
      useState<string | null>(null);
    const accountNoteMailPreviewSeqRef = useRef(0);
    const accountNoteMailPreviewSnapshotRef =
      useRef<CodexAccountNoteMailPreviewSnapshot | null>(null);
    const [savingAccountNote, setSavingAccountNote] = useState(false);
    const [reauthTargetAccount, setReauthTargetAccount] =
      useState<CodexAccount | null>(null);
    const [savedLoginChoice, setSavedLoginChoice] =
      useState<Pick<CodexAccount, "id" | "email"> | null>(null);
    const [reauthRetrySwitch, setReauthRetrySwitch] = useState<{
      accountId: string;
      launchAfterSwitch?: boolean;
      launchMode?: CodexOpenAddAccountDetail["retrySwitchLaunchMode"];
      modelRouting?: CodexOpenAddAccountDetail["retrySwitchModelRouting"];
    } | null>(null);
    const [reauthRetryInstance, setReauthRetryInstance] = useState<{
      instanceId: string;
      pendingSwitch?: codexInstanceService.PendingCodexSwitch;
      expectedSwitchBinding?: string;
    } | null>(null);
    const [reauthRetryOAuthBinding, setReauthRetryOAuthBinding] =
      useState<CodexOAuthBindingRetryDetail | null>(null);
    const [reauthEmailCopied, setReauthEmailCopied] = useState(false);
    const {
      message: accountNoteError,
      scrollKey: accountNoteErrorScrollKey,
      set: setAccountNoteError,
    } = useModalErrorState();


    // Use the common hook WITHOUT oauthService since Codex uses Tauri event-based OAuth
    // Codex batch-delete confirm is wired after confirmCodexDelete is defined.
    // Built-in Enter confirm is disabled here so it cannot call generic confirmDelete.
    const page = useProviderAccountsPage<CodexAccount>({
      platformKey: "Codex",
      oauthLogPrefix: "CodexOAuth",
      exportFilePrefix: "codex_accounts",
      // 官方登录优先：打开「添加账号」默认落在官方登录页签。
      defaultAddTab: "tempLogin",
      store: {
        accounts: store.accounts,
        loading: store.loading,
        error: store.error,
        fetchAccounts: store.fetchAccounts,
        switchAccount: store.switchAccount,
        deleteAccounts: store.deleteAccounts,
        // The callbacks execute after the page hook has initialized its message state.
        refreshToken: (id): Promise<void> => refreshCodexQuotaWithFeedback(
          () => store.refreshQuota(id), page.t, page.setMessage,
        ),
        refreshAllTokens: (): Promise<void> => refreshCodexQuotaWithFeedback(
          async () => {
            try { await store.refreshAllQuotas(); }
            finally { await reloadCodexGroups(); }
          }, page.t, page.setMessage,
        ),
        updateAccountTags: store.updateAccountTags,
      },
      dataService: {
        // 导入文件可能带有分组（文件夹）归类，导入后刷新分组缓存，避免弹框里看不到新分组。
        importFromJson: async (content: string) => {
          const imported = await codexService.importCodexFromJson(content);
          await reloadCodexGroups();
          return imported;
        },
        exportAccounts: codexService.exportCodexAccounts,
      },
      getDisplayEmail: (account): string => resolveCodexAccountDisplayName(account, page.t("common.apiKeyAccount")),
      searchPersistenceField: SEARCH_QUERY_FIELD,
      onExternalImportCompleted: handleExternalImportedAccounts,
      disableEnterConfirmDelete: true,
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
      sortBy: rememberedSortBy,
      setSortBy,
      sortDirection,
      setSortDirection,
      selected,
      setSelected,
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
      handleRefresh,
      handleRefreshAll,
      handleDelete,
      deleteConfirm,
      deleteConfirmError,
      deleteConfirmErrorScrollKey,
      setDeleteConfirm,
      message,
      setMessage,
      exporting,
      handleExport: handleBaseExport,
      handleExportByIds: handleBaseExportByIds,
      getScopedSelectedCount,
      showExportModal,
      closeExportModal,
      exportJsonContent,
      exportJsonHidden,
      toggleExportJsonHidden,
      showAddModal,
      addTab,
      addStatus,
      addMessage,
      tokenInput,
      setTokenInput,
      importing,
      setImporting,
      openAddModal,
      closeAddModal,
      externalImportProgress,
      closeExternalImportProgressModal,
      formatDate,
      normalizeTag,
      saveJsonFile,
    } = page;
    const sortBy = resolveAccountSortMode(
      rememberedSortBy, useDurableUiSetting(CODEX_CUSTOM_SORT_ACTIVE_KEY), "created_at",
    );
    const [isAllFilteredSelected, setIsAllFilteredSelected] = useState(false);

    /** Clear every overview filter so the table matches the full account total. */
    const clearAllOverviewFilters = useCallback(() => {
      setSearchQuery("");
      setFilterTypes([]);
      clearTagFilter();
      setGroupFilter([]);
      setActiveGroupId(null);
      setSelected(new Set());
    }, [clearTagFilter, setSearchQuery, setSelected]);

    const handleSyncImportedToApiServiceChange = useCallback(
      (enabled: boolean) => {
        setSyncImportedToApiService(enabled);
        writeCodexImportSyncApiService(enabled);
      },
      [],
    );

    const explicitApiServiceChoiceRef = useRef(false);

    const syncImportedAccountsToApiService = useCallback(
      async (accountIds: string[], force = false) => {
        if ((!syncImportedToApiService && !force) || accountIds.length === 0)
          return null;
        const failures: string[] = [];
        if (explicitApiServiceChoiceRef.current) {
          explicitApiServiceChoiceRef.current = false;
          const imported = await codexService.listCodexAccounts();
          const candidates = imported.filter((account) => accountIds.includes(account.id));
          const grants = candidates.some(canChooseCodexServiceAuthorization) ? await listChatGptPlanAccounts() : [];
          const prepared = await prepareCodexServiceJoins(candidates, grants,
            localAccessState?.collection?.accountIds ?? [], setLocalAccessState);
          failures.push(...prepared.failures.map(({ accountId, error }) => {
            const account = candidates.find((candidate) => candidate.id === accountId);
            const label = maskAccountText(account ? resolveCodexAccountDisplayName(account, t("common.apiKeyAccount")) : accountId);
            const raw = String(error).replace(/^Error:\s*/, "");
            return `${label}: ${raw.startsWith("CHATGPT_PLAN_") ? t(chatGptPlanErrorKey(error)) : raw}`;
          }));
          if (prepared.resumedIds.length) { await ensureLocalAccessEntryVisible(); setImportApiServiceGuideCount(prepared.resumedIds.length); }
          accountIds = prepared.localIds;
        }
        let result = null;
        if (accountIds.length) {
          accountIds = implicitCodexServiceAccountIds(accountIds, await listChatGptPlanAccounts());
          if (accountIds.length) {
            result = await codexLocalAccessService.appendCodexLocalAccessAccounts(accountIds);
            setLocalAccessState(result.state);
            if (result.syncedAccountIds.length > 0) {
              await ensureLocalAccessEntryVisible();
              setImportApiServiceGuideCount(result.syncedAccountIds.length);
            }
          }
        }
        if (failures.length) throw new Error(failures.join("\n"));
        return result;
      },
      [ensureLocalAccessEntryVisible, localAccessState?.collection?.accountIds, maskAccountText, syncImportedToApiService, t],
    );

    const reauthTargetAccountId = reauthTargetAccount?.id?.trim() ?? "";
    const reauthTargetEmail = reauthTargetAccount?.email?.trim() ?? "";
    const shouldShowPendingOAuthDraftForm =
      addTab === "oauth" && !reauthTargetAccount;
    const pendingOAuthHasNoteDetails =
      hasCodexAccountNoteFormDetails(pendingOAuthNoteForm);
    const [batchImportOpen, setBatchImportOpen] = useState(false);
    const [batchImportSessionId, setBatchImportSessionId] = useState<
      string | null
    >(null);
    const [batchImportProgress, setBatchImportProgress] =
      useState<codexService.CodexBatchImportProgress | null>(null);
    const [batchImportPreview, setBatchImportPreview] =
      useState<codexService.CodexBatchImportPreview | null>(null);
    const [batchImportSelectedIds, setBatchImportSelectedIds] = useState<
      string[]
    >([]);
    const [batchImportFilter, setBatchImportFilter] =
      useState<CodexBatchImportFilter>("all");
    const [batchImportMinimumQuota, setBatchImportMinimumQuota] = useState(0);
    const [batchImportBusy, setBatchImportBusy] = useState(false);
    const [batchImportError, setBatchImportError] = useState<string | null>(null);
    const [batchImportResult, setBatchImportResult] =
      useState<codexService.CodexBatchImportConfirmResult | null>(null);
    const [batchImportFilePaths, setBatchImportFilePaths] = useState<string[]>(
      [],
    );
    const [batchImportCheckQuota, setBatchImportCheckQuota] = useState(false);
    const [batchImportTagsInput, setBatchImportTagsInput] = useState("");
    const [tokenImportProgress, setTokenImportProgress] = useState<{
      current: number;
      total: number;
    } | null>(null);
    const [pendingWebSessionImport, setPendingWebSessionImport] = useState<{
      content: string;
      accountLabels: string[];
    } | null>(null);
    const [batchDeleteJob, setBatchDeleteJob] =
      useState<CodexBatchDeleteJobStatus | null>(null);
    const [batchDeleteBusy, setBatchDeleteBusy] = useState(false);
    const [batchDeleteModalError, setBatchDeleteModalError] = useState<
      string | null
    >(null);
    const batchImportUnlistenersRef = useRef<UnlistenFn[]>([]);
    const batchImportSessionIdRef = useRef<string | null>(null);
    const batchDeleteRemoveIdsRef = useRef<Set<string>>(new Set());
    const batchDeleteRefreshedCompletedRef = useRef(0);
    const codexAccountsRef = useRef<CodexAccount[]>(store.accounts);
    const codexCurrentAccountRef = useRef<CodexAccount | null>(
      store.currentAccount,
    );
    const fetchCodexAccounts = store.fetchAccounts;
    useEffect(() => {
      const stop = listenAccountImport('codex:acp-accounts-changed', () => void fetchCodexAccounts());
      return () => { void stop.then(unlisten => unlisten()); };
    }, [fetchCodexAccounts]);
    const fetchCodexCurrentAccount = store.fetchCurrentAccount;

    useEffect(() => {
      codexAccountsRef.current = store.accounts;
      codexCurrentAccountRef.current = store.currentAccount;
    }, [store.accounts, store.currentAccount]);

    const getBatchDeleteRefreshOptions = useCallback(() => {
      const removeIds = batchDeleteRemoveIdsRef.current;
      const accounts = codexAccountsRef.current;
      const currentAccount = codexCurrentAccountRef.current;
      return {
        allowEmptyAccounts:
          accounts.length > 0 &&
          accounts.every((account) => removeIds.has(account.id)),
        allowEmptyCurrent: !!currentAccount && removeIds.has(currentAccount.id),
      };
    }, []);

    const refreshAccountsAfterBatchDelete = useCallback(async () => {
      const { allowEmptyAccounts, allowEmptyCurrent } =
        getBatchDeleteRefreshOptions();
      await fetchCodexAccounts({ allowEmpty: allowEmptyAccounts });
      await fetchCodexCurrentAccount({ allowEmpty: allowEmptyCurrent });
      await reloadCodexGroups();
      await emitAccountsChanged({
        platformId: "codex",
        reason: "delete",
      });
    }, [
      fetchCodexAccounts,
      fetchCodexCurrentAccount,
      getBatchDeleteRefreshOptions,
      reloadCodexGroups,
    ]);

    const refreshAccountsDuringBatchDelete = useCallback(async () => {
      const { allowEmptyAccounts, allowEmptyCurrent } =
        getBatchDeleteRefreshOptions();
      await fetchCodexAccounts({ allowEmpty: allowEmptyAccounts });
      await fetchCodexCurrentAccount({ allowEmpty: allowEmptyCurrent });
    }, [
      fetchCodexAccounts,
      fetchCodexCurrentAccount,
      getBatchDeleteRefreshOptions,
    ]);

    useEffect(() => {
      const jobId = batchDeleteJob?.jobId;
      if (!jobId || batchDeleteJob.status !== "running") return;

      let disposed = false;
      let timer: number | null = null;
      const pollJob = async () => {
        let shouldContinue = true;
        try {
          const nextJob = await codexService.getCodexBatchDelete(jobId);
          if (disposed) return;
          setBatchDeleteJob((current) =>
            current?.jobId === jobId ? nextJob : current,
          );
          if (nextJob.completed > batchDeleteRefreshedCompletedRef.current) {
            await refreshAccountsDuringBatchDelete();
            batchDeleteRefreshedCompletedRef.current = nextJob.completed;
          }
          shouldContinue = nextJob.status === "running";
        } catch (error) {
          console.warn("[Codex Batch Delete] 查询任务进度失败:", error);
        }
        if (!disposed && shouldContinue) {
          timer = window.setTimeout(pollJob, 250);
        }
      };

      timer = window.setTimeout(pollJob, 100);
      return () => {
        disposed = true;
        if (timer !== null) window.clearTimeout(timer);
      };
    }, [
      batchDeleteJob?.jobId,
      batchDeleteJob?.status,
      refreshAccountsDuringBatchDelete,
    ]);

    useEffect(() => {
      if (!shouldAutoHideBatchDeleteJob(batchDeleteJob)) return;
      let disposed = false;
      const clearCompletedJob = async () => {
        try {
          await codexService.clearCodexBatchDelete(batchDeleteJob.jobId);
        } catch {
          // ignore cleanup failures
        }
        if (disposed) return;
        await refreshAccountsAfterBatchDelete();
        if (disposed) return;
        batchDeleteRemoveIdsRef.current = new Set();
        batchDeleteRefreshedCompletedRef.current = 0;
        setBatchDeleteJob(null);
      };
      void clearCompletedJob();
      return () => {
        disposed = true;
      };
    }, [batchDeleteJob, refreshAccountsAfterBatchDelete]);

    const cleanupBatchImportListeners = useCallback(() => {
      for (const unlisten of batchImportUnlistenersRef.current) {
        try {
          unlisten();
        } catch {
          // ignore listener cleanup failures
        }
      }
      batchImportUnlistenersRef.current = [];
    }, []);

    useEffect(() => cleanupBatchImportListeners, [cleanupBatchImportListeners]);

    const resetBatchImportState = useCallback(() => {
      cleanupBatchImportListeners();
      batchImportSessionIdRef.current = null;
      setBatchImportOpen(false);
      setBatchImportSessionId(null);
      setBatchImportProgress(null);
      setBatchImportPreview(null);
      setBatchImportSelectedIds([]);
      setBatchImportFilter("all");
      setBatchImportMinimumQuota(0);
      setBatchImportBusy(false);
      setBatchImportError(null);
      setBatchImportResult(null);
      setBatchImportFilePaths([]);
      setBatchImportCheckQuota(false);
      setBatchImportTagsInput("");
      setBatchImportTargetGroupId(null);
      try {
        localStorage.removeItem(CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY);
      } catch {
        // ignore storage failures
      }
    }, [cleanupBatchImportListeners]);

    useEffect(() => {
      let disposed = false;
      const restoreBatchImportSession = async () => {
        let savedSessionId: string | null = null;
        try {
          savedSessionId = localStorage.getItem(
            CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY,
          );
        } catch {
          savedSessionId = null;
        }
        if (!savedSessionId || batchImportSessionIdRef.current) {
          return;
        }
        try {
          const preview =
            await codexService.getCodexBatchImportPreview(savedSessionId);
          if (disposed) return;
          // 无可导入项时丢弃残留任务，避免黄色任务条一直挂着（#1445）
          const selectableCount = (preview.items ?? []).filter(
            (item) => item.selectable && item.status !== "invalid",
          ).length;
          if (selectableCount === 0) {
            batchImportSessionIdRef.current = null;
            try {
              localStorage.removeItem(CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY);
            } catch {
              // ignore storage failures
            }
            try {
              await codexService.cancelCodexBatchImport(savedSessionId);
            } catch {
              // session may already be gone
            }
            return;
          }
          batchImportSessionIdRef.current = savedSessionId;
          setBatchImportSessionId(savedSessionId);
          setBatchImportPreview(preview);
          setBatchImportCheckQuota(preview.checkQuota);
          setBatchImportBusy(false);
          setBatchImportSelectedIds(
            preview.items
              .filter(
                (item) =>
                  item.defaultSelected &&
                  item.selectable &&
                  (item.status === "ready" || item.status === "existing"),
              )
              .map((item) => item.itemId),
          );
        } catch {
          try {
            localStorage.removeItem(CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY);
          } catch {
            // ignore storage failures
          }
        }
      };
      void restoreBatchImportSession();
      return () => {
        disposed = true;
      };
    }, []);

    const batchImportCounts = useMemo(() => {
      const items = batchImportPreview?.items ?? [];
      return {
        ready: items.filter((item) => item.status === "ready").length,
        quotaFailed: items.filter((item) => item.status === "quota_failed")
          .length,
        existing: items.filter((item) => item.status === "existing").length,
        invalid: items.filter((item) => item.status === "invalid").length,
      };
    }, [batchImportPreview]);

    const batchImportQuotaFilteredItems = useMemo(
      () => (batchImportPreview?.items ?? []).filter((item) =>
        matchesCodexBatchImportQuota(item, batchImportMinimumQuota),
      ),
      [batchImportPreview, batchImportMinimumQuota],
    );
    const batchImportVisibleItems = useMemo(() => {
      return batchImportFilter === "ready"
        ? batchImportQuotaFilteredItems.filter(
            (item) => item.status === "ready" || item.status === "existing",
          )
        : batchImportQuotaFilteredItems;
    }, [batchImportFilter, batchImportQuotaFilteredItems]);
    const batchImportSelectableIds = useMemo(
      () =>
        batchImportQuotaFilteredItems
          .filter((item) => item.selectable && item.status !== "invalid")
          .map((item) => item.itemId),
      [batchImportQuotaFilteredItems],
    );
    const batchImportSelectableIdSet = useMemo(
      () => new Set(batchImportSelectableIds),
      [batchImportSelectableIds],
    );
    const batchImportSelectedSelectableCount = batchImportSelectedIds.filter(
      (id) => batchImportSelectableIdSet.has(id),
    ).length;
    const batchImportSelectedCountLabel = t(
      "codex.batchImport.selectedCount",
      "已选 {{count}}/{{total}}",
    )
      .replace("{{count}}", String(batchImportSelectedSelectableCount))
      .replace("{{total}}", String(batchImportSelectableIds.length));
    const activeBatchImportCheckQuota =
      batchImportProgress?.checkQuota ??
      batchImportPreview?.checkQuota ??
      batchImportCheckQuota;
    const batchImportProgressCurrent =
      batchImportProgress?.current ?? batchImportPreview?.items.length ?? 0;
    const batchImportProgressTotal =
      batchImportProgress?.total ?? batchImportPreview?.total ?? 0;
    const batchImportProgressPercent = batchImportProgressTotal
      ? Math.min(
          100,
          Math.round(
            (batchImportProgressCurrent / batchImportProgressTotal) * 100,
          ),
        )
      : 0;

    const openCodexAddModal = useCallback(
      (
        tab: string,
        targetAccount?: CodexAccount | null,
        options?: CodexOpenAddAccountDetail & { fromAccountNote?: boolean; fromSavedLogin?: boolean },
      ) => {
        ++codexAddRevisionRef.current;
        setSavingPendingOAuthAccount(false);
        setAccountNotePausedForReauth(options?.fromAccountNote ?? false);
        setReauthTargetAccount(targetAccount ?? null);
        // The selection persists in the dialog after its one-shot launch has
        // been consumed. Normal reauthorization keeps its existing behavior.
        setSavedLoginChoice(tab === "oauth" && options?.fromSavedLogin && targetAccount
          ? { id: targetAccount.id, email: targetAccount.email.trim() } : null);
        setReauthRetrySwitch(
          targetAccount && options?.retrySwitchAfterOAuth
            ? {
                accountId: options.retrySwitchAccountId ?? targetAccount.id,
                launchAfterSwitch: options.retrySwitchLaunchAfterSwitch,
                launchMode: options.retrySwitchLaunchMode,
                modelRouting: options.retrySwitchModelRouting,
              }
            : null,
        );
        const instanceId = options?.retryInstanceId?.trim();
        setReauthRetryInstance(
          targetAccount && options?.retryInstanceLaunchAfterOAuth && instanceId
            ? {
                instanceId,
                pendingSwitch: options.retryInstanceLaunchPendingSwitch,
                expectedSwitchBinding: options.retryInstanceExpectedSwitchBinding,
              }
            : null,
        );
        setReauthRetryOAuthBinding(options?.retryOAuthBinding ?? null);
        setCodexAddTargetGroupId(
          targetAccount ? null : resolveValidCodexGroupId(activeGroupId),
        );
        setReauthEmailCopied(false);
        if (!targetAccount) {
          setPendingOAuthEmailInput("");
          setPendingOAuthNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
        }
        setPendingOAuthFieldErrors({});
        setPendingOAuthNoteModalOpen(false);
        setPendingWebSessionImport(null);
        openAddModal(tab);
      },
      [activeGroupId, openAddModal, resolveValidCodexGroupId],
    );

    const closeCodexAddModal = useCallback(() => {
      if (importing || savingPendingOAuthAccount) return;
      ++codexAddRevisionRef.current;
      explicitApiServiceChoiceRef.current = false;
      setSyncImportedToApiService(readCodexImportSyncApiService());
      setReauthTargetAccount(null);
      setReauthRetrySwitch(null);
      setReauthRetryInstance(null);
      setReauthRetryOAuthBinding(null);
      setCodexAddTargetGroupId(null);
      setReauthEmailCopied(false);
      setPendingOAuthEmailInput("");
      setPendingOAuthNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
      setPendingOAuthFieldErrors({});
      setPendingOAuthNoteModalOpen(false);
      setPendingWebSessionImport(null);
      closeAddModal();
    }, [closeAddModal, importing, savingPendingOAuthAccount]);

    // Keep the shared modal independent from the currently visible Codex page.
    useEffect(() => {
      const openFromRequest = async (detail?: CodexOpenAddAccountDetail) => {
        explicitApiServiceChoiceRef.current = Boolean(detail?.autoJoinApiService);
        if (detail?.autoJoinApiService) setSyncImportedToApiService(true);
        let targetAccount = detail?.targetAccountId
          ? (codexAccountsRef.current.find(
              (account) => account.id === detail.targetAccountId,
            ) ?? null)
          : null;
        if (detail?.targetAccountId && !targetAccount) {
          await fetchCodexAccounts();
          targetAccount =
            useCodexAccountStore
              .getState()
              .accounts.find(
                (account) => account.id === detail.targetAccountId,
              ) ?? null;
        }
        openCodexAddModal(detail?.tab ?? "tempLogin", targetAccount, detail);
      };
      const handleOpenAddAccount = (event: Event) => {
        const eventDetail = (event as CustomEvent<CodexOpenAddAccountDetail>)
          .detail;
        const detail = takePendingCodexOpenAddAccountRequest() ?? eventDetail;
        void openFromRequest(detail);
      };
      window.addEventListener(CODEX_OPEN_ADD_ACCOUNT_EVENT, handleOpenAddAccount);
      const pendingRequest = takePendingCodexOpenAddAccountRequest();
      if (pendingRequest) {
        void openFromRequest(pendingRequest);
      }
      return () => {
        window.removeEventListener(
          CODEX_OPEN_ADD_ACCOUNT_EVENT,
          handleOpenAddAccount,
        );
      };
    }, [fetchCodexAccounts, openCodexAddModal]);

    const handleCopyReauthEmail = useCallback(async () => {
      if (!reauthTargetEmail) return;
      try {
        await navigator.clipboard.writeText(reauthTargetEmail);
        setReauthEmailCopied(true);
        window.setTimeout(() => setReauthEmailCopied(false), 1200);
      } catch {}
    }, [reauthTargetEmail]);

    useEffect(() => {
      if (showAddModal) return;
      setReauthTargetAccount(null);
      setReauthRetrySwitch(null);
      setReauthRetryInstance(null);
      setReauthRetryOAuthBinding(null);
      setCodexAddTargetGroupId(null);
      setReauthEmailCopied(false);
      setPendingOAuthEmailInput("");
      setPendingOAuthNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
      setPendingOAuthFieldErrors({});
      setPendingOAuthNoteModalOpen(false);
    }, [showAddModal]);

    const reloadLocalAccessState = useCallback(async () => {
      const requestSeq = ++localAccessStateRequestSeqRef.current;
      try {
        const nextState =
          await codexLocalAccessService.getCodexLocalAccessState();
        if (requestSeq !== localAccessStateRequestSeqRef.current) return;
        setLocalAccessState(nextState);
      } catch (error) {
        if (requestSeq !== localAccessStateRequestSeqRef.current) return;
        console.error("Failed to load codex local access state:", error);
        setMessage({
          text: t("messages.actionFailed", {
            action: t("codex.localAccess.title", "API 服务"),
            error: String(error),
          }),
          tone: "error",
        });
      }
    }, [setMessage, t]);

    const reloadLocalAccessEntryVisibility = useCallback(async () => {
      try {
        const config =
          await invoke<CodexOverviewGeneralConfig>("get_general_config");
        setLocalAccessEntryVisible(
          config.codex_local_access_entry_visible ?? true,
        );
      } catch (error) {
        console.error(
          "Failed to load codex local access entry visibility:",
          error,
        );
      }
    }, []);

    const reloadHideRelayQuota = useCallback(async () => {
      try {
        const config =
          await invoke<CodexOverviewGeneralConfig>("get_general_config");
        let hide = config.codex_hide_relay_quota ?? false;
        // One-time migrate toolbar preference from localStorage into user config.
        try {
          const legacy = localStorage.getItem(CODEX_HIDE_RELAY_QUOTA_LEGACY_KEY);
          if (legacy === "1" && !hide) {
            hide = true;
            await invoke("patch_general_config", {
              updates: { codex_hide_relay_quota: true },
            });
            window.dispatchEvent(new Event("config-updated"));
          }
          if (legacy !== null) {
            localStorage.removeItem(CODEX_HIDE_RELAY_QUOTA_LEGACY_KEY);
          }
        } catch {
          // ignore migration failures
        }
        setHideRelayQuota(hide);
      } catch (error) {
        console.error("Failed to load codex hide-relay-quota preference:", error);
      }
    }, []);

    const reloadLocalAccessLaunchCurrent = useCallback(async () => {
      try {
        const instances = await codexInstanceService.listInstances();
        const defaultInstance = instances.find((instance) => instance.isDefault);
        setLocalAccessLaunchCurrent(
          defaultInstance?.bindAccountId === CODEX_API_SERVICE_BIND_ID,
        );
      } catch (error) {
        console.warn(
          "Failed to resolve Codex API service current marker:",
          error,
        );
      }
    }, []);

    const exportFormatOptions = useMemo<SingleSelectFilterOption[]>(
      () => [
        {
          value: "cockpit_tools",
          label: t("codex.exportFormat.cockpitTools", "Cockpit Tools"),
        },
        {
          value: "auth_json",
          label: t("codex.exportFormat.authJson", "auth.json"),
        },
        {
          value: "sub2api",
          label: t("codex.exportFormat.sub2api", "sub2api"),
        },
        {
          value: "cpa",
          label: t("codex.exportFormat.cpa", "cpa"),
        },
      ],
      [t],
    );

    useEffect(() => {
      void reloadLocalAccessState();
    }, [reloadLocalAccessState]);

    useEffect(() => {
      void reloadLocalAccessEntryVisibility();
    }, [reloadLocalAccessEntryVisibility]);

    useEffect(() => {
      void reloadHideRelayQuota();
    }, [reloadHideRelayQuota]);

    useEffect(() => {
      void reloadLocalAccessLaunchCurrent();
    }, [reloadLocalAccessLaunchCurrent]);

    useEffect(() => {
      const handleConfigUpdated = () => {
        void reloadLocalAccessEntryVisibility();
        void reloadHideRelayQuota();
        void reloadLocalAccessLaunchCurrent();
      };
      window.addEventListener("config-updated", handleConfigUpdated);
      return () => {
        window.removeEventListener("config-updated", handleConfigUpdated);
      };
    }, [
      reloadLocalAccessEntryVisibility,
      reloadHideRelayQuota,
      reloadLocalAccessLaunchCurrent,
    ]);

    const pollLocalAccessState =
      localAccessState?.running && localAccessState.collection?.boundOauthQuotaReserve
        ? reloadLocalAccessState
        : undefined;
    useEffect(
      () => subscribeCodexLocalAccessStateUpdates(
        () => Promise.all([reloadLocalAccessState(), reloadLocalAccessLaunchCurrent()]),
        pollLocalAccessState,
      ),
      [pollLocalAccessState, reloadLocalAccessLaunchCurrent, reloadLocalAccessState],
    );

    useEffect(() => {
      if (!localAccessEntryVisible) {
        setShowLocalAccessModal(false);
      }
    }, [localAccessEntryVisible]);

    useEffect(() => {
      if (!showExportModal) {
        return;
      }
      setExportFormat("cockpit_tools");
      setFormattedExportJsonCopied(false);
      setFormattedSavingExportJson(false);
      setFormattedExportSavedPath(null);
      setFormattedExportSavedPathIsDirectory(false);
      setFormattedExportPathCopied(false);
      setFormattedBatchSavingExportJson(false);
      setFormattedSavingExportDocumentId(null);
      setIncludeExportSensitiveNotes(false);
      clearExportModalError();
    }, [clearExportModalError, exportJsonContent, showExportModal]);

    useEffect(() => {
      if (!showExportModal) {
        return;
      }
      setFormattedExportJsonCopied(false);
      setFormattedExportSavedPath(null);
      setFormattedExportSavedPathIsDirectory(false);
      setFormattedExportPathCopied(false);
      setFormattedBatchSavingExportJson(false);
      setFormattedSavingExportDocumentId(null);
      clearExportModalError();
    }, [clearExportModalError, exportFormat, showExportModal]);

    const exportHasAgentIdentity = useMemo(() => {
      return hasCodexExportAgentIdentity(exportJsonContent);
    }, [exportJsonContent]);

    const formattedExportResult = useMemo(() => {
      const exportFormatSupportsSensitiveNotes =
        exportFormat !== "sub2api" && exportFormat !== "auth_json";
      const exportOptions = {
        includeSensitiveNotes:
          includeExportSensitiveNotes && exportFormatSupportsSensitiveNotes,
        accountGroupNames: codexExportAccountGroupNames,
      };
      if (!exportJsonContent) {
        return {
          content: {
            type: "single" as const,
            fileNameBase: buildCodexExportFileNameBase(
              exportFileNameBase,
              exportFormat,
            ),
            jsonContent: "",
          },
          failed: false,
        };
      }
      try {
        return {
          content: buildCodexExportContent(
            exportJsonContent,
            exportFormat,
            exportFileNameBase,
            exportOptions,
          ),
          failed: false,
        };
      } catch (error) {
        console.error("[CodexExport] transform failed:", error);
        return {
          content: {
            type: "single" as const,
            fileNameBase: buildCodexExportFileNameBase(
              exportFileNameBase,
              exportFormat,
            ),
            jsonContent: "",
          },
          failed: true,
        };
      }
    }, [
      codexExportAccountGroupNames,
      exportFileNameBase,
      exportFormat,
      exportJsonContent,
      includeExportSensitiveNotes,
    ]);

    const formattedExportContent = formattedExportResult.content;

    useEffect(() => {
      if (!showExportModal || !formattedExportResult.failed) {
        return;
      }
      reportExportModalError(
        t(
          "codex.exportFormat.buildFailed",
          "无法生成导出内容：所选账号包含不支持的类型或认证信息不完整。",
        ),
      );
    }, [
      formattedExportResult.failed,
      reportExportModalError,
      showExportModal,
      t,
    ]);

    const exportHasSensitiveNotes = useMemo(() => {
      return hasCodexExportSensitiveNotes(exportJsonContent);
    }, [exportJsonContent]);
    const exportCanIncludeSensitiveNotes =
      exportHasSensitiveNotes &&
      exportFormat !== "sub2api" &&
      exportFormat !== "auth_json";

    const formattedExportJsonContent = useMemo(() => {
      return formattedExportContent.type === "single"
        ? formattedExportContent.jsonContent
        : "";
    }, [formattedExportContent]);

    const formattedExportDocuments = useMemo(() => {
      if (formattedExportContent.type !== "multiple") {
        return [];
      }
      return formattedExportContent.documents;
    }, [formattedExportContent]);

    const handleExportByIds = useCallback(
      async (ids: string[], fileNameBase?: string) => {
        setExportFileNameBase(fileNameBase || "codex_accounts");
        await handleBaseExportByIds(ids, fileNameBase);
      },
      [handleBaseExportByIds],
    );

    const handleExport = useCallback(
      async (scopeIds?: string[]) => {
        setExportFileNameBase("codex_accounts");
        await handleBaseExport(scopeIds);
      },
      [handleBaseExport],
    );

    const handleCloseExportModal = useCallback(() => {
      closeExportModal();
      setExportFormat("cockpit_tools");
      setIncludeExportSensitiveNotes(false);
      setFormattedExportJsonCopied(false);
      setFormattedSavingExportJson(false);
      setFormattedExportSavedPath(null);
      setFormattedExportSavedPathIsDirectory(false);
      setFormattedExportPathCopied(false);
      setFormattedBatchSavingExportJson(false);
      setFormattedSavingExportDocumentId(null);
      clearExportModalError();
    }, [clearExportModalError, closeExportModal]);

    const handleToggleExportJsonHidden = useCallback(() => {
      clearExportModalError();
      toggleExportJsonHidden();
    }, [clearExportModalError, toggleExportJsonHidden]);

    const copyFormattedExportJson = useCallback(async () => {
      if (!formattedExportJsonContent || formattedExportDocuments.length > 0)
        return;
      try {
        clearExportModalError();
        await navigator.clipboard.writeText(formattedExportJsonContent);
        setFormattedExportJsonCopied(true);
        window.setTimeout(() => setFormattedExportJsonCopied(false), 1200);
      } catch (error) {
        console.error("[CodexExport] copy failed:", error);
        reportExportModalError(
          t("messages.exportFailed", { error: String(error) }),
        );
      }
    }, [
      clearExportModalError,
      formattedExportDocuments.length,
      formattedExportJsonContent,
      reportExportModalError,
      t,
    ]);

    const saveFormattedExportJson = useCallback(async () => {
      if (
        !formattedExportJsonContent ||
        formattedSavingExportJson ||
        formattedExportDocuments.length > 0
      )
        return;
      setFormattedSavingExportJson(true);
      try {
        clearExportModalError();
        const fileName = buildExportFileName(
          buildCodexExportFileNameBase(exportFileNameBase, exportFormat),
        );
        const savedPath = await saveJsonFile(
          formattedExportJsonContent,
          fileName,
        );
        if (savedPath) {
          setFormattedExportSavedPath(savedPath);
          setFormattedExportSavedPathIsDirectory(false);
          setFormattedExportPathCopied(false);
        }
      } catch (error) {
        console.error("[CodexExport] save failed:", error);
        reportExportModalError(
          t("messages.exportFailed", { error: String(error) }),
        );
      } finally {
        setFormattedSavingExportJson(false);
      }
    }, [
      clearExportModalError,
      exportFileNameBase,
      exportFormat,
      formattedExportDocuments.length,
      formattedExportJsonContent,
      formattedSavingExportJson,
      reportExportModalError,
      saveJsonFile,
      t,
    ]);

    const saveFormattedExportDocument = useCallback(
      async (documentId: string, jsonContent: string, fileNameBase: string) => {
        if (!jsonContent || formattedSavingExportDocumentId) return;
        setFormattedSavingExportDocumentId(documentId);
        try {
          clearExportModalError();
          const savedPath = await saveJsonFile(
            jsonContent,
            buildExportFileName(fileNameBase),
          );
          if (savedPath) {
            setFormattedExportSavedPath(savedPath);
            setFormattedExportSavedPathIsDirectory(false);
            setFormattedExportPathCopied(false);
          }
        } catch (error) {
          console.error("[CodexExport] save single CPA document failed:", error);
          reportExportModalError(
            t("messages.exportFailed", { error: String(error) }),
          );
        } finally {
          setFormattedSavingExportDocumentId(null);
        }
      },
      [
        clearExportModalError,
        formattedSavingExportDocumentId,
        reportExportModalError,
        saveJsonFile,
        t,
      ],
    );

    const saveAllFormattedExportDocuments = useCallback(async () => {
      if (!formattedExportDocuments.length || formattedBatchSavingExportJson)
        return;
      setFormattedBatchSavingExportJson(true);
      try {
        clearExportModalError();
        let defaultPath: string | undefined;
        try {
          defaultPath = await invoke<string>("get_downloads_dir");
        } catch (error) {
          console.warn("[CodexExport] get downloads dir failed:", error);
        }

        const selected = await openFileDialog({
          directory: true,
          multiple: false,
          defaultPath,
        });
        if (!selected || Array.isArray(selected)) {
          return;
        }

        for (const document of formattedExportDocuments) {
          const targetPath = joinFilePath(
            selected,
            buildExportFileName(document.fileNameBase),
          );
          await invoke("save_text_file", {
            path: targetPath,
            content: document.jsonContent,
          });
        }

        setFormattedExportSavedPath(selected);
        setFormattedExportSavedPathIsDirectory(true);
        setFormattedExportPathCopied(false);
      } catch (error) {
        console.error("[CodexExport] save CPA documents failed:", error);
        reportExportModalError(
          t("messages.exportFailed", { error: String(error) }),
        );
      } finally {
        setFormattedBatchSavingExportJson(false);
      }
    }, [
      clearExportModalError,
      formattedBatchSavingExportJson,
      formattedExportDocuments,
      reportExportModalError,
      t,
    ]);

    const canOpenFormattedExportSavedDirectory = useMemo(
      () => Boolean(formattedExportSavedPath),
      [formattedExportSavedPath],
    );

    const openFormattedExportSavedDirectory = useCallback(async () => {
      if (!formattedExportSavedPath) return;
      try {
        clearExportModalError();
        await openPath(
          formattedExportSavedPathIsDirectory
            ? formattedExportSavedPath
            : getDirectoryPath(formattedExportSavedPath),
        );
      } catch (error) {
        console.error("[CodexExport] open directory failed:", error);
        reportExportModalError(
          t("messages.exportFailed", { error: String(error) }),
        );
      }
    }, [
      clearExportModalError,
      formattedExportSavedPath,
      formattedExportSavedPathIsDirectory,
      reportExportModalError,
      t,
    ]);

    const copyFormattedExportSavedPath = useCallback(async () => {
      if (!formattedExportSavedPath) return;
      try {
        clearExportModalError();
        await navigator.clipboard.writeText(formattedExportSavedPath);
        setFormattedExportPathCopied(true);
        window.setTimeout(() => setFormattedExportPathCopied(false), 1200);
      } catch (error) {
        console.error("[CodexExport] copy path failed:", error);
        reportExportModalError(
          t("messages.exportFailed", { error: String(error) }),
        );
      }
    }, [
      clearExportModalError,
      formattedExportSavedPath,
      reportExportModalError,
      t,
    ]);

    const formattedExportModalCustomContent = useMemo(() => {
      if (!formattedExportDocuments.length) {
        return undefined;
      }

      return (
        <>
          <div className="export-json-actions">
            <button
              className="btn btn-secondary btn-sm"
              onClick={handleToggleExportJsonHidden}
            >
              {exportJsonHidden ? <Eye size={14} /> : <EyeOff size={14} />}
              {exportJsonHidden
                ? t("common.preview", "预览")
                : t("common.close", "关闭")}
            </button>
            <button
              className="btn btn-primary btn-sm"
              onClick={() => void saveAllFormattedExportDocuments()}
              disabled={formattedBatchSavingExportJson}
            >
              <Download size={14} />
              {formattedBatchSavingExportJson
                ? t("common.loading", "加载中...")
                : t("codex.exportFormat.downloadAll", "一键下载全部")}
            </button>
          </div>

          <div className="export-json-card-list">
            {formattedExportDocuments.map((document, index) => (
              <div key={document.id} className="export-json-card">
                <div className="export-json-card-header">
                  <div className="export-json-card-heading">
                    <div className="export-json-card-title">
                      {t("codex.exportFormat.cpaCardTitle", "账号 {{index}}", {
                        index: index + 1,
                      })}
                    </div>
                    {!exportJsonHidden ? (
                      <div className="export-json-card-subtitle">
                        {document.label}
                      </div>
                    ) : null}
                  </div>
                  <div className="export-json-card-actions">
                    <button
                      className="btn btn-secondary btn-sm"
                      onClick={() =>
                        void saveFormattedExportDocument(
                          document.id,
                          document.jsonContent,
                          document.fileNameBase,
                        )
                      }
                      disabled={
                        Boolean(formattedSavingExportDocumentId) ||
                        formattedBatchSavingExportJson
                      }
                    >
                      <Download size={14} />
                      {formattedSavingExportDocumentId === document.id
                        ? t("common.loading", "加载中...")
                        : t("settings.about.download", "Download")}
                    </button>
                  </div>
                </div>

                <ExportJsonPreview
                  className="export-json-textarea export-json-card-textarea"
                  jsonContent={document.jsonContent}
                  hidden={exportJsonHidden}
                />
              </div>
            ))}
          </div>

          {formattedExportSavedPath ? (
            <div className="export-json-path-box">
              <div className="export-json-path-title">
                {formattedExportSavedPathIsDirectory
                  ? t("codex.exportFormat.savedFolder", "保存目录")
                  : t("codex.exportFormat.savedPath", "保存路径")}
              </div>
              <div className="export-json-path-value">
                {formattedExportSavedPath}
              </div>
              <div className="export-json-path-actions">
                <button
                  className="btn btn-secondary btn-sm"
                  onClick={() => void openFormattedExportSavedDirectory()}
                  disabled={!canOpenFormattedExportSavedDirectory}
                >
                  <FolderOpen size={14} />
                  {t("instances.actions.openFolder", "打开文件夹")}
                </button>
                <button
                  className="btn btn-secondary btn-sm"
                  onClick={() => void copyFormattedExportSavedPath()}
                >
                  {formattedExportPathCopied ? (
                    <Check size={14} />
                  ) : (
                    <Copy size={14} />
                  )}
                  {formattedExportPathCopied
                    ? t("common.success", "成功")
                    : t("common.copy", "复制")}
                </button>
              </div>
            </div>
          ) : null}
        </>
      );
    }, [
      canOpenFormattedExportSavedDirectory,
      copyFormattedExportSavedPath,
      exportJsonHidden,
      formattedBatchSavingExportJson,
      formattedExportDocuments,
      formattedExportPathCopied,
      formattedExportSavedPath,
      formattedExportSavedPathIsDirectory,
      formattedSavingExportDocumentId,
      openFormattedExportSavedDirectory,
      saveAllFormattedExportDocuments,
      saveFormattedExportDocument,
      t,
      handleToggleExportJsonHidden,
    ]);

    const handleChangeOverviewLayoutMode = useCallback(
      (mode: CodexOverviewLayoutMode) => {
        previewDurableUiSetting(CODEX_OVERVIEW_LAYOUT_MODE_KEY, mode);
        if (mode === "list" || mode === "grid") {
          setViewMode(mode);
        }
      },
      [setViewMode],
    );

    useEffect(() => {
      if (overviewLayoutMode !== "compact" && viewMode !== overviewLayoutMode) {
        setViewMode(overviewLayoutMode);
      }
    }, [overviewLayoutMode, setViewMode, viewMode]);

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

    const validateApiKeyCredentialInputs = useCallback(
      (
        apiKeyRaw: string,
        apiBaseUrlRaw: string,
      ):
        | { ok: true; apiKey: string; apiBaseUrl?: string }
        | { ok: false; message: string } => {
        const apiKey = apiKeyRaw.trim();
        if (!apiKey) {
          return {
            ok: false,
            message: t("common.shared.token.empty", "请输入 Token 或 JSON"),
          };
        }
        if (isHttpLikeUrl(apiKey)) {
          return {
            ok: false,
            message: t(
              "codex.api.validation.apiKeyCannotBeUrl",
              "API Key 不能是 URL，请检查是否填反",
            ),
          };
        }

        const rawBaseUrl = apiBaseUrlRaw.trim();
        if (!rawBaseUrl) {
          return { ok: true, apiKey };
        }
        const normalizedBaseUrl = normalizeHttpBaseUrl(rawBaseUrl);
        if (!normalizedBaseUrl) {
          return {
            ok: false,
            message: t(
              "codex.api.validation.baseUrlInvalid",
              "Base URL 格式无效，请输入完整的 http:// 或 https:// 地址",
            ),
          };
        }
        if (normalizedBaseUrl === apiKey) {
          return {
            ok: false,
            message: t(
              "codex.api.validation.apiKeyEqualsBaseUrl",
              "API Key 不能与 Base URL 相同",
            ),
          };
        }
        return {
          ok: true,
          apiKey,
          apiBaseUrl: normalizedBaseUrl,
        };
      },
      [t],
    );

    const {
      accounts,
      loading,
      currentAccount,
      fetchAccounts,
      fetchCurrentAccount,
      applyAccountSnapshot,
      switchAccount,
      refreshQuota,
      refreshSubscriptionInfo,
      hydrateAccountProfilesIfNeeded,
      updateAccountName,
      updateApiKeyCredentials,
      updateApiKeyBoundOAuthAccount,
      updateAccountInstanceAccess,
    } = store;
    const localAccessCollection = localAccessState?.collection ?? null;

    const getResetCreditsAvailable = useCallback((account: CodexAccount) => {
      const value = account.quota?.reset_credits_available;
      return typeof value === "number" && Number.isFinite(value) ? value : null;
    }, []);

    const isAvailableResetCredit = useCallback((credit: CodexResetCredit) => {
      const normalizedStatus = (credit.status || credit.raw_status || "available")
        .trim()
        .toLowerCase();
      if (
        normalizedStatus === "redeemed" ||
        normalizedStatus === "used" ||
        normalizedStatus === "consumed" ||
        normalizedStatus === "expired"
      ) {
        return false;
      }
      return !(
        typeof credit.expires_at === "number" &&
        Number.isFinite(credit.expires_at) &&
        credit.expires_at <= Math.floor(Date.now() / 1000)
      );
    }, []);

    const getResetCreditDetails = useCallback((account: CodexAccount) => {
      return Array.isArray(account.quota?.reset_credits)
        ? account.quota.reset_credits
        : [];
    }, []);

    const getResetCreditNextExpiresAt = useCallback(
      (account: CodexAccount) => {
        const explicit = account.quota?.reset_credits_next_expires_at;
        if (typeof explicit === "number" && Number.isFinite(explicit)) {
          return explicit;
        }

        const next = getResetCreditDetails(account)
          .filter(isAvailableResetCredit)
          .map((credit) => credit.expires_at)
          .filter(
            (value): value is number =>
              typeof value === "number" && Number.isFinite(value),
          )
          .sort((a, b) => a - b)[0];
        return next ?? null;
      },
      [getResetCreditDetails, isAvailableResetCredit],
    );

    const formatResetCreditTime = useCallback(
      (timestamp: number | null | undefined) => {
        return timestamp
          ? formatCodexResetTime(timestamp, t)
          : t("codex.quota.resetCreditTimeUnknown", "时间未知");
      },
      [t],
    );

    const formatResetCreditAbsoluteTime = useCallback(
      (timestamp: number | null | undefined) => {
        return timestamp
          ? formatCodexResetTimeAbsolute(timestamp)
          : t("codex.quota.resetCreditTimeUnknown", "时间未知");
      },
      [t],
    );

    const getResetCreditStatusLabel = useCallback(
      (credit: CodexResetCredit) => {
        const normalizedStatus = (credit.status || credit.raw_status || "")
          .trim()
          .toLowerCase();
        if (
          normalizedStatus === "redeemed" ||
          normalizedStatus === "used" ||
          normalizedStatus === "consumed"
        ) {
          return t("codex.quota.resetCreditStatusRedeemed", "已使用");
        }
        if (normalizedStatus === "available") {
          return isAvailableResetCredit(credit)
            ? t("codex.quota.resetCreditStatusAvailable", "可用")
            : t("codex.quota.resetCreditStatusExpired", "已过期");
        }
        if (normalizedStatus === "expired") {
          return t("codex.quota.resetCreditStatusExpired", "已过期");
        }
        if (!isAvailableResetCredit(credit)) {
          return t("codex.quota.resetCreditStatusExpired", "已过期");
        }
        return (
          credit.raw_status ||
          credit.status ||
          t("codex.quota.resetCreditStatusUnknown", "未知")
        );
      },
      [isAvailableResetCredit, t],
    );

    const getResetCreditStatusTone = useCallback(
      (credit: CodexResetCredit) => {
        const normalizedStatus = (credit.status || credit.raw_status || "")
          .trim()
          .toLowerCase();
        if (normalizedStatus === "available" && isAvailableResetCredit(credit)) {
          return "is-available";
        }
        if (
          normalizedStatus === "redeemed" ||
          normalizedStatus === "used" ||
          normalizedStatus === "consumed"
        ) {
          return "is-redeemed";
        }
        if (normalizedStatus === "expired" || !isAvailableResetCredit(credit)) {
          return "is-expired";
        }
        return "is-unknown";
      },
      [isAvailableResetCredit],
    );

    const buildResetCreditsTitle = useCallback(
      (account: CodexAccount, availableCount: number) => {
        if (availableCount <= 0) {
          return t("codex.quota.resetCreditNoCredits", "没有可用的主动重置次数");
        }

        const nextExpiresAt = getResetCreditNextExpiresAt(account);
        if (nextExpiresAt) {
          return t("codex.quota.resetCreditsTitleWithExpiry", {
            count: availableCount,
            time: formatResetCreditTime(nextExpiresAt),
            defaultValue:
              "可用于重置当前 5 小时窗口的剩余次数：{{count}}，最近到期：{{time}}",
          });
        }

        return t("codex.quota.resetCreditsTitle", {
          count: availableCount,
        });
      },
      [formatResetCreditTime, getResetCreditNextExpiresAt, t],
    );

    const resetCreditConfirmAccount = useMemo(
      () =>
        resetCreditConfirmAccountId
          ? (accounts.find(
              (account) => account.id === resetCreditConfirmAccountId,
            ) ?? null)
          : null,
      [accounts, resetCreditConfirmAccountId],
    );

    const resetCreditConfirmAvailableCount =
      resetCreditConfirmSnapshot?.snapshot?.available_count ??
      (resetCreditConfirmAccount
        ? getResetCreditsAvailable(resetCreditConfirmAccount)
        : null);
    const isResetCreditConfirmSubmitting = resetCreditConfirmAccount
      ? resettingResetCreditAccountId === resetCreditConfirmAccount.id
      : false;

    const loadResetCreditConfirmSnapshot = useCallback(
      async (accountId: string, selectDefault: boolean) => {
        const requestSeq = resetCreditConfirmRequestSeqRef.current + 1;
        resetCreditConfirmRequestSeqRef.current = requestSeq;
        setResetCreditConfirmLoading(true);
        setResetCreditConfirmSnapshot(null);
        setResetCreditConfirmSelectedId("");

        try {
          const snapshot = await codexService.getCodexResetCreditConfirmation(accountId);
          if (resetCreditConfirmRequestSeqRef.current !== requestSeq) return;
          setResetCreditConfirmSnapshot(snapshot);
          if (selectDefault) setResetCreditConfirmSelectedId(snapshot.credit_ids[0] ?? "");
        } catch (error) {
          if (resetCreditConfirmRequestSeqRef.current !== requestSeq) return;
          setResetCreditConfirmError(
            t("codex.quota.resetCreditRecordsLoadFailed", {
              error: String(error).replace(/^Error:\s*/, ""),
            }),
          );
        } finally {
          if (resetCreditConfirmRequestSeqRef.current === requestSeq) {
            setResetCreditConfirmLoading(false);
          }
        }
      },
      [setResetCreditConfirmError, t],
    );

    const openResetCreditConfirmModal = useCallback(
      (account: CodexAccount) => {
        setResetCreditConfirmError(null);
        setResetCreditConfirmActionLocked(false);
        setResetCreditConfirmSnapshot(null);
        setResetCreditConfirmAccountId(account.id);
        void loadResetCreditConfirmSnapshot(account.id, true);
      },
      [loadResetCreditConfirmSnapshot, setResetCreditConfirmError],
    );

    useEffect(() => {
      const openRequestedDetails = () => {
        const id = getPendingCodexResetCreditDetails();
        const account = id ? accounts.find(account => account.id === id) : undefined;
        if (!account) return;
        clearPendingCodexResetCreditDetails();
        setActiveTab('overview');
        openResetCreditConfirmModal(account);
      };
      openRequestedDetails();
      window.addEventListener(CODEX_RESET_CREDIT_DETAILS_REQUEST, openRequestedDetails);
      return () => window.removeEventListener(CODEX_RESET_CREDIT_DETAILS_REQUEST, openRequestedDetails);
    }, [accounts, openResetCreditConfirmModal]);

    const closeResetCreditConfirmModal = useCallback(() => {
      if (resettingResetCreditAccountId) return;
      resetCreditConfirmRequestSeqRef.current += 1;
      setResetCreditConfirmAccountId(null);
      setResetCreditConfirmSnapshot(null);
      setResetCreditConfirmSelectedId("");
      setResetCreditConfirmLoading(false);
      setResetCreditConfirmActionLocked(false);
      setResetCreditConfirmError(null);
    }, [resettingResetCreditAccountId, setResetCreditConfirmError]);

    const changeResetCreditConfirmSelection = useCallback((creditId: string) => {
      setResetCreditConfirmSelectedId(creditId);
      setResetCreditConfirmError(null);
    }, [setResetCreditConfirmError]);

    const retryResetCreditConfirmLoad = useCallback(() => {
      if (!resetCreditConfirmAccountId) return;
      setResetCreditConfirmError(null);
      void loadResetCreditConfirmSnapshot(resetCreditConfirmAccountId, false);
    }, [loadResetCreditConfirmSnapshot, resetCreditConfirmAccountId, setResetCreditConfirmError]);

    const handleConfirmConsumeResetCredit = useCallback(async () => {
      const account = resetCreditConfirmAccount;
      const creditId = resetCreditConfirmSelectedId;
      if (!account || isResetCreditConfirmSubmitting || resetCreditConfirmActionLocked ||
          !resetCreditConfirmSnapshot?.credit_ids.includes(creditId)) return;

      setResetCreditConfirmError(null);
      setResettingResetCreditAccountId(account.id);

      try {
        const outcome = await codexService.consumeCodexResetCredit(account.id, creditId);
        codexResetCreditDetails.invalidate(account.id);
        if (outcome === "creditUnavailable" || outcome === "selectionChanged") {
          setResetCreditConfirmError(t("codex.quota.resetCreditReselect"));
          void loadResetCreditConfirmSnapshot(account.id, false);
          return;
        }
        if (outcome === "receiptMismatch") {
          setResetCreditConfirmActionLocked(true);
          setResetCreditConfirmError(t("codex.quota.resetCreditReceiptMismatch"));
          return;
        }
        try {
          await refreshQuota(account.id);
          setMessage({
            text: t("codex.quota.resetCreditConsumed", "已重置额度"),
          });
          setResetCreditConfirmAccountId(null);
        } catch (error) {
          setResetCreditConfirmActionLocked(true);
          setResetCreditConfirmError(
            t("codex.quota.resetCreditRefreshAfterConsumeFailed", {
              error: String(error).replace(/^Error:\s*/, ""),
            }),
          );
        }
      } catch (error) {
        setResetCreditConfirmError(
          t("codex.quota.resetCreditFailed", {
            error: String(error).replace(/^Error:\s*/, ""),
          }),
        );
        return;
      } finally {
        setResettingResetCreditAccountId(null);
      }
    }, [
      isResetCreditConfirmSubmitting,
      loadResetCreditConfirmSnapshot,
      refreshQuota,
      resetCreditConfirmAccount,
      resetCreditConfirmActionLocked,
      resetCreditConfirmSelectedId,
      resetCreditConfirmSnapshot,
      setMessage,
      setResetCreditConfirmError,
      t,
    ]);

    const handleRefreshSubscriptionInfo = useCallback(
      async (accountId: string) => {
        setRefreshingSubscriptionAccountId(accountId);
        try {
          await refreshSubscriptionInfo(accountId);
        } catch (error) {
          console.error(error);
        } finally {
          setRefreshingSubscriptionAccountId(null);
        }
      },
      [refreshSubscriptionInfo],
    );

    const editingAccountNoteAccount = useMemo(
      () =>
        accounts.find((account) => account.id === editingAccountNoteId) || null,
      [accounts, editingAccountNoteId],
    );
    const activeAccountNoteMode = editingAccountNoteId
      ? "account"
      : pendingOAuthNoteModalOpen
        ? "pendingOAuth"
        : null;
    const activeAccountNoteForm =
      activeAccountNoteMode === "pendingOAuth"
        ? pendingOAuthNoteForm
        : editingAccountNoteForm;
    const activeAccountNoteSaving =
      savingAccountNote ||
      (activeAccountNoteMode === "pendingOAuth" && savingPendingOAuthAccount);
    const activeAccountNoteDisplayName =
      activeAccountNoteMode === "pendingOAuth"
        ? pendingOAuthEmailInput.trim() ||
          t("codex.pendingAuth.emailLabel", "待授权账号")
        : editingAccountNoteAccount
          ? buildCodexAccountPresentation(editingAccountNoteAccount, t)
              .displayName
          : "";
    const activeAccountNoteEmail =
      activeAccountNoteMode === "pendingOAuth"
        ? pendingOAuthEmailInput.trim()
        : editingAccountNoteAccount?.email?.trim() || "";
    const activeAccountUsesPersonalAccessToken = Boolean(
      editingAccountNoteAccount &&
      isCodexOpaqueAccessTokenOnlyAccount(editingAccountNoteAccount),
    );

    const reauthorizeAccountNoteEmail =
      editingAccountNoteAccount &&
      !isCodexApiKeyAccount(editingAccountNoteAccount) &&
      !isCodexChatgptPlanAccount(editingAccountNoteAccount) &&
      !isCodexAgentIdentityAccount(editingAccountNoteAccount) &&
      !isCodexWebSessionAccount(editingAccountNoteAccount) &&
      !isCodexPendingOAuthAccount(editingAccountNoteAccount) &&
      !activeAccountUsesPersonalAccessToken
        ? () => openCodexAddModal("oauth", editingAccountNoteAccount, { fromAccountNote: true })
        : null;

    const refreshSavedMfaRecords = useCallback(() => {
      setSavedMfaRecords(loadSavedMfaRecords());
    }, []);

    const resetAccountNoteMailPreview = useCallback(() => {
      accountNoteMailPreviewSeqRef.current += 1;
      accountNoteMailPreviewSnapshotRef.current = null;
      setAccountNoteMailPreview(null);
      setAccountNoteMailPreviewError(null);
      setAccountNoteMailPreviewLoading(false);
    }, []);

    const fetchAccountNoteMailPreviewForUrl = useCallback(
      async (rawUrl: string) => {
        const mailUrl = rawUrl.trim();
        accountNoteMailPreviewSeqRef.current += 1;
        const requestSeq = accountNoteMailPreviewSeqRef.current;
        setAccountNoteMailPreview(null);
        setAccountNoteMailPreviewError(null);
        if (!mailUrl) {
          accountNoteMailPreviewSnapshotRef.current = null;
          setAccountNoteMailPreviewLoading(false);
          return;
        }

        setAccountNoteMailPreviewLoading(true);
        try {
          const response =
            await codexService.fetchCodexAccountNoteMailUrl(mailUrl);
          if (accountNoteMailPreviewSeqRef.current !== requestSeq) return;
          const preview = findFirstMailVerificationCode(response.body);
          if (!preview) {
            setAccountNoteMailPreviewError(
              t("codex.accountNote.mailPreviewNoCode", "未匹配到连续 6 位验证码"),
            );
            return;
          }
          const previousPreview = accountNoteMailPreviewSnapshotRef.current;
          const status =
            previousPreview?.mailUrl === mailUrl
              ? previousPreview.code === preview.code
                ? "unchanged"
                : "changed"
              : "initial";
          accountNoteMailPreviewSnapshotRef.current = {
            mailUrl,
            code: preview.code,
          };
          setAccountNoteMailPreview({
            ...preview,
            fetchedAt: Date.now(),
            truncated: response.truncated,
            status,
          });
        } catch (error) {
          if (accountNoteMailPreviewSeqRef.current !== requestSeq) return;
          const rawError = String(error).replace(/^Error:\s*/, "");
          const httpError = rawError.match(/^MAIL_PREVIEW_HTTP_FAILED:(\d+)$/);
          const errorDetail =
            rawError === "MAIL_URL_EMPTY"
              ? t("codex.accountNote.mailPreviewUrlRequired", "请输入邮件地址")
              : rawError === "MAIL_URL_INVALID"
                ? t(
                    "codex.accountNote.mailPreviewUrlInvalid",
                    "邮件地址格式无效，请输入完整的 http:// 或 https:// 地址",
                  )
                : rawError === "MAIL_URL_UNSUPPORTED_SCHEME"
                  ? t(
                      "codex.accountNote.mailPreviewUnsupportedProtocol",
                      "邮件地址仅支持 http 或 https 协议",
                    )
                  : httpError
                    ? t("codex.accountNote.mailPreviewHttpFailed", {
                        defaultValue: "邮件地址请求失败：HTTP {{status}}",
                        status: httpError[1],
                      })
                    : rawError
                        .replace(/^MAIL_PREVIEW_CLIENT_FAILED:\s*/, "")
                        .replace(/^MAIL_PREVIEW_REQUEST_FAILED:\s*/, "")
                        .replace(/^MAIL_PREVIEW_READ_FAILED:\s*/, "");
          setAccountNoteMailPreviewError(
            t("codex.accountNote.mailPreviewFetchFailed", {
              error: errorDetail,
              defaultValue: "读取邮件失败：{{error}}",
            }),
          );
        } finally {
          if (accountNoteMailPreviewSeqRef.current === requestSeq) {
            setAccountNoteMailPreviewLoading(false);
          }
        }
      },
      [t],
    );

    const updateActiveAccountNoteForm = useCallback(
      (update: Partial<CodexAccountNoteFormState>) => {
        if (activeAccountNoteMode === "pendingOAuth") {
          setPendingOAuthNoteForm((prev) => ({ ...prev, ...update }));
          setPendingOAuthFieldErrors((prev) => ({
            ...prev,
            twoFactorSecret: undefined,
          }));
        } else {
          setEditingAccountNoteForm((prev) => ({ ...prev, ...update }));
        }
        setAccountNoteFieldErrors((prev) => ({
          ...prev,
          twoFactorSecret: undefined,
        }));
        if (Object.prototype.hasOwnProperty.call(update, "mailUrl")) {
          resetAccountNoteMailPreview();
        }
        setAccountNoteError(null);
      },
      [activeAccountNoteMode, resetAccountNoteMailPreview, setAccountNoteError],
    );

    const { status: accountNoteReadStatus, start: loadAccountNote, reset: resetAccountNoteRead, retry: retryAccountNoteRead } = useAccountFormLoad();
    const openAccountNoteModal = useCallback(
      (snapshot: CodexAccount) => {
        setAccountNotePausedForReauth(false);
        if (accountNotePausedForReauth && editingAccountNoteId === snapshot.id) {
          return;
        }
        noteEditRef.current = null;
        setSavingAccountNote(false);
        setEditingAccountNoteId(snapshot.id);
        setEditingAccountNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
        setPendingOAuthNoteModalOpen(false);
        setAccountNoteFieldErrors({});
        setAccountNoteSecretVisible(false);
        setAccountNotePasswordVisible(false);
        setAccountNoteCopiedKey(null);
        setAccountNoteMfaPickerOpen(false);
        resetAccountNoteMailPreview();
        refreshSavedMfaRecords();
        setAccountNoteError(null);
        loadAccountNote(() => readCodexAccountForEditing(snapshot), account => {
          const original = buildCodexAccountNoteForm(account);
          noteEditRef.current = { id: account.id, original, saving: false };
          setEditingAccountNoteForm(original);
          void fetchAccountNoteMailPreviewForUrl(account.mail_url ?? "");
        }, error => setAccountNoteError(error ? t('messages.actionFailed', {
          action: t('codex.accountNote.short'), error: String(error),
        }) : null));
      },
      [
        accountNotePausedForReauth,
        editingAccountNoteId,
        fetchAccountNoteMailPreviewForUrl,
        loadAccountNote,
        refreshSavedMfaRecords,
        resetAccountNoteMailPreview,
        setAccountNoteError,
        t,
      ],
    );

    const openPendingOAuthNoteModal = useCallback(() => {
      resetAccountNoteRead();
      noteEditRef.current = null;
      setSavingAccountNote(false);
      setEditingAccountNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
      setPendingOAuthNoteModalOpen(true);
      setEditingAccountNoteId(null);
      setAccountNoteFieldErrors({});
      setAccountNoteSecretVisible(false);
      setAccountNotePasswordVisible(false);
      setAccountNoteCopiedKey(null);
      setAccountNoteMfaPickerOpen(false);
      resetAccountNoteMailPreview();
      refreshSavedMfaRecords();
      setAccountNoteError(null);
      void fetchAccountNoteMailPreviewForUrl(pendingOAuthNoteForm.mailUrl);
    }, [
      fetchAccountNoteMailPreviewForUrl,
      pendingOAuthNoteForm.mailUrl,
      refreshSavedMfaRecords,
      resetAccountNoteMailPreview,
      resetAccountNoteRead,
      setAccountNoteError,
    ]);

    const closeAccountNoteModal = useCallback(() => {
      if (savingAccountNote || savingPendingOAuthAccount) return;
      setAccountNotePausedForReauth(false);
      resetAccountNoteRead();
      noteEditRef.current = null;
      setEditingAccountNoteId(null);
      setEditingAccountNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
      setPendingOAuthNoteModalOpen(false);
      setAccountNoteFieldErrors({});
      setAccountNoteSecretVisible(false);
      setAccountNotePasswordVisible(false);
      setAccountNoteCopiedKey(null);
      setAccountNoteMfaPickerOpen(false);
      resetAccountNoteMailPreview();
      setAccountNoteError(null);
    }, [
      resetAccountNoteMailPreview,
      resetAccountNoteRead,
      savingAccountNote,
      savingPendingOAuthAccount,
      setAccountNoteError,
    ]);

    const handleSubmitAccountNote = useCallback(async () => {
      if (!activeAccountNoteMode || activeAccountNoteSaving || accountNoteReadStatus !== 'ready') return;
      if (activeAccountNoteMode === "pendingOAuth" && pendingOAuthFieldErrors.email) return;
      const edit = noteEditRef.current;
      if (activeAccountNoteMode === "account") {
        if (!edit || edit.id !== editingAccountNoteId || edit.saving) return;
        edit.saving = true;
      } else if (edit) {
        return;
      }
      setSavingAccountNote(true);
      setAccountNoteError(null);
      setAccountNoteFieldErrors({});
      try {
        // The native writer merges partial edits under a lock. Sending the
        // entire stale snapshot here would undo changes from another window.
        const noteUpdate: Partial<CodexAccountNoteFormState> = {};
        const fields = [
          "note", "accountPassword", "phoneNumber", "mailUrl", "twoFactorSecret", "chatgptAccountId",
        ] as const;
        for (const field of fields) {
          if (field === "chatgptAccountId" && !activeAccountUsesPersonalAccessToken) continue;
          const value = activeAccountNoteForm[field];
          if (!edit || value !== edit.original[field]) noteUpdate[field] = value;
        }
        const rawTwoFactorSecret = noteUpdate.twoFactorSecret?.trim() ?? "";
        const parsedTwoFactorSecret = rawTwoFactorSecret
          ? parseCodexLoginSecret(rawTwoFactorSecret)
          : null;
        if (rawTwoFactorSecret && !parsedTwoFactorSecret) {
          setAccountNoteFieldErrors({
            twoFactorSecret: t("codex.accountNote.twoFactorSecretInvalid"),
          });
          return;
        }
        if (noteUpdate.twoFactorSecret !== undefined) {
          noteUpdate.twoFactorSecret = parsedTwoFactorSecret ?? "";
        }

        // A Codex note belongs to this account only. Do not create an
        // independent recovery or search-history copy when a form is edited.
        if (activeAccountNoteMode === "pendingOAuth") {
          setPendingOAuthNoteForm({
            ...activeAccountNoteForm,
            ...noteUpdate,
          });
          setPendingOAuthFieldErrors((prev) => ({
            ...prev,
            twoFactorSecret: undefined,
          }));
        } else if (edit) {
          if (Object.keys(noteUpdate).length) {
            await store.updateAccountNote(edit.id, noteUpdate);
          }
          if (noteEditRef.current !== edit) return;
          setEditingAccountNoteForm(EMPTY_CODEX_ACCOUNT_NOTE_FORM);
        } else {
          return;
        }
        setMessage({
          text: t("codex.accountNote.saved", "账号备注已保存"),
          tone: "success",
        });
        setEditingAccountNoteId(null);
        setPendingOAuthNoteModalOpen(false);
        setAccountNoteCopiedKey(null);
        setAccountNoteMfaPickerOpen(false);
        resetAccountNoteMailPreview();
      } catch (error) {
        if (noteEditRef.current !== edit) return;
        setAccountNoteError(
          t("codex.accountNote.saveFailed", {
            error: String(error).replace(/^Error:\s*/, ""),
            defaultValue: "保存账号备注失败：{{error}}",
          }),
        );
        return;
      } finally {
        if (edit) edit.saving = false;
        if (noteEditRef.current === edit) setSavingAccountNote(false);
      }
      noteEditRef.current = null;
    }, [
      accountNoteReadStatus,
      activeAccountNoteForm,
      activeAccountNoteMode,
      activeAccountNoteSaving,
      pendingOAuthFieldErrors.email,
      activeAccountUsesPersonalAccessToken,
      editingAccountNoteId,
      setAccountNoteError,
      setMessage,
      resetAccountNoteMailPreview,
      store,
      t,
    ]);

    const copyAccountNoteValue = useCallback(
      async (copyKey: string, value?: string | null) => {
        const text = value?.trim();
        if (!text) return;
        try {
          await navigator.clipboard.writeText(text);
          setAccountNoteCopiedKey(copyKey);
          window.setTimeout(() => {
            setAccountNoteCopiedKey((current) =>
              current === copyKey ? null : current,
            );
          }, 1200);
        } catch {
          setAccountNoteError(
            t("common.shared.export.copyFailed", "复制失败，请手动复制"),
          );
        }
      },
      [setAccountNoteError, t],
    );

    const handleRefreshAccountNoteMailPreview = useCallback(() => {
      void fetchAccountNoteMailPreviewForUrl(activeAccountNoteForm.mailUrl);
    }, [activeAccountNoteForm.mailUrl, fetchAccountNoteMailPreviewForUrl]);

    const handleOpenAccountNoteMailUrl = useCallback(async () => {
      const mailUrl = activeAccountNoteForm.mailUrl.trim();
      if (!mailUrl) return;
      try {
        await openUrl(mailUrl);
      } catch (error) {
        setAccountNoteError(
          t("codex.accountNote.mailOpenFailed", {
            error: String(error).replace(/^Error:\s*/, ""),
            defaultValue: "打开邮件地址失败：{{error}}",
          }),
        );
      }
    }, [activeAccountNoteForm.mailUrl, setAccountNoteError, t]);

    const renderAccountNoteButton = useCallback(
      (account: CodexAccount, className = "codex-account-note-chip") => {
        const hasNote = hasCodexAccountNoteDetails(account);
        return (
          <button
            type="button"
            className={`${className} ${hasNote ? "has-note" : "empty-note"}`}
            onClick={() => openAccountNoteModal(account)}
            title={
              hasNote
                ? getCodexAccountNoteTitle(
                    account,
                    t("codex.accountNote.short", "账号备注"),
                  )
                : t("codex.accountNote.emptyTitle", "填写账号备注")
            }
          >
            <FileText size={12} />
            <span>
              {hasNote
                ? t("codex.accountNote.short", "账号备注")
                : t("codex.accountNote.addShort", "加备注")}
            </span>
          </button>
        );
      },
      [openAccountNoteModal, t],
    );
  return {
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
    accountNotePausedForReauth,
    reauthorizeAccountNoteEmail,
    activeAccountNoteForm,
    activeAccountNoteMode,
    activeAccountNoteSaving,
    activeAccountUsesPersonalAccessToken,
    activeBatchImportCheckQuota,
    activeGroupId,
    activeTab,
    addingLocalAccessAccountId,
    addMessage,
    addStatus,
    addTab,
    codexAddRevisionRef,
    apiKeyUsageDetailAccountId,
    applyAccountSnapshot,
    assignCodexAccountsToTargetGroup,
    availableTags,
    batchDeleteBusy,
    batchDeleteJob,
    batchDeleteModalError,
    batchDeleteRefreshedCompletedRef,
    batchDeleteRemoveIdsRef,
    batchImportBusy,
    batchImportCheckQuota,
    batchImportCounts,
    batchImportError,
    batchImportFilePaths,
    batchImportMinimumQuota,
    batchImportOpen,
    batchImportPreview,
    batchImportProgress,
    batchImportProgressCurrent,
    batchImportProgressPercent,
    batchImportProgressTotal,
    batchImportResult,
    batchImportSelectableIds,
    batchImportSelectableIdSet,
    batchImportSelectedCountLabel,
    batchImportSelectedIds,
    batchImportSelectedSelectableCount,
    batchImportSessionId,
    batchImportSessionIdRef,
    batchImportTagsInput,
    batchImportTargetGroupId,
    batchImportUnlistenersRef,
    batchImportVisibleItems,
    buildResetCreditsTitle,
    canOpenFormattedExportSavedDirectory,
    cleanupBatchImportListeners,
    clearAllOverviewFilters,
    clearFilterTypes,
    clearGroupFilter,
    clearTagFilter,
    cliLaunchingAccountId,
    cliLaunchModal,
    closeAccountNoteModal,
    closeAddModal,
    closeCliLaunchModal,
    closeCodexAddModal,
    closeExternalImportProgressModal,
    closeResetCreditConfirmModal,
    cockpitApiPanelAccountId,
    codexAccountsRef,
    codexAddTargetGroup,
    codexAddTargetGroupId,
    codexCliInstanceDefaultsRef,
    codexGroups,
    codexInstanceStore,
    confirmDeleteTag,
    copyAccountNoteValue,
    copyFormattedExportJson,
    copyFormattedExportSavedPath,
    currentAccount,
    deleteConfirm,
    deleteConfirmError,
    deleteConfirmErrorScrollKey,
    deletingGroup,
    deletingTag,
    ensureLocalAccessEntryVisible,
    exportCanIncludeSensitiveNotes,
    exportFormat,
    exportFormatOptions,
    exportHasAgentIdentity,
    exporting,
    exportJsonHidden,
    exportModalError,
    exportModalErrorScrollKey,
    externalImportProgress,
    externalImportSyncError,
    fetchAccounts,
    fetchCurrentAccount,
    fetchSponsorState,
    filterTypes,
    formatDate,
    formatResetCreditAbsoluteTime,
    formatResetCreditTime,
    formattedExportJsonContent,
    formattedExportJsonCopied,
    formattedExportModalCustomContent,
    formattedExportPathCopied,
    formattedExportSavedPath,
    formattedSavingExportJson,
    fullQuotaWakeupOpenRequest,
    fullQuotaWakeupOpenSignalRef,
    getResetCreditDetails,
    getResetCreditsAvailable,
    getResetCreditStatusLabel,
    getResetCreditStatusTone,
    getScopedSelectedCount,
    groupByTag,
    groupDeleteConfirm,
    groupDeleteError,
    groupDeleteErrorScrollKey,
    groupFilter,
    groupQuickAddGroupId,
    handleChangeOverviewLayoutMode,
    handleCloseExportModal,
    handleConfirmConsumeResetCredit,
    handleCopyReauthEmail,
    handleDelete,
    handleExport,
    handleExportByIds,
    handleOpenAccountNoteMailUrl,
    handleRefresh,
    handleRefreshAccountNoteMailPreview,
    handleRefreshAll,
    handleRefreshSubscriptionInfo,
    handleSaveTags,
    handleSubmitAccountNote,
    handleSyncImportedToApiServiceChange,
    handleToggleExportJsonHidden,
    hideRelayQuota,
    hydrateAccountProfilesIfNeeded,
    importApiServiceGuideCount,
    importing,
    includeExportSensitiveNotes,
    isAllFilteredSelected,
    isAvailableResetCredit,
    isMacOS,
    isResetCreditConfirmSubmitting,
    loading,
    localAccessAddressKind,
    localAccessCollection,
    localAccessCopiedField,
    localAccessDetailsExpanded,
    localAccessEntryVisible,
    localAccessHealthActionBusy,
    localAccessHideSubmitting,
    localAccessKeyVisible,
    localAccessLaunchCurrent,
    localAccessModalMode,
    localAccessRefreshing,
    localAccessSaving,
    localAccessSidecarRestarting,
    localAccessStarting,
    localAccessState,
    maskAccountText,
    message,
    normalizeTag,
    openAccountNoteModal,
    openCodexAddModal,
    openFormattedExportSavedDirectory,
    openPendingOAuthNoteModal,
    openResetCreditConfirmModal,
    openTagModal,
    overviewLayoutMode,
    page,
    pendingOAuthEmailInput,
    pendingOAuthFieldErrors,
    pendingOAuthHasNoteDetails,
    pendingOAuthNoteForm,
    pendingWebSessionImport,
    privacyModeEnabled,
    quotaErrorDetail,
    reauthEmailCopied,
    reauthRetryInstance,
    reauthRetrySwitch,
    reauthRetryOAuthBinding,
    reauthTargetAccount,
    savedLoginChoice,
    reauthTargetAccountId,
    reauthTargetEmail,
    refreshAccountsAfterBatchDelete,
    refreshing,
    refreshingAll,
    refreshingGroupId,
    refreshingSubscriptionAccountId,
    refreshSavedMfaRecords,
    reloadCodexGroups,
    reloadLocalAccessState,
    removingGroupAccountIds,
    renderAccountNoteButton,
    reportExportModalError,
    requestDeleteTag,
    resetBatchImportState,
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
    resettingResetCreditAccountId,
    resolveValidCodexGroupId,
    savedMfaRecords,
    saveFormattedExportJson,
    savingPendingOAuthAccount,
    searchQuery,
    selected,
    selectedTerminal,
    setAccountNoteError,
    setAccountNoteFieldErrors,
    setAccountNoteMfaPickerOpen,
    setAccountNotePasswordVisible,
    setAccountNoteSecretVisible,
    setActiveGroupId,
    setActiveTab,
    setAddingLocalAccessAccountId,
    setApiKeyUsageDetailAccountId,
    setBatchDeleteBusy,
    setBatchDeleteJob,
    setBatchDeleteModalError,
    setBatchImportBusy,
    setBatchImportCheckQuota,
    setBatchImportError,
    setBatchImportFilePaths,
    setBatchImportFilter,
    setBatchImportMinimumQuota,
    setBatchImportOpen,
    setBatchImportPreview,
    setBatchImportProgress,
    setBatchImportResult,
    setBatchImportSelectedIds,
    setBatchImportSessionId,
    setBatchImportTagsInput,
    setBatchImportTargetGroupId,
    setCliLaunchingAccountId,
    setCliLaunchModal,
    setCockpitApiPanelAccountId,
    setCodexAddTargetGroupId,
    setDeleteConfirm,
    setDeletingGroup,
    setExportFormat,
    setExternalImportSyncError,
    setFullQuotaWakeupOpenRequest,
    setGroupByTag,
    setGroupDeleteConfirm,
    setGroupDeleteError,
    setGroupQuickAddGroupId,
    setImportApiServiceGuideCount,
    setImporting,
    setIncludeExportSensitiveNotes,
    setIsAllFilteredSelected,
    setLocalAccessAddressKind,
    setLocalAccessCopiedField,
    setLocalAccessDetailsExpanded,
    setLocalAccessEntryVisible,
    setLocalAccessHealthActionBusy,
    setLocalAccessHideSubmitting,
    setLocalAccessKeyVisible,
    setLocalAccessLaunchCurrent,
    setLocalAccessModalMode,
    setLocalAccessRefreshing,
    setLocalAccessSaving,
    setLocalAccessSidecarRestarting,
    setLocalAccessStarting,
    setLocalAccessState,
    setMessage,
    setPendingOAuthEmailInput,
    setPendingOAuthFieldErrors,
    setPendingOAuthNoteForm,
    setPendingWebSessionImport,
    setQuotaErrorDetail,
    setReauthRetryOAuthBinding,
    setReauthTargetAccount,
    setSavedLoginChoice,
    setRefreshingGroupId,
    setRemovingGroupAccountIds,
    setSavedMfaRecords,
    setSavingPendingOAuthAccount,
    setSearchQuery,
    setSelected,
    setSelectedTerminal,
    setShowAddToCodexGroupModal,
    setShowCodexGroupModal,
    setShowLocalAccessHealthModal,
    setShowLocalAccessHideConfirm,
    setShowLocalAccessModal,
    setShowLocalAccessQuotaStatsModal,
    setShowTagFilter,
    setShowTagModal,
    setSortBy,
    setSortDirection,
    setTagDeleteConfirm,
    setTokenImportProgress,
    setTokenInput,
    setWakeupPresetManagerSignal,
    shouldShowPendingOAuthDraftForm,
    showAddModal,
    showAddToCodexGroupModal,
    showCodexGroupModal,
    showExportModal,
    showLocalAccessHealthModal,
    showLocalAccessHideConfirm,
    showLocalAccessModal,
    showLocalAccessQuotaStatsModal,
    showTagFilter,
    showTagModal,
    sortBy,
    sortDirection,
    sponsorModule,
    store,
    switchAccount,
    syncImportedAccountsToApiService,
    syncImportedToApiService,
    t,
    tagDeleteConfirm,
    tagDeleteConfirmError,
    tagDeleteConfirmErrorScrollKey,
    tagFilter,
    tagFilterRef,
    terminalOptions,
    toggleFilterTypeValue,
    toggleGroupFilterValue,
    togglePrivacyMode,
    toggleSelect,
    toggleSelectAll,
    toggleTagFilterValue,
    tokenImportProgress,
    tokenInput,
    untaggedKey,
    updateAccountInstanceAccess,
    updateAccountName,
    updateActiveAccountNoteForm,
    updateApiKeyBoundOAuthAccount,
    updateApiKeyCredentials,
    validateApiKeyCredentialInputs,
    viewMode,
    wakeupPresetManagerSignal,
  };
}
