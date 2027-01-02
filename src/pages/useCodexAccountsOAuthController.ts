import { guideAdded, guideUsed } from '../components/account-guide/model';
import { browserErrorKey, openAuthorizationLink, type AuthorizationBrowser } from "../services/authorizationBrowserService";
import { useState, useEffect, useRef, useMemo, useCallback } from "react";
import { useCodexAccountStore } from "../stores/useCodexAccountStore";
import * as codexService from "../services/codexService";
import * as codexInstanceService from "../services/codexInstanceService";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { useModalErrorState } from "../components/ModalErrorMessage";
import { isCodexApiKeyAccount, type CodexApiProviderMode } from "../types/codex";
import { isCodexOAuthBindingEligibleAccount } from "../utils/codexLocalAccessAccounts";
import { isCodexLaunchUnconfirmed } from "../utils/codexLaunchConfirmation";
import { shouldDispatchSwitchedCli } from "../utils/codexLaunchProgress";
import { mergeIdListsPreferExisting, subscribeUserMemory } from "../utils/userMemory";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { CodexAccount, CodexAccountNoteUpdate } from "../types/codex";
import type { CodexLocalAccessOAuthQuotaReserve } from "../types/codexLocalAccess";
import { CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT, CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT, isCodexAdditionalQuotaVisibleByDefault, isCodexCodeReviewQuotaVisibleByDefault } from "../utils/codexPreferences";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { resolveCodexModelProviderAccountName } from "../utils/codexModelProviderAccountName";
import { CODEX_CUSTOM_SORT_RESTORED_EVENT, readCodexCustomSortActive, readCodexCustomSortOrder } from "../utils/codexAccountOverview";
import { shouldDefaultReauthProxy, oauthProxyUseAfterStart, oauthStartProxyArgs } from "../utils/codexOAuthReauthProxy";
import { useAuthorizationBrowserPreference } from "../hooks/useAuthorizationBrowserPreference";
import { usePlatformRuntimeSupport } from "../hooks/usePlatformRuntimeSupport";
import { CODEX_API_PROVIDER_CUSTOM_ID, COCKPIT_API_PROVIDER_ID, COCKPIT_API_PROVIDER_NAME, DEEPSEEK_API_PROVIDER_ID, codexApiProviderPresetVisionSupport, findCodexApiProviderPresetById, isCockpitApiProviderBaseUrl } from "../utils/codexProviderPresets";
import { isApiKeyFunProviderBaseUrl } from "../utils/apikeyFunLinks";
import { type ApiKeyFunPrefillPayload } from "../utils/apiKeyFunPrefill";
import { resolveCodexProviderCapabilityProfile } from "../utils/codexProviderGateway";
import { contextWindowDraftsFromRecord } from "../utils/codexModelContextWindows";
import { modelInputStates, resolveCodexAutofillKeyId, resolveCodexModelProviderForApiKey } from "../utils/codexModelProviderKeyConfig";
import { findCodexModelProviderById, findCodexModelProviderByBaseUrl, findCodexModelProviderForAccount, listCodexModelProviders, mergeCodexModelProviderApiKeysFromAccounts, type CodexModelProvider } from "../services/codexModelProviderService";
import { readCodexApiKeyUsageCache, type CodexApiKeyUsageState } from "../services/codexApiKeyUsageRefreshService";
import { parseMfaCredentialInput } from "../utils/mfaVault";
import { upsertSavedMfaRecord } from "../services/mfaRecoveryService";
import { parseWindowsOperationError } from "../utils/windowsOperationError";
import { DEFAULT_CODEX_API_BASE_URL, DEFAULT_CODEX_API_PROVIDER_ID, getDefaultApiProviderPresetId, isSameHttpBaseUrl, normalizeHttpBaseUrl, normalizeSponsorApiProviderTemplates, OPENAI_OFFICIAL_PRESET_ID, parseApiModelCatalogText, resolveApiProviderPresetDefaults, type OAuthBindingQuotaReserveFieldErrors, type OAuthBindingTargetKind, type SponsorApiProviderTemplate } from "./codexAccountsControllerModel";
import type { useCodexAccountsBaseController } from "./useCodexAccountsBaseController";

