import { guideAdded, guideUsed } from '../components/account-guide/model';
import { resolveOpenAIUsageConfig, resolveAccountUsageBaseUrl, isOpenAIOfficialUsageAccount } from '../utils/openaiOfficialUsage';
import { prepareCodexServiceJoins } from "../utils/codexServiceJoin";
import { scrollElementIntoView } from "../utils/reducedMotion";
import { chatGptPlanErrorKey, listChatGptPlanAccounts } from "../services/chatgptPlanService";
import { canChooseCodexServiceAuthorization } from "../utils/codexAccountServiceNavigation";
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { isCodexRemoteGateway } from '../utils/codexRemotePresentation';
import { listenSafely as listen } from "../utils/tauriEventListener";
import { subscribeVisibleInterval } from "../utils/mainWindowContentVisibility";
import { useState, useEffect, useLayoutEffect, useMemo, useCallback, useRef, type ReactElement } from "react";
import { RefreshCw, CircleAlert, Eye, EyeOff, Link2 } from "lucide-react";
import * as codexService from "../services/codexService";
import { readCodexAccountForEditing, useCodexAccountStore } from "../stores/useCodexAccountStore";
import { useAccountFormLoad } from "../hooks/useAccountFormLoad";
import * as codexInstanceService from "../services/codexInstanceService";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { presentWindowsOperationError } from "../utils/windowsOperationDialog";
import { isCodexPendingOAuthAccount, isCodexApiKeyAccount, isCodexAgentIdentityAccount, isCodexWebSessionAccount, isCodexNewApiAccount } from "../types/codex";
import { isCodexOAuthBindingEligibleAccount, resolveImportedCodexAccountIdsForLocalAccess } from "../utils/codexLocalAccessAccounts";
import { buildCodexLocalImportInstanceOptions, type CodexLocalImportInstanceOption } from "../utils/codexLocalImportInstances";
import { buildCodexAccountPresentation } from "../presentation/platformAccountPresentation";
import { recoverCodexBatchImportStartFromPreview } from "../utils/codexBatchImportQueue";
import { CodexSwitchAccountError } from "../utils/codexSwitchAuthFailure";
import { requestCodexOpenAddAccount } from "../utils/codexAddAccountRequest";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
 import {
   DEFAULT_CODEX_INSTANCE_ID,
   type CodexLaunchPreviewLaunchOptions,
 } from "../components/codex/CodexLaunchPreviewModal";
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';
import { isCodexLaunchUnconfirmed } from '../utils/codexLaunchConfirmation';
import {
  CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY,
  persistCodexLaunchPreviewLastInstanceId,
  readCodexLaunchPreviewLastInstanceId,
} from "../utils/codexLaunchPreviewInstancePreference";
 import { canShowCodexProviderBalance, isApiKeyFunUsageAccount, isDeepSeekAccount, isMoonshotBalanceUrl, isCodexApiKeyUsageQueryEligible, resolveCodexProviderBindAccountId } from "../utils/codexDeepSeekAccess";
import { contextWindowDraftsFromRecord, parseContextWindowDrafts } from "../utils/codexModelContextWindows";
import type { CodexAccount } from "../types/codex";
import type { CodexAccountRefreshOutcome } from "../utils/codexQuotaRefreshFeedback";
import { CODEX_API_SERVICE_BIND_ID, type InstanceProfile } from "../types/instance";
import { inspectCodexAccountPaste, parseCodexAccountRow, shouldReviewCodexAccountPaste } from "../utils/codexAccountPaste";
import { codexLoginEmailKey, resolveSavedCodexLogin, resolveSavedCodexLogins, type CodexLoginWindow } from "../utils/codexSavedLogin";
import { findCodexWebSessionImports, splitCodexImportPayloads } from "../utils/codexJsonImportProgress";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { resolveCodexProviderCapabilityProfile } from "../utils/codexProviderGateway";
import { CODEX_API_PROVIDER_CUSTOM_ID, findCodexApiProviderPresetById, resolveCodexApiProviderPresetId, resolveOllamaLocalPlaceholderKey } from "../utils/codexProviderPresets";
import { APIKEY_FUN_PROVIDER_BASE_URL } from "../utils/apikeyFunLinks";
import { APIKEY_FUN_PREFILL_EVENT, consumeApiKeyFunPrefill, type ApiKeyFunPrefillPayload } from "../utils/apiKeyFunPrefill";
import { OPENAI_USAGE_CONFIG_CHANGED_EVENT, findCodexModelProviderForAccount, queryCodexModelProviderUsage, saveCodexModelProviderDetectedIntegrationType, type CodexModelProvider, syncImportedCodexModelProviders, upsertCodexModelProviderFromCredential } from "../services/codexModelProviderService";
import { customProviderUsageBinding, customProviderUsageForRequest } from "../utils/codexCustomProviderUsage";
import { resolveCodexModelProviderForApiKey } from "../utils/codexModelProviderKeyConfig";
import { buildCodexModelProviderAccountSnapshot, mergeCodexModelProviderCredentialInput } from "../utils/codexModelProviderAccountSync";
import { CODEX_API_KEY_USAGE_REFRESHED_EVENT, readCodexApiKeyUsageCache, writeCodexApiKeyUsageCache, type CodexApiKeyUsageState } from "../services/codexApiKeyUsageRefreshService";
import { isModelProviderUsageUnavailableError, isRelayBalanceDisabledError, listModelProviderModels } from "../services/modelProviderUsageService";
import { prefetchCodexLaunchModels } from "../services/codexLaunchModelDiscovery";
import md5 from "blueimp-md5";
import { CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY, DEFAULT_CODEX_API_BASE_URL, inferCodexAccountProviderMode, isRelayApiProviderTemplateId, isSameHttpBaseUrl, joinFilePath, maskCodexApiKey, normalizeHttpBaseUrl, normalizePathForCompare, OPENAI_OFFICIAL_PRESET_ID, parseApiModelCatalogText, parseOAuthQuotaReservePercent, persistLastCodexCliWorkingDir, readLastCodexCliWorkingDir, sanitizeCodexCliInstanceName, type CodexCliInstanceDraft, type CodexCliLaunchModalState, type OAuthBindingQuotaReserveFieldErrors } from "./codexAccountsControllerModel";
import { useCodexApiKeyUsageFormatting } from "./codexApiKeyUsageFormatting";
import { renderCodexApiKeyUsagePanel } from "./codexApiKeyUsagePanel";
import type { CodexAccountsAccessControllerContext } from "./codexAccountsAccessControllerContract";
import { DEFAULT_OAUTH_HOURLY_QUOTA_RESERVE_PERCENT, DEFAULT_OAUTH_WEEKLY_QUOTA_RESERVE_PERCENT, resolveOAuthBindingQuotaReserve } from "./codexAccountsControllerModel";
import { useCodexAccountSync } from "../hooks/useCodexAccountSync";