/** 封装 useCodexAccountsPageController 的 useCodexAccountsOAuthController 业务域状态与动作。 */
export function useCodexAccountsOAuthController(context: Pick<ReturnType<typeof useCodexAccountsBaseController>,
  | "accounts"
  | "addStatus"
  | "addTab"
  | "apiKeyUsageDetailAccountId"
  | "applyAccountSnapshot"
  | "assignCodexAccountsToTargetGroup"
  | "cockpitApiPanelAccountId"
  | "fetchAccounts"
  | "fetchCurrentAccount"
  | "fetchSponsorState"
  | "localAccessCollection"
  | "openPendingOAuthNoteModal"
  | "page"
  | "pendingOAuthEmailInput"
  | "pendingOAuthNoteForm"
  | "reauthRetryInstance"
  | "reauthRetryOAuthBinding"
  | "reauthRetrySwitch"
  | "reauthTargetAccountId"
  | "reloadLocalAccessState"
  | "savingPendingOAuthAccount"
  | "setAccountNoteError"
  | "setAccountNoteFieldErrors"
  | "setApiKeyUsageDetailAccountId"
  | "setCockpitApiPanelAccountId"
  | "setPendingOAuthEmailInput"
  | "setPendingOAuthFieldErrors"
  | "setReauthTargetAccount"
  | "setSavedMfaRecords"
  | "setSavingPendingOAuthAccount"
  | "setSortBy"
  | "showAddModal"
  | "sortBy"
  | "sponsorModule"
  | "syncImportedAccountsToApiService"
  | "updateApiKeyBoundOAuthAccount"
  | "t"
>) {
  const {
    accounts,
    addStatus,
    addTab,
    apiKeyUsageDetailAccountId,
    applyAccountSnapshot,
    assignCodexAccountsToTargetGroup,
    cockpitApiPanelAccountId,
    fetchAccounts,
    fetchCurrentAccount,
    fetchSponsorState,
    localAccessCollection,
    openPendingOAuthNoteModal,
    page,
    pendingOAuthEmailInput,
    pendingOAuthNoteForm,
    reauthRetryInstance,
    reauthRetryOAuthBinding,
    reauthRetrySwitch,
    reauthTargetAccountId,
    reloadLocalAccessState,
    savingPendingOAuthAccount,
    setAccountNoteError,
    setAccountNoteFieldErrors,
    setApiKeyUsageDetailAccountId,
    setCockpitApiPanelAccountId,
    setPendingOAuthEmailInput,
    setPendingOAuthFieldErrors,
    setReauthTargetAccount,
    setSavedMfaRecords,
    setSavingPendingOAuthAccount,
    setSortBy,
    showAddModal,
    sortBy,
    sponsorModule,
    syncImportedAccountsToApiService,
    updateApiKeyBoundOAuthAccount,
    t,
  } = context;
  // Keep the completed exchange separate from the remaining local save steps.
  // A retry must not reuse an already consumed OAuth authorization code.
  const oauthCompletedAccountRef = useRef<{ loginId: string; account: CodexAccount } | null>(null);
  const pendingOAuthNoteFormRef = useRef(pendingOAuthNoteForm);
  pendingOAuthNoteFormRef.current = pendingOAuthNoteForm;
  const [oauthUrl, setOauthUrl] = useState<string | null>(null);
  const [oauthSelectedError, setOauthSelectedError] = useState<string | null>(null);
  const [openingBrowserLoginId, setOpeningChromeLoginId] = useState<string | null>(null);
  const openingBrowserLogin = useRef<string | null>(null);
  const oauthSelectedActive = showAddModal && addTab === "oauth";
  const { browser, remember, select, setRemember, rememberNewAccount } = useAuthorizationBrowserPreference(
    oauthSelectedActive,
    reauthTargetAccountId || null,
    () => setOauthSelectedError(t("common.shared.authorizationBrowser.saveFailed")),
  );
  useEffect(() => { setOauthSelectedError(null); }, [oauthSelectedActive, reauthTargetAccountId, oauthUrl]);
  const [oauthProxyEnabled, setOauthProxyEnabled] = useState(false);
  const [oauthProxyInput, setOauthProxyInput] = useState("");
  const [oauthProxyReady, setOauthProxyReady] = useState(false);
  const [oauthProxyFieldError, setOauthProxyFieldError] = useState<string | null>(null);
  const [oauthSessionRevision, setOauthSessionRevision] = useState(0);
  const oauthProxyChangeSequence = useRef(0);
  const oauthProxyChanging = useRef(false);
  const oauthStartTask = useRef<Promise<void> | null>(null);
  const [oauthCancelError, setOauthCancelError] = useState<string | null>(null);
  const oauthCancelTask = useRef<Promise<void> | null>(null);
  const oauthCancelLoginId = useRef<string | null>(null);
  /** 重新授权默认沿用账号生效出口：留空输入框时由后端解析地址。 */
  const [oauthProxyUsesAccountExit, setOauthProxyUsesAccountExit] = useState(false);
  /** 后端确认的出口摘要；null 表示该账号当前没有生效出口。 */
  const [oauthProxyExitLabel, setOauthProxyExitLabel] = useState<string | null>(null);
  /** 已经套用默认出口的重新授权账号，避免用户关闭开关后被重新打开。 */
  const [oauthProxyDefaultAccountId, setOauthProxyDefaultAccountId] = useState<string | null>(null);
  const isMacOS = usePlatformRuntimeSupport("macos-only");
  // WebKit's user agent does not report the actual macOS version. Check the
  // same native capability as the window builder before resolving an exit.
  const [oauthProxySupported, setOauthProxySupported] = useState<boolean | null>(isMacOS ? null : true);
  const reauthProxyAccount = useMemo(
    () => accounts.find((entry) => entry.id === reauthTargetAccountId) ?? null,
    [accounts, reauthTargetAccountId],
  );
  /** 只有重新授权已有账号且平台支持时才默认沿用账号生效出口。 */
  const reauthProxyDefault = useMemo(
    () =>
      shouldDefaultReauthProxy({
        active: showAddModal && addTab === "oauth",
        browserProxySupported: oauthProxySupported,
        account: reauthProxyAccount,
      }),
    [showAddModal, addTab, oauthProxySupported, reauthProxyAccount],
  );
    const [oauthUrlCopied, setOauthUrlCopied] = useState(false);
    const [oauthPrepareError, setOauthPrepareError] = useState<string | null>(
      null,
    );
    const [oauthPortInUse, setOauthPortInUse] = useState<number | null>(null);
    const [oauthTimeoutInfo, setOauthTimeoutInfo] = useState<{
      loginId?: string;
      callbackUrl?: string;
      timeoutSeconds?: number;
    } | null>(null);
    const [oauthCallbackInput, setOauthCallbackInput] = useState("");
    const [oauthCallbackSubmitting, setOauthCallbackSubmitting] = useState(false);
    const [oauthCallbackError, setOauthCallbackError] = useState<string | null>(
      null,
    );
    const [deviceAuthInfo, setDeviceAuthInfo] = useState<{
      loginId: string;
      userCode: string;
      verificationUrl: string;
      pollIntervalSeconds: number;
    } | null>(null);
    const [deviceAuthStarting, setDeviceAuthStarting] = useState(false);
    const [deviceAuthError, setDeviceAuthError] = useState<string | null>(null);
    const [oauthMethod, setOauthMethod] = useState<"browser" | "device">(
      "browser",
    );
    const [deviceCodeCopied, setDeviceCodeCopied] = useState(false);
    const [oauthRetryAction, setOauthRetryAction] = useState<"exchange" | "restart" | null>(null);
    useEffect(() => {
      if (!isMacOS || oauthProxySupported !== null || !showAddModal || addTab !== "oauth"
        || oauthMethod !== "browser" || oauthPrepareError) return;
      let disposed = false;
      void codexService.supportsCodexOAuthBrowserProxy().then((supported) => {
        if (!disposed) setOauthProxySupported(supported);
      }).catch((error) => {
        if (disposed) return;
        // IPC failure is not an unsupported OS. Do not silently prepare a
        // direct reauthorization. The dialog can repeat this local check.
        console.warn("[Codex OAuth] Browser proxy support check failed", error);
        if (reauthTargetAccountId) setOauthPrepareError(t("codex.oauthProxy.connectFailed"));
      });
      return () => { disposed = true; };
    }, [isMacOS, oauthProxySupported, showAddModal, addTab, oauthMethod, oauthPrepareError, reauthTargetAccountId, t]);
    const [switching, setSwitching] = useState<string | null>(null);
    const [apiKeyInput, setApiKeyInput] = useState("");
    const [apiKeyInputVisible, setApiKeyInputVisible] = useState(false);
    const [apiBaseUrlInput, setApiBaseUrlInput] = useState("");
    const [apiModelCatalogInput, setApiModelCatalogInput] = useState("");
    const [apiModelContextWindowsInput, setApiModelContextWindowsInput] =
      useState<Record<string, string>>({});
    const [apiSyncModelCatalogToCodex, setApiSyncModelCatalogToCodex] =
      useState(false);
    const [apiModelCatalogFetching, setApiModelCatalogFetching] = useState(false);
    const [apiModelCatalogError, setApiModelCatalogError] = useState<
      string | null
    >(null);
    const [apiProviderPresetId, setApiProviderPresetId] = useState(
      CODEX_API_PROVIDER_CUSTOM_ID,
    );
    const [managedProviders, setManagedProviders] = useState<
      CodexModelProvider[]
    >([]);
    const [managedProvidersLoading, setManagedProvidersLoading] = useState(false);
    const [apiKeyUsageMap, setApiKeyUsageMap] = useState<
      Record<string, CodexApiKeyUsageState>
    >(() => readCodexApiKeyUsageCache());
    const apiKeyUsageInFlightRef = useRef<Set<string>>(new Set());
    const deepSeekUsageRetryIdsRef = useRef<Set<string>>(new Set());
    const [managedProviderId, setManagedProviderId] = useState<string>("");
    const [managedProviderApiKeyId, setManagedProviderApiKeyId] =
      useState<string>("");
    const [newManagedProviderNameInput, setNewManagedProviderNameInput] =
      useState("");
    const [editingApiKeyNameId, setEditingApiKeyNameId] = useState<string | null>(
      null,
    );
    const [editingApiKeyNameValue, setEditingApiKeyNameValue] = useState("");
    const [savingApiKeyNameId, setSavingApiKeyNameId] = useState<string | null>(
      null,
    );
    const [editingApiKeyCredentialsId, setEditingApiKeyCredentialsId] = useState<
      string | null
    >(null);
    const [quickSwitchAccountId, setQuickSwitchAccountId] = useState<
      string | null
    >(null);
    const [quickSwitchProviderId, setQuickSwitchProviderId] =
      useState<string>("");
    const [quickSwitchApiKeyId, setQuickSwitchApiKeyId] = useState<string>("");
    const [quickSwitchSubmitting, setQuickSwitchSubmitting] = useState(false);
    const [quickSwitchError, setQuickSwitchError] = useState<string | null>(null);
    const [oauthBindingTargetKind, setOauthBindingTargetKind] =
      useState<OAuthBindingTargetKind | null>(null);
    const [oauthBindingAccountId, setOauthBindingAccountId] = useState<
      string | null
    >(null);
    const [oauthBindingSelectedAccountId, setOauthBindingSelectedAccountId] =
      useState("");
    const [oauthBindingSaving, setOauthBindingSaving] = useState(false);
    const [oauthBindingAutoSwitch, setOauthBindingAutoSwitch] = useState(false);
    const [oauthBindingQuotaReserve, setOauthBindingQuotaReserve] =
      useState<CodexLocalAccessOAuthQuotaReserve | null>(null);
    const [
      oauthBindingQuotaReserveEditorOpen,
      setOauthBindingQuotaReserveEditorOpen,
    ] = useState(false);
    const [oauthBindingHourlyReserveDraft, setOauthBindingHourlyReserveDraft] =
      useState("");
    const [oauthBindingWeeklyReserveDraft, setOauthBindingWeeklyReserveDraft] =
      useState("");
    const [
      oauthBindingQuotaReserveFieldErrors,
      setOauthBindingQuotaReserveFieldErrors,
    ] = useState<OAuthBindingQuotaReserveFieldErrors>({});
    const oauthBindingHourlyReserveInputRef = useRef<HTMLInputElement | null>(
      null,
    );
    const oauthBindingWeeklyReserveInputRef = useRef<HTMLInputElement | null>(
      null,
    );
    const {
      message: oauthBindingError,
      scrollKey: oauthBindingErrorScrollKey,
      set: setOauthBindingError,
    } = useModalErrorState();
    const [visibleApiKeyAccountIds, setVisibleApiKeyAccountIds] = useState<
      Set<string>
    >(() => new Set());
    const [showCodeReviewQuota, setShowCodeReviewQuota] = useState<boolean>(
      isCodexCodeReviewQuotaVisibleByDefault,
    );
    const [showAdditionalQuota, setShowAdditionalQuota] = useState<boolean>(
      isCodexAdditionalQuotaVisibleByDefault,
    );
    const [customSortOrder, setCustomSortOrder] = useState<string[]>(
      readCodexCustomSortOrder,
    );
    const [showCustomSortModal, setShowCustomSortModal] = useState(false);
    const [draggedCustomSortAccountId, setDraggedCustomSortAccountId] = useState<
      string | null
    >(null);
    const [customSortDropTargetId, setCustomSortDropTargetId] = useState<
      string | null
    >(null);
    const showAddModalRef = useRef(showAddModal);
    const addTabRef = useRef(addTab);
    const addStatusRef = useRef(addStatus);
    const oauthActiveRef = useRef(false);
    const oauthLoginIdRef = useRef<string | null>(null);
    const oauthCompletingRef = useRef(false);
    const oauthEventSeqRef = useRef(0);
    const oauthAttemptSeqRef = useRef(0);
    const oauthAttemptTargetRef = useRef(reauthTargetAccountId);
    const currentReauthTargetRef = useRef(reauthTargetAccountId);
    currentReauthTargetRef.current = reauthTargetAccountId;
    const inlineRenameDiscardRef = useRef(false);
    // A relay key or manual input stays authoritative across provider reloads.
    const [manualApiKey, setManualApiKey] = useState(false);
    const apiProviderPresetExplicitlySelectedRef = useRef(false);
    const apiKeyFunPrefillModelCatalogRef = useRef<string[] | null>(null);
    const pendingApiKeyFunCodexPrefillRef =
      useRef<ApiKeyFunPrefillPayload | null>(null);
  
    const selectedApiProviderPreset = useMemo(
      () => findCodexApiProviderPresetById(apiProviderPresetId),
      [apiProviderPresetId],
    );
    const sponsorApiProviderTemplates = useMemo(
      () => normalizeSponsorApiProviderTemplates(sponsorModule?.sponsors),
      [sponsorModule?.sponsors],
    );
    const selectedSponsorApiProviderTemplate = useMemo(
      () =>
        sponsorApiProviderTemplates.find(
          (template) => template.id === apiProviderPresetId,
        ) ?? null,
      [apiProviderPresetId, sponsorApiProviderTemplates],
    );
    const defaultApiProviderPresetId = useMemo(
      () => getDefaultApiProviderPresetId(sponsorApiProviderTemplates),
      [sponsorApiProviderTemplates],
    );
    const selectedManagedProvider = useMemo(
      () =>
        managedProviders.find((item) => item.id === managedProviderId) ?? null,
      [managedProviderId, managedProviders],
    );
    const selectedManagedProviderApiKey = useMemo(
      () =>
        selectedManagedProvider?.apiKeys.find(
          (item) => item.id === managedProviderApiKeyId,
        ) ?? null,
      [managedProviderApiKeyId, selectedManagedProvider],
    );
    const selectedKeyCatalogIdentity = useRef({ add: "", edit: "" });
    useEffect(() => {
      const identity = `${managedProviderId}:${managedProviderApiKeyId}`;
      if (selectedKeyCatalogIdentity.current.add === identity) return;
      selectedKeyCatalogIdentity.current.add = identity;
      if (!selectedManagedProvider || !selectedManagedProviderApiKey) return;
      const effective = resolveCodexModelProviderForApiKey(selectedManagedProvider, selectedManagedProviderApiKey.apiKey);
      setApiModelCatalogInput((effective.modelCatalog ?? []).join("\n"));
      setApiModelContextWindowsInput(contextWindowDraftsFromRecord(effective.modelContextWindows, effective.modelCatalog ?? []));
    }, [managedProviderId, managedProviderApiKeyId, selectedManagedProvider, selectedManagedProviderApiKey]);
    const apiModelCatalogDraft = useMemo(
      () => parseApiModelCatalogText(apiModelCatalogInput),
      [apiModelCatalogInput],
    );
    const apiModelCatalogSyncAvailable = useMemo(
      () =>
        apiProviderPresetId !== OPENAI_OFFICIAL_PRESET_ID &&
        resolveCodexProviderCapabilityProfile({
          presetId: apiProviderPresetId,
          baseUrl: apiBaseUrlInput,
          wireApi:
            selectedManagedProvider?.wireApi ??
            selectedSponsorApiProviderTemplate?.wireApi ??
            null,
        }).wireApi === "responses",
      [
        apiBaseUrlInput,
        apiProviderPresetId,
        selectedManagedProvider?.wireApi,
        selectedSponsorApiProviderTemplate?.wireApi,
      ],
    );
    useEffect(() => {
      if (!apiModelCatalogSyncAvailable) {
        setApiSyncModelCatalogToCodex(false);
      }
    }, [apiModelCatalogSyncAvailable]);
    const quickSwitchAccount = useMemo(
      () =>
        quickSwitchAccountId
          ? (accounts.find((item) => item.id === quickSwitchAccountId) ?? null)
          : null,
      [accounts, quickSwitchAccountId],
    );
    const selectedQuickSwitchProvider = useMemo(
      () =>
        managedProviders.find((item) => item.id === quickSwitchProviderId) ??
        null,
      [managedProviders, quickSwitchProviderId],
    );
    const selectedQuickSwitchApiKey = useMemo(
      () =>
        selectedQuickSwitchProvider?.apiKeys.find(
          (item) => item.id === quickSwitchApiKeyId,
        ) ?? null,
      [quickSwitchApiKeyId, selectedQuickSwitchProvider],
    );
    const oauthAccounts = useMemo(
      () => accounts.filter((account) => !isCodexApiKeyAccount(account)),
      [accounts],
    );
    const oauthBindingEligibleAccounts = useMemo(
      () => oauthAccounts.filter(isCodexOAuthBindingEligibleAccount),
      [oauthAccounts],
    );
    const oauthBindingAccount = useMemo(
      () =>
        oauthBindingAccountId
          ? (accounts.find((item) => item.id === oauthBindingAccountId) ?? null)
          : null,
      [accounts, oauthBindingAccountId],
    );
    const selectedOAuthBindingAccount = useMemo(
      () =>
        oauthBindingEligibleAccounts.find(
          (item) => item.id === oauthBindingSelectedAccountId,
        ) ?? null,
      [oauthBindingEligibleAccounts, oauthBindingSelectedAccountId],
    );
    const boundLocalAccessOAuthAccount = useMemo(
      () =>
        localAccessCollection?.boundOauthAccountId
          ? (oauthAccounts.find(
              (item) => item.id === localAccessCollection.boundOauthAccountId,
            ) ?? null)
          : null,
      [localAccessCollection?.boundOauthAccountId, oauthAccounts],
    );
    const oauthBindingHasExistingBinding = useMemo(() => {
      if (oauthBindingTargetKind === "local_access") {
        return Boolean(localAccessCollection?.boundOauthAccountId);
      }
      if (oauthBindingTargetKind === "api_key_account") {
        return Boolean(oauthBindingAccount?.bound_oauth_account_id?.trim());
      }
      return false;
    }, [
      localAccessCollection?.boundOauthAccountId,
      oauthBindingAccount?.bound_oauth_account_id,
      oauthBindingTargetKind,
    ]);
    const oauthBindingTargetActive =
      oauthBindingTargetKind === "local_access" ||
      (oauthBindingTargetKind === "api_key_account" &&
        Boolean(oauthBindingAccount));
    const isLocalAccessOAuthBinding = oauthBindingTargetKind === "local_access";
    const cockpitApiPanelAccount = useMemo(
      () =>
        cockpitApiPanelAccountId
          ? (accounts.find((item) => item.id === cockpitApiPanelAccountId) ??
            null)
          : null,
      [accounts, cockpitApiPanelAccountId],
    );
    const apiKeyUsageDetailAccount = useMemo(
      () =>
        apiKeyUsageDetailAccountId
          ? (accounts.find((item) => item.id === apiKeyUsageDetailAccountId) ??
            null)
          : null,
      [accounts, apiKeyUsageDetailAccountId],
    );
  
    useEffect(() => {
      if (cockpitApiPanelAccountId && !cockpitApiPanelAccount) {
        setCockpitApiPanelAccountId(null);
      }
    }, [cockpitApiPanelAccount, cockpitApiPanelAccountId]);
  
    useEffect(() => {
      if (apiKeyUsageDetailAccountId && !apiKeyUsageDetailAccount) {
        setApiKeyUsageDetailAccountId(null);
      }
    }, [apiKeyUsageDetailAccount, apiKeyUsageDetailAccountId]);
  
    useEffect(() => {
      if (
        oauthBindingTargetKind === "api_key_account" &&
        oauthBindingAccountId &&
        !oauthBindingAccount
      ) {
        setOauthBindingTargetKind(null);
        setOauthBindingAccountId(null);
        setOauthBindingSelectedAccountId("");
        setOauthBindingAutoSwitch(false);
        setOauthBindingError(null);
      }
      if (oauthBindingTargetKind === "local_access" && !localAccessCollection) {
        setOauthBindingTargetKind(null);
        setOauthBindingAccountId(null);
        setOauthBindingSelectedAccountId("");
        setOauthBindingAutoSwitch(false);
        setOauthBindingError(null);
      }
    }, [
      localAccessCollection,
      oauthBindingAccount,
      oauthBindingAccountId,
      oauthBindingTargetKind,
      setOauthBindingError,
    ]);
  
    const oauthLog = useCallback((...args: unknown[]) => {
      console.info("[CodexOAuth]", ...args);
    }, []);
  
    const reloadManagedProviders = useCallback(async () => {
      setManagedProvidersLoading(true);
      try {
        setManagedProviders(await listCodexModelProviders());
        setManagedProvidersLoading(false);
        const items = await mergeCodexModelProviderApiKeysFromAccounts(accounts);
        setManagedProviders(items);
      } catch (err) {
        console.error("[CodexModelProviders] 加载失败", err);
      } finally {
        setManagedProvidersLoading(false);
      }
    }, [accounts]);
  
    const buildApiProviderPayload = useCallback(
      (
        apiBaseUrl: string,
        providerPresetId: string,
        providerId: string,
        customProviderName: string,
        managedProviderApiKeyName?: string | null,
        managedProviderApiKey?: string | null,
      ): {
        apiProviderMode: CodexApiProviderMode;
        apiProviderId?: string;
        apiProviderName?: string;
        apiModelCatalog?: string[];
        apiWireApi?: "responses" | "chat_completions" | "anthropic";
        apiSupportsWebsockets?: boolean;
        apiResponsesTools?: CodexAccount["api_responses_tools"];
        apiSupportsVision?: boolean;
        apiModelVisionSupport?: Record<string, boolean>;
        apiModelAudioSupport?: Record<string, boolean>;
        apiVisionRoutingModel?: string;
        accountName?: string;
        sponsorTemplate?: SponsorApiProviderTemplate;
      } => {
        const normalizedBaseUrl = normalizeHttpBaseUrl(apiBaseUrl);
        const trimmedName = customProviderName.trim();
        if (!normalizedBaseUrl) {
          return { apiProviderMode: "openai_builtin" };
        }
        if (isCockpitApiProviderBaseUrl(normalizedBaseUrl)) {
          return {
            apiProviderMode: "custom",
            apiProviderId: COCKPIT_API_PROVIDER_ID,
            apiProviderName: COCKPIT_API_PROVIDER_NAME,
          };
        }
        const selectedPreset = findCodexApiProviderPresetById(providerPresetId);
        const selectedPresetBaseUrlMatches = Boolean(
          selectedPreset?.baseUrls.some((baseUrl) =>
            isSameHttpBaseUrl(baseUrl, normalizedBaseUrl),
          ),
        );
        if (
          providerPresetId === OPENAI_OFFICIAL_PRESET_ID &&
          selectedPresetBaseUrlMatches
        ) {
          return { apiProviderMode: "openai_builtin" };
        }
  
        const sponsorTemplate = sponsorApiProviderTemplates.find(
          (template) => template.id === providerPresetId,
        );
        if (sponsorTemplate) {
          const name = trimmedName || sponsorTemplate.name;
          return {
            apiProviderMode: "custom",
            apiProviderId: sponsorTemplate.id,
            apiProviderName: name,
            apiModelCatalog: sponsorTemplate.modelCatalog,
            apiWireApi: sponsorTemplate.wireApi ?? undefined,
            apiSupportsVision: sponsorTemplate.supportsVision,
            accountName: name,
            sponsorTemplate,
          };
        }
  
        const managedProvider = findCodexModelProviderById(
          managedProviders,
          providerId,
        );
        if (
          managedProvider &&
          isSameHttpBaseUrl(managedProvider.baseUrl, normalizedBaseUrl)
        ) {
          const effective = resolveCodexModelProviderForApiKey(managedProvider, managedProviderApiKey);
          return {
            apiProviderMode: "custom",
            apiProviderId: managedProvider.id,
            apiProviderName: managedProvider.name,
            apiModelCatalog: effective.modelCatalog,
            apiWireApi: managedProvider.wireApi ?? undefined,
            apiSupportsWebsockets: managedProvider.supportsWebsockets,
            apiResponsesTools: effective.responsesTools,
            apiSupportsVision: effective.supportsVision,
            apiModelVisionSupport: modelInputStates(effective.modelCapabilities, "supportsVision"),
            apiModelAudioSupport: (effective.wireApi ?? "responses") === "responses"
              ? modelInputStates(effective.modelCapabilities, "supportsAudio") : {},
            apiVisionRoutingModel: effective.visionRoutingModel,
            accountName: resolveCodexModelProviderAccountName(
              managedProvider.name,
              managedProviderApiKeyName,
            ),
          };
        }
  
        const preset = selectedPreset;
        // 官方预设的身份必须和官方端点绑定：DeepSeek 预设遇上第三方 Base URL 时
        // 不能落成 provider id = deepseek，否则后端会把地址强制改写回官方域名。
        const presetRequiresEndpointMatch =
          preset?.id === DEEPSEEK_API_PROVIDER_ID ||
          preset?.id === OPENAI_OFFICIAL_PRESET_ID;
        if (
          preset &&
          providerPresetId !== CODEX_API_PROVIDER_CUSTOM_ID &&
          (selectedPresetBaseUrlMatches || !presetRequiresEndpointMatch)
        ) {
          const name = trimmedName || preset.name;
          return {
            apiProviderMode: "custom",
            apiProviderId: preset.id,
            apiProviderName: name,
            apiModelCatalog: preset.modelCatalog,
            apiWireApi: resolveCodexProviderCapabilityProfile({
              presetId: preset.id,
              baseUrl: normalizedBaseUrl,
              wireApi: null,
            }).wireApi,
            apiModelVisionSupport: codexApiProviderPresetVisionSupport(preset),
            accountName: name,
          };
        }
  
        const isApiKeyFunProvider = isApiKeyFunProviderBaseUrl(normalizedBaseUrl);
        const apiKeyFunModelCatalog = isApiKeyFunProvider
          ? (apiKeyFunPrefillModelCatalogRef.current ?? undefined)
          : undefined;
        const customProviderDisplayName =
          trimmedName || (isApiKeyFunProvider ? "APIKEY.FUN" : undefined);
        return {
          apiProviderMode: "custom",
          apiProviderName: customProviderDisplayName,
          apiModelCatalog: apiKeyFunModelCatalog,
          apiWireApi: isApiKeyFunProvider ? "responses" : undefined,
          accountName: customProviderDisplayName,
        };
      },
      [managedProviders, sponsorApiProviderTemplates],
    );
  
    const resolveManagedProviderIdForAccount = useCallback(
      (account: CodexAccount | null | undefined): string | null => {
        if (!account || !isCodexApiKeyAccount(account)) return null;
        return findCodexModelProviderForAccount(managedProviders, account)?.id ?? null;
      },
      [managedProviders],
    );
  
    useEffect(() => {
      showAddModalRef.current = showAddModal;
      addTabRef.current = addTab;
      addStatusRef.current = addStatus;
    }, [showAddModal, addTab, addStatus]);
  
    useEffect(() => {
      fetchAccounts();
      fetchCurrentAccount();
    }, [fetchAccounts, fetchCurrentAccount]);
  
    useEffect(() => {
      const accountIds = new Set(accounts.map((account) => account.id));
      setVisibleApiKeyAccountIds((prev) => {
        let changed = false;
        const next = new Set<string>();
        prev.forEach((accountId) => {
          if (accountIds.has(accountId)) {
            next.add(accountId);
          } else {
            changed = true;
          }
        });
        return changed ? next : prev;
      });
    }, [accounts]);
  
    useEffect(() => {
      return subscribeUserMemory(() => {
        setCustomSortOrder((prev) =>
          mergeIdListsPreferExisting(readCodexCustomSortOrder(), prev),
        );
      });
    }, []);

    useEffect(() => {
      const restoreSortMode = () => {
        setSortBy(readCodexCustomSortActive()
          ? "custom" : sortBy === "custom" ? "created_at" : sortBy);
      };
      window.addEventListener(CODEX_CUSTOM_SORT_RESTORED_EVENT, restoreSortMode);
      return () => window.removeEventListener(CODEX_CUSTOM_SORT_RESTORED_EVENT, restoreSortMode);
    }, [setSortBy, sortBy]);
  
    useEffect(() => {
      if (accounts.length === 0) {
        return;
      }
      const accountIds = accounts.map((account) => account.id);
      setCustomSortOrder((prev) => {
        const next = [...prev];
        const seen = new Set(next);
        for (const accountId of accountIds) {
          if (!seen.has(accountId)) {
            next.push(accountId);
            seen.add(accountId);
          }
        }
        const unchanged =
          next.length === prev.length &&
          next.every((accountId, index) => accountId === prev[index]);
        return unchanged ? prev : next;
      });
    }, [accounts]);
  
    useEffect(() => {
      void reloadManagedProviders();
    }, [reloadManagedProviders]);
  
    useEffect(() => {
      void fetchSponsorState();
    }, [fetchSponsorState]);
  
    useEffect(() => {
      if (!showAddModal) {
        apiProviderPresetExplicitlySelectedRef.current = false;
        setManualApiKey(false);
        if (!pendingApiKeyFunCodexPrefillRef.current) {
          apiKeyFunPrefillModelCatalogRef.current = null;
        }
        const defaultProvider = resolveApiProviderPresetDefaults(
          defaultApiProviderPresetId,
          sponsorApiProviderTemplates,
        );
        setApiKeyInput("");
        setApiKeyInputVisible(false);
        setApiBaseUrlInput(defaultProvider.baseUrl);
        setApiProviderPresetId(defaultApiProviderPresetId);
        setManagedProviderId("");
        setManagedProviderApiKeyId("");
        setNewManagedProviderNameInput(defaultProvider.providerName);
        const defaultModels =
          sponsorApiProviderTemplates.find(
            (template) => template.id === defaultApiProviderPresetId,
          )?.modelCatalog ??
          findCodexApiProviderPresetById(defaultApiProviderPresetId)
            ?.modelCatalog ??
          [];
        setApiModelCatalogInput(defaultModels.join("\n"));
        setApiModelContextWindowsInput({});
        setApiSyncModelCatalogToCodex(false);
        setApiModelCatalogFetching(false);
        setApiModelCatalogError(null);
      }
    }, [defaultApiProviderPresetId, showAddModal, sponsorApiProviderTemplates]);
  
    useEffect(() => {
      if (showAddModal && addTab === "apikey") {
        setApiKeyInputVisible(false);
      }
    }, [addTab, showAddModal]);
  
    useEffect(() => {
      if (!showAddModal || addTab !== "apikey") {
        return;
      }
      if (sponsorApiProviderTemplates.length === 0) {
        return;
      }
      if (apiProviderPresetExplicitlySelectedRef.current) {
        return;
      }
      const shouldUseDefaultProvider =
        apiProviderPresetId === DEFAULT_CODEX_API_PROVIDER_ID ||
        !apiProviderPresetId.trim();
      const nextProviderPresetId = shouldUseDefaultProvider
        ? defaultApiProviderPresetId
        : apiProviderPresetId;
      const shouldSyncSponsorDefaults =
        shouldUseDefaultProvider ||
        (sponsorApiProviderTemplates.some(
          (template) => template.id === nextProviderPresetId,
        ) &&
          normalizeHttpBaseUrl(apiBaseUrlInput) ===
            normalizeHttpBaseUrl(DEFAULT_CODEX_API_BASE_URL));
      if (apiProviderPresetId !== nextProviderPresetId) {
        setApiProviderPresetId(nextProviderPresetId);
      }
      if (shouldSyncSponsorDefaults) {
        const defaultProvider = resolveApiProviderPresetDefaults(
          nextProviderPresetId,
          sponsorApiProviderTemplates,
        );
        setApiBaseUrlInput(defaultProvider.baseUrl);
        setNewManagedProviderNameInput(defaultProvider.providerName);
        const defaultModels =
          sponsorApiProviderTemplates.find(
            (template) => template.id === nextProviderPresetId,
          )?.modelCatalog ??
          findCodexApiProviderPresetById(nextProviderPresetId)?.modelCatalog ??
          [];
        setApiModelCatalogInput(defaultModels.join("\n"));
      }
    }, [
      addTab,
      apiBaseUrlInput,
      apiProviderPresetId,
      defaultApiProviderPresetId,
      showAddModal,
      sponsorApiProviderTemplates,
    ]);
  
    useEffect(() => {
      if (apiProviderPresetId === OPENAI_OFFICIAL_PRESET_ID) {
        setManagedProviderId("");
        setManagedProviderApiKeyId("");
        return;
      }
  
      // Prefer the explicitly selected provider when its base URL still matches;
      // otherwise auto-link by Base URL so multi-key pickers appear after preset/URL selection.
      const matchedById = managedProviderId
        ? findCodexModelProviderById(managedProviders, managedProviderId)
        : null;
      const matchedByUrl = apiBaseUrlInput.trim()
        ? findCodexModelProviderByBaseUrl(managedProviders, apiBaseUrlInput)
        : null;
      const matched =
        matchedById && isSameHttpBaseUrl(matchedById.baseUrl, apiBaseUrlInput)
          ? matchedById
          : matchedByUrl;
  
      setManagedProviderId(matched?.id ?? "");
      setManagedProviderApiKeyId((prev) =>
        resolveCodexAutofillKeyId(matched?.apiKeys ?? [], prev, manualApiKey),
      );
    }, [
      apiBaseUrlInput,
      apiProviderPresetId,
      managedProviderId,
      managedProviders,
      manualApiKey,
    ]);
  
    useEffect(() => {
      if (manualApiKey || !selectedManagedProviderApiKey) return;
      setApiKeyInput(selectedManagedProviderApiKey.apiKey);
      setApiKeyInputVisible(false);
    }, [manualApiKey, selectedManagedProviderApiKey]);
  
    useEffect(() => {
      if (!quickSwitchAccountId) return;
      if (accounts.some((item) => item.id === quickSwitchAccountId)) return;
      setQuickSwitchAccountId(null);
      setQuickSwitchProviderId("");
      setQuickSwitchApiKeyId("");
      setQuickSwitchError(null);
    }, [accounts, quickSwitchAccountId]);
  
    useEffect(() => {
      if (!selectedQuickSwitchProvider) {
        setQuickSwitchApiKeyId("");
        return;
      }
      setQuickSwitchApiKeyId((prev) => {
        if (
          selectedQuickSwitchProvider.apiKeys.some((item) => item.id === prev)
        ) {
          return prev;
        }
        return selectedQuickSwitchProvider.apiKeys[0]?.id ?? "";
      });
    }, [selectedQuickSwitchProvider]);
  
    useEffect(() => {
      const syncCodeReviewVisibility = () => {
        setShowCodeReviewQuota(isCodexCodeReviewQuotaVisibleByDefault());
      };
      const syncAdditionalQuotaVisibility = () => {
        setShowAdditionalQuota(isCodexAdditionalQuotaVisibleByDefault());
      };
  
      window.addEventListener(
        CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT,
        syncCodeReviewVisibility as EventListener,
      );
      window.addEventListener(
        CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT,
        syncAdditionalQuotaVisibility as EventListener,
      );
      return () => {
        window.removeEventListener(
          CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT,
          syncCodeReviewVisibility as EventListener,
        );
        window.removeEventListener(
          CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT,
          syncAdditionalQuotaVisibility as EventListener,
        );
      };
    }, []);
  
    // Hook provides setAddStatus/setAddMessage but we need refs to page's versions
    const { setAddStatus, setAddMessage, resetAddModalState, setShowAddModal } =
      page;
  
    const handlePendingOAuthEmailInputChange = useCallback(
      (value: string) => {
        setPendingOAuthEmailInput(value);
        setPendingOAuthFieldErrors((prev) => ({
          ...prev,
          email: undefined,
        }));
        setAccountNoteError(null);
        setAddStatus("idle");
        setAddMessage("");
      },
      [setAccountNoteError, setAddMessage, setAddStatus],
    );
  
    const buildPendingOAuthNoteUpdate = useCallback(() => {
      setPendingOAuthFieldErrors({});
      setAccountNoteFieldErrors({});
      setAccountNoteError(null);
      const form = pendingOAuthNoteFormRef.current;
      const rawTwoFactorSecret = form.twoFactorSecret.trim();
      const parsedTwoFactorSecret = rawTwoFactorSecret
        ? parseMfaCredentialInput(rawTwoFactorSecret)
        : null;
      if (rawTwoFactorSecret && !parsedTwoFactorSecret) {
        const error = t("codex.accountNote.twoFactorSecretInvalid");
        setPendingOAuthFieldErrors({ twoFactorSecret: error });
        openPendingOAuthNoteModal();
        setAccountNoteFieldErrors({ twoFactorSecret: error });
        return null;
      }
  
      return {
        note: form.note,
        twoFactorSecret: parsedTwoFactorSecret?.secret ?? rawTwoFactorSecret,
        accountPassword: form.accountPassword,
        phoneNumber: form.phoneNumber,
        mailUrl: form.mailUrl,
      };
    }, [openPendingOAuthNoteModal, setAccountNoteError, setAccountNoteFieldErrors, setPendingOAuthFieldErrors, t]);
  
    const handleSavePendingOAuthAccount = useCallback(async () => {
      if (savingPendingOAuthAccount) return;
      const email = pendingOAuthEmailInput.trim();
      setPendingOAuthFieldErrors({});
      setOauthPrepareError(null);
      setAddStatus("idle");
      setAddMessage("");
  
      if (!email) {
        setPendingOAuthFieldErrors({
          email: t("codex.pendingAuth.emailRequired", "请输入账号邮箱"),
        });
        return;
      }
  
      const noteUpdate = buildPendingOAuthNoteUpdate();
      if (!noteUpdate) return;
  
      setSavingPendingOAuthAccount(true);
      setAddStatus("loading");
      setAddMessage(t("codex.pendingAuth.saving", "正在保存待授权账号..."));
      try {
        const account = await codexService.createPendingCodexOAuthAccount(
          email,
          noteUpdate,
        );
        if (noteUpdate.twoFactorSecret.trim()) {
          void upsertSavedMfaRecord({
            secret: noteUpdate.twoFactorSecret,
            accountName: email,
            remark: noteUpdate.note,
          }).then(setSavedMfaRecords);
        }
        applyAccountSnapshot(account);
        await assignCodexAccountsToTargetGroup([account]);
        await emitAccountsChanged({
          platformId: "codex",
          accountId: account.id,
          reason: "pending_oauth",
        });
        setAddStatus("success");
        setAddMessage(t("codex.pendingAuth.saved", "待授权账号已保存"));
        setReauthTargetAccount(account);
        const savedAttempt = oauthAttemptSeqRef.current;
        window.setTimeout(() => {
          if (savedAttempt !== oauthAttemptSeqRef.current || addStatusRef.current !== "success") return;
          setShowAddModal(false);
          resetAddModalState();
        }, 900);
      } catch (error) {
        setAddStatus("error");
        setAddMessage(
          t("codex.pendingAuth.saveFailed", {
            defaultValue: "保存待授权账号失败：{{error}}",
            error: String(error).replace(/^Error:\s*/, ""),
          }),
        );
      } finally {
        setSavingPendingOAuthAccount(false);
      }
    }, [
      buildPendingOAuthNoteUpdate,
      assignCodexAccountsToTargetGroup,
      applyAccountSnapshot,
      pendingOAuthEmailInput,
      resetAddModalState,
      savingPendingOAuthAccount,
      setAddMessage,
      setAddStatus,
      setShowAddModal,
      t,
    ]);
  
    const describeOauthProxyError = useCallback((error: unknown) => {
      const raw = String(error).replace(/^Error:\s*/, "");
      if (raw === "CODEX_OAUTH_WINDOW_OPEN_FAILED") return t("common.shared.authorizationBrowser.launchFailed");
      if (!oauthProxyEnabled) return raw;
      if (raw.includes("PROXY_ENGINE_MISSING")) return t("codex.proxy.engineMissing");
      if (raw.includes("PROXY_OAUTH_BROWSER_UNSUPPORTED")) return t("codex.oauthProxy.macUnavailable");
      if (raw.includes("CODEX_OAUTH_START_BUSY") || raw.includes("PROXY_OAUTH_SESSION_ACTIVE")) return t("codex.oauthProxy.busy");
      if (raw.startsWith("PROXY_")) return t("codex.oauthProxy.connectFailed");
      return raw;
    }, [oauthProxyEnabled, t]);

    const handleOauthPrepareError = useCallback(
      (e: unknown) => {
        console.error("[CodexOAuth] 准备授权链接失败", { error: String(e) });
        oauthActiveRef.current = false;
        setOauthTimeoutInfo(null);
        setOauthCallbackSubmitting(false);
        setOauthCallbackError(null);
        setOauthRetryAction(null);
        setDeviceAuthInfo(null);
        setDeviceAuthError(null);
        setOauthMethod("browser");
        setDeviceCodeCopied(false);
        setOauthPortInUse(null);
        if (oauthProxyEnabled) setOauthProxyReady(false);
        if (oauthProxyEnabled && /PROXY_INVALID_URL|PROXY_UNSUPPORTED_PROTOCOL/.test(String(e))) {
          setOauthProxyFieldError(t("codex.oauthProxy.invalid"));
          return;
        }
        const match = String(e).match(/CODEX_OAUTH_PORT_IN_USE:(\d+)/);
        if (match) {
          const port = Number(match[1]);
          setOauthPortInUse(Number.isNaN(port) ? null : port);
          setOauthPrepareError(t("codex.oauth.portInUse", { port: match[1] }));
          return;
        }
        const windowsError = parseWindowsOperationError(e);
        if (windowsError?.code === "port_denied") {
          setOauthPrepareError([
            t("common.windowsOperation.portDeniedDescription"),
            !oauthProxyEnabled && t("common.shared.oauth.deviceAuthFootnote"),
            windowsError.originalReason,
          ].filter(Boolean).join(" "));
          return;
        }
        setOauthPrepareError(
          t("common.shared.oauth.failed", "授权失败") + ": " + describeOauthProxyError(e),
        );
      },
      [t, oauthProxyEnabled, describeOauthProxyError],
    );
  
    const resolveCompletedOauthAccount = useCallback(async (loginId: string) => {
      const targetAccountId = oauthAttemptTargetRef.current;
      if (targetAccountId !== currentReauthTargetRef.current) return null;
      const completed = oauthCompletedAccountRef.current;
      if (completed?.loginId === loginId) return completed.account;
      const account = await codexService.completeCodexOAuthLogin(
        loginId,
        targetAccountId || null,
      );
      if (oauthLoginIdRef.current !== loginId || targetAccountId !== currentReauthTargetRef.current
        || !showAddModalRef.current || addTabRef.current !== "oauth") {
        return null;
      }
      oauthCompletedAccountRef.current = { loginId, account };
      return account;
    }, []);

    const completeOauthSuccess = useCallback(
      async (account?: CodexAccount | null) => {
        if (!account) return;
        const loginId = oauthLoginIdRef.current;
        const isCurrentSession = () => oauthLoginIdRef.current === loginId
          && currentReauthTargetRef.current === reauthTargetAccountId
          && showAddModalRef.current && addTabRef.current === "oauth";
        if (!isCurrentSession()) return;
        if (account) {
          const note = buildPendingOAuthNoteUpdate();
          if (!note) {
            setAddStatus("error");
            setAddMessage(t("codex.accountNote.twoFactorSecretInvalid"));
            setOauthRetryAction("exchange");
            return;
          }
          // An empty draft must not clear details already stored on a reauthorized
          // or deduplicated account. Only fields entered for this login are applied.
          const update: CodexAccountNoteUpdate = Object.fromEntries(
            Object.entries(note).filter(([, value]) => value.trim().length > 0),
          );
          if (Object.keys(update).length > 0) {
            try {
              account = await codexService.updateCodexAccountNote(account.id, update);
              if (!isCurrentSession()) return;
              const completed = oauthCompletedAccountRef.current;
              if (completed?.account.id === account.id) completed.account = account;
            } catch (error) {
              if (!isCurrentSession()) return;
              applyAccountSnapshot(account);
              setAddStatus("error");
              setAddMessage(t("codex.accountNote.saveFailed", {
                error: String(error).replace(/^Error:\s*/, ""),
              }));
              setOauthRetryAction("exchange");
              return;
            }
          }
        }
        if (!oauthProxyEnabled) rememberNewAccount(account.id);
        oauthLog("授权完成并保存成功", { loginId: oauthLoginIdRef.current });
        if (account) {
          // OAuth 回调已经返回后端刚保存的账号快照，先立即合并到 UI，
          // 覆盖旧的 localStorage/store 状态，再执行后台回读和额度刷新。
          applyAccountSnapshot(account);
        }
        if (!useCodexAccountStore.getState().loading) void fetchAccounts();
        void fetchCurrentAccount();
        // API Service 的 OAuth 绑定信息也依赖账号授权状态，重新授权后后台回读，
        // 避免卡片继续展示重新授权前的运行态快照。
        void reloadLocalAccessState();
        // 绑定流程发起的重新授权需要在新凭据落盘后自动恢复原操作，
        // 保证 API Service 与 API Key 绑定 OAuth 使用同一套授权状态机。
        if (reauthRetryOAuthBinding && account?.id) {
          try {
            if (reauthRetryOAuthBinding.targetKind === "local_access") {
              await codexLocalAccessService.updateCodexLocalAccessBoundOAuthAccount(
                account.id,
                reauthRetryOAuthBinding.quotaReserve ?? null,
              );
              await reloadLocalAccessState();
            } else if (reauthRetryOAuthBinding.targetAccountId) {
              await updateApiKeyBoundOAuthAccount(
                reauthRetryOAuthBinding.targetAccountId,
                account.id,
              );
            } else {
              throw new Error(
                t("codex.api.oauthBinding.saveFailed", {
                  defaultValue: "OAuth 绑定失败：绑定目标账号缺失",
                  error: t(
                    "codex.api.oauthBinding.validationRequired",
                    "请选择 OAuth 账号",
                  ),
                }),
              );
            }
          } catch (error) {
            setAddStatus("error");
            setAddMessage(
              t("codex.api.oauthBinding.saveFailed", {
                defaultValue: "OAuth 绑定失败：{{error}}",
                error: String(error).replace(/^Error:\s*/, ""),
              }),
            );
            return;
          }
        }
        if (!reauthTargetAccountId) {
          await assignCodexAccountsToTargetGroup([account]);
        }
        await emitAccountsChanged({
          platformId: "codex",
          reason: "oauth",
        });
        const clearCompletedLogin = () => {
          oauthActiveRef.current = false;
          oauthCompletingRef.current = false;
          oauthLoginIdRef.current = null;
          oauthCompletedAccountRef.current = null;
        };
        if (!reauthTargetAccountId && account?.id) {
          try {
            await syncImportedAccountsToApiService([account.id]);
          } catch (error) {
            setAddStatus("error");
            setAddMessage(
              t(
                "codex.importApiService.syncFailed",
                "账号已导入，但加入 API 服务失败：{{error}}",
              ).replace("{{error}}", String(error).replace(/^Error:\s*/, "")),
            );
            clearCompletedLogin();
            return;
          }
        }
        if (!isCurrentSession()) return;
        // Windows already dispatched the client. Only the launch dialog can
        // confirm its new process, so do not report a result or retry here.
        const deferToLaunchConfirmation = (error: unknown) => {
          if (!isCodexLaunchUnconfirmed(error instanceof Error ? error.message : error)) return false;
          clearCompletedLogin();
          setShowAddModal(false);
          resetAddModalState();
          return true;
        };
        if (reauthRetrySwitch && account?.id) {
          setAddStatus("loading");
          setAddMessage(
            t(
              "codex.switchAuth.switchingAfterReauth",
              "授权成功，正在继续切换账号...",
            ),
          );
          try {
            const { accountId, launchAfterSwitch, launchMode, modelRouting } = reauthRetrySwitch;
            // Only a direct OAuth switch can use the generation returned by
            // this login. A provider must prepare its own binding again.
            const direct = accountId === reauthTargetAccountId;
            if (direct && !Number.isFinite(account.token_generation)) {
              throw new Error(t("codex.switchAuth.reauthGenerationMissing"));
            }
            await useCodexAccountStore.getState().switchAccount(direct ? account.id : accountId, {
              ...(direct && { reauthTokenGeneration: account.token_generation }),
              reconcileAfterSwitch: true,
              launchAfterSwitch,
              launchMode,
              modelRouting,
            });
            if (launchAfterSwitch && launchMode === "cli" && isCurrentSession()) {
              await codexInstanceService.executeCodexInstanceLaunchCommand("__default__", undefined, undefined, { afterSwitch: true });
            }
          } catch (error) {
            if (!isCurrentSession() || deferToLaunchConfirmation(error)) return;
            setAddStatus("error");
            setAddMessage(
              t("codex.switchAuth.switchAfterReauthFailed", {
                defaultValue: "授权已更新，但继续切换失败：{{error}}",
                error: String(error).replace(/^Error:\s*/, ""),
              }),
            );
            return;
          }
        }
        let cliPrepared = false;
        if (reauthRetryInstance && account?.id) {
          setAddStatus("loading");
          setAddMessage(
            t(
              "codex.switchAuth.startingInstanceAfterReauth",
              "授权成功，正在重新启动实例...",
            ),
          );
          try {
            const { instanceId, pendingSwitch, expectedSwitchBinding } = reauthRetryInstance;
            const instance = await codexInstanceService.startInstance(instanceId,
              pendingSwitch || expectedSwitchBinding ? { pendingSwitch, expectedSwitchBinding } : undefined,
            );
            if (!isCurrentSession()) return;
            if (shouldDispatchSwitchedCli(instance, reauthRetryInstance)) {
              await codexInstanceService.executeCodexInstanceLaunchCommand(instanceId, undefined, undefined, { afterSwitch: true });
            } else if (!pendingSwitch && instance.launchMode === "cli") {
              // 普通实例启动只准备命令，交还多开页让用户选择终端或复制命令。
              cliPrepared = true;
              window.dispatchEvent(
                new CustomEvent("codex:instance-launch-transferred", { detail: { instance } }),
              );
            }
          } catch (error) {
            if (!isCurrentSession() || deferToLaunchConfirmation(error)) return;
            setAddStatus("error");
            setAddMessage(
              t("codex.switchAuth.startInstanceAfterReauthFailed", {
                defaultValue: "授权已更新，但实例启动失败：{{error}}",
                error: String(error).replace(/^Error:\s*/, ""),
              }),
            );
            return;
          }
        }
        if (!isCurrentSession()) return;
        if (!reauthTargetAccountId) guideAdded("codex", account);
        else if (!cliPrepared && (reauthRetrySwitch || reauthRetryInstance)) guideUsed("codex", reauthTargetAccountId);
        setAddStatus("success");
        setAddMessage(
          cliPrepared ? t("instances.messages.launchPrepared")
            : reauthRetrySwitch ? t("codex.switchAuth.reauthorizedAndSwitched", "重新授权并切换成功")
            : reauthRetryInstance ? t("codex.switchAuth.reauthorizedAndStartedInstance", "重新授权并启动实例成功")
            : t("common.shared.oauth.success", "授权成功"),
        );
        clearCompletedLogin();
        setOauthUrl("");
        setOauthUrlCopied(false);
        setOauthPrepareError(null);
        setOauthPortInUse(null);
        setOauthTimeoutInfo(null);
        setOauthCallbackInput("");
        setOauthCallbackSubmitting(false);
        setOauthCallbackError(null);
        setOauthRetryAction(null);
        setDeviceAuthInfo(null);
        setDeviceAuthError(null);
        setOauthMethod("browser");
        setDeviceCodeCopied(false);
        const completedAttempt = oauthAttemptSeqRef.current;
        setTimeout(() => {
          if (completedAttempt !== oauthAttemptSeqRef.current || addStatusRef.current !== "success") return;
          setShowAddModal(false);
          resetAddModalState();
        }, 1200);
      },
      [
        assignCodexAccountsToTargetGroup,
        applyAccountSnapshot,
        buildPendingOAuthNoteUpdate,
        oauthMethod,
        oauthProxyEnabled,
        rememberNewAccount,
        fetchAccounts,
        fetchCurrentAccount,
        reloadLocalAccessState,
        reauthTargetAccountId,
        reauthRetrySwitch,
        reauthRetryInstance,
        reauthRetryOAuthBinding,
        syncImportedAccountsToApiService,
        updateApiKeyBoundOAuthAccount,
        t,
        oauthLog,
        setAddStatus,
        setAddMessage,
        setShowAddModal,
        resetAddModalState,
      ],
    );
  
    const completeOauthError = useCallback(
      (error: unknown, allowTokenExchangeRetry = false, manualCallback = false) => {
        const message = describeOauthProxyError(error);
        const restartPrefix = "CODEX_OAUTH_RESTART_REQUIRED: ";
        const restartRequired = message.startsWith(restartPrefix);
        const reason = restartRequired ? message.slice(restartPrefix.length) : message;
        if (manualCallback && !allowTokenExchangeRetry && !restartRequired) {
          setAddStatus("idle");
          setAddMessage("");
          setOauthCallbackError(message);
          setOauthRetryAction(null);
          return;
        }
        setOauthCallbackError(null);
        setAddStatus("error");
        setAddMessage(
          reason === "CODEX_OAUTH_WORKSPACE_MISMATCH"
            ? t("codex.oauth.reauthWorkspaceMismatch")
            : t("common.shared.oauth.failed", "授权失败") + ": " + reason,
        );
        setOauthRetryAction(restartRequired ? "restart" : allowTokenExchangeRetry ? "exchange" : null);
      },
      [t, setAddStatus, setAddMessage, describeOauthProxyError],
    );
  
    const isOauthTimeoutState = useMemo(
      () => !!oauthTimeoutInfo,
      [oauthTimeoutInfo],
    );
  
    useEffect(() => {
      let unlistenExtension: UnlistenFn | undefined;
      let unlistenTimeout: UnlistenFn | undefined;
      let unlistenDeviceError: UnlistenFn | undefined;
      let disposed = false;
  
      listen<{ loginId?: string }>(
        "codex-oauth-login-completed",
        async (event) => {
          ++oauthEventSeqRef.current;
          if (
            !showAddModalRef.current ||
            addTabRef.current !== "oauth" ||
            oauthAttemptTargetRef.current !== currentReauthTargetRef.current ||
            addStatusRef.current === "loading" ||
            oauthCompletingRef.current
          )
            return;
          const loginId = event.payload?.loginId;
          if (!loginId) return;
          if (oauthLoginIdRef.current !== loginId) return;
          ++oauthAttemptSeqRef.current;
          setAddStatus("loading");
          setAddMessage(t("codex.oauth.exchanging", "正在交换令牌..."));
          oauthCompletingRef.current = true;
          try {
            const account = await resolveCompletedOauthAccount(loginId);
            await completeOauthSuccess(account);
          } catch (e) {
            if (oauthLoginIdRef.current === loginId
              && oauthAttemptTargetRef.current === currentReauthTargetRef.current) {
              completeOauthError(e, true);
            }
          } finally {
            if (oauthLoginIdRef.current === loginId) oauthCompletingRef.current = false;
          }
        },
      ).then((fn) => {
        if (disposed) fn();
        else unlistenExtension = fn;
      });
  
      listen<{ loginId?: string; callbackUrl?: string; timeoutSeconds?: number }>(
        "codex-oauth-login-timeout",
        async (event) => {
          if (!showAddModalRef.current || addTabRef.current !== "oauth") return;
          const payload = event.payload ?? {};
          const loginId = payload.loginId;
          if (
            oauthLoginIdRef.current &&
            loginId &&
            oauthLoginIdRef.current !== loginId
          )
            return;
          oauthActiveRef.current = false;
          setOauthUrlCopied(false);
          setOauthPortInUse(null);
          setOauthTimeoutInfo(payload);
          setOauthPrepareError(null);
          setOauthCallbackSubmitting(false);
          setOauthCallbackError(null);
          setOauthRetryAction(null);
          setDeviceAuthInfo(null);
          setAddStatus("idle");
          setAddMessage("");
        },
      ).then((fn) => {
        if (disposed) fn();
        else unlistenTimeout = fn;
      });
  
      listen<{ loginId?: string; error?: string }>(
        "codex-device-auth-error",
        (event) => {
          if (
            event.payload?.loginId &&
            oauthLoginIdRef.current !== event.payload.loginId
          )
            return;
          oauthActiveRef.current = false;
          completeOauthError(event.payload?.error || t("common.shared.oauth.failed"));
          setDeviceAuthError(
            event.payload?.error || t("common.shared.oauth.failed", "授权失败"),
          );
          setDeviceAuthInfo(null);
        },
      ).then((fn) => {
        if (disposed) fn();
        else unlistenDeviceError = fn;
      });
  
      return () => {
        disposed = true;
        unlistenExtension?.();
        unlistenTimeout?.();
        unlistenDeviceError?.();
      };
    }, [
      completeOauthError,
      completeOauthSuccess,
      resolveCompletedOauthAccount,
      t,
      setAddStatus,
      setAddMessage,
    ]);
  
    // Keep the old session identity until cancellation succeeds, so a failure can
    // be retried without accidentally starting a second, differently routed login.
    const cancelOauthSession = useCallback((loginId: string, source: codexService.OAuthCancelSource): Promise<void> => {
      if (oauthCancelTask.current && oauthCancelLoginId.current === loginId) {
        return oauthCancelTask.current;
      }
      oauthCancelLoginId.current = loginId;
      setOauthCancelError(null);
      const task = codexService.cancelCodexOAuthLogin(loginId, source).then(() => {
        if (oauthCancelLoginId.current === loginId) oauthCancelLoginId.current = null;
        if (oauthLoginIdRef.current === loginId) oauthLoginIdRef.current = null;
        if (oauthCompletedAccountRef.current?.loginId === loginId) oauthCompletedAccountRef.current = null;
      });
      oauthCancelTask.current = task;
      void task.catch((error) => {
        // The dialog may have closed before the old session finished cancelling.
        if (oauthCancelLoginId.current === loginId) setOauthCancelError(String(error));
      }).finally(() => {
        if (oauthCancelTask.current === task) oauthCancelTask.current = null;
        setOauthSessionRevision((value) => value + 1);
      });
      return task;
    }, []);

    const discardOauthForProxyChoice = async () => {
      ++oauthAttemptSeqRef.current;
      const loginId = oauthCancelLoginId.current ?? oauthLoginIdRef.current;
      oauthActiveRef.current = false;
      setOauthUrl(null);
      setOauthPrepareError(null);
      setOauthTimeoutInfo(null);
      setOauthCallbackError(null);
      setDeviceAuthInfo(null);
      setDeviceAuthError(null);
      setDeviceAuthStarting(false);
      setOauthMethod("browser");
      // A start already in flight must finish its stale-session cleanup before a
      // replacement is allowed to start. Concurrent edits share cancellation.
      await Promise.all([
        loginId ? cancelOauthSession(loginId, "proxy_changed") : Promise.resolve(),
        oauthStartTask.current,
      ]);
    };

    const handleOauthProxyToggle = async (enabled: boolean) => {
      const sequence = ++oauthProxyChangeSequence.current;
      oauthProxyChanging.current = true;
      setOauthProxyReady(false);
      setOauthProxyFieldError(null);
      try {
        await discardOauthForProxyChoice();
        if (sequence !== oauthProxyChangeSequence.current || !showAddModalRef.current || addTabRef.current !== "oauth") return;
        setOauthProxyEnabled(enabled);
        if (enabled) setOauthMethod("browser");
        // 账号出口模式下允许留空输入框，由后端解析地址；重新打开开关时沿用已确认的出口。
        setOauthProxyUsesAccountExit(enabled && Boolean(oauthProxyExitLabel));
        if (!enabled) setOauthProxyInput("");
      } catch (error) {
        if (sequence === oauthProxyChangeSequence.current && showAddModalRef.current) {
          setOauthPrepareError(t("codex.oauthProxy.cancelFailed", { error: String(error) }));
        }
      } finally {
        if (sequence === oauthProxyChangeSequence.current) {
          oauthProxyChanging.current = false;
          setOauthSessionRevision((value) => value + 1);
        }
      }
    };

    const handleOauthProxyInputChange = (value: string) => {
      setOauthProxyInput(value);
      setOauthProxyFieldError(null);
      // 用户改成其他地址：不再沿用账号生效出口，出口说明改由本次输入决定。
      if (value.trim()) setOauthProxyUsesAccountExit(false);
      if (oauthProxyReady || oauthProxyChanging.current || oauthCancelLoginId.current) {
        const sequence = ++oauthProxyChangeSequence.current;
        oauthProxyChanging.current = true;
        setOauthProxyReady(false);
        void discardOauthForProxyChoice().catch((error) => {
          if (sequence === oauthProxyChangeSequence.current && showAddModalRef.current) {
            setOauthPrepareError(t("codex.oauthProxy.cancelFailed", { error: String(error) }));
          }
        }).finally(() => {
          if (sequence === oauthProxyChangeSequence.current) {
            oauthProxyChanging.current = false;
            setOauthSessionRevision((revision) => revision + 1);
          }
        });
      }
    };

    const handleOauthProxyStart = async () => {
      if (!oauthProxyInput.trim() && !oauthProxyUsesAccountExit) {
        setOauthProxyFieldError(t("codex.oauthProxy.required"));
        return;
      }
      setOauthProxyFieldError(null);
      setOauthPrepareError(null);
      if (oauthProxyChanging.current || oauthCancelLoginId.current) {
        const sequence = ++oauthProxyChangeSequence.current;
        oauthProxyChanging.current = true;
        try {
          await discardOauthForProxyChoice();
          if (sequence !== oauthProxyChangeSequence.current || !showAddModalRef.current || addTabRef.current !== "oauth") return;
        } catch (error) {
          if (sequence === oauthProxyChangeSequence.current && showAddModalRef.current) {
            setOauthPrepareError(t("codex.oauthProxy.cancelFailed", { error: String(error) }));
          }
          return;
        } finally {
          if (sequence === oauthProxyChangeSequence.current) {
            oauthProxyChanging.current = false;
            setOauthSessionRevision((value) => value + 1);
          }
        }
      }
      setOauthProxyReady(true);
    };

    const prepareOauthUrl = useCallback(() => {
      if (!showAddModalRef.current || addTabRef.current !== "oauth") return;
      if (reauthTargetAccountId && oauthProxySupported === null) return;
      if (oauthActiveRef.current || oauthProxyChanging.current || oauthStartTask.current || oauthCancelLoginId.current) return;
      const attemptSeq = ++oauthAttemptSeqRef.current;
      oauthAttemptTargetRef.current = reauthTargetAccountId;
      oauthActiveRef.current = true;
      setOauthPrepareError(null);
      setOauthPortInUse(null);
      setOauthTimeoutInfo(null);
      setOauthCallbackInput("");
      setOauthCallbackSubmitting(false);
      setOauthCallbackError(null);
      setOauthRetryAction(null);
  
      const proxyArgs = oauthStartProxyArgs({
        enabled: oauthProxyEnabled,
        input: oauthProxyInput,
        usesAccountExit: oauthProxyUsesAccountExit,
        reauthAccountId: reauthTargetAccountId,
      });
      const task = codexService
        .startCodexOAuthLogin(
          proxyArgs.proxyUrl ?? undefined,
          proxyArgs.reauthAccountId ?? undefined,
        )
        .then(async ({ loginId, authUrl, proxy }) => {
          if (attemptSeq !== oauthAttemptSeqRef.current) {
            if (loginId) {
              await cancelOauthSession(loginId, "stale_start");
            }
            oauthLog("忽略过期 OAuth start 响应", { loginId, attemptSeq });
            return;
          }
          // 自动模式以后端解析结果为准：显示本次登录使用的出口，或回到原有默认授权路径。
          const proxyOutcome = oauthProxyUseAfterStart({
            usesAccountExit: oauthProxyUsesAccountExit,
            input: oauthProxyInput,
            proxy,
          });
          if (proxyOutcome) {
            setOauthProxyEnabled(proxyOutcome.enabled);
            setOauthProxyUsesAccountExit(proxyOutcome.usesAccountExit);
            setOauthProxyExitLabel(proxyOutcome.label);
            if (proxyOutcome.input) setOauthProxyInput(proxyOutcome.input);
          }
          oauthLoginIdRef.current = loginId ?? null;
          if (
            typeof authUrl === "string" &&
            authUrl.length > 0 &&
            showAddModalRef.current &&
            addTabRef.current === "oauth"
          ) {
            setOauthUrl(authUrl);
          } else {
            oauthActiveRef.current = false;
          }
        }, (e) => {
          if (attemptSeq !== oauthAttemptSeqRef.current) {
            oauthLog("忽略过期 OAuth start 异常回调", {
              attemptSeq,
              error: String(e),
            });
            return;
          }
          handleOauthPrepareError(e);
        });
      oauthStartTask.current = task;
      void task.catch((error) => {
        if (showAddModalRef.current && addTabRef.current === "oauth") {
          setOauthPrepareError(t("codex.oauthProxy.cancelFailed", { error: String(error) }));
        }
      }).finally(() => {
        if (oauthStartTask.current === task) oauthStartTask.current = null;
        setOauthSessionRevision((value) => value + 1);
      });
    }, [
      handleOauthPrepareError,
      oauthLog,
      oauthProxySupported,
      oauthProxyEnabled,
      oauthProxyInput,
      oauthProxyUsesAccountExit,
      reauthTargetAccountId,
      cancelOauthSession,
      t,
    ]);
  
    useEffect(() => {
      if (!reauthProxyDefault || oauthAttemptTargetRef.current !== reauthTargetAccountId) return;
      if (oauthProxyDefaultAccountId === reauthTargetAccountId) return;
      // 已经发起过授权（例如账号列表晚到）时保持当前会话，不让界面显示并未生效的出口。
      if (oauthActiveRef.current) return;
      // 重新授权已有账号：默认沿用其生效出口，地址由后端解析后再回填。
      setOauthProxyDefaultAccountId(reauthTargetAccountId);
      setOauthProxyEnabled(true);
      setOauthProxyUsesAccountExit(true);
      setOauthProxyReady(true);
      setOauthProxyExitLabel(null);
      setOauthProxyFieldError(null);
      setOauthPrepareError(null);
    }, [
      reauthProxyDefault,
      reauthTargetAccountId,
      oauthProxyDefaultAccountId,
      oauthSessionRevision,
    ]);

    useEffect(() => {
      if (
        !showAddModal ||
        addTab !== "oauth" ||
        oauthAttemptTargetRef.current !== reauthTargetAccountId ||
        // Success clears the authorization URL before the dialog closes.
        // Do not start another login during that delay.
        addStatus === "success" ||
        oauthUrl ||
        oauthPrepareError ||
        oauthTimeoutInfo ||
        oauthMethod !== "browser" ||
        (oauthProxyEnabled && !oauthProxyReady) ||
        // 默认出口尚未套用前不要先发起一次直连会话。
        (reauthTargetAccountId && oauthProxySupported === null) ||
        (reauthProxyDefault && oauthProxyDefaultAccountId !== reauthTargetAccountId) ||
        deviceAuthInfo ||
        deviceAuthStarting ||
        deviceAuthError
      )
        return;
      prepareOauthUrl();
    }, [
      addStatus,
      showAddModal,
      addTab,
      oauthUrl,
      oauthPrepareError,
      oauthSessionRevision,
      oauthTimeoutInfo,
      oauthMethod,
      oauthProxyEnabled,
      oauthProxyReady,
      oauthProxySupported,
      reauthProxyDefault,
      oauthProxyDefaultAccountId,
      reauthTargetAccountId,
      deviceAuthInfo,
      deviceAuthStarting,
      deviceAuthError,
      prepareOauthUrl,
    ]);
  
    useEffect(() => {
      const oauthTabOpen = showAddModal && addTab === "oauth";
      // A new account can request this same tab while the previous browser
      // login is in the background. Cancel the previous target before starting another.
      if (oauthTabOpen && (oauthAttemptTargetRef.current === reauthTargetAccountId || addStatus === "success")) return;
      if (oauthAttemptTargetRef.current !== reauthTargetAccountId) {
        // Reset the previous route before the new target can resolve its own default.
        oauthAttemptTargetRef.current = reauthTargetAccountId;
        setOauthSessionRevision((value) => value + 1);
      }
      // Invalidate pending proxy edits even if the dialog is reopened before
      // their cancellation IPC completes.
      oauthProxyChangeSequence.current += 1;
      oauthProxyChanging.current = false;
      const loginId = oauthLoginIdRef.current ?? undefined;
      const hasOauthUiResidue =
        oauthProxyEnabled ||
        oauthProxyUsesAccountExit ||
        Boolean(oauthProxyExitLabel) ||
        Boolean(oauthProxyDefaultAccountId) ||
        oauthProxyInput.length > 0 ||
        Boolean(oauthUrl) ||
        Boolean(oauthTimeoutInfo) ||
        oauthCallbackInput.length > 0 ||
        oauthCallbackSubmitting ||
        Boolean(oauthCallbackError) ||
        Boolean(oauthPrepareError) ||
        Boolean(deviceAuthInfo) ||
        Boolean(deviceAuthError) ||
        oauthMethod !== "browser" ||
        oauthPortInUse !== null ||
        oauthUrlCopied;
      if (
        !loginId &&
        !oauthActiveRef.current &&
        !oauthCompletingRef.current &&
        !hasOauthUiResidue
      )
        return;
      oauthAttemptSeqRef.current += 1;
      if (loginId) {
        void cancelOauthSession(loginId, showAddModal ? "tab_changed" : "modal_closed").catch(() => {});
      }
      oauthActiveRef.current = false;
      oauthCompletingRef.current = false;
      oauthLoginIdRef.current = null;
      oauthCompletedAccountRef.current = null;
      if (oauthTabOpen) {
        setAddStatus("idle");
        setAddMessage("");
      }
      setOauthUrl("");
      setOauthUrlCopied(false);
      setOauthTimeoutInfo(null);
      setOauthCallbackInput("");
      setOauthCallbackSubmitting(false);
      setOauthCallbackError(null);
      setOauthRetryAction(null);
      setOauthPrepareError(null);
      setOauthPortInUse(null);
      setDeviceAuthStarting(false);
      setDeviceAuthInfo(null);
      setDeviceAuthError(null);
      setOauthMethod("browser");
      setDeviceCodeCopied(false);
      setOauthProxyEnabled(false);
      setOauthProxyReady(false);
      setOauthProxyInput("");
      setOauthProxyFieldError(null);
      setOauthProxyUsesAccountExit(false);
      setOauthProxyExitLabel(null);
      setOauthProxyDefaultAccountId(null);
    }, [
      showAddModal,
      addTab,
      addStatus,
      reauthTargetAccountId,
      setAddStatus,
      setAddMessage,
      oauthUrl,
      oauthTimeoutInfo,
      oauthCallbackInput,
      oauthCallbackSubmitting,
      oauthCallbackError,
      oauthPrepareError,
      oauthMethod,
      deviceAuthInfo,
      deviceAuthError,
      oauthPortInUse,
      oauthUrlCopied,
      oauthRetryAction,
      oauthProxyEnabled,
      oauthProxyInput,
      oauthProxyUsesAccountExit,
      oauthProxyExitLabel,
      oauthProxyDefaultAccountId,
      cancelOauthSession,
    ]);
  
    useEffect(
      () => () => {
        oauthAttemptSeqRef.current += 1;
        const loginId = oauthLoginIdRef.current ?? undefined;
        if (loginId) {
          oauthLog("页面卸载，准备取消授权流程", { loginId });
          void cancelOauthSession(loginId, "unmount").catch(() => {});
        }
        oauthActiveRef.current = false;
        oauthCompletingRef.current = false;
        oauthLoginIdRef.current = null;
        oauthCompletedAccountRef.current = null;
      },
      [oauthLog, cancelOauthSession],
    );
  
    const handleCopyOauthUrl = async () => {
      if (!oauthUrl) return;
      try {
        await navigator.clipboard.writeText(oauthUrl);
        setOauthUrlCopied(true);
        setTimeout(() => setOauthUrlCopied(false), 1200);
        return true;
      } catch {
        setOauthUrlCopied(false);
        setAddStatus("error");
        setAddMessage(t("common.shared.export.copyFailed"));
        return false;
      }
    };
  
    const handleReleaseOauthPort = async () => {
      const port = oauthPortInUse;
      if (!port) return;
      const confirmed = await confirmDialog(
        t("codex.oauth.portInUseConfirm", { port }),
        {
          title: t("codex.oauth.portInUseTitle"),
          kind: "warning",
          okLabel: t("common.confirm"),
          cancelLabel: t("common.cancel"),
        },
      );
      if (!confirmed) return;
      setOauthPrepareError(null);
      try {
        await codexService.closeCodexOAuthPort();
      } catch (e) {
        setOauthPrepareError(
          t("codex.oauth.portCloseFailed", { error: String(e) }),
        );
        setOauthPortInUse(port);
        return;
      }
      prepareOauthUrl();
    };
  
    const handleRetryOauthAfterTimeout = async () => {
      if (oauthProxyChanging.current || oauthCancelLoginId.current) {
        const sequence = ++oauthProxyChangeSequence.current;
        oauthProxyChanging.current = true;
        try {
          await discardOauthForProxyChoice();
          if (sequence !== oauthProxyChangeSequence.current || !showAddModalRef.current || addTabRef.current !== "oauth") return;
        } catch (error) {
          if (sequence === oauthProxyChangeSequence.current && showAddModalRef.current) {
            setOauthPrepareError(t("codex.oauthProxy.cancelFailed", { error: String(error) }));
          }
          return;
        } finally {
          if (sequence === oauthProxyChangeSequence.current) {
            oauthProxyChanging.current = false;
            setOauthSessionRevision((value) => value + 1);
          }
        }
      }
      oauthActiveRef.current = false;
      oauthLoginIdRef.current = null;
      oauthCompletedAccountRef.current = null;
      setOauthTimeoutInfo(null);
      setOauthPrepareError(null);
      setOauthPortInUse(null);
      setOauthUrl("");
      setOauthUrlCopied(false);
      setOauthCallbackInput("");
      setOauthCallbackSubmitting(false);
      setOauthCallbackError(null);
      setOauthRetryAction(null);
      setAddStatus("idle");
      setAddMessage("");
      prepareOauthUrl();
    };
  
    const handleOpenOauthUrl = async () => {
      if (!oauthUrl) return;
      if (oauthProxyEnabled) {
        return handleOpenOauthIncognitoWindow();
      }
      try {
        await openUrl(oauthUrl);
        return true;
      } catch {
        return handleCopyOauthUrl();
      }
    };
  
    const openOauthBrowser = async (browserId: string | null) => {
      const loginId = oauthLoginIdRef.current;
      if (!loginId || openingBrowserLogin.current === loginId) return;
      openingBrowserLogin.current = loginId;
      setOpeningChromeLoginId(loginId);
      setOauthSelectedError(null);
      try {
        if (browserId) {
          await codexService.openCodexOAuthBrowser(loginId, browserId);
        } else {
          if (!oauthUrl) return false;
          await openAuthorizationLink(null, oauthUrl);
        }
        return true;
      } catch (error) {
        if (oauthLoginIdRef.current !== loginId) return;
        const key = String(error).replace(/^Error:\s*/, '') === "CODEX_PRIVATE_BROWSER_SESSION_INVALID"
          ? "codex.oauth.browserMode.sessionInvalid"
          : browserErrorKey(error);
        setOauthSelectedError(t(key));
        return false;
      } finally {
        if (openingBrowserLogin.current === loginId) {
          openingBrowserLogin.current = null;
          setOpeningChromeLoginId(null);
        }
      }
    };

    const oauthSelectedBrowser = {
      browser, remember, error: oauthSelectedError,
      opening: openingBrowserLoginId !== null && openingBrowserLoginId === oauthLoginIdRef.current,
      select(next: AuthorizationBrowser | null) {
        setOauthSelectedError(null);
        select(next);
      },
      setRemember(next: boolean) {
        setOauthSelectedError(null);
        setRemember(next);
      },
      open: openOauthBrowser,
    };

    const handleOpenOauthIncognitoWindow = async () => {
      const url = oauthMethod === "device" ? deviceAuthInfo?.verificationUrl : oauthUrl;
      if (!url) return;
      const loginId = oauthLoginIdRef.current;
      setAddStatus("idle");
      setAddMessage("");
      try {
        await codexService.openCodexOAuthIncognitoWindow(url);
        return true;
      } catch (error) {
        if (loginId !== oauthLoginIdRef.current || !showAddModalRef.current || addTabRef.current !== "oauth") return;
        setAddStatus("error");
        setAddMessage(
          t("common.shared.oauth.failed", "授权失败") +
            ": " +
            describeOauthProxyError(error),
        );
        return false;
      }
    };

    const handleOpenAuthorizationBrowser = async (target: "oauth" | "device", incognito: boolean, browserId: string | null = null) => {
      const url = target === "device" ? deviceAuthInfo?.verificationUrl : oauthUrl;
      if (!url) throw new Error(t("codex.oauth.browserMode.sessionInvalid"));
      try {
        if (incognito) {
          await codexService.openCodexOAuthIncognitoBrowser(url);
        } else {
          await openAuthorizationLink(browserId, url);
        }
      } catch (error) {
        switch (String(error).replace(/^Error:\s*/, "")) {
          case "CODEX_PRIVATE_BROWSER_UNAVAILABLE":
            throw new Error(t("codex.oauth.browserMode.unavailable"));
          case "CODEX_PRIVATE_BROWSER_SESSION_INVALID":
            throw new Error(t("codex.oauth.browserMode.sessionInvalid"));
          default:
            throw new Error(t(browserErrorKey(error)));
        }
      }
    };

    const handleStartDeviceAuth = async () => {
      const proxyArgs = oauthStartProxyArgs({
        enabled: oauthProxyEnabled,
        input: oauthProxyInput,
        usesAccountExit: oauthProxyUsesAccountExit,
        reauthAccountId: reauthTargetAccountId,
      });
      if (oauthProxyEnabled && !proxyArgs.proxyUrl && !proxyArgs.reauthAccountId) {
        setOauthProxyFieldError(t("codex.oauthProxy.required"));
        return;
      }
      if (
        (reauthProxyDefault && oauthProxyDefaultAccountId !== reauthTargetAccountId) ||
        (reauthTargetAccountId && oauthProxySupported === null) ||
        deviceAuthStarting ||
        oauthProxyChanging.current ||
        oauthCompletingRef.current ||
        (oauthMethod === "device" && deviceAuthInfo)
      ) return;

      const attempt = ++oauthAttemptSeqRef.current;
      oauthAttemptTargetRef.current = reauthTargetAccountId;
      const isCurrent = () => attempt === oauthAttemptSeqRef.current
        && showAddModalRef.current && addTabRef.current === "oauth";
      const pendingStart = oauthStartTask.current;
      oauthActiveRef.current = false;
      setOauthMethod("device");
      setDeviceAuthStarting(true);
      setDeviceAuthError(null);
      setOauthPrepareError(null);
      setOauthUrl(null);

      const task = (async () => {
        await pendingStart;
        if (!isCurrent()) return;
        const loginId = oauthCancelLoginId.current ?? oauthLoginIdRef.current;
        if (loginId) await cancelOauthSession(loginId, "device_start");
        if (!isCurrent()) return;
        const info = await codexService.startCodexDeviceAuth(
          proxyArgs.proxyUrl ?? undefined,
          proxyArgs.reauthAccountId ?? undefined,
        ).catch((error) => {
          if (isCurrent()) setDeviceAuthError(describeOauthProxyError(error));
          return null;
        });
        if (!info) return;
        if (!isCurrent()) {
          await cancelOauthSession(info.loginId, "stale_device");
          return;
        }
        const outcome = oauthProxyUseAfterStart({
          input: oauthProxyInput, usesAccountExit: oauthProxyUsesAccountExit, proxy: info.proxy,
        });
        if (outcome) {
          setOauthProxyEnabled(outcome.enabled);
          setOauthProxyUsesAccountExit(outcome.usesAccountExit);
          setOauthProxyExitLabel(outcome.label);
          if (outcome.input) setOauthProxyInput(outcome.input);
        }
        setOauthProxyReady(Boolean(info.proxy));
        oauthLoginIdRef.current = info.loginId;
        oauthActiveRef.current = true;
        setDeviceAuthInfo(info);
        setDeviceCodeCopied(false);
        setAddStatus("idle");
        setAddMessage("");
      })();

      oauthStartTask.current = task;
      try {
        await task;
      } catch (error) {
        if (isCurrent()) {
          setDeviceAuthError(String(error).replace(/^Error:\s*/, ""));
        }
      } finally {
        if (oauthStartTask.current === task) oauthStartTask.current = null;
        if (isCurrent()) setDeviceAuthStarting(false);
        setOauthSessionRevision((value) => value + 1);
      }
    };

    const handleSwitchBrowserOAuth = async () => {
      if (oauthMethod === "browser" || oauthCompletingRef.current) return;
      const attempt = ++oauthAttemptSeqRef.current;
      const isCurrent = () => attempt === oauthAttemptSeqRef.current
        && showAddModalRef.current && addTabRef.current === "oauth";
      oauthActiveRef.current = false;
      try {
        await oauthStartTask.current;
        if (!isCurrent()) return;
        const loginId = oauthCancelLoginId.current ?? oauthLoginIdRef.current;
        if (loginId) await cancelOauthSession(loginId, "device_cancel");
      } catch (error) {
        if (isCurrent()) {
          setDeviceAuthStarting(false);
          setDeviceAuthError(String(error).replace(/^Error:\s*/, ""));
        }
        return;
      }
      if (!isCurrent()) return;
      setOauthMethod("browser");
      setDeviceAuthInfo(null);
      setDeviceAuthError(null);
      setDeviceAuthStarting(false);
      setDeviceCodeCopied(false);
      setOauthPrepareError(null);
      setOauthTimeoutInfo(null);
      setOauthUrl(null);
      if (!oauthProxyEnabled || oauthProxyReady) prepareOauthUrl();
    };

    const handleCopyDeviceCode = async () => {
      if (!deviceAuthInfo?.userCode) return;
      try {
        await navigator.clipboard.writeText(deviceAuthInfo.userCode);
        setDeviceCodeCopied(true);
        window.setTimeout(() => setDeviceCodeCopied(false), 1200);
      } catch (error) {
        setDeviceAuthError(String(error).replace(/^Error:\s*/, ""));
      }
    };
  
    const handleOpenCodexSecuritySettings = async () => {
      try {
        await openUrl("https://chatgpt.com/#settings/Security");
      } catch (error) {
        setDeviceAuthError(String(error).replace(/^Error:\s*/, ""));
      }
    };
  
    const handleSubmitOauthCallbackUrl = async () => {
      if (oauthCompletingRef.current) return;
      const callbackUrl = oauthCallbackInput.trim();
      if (!callbackUrl) return;
      const loginId = oauthLoginIdRef.current;
      if (!loginId) {
        setOauthCallbackError(t("common.shared.oauth.failed", "授权失败"));
        return;
      }
  
      setOauthCallbackSubmitting(true);
      setOauthCallbackError(null);
      setOauthRetryAction(null);
      oauthCompletingRef.current = true;
      let tokenExchangeStarted = false;
      try {
        if (oauthCompletedAccountRef.current?.loginId !== loginId) {
          await codexService.submitCodexOAuthCallbackUrl(loginId, callbackUrl);
        }
        setAddStatus("loading");
        setAddMessage(t("codex.oauth.exchanging", "正在交换令牌..."));
        tokenExchangeStarted = true;
        const account = await resolveCompletedOauthAccount(loginId);
        await completeOauthSuccess(account);
      } catch (e) {
        completeOauthError(e, tokenExchangeStarted, true);
      } finally {
        oauthCompletingRef.current = false;
        setOauthCallbackSubmitting(false);
      }
    };
  
    const handleRetryOauthTokenExchange = async () => {
      const loginId = oauthLoginIdRef.current;
      if (!loginId || oauthCompletingRef.current) return;
      setOauthCallbackSubmitting(true);
      setOauthCallbackError(null);
      setOauthRetryAction(null);
      setAddStatus("loading");
      setAddMessage(t(oauthCompletedAccountRef.current?.loginId === loginId
        ? "common.saving"
        : "codex.oauth.exchanging"));
      oauthCompletingRef.current = true;
      try {
        const account = await resolveCompletedOauthAccount(loginId);
        await completeOauthSuccess(account);
      } catch (e) {
        completeOauthError(e, true);
      } finally {
        oauthCompletingRef.current = false;
        setOauthCallbackSubmitting(false);
      }
    };
  return {
    apiBaseUrlInput,
    apiKeyFunPrefillModelCatalogRef,
    apiKeyInput,
    apiKeyInputVisible,
    apiKeyUsageDetailAccount,
    apiKeyUsageInFlightRef,
    apiKeyUsageMap,
    apiModelCatalogDraft,
    apiModelCatalogError,
    apiModelCatalogFetching,
    apiModelCatalogInput,
    apiModelCatalogSyncAvailable,
    apiModelContextWindowsInput,
    apiProviderPresetExplicitlySelectedRef,
    apiProviderPresetId,
    apiSyncModelCatalogToCodex,
    boundLocalAccessOAuthAccount,
    buildApiProviderPayload,
    cockpitApiPanelAccount,
    customSortDropTargetId,
    customSortOrder,
    deepSeekUsageRetryIdsRef,
    defaultApiProviderPresetId,
    deviceAuthError,
    deviceAuthInfo,
    deviceAuthStarting,
    deviceCodeCopied,
    draggedCustomSortAccountId,
    editingApiKeyCredentialsId,
    editingApiKeyNameId,
    editingApiKeyNameValue,
    handleCopyDeviceCode,
    handleCopyOauthUrl,
    handleOpenCodexSecuritySettings,
    handleOpenAuthorizationBrowser,
    handleOpenOauthIncognitoWindow,
    handleOpenOauthUrl,
    handleOauthProxyToggle,
    handleOauthProxyInputChange,
    handleOauthProxyStart,
    handlePendingOAuthEmailInputChange,
    handleReleaseOauthPort,
    handleRetryOauthAfterTimeout,
    handleRetryOauthTokenExchange,
    handleSavePendingOAuthAccount,
    handleStartDeviceAuth,
    handleSubmitOauthCallbackUrl,
    handleSwitchBrowserOAuth,
    inlineRenameDiscardRef,
    isLocalAccessOAuthBinding,
    isOauthTimeoutState,
    oauthRetryAction,
    managedProviderApiKeyId,
    managedProviderId,
    managedProviders,
    managedProvidersLoading,
    newManagedProviderNameInput,
    oauthAccounts,
    oauthBindingAccount,
    oauthBindingAccountId,
    oauthBindingAutoSwitch,
    oauthBindingEligibleAccounts,
    oauthBindingError,
    oauthBindingErrorScrollKey,
    oauthBindingHasExistingBinding,
    oauthBindingHourlyReserveDraft,
    oauthBindingHourlyReserveInputRef,
    oauthBindingQuotaReserve,
    oauthBindingQuotaReserveEditorOpen,
    oauthBindingQuotaReserveFieldErrors,
    oauthBindingSaving,
    oauthBindingSelectedAccountId,
    oauthBindingTargetActive,
    oauthBindingTargetKind,
    oauthBindingWeeklyReserveDraft,
    oauthBindingWeeklyReserveInputRef,
    oauthCallbackError,
    oauthCallbackInput,
    oauthCallbackSubmitting,
    oauthCompletingRef,
    oauthLoginIdRef,
    oauthSelectedBrowser,
    oauthMethod,
    oauthProxySupported,
    oauthProxyEnabled,
    oauthProxyInput,
    oauthProxyReady,
    oauthProxyFieldError,
    oauthProxyUsesAccountExit,
    oauthProxyExitLabel,
    oauthPortInUse,
    oauthCancelFailed: oauthCancelError !== null,
    oauthPrepareError: oauthPrepareError ?? (oauthCancelError !== null
      ? t("codex.oauthProxy.cancelFailed", { error: oauthCancelError }) : null),
    oauthTimeoutInfo,
    oauthUrl,
    oauthUrlCopied,
    pendingApiKeyFunCodexPrefillRef,
    quickSwitchAccount,
    quickSwitchAccountId,
    quickSwitchApiKeyId,
    quickSwitchError,
    quickSwitchProviderId,
    quickSwitchSubmitting,
    reloadManagedProviders,
    resolveManagedProviderIdForAccount,
    savingApiKeyNameId,
    selectedApiProviderPreset,
    selectedManagedProvider,
    selectedManagedProviderApiKey,
    selectedOAuthBindingAccount,
    selectedQuickSwitchApiKey,
    selectedQuickSwitchProvider,
    selectedSponsorApiProviderTemplate,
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
    setCustomSortDropTargetId,
    setCustomSortOrder,
    setDraggedCustomSortAccountId,
    setEditingApiKeyCredentialsId,
    setEditingApiKeyNameId,
    setEditingApiKeyNameValue,
    setManagedProviderApiKeyId,
    setManagedProviderId,
    setManagedProviders,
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
    setOauthCallbackInput,
    setQuickSwitchAccountId,
    setQuickSwitchApiKeyId,
    setQuickSwitchError,
    setQuickSwitchProviderId,
    setQuickSwitchSubmitting,
    setSavingApiKeyNameId,
    setShowCustomSortModal,
    setSwitching,
    setVisibleApiKeyAccountIds,
    showAdditionalQuota,
    showCodeReviewQuota,
    showCustomSortModal,
    setManualApiKey,
    sponsorApiProviderTemplates,
    switching,
    visibleApiKeyAccountIds,
  };
}