/** 封装 useCodexAccountsPageController 的 useCodexAccountsAccessController 业务域状态与动作。 */
export function useCodexAccountsAccessController(context: CodexAccountsAccessControllerContext) {
  const accountsLoaded = useCodexAccountStore((state) => state.accountsLoaded);
  const {
    accounts,
    addTab,
    apiBaseUrlInput,
    apiKeyFunPrefillModelCatalogRef,
    apiKeyInput,
    apiKeyUsageInFlightRef,
    apiKeyUsageMap,
    apiModelCatalogDraft,
    apiModelContextWindowsInput,
    apiProviderPresetExplicitlySelectedRef,
    apiProviderPresetId,
    apiSyncModelCatalogToCodex,
    assignCodexAccountsToTargetGroup,
    batchImportBusy,
    batchImportCheckQuota,
    batchImportFilePaths,
    batchImportPreview,
    batchImportResult,
    batchImportSelectableIdSet,
    batchImportSelectedIds,
    batchImportSessionId,
    batchImportSessionIdRef,
    batchImportTagsInput,
    batchImportTargetGroupId,
    batchImportUnlistenersRef,
    boundLocalAccessOAuthAccount,
    buildApiProviderPayload,
    cleanupBatchImportListeners,
    cliLaunchingAccountId,
    cliLaunchModal,
    closeAddModal,
    codexAccountsRef,
    codexAddTargetGroupId,
    codexCliInstanceDefaultsRef,
    codexInstanceStore,
    deepSeekUsageRetryIdsRef,
    defaultApiProviderPresetId,
    editingApiKeyNameId,
    editingApiKeyNameValue,
    ensureLocalAccessEntryVisible,
    fetchAccounts,
    fetchCurrentAccount,
    formatDate,
    hideRelayQuota,
    inlineRenameDiscardRef,
    localAccessCollection,
    managedProviderId,
    managedProviders,
    maskAccountText,
    newManagedProviderNameInput,
    oauthAccounts,
    oauthBindingAccount,
    oauthBindingAutoSwitch,
    oauthBindingHourlyReserveDraft,
    oauthBindingHourlyReserveInputRef,
    oauthBindingQuotaReserve,
    oauthBindingSaving,
    oauthBindingTargetKind,
    oauthBindingWeeklyReserveDraft,
    oauthBindingWeeklyReserveInputRef,
    openCodexAddModal,
    pastedOAuthTargetRef,
    page,
    pendingApiKeyFunCodexPrefillRef,
    quickSwitchAccount,
    quickSwitchSubmitting,
    reloadManagedProviders,
    reloadCodexGroups,
    resetBatchImportState,
    resolveManagedProviderIdForAccount,
    resolveValidCodexGroupId,
    selectedManagedProvider,
    selectedManagedProviderApiKey,
    selectedOAuthBindingAccount,
    selectedQuickSwitchApiKey,
    selectedQuickSwitchProvider,
    selectedTerminal,
    setAddMessage,
    setAddStatus,
    setApiBaseUrlInput,
    setApiKeyInput,
    setApiKeyInputVisible,
    setApiKeyUsageMap,
    setApiModelCatalogError,
    setApiModelCatalogFetching,
    setApiModelCatalogInput,
    setApiModelContextWindowsInput,
    setApiProviderPresetId,
    setApiSyncModelCatalogToCodex,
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
    setBatchImportTargetGroupId,
    setCliLaunchingAccountId,
    setCliLaunchModal,
    setEditingApiKeyCredentialsId,
    setEditingApiKeyNameId,
    setEditingApiKeyNameValue,
    setImportApiServiceGuideCount,
    setImporting,
    setLocalAccessLaunchCurrent,
    setLocalAccessSaving,
    setLocalAccessState,
    setManagedProviderApiKeyId,
    setManagedProviderId,
    setMessage,
    setReauthRetryOAuthBinding,
    setNewManagedProviderNameInput,
    setOauthBindingAccountId,
    setOauthBindingAutoSwitch,
    setOauthBindingError,
    setOauthBindingHourlyReserveDraft,
    setOauthBindingQuotaReserve,
    setOauthBindingQuotaReserveEditorOpen,
    setOauthBindingQuotaReserveFieldErrors,
    setOauthBindingSaving,
    setOauthBindingSelectedAccountId,
    setOauthBindingTargetKind,
    setOauthBindingWeeklyReserveDraft,
    setPendingWebSessionImport,
    setQuickSwitchAccountId,
    setQuickSwitchApiKeyId,
    setQuickSwitchError,
    setQuickSwitchProviderId,
    setQuickSwitchSubmitting,
    setSavingApiKeyNameId,
    setSwitching,
    setTokenImportProgress,
    setTokenInput,
    setVisibleApiKeyAccountIds,
    showAddModal,
    skipManagedProviderApiKeyAutofillRef,
    sponsorApiProviderTemplates,
    switchAccount,
    syncImportedAccountsToApiService,
    syncImportedToApiService,
    t,
    tokenInput,
    updateAccountInstanceAccess,
    updateAccountName,
    updateApiKeyBoundOAuthAccount,
    updateApiKeyCredentials,
    validateApiKeyCredentialInputs,
    visibleApiKeyAccountIds,
  } = context;

  useEffect(() => {
    const clearCancelledSwitchingState = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          type?: string;
          accountId?: string;
          cancelled?: boolean;
        }>
      ).detail;
      if (
        !detail ||
        (detail.type !== "cancelled" && detail.cancelled !== true) ||
        !detail.accountId
      ) {
        return;
      }
      // 后端切换事务仍会在安全检查点继续收尾，但用户已经取消后，账号卡片不应
      // 等待原 Promise 最终返回才停止旋转。只清理当前对应账号，避免影响其它操作。
      setSwitching((currentAccountId) =>
        currentAccountId === detail.accountId ? null : currentAccountId,
      );
    };

    window.addEventListener(
      "codex-switch-progress",
      clearCancelledSwitchingState,
    );
    return () => {
      window.removeEventListener(
        "codex-switch-progress",
        clearCancelledSwitchingState,
      );
    };
  }, [setSwitching]);

  const resolveBoundOAuthAccount = useCallback(
      (account: CodexAccount) => {
        const boundId = (account.bound_oauth_account_id || "").trim();
        if (!boundId) return null;
        return oauthAccounts.find((item) => item.id === boundId) ?? null;
      },
      [oauthAccounts],
    );

    const resetOAuthBindingModal = useCallback(() => {
      setOauthBindingTargetKind(null);
      setOauthBindingAccountId(null);
      setOauthBindingSelectedAccountId("");
      setOauthBindingAutoSwitch(false);
      setOauthBindingQuotaReserve(null);
      setOauthBindingQuotaReserveEditorOpen(false);
      setOauthBindingHourlyReserveDraft("");
      setOauthBindingWeeklyReserveDraft("");
      setOauthBindingQuotaReserveFieldErrors({});
      setOauthBindingError(null);
    }, [setOauthBindingError]);

    const closeOAuthBindingModal = useCallback(() => {
      if (oauthBindingSaving) return;
      resetOAuthBindingModal();
    }, [oauthBindingSaving, resetOAuthBindingModal]);

    const openOAuthBindingModal = useCallback(
      (account: CodexAccount, options?: { autoSwitch?: boolean }) => {
        if (!isCodexApiKeyAccount(account)) return;
        const boundAccount = resolveBoundOAuthAccount(account);
        setOauthBindingTargetKind("api_key_account");
        setOauthBindingAccountId(account.id);
        setOauthBindingSelectedAccountId(
          boundAccount && isCodexOAuthBindingEligibleAccount(boundAccount)
            ? boundAccount.id
            : "",
        );
        setOauthBindingAutoSwitch(options?.autoSwitch ?? false);
        setOauthBindingQuotaReserve(null);
        setOauthBindingQuotaReserveEditorOpen(false);
        setOauthBindingHourlyReserveDraft("");
        setOauthBindingWeeklyReserveDraft("");
        setOauthBindingQuotaReserveFieldErrors({});
        setOauthBindingError(null);
      },
      [resolveBoundOAuthAccount, setOauthBindingError],
    );

    const openLocalAccessOAuthBindingModal = useCallback(
      (options?: { autoSwitch?: boolean }) => {
        const quotaReserve = resolveOAuthBindingQuotaReserve(localAccessCollection);
        setOauthBindingTargetKind("local_access");
        setOauthBindingAccountId(null);
        setOauthBindingSelectedAccountId(
          boundLocalAccessOAuthAccount &&
            isCodexOAuthBindingEligibleAccount(boundLocalAccessOAuthAccount)
            ? boundLocalAccessOAuthAccount.id
            : "",
        );
        setOauthBindingAutoSwitch(options?.autoSwitch ?? false);
        setOauthBindingQuotaReserve(quotaReserve);
        setOauthBindingQuotaReserveEditorOpen(false);
        setOauthBindingHourlyReserveDraft("");
        setOauthBindingWeeklyReserveDraft("");
        setOauthBindingQuotaReserveFieldErrors({});
        setOauthBindingError(null);
      },
      [
        boundLocalAccessOAuthAccount,
        localAccessCollection?.boundOauthAccountId,
        localAccessCollection?.boundOauthQuotaReserve,
        setOauthBindingError,
      ],
    );

    const openOAuthBindingQuotaReserveEditor = useCallback(() => {
      setOauthBindingHourlyReserveDraft(
        oauthBindingQuotaReserve
          ? String(oauthBindingQuotaReserve.hourlyPercent)
          : String(DEFAULT_OAUTH_HOURLY_QUOTA_RESERVE_PERCENT),
      );
      setOauthBindingWeeklyReserveDraft(
        oauthBindingQuotaReserve
          ? String(oauthBindingQuotaReserve.weeklyPercent)
          : String(DEFAULT_OAUTH_WEEKLY_QUOTA_RESERVE_PERCENT),
      );
      setOauthBindingQuotaReserveFieldErrors({});
      setOauthBindingQuotaReserveEditorOpen(true);
      window.requestAnimationFrame(() => {
        oauthBindingHourlyReserveInputRef.current?.focus();
      });
    }, [oauthBindingQuotaReserve]);

    const closeOAuthBindingQuotaReserveEditor = useCallback(() => {
      setOauthBindingQuotaReserveEditorOpen(false);
      setOauthBindingQuotaReserveFieldErrors({});
    }, []);

    const handleOAuthBindingQuotaReserveToggle = useCallback(
      (checked: boolean) => {
        setOauthBindingError(null);
        if (!checked) {
          setOauthBindingQuotaReserve(null);
          setOauthBindingQuotaReserveEditorOpen(false);
          setOauthBindingQuotaReserveFieldErrors({});
          return;
        }
        openOAuthBindingQuotaReserveEditor();
      },
      [openOAuthBindingQuotaReserveEditor, setOauthBindingError],
    );

    const validateOAuthBindingQuotaReserveField = useCallback(
      (field: keyof OAuthBindingQuotaReserveFieldErrors, rawValue: string) => {
        const valid = parseOAuthQuotaReservePercent(rawValue) !== null;
        setOauthBindingQuotaReserveFieldErrors((prev) => ({
          ...prev,
          [field]: valid
            ? undefined
            : t(
                "codex.localAccess.oauthBinding.quotaReserveInvalid",
                "请输入 1 到 100 的整数",
              ),
        }));
      },
      [t],
    );

    const confirmOAuthBindingQuotaReserveEditor = useCallback((protection?: { safetyMarginPercent: number }) => {
      const hourlyPercent = parseOAuthQuotaReservePercent(
        oauthBindingHourlyReserveDraft,
      );
      const weeklyPercent = parseOAuthQuotaReservePercent(
        oauthBindingWeeklyReserveDraft,
      );
      const invalidMessage = t(
        "codex.localAccess.oauthBinding.quotaReserveInvalid",
        "请输入 1 到 100 的整数",
      );
      const fieldErrors: OAuthBindingQuotaReserveFieldErrors = {};
      if (hourlyPercent === null) {
        fieldErrors.hourlyPercent = invalidMessage;
      }
      if (weeklyPercent === null) {
        fieldErrors.weeklyPercent = invalidMessage;
      }
      if (hourlyPercent === null || weeklyPercent === null) {
        setOauthBindingQuotaReserveFieldErrors(fieldErrors);
        window.requestAnimationFrame(() => {
          const target = fieldErrors.hourlyPercent
            ? oauthBindingHourlyReserveInputRef.current
            : oauthBindingWeeklyReserveInputRef.current;
          scrollElementIntoView(target, { block: "center" });
          target?.focus();
        });
        return;
      }
      setOauthBindingQuotaReserve({ hourlyPercent, weeklyPercent, ...protection, strict: true });
      setOauthBindingQuotaReserveEditorOpen(false);
      setOauthBindingQuotaReserveFieldErrors({});
    }, [oauthBindingHourlyReserveDraft, oauthBindingWeeklyReserveDraft, t]);

    const formatCodexAuthFailureMessage = useCallback(
      (rawError: unknown) => {
        const raw = String(rawError)
          .replace(/^Error:\s*/, "")
          .trim();
        const lower = raw.toLowerCase();
        if (raw === "CODEX_STALE_ACCOUNT") {
          return t(
            "codex.authError.staleAccount",
            "该账号已不在本地账号库中，账号列表已刷新。请重新导入或重新登录该 Codex 账号。",
          );
        }
        if (
          lower.includes("unsupported_country_region_territory") ||
          raw.includes("当前网络地区不支持刷新 Codex 授权")
        ) {
          return t(
            "codex.authError.unsupportedCountryRegion",
            "当前网络地区不支持刷新 Codex 授权。OpenAI 授权服务拒绝了当前网络出口的刷新请求，请切换到支持的网络地区后重试。",
          );
        }
        if (
          lower.includes("refresh_token_expired") ||
          raw.includes("Codex 登录授权已过期")
        ) {
          return t(
            "codex.authError.refreshTokenExpired",
            "Codex 登录授权已过期，无法自动刷新。请重新登录 Codex 账号。",
          );
        }
        if (
          lower.includes("refresh_token_invalidated") ||
          lower.includes("token_invalidated") ||
          raw.includes("Codex 登录授权已被服务端撤销")
        ) {
          return t(
            "codex.authError.refreshTokenInvalidated",
            "Codex 登录授权已被服务端撤销，无法自动刷新。请重新登录 Codex 账号。",
          );
        }
        if (
          lower.includes("invalid_grant") ||
          lower.includes("invalid refresh token") ||
          raw.includes("缺少 refresh_token") ||
          raw.includes("无 refresh_token")
        ) {
          return t(
            "codex.authError.invalidGrant",
            "Codex 登录授权无效，无法自动刷新。请重新登录 Codex 账号。",
          );
        }
        return raw;
      },
      [t],
    );

    const executeCodexAccountSwitch = useCallback(
      async (
        accountId: string,
        options?: {
          showSuccessMessage?: boolean;
          launchAfterSwitch?: boolean;
          launchMode?: InstanceProfile["launchMode"];
          modelRouting?: CodexLaunchPreviewLaunchOptions["modelRouting"];
        },
      ) => {
        const flowStartedAt = performance.now();
        console.info("[Codex Switch][UI] button loading started", {
          accountId,
        });
        const showSuccessMessage = options?.showSuccessMessage ?? true;
        setMessage(null);
        setSwitching(accountId);
        try {
          const account = await switchAccount(accountId, {
            launchAfterSwitch: options?.launchAfterSwitch,
            launchMode: options?.launchMode,
            modelRouting: options?.modelRouting,
          });
          setLocalAccessLaunchCurrent(false);
          if (showSuccessMessage) {
            setMessage({
              text: t("codex.switched", {
                email: maskAccountText(resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"))),
              }),
            });
          }
          return account;
        } finally {
          setSwitching(null);
          console.info("[Codex Switch][UI] button loading finished", {
            accountId,
            elapsedMs: Math.round(performance.now() - flowStartedAt),
          });
        }
      },
      [maskAccountText, setMessage, switchAccount, t],
    );

    const getCodexSwitchOrLaunchBlockedReason = useCallback(
      (account?: CodexAccount | null): string | null => {
        if (isCodexAgentIdentityAccount(account)) {
          return t(
            "codex.agentIdentityRegistration.apiOnlyActionError",
            "Agent Identity 账号仅支持 API 服务，无法作为普通账号切换或启动。",
          );
        }
        if (isCodexWebSessionAccount(account)) {
          return t(
            "codex.webSessionImport.actionBlocked",
            "Web Session 账号仅支持查看额度，无法切换或启动。",
          );
        }
        return null;
      },
      [t],
    );

    const [launchPreviewAccount, setLaunchPreviewAccount] =
      useState<CodexAccount | null>(null);
    const [launchPreviewInstanceId, setLaunchPreviewInstanceId] = useState(
      DEFAULT_CODEX_INSTANCE_ID,
    );
    const [localAccessLaunchPreviewOpen, setLocalAccessLaunchPreviewOpen] =
      useState(false);
    const [launchPreviewCliIntent, setLaunchPreviewCliIntent] = useState(false);
    const [pendingCliLaunchTarget, setPendingCliLaunchTarget] = useState<{
      accountId: string;
      accountLabel: string;
      bindAccountId: string;
    } | null>(null);
    /** 「获取本地账号」在存在多个实例时的候选列表；为 null 表示弹框关闭。 */
    const [localImportInstances, setLocalImportInstances] = useState<
      CodexLocalImportInstanceOption[] | null
    >(null);
    const [localImportBusy, setLocalImportBusy] = useState(false);
    const [localImportError, setLocalImportError] = useState<string | null>(
      null,
    );
    // Only the current dialog and import may update the draft or close it.
    const pasteRevision = useRef(0);
    const pasteSaving = useRef(false);
    const [ungroupedPaste, setUngroupedPaste] = useState<Pick<CodexAccount, "id" | "email">[]>([]);
    useLayoutEffect(() => {
      return () => { pasteRevision.current += 1; };
    }, [showAddModal, addTab]);
    useLayoutEffect(() => {
      if (showAddModal && addTab === "import") return;
      setUngroupedPaste([]);
      setLocalImportInstances(null);
      setLocalImportError(null);
      setLocalImportBusy(false);
    }, [showAddModal, addTab]);

    // The local import and API key form remain editable while native work
    // finishes. Remember only a revision, never a second copy of the input.
    const importDraftRevision = useRef(0);
    useLayoutEffect(() => {
      importDraftRevision.current += 1;
    }, [tokenInput, codexAddTargetGroupId]);
    useLayoutEffect(() => {
      if (addTab === "apikey") importDraftRevision.current += 1;
    }, [addTab, apiKeyInput, apiBaseUrlInput, apiProviderPresetId, managedProviderId, newManagedProviderNameInput]);
    const beginDialogImport = () => {
      const revision = ++pasteRevision.current;
      const draft = importDraftRevision.current;
      return {
        revision,
        current: () => revision === pasteRevision.current && draft === importDraftRevision.current,
      };
    };
    const [completedImportRevision, setCompletedImportRevision] = useState<number | null>(null);
    const closeSuccessfulImport = useRef<(() => void) | null>(null);
    useLayoutEffect(() => {
      closeSuccessfulImport.current = page.addStatus === "success" ? closeAddModal : null;
    }, [page.addStatus, closeAddModal]);
    // Start the grace period after React has applied the successful API key
    // form reset. A subsequent edit or a new attempt invalidates this timer.
    const scheduleImportClose = () => {
      if (!showAddModal || completedImportRevision === null || completedImportRevision !== pasteRevision.current) return;
      const draft = importDraftRevision.current;
      const timer = window.setTimeout(() => {
        if (completedImportRevision === pasteRevision.current && draft === importDraftRevision.current) {
          closeSuccessfulImport.current?.();
        }
      }, 1200);
      return () => window.clearTimeout(timer);
    };
    useLayoutEffect(scheduleImportClose, [showAddModal, addTab, completedImportRevision]);
    const activeLaunchPreviewAccount = useMemo(() => {
      if (!launchPreviewAccount) return null;
      return (
        accounts.find((account) => account.id === launchPreviewAccount.id) ??
        launchPreviewAccount
      );
    }, [accounts, launchPreviewAccount]);

    const launchPreviewInstanceOptions = useMemo(() => {
      const values = codexInstanceStore.instances
        .map((instance) => ({
          value: instance.id,
          label: instance.isDefault
            ? t("instances.defaultName", "默认实例")
            : instance.name || instance.id,
          isDefault: Boolean(instance.isDefault),
        }))
        .sort((left, right) => {
          if (left.isDefault !== right.isDefault) {
            return left.isDefault ? -1 : 1;
          }
          return left.label.localeCompare(right.label);
        })
        .map(({ value, label }) => ({ value, label }));
      if (!values.some((item) => item.value === DEFAULT_CODEX_INSTANCE_ID)) {
        values.unshift({
          value: DEFAULT_CODEX_INSTANCE_ID,
          label: t("instances.defaultName", "默认实例"),
        });
      }
      return values;
    }, [codexInstanceStore.instances, t]);

    const launchPreviewInstanceLabel = useMemo(
      () =>
        launchPreviewInstanceOptions.find(
          (item) => item.value === launchPreviewInstanceId,
        )?.label || t("instances.defaultName", "默认实例"),
     [launchPreviewInstanceId, launchPreviewInstanceOptions, t],
   );

   useEffect(() => {
     if (!launchPreviewAccount && !localAccessLaunchPreviewOpen) return;
     void codexInstanceStore.refreshInstances();
   }, [
     codexInstanceStore.refreshInstances,
     launchPreviewAccount,
     localAccessLaunchPreviewOpen,
   ]);

    const availableLaunchPreviewInstanceIds = useMemo(
      () => launchPreviewInstanceOptions.map((item) => item.value),
      [launchPreviewInstanceOptions],
    );

    const launchPreviewCardKey = launchPreviewAccount?.id
      ?? (localAccessLaunchPreviewOpen ? CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY : "");

    const restoreLaunchPreviewInstanceId = useCallback(
      (cardKey: string) => {
        setLaunchPreviewInstanceId(
          readCodexLaunchPreviewLastInstanceId(
            cardKey,
            availableLaunchPreviewInstanceIds,
            DEFAULT_CODEX_INSTANCE_ID,
          ),
        );
      },
      [availableLaunchPreviewInstanceIds],
    );

    const handleLaunchPreviewInstanceChange = useCallback(
      (instanceId: string, cardKey = launchPreviewCardKey) => {
        setLaunchPreviewInstanceId(instanceId);
        if (cardKey) {
          persistCodexLaunchPreviewLastInstanceId(cardKey, instanceId);
        }
      },
      [launchPreviewCardKey],
    );

   useEffect(() => {
     if (!launchPreviewAccount && !localAccessLaunchPreviewOpen) return;
      if (!launchPreviewCardKey) return;
      const nextInstanceId = readCodexLaunchPreviewLastInstanceId(
        launchPreviewCardKey,
        availableLaunchPreviewInstanceIds,
        DEFAULT_CODEX_INSTANCE_ID,
      );
      setLaunchPreviewInstanceId((current) =>
        current === nextInstanceId ? current : nextInstanceId,
      );
    }, [
      availableLaunchPreviewInstanceIds,
      launchPreviewAccount,
      launchPreviewCardKey,
      localAccessLaunchPreviewOpen,
    ]);

    useEffect(() => {
      if (!launchPreviewAccount && launchPreviewCliIntent) {
        setLaunchPreviewCliIntent(false);
      }
    }, [launchPreviewAccount, launchPreviewCliIntent]);

    const handleSwitch = async (accountId: string) => {
      const account = codexAccountsRef.current.find(
        (item) => item.id === accountId,
      );
      const blockedReason = getCodexSwitchOrLaunchBlockedReason(account);
      if (blockedReason) {
        setMessage({
          text: blockedReason,
          tone: "error",
        });
        return;
      }
      if (isCodexWebSessionAccount(account)) {
        setMessage({
          text: t(
            "codex.webSessionImport.actionBlocked",
            "Web Session 账号仅支持查看额度，无法切换或启动。",
          ),
          tone: "error",
        });
       return;
     }
      if (account) {
        restoreLaunchPreviewInstanceId(account.id);
      } else {
        setLaunchPreviewInstanceId(DEFAULT_CODEX_INSTANCE_ID);
      }
      setLaunchPreviewCliIntent(false);
      setLaunchPreviewAccount(account ?? null);
    };

    const handleExecuteLaunchPreview = useCallback(
      async (
        launchAfterSwitch: boolean,
        launchOptions?: CodexLaunchPreviewLaunchOptions,
      ): Promise<boolean | { projectStateDeferred: true }> => {
       const account = activeLaunchPreviewAccount;
       if (!account) return false;
        persistCodexLaunchPreviewLastInstanceId(account.id, launchPreviewInstanceId);
        let launchAccount = account;
        if (isCodexApiKeyAccount(account) && launchOptions?.providerAccessMode) {
          launchAccount = await updateAccountInstanceAccess(
            account.id,
            launchOptions.providerAccessMode,
            null,
            launchOptions.imageGenerationAccountIds,
            launchOptions.imageGenerationAccountModels,
          );
        }
        if (launchPreviewCliIntent) {
          const presentation = buildCodexAccountPresentation(launchAccount, t);
          setPendingCliLaunchTarget({
            accountId: launchAccount.id,
            accountLabel:
              presentation.displayName || launchAccount.email || launchAccount.id,
            bindAccountId: resolveCodexProviderBindAccountId(launchAccount),
          });
          setLaunchPreviewCliIntent(false);
          setLaunchPreviewAccount(null);
          return true;
        }
        const cli = launchAfterSwitch && codexInstanceStore.instances.find(
          (item) => item.id === launchPreviewInstanceId,
        )?.launchMode === "cli";
        const launchMode = cli ? "cli" : undefined;
        const modelRouting = launchOptions?.modelRouting;
        const openSwitchedTerminal = async () => {
          if (!cli) return;
          try {
            await codexInstanceService.executeCodexInstanceLaunchCommand(
              launchPreviewInstanceId, undefined, undefined, { afterSwitch: true },
            );
          } catch (error) {
            // The switch already finished. A terminal failure must not replay it.
            if (!isCodexLaunchCancelled(error)) {
              setMessage({ tone: "error", text: String(error).replace(/^Error:\s*/, "") });
            }
          }
        };
        if (launchPreviewInstanceId !== DEFAULT_CODEX_INSTANCE_ID) {
          const bindAccountId = resolveCodexProviderBindAccountId(launchAccount);
          if (!launchAfterSwitch) {
            const deferred = await codexInstanceService.switchInstanceAccount(
              launchPreviewInstanceId, bindAccountId, launchAccount.app_speed ?? "standard",
              undefined, undefined, modelRouting,
            );
            await codexInstanceStore.fetchInstances();
            if (deferred) return { projectStateDeferred: true };
            guideUsed("codex", account.id);
            setLaunchPreviewAccount(null);
            return true;
          }
          // 先关闭预览弹框再执行启动事务：启动链路本身可能耗时数十秒，
          // 弹框停在原地会让主按钮和“关闭”看起来卡死。
          setLaunchPreviewAccount(null);
          await codexInstanceService.startInstance(launchPreviewInstanceId, {
            pendingSwitch: {
              bindAccountId, appSpeed: launchAccount.app_speed ?? "standard", launchMode,
              ...(modelRouting && { modelRouting }),
            },
          });
          guideUsed("codex", account.id);
          await openSwitchedTerminal();
          await codexInstanceStore.fetchInstances();
          return true;
        }
        setLaunchPreviewAccount(null);
        const switchDefault = async () => {
          await executeCodexAccountSwitch(launchAccount.id, { launchAfterSwitch, launchMode, modelRouting });
          guideUsed("codex", account.id);
          await openSwitchedTerminal();
        };
        try {
          await switchDefault();
        } catch (error) {
          if (error instanceof CodexSwitchAccountError && (error.authFailure || isCodexLaunchUnconfirmed(error.message))) {
            return true;
          }
          const retrySwitch = async () => {
            try {
              await switchDefault();
            } catch (retryError) {
              if (
                retryError instanceof CodexSwitchAccountError &&
                (retryError.authFailure || isCodexLaunchUnconfirmed(retryError.message))
              ) {
                return;
              }
              throw retryError;
            }
          };
          if (
            presentWindowsOperationError({
              error,
              operation: "unknown",
              summary: t("codex.switch", "切换账号"),
              retry: retrySwitch,
              manualContinue: retrySwitch,
            })
          ) {
            return true;
          }
          // 切号失败由进度弹框展示当前步骤、原始原因和重试操作，
          // 避免在弹框后方重复渲染页面级红色错误。
        }
        return true;
      },
      [
        launchPreviewCliIntent,
        codexInstanceStore,
        executeCodexAccountSwitch,
        activeLaunchPreviewAccount,
        launchPreviewInstanceId,
        launchPreviewInstanceLabel,
        setMessage,
        t,
        updateAccountInstanceAccess,
      ],
    );

    const handleSubmitOAuthBinding = useCallback(async () => {
      if (oauthBindingTargetKind === "api_key_account" && !oauthBindingAccount) {
        return;
      }
      if (!oauthBindingTargetKind) return;
      setOauthBindingError(null);
      setOauthBindingQuotaReserveFieldErrors({});
      if (!selectedOAuthBindingAccount) {
        setOauthBindingError(
          t("codex.api.oauthBinding.validationRequired", "请选择 OAuth 账号"),
        );
        return;
      }
      if (isCodexAgentIdentityAccount(selectedOAuthBindingAccount)) {
        setOauthBindingError(
          t(
            "codex.agentIdentityRegistration.oauthBindingUnsupported",
            "Agent Identity 账号仅用于 API 服务，不能作为 OAuth 绑定账号。",
          ),
        );
        return;
      }
      if (isCodexWebSessionAccount(selectedOAuthBindingAccount)) {
        setOauthBindingError(
          t(
            "codex.webSessionImport.oauthBindingUnsupported",
            "Web Session 账号仅支持查看额度，不能作为 OAuth 绑定账号。",
          ),
        );
        return;
      }
      if (!isCodexOAuthBindingEligibleAccount(selectedOAuthBindingAccount)) {
        setOauthBindingError(
          t(
            "codex.api.oauthBinding.validationSubscriptionRequired",
            "只能绑定带 refresh_token 的 OAuth 账号",
          ),
        );
        return;
      }

      const quotaReserve =
        oauthBindingTargetKind === "local_access"
          ? oauthBindingQuotaReserve
          : null;

      setOauthBindingSaving(true);
      try {
        if (oauthBindingTargetKind === "local_access") {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessBoundOAuthAccount(
              selectedOAuthBindingAccount.id,
              quotaReserve,
            );
          setLocalAccessState(nextState);
        } else if (oauthBindingAccount) {
          await updateApiKeyBoundOAuthAccount(
            oauthBindingAccount.id,
            selectedOAuthBindingAccount.id,
          );
        }
        setMessage({
          text: t("codex.api.oauthBinding.saveSuccess", "OAuth 绑定已更新"),
        });
        const shouldSwitch =
          oauthBindingTargetKind === "api_key_account" && oauthBindingAutoSwitch;
        const accountId = oauthBindingAccount?.id ?? "";
        resetOAuthBindingModal();
        if (shouldSwitch) {
          await executeCodexAccountSwitch(accountId);
        }
      } catch (err) {
        setOauthBindingError(
          t("codex.api.oauthBinding.saveFailed", {
            defaultValue: "OAuth 绑定失败：{{error}}",
            error: String(err).replace(/^Error:\s*/, ""),
          }),
        );
      } finally {
        setOauthBindingSaving(false);
      }
    }, [
      executeCodexAccountSwitch,
      oauthBindingAccount,
      oauthBindingAutoSwitch,
      oauthBindingQuotaReserve,
      oauthBindingTargetKind,
      selectedOAuthBindingAccount,
      setMessage,
      setOauthBindingError,
      t,
      updateApiKeyBoundOAuthAccount,
      resetOAuthBindingModal,
    ]);

    const handleClearOAuthBinding = useCallback(async () => {
      if (!oauthBindingTargetKind) return;
      if (oauthBindingTargetKind === "api_key_account" && !oauthBindingAccount) {
        return;
      }

      setOauthBindingSaving(true);
      setOauthBindingError(null);
      try {
        if (oauthBindingTargetKind === "local_access") {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessBoundOAuthAccount(
              null,
            );
          setLocalAccessState(nextState);
        } else if (oauthBindingAccount) {
          await updateApiKeyBoundOAuthAccount(oauthBindingAccount.id, null);
        }
        setMessage({
          text: t("codex.api.oauthBinding.clearSuccess", "OAuth 绑定已解除"),
        });
        resetOAuthBindingModal();
      } catch (err) {
        setOauthBindingError(
          t("codex.api.oauthBinding.clearFailed", {
            defaultValue: "解除 OAuth 绑定失败：{{error}}",
            error: String(err).replace(/^Error:\s*/, ""),
          }),
        );
      } finally {
        setOauthBindingSaving(false);
      }
    }, [
      oauthBindingAccount,
      oauthBindingTargetKind,
      resetOAuthBindingModal,
      setMessage,
      setOauthBindingError,
      t,
      updateApiKeyBoundOAuthAccount,
    ]);

    const handleReauthorizeOAuthBinding = useCallback(() => {
      const targetAccountId = selectedOAuthBindingAccount?.id?.trim();
      if (!targetAccountId) return;
      const retryOAuthBinding = oauthBindingTargetKind
        ? {
            targetKind: oauthBindingTargetKind,
            targetAccountId: oauthBindingAccount?.id?.trim() || undefined,
            quotaReserve:
              oauthBindingTargetKind === "local_access"
                ? oauthBindingQuotaReserve
                : null,
          }
        : undefined;
      setReauthRetryOAuthBinding(retryOAuthBinding ?? null);
      resetOAuthBindingModal();
      requestCodexOpenAddAccount({
        tab: "oauth",
        targetAccountId,
        retryOAuthBinding,
      });
    }, [
      oauthBindingAccount,
      oauthBindingQuotaReserve,
      oauthBindingTargetKind,
      resetOAuthBindingModal,
      selectedOAuthBindingAccount,
      setReauthRetryOAuthBinding,
    ]);

    const buildCodexCliInstanceDraft = async (
      modal: CodexCliLaunchModalState,
      workingDir: string,
      instances = codexInstanceStore.instances,
    ): Promise<{
      instanceId: string | null;
      draft: CodexCliInstanceDraft;
    }> => {
      const normalizedWorkingDir = normalizePathForCompare(workingDir);
      const bindAccountId =
        modal.target === "apiService"
          ? CODEX_API_SERVICE_BIND_ID
          : modal.bindAccountId || modal.accountId;
      const cached = instances.find(
        (instance) =>
          !instance.isDefault &&
          instance.launchMode === "cli" &&
          instance.bindAccountId === bindAccountId &&
          normalizePathForCompare(instance.workingDir) === normalizedWorkingDir,
      );
      if (cached) {
        return {
          instanceId: cached.id,
          draft: {
            name: cached.name,
            userDataDir: cached.userDataDir,
            workingDir:
              normalizePathForCompare(cached.workingDir) || normalizedWorkingDir,
            extraArgs: cached.extraArgs || "",
            bindAccountId,
          },
        };
      }

      let defaults = codexCliInstanceDefaultsRef.current;
      if (!defaults) {
        defaults = await codexInstanceService.getInstanceDefaults();
        codexCliInstanceDefaultsRef.current = defaults;
      }
      const instanceHash = md5(
        `${bindAccountId}|${normalizedWorkingDir}`,
      ).substring(0, 12);
      const instanceName = sanitizeCodexCliInstanceName(
        `${modal.accountLabel} CLI ${instanceHash.substring(0, 6)}`,
      );
      const directoryName =
        modal.target === "apiService"
          ? `cli-api-service-${instanceHash}`
          : `cli-${instanceHash}`;
      // A quick CLI instance may have since been rebound, moved or changed to App mode.
      // Its original name and profile directory still belong to that instance.
      const names = new Set(instances.map((item) => item.name.toLowerCase()));
      const dirs = new Set(instances.map((item) => normalizePathForCompare(item.userDataDir).toLowerCase()));
      const baseDir = joinFilePath(defaults.rootDir, directoryName);
      let name = instanceName;
      let userDataDir = baseDir;
      for (let index = 2; names.has(name.toLowerCase()) || dirs.has(userDataDir.toLowerCase()); index++) {
        name = instanceName + " " + index;
        userDataDir = baseDir + "-" + index;
      }
      return {
        instanceId: null,
        draft: {
          name,
          userDataDir,
          workingDir: normalizedWorkingDir,
          extraArgs: "",
          bindAccountId,
        },
      };
    };

    const prepareCodexCliLaunch = async (
      modal: CodexCliLaunchModalState,
      workingDirOverride?: string,
    ): Promise<CodexCliLaunchModalState | null> => {
      const workingDir = (workingDirOverride ?? modal.workingDir).trim();
      if (!workingDir) {
        setCliLaunchModal((prev) =>
          prev
            ? {
                ...prev,
                workingDirError: t(
                  "instances.form.pathRequired",
                  "请选择工作目录",
                ),
                executeError: null,
              }
            : prev,
        );
        return null;
      }

      setCliLaunchingAccountId(modal.accountId);
      setCliLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              workingDir,
              workingDirError: null,
              preparing: true,
              copied: false,
              executeMessage: null,
              executeError: null,
            }
          : prev,
      );
      try {
        if (
          modal.target === "account" &&
          !accounts.some((item) => item.id === modal.accountId)
        ) {
          throw new Error(t("instances.quota.accountMissing", "账号不存在"));
        }
        const { instanceId, draft } = await buildCodexCliInstanceDraft(
          modal,
          workingDir,
        );
        const launchInfo =
          await codexInstanceService.previewCodexInstanceLaunchCommand({
            userDataDir: draft.userDataDir,
            workingDir: draft.workingDir,
            extraArgs: draft.extraArgs,
            terminal: selectedTerminal,
          });
        persistLastCodexCliWorkingDir(workingDir);
        const next: CodexCliLaunchModalState = {
          ...modal,
          instanceId,
          instanceDraft: draft,
          instanceName: draft.name,
          workingDir,
          workingDirError: null,
          launchCommand: launchInfo.launchCommand,
          terminalCommand: launchInfo.terminalCommand,
          runtimePrepared: false,
          preparing: false,
          copied: false,
          executing: false,
          executeMessage: null,
          executeError: null,
        };
        setCliLaunchModal((prev) =>
          prev && prev.accountId === modal.accountId ? next : prev,
        );
        return next;
      } catch (error) {
        setCliLaunchModal((prev) =>
          prev && prev.accountId === modal.accountId
            ? {
                ...prev,
                preparing: false,
                executing: false,
                executeMessage: null,
                executeError: isCodexLaunchCancelled(error) ? null : String(error).replace(/^Error:\s*/, ""),
              }
            : prev,
        );
        return null;
      } finally {
        setCliLaunchingAccountId(null);
      }
    };

    const openCodexCliLaunchModal = (
      target: "account" | "apiService",
      accountId: string,
      accountLabel: string,
      bindAccountId?: string,
    ) => {
      if (cliLaunchModal || cliLaunchingAccountId) return;
      setMessage(null);
      const modal: CodexCliLaunchModalState = {
        target,
        accountId,
        bindAccountId: bindAccountId || accountId,
        accountLabel,
        instanceId: null,
        instanceDraft: null,
        instanceName: t("common.loading", "加载中..."),
        workingDir: readLastCodexCliWorkingDir(),
        workingDirError: null,
        launchCommand: "",
        terminalCommand: "",
        runtimePrepared: false,
        preparing: false,
        copied: false,
        executing: false,
        executeMessage: null,
        executeError: null,
      };
      setCliLaunchModal(modal);
      if (modal.workingDir) {
        void prepareCodexCliLaunch(modal);
      }
    };

    // 启动预览确认后进入 CLI 启动流程（CLI 弹框在本文件后面才定义，用状态桥接）。
    useEffect(() => {
      if (!pendingCliLaunchTarget) return;
      const target = pendingCliLaunchTarget;
      setPendingCliLaunchTarget(null);
      openCodexCliLaunchModal(
        "account",
        target.accountId,
        target.accountLabel,
        target.bindAccountId,
      );
    }, [pendingCliLaunchTarget, openCodexCliLaunchModal]);

    const handleLaunchCodexCli = async (
      account: CodexAccount,
      launchOptions?: CodexLaunchPreviewLaunchOptions,
    ) => {
      const blockedReason = getCodexSwitchOrLaunchBlockedReason(account);
      if (blockedReason) {
        if (launchOptions) throw new Error(blockedReason);
        setMessage({
          text: blockedReason,
          tone: "error",
        });
        return;
      }
      if (isCodexWebSessionAccount(account)) {
        setMessage({
          text: t(
            "codex.webSessionImport.actionBlocked",
            "Web Session 账号仅支持查看额度，无法切换或启动。",
          ),
          tone: "error",
        });
       return;
     }
      if (launchOptions) {
        const launchAccount = isCodexApiKeyAccount(account) && launchOptions.providerAccessMode
          ? await updateAccountInstanceAccess(
              account.id,
              launchOptions.providerAccessMode,
              null,
              launchOptions.imageGenerationAccountIds,
              launchOptions.imageGenerationAccountModels,
            )
          : account;
        const presentation = buildCodexAccountPresentation(launchAccount, t);
        setLaunchPreviewCliIntent(false);
        openCodexCliLaunchModal(
          "account",
          launchAccount.id,
          presentation.displayName || launchAccount.email || launchAccount.id,
          resolveCodexProviderBindAccountId(launchAccount),
        );
        return;
      }
     // 账号列表入口先走启动预览；预览内入口携带已确认的配置直接进入 CLI 弹框。
      restoreLaunchPreviewInstanceId(account.id);
      setLaunchPreviewCliIntent(true);
      setLaunchPreviewAccount(account);
    };

    const handleLaunchLocalAccessCli = (launchOptions?: CodexLaunchPreviewLaunchOptions) => {
      if (cliLaunchModal || cliLaunchingAccountId) return;
      if (!localAccessCollection) {
        if (launchOptions) throw new Error(t("codex.localAccess.testUnavailable", "当前 API 服务地址不可用"));
        setMessage({
          text: t("codex.localAccess.testUnavailable", "当前 API 服务地址不可用"),
          tone: "error",
        });
        return;
      }
      openCodexCliLaunchModal(
        "apiService",
        CODEX_API_SERVICE_BIND_ID,
        t("codex.localAccess.title", "API 服务"),
      );
    };

    const updateCodexCliWorkingDir = (workingDir: string) => {
      setCliLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              workingDir,
              workingDirError: null,
              instanceId: null,
              instanceDraft: null,
              instanceName: t("common.loading", "加载中..."),
              launchCommand: "",
              terminalCommand: "",
              runtimePrepared: false,
              copied: false,
              executeMessage: null,
              executeError: null,
            }
          : prev,
      );
    };

    const handleChooseCodexCliWorkingDir = async () => {
      if (!cliLaunchModal || cliLaunchModal.preparing || cliLaunchModal.executing)
        return;
      const selected = await openFileDialog({
        directory: true,
        multiple: false,
        title: t("codex.cli.selectWorkingDir"),
      });
      if (!selected || typeof selected !== "string") return;
      const next = { ...cliLaunchModal, workingDir: selected };
      updateCodexCliWorkingDir(selected);
      await prepareCodexCliLaunch(next, selected);
    };

    const handleCopyCodexCliCommand = async (customCommand?: string) => {
      if (!cliLaunchModal || cliLaunchModal.preparing) return;
      const prepared = cliLaunchModal.terminalCommand
        ? cliLaunchModal
        : await prepareCodexCliLaunch(cliLaunchModal);
      if (!prepared) return;
      const runtime = await prepareCodexCliRuntime(prepared);
      if (!runtime) return;
      try {
        const command = customCommand?.trim() && runtime.instanceId
          ? (await codexInstanceService.getCodexInstanceLaunchCommand(
              runtime.instanceId, selectedTerminal, customCommand,
            )).launchCommand
          : runtime.launchCommand || runtime.terminalCommand;
        await navigator.clipboard.writeText(command);
        setCliLaunchModal((prev) =>
          prev ? { ...prev, copied: true, executeError: null } : prev,
        );
        window.setTimeout(() => {
          setCliLaunchModal((prev) => (prev ? { ...prev, copied: false } : prev));
        }, 1200);
      } catch {
        setCliLaunchModal((prev) =>
          prev
            ? {
                ...prev,
                executeError: t(
                  "common.shared.export.copyFailed",
                  "复制失败，请手动复制",
                ),
              }
            : prev,
        );
      }
    };

    async function prepareCodexCliRuntime(
      modal: CodexCliLaunchModalState,
    ): Promise<CodexCliLaunchModalState | null> {
      setCliLaunchingAccountId(modal.accountId);
      setCliLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              preparing: true,
              copied: false,
              executeMessage: null,
              executeError: null,
            }
          : prev,
      );
      try {
        if (
          modal.target === "account" &&
          !accounts.some((item) => item.id === modal.accountId)
        ) {
          throw new Error(t("instances.quota.accountMissing", "账号不存在"));
        }
        // Preview is cache-only. At copy/execute time resolve the selected account
        // and project again, including when the user already copied the command.
        const instances = await codexInstanceService.listInstances();
        const { instanceId: existingId, draft } = await buildCodexCliInstanceDraft(
          modal, modal.workingDir, instances,
        );
        if (modal.runtimePrepared && existingId && existingId === modal.instanceId &&
            modal.instanceDraft?.userDataDir === draft.userDataDir &&
            modal.instanceDraft.extraArgs === draft.extraArgs) {
          setCliLaunchModal((prev) => prev ? { ...prev, preparing: false } : prev);
          return modal;
        }
        const instanceId = existingId ?? (await codexInstanceService.createInstance({
          ...draft,
          launchMode: "cli",
          copySourceInstanceId: "__default__",
          initMode: "cliConfig",
        })).id;
        const started = await codexInstanceService.startInstance(instanceId);
        const launchInfo =
          await codexInstanceService.getCodexInstanceLaunchCommand(
            started.id,
            selectedTerminal,
          );
        const next: CodexCliLaunchModalState = {
          ...modal,
          instanceId: started.id,
          instanceDraft: {
            name: started.name,
            userDataDir: started.userDataDir,
            workingDir:
              normalizePathForCompare(started.workingDir) || draft.workingDir,
            extraArgs: started.extraArgs || "",
            bindAccountId: started.bindAccountId || draft.bindAccountId,
          },
          instanceName: started.name,
          launchCommand: launchInfo.launchCommand,
          terminalCommand: launchInfo.terminalCommand,
          runtimePrepared: true,
          preparing: false,
          copied: false,
          executing: false,
          executeMessage: null,
          executeError: null,
        };
        setCliLaunchModal((prev) =>
          prev && prev.accountId === modal.accountId ? next : prev,
        );
        return next;
      } catch (error) {
        setCliLaunchModal((prev) =>
          prev && prev.accountId === modal.accountId
            ? {
                ...prev,
                preparing: false,
                executing: false,
                executeMessage: null,
                executeError: isCodexLaunchCancelled(error) ? null : String(error).replace(/^Error:\s*/, ""),
              }
            : prev,
        );
        return null;
      } finally {
        setCliLaunchingAccountId(null);
      }
    }

    const handleExecuteCodexCli = async (customCommand?: string) => {
      if (!cliLaunchModal || cliLaunchModal.preparing || cliLaunchModal.executing)
        return;
      const prepared = cliLaunchModal.terminalCommand
        ? cliLaunchModal
        : await prepareCodexCliLaunch(cliLaunchModal);
      if (!prepared) return;
      const runtime = await prepareCodexCliRuntime(prepared);
      if (!runtime?.instanceId) return;
      setCliLaunchingAccountId(runtime.accountId);
      setCliLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              executing: true,
              executeMessage: null,
              executeError: null,
            }
          : prev,
      );
      try {
        const result =
          await codexInstanceService.executeCodexInstanceLaunchCommand(
            runtime.instanceId,
            selectedTerminal,
            customCommand,
          );
        await codexInstanceStore.refreshInstances();
        setCliLaunchModal((prev) =>
          prev
            ? {
                ...prev,
                executing: false,
                executeMessage:
                  result || t("codex.cli.launchSuccess"),
              }
            : prev,
        );
      } catch (error) {
        setCliLaunchModal((prev) =>
          prev
            ? {
                ...prev,
                executing: false,
                executeError: isCodexLaunchCancelled(error) ? null : String(error).replace(/^Error:\s*/, ""),
              }
            : prev,
        );
      } finally {
        setCliLaunchingAccountId(null);
      }
    };

    useEffect(() => {
      const draft = cliLaunchModal?.instanceDraft;
      if (!draft || cliLaunchModal.preparing || cliLaunchModal.executing) return;
      let disposed = false;
      void codexInstanceService
        .previewCodexInstanceLaunchCommand({
          userDataDir: draft.userDataDir,
          workingDir: draft.workingDir,
          extraArgs: draft.extraArgs,
          terminal: selectedTerminal,
          launchCommand: cliLaunchModal.runtimePrepared
            ? cliLaunchModal.launchCommand
            : null,
        })
        .then((launchInfo) => {
          if (disposed) return;
          setCliLaunchModal((prev) =>
            prev && prev.instanceDraft?.userDataDir === draft.userDataDir
              ? {
                  ...prev,
                  launchCommand: launchInfo.launchCommand,
                  terminalCommand: launchInfo.terminalCommand,
                  copied: false,
                  executeMessage: null,
                  executeError: null,
                }
              : prev,
          );
        })
        .catch((error) => {
          if (disposed) return;
          setCliLaunchModal((prev) =>
            prev && prev.instanceDraft?.userDataDir === draft.userDataDir
              ? {
                  ...prev,
                  executeError: isCodexLaunchCancelled(error) ? null : String(error).replace(/^Error:\s*/, ""),
                }
              : prev,
          );
        });
      return () => {
        disposed = true;
      };
    }, [selectedTerminal]);

    const notifyImportedAccounts = async (imported: CodexAccount[]) => {
      const warnings: string[] = [];
      if (!imported.length) return warnings;
      try {
        await syncImportedCodexModelProviders(imported);
      } catch (error) {
        warnings.push(t("codex.import.providerSyncFailed", {
          // JSON.parse errors can include a snippet of the credential file.
          error: error instanceof SyntaxError
            ? "codex_model_providers.json · " + t("common.shared.import.invalidJson")
            : String(error).replace(/^Error:\s*/, ""),
        }));
      }
      await emitAccountsChanged({ platformId: "codex", reason: "import" });
      return warnings;
    };

    /** 读取指定实例（或默认实例）的本机账号，并把账号落到当前目标分组。 */
    const importCodexLocalAccount = async (
      instanceId: string | null,
    ) => {
      const account = await codexService.importCodexFromLocal(instanceId);
      await fetchAccounts();
      await assignCodexAccountsToTargetGroup([account]);
      const warnings = await notifyImportedAccounts([account]);
      try {
        await syncImportedAccountsToApiService([account.id]);
      } catch (error) {
        warnings.push(t("codex.importApiService.syncFailed", {
          error: String(error).replace(/^Error:\s*/, ""),
        }));
      }
      return { account, warning: warnings.join("\n") };
    };

    const reportCodexLocalImportSuccess = (account: CodexAccount, revision: number) => {
      guideAdded("codex", account);
      page.setAddStatus("success");
      page.setAddMessage(
        t("codex.import.successMsg", "导入成功: {{email}}").replace(
          "{{email}}",
          maskAccountText(resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"))),
        ),
      );
      // A local session can be added while an unrelated paste is unfinished.
      if (!tokenInput && !ungroupedPaste.length) setCompletedImportRevision(revision);
    };

    /** 单实例直接读取，多实例先选择账号来源。 */
    const handleImportFromLocal = async () => {
      const attempt = beginDialogImport();
      page.setAddStatus("loading");
      page.setAddMessage(t("codex.import.importing", "正在导入本地账号..."));
      try {
        const instances = await codexInstanceStore.refreshInstances();
        if (!attempt.current()) return;
        const options = buildCodexLocalImportInstanceOptions(instances);
        if (options.length > 1) {
          // 多实例时先指定读取哪个 profile，避免误导入默认实例。
          page.setAddStatus("idle");
          page.setAddMessage("");
          setLocalImportError(null);
          setLocalImportInstances(options);
          return;
        }
        const { account, warning } =
          await importCodexLocalAccount(options[0]?.id ?? null);
        if (!attempt.current()) return;
        if (warning) {
          page.setAddStatus("error");
          page.setAddMessage(warning);
          return;
        }
        reportCodexLocalImportSuccess(account, attempt.revision);
      } catch (e) {
        if (!attempt.current()) return;
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.import.failedMsg", "导入失败: {{error}}").replace(
            "{{error}}",
            String(e).replace(/^Error:\s*/, ""),
          ),
        );
      } finally {
        if (attempt.revision === pasteRevision.current && !attempt.current()) {
          page.setAddStatus("idle");
          page.setAddMessage("");
        }
      }
    };

    /** 在实例选择弹框内选中实例后，读取该实例的本地账号。 */
    const handleSelectLocalImportInstance = async (instanceId: string) => {
      const attempt = beginDialogImport();
      setLocalImportBusy(true);
      setLocalImportError(null);
      try {
        const { account, warning } =
          await importCodexLocalAccount(instanceId);
        if (!attempt.current()) return;
        if (warning) {
          setLocalImportError(warning);
          return;
        }
        setLocalImportInstances(null);
        reportCodexLocalImportSuccess(account, attempt.revision);
      } catch (e) {
        if (!attempt.current()) return;
        setLocalImportError(
          t("common.shared.import.failedMsg", "导入失败: {{error}}").replace(
            "{{error}}",
            String(e).replace(/^Error:\s*/, ""),
          ),
        );
      } finally {
        if (attempt.revision === pasteRevision.current) setLocalImportBusy(false);
      }
    };

    const handleCloseLocalImportInstancePicker = () => {
      setLocalImportInstances(null);
      setLocalImportError(null);
    };

    const startBatchImportFromPaths = async (
      paths: string[],
      checkQuota: boolean,
    ) => {
      cleanupBatchImportListeners();
      setBatchImportOpen(true);
      setBatchImportSessionId(null);
      setBatchImportProgress(null);
      setBatchImportPreview(null);
      setBatchImportSelectedIds([]);
      setBatchImportFilter("all");
      setBatchImportMinimumQuota(0);
      setBatchImportResult(null);
      setBatchImportError(null);
      setBatchImportFilePaths(paths);
      setBatchImportCheckQuota(checkQuota);
      setBatchImportBusy(true);
      batchImportSessionIdRef.current = "__pending__";

      try {
        const progressUnlisten =
          await listen<codexService.CodexBatchImportProgress>(
            "codex:batch-import-progress",
            (event) => {
              if (event.payload.sessionId !== batchImportSessionIdRef.current) {
                return;
              }
              setBatchImportProgress(event.payload);
              setBatchImportCheckQuota(event.payload.checkQuota);
            },
          );
        const completedUnlisten =
          await listen<codexService.CodexBatchImportPreview>(
            "codex:batch-import-completed",
            (event) => {
              if (event.payload.sessionId !== batchImportSessionIdRef.current) {
                return;
              }
              setBatchImportPreview(event.payload);
              setBatchImportCheckQuota(event.payload.checkQuota);
              setBatchImportProgress((current) =>
                current
                  ? {
                      ...current,
                      phase: event.payload.status,
                      checkQuota: event.payload.checkQuota,
                      current: event.payload.items.length,
                      total: event.payload.total,
                    }
                  : current,
              );
              setBatchImportSelectedIds((prev) => {
                const next = new Set(prev);
                for (const item of event.payload.items) {
                  if (
                    item.defaultSelected &&
                    item.selectable &&
                    (item.status === "ready" || item.status === "existing")
                  ) {
                    next.add(item.itemId);
                  }
                }
                return Array.from(next);
              });
              setBatchImportBusy(false);
            },
          );
        const previewUnlisten =
          await listen<codexService.CodexBatchImportPreview>(
            "codex:batch-import-preview",
            (event) => {
              if (event.payload.sessionId !== batchImportSessionIdRef.current) {
                return;
              }
              setBatchImportPreview(event.payload);
              setBatchImportCheckQuota(event.payload.checkQuota);
              setBatchImportSelectedIds((prev) => {
                const next = new Set(prev);
                for (const item of event.payload.items) {
                  if (
                    item.defaultSelected &&
                    item.selectable &&
                    (item.status === "ready" || item.status === "existing")
                  ) {
                    next.add(item.itemId);
                  }
                }
                return Array.from(next);
              });
            },
          );
        batchImportUnlistenersRef.current = [
          progressUnlisten,
          previewUnlisten,
          completedUnlisten,
        ];

        const started = await codexService.startCodexBatchImportFromFiles(
          paths,
          checkQuota,
        );
        batchImportSessionIdRef.current = started.sessionId;
        setBatchImportSessionId(started.sessionId);
        try {
          localStorage.setItem(
            CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY,
            started.sessionId,
          );
        } catch {
          // ignore storage failures
        }
        // The backend starts scanning before this invoke resolves. A fast scan can
        // therefore emit its terminal event while the listener still filters on
        // __pending__. Re-read the now-addressable session to recover that event.
        try {
          const recoveredPreview = await codexService.getCodexBatchImportPreview(
            started.sessionId,
          );
          const recovery = recoverCodexBatchImportStartFromPreview(
            batchImportSessionIdRef.current,
            started.sessionId,
            recoveredPreview,
            batchImportSelectedIds,
          );
          if (recovery) {
            setBatchImportPreview(recovery.preview);
            setBatchImportCheckQuota(recovery.preview.checkQuota);
            setBatchImportSelectedIds(recovery.selectedIds);
            setBatchImportBusy(false);
          }
        } catch {
          // If this read fails, only later listener events follow their normal path;
          // it cannot recover terminal or error events that were already missed.
        }
      } catch (e) {
        cleanupBatchImportListeners();
        batchImportSessionIdRef.current = null;
        setBatchImportBusy(false);
        setBatchImportError(String(e).replace(/^Error:\s*/, ""));
      }
    };

    const handleImportFromFiles = async () => {
      const attempt = beginDialogImport();
      try {
        const selected = await openFileDialog({
          multiple: true,
          filters: [{ name: "JSON", extensions: ["json"] }],
        });
        if (!attempt.current() || !selected || (Array.isArray(selected) && selected.length === 0)) {
          return;
        }
        const paths = Array.isArray(selected) ? selected : [selected];
        setBatchImportTargetGroupId(
          resolveValidCodexGroupId(codexAddTargetGroupId),
        );
        closeAddModal();
        // 1.3.0 交互：打开批量导入弹框，默认不检测；可选开启导入前检测。
        await startBatchImportFromPaths(paths, false);
      } catch (e) {
        if (!attempt.current()) return;
        setBatchImportBusy(false);
        setBatchImportError(String(e).replace(/^Error:\s*/, ""));
      }
    };

    const handleBatchImportCheckQuotaChange = async (checkQuota: boolean) => {
      if (
        batchImportBusy ||
        batchImportResult ||
        checkQuota === batchImportCheckQuota
      ) {
        return;
      }
      setBatchImportCheckQuota(checkQuota);
      if (batchImportFilePaths.length === 0) {
        return;
      }
      // 切换检测开关后按新模式重新解析，避免残留旧检测结果。
      await startBatchImportFromPaths(batchImportFilePaths, checkQuota);
    };

    const handleCancelBatchImport = async () => {
      if (!batchImportSessionId) {
        return;
      }
      if (batchImportBusy) {
        try {
          await codexService.cancelCodexBatchImport(batchImportSessionId);
          setBatchImportProgress((current) =>
            current ? { ...current, phase: "cancelling" } : current,
          );
        } catch (e) {
          setBatchImportError(String(e).replace(/^Error:\s*/, ""));
        }
      }
    };

    const handleCloseBatchImport = async () => {
      if (batchImportResult) {
        resetBatchImportState();
        return;
      }
      // 扫描/解析中：最小化弹框，后台继续。
      if (batchImportBusy) {
        setBatchImportOpen(false);
        return;
      }
      // 无可选账号时直接丢弃，避免任务条长期挂起。
      const selectableCount = (batchImportPreview?.items ?? []).filter(
        (item) => item.selectable && item.status !== "invalid",
      ).length;
      if (!batchImportPreview || selectableCount === 0) {
        resetBatchImportState();
        return;
      }
      setBatchImportOpen(false);
    };

    const handleDismissBatchImportTask = () => {
      // 进行中：先取消会话再清理；空闲/失败：直接丢弃，避免任务条无法关闭（#1445）
      if (batchImportBusy && batchImportSessionId) {
        void (async () => {
          try {
            await codexService.cancelCodexBatchImport(batchImportSessionId);
          } catch {
            // ignore cancel failures and still clear UI
          }
          resetBatchImportState();
        })();
        return;
      }
      resetBatchImportState();
    };

    const toggleBatchImportItem = (itemId: string) => {
      if (!batchImportSelectableIdSet.has(itemId)) return;
      setBatchImportSelectedIds((prev) =>
        prev.includes(itemId)
          ? prev.filter((id) => id !== itemId)
          : [...prev, itemId],
      );
    };

    const selectAllBatchImportAccounts = () => {
      setBatchImportFilter("all");
      setBatchImportSelectedIds([...batchImportSelectableIdSet]);
    };

    const selectReadyBatchImportAccounts = () => {
      const items = batchImportPreview?.items ?? [];
      const ids = items
        .filter(
          (item) =>
            batchImportSelectableIdSet.has(item.itemId) &&
            (item.status === "ready" || item.status === "existing"),
        )
        .map((item) => item.itemId);
      setBatchImportFilter("ready");
      setBatchImportSelectedIds(ids);
    };

    const clearBatchImportSelection = () => {
      setBatchImportFilter("all");
      setBatchImportSelectedIds([]);
    };

    const handleConfirmBatchImport = async (
      options: { addToApiService?: boolean } = {},
    ) => {
      const selectedSelectableIds = batchImportSelectedIds.filter((id) =>
        batchImportSelectableIdSet.has(id),
      );
      if (!batchImportSessionId || selectedSelectableIds.length === 0) {
        setBatchImportError(
          t("codex.batchImport.noSelection", "请先选择要导入的账号"),
        );
        return;
      }
      setBatchImportBusy(true);
      setBatchImportError(null);
      setBatchImportProgress({
        sessionId: batchImportSessionId,
        phase: "importing",
        checkQuota: batchImportCheckQuota,
        current: 0,
        total: selectedSelectableIds.length,
        success: 0,
        failed: 0,
        quotaFailed: 0,
        existing: 0,
        currentLabel: null,
      });
      try {
        // Optional bulk tags for this import batch (#1166)
        const batchTags = Array.from(
          new Set(
            batchImportTagsInput
              .split(/[,，\s]+/)
              .map((tag) => tag.trim().toLowerCase())
              .filter(Boolean),
          ),
        ).slice(0, 10);
        const result = await codexService.confirmCodexBatchImport(
          batchImportSessionId,
          selectedSelectableIds,
          batchTags,
        );
        setBatchImportResult(result);
        await fetchAccounts();
        await assignCodexAccountsToTargetGroup(
          result.imported,
          batchImportTargetGroupId,
        );
        // 导入文件自带分组（文件夹）归类时，Rust 侧会落盘新分组，这里刷新分组缓存（#2213）。
        await reloadCodexGroups();
        const warnings = await notifyImportedAccounts(result.imported);
        if (result.tagFailures.length) {
          const errors = result.tagFailures.map(({ email, error }) =>
            `${maskAccountText(email)}: ${error}`,
          );
          warnings.push(t("messages.actionFailed", {
            action: t("codex.batchImport.bulkTagsLabel"),
            error: errors.join("\n"),
          }));
        }

        if (options.addToApiService) {
          setLocalAccessSaving(true);
          try {
            const grants = result.imported.some(canChooseCodexServiceAuthorization) ? await listChatGptPlanAccounts() : [];
            const prepared = await prepareCodexServiceJoins(result.imported, grants, localAccessCollection?.accountIds ?? [], setLocalAccessState);
            if (prepared.resumedIds.length) { await ensureLocalAccessEntryVisible(); setImportApiServiceGuideCount(prepared.resumedIds.length); }
            if (prepared.localIds.length > 0) {
              const appended = await codexLocalAccessService.appendCodexLocalAccessAccounts(prepared.localIds);
              setLocalAccessState(appended.state);
              if (appended.syncedAccountIds.length > 0) {
                await ensureLocalAccessEntryVisible();
                setImportApiServiceGuideCount(appended.syncedAccountIds.length);
              }
            }
            window.dispatchEvent(new Event("codex-local-access-state-updated"));
            if (prepared.failures.length) throw new Error(prepared.failures.map(({ accountId, error }) => {
              const account = result.imported.find((candidate) => candidate.id === accountId);
              const label = maskAccountText(account ? resolveCodexAccountDisplayName(account, t("common.apiKeyAccount")) : accountId);
              const raw = String(error).replace(/^Error:\s*/, "");
              return `${label}: ${raw.startsWith("CHATGPT_PLAN_") ? t(chatGptPlanErrorKey(error)) : raw}`;
            }).join("\n"));
          } catch (apiError) {
            warnings.push(t("codex.batchImport.addToApiServiceFailed", {
              error: String(apiError).replace(/^Error:\s*/, ""),
            }));
          } finally { setLocalAccessSaving(false); }
        } else if (result.imported.length > 0) {
          try {
            await syncImportedAccountsToApiService(
              result.imported.map((account) => account.id),
            );
          } catch (error) {
            warnings.push(t("codex.importApiService.syncFailed", {
              error: String(error).replace(/^Error:\s*/, ""),
            }));
          }
        }

        if (warnings.length) {
          setBatchImportError(warnings.join("\n"));
        } else if (!result.cancelled && !result.failed.length) {
          guideAdded("codex", result.imported);
        }
        cleanupBatchImportListeners();
        try {
          localStorage.removeItem(CODEX_BATCH_IMPORT_SESSION_STORAGE_KEY);
        } catch {
          // ignore storage failures
        }
      } catch (e) {
        setBatchImportError(String(e).replace(/^Error:\s*/, ""));
      } finally {
        setBatchImportBusy(false);
      }
    };

    const handleResumeBatchImport = async () => {
      if (!batchImportSessionId || batchImportBusy) return;
      setBatchImportBusy(true);
      setBatchImportError(null);
      setBatchImportResult(null);
      try {
        await codexService.resumeCodexBatchImport(batchImportSessionId);
        setBatchImportProgress((current) =>
          current ? { ...current, phase: "scanning" } : current,
        );
        setBatchImportPreview((current) =>
          current ? { ...current, status: "scanning" } : current,
        );
      } catch (e) {
        setBatchImportBusy(false);
        setBatchImportError(String(e).replace(/^Error:\s*/, ""));
      }
    };

    const handleSelectApiProviderPreset = useCallback(
      (providerId: string) => {
        apiProviderPresetExplicitlySelectedRef.current = true;
        setApiProviderPresetId(providerId);
        setManagedProviderId("");
        setManagedProviderApiKeyId("");
        setApiModelCatalogError(null);
        if (selectedManagedProviderApiKey) {
          setApiKeyInput("");
        }
        if (providerId === CODEX_API_PROVIDER_CUSTOM_ID) {
          setApiBaseUrlInput("");
          setNewManagedProviderNameInput("");
          setApiModelCatalogInput("");
          setApiModelContextWindowsInput({});
          return;
        }
        const sponsorTemplate = sponsorApiProviderTemplates.find(
          (template) => template.id === providerId,
        );
        if (sponsorTemplate) {
          setApiBaseUrlInput(sponsorTemplate.baseUrl);
          setNewManagedProviderNameInput(sponsorTemplate.name);
          setApiModelCatalogInput(sponsorTemplate.modelCatalog.join("\n"));
          setApiModelContextWindowsInput({});
          return;
        }
        const preset = findCodexApiProviderPresetById(providerId);
        if (!preset || preset.baseUrls.length === 0) return;
        setApiBaseUrlInput(preset.baseUrls[0]);
        setNewManagedProviderNameInput("");
        setApiModelCatalogInput((preset.modelCatalog ?? []).join("\n"));
        setApiModelContextWindowsInput({});
        if (providerId === OPENAI_OFFICIAL_PRESET_ID) {
          setApiSyncModelCatalogToCodex(false);
        }
      },
      [selectedManagedProviderApiKey, sponsorApiProviderTemplates],
    );

    const handleSelectManagedProvider = useCallback(
      (providerId: string) => {
        apiProviderPresetExplicitlySelectedRef.current = true;
        setApiProviderPresetId(CODEX_API_PROVIDER_CUSTOM_ID);
        setManagedProviderId(providerId);
        const provider = managedProviders.find((item) => item.id === providerId);
        if (!provider) return;
        setApiBaseUrlInput(provider.baseUrl);
        const effective = resolveCodexModelProviderForApiKey(provider, provider.apiKeys[0]?.apiKey);
        setApiModelCatalogInput((effective.modelCatalog ?? []).join("\n"));
        setApiModelContextWindowsInput(
          contextWindowDraftsFromRecord(
            effective.modelContextWindows,
            effective.modelCatalog ?? [],
          ),
        );
        setApiModelCatalogError(null);
        const firstKey = provider.apiKeys[0];
        if (firstKey) {
          setManagedProviderApiKeyId(firstKey.id);
          setApiKeyInput(firstKey.apiKey);
          setApiKeyInputVisible(false);
        } else {
          setManagedProviderApiKeyId("");
        }
        setNewManagedProviderNameInput(provider.name);
      },
      [managedProviders],
    );

    const handleSelectManagedProviderApiKey = useCallback(
      (apiKeyId: string) => {
        setManagedProviderApiKeyId(apiKeyId);
        if (!apiKeyId.trim()) {
          // Manual entry: clear prefilled secret so user can paste a new key.
          setApiKeyInput("");
          setApiKeyInputVisible(true);
          if (selectedManagedProvider) {
            setApiModelCatalogInput((selectedManagedProvider.modelCatalog ?? []).join("\n"));
            setApiModelContextWindowsInput(contextWindowDraftsFromRecord(selectedManagedProvider.modelContextWindows, selectedManagedProvider.modelCatalog ?? []));
          }
          return;
        }
        const key = selectedManagedProvider?.apiKeys.find(
          (item) => item.id === apiKeyId,
        );
        if (key) {
          const effective = resolveCodexModelProviderForApiKey(selectedManagedProvider!, key.apiKey);
          setApiModelCatalogInput((effective.modelCatalog ?? []).join("\n"));
          setApiModelContextWindowsInput(contextWindowDraftsFromRecord(effective.modelContextWindows, effective.modelCatalog ?? []));
          setApiKeyInput(key.apiKey);
          setApiKeyInputVisible(false);
        }
      },
      [selectedManagedProvider],
    );

    const handleApiKeyInputChange = useCallback(
      (value: string) => {
        setApiKeyInput(value);
        setApiModelCatalogError(null);
        if (
          selectedManagedProviderApiKey &&
          value.trim() !== selectedManagedProviderApiKey.apiKey.trim()
        ) {
          setManagedProviderApiKeyId("");
          const effective = selectedManagedProvider ? resolveCodexModelProviderForApiKey(selectedManagedProvider, value) : null;
          setApiModelCatalogInput((effective?.modelCatalog ?? []).join("\n"));
          setApiModelContextWindowsInput(contextWindowDraftsFromRecord(effective?.modelContextWindows, effective?.modelCatalog ?? []));
        }
      },
      [selectedManagedProvider, selectedManagedProviderApiKey],
    );

    const handleApiBaseUrlInputChange = useCallback(
      (value: string) => {
        setApiBaseUrlInput(value);
        setApiModelCatalogError(null);
        if (
          selectedManagedProvider &&
          !isSameHttpBaseUrl(selectedManagedProvider.baseUrl, value)
        ) {
          setManagedProviderId("");
          setManagedProviderApiKeyId("");
        }
      },
      [selectedManagedProvider],
    );

    const effectiveApiKeyInput = apiKeyInput.trim() || resolveOllamaLocalPlaceholderKey(apiBaseUrlInput);
    const apiModelFetchWireApi = resolveCodexProviderCapabilityProfile({
      presetId: apiProviderPresetId,
      baseUrl: apiBaseUrlInput,
      wireApi: selectedManagedProvider?.wireApi ?? sponsorApiProviderTemplates.find(template => template.id === apiProviderPresetId)?.wireApi,
    }).wireApi;
    const apiModelFetchAuthScheme = selectedManagedProvider?.authScheme ?? "x-api-key";
    const apiModelFetchKey = JSON.stringify([apiBaseUrlInput.trim(), effectiveApiKeyInput, apiModelFetchWireApi, apiModelFetchAuthScheme]);
    const modelFetchState = useRef({ add: 0, edit: 0, addKey: "", editKey: "" });
    modelFetchState.current.addKey = apiModelFetchKey;
    useEffect(() => { setApiModelCatalogFetching(false); }, [apiModelFetchKey]);

    const handleFetchApiModelCatalog = useCallback(async () => {
      const apiKey = effectiveApiKeyInput;
      const baseUrl = apiBaseUrlInput.trim() || DEFAULT_CODEX_API_BASE_URL;
      if (!apiKey || !baseUrl) {
        setApiModelCatalogError(
          t(
            "codex.api.modelCatalog.fetchCredentialsRequired",
            "请先填写 API Key 和 Base URL。",
          ),
        );
        return;
      }
      setApiModelCatalogFetching(true);
      setApiModelCatalogError(null);
      const requestId = ++modelFetchState.current.add;
      const requestKey = apiModelFetchKey;
      const isCurrent = () => modelFetchState.current.add === requestId && modelFetchState.current.addKey === requestKey;
      try {
        const result = await listModelProviderModels({ baseUrl, apiKey, wireApi: apiModelFetchWireApi, authScheme: apiModelFetchAuthScheme });
        if (!isCurrent()) return;
        const models = parseApiModelCatalogText(
          result.models.map((model) => model.id).join("\n"),
        );
        if (models.length === 0) {
          setApiModelCatalogError(
            t(
              "codex.api.modelCatalog.fetchEmpty",
              "上游未返回可用模型，已保留当前列表。",
            ),
          );
          return;
        }
        setApiModelCatalogInput(models.join("\n"));
      } catch (error) {
        if (!isCurrent()) return;
        setApiModelCatalogError(
          t("codex.api.modelCatalog.fetchFailed", {
            defaultValue: "获取上游模型失败：{{error}}",
            error: String(error).replace(/^Error:\s*/, ""),
          }),
        );
      } finally {
        if (isCurrent()) setApiModelCatalogFetching(false);
      }
    }, [apiBaseUrlInput, effectiveApiKeyInput, apiModelFetchKey, apiModelFetchWireApi, apiModelFetchAuthScheme, t]);

    const applyApiKeyFunPrefill = useCallback(
      (request: ApiKeyFunPrefillPayload) => {
        if (request.target !== "codex") return;
        const apiKey = request.apiKey.trim();
        if (!apiKey) return;

        pendingApiKeyFunCodexPrefillRef.current = request;
        openCodexAddModal("apikey");
      },
      [openCodexAddModal],
    );

    useEffect(() => {
      if (!showAddModal || addTab !== "apikey") return;
      const request = pendingApiKeyFunCodexPrefillRef.current;
      if (!request) return;
      pendingApiKeyFunCodexPrefillRef.current = null;

      const apiKey = request.apiKey.trim();
      if (!apiKey) return;

      const requestBaseUrl =
        request.baseUrl?.trim() || APIKEY_FUN_PROVIDER_BASE_URL;
      const normalizedRequestBaseUrl =
        normalizeHttpBaseUrl(requestBaseUrl)?.toLowerCase() ?? "";
      const sponsorTemplate =
        sponsorApiProviderTemplates.find((template) => {
          const normalizedTemplateBaseUrl =
            normalizeHttpBaseUrl(template.baseUrl)?.toLowerCase() ?? "";
          const searchable = [
            template.name,
            template.website,
            template.apiKeyUrl,
            template.baseUrl,
          ]
            .join(" ")
            .toLowerCase();
          return (
            normalizedTemplateBaseUrl === normalizedRequestBaseUrl ||
            searchable.includes("apikey.fan") ||
            searchable.includes("apikey.fun") ||
            searchable.includes("api.apikey.fan") ||
            searchable.includes("api.apikey.fun")
          );
        }) ?? null;

      skipManagedProviderApiKeyAutofillRef.current = true;
      apiProviderPresetExplicitlySelectedRef.current = true;
      apiKeyFunPrefillModelCatalogRef.current = request.modelCatalog ?? null;
      setApiKeyInput(apiKey);
      setApiKeyInputVisible(false);
      setApiBaseUrlInput(sponsorTemplate?.baseUrl ?? requestBaseUrl);
      setManagedProviderId("");
      setManagedProviderApiKeyId("");
      setApiProviderPresetId(sponsorTemplate?.id ?? CODEX_API_PROVIDER_CUSTOM_ID);
      setNewManagedProviderNameInput(
        sponsorTemplate?.name ?? request.providerName?.trim() ?? "APIKEY.FUN",
      );
      setApiModelCatalogInput((request.modelCatalog ?? []).join("\n"));
      setApiModelContextWindowsInput({});
      setApiModelCatalogError(null);
      setAddStatus("idle");
      setAddMessage(
        t("apiKeyFun.prefill.codexReady"),
      );
    }, [
      addTab,
      setAddMessage,
      setAddStatus,
      showAddModal,
      sponsorApiProviderTemplates,
      t,
    ]);

    useEffect(() => {
      const consumePrefill = () => {
        const request = consumeApiKeyFunPrefill("codex");
        if (request) {
          applyApiKeyFunPrefill(request);
        }
      };
      consumePrefill();
      window.addEventListener(APIKEY_FUN_PREFILL_EVENT, consumePrefill);
      return () => {
        window.removeEventListener(APIKEY_FUN_PREFILL_EVENT, consumePrefill);
      };
    }, [applyApiKeyFunPrefill]);

    const closeQuickSwitchModal = useCallback(() => {
      if (quickSwitchSubmitting) return;
      setQuickSwitchAccountId(null);
      setQuickSwitchProviderId("");
      setQuickSwitchApiKeyId("");
      setQuickSwitchError(null);
    }, [quickSwitchSubmitting]);

    const openQuickSwitchProviderModal = useCallback(
      (account: CodexAccount) => {
        if (!isCodexApiKeyAccount(account)) return;
        const apiKey = (account.openai_api_key || "").trim();
        const matchedProvider = findCodexModelProviderForAccount(managedProviders, account);
        const matchedApiKey = matchedProvider?.apiKeys.find(
          (item) => item.apiKey.trim() === apiKey,
        );
        const fallbackApiKey =
          matchedApiKey ?? matchedProvider?.apiKeys[0] ?? null;

        setQuickSwitchAccountId(account.id);
        setQuickSwitchProviderId(matchedProvider?.id ?? "");
        setQuickSwitchApiKeyId(fallbackApiKey?.id ?? "");
        setQuickSwitchError(null);
      },
      [managedProviders],
    );

    const handleSelectQuickSwitchProvider = useCallback(
      (providerId: string) => {
        setQuickSwitchProviderId(providerId);
        const provider = managedProviders.find((item) => item.id === providerId);
        setQuickSwitchApiKeyId(provider?.apiKeys[0]?.id ?? "");
        setQuickSwitchError(null);
      },
      [managedProviders],
    );

    const handleSelectQuickSwitchApiKey = useCallback((apiKeyId: string) => {
      setQuickSwitchApiKeyId(apiKeyId);
      setQuickSwitchError(null);
    }, []);

    const handleSubmitQuickSwitch = useCallback(async () => {
      if (!quickSwitchAccount) return;
      if (!selectedQuickSwitchProvider) {
        setQuickSwitchError(
          t("codex.quickSwitch.validation.providerRequired", "请选择供应商"),
        );
        return;
      }
      if (!selectedQuickSwitchApiKey) {
        setQuickSwitchError(
          t("codex.quickSwitch.validation.apiKeyRequired", "请选择 API Key"),
        );
        return;
      }

      setQuickSwitchSubmitting(true);
      setQuickSwitchError(null);
      try {
        const snapshot = buildCodexModelProviderAccountSnapshot(
          selectedQuickSwitchProvider, selectedQuickSwitchApiKey.name, selectedQuickSwitchApiKey.apiKey,
        );
        await updateApiKeyCredentials(
          quickSwitchAccount.id,
          selectedQuickSwitchApiKey.apiKey,
          snapshot.apiBaseUrl,
          snapshot.apiProviderMode,
          snapshot.apiProviderId,
          snapshot.apiProviderName,
          snapshot.apiModelCatalog,
          snapshot.apiSupportsVision,
          snapshot.apiModelVisionSupport,
          snapshot.apiVisionRoutingModel,
          snapshot.apiWireApi,
          snapshot.apiSupportsWebsockets,
          quickSwitchAccount.api_sync_model_catalog_to_codex === true,
          snapshot.accountName,
          snapshot.apiModelContextWindows,
          snapshot.apiAuthScheme ?? "x-api-key",
        );
        setMessage({
          text: t("codex.quickSwitch.success", {
            defaultValue: "已切换到供应商：{{provider}}",
            provider: selectedQuickSwitchProvider.name,
          }),
        });
        setApiKeyUsageMap((previous) => {
          const next = { ...previous };
          delete next[quickSwitchAccount.id];
          return next;
        });
        setQuickSwitchAccountId(null);
        setQuickSwitchProviderId("");
        setQuickSwitchApiKeyId("");
        setQuickSwitchError(null);
      } catch (err) {
        setQuickSwitchError(
          t("codex.quickSwitch.failed", {
            defaultValue: "切换供应商失败：{{error}}",
            error: String(err).replace(/^Error:\s*/, ""),
          }),
        );
      } finally {
        setQuickSwitchSubmitting(false);
      }
    }, [
      quickSwitchAccount,
      selectedQuickSwitchApiKey,
      selectedQuickSwitchProvider,
      setMessage,
      t,
      updateApiKeyCredentials,
    ]);

    const handleOpenProviderLink = useCallback(async (url: string) => {
      try {
        await openUrl(url);
      } catch {
        await navigator.clipboard.writeText(url).catch(() => {});
      }
    }, []);

    const handleApiKeyLogin = async (usageApiKey?: string) => {
      const attempt = beginDialogImport();
      const validation = validateApiKeyCredentialInputs(
        effectiveApiKeyInput,
        apiBaseUrlInput,
      );
      if (!validation.ok) {
        page.setAddStatus("error");
        page.setAddMessage(validation.message);
        return;
      }
      if (apiSyncModelCatalogToCodex && apiModelCatalogDraft.length === 0) {
        setApiModelCatalogError(
          t(
            "codex.api.modelCatalog.syncRequiresModels",
            "同步到 Codex 前请先获取或填写模型列表。",
          ),
        );
        return;
      }
      const parsedWindows = parseContextWindowDrafts(
        apiModelContextWindowsInput,
        apiModelCatalogDraft,
      );
      if (!parsedWindows.ok) {
        setApiModelCatalogError(
          t(
            "codex.experimentalModelCatalog.models.validation.contextWindow",
            "上下文窗口必须是大于 0 的整数",
          ),
        );
        return;
      }
      setApiModelCatalogError(null);
      const existingApiKeyAccount = accounts.find(
        (account) =>
          isCodexApiKeyAccount(account) &&
          account.openai_api_key?.trim() === validation.apiKey,
      );
      const providerPayload = {
        ...buildApiProviderPayload(
          apiBaseUrlInput,
          apiProviderPresetId,
          managedProviderId,
          newManagedProviderNameInput,
          selectedManagedProviderApiKey?.name,
          validation.apiKey,
        ),
        apiModelCatalog: apiModelCatalogDraft,
        apiModelContextWindows: parsedWindows.windows,
      };

      page.setAddStatus("loading");
      page.setAddMessage(t("common.shared.token.importing", "正在导入..."));
      try {
        let finalProviderPayload = providerPayload;
        if (
          validation.apiBaseUrl || providerPayload.apiProviderMode === "openai_builtin"
        ) {
          try {
            const savedProvider = await upsertCodexModelProviderFromCredential(mergeCodexModelProviderCredentialInput(
              selectedManagedProvider && isSameHttpBaseUrl(selectedManagedProvider.baseUrl, validation.apiBaseUrl || DEFAULT_CODEX_API_BASE_URL) ? selectedManagedProvider : null, {
              providerId: isRelayApiProviderTemplateId(
                providerPayload.apiProviderId,
              )
                ? null
                : (providerPayload.apiProviderId ?? null),
              previousProviderId: resolveManagedProviderIdForAccount(
                existingApiKeyAccount,
              ),
              providerName: providerPayload.apiProviderName ?? null,
              apiBaseUrl: validation.apiBaseUrl || DEFAULT_CODEX_API_BASE_URL,
              apiKey: validation.apiKey,
              usageApiKey: usageApiKey?.trim() || undefined,
              apiKeyName: providerPayload.accountName,
              sourceTag: providerPayload.sponsorTemplate?.id ?? null,
              modelCatalog: providerPayload.apiModelCatalog,
              modelContextWindows: providerPayload.apiModelContextWindows,
              supportsVision: providerPayload.sponsorTemplate?.supportsVision,
              website: providerPayload.sponsorTemplate?.website,
              apiKeyUrl: providerPayload.sponsorTemplate?.apiKeyUrl,
              wireApi: providerPayload.apiWireApi,
              supportsWebsockets: providerPayload.apiSupportsWebsockets,
              integrationType: providerPayload.sponsorTemplate?.integrationType,
            }));
            finalProviderPayload = {
              ...providerPayload,
              ...buildCodexModelProviderAccountSnapshot(savedProvider, selectedManagedProviderApiKey?.name, validation.apiKey),
              accountName: providerPayload.accountName || savedProvider.name,
            };
            // The account-list background refresh detects usage integration after persistence.
            await reloadManagedProviders();
          } catch (providerErr) {
            console.warn(
              "[CodexModelProviders] 添加账号前写入供应商失败",
              providerErr,
            );
            throw providerErr;
          }
        }
        const account = await codexService.addCodexAccountWithApiKey(
          validation.apiKey,
          validation.apiBaseUrl,
          finalProviderPayload.apiProviderMode,
          finalProviderPayload.apiProviderId,
          finalProviderPayload.apiProviderName,
          finalProviderPayload.apiModelCatalog,
          finalProviderPayload.apiSupportsVision,
          finalProviderPayload.apiModelVisionSupport,
          finalProviderPayload.apiVisionRoutingModel,
          finalProviderPayload.accountName,
          finalProviderPayload.apiWireApi,
          finalProviderPayload.apiSupportsWebsockets,
          apiSyncModelCatalogToCodex,
          parsedWindows.windows,
          selectedManagedProvider?.authScheme,
        );
        prefetchCodexLaunchModels(account);
        await fetchAccounts();
        await fetchCurrentAccount();
        await assignCodexAccountsToTargetGroup([account]);
        await emitAccountsChanged({
          platformId: "codex",
          reason: "import",
        });
        try {
          await syncImportedAccountsToApiService([account.id]);
        } catch (error) {
          if (!attempt.current()) return;
          page.setAddStatus("error");
          page.setAddMessage(
            t(
              "codex.importApiService.syncFailed",
              "账号已导入，但加入 API 服务失败：{{error}}",
            ).replace("{{error}}", String(error).replace(/^Error:\s*/, "")),
          );
          return;
        }
        if (!attempt.current()) return;
        guideAdded("codex", account);
        page.setAddStatus("success");
        page.setAddMessage(
          `${t("codex.import.successMsg", "导入成功: {{email}}").replace(
            "{{email}}",
            maskAccountText(resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"))),
          )}${
            Object.keys(parsedWindows.windows).length > 0 ||
            apiSyncModelCatalogToCodex
              ? ` ${t("codex.api.modelCatalog.launchHint", "请在 Cockpit 中用此账号启动 Codex，以应用已保存的模型设置。")}`
              : ""
          }`,
        );
        setApiKeyInput("");
        setApiBaseUrlInput("");
        setApiProviderPresetId(defaultApiProviderPresetId);
        setManagedProviderId("");
        setManagedProviderApiKeyId("");
        setNewManagedProviderNameInput("");
        setCompletedImportRevision(attempt.revision);
      } catch (e) {
        if (!attempt.current()) return;
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.token.importFailedMsg", "导入失败: {{error}}").replace(
            "{{error}}",
            String(e).replace(/^Error:\s*/, ""),
          ),
        );
      } finally {
        // An edit to this same form cancels its feedback, but must release
        // the loading state. A new tab or submission owns its own status.
        if (attempt.revision === pasteRevision.current && !attempt.current()) {
          page.setAddStatus("idle");
          page.setAddMessage("");
        }
      }
    };

    const openPendingAccountLogin = (account: CodexAccount, mode: CodexLoginWindow = "cockpit") => {
      const current = resolveSavedCodexLogin(useCodexAccountStore.getState().accounts, account);
      if (!current || !isCodexPendingOAuthAccount(current)) return;
      pastedOAuthTargetRef.current = { accountId: current.id, mode };
      openCodexAddModal("oauth", current, { fromSavedLogin: true });
    };

    const retryPastedAccountGroup = async (action: "retry" | "skip" = "retry") => {
      if (pasteSaving.current || !ungroupedPaste.length) return;
      if (action === "skip") {
        // Dismiss only the outstanding assignment. The encrypted records and
        // any unfinished lines in the editor remain untouched.
        setUngroupedPaste([]);
        page.setAddStatus("idle");
        page.setAddMessage("");
        return;
      }
      if (!codexAddTargetGroupId) return;
      const revision = ++pasteRevision.current;
      pasteSaving.current = true;
      setImporting(true);
      try {
        await fetchAccounts({ throwOnError: true });
        if (revision !== pasteRevision.current) return;
        const accounts = useCodexAccountStore.getState().accounts;
        if (!resolveSavedCodexLogins(accounts, ungroupedPaste)
          .every(account => account && isCodexPendingOAuthAccount(account))) {
          page.setAddStatus("error");
          page.setAddMessage(t("codex.token.selectionGone"));
          return;
        }
        const assigned = await assignCodexAccountsToTargetGroup(ungroupedPaste, codexAddTargetGroupId);
        if (revision !== pasteRevision.current) return;
        if (!assigned) throw new Error("group unavailable");
        setUngroupedPaste([]);
        page.setAddStatus("success");
        page.setAddMessage(t("codex.token.pasteGroupDone"));
      } catch {
        if (revision !== pasteRevision.current) return;
        // A concurrent group edit can invalidate a cached target. Allow the
        // user to select a replacement without re-importing any credentials.
        await reloadCodexGroups().catch(() => {});
        if (revision !== pasteRevision.current) return;
        page.setAddStatus("error");
        page.setAddMessage(t("codex.token.pasteGroupFailed"));
      } finally {
        pasteSaving.current = false;
        setImporting(false);
      }
    };

    const savePastedAccounts = async (
      input: string,
      launch?: { index: number; mode: CodexLoginWindow },
    ) => {
      // Resolve or explicitly skip the previous batch before changing which
      // records the retry button refers to, even on a second submit event.
      if (pasteSaving.current || ungroupedPaste.length) return;
      const preview = inspectCodexAccountPaste(input);
      if (!preview.ready) return;
      const source = input.split(/\r?\n/);
      const rows = preview.lines.map(line => ({ text: source[line - 1], line }));
      const revision = ++pasteRevision.current;
      const current = () => revision === pasteRevision.current;
      const saved: (codexService.PastedCodexLogin & { line: number })[] = [];
      const savedIds = new Set<string>();
      const rejected: typeof rows = [];
      const conflicts: number[] = [];
      let groupFailed = false;
      pasteSaving.current = true;
      setImporting(true);
      page.setAddStatus("loading");
      try {
        for (const [index, row] of rows.entries()) {
          if (!current()) break;
          const progress = { current: index + 1, total: rows.length };
          setTokenImportProgress(progress);
          page.setAddMessage(t("common.shared.externalImport.statusImporting", progress));
          // This is a local note write. Never feed pasted fields to the generic
          // Token / JSON importer, quota refresh, or API service sync.
          const fields = parseCodexAccountRow(row.text);
          if (!fields) {
            rejected.push(row);
            continue;
          }
          try {
            const account = await codexService.importCodexPastedLogin(fields);
            if (!account?.id?.trim() || savedIds.has(account.id) ||
                typeof account.existing !== "boolean" || typeof account.pending !== "boolean" ||
                (!account.existing && !account.pending) ||
                codexLoginEmailKey(account.email) !== codexLoginEmailKey(fields.email)) {
              rejected.push(row);
              continue;
            }
            savedIds.add(account.id);
            saved.push({ id: account.id, email: account.email, existing: account.existing,
              pending: account.pending, line: row.line });
          } catch (error) {
            // A native error can include an address or input. Show row numbers only.
            if (error === "CODEX_PASTE_CONFLICT") conflicts.push(row.line);
            rejected.push(row);
          }
        }
        if (current()) setTokenInput(rejected.map(row => row.text).join("\n"));
        // Keep the original row order for an explicit launch. A repeat of a
        // connected login must not move that account into the import group.
        const recent = saved.filter(row => row.pending).map(({ id, email, line }) => ({ id, email, line }));
        if (recent.length && codexAddTargetGroupId) {
          try {
            groupFailed = !await assignCodexAccountsToTargetGroup(recent, codexAddTargetGroupId);
          } catch {
            groupFailed = true;
            if (current()) await reloadCodexGroups().catch(() => {});
          }
          if (groupFailed && current()) setUngroupedPaste(recent.map(({ id, email }) => ({ id, email })));
        }
        if (saved.length) await fetchAccounts({ throwOnError: true });
        if (!current()) return;
        if (recent.length) await emitAccountsChanged({ platformId: "codex", reason: "pending_oauth" });
        if (!current()) return;
        const skipped = [...preview.skipped, ...saved.filter(row => row.existing).map(row => row.line)]
          .sort((a, b) => a - b);
        const added = saved.filter(row => !row.existing).length;
        const messages: string[] = [];
        if (rejected.length) {
          messages.push(t("codex.token.pasteRejected", {
            rows: rejected.map(row => row.line).join(", "), saved: added,
          }));
          if (conflicts.length) messages.push(t("codex.token.pasteConflict", { rows: conflicts.join(", ") }));
        } else if (added) messages.push(t("codex.token.pasteSaved", { count: added }));
        if (skipped.length) messages.push(t("codex.token.skippedRows", { rows: skipped.join(", ") }));
        if (groupFailed) messages.push(t("codex.token.pasteGroupFailed"));
        if (rejected.length || groupFailed) {
          page.setAddStatus("error");
          page.setAddMessage(messages.join(" "));
          return recent;
        }
        if (launch) {
          const intended = saved[launch.index];
          const chosen = intended && resolveSavedCodexLogin(useCodexAccountStore.getState().accounts, intended);
          if (!chosen || isCodexPendingOAuthAccount(chosen) !== intended.pending) {
            page.setAddStatus("error");
            page.setAddMessage(t("codex.token.selectionGone"));
            return recent;
          }
          pastedOAuthTargetRef.current = { accountId: chosen.id, mode: launch.mode };
          openCodexAddModal("oauth", chosen, { fromSavedLogin: true });
          return;
        }
        // Leave this panel open for the next paste. No delayed close can erase it.
        page.setAddStatus("success");
        page.setAddMessage(messages.join(" "));
        return recent;
      } catch {
        if (!current()) return;
        page.setAddStatus("error");
        page.setAddMessage(groupFailed
          ? [t("codex.token.pasteRefresh"), t("codex.token.pasteGroupFailed")].join(" ")
          : t("codex.token.pasteRefresh"));
      } finally {
        pasteSaving.current = false;
        setImporting(false);
        setTokenImportProgress(null);
      }
    };

    const performTokenImport = async (rawContent: string) => {
      if (pasteSaving.current) return;
      const attempt = beginDialogImport();
      const trimmed = rawContent.trim();
      if (!trimmed) {
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.token.empty", "请输入 Token 或 JSON"),
        );
        return;
      }
      const payloads = splitCodexImportPayloads(trimmed);
      if (payloads.length === 0) {
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.token.empty", "请输入 Token 或 JSON"),
        );
        return;
      }

      pasteSaving.current = true;
      setImporting(true);
      setTokenImportProgress({ current: 0, total: payloads.length });
      page.setAddStatus("loading");
      try {
        const imported: CodexAccount[] = [];
        const failures: string[] = [];
        for (let index = 0; index < payloads.length; index += 1) {
          if (!attempt.current()) break;
          const current = index + 1;
          setTokenImportProgress({ current, total: payloads.length });
          page.setAddMessage(
            t("common.shared.externalImport.statusImporting", {
              current,
              total: payloads.length,
              defaultValue: "正在导入第 {{current}} / {{total}} 个账号",
            }),
          );
          try {
            imported.push(
              ...(await codexService.importCodexFromJson(payloads[index])),
            );
          } catch (error) {
            failures.push(
              `${current}: ${String(error).replace(/^Error:\s*/, "")}`,
            );
          }
        }
        if (imported.length === 0) {
          throw new Error(failures.join("; ") || "无法解析导入内容");
        }
        // Imported Codex login details stay in the encrypted account record. Do not
        // copy their password, TOTP seed, or note into the separate MFA quick-reference
        // vault, which is included in plaintext configuration backups.
        await fetchAccounts();
        await assignCodexAccountsToTargetGroup(imported);
        const warnings = await notifyImportedAccounts(imported);
        let addedToService = false;
        try {
          const accountIdsToSync = resolveImportedCodexAccountIdsForLocalAccess(
            imported,
            syncImportedToApiService,
            false,
          );
          const syncResult = await syncImportedAccountsToApiService(
            accountIdsToSync,
            false,
          );
          addedToService = Boolean(syncResult?.syncedAccountIds.length);
        } catch (error) {
          warnings.push(t("codex.importApiService.syncFailed", {
            error: String(error).replace(/^Error:\s*/, ""),
          }));
        }
        if (failures.length > 0) {
          warnings.unshift(t("codex.token.importPartial", {
            success: imported.length,
            failed: failures.length,
            errors: failures.slice(0, 3).join("; "),
          }));
        }
        if (!attempt.current()) return;
        if (warnings.length) {
          page.setAddStatus("error");
          page.setAddMessage(warnings.join("\n"));
          return;
        }
        guideAdded("codex", imported);
        page.setAddStatus("success");
        page.setAddMessage(t("common.shared.token.importSuccessMsg", { count: imported.length }));
        if (addedToService) {
          closeAddModal();
        } else {
          setCompletedImportRevision(attempt.revision);
        }
      } catch (e) {
        if (!attempt.current()) return;
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.token.importFailedMsg", "导入失败: {{error}}").replace(
            "{{error}}",
            String(e).replace(/^Error:\s*/, ""),
          ),
        );
      } finally {
        pasteSaving.current = false;
        setImporting(false);
        setTokenImportProgress(null);
      }
    };

    const handleTokenImport = async () => {
      if (shouldReviewCodexAccountPaste(tokenInput)) {
        openCodexAddModal("import");
        setTokenInput(tokenInput);
        return;
      }
      const trimmed = tokenInput.trim();
      if (!trimmed) {
        page.setAddStatus("error");
        page.setAddMessage(
          t("common.shared.token.empty", "请输入 Token 或 JSON"),
        );
        return;
      }
      const webSessions = findCodexWebSessionImports(trimmed);
      if (webSessions.length > 0) {
        page.setAddStatus("idle");
        page.setAddMessage("");
        setPendingWebSessionImport({
          content: trimmed,
          accountLabels: webSessions.map((item) => item.label),
        });
        return;
      }
      await performTokenImport(trimmed);
    };

    const clearInlineRename = useCallback(() => {
      setEditingApiKeyNameId(null);
      setEditingApiKeyNameValue("");
    }, []);

    const handleAccountNameDoubleClick = useCallback((account: CodexAccount) => {
      if (!isCodexApiKeyAccount(account)) return;
      inlineRenameDiscardRef.current = false;
      setEditingApiKeyNameId(account.id);
      setEditingApiKeyNameValue(
        resolveCodexAccountDisplayName(account, t("common.apiKeyAccount")),
      );
    }, [t]);

    const handleSubmitInlineRename = useCallback(
      async (account: CodexAccount) => {
        if (inlineRenameDiscardRef.current) {
          inlineRenameDiscardRef.current = false;
          return;
        }
        if (!isCodexApiKeyAccount(account)) return;
        if (editingApiKeyNameId !== account.id) return;

        const nextName = editingApiKeyNameValue.trim();
        const currentName = (account.account_name || "").trim();
        const fallbackName = resolveCodexAccountDisplayName(account, t("common.apiKeyAccount"));
        const unchanged =
          nextName === currentName || nextName === fallbackName;
        if (unchanged) {
          clearInlineRename();
          return;
        }

        setSavingApiKeyNameId(account.id);
        try {
          await updateAccountName(account.id, nextName);
          setMessage({ text: t("codex.apiKey.renameSuccess", "已重命名") });
        } catch (e) {
          setMessage({
            text: `${t("codex.apiKey.renameFailed", "重命名失败")}: ${String(e)}`,
            tone: "error",
          });
        } finally {
          setSavingApiKeyNameId(null);
          clearInlineRename();
        }
      },
      [
        clearInlineRename,
        editingApiKeyNameId,
        editingApiKeyNameValue,
        setMessage,
        t,
        updateAccountName,
      ],
    );

    const toggleAccountApiKeyVisible = useCallback((accountId: string) => {
      setVisibleApiKeyAccountIds((prev) => {
        const next = new Set(prev);
        if (next.has(accountId)) {
          next.delete(accountId);
        } else {
          next.add(accountId);
        }
        return next;
      });
    }, []);

    const resolveApiKeyDisplayText = useCallback(
      (account: CodexAccount, visible: boolean) => {
        const apiKey = (account.openai_api_key || "").trim();
        if (!apiKey) return t("common.none", "暂无");
        return visible ? apiKey : maskCodexApiKey(apiKey);
      },
      [t],
    );

    const renderApiKeyRevealLine = useCallback(
      (account: CodexAccount): ReactElement => {
        const visible = visibleApiKeyAccountIds.has(account.id);
        const label = t("codex.addModal.token", "API Key");
        const value = resolveApiKeyDisplayText(account, visible);
        const line = `${label}：${value}`;
        const actionLabel = visible
          ? t("codex.api.hideApiKey", "隐藏 API Key")
          : t("codex.api.showApiKey", "显示 API Key");
        return (
          <button
            type="button"
            className="codex-api-key-reveal-line"
            onClick={() => toggleAccountApiKeyVisible(account.id)}
            title={
              visible
                ? line
                : t("codex.api.apiKeyHiddenHint", "API Key 已隐藏，点击显示")
            }
            aria-label={actionLabel}
          >
            <span className="codex-login-subline">{line}</span>
            {visible ? <EyeOff size={12} /> : <Eye size={12} />}
          </button>
        );
      },
      [
        resolveApiKeyDisplayText,
        t,
        toggleAccountApiKeyVisible,
        visibleApiKeyAccountIds,
      ],
    );

    const renderOAuthBindingLine = useCallback(
      (account: CodexAccount): ReactElement => {
        const boundAccount = resolveBoundOAuthAccount(account);
        const label = t("codex.api.oauthBinding.label", "OAuth 绑定");
        const value = boundAccount
          ? maskAccountText(
              boundAccount.account_name || boundAccount.email || boundAccount.id,
            )
          : t("codex.api.oauthBinding.unbound", "未绑定");
        const line = `${label}：${value}`;
        const boundOAuthNeedsReauth = Boolean(boundAccount?.requires_reauth);
        const boundOAuthIssueText =
          boundAccount?.reauth_reason?.trim() ||
          t(
            "codex.switchAuth.reauthorizeDescription",
            "当前登录凭据无法自动更新，请重新授权后继续使用。",
          );
        return (
          <div className="account-sub-line codex-provider-inline-line codex-oauth-binding-line">
            <span
              className="codex-login-subline codex-provider-inline-text"
              title={line}
            >
              {line}
            </span>
            {boundOAuthNeedsReauth && (
              <span
                className="codex-status-pill quota-error"
                title={boundOAuthIssueText}
              >
                <CircleAlert size={12} />
                {t("codex.authError.badge", "授权异常")}
              </span>
            )}
            {boundOAuthNeedsReauth && boundAccount && (
              <button
                type="button"
                className="codex-provider-inline-switch codex-oauth-binding-action"
                onClick={() => openCodexAddModal("oauth", boundAccount)}
                title={t("common.reauthorize", "重新授权")}
              >
                <RefreshCw size={11} />
                {t("common.reauthorize", "重新授权")}
              </button>
            )}
            <button
              type="button"
              className="codex-provider-inline-switch codex-oauth-binding-action"
              onClick={() => openOAuthBindingModal(account)}
              title={t("codex.api.oauthBinding.action", "绑定 OAuth")}
            >
              <Link2 size={11} />
              {t("codex.api.oauthBinding.actionShort", "绑定")}
            </button>
          </div>
        );
      },
      [
        maskAccountText,
        openCodexAddModal,
        openOAuthBindingModal,
        resolveBoundOAuthAccount,
        t,
      ],
    );

    const resolveApiProviderDisplayName = useCallback(
      (account: CodexAccount): string => {
        if (isCodexRemoteGateway(account, apiKeyUsageMap[account.id]?.summary)) {
          return t('common.apiBudget.gatewayName');
        }
        const providerMode = inferCodexAccountProviderMode(account);
        if (providerMode === "openai_builtin") {
          const fallback = findCodexApiProviderPresetById(
            OPENAI_OFFICIAL_PRESET_ID,
          );
          return fallback
            ? t(`codex.api.providers.${fallback.id}.name`, fallback.name)
            : t("common.none", "暂无");
        }
        if (account.api_provider_name?.trim()) {
          return account.api_provider_name.trim();
        }
        const baseUrl = (account.api_base_url || "").trim();
        const matchedProvider = findCodexModelProviderForAccount(managedProviders, account);
        if (matchedProvider) return matchedProvider.name;
        const preset = findCodexApiProviderPresetById(
          resolveCodexApiProviderPresetId(baseUrl),
        );
        if (preset)
          return t(`codex.api.providers.${preset.id}.name`, preset.name);
        return t("codex.api.provider.custom", "自定义");
      },
      [apiKeyUsageMap, managedProviders, t],
    );

    const resolveUsageProviderForApiKeyAccount = useCallback(
      (account: CodexAccount): CodexModelProvider | null => {
        if (!isCodexApiKeyAccount(account) || isCodexNewApiAccount(account)) {
          return null;
        }
        return findCodexModelProviderForAccount(managedProviders, account);
      },
      [managedProviders],
    );

    const refreshApiKeyUsage = useCallback(
      async (
        account: CodexAccount,
        provider?: CodexModelProvider | null,
      ): Promise<CodexAccountRefreshOutcome | undefined> => {
        const targetProvider =
          provider ?? resolveUsageProviderForApiKeyAccount(account);
        const cachedSummary = readCodexApiKeyUsageCache()[account.id]?.summary;
        if (!isCodexApiKeyUsageQueryEligible(account, targetProvider?.customUsage ? "custom" : targetProvider?.integrationType, cachedSummary)) return;
        const apiKey = (account.openai_api_key || "").trim();
        const baseUrl =
          resolveAccountUsageBaseUrl(account, targetProvider?.baseUrl);
        if (hideRelayQuota && !canShowCodexProviderBalance(true, baseUrl, cachedSummary?.mode)) return;
        const usageConfig = resolveOpenAIUsageConfig(targetProvider, apiKey);
        const sourceBinding = usageConfig?.binding ?? customProviderUsageBinding(targetProvider);
        if (!baseUrl || !apiKey || (isOpenAIOfficialUsageAccount(account, baseUrl) && !usageConfig)) return;
        const queryId = sourceBinding ? `${account.id}:${sourceBinding}` : account.id;
        if (apiKeyUsageInFlightRef.current.has(queryId)) return;
        apiKeyUsageInFlightRef.current.add(queryId);
        setApiKeyUsageMap((previous) => ({
          ...previous,
          [account.id]: {
            ...previous[account.id],
            loading: true,
            sourceBinding,
            summary: previous[account.id]?.sourceBinding === sourceBinding ? previous[account.id]?.summary : undefined,
            error: undefined,
            unavailable: false,
          },
        }));
        try {
          const summary = await queryCodexModelProviderUsage({
            baseUrl,
            apiKey,
            accountId: account.id,
            usageApiKey: usageConfig?.apiKey,
            integrationType: targetProvider?.integrationType ?? null,
            customUsage: customProviderUsageForRequest(targetProvider),
          });
          const updatedAt = Date.now();
          setApiKeyUsageMap((previous) => previous[account.id]?.sourceBinding !== sourceBinding ? previous : ({
            ...previous,
            [account.id]: { loading: false, sourceBinding, summary, updatedAt },
          }));
          if (
            targetProvider &&
            (summary.mode === "sub2api" || summary.mode === "new_api") &&
            summary.mode !== targetProvider.integrationType
          ) {
            void saveCodexModelProviderDetectedIntegrationType(
              targetProvider.id,
              summary.mode,
            ).then(() => reloadManagedProviders()).catch((error) => {
              console.warn('Failed to save detected provider usage integration:', error);
            });
          }
          return { ok: true };
        } catch (error) {
          const updatedAt = Date.now();
          setApiKeyUsageMap((previous) => previous[account.id]?.sourceBinding !== sourceBinding ? previous : ({
            ...previous,
            [account.id]: isRelayBalanceDisabledError(error) ? { ...previous[account.id], loading: false } : {
              loading: false,
              sourceBinding,
              summary: previous[account.id]?.sourceBinding === sourceBinding ? previous[account.id]?.summary : undefined,
              error: isModelProviderUsageUnavailableError(error)
                ? undefined
                : String(error).replace(/^Error:\s*/, ""),
              unavailable: isModelProviderUsageUnavailableError(error),
              updatedAt,
            },
          }));
          return { ok: false, error };
        } finally {
          apiKeyUsageInFlightRef.current.delete(queryId);
        }
      },
      [hideRelayQuota, reloadManagedProviders, resolveUsageProviderForApiKeyAccount],
    );

    const canRefreshApiKeyUsage = useCallback(
      (account: CodexAccount, provider?: CodexModelProvider | null): boolean => {
        const targetProvider =
          provider ?? resolveUsageProviderForApiKeyAccount(account);
        const summary = apiKeyUsageMap[account.id]?.summary;
        if (!isCodexApiKeyUsageQueryEligible(account, targetProvider?.customUsage ? "custom" : targetProvider?.integrationType, summary)) return false;
        const apiKey = (account.openai_api_key || "").trim();
        const baseUrl =
          resolveAccountUsageBaseUrl(account, targetProvider?.baseUrl);
        return Boolean(apiKey && baseUrl
          && canShowCodexProviderBalance(hideRelayQuota, baseUrl, summary?.mode)
          && (!isOpenAIOfficialUsageAccount(account, baseUrl) || resolveOpenAIUsageConfig(targetProvider, apiKey)));
      },
      [apiKeyUsageMap, hideRelayQuota, resolveUsageProviderForApiKeyAccount],
    );

    const shouldAutoRefreshApiKeyUsage = useCallback(
      (account: CodexAccount, provider?: CodexModelProvider | null): boolean => {
        if (!canRefreshApiKeyUsage(account, provider)) {
          return false;
        }
        const state = apiKeyUsageMap[account.id];
        if (state?.loading || apiKeyUsageInFlightRef.current.has(account.id)) {
          return false;
        }
        const targetProvider = provider ?? resolveUsageProviderForApiKeyAccount(account);
        const binding = resolveOpenAIUsageConfig(targetProvider, account.openai_api_key ?? '')?.binding ?? customProviderUsageBinding(targetProvider);
        if ((binding || state?.sourceBinding?.startsWith("custom:")) && state?.sourceBinding !== binding) return true;
        if (state?.unavailable) {
          return (
            (isDeepSeekAccount(account) || isOpenAIOfficialUsageAccount(account) || isApiKeyFunUsageAccount(account) ||
              isMoonshotBalanceUrl(account.api_base_url)) &&
            !state.summary &&
            !deepSeekUsageRetryIdsRef.current.has(account.id)
          );
        }
        return !state?.updatedAt;
      },
      [apiKeyUsageMap, canRefreshApiKeyUsage, resolveUsageProviderForApiKeyAccount],
    );

    useEffect(() => {
      const onConfigChanged = (event: Event) => {
        const { providerId, apiKeyId, binding } = (event as CustomEvent<{ providerId: string; apiKeyId: string; binding: string }>).detail;
        const prefix = `${providerId}:${apiKeyId}:`;
        void reloadManagedProviders().then(() => setApiKeyUsageMap(previous => Object.fromEntries(
          Object.entries(previous).map(([id, state]) => [id, state.sourceBinding?.startsWith(prefix) && state.sourceBinding !== binding ? { loading: false } : state]),
        )));
      };
      window.addEventListener(OPENAI_USAGE_CONFIG_CHANGED_EVENT, onConfigChanged);
      return () => window.removeEventListener(OPENAI_USAGE_CONFIG_CHANGED_EVENT, onConfigChanged);
    }, [reloadManagedProviders]);

    const refreshApiKeyUsageByAccountId = useCallback(
      async (accountId: string, options?: { force?: boolean }) => {
        const account = accounts.find((item) => item.id === accountId);
        if (!account) return;
        const provider = resolveUsageProviderForApiKeyAccount(account);
        if (
          options?.force === false &&
          !shouldAutoRefreshApiKeyUsage(account, provider)
        ) {
          return;
        }
        await refreshApiKeyUsage(account, provider);
      },
      [
        accounts,
        refreshApiKeyUsage,
        resolveUsageProviderForApiKeyAccount,
        shouldAutoRefreshApiKeyUsage,
      ],
    );

    useEffect(() => {
      writeCodexApiKeyUsageCache(apiKeyUsageMap);
    }, [apiKeyUsageMap]);

    useEffect(() => {
      let running = false;
      const refresh = async (canContinue: () => boolean) => {
        if (running) return;
        running = true;
        try {
          const cache = readCodexApiKeyUsageCache();
          const remoteAccounts = accounts.filter(account => cache[account.id]?.summary?.cockpit);
          let index = 0;
          await Promise.all(Array.from({ length: 2 }, async () => {
            while (canContinue() && index < remoteAccounts.length) {
              await refreshApiKeyUsage(remoteAccounts[index++]);
            }
          }));
        } finally { running = false; }
      };
      return subscribeVisibleInterval((canContinue) => { void refresh(canContinue).catch(() => {}); }, 30_000);
    }, [accounts, refreshApiKeyUsage]);

    useEffect(() => {
      for (const account of accounts) {
        const provider = resolveUsageProviderForApiKeyAccount(account);
        if (!shouldAutoRefreshApiKeyUsage(account, provider)) continue;
        if (isDeepSeekAccount(account) || isOpenAIOfficialUsageAccount(account) || isApiKeyFunUsageAccount(account) ||
          isMoonshotBalanceUrl(account.api_base_url)) {
          deepSeekUsageRetryIdsRef.current.add(account.id);
        }
        void refreshApiKeyUsage(account, provider);
      }
    }, [
      accounts,
      refreshApiKeyUsage,
      resolveUsageProviderForApiKeyAccount,
      shouldAutoRefreshApiKeyUsage,
    ]);

    useEffect(() => {
      const syncUsageCache = () => setApiKeyUsageMap(readCodexApiKeyUsageCache());
      window.addEventListener(
        CODEX_API_KEY_USAGE_REFRESHED_EVENT,
        syncUsageCache,
      );
      return () =>
        window.removeEventListener(
          CODEX_API_KEY_USAGE_REFRESHED_EVENT,
          syncUsageCache,
        );
    }, []);

    useEffect(() => {
      if (!accountsLoaded) return;
      const accountIds = new Set(accounts.map((account) => account.id));
      setApiKeyUsageMap((previous) => {
        let changed = false;
        const next: Record<string, CodexApiKeyUsageState> = {};
        for (const [accountId, state] of Object.entries(previous)) {
          if (accountIds.has(accountId)) {
            next[accountId] = state;
          } else {
            changed = true;
          }
        }
        return changed ? next : previous;
      });
    }, [accounts, accountsLoaded, setApiKeyUsageMap]);

    useCodexAccountSync({ refreshApiKeyUsageByAccountId });

    // 额度展示格式化统一由独立 hook 提供，保持原有签名与行为。
    const {
      formatApiKeyUsageMoney,
      formatApiKeyUsageQuotaValue,
      resolveCockpitApiAccountBalanceText,
      formatApiKeyUsagePercent,
      formatApiKeyUsageDetailLabel,
      formatApiKeyUsageDetailValue,
      findApiKeyUsageDetail,
      formatApiKeyUsageDetailByKey,
    } = useCodexApiKeyUsageFormatting(t, formatDate);

    // 额度面板渲染移到独立模块，这里只组装上下文数据。
    const renderApiKeyUsagePanel = useCallback(
      (
        account: CodexAccount,
        provider: CodexModelProvider | null,
        variant: "card" | "table" = "card",
      ): ReactElement =>
        renderCodexApiKeyUsagePanel({
          account,
          provider,
          variant,
          usageState: apiKeyUsageMap[account.id],
          onRefresh: () => { void refreshApiKeyUsage(account, provider); },
          t,
          formatApiKeyUsagePercent,
          formatApiKeyUsageMoney,
          formatApiKeyUsageQuotaValue,
          formatApiKeyUsageDetailLabel,
          formatApiKeyUsageDetailValue,
          formatApiKeyUsageDetailByKey,
          findApiKeyUsageDetail,
        }),
      [
        apiKeyUsageMap,
        refreshApiKeyUsage,
        formatApiKeyUsagePercent,
        formatApiKeyUsageMoney,
        formatApiKeyUsageQuotaValue,
        formatApiKeyUsageDetailLabel,
        formatApiKeyUsageDetailValue,
        formatApiKeyUsageDetailByKey,
        findApiKeyUsageDetail,
        t,
      ],
    );

    const apiKeyEditorRead = useAccountFormLoad();
    const [apiKeyEditorReadError, setApiKeyEditorReadError] = useState<string | null>(null);
    const { start: loadApiKeyEditor, reset: resetApiKeyEditorRead } = apiKeyEditorRead;
    const closeApiKeyCredentialsModal = useCallback(() => {
      resetApiKeyEditorRead();
      setEditingApiKeyCredentialsId(null);
    }, [resetApiKeyEditorRead, setEditingApiKeyCredentialsId]);
    const openApiKeyCredentialsModal = useCallback((account: CodexAccount) => {
      if (!isCodexApiKeyAccount(account)) return;
      loadApiKeyEditor(async () => {
        const live = await readCodexAccountForEditing(account);
        if (!isCodexApiKeyAccount(live)) throw new Error(t('common.failed'));
        return live.id;
      }, setEditingApiKeyCredentialsId, error => setApiKeyEditorReadError(error ?
        t('messages.actionFailed', { action: t('common.apiKeyAccount'), error: String(error) }) : null));
    }, [loadApiKeyEditor, setEditingApiKeyCredentialsId, t]);
  return {
    activeLaunchPreviewAccount,
    apiKeyEditorRead,
    apiKeyEditorReadError,
    canRefreshApiKeyUsage,
    clearBatchImportSelection,
    clearInlineRename,
    closeApiKeyCredentialsModal,
    closeOAuthBindingModal,
    closeOAuthBindingQuotaReserveEditor,
    closeQuickSwitchModal,
    confirmOAuthBindingQuotaReserveEditor,
    findApiKeyUsageDetail,
    formatApiKeyUsageDetailByKey,
    formatApiKeyUsageDetailLabel,
    formatApiKeyUsageDetailValue,
    formatApiKeyUsageMoney,
    formatApiKeyUsagePercent,
    formatApiKeyUsageQuotaValue,
    formatCodexAuthFailureMessage,
    getCodexSwitchOrLaunchBlockedReason,
    handleAccountNameDoubleClick,
    handleApiBaseUrlInputChange,
    handleApiKeyInputChange,
    handleApiKeyLogin,
    handleBatchImportCheckQuotaChange,
    handleCancelBatchImport,
    handleChooseCodexCliWorkingDir,
    handleClearOAuthBinding,
    handleCloseBatchImport,
    handleCloseLocalImportInstancePicker,
    handleConfirmBatchImport,
    handleCopyCodexCliCommand,
    handleDismissBatchImportTask,
    handleExecuteCodexCli,
    handleExecuteLaunchPreview,
    handleFetchApiModelCatalog,
    handleImportFromFiles,
    handleImportFromLocal,
    handleLaunchCodexCli,
    handleLaunchLocalAccessCli,
    handleOAuthBindingQuotaReserveToggle,
    handleOpenProviderLink,
    handleReauthorizeOAuthBinding,
    handleResumeBatchImport,
    handleSelectApiProviderPreset,
    handleSelectLocalImportInstance,
    handleSelectManagedProvider,
    handleSelectManagedProviderApiKey,
    handleSelectQuickSwitchApiKey,
    handleSelectQuickSwitchProvider,
    handleSubmitInlineRename,
    handleSubmitOAuthBinding,
    handleSubmitQuickSwitch,
    handleSwitch,
    handleTokenImport,
    handleLaunchPreviewInstanceChange,
    launchPreviewInstanceId,
    launchPreviewInstanceLabel,
    launchPreviewInstanceOptions,
    localAccessLaunchPreviewOpen,
    localImportBusy,
    localImportError,
    localImportInstances,
    openApiKeyCredentialsModal,
    openLocalAccessOAuthBindingModal,
    openOAuthBindingModal,
    openOAuthBindingQuotaReserveEditor,
    openQuickSwitchProviderModal,
    performTokenImport,
    savePastedAccounts,
    ungroupedPaste,
    retryPastedAccountGroup,
    openPendingAccountLogin,
    prepareCodexCliLaunch,
    refreshApiKeyUsage,
    refreshApiKeyUsageByAccountId,
    renderApiKeyRevealLine,
    renderApiKeyUsagePanel,
    renderOAuthBindingLine,
    resolveApiKeyDisplayText,
    resolveApiProviderDisplayName,
    resolveBoundOAuthAccount,
    resolveCockpitApiAccountBalanceText,
    resolveUsageProviderForApiKeyAccount,
    restoreLaunchPreviewInstanceId,
    selectAllBatchImportAccounts,
    selectReadyBatchImportAccounts,
    setLaunchPreviewAccount,
    setLaunchPreviewInstanceId,
    setLocalAccessLaunchPreviewOpen,
    toggleAccountApiKeyVisible,
    toggleBatchImportItem,
    updateCodexCliWorkingDir,
    validateOAuthBindingQuotaReserveField,
  };
}
